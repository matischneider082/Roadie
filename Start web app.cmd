@echo off
rem Builds the web app when something has changed, then opens it in the browser. Double-click this file.
setlocal
title Roadie in the browser
cd /d "%~dp0"

set "NODE="
for %%F in (node.exe) do set "NODE=%%~$PATH:F"
if not defined NODE if exist "%ProgramFiles%\nodejs\node.exe" set "NODE=%ProgramFiles%\nodejs\node.exe"
if not defined NODE if exist "%LOCALAPPDATA%\Programs\nodejs\node.exe" set "NODE=%LOCALAPPDATA%\Programs\nodejs\node.exe"
if not defined NODE goto nonode

"%NODE%" "scripts\start-web.mjs" %*
if not errorlevel 1 exit /b 0
echo.
pause
exit /b 1

:nonode
echo.
echo   The web app needs Node.js, which is not on this computer.
echo.
echo   1. Get the LTS version from https://nodejs.org and install it with its suggested settings.
echo   2. Double-click this file again.
echo.
pause
exit /b 1
