@echo off
setlocal
call "%~dp0Compare-Backend.cmd" dx12 "%~dp0dx12-test"
if errorlevel 1 pause
