@echo off
setlocal
call "%~dp0Compare-Backend.cmd" vulkan "%~dp0vulkan-test"
if errorlevel 1 pause
