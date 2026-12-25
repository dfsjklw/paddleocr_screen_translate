@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0.."

set "RELEASE_EXE=src-tauri\target\release\screen-translate-tauri.exe"
if exist "%RELEASE_EXE%" (
    echo [ScreenTranslate] 启动 Release 可执行文件...
    start "" "%RELEASE_EXE%"
    exit /b 0
)

where node >nul 2>&1
if errorlevel 1 (
    echo [错误] 未检测到 Node.js，请先安装 Node.js。
    pause
    exit /b 1
)

where cargo >nul 2>&1
if errorlevel 1 (
    echo [错误] 未检测到 Rust/Cargo，请先安装 Rustup。
    pause
    exit /b 1
)

if not exist "node_modules" (
    echo [ScreenTranslate] 首次运行，正在安装前端依赖...
    call npm install
    if errorlevel 1 (
        echo [错误] npm install 失败。
        pause
        exit /b 1
    )
)

echo [ScreenTranslate] 正在启动 Tauri 开发模式...
call npm run tauri dev
if errorlevel 1 (
    echo [错误] 启动失败，请查看上方日志。
    pause
    exit /b 1
)
