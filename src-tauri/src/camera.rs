//! Native Windows video capture device (DirectShow / capture cards / OBS
//! Virtual Camera) support via Media Foundation `IMFSourceReader`.
use crate::capture::CaptureOutput;
use crate::models::CameraDevice;

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::sync::{Arc, Mutex, OnceLock};

    use windows::core::PWSTR;
    use windows::Win32::Media::MediaFoundation::{
        IMFActivate, IMFSourceReader, MFCreateAttributes, MFCreateMediaType,
        MFCreateSourceReaderFromMediaSource, MFEnumDeviceSources, MFStartup,
        MFVideoFormat_RGB32, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
        MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
        MF_VERSION, MFMediaType_Video, MFSTARTUP_NOSOCKET,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED,
    };

    struct ActiveCamera {
        device_index: usize,
        reader: IMFSourceReader,
        width: u32,
        height: u32,
        stride: i32,
        seq: u64,
    }

    // IMFSourceReader calls are serialized through the Mutex in `camera_store()`.
    unsafe impl Send for ActiveCamera {}

    fn ensure_mf() -> Result<(), String> {
        static INIT: OnceLock<Result<(), String>> = OnceLock::new();
        INIT.get_or_init(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)
                .map_err(|e| format!("MFStartup failed: {e}"))
        })
        .clone()
    }

    fn camera_store() -> &'static Mutex<Option<ActiveCamera>> {
        static STORE: OnceLock<Mutex<Option<ActiveCamera>>> = OnceLock::new();
        STORE.get_or_init(|| Mutex::new(None))
    }

    unsafe fn enum_activates() -> Result<Vec<IMFActivate>, String> {
        ensure_mf()?;
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1).map_err(|e| format!("MFCreateAttributes: {e}"))?;
        let attrs = attrs.ok_or("MFCreateAttributes returned null")?;
        attrs
            .SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
            .map_err(|e| format!("SetGUID VIDCAP: {e}"))?;

        let mut raw_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count: u32 = 0;
        MFEnumDeviceSources(&attrs, &mut raw_ptr, &mut count)
            .map_err(|e| format!("MFEnumDeviceSources: {e}"))?;

        let mut out = Vec::with_capacity(count as usize);
        if !raw_ptr.is_null() {
            let slice = std::slice::from_raw_parts_mut(raw_ptr, count as usize);
            for slot in slice.iter_mut() {
                if let Some(act) = slot.take() {
                    out.push(act);
                }
            }
            CoTaskMemFree(Some(raw_ptr as *const core::ffi::c_void));
        }
        Ok(out)
    }

    pub fn list_devices() -> Vec<CameraDevice> {
        let Ok(activates) = (unsafe { enum_activates() }) else {
            return Vec::new();
        };
        activates
            .into_iter()
            .enumerate()
            .map(|(index, act)| {
                let name = unsafe {
                    let mut pw: PWSTR = PWSTR::null();
                    let mut len: u32 = 0;
                    if act
                        .GetAllocatedString(
                            &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
                            &mut pw,
                            &mut len,
                        )
                        .is_ok()
                        && !pw.is_null()
                    {
                        let s = pw.to_string().unwrap_or_else(|_| format!("Camera #{index}"));
                        CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                        s
                    } else {
                        format!("Camera #{index}")
                    }
                };
                CameraDevice { index, name }
            })
            .collect()
    }

    unsafe fn open_camera(device_index: usize) -> Result<ActiveCamera, String> {
        let activates = enum_activates()?;
        let act = activates
            .get(device_index)
            .ok_or_else(|| format!("camera device #{device_index} not found ({} available)", activates.len()))?;
        let source: windows::Win32::Media::MediaFoundation::IMFMediaSource = act
            .ActivateObject()
            .map_err(|e| format!("ActivateObject: {e}"))?;

        let mut reader_attrs = None;
        MFCreateAttributes(&mut reader_attrs, 1)
            .map_err(|e| format!("MFCreateAttributes reader: {e}"))?;
        let reader_attrs = reader_attrs.ok_or("reader attributes null")?;
        let _ = reader_attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);

        let reader = MFCreateSourceReaderFromMediaSource(&source, &reader_attrs)
            .map_err(|e| format!("MFCreateSourceReaderFromMediaSource: {e}"))?;

        let out_type = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType: {e}"))?;
        out_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| format!("SetGUID major: {e}"))?;
        out_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| format!("SetGUID subtype: {e}"))?;
        reader
            .SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &out_type,
            )
            .map_err(|e| format!("SetCurrentMediaType RGB32: {e}"))?;

        let actual = reader
            .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
            .map_err(|e| format!("GetCurrentMediaType: {e}"))?;
        let frame_size = actual
            .GetUINT64(&MF_MT_FRAME_SIZE)
            .map_err(|e| format!("GetUINT64 frame size: {e}"))?;
        let width = (frame_size >> 32) as u32;
        let height = (frame_size & 0xFFFF_FFFF) as u32;
        let stride = actual
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|v| v as i32)
            .unwrap_or((width * 4) as i32);

        if width == 0 || height == 0 {
            return Err("camera returned zero frame size".into());
        }
        crate::logging::info(format!(
            "camera: opened device #{device_index} ({width}x{height}, stride={stride})"
        ));
        Ok(ActiveCamera {
            device_index,
            reader,
            width,
            height,
            stride,
            seq: 0,
        })
    }

    pub fn capture_camera_frame(device_index: usize) -> Result<CaptureOutput, String> {
        let mut guard = camera_store()
            .lock()
            .map_err(|_| "camera store poisoned".to_string())?;
        let need_open = guard
            .as_ref()
            .map(|c| c.device_index != device_index)
            .unwrap_or(true);
        if need_open {
            *guard = None;
            let opened = unsafe { open_camera(device_index)? };
            *guard = Some(opened);
        }

        let cam = guard.as_mut().ok_or("camera not initialized")?;
        for _attempt in 0..8 {
            let mut stream_idx: u32 = 0;
            let mut flags: u32 = 0;
            let mut timestamp: i64 = 0;
            let mut sample = None;
            let res = unsafe {
                cam.reader.ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    Some(&mut stream_idx),
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
            };
            if let Err(e) = res {
                *guard = None;
                return Err(format!("camera ReadSample failed: {e}"));
            }
            let Some(sample) = sample else {
                continue;
            };
            let buffer = unsafe {
                sample
                    .ConvertToContiguousBuffer()
                    .map_err(|e| format!("ConvertToContiguousBuffer: {e}"))?
            };
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let mut cur_len: u32 = 0;
            unsafe {
                buffer
                    .Lock(&mut ptr, None, Some(&mut cur_len))
                    .map_err(|e| format!("buffer Lock: {e}"))?;
            }
            let w = cam.width as usize;
            let h = cam.height as usize;
            let row_stride = cam.stride.unsigned_abs() as usize;
            let bottom_up = cam.stride < 0;
            let mut bgr = Vec::with_capacity(w * h * 3);
            if !ptr.is_null() && cur_len as usize >= h * row_stride.min(w * 4) {
                let raw = unsafe { std::slice::from_raw_parts(ptr, cur_len as usize) };
                for y in 0..h {
                    let src_y = if bottom_up { h - 1 - y } else { y };
                    let off = src_y * row_stride.max(w * 4);
                    if off + w * 4 > raw.len() {
                        break;
                    }
                    let row = &raw[off..off + w * 4];
                    for px in row.chunks_exact(4) {
                        bgr.push(px[0]);
                        bgr.push(px[1]);
                        bgr.push(px[2]);
                    }
                }
            }
            unsafe {
                let _ = buffer.Unlock();
            }
            if bgr.len() == w * h * 3 {
                cam.seq = cam.seq.wrapping_add(1);
                return Ok(CaptureOutput {
                    width: cam.width,
                    height: cam.height,
                    origin_x: 0,
                    origin_y: 0,
                    bgr: Arc::new(bgr),
                    seq: cam.seq,
                    from_cache: false,
                });
            }
        }
        Err("camera returned no video frames".into())
    }

    pub fn stop_camera() {
        if let Ok(mut g) = camera_store().lock() {
            if g.take().is_some() {
                crate::logging::debug("camera: closed active device");
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::*;

    pub fn list_devices() -> Vec<CameraDevice> {
        Vec::new()
    }

    pub fn capture_camera_frame(_device_index: usize) -> Result<CaptureOutput, String> {
        Err("camera capture is only available on Windows".into())
    }

    pub fn stop_camera() {}
}

pub use imp::{capture_camera_frame, list_devices, stop_camera};
