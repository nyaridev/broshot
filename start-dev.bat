@echo off
rem Builds and runs Broshot from this folder (needs Rust, rustup.rs, and Python). It shares its settings with an installed
rem Broshot and only one runs at a time, so one that's running, in the tray too, is asked to quit first: it says so itself
rem when something isn't saved.
rem
rem start-dev.bat sample    runs it on a folder of its own with made-up screenshots, beside any other Broshot.
setlocal
cd /d "%~dp0"

python scripts\get-engine.py || goto failed
cargo build -p broshot -p broshot-mirage || goto failed
for /f "delims=" %%p in ('python -B scripts\built.py broshot') do set "PROGRAM=%%p"

if /i "%~1"=="sample" (
  "%PROGRAM%" --data-dir "%LOCALAPPDATA%\Temp\broshot-sample" --sample 8 || goto failed
  exit /b 0
)

call :running
if errorlevel 1 goto start
echo Another Broshot is running. Asking it to quit...
"%PROGRAM%" --pick=quit
for /l %%i in (1,1,10) do (
  call :running
  if errorlevel 1 goto start
  "%SystemRoot%\System32\ping.exe" -n 2 127.0.0.1 >nul
)
echo.
echo It's still running: quit it from its tray icon, then start this again.
pause
exit /b 1

:start
"%PROGRAM%"
if not errorlevel 1 exit /b 0

:failed
echo.
echo Broshot dev failed. See the messages above.
pause
exit /b 1

:running
"%SystemRoot%\System32\tasklist.exe" /fi "imagename eq broshot.exe" /nh 2>nul | "%SystemRoot%\System32\find.exe" /i "broshot.exe" >nul
exit /b
