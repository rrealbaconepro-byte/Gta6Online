@echo off
setlocal
echo Building gta6-online (release)...
cargo build --release --workspace
if errorlevel 1 exit /b 1

echo Starting gta6-server on 127.0.0.1:7777...
start "G6MP Server" target\release\gta6-server.exe --bind 127.0.0.1:7777 --tick-rate 30

timeout /t 1 /nobreak >nul

echo Starting Bot (Jason)...
start "G6MP Bot - Jason" target\release\gta6-client.exe --server 127.0.0.1:7777 --name Jason --bot-secs 300

echo Starting interactive client (Lucia)...
target\release\gta6-client.exe --server 127.0.0.1:7777 --name Lucia
