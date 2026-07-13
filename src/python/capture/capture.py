"""
capture/capture.py — 图像采集模块

支持多种后端：
- directshow: OBS 虚拟摄像头 / 普通摄像头 (OpenCV CAP_DSHOW)
- screen: 直接屏幕捕获 (PIL ImageGrab / mss)
- dxgi: DXGI Desktop Duplication (未来)
"""
import cv2
import numpy as np
from typing import Optional

from ..config.settings import CaptureConfig


def _probe_camera_max_resolution(cap: cv2.VideoCapture) -> tuple[int, int]:
    """探测摄像头实际支持的最高分辨率（不受比例限制）"""
    orig_w = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
    orig_h = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))

    # 先用一组候选分辨率探测，从高到低
    candidates = [
        (3840, 2400), (3840, 2160),   # 4K 16:10 / 16:9
        (2560, 1600), (2560, 1440),   # 2K 16:10 / 16:9
        (1920, 1200), (1920, 1080),   # 1080p 16:10 / 16:9
        (1680, 1050),                 # WSXGA+
        (1440, 1080),                 # 4:3
        (1280, 1024), (1280, 800),    # 5:4 / 16:10
        (1280, 720),                  # 720p
        (1024, 768),                  # XGA 4:3
    ]

    best_w, best_h = orig_w, orig_h

    for cw, ch in candidates:
        cap.set(cv2.CAP_PROP_FRAME_WIDTH, cw)
        cap.set(cv2.CAP_PROP_FRAME_HEIGHT, ch)
        import time as _time
        _time.sleep(0.05)
        aw = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
        ah = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))

        # 过滤虚拟摄像头透传的无效值（如 10000x10000）
        if aw > 5000 or ah > 5000:
            continue

        if aw * ah > best_w * best_h:
            best_w, best_h = aw, ah

    # 恢复原始分辨率
    cap.set(cv2.CAP_PROP_FRAME_WIDTH, orig_w)
    cap.set(cv2.CAP_PROP_FRAME_HEIGHT, orig_h)
    return best_w, best_h


def list_camera_devices(max_index: int = 10) -> list[dict]:
    """扫描系统上可用的 DirectShow 摄像头设备，返回分辨率、FPS 等信息

    Args:
        max_index: 最大扫描索引（默认 10）

    Returns:
        [{"index": 0, "name": "...", "width": 3840, "height": 2160, "fps": 30.0}, ...]
    """
    try:
        from pygrabber.dshow_graph import FilterGraph
        _friendly_names = FilterGraph().get_input_devices()
    except ImportError:
        _friendly_names = None

    devices = []
    for i in range(max_index):
        cap = None
        try:
            cap = cv2.VideoCapture(i, cv2.CAP_DSHOW)
            if cap.isOpened():
                # 探测摄像头最高支持的分辨率
                w, h = _probe_camera_max_resolution(cap)
                fps = cap.get(cv2.CAP_PROP_FPS)

                if _friendly_names is not None and i < len(_friendly_names) and _friendly_names[i]:
                    base_name = _friendly_names[i]
                else:
                    base_name = f"Camera #{i}"

                name = base_name
                if w > 0 and h > 0:
                    name += f" ({w}x{h})"
                if fps > 0:
                    name += f" @ {fps:.0f}fps"

                devices.append({
                    "index": i,
                    "name": name,
                    "width": w,
                    "height": h,
                    "fps": fps,
                })
        except Exception:
            pass
        finally:
            if cap is not None:
                cap.release()
    return devices


class CaptureBackend:
    """图像采集后端抽象基类"""

    def open(self) -> bool:
        raise NotImplementedError

    def read_frame(self) -> Optional[np.ndarray]:
        """读取一帧，返回 BGR numpy 数组；失败返回 None"""
        raise NotImplementedError

    def close(self):
        raise NotImplementedError

    def set_preferred_resolution(self, w: int, h: int):
        """尝试设置采集分辨率（默认空操作，由子类实现）"""
        pass

    @property
    def is_opened(self) -> bool:
        raise NotImplementedError


class DirectShowCapture(CaptureBackend):
    """
    DirectShow 采集后端
    通过 OpenCV VideoCapture + CAP_DSHOW 读取 OBS 虚拟摄像头或普通摄像头
    """

    def __init__(self, config: CaptureConfig):
        self._camera_index = config.camera_index
        self._fps = config.fps
        self._cap: Optional[cv2.VideoCapture] = None

    def open(self) -> bool:
        self._cap = cv2.VideoCapture(self._camera_index, cv2.CAP_DSHOW)
        if not self._cap.isOpened():
            print(f"[Capture] Failed to open camera index {self._camera_index} via DirectShow")
            return False
        self._cap.set(cv2.CAP_PROP_FPS, self._fps)
        # 探测摄像头最高分辨率并设置为最佳可用分辨率
        best_w, best_h = _probe_camera_max_resolution(self._cap)
        self._cap.set(cv2.CAP_PROP_FRAME_WIDTH, best_w)
        self._cap.set(cv2.CAP_PROP_FRAME_HEIGHT, best_h)
        import time as _time
        _time.sleep(0.05)
        actual_w = int(self._cap.get(cv2.CAP_PROP_FRAME_WIDTH))
        actual_h = int(self._cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
        print(f"[Capture] Opened camera {self._camera_index}, "
              f"resolution={actual_w}x{actual_h}, "
              f"fps={self._cap.get(cv2.CAP_PROP_FPS):.1f}")
        return True

    def read_frame(self) -> Optional[np.ndarray]:
        if self._cap is None or not self._cap.isOpened():
            return None
        ret, frame = self._cap.read()
        if not ret or frame is None:
            return None
        return frame

    def set_preferred_resolution(self, w: int, h: int):
        """尝试设置摄像头输出分辨率（仅对已打开的摄像头生效）"""
        if self._cap is not None and self._cap.isOpened():
            self._cap.set(cv2.CAP_PROP_FRAME_WIDTH, w)
            self._cap.set(cv2.CAP_PROP_FRAME_HEIGHT, h)
            import time as _time
            _time.sleep(0.05)
            actual_w = int(self._cap.get(cv2.CAP_PROP_FRAME_WIDTH))
            actual_h = int(self._cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
            print(f"[Capture] Preferred resolution set: requested={w}x{h} "
                  f"actual={actual_w}x{actual_h}")

    def close(self):
        if self._cap is not None:
            self._cap.release()
            self._cap = None

    @property
    def is_opened(self) -> bool:
        return self._cap is not None and self._cap.isOpened()


class ScreenCapture(CaptureBackend):
    """
    屏幕捕获后端
    直接截取桌面画面，不依赖摄像头。
    支持全屏或指定区域捕获。

    后端选择：优先 mss（高性能），回退 PIL ImageGrab。
    """

    def __init__(self, config: CaptureConfig):
        self._fps = config.fps
        self._monitor: int = getattr(config, 'monitor', 0)  # 0=全屏, 1=主显示器
        self._region: Optional[tuple[int, int, int, int]] = getattr(config, 'region', None)
        self._backend: str = "mss"  # mss | pil
        self._sct = None

    def open(self) -> bool:
        # 尝试 mss
        try:
            import mss
            self._sct = mss.mss()
            monitor = self._sct.monitors[self._monitor] if self._monitor < len(self._sct.monitors) else self._sct.monitors[1]
            print(f"[Capture] Screen capture (mss): {monitor['width']}x{monitor['height']}")
            self._backend = "mss"
            return True
        except ImportError:
            pass

        # 回退 PIL
        try:
            from PIL import ImageGrab
            bbox = ImageGrab.grab().size
            print(f"[Capture] Screen capture (PIL): {bbox[0]}x{bbox[1]}")
            self._backend = "pil"
            return True
        except ImportError:
            print("[Capture] Neither mss nor PIL available. Install: pip install mss pillow")
            return False

    def read_frame(self) -> Optional[np.ndarray]:
        if self._backend == "mss" and self._sct is not None:
            try:
                import mss
                monitor = self._sct.monitors[self._monitor] if self._monitor < len(self._sct.monitors) else self._sct.monitors[1]
                if self._region:
                    region = {
                        "left": self._region[0], "top": self._region[1],
                        "width": self._region[2], "height": self._region[3],
                    }
                else:
                    region = monitor
                img = self._sct.grab(region)
                # BGRA → BGR
                frame = np.array(img, dtype=np.uint8)
                frame = cv2.cvtColor(frame, cv2.COLOR_BGRA2BGR)
                return frame
            except Exception as e:
                print(f"[Capture] mss grab error: {e}")
                return None

        elif self._backend == "pil":
            try:
                from PIL import ImageGrab
                bbox = self._region if self._region else None
                img = ImageGrab.grab(bbox=bbox)
                # PIL returns RGB
                frame = np.array(img, dtype=np.uint8)
                frame = cv2.cvtColor(frame, cv2.COLOR_RGB2BGR)
                return frame
            except Exception as e:
                print(f"[Capture] PIL grab error: {e}")
                return None

        return None

    def close(self):
        if self._sct is not None:
            try:
                self._sct.close()
            except Exception:
                pass
            self._sct = None

    @property
    def is_opened(self) -> bool:
        return self._sct is not None or self._backend == "pil"


def create_capture(config: CaptureConfig) -> CaptureBackend:
    """工厂函数：根据配置创建采集后端"""
    if config.backend == "directshow":
        return DirectShowCapture(config)
    elif config.backend == "screen":
        return ScreenCapture(config)
    raise ValueError(f"Unknown capture backend: {config.backend}")
