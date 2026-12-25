//! Configuration persistence (`config.json`).
//!
//! Search order for the config file path:
//!   1. `$ST_CONFIG_PATH`
//!   2. `<exe dir>/config.json` (when the directory is writable)
//!   3. `%APPDATA%/ScreenTranslate/config.json`
//!   4. `%TEMP%/screentranslate-config.json`
use std::fs;
use std::path::{Path, PathBuf};

use crate::logging;
use crate::models::AppConfig;

fn is_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() && fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".st_write_probe_{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn default_config_path() -> PathBuf {
    if let Ok(p) = std::env::var("ST_CONFIG_PATH") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if is_dir_writable(dir) {
                return dir.join("config.json");
            }
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata)
                .join("ScreenTranslate")
                .join("config.json");
        }
    }
    std::env::temp_dir().join("screentranslate-config.json")
}

pub fn load_from(path: &Path) -> AppConfig {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return AppConfig::default();
        }
        Err(e) => {
            logging::warn(format!(
                "config: failed to read {}: {e}; using defaults",
                path.display()
            ));
            return AppConfig::default();
        }
    };
    match serde_json::from_str::<AppConfig>(&content) {
        Ok(cfg) => {
            logging::info(format!("config: loaded from {}", path.display()));
            cfg.sanitized()
        }
        Err(e) => {
            logging::warn(format!(
                "config: failed to parse {}: {e}; using defaults",
                path.display()
            ));
            AppConfig::default()
        }
    }
}

pub fn save_to(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create config dir {}: {e}", parent.display()))?;
        }
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("serialize config: {e}"))?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    if fs::write(&tmp, &json).is_ok() {
        if fs::rename(&tmp, path).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
    }
    // Fallback for filesystems where rename over an existing file fails
    fs::write(path, &json).map_err(|e| format!("write config {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_store_roundtrip() {
        let dir = std::env::temp_dir().join(format!("st_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");

        // Missing file -> defaults
        let loaded = load_from(&path);
        assert_eq!(loaded.capture_backend, "auto");
        assert_eq!(loaded.model_name, "nllb-600m-en-zh");
        assert!(loaded.skip_unchanged_frames);

        // Save + reload
        let mut cfg = AppConfig::default();
        cfg.interval_ms = 750;
        cfg.model_name = "gpt-4o-mini".into();
        cfg.skip_unchanged_frames = false;
        cfg.hotkey_toggle = "F9".into();
        save_to(&path, &cfg).expect("save_to");

        let reloaded = load_from(&path);
        assert_eq!(reloaded.interval_ms, 750);
        assert_eq!(reloaded.model_name, "gpt-4o-mini");
        assert!(!reloaded.skip_unchanged_frames);
        assert_eq!(reloaded.hotkey_toggle, "F9");

        // Overwrite existing file atomically
        cfg.interval_ms = 320;
        save_to(&path, &cfg).expect("overwrite");
        assert_eq!(load_from(&path).interval_ms, 320);

        // Corrupt file -> defaults (no panic)
        fs::write(&path, "{not valid json").expect("write corrupt");
        assert_eq!(load_from(&path).interval_ms, AppConfig::default().interval_ms);

        let _ = fs::remove_dir_all(&dir);
    }
}
