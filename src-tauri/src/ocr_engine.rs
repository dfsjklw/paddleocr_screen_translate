//! Real PP-OCRv6 (det + rec) inference through ONNX Runtime (`ort`, dynamic load).
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use ort::ep::ExecutionProvider;
use ort::session::Session;
use ort::value::{Tensor, TensorRef};

use crate::models::{OcrItem, Point};

const MAX_DB_CANDIDATES: usize = 1000;

struct DetScratch {
    data: Vec<f32>,
    visited: Vec<bool>,
    stack: Vec<usize>,
}

impl DetScratch {
    fn new() -> Self {
        Self {
            data: Vec::new(),
            visited: Vec::new(),
            stack: Vec::new(),
        }
    }
}

pub struct OcrEngine {
    det: Mutex<(Session, DetScratch)>,
    rec: Mutex<Session>,
    chars: Vec<String>,
    rec_downsample_ratio: f32,
    _env: ort::environment::Environment,
}

#[derive(Default, Debug, Clone)]
pub struct OcrTiming {
    pub prepare_ms: f64,
    pub det_ms: f64,
    pub rec_ms: f64,
    pub analysis_width: u32,
    pub analysis_height: u32,
}

fn e<T: std::fmt::Display>(x: T) -> String {
    x.to_string()
}

/// Every directory that is searched for the runtime DLL and the model folders.
pub fn search_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..7 {
            if let Some(p) = cur {
                v.push(p.clone());
                v.push(p.join("runtime"));
                cur = p.parent().map(|x| x.to_path_buf());
            } else {
                break;
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        v.push(cwd);
    }
    v
}

pub fn find_in_roots(name: &str) -> Option<PathBuf> {
    search_roots().into_iter().map(|r| r.join(name)).find(|p| p.exists())
}

static LOADED_BACKEND: OnceLock<String> = OnceLock::new();

/// ONNX Runtime allows exactly one `Environment` per process, so it is created
/// once and shared. Unlike `OnceLock<Result<..>>`, transient failures are NOT
/// cached permanently and can be retried.
fn shared_env(dll: &Path) -> Result<ort::environment::Environment, String> {
    static ENV: OnceLock<Mutex<Option<ort::environment::Environment>>> = OnceLock::new();
    let lock = ENV.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().map_err(|_| "ort env lock poisoned".to_string())?;
    if let Some(env) = guard.as_ref() {
        return Ok(env.clone());
    }
    crate::logging::info(format!("ort: initialising environment from {}", dll.display()));
    let env = ort::init_from(dll).map_err(e)?.with_name("st").build().map_err(e)?;
    *guard = Some(env.clone());
    Ok(env)
}

/// Groups width-sorted recognition crop indices into batches bounded by both
/// `batch_cap` and a width ratio guard so one very wide line doesn't force many
/// short crops to be padded to 3200px.
pub(crate) fn group_rec_chunks(widths: &[usize], order: &[usize], batch_cap: usize) -> Vec<Vec<usize>> {
    let cap = batch_cap.max(1);
    let mut chunks = Vec::new();
    let mut cur = Vec::new();
    let mut min_w = 0usize;
    for &idx in order {
        let w = widths[idx];
        if cur.is_empty() {
            min_w = w;
            cur.push(idx);
            continue;
        }
        let width_jump = w > min_w.saturating_mul(2).saturating_add(64);
        if cur.len() >= cap || width_jump {
            chunks.push(cur);
            cur = vec![idx];
            min_w = w;
        } else {
            cur.push(idx);
        }
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    chunks
}

impl OcrEngine {
    pub fn load(backend: &str) -> Result<Self, String> {
        let dll = find_in_roots("onnxruntime.dll")
            .ok_or("onnxruntime.dll not found (expected in exe dir or ./runtime)")?;
        crate::logging::info(format!(
            "ocr engine: backend={backend} onnxruntime={} det={} rec={}",
            dll.display(),
            find_in_roots("PP-OCRv6_small_det_onnx")
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "<missing>".into()),
            find_in_roots("PP-OCRv6_small_rec_onnx")
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "<missing>".into()),
        ));
        let env = shared_env(&dll)?;
        let det_dir =
            find_in_roots("PP-OCRv6_small_det_onnx").ok_or("PP-OCRv6_small_det_onnx not found")?;
        let rec_dir =
            find_in_roots("PP-OCRv6_small_rec_onnx").ok_or("PP-OCRv6_small_rec_onnx not found")?;

        let yml = std::fs::read_to_string(rec_dir.join("inference.yml")).map_err(e)?;
        let doc: serde_yaml::Value = serde_yaml::from_str(&yml).map_err(e)?;
        let dict = doc["PostProcess"]["character_dict"]
            .as_sequence()
            .ok_or("character_dict missing")?;
        let mut chars: Vec<String> = vec![String::new()];
        for v in dict {
            chars.push(match v {
                serde_yaml::Value::String(s) => s.clone(),
                serde_yaml::Value::Number(n) => n.to_string(),
                serde_yaml::Value::Bool(b) => b.to_string(),
                _ => String::new(),
            });
        }
        chars.push(" ".into());

        let intra_threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 8))
            .unwrap_or(4);
        let use_ov = backend == "openvino_cpu";
        let use_dml = backend == "onnx_directml";
        let dml_ok = directml_available();
        crate::logging::debug(format!(
            "ocr engine: use_openvino={use_ov} use_directml={use_dml} (dml_available={dml_ok}) intra_threads={intra_threads}"
        ));
        let mk = |p: &Path, ov: bool, dml: bool| -> Result<Session, String> {
            let mut b = Session::builder(&env).map_err(e)?;
            if ov {
                // OpenVINO EP (falls back to ORT CPU automatically if it cannot be registered)
                crate::logging::debug("ocr engine: registering OpenVINO EP (CPU)");
                let cache = std::env::temp_dir().join("st_ov_cache");
                let ep = ort::ep::OpenVINO::default()
                    .with_device_type("CPU")
                    .with_cache_dir(cache.to_string_lossy())
                    .build();
                b = b.with_execution_providers([ep]).map_err(e)?;
            } else if dml {
                crate::logging::debug("ocr engine: registering DirectML EP (GPU)");
                let ep = ort::ep::DirectML::default().build();
                b = b.with_execution_providers([ep]).map_err(e)?;
            }
            b.with_intra_threads(intra_threads)
                .map_err(e)?
                .commit_from_file(p.join("inference.onnx"))
                .map_err(e)
        };
        let det = mk(&det_dir, use_ov, use_dml)?;
        let mut rec = mk(&rec_dir, false, use_dml)?; // OpenVINO stays off for dynamic-width rec

        // Calibrate CTC sequence downsampling ratio (typically 4.0 or 8.0) via dummy run.
        let rec_downsample_ratio = (|| -> Result<f32, String> {
            let dummy = Tensor::from_array(([1usize, 3, 48, 16], vec![0f32; 3 * 48 * 16]))
                .map_err(e)?;
            let outs = rec.run(ort::inputs!["x" => dummy]).map_err(e)?;
            let (shape, _) = outs[0].try_extract_tensor::<f32>().map_err(e)?;
            let seq_len = shape.get(1).copied().unwrap_or(0) as f32;
            if seq_len > 0.0 {
                Ok(16.0 / seq_len)
            } else {
                Ok(4.0)
            }
        })()
        .unwrap_or_else(|err| {
            crate::logging::warn(format!(
                "ocr engine: rec downsample calibration failed ({err}); defaulting to 4.0"
            ));
            4.0
        });

        crate::logging::info(format!(
            "ocr engine: sessions loaded ({} dict chars, rec_downsample={rec_downsample_ratio:.2}, threads={intra_threads})",
            chars.len()
        ));
        Ok(Self {
            det: Mutex::new((det, DetScratch::new())),
            rec: Mutex::new(rec),
            chars,
            rec_downsample_ratio,
            _env: env.clone(),
        })
    }

    /// Process-wide engine. Transient load errors are NOT cached, so retrying
    /// after fixing a missing file or DLL works without restarting.
    pub fn shared(backend: &str) -> Result<Arc<OcrEngine>, String> {
        static ENGINE: OnceLock<Mutex<Option<Arc<OcrEngine>>>> = OnceLock::new();
        let lock = ENGINE.get_or_init(|| Mutex::new(None));
        let mut guard = lock.lock().map_err(|_| "ocr engine lock poisoned".to_string())?;
        if let Some(engine) = guard.as_ref() {
            if let Some(loaded) = LOADED_BACKEND.get() {
                if loaded != backend {
                    crate::logging::warn(format!(
                        "ocr engine: requested backend '{backend}' but '{loaded}' is already loaded (restart to switch)"
                    ));
                }
            }
            return Ok(Arc::clone(engine));
        }
        let engine = Arc::new(OcrEngine::load(backend)?);
        let _ = LOADED_BACKEND.set(backend.to_string());
        *guard = Some(Arc::clone(&engine));
        Ok(engine)
    }

    /// Backend the shared engine was actually created with (if any).
    pub fn loaded_backend() -> Option<String> {
        LOADED_BACKEND.get().cloned()
    }
}

/// Returns `true` when the loaded ONNX Runtime exposes `DmlExecutionProvider`.
pub fn directml_available() -> bool {
    ort::ep::DirectML::is_available().unwrap_or(false)
}

impl OcrEngine {

    /// `bgr`: contiguous BGR, `w`x`h`. Returns boxes in source pixel coordinates.
    pub fn recognize(
        &self,
        bgr: &[u8],
        w: usize,
        h: usize,
        max_side: u32,
        box_thresh: f32,
        rec_batch_num: usize,
    ) -> Result<(Vec<OcrItem>, OcrTiming), String> {
        if w == 0 || h == 0 || bgr.len() < w * h * 3 {
            return Ok((Vec::new(), OcrTiming::default()));
        }

        let mut t = OcrTiming::default();
        let t0 = std::time::Instant::now();

        let ratio = (max_side.max(320) as f32 / w.max(h) as f32).min(1.0);
        let nw = ((w as f32 * ratio) as usize).max(1);
        let nh = ((h as f32 * ratio) as usize).max(1);
        let pw = nw.div_ceil(32) * 32;
        let ph = nh.div_ceil(32) * 32;
        t.analysis_width = nw as u32;
        t.analysis_height = nh as u32;

        let mean = [0.485f32, 0.456, 0.406];
        let inv_std = [1.0 / 0.229f32, 1.0 / 0.224f32, 1.0 / 0.225f32];
        let inv_255 = 1.0f32 / 255.0;
        let plane = ph * pw;
        let max_sx = (w - 1) as f32;
        let max_sy = (h - 1) as f32;
        let inv_ratio = 1.0 / ratio;
        let stride = w * 3;

        let boxes = {
            let mut det_guard = self.det.lock().map_err(|_| "det lock")?;
            let (session, scratch) = &mut *det_guard;

            scratch.data.resize(3 * plane, 0.0);
            for c in 0..3 {
                let pad = (0.0 - mean[c]) * inv_std[c];
                scratch.data[c * plane..(c + 1) * plane].fill(pad);
            }
            for y in 0..nh {
                let sy = ((y as f32 + 0.5) * inv_ratio - 0.5).clamp(0.0, max_sy);
                let y0 = sy as usize;
                let y1 = (y0 + 1).min(h - 1);
                let fy = sy - y0 as f32;
                let fy0 = 1.0 - fy;
                let row0 = y0 * stride;
                let row1 = y1 * stride;
                let dst_row = y * pw;
                for x in 0..nw {
                    let sx = ((x as f32 + 0.5) * inv_ratio - 0.5).clamp(0.0, max_sx);
                    let x0 = sx as usize;
                    let x1 = (x0 + 1).min(w - 1);
                    let fx = sx - x0 as f32;
                    let fx0 = 1.0 - fx;
                    let i00 = row0 + x0 * 3;
                    let i10 = row0 + x1 * 3;
                    let i01 = row1 + x0 * 3;
                    let i11 = row1 + x1 * 3;
                    let dst = dst_row + x;
                    for c in 0..3 {
                        let top = bgr[i00 + c] as f32 * fx0 + bgr[i10 + c] as f32 * fx;
                        let bot = bgr[i01 + c] as f32 * fx0 + bgr[i11 + c] as f32 * fx;
                        let val = top * fy0 + bot * fy;
                        scratch.data[c * plane + dst] = (val * inv_255 - mean[c]) * inv_std[c];
                    }
                }
            }
            t.prepare_ms = t0.elapsed().as_secs_f64() * 1000.0;

            // ---- det inference (borrow scratch.data so capacity is reused every frame)
            let t1 = std::time::Instant::now();
            let input = TensorRef::from_array_view(([1usize, 3, ph, pw], scratch.data.as_slice()))
                .map_err(e)?;
            let outs = session.run(ort::inputs!["x" => input]).map_err(e)?;
            let (_shape, prob) = outs[0].try_extract_tensor::<f32>().map_err(e)?;
            t.det_ms = t1.elapsed().as_secs_f64() * 1000.0;

            db_boxes(
                prob,
                pw,
                ph,
                nw,
                nh,
                box_thresh,
                0.2,
                1.4,
                &mut scratch.visited,
                &mut scratch.stack,
            )
        };

        // ---- batched rec
        let t2 = std::time::Instant::now();
        struct CropJob {
            sx1: f32,
            sy1: f32,
            sx2: f32,
            sy2: f32,
            tw: usize,
            chw: Vec<f32>,
        }
        let th = 48usize;
        let mut jobs: Vec<CropJob> = Vec::with_capacity(boxes.len());
        for (x1, y1, x2, y2, _score) in boxes {
            let sx1 = (x1 * inv_ratio).clamp(0.0, (w - 1) as f32);
            let sy1 = (y1 * inv_ratio).clamp(0.0, (h - 1) as f32);
            let sx2 = (x2 * inv_ratio).clamp(1.0, w as f32);
            let sy2 = (y2 * inv_ratio).clamp(1.0, h as f32);
            let cw = (sx2 - sx1) as usize;
            let ch = (sy2 - sy1) as usize;
            if cw < 4 || ch < 4 {
                continue;
            }
            let tw = ((cw as f32 * th as f32 / ch as f32).ceil() as usize).clamp(16, 3200);
            let chw = self.prepare_rec_crop(bgr, w, h, sx1, sy1, cw, ch, th, tw);
            jobs.push(CropJob {
                sx1,
                sy1,
                sx2,
                sy2,
                tw,
                chw,
            });
        }

        // Sort indices by width ascending and split when width jumps sharply.
        let widths: Vec<usize> = jobs.iter().map(|j| j.tw).collect();
        let mut order: Vec<usize> = (0..jobs.len()).collect();
        order.sort_by_key(|&i| widths[i]);
        let chunks = group_rec_chunks(&widths, &order, rec_batch_num.clamp(1, 64));

        let mut rec_out: Vec<(String, f32)> = vec![(String::new(), 0.0); jobs.len()];
        if !chunks.is_empty() {
            let mut s = self.rec.lock().map_err(|_| "rec lock")?;
            for chunk in chunks {
                let n = chunk.len();
                let max_tw = chunk.iter().map(|&i| jobs[i].tw).max().unwrap_or(16);
                let mut batch_data = vec![0f32; n * 3 * th * max_tw];
                for (bi, &idx) in chunk.iter().enumerate() {
                    let job = &jobs[idx];
                    let src_tw = job.tw;
                    for c in 0..3 {
                        for y in 0..th {
                            let src_off = (c * th + y) * src_tw;
                            let dst_off = ((bi * 3 + c) * th + y) * max_tw;
                            batch_data[dst_off..dst_off + src_tw]
                                .copy_from_slice(&job.chw[src_off..src_off + src_tw]);
                        }
                    }
                }
                let input = Tensor::from_array(([n, 3, th, max_tw], batch_data)).map_err(e)?;
                let outs = s.run(ort::inputs!["x" => input]).map_err(e)?;
                let (shape, d) = outs[0].try_extract_tensor::<f32>().map_err(e)?;
                let seq_len = shape.get(1).copied().unwrap_or(0) as usize;
                let num_classes = shape.get(2).copied().unwrap_or(0) as usize;
                if seq_len == 0 || num_classes == 0 {
                    continue;
                }
                let ratio_ds = self.rec_downsample_ratio.max(1.0);
                for (bi, &idx) in chunk.iter().enumerate() {
                    let expected_len =
                        ((jobs[idx].tw as f32 / ratio_ds).ceil() as usize).clamp(1, seq_len);
                    let base = bi * seq_len * num_classes;
                    rec_out[idx] =
                        self.ctc_decode(&d[base..base + expected_len * num_classes], num_classes);
                }
            }
        }

        let mut items = Vec::with_capacity(jobs.len());
        for (job, (text, conf)) in jobs.into_iter().zip(rec_out) {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            items.push(OcrItem {
                box_points: [
                    Point { x: job.sx1, y: job.sy1 },
                    Point { x: job.sx2, y: job.sy1 },
                    Point { x: job.sx2, y: job.sy2 },
                    Point { x: job.sx1, y: job.sy2 },
                ],
                text: trimmed.to_string(),
                translation: String::new(),
                confidence: conf,
            });
        }
        t.rec_ms = t2.elapsed().as_secs_f64() * 1000.0;
        Ok((items, t))
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_rec_crop(
        &self,
        bgr: &[u8],
        w: usize,
        h: usize,
        x0: f32,
        y0: f32,
        cw: usize,
        ch: usize,
        th: usize,
        tw: usize,
    ) -> Vec<f32> {
        let mut data = vec![0f32; 3 * th * tw];
        let inv_255 = 1.0f32 / 255.0;
        let max_sx = (w - 1) as f32;
        let max_sy = (h - 1) as f32;
        let stride = w * 3;
        let scale_x = cw as f32 / tw as f32;
        let scale_y = ch as f32 / th as f32;
        let plane = th * tw;
        for y in 0..th {
            let sy = (y0 + (y as f32 + 0.5) * scale_y - 0.5).clamp(0.0, max_sy);
            let iy0 = sy as usize;
            let iy1 = (iy0 + 1).min(h - 1);
            let fy = sy - iy0 as f32;
            let fy0 = 1.0 - fy;
            let row0 = iy0 * stride;
            let row1 = iy1 * stride;
            let dst_row = y * tw;
            for x in 0..tw {
                let sx = (x0 + (x as f32 + 0.5) * scale_x - 0.5).clamp(0.0, max_sx);
                let ix0 = sx as usize;
                let ix1 = (ix0 + 1).min(w - 1);
                let fx = sx - ix0 as f32;
                let fx0 = 1.0 - fx;
                let i00 = row0 + ix0 * 3;
                let i10 = row0 + ix1 * 3;
                let i01 = row1 + ix0 * 3;
                let i11 = row1 + ix1 * 3;
                let dst = dst_row + x;
                for c in 0..3 {
                    let top = bgr[i00 + c] as f32 * fx0 + bgr[i10 + c] as f32 * fx;
                    let bot = bgr[i01 + c] as f32 * fx0 + bgr[i11 + c] as f32 * fx;
                    data[c * plane + dst] = (top * fy0 + bot * fy) * inv_255;
                }
            }
        }
        data
    }

    fn ctc_decode(&self, data: &[f32], num_classes: usize) -> (String, f32) {
        let mut text = String::new();
        let mut conf_sum = 0.0f32;
        let mut conf_cnt = 0usize;
        let mut prev = 0usize;
        for row in data.chunks_exact(num_classes) {
            let mut bi = 0usize;
            let mut bv = f32::NEG_INFINITY;
            for (j, &v) in row.iter().enumerate() {
                if v > bv {
                    bv = v;
                    bi = j;
                }
            }
            if bi != 0 && bi != prev && bi < self.chars.len() {
                text.push_str(&self.chars[bi]);
                conf_sum += bv;
                conf_cnt += 1;
            }
            prev = bi;
        }
        let conf = if conf_cnt == 0 {
            0.0
        } else {
            conf_sum / conf_cnt as f32
        };
        (text, conf)
    }
}

/// DB post-process: threshold -> connected components -> unclipped axis-aligned boxes.
/// Returns (x1,y1,x2,y2,score) in det-resized pixel space (clamped to nw x nh).
#[allow(clippy::too_many_arguments)]
fn db_boxes(
    prob: &[f32],
    pw: usize,
    ph: usize,
    nw: usize,
    nh: usize,
    box_thresh: f32,
    bin_thresh: f32,
    unclip: f32,
    visited: &mut Vec<bool>,
    stack: &mut Vec<usize>,
) -> Vec<(f32, f32, f32, f32, f32)> {
    visited.resize(pw * ph, false);
    visited.fill(false);
    stack.clear();
    let mut out = Vec::new();
    for start in 0..pw * ph {
        if out.len() >= MAX_DB_CANDIDATES {
            break;
        }
        if visited[start] || !(prob[start] > bin_thresh) {
            continue;
        }
        visited[start] = true;
        stack.push(start);
        let (mut minx, mut miny, mut maxx, mut maxy) = (usize::MAX, usize::MAX, 0usize, 0usize);
        let (mut sum, mut cnt) = (0f64, 0usize);
        while let Some(i) = stack.pop() {
            let x = i % pw;
            let y = i / pw;
            minx = minx.min(x);
            maxx = maxx.max(x);
            miny = miny.min(y);
            maxy = maxy.max(y);
            sum += prob[i] as f64;
            cnt += 1;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= pw as i32 || ny >= ph as i32 {
                    continue;
                }
                let ni = ny as usize * pw + nx as usize;
                if !visited[ni] && prob[ni] > bin_thresh {
                    visited[ni] = true;
                    stack.push(ni);
                }
            }
        }
        let bw = (maxx - minx + 1) as f32;
        let bh = (maxy - miny + 1) as f32;
        if bw.min(bh) < 3.0 || cnt < 12 {
            continue;
        }
        let score = (sum / cnt as f64) as f32;
        if score < box_thresh {
            continue;
        }
        let d = bw * bh * unclip / (2.0 * (bw + bh));
        let x1 = (minx as f32 - d).max(0.0);
        let y1 = (miny as f32 - d).max(0.0);
        let x2 = (maxx as f32 + 1.0 + d).min(nw as f32);
        let y2 = (maxy as f32 + 1.0 + d).min(nh as f32);
        out.push((x1, y1, x2, y2, score));
    }
    // reading order: top->bottom, left->right (total_cmp never panics on NaN)
    out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_boxes_ignores_nan_without_panicking() {
        let pw = 16;
        let ph = 16;
        let mut prob = vec![0.0f32; pw * ph];
        for y in 2..8 {
            for x in 2..10 {
                prob[y * pw + x] = 0.9;
            }
        }
        prob[0] = f32::NAN;
        let mut visited = Vec::new();
        let mut stack = Vec::new();
        let boxes = db_boxes(&prob, pw, ph, pw, ph, 0.4, 0.2, 1.4, &mut visited, &mut stack);
        assert_eq!(boxes.len(), 1);
    }

    #[test]
    fn group_rec_chunks_splits_on_width_jump() {
        let widths = vec![80, 100, 120, 900, 950];
        let order = vec![0, 1, 2, 3, 4];
        let chunks = group_rec_chunks(&widths, &order, 16);
        assert_eq!(chunks, vec![vec![0, 1, 2], vec![3, 4]]);
    }
}
