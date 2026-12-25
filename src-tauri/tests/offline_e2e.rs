//! Deterministic offline end-to-end & IPC tests.
//!
//! Uses an in-process `TcpListener` mock OpenAI-compatible server on `127.0.0.1:0`
//! so CI/local verification does not depend on any LAN translation service.
//!
//! Run: cargo test --release --test offline_e2e -- --nocapture --test-threads=1
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use screen_translate_lib::config_store;
use screen_translate_lib::models::AppConfig;
use screen_translate_lib::pipeline::{self, PipelineState, SharedState};
use tauri::ipc::InvokeBody;
use tauri::test::{mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tauri::WebviewWindowBuilder;

struct MockServer {
    endpoint: String,
    completions_hits: Arc<AtomicUsize>,
    models_auth_header: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn spawn_mock_openai(return_500: bool) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    listener.set_nonblocking(true).expect("set nonblocking");
    let addr = listener.local_addr().expect("local_addr");
    let hits = Arc::new(AtomicUsize::new(0));
    let auth_header = Arc::new(Mutex::new(None));
    let stop = Arc::new(AtomicBool::new(false));
    let hits_bg = Arc::clone(&hits);
    let auth_bg = Arc::clone(&auth_header);
    let stop_bg = Arc::clone(&stop);

    let handle = thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut header_end = None;
                    loop {
                        match stream.read(&mut tmp) {
                            Ok(0) => break,
                            Ok(n) => {
                                buf.extend_from_slice(&tmp[..n]);
                                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                    header_end = Some(pos + 4);
                                    break;
                                }
                            }
                            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                            Err(_) => break,
                        }
                    }
                    let req_head = String::from_utf8_lossy(&buf).to_string();
                    let content_len = req_head
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            if k.eq_ignore_ascii_case("content-length") {
                                v.trim().parse::<usize>().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);
                    let body_start = header_end.unwrap_or(buf.len());
                    while buf.len() < body_start + content_len {
                        match stream.read(&mut tmp) {
                            Ok(0) => break,
                            Ok(n) => buf.extend_from_slice(&tmp[..n]),
                            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                            Err(_) => break,
                        }
                    }

                    let (status, body) = if req_head.starts_with("GET /v1/models") {
                        let auth = req_head.lines().find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            if k.eq_ignore_ascii_case("authorization") {
                                Some(v.trim().to_string())
                            } else {
                                None
                            }
                        });
                        if let Ok(mut g) = auth_bg.lock() {
                            *g = auth;
                        }
                        (
                            "200 OK",
                            r#"{"object":"list","data":[{"id":"mock-en-zh","object":"model"}]}"#.to_string(),
                        )
                    } else if req_head.starts_with("POST /v1/chat/completions") {
                        hits_bg.fetch_add(1, Ordering::Relaxed);
                        if return_500 {
                            (
                                "500 Internal Server Error",
                                r#"{"error":{"message":"mock failure"}}"#.to_string(),
                            )
                        } else {
                            let raw_body = String::from_utf8_lossy(&buf[body_start..]).to_string();
                            let parsed: serde_json::Value =
                                serde_json::from_str(&raw_body).unwrap_or_default();
                            let user_text = parsed["messages"]
                                .as_array()
                                .and_then(|arr| arr.iter().rev().find(|m| m["role"] == "user"))
                                .and_then(|m| m["content"].as_str())
                                .unwrap_or("");
                            let clean_src = user_text
                                .rsplit("\n\n")
                                .next()
                                .unwrap_or(user_text)
                                .trim();
                            let reply = format!("译文:{clean_src}");
                            let resp = serde_json::json!({
                                "id": "chatcmpl-mock",
                                "object": "chat.completion",
                                "choices": [{
                                    "index": 0,
                                    "message": { "role": "assistant", "content": reply },
                                    "finish_reason": "stop"
                                }]
                            });
                            ("200 OK", resp.to_string())
                        }
                    } else {
                        ("404 Not Found", r#"{"detail":"Not Found"}"#.to_string())
                    };

                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.flush();
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    MockServer {
        endpoint: format!("http://{addr}/v1"),
        completions_hits: hits,
        models_auth_header: auth_header,
        stop,
        handle: Some(handle),
    }
}

fn sample_bgr() -> (u32, u32, Vec<u8>) {
    let path = "tests/fixtures/e2e_sample.png";
    let img = image::open(path)
        .unwrap_or_else(|e| panic!("open {path}: {e}"))
        .to_rgb8();
    let (w, h) = img.dimensions();
    let mut bgr = Vec::with_capacity((w * h * 3) as usize);
    for p in img.pixels() {
        bgr.extend_from_slice(&[p[2], p[1], p[0]]);
    }
    (w, h, bgr)
}

fn invoke<T: serde::de::DeserializeOwned>(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    args: serde_json::Value,
) -> Result<T, serde_json::Value> {
    let req = InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: "http://tauri.localhost".parse().unwrap(),
        body: InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: tauri::test::INVOKE_KEY.to_string(),
    };
    tauri::test::get_ipc_response(webview, req).map(|b| b.deserialize::<T>().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_image_ocr_to_mock_translation_and_cache() {
    let mock = spawn_mock_openai(false);
    let (w, h, bgr) = sample_bgr();
    let shared: SharedState = Arc::new(Mutex::new(PipelineState::default()));
    let mut cfg = AppConfig::default();
    cfg.api_endpoint = mock.endpoint.clone();
    cfg.model_name = "mock-en-zh".into();
    cfg.enable_cache = true;

    let f0 = pipeline::process_frame(&shared, &cfg, bgr.clone(), w, h)
        .await
        .expect("cold frame");
    assert!(!f0.items.is_empty(), "OCR returned no items");
    let joined = f0.items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>().join(" | ");
    for needle in ["terminal", "station", "ship"] {
        assert!(joined.to_lowercase().contains(needle), "OCR missed {needle:?}: {joined}");
    }
    for it in &f0.items {
        assert_eq!(it.translation, format!("译文:{}", it.text), "translation mismatch");
        for p in &it.box_points {
            assert!(p.x >= 0.0 && p.x <= w as f32 && p.y >= 0.0 && p.y <= h as f32);
        }
    }
    let cold_hits = mock.completions_hits.load(Ordering::Relaxed);
    assert_eq!(cold_hits, f0.items.len());

    // Warm round must be served strictly from cache with zero additional HTTP calls
    let f1 = pipeline::process_frame(&shared, &cfg, bgr, w, h)
        .await
        .expect("warm frame");
    assert_eq!(f1.items.len(), f0.items.len());
    assert_eq!(
        mock.completions_hits.load(Ordering::Relaxed),
        cold_hits,
        "warm round should hit cache without calling backend"
    );
    let st = shared.lock().unwrap();
    assert!(st.cache_hits > 0);
    assert!(st.last_error.is_none());
}

#[test]
fn offline_ipc_test_translator_and_config_persistence() {
    let ok_mock = spawn_mock_openai(false);
    let err_mock = spawn_mock_openai(true);

    let tmp_dir = std::env::temp_dir().join(format!("st_offline_ipc_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let cfg_path = tmp_dir.join("config.json");

    let mut state = PipelineState::default();
    state.config_path = Some(cfg_path.clone());
    let shared: SharedState = Arc::new(Mutex::new(state));

    let app = tauri::test::mock_builder()
        .manage(shared)
        .invoke_handler(screen_translate_lib::st_invoke_handler_ext!())
        .build(mock_context(noop_assets()))
        .expect("build app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("webview");

    let mut cfg: AppConfig = invoke(&webview, "get_config", serde_json::json!({})).expect("get_config");
    cfg.api_endpoint = ok_mock.endpoint.clone();
    cfg.model_name = "mock-en-zh".into();
    cfg.interval_ms = 5;
    cfg.overlay_opacity = 5.0;
    let saved: AppConfig =
        invoke(&webview, "save_config", serde_json::json!({ "config": cfg })).expect("save_config");
    assert_eq!(saved.interval_ms, 50);
    assert_eq!(saved.overlay_opacity, 1.0);

    let reloaded = config_store::load_from(&cfg_path);
    assert_eq!(reloaded.api_endpoint, ok_mock.endpoint);
    assert_eq!(reloaded.model_name, "mock-en-zh");
    assert_eq!(reloaded.interval_ms, 50);
    assert_eq!(reloaded.overlay_opacity, 1.0);

    let ok_out: String = invoke(
        &webview,
        "test_translator",
        serde_json::json!({
            "endpoint": ok_mock.endpoint,
            "apiKey": "",
            "sourceLang": "en",
            "targetLang": "zh-CN",
            "text": "Hello world",
            "model": "mock-en-zh"
        }),
    )
    .expect("test_translator ok");
    assert_eq!(ok_out, "译文:Hello world");

    let err_out = invoke::<String>(
        &webview,
        "test_translator",
        serde_json::json!({
            "endpoint": err_mock.endpoint,
            "apiKey": "",
            "sourceLang": "en",
            "targetLang": "zh-CN",
            "text": "Hello world",
            "model": "mock-en-zh"
        }),
    );
    assert!(err_out.is_err(), "500 backend must return IPC error");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn offline_diagnostics_with_mock_backend() {
    let mock = spawn_mock_openai(false);
    let mut state = PipelineState::default();
    state.config.api_endpoint = mock.endpoint.clone();
    state.config.api_key = "test-secret-key".into();
    state.config.model_name = "mock-en-zh".into();
    let shared: SharedState = Arc::new(Mutex::new(state));

    let app = tauri::test::mock_builder()
        .manage(shared)
        .invoke_handler(screen_translate_lib::st_invoke_handler_ext!())
        .build(mock_context(noop_assets()))
        .expect("build app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("webview");

    let report: serde_json::Value = invoke(&webview, "run_diagnostics", serde_json::json!({}))
        .expect("run_diagnostics");
    assert_eq!(
        mock.models_auth_header.lock().unwrap().as_deref(),
        Some("Bearer test-secret-key"),
        "GET /v1/models must include Bearer Authorization header when api_key is configured"
    );
    let items = report["items"].as_array().expect("items");
    for expected in [
        "运行环境",
        "配置",
        "ONNX Runtime DLL",
        "检测模型",
        "识别模型",
        "OCR 引擎加载",
        "屏幕截图",
        "翻译后端连通性",
        "翻译实测",
        "日志",
    ] {
        let entry = items
            .iter()
            .find(|i| i["name"].as_str() == Some(expected))
            .unwrap_or_else(|| panic!("missing diagnostic item: {expected}"));
        if expected != "屏幕截图" {
            assert_eq!(entry["ok"], true, "diagnostic failed for {expected}: {}", entry["detail"]);
        }
    }
}
