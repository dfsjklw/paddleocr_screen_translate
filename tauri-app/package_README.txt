ScreenTranslate (Rust / Tauri 版) — 可移植包
================================================

目录结构（全部必需，缺一不可）
  screen-translate-tauri.exe      主程序（前端界面已内嵌）
  runtime\                        ONNX Runtime + OpenVINO CPU 运行库（已裁剪 GPU/NPU 及多余前端）
  PP-OCRv6_small_det_onnx\        OCR 检测模型 (inference.onnx + inference.yml)
  PP-OCRv6_small_rec_onnx\        OCR 识别模型 (inference.onnx + inference.yml，含字典)
  start.bat                       启动脚本（也可直接双击 exe）
  start_debug.bat                 以详细调试日志启动（ST_DEBUG=1）
  diagnose.bat                    无界面自检：截图 / OCR / 翻译后端逐项检查
  config.json                     运行时自动生成并持久化保存界面配置
  logs\                           运行时自动生成：screentranslate.log、diagnostics.txt

目标电脑要求
  1. Windows 10 / 11 64 位
  2. Microsoft Edge WebView2 Runtime（Win11 自带；Win10 若缺失请安装
     "Evergreen Bootstrapper"：https://developer.microsoft.com/microsoft-edge/webview2/）
  3. 翻译后端可达：默认 http://192.168.31.144:8080/v1 （模型 nllb-600m-en-zh）
     - 换网络或改用其他 OpenAI 兼容 / Ollama 服务时，请在界面「翻译与缓存」页修改 Endpoint 和模型名
     - 模型名包含 nllb 时直传原文；其他模型名按 source_language -> target_language 构造 Prompt
     - 完全离线时 OCR 正常，翻译会报错并显示在顶部错误横幅中
  4. 截图依赖 Windows Graphics Capture（Win10 1903+）或 GDI BitBlt，无需额外安装

runtime 裁剪说明
  - 默认打包仅包含 CPU 推理所需 DLL（onnxruntime*.dll、openvino.dll、openvino_c.dll、
    openvino_intel_cpu_plugin.dll、openvino_auto_plugin.dll、openvino_ir_frontend.dll、
    openvino_onnx_frontend.dll、tbb*.dll），已移除 GPU/NPU 插件与 PyTorch/TF/JAX/Paddle 前端。
  - 若在界面「OCR 引擎」页将后端切换为 onnx_cpu 并重启，可进一步只保留 onnxruntime.dll。

排查「无法开始翻译」
  1. 先运行 diagnose.bat（或在命令行执行 screen-translate-tauri.exe --diagnose），看 logs\diagnostics.txt：
     - ONNX Runtime DLL / 检测模型 / 识别模型 FAIL -> runtime 或模型目录没和 exe 放一起
     - 屏幕截图 FAIL -> 看明细里的策略链：
       * Windows 11 (build >= 22000) 自动模式：WGC 无边框 -> GDI BitBlt -> WGC 带边框
       * Windows 10 (build < 22000) 自动模式：GDI BitBlt -> WGC 带边框 -> WGC 无边框
         （Win10 的 WGC 不支持隐藏捕获边框，因此自动模式优先走 GDI，单窗口模式优先走 WGC 带边框）
       * 三者都失败通常是远程/服务会话（无桌面）或显卡驱动异常
       * GDI 截到全黑画面（独占全屏游戏/受保护视频）会自动降级到下一个策略
     - 翻译后端连通性 / 翻译实测 FAIL -> 网络不通、Endpoint 错或模型名不匹配，在界面「翻译与缓存」页测试
  2. 再用 start_debug.bat 启动，在界面「诊断与日志」页：
     - 勾选「详细调试日志」→ 点「运行自检」→ 可直接在界面看到逐项结果
     - 「刷新日志」查看最近 300 行；「打开日志目录」把 screentranslate.log 发回排查
  3. 环境变量：
     - ST_DEBUG=1             启动即开启调试日志
     - ST_CONFIG_PATH=<路径>  自定义 config.json 保存位置
     - ST_LOG_DIR=<目录>      自定义日志目录（默认 <exe>\logs，失败回退 %TEMP%）
     - ST_CAPTURE=gdi|wgc|border  强制指定截图策略（排查截图问题时用）
