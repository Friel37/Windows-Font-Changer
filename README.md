# SysFont

**Change Windows system fonts** — title bars, menus, desktop icons, status bar text, and optionally Segoe UI across File Explorer and shell chrome.

A native Windows 10/11 desktop app with backup and restore, so you can experiment safely.

## Features

- **Elements** — set fonts and sizes for title bars, menus, message boxes, status bar, and desktop icon labels
- **Apply to all** — use one font and size for every element
- **Grid and table** — edit elements as cards or as rows
- **System UI** — replace Segoe UI via registry FontSubstitutes (Explorer / classic shell)
- **Live preview** — see the chosen typeface before applying
- **Searchable font picker** — type to filter installed fonts
- **Backup and restore** — automatic original baseline, plus named snapshots

## Requirements

- Windows 10 or 11
- [Rust](https://rustup.rs/) (stable)
- **Administrator** rights only for System UI (Segoe UI substitute) changes

## Quick start

From the `rust` folder:

```bat
run.bat
```

Or:

```bat
cargo run --release
```

`run.bat` adds `%USERPROFILE%\.cargo\bin` to `PATH` for the session, then builds and launches the release binary.

## Usage

| Page | What it does |
|------|----------------|
| **Elements** | Change classic window metrics fonts. Usually applies immediately. |
| **System UI** | Substitute Segoe UI system-wide. Needs admin and a **sign-out** (or restart). |
| **Backup** | Save or restore the original baseline, or named snapshots. |

Backups are stored in `%LOCALAPPDATA%\SysFont\`.

### Tips

1. Create a **System Restore point** before changing System UI fonts.
2. Prefer complete UI fonts (for example Calibri, Tahoma, or Consolas). Avoid symbol-only or incomplete faces.
3. After a System UI change, **sign out** for it to take full effect. Restarting Explorer is only a partial refresh.
4. Modern WinUI and Store apps often ignore classic metrics and Segoe substitutes.

## How it works

- **Elements** use the Win32 `SystemParametersInfo` API (`NONCLIENTMETRICS` and the icon title logfont).
- **System UI** clears Segoe UI entries under `HKLM\...\Fonts` and sets `HKLM\...\FontSubstitutes\Segoe UI` to the chosen family.

## Project layout

```
SysFont/
├── rust/
│   ├── Cargo.toml
│   ├── src/main.rs      # UI
│   ├── src/fonts.rs     # Registry and Win32 font APIs
│   └── run.bat          # Dev launcher
├── LICENSE
└── sysfont.ico
```

## License

MIT — see [LICENSE](LICENSE).

## Disclaimer

SysFont modifies Windows appearance settings and, for System UI, registry keys under `HKEY_LOCAL_MACHINE`. Use at your own risk. Always keep a backup or a System Restore point. The authors are not responsible for system instability caused by unsuitable fonts or interrupted registry changes.
