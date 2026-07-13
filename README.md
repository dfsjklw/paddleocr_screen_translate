# Screen Translate

> 实时屏幕翻译工具 — 截图 → OCR 识别 → 翻译 → 覆盖显示，全流程自动化

基于 **PP-OCRv6 ONNX Runtime** 进行光学字符识别，llama.cpp 提供本地大模型翻译，wxPython 构建桌面 GUI。支持实时与单次翻译、划屏翻译、区域实时翻译、差异检测跳过、中英文 UI 切换。

---

## 功能特性

### 翻译模式

- **实时翻译** — 周期性捕获摄像头帧，自动 OCR + 翻译 + 覆盖（需先选择摄像头）
- **区域实时翻译** — 用户划定屏幕区域，对该区域做周期性 OCR + 翻译，翻译文本整合后显示在区域下方
- **单次翻译** — 快捷键一键触发单帧翻译，无需启动实时流水线
- **划屏翻译** — 选择屏幕区域，对该区域进行一次 OCR + 翻译 + 原位覆盖

### 核心能力

- **OCR 引擎** — PP-OCRv6 ONNX Runtime 推理，检测+识别全流程加速
- **DirectML GPU 加速** — 可选启用 ONNX DirectML GPU 推理 (Windows 10+)，显著提升 OCR 速度
- **本地大模型翻译** — 通过 llama.cpp HTTP API 调用本地 LLM 翻译
- **智能文本整合** — 区域实时翻译模式下，水平相邻文本合并为一行（空格隔开），垂直文本另起一行
- **字号自适应** — 覆盖层超出屏幕下边缘时自动缩小字号；小于下限时移至区域上方
- **差异检测** — 帧内容无变化时自动跳过 OCR/翻译，降低 CPU 负载
- **720p 缩放** — 可选（默认关闭），将长边缩放至 720px 后再 OCR，平衡速度与精度

### 覆盖层

- **防污染** — `WDA_EXCLUDEFROMCAPTURE` 使覆盖层对 DXGI 捕获不可见
- **配置** — 支持背景不透明度、背景颜色、文字颜色、字体大小等实时调节
- **按需显示** — 仅在翻译内容到达时显示覆盖窗口，空时自动隐藏，避免干扰任务栏
- **单次渲染** — 区域实时翻译模式下覆盖层只渲染一次（无闪烁）

### 用户体验

- **高 DPI 支持** — Per-Monitor DPI Aware，在 Windows 125%/150%/200% 缩放下字体清晰、控件无拉伸
- **摄像头拦截** — 未选择摄像头时点击实时翻译会被拦截，引导用户先配置摄像头
- **i18n 国际化** — 中英文 UI 一键切换
- **系统托盘** — 最小化到托盘，支持快捷键全局操控
- **快捷键** — 全功能快捷键绑定，可在 GUI 中自定义
- **离线运行** — 所有模型文件本地存储，无需联网

---

## 技术栈

| 层级 | 技术 | 说明 |
|---|---|---|
| **GUI 框架** | [wxPython 4.2+](https://wxpython.org/) | 跨平台桌面界面，现代扁平风格 |
| **OCR 引擎** | PP-OCRv6 + ONNX Runtime | 端到端文本检测+识别，可选 DirectML GPU 加速 |
| **GPU 加速** | ONNX DirectML (`onnxruntime-directml`) | 可选 GPU 推理加速 |
| **翻译后端** | [llama.cpp](https://github.com/ggerganov/llama.cpp) | 本地大模型 HTTP API，支持任意 GGUF 模型 |
| **图像处理** | OpenCV, NumPy, Pillow | 帧采集、预处理、颜色转换 |
| **配置系统** | YAML + Python dataclass | 类型安全配置，自动验证与路径解析 |
| **构建打包** | PyInstaller | 一键打包为独立 .exe |

---

## 架构

```
Screen Translate
├── main.py                         # 应用入口，DPI 初始化，启动 wx.App
├── screen_translate.manifest       # Windows DPI 感知 manifest
├── config.yaml                     # 运行时配置
└── src/python/
    ├── config/settings.py          # YAML 配置加载 → AppConfig dataclass
    ├── capture/
    │   ├── capture.py              # 图像采集层 (DirectShow 摄像头)
    │   └── screenshot.py           # Win32 GDI 全屏截图工具 + DPI 查询
    ├── ocr/
    │   ├── __init__.py             # OCR 模块入口 + 工厂函数
    │   ├── types.py                # TextBox / OcrOutput 数据类型
    │   ├── directml.py             # ONNX DirectML 辅助模块 (GPU 加速)
    │   └── ppocr_onnx_engine.py    # PP-OCRv6 ONNX Runtime 引擎
    ├── translator/translator.py    # llama.cpp /v1/chat/completions HTTP 翻译
    ├── overlay/
    │   ├── __init__.py             # OverlayWindow 导出
    │   └── overlay.py              # 透明覆盖窗口 + Region RT 布局计算 + 文本测量
    ├── pipeline/
    │   └── pipeline.py             # 核心流水线 + Region RT 循环 + 文本分组整合
    ├── gui/
    │   ├── __init__.py             # GUI 模块入口
    │   ├── dpi_helper.py           # DPI 工具
    │   ├── main_window.py          # 主控制面板 (9 选项卡 + ToggleSwitch + 托盘 + 摄像头拦截)
    │   └── region_selector.py      # 区域选择器 (物理像素坐标)
    ├── i18n/
    │   ├── __init__.py             # LocaleManager 单例
    │   └── strings.py              # UI 文本 (中/英文)
    └── logger/
        ├── cycle_logger.py         # 周期日志记录 (JSONL)
        ├── console_logger.py       # 控制台日志捕获
        └── coordinate_logger.py    # 坐标调试日志
```

### 数据流

```
┌──────────┐    ┌───────────┐    ┌────────────┐    ┌──────────────────┐    ┌──────────┐
│  Capture  │───→│    OCR    │───→│ Translator  │───→│ Text Grouping     │───→│ Overlay  │
│  (帧采集)  │    │ (文本识别) │    │  (翻译)     │    │ (水平合并+换行)   │    │ (覆盖层)  │
└──────────┘    └───────────┘    └────────────┘    └──────────────────┘    └──────────┘
       │                │                │                │                      │
       ▼                ▼                ▼                ▼                      ▼
  摄像头/GDI        PP-OCRv6 ONNX     llama.cpp HTTP   _group_overlay_items   Per-pixel Alpha
  截图              Runtime 推理      本地 LLM          Y容差15px分组           WDA_EXCLUDED
```

### 区域实时翻译渲染流程

```
选区(300×200)      GDI OCR            文本整合            位置计算              单次渲染
┌──────────┐    ┌───────────┐    ┌────────────┐    ┌──────────────┐    ┌──────────┐
│ Hello    │───→│ 4 个 box   │───→│ "Hello     │───→│ 区域下方      │───→│ 覆盖层    │
│ World    │    │ (OCR 坐标) │    │  World\n   │    │ 字号自适应    │    │ (锐利)    │
│ Next     │    │            │    │  Next Line"│    │ 下方→上方兜底 │    │          │
└──────────┘    └───────────┘    └────────────┘    └──────────────┘    └──────────┘
```

---

## 模型文件

### OCR 模型 (ONNX)

| 变体 | 检测模型 | 识别模型 | 大小 (检测+识别) | 说明 |
|---|---|---|---|---|
| **tiny** | `PP-OCRv6_tiny_det_onnx/` | `PP-OCRv6_tiny_rec_onnx/` | ~1.7 MB + ~4.3 MB | 轻量快速，适合低配设备 |
| **small** | `PP-OCRv6_small_det_onnx/` | `PP-OCRv6_small_rec_onnx/` | ~9.4 MB + ~20.3 MB | 高精度（默认） |

> **切换模型**：编辑 `config.yaml`，修改 `det_model_dir` 和 `rec_model_dir` 为对应目录路径，重启应用。可在 GUI 的 OCR 选项卡中查看当前加载的模型名称。

### 翻译模型 (llama.cpp)

翻译需要单独启动 llama.cpp server。推荐使用 Qwen2.5 系列 GGUF 模型：

```bash
llama-server -m models/qwen2.5-7b-instruct-q4_k_m.gguf --port 8080
```

---

## 快速开始

### 前置条件

- Python 3.12+
- ONNX Runtime（依赖已包含在 requirements.txt 中）
- llama.cpp server (翻译后端)
- Windows 10+ (WDA_EXCLUDEFROMCAPTURE 需要 Win10 2004+)
- （可选）DirectML GPU 加速：需 Windows 10+ 且 GPU 支持 DirectX 12

### 安装

```bash
# 1. 克隆仓库
git clone <repo-url>
cd paddleocr_screen_translate

# 2. 创建虚拟环境
python -m venv .venv
.venv\Scripts\activate    # Windows

# 3. 安装依赖
pip install -r requirements.txt

# 4. （可选）安装 DirectML GPU 加速
pip install onnxruntime-directml

# 5. 模型文件应已在项目根目录
#    PP-OCRv6_small_det_onnx/ + PP-OCRv6_small_rec_onnx/

# 6. 启动 llama.cpp server（翻译后端）
llama-server -m <your-model>.gguf --port 8080

# 7. 运行
python main.py
```

### 首次使用配置摄像头

1. 启动应用后切换到 **采集 (Capture)** 选项卡
2. 点击 **扫描摄像头 (Scan Cameras)**
3. 从下拉框中选择一个摄像头
4. 之后即可使用实时翻译功能

> 未选择摄像头时点击"开始"会被拦截，提示先配置摄像头。

### 配置

编辑 `config.yaml`。所有相对路径相对于项目根目录。

```yaml
capture:
  backend: "directshow"              # 采集后端
  camera_index: -1                    # -1 = 未选择，需通过 GUI 扫描选择

ocr:
  engine: "onnx"
  det_model_dir: "./PP-OCRv6_small_det_onnx"
  rec_model_dir: "./PP-OCRv6_small_rec_onnx"
  use_directml: false                 # DirectML GPU 加速

translator:
  backend: "llama"
  llama:
    url: "http://127.0.0.1:8080"

source_lang: "en"
target_lang: "zh"
```

### 快捷键

| 快捷键 | 功能 |
|---|---|
| `F4` | 区域实时翻译（划分区域连续翻译） |
| `F5` | 按住隐藏覆盖层 |
| `F6` | 清除覆盖层 |
| `F7` | 划屏翻译 |
| `F8` | 单次翻译 |
| `F9` | 暂停/继续 |
| `F10` | 退出 |

快捷键可在 GUI 的 Hotkeys 选项卡中自定义。

---

## 覆盖层原理

### 渲染机制

- **Per-pixel Alpha** — 32 位 ARGB bitmap，文字区域不透明、背景全透明
- **UpdateLayeredWindow** — 系统级分层窗口，不干扰其他应用
- **WDA_EXCLUDEFROMCAPTURE** — 覆盖层对 DXGI 屏幕捕获不可见，防止递归翻译

### 区域实时翻译的文本整合

覆盖层文本在渲染前经过智能整合：

1. 按 Y 坐标分组（容差 15px）—— 同一行的文本归为一组
2. 行内按 X 排序，用空格连接
3. 不同行用换行符 `\n` 连接
4. 生成**单个** OverlayItem 一次性渲染，避免闪烁

### 字号自适应

1. 先用配置字号计算覆盖层总高度
2. 若区域下方空间足够 → 直接放置
3. 不足 → 字号从配置值递减至 `min_font_size`
4. 仍放不下 → 覆盖层移至区域上方

---

## 高 DPI 显示支持

本项目完整支持 Windows 高 DPI 显示设置 (125% / 150% / 200%)。

### 技术实现

- 进程 DPI 感知：`shcore.SetProcessDpiAwareness(2)` (PER_MONITOR_AWARE)
- Manifest 声明：`screen_translate.manifest` 包含 `PerMonitorV2, PerMonitor`
- 渲染管线：覆盖层 bitmap 按物理分辨率创建 (1920×1080)，字体按原生 DPI 渲染
- 坐标系统：全链路统一物理像素坐标，无需逻辑 ↔ 物理转换

---

## FAQ

### 翻译速度慢

- 启用 DirectML GPU 加速（`config.yaml` 中设置 `use_directml: true`）
- 启用 720p 缩放（控制面板 "Downscale" 按钮）
- 使用更小的 LLM 模型
- 增大 `cycle_interval`

### 高 DPI 下字体模糊 / 控件错位

**已修复**。确保使用最新代码，启动日志应包含：
```
[Main] shcore.SetProcessDpiAwareness(2) OK (PER_MONITOR_AWARE)
```
如仍模糊，检查 Windows 兼容性设置中是否勾选了"替代高 DPI 缩放行为"。

### DirectML GPU 加速不生效

- 确认已安装 `onnxruntime-directml`
- 确认显卡支持 DirectX 12
- 启动日志中应看到 `[DirectML] DmlExecutionProvider is available`

### 区域实时翻译覆盖层闪烁

**已修复**。覆盖层现在只渲染一次（整合文本 + 定位）。

### 停止区域实时翻译需要按两次

**已修复**。停止操作改为非阻塞模式，单击即可停止。

---

## 项目结构

```
paddleocr_screen_translate/
├── main.py                              # 应用入口 + DPI 初始化 + 摄像头拦截
├── config.yaml                          # 用户配置
├── requirements.txt                     # Python 依赖
├── package.py                           # PyInstaller 打包脚本
├── screen_translate.manifest            # DPI 感知 manifest
├── README.md
├── LICENSE
│
├── src/python/
│   ├── capture/                         # 图像采集 (摄像头 + GDI 截图)
│   ├── config/settings.py               # 配置模型 + 加载器
│   ├── gui/
│   │   ├── dpi_helper.py                # DPI 工具
│   │   ├── main_window.py               # 主控制面板
│   │   └── region_selector.py           # 区域选择器
│   ├── i18n/                            # 国际化
│   ├── logger/                          # 日志系统
│   ├── ocr/                             # OCR 引擎
│   ├── overlay/                         # 覆盖层渲染 + 布局计算
│   ├── pipeline/                        # 翻译流水线 + Region RT
│   └── translator/                      # 翻译后端
│
├── PP-OCRv6_small_det_onnx/             # OCR 检测模型
├── PP-OCRv6_small_rec_onnx/             # OCR 识别模型
├── PP-OCRv6_tiny_det_onnx/             # OCR tiny 检测（备选）
├── PP-OCRv6_tiny_rec_onnx/             # OCR tiny 识别（备选）
│
├── test/                                # 测试脚本
│   ├── test_dpi_e2e.py                  # DPI 修复端到端测试
│   ├── test_main_boot.py                # 启动链路测试
│   ├── test_region_rt.py                # 区域 RT 接口测试
│   ├── test_region_rt_fix.py            # 区域 RT 修复验证
│   ├── test_grouping.py                 # 文本分组逻辑测试
│   └── ...
│
├── dist/                                # 打包输出 (gitignore)
├── build/                               # 打包中间文件 (gitignore)
├── logs/                                # 运行日志 (gitignore)
└── .venv/                               # 虚拟环境 (gitignore)
```

---

## 技术参考与致谢

| 项目 | 用途 | 协议 |
|------|------|------|
| [PaddlePaddle / PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) | PP-OCRv6 模型架构与训练 | Apache 2.0 |
| [ggml-org / llama.cpp](https://github.com/ggerganov/llama.cpp) | 本地大模型推理引擎 | MIT |
| [wxPython](https://wxpython.org/) | 桌面 GUI 框架 | wxWindows Library Licence |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | ONNX 模型推理 | MIT |
| [OpenCV](https://opencv.org/) | 图像采集与预处理 | Apache 2.0 |
| [NumPy](https://numpy.org/) | 数值计算 | BSD-3-Clause |
| [PyInstaller](https://pyinstaller.org/) | 应用打包 | Apache 2.0 |
