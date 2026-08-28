"""
capture/screenshot.py — 全屏截图工具（纯 Win32 GDI）

使用 Win32 GDI BitBlt + GetDIBits 实现屏幕截图，无需 PIL / mss 依赖。
返回 BGR numpy 数组，与 OpenCV / 流水线格式兼容。

从 gui/region_selector.py 提取的独立模块。
"""
import ctypes
import ctypes.wintypes
import os
import numpy as np
from typing import Optional


# ═══════════════════════════════════════════════════════════════════
#  Win32 GDI constants
# ═══════════════════════════════════════════════════════════════════

SRCCOPY = 0x00CC0020
DIB_RGB_COLORS = 0
BI_RGB = 0

# GDI function prototypes
_user32 = ctypes.windll.user32
_gdi32 = ctypes.windll.gdi32

_gdi32.CreateCompatibleDC.argtypes = [ctypes.wintypes.HDC]
_gdi32.CreateCompatibleDC.restype = ctypes.wintypes.HDC
_gdi32.CreateCompatibleBitmap.argtypes = [ctypes.wintypes.HDC, ctypes.c_int, ctypes.c_int]
_gdi32.CreateCompatibleBitmap.restype = ctypes.wintypes.HBITMAP
_gdi32.SelectObject.argtypes = [ctypes.wintypes.HDC, ctypes.wintypes.HGDIOBJ]
_gdi32.SelectObject.restype = ctypes.wintypes.HGDIOBJ
_gdi32.DeleteObject.argtypes = [ctypes.wintypes.HGDIOBJ]
_gdi32.DeleteObject.restype = ctypes.wintypes.BOOL
_gdi32.DeleteDC.argtypes = [ctypes.wintypes.HDC]
_gdi32.DeleteDC.restype = ctypes.wintypes.BOOL
_gdi32.BitBlt.argtypes = [
    ctypes.wintypes.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
    ctypes.wintypes.HDC, ctypes.c_int, ctypes.c_int, ctypes.wintypes.DWORD,
]
_gdi32.BitBlt.restype = ctypes.wintypes.BOOL
_gdi32.GetDIBits.argtypes = [
    ctypes.wintypes.HDC, ctypes.wintypes.HBITMAP, ctypes.wintypes.UINT,
    ctypes.wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p, ctypes.wintypes.UINT,
]
_gdi32.GetDIBits.restype = ctypes.c_int
_gdi32.CreateDCW.argtypes = [ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_void_p]
_gdi32.CreateDCW.restype = ctypes.wintypes.HDC

_user32.ReleaseDC.argtypes = [ctypes.wintypes.HWND, ctypes.wintypes.HDC]
_user32.ReleaseDC.restype = ctypes.c_int
_user32.GetDC.argtypes = [ctypes.wintypes.HWND]
_user32.GetDC.restype = ctypes.wintypes.HDC
_user32.GetSystemMetrics.argtypes = [ctypes.c_int]
_user32.GetSystemMetrics.restype = ctypes.c_int


class _BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", ctypes.wintypes.DWORD),
        ("biWidth", ctypes.wintypes.LONG),
        ("biHeight", ctypes.wintypes.LONG),
        ("biPlanes", ctypes.wintypes.WORD),
        ("biBitCount", ctypes.wintypes.WORD),
        ("biCompression", ctypes.wintypes.DWORD),
        ("biSizeImage", ctypes.wintypes.DWORD),
        ("biXPelsPerMeter", ctypes.wintypes.LONG),
        ("biYPelsPerMeter", ctypes.wintypes.LONG),
        ("biClrUsed", ctypes.wintypes.DWORD),
        ("biClrImportant", ctypes.wintypes.DWORD),
    ]


# ═══════════════════════════════════════════════════════════════════
#  Public API
# ═══════════════════════════════════════════════════════════════════

SM_CXSCREEN = 0
SM_CYSCREEN = 1

# GetDeviceCaps 常量 — DESKTOPHORZRES/VERTRES 返回真实物理像素,
# 不受 DPI 虚拟化影响 (跟 HORZRES/VERTRES 不同).
DESKTOPHORZRES = 118
DESKTOPVERTRES = 117

# 设置 GetDeviceCaps 的 argtypes/restype 防止 ctypes 在 64-bit 进程里出错
_gdi32.GetDeviceCaps.argtypes = [ctypes.wintypes.HDC, ctypes.c_int]
_gdi32.GetDeviceCaps.restype = ctypes.c_int


def get_screen_size() -> tuple[int, int]:
    """获取主显示器尺寸(真实物理像素)。

    重要: GetSystemMetrics(SM_CXSCREEN) 在 DPI-aware 进程里
    (SetProcessDpiAwarenessContext(-4) PER_MONITOR_AWARE_V2) 受
    DPI 虚拟化影响,返回的是逻辑像素 (= 物理 / DPI 缩放)。
    例如在 150% 缩放 + 1920x1080 物理屏幕上,返回的是 1280x720。

    必须用 GetDeviceCaps(hdc, DESKTOPHORZRES) 拿真实物理像素,
    才是覆盖层、摄像头分辨率、BitBlt 坐标应该用的尺寸。
    """
    hdc = _user32.GetDC(0)
    try:
        w = _gdi32.GetDeviceCaps(hdc, DESKTOPHORZRES)
        h = _gdi32.GetDeviceCaps(hdc, DESKTOPVERTRES)
    finally:
        _user32.ReleaseDC(0, hdc)
    return w, h


def capture_screen_region(x: int, y: int, w: int, h: int) -> np.ndarray:
    """
    使用 Win32 GDI（BitBlt + GetDIBits）截取屏幕区域。

    Args:
        x, y: 区域左上角屏幕坐标
        w, h: 区域宽高

    Returns:
        BGR numpy array, shape=(h, w, 3), dtype=np.uint8

    Raises:
        OSError: GDI 操作失败
    """
    hdc_screen = _gdi32.CreateDCW("DISPLAY", None, None, None)
    if not hdc_screen:
        raise OSError("CreateDCW('DISPLAY') failed")

    try:
        hdc_mem = _gdi32.CreateCompatibleDC(hdc_screen)
        if not hdc_mem:
            raise OSError("CreateCompatibleDC failed")

        try:
            hbmp = _gdi32.CreateCompatibleBitmap(hdc_screen, w, h)
            if not hbmp:
                raise OSError("CreateCompatibleBitmap failed")

            try:
                old_bmp = _gdi32.SelectObject(hdc_mem, hbmp)

                ok = _gdi32.BitBlt(hdc_mem, 0, 0, w, h,
                                   hdc_screen, x, y, SRCCOPY)
                if not ok:
                    raise OSError(f"BitBlt failed (err={ctypes.get_last_error()})")

                bi = _BITMAPINFOHEADER()
                bi.biSize = ctypes.sizeof(_BITMAPINFOHEADER)
                bi.biWidth = w
                bi.biHeight = -h  # negative = top-down DIB
                bi.biPlanes = 1
                bi.biBitCount = 32
                bi.biCompression = BI_RGB

                buf_size = w * h * 4
                buf = (ctypes.c_ubyte * buf_size)()

                lines = _gdi32.GetDIBits(
                    hdc_mem, hbmp, 0, h,
                    ctypes.byref(buf), ctypes.byref(bi), DIB_RGB_COLORS,
                )
                if lines == 0:
                    raise OSError(f"GetDIBits failed (err={ctypes.get_last_error()})")

                # BGRA byte buffer → numpy BGR
                # GetDIBits 32bpp BI_RGB 的内存布局即 BGRA，取前 3 通道就是 BGR，
                # 与 cv2.VideoCapture / OCR 预处理的 BGR 约定保持一致（勿再反转通道）。
                bgra = np.frombuffer(buf, dtype=np.uint8).reshape(h, w, 4)
                bgr = bgra[:, :, :3].copy()
                return bgr

            finally:
                _gdi32.SelectObject(hdc_mem, old_bmp)
                _gdi32.DeleteObject(hbmp)
        finally:
            _gdi32.DeleteDC(hdc_mem)
    finally:
        _gdi32.DeleteDC(hdc_screen)


def capture_fullscreen() -> np.ndarray:
    """截取全屏画面，返回 BGR numpy array。"""
    w, h = get_screen_size()
    print(f"[Screenshot] Fullscreen capture: {w}x{h} (GetDeviceCaps.DESKTOPHORZRES)")
    return capture_screen_region(0, 0, w, h)


def get_dpi_info() -> dict:
    """查询系统 DPI 缩放信息"""
    dpi = {}
    try:
        shcore = ctypes.windll.shcore
        _user32 = ctypes.windll.user32
        # 声明返回类型为句柄，避免 64 位下默认 c_int 截断
        _user32.MonitorFromPoint.restype = ctypes.wintypes.HANDLE
        monitor = _user32.MonitorFromPoint(
            ctypes.wintypes.POINT(0, 0), 0x00000001
        )
        scale = ctypes.c_uint32()
        shcore.GetScaleFactorForMonitor(monitor, ctypes.byref(scale))
        dpi["scale_percent"] = scale.value
        dpi["scale_factor"] = scale.value / 100.0
    except Exception as e:
        dpi["scale_percent_error"] = str(e)
    try:
        dpi_val = _user32.GetDpiForSystem()
        dpi["system_dpi"] = dpi_val
    except Exception as e:
        dpi["system_dpi_error"] = str(e)
    return dpi


def get_virtual_screen_bounds() -> dict:
    """获取虚拟屏幕边界（多显示器场景）

    SM_XVIRTUALSCREEN / SM_YVIRTUALSCREEN / SM_CXVIRTUALSCREEN / SM_CYVIRTUALSCREEN
    返回整个虚拟桌面的边界，包含所有显示器。
    """
    SM_XVIRTUALSCREEN = 76
    SM_YVIRTUALSCREEN = 77
    SM_CXVIRTUALSCREEN = 78
    SM_CYVIRTUALSCREEN = 79
    return {
        "x": _user32.GetSystemMetrics(SM_XVIRTUALSCREEN),
        "y": _user32.GetSystemMetrics(SM_YVIRTUALSCREEN),
        "w": _user32.GetSystemMetrics(SM_CXVIRTUALSCREEN),
        "h": _user32.GetSystemMetrics(SM_CYVIRTUALSCREEN),
    }


def get_obs_output_resolution() -> tuple[int, int] | None:
    """读取 OBS global.ini 配置文件，获取输出分辨率（OutputCX/OutputCY）

    Returns:
        (output_w, output_h) 或 None（OBS 未安装或配置文件不存在）
    """
    try:
        import configparser
        path = os.path.expandvars(r'%APPDATA%\obs-studio\global.ini')
        if not os.path.isfile(path):
            return None
        cfg = configparser.ConfigParser()
        cfg.read(path, encoding='utf-8')
        if not cfg.has_section('Video'):
            return None
        ow = cfg.getint('Video', 'OutputCX', fallback=0)
        oh = cfg.getint('Video', 'OutputCY', fallback=0)
        if ow <= 0 or oh <= 0:
            return None
        return (ow, oh)
    except Exception:
        return None
