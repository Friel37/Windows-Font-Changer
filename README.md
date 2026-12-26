# Windows Font Changer

**Give Windows your own look.** Choose the fonts for title bars, menus, dialogs, status bars, and desktop icons, and see a preview before you apply them. If you don't like the result, restore your original fonts in a couple of clicks.

**[⬇ Download Windows Font Changer](https://github.com/Friel37/Windows-Font-Changer/releases/latest/download/Windows.Font.Changer.exe)** · Windows 10 and 11 · Free and open source

![Elements workspace in light mode, comparing the current title-bar font with a 16-point Georgia preview before applying](docs/screenshots/elements-preview.png)

## Why you'll like it

### See it before you change it
Each change shows **Current** and **Preview** side by side in a mock-up of the part of Windows you're editing: a title bar, a menu, a dialog, or a desktop icon. Try a font and size, compare, and decide.

### Find the right font fast
Search every font installed on your PC. Each name in the list is drawn in its own font, so you can see what you're picking without opening it.

### Get fonts from Google Fonts
Pick **Get Google Fonts** in any font list to search the Google Fonts catalog and download a family and style. Fonts install for your Windows account only, so no administrator access is needed. Once installed, they appear in the font picker like any other font and can be used for any element or the System UI.

### Nothing changes until you say so
Your edits stay drafts until you apply them. The app shows exactly which elements will change before anything is applied. You can apply one element, all of them, or discard your drafts. If you try to close the app with unapplied changes, it asks first.

### One font everywhere, or a different one for each element
Set each of the six elements separately, or use **Set all six elements** to give them all the same font and size in one step.

### Go further with File Explorer
Optionally replace Segoe UI, the font Windows uses for File Explorer and much of the classic shell. The app explains what this affects and what it needs before you go ahead.

![System UI workspace in dark mode, comparing Segoe UI with a staged Consolas preview in File Explorer](docs/screenshots/system-ui-dark.png)

### Undo is always available
The app saves your original fonts automatically the first time it runs. You can also save named snapshots, such as "Before trying Georgia," and restore any of them later. Before you restore, you'll see exactly what will change back.

### Looks at home on your PC
Light and dark themes follow your Windows setting automatically, or you can choose one yourself. Everything works with the keyboard.

## What you can change

| Element | Where you'll see it |
|---|---|
| **Title bars** | The text at the top of classic windows |
| **Palette titles** | Floating tool windows |
| **Menus** | App menus and right-click menus |
| **Message boxes** | Classic Windows dialogs |
| **Status bars** | The text along the bottom of classic windows |
| **Desktop icons** | The labels under your desktop icons |
| **System UI** *(optional)* | File Explorer and classic shell text |

## Getting started

1. **[Download Windows Font Changer.exe](https://github.com/Friel37/Windows-Font-Changer/releases/latest/download/Windows.Font.Changer.exe)** and run it. There's nothing to install.
2. Pick an element, choose a font and size, and compare the preview. Need something new? Open the font list and choose **Get Google Fonts**.
3. Click **Apply changes**. Most changes take effect right away.

> **Windows says it protected your PC?** Some downloaded apps trigger a SmartScreen warning the first time they run. Click **More info → Run anyway**.
>
> **Missing `VCRUNTIME140.dll`?** Install the free [Microsoft Visual C++ Redistributable (x64)](https://aka.ms/vs/17/release/vc_redist.x64.exe).

## Good to know

- **Modern apps may not change.** Settings, the Start menu, and many Store apps use their own fonts and ignore these settings. Classic desktop apps and Windows dialogs change most.
- **File Explorer changes need a few extra steps.** Replacing the System UI font requires administrator access, and you'll need to sign out or restart to see the full effect.
- **Google Fonts installs are per-account.** Downloaded Google Fonts go into your Windows account's font folder and don't need administrator access. The Google Fonts catalog is cached locally so it can still be browsed offline after the first load.
- **Choose a complete text font.** Fonts like Calibri, Tahoma, Verdana, or Georgia work well. Symbol or decorative fonts can make Windows hard to read.
- **Play it extra safe.** Before changing the System UI font, consider creating a Windows System Restore point.

Your backups are stored in `%LOCALAPPDATA%\Windows Font Changer\`. If you used this app when it was called SysFont, your old backups are moved there automatically.

## Download

- **[Windows Font Changer.exe](https://github.com/Friel37/Windows-Font-Changer/releases/latest/download/Windows.Font.Changer.exe)**: the app, ready to run
- **[Source code (ZIP)](https://github.com/Friel37/Windows-Font-Changer/releases/latest/download/Windows-Font-Changer.zip)**
- **[All releases](https://github.com/Friel37/Windows-Font-Changer/releases)**

---

<details>
<summary><strong>For developers: building from source</strong></summary>

Windows Font Changer is a native Rust app built with [egui](https://github.com/emilk/egui) and the Win32 API.

**Requirements:** Windows 10/11 and [Rust](https://rustup.rs/) (stable).

```bat
run.bat                  :: build and launch
cargo build --release    :: target\release\windows-font-changer.exe
build.bat                :: release build copied to dist\Windows Font Changer.exe
```

The default build links the Visual C++ runtime dynamically. For a fully self-contained executable:

```bat
set RUSTFLAGS=-C target-feature=+crt-static
cargo build --release
```

**How it works**

- Element fonts use `SystemParametersInfo` (`NONCLIENTMETRICS` and the icon title `LOGFONT`).
- System UI clears the Segoe UI entries under `HKLM\...\Fonts` and sets `HKLM\...\FontSubstitutes\Segoe UI`.
- Google Fonts are fetched from public Google Fonts endpoints (no API key). The catalog is cached in `%LOCALAPPDATA%\Windows Font Changer\google-fonts\`, and downloaded fonts are installed per-user in `%LOCALAPPDATA%\Microsoft\Windows\Fonts` with a matching entry under `HKCU\...\Fonts`.

**Project layout**

```
src/main.rs          App state, pages, dialogs, and Google Fonts UI
src/theme.rs         Colors, styles, controls, and icons
src/preview.rs       Font rendering and element previews
src/fonts.rs         Registry and Win32 font APIs
src/google_fonts.rs  Google Fonts catalog, download, and per-user install
```

</details>

## License

MIT. See [LICENSE](LICENSE).

## Disclaimer

Windows Font Changer changes Windows appearance settings. For System UI, it also changes registry keys under `HKEY_LOCAL_MACHINE`. Use it at your own risk and keep a backup. The authors aren't responsible for problems caused by unsuitable fonts or interrupted registry changes.
