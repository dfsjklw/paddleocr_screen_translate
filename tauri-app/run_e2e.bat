@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0src-tauri"

echo [ScreenTranslate] 运行端到端测试 (真实 OCR + 真实截屏 + 真实 Q8B 翻译后端)
echo.

cargo test --release --test e2e --test app_ipc -- --nocapture --test-threads=1
set "RC=%ERRORLEVEL%"

echo.
if "%RC%"=="0" (
    echo [OK] 端到端测试全部通过
) else (
    echo [失败] 端到端测试未通过，退出码 %RC%
)
exit /b %RC%
