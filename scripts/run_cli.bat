@echo off
setlocal EnableExtensions
rem  vn-personal - build and run the CLI, in a double-click.
rem
rem  The window is the interface: run `vn gui`, or double-click scripts\run_cli.bat once and then
rem  `vn gui`. The CLI is built from the same workspace as the window.

pushd "%~dp0.." >nul 2>nul
if errorlevel 1 (
	echo [ERROR] Unable to enter the repository folder.
	pause
	exit /b 1
)

where cargo >nul 2>nul
if errorlevel 1 (
	echo [ERROR] cargo not found in PATH.
	echo Install Rust 1.95 or newer: https://rustup.rs/
	popd >nul
	pause
	exit /b 1
)

echo [INFO] Building vn...
cargo build -p vn
if errorlevel 1 (
	echo [ERROR] Build failed.
	popd >nul
	pause
	exit /b 1
)

rem RustScan powers "vn net scan". Install it once if it is missing; failure is not fatal.
where rustscan >nul 2>nul
if errorlevel 1 (
	echo [INFO] rustscan not found. Installing via cargo ^(one-time^)...
	cargo install rustscan
	if errorlevel 1 echo [WARNING] rustscan is still missing; "vn net scan" will not work.
)

"target\debug\vn.exe" %*
set "VN_EXIT=%ERRORLEVEL%"
popd >nul
exit /b %VN_EXIT%
