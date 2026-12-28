@echo off
rem Builds release\Broshot-<version>-setup.exe: the app, its Mirage helper, the engine and the model. For a local try and
rem for the release workflow, which signs the installer. Needs Rust, Python and NSIS (nsis.sourceforge.io). The first run
rem gets the engine and the model, about 30 MB.
setlocal
cd /d "%~dp0"

set "NSIS=%ProgramFiles(x86)%\NSIS\makensis.exe"
if not exist "%NSIS%" (
  echo NSIS isn't installed: get it from nsis.sourceforge.io, then run this again.
  goto :fail
)
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do set "VERSION=%%~v"

python scripts\get-engine.py || goto :fail
python -B scripts\test-installer.py "%NSIS%" || goto :fail
cargo build --locked --release -p broshot-mirage || goto :fail
cargo build --locked --release -p broshot --features installed || goto :fail
rem Wherever this PC keeps its builds.
for /f "delims=" %%p in ('python -B scripts\built.py broshot release') do set "PROGRAM=%%p"
for /f "delims=" %%p in ('python -B scripts\built.py broshot-mirage release') do set "HELPER=%%p"

if not exist release mkdir release
"%NSIS%" /V2 /INPUTCHARSET UTF8 "/DVERSION=%VERSION%" "/DPROGRAM=%PROGRAM%" "/DHELPER=%HELPER%" "/DENGINE=%CD%\engine" ^
  "/DOUTPUT=%CD%\release\Broshot-%VERSION%-setup.exe" build\installer.nsi || goto :fail

echo.
echo Built release\Broshot-%VERSION%-setup.exe
exit /b 0

:fail
echo Build failed.
if not defined CI pause
exit /b 1
