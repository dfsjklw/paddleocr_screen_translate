pub mod camera;
pub mod capture;
pub mod commands;
pub mod config_store;
pub mod diagnostics;
pub mod logging;
pub mod models;
pub mod ocr;
pub mod ocr_engine;
pub mod pipeline;
pub mod translator;

pub use commands::{
    clear_cache, close_region_selector, get_config, get_latest_frame, get_log_tail, get_status,
    list_camera_devices, open_log_dir, open_region_selector, run_diagnostics, save_config,
    set_capture_region, start_translation, stop_translation, test_translator,
};

use std::sync::{Arc, Mutex};
use std::time::Duration;

use models::{AppConfig, FrameResult, PipelineStatus};
use pipeline::{build_status, run_tick, PipelineState, RuntimeHooks, SharedState};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "windows")]
fn exclude_from_capture(win: &tauri::WebviewWindow) {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
    }
    if let Ok(h) = win.hwnd() {
        unsafe {
            SetWindowDisplayAffinity(h.0 as isize, 0x11); // WDA_EXCLUDEFROMCAPTURE
        }
    }
}

fn create_overlay(app: &AppHandle) {
    if app.get_webview_window("overlay").is_some() {
        return;
    }
    let (mx, my, mw, mh) = match app.primary_monitor() {
        Ok(Some(m)) => (m.position().x, m.position().y, m.size().width, m.size().height),
        _ => (0, 0, 1920, 1080),
    };
    let built = tauri::WebviewWindowBuilder::new(
        app,
        "overlay",
        tauri::WebviewUrl::App("index.html#overlay".into()),
    )
    .title("overlay")
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .shadow(false)
    .focused(false)
    .visible(false)
    .resizable(false)
    .build();
    if let Ok(w) = built {
        let _ = w.set_position(tauri::PhysicalPosition::new(mx, my));
        let _ = w.set_size(tauri::PhysicalSize::new(mw, mh));
        let _ = w.set_ignore_cursor_events(true);
        #[cfg(target_os = "windows")]
        exclude_from_capture(&w);
    }
}

/// Bridges Tauri overlay management, IPC events, and global shortcuts to the
/// runtime-agnostic pipeline hook trait.
struct TauriHooks {
    app: AppHandle,
    last_overlay_rect: Mutex<Option<(i32, i32, u32, u32)>>,
}

impl RuntimeHooks for TauriHooks {
    fn show_overlay(&self) {
        if let Some(w) = self.app.get_webview_window("overlay") {
            let _ = w.show();
            let _ = w.set_always_on_top(true);
        }
    }

    fn hide_overlay(&self) {
        if let Some(w) = self.app.get_webview_window("overlay") {
            let _ = w.hide();
        }
    }

    fn position_overlay(&self, x: i32, y: i32, w: u32, h: u32) {
        let rect = (x, y, w, h);
        let changed = match self.last_overlay_rect.lock() {
            Ok(mut g) => {
                if *g == Some(rect) {
                    false
                } else {
                    *g = Some(rect);
                    true
                }
            }
            Err(_) => false,
        };
        if !changed {
            return;
        }
        if let Some(win) = self.app.get_webview_window("overlay") {
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
            let _ = win.set_size(tauri::PhysicalSize::new(w, h));
        }
    }

    fn open_region_selector(&self) {
        let (mx, my, mw, mh) = match self.app.primary_monitor() {
            Ok(Some(m)) => (m.position().x, m.position().y, m.size().width, m.size().height),
            _ => (0, 0, 1920, 1080),
        };
        if let Some(w) = self.app.get_webview_window("region-selector") {
            let _ = w.set_position(tauri::PhysicalPosition::new(mx, my));
            let _ = w.set_size(tauri::PhysicalSize::new(mw, mh));
            let _ = w.show();
            let _ = w.set_always_on_top(true);
            let _ = w.set_focus();
            return;
        }
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || {
            let built = tauri::WebviewWindowBuilder::new(
                &app,
                "region-selector",
                tauri::WebviewUrl::App("index.html#region-selector".into()),
            )
            .title("region-selector")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .focused(true)
            .visible(true)
            .resizable(false)
            .build();
            if let Ok(w) = built {
                let _ = w.set_position(tauri::PhysicalPosition::new(mx, my));
                let _ = w.set_size(tauri::PhysicalSize::new(mw, mh));
                let _ = w.set_focus();
            }
        });
    }

    fn close_region_selector(&self) {
        if let Some(w) = self.app.get_webview_window("region-selector") {
            let _ = w.hide();
        }
    }

    fn emit_frame(&self, frame: Option<&FrameResult>) {
        let _ = self.app.emit("st:frame", frame);
    }

    fn emit_status(&self, status: &PipelineStatus) {
        let _ = self.app.emit("st:status", status);
    }

    fn emit_config(&self, config: &AppConfig) {
        let _ = self.app.emit("st:config", config);
    }

    fn update_hotkey(&self, old_key: &str, new_key: &str) -> Result<(), String> {
        use tauri_plugin_global_shortcut::GlobalShortcutExt;
        let gs = self.app.global_shortcut();
        if !old_key.trim().is_empty() {
            let _ = gs.unregister(old_key);
        }
        if new_key.trim().is_empty() {
            return Ok(());
        }
        if let Err(e) = gs.register(new_key) {
            // Roll back to previous hotkey so user doesn't lose toggle capability
            if !old_key.trim().is_empty() {
                let _ = gs.register(old_key);
            }
            return Err(format!("failed to register '{new_key}': {e}"));
        }
        logging::info(format!("hotkey updated: '{old_key}' -> '{new_key}'"));
        Ok(())
    }
}

pub(crate) fn start_loop(shared: &SharedState) {
    let (my_gen, show, hooks, status, stop_notify) = match shared.lock() {
        Ok(mut s) if !s.running => {
            s.running = true;
            s.loop_gen = s.loop_gen.wrapping_add(1);
            s.last_error = None;
            s.last_frame_sig = None;
            (
                s.loop_gen,
                s.config.overlay_enabled,
                s.hooks.clone(),
                build_status(&s),
                Arc::clone(&s.stop_notify),
            )
        }
        _ => return,
    };

    if let Some(ref h) = hooks {
        if show {
            h.show_overlay();
        }
        h.emit_status(&status);
    }

    let shared = Arc::clone(shared);
    tauri::async_runtime::spawn(async move {
        loop {
            let interval_ms = match shared.lock() {
                Ok(g) if g.running && g.loop_gen == my_gen => g.config.interval_ms.max(50),
                _ => break,
            };
            run_tick(&shared, my_gen).await;
            let still_running = shared
                .lock()
                .map(|g| g.running && g.loop_gen == my_gen)
                .unwrap_or(false);
            if !still_running {
                break;
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(interval_ms)) => {}
                _ = stop_notify.notified() => break,
            }
        }
    });
}

pub(crate) fn stop_loop(shared: &SharedState) {
    let (hooks, status, stop_notify) = match shared.lock() {
        Ok(mut s) => {
            s.running = false;
            s.loop_gen = s.loop_gen.wrapping_add(1);
            s.latest_frame = None;
            s.last_frame_sig = None;
            (s.hooks.clone(), build_status(&s), Arc::clone(&s.stop_notify))
        }
        Err(_) => return,
    };
    stop_notify.notify_waiters();
    let detached = capture::detach_session();
    tauri::async_runtime::spawn_blocking(move || {
        detached.finish();
        camera::stop_camera();
    });
    if let Some(h) = hooks {
        h.hide_overlay();
        h.emit_frame(None);
        h.emit_status(&status);
    }
}

/// Registers every IPC command (crate-internal form: commands are re-exported
/// at the crate root, so bare idents resolve to both the fn and its wrapper).
macro_rules! st_invoke_handler {
    () => {
        tauri::generate_handler![
            get_config,
            save_config,
            get_status,
            get_latest_frame,
            clear_cache,
            start_translation,
            stop_translation,
            test_translator,
            list_camera_devices,
            open_region_selector,
            close_region_selector,
            set_capture_region,
            run_diagnostics,
            get_log_tail,
            open_log_dir
        ]
    };
}

/// Same command surface for integration tests living in another crate.
#[macro_export]
macro_rules! st_invoke_handler_ext {
    () => {
        tauri::generate_handler![
            $crate::get_config,
            $crate::save_config,
            $crate::get_status,
            $crate::get_latest_frame,
            $crate::clear_cache,
            $crate::start_translation,
            $crate::stop_translation,
            $crate::test_translator,
            $crate::list_camera_devices,
            $crate::open_region_selector,
            $crate::close_region_selector,
            $crate::set_capture_region,
            $crate::run_diagnostics,
            $crate::get_log_tail,
            $crate::open_log_dir
        ]
    };
}

/// Builds the application with the shared pipeline state and every IPC command
/// registered. Integration tests reproduce this with `tauri::test::mock_builder()`
/// plus [`st_invoke_handler_ext!`].
pub fn builder<R: tauri::Runtime>(shared: SharedState) -> tauri::Builder<R> {
    tauri::Builder::<R>::new()
        .manage(shared)
        .invoke_handler(st_invoke_handler!())
}

/// Headless self-check (`screen-translate-tauri.exe --diagnose`).
/// Works even when the GUI cannot start: writes `logs/diagnostics.txt` and
/// returns 0 when every check passed.
pub fn run_cli_diagnostics() -> i32 {
    logging::install_panic_hook();
    logging::init(true);
    logging::info("cli: --diagnose");
    let cfg_path = config_store::default_config_path();
    let mut state = PipelineState::default();
    state.config = config_store::load_from(&cfg_path);
    state.config_path = Some(cfg_path);
    let shared: SharedState = Arc::new(Mutex::new(state));
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            logging::error(format!("cli: tokio runtime failed: {e}"));
            return 2;
        }
    };
    let report = rt.block_on(diagnostics::run(&shared));

    let mut text = format!(
        "ScreenTranslate diagnostics ({})\nlog: {}\n\n",
        if report.ok { "ALL OK" } else { "FAILED" },
        report.log_path
    );
    for item in &report.items {
        text.push_str(&format!(
            "[{}] {}\n    {}\n",
            if item.ok { "OK" } else { "FAIL" },
            item.name,
            item.detail
        ));
    }
    println!("{text}");

    let dir = logging::log_dir();
    let out = std::path::Path::new(&dir).join("diagnostics.txt");
    if let Err(e) = std::fs::write(&out, &text) {
        logging::error(format!("cli: cannot write {}: {e}", out.display()));
    } else {
        logging::info(format!("cli: diagnostics written to {}", out.display()));
    }
    if report.ok {
        0
    } else {
        1
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::install_panic_hook();
    let cfg_path = config_store::default_config_path();
    let initial_cfg = config_store::load_from(&cfg_path);
    logging::init(initial_cfg.debug_logging);
    logging::info(format!("ScreenTranslate {} starting", env!("CARGO_PKG_VERSION")));

    let mut state = PipelineState::default();
    state.config = initial_cfg;
    state.config_path = Some(cfg_path);
    let shared: SharedState = Arc::new(Mutex::new(state));

    let hk_state = Arc::clone(&shared);
    let exit_state = Arc::clone(&shared);
    builder::<tauri::Wry>(Arc::clone(&shared))
        .on_window_event(move |window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::CloseRequested { .. } => {
                    logging::info("main window close requested: stopping loop and destroying overlay");
                    stop_loop(&exit_state);
                    if let Some(ov) = window.app_handle().get_webview_window("overlay") {
                        let _ = ov.destroy();
                    }
                    if let Some(rs) = window.app_handle().get_webview_window("region-selector") {
                        let _ = rs.destroy();
                    }
                }
                tauri::WindowEvent::Destroyed => {
                    logging::info("main window destroyed: exiting process");
                    capture::stop_session();
                    camera::stop_camera();
                    window.app_handle().exit(0);
                }
                _ => {}
            }
        })
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |_app, shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let (running, region_key, hooks) = hk_state
                            .lock()
                            .map(|s| {
                                (
                                    s.running,
                                    s.config.hotkey_select_region.clone(),
                                    s.hooks.clone(),
                                )
                            })
                            .unwrap_or((false, String::new(), None));
                        let is_region = !region_key.trim().is_empty()
                            && region_key
                                .parse::<tauri_plugin_global_shortcut::Shortcut>()
                                .ok()
                                .as_ref()
                                == Some(shortcut);
                        if is_region {
                            if let Some(h) = hooks {
                                h.open_region_selector();
                            }
                        } else if running {
                            stop_loop(&hk_state);
                        } else {
                            start_loop(&hk_state);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            use tauri_plugin_global_shortcut::GlobalShortcutExt;
            let (key, region_key) = app
                .state::<SharedState>()
                .lock()
                .map(|s| {
                    (
                        s.config.hotkey_toggle.clone(),
                        s.config.hotkey_select_region.clone(),
                    )
                })
                .unwrap_or_else(|_| ("F8".into(), "Ctrl+Shift+S".into()));
            create_overlay(app.handle()); // must be created off the command thread (Windows deadlock)
            let overlay_ok = app.get_webview_window("overlay").is_some();
            logging::info(format!("overlay window created: {overlay_ok}"));
            if let Ok(mut s) = app.state::<SharedState>().lock() {
                s.hooks = Some(Arc::new(TauriHooks {
                    app: app.handle().clone(),
                    last_overlay_rect: Mutex::new(None),
                }));
            }
            if !key.trim().is_empty() {
                match app.global_shortcut().register(key.as_str()) {
                    Ok(()) => logging::info(format!("hotkey registered: {key}")),
                    Err(e) => logging::warn(format!("hotkey '{key}' registration failed: {e}")),
                }
            }
            if !region_key.trim().is_empty() && region_key != key {
                match app.global_shortcut().register(region_key.as_str()) {
                    Ok(()) => logging::info(format!("region hotkey registered: {region_key}")),
                    Err(e) => {
                        logging::warn(format!("region hotkey '{region_key}' registration failed: {e}"))
                    }
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
