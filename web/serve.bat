@echo off
rem Start the web version: browsers block loading wasm from file://
rem Run from %TEMP% so neither PowerShell nor the browser keeps this folder locked.
set "WEBROOT=%~dp0"
cd /d "%TEMP%"
powershell -NoProfile -ExecutionPolicy Bypass -File "%WEBROOT%serve.ps1" -Root "%WEBROOT%."
if errorlevel 1 pause
