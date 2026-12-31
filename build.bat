@echo off
chcp 65001 >nul
set CARGO_HOME=%USERPROFILE%\.cargo
set PATH=%CARGO_HOME%\bin;%PATH%
cd /d "%~dp0"
cargo build --release
if errorlevel 1 (
  echo 构建失败
  exit /b 1
)
copy /Y "target\release\video-library-rust.exe" "视频库-Rust.exe" >nul
echo 已生成 视频库-Rust.exe
