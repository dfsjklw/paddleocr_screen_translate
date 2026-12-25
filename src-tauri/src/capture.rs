/// Screen capture with persistent free-threaded WGC, automatic fallback, and
/// proper strategy ordering per Windows build.
///
/// Windows Graphics Capture (WGC) is preferred on Windows 11, where hiding the
/// yellow capture border (`IsBorderRequired = false`) is supported. On Windows
/// 10 (build < 22000), toggling the border fails on every frame, so automatic
/// mode prefers GDI BitBlt first for primary-screen capture and
/// WGC(with border) first for explicit single-window capture.
///
///   Auto, Win11:    WGC(no-border) -> GDI BitBlt -> WGC(border)
///   Auto, Win10:    GDI BitBlt     -> WGC(border) -> WGC(no-border)
///   Window, Win11:  WGC(no-border) -> WGC(border) -> GDI BitBlt
///   Window, Win10:  WGC(border)    -> GDI BitBlt  -> WGC(no-border)
use std::sync::Arc;

use crate::models::CaptureRegion;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    WgcNoBorder = 0,
    Gdi = 1,
    WgcWithBorder = 2,
}

impl Strategy {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Strategy::WgcNoBorder),
            1 => Some(Strategy::Gdi),
            2 => Some(Strategy::WgcWithBorder),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Strategy::WgcNoBorder => "WGC(no-border)",
            Strategy::Gdi => "GDI BitBlt",
            Strategy::WgcWithBorder => "WGC(border)",
        }
    }
}

/// Output of a single screen/window capture.
#[derive(Debug, Clone)]
pub struct CaptureOutput {
    pub width: u32,
    pub height: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub bgr: Arc<Vec<u8>>,
    pub seq: u64,
    pub from_cache: bool,
}

/// Returns the ordered capture strategy list.
///
/// `preferred` may be `"auto"`, `"wgc"` / `"wgc_noborder"`, `"gdi"`, or
/// `"wgc_border"` / `"border"`. When an explicit strategy is requested it is
/// returned alone (no silent fallback to a different backend).
pub fn strategy_order(auto: bool, wgc_first: bool, preferred: &str) -> Vec<Strategy> {
    match preferred.trim().to_ascii_lowercase().as_str() {
        "gdi" => vec![Strategy::Gdi],
        "wgc" | "wgc_noborder" => vec![Strategy::WgcNoBorder],
        "border" | "wgc_border" => vec![Strategy::WgcWithBorder],
        _ => match (auto, wgc_first) {
            (true, true) => vec![Strategy::WgcNoBorder, Strategy::Gdi, Strategy::WgcWithBorder],
            (true, false) => vec![Strategy::Gdi, Strategy::WgcWithBorder, Strategy::WgcNoBorder],
            (false, true) => vec![Strategy::WgcNoBorder, Strategy::WgcWithBorder, Strategy::Gdi],
            (false, false) => vec![Strategy::WgcWithBorder, Strategy::Gdi, Strategy::WgcNoBorder],
        },
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
    use windows_capture::frame::Frame;
    use windows_capture::graphics_capture_api::InternalCaptureControl;
    use windows_capture::monitor::Monitor;
    use windows_capture::settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    };
    use windows_capture::window::Window;

    /// First frame timeout for a brand-new WGC session.
    const FRAME_TIMEOUT: Duration = Duration::from_secs(2);
    /// Subsequent frame wait timeout (static / occluded windows reuse cache).
    const FRESH_FRAME_TIMEOUT: Duration = Duration::from_millis(50);
    /// Throttle idle background copies so a 60fps game doesn't copy every frame.
    const CACHE_REFRESH_INTERVAL: Duration = Duration::from_millis(250);

    /// Remembered working strategy (0xFF = unknown).
    static STRATEGY: AtomicU8 = AtomicU8::new(0xFF);
    static LAST_KEY: Mutex<Option<(bool, String, String)>> = Mutex::new(None);

    struct FrameSlot {
        latest: Option<(u32, u32, Arc<Vec<u8>>)>,
        seq: u64,
        last_delivered_seq: u64,
        last_copied_at: Option<Instant>,
        frame_requested: bool,
        closed: bool,
    }

    type SharedSlot = Arc<(Mutex<FrameSlot>, Condvar)>;

    struct PersistentHandler {
        slot: SharedSlot,
    }

    impl GraphicsCaptureApiHandler for PersistentHandler {
        type Flags = SharedSlot;
        type Error = Box<dyn std::error::Error + Send + Sync>;

        fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
            Ok(Self { slot: ctx.flags })
        }

        fn on_frame_arrived(
            &mut self,
            frame: &mut Frame,
            _capture_control: InternalCaptureControl,
        ) -> Result<(), Self::Error> {
            let now = Instant::now();
            let should_copy = {
                let (lock, _) = &*self.slot;
                let g = match lock.lock() {
                    Ok(g) => g,
                    Err(_) => return Ok(()),
                };
                if g.closed {
                    return Ok(());
                }
                let stale = g
                    .last_copied_at
                    .map(|t| now.duration_since(t) >= CACHE_REFRESH_INTERVAL)
                    .unwrap_or(true);
                g.frame_requested || stale
            };
            if !should_copy {
                return Ok(());
            }

            let width = frame.width();
            let height = frame.height();
            let mut buffer = frame.buffer()?;
            let bgra = buffer.as_nopadding_buffer()?;
            let n = (width as usize) * (height as usize);
            if bgra.len() < n * 4 {
                return Ok(());
            }
            let mut bgr = Vec::with_capacity(n * 3);
            for c in bgra.chunks_exact(4).take(n) {
                bgr.push(c[0]);
                bgr.push(c[1]);
                bgr.push(c[2]);
            }

            let (lock, cvar) = &*self.slot;
            if let Ok(mut g) = lock.lock() {
                g.latest = Some((width, height, Arc::new(bgr)));
                g.seq = g.seq.wrapping_add(1);
                g.last_copied_at = Some(now);
                g.frame_requested = false;
                cvar.notify_all();
            }
            Ok(())
        }

        fn on_closed(&mut self) -> Result<(), Self::Error> {
            let (lock, cvar) = &*self.slot;
            if let Ok(mut g) = lock.lock() {
                g.closed = true;
                cvar.notify_all();
            }
            Ok(())
        }
    }

    struct PersistentWgc {
        target: String,
        strategy: Strategy,
        captured_window: Option<Window>,
        slot: SharedSlot,
        control: Option<CaptureControl<PersistentHandler, Box<dyn std::error::Error + Send + Sync>>>,
    }

    impl PersistentWgc {
        fn stop(&mut self) {
            {
                let (lock, cvar) = &*self.slot;
                if let Ok(mut g) = lock.lock() {
                    g.closed = true;
                    cvar.notify_all();
                }
            }
            if let Some(ctrl) = self.control.take() {
                let _ = ctrl.stop();
            }
        }
    }

    fn session_store() -> &'static Mutex<Option<PersistentWgc>> {
        static STORE: OnceLock<Mutex<Option<PersistentWgc>>> = OnceLock::new();
        STORE.get_or_init(|| Mutex::new(None))
    }

    /// Detached WGC session handle so callers can remove the session from the
    /// global store synchronously (preventing Stop -> Start races) and join its
    /// background thread off the UI/shortcut thread.
    pub struct StoppedSession {
        inner: Option<PersistentWgc>,
    }

    impl StoppedSession {
        pub fn finish(mut self) {
            if let Some(mut s) = self.inner.take() {
                crate::logging::debug("capture: stopping persistent WGC session");
                s.stop();
            }
        }
    }

    /// Atomically detaches the current session from the store and wakes any
    /// waiting capture thread without blocking on thread join.
    pub fn detach_session() -> StoppedSession {
        let old = session_store().lock().ok().and_then(|mut g| g.take());
        if let Some(ref s) = old {
            let (lock, cvar) = &*s.slot;
            if let Ok(mut g) = lock.lock() {
                g.closed = true;
                cvar.notify_all();
            }
        }
        StoppedSession { inner: old }
    }

    pub fn stop_session() {
        detach_session().finish();
    }

    fn window_origin_for(captured_window: Option<Window>, captured_w: u32) -> (i32, i32) {
        if let Some(w) = captured_window {
            if let Ok(rect) = w.rect() {
                let win_w = rect.right - rect.left;
                let border_x = ((win_w - captured_w as i32) / 2).max(0);
                return (rect.left + border_x, rect.top);
            }
        }
        (0, 0)
    }

    fn wgc_capture(
        target: &str,
        strategy: Strategy,
        cursor: CursorCaptureSettings,
        border: DrawBorderSettings,
    ) -> Result<CaptureOutput, String> {
        let auto = target.trim().is_empty() || target.starts_with("自动");
        let mut is_new = false;
        let mut old_session: Option<PersistentWgc> = None;

        let (slot, captured_window): (SharedSlot, Option<Window>) = {
            let mut store = session_store()
                .lock()
                .map_err(|_| "WGC session store poisoned".to_string())?;
            let reusable = store.as_ref().is_some_and(|s| {
                let alive = s.control.as_ref().is_some_and(|c| !c.is_finished());
                let closed = s.slot.0.lock().map(|g| g.closed).unwrap_or(true);
                alive && !closed && s.target == target && s.strategy == strategy
            });
            if !reusable {
                old_session = store.take();
                let new_slot: SharedSlot = Arc::new((
                    Mutex::new(FrameSlot {
                        latest: None,
                        seq: 0,
                        last_delivered_seq: 0,
                        last_copied_at: None,
                        frame_requested: true,
                        closed: false,
                    }),
                    Condvar::new(),
                ));
                crate::logging::debug(format!(
                    "capture: starting persistent WGC target={target:?} auto={auto} border={border:?}"
                ));
                let (ctrl, cap_win) = if auto {
                    let m = Monitor::primary().map_err(|e| {
                        crate::logging::error(format!("capture: primary monitor failed: {e}"));
                        format!("primary monitor: {e}")
                    })?;
                    let settings = Settings::new(
                        m,
                        cursor,
                        border,
                        SecondaryWindowSettings::Default,
                        MinimumUpdateIntervalSettings::Default,
                        DirtyRegionSettings::Default,
                        ColorFormat::Bgra8,
                        Arc::clone(&new_slot),
                    );
                    let c = PersistentHandler::start_free_threaded(settings)
                        .map_err(|e| format!("WGC start error: {e}"))?;
                    (c, None)
                } else {
                    let w = Window::from_contains_name(target).map_err(|e| {
                        crate::logging::error(format!("capture: window '{target}' not found: {e}"));
                        format!("window '{target}': {e}")
                    })?;
                    let settings = Settings::new(
                        w,
                        cursor,
                        border,
                        SecondaryWindowSettings::Default,
                        MinimumUpdateIntervalSettings::Default,
                        DirtyRegionSettings::Default,
                        ColorFormat::Bgra8,
                        Arc::clone(&new_slot),
                    );
                    let c = PersistentHandler::start_free_threaded(settings)
                        .map_err(|e| format!("WGC start error: {e}"))?;
                    (c, Some(w))
                };
                *store = Some(PersistentWgc {
                    target: target.to_string(),
                    strategy,
                    captured_window: cap_win,
                    slot: Arc::clone(&new_slot),
                    control: Some(ctrl),
                });
                is_new = true;
                (new_slot, cap_win)
            } else {
                let s = store.as_ref().unwrap();
                (Arc::clone(&s.slot), s.captured_window)
            }
        };

        // Release store mutex before stopping the previous session so UI/shortcut
        // threads never deadlock behind a thread join.
        if let Some(mut old) = old_session {
            old.stop();
        }

        let timeout = if is_new {
            FRAME_TIMEOUT
        } else {
            FRESH_FRAME_TIMEOUT
        };

        let (frame_data, seq, from_cache, target_closed) = {
            let (lock, cvar) = &*slot;
            let mut g = lock
                .lock()
                .map_err(|_| "WGC frame slot poisoned".to_string())?;
            if g.seq > g.last_delivered_seq && g.latest.is_some() {
                g.last_delivered_seq = g.seq;
                (g.latest.clone(), g.seq, false, false)
            } else {
                let start_seq = g.seq;
                g.frame_requested = true;
                let deadline = Instant::now() + timeout;
                while g.seq == start_seq && !g.closed {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    let (ng, _res) = cvar
                        .wait_timeout(g, remaining)
                        .map_err(|_| "WGC condvar wait failed".to_string())?;
                    g = ng;
                }
                g.frame_requested = false;
                if g.closed && g.seq == start_seq {
                    (None, g.seq, false, true)
                } else {
                    let cached = g.seq == start_seq;
                    g.last_delivered_seq = g.seq;
                    (g.latest.clone(), g.seq, cached, false)
                }
            }
        };

        if target_closed {
            stop_session();
            return Err("WGC capture target closed".into());
        }

        let Some((width, height, bgr)) = frame_data else {
            stop_session();
            return Err("WGC first-frame timeout".into());
        };
        let (origin_x, origin_y) = if auto {
            (0, 0)
        } else {
            window_origin_for(captured_window, width)
        };
        Ok(CaptureOutput {
            width,
            height,
            origin_x,
            origin_y,
            bgr,
            seq,
            from_cache,
        })
    }

    /// True when a frame is (almost) completely black. GDI BitBlt cannot read
    /// hardware-composited surfaces (fullscreen-exclusive games, some HDR /
    /// protected video), which shows up as an all-black image; in that case the
    /// caller should fall through to the next strategy.
    fn is_blank(bgr: &[u8]) -> bool {
        let step = (bgr.len() / 3 / 4096).max(1);
        let mut max = 0u8;
        for px in bgr.chunks_exact(3).step_by(step) {
            let v = px[0].max(px[1]).max(px[2]);
            if v > max {
                max = v;
                if max > 12 {
                    return false;
                }
            }
        }
        true
    }

    /// GDI BitBlt of the primary screen. Works on every Windows version and in
    /// sessions where WGC is unavailable; cannot target a single window.
    fn gdi_capture() -> Result<CaptureOutput, String> {
        use windows::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits,
            GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SRCCOPY,
        };
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

        unsafe {
            let w = GetSystemMetrics(SM_CXSCREEN);
            let h = GetSystemMetrics(SM_CYSCREEN);
            if w <= 0 || h <= 0 {
                return Err(format!("GDI: invalid screen metrics {w}x{h}"));
            }
            let hdc_screen = GetDC(None);
            if hdc_screen.is_invalid() {
                return Err("GDI: GetDC(NULL) failed".into());
            }
            let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
            let hbmp = if hdc_mem.is_invalid() {
                None
            } else {
                let bmp = CreateCompatibleBitmap(hdc_screen, w, h);
                if bmp.is_invalid() {
                    None
                } else {
                    Some(bmp)
                }
            };
            let hbmp = match hbmp {
                Some(b) => b,
                None => {
                    if !hdc_mem.is_invalid() {
                        let _ = DeleteDC(hdc_mem);
                    }
                    let _ = ReleaseDC(None, hdc_screen);
                    return Err("GDI: CreateCompatibleDC/Bitmap failed".into());
                }
            };

            let old = SelectObject(hdc_mem, hbmp.into());
            let blt = BitBlt(hdc_mem, 0, 0, w, h, Some(hdc_screen), 0, 0, SRCCOPY);
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0, // BI_RGB
                ..Default::default()
            };
            let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
            let lines = GetDIBits(
                hdc_mem,
                hbmp,
                0,
                h as u32,
                Some(bgra.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );

            SelectObject(hdc_mem, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);

            if let Err(e) = blt {
                return Err(format!("GDI: BitBlt failed: {e}"));
            }
            if lines != h {
                return Err(format!("GDI: GetDIBits copied {lines}/{h} lines"));
            }

            let n = (w as usize) * (h as usize);
            let mut bgr = Vec::with_capacity(n * 3);
            for c in bgra.chunks_exact(4).take(n) {
                bgr.push(c[0]);
                bgr.push(c[1]);
                bgr.push(c[2]);
            }
            if is_blank(&bgr) {
                crate::logging::warn(
                    "capture: GDI frame is entirely black (hardware-composited or protected surface?)",
                );
                return Err("GDI returned an all-black frame".into());
            }
            Ok(CaptureOutput {
                width: w as u32,
                height: h as u32,
                origin_x: 0,
                origin_y: 0,
                bgr: Arc::new(bgr),
                seq: 0,
                from_cache: false,
            })
        }
    }

    fn try_strategy(
        strategy: Strategy,
        target: &str,
        auto: bool,
    ) -> Result<CaptureOutput, String> {
        match strategy {
            Strategy::WgcNoBorder => wgc_capture(
                target,
                strategy,
                CursorCaptureSettings::WithoutCursor,
                DrawBorderSettings::WithoutBorder,
            ),
            Strategy::WgcWithBorder => wgc_capture(
                target,
                strategy,
                CursorCaptureSettings::WithCursor,
                DrawBorderSettings::WithBorder,
            ),
            Strategy::Gdi => {
                if !auto {
                    crate::logging::warn(format!(
                        "capture: GDI fallback cannot target window '{target}', capturing the primary screen instead"
                    ));
                }
                gdi_capture()
            }
        }
    }

    pub fn capture_frame(target: &str, preferred_backend: &str) -> Result<CaptureOutput, String> {
        let auto = target.trim().is_empty() || target.starts_with("自动");
        let wgc_first = crate::logging::supports_wgc_border_toggle();

        let env_override = std::env::var("ST_CAPTURE").ok();
        let effective_pref = env_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(preferred_backend);

        let key = (
            auto,
            target.trim().to_string(),
            effective_pref.trim().to_ascii_lowercase(),
        );
        let key_changed = match LAST_KEY.lock() {
            Ok(mut g) => {
                let changed = g.as_ref() != Some(&key);
                if changed {
                    *g = Some(key.clone());
                }
                changed
            }
            Err(_) => false,
        };
        if key_changed {
            STRATEGY.store(0xFF, Ordering::Relaxed);
            if effective_pref.eq_ignore_ascii_case("auto") && !wgc_first {
                crate::logging::info(format!(
                    "capture: {} does not support hiding the WGC border, preferring {}",
                    crate::logging::os_version(),
                    if auto { "GDI" } else { "WGC(border)" }
                ));
            }
        }

        let base_order = strategy_order(auto, wgc_first, effective_pref);
        let mut order: Vec<Strategy> = Vec::with_capacity(base_order.len());
        if base_order.len() > 1 {
            if let Some(s) = Strategy::from_u8(STRATEGY.load(Ordering::Relaxed)) {
                if base_order.contains(&s) {
                    order.push(s);
                }
            }
        }
        for s in base_order {
            if !order.contains(&s) {
                order.push(s);
            }
        }

        let mut errors = Vec::new();
        for strategy in order {
            let t = Instant::now();
            match try_strategy(strategy, target, auto) {
                Ok(out) => {
                    let prev = STRATEGY.swap(strategy as u8, Ordering::Relaxed);
                    if prev != strategy as u8 {
                        crate::logging::info(format!(
                            "capture: using strategy {} ({}x{} origin=({},{}), {} bytes, {:.0}ms)",
                            strategy.name(),
                            out.width,
                            out.height,
                            out.origin_x,
                            out.origin_y,
                            out.bgr.len(),
                            t.elapsed().as_secs_f64() * 1000.0
                        ));
                    }
                    return Ok(out);
                }
                Err(e) => {
                    crate::logging::warn(format!(
                        "capture: strategy {} failed: {e}",
                        strategy.name()
                    ));
                    errors.push(format!("{}: {e}", strategy.name()));
                }
            }
        }
        let msg = format!("all capture strategies failed -> {}", errors.join(" | "));
        crate::logging::error(format!("capture: {msg}"));
        Err(msg)
    }

    pub fn capture_bgr(target: &str) -> Result<(u32, u32, Vec<u8>), String> {
        let out = capture_frame(target, "auto")?;
        Ok((out.width, out.height, (*out.bgr).clone()))
    }

    /// Strategy currently in use (for the diagnostics report).
    pub fn active_strategy() -> &'static str {
        Strategy::from_u8(STRATEGY.load(Ordering::Relaxed))
            .map(|s| s.name())
            .unwrap_or("未确定（首次截屏时自动选择）")
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::*;

    pub fn capture_frame(_target: &str, _preferred_backend: &str) -> Result<CaptureOutput, String> {
        Err("screen capture is only available on Windows".into())
    }

    pub fn capture_bgr(_target: &str) -> Result<(u32, u32, Vec<u8>), String> {
        Err("screen capture is only available on Windows".into())
    }

    pub struct StoppedSession;

    impl StoppedSession {
        pub fn finish(self) {}
    }

    pub fn detach_session() -> StoppedSession {
        StoppedSession
    }

    pub fn stop_session() {}

    pub fn active_strategy() -> &'static str {
        "n/a"
    }
}

pub use imp::{active_strategy, capture_bgr, capture_frame, detach_session, stop_session, StoppedSession};

/// Crops a captured frame to the intersection with a screen-space `CaptureRegion`.
pub fn crop_bgr(cap: &CaptureOutput, region: CaptureRegion) -> Result<CaptureOutput, String> {
    let cx1 = cap.origin_x;
    let cy1 = cap.origin_y;
    let cx2 = cx1.saturating_add(cap.width as i32);
    let cy2 = cy1.saturating_add(cap.height as i32);

    let rx1 = region.x;
    let ry1 = region.y;
    let rx2 = rx1.saturating_add(region.width as i32);
    let ry2 = ry1.saturating_add(region.height as i32);

    let ix1 = cx1.max(rx1);
    let iy1 = cy1.max(ry1);
    let ix2 = cx2.min(rx2);
    let iy2 = cy2.min(ry2);

    if ix2 - ix1 < 8 || iy2 - iy1 < 8 {
        return Err("capture region is outside captured frame".into());
    }

    let out_w = (ix2 - ix1) as u32;
    let out_h = (iy2 - iy1) as u32;
    let src_x = (ix1 - cx1) as usize;
    let src_y = (iy1 - cy1) as usize;
    let src_stride = (cap.width as usize) * 3;
    let row_bytes = (out_w as usize) * 3;

    let mut cropped = Vec::with_capacity(row_bytes * out_h as usize);
    for row in 0..out_h as usize {
        let start = (src_y + row) * src_stride + src_x * 3;
        let end = start + row_bytes;
        if end > cap.bgr.len() {
            return Err("capture buffer smaller than dimensions".into());
        }
        cropped.extend_from_slice(&cap.bgr[start..end]);
    }

    Ok(CaptureOutput {
        width: out_w,
        height: out_h,
        origin_x: ix1,
        origin_y: iy1,
        bgr: Arc::new(cropped),
        seq: cap.seq,
        from_cache: cap.from_cache,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_bgr_extracts_exact_subregion_and_clamps_bounds() {
        let w = 20u32;
        let h = 20u32;
        let mut bgr = vec![0u8; (w * h * 3) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 3) as usize;
                bgr[i] = x as u8;
                bgr[i + 1] = y as u8;
                bgr[i + 2] = 77;
            }
        }
        let cap = CaptureOutput {
            width: w,
            height: h,
            origin_x: 10,
            origin_y: 10,
            bgr: Arc::new(bgr),
            seq: 5,
            from_cache: false,
        };
        // Region overlaps [15..35, 12..25] -> clamped to [15..30, 12..25] = 15x13
        let out = crop_bgr(
            &cap,
            CaptureRegion {
                x: 15,
                y: 12,
                width: 20,
                height: 13,
            },
        )
        .expect("crop");
        assert_eq!((out.origin_x, out.origin_y, out.width, out.height), (15, 12, 15, 13));
        assert_eq!(out.bgr[0], 5); // x = 15 - 10
        assert_eq!(out.bgr[1], 2); // y = 12 - 10
        assert_eq!(out.bgr[2], 77);
        assert_eq!(out.seq, 5);

        // Disjoint region fails cleanly
        assert!(crop_bgr(
            &cap,
            CaptureRegion {
                x: 500,
                y: 500,
                width: 100,
                height: 100
            }
        )
        .is_err());
    }

    #[test]
    fn strategy_order_respects_os_and_target() {
        assert_eq!(
            strategy_order(true, true, "auto"),
            vec![Strategy::WgcNoBorder, Strategy::Gdi, Strategy::WgcWithBorder]
        );
        assert_eq!(
            strategy_order(true, false, "auto"),
            vec![Strategy::Gdi, Strategy::WgcWithBorder, Strategy::WgcNoBorder]
        );
        assert_eq!(
            strategy_order(false, true, "auto"),
            vec![Strategy::WgcNoBorder, Strategy::WgcWithBorder, Strategy::Gdi]
        );
        assert_eq!(
            strategy_order(false, false, "auto"),
            vec![Strategy::WgcWithBorder, Strategy::Gdi, Strategy::WgcNoBorder]
        );
        assert_eq!(strategy_order(true, true, "gdi"), vec![Strategy::Gdi]);
        assert_eq!(strategy_order(true, false, "wgc"), vec![Strategy::WgcNoBorder]);
        assert_eq!(strategy_order(true, false, "wgc_border"), vec![Strategy::WgcWithBorder]);
        assert_eq!(strategy_order(true, false, "border"), vec![Strategy::WgcWithBorder]);
    }
}
