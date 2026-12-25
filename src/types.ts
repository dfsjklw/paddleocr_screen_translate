export interface CaptureRegion {
  x: number
  y: number
  width: number
  height: number
}

export interface CameraDevice {
  index: number
  name: string
}

export interface AppConfig {
  capture_backend: string
  target_window: string
  capture_region: CaptureRegion | null
  camera_device_index: number
  ui_language: 'zh' | 'en'
  ocr_backend: string
  ocr_max_side: number
  confidence_threshold: number
  rec_batch_num: number
  enable_angle_cls: boolean
  merge_wrapped_lines: boolean
  filter_noise: boolean
  translator_engine: string
  source_language: string
  target_language: string
  api_endpoint: string
  api_key: string
  model_name: string
  interval_ms: number
  single_in_flight: boolean
  skip_unchanged_frames: boolean
  translation_concurrency: number
  translation_retries: number
  translation_timeout_ms: number
  enable_cache: boolean
  overlay_enabled: boolean
  overlay_opacity: number
  overlay_font_size: number
  show_latency_hud: boolean
  debug_logging: boolean
  hotkey_toggle: string
  hotkey_select_region: string
  theme: 'dark' | 'light'
}

export interface Point {
  x: number
  y: number
}

export interface OcrItem {
  box_points: [Point, Point, Point, Point]
  text: string
  translation: string
  confidence: number
}

export interface PipelineTiming {
  wait_ms: number
  capture_ms: number
  dispatch_ms: number
  ocr_ms: number
  prepare_ms: number
  det_ms: number
  rec_ms: number
  clean_ms: number
  cache_ms: number
  translation_ms: number
  render_ms: number
  roundtrip_ms: number
  skipped_ticks: number
  analysis_width: number
  analysis_height: number
}

export interface PipelineStatus {
  running: boolean
  cache_entries: number
  cache_hits: number
  cache_misses: number
  total_frames: number
  skipped_ticks: number
  active_backend: string
  last_error: string | null
  timing: PipelineTiming
}

export interface FrameResult {
  items: OcrItem[]
  source_width: number
  source_height: number
  origin_x: number
  origin_y: number
  timing: PipelineTiming
}

export interface DiagItem {
  name: string
  ok: boolean
  detail: string
}

export interface DiagnosticsReport {
  ok: boolean
  log_path: string
  items: DiagItem[]
}
