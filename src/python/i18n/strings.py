"""
i18n/strings.py — 全部 UI 文本字符串（中英文）

每个 key 对应的 dict 必须包含 "en" 和 "zh" 两个键。
"""

STRINGS: dict[str, dict[str, str]] = {
    # ── 窗口标题 ──
    "app.title": {
        "en": "Screen Translate",
        "zh": "屏幕翻译",
    },

    # ── 按钮 ──
    "btn.start": {
        "en": "Start",
        "zh": "开始",
    },
    "btn.single": {
        "en": "Single",
        "zh": "单次翻译",
    },
    "btn.pause": {
        "en": "Pause",
        "zh": "暂停",
    },
    "btn.resume": {
        "en": "Resume",
        "zh": "继续",
    },
    "btn.stop": {
        "en": "Stop",
        "zh": "停止",
    },
    "btn.test": {
        "en": "Test",
        "zh": "测试",
    },
    "btn.apply_hotkeys": {
        "en": "Apply Hotkeys",
        "zh": "应用快捷键",
    },
    "btn.region_translate": {
        "en": "Region",
        "zh": "划屏翻译",
    },
    "btn.clear_overlay": {
        "en": "Clear",
        "zh": "清除覆盖层",
    },
    "btn.hold_hide": {
        "en": "Peek",
        "zh": "按住隐藏",
    },
    "btn.hold_hide_release": {
        "en": "Show",
        "zh": "恢复显示",
    },
    "btn.lang_toggle": {
        "en": "中",
        "zh": "EN",
    },

    # ── 缩放按钮 ──
    "downscale.on": {
        "en": "720p Downscale: ON",
        "zh": "720p 缩放: 开",
    },
    "downscale.off": {
        "en": "720p Downscale: OFF",
        "zh": "720p 缩放: 关",
    },

    # ── 小图放大按钮 ──
    "upscale.on": {
        "en": "Upscale Small Image: ON",
        "zh": "小图放大: 开",
    },
    "upscale.off": {
        "en": "Upscale Small Image: OFF",
        "zh": "小图放大: 关",
    },

    # ── 状态 ──
    "status.ready": {
        "en": "Ready",
        "zh": "就绪",
    },
    "status.running": {
        "en": "Running",
        "zh": "运行中",
    },
    "status.paused": {
        "en": "Paused",
        "zh": "已暂停",
    },
    "status.stopped": {
        "en": "Stopped",
        "zh": "已停止",
    },
    "status.initializing": {
        "en": "Initializing...",
        "zh": "初始化中…",
    },
    "status.single_init": {
        "en": "Single: initializing...",
        "zh": "单次: 初始化中…",
    },
    "status.single_capturing": {
        "en": "Single: capturing...",
        "zh": "单次: 截图中…",
    },
    "status.single_done": {
        "en": "Single: done",
        "zh": "单次: 完成",
    },
    "status.single_error": {
        "en": "Single: error: {error}",
        "zh": "单次: 错误: {error}",
    },
    "status.single_init_failed": {
        "en": "Single: init failed",
        "zh": "单次: 初始化失败",
    },
    "status.region_init": {
        "en": "Region: initializing...",
        "zh": "划屏: 初始化中…",
    },
    "status.region_capturing": {
        "en": "Region: capturing...",
        "zh": "划屏: 截图中…",
    },
    "status.region_done": {
        "en": "Region: done",
        "zh": "划屏: 完成",
    },
    "status.region_error": {
        "en": "Region: error: {error}",
        "zh": "划屏: 错误: {error}",
    },
    "status.region_init_failed": {
        "en": "Region: init failed",
        "zh": "划屏: 初始化失败",
    },
    "status.region_selecting": {
        "en": "Region: drag to select area (ESC to cancel)",
        "zh": "划屏: 拖动选择区域 (ESC 取消)",
    },
    "status.overlay_cleared": {
        "en": "Overlay cleared",
        "zh": "覆盖层已清除",
    },
    "status.error": {
        "en": "Error: {error}",
        "zh": "错误: {error}",
    },
    "status.warning_ocr": {
        "en": "Warning: OCR init failed",
        "zh": "警告: OCR 初始化失败",
    },
    "status.label": {
        "en": "Status: {status}",
        "zh": "状态: {status}",
    },

    # ── 区块标题 ──
    "section.basic": {
        "en": "Basic",
        "zh": "基础设置",
    },
    "section.detection": {
        "en": "Detection",
        "zh": "检测参数",
    },
    "section.recognition": {
        "en": "Recognition",
        "zh": "识别过滤",
    },
    "section.ocr": {
        "en": "OCR ({engine})",
        "zh": "OCR ({engine})",
    },
    "section.translator": {
        "en": "Translator (llama.cpp)",
        "zh": "翻译器 (llama.cpp)",
    },
    "section.overlay": {
        "en": "Overlay",
        "zh": "覆盖层",
    },
    "section.capture": {
        "en": "Capture",
        "zh": "采集",
    },
    "section.hotkeys": {
        "en": "Hotkeys",
        "zh": "快捷键",
    },
    "section.logging": {
        "en": "Logging",
        "zh": "日志",
    },
    "section.live_result": {
        "en": "Live OCR & Translation",
        "zh": "实时识别与翻译",
    },

    # ── 字段标签 ──
    "field.llama_url": {
        "en": "llama.cpp URL:",
        "zh": "llama.cpp 地址:",
    },
    "section.prompt_template": {
        "en": "Prompt Template",
        "zh": "提示词模板",
    },
    "field.prompt_hint": {
        "en": "Use {text} as placeholder for the text to translate",
        "zh": "使用 {text} 作为待翻译文本的占位符",
    },
    "field.cycle_interval": {
        "en": "Cycle interval (s):",
        "zh": "周期间隔 (秒):",
    },
    "field.min_confidence": {
        "en": "Min confidence:",
        "zh": "最小置信度:",
    },
    "field.det_box_thresh": {
        "en": "Box thresh:",
        "zh": "检测框阈值:",
    },
    "field.det_binary_thresh": {
        "en": "Binary thresh:",
        "zh": "二值化阈值:",
    },
    "field.rec_char_thresh": {
        "en": "Char thresh:",
        "zh": "字符阈值:",
    },
    "field.rec_block_thresh": {
        "en": "Block thresh:",
        "zh": "文本块阈值:",
    },
    "field.dict_name": {
        "en": "Dictionary:",
        "zh": "字典:",
    },
    "field.timeout": {
        "en": "Timeout (s):",
        "zh": "超时 (秒):",
    },
    "field.max_retries": {
        "en": "Max retries:",
        "zh": "最大重试:",
    },
    "field.parallel": {
        "en": "Parallel:",
        "zh": "并行数:",
    },
    "field.temperature": {
        "en": "Temperature:",
        "zh": "温度:",
    },
    "field.top_k": {
        "en": "Top-K:",
        "zh": "Top-K:",
    },
    "field.top_p": {
        "en": "Top-P:",
        "zh": "Top-P:",
    },
    "field.repeat_penalty": {
        "en": "Repeat penalty:",
        "zh": "重复惩罚:",
    },
    "field.n_predict": {
        "en": "N predict:",
        "zh": "预测长度:",
    },
    "field.font_size": {
        "en": "Font size:",
        "zh": "字体大小:",
    },
    "field.min_font_size": {
        "en": "Min font size:",
        "zh": "最小字体:",
    },
    "field.stack_shrink": {
        "en": "Auto-shrink overlap:",
        "zh": "自动缩小重叠:",
    },
    "field.bg_opacity": {
        "en": "BG opacity:",
        "zh": "背景透明度:",
    },
    "field.bg_color": {
        "en": "BG color:",
        "zh": "背景颜色:",
    },
    "field.font_family": {
        "en": "Font family:",
        "zh": "字体:",
    },
    "field.text_color": {
        "en": "Text color:",
        "zh": "文字颜色:",
    },
    "field.backend": {
        "en": "Backend:",
        "zh": "采集端:",
    },
    "field.camera_index": {
        "en": "Camera index:",
        "zh": "摄像头索引:",
    },
    "field.fps": {
        "en": "FPS:",
        "zh": "帧率:",
    },
    "field.hotkey_single": {
        "en": "Single Shot:",
        "zh": "单次翻译:",
    },
    "field.hotkey_pause": {
        "en": "Pause/Resume:",
        "zh": "暂停/继续:",
    },
    "field.hotkey_quit": {
        "en": "Quit:",
        "zh": "退出:",
    },
    "field.hotkey_region": {
        "en": "Region Trans:",
        "zh": "划屏翻译:",
    },
    "field.hotkey_clear": {
        "en": "Clear Overlay:",
        "zh": "清除覆盖层:",
    },
    "field.hotkey_hold_hide": {
        "en": "Hold Hide:",
        "zh": "按住隐藏:",
    },

    # ── 复选框 ──
    "cb.exclude_capture": {
        "en": "Exclude overlay from capture (anti-pollution)",
        "zh": "从采集中排除覆盖层 (防污染)",
    },
    "cb.logging": {
        "en": "Enable cycle logging",
        "zh": "启用周期日志",
    },
    "cb.console_logging": {
        "en": "Enable console log capture",
        "zh": "启用控制台日志捕获",
    },
    "btn.open_log_folder": {
        "en": "Open Log Folder",
        "zh": "打开日志文件夹",
    },
    "label.console_log_path": {
        "en": "Console log: {path}",
        "zh": "控制台日志: {path}",
    },
    "label.console_log_hint": {
        "en": "All console output (print, errors, stack traces) is saved to this file.\nUse it to diagnose crashes in the packaged EXE.",
        "zh": "所有控制台输出（print、错误、堆栈追踪）都保存在此文件中。\n用于排查打包后 EXE 的运行时崩溃问题。",
    },

    # ── 工具提示 ──
    "tooltip.single": {
        "en": "Single-shot translation (capture one frame, OCR, translate, overlay)",
        "zh": "单次翻译 (截取一帧 → OCR → 翻译 → 覆盖显示)",
    },
    "tooltip.region": {
        "en": "Region translation — drag to select screen area, OCR, translate, overlay at original position",
        "zh": "划屏翻译 — 拖动选择屏幕区域 → OCR → 翻译 → 原位覆盖显示",
    },
    "tooltip.clear_overlay": {
        "en": "Clear all overlay text from the screen",
        "zh": "清除屏幕上所有覆盖层文字",
    },
    "tooltip.hold_hide": {
        "en": "Hold to hide overlay, release to show (or click to toggle)",
        "zh": "按住隐藏覆盖层，松开恢复（也可点击切换）",
    },

    # ── 快捷键提示 ──
    "hotkey.label": {
        "en": "Hotkeys: {single}=Single, {region}=Region, {region_rt}=RegionRT, {clear}=Clear, {pause}=Pause, {holdhide}=Hide, {quit}=Quit",
        "zh": "快捷键: {single}=单次, {region}=划屏, {region_rt}=区域实时, {clear}=清除, {pause}=暂停, {holdhide}=按住隐藏, {quit}=退出",
    },

    # ── 对话框消息 ──
    "dlg.init_failed": {
        "en": "Pipeline init failed. Check logs.",
        "zh": "流水线初始化失败，请检查日志。",
    },
    "dlg.error_title": {
        "en": "Error",
        "zh": "错误",
    },
    "dlg.warning_title": {
        "en": "Warning",
        "zh": "警告",
    },
    "dlg.enter_url": {
        "en": "Please enter a URL first.",
        "zh": "请先输入 URL。",
    },
    "dlg.hotkey_empty": {
        "en": "All hotkey fields must be non-empty.",
        "zh": "所有快捷键字段不能为空。",
    },
    "dlg.hotkey_duplicate": {
        "en": "Hotkeys must be unique (no duplicates).",
        "zh": "快捷键必须唯一（不能重复）。",
    },
    "dlg.hotkey_invalid_title": {
        "en": "Invalid Hotkey",
        "zh": "无效快捷键",
    },
    "dlg.test_ok_title": {
        "en": "Test OK",
        "zh": "测试成功",
    },
    "dlg.test_failed_title": {
        "en": "Test Failed",
        "zh": "测试失败",
    },
    "dlg.connection_success": {
        "en": "Connection successful!\n\nServer response:\n{data}",
        "zh": "连接成功！\n\n服务器响应:\n{data}",
    },
    "dlg.connection_unexpected": {
        "en": "Server responded but status is unexpected:\n{data}",
        "zh": "服务器有响应但状态异常:\n{data}",
    },
    "dlg.connection_failed": {
        "en": "Connection failed: Cannot reach the server.\n\nPlease check:\n• The URL is correct\n• llama.cpp server is running\n• No firewall is blocking the connection",
        "zh": "连接失败: 无法访问服务器。\n\n请检查:\n• URL 是否正确\n• llama.cpp 服务是否在运行\n• 防火墙是否阻止了连接",
    },
    "dlg.connection_timeout": {
        "en": "Connection timed out.\n\nThe server did not respond within 5 seconds.",
        "zh": "连接超时。\n\n服务器在 5 秒内未响应。",
    },
    "dlg.test_error": {
        "en": "Test failed with error:\n{error_type}: {error_msg}",
        "zh": "测试失败，错误信息:\n{error_type}: {error_msg}",
    },

    # ── 托盘菜单 ──
    "tray.show_hide": {
        "en": "Show/Hide",
        "zh": "显示/隐藏",
    },
    "tray.quit": {
        "en": "Quit",
        "zh": "退出",
    },

    # ── 选项卡标签 ──
    "tab.control": {
        "en": "🎛  Control",
        "zh": "🎛  控制",
    },
    "tab.ocr": {
        "en": "🔍  OCR",
        "zh": "🔍  OCR",
    },
    "tab.translator": {
        "en": "🌐  Translator",
        "zh": "🌐  翻译器",
    },
    "tab.overlay": {
        "en": "🖼  Overlay",
        "zh": "🖼  覆盖层",
    },
    "tab.capture": {
        "en": "📷  Capture",
        "zh": "📷  采集",
    },
    "tab.hotkeys": {
        "en": "⌨  Hotkeys",
        "zh": "⌨  快捷键",
    },
    "tab.logging": {
        "en": "📋  Logging",
        "zh": "📋  日志",
    },
    "tab.result": {
        "en": "📊  Results",
        "zh": "📊  结果",
    },
    "tab.image_preview": {
        "en": "📷  Image Preview",
        "zh": "📷  输入图像",
    },

    # ── 图片预览区域标签 ──
    "image_preview.single": {
        "en": "Single Capture",
        "zh": "单次截图",
    },
    "image_preview.region": {
        "en": "Region Capture",
        "zh": "划屏截图",
    },
    "image_preview.region_rt": {
        "en": "Region Real-Time Capture",
        "zh": "区域实时截图",
    },
    "image_preview.continuous": {
        "en": "Continuous Capture",
        "zh": "连续采集",
    },
    "image_preview.no_image": {
        "en": "(No image captured yet)",
        "zh": "(暂无图像)",
    },

    # ── 结果区域占位 ──
    "result.cycle_header": {
        "en": "Cycle #{id} — OCR ({count} boxes) | Det: {det}ms  Rec: {rec}ms  Total: {total}ms",
        "zh": "周期 #{id} — OCR ({count} 框) | 检测: {det}ms  识别: {rec}ms  总计: {total}ms",
    },
    "result.trans_header": {
        "en": "Cycle #{id} — Translation ({count} items) | Total: {total}ms",
        "zh": "周期 #{id} — 翻译 ({count} 项) | 总计: {total}ms",
    },

    # ── 控制台日志 ──
    "dlg.log_dir_not_found": {
        "en": "Log directory not found:\n{path}",
        "zh": "日志目录不存在:\n{path}",
    },
    "dlg.open_folder_error": {
        "en": "Failed to open log folder:\n{error}",
        "zh": "打开日志文件夹失败:\n{error}",
    },

    # ── 划屏翻译区域选择器 ──
    "region.instructions": {
        "en": "Click and drag to select a region for translation\nPress ESC or right-click to cancel",
        "zh": "点击并拖动选择要翻译的区域\n按 ESC 或右键取消",
    },
    "region.dimensions": {
        "en": "{w} x {h}",
        "zh": "{w} x {h}",
    },

    # ── 区域实时翻译 ──
    "btn.region_rt": {
        "en": "Region Real-Time",
        "zh": "区域实时翻译",
    },
    "tooltip.region_rt": {
        "en": "Select a region for continuous real-time translation\nClick again to re-select region",
        "zh": "选择区域进行连续实时翻译\n再次点击可重新选择区域",
    },
    "status.region_rt_init": {
        "en": "Region RT: initializing...",
        "zh": "区域实时: 初始化中…",
    },
    "status.region_rt_running": {
        "en": "Region RT: running",
        "zh": "区域实时: 运行中",
    },
    "status.region_rt_paused": {
        "en": "Region RT: paused",
        "zh": "区域实时: 已暂停",
    },
    "status.region_rt_stopped": {
        "en": "Region RT: stopped",
        "zh": "区域实时: 已停止",
    },
    "status.region_rt_error": {
        "en": "Region RT: error: {error}",
        "zh": "区域实时: 错误: {error}",
    },
    "status.region_rt_init_failed": {
        "en": "Region RT: init failed",
        "zh": "区域实时: 初始化失败",
    },
    "status.region_selecting": {
        "en": "Region: selecting",
        "zh": "区域: 选择中",
    },
    "field.hotkey_region_rt": {
        "en": "Region RT Hotkey",
        "zh": "区域实时翻译快捷键",
    },

    # ── OCR 引擎信息 ──
    "engine.info": {
        "en": "PP-OCRv6 ONNX Runtime",
        "zh": "PP-OCRv6 ONNX Runtime",
    },
    "engine.model_hint": {
        "en": "{det} / {rec} — ONNX inference",
        "zh": "{det} / {rec} — ONNX 推理引擎",
    },

    # ── 结果区域 ──
    "result.trimmed": {
        "en": "... (older results trimmed) ...",
        "zh": "…（已截断早期结果）…",
    },

    # ── 状态栏周期信息 ──
    "cycle.info": {
        "en": "Cycle #{id}: {count} boxes, Total: {total}ms | Cap: {cap}ms | OCR: {ocr}ms | Trans: {trans}ms",
        "zh": "周期 #{id}: {count} 个文本框, 总计: {total}ms | 采集: {cap}ms | OCR: {ocr}ms | 翻译: {trans}ms",
    },
    "cycle.skipped": {
        "en": "Cycle #{id}: SKIPPED ({reason})",
        "zh": "周期 #{id}: 已跳过 ({reason})",
    },

    # ── 区域选择器 ──
    "region_selector.title": {
        "en": "Region Selector",
        "zh": "区域选择器",
    },

    # ── 托盘图标提示 ──
    "tray.tooltip": {
        "en": "Screen Translate",
        "zh": "屏幕翻译",
    },

    # ── 摄像头分辨率不匹配 ──
    "dlg.camera_resolution_mismatch": {
        "en": "Camera resolution ({cam_w}x{cam_h}) differs from screen resolution ({scr_w}x{scr_h}).\n\nThis may cause overlay position offset:\n• Camera < Screen → overlay shifted top-left\n• Camera > Screen → overlay shifted bottom-right\n\nContinue using this camera?",
        "zh": "摄像头分辨率 ({cam_w}x{cam_h})\n与屏幕分辨率 ({scr_w}x{scr_h}) 不一致。\n\n可能导致覆盖层位置偏移：\n• 摄像头<屏幕 → 覆盖层偏左上\n• 摄像头>屏幕 → 覆盖层偏右下\n\n是否继续使用此摄像头？",
    },
    "dlg.camera_resolution_title": {
        "en": "Resolution Mismatch",
        "zh": "分辨率不一致",
    },
    "dlg.camera_scale_prompt": {
        "en": "Enable automatic coordinate scaling?\n\nOCRomapping: overlay pos = OCR pos × (screen resolution / camera resolution)\n\n• Only affects real-time (continuous) translation mode\n• Region / Single shot translations are NOT affected (use direct screen capture)",
        "zh": "是否启用坐标自动缩放？\n\n缩放公式：覆盖层坐标 = OCR坐标 × (屏幕分辨率 / 摄像头分辨率)\n\n• 仅在实时翻译（连续）模式下生效\n• 划屏/单次翻译不受影响（使用直接截屏）",
    },
    "dlg.camera_scale_title": {
        "en": "Coordinate Scaling",
        "zh": "坐标缩放",
    },
    "dlg.camera_scale_yes": {
        "en": "Enable Scaling",
        "zh": "启用缩放",
    },
    "dlg.camera_scale_no": {
        "en": "Don't Enable",
        "zh": "不启用",
    },
    "dlg.camera_scale_screen_res": {
        "en": "Open at Screen Resolution ({w}x{h})",
        "zh": "按屏幕分辨率打开 ({w}x{h})",
    },
    "dlg.camera_countdown": {
        "en": "Auto-selecting in {s}s...",
        "zh": "{s} 秒后自动选择…",
    },

    # ── 语言切换按钮提示 ──
    "btn.lang_toggle_tooltip": {
        "en": "Switch UI language / 切换界面语言",
        "zh": "Switch UI language / 切换界面语言",
    },

    # ── 测试连接中提示 ──
    "test.connecting": {
        "en": "...",
        "zh": "…",
    },

    # ── 摄像头扫描 ──
    "btn.scan_cameras": {
        "en": "Scan Cameras",
        "zh": "扫描摄像头",
    },
    "btn.scanning": {
        "en": "Scanning...",
        "zh": "扫描中…",
    },
    "field.select_camera": {
        "en": "Camera:",
        "zh": "摄像头:",
    },
    "camera.none_found": {
        "en": "(No cameras found)",
        "zh": "(未发现摄像头)",
    },
    "dlg.no_camera_title": {
        "en": "No Camera Selected",
        "zh": "未选择摄像头",
    },
    "dlg.no_camera_msg": {
        "en": "Please select a camera in the Capture tab before starting real-time translation.\n\n1. Go to the Capture tab\n2. Click \"Scan Cameras\"\n3. Select a camera from the dropdown\n4. Then try again",
        "zh": "在启动实时翻译前，请先在「采集」选项卡中选择摄像头。\n\n1. 切换到「采集」选项卡\n2. 点击「扫描摄像头」\n3. 从下拉框中选择一个摄像头\n4. 然后重试",
    },
    "camera.scan_result": {
        "en": "Found {count} camera(s)",
        "zh": "发现 {count} 个摄像头",
    },
    "camera.scan_failed": {
        "en": "Camera scan failed: {error}",
        "zh": "摄像头扫描失败: {error}",
    },
}
