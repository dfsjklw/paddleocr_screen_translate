"""
Screen Translate — 主入口

启动 GUI 控制窗口和翻译流水线。
"""
import sys
import os

# 确保项目根目录在 sys.path 中
# 兼容 PyInstaller 打包：frozen 时用 sys._MEIPASS，否则用 __file__
if getattr(sys, 'frozen', False):
    _BASE_DIR = os.path.dirname(sys.executable)  # 打包后 config.yaml / 模型目录在 EXE 同级
else:
    _BASE_DIR = os.path.dirname(os.path.abspath(__file__))
if _BASE_DIR not in sys.path:
    sys.path.insert(0, _BASE_DIR)

import wx
from src.python.config.settings import load_config, AppConfig
from src.python.gui.main_window import MainWindow, TrayIcon
from src.python.gui.region_selector import RegionSelector
from src.python.gui.dpi_helper import dpi_scale
from src.python.capture.screenshot import capture_fullscreen
from src.python.overlay.overlay import OverlayWindow
from src.python.pipeline.pipeline import Pipeline
from src.python.i18n import init_locale, tr


class App(wx.App):
    def __init__(self, config: AppConfig, console_logger=None):
        self._config = config
        self._console_logger = console_logger
        self._pipeline: Pipeline = None
        self._overlay: OverlayWindow = None
        self._tray: TrayIcon = None
        self._window: MainWindow = None
        super().__init__(redirect=False)

    def OnInit(self):
        config = self._config

        # 初始化国际化
        init_locale(config)

        # 覆盖层窗口
        self._overlay = OverlayWindow(config.overlay)

        # 主窗口（先创建，以便 pipeline 可以回调它的方法）
        self._window = MainWindow(
            config,
            on_toggle_pause=self._toggle_pause,
            on_start=self._start_pipeline,
            console_log_dir=self._console_logger.log_dir if self._console_logger else None,
            on_stop=self._stop_pipeline,
            on_single_translate=self._single_translate,
            on_single_start=self._on_single_start,
            on_single_done=self._on_single_done,
            on_region_translate=self._region_translate,
            on_clear_overlay=self._clear_overlay,
            on_hold_hide_press=self._on_hold_hide_press,
            on_hold_hide_release=self._on_hold_hide_release,
            on_region_start=self._on_region_start,
            on_region_done=self._on_region_done,
            on_region_rt=self._on_region_rt,
        )

        # 设置 OCR 和翻译结果回调
        def on_ocr_result(cid, boxes, dms, rms):
            if self._window:
                self._window.update_ocr_result(cid, boxes, dms, rms)

        def on_translation_result(cid, pairs, tms):
            if self._window:
                self._window.update_translation_result(cid, pairs, tms)

        def on_image_preview(source, frame):
            if self._window:
                self._window.update_image_preview(source, frame)

        # 主流水线
        self._pipeline = Pipeline(
            config,
            overlay=self._overlay,
            on_status_change=self._on_status,
            on_cycle_complete=self._on_cycle,
            on_ocr_result=on_ocr_result,
            on_translation_result=on_translation_result,
            on_image_preview=on_image_preview,
        )

        self._window.Show(True)
        self.SetTopWindow(self._window)

        # 系统托盘
        self._tray = TrayIcon(self._window)

        # 窗口关闭事件
        self._window.Bind(wx.EVT_CLOSE, self._on_close)

        return True

    def _start_pipeline(self):
        """初始化并启动流水线"""
        if not self._pipeline.is_running:
            # 拦截：检查是否配置了摄像头
            if not self._window.is_camera_configured():
                wx.MessageBox(tr("dlg.no_camera_msg"),
                              tr("dlg.no_camera_title"),
                              wx.OK | wx.ICON_WARNING)
                return
            # 先将 GUI 上所有参数写回 config
            if self._window:
                self._window.sync_config_from_gui()
            # 将覆盖层配置同步到覆盖窗口
            self._overlay.apply_config(self._config.overlay)
            if not self._pipeline.init():
                wx.MessageBox(tr("dlg.init_failed"), tr("dlg.error_title"),
                              wx.OK | wx.ICON_ERROR)
                return
            # 更新 GUI 显示摄像头实际分辨率
            if self._window:
                actual_w = getattr(self._pipeline, '_camera_w', 0)
                actual_h = getattr(self._pipeline, '_camera_h', 0)
                if actual_w > 0 and actual_h > 0:
                    self._window.update_actual_camera_resolution(actual_w, actual_h)
            self._pipeline.start()

    def _single_translate(self):
        """执行单次翻译 — 使用全屏截图（Win32 GDI BitBlt）替代 OBS 虚拟摄像头"""
        if getattr(self, '_single_capture_in_progress', False):
            return
        self._single_capture_in_progress = True

        if self._window:
            self._window.sync_config_from_gui()
        self._overlay.apply_config(self._config.overlay)

        # 清除覆盖层，防止截图包含已翻译的文本
        self._overlay.clear()
        self._on_status("Overlay cleared")

        # 隐藏主窗口，避免截图包含 GUI 自身
        if self._window and self._window.IsShown():
            self._window.Hide()

        # 延迟 200ms 让窗口隐藏生效，然后截取全屏
        wx.CallLater(200, self._do_single_capture)

    def _do_single_capture(self):
        """截取全屏并启动翻译流水线"""
        try:
            frame = capture_fullscreen()
        except Exception as e:
            print(f"[Main] Fullscreen screenshot failed: {e}")
            self._on_status(f"Single: screenshot failed: {e}")
            if self._window:
                self._window.Show()
                self._window.Raise()
            self._single_capture_in_progress = False
            return

        # 恢复主窗口
        if self._window:
            self._window.Show()
            self._window.Raise()

        # 在后台线程中运行 OCR + 翻译 + 覆盖
        self._pipeline.run_fullscreen_translate(
            frame=frame,
            on_start=self._on_single_start,
            on_done=self._on_single_done,
        )

    def _region_translate(self):
        """执行划屏翻译 — 清除覆盖层，让用户选择屏幕区域"""
        # 1. 清除屏幕上的所有覆盖层
        self._overlay.clear()
        self._on_status("Overlay cleared")

        # 2. 隐藏主窗口以便选择屏幕区域
        if self._window and self._window.IsShown():
            self._window.Hide()

        # 3. 短暂延迟让覆盖层清除和窗口隐藏生效
        wx.CallLater(200, self._show_region_selector)

    def _show_region_selector(self):
        """显示区域选择器"""
        self._on_status("Region: selecting")
        RegionSelector(
            on_region_selected=self._on_region_selected,
            on_cancel=self._on_region_cancelled,
        )

    def _on_region_selected(self, left: int, top: int, width: int, height: int, frame):
        """用户完成区域选择"""
        import numpy as np

        # 恢复主窗口
        if self._window:
            self._window.Show()
            self._window.Raise()
            self._window.sync_config_from_gui()
        self._overlay.apply_config(self._config.overlay)

        # 在后台线程中运行 OCR + 翻译 + 覆盖
        self._pipeline.run_region_translate(
            frame=frame,
            region_left=left,
            region_top=top,
            on_start=self._on_region_start,
            on_done=self._on_region_done,
        )

    def _on_region_cancelled(self):
        """用户取消区域选择"""
        if self._window:
            self._window.Show()
            self._window.Raise()
        self._on_status("Ready")

    def _clear_overlay(self):
        """一键清除屏幕覆盖层（流水线继续运行，下一周期自动重绘）"""
        self._overlay.clear()
        self._on_status("Overlay cleared")

    def _on_hold_hide_press(self):
        """按住隐藏覆盖层（热键按下 / 按钮按下）"""
        self._overlay.push_to_hide()

    def _on_hold_hide_release(self):
        """松开恢复覆盖层（热键松开 / 按钮松开）"""
        self._overlay.release_show()

    def _on_region_start(self):
        """划屏翻译开始"""
        if self._window:
            self._window._region_in_progress = True
            wx.CallAfter(lambda: self._window._btn_region.Enable(False))

    def _on_region_done(self):
        """划屏翻译完成"""
        if self._window:
            self._window._region_in_progress = False
            wx.CallAfter(lambda: self._window._btn_region.Enable(True))

    def _on_region_rt(self):
        """区域实时翻译按钮回调"""
        # 已在运行 → 重新选择区域
        if self._pipeline.is_region_rt_running:
            self._pipeline.stop_region_rt()
            wx.CallLater(100, self._show_region_rt_selector)
        else:
            self._show_region_rt_selector()

    def _show_region_rt_selector(self):
        """显示区域选择器并启动区域实时翻译"""
        self._overlay.clear()
        self._on_status("Region: selecting")
        if self._window and self._window.IsShown():
            self._window.Hide()
        wx.CallLater(200, self._do_region_rt_select)

    def _do_region_rt_select(self):
        """显示 RegionSelector"""
        RegionSelector(
            on_region_selected=self._on_region_rt_selected,
            on_cancel=self._on_region_rt_cancelled,
        )

    def _on_region_rt_selected(self, left: int, top: int, width: int, height: int,
                                frame):
        """用户完成区域选择 — 启动区域实时翻译"""
        if self._window:
            self._window.Show()
            self._window.Raise()
            self._window.sync_config_from_gui()
        self._overlay.apply_config(self._config.overlay)
        if self._window:
            self._window._region_rt_running = True
        self._pipeline.start_region_rt(
            region_left=left, region_top=top,
            region_w=width, region_h=height,
        )

    def _on_region_rt_cancelled(self):
        """用户取消区域选择"""
        if self._window:
            self._window.Show()
            self._window.Raise()
        self._on_status("Ready")

    def _on_single_start(self):
        """单次翻译开始"""
        if self._window:
            self._window._single_in_progress = True
            wx.CallAfter(lambda: self._window._btn_single.Enable(False))

    def _on_single_done(self):
        """单次翻译完成"""
        self._single_capture_in_progress = False
        if self._window:
            self._window._single_in_progress = False
            wx.CallAfter(lambda: self._window._btn_single.Enable(True))

    def _toggle_pause(self):
        if self._pipeline.is_region_rt_running:
            self._pipeline.toggle_region_rt_pause()
        elif self._pipeline.is_running:
            self._pipeline.toggle_pause()

    def _stop_pipeline(self):
        if self._pipeline.is_region_rt_running:
            self._pipeline.stop_region_rt()
        else:
            self._pipeline.stop()
        if self._window:
            self._window.update_actual_camera_resolution(0, 0)

    def _on_status(self, status: str):
        if self._window:
            self._window.update_status(status)

    def _on_cycle(self, cycle):
        if self._window:
            self._window.update_cycle_info(cycle)

    def _on_close(self, event):
        """清理并退出"""
        self._pipeline.shutdown()

        # 清理键盘全局钩子 & 线程
        if self._window:
            self._window._unbind_hotkeys()
        try:
            import keyboard
            keyboard.unhook_all()
        except Exception:
            pass

        # 销毁覆盖层窗口（必须显式销毁，否则 wx.App 主循环不会退出）
        if self._overlay:
            # 同步隐藏：勿用 hide_overlay() 的 CallAfter 异步版本，
            # 否则回调可能在窗口销毁后才执行，访问已销毁对象
            self._overlay._hide_impl()
            self._overlay.Destroy()
            self._overlay = None

        # 销毁系统托盘
        if self._tray:
            self._tray.RemoveIcon()
            self._tray.Destroy()

        # 强制退出主循环（确保进程完全退出）
        wx.CallAfter(self.ExitMainLoop)
        event.Skip()


def main():
    # ── 控制台日志捕获（必须在任何 print 之前启动） ──
    _console_logger = None
    try:
        config_path = os.path.join(_BASE_DIR, "config.yaml")
        config = load_config(config_path)

        if config.console_logging.enabled:
            from src.python.logger.console_logger import ConsoleLogger
            # ConsoleLogger 使用内置路径解析，正确处理打包后 EXE 目录
            _console_logger = ConsoleLogger(max_days=config.console_logging.max_days)
            _console_logger.start()
    except Exception as e:
        print(f"[Main] ConsoleLogger init failed: {e}", file=sys.__stderr__)
        config_path = os.path.join(_BASE_DIR, "config.yaml")
        config = load_config(config_path)

    # DPI 感知 —— 应在创建任何窗口前设置。
    # 注: `import wx` 位于模块顶部，实际生效时机是 main() 中创建 App 之前；
    # screen_translate.manifest 已声明 PerMonitorV2，此处为双保险。
    # 关键: 用 shcore.SetProcessDpiAwareness(2) (Win8.1+), 而不是
    # user32.SetProcessDpiAwarenessContext (在 python.exe 上经常失败).
    # 进程变为 PER_MONITOR_AWARE 后:
    #   - wx 看到物理屏幕尺寸 (如 1920x1080)
    #   - SetSize() 使用物理像素
    #   - UpdateLayeredWindow 传入物理像素
    #   - 字体按原生 DPI 渲染 (如 120 DPI), 不再模糊
    if sys.platform == "win32":
        import ctypes
        try:
            ctypes.windll.shcore.SetProcessDpiAwareness(2)  # PROCESS_PER_MONITOR_AWARE
            print("[Main] shcore.SetProcessDpiAwareness(2) OK (PER_MONITOR_AWARE)")
        except Exception as _e:
            print(f"[Main] SetProcessDpiAwareness failed: {_e}")
        # 自检
        try:
            _aware = ctypes.c_int(0)
            ctypes.windll.shcore.GetProcessDpiAwareness(
                ctypes.c_void_p(-1), ctypes.byref(_aware),
            )
            print(f"[Main] Process DPI awareness = {_aware.value} "
                  f"({'UNAWARE!' if _aware.value == 0 else 'OK'})")
        except Exception as _e:
            print(f"[Main] Self-check skipped: {_e}")

    # ── 系统信息日志（屏幕尺寸、DPI） ──
    try:
        from src.python.capture.screenshot import (
            get_screen_size, get_dpi_info, get_virtual_screen_bounds,
        )
        phys_w, phys_h = get_screen_size()
        print(f"[Main] Physical screen: {phys_w}x{phys_h} (GetSystemMetrics)")

        virt = get_virtual_screen_bounds()
        print(f"[Main] Virtual screen: x={virt['x']} y={virt['y']} {virt['w']}x{virt['h']}")

        dpi = get_dpi_info()
        if "scale_percent" in dpi:
            print(f"[Main] DPI scaling: {dpi['scale_percent']}% (factor={dpi['scale_factor']})")
        if "system_dpi" in dpi:
            print(f"[Main] System DPI: {dpi['system_dpi']}")
    except Exception as e:
        print(f"[Main] Screen info query failed: {e}")

    try:
        _ds = dpi_scale()
        print(f"[Main] DPI scale: {_ds:.2f} ({_ds*100:.0f}%)")
    except Exception as e:
        print(f"[Main] DPI scale query failed: {e}")

    print(f"[Main] Config loaded: translator={config.translator.backend}")
    print(f"[Main] Translator: {config.translator.backend} @ {config.translator.llama.url}")
    print(f"[Main] Cycle interval: {config.pipeline.cycle_interval}s")
    print(f"[Main] UI language: {config.gui.ui_language}")

    # 启动应用
    print(f"[Main] Starting wx.App...")
    if sys.stdout: sys.stdout.flush()
    app = App(config, console_logger=_console_logger)
    print(f"[Main] wx.App started, entering MainLoop")
    if sys.stdout: sys.stdout.flush()
    app.MainLoop()
    print(f"[Main] MainLoop exited")
    if sys.stdout: sys.stdout.flush()


if __name__ == "__main__":
    try:
        main()
    except Exception as e:
        import traceback
        import os
        # 使用 _BASE_DIR（exe 所在目录），即 config.yaml 和模型目录位置
        base = _BASE_DIR
        error_log = os.path.join(base, "logs", "startup_error.log")
        os.makedirs(os.path.dirname(error_log), exist_ok=True)
        with open(error_log, "w", encoding="utf-8") as f:
            f.write(f"Startup error at {__import__('datetime').datetime.now().isoformat()}\n")
            f.write(f"Frozen: {getattr(sys, 'frozen', False)}\n")
            f.write(f"Executable: {sys.executable}\n")
            f.write(f"BASE_DIR: {_BASE_DIR}\n")
            traceback.print_exc(file=f)
        with open(error_log, "a", encoding="utf-8") as f:
            f.write(f"\nSys.path:\n")
            for p in sys.path:
                f.write(f"  {p}\n")
        print(f"[FATAL] Startup failed. Check {error_log}", file=sys.__stderr__)
        sys.exit(1)
