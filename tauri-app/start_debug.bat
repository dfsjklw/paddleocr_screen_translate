@echo off
chcp 65001 >nul
cd /d "%~dp0"
set "ST_DEBUG=1"
echo [ScreenTranslate] 调试模式启动，日志: %~dp0logs\screentranslate.log
start "" "screen-translate-tauri.exe"
