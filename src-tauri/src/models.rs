use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct CaptureRegion {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraDevice {
    pub index: usize,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub capture_backend: String,
    pub target_window: String,
    /// Optional screen-space crop region (physical pixels).
    #[serde(default)]
    pub capture_region: Option<CaptureRegion>,
    /// Camera / capture card device index for `capture_backend = "directshow"`.
    #[serde(default)]
    pub camera_device_index: usize,
    /// UI language (`"zh"` or `"en"`).
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
    pub ocr_backend: String,
    pub ocr_max_side: u32,
    pub confidence_threshold: f32,
    pub rec_batch_num: usize,
    pub enable_angle_cls: bool,
    pub merge_wrapped_lines: bool,
    pub filter_noise: bool,
    pub translator_engine: String,
    pub source_language: String,
    pub target_language: String,
    pub api_endpoint: String,
    pub api_key: String,
    /// Model name sent in `/v1/chat/completions` (e.g. `nllb-600m-en-zh`, `gpt-4o-mini`).
    #[serde(default = "default_model_name")]
    pub model_name: String,
    pub interval_ms: u64,
    pub single_in_flight: bool,
    /// Skip running OCR/translation when the captured frame signature is unchanged.
    #[serde(default = "default_true")]
    pub skip_unchanged_frames: bool,
    /// Max in-flight translation requests per frame (backend micro-batch size).
    #[serde(default = "default_translation_concurrency")]
    pub translation_concurrency: usize,
    /// Retries per text when the backend errors or times out.
    #[serde(default = "default_translation_retries")]
    pub translation_retries: u32,
    /// Per-request timeout for the translation backend.
    #[serde(default = "default_translation_timeout_ms")]
    pub translation_timeout_ms: u64,
    pub enable_cache: bool,
    pub overlay_enabled: bool,
    pub overlay_opacity: f32,
    pub overlay_font_size: u32,
    pub show_latency_hud: bool,
    /// Verbose logging to <exe>/logs/screentranslate.log
    #[serde(default)]
    pub debug_logging: bool,
    pub hotkey_toggle: String,
    pub hotkey_select_region: String,
    pub theme: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            capture_backend: "auto".into(),
            target_window: "自动匹配当前前台窗口".into(),
            capture_region: None,
            camera_device_index: 0,
            ui_language: default_ui_language(),
            ocr_backend: "openvino_cpu".into(),
            ocr_max_side: 1280,
            confidence_threshold: 0.40,
            rec_batch_num: 16,
            enable_angle_cls: false,
            merge_wrapped_lines: true,
            filter_noise: true,
            translator_engine: "openai_compatible".into(),
            source_language: "en".into(),
            target_language: "zh-CN".into(),
            api_endpoint: "http://192.168.31.144:8080/v1".into(),
            api_key: String::new(),
            model_name: default_model_name(),
            interval_ms: 250,
            single_in_flight: true,
            skip_unchanged_frames: default_true(),
            translation_concurrency: default_translation_concurrency(),
            translation_retries: default_translation_retries(),
            translation_timeout_ms: default_translation_timeout_ms(),
            enable_cache: true,
            overlay_enabled: true,
            overlay_opacity: 0.85,
            overlay_font_size: 16,
            show_latency_hud: true,
            debug_logging: false,
            hotkey_toggle: "F8".into(),
            hotkey_select_region: "Ctrl+Shift+S".into(),
            theme: "dark".into(),
        }
    }
}

fn default_model_name() -> String {
    "nllb-600m-en-zh".into()
}

fn default_true() -> bool {
    true
}

fn default_ui_language() -> String {
    "zh".into()
}

impl AppConfig {
    /// Clamps numeric fields into safe bounds, replaces non-finite floats with
    /// defaults, and trims string fields used as network/backend identifiers.
    pub fn sanitized(mut self) -> Self {
        self.ocr_max_side = self.ocr_max_side.clamp(320, 4096);
        self.confidence_threshold = if self.confidence_threshold.is_finite() {
            self.confidence_threshold.clamp(0.05, 0.99)
        } else {
            0.40
        };
        self.rec_batch_num = self.rec_batch_num.clamp(1, 64);
        self.interval_ms = self.interval_ms.clamp(50, 10_000);
        self.translation_concurrency = self.translation_concurrency.clamp(1, 32);
        self.translation_retries = self.translation_retries.clamp(0, 5);
        self.translation_timeout_ms = self.translation_timeout_ms.clamp(1_000, 120_000);
        self.overlay_opacity = if self.overlay_opacity.is_finite() {
            self.overlay_opacity.clamp(0.05, 1.0)
        } else {
            0.85
        };
        self.overlay_font_size = self.overlay_font_size.clamp(8, 72);
        self.api_endpoint = self.api_endpoint.trim().to_string();
        self.model_name = self.model_name.trim().to_string();
        self.hotkey_toggle = self.hotkey_toggle.trim().to_string();
        self.hotkey_select_region = self.hotkey_select_region.trim().to_string();
        self.capture_backend = self.capture_backend.trim().to_string();
        self.ocr_backend = self.ocr_backend.trim().to_string();
        self.ui_language = if self.ui_language.trim().to_ascii_lowercase().starts_with("en") {
            "en".into()
        } else {
            "zh".into()
        };
        self.capture_region = self.capture_region.filter(|r| r.width >= 16 && r.height >= 16);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_config_sanitized_clamps_bounds_and_nan() {
        let mut cfg = AppConfig::default();
        cfg.ocr_max_side = 10;
        cfg.confidence_threshold = f32::NAN;
        cfg.rec_batch_num = 999;
        cfg.interval_ms = 5;
        cfg.translation_concurrency = 0;
        cfg.translation_retries = 99;
        cfg.translation_timeout_ms = 10;
        cfg.overlay_opacity = 5.0;
        cfg.overlay_font_size = 200;
        cfg.api_endpoint = "  http://127.0.0.1:8080/v1  ".into();
        cfg.model_name = "  gpt-4o-mini ".into();
        cfg.hotkey_toggle = "  F9 ".into();

        let s = cfg.sanitized();
        assert_eq!(s.ocr_max_side, 320);
        assert_eq!(s.confidence_threshold, 0.40);
        assert_eq!(s.rec_batch_num, 64);
        assert_eq!(s.interval_ms, 50);
        assert_eq!(s.translation_concurrency, 1);
        assert_eq!(s.translation_retries, 5);
        assert_eq!(s.translation_timeout_ms, 1_000);
        assert_eq!(s.overlay_opacity, 1.0);
        assert_eq!(s.overlay_font_size, 72);
        assert_eq!(s.api_endpoint, "http://127.0.0.1:8080/v1");
        assert_eq!(s.model_name, "gpt-4o-mini");
        assert_eq!(s.hotkey_toggle, "F9");
    }
}

fn default_translation_concurrency() -> usize {
    8
}

fn default_translation_retries() -> u32 {
    2
}

fn default_translation_timeout_ms() -> u64 {
    20_000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrItem {
    pub box_points: [Point; 4],
    pub text: String,
    pub translation: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PipelineTiming {
    pub wait_ms: f64,
    pub capture_ms: f64,
    pub dispatch_ms: f64,
    pub ocr_ms: f64,
    pub prepare_ms: f64,
    pub det_ms: f64,
    pub rec_ms: f64,
    pub clean_ms: f64,
    pub cache_ms: f64,
    pub translation_ms: f64,
    pub render_ms: f64,
    pub roundtrip_ms: f64,
    pub skipped_ticks: u64,
    pub analysis_width: u32,
    pub analysis_height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStatus {
    pub running: bool,
    pub cache_entries: usize,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub total_frames: u64,
    pub skipped_ticks: u64,
    pub active_backend: String,
    pub last_error: Option<String>,
    pub timing: PipelineTiming,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameResult {
    pub items: Vec<OcrItem>,
    pub source_width: u32,
    pub source_height: u32,
    #[serde(default)]
    pub origin_x: i32,
    #[serde(default)]
    pub origin_y: i32,
    pub timing: PipelineTiming,
}
