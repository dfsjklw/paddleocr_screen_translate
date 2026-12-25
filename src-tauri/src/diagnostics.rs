//! Self-check used by the "诊断与日志" tab: verifies every external dependency
//! step by step so a failure on another machine can be pinpointed remotely.
use std::time::Instant;

use serde::Serialize;

use crate::capture;
use crate::logging;
use crate::models::AppConfig;
use crate::ocr_engine::{find_in_roots, search_roots, OcrEngine};
use crate::pipeline::SharedState;
use crate::translator::OpenAiTranslator;

#[derive(Debug, Clone, Serialize)]
pub struct DiagItem {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsReport {
    pub ok: bool,
    pub log_path: String,
    pub items: Vec<DiagItem>,
}

impl DiagnosticsReport {
    fn new() -> Self {
        Self {
            ok: true,
            log_path: logging::log_path(),
            items: Vec::new(),
        }
    }

    fn push(&mut self, name: &str, ok: bool, detail: impl Into<String>) {
        let detail = detail.into();
        logging::info(format!("diag: [{name}] {} — {detail}", if ok { "OK" } else { "FAIL" }));
        if !ok {
            self.ok = false;
        }
        self.items.push(DiagItem {
            name: name.to_string(),
            ok,
            detail,
        });
    }
}

fn dir_size(path: &std::path::Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Runs every check sequentially; never panics, always returns a report.
pub async fn run(shared: &SharedState) -> DiagnosticsReport {
    let mut r = DiagnosticsReport::new();
    let cfg: AppConfig = shared.lock().map(|s| s.config.clone()).unwrap_or_default();

    r.push(
        "运行环境",
        true,
        format!(
            "os={} arch={} exe={} cwd={}",
            logging::os_version(),
            std::env::consts::ARCH,
            std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "?".into()),
            std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| "?".into()),
        ),
    );

    r.push(
        "配置",
        true,
        format!(
            "backend={} cap={} endpoint={} model={} interval={}ms overlay={} skip_unchanged={} concurrency={} retries={} timeout={}ms",
            cfg.ocr_backend,
            cfg.capture_backend,
            cfg.api_endpoint,
            cfg.model_name,
            cfg.interval_ms,
            cfg.overlay_enabled,
            cfg.skip_unchanged_frames,
            cfg.translation_concurrency,
            cfg.translation_retries,
            cfg.translation_timeout_ms
        ),
    );

    // --- runtime DLL
    match find_in_roots("onnxruntime.dll") {
        Some(p) => r.push("ONNX Runtime DLL", true, format!("{} ({} bytes)", p.display(), dir_size(&p))),
        None => r.push(
            "ONNX Runtime DLL",
            false,
            format!(
                "onnxruntime.dll not found; searched: {}",
                search_roots()
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" | ")
            ),
        ),
    }

    // --- models
    for (label, dir, file) in [
        ("检测模型", "PP-OCRv6_small_det_onnx", "inference.onnx"),
        ("识别模型", "PP-OCRv6_small_rec_onnx", "inference.onnx"),
    ] {
        match find_in_roots(dir) {
            Some(p) => {
                let onnx = p.join(file);
                let yml = p.join("inference.yml");
                let ok = onnx.exists() && yml.exists();
                r.push(
                    label,
                    ok,
                    format!(
                        "{} (onnx {} bytes, yml {})",
                        p.display(),
                        dir_size(&onnx),
                        if yml.exists() { "ok" } else { "MISSING" }
                    ),
                );
            }
            None => r.push(label, false, format!("{dir} not found next to the exe")),
        }
    }

    // --- OCR engine (reuses the process-wide engine: ORT allows a single
    //     Environment per process, so a second independent load is not possible)
    let backend = cfg.ocr_backend.clone();
    let already = OcrEngine::loaded_backend();
    let t = Instant::now();
    let loaded = tokio::task::spawn_blocking(move || OcrEngine::shared(&backend)).await;
    match loaded {
        Ok(Ok(_engine)) => r.push(
            "OCR 引擎加载",
            true,
            format!(
                "backend={} loaded in {:.0}ms{} directml_available={}",
                cfg.ocr_backend,
                t.elapsed().as_secs_f64() * 1000.0,
                match already {
                    Some(b) => format!(" (已在内存中，后端 {b})"),
                    None => " (首次加载)".to_string(),
                },
                crate::ocr_engine::directml_available()
            ),
        ),
        Ok(Err(e)) => r.push("OCR 引擎加载", false, e),
        Err(e) => r.push("OCR 引擎加载", false, format!("task panicked: {e}")),
    }

    // --- screen capture
    let target = cfg.target_window.clone();
    let cap_backend = cfg.capture_backend.clone();
    let t = Instant::now();
    let cap = tokio::task::spawn_blocking(move || capture::capture_frame(&target, &cap_backend)).await;
    match cap {
        Ok(Ok(out)) => r.push(
            "屏幕截图",
            true,
            format!(
                "{}x{} origin=({},{}) ({} bytes) in {:.0}ms，策略={}",
                out.width,
                out.height,
                out.origin_x,
                out.origin_y,
                out.bgr.len(),
                t.elapsed().as_secs_f64() * 1000.0,
                capture::active_strategy()
            ),
        ),
        Ok(Err(e)) => r.push(
            "屏幕截图",
            false,
            format!("{e}（已尝试 WGC 无边框 / GDI / WGC 带边框）"),
        ),
        Err(e) => r.push("屏幕截图", false, format!("task panicked: {e}")),
    }

    // --- translation backend: model list first, then a real translation
    let base = cfg.api_endpoint.trim_end_matches('/').to_string();
    let health = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string());
    match health {
        Ok(client) => {
            let url = format!("{base}/models");
            let t = Instant::now();
            let mut req = client.get(&url);
            if !cfg.api_key.is_empty() {
                req = req.bearer_auth(&cfg.api_key);
            }
            match req.send().await {
                Ok(resp) => r.push(
                    "翻译后端连通性",
                    resp.status().is_success(),
                    format!(
                        "GET {url} -> {} in {:.0}ms",
                        resp.status(),
                        t.elapsed().as_secs_f64() * 1000.0
                    ),
                ),
                Err(e) => r.push("翻译后端连通性", false, format!("GET {url} failed: {e}")),
            }
        }
        Err(e) => r.push("翻译后端连通性", false, format!("http client init failed: {e}")),
    }

    let tr = OpenAiTranslator::with_model(
        &cfg.api_endpoint,
        &cfg.api_key,
        &cfg.model_name,
        cfg.translation_timeout_ms,
        0,
    );
    let t = Instant::now();
    match tr.translate_text("Hello world", &cfg.source_language, &cfg.target_language).await {
        Ok(text) => r.push(
            "翻译实测",
            !text.trim().is_empty(),
            format!("'Hello world' -> '{text}' in {:.0}ms", t.elapsed().as_secs_f64() * 1000.0),
        ),
        Err(e) => r.push("翻译实测", false, e),
    }

    r.push(
        "日志",
        true,
        format!("{} (debug={})", logging::log_path(), logging::is_debug()),
    );

    logging::info(format!("diag: finished, overall={}", if r.ok { "OK" } else { "FAIL" }));
    r
}
