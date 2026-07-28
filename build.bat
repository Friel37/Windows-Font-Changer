@echo off
setlocal
cd /d "%~dp0"

echo Installing build dependencies...
py -m pip install -r requirements.txt -q
if errorlevel 1 exit /b 1

echo Building SysFont.exe ...
py -m PyInstaller --noconfirm --clean ^
  --name SysFont ^
  --windowed ^
  --onefile ^
  --icon "sysfont.ico" ^
  --collect-all customtkinter ^
  --add-data "theme.json;." ^
  --add-data "sysfont.ico;." ^
  main.py

if errorlevel 1 (
  echo Build failed.
  exit /b 1
)

echo.
echo Done: dist\SysFont.exe
explorer dist
endlocal
