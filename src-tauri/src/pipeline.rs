use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use futures::StreamExt;
use tokio::sync::Notify;

use crate::models::{AppConfig, FrameResult, OcrItem, PipelineStatus, PipelineTiming};
use crate::ocr::{group_translation_items, should_translate_text};
use crate::ocr_engine::OcrEngine;
use crate::translator::OpenAiTranslator;

pub const MAX_CACHE_ENTRIES: usize = 4096;

/// GUI/platform hooks injected by the Tauri layer so the pipeline and commands
/// stay decoupled from concrete runtime types.
pub trait RuntimeHooks: Send + Sync {
    fn show_overlay(&self);
    fn hide_overlay(&self);
    fn position_overlay(&self, x: i32, y: i32, w: u32, h: u32);
    fn open_region_selector(&self);
    fn close_region_selector(&self);
    fn emit_frame(&self, frame: Option<&FrameResult>);
    fn emit_status(&self, status: &PipelineStatus);
    fn emit_config(&self, config: &AppConfig);
    fn update_hotkey(&self, old_key: &str, new_key: &str) -> Result<(), String>;
}

/// `(translator_engine, api_endpoint, model_name, source_language, target_language, text)`
type CacheKey = (String, String, String, String, String, String);

struct CachedTranslator {
    sig: (String, String, String, u64, u32),
    client: Arc<OpenAiTranslator>,
}

pub struct PipelineState {
    pub config: AppConfig,
    pub config_path: Option<PathBuf>,
    pub running: bool,
    pub loop_gen: u64,
    pub stop_notify: Arc<Notify>,
    pub tick_gate: Arc<tokio::sync::Mutex<()>>,
    pub last_frame_sig: Option<u64>,
    pub cache: HashMap<CacheKey, String>,
    pub cache_order: VecDeque<CacheKey>,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub total_frames: u64,
    pub skipped_ticks: u64,
    pub last_error: Option<String>,
    pub last_timing: PipelineTiming,
    pub latest_frame: Option<FrameResult>,
    pub hooks: Option<Arc<dyn RuntimeHooks>>,
    translator_client: Option<CachedTranslator>,
}

impl Default for PipelineState {
    fn default() -> Self {
        Self {
            config: AppConfig::default(),
            config_path: None,
            running: false,
            loop_gen: 0,
            stop_notify: Arc::new(Notify::new()),
            tick_gate: Arc::new(tokio::sync::Mutex::new(())),
            last_frame_sig: None,
            cache: HashMap::new(),
            cache_order: VecDeque::new(),
            cache_hits: 0,
            cache_misses: 0,
            total_frames: 0,
            skipped_ticks: 0,
            last_error: None,
            last_timing: PipelineTiming::default(),
            latest_frame: None,
            hooks: None,
            translator_client: None,
        }
    }
}

pub type SharedState = Arc<Mutex<PipelineState>>;

pub fn build_status(state: &PipelineState) -> PipelineStatus {
    PipelineStatus {
        running: state.running,
        cache_entries: state.cache.len(),
        cache_hits: state.cache_hits,
        cache_misses: state.cache_misses,
        total_frames: state.total_frames,
        skipped_ticks: state.skipped_ticks,
        active_backend: state.config.ocr_backend.clone(),
        last_error: state.last_error.clone(),
        timing: state.last_timing.clone(),
    }
}

/// Inserts into the bounded FIFO translation cache.
pub fn cache_insert(state: &mut PipelineState, key: CacheKey, value: String) {
    if state.cache.contains_key(&key) {
        state.cache.insert(key, value);
        return;
    }
    while state.cache.len() >= MAX_CACHE_ENTRIES {
        if let Some(evicted) = state.cache_order.pop_front() {
            state.cache.remove(&evicted);
        } else {
            break;
        }
    }
    state.cache_order.push_back(key.clone());
    state.cache.insert(key, value);
}

/// Returns `true` only when `text` is already predominantly in the target
/// language (currently special-cased for Chinese, while keeping Japanese text
/// with Kana and mixed English lines containing an incidental Han character).
pub fn should_skip_for_target(text: &str, target_lang: &str) -> bool {
    if !target_lang.to_ascii_lowercase().starts_with("zh") {
        return false;
    }
    // Japanese text containing Hiragana or Katakana should still be translated to Chinese.
    if text.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) {
        return false;
    }
    let mut han = 0usize;
    let mut semantic = 0usize;
    for c in text.chars() {
        if ('\u{4e00}'..='\u{9fff}').contains(&c) {
            han += 1;
            semantic += 1;
        } else if c.is_alphanumeric() {
            semantic += 1;
        }
    }
    semantic > 0 && han * 2 >= semantic
}

/// Fast sampled FNV-1a signature over frame geometry and ~2048 quantized BGR pixels.
pub fn frame_signature(w: u32, h: u32, origin_x: i32, origin_y: i32, bgr: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, byte: u8| {
        *h ^= byte as u64;
        *h = h.wrapping_mul(0x100000001b3);
    };
    for b in w.to_le_bytes() {
        mix(&mut hash, b);
    }
    for b in h.to_le_bytes() {
        mix(&mut hash, b);
    }
    for b in origin_x.to_le_bytes() {
        mix(&mut hash, b);
    }
    for b in origin_y.to_le_bytes() {
        mix(&mut hash, b);
    }
    let step = (bgr.len() / 2048).max(1);
    for &b in bgr.iter().step_by(step) {
        // Quantize to suppress minor compression / sub-pixel flicker noise
        mix(&mut hash, b >> 3);
    }
    hash
}

fn get_or_create_translator(shared: &SharedState, cfg: &AppConfig) -> Result<Arc<OpenAiTranslator>, String> {
    let sig = (
        cfg.api_endpoint.clone(),
        cfg.api_key.clone(),
        cfg.model_name.clone(),
        cfg.translation_timeout_ms,
        cfg.translation_retries,
    );
    let mut st = shared.lock().map_err(|_| "state poisoned")?;
    if let Some(cached) = &st.translator_client {
        if cached.sig == sig {
            return Ok(Arc::clone(&cached.client));
        }
    }
    let client = Arc::new(OpenAiTranslator::with_model(
        &cfg.api_endpoint,
        &cfg.api_key,
        &cfg.model_name,
        cfg.translation_timeout_ms,
        cfg.translation_retries,
    ));
    st.translator_client = Some(CachedTranslator {
        sig,
        client: Arc::clone(&client),
    });
    Ok(client)
}

fn set_error(shared: &SharedState, msg: Option<String>) {
    let (hooks, status) = match shared.lock() {
        Ok(mut s) => {
            s.last_error = msg;
            (s.hooks.clone(), build_status(&s))
        }
        Err(_) => return,
    };
    if let Some(h) = hooks {
        h.emit_status(&status);
    }
}

fn set_error_if_gen(shared: &SharedState, my_gen: u64, msg: Option<String>) {
    let (hooks, status) = match shared.lock() {
        Ok(mut s) if s.running && s.loop_gen == my_gen => {
            s.last_error = msg;
            (s.hooks.clone(), build_status(&s))
        }
        _ => return,
    };
    if let Some(h) = hooks {
        h.emit_status(&status);
    }
}

/// One full tick: capture -> optional unchanged-frame skip -> OCR -> clean/merge
/// -> cache -> concurrent translation -> commit (guarded by `loop_gen`).
pub async fn run_tick(shared: &SharedState, my_gen: u64) {
    let gate = match shared.lock() {
        Ok(s) if s.running && s.loop_gen == my_gen => Arc::clone(&s.tick_gate),
        _ => return,
    };
    let _guard = gate.lock().await;

    let tick_start = Instant::now();
    let cfg = match shared.lock() {
        Ok(s) if s.running && s.loop_gen == my_gen => s.config.clone(),
        _ => return,
    };
    crate::logging::debug(format!(
        "tick: start gen={my_gen} backend={} cap={} target={:?} endpoint={}",
        cfg.ocr_backend, cfg.capture_backend, cfg.target_window, cfg.api_endpoint
    ));

    let target = cfg.target_window.clone();
    let cap_backend = cfg.capture_backend.clone();
    let cam_index = cfg.camera_device_index;
    let cap_start = Instant::now();
    let captured = tokio::task::spawn_blocking(move || {
        if cap_backend.eq_ignore_ascii_case("directshow")
            || cap_backend.eq_ignore_ascii_case("camera")
        {
            crate::camera::capture_camera_frame(cam_index)
        } else {
            crate::capture::capture_frame(&target, &cap_backend)
        }
    })
    .await;
    let mut cap = match captured {
        Ok(Ok(v)) => v,
        Ok(Err(err)) => {
            crate::logging::error(format!("tick: capture failed: {err}"));
            return set_error_if_gen(shared, my_gen, Some(format!("capture: {err}")));
        }
        Err(err) => {
            crate::logging::error(format!("tick: capture task panicked: {err}"));
            return set_error_if_gen(shared, my_gen, Some(format!("capture task: {err}")));
        }
    };
    if let Some(region) = cfg.capture_region {
        match crate::capture::crop_bgr(&cap, region) {
            Ok(cropped) => cap = cropped,
            Err(err) => {
                crate::logging::warn(format!("tick: crop region failed: {err}"));
                return set_error_if_gen(shared, my_gen, Some(format!("region: {err}")));
            }
        }
    }
    let capture_ms = cap_start.elapsed().as_secs_f64() * 1000.0;

    // Re-check generation after blocking capture
    {
        let Ok(s) = shared.lock() else { return };
        if !s.running || s.loop_gen != my_gen {
            return;
        }
    }

    let sig = frame_signature(cap.width, cap.height, cap.origin_x, cap.origin_y, &cap.bgr);
    if cfg.skip_unchanged_frames {
        let skipped = shared.lock().ok().and_then(|mut s| {
            if s.running
                && s.loop_gen == my_gen
                && s.last_frame_sig == Some(sig)
                && s.latest_frame.is_some()
                && s.last_error.is_none()
            {
                s.skipped_ticks += 1;
                s.last_timing.skipped_ticks = s.skipped_ticks;
                s.last_timing.capture_ms = capture_ms;
                return Some((s.hooks.clone(), build_status(&s)));
            }
            None
        });
        if let Some((hooks, status)) = skipped {
            crate::logging::debug("tick: skipped unchanged frame");
            if let Some(h) = hooks {
                h.emit_status(&status);
            }
            return;
        }
    }

    let (w, h, origin_x, origin_y) = (cap.width, cap.height, cap.origin_x, cap.origin_y);
    match process_frame_inner(shared, &cfg, cap.bgr, w, h).await {
        Ok((mut frame, tr_err)) => {
            frame.origin_x = origin_x;
            frame.origin_y = origin_y;
            frame.timing.capture_ms = capture_ms;
            frame.timing.roundtrip_ms = tick_start.elapsed().as_secs_f64() * 1000.0;
            crate::logging::info(format!(
                "tick: ok {}x{} origin=({},{}) items={} capture={:.0}ms ocr={:.0}ms translate={:.0}ms roundtrip={:.0}ms",
                w,
                h,
                origin_x,
                origin_y,
                frame.items.len(),
                capture_ms,
                frame.timing.ocr_ms,
                frame.timing.translation_ms,
                frame.timing.roundtrip_ms
            ));

            let commit = shared.lock().ok().and_then(|mut s| {
                if !s.running || s.loop_gen != my_gen {
                    return None;
                }
                frame.timing.skipped_ticks = s.skipped_ticks;
                s.total_frames += 1;
                // Only clear last_error when this frame had no translation error.
                s.last_error = tr_err;
                s.last_frame_sig = Some(sig);
                s.last_timing = frame.timing.clone();
                s.latest_frame = Some(frame.clone());
                Some((s.hooks.clone(), build_status(&s)))
            });

            if let Some((Some(hooks), status)) = commit {
                hooks.position_overlay(origin_x, origin_y, w, h);
                hooks.emit_frame(Some(&frame));
                hooks.emit_status(&status);
            }
        }
        Err(err) => {
            crate::logging::error(format!("tick: pipeline failed: {err}"));
            set_error_if_gen(shared, my_gen, Some(err));
        }
    }
}

/// Processes one BGR frame (used by the live loop and by the end-to-end test).
pub async fn process_frame(
    shared: &SharedState,
    cfg: &AppConfig,
    bgr: Vec<u8>,
    w: u32,
    h: u32,
) -> Result<FrameResult, String> {
    let (frame, tr_err) = process_frame_inner(shared, cfg, Arc::new(bgr), w, h).await?;
    if let Some(e) = tr_err {
        set_error(shared, Some(e));
    }
    Ok(frame)
}

async fn process_frame_inner(
    shared: &SharedState,
    cfg: &AppConfig,
    bgr: Arc<Vec<u8>>,
    w: u32,
    h: u32,
) -> Result<(FrameResult, Option<String>), String> {
    let engine = OcrEngine::shared(&cfg.ocr_backend).map_err(|e| {
        crate::logging::error(format!("pipeline: OCR engine load failed: {e}"));
        e
    })?;
    let (ms, batch_num) = (cfg.ocr_max_side, cfg.rec_batch_num);
    let ocr_start = Instant::now();
    let (raw, ot) = tokio::task::spawn_blocking(move || {
        engine.recognize(&bgr, w as usize, h as usize, ms, 0.4, batch_num)
    })
    .await
    .map_err(|e| format!("ocr task: {e}"))??;
    let ocr_ms = ocr_start.elapsed().as_secs_f64() * 1000.0;

    let raw_count = raw.len();
    let clean_start = Instant::now();
    let mut items: Vec<OcrItem> = if cfg.filter_noise {
        raw.into_iter()
            .filter(|it| it.confidence >= cfg.confidence_threshold && should_translate_text(&it.text))
            .collect()
    } else {
        raw.into_iter()
            .filter(|it| it.confidence >= cfg.confidence_threshold)
            .collect()
    };
    if cfg.merge_wrapped_lines {
        items = group_translation_items(items);
    }
    let clean_ms = clean_start.elapsed().as_secs_f64() * 1000.0;
    crate::logging::debug(format!(
        "pipeline: ocr items={} kept={} analysis={}x{} det={:.0}ms rec={:.0}ms",
        raw_count,
        items.len(),
        ot.analysis_width,
        ot.analysis_height,
        ot.det_ms,
        ot.rec_ms
    ));

    // cache lookup
    let cache_start = Instant::now();
    let mut missing: Vec<CacheKey> = Vec::new();
    {
        let mut st = shared.lock().map_err(|_| "state poisoned")?;
        for item in &mut items {
            if should_skip_for_target(&item.text, &cfg.target_language) {
                continue;
            }
            let key = (
                cfg.translator_engine.clone(),
                cfg.api_endpoint.clone(),
                cfg.model_name.clone(),
                cfg.source_language.clone(),
                cfg.target_language.clone(),
                item.text.clone(),
            );
            if cfg.enable_cache {
                if let Some(hit) = st.cache.get(&key) {
                    item.translation = hit.clone();
                    st.cache_hits += 1;
                    continue;
                }
            }
            st.cache_misses += 1;
            if !missing.contains(&key) {
                missing.push(key);
            }
        }
    }
    let cache_ms = cache_start.elapsed().as_secs_f64() * 1000.0;

    // bounded concurrent translation reusing a persistent reqwest Client pool
    let tr_start = Instant::now();
    let mut first_err = None;
    if !missing.is_empty() {
        let tr = get_or_create_translator(shared, cfg)?;
        let limit = cfg.translation_concurrency.clamp(1, 32);
        let jobs: Vec<(usize, String, String, String)> = missing
            .iter()
            .enumerate()
            .map(|(i, (_, _, _, s, t, text))| (i, s.clone(), t.clone(), text.clone()))
            .collect();
        let mut results: Vec<(usize, Result<String, String>)> =
            futures::stream::iter(jobs.into_iter().map(|(i, s, t, text)| {
                let tr = Arc::clone(&tr);
                async move { (i, tr.translate_text(&text, &s, &t).await) }
            }))
            .buffer_unordered(limit)
            .collect()
            .await;
        results.sort_by_key(|(i, _)| *i);
        let mut st = shared.lock().map_err(|_| "state poisoned")?;
        for (key, (_, res)) in missing.iter().zip(results) {
            match res {
                Ok(t) => {
                    if cfg.enable_cache {
                        cache_insert(&mut st, key.clone(), t.clone());
                    }
                    for item in &mut items {
                        if item.text == key.5 {
                            item.translation = t.clone();
                        }
                    }
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
    }
    let translation_ms = tr_start.elapsed().as_secs_f64() * 1000.0;
    crate::logging::debug(format!(
        "pipeline: translation requests={} concurrency={} took={:.0}ms",
        missing.len(),
        cfg.translation_concurrency,
        translation_ms
    ));
    if let Some(ref e) = first_err {
        crate::logging::error(format!("pipeline: translation error: {e}"));
    }

    let timing = PipelineTiming {
        wait_ms: cfg.interval_ms as f64,
        capture_ms: 0.0,
        dispatch_ms: 0.0,
        ocr_ms,
        prepare_ms: ot.prepare_ms,
        det_ms: ot.det_ms,
        rec_ms: ot.rec_ms,
        clean_ms,
        cache_ms,
        translation_ms,
        render_ms: 0.0,
        roundtrip_ms: ocr_ms + clean_ms + cache_ms + translation_ms,
        skipped_ticks: 0,
        analysis_width: ot.analysis_width,
        analysis_height: ot.analysis_height,
    };
    Ok((
        FrameResult {
            items,
            source_width: w,
            source_height: h,
            origin_x: 0,
            origin_y: 0,
            timing,
        },
        first_err,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_skip_for_target_handles_mixed_and_japanese() {
        // Mostly Chinese -> skip for zh target
        assert!(should_skip_for_target("你好世界", "zh-CN"));
        assert!(should_skip_for_target("系统设置 v2", "zh-CN"));
        // English with one incidental Han char (e.g. OCR artifact) -> keep translating
        assert!(!should_skip_for_target("Press Enter to confirm 中", "zh-CN"));
        // Japanese with Kana -> must still translate to Chinese
        assert!(!should_skip_for_target("確認してください", "zh-CN"));
        // Non-Chinese target -> never skip CJK
        assert!(!should_skip_for_target("你好世界", "en"));
    }

    #[test]
    fn bounded_cache_evicts_oldest_entries() {
        let mut st = PipelineState::default();
        for i in 0..(MAX_CACHE_ENTRIES + 50) {
            let key = ("e".into(), "ep".into(), "m".into(), "en".into(), "zh".into(), format!("k{i}"));
            cache_insert(&mut st, key, format!("v{i}"));
        }
        assert_eq!(st.cache.len(), MAX_CACHE_ENTRIES);
        assert_eq!(st.cache_order.len(), MAX_CACHE_ENTRIES);
        let evicted = ("e".into(), "ep".into(), "m".into(), "en".into(), "zh".into(), "k0".into());
        let newest = (
            "e".into(),
            "ep".into(),
            "m".into(),
            "en".into(),
            "zh".into(),
            format!("k{}", MAX_CACHE_ENTRIES + 49),
        );
        assert!(!st.cache.contains_key(&evicted));
        assert!(st.cache.contains_key(&newest));
    }

    #[test]
    fn cache_key_isolates_models_and_endpoints() {
        let mut st = PipelineState::default();
        let k1 = ("openai".into(), "http://a/v1".into(), "nllb".into(), "en".into(), "zh".into(), "Hello".into());
        let k2 = ("openai".into(), "http://a/v1".into(), "gpt-4o".into(), "en".into(), "zh".into(), "Hello".into());
        let k3 = ("openai".into(), "http://b/v1".into(), "nllb".into(), "en".into(), "zh".into(), "Hello".into());
        cache_insert(&mut st, k1.clone(), "你好1".into());
        cache_insert(&mut st, k2.clone(), "你好2".into());
        cache_insert(&mut st, k3.clone(), "你好3".into());
        assert_eq!(st.cache.get(&k1).map(String::as_str), Some("你好1"));
        assert_eq!(st.cache.get(&k2).map(String::as_str), Some("你好2"));
        assert_eq!(st.cache.get(&k3).map(String::as_str), Some("你好3"));
    }

    #[test]
    fn set_error_if_gen_ignores_stale_generation() {
        let shared: SharedState = Arc::new(Mutex::new(PipelineState::default()));
        {
            let mut st = shared.lock().unwrap();
            st.running = true;
            st.loop_gen = 2;
        }
        // Stale gen 1 must not set error
        set_error_if_gen(&shared, 1, Some("stale capture closed".into()));
        assert!(shared.lock().unwrap().last_error.is_none());

        // Current gen 2 sets error
        set_error_if_gen(&shared, 2, Some("real error".into()));
        assert_eq!(shared.lock().unwrap().last_error.as_deref(), Some("real error"));

        // Stopped loop must not overwrite error
        shared.lock().unwrap().running = false;
        set_error_if_gen(&shared, 2, Some("after stop".into()));
        assert_eq!(shared.lock().unwrap().last_error.as_deref(), Some("real error"));
    }

    #[test]
    fn frame_signature_stable_on_tiny_noise_and_changes_on_move() {
        let a = vec![100u8; 64 * 64 * 3];
        let mut b = a.clone();
        b[0] = 102; // same bucket after >> 3
        let mut c = a.clone();
        c[0] = 200;
        assert_eq!(frame_signature(64, 64, 0, 0, &a), frame_signature(64, 64, 0, 0, &b));
        assert_ne!(frame_signature(64, 64, 0, 0, &a), frame_signature(64, 64, 0, 0, &c));
        assert_ne!(frame_signature(64, 64, 0, 0, &a), frame_signature(64, 64, 10, 0, &a));
    }
}
