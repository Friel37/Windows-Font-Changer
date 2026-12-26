# Windows Font Changer

**Change Windows system fonts** — title bars, menus, desktop icons, status bar text, and optionally Segoe UI across File Explorer and shell chrome.

A native Windows 10/11 desktop app with backup and restore, so you can experiment safely.

## Download

- [Windows Font Changer.exe](https://github.com/Friel37/Windows-Font-Changer/releases/latest/download/Windows.Font.Changer.exe) — ready-to-run Windows executable
- [Source ZIP](https://github.com/Friel37/Windows-Font-Changer/releases/latest/download/Windows-Font-Changer.zip) — complete source project for building locally
- [All releases](https://github.com/Friel37/Windows-Font-Changer/releases)

## Features

- **Elements workspace** — edit title bars, palette titles, menus, message boxes, status bars, and desktop icon labels in one place
- **Font picker with live samples** — search installed families and see each face before choosing it
- **Context-aware preview** — compare the current and proposed font and size in an approximate Windows element preview
- **Pending edits** — drafts stay local until you review and apply them; apply one element or stage all six
- **System UI review** — substitute Segoe UI via registry FontSubstitutes (Explorer / classic shell) with a review before elevation
- **Backup and restore** — automatic original baseline, plus named snapshots with reviewed restore scopes
- **Light, dark, or system appearance** — follows the Windows theme by default

## Requirements

- Windows 10 or 11
- [Rust](https://rustup.rs/) (stable)
- **Administrator** rights only for System UI (Segoe UI substitute) changes

## Quick start

From the repository root:

```bat
run.bat
```

Or:

```bat
cargo run --release
```

`run.bat` adds `%USERPROFILE%\.cargo\bin` to `PATH` for the session, then builds and launches the release binary.

## Build an .exe

```bat
cargo build --release
```

The executable lands at `target\release\windows-font-changer.exe`. `build.bat` runs the same build and copies the result to `dist\Windows Font Changer.exe` for sharing.

Release builds are compiled with the Windows GUI subsystem, so the app starts without a console window.

By default the build links the Visual C++ runtime (`VCRUNTIME140.dll`) dynamically. If you see a missing `VCRUNTIME140.dll` error on another PC, install the [Microsoft Visual C++ Redistributable (x64)](https://aka.ms/vs/17/release/vc_redist.x64.exe) or build with a static CRT:

```bat
set RUSTFLAGS=-C target-feature=+crt-static
cargo build --release
```

The build takes about a minute longer and the binary grows by roughly 200 KB.

## Usage

| Page | What it does |
|------|----------------|
| **Elements** | Choose fonts for the six classic Windows elements. Edits stay pending until you apply them. |
| **System UI** | Substitute Segoe UI system-wide. Needs admin and a **sign-out** (or restart). |
| **Backup & Restore** | Save or restore the original baseline, or named snapshots, with a review of what will change. |

1. Pick an element and choose a font family and point size. The preview shows the pending change next to what is applied now.
2. Use **Apply this element** for one draft or **Apply changes** to review and apply every pending element edit. **Set all six elements** stages one font and size for all six without applying.
3. Use **Reload** to reread the current Windows settings (you will be warned if drafts would be discarded).

Backups are stored in `%LOCALAPPDATA%\Windows Font Changer\` (older `SysFont` backups are migrated automatically).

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
Windows Font Changer/
├── Cargo.toml           # Crate manifest
├── src/main.rs          # App state, pages, and dialogs
├── src/theme.rs         # Colors, styles, controls, and icons
├── src/preview.rs       # Cached text masks and element previews
├── src/fonts.rs         # Registry and Win32 font APIs
├── run.bat              # Dev launcher (build + run)
├── build.bat            # Builds dist\Windows Font Changer.exe
├── windows-font-changer.ico  # App icon
└── LICENSE
```

## License

MIT — see [LICENSE](LICENSE).

## Disclaimer

Windows Font Changer modifies Windows appearance settings and, for System UI, registry keys under `HKEY_LOCAL_MACHINE`. Use at your own risk. Always keep a backup or a System Restore point. The authors are not responsible for system instability caused by unsuitable fonts or interrupted registry changes.
