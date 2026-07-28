# SysFont

**Change Windows system fonts** — title bars, menus, desktop icons, status bar text, and optionally Segoe UI across File Explorer and shell chrome.

A lightweight desktop app for Windows 10/11 with backup & restore, so you can experiment safely.

## Download

**[Download SysFont.exe](https://github.com/Friel37/SysFont/releases/latest/download/SysFont.exe)** — latest release (Windows 10/11, no install needed)

All versions: [Releases](https://github.com/Friel37/SysFont/releases)

## Features

- **Elements** — set fonts and sizes for title bars, menus, message boxes, status bar, and desktop icon labels
- **System UI** — replace Segoe UI via registry FontSubstitutes (Explorer / classic shell)
- **Live preview** — see your chosen typeface before applying
- **Searchable font picker** — type to filter installed fonts
- **Backup & restore** — automatic original baseline, plus named snapshots
- **Light / dark UI** — clean modern interface with a theme toggle
- **Standalone `.exe`** — build with PyInstaller; no Python required on end-user PCs

## Requirements

- Windows 10 or 11
- Python 3.10+ (for running from source or building)
- **Administrator** rights only for System UI (Segoe UI substitute) changes

## Quick start

### Run from source

```bat
py -m pip install -r requirements.txt
py main.py
```

Or double-click `run.bat`.

### Build a standalone executable

```bat
build.bat
```

Creates `dist\SysFont.exe`.

## Usage

| Page | What it does |
|------|----------------|
| **Elements** | Change classic window metrics fonts. Usually applies immediately. |
| **System UI** | Substitute Segoe UI system-wide. Needs admin + **sign-out** (or restart). |
| **Backup** | Save/restore the original baseline or named snapshots. |

Backups are stored in `%LOCALAPPDATA%\SysFont\`.

### Tips

1. Create a **System Restore point** before changing System UI fonts.
2. Prefer complete UI fonts (e.g. Calibri, Tahoma, Consolas). Avoid symbol-only or incomplete faces.
3. After a System UI change, **sign out** for it to take full effect. “Restart Explorer” is only a partial refresh.
4. Modern WinUI / Store apps often ignore classic metrics and Segoe substitutes.

## How it works

- **Elements** use the Win32 `SystemParametersInfo` API (`NONCLIENTMETRICS` and icon title logfont).
- **System UI** clears Segoe UI entries under `HKLM\...\Fonts` and sets `HKLM\...\FontSubstitutes\Segoe UI` to your chosen family (same approach as classic registry tweaks).

## Project layout

```
SysFont/
├── main.py           # Entry point
├── app.py            # UI
├── font_service.py   # Registry + Win32 font APIs
├── theme.json        # CustomTkinter theme
├── build.bat         # PyInstaller one-file build
├── run.bat           # Dev launcher
└── requirements.txt
```

## License

MIT — see [LICENSE](LICENSE).

## Disclaimer

SysFont modifies Windows appearance settings and (for System UI) registry keys under `HKEY_LOCAL_MACHINE`. Use at your own risk. Always keep a backup / System Restore point. The authors are not responsible for system instability caused by unsuitable fonts or interrupted registry changes.
