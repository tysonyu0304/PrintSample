@echo off
setlocal
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "%~dp0Setup.ps1" -Uninstall
set "PRINTSAMPLE_EXIT=%errorlevel%"
echo.
pause
exit /b %PRINTSAMPLE_EXIT%
