"""
logger/coordinate_logger.py — 坐标调试日志模块

记录每个翻译周期中 OCR 文本框和覆盖层项的原始/最终坐标，
以及系统屏幕尺寸、DPI 缩放信息，用于诊断覆盖层偏移问题。
"""
import json
import os
import ctypes
import ctypes.wintypes
from datetime import datetime, timezone
from typing import Optional

from . import MAX_LOG_SIZE, rotate_log_if_needed


class CoordinateLogger:
    """
    坐标调试日志器

    写入 logs/coordinate_debug.jsonl，每行一个 JSON 记录。
    独立于 CycleLogger，专注于坐标/位置相关的诊断信息。
    """

    def __init__(self, log_dir: str):
        self._log_path = os.path.join(log_dir, "coordinate_debug.jsonl")
        os.makedirs(log_dir, exist_ok=True)
        # 打开前检查轮转，避免旧日志无限增长
        rotate_log_if_needed(self._log_path)
        self._file = open(self._log_path, "a", encoding="utf-8")
        self._size = os.path.getsize(self._log_path) if os.path.exists(self._log_path) else 0
        self._record_id = 0

    def record(
        self,
        mode: str,
        screen_info: Optional[dict] = None,
        ocr_boxes: Optional[list[dict]] = None,
        overlay_items: Optional[list[dict]] = None,
        region_offset: Optional[tuple[int, int]] = None,
        dpi_info: Optional[dict] = None,
        frame_size: Optional[tuple[int, int]] = None,
        overlay_window_size: Optional[tuple[int, int]] = None,
        extra: Optional[dict] = None,
    ):
        """
        记录一条坐标调试记录。

        Args:
            mode: "continuous" / "single" / "region" / "calibration"
            screen_info: 屏幕尺寸信息 (get_system_metrics, wx_display 等)
            ocr_boxes: OCR 文本框列表，每项包含 {"index", "text", "bbox": [x,y,w,h], "points"}
            overlay_items: 覆盖层项列表，每项包含 {"index", "text", "x", "y", "w", "h"}
            region_offset: 划屏翻译的 (region_left, region_top)
            dpi_info: DPI 缩放信息
            frame_size: OCR 输入图像的 (宽, 高)
            overlay_window_size: 覆盖层窗口的 (宽, 高)
            extra: 额外诊断信息
        """
        self._record_id += 1
        record = {
            "record_id": self._record_id,
            "timestamp": datetime.now(timezone.utc).isoformat(),
            "mode": mode,
        }
        if screen_info is not None:
            record["screen_info"] = screen_info
        if ocr_boxes is not None:
            record["ocr_boxes"] = ocr_boxes
        if overlay_items is not None:
            record["overlay_items"] = overlay_items
        if region_offset is not None:
            record["region_offset"] = {
                "left": region_offset[0],
                "top": region_offset[1],
            }
        if dpi_info is not None:
            record["dpi_info"] = dpi_info
        if frame_size is not None:
            record["frame_size"] = {"w": frame_size[0], "h": frame_size[1]}
        if overlay_window_size is not None:
            record["overlay_window_size"] = {"w": overlay_window_size[0], "h": overlay_window_size[1]}
        if extra is not None:
            record["extra"] = extra

        line = json.dumps(record, ensure_ascii=False)
        self._file.write(line + "\n")
        self._file.flush()
        # 累计大小超过上限时轮转并重新打开
        self._size += len(line.encode("utf-8")) + 1
        if self._size > MAX_LOG_SIZE:
            self._file.close()
            rotate_log_if_needed(self._log_path)
            self._file = open(self._log_path, "a", encoding="utf-8")
            self._size = 0

    def close(self):
        if self._file:
            self._file.close()
            self._file = None


def get_screen_info() -> dict:
    """收集多个来源的屏幕尺寸信息，用于诊断坐标偏差"""
    info = {}

    # GetSystemMetrics (物理像素)
    try:
        _user32 = ctypes.windll.user32
        SM_CXSCREEN = 0
        SM_CYSCREEN = 1
        info["get_system_metrics"] = {
            "w": _user32.GetSystemMetrics(SM_CXSCREEN),
            "h": _user32.GetSystemMetrics(SM_CYSCREEN),
        }
    except Exception as e:
        info["get_system_metrics"] = {"error": str(e)}

    # Virtual screen (多显示器)
    try:
        SM_XVIRTUALSCREEN = 76
        SM_YVIRTUALSCREEN = 77
        SM_CXVIRTUALSCREEN = 78
        SM_CYVIRTUALSCREEN = 79
        info["virtual_screen"] = {
            "x": _user32.GetSystemMetrics(SM_XVIRTUALSCREEN),
            "y": _user32.GetSystemMetrics(SM_YVIRTUALSCREEN),
            "w": _user32.GetSystemMetrics(SM_CXVIRTUALSCREEN),
            "h": _user32.GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    except Exception as e:
        info["virtual_screen"] = {"error": str(e)}

    return info


def get_dpi_info() -> dict:
    """查询系统 DPI 缩放信息"""
    dpi = {}

    # 通过 shcore.GetScaleFactorForMonitor 获取缩放
    try:
        shcore = ctypes.windll.shcore
        # 主显示器
        _user32 = ctypes.windll.user32
        # 声明返回类型为句柄，避免 64 位下默认 c_int 截断
        _user32.MonitorFromPoint.restype = ctypes.wintypes.HANDLE
        monitor = _user32.MonitorFromPoint(
            ctypes.wintypes.POINT(0, 0), 0x00000001  # MONITOR_DEFAULTTONEAREST
        )
        scale = ctypes.c_uint32()
        shcore.GetScaleFactorForMonitor(monitor, ctypes.byref(scale))
        dpi["scale_percent"] = scale.value
        dpi["scale_factor"] = scale.value / 100.0
    except Exception as e:
        dpi["scale_percent_error"] = str(e)

    # 通过 GetDpiForSystem 获取 DPI
    try:
        _user32 = ctypes.windll.user32
        dpi_val = _user32.GetDpiForSystem()
        dpi["system_dpi"] = dpi_val
    except Exception as e:
        dpi["system_dpi_error"] = str(e)

    return dpi
