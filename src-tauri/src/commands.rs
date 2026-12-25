//! Tauri IPC commands. They live in their own module because `#[tauri::command]`
//! on a `pub fn` exports the generated wrapper macros at the crate root, which
//! would clash with the definitions if they were declared in `lib.rs` itself.
use tauri::State;

use crate::camera;
use crate::config_store;
use crate::diagnostics::{self, DiagnosticsReport};
use crate::logging;
use crate::models::{AppConfig, CameraDevice, CaptureRegion, FrameResult, PipelineStatus};
use crate::pipeline::{build_status, PipelineState, SharedState};
use crate::translator::OpenAiTranslator;
use crate::{start_loop, stop_loop};

#[tauri::command]
pub fn get_config(state: State<'_, SharedState>) -> AppConfig {
    state.lock().map(|s| s.config.clone()).unwrap_or_default()
}

#[tauri::command]
pub async fn run_diagnostics(state: State<'_, SharedState>) -> Result<DiagnosticsReport, String> {
    logging::info("ipc: run_diagnostics");
    let shared = state.inner().clone();
    Ok(diagnostics::run(&shared).await)
}

#[tauri::command]
pub fn get_log_tail(lines: Option<usize>) -> String {
    logging::tail(lines.unwrap_or(200).clamp(1, 5000))
}

#[tauri::command]
pub fn open_log_dir() -> Result<String, String> {
    let dir = logging::log_dir();
    logging::info(format!("ipc: open_log_dir {dir}"));
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("failed to open {dir}: {e}"))?;
    }
    Ok(dir)
}

#[tauri::command]
pub fn save_config(state: State<'_, SharedState>, config: AppConfig) -> AppConfig {
    let mut config = config.sanitized();
    logging::info(format!(
        "ipc: save_config backend={} cap={} endpoint={} model={} interval={}ms debug={} target={:?}",
        config.ocr_backend,
        config.capture_backend,
        config.api_endpoint,
        config.model_name,
        config.interval_ms,
        config.debug_logging,
        config.target_window
    ));
    logging::set_debug(config.debug_logging);

    let (hooks, old_hotkey, old_region_hk, old_overlay, running, cfg_path) = match state.lock() {
        Ok(s) => {
            let old_hk = s.config.hotkey_toggle.clone();
            let old_rhk = s.config.hotkey_select_region.clone();
            let old_ov = s.config.overlay_enabled;
            let running = s.running;
            let path = s.config_path.clone();
            (s.hooks.clone(), old_hk, old_rhk, old_ov, running, path)
        }
        Err(_) => return config,
    };

    if let Some(ref h) = hooks {
        if old_hotkey != config.hotkey_toggle {
            match h.update_hotkey(&old_hotkey, &config.hotkey_toggle) {
                Ok(()) => {
                    if let Ok(mut s) = state.lock() {
                        if s.last_error
                            .as_deref()
                            .is_some_and(|e| e.starts_with("hotkey:"))
                        {
                            s.last_error = None;
                        }
                    }
                }
                Err(e) => {
                    logging::warn(format!("hotkey update failed (reverting to '{old_hotkey}'): {e}"));
                    config.hotkey_toggle = old_hotkey.clone();
                    if let Ok(mut s) = state.lock() {
                        s.last_error = Some(format!("hotkey: {e}"));
                    }
                }
            }
        }
        if old_region_hk != config.hotkey_select_region {
            match h.update_hotkey(&old_region_hk, &config.hotkey_select_region) {
                Ok(()) => {
                    if let Ok(mut s) = state.lock() {
                        if s.last_error
                            .as_deref()
                            .is_some_and(|e| e.starts_with("region hotkey:"))
                        {
                            s.last_error = None;
                        }
                    }
                }
                Err(e) => {
                    logging::warn(format!(
                        "region hotkey update failed (reverting to '{old_region_hk}'): {e}"
                    ));
                    config.hotkey_select_region = old_region_hk.clone();
                    if let Ok(mut s) = state.lock() {
                        s.last_error = Some(format!("region hotkey: {e}"));
                    }
                }
            }
        }
        if running && old_overlay != config.overlay_enabled {
            if config.overlay_enabled {
                h.show_overlay();
            } else {
                h.hide_overlay();
            }
        }
    }

    if let Ok(mut s) = state.lock() {
        s.config = config.clone();
        s.last_frame_sig = None; // force next tick to re-process with new config
    }

    if let Some(path) = cfg_path {
        if let Err(e) = config_store::save_to(&path, &config) {
            logging::warn(format!("config: save failed: {e}"));
        }
    }

    if let Some(h) = hooks {
        h.emit_config(&config);
        if let Ok(s) = state.lock() {
            h.emit_status(&build_status(&s));
        }
    }
    config
}

#[tauri::command]
pub fn get_status(state: State<'_, SharedState>) -> PipelineStatus {
    state
        .lock()
        .map(|s| build_status(&s))
        .unwrap_or_else(|_| build_status(&PipelineState::default()))
}

#[tauri::command]
pub fn get_latest_frame(state: State<'_, SharedState>) -> Option<FrameResult> {
    state.lock().ok().and_then(|s| s.latest_frame.clone())
}

#[tauri::command]
pub fn clear_cache(state: State<'_, SharedState>) -> PipelineStatus {
    logging::info("ipc: clear_cache");
    let (hooks, status) = match state.lock() {
        Ok(mut s) => {
            s.cache.clear();
            s.cache_order.clear();
            s.cache_hits = 0;
            s.cache_misses = 0;
            s.last_frame_sig = None;
            (s.hooks.clone(), build_status(&s))
        }
        Err(_) => return build_status(&PipelineState::default()),
    };
    if let Some(h) = hooks {
        h.emit_status(&status);
    }
    status
}

#[tauri::command]
pub fn start_translation(state: State<'_, SharedState>) -> PipelineStatus {
    logging::info("ipc: start_translation");
    start_loop(state.inner());
    let status = get_status(state);
    logging::info(format!("ipc: start_translation -> running={}", status.running));
    status
}

#[tauri::command]
pub fn stop_translation(state: State<'_, SharedState>) -> PipelineStatus {
    logging::info("ipc: stop_translation");
    stop_loop(state.inner());
    get_status(state)
}

#[tauri::command]
pub async fn test_translator(
    endpoint: String,
    api_key: String,
    source_lang: String,
    target_lang: String,
    text: String,
    model: Option<String>,
) -> Result<String, String> {
    let model_name = model.unwrap_or_else(|| "nllb-600m-en-zh".into());
    logging::info(format!(
        "ipc: test_translator endpoint={endpoint} model={model_name} text_len={}",
        text.chars().count()
    ));
    let client = OpenAiTranslator::with_model(&endpoint, &api_key, &model_name, 20_000, 1);
    let out = client.translate_text(&text, &source_lang, &target_lang).await;
    match &out {
        Ok(t) => logging::info(format!("ipc: test_translator ok: {t}")),
        Err(e) => logging::error(format!("ipc: test_translator failed: {e}")),
    }
    out
}

#[tauri::command]
pub fn list_camera_devices() -> Vec<CameraDevice> {
    logging::info("ipc: list_camera_devices");
    camera::list_devices()
}

#[tauri::command]
pub fn open_region_selector(state: State<'_, SharedState>) {
    logging::info("ipc: open_region_selector");
    let hooks = state.lock().ok().and_then(|s| s.hooks.clone());
    if let Some(h) = hooks {
        h.open_region_selector();
    }
}

#[tauri::command]
pub fn close_region_selector(state: State<'_, SharedState>) {
    logging::info("ipc: close_region_selector");
    let hooks = state.lock().ok().and_then(|s| s.hooks.clone());
    if let Some(h) = hooks {
        h.close_region_selector();
    }
}

#[tauri::command]
pub fn set_capture_region(
    state: State<'_, SharedState>,
    region: Option<CaptureRegion>,
) -> AppConfig {
    let sanitized_region = region.filter(|r| r.width >= 16 && r.height >= 16);
    logging::info(format!("ipc: set_capture_region {sanitized_region:?}"));
    let (hooks, config, cfg_path, status) = match state.lock() {
        Ok(mut s) => {
            s.config.capture_region = sanitized_region;
            s.last_frame_sig = None;
            let cfg = s.config.clone();
            let path = s.config_path.clone();
            (s.hooks.clone(), cfg, path, build_status(&s))
        }
        Err(_) => return AppConfig::default(),
    };
    if let Some(path) = cfg_path {
        if let Err(e) = config_store::save_to(&path, &config) {
            logging::warn(format!("config: save failed: {e}"));
        }
    }
    if let Some(h) = hooks {
        h.close_region_selector();
        h.emit_config(&config);
        h.emit_status(&status);
    }
    config
}
