@echo off
setlocal EnableExtensions
rem  Package vn-personal and vn into a folder on the Desktop: both binaries, the
rem  docs the docs app builds, the scripts, the Docker contexts and the licences.
rem  No Rust toolchain is needed on the machine it is copied to.

pushd "%~dp0.." >nul 2>nul
where cargo >nul 2>nul
if errorlevel 1 (
	echo [ERROR] cargo not found in PATH.
	pause
	exit /b 1
)

for /f "tokens=2 delims== " %%V in ('findstr /B /C:"version" Cargo.toml') do set "VERSION=%%V"
set "VERSION=%VERSION:"=%"
set "VERSION=%VERSION: =%"
if not defined VERSION set "VERSION=0.1.1"

echo [INFO] Building vn-personal and vn (release)...
cargo build --release -p vn-personal -p vn
if errorlevel 1 (
	echo [ERROR] Build failed.
	popd >nul
	pause
	exit /b 1
)

set "DIST=%USERPROFILE%\Desktop\vn-personal-%VERSION%"
if exist "%DIST%" rmdir /s /q "%DIST%"
mkdir "%DIST%"
if errorlevel 1 (
	echo [ERROR] Could not create %DIST%
	pause
	exit /b 1
)

copy /Y "target\release\vn-personal.exe" "%DIST%\" >nul
copy /Y "target\release\vn.exe" "%DIST%\" >nul
copy /Y "README.md" "%DIST%\" >nul
copy /Y "LICENSE" "%DIST%\" >nul
copy /Y "NOTICE" "%DIST%\" >nul
copy /Y "THIRD-PARTY-NOTICES.md" "%DIST%\" >nul
xcopy /E /I /Q /Y "docs" "%DIST%\docs" >nul
xcopy /E /I /Q /Y "scripts" "%DIST%\scripts" >nul
xcopy /E /I /Q /Y "docker" "%DIST%\docker" >nul
xcopy /E /I /Q /Y "dotfiles" "%DIST%\dotfiles" >nul

echo.
echo ----------------------------------------
echo  Distribution ready: %DIST%
echo  Run: "%DIST%\vn-personal.exe"
echo  CLI: "%DIST%\vn.exe" --help
echo ----------------------------------------
popd >nul
exit /b 0
