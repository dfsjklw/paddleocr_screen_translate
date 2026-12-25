# ScreenTranslate

基于 **Rust + Tauri 2 + Vue 3 (TypeScript / Tailwind CSS v4)** 的实时屏幕 OCR 与悬浮翻译工具。

> 原 Python / wxPython 版本已归档至 Git 标签 [`v1-python-archive`](../../tree/v1-python-archive)。

## 核心特性

- **多后端屏幕/视频采集**
  - **Windows Graphics Capture (WGC)** 常驻双缓冲帧池（Win11 无边框优先、Win10 自动优先 GDI / 带边框 WGC，静态窗口 50ms 超时复用缓存）
  - **GDI BitBlt** 主屏兼容回退
  - **Media Foundation / DirectShow** 采集卡与虚拟摄像头输入（`list_camera_devices` 自动枚举）
  - **鼠标拖拽框选区域翻译**（物理像素对齐 + 全局热键唤起）
- **PP-OCRv6 实时推理管道**（参考 TranslatorX 策略）
  - 长边 `1280px` 等比缩放检测 + 坐标还原
  - **OpenVINO CPU** / **ONNX Runtime CPU** / **DirectML GPU**（需对应 DML 版 `onnxruntime.dll`）
  - 宽比自适应分批识别、噪声过滤、换行句子智能合并
  - 量化 FNV-1a 帧签名跳过静止画面，降低 CPU 占用
- **并发翻译与隔离缓存**
  - 兼容 OpenAI `/v1/chat/completions` 接口（支持 Q8B NLLB 直传与 Ollama / LLM Prompt）
  - 连接池复用、有界并发微批、`HTTP 429` / `5xx` 退避重试
  - 按 `(engine, endpoint, model, source_lang, target_lang, text)` 隔离的 FIFO 有界缓存（上限 4096）
- **现代前端与诊断**
  - MicYou 风格扁平卡片界面、深色/浅色主题、中英文切换（`i18n`）
  - Tauri 事件驱动的透明置顶穿透悬浮窗（Overlay）
  - 全链路耗时统计面板 + 内置 `--diagnose` 无界面自检与滚动日志

## 目录结构

```text
.
├── src/                        # Vue 3 + TypeScript + Tailwind CSS 前端
│   ├── App.vue                 # 主控台布局与事件协调
│   ├── Overlay.vue             # 透明置顶翻译悬浮窗
│   ├── RegionSelector.vue      # 鼠标拖拽框选窗口
│   ├── i18n.ts                 # 中/英文国际化字典
│   ├── types.ts                # IPC 类型定义
│   └── components/             # 各功能 Tab 组件
├── src-tauri/                  # Rust + Tauri 2 后端
│   ├── src/
│   │   ├── capture.rs          # WGC / GDI 截图与区域裁剪
│   │   ├── camera.rs           # Media Foundation 摄像头 / 采集卡
│   │   ├── ocr.rs              # 缩放还原、噪声过滤与换行合并
│   │   ├── ocr_engine.rs       # PP-OCRv6 ONNX / OpenVINO / DirectML 推理
│   │   ├── pipeline.rs         # 实时流水线、帧去重与有界缓存
│   │   ├── translator.rs       # OpenAI 兼容并发翻译客户端
│   │   ├── config_store.rs     # config.json 原子持久化
│   │   ├── diagnostics.rs      # 全链路自检逻辑
│   │   ├── logging.rs          # 滚动文件日志（UTF-8 安全截断）
│   │   ├── commands.rs         # Tauri IPC 命令
│   │   ├── models.rs           # 数据模型与参数边界校验
│   │   ├── lib.rs              # 应用入口、事件钩子、热键与退出清理
│   │   └── main.rs             # 可执行入口（支持 --diagnose）
│   └── tests/
│       ├── offline_e2e.rs      # 离线 mock 服务端到端与 IPC 测试
│       ├── e2e.rs              # 真实截屏/后端 E2E 测试
│       ├── app_ipc.rs          # 真实后端 IPC 测试
│       └── fixtures/           # 测试样图
├── scripts/                    # 启动、打包、自检与测试脚本
└── docs/
    └── Q8B_BACKEND_GUIDE.md    # 本地 Q8B NLLB 翻译后端部署说明
```

## 环境要求

- Windows 10 / 11 (x64)
- Node.js 20+ 与 Rust 工具链
- Microsoft Edge WebView2 Runtime（Win11 自带）
- 在仓库根目录放置运行库与模型目录（不纳入 Git）：
  - `runtime/`（ONNX Runtime / OpenVINO CPU DLL）
  - `PP-OCRv6_small_det_onnx/`（`inference.onnx` + `inference.yml`）
  - `PP-OCRv6_small_rec_onnx/`（`inference.onnx` + `inference.yml`）

## 常用命令

```powershell
# 安装前端依赖
npm install

# 开发模式启动桌面端
npm run tauri dev

# 或双击快捷入口（优先启动已构建的 Release）
scripts\start.bat

# 构建前端
npm run build

# 运行离线单元测试 + 离线 E2E 测试
cd src-tauri
cargo test --release --lib --test offline_e2e -- --nocapture --test-threads=1

# 构建瘦身便携包（输出至 package\ScreenTranslate\）
scripts\package.bat

# 无界面自检（终端直接输出并写入 logs\diagnostics.txt）
package\ScreenTranslate\screen-translate-tauri.exe --diagnose
```

## 环境变量

- `ST_DEBUG=1`：启动即开启详细调试日志
- `ST_CONFIG_PATH=<path>`：自定义 `config.json` 路径
- `ST_LOG_DIR=<dir>`：自定义日志输出目录
- `ST_CAPTURE=gdi|wgc|border`：强制指定截图策略

## License

MIT
