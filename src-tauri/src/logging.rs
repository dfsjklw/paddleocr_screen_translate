//! Lightweight file logger used to diagnose problems on other machines.
//!
//! Log file location (first writable one wins):
//!   1. `$ST_LOG_DIR`
//!   2. `<exe dir>/logs/screentranslate.log`
//!   3. `%TEMP%/screentranslate-logs/screentranslate.log`
//!
//! Debug level is enabled by the UI toggle (`debug_logging`), by `$ST_DEBUG=1`
//! or by the `ST_DEBUG=1` environment variable at startup.
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const LEVEL_ERROR: u8 = 0;
pub const LEVEL_WARN: u8 = 1;
pub const LEVEL_INFO: u8 = 2;
pub const LEVEL_DEBUG: u8 = 3;

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

struct Logger {
    path: PathBuf,
    file: Mutex<Option<File>>,
    level: AtomicU8,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

fn logger() -> &'static Logger {
    LOGGER.get_or_init(|| {
        let mut last_err = String::new();
        for dir in candidate_log_dirs() {
            let path = dir.join("screentranslate.log");
            if fs::create_dir_all(&dir).is_err() {
                last_err = format!("cannot create {}", dir.display());
                continue;
            }
            rotate_if_needed(&path);
            match OpenOptions::new().create(true).append(true).open(&path) {
                Ok(file) => {
                    return Logger {
                        path,
                        file: Mutex::new(Some(file)),
                        level: AtomicU8::new(LEVEL_INFO),
                    }
                }
                Err(e) => last_err = format!("{}: {e}", path.display()),
            }
        }
        // nothing writable: keep running with console-only logging
        eprintln!("[screentranslate] log file unavailable ({last_err}); console logging only");
        Logger {
            path: PathBuf::from("<console>"),
            file: Mutex::new(None),
            level: AtomicU8::new(LEVEL_INFO),
        }
    })
}

/// Log directories in priority order: `$ST_LOG_DIR`, `<exe>/logs`, `%TEMP%`.
fn candidate_log_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(d) = std::env::var("ST_LOG_DIR") {
        v.push(PathBuf::from(d));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("logs"))) {
        v.push(d);
    }
    v.push(std::env::temp_dir().join("screentranslate-logs"));
    v
}

fn rotate_if_needed(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::rename(path, path.with_extension("log.1"));
        }
    }
}

fn level_name(level: u8) -> &'static str {
    match level {
        LEVEL_ERROR => "ERROR",
        LEVEL_WARN => "WARN",
        LEVEL_INFO => "INFO",
        _ => "DEBUG",
    }
}

/// `YYYY-MM-DD HH:MM:SS.mmm` in local time (UTC offset from `TZ` is not
/// available without extra crates, so we log UTC and say so in the header).
fn timestamp() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as i64;
    let millis = now.subsec_millis();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (y, mo, d) = civil_from_days(days);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}.{millis:03}")
}

/// Howard Hinnant's days-from-civil inverse.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Opens the log file and writes a session header. Safe to call multiple times.
pub fn init(debug: bool) {
    let l = logger();
    let env_debug = std::env::var("ST_DEBUG").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false);
    l.level.store(if debug || env_debug { LEVEL_DEBUG } else { LEVEL_INFO }, Ordering::Relaxed);
    log(
        LEVEL_INFO,
        &format!(
            "=== session start | log={} | debug={} | exe={} | cwd={} | os={} ===",
            l.path.display(),
            is_debug(),
            std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "?".into()),
            std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| "?".into()),
            os_version()
        ),
    );
}

pub fn set_debug(debug: bool) {
    logger().level.store(if debug { LEVEL_DEBUG } else { LEVEL_INFO }, Ordering::Relaxed);
    log(LEVEL_INFO, &format!("debug logging {}", if debug { "ENABLED" } else { "disabled" }));
}

pub fn is_debug() -> bool {
    logger().level.load(Ordering::Relaxed) >= LEVEL_DEBUG
}

pub fn log(level: u8, msg: &str) {
    let l = logger();
    if level > l.level.load(Ordering::Relaxed) {
        return;
    }
    let line = format!("{} [{}] {}\n", timestamp(), level_name(level), msg);
    if let Ok(mut guard) = l.file.lock() {
        if let Some(f) = guard.as_mut() {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
    }
    // Console output is useful when started from a terminal / script.
    if level <= LEVEL_WARN || is_debug() {
        eprint!("{line}");
    }
}

pub fn error(msg: impl AsRef<str>) {
    log(LEVEL_ERROR, msg.as_ref());
}

pub fn warn(msg: impl AsRef<str>) {
    log(LEVEL_WARN, msg.as_ref());
}

pub fn info(msg: impl AsRef<str>) {
    log(LEVEL_INFO, msg.as_ref());
}

pub fn debug(msg: impl AsRef<str>) {
    log(LEVEL_DEBUG, msg.as_ref());
}

/// Real Windows version via `RtlGetVersion` (no manifest spoofing, no console
/// encoding issues): returns `(major, minor, build)`.
#[cfg(target_os = "windows")]
fn rtl_version() -> Option<(u32, u32, u32)> {
    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
    }
    unsafe {
        let mut info: OsVersionInfoW = std::mem::zeroed();
        info.dw_os_version_info_size = std::mem::size_of::<OsVersionInfoW>() as u32;
        if RtlGetVersion(&mut info) == 0 {
            Some((info.dw_major_version, info.dw_minor_version, info.dw_build_number))
        } else {
            None
        }
    }
}

/// Windows build number (0 when unknown).
pub fn os_build() -> u32 {
    #[cfg(target_os = "windows")]
    {
        rtl_version().map(|v| v.2).unwrap_or(0)
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

/// WGC can only hide the capture border (`IsBorderRequired`) on Windows 11.
pub fn supports_wgc_border_toggle() -> bool {
    os_build() >= 22_000
}

/// e.g. "Windows 10 21H2 (10.0.19044)".
pub fn os_version() -> String {
    #[cfg(target_os = "windows")]
    {
        if let Some((major, minor, build)) = rtl_version() {
            let name = if build >= 22_000 {
                "Windows 11"
            } else if build >= 19_041 {
                match build {
                    19_041 => "Windows 10 2004",
                    19_042 => "Windows 10 20H2",
                    19_043 => "Windows 10 21H1",
                    19_044 => "Windows 10 21H2",
                    19_045 => "Windows 10 22H2",
                    _ => "Windows 10",
                }
            } else if build >= 17_763 {
                "Windows 10 1809+"
            } else {
                "Windows (pre-1809)"
            };
            return format!("{name} ({major}.{minor}.{build})");
        }
    }
    format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH)
}

pub fn log_path() -> String {
    logger().path.display().to_string()
}

pub fn log_dir() -> String {
    logger()
        .path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

/// Last `lines` lines of a log file (newest last), safe when seeking into the
/// middle of a multi-byte UTF-8 sequence.
pub fn tail_file(path: &Path, lines: usize) -> String {
    let Ok(mut f) = File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let read_from = len.saturating_sub(256 * 1024);
    let _ = f.seek(SeekFrom::Start(read_from));
    let mut bytes = Vec::new();
    let _ = f.read_to_end(&mut bytes);
    let slice = if read_from > 0 {
        match bytes.iter().position(|&b| b == b'\n') {
            Some(pos) => &bytes[pos + 1..],
            None => &bytes[..],
        }
    } else {
        &bytes[..]
    };
    let buf = String::from_utf8_lossy(slice);
    let all: Vec<&str> = buf.lines().collect();
    let start = all.len().saturating_sub(lines);
    all[start..].join("\n")
}

/// Last `lines` lines of the current log file (newest last).
pub fn tail(lines: usize) -> String {
    tail_file(&logger().path, lines)
}

/// Installs a panic hook so crashes on a remote machine end up in the log.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "<non-string panic>".into());
        error(format!("PANIC at {location}: {payload}"));
        default(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_handles_large_utf8_log_safely() {
        let path = std::env::temp_dir().join(format!("st_log_tail_test_{}.log", std::process::id()));
        let mut content = String::new();
        // Push past 300 KiB with 3-byte Chinese characters so seeking len - 256 KiB lands mid-char
        for i in 0..4000 {
            content.push_str(&format!("2026-12-25 12:00:00.000 [INFO] 第{i}行中文日志内容测试数据用来验证截断安全性\n"));
        }
        assert!(content.len() > 300 * 1024);
        fs::write(&path, &content).expect("write log");

        let out = tail_file(&path, 5);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 5, "expected 5 tail lines, got {}", lines.len());
        assert!(lines[0].contains("第3995行"), "unexpected first line: {}", lines[0]);
        assert!(lines[4].contains("第3999行"), "unexpected last line: {}", lines[4]);
        assert!(!out.contains('\u{fffd}'), "unexpected replacement char in tail output");

        let _ = fs::remove_file(&path);
    }
}
