//! End-to-end test of the Tauri layer: real IPC commands on a mock runtime,
//! driving the live pipeline (WGC capture -> PP-OCRv6 -> Q8B translation).
//!
//! Run: cargo test --release --test app_ipc -- --nocapture
use std::sync::{Arc, Mutex};
use std::time::Duration;

use screen_translate_lib::models::AppConfig;
use screen_translate_lib::pipeline::{PipelineState, SharedState};
use tauri::test::{mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tauri::{ipc::InvokeBody, WebviewWindowBuilder};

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

#[test]
fn ipc_config_and_status_roundtrip() {
    let shared: SharedState = Arc::new(Mutex::new(PipelineState::default()));
    let app = tauri::test::mock_builder()
        .manage(shared.clone())
        .invoke_handler(screen_translate_lib::st_invoke_handler_ext!())
        .build(mock_context(noop_assets()))
        .expect("build app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("webview");

    // get_config returns the defaults
    let cfg: AppConfig = invoke(&webview, "get_config", serde_json::json!({})).expect("get_config");
    assert_eq!(cfg.ocr_backend, "openvino_cpu");
    assert_eq!(cfg.api_endpoint, "http://192.168.31.144:8080/v1");

    // save_config persists into the shared state
    let mut next = cfg.clone();
    next.interval_ms = 500;
    next.target_language = "zh-CN".into();
    let saved: AppConfig = invoke(&webview, "save_config", serde_json::json!({ "config": next })).expect("save_config");
    assert_eq!(saved.interval_ms, 500);
    assert_eq!(shared.lock().unwrap().config.interval_ms, 500);

    // status mirrors the state
    let status: serde_json::Value = invoke(&webview, "get_status", serde_json::json!({})).expect("get_status");
    assert_eq!(status["running"], false);
    assert_eq!(status["active_backend"], "openvino_cpu");
    assert_eq!(status["total_frames"], 0);

    // no frame yet
    let frame: Option<serde_json::Value> = invoke(&webview, "get_latest_frame", serde_json::json!({})).expect("frame");
    assert!(frame.is_none());
}

#[test]
fn ipc_start_stop_drives_the_pipeline() {
    let shared: SharedState = Arc::new(Mutex::new(PipelineState::default()));
    let app = tauri::test::mock_builder()
        .manage(shared.clone())
        .invoke_handler(screen_translate_lib::st_invoke_handler_ext!())
        .build(mock_context(noop_assets()))
        .expect("build app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("webview");

    // keep the loop cheap: no overlay, short interval
    let mut cfg: AppConfig = invoke(&webview, "get_config", serde_json::json!({})).unwrap();
    cfg.interval_ms = 200;
    cfg.overlay_enabled = false;
    let _: AppConfig = invoke(&webview, "save_config", serde_json::json!({ "config": cfg })).unwrap();

    let status: serde_json::Value = invoke(&webview, "start_translation", serde_json::json!({})).expect("start");
    assert_eq!(status["running"], true, "pipeline did not start");

    // wait for at least one full tick (capture -> OCR -> translate)
    let mut frames = 0u64;
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(500));
        let s: serde_json::Value = invoke(&webview, "get_status", serde_json::json!({})).unwrap();
        frames = s["total_frames"].as_u64().unwrap_or(0);
        if frames > 0 {
            println!(
                "tick ok: frames={frames} ocr={:.0}ms translate={:.0}ms roundtrip={:.0}ms error={}",
                s["timing"]["ocr_ms"].as_f64().unwrap_or(0.0),
                s["timing"]["translation_ms"].as_f64().unwrap_or(0.0),
                s["timing"]["roundtrip_ms"].as_f64().unwrap_or(0.0),
                s["last_error"]
            );
            break;
        }
    }
    assert!(frames > 0, "no frame was processed in 30s: {:?}", shared.lock().unwrap().last_error);

    let frame: Option<serde_json::Value> = invoke(&webview, "get_latest_frame", serde_json::json!({})).expect("frame");
    let frame = frame.expect("latest frame missing");
    println!("latest frame: {}x{} items={}", frame["source_width"], frame["source_height"], frame["items"].as_array().map(|a| a.len()).unwrap_or(0));

    let status: serde_json::Value = invoke(&webview, "stop_translation", serde_json::json!({})).expect("stop");
    assert_eq!(status["running"], false, "pipeline did not stop");

    let status: serde_json::Value = invoke(&webview, "clear_cache", serde_json::json!({})).expect("clear_cache");
    assert_eq!(status["cache_entries"], 0);
}

#[test]
fn ipc_test_translator_hits_the_backend() {
    let shared: SharedState = Arc::new(Mutex::new(PipelineState::default()));
    let app = tauri::test::mock_builder()
        .manage(shared)
        .invoke_handler(screen_translate_lib::st_invoke_handler_ext!())
        .build(mock_context(noop_assets()))
        .expect("build app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("webview");

    let out: String = invoke(
        &webview,
        "test_translator",
        serde_json::json!({
            "endpoint": "http://192.168.31.144:8080/v1",
            "apiKey": "",
            "sourceLang": "en",
            "targetLang": "zh-CN",
            "text": "Hello world, this is a real-time translation test."
        }),
    )
    .expect("test_translator");
    println!("backend says: {out}");
    assert!(out.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)), "not a Chinese translation: {out}");

    // a dead endpoint must surface an error through IPC
    let err = invoke::<String>(
        &webview,
        "test_translator",
        serde_json::json!({
            "endpoint": "http://127.0.0.1:9/v1",
            "apiKey": "",
            "sourceLang": "en",
            "targetLang": "zh-CN",
            "text": "Hello"
        }),
    );
    assert!(err.is_err(), "dead endpoint must fail");
    println!("expected error: {}", err.unwrap_err());
}

#[test]
fn ipc_diagnostics_and_log() {
    let shared: SharedState = Arc::new(Mutex::new(PipelineState::default()));
    let app = tauri::test::mock_builder()
        .manage(shared)
        .invoke_handler(screen_translate_lib::st_invoke_handler_ext!())
        .build(mock_context(noop_assets()))
        .expect("build app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("webview");

    // enabling debug logging through the UI path must reach the logger
    let mut cfg: AppConfig = invoke(&webview, "get_config", serde_json::json!({})).unwrap();
    cfg.debug_logging = true;
    let _: AppConfig = invoke(&webview, "save_config", serde_json::json!({ "config": cfg })).unwrap();
    assert!(screen_translate_lib::logging::is_debug());

    let report: serde_json::Value = invoke(&webview, "run_diagnostics", serde_json::json!({}))
        .expect("run_diagnostics");
    println!("diagnostics ok={} log={}", report["ok"], report["log_path"]);
    for item in report["items"].as_array().expect("items") {
        println!("  [{}] {} — {}", if item["ok"] == true { "OK" } else { "FAIL" }, item["name"], item["detail"]);
    }
    let names: Vec<String> = report["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap_or_default().to_string())
        .collect();
    for expected in ["运行环境", "ONNX Runtime DLL", "检测模型", "识别模型", "OCR 引擎加载", "屏幕截图", "翻译后端连通性", "翻译实测", "日志"] {
        assert!(names.iter().any(|n| n == expected), "missing diagnostic item {expected}: {names:?}");
    }
    assert_eq!(report["ok"], true, "diagnostics reported a failure");

    let tail: String = invoke(&webview, "get_log_tail", serde_json::json!({ "lines": 500 })).expect("log tail");
    println!("log tail ({} chars)", tail.len());
    assert!(tail.contains("ipc: run_diagnostics"), "log tail misses diagnostics entries");
    assert!(tail.contains("diag:"), "log tail misses diag entries");
}
