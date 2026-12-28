@echo off
setlocal
if /I "%~1"=="dx12" goto check
if /I "%~1"=="vulkan" goto check
echo Usage: Compare-Backend.cmd dx12^|vulkan "path to separate copied test profile"
exit /b 2
:check
if "%~2"=="" goto badprofile
if not exist "%~f2\curves.json" goto badprofile
if not exist "%~dp0MathSaver.exe" (
  echo Missing MathSaver.exe beside this script.
  exit /b 2
)
echo Use a separate copied profile, not your live profile.
echo Comparison runs on exactly one physical NVIDIA adapter for 180 seconds.
start "" /wait "%~dp0MathSaver.exe" --window --backend "%~1" --adapter-vendor nvidia --experiment-fps 30 --seconds 180 --profile "%~f2"
exit /b %errorlevel%
:badprofile
echo Provide a separate test profile directory containing curves.json.
exit /b 2
