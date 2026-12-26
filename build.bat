@echo off
set PATH=%USERPROFILE%\.cargo\bin;%PATH%
cd /d "%~dp0"

echo Building Windows Font Changer (release)...
cargo build --release
if errorlevel 1 (
    echo.
    echo Build failed.
    pause
    exit /b 1
)

if not exist dist mkdir dist
copy /y "target\release\windows-font-changer.exe" "dist\Windows Font Changer.exe" >nul
if errorlevel 1 (
    echo.
    echo Could not copy the executable into dist.
    pause
    exit /b 1
)

echo.
echo Built: %~dp0dist\Windows Font Changer.exe
pause
