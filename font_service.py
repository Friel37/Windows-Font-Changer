"""Windows system font read/write via SystemParametersInfo and registry."""

from __future__ import annotations

import json
import ctypes
import sys
from ctypes import wintypes
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path

import winreg

LF_FACESIZE = 32
SPI_GETNONCLIENTMETRICS = 0x0029
SPI_SETNONCLIENTMETRICS = 0x002A
SPI_GETICONTITLELOGFONT = 0x001F
SPI_SETICONTITLELOGFONT = 0x0022
SPIF_UPDATEINIFILE = 0x01
SPIF_SENDCHANGE = 0x02

FONTS_KEY = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts"
SUBSTITUTES_KEY = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\FontSubstitutes"

# Segoe UI registry names cleared when substituting the system UI font.
SEGOE_UI_FONT_VALUES = (
    "Segoe UI (TrueType)",
    "Segoe UI Bold (TrueType)",
    "Segoe UI Bold Italic (TrueType)",
    "Segoe UI Italic (TrueType)",
    "Segoe UI Light (TrueType)",
    "Segoe UI Semibold (TrueType)",
    "Segoe UI Symbol (TrueType)",
    "Segoe UI Variable (TrueType)",
)

# Known defaults used when restoring if no backup exists.
DEFAULT_SEGOE_UI_FILES = {
    "Segoe UI (TrueType)": "segoeui.ttf",
    "Segoe UI Bold (TrueType)": "segoeuib.ttf",
    "Segoe UI Bold Italic (TrueType)": "segoeuiz.ttf",
    "Segoe UI Italic (TrueType)": "segoeuii.ttf",
    "Segoe UI Light (TrueType)": "segoeuil.ttf",
    "Segoe UI Semibold (TrueType)": "seguisb.ttf",
    "Segoe UI Symbol (TrueType)": "seguisym.ttf",
    "Segoe UI Variable (TrueType)": "SegUIVar.ttf",
}

BACKUP_DIR = Path.home() / "AppData" / "Local" / "SysFont"
_LEGACY_BACKUP_DIR = Path.home() / "AppData" / "Local" / "WindowsFontGUI"
if not BACKUP_DIR.exists() and _LEGACY_BACKUP_DIR.exists():
    try:
        _LEGACY_BACKUP_DIR.rename(BACKUP_DIR)
    except OSError:
        BACKUP_DIR = _LEGACY_BACKUP_DIR
ORIGINAL_BACKUP_FILE = BACKUP_DIR / "original_fonts.json"
SNAPSHOTS_DIR = BACKUP_DIR / "snapshots"
# Legacy path from earlier builds.
LEGACY_SEGOE_BACKUP = BACKUP_DIR / "segoe_backup.json"

user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32


class LOGFONTW(ctypes.Structure):
    _fields_ = [
        ("lfHeight", wintypes.LONG),
        ("lfWidth", wintypes.LONG),
        ("lfEscapement", wintypes.LONG),
        ("lfOrientation", wintypes.LONG),
        ("lfWeight", wintypes.LONG),
        ("lfItalic", wintypes.BYTE),
        ("lfUnderline", wintypes.BYTE),
        ("lfStrikeOut", wintypes.BYTE),
        ("lfCharSet", wintypes.BYTE),
        ("lfOutPrecision", wintypes.BYTE),
        ("lfClipPrecision", wintypes.BYTE),
        ("lfQuality", wintypes.BYTE),
        ("lfPitchAndFamily", wintypes.BYTE),
        ("lfFaceName", wintypes.WCHAR * LF_FACESIZE),
    ]


class NONCLIENTMETRICSW(ctypes.Structure):
    _fields_ = [
        ("cbSize", wintypes.UINT),
        ("iBorderWidth", ctypes.c_int),
        ("iScrollWidth", ctypes.c_int),
        ("iScrollHeight", ctypes.c_int),
        ("iCaptionWidth", ctypes.c_int),
        ("iCaptionHeight", ctypes.c_int),
        ("lfCaptionFont", LOGFONTW),
        ("iSmCaptionWidth", ctypes.c_int),
        ("iSmCaptionHeight", ctypes.c_int),
        ("lfSmCaptionFont", LOGFONTW),
        ("iMenuWidth", ctypes.c_int),
        ("iMenuHeight", ctypes.c_int),
        ("lfMenuFont", LOGFONTW),
        ("lfStatusFont", LOGFONTW),
        ("lfMessageFont", LOGFONTW),
        ("iPaddedBorderWidth", ctypes.c_int),
    ]


@dataclass
class ElementFont:
    key: str
    label: str
    description: str
    face: str
    size_pt: float
    weight: int = 400


def is_admin() -> bool:
    try:
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except Exception:
        return False


def _height_to_pt(lf_height: int) -> float:
    if lf_height == 0:
        return 9.0
    hdc = user32.GetDC(0)
    try:
        dpi = gdi32.GetDeviceCaps(hdc, 90)  # LOGPIXELSY
        return abs(lf_height) * 72.0 / dpi
    finally:
        user32.ReleaseDC(0, hdc)


def _pt_to_height(pt: float) -> int:
    hdc = user32.GetDC(0)
    try:
        dpi = gdi32.GetDeviceCaps(hdc, 90)
        return -int(round(pt * dpi / 72.0))
    finally:
        user32.ReleaseDC(0, hdc)


def _face_name(lf: LOGFONTW) -> str:
    return lf.lfFaceName.split("\x00", 1)[0]


def _set_face(lf: LOGFONTW, face: str, size_pt: float | None = None, weight: int | None = None) -> None:
    lf.lfFaceName = face[: LF_FACESIZE - 1]
    if size_pt is not None:
        lf.lfHeight = _pt_to_height(size_pt)
    if weight is not None:
        lf.lfWeight = weight


def get_nonclient_metrics() -> NONCLIENTMETRICSW:
    ncm = NONCLIENTMETRICSW()
    ncm.cbSize = ctypes.sizeof(NONCLIENTMETRICSW)
    ok = user32.SystemParametersInfoW(
        SPI_GETNONCLIENTMETRICS,
        ncm.cbSize,
        ctypes.byref(ncm),
        0,
    )
    if not ok:
        raise OSError("Failed to read non-client metrics")
    return ncm


def get_icon_title_font() -> LOGFONTW:
    lf = LOGFONTW()
    ok = user32.SystemParametersInfoW(
        SPI_GETICONTITLELOGFONT,
        ctypes.sizeof(LOGFONTW),
        ctypes.byref(lf),
        0,
    )
    if not ok:
        raise OSError("Failed to read icon title font")
    return lf


def get_element_fonts() -> list[ElementFont]:
    ncm = get_nonclient_metrics()
    icon = get_icon_title_font()
    return [
        ElementFont(
            "caption",
            "Title bars",
            "Window title bar text",
            _face_name(ncm.lfCaptionFont),
            _height_to_pt(ncm.lfCaptionFont.lfHeight),
            ncm.lfCaptionFont.lfWeight,
        ),
        ElementFont(
            "sm_caption",
            "Palette titles",
            "Small caption / floating palette titles",
            _face_name(ncm.lfSmCaptionFont),
            _height_to_pt(ncm.lfSmCaptionFont.lfHeight),
            ncm.lfSmCaptionFont.lfWeight,
        ),
        ElementFont(
            "menu",
            "Menus",
            "Menu bar and context menu text",
            _face_name(ncm.lfMenuFont),
            _height_to_pt(ncm.lfMenuFont.lfHeight),
            ncm.lfMenuFont.lfWeight,
        ),
        ElementFont(
            "message",
            "Message boxes",
            "Dialog and message box body text",
            _face_name(ncm.lfMessageFont),
            _height_to_pt(ncm.lfMessageFont.lfHeight),
            ncm.lfMessageFont.lfWeight,
        ),
        ElementFont(
            "status",
            "Status bar",
            "Status bar and tooltip-style chrome text",
            _face_name(ncm.lfStatusFont),
            _height_to_pt(ncm.lfStatusFont.lfHeight),
            ncm.lfStatusFont.lfWeight,
        ),
        ElementFont(
            "icon",
            "Desktop icons",
            "Desktop and folder icon labels",
            _face_name(icon),
            _height_to_pt(icon.lfHeight),
            icon.lfWeight,
        ),
    ]


def apply_element_fonts(
    updates: dict[str, tuple[str, float]],
    weight: int = 400,
    *,
    create_backup: bool = True,
) -> None:
    """Apply per-element fonts. updates maps key -> (face, size_pt)."""
    if create_backup:
        ensure_original_backup()
    ncm = get_nonclient_metrics()
    icon = get_icon_title_font()

    mapping: dict[str, LOGFONTW] = {
        "caption": ncm.lfCaptionFont,
        "sm_caption": ncm.lfSmCaptionFont,
        "menu": ncm.lfMenuFont,
        "message": ncm.lfMessageFont,
        "status": ncm.lfStatusFont,
        "icon": icon,
    }

    for key, (face, size_pt) in updates.items():
        lf = mapping.get(key)
        if lf is None:
            continue
        _set_face(lf, face, size_pt, weight)

    ncm.cbSize = ctypes.sizeof(NONCLIENTMETRICSW)
    flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE

    if any(k != "icon" for k in updates):
        ok = user32.SystemParametersInfoW(
            SPI_SETNONCLIENTMETRICS,
            ncm.cbSize,
            ctypes.byref(ncm),
            flags,
        )
        if not ok:
            raise OSError("Failed to apply non-client metrics")

    if "icon" in updates:
        ok = user32.SystemParametersInfoW(
            SPI_SETICONTITLELOGFONT,
            ctypes.sizeof(LOGFONTW),
            ctypes.byref(icon),
            flags,
        )
        if not ok:
            raise OSError("Failed to apply desktop icon font")


def list_installed_fonts() -> list[str]:
    """Enumerate unique font family names installed on the system."""
    families: set[str] = set()

    def callback(lpelfe, lpntme, font_type, lparam):  # noqa: ARG001
        name = lpelfe.contents.elfLogFont.lfFaceName
        if name and not name.startswith("@"):
            families.add(name)
        return 1

    class ENUMLOGFONTEXW(ctypes.Structure):
        _fields_ = [
            ("elfLogFont", LOGFONTW),
            ("elfFullName", wintypes.WCHAR * 64),
            ("elfStyle", wintypes.WCHAR * 32),
            ("elfScript", wintypes.WCHAR * 32),
        ]

    FONTENUMPROCW = ctypes.WINFUNCTYPE(
        ctypes.c_int,
        ctypes.POINTER(ENUMLOGFONTEXW),
        ctypes.c_void_p,
        wintypes.DWORD,
        wintypes.LPARAM,
    )

    enum_proc = FONTENUMPROCW(callback)
    lf = LOGFONTW()
    lf.lfCharSet = 1  # DEFAULT_CHARSET
    hdc = user32.GetDC(0)
    try:
        gdi32.EnumFontFamiliesExW(hdc, ctypes.byref(lf), enum_proc, 0, 0)
    finally:
        user32.ReleaseDC(0, hdc)

    return sorted(families, key=str.casefold)


def get_system_ui_substitute() -> str | None:
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, SUBSTITUTES_KEY) as key:
            value, _ = winreg.QueryValueEx(key, "Segoe UI")
            return str(value) if value else None
    except FileNotFoundError:
        return None
    except OSError:
        return None


def _read_segoe_font_values() -> dict[str, str]:
    values: dict[str, str] = {}
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, FONTS_KEY) as key:
            for name in SEGOE_UI_FONT_VALUES:
                try:
                    value, _ = winreg.QueryValueEx(key, name)
                    values[name] = "" if value is None else str(value)
                except FileNotFoundError:
                    continue
    except OSError:
        pass
    return values


def _utc_now() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat()


def capture_font_state() -> dict:
    """Snapshot current element fonts + Segoe UI registry mapping."""
    elements = {
        e.key: {"face": e.face, "size_pt": e.size_pt, "weight": e.weight}
        for e in get_element_fonts()
    }
    return {
        "version": 2,
        "created_at": _utc_now(),
        "elements": elements,
        "system_ui": {
            "fonts": _read_segoe_font_values(),
            "substitute": get_system_ui_substitute(),
        },
    }


def _write_backup(path: Path, payload: dict) -> Path:
    BACKUP_DIR.mkdir(parents=True, exist_ok=True)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2), encoding="utf-8")
    return path


def ensure_original_backup() -> Path:
    """Save a one-time original backup if none exists yet."""
    if ORIGINAL_BACKUP_FILE.exists():
        return ORIGINAL_BACKUP_FILE
    return _write_backup(ORIGINAL_BACKUP_FILE, capture_font_state())


def save_original_backup(overwrite: bool = False) -> Path:
    """Explicitly save/replace the original fonts backup."""
    if ORIGINAL_BACKUP_FILE.exists() and not overwrite:
        raise FileExistsError("An original backup already exists. Pass overwrite=True to replace it.")
    return _write_backup(ORIGINAL_BACKUP_FILE, capture_font_state())


def save_named_snapshot(label: str | None = None) -> Path:
    """Save a timestamped snapshot under AppData."""
    SNAPSHOTS_DIR.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    safe = "".join(c if c.isalnum() or c in "-_" else "_" for c in (label or "snapshot")).strip("_")
    name = f"{stamp}_{safe or 'snapshot'}.json"
    payload = capture_font_state()
    payload["label"] = label or "snapshot"
    return _write_backup(SNAPSHOTS_DIR / name, payload)


def original_backup_exists() -> bool:
    return ORIGINAL_BACKUP_FILE.exists()


def get_original_backup_info() -> dict | None:
    if not ORIGINAL_BACKUP_FILE.exists():
        return None
    try:
        data = json.loads(ORIGINAL_BACKUP_FILE.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    return {
        "path": str(ORIGINAL_BACKUP_FILE),
        "created_at": data.get("created_at"),
        "has_elements": bool(data.get("elements")),
        "substitute": (data.get("system_ui") or {}).get("substitute"),
    }


def list_snapshots() -> list[dict]:
    if not SNAPSHOTS_DIR.exists():
        return []
    items: list[dict] = []
    for path in sorted(SNAPSHOTS_DIR.glob("*.json"), reverse=True):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        items.append(
            {
                "path": str(path),
                "name": path.name,
                "label": data.get("label") or path.stem,
                "created_at": data.get("created_at"),
            }
        )
    return items


def _load_backup(path: Path) -> dict:
    data = json.loads(path.read_text(encoding="utf-8"))
    # Migrate legacy segoe-only backup shape.
    if "elements" not in data and "fonts" in data:
        data = {
            "version": 1,
            "created_at": data.get("created_at"),
            "elements": {},
            "system_ui": {
                "fonts": data.get("fonts") or {},
                "substitute": data.get("substitute"),
            },
        }
    return data


def _apply_system_ui_from_backup(system_ui: dict, *, restore_defaults_if_empty: bool = True) -> bool:
    """Apply Segoe registry state. Returns True if sign-out is recommended."""
    if not is_admin():
        raise PermissionError("Administrator privileges are required to restore the system UI font.")

    fonts = dict(DEFAULT_SEGOE_UI_FILES) if restore_defaults_if_empty else {}
    saved = system_ui.get("fonts") or {}
    fonts.update({k: v for k, v in saved.items() if v})
    if not fonts and restore_defaults_if_empty:
        fonts = dict(DEFAULT_SEGOE_UI_FILES)

    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, FONTS_KEY, 0, winreg.KEY_SET_VALUE) as key:
        for name, value in fonts.items():
            winreg.SetValueEx(key, name, 0, winreg.REG_SZ, value)

    substitute = system_ui.get("substitute")
    with winreg.OpenKey(
        winreg.HKEY_LOCAL_MACHINE, SUBSTITUTES_KEY, 0, winreg.KEY_SET_VALUE
    ) as key:
        if substitute:
            winreg.SetValueEx(key, "Segoe UI", 0, winreg.REG_SZ, str(substitute))
        else:
            try:
                winreg.DeleteValue(key, "Segoe UI")
            except FileNotFoundError:
                pass
    return True


def restore_from_backup(path: Path | None = None, *, include_system_ui: bool = True) -> dict:
    """
    Restore fonts from a backup file.
    Returns {"elements_restored": bool, "system_ui_restored": bool, "sign_out_needed": bool}.
    """
    target = path or ORIGINAL_BACKUP_FILE
    if not target.exists():
        # Fall back to legacy segoe backup for system UI only.
        if LEGACY_SEGOE_BACKUP.exists() and include_system_ui:
            target = LEGACY_SEGOE_BACKUP
        else:
            raise FileNotFoundError(f"No backup found at {target}")

    data = _load_backup(target)
    result = {"elements_restored": False, "system_ui_restored": False, "sign_out_needed": False}

    elements = data.get("elements") or {}
    if elements:
        updates: dict[str, tuple[str, float]] = {}
        weights: dict[str, int] = {}
        for key, info in elements.items():
            face = info.get("face")
            size = info.get("size_pt")
            if face is None or size is None:
                continue
            updates[key] = (str(face), float(size))
            if "weight" in info:
                weights[key] = int(info["weight"])
        if updates:
            # Apply with per-key weights when available.
            ncm = get_nonclient_metrics()
            icon = get_icon_title_font()
            mapping: dict[str, LOGFONTW] = {
                "caption": ncm.lfCaptionFont,
                "sm_caption": ncm.lfSmCaptionFont,
                "menu": ncm.lfMenuFont,
                "message": ncm.lfMessageFont,
                "status": ncm.lfStatusFont,
                "icon": icon,
            }
            for key, (face, size_pt) in updates.items():
                lf = mapping.get(key)
                if lf is None:
                    continue
                _set_face(lf, face, size_pt, weights.get(key))

            flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE
            ncm.cbSize = ctypes.sizeof(NONCLIENTMETRICSW)
            if any(k != "icon" for k in updates):
                ok = user32.SystemParametersInfoW(
                    SPI_SETNONCLIENTMETRICS, ncm.cbSize, ctypes.byref(ncm), flags
                )
                if not ok:
                    raise OSError("Failed to restore non-client metrics")
            if "icon" in updates:
                ok = user32.SystemParametersInfoW(
                    SPI_SETICONTITLELOGFONT, ctypes.sizeof(LOGFONTW), ctypes.byref(icon), flags
                )
                if not ok:
                    raise OSError("Failed to restore desktop icon font")
            result["elements_restored"] = True

    if include_system_ui and "system_ui" in data:
        _apply_system_ui_from_backup(data["system_ui"], restore_defaults_if_empty=True)
        result["system_ui_restored"] = True
        result["sign_out_needed"] = True

    return result


def restore_original_fonts(*, include_system_ui: bool = True) -> dict:
    if not ORIGINAL_BACKUP_FILE.exists() and not LEGACY_SEGOE_BACKUP.exists():
        # Restore stock Segoe UI defaults for system UI, and Segoe UI 9pt for elements.
        apply_all_elements("Segoe UI", 9.0, create_backup=False)
        if include_system_ui:
            if not is_admin():
                raise PermissionError(
                    "Administrator privileges are required to restore the system UI font."
                )
            _apply_system_ui_from_backup({"fonts": DEFAULT_SEGOE_UI_FILES, "substitute": None})
            return {
                "elements_restored": True,
                "system_ui_restored": True,
                "sign_out_needed": True,
            }
        return {"elements_restored": True, "system_ui_restored": False, "sign_out_needed": False}
    return restore_from_backup(
        ORIGINAL_BACKUP_FILE if ORIGINAL_BACKUP_FILE.exists() else LEGACY_SEGOE_BACKUP,
        include_system_ui=include_system_ui,
    )


def apply_system_ui_font(font_name: str) -> None:
    """Substitute Segoe UI with another font (requires admin). Sign-out needed."""
    if not is_admin():
        raise PermissionError("Administrator privileges are required to change the system UI font.")

    ensure_original_backup()

    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, FONTS_KEY, 0, winreg.KEY_SET_VALUE) as key:
        for name in SEGOE_UI_FONT_VALUES:
            try:
                winreg.SetValueEx(key, name, 0, winreg.REG_SZ, "")
            except FileNotFoundError:
                winreg.SetValueEx(key, name, 0, winreg.REG_SZ, "")

    with winreg.OpenKey(
        winreg.HKEY_LOCAL_MACHINE, SUBSTITUTES_KEY, 0, winreg.KEY_SET_VALUE
    ) as key:
        winreg.SetValueEx(key, "Segoe UI", 0, winreg.REG_SZ, font_name)


def restore_system_ui_font() -> None:
    """Restore Segoe UI mappings from original backup or known defaults (requires admin)."""
    if not is_admin():
        raise PermissionError("Administrator privileges are required to restore the system UI font.")

    if ORIGINAL_BACKUP_FILE.exists():
        data = _load_backup(ORIGINAL_BACKUP_FILE)
        _apply_system_ui_from_backup(data.get("system_ui") or {}, restore_defaults_if_empty=True)
        return

    if LEGACY_SEGOE_BACKUP.exists():
        data = _load_backup(LEGACY_SEGOE_BACKUP)
        _apply_system_ui_from_backup(data.get("system_ui") or {}, restore_defaults_if_empty=True)
        return

    _apply_system_ui_from_backup({"fonts": DEFAULT_SEGOE_UI_FILES, "substitute": None})


def apply_all_elements(face: str, size_pt: float, *, create_backup: bool = True) -> None:
    keys = ("caption", "sm_caption", "menu", "message", "status", "icon")
    apply_element_fonts({k: (face, size_pt) for k in keys}, create_backup=create_backup)


def restart_explorer() -> None:
    """Restart Explorer so some chrome refreshes without a full sign-out."""
    import subprocess

    subprocess.run(["taskkill", "/F", "/IM", "explorer.exe"], check=False, capture_output=True)
    subprocess.Popen(["explorer.exe"])


def relaunch_as_admin() -> None:
    """Relaunch this process elevated (works for script and frozen .exe)."""
    if getattr(sys, "frozen", False):
        executable = sys.executable
        params = " ".join(f'"{a}"' if " " in a else a for a in sys.argv[1:])
    else:
        executable = sys.executable
        args = [sys.argv[0], *sys.argv[1:]]
        params = " ".join(f'"{a}"' if " " in a else a for a in args)
    rc = ctypes.windll.shell32.ShellExecuteW(None, "runas", executable, params or None, None, 1)
    if rc <= 32:
        raise OSError(f"Elevation failed (code {rc})")


def open_backup_folder() -> None:
    BACKUP_DIR.mkdir(parents=True, exist_ok=True)
    ctypes.windll.shell32.ShellExecuteW(None, "open", str(BACKUP_DIR), None, None, 1)
