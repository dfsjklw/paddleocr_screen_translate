"""
gui/dpi_helper.py — DPI utility for PER_MONITOR_AWARE processes.

main.py 用 shcore.SetProcessDpiAwareness(2) 将进程设为 PER_MONITOR_AWARE。
在该模式下所有坐标系统一为物理像素, 不需要逻辑↔物理转换。

本模块提供:
  - dpi_scale(): 返回当前显示器缩放因子 (1.25 = 125%, 1.5 = 150%)
    供日志记录等非布局用途使用。
"""
import sys

_dpi_scale: float = 1.0


def _compute_dpi_scale() -> float:
    """查询主显示器 DPI 缩放因子 (shcore.GetScaleFactorForMonitor)"""
    if sys.platform != "win32":
        return 1.0
    try:
        import ctypes
        import ctypes.wintypes
        shcore = ctypes.windll.shcore
        user32 = ctypes.windll.user32
        # 声明返回类型为句柄，避免 64 位下默认 c_int 截断
        user32.MonitorFromPoint.restype = ctypes.wintypes.HANDLE
        monitor = user32.MonitorFromPoint(
            ctypes.wintypes.POINT(0, 0), 0x00000001
        )
        scale = ctypes.c_uint32()
        shcore.GetScaleFactorForMonitor(monitor, ctypes.byref(scale))
        return max(1.0, scale.value / 100.0)
    except Exception:
        return 1.0


_dpi_scale = _compute_dpi_scale()


def dpi_scale() -> float:
    """返回缩放因子 (1.0 = 100%, 1.25 = 125%, 1.5 = 150%)"""
    return _dpi_scale
