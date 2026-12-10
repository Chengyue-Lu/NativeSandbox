@echo off
setlocal
cd /d "%~dp0" || exit /b 1

if not exist "target\release\engine-client.exe" (
    cargo build --release --locked -p engine-client
    if errorlevel 1 goto failed
)

"target\release\engine-client.exe" --stone-age --seed 1122 --world "worlds\t0-playtest.sqlite3"
if errorlevel 1 goto failed
exit /b 0

:failed
echo T0 could not start or closed with an error.
pause
exit /b 1
