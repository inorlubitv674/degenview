@echo off
rem DegenView - build and run on Windows (release mode).
cd /d "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust is not installed or not on PATH.
  echo Install it from https://rustup.rs, then reopen this window.
  echo.
  echo Press any key to continue . . .
  pause >nul
  exit /b 1
)
cargo run --release
if errorlevel 1 (
  echo.
  echo The build or run failed - see the messages above.
  echo.
  echo Press any key to continue . . .
  pause >nul
)
