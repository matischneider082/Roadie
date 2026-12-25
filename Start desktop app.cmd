@echo off
rem Builds the desktop app when something has changed, then starts it. Double-click this file.
setlocal
title Roadie
cd /d "%~dp0"

set "APP=target\release\roadie.exe"
if defined CARGO_TARGET_DIR set "APP=%CARGO_TARGET_DIR%\release\roadie.exe"

rem Already open: this only brings its window to the front. Windows would look for these two programs in this
rem folder first, so they are named with theirs.
set "SYSTEM=%SystemRoot%\System32"
"%SYSTEM%\tasklist.exe" /fi "imagename eq roadie.exe" /nh 2>nul | "%SYSTEM%\find.exe" /i "roadie.exe" >nul
if not errorlevel 1 if exist "%APP%" goto launch

set "CARGO="
for %%F in (cargo.exe) do set "CARGO=%%~$PATH:F"
if not defined CARGO if defined CARGO_HOME if exist "%CARGO_HOME%\bin\cargo.exe" set "CARGO=%CARGO_HOME%\bin\cargo.exe"
if not defined CARGO if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "CARGO=%USERPROFILE%\.cargo\bin\cargo.exe"
if not defined CARGO goto norust

if exist "%APP%" goto update
echo.
echo   Building Roadie for the first time. This can take a quarter of an hour.
echo   It only happens once. The app opens by itself when it is ready.
echo.
goto build
:update
echo   Checking for changes...
:build
rem Both programs: the app, and the small one that AI apps start to reach it.
"%CARGO%" build --release -p roadie --bins
if not errorlevel 1 goto launch
if not exist "%APP%" goto failed
echo.
echo   The latest changes did not build, so the version from before is starting instead.
echo   The reason is written above.
echo.
pause
goto launch

:norust
if exist "%APP%" goto launch
echo.
echo   Roadie has to be built once, and that needs Rust, which is not on this computer.
echo.
echo   1. Get it from https://rustup.rs and run the installer with its suggested settings.
echo   2. Double-click this file again.
echo.
pause
exit /b 1

:failed
echo.
echo   Roadie did not build. The reason is written above.
echo   Without an internet connection the first build cannot fetch what it needs.
echo   If it mentions link.exe, install the "Desktop development with C++" part of
echo   Visual Studio Build Tools, then try again.
echo.
pause
exit /b 1

:launch
start "" "%APP%" %*
exit /b 0
