@echo off
chcp 65001 >nul
cd /d "%~dp0"
echo [ScreenTranslate] 运行自检（截图 / OCR / 翻译后端），结果写入 logs\diagnostics.txt
"screen-translate-tauri.exe" --diagnose
echo.
echo 退出码 %ERRORLEVEL% （0 = 全部通过，1 = 存在失败项）
echo 日志: %~dp0logs\screentranslate.log
echo.
pause
