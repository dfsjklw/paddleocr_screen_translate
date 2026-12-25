//! End-to-end tests for the Rust port: real PP-OCRv6 ONNX inference, real WGC
//! screen capture and the real Q8B NLLB translation backend.
//!
//! Run: cargo test --release --test e2e -- --nocapture --test-threads=1
//!
//! Env overrides:
//!   E2E_IMAGE      path to the sample image (default ../e2e_sample.png)
//!   E2E_API        translation endpoint (default from AppConfig)
//!   E2E_SKIP_LIVE  set to 1 to skip the live screen-capture test
use std::sync::{Arc, Mutex};
use std::time::Instant;

use screen_translate_lib::{capture, logging, models, ocr, pipeline, translator};

use models::AppConfig;

fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

fn shared_state() -> pipeline::SharedState {
    Arc::new(Mutex::new(pipeline::PipelineState::default()))
}

fn config() -> AppConfig {
    let mut cfg = AppConfig::default();
    if let Ok(api) = std::env::var("E2E_API") {
        cfg.api_endpoint = api;
    }
    cfg
}

/// Loads the sample image and converts it to the contiguous BGR buffer the
/// capture layer produces.
fn sample_bgr() -> (u32, u32, Vec<u8>) {
    let path = std::env::var("E2E_IMAGE").unwrap_or_else(|_| "tests/fixtures/e2e_sample.png".into());
    let img = image::open(&path)
        .unwrap_or_else(|e| panic!("open {path}: {e}"))
        .to_rgb8();
    let (w, h) = img.dimensions();
    let mut bgr = Vec::with_capacity((w * h * 3) as usize);
    for p in img.pixels() {
        bgr.extend_from_slice(&[p[2], p[1], p[0]]);
    }
    (w, h, bgr)
}

fn dump(frame: &models::FrameResult) {
    println!(
        "    {} items | ocr {:.0}ms (prep {:.0} / det {:.0} / rec {:.0}) | clean {:.1}ms | cache {:.2}ms | translate {:.0}ms",
        frame.items.len(),
        frame.timing.ocr_ms,
        frame.timing.prepare_ms,
        frame.timing.det_ms,
        frame.timing.rec_ms,
        frame.timing.clean_ms,
        frame.timing.cache_ms,
        frame.timing.translation_ms,
    );
    for it in &frame.items {
        println!("    [{:.2}] {}  =>  {}", it.confidence, it.text, it.translation);
    }
}

/// 1. image -> OCR -> noise filter -> line grouping -> concurrent translation -> cache.
#[tokio::test(flavor = "multi_thread")]
async fn e2e_image_to_translation() {
    logging::init(true);
    let (w, h, bgr) = sample_bgr();
    let shared = shared_state();
    let cfg = config();

    // cold round: every line must hit the backend
    let f0 = pipeline::process_frame(&shared, &cfg, bgr.clone(), w, h)
        .await
        .expect("frame 0");
    println!("--- round 0 (cold)");
    dump(&f0);
    assert!(!f0.items.is_empty(), "no OCR items");
    for it in &f0.items {
        assert!(it.confidence >= cfg.confidence_threshold, "low confidence item kept: {it:?}");
        assert!(!it.translation.trim().is_empty(), "missing translation for {:?}", it.text);
        assert!(has_cjk(&it.translation), "translation is not Chinese: {:?}", it.translation);
        // boxes stay inside the source frame
        for p in &it.box_points {
            assert!(p.x >= 0.0 && p.x <= w as f32 && p.y >= 0.0 && p.y <= h as f32, "box out of frame: {p:?}");
        }
    }
    assert!(f0.timing.det_ms > 0.0 && f0.timing.rec_ms > 0.0, "timing not filled");

    // ground truth of the rendered sample
    let joined = f0.items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>().join(" | ");
    for needle in ["terminal", "station", "ship"] {
        assert!(joined.to_lowercase().contains(needle), "OCR missed {needle:?}: {joined}");
    }

    // warm round: identical frame must be served from the translation cache
    let f1 = pipeline::process_frame(&shared, &cfg, bgr, w, h)
        .await
        .expect("frame 1");
    println!("--- round 1 (warm)");
    dump(&f1);
    assert_eq!(f0.items.len(), f1.items.len(), "unstable OCR between rounds");
    assert!(f1.timing.translation_ms < f0.timing.translation_ms.max(1.0), "cache did not shorten translation");
    for (a, b) in f0.items.iter().zip(&f1.items) {
        assert_eq!(a.text, b.text);
        assert_eq!(a.translation, b.translation, "cached translation differs");
    }

    let st = shared.lock().unwrap();
    println!("cache hits {} misses {} entries {}", st.cache_hits, st.cache_misses, st.cache.len());
    assert!(st.cache_hits > 0, "cache never hit on the warm round");
    assert!(st.cache_misses > 0);
    assert!(st.last_error.is_none(), "unexpected pipeline error: {:?}", st.last_error);
}

/// 2. the exact same frame with caching disabled must re-translate every line.
#[tokio::test(flavor = "multi_thread")]
async fn e2e_translation_without_cache() {
    let (w, h, bgr) = sample_bgr();
    let shared = shared_state();
    let mut cfg = config();
    cfg.enable_cache = false;

    for round in 0..2 {
        let f = pipeline::process_frame(&shared, &cfg, bgr.clone(), w, h)
            .await
            .expect("frame");
        println!("--- no-cache round {round}");
        dump(&f);
        assert!(f.items.iter().all(|i| has_cjk(&i.translation)));
    }
    let st = shared.lock().unwrap();
    assert_eq!(st.cache_hits, 0, "cache used while disabled");
    assert_eq!(st.cache.len(), 0, "cache populated while disabled");
}

/// 3. live Windows Graphics Capture -> OCR -> translation on the real desktop.
#[tokio::test(flavor = "multi_thread")]
async fn e2e_live_screen_capture() {
    if std::env::var("E2E_SKIP_LIVE").map(|v| v == "1").unwrap_or(false) {
        println!("live capture test skipped (E2E_SKIP_LIVE=1)");
        return;
    }
    let t0 = Instant::now();
    let (w, h, bgr) = match capture::capture_bgr("") {
        Ok(v) => v,
        Err(err) => {
            // no interactive desktop session (service / CI): report instead of failing hard
            println!("!! live capture unavailable: {err}");
            return;
        }
    };
    println!("captured {w}x{h} ({} bytes) in {:.0}ms", bgr.len(), t0.elapsed().as_secs_f64() * 1000.0);
    assert_eq!(bgr.len(), (w * h * 3) as usize, "BGR buffer size mismatch");
    assert!(w > 0 && h > 0);

    let shared = shared_state();
    let cfg = config();
    let f = pipeline::process_frame(&shared, &cfg, bgr, w, h).await.expect("live frame");
    println!("--- live frame");
    dump(&f);
    assert_eq!(f.source_width, w);
    assert_eq!(f.source_height, h);
    for it in &f.items {
        assert!(!it.text.trim().is_empty());
        if has_cjk(&it.text) {
            continue; // CJK source text is intentionally left untranslated
        }
        assert!(!it.translation.trim().is_empty(), "untranslated live item: {:?}", it.text);
    }
}

/// 4. a dead backend must not kill the pipeline: OCR still returns, error is surfaced.
#[tokio::test(flavor = "multi_thread")]
async fn e2e_translator_failure_is_reported() {
    let (w, h, bgr) = sample_bgr();
    let shared = shared_state();
    let mut cfg = config();
    cfg.api_endpoint = "http://127.0.0.1:9/v1".into(); // discard port

    let f = pipeline::process_frame(&shared, &cfg, bgr, w, h)
        .await
        .expect("frame should still be produced");
    println!("--- backend down");
    dump(&f);
    assert!(!f.items.is_empty(), "OCR items must survive a translation failure");
    assert!(f.items.iter().all(|i| i.translation.is_empty()), "no translation expected");
    let st = shared.lock().unwrap();
    let err = st.last_error.clone().expect("pipeline must record the translator error");
    println!("recorded error: {err}");
    assert!(err.contains("translation request failed") || err.contains("HTTP"), "unexpected error: {err}");
}

/// 5. every box must receive the translation of *its own* text, even though the
///    pipeline fans requests out concurrently and collects them out of order.
#[tokio::test(flavor = "multi_thread")]
async fn e2e_translation_alignment() {
    let (w, h, bgr) = sample_bgr();
    let shared = shared_state();
    let mut cfg = config();
    cfg.enable_cache = false;
    cfg.translation_concurrency = 16; // force out-of-order completion

    let f = pipeline::process_frame(&shared, &cfg, bgr, w, h)
        .await
        .expect("frame");
    println!("--- alignment");
    dump(&f);

    let tr = translator::OpenAiTranslator::new(&cfg.api_endpoint, &cfg.api_key);
    for it in &f.items {
        let expected = tr
            .translate_text(&it.text, &cfg.source_language, &cfg.target_language)
            .await
            .expect("reference translation");
        assert_eq!(
            it.translation, expected,
            "translation attached to the wrong box for {:?}",
            it.text
        );
    }
    // semantic spot checks: the sample is a fixed rendered scene
    let find = |needle: &str| {
        f.items
            .iter()
            .find(|i| i.text.to_lowercase().contains(needle))
            .unwrap_or_else(|| panic!("line {needle:?} not recognised"))
    };
    assert!(find("terminal").translation.contains("终端"), "wrong translation for the terminal line");
    assert!(find("station").translation.contains("站"), "wrong translation for the station line");
    assert!(find("ship").translation.contains("船"), "wrong translation for the ship line");
}

/// 6. text cleaning / grouping behaviour used between OCR and translation.
#[test]
fn e2e_text_cleaning_and_grouping() {
    use models::{OcrItem, Point};

    // noise filter
    for noise in ["", "   ", "1234", ".,!?", "E"] {
        assert!(!ocr::should_translate_text(noise), "noise kept: {noise:?}");
    }
    for good in ["Hello world", "Press E to interact", "42 items"] {
        assert!(ocr::should_translate_text(good), "valid text dropped: {good:?}");
    }

    // wrapped sentence must be merged into a single translation unit
    let mk = |x1: f32, y1: f32, x2: f32, y2: f32, text: &str| OcrItem {
        box_points: [
            Point { x: x1, y: y1 },
            Point { x: x2, y: y1 },
            Point { x: x2, y: y2 },
            Point { x: x1, y: y2 },
        ],
        text: text.into(),
        translation: String::new(),
        confidence: 0.9,
    };
    let items = vec![
        mk(10.0, 10.0, 200.0, 30.0, "The station will explode in"),
        mk(10.0, 34.0, 220.0, 54.0, "ten minutes."),
    ];
    let grouped = ocr::group_translation_items(items);
    assert_eq!(grouped.len(), 1, "wrapped lines were not merged: {grouped:?}");
    assert_eq!(grouped[0].text, "The station will explode in ten minutes.");
    assert_eq!(grouped[0].box_points[0].x, 10.0);
    assert_eq!(grouped[0].box_points[2].x, 220.0);

    // unrelated lines must stay separate
    let items = vec![
        mk(10.0, 10.0, 200.0, 30.0, "The station will explode in ten minutes."),
        mk(10.0, 60.0, 220.0, 80.0, "Press E to interact."),
    ];
    assert_eq!(ocr::group_translation_items(items).len(), 2);
}

/// 6b. OS detection used to pick the capture strategy.
#[test]
fn e2e_os_detection() {
    logging::init(true);
    println!("os={} build={} wgc_border_toggle={}", logging::os_version(), logging::os_build(), logging::supports_wgc_border_toggle());
    #[cfg(target_os = "windows")]
    {
        assert!(logging::os_build() >= 10_000, "build number not detected");
        assert_eq!(
            logging::supports_wgc_border_toggle(),
            logging::os_build() >= 22_000,
            "border toggle support must follow the Windows 11 build threshold"
        );
    }
}

/// 7. capture strategy chain: an unavailable WGC option (Windows 10 border
///    toggle) or a missing window must degrade to another strategy, never panic.
#[test]
fn e2e_capture_fallback_chain() {
    logging::init(true);
    // window that cannot exist: WGC must fail and the chain must continue
    match capture::capture_bgr("__no_such_window__") {
        Ok((w, h, bgr)) => {
            println!("fallback produced {w}x{h} via {}", capture::active_strategy());
            assert!(w > 0 && h > 0);
            assert_eq!(bgr.len(), (w * h * 3) as usize, "BGR buffer size mismatch");
        }
        Err(err) => {
            println!("no capture strategy available: {err}");
            assert!(err.contains("all capture strategies failed"), "unexpected error: {err}");
        }
    }

    // forced GDI strategy (the Windows 10 path) must work on its own
    std::env::set_var("ST_CAPTURE", "gdi");
    let (w, h, bgr) = capture::capture_bgr("").expect("GDI capture");
    println!("GDI forced: {w}x{h} via {}", capture::active_strategy());
    assert_eq!(bgr.len(), (w * h * 3) as usize);
    std::env::remove_var("ST_CAPTURE");
}
