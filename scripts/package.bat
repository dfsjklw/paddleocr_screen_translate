@echo off
chcp 65001 >nul
setlocal enabledelayedexpansion

set "REPO=%~dp0.."
set "OUT=%REPO%\package\ScreenTranslate"
cd /d "%REPO%"

echo [1/4] 构建前端 (内嵌进 exe)...
call npm run build
if errorlevel 1 exit /b 1

echo [2/4] 构建 Release 可执行文件...
pushd src-tauri
cargo build --release
if errorlevel 1 ( popd & exit /b 1 )
popd

echo [3/4] 组装可移植目录 (仅拷贝 CPU 运行所需 DLL): %OUT%
if exist "%OUT%" rmdir /s /q "%OUT%"
mkdir "%OUT%\runtime"

copy /y "src-tauri\target\release\screen-translate-tauri.exe" "%OUT%\" >nul
if errorlevel 1 exit /b 1

set "REQUIRED_DLLS=onnxruntime.dll onnxruntime_providers_shared.dll onnxruntime_providers_openvino.dll openvino.dll openvino_c.dll openvino_intel_cpu_plugin.dll openvino_auto_plugin.dll openvino_ir_frontend.dll openvino_onnx_frontend.dll tbb12.dll tbbbind_2_5.dll tbbmalloc.dll tbbmalloc_proxy.dll"
for %%D in (%REQUIRED_DLLS%) do (
    if not exist "%REPO%\runtime\%%D" (
        echo [错误] 缺少必需运行库: %REPO%\runtime\%%D
        exit /b 1
    )
    copy /y "%REPO%\runtime\%%D" "%OUT%\runtime\" >nul
    if errorlevel 1 exit /b 1
)

xcopy /e /i /y /q "%REPO%\PP-OCRv6_small_det_onnx" "%OUT%\PP-OCRv6_small_det_onnx" >nul
xcopy /e /i /y /q "%REPO%\PP-OCRv6_small_rec_onnx" "%OUT%\PP-OCRv6_small_rec_onnx" >nul
copy /y "%~dp0package_start.bat" "%OUT%\start.bat" >nul
copy /y "%~dp0start_debug.bat" "%OUT%\start_debug.bat" >nul
copy /y "%~dp0diagnose.bat" "%OUT%\diagnose.bat" >nul
copy /y "%~dp0package_README.txt" "%OUT%\README.txt" >nul

echo [4/4] 完成。目录内容:
dir /b "%OUT%"
echo.
echo 可直接拷贝整个 "%OUT%" 目录到另一台电脑运行。
endlocal
