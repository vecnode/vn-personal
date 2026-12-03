@echo off
setlocal EnableExtensions
rem  vn-personal - build the release window and open it.
rem
rem  Same two commands as:
rem      cargo build --release -p vn-personal
rem      target\release\vn-personal.exe
rem
rem  The data folder is created on the first launch. There is nothing to install.

pushd "%~dp0.." >nul 2>nul
where cargo >nul 2>nul
if errorlevel 1 (
	echo Cargo was not found on PATH.
	echo Install Rust 1.95 or newer: https://rustup.rs/
	pause
	exit /b 1
)

echo.
echo   Building vn-personal for release...
echo.
cargo build --release -p vn-personal
if errorlevel 1 (
	echo.
	echo   The build failed. The error is above.
	echo.
	pause
	exit /b 1
)

echo.
echo   Opening the window. Close it to quit.
echo.
start "" "%~dp0..\target\release\vn-personal.exe" %*
exit /b 0
