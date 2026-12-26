//! Windows system fonts: non-client metrics, icon titles, and the Segoe UI substitute.
//! Backup files live in `%LOCALAPPDATA%\Windows Font Changer` (migrated from the
//! older `SysFont` and `WindowsFontGUI` folders when present).

use std::collections::{BTreeMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{COLORREF, LPARAM, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, CreateFontIndirectW, CreateSolidBrush, DeleteDC,
    DeleteObject, EnumFontFamiliesExW, FillRect, GetDC, GetDIBits, GetDeviceCaps,
    GetTextExtentPoint32W, GetTextMetricsW, ReleaseDC, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, TextOutW, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    FONTENUMPROCW, FONT_CHARSET, HDC, LOGFONTW, LOGPIXELSY, TEXTMETRICW,
    TRANSPARENT,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, NONCLIENTMETRICSW, SPI_GETICONTITLELOGFONT, SPI_GETNONCLIENTMETRICS,
    SPI_SETICONTITLELOGFONT, SPI_SETNONCLIENTMETRICS, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SW_SHOWNORMAL,
};
use windows::core::{w, PCWSTR};
use windows_registry::LOCAL_MACHINE;

const LF_FACESIZE: usize = 32;
const FONTS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
const SUBSTITUTES_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\FontSubstitutes";

const SEGOE_UI_FONT_VALUES: &[&str] = &[
    "Segoe UI (TrueType)",
    "Segoe UI Bold (TrueType)",
    "Segoe UI Bold Italic (TrueType)",
    "Segoe UI Italic (TrueType)",
    "Segoe UI Light (TrueType)",
    "Segoe UI Semibold (TrueType)",
    "Segoe UI Symbol (TrueType)",
    "Segoe UI Variable (TrueType)",
];

fn default_segoe_files() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("Segoe UI (TrueType)".into(), "segoeui.ttf".into()),
        ("Segoe UI Bold (TrueType)".into(), "segoeuib.ttf".into()),
        ("Segoe UI Bold Italic (TrueType)".into(), "segoeuiz.ttf".into()),
        ("Segoe UI Italic (TrueType)".into(), "segoeuii.ttf".into()),
        ("Segoe UI Light (TrueType)".into(), "segoeuil.ttf".into()),
        ("Segoe UI Semibold (TrueType)".into(), "seguisb.ttf".into()),
        ("Segoe UI Symbol (TrueType)".into(), "seguisym.ttf".into()),
        ("Segoe UI Variable (TrueType)".into(), "SegUIVar.ttf".into()),
    ])
}

pub const ELEMENT_ORDER: &[&str] = &[
    "caption",
    "sm_caption",
    "menu",
    "message",
    "status",
    "icon",
];

#[derive(Debug)]
pub enum FontError {
    AdminRequired(String),
    Message(String),
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AdminRequired(text) | Self::Message(text) => f.write_str(text),
        }
    }
}

pub type FontResult<T> = Result<T, FontError>;

fn msg(text: impl Into<String>) -> FontError {
    FontError::Message(text.into())
}

fn admin(text: impl Into<String>) -> FontError {
    FontError::AdminRequired(text.into())
}

fn map_win(context: &str, err: windows::core::Error) -> FontError {
    let code = err.code().0 as u32;
    if code == 5 || code == 0x8007_0005 {
        admin(format!("{context} needs Administrator rights."))
    } else {
        msg(format!("{context}: {err}"))
    }
}

fn map_reg(context: &str, err: impl ToString) -> FontError {
    let text = err.to_string();
    let lower = text.to_ascii_lowercase();
    if lower.contains("access") || lower.contains("denied") || text.contains("0x80070005") {
        admin(format!("{context} needs Administrator rights."))
    } else {
        msg(format!("{context}: {text}"))
    }
}

#[derive(Clone, Debug)]
pub struct ElementFont {
    pub key: String,
    pub face: String,
    pub size_pt: f32,
    pub weight: i32,
}

#[derive(Clone, Debug)]
pub struct ElementUpdate {
    pub key: String,
    pub face: String,
    pub size_pt: f32,
    pub weight: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ElementRecord {
    face: String,
    size_pt: f64,
    #[serde(default)]
    weight: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct SystemUiRecord {
    #[serde(default)]
    fonts: BTreeMap<String, String>,
    #[serde(default)]
    substitute: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BackupFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default)]
    elements: BTreeMap<String, ElementRecord>,
    #[serde(default)]
    system_ui: Option<SystemUiRecord>,
    /// Legacy segoe-only backups.
    #[serde(default, skip_serializing)]
    fonts: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing)]
    substitute: Option<String>,
}

#[derive(Clone, Debug)]
pub struct BackupInfo {
    pub path: PathBuf,
    pub created_at: Option<String>,
    pub substitute: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SnapshotInfo {
    pub path: PathBuf,
    pub label: String,
    pub created_at: Option<String>,
    pub substitute: Option<String>,
}

/// Read-only view of what a backup contains, used to review a restore.
#[derive(Clone, Debug)]
pub struct BackupContents {
    pub elements: Vec<ElementFont>,
    pub substitute: Option<String>,
    pub has_system_ui: bool,
}

#[derive(Clone, Debug, Default)]
pub struct RestoreResult {
    pub elements_restored: bool,
    pub system_ui_restored: bool,
    pub sign_out_needed: bool,
}

/// A white-on-transparent text mask that can be tinted by the UI.
pub struct TextMask {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

pub fn backup_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"));
    let primary = base.join("Windows Font Changer");
    if primary.exists() {
        return primary;
    }
    // Migrate backups from the pre-rename folders without losing data.
    for legacy_name in ["SysFont", "WindowsFontGUI"] {
        let legacy = base.join(legacy_name);
        if legacy.exists() {
            if std::fs::rename(&legacy, &primary).is_ok() {
                return primary;
            }
            return legacy;
        }
    }
    primary
}

fn original_backup_file() -> PathBuf {
    backup_dir().join("original_fonts.json")
}

fn snapshots_dir() -> PathBuf {
    backup_dir().join("snapshots")
}

fn legacy_segoe_backup() -> PathBuf {
    backup_dir().join("segoe_backup.json")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn face_of(font: &LOGFONTW) -> String {
    let end = font
        .lfFaceName
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(font.lfFaceName.len());
    String::from_utf16_lossy(&font.lfFaceName[..end])
}

fn set_face(font: &mut LOGFONTW, face: &str, size_pt: Option<f32>, weight: Option<i32>) {
    font.lfFaceName = [0; LF_FACESIZE];
    for (index, unit) in face.encode_utf16().take(LF_FACESIZE - 1).enumerate() {
        font.lfFaceName[index] = unit;
    }
    if let Some(size) = size_pt {
        font.lfHeight = pt_to_height(size);
    }
    if let Some(weight) = weight {
        font.lfWeight = weight;
    }
}

fn screen_dpi() -> i32 {
    unsafe {
        let dc = GetDC(None);
        let dpi = GetDeviceCaps(Some(dc), LOGPIXELSY);
        let _ = ReleaseDC(None, dc);
        if dpi <= 0 {
            96
        } else {
            dpi
        }
    }
}

fn height_to_pt(height: i32) -> f32 {
    if height == 0 {
        return 9.0;
    }
    (height.unsigned_abs() as f32) * 72.0 / (screen_dpi() as f32)
}

fn pt_to_height(pt: f32) -> i32 {
    -((pt * screen_dpi() as f32 / 72.0).round() as i32)
}

fn read_metrics() -> FontResult<NONCLIENTMETRICSW> {
    unsafe {
        let mut metrics = NONCLIENTMETRICSW::default();
        let full = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        metrics.cbSize = full;
        if SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            Some(&mut metrics as *mut NONCLIENTMETRICSW as *mut c_void),
            Default::default(),
        )
        .is_err()
        {
            metrics.cbSize = full.saturating_sub(4);
            SystemParametersInfoW(
                SPI_GETNONCLIENTMETRICS,
                metrics.cbSize,
                Some(&mut metrics as *mut NONCLIENTMETRICSW as *mut c_void),
                Default::default(),
            )
            .map_err(|err| map_win("Reading window metrics", err))?;
        }
        Ok(metrics)
    }
}

fn read_icon_font() -> FontResult<LOGFONTW> {
    unsafe {
        let mut font = LOGFONTW::default();
        SystemParametersInfoW(
            SPI_GETICONTITLELOGFONT,
            std::mem::size_of::<LOGFONTW>() as u32,
            Some(&mut font as *mut LOGFONTW as *mut c_void),
            Default::default(),
        )
        .map_err(|err| map_win("Reading the desktop icon font", err))?;
        Ok(font)
    }
}

pub fn get_element_fonts() -> FontResult<Vec<ElementFont>> {
    let metrics = read_metrics()?;
    let icon = read_icon_font()?;
    let rows = [
        ("caption", &metrics.lfCaptionFont),
        ("sm_caption", &metrics.lfSmCaptionFont),
        ("menu", &metrics.lfMenuFont),
        ("message", &metrics.lfMessageFont),
        ("status", &metrics.lfStatusFont),
        ("icon", &icon),
    ];
    Ok(rows
        .into_iter()
        .map(|(key, font)| ElementFont {
            key: key.to_owned(),
            face: face_of(font),
            size_pt: height_to_pt(font.lfHeight),
            weight: font.lfWeight,
        })
        .collect())
}

pub fn apply_element_fonts(updates: &[ElementUpdate], create_backup: bool) -> FontResult<()> {
    if updates.is_empty() {
        return Ok(());
    }
    if create_backup {
        ensure_original_backup()?;
    }

    let mut metrics = read_metrics()?;
    let mut icon = read_icon_font()?;
    let mut touch_metrics = false;
    let mut touch_icon = false;

    for update in updates {
        let font = match update.key.as_str() {
            "caption" => {
                touch_metrics = true;
                &mut metrics.lfCaptionFont
            }
            "sm_caption" => {
                touch_metrics = true;
                &mut metrics.lfSmCaptionFont
            }
            "menu" => {
                touch_metrics = true;
                &mut metrics.lfMenuFont
            }
            "message" => {
                touch_metrics = true;
                &mut metrics.lfMessageFont
            }
            "status" => {
                touch_metrics = true;
                &mut metrics.lfStatusFont
            }
            "icon" => {
                touch_icon = true;
                &mut icon
            }
            _ => continue,
        };
        let weight = update.weight.unwrap_or(400);
        set_face(font, &update.face, Some(update.size_pt), Some(weight));
    }

    let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    unsafe {
        if touch_metrics {
            metrics.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
            SystemParametersInfoW(
                SPI_SETNONCLIENTMETRICS,
                metrics.cbSize,
                Some(&mut metrics as *mut NONCLIENTMETRICSW as *mut c_void),
                flags,
            )
            .map_err(|err| map_win("Applying window fonts", err))?;
        }
        if touch_icon {
            SystemParametersInfoW(
                SPI_SETICONTITLELOGFONT,
                std::mem::size_of::<LOGFONTW>() as u32,
                Some(&mut icon as *mut LOGFONTW as *mut c_void),
                flags,
            )
            .map_err(|err| map_win("Applying the desktop icon font", err))?;
        }
    }
    Ok(())
}

unsafe extern "system" fn enum_font_proc(
    font: *const LOGFONTW,
    _metric: *const TEXTMETRICW,
    _font_type: u32,
    param: LPARAM,
) -> i32 {
    if font.is_null() || param.0 == 0 {
        return 1;
    }
    let families = &mut *(param.0 as *mut Vec<String>);
    let name = face_of(&*font);
    if !name.is_empty() && !name.starts_with('@') {
        families.push(name);
    }
    1
}

pub fn list_installed_fonts() -> FontResult<Vec<String>> {
    let mut families = Vec::new();
    unsafe {
        let dc = GetDC(None);
        if dc.0.is_null() {
            return Err(msg("Could not read installed fonts."));
        }
        let mut request = LOGFONTW::default();
        request.lfCharSet = FONT_CHARSET(1);
        let proc: FONTENUMPROCW = Some(enum_font_proc);
        EnumFontFamiliesExW(
            dc,
            &request,
            proc,
            LPARAM(&mut families as *mut Vec<String> as isize),
            0,
        );
        let _ = ReleaseDC(None, dc);
    }
    let unique: HashSet<String> = families.into_iter().collect();
    let mut names: Vec<String> = unique.into_iter().collect();
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

pub fn get_system_ui_substitute() -> Option<String> {
    let key = LOCAL_MACHINE.open(SUBSTITUTES_KEY).ok()?;
    let value = key.get_string("Segoe UI").ok()?;
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn read_segoe_font_values() -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let Ok(key) = LOCAL_MACHINE.open(FONTS_KEY) else {
        return values;
    };
    for name in SEGOE_UI_FONT_VALUES {
        if let Ok(value) = key.get_string(*name) {
            values.insert((*name).to_owned(), value);
        }
    }
    values
}

fn utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = tod / 3_600;
    let minute = (tod % 3_600) / 60;
    let second = tod % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}+00:00")
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    (year as i32, month as u32, day as u32)
}

fn local_stamp() -> String {
    let time = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
    )
}

fn capture_font_state() -> FontResult<BackupFile> {
    let mut elements = BTreeMap::new();
    for element in get_element_fonts()? {
        elements.insert(
            element.key,
            ElementRecord {
                face: element.face,
                size_pt: element.size_pt as f64,
                weight: element.weight,
            },
        );
    }
    Ok(BackupFile {
        version: 2,
        created_at: Some(utc_now()),
        label: None,
        elements,
        system_ui: Some(SystemUiRecord {
            fonts: read_segoe_font_values(),
            substitute: get_system_ui_substitute(),
        }),
        fonts: None,
        substitute: None,
    })
}

fn write_backup(path: &Path, payload: &BackupFile) -> FontResult<PathBuf> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| msg(err.to_string()))?;
    }
    let text = serde_json::to_string_pretty(payload).map_err(|err| msg(err.to_string()))?;
    std::fs::write(path, text).map_err(|err| msg(err.to_string()))?;
    Ok(path.to_path_buf())
}

pub fn ensure_original_backup() -> FontResult<PathBuf> {
    let path = original_backup_file();
    if path.exists() {
        return Ok(path);
    }
    write_backup(&path, &capture_font_state()?)
}

pub fn save_original_backup(overwrite: bool) -> FontResult<PathBuf> {
    let path = original_backup_file();
    if path.exists() && !overwrite {
        return Err(msg(
            "An original backup already exists. Overwrite it only if the current fonts should become the baseline.",
        ));
    }
    write_backup(&path, &capture_font_state()?)
}

pub fn save_named_snapshot(label: Option<&str>) -> FontResult<PathBuf> {
    let safe = label
        .unwrap_or("snapshot")
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_owned();
    let name = format!("{}_{}.json", local_stamp(), if safe.is_empty() { "snapshot" } else { &safe });
    let mut payload = capture_font_state()?;
    payload.label = Some(label.unwrap_or("snapshot").to_owned());
    write_backup(&snapshots_dir().join(name), &payload)
}

pub fn get_original_backup_info() -> Option<BackupInfo> {
    let path = original_backup_file();
    if !path.exists() {
        return None;
    }
    let data = load_backup(&path).ok()?;
    Some(BackupInfo {
        path,
        created_at: data.created_at,
        substitute: data.system_ui.and_then(|ui| ui.substitute),
    })
}

pub fn list_snapshots() -> Vec<SnapshotInfo> {
    let dir = snapshots_dir();
    let mut items = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return items;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Ok(data) = load_backup(&path) else {
            continue;
        };
        let label = data
            .label
            .clone()
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("snapshot")
                    .to_owned()
            });
        let substitute = data
            .system_ui
            .as_ref()
            .and_then(|ui| ui.substitute.clone());
        items.push(SnapshotInfo {
            path,
            label,
            created_at: data.created_at,
            substitute,
        });
    }
    items.sort_by(|a, b| b.path.file_name().cmp(&a.path.file_name()));
    items
}

pub fn read_backup_contents(path: &Path) -> FontResult<BackupContents> {
    let data = load_backup(path)?;
    let elements = data
        .elements
        .into_iter()
        .map(|(key, record)| ElementFont {
            key,
            face: record.face,
            size_pt: record.size_pt as f32,
            weight: if record.weight == 0 { 400 } else { record.weight },
        })
        .collect();
    let has_system_ui = data.system_ui.is_some();
    let substitute = data.system_ui.and_then(|ui| ui.substitute);
    Ok(BackupContents {
        elements,
        substitute,
        has_system_ui,
    })
}

fn load_backup(path: &Path) -> FontResult<BackupFile> {
    let text = std::fs::read_to_string(path).map_err(|err| msg(err.to_string()))?;
    let mut data: BackupFile = serde_json::from_str(&text).map_err(|err| msg(err.to_string()))?;
    if data.elements.is_empty() {
        if let Some(fonts) = data.fonts.take() {
            data.system_ui = Some(SystemUiRecord {
                fonts,
                substitute: data.substitute.clone(),
            });
        }
    }
    Ok(data)
}

fn apply_system_ui_record(system_ui: &SystemUiRecord, restore_defaults_if_empty: bool) -> FontResult<()> {
    if !is_admin() {
        return Err(admin(
            "Administrator privileges are required to restore the system UI font.",
        ));
    }

    let mut fonts = if restore_defaults_if_empty {
        default_segoe_files()
    } else {
        BTreeMap::new()
    };
    for (name, value) in &system_ui.fonts {
        if !value.is_empty() {
            fonts.insert(name.clone(), value.clone());
        }
    }
    if fonts.is_empty() && restore_defaults_if_empty {
        fonts = default_segoe_files();
    }

    let fonts_key = LOCAL_MACHINE
        .create(FONTS_KEY)
        .map_err(|err| map_reg("Updating font registrations", err))?;
    for (name, value) in &fonts {
        fonts_key
            .set_string(name, value)
            .map_err(|err| map_reg("Updating font registrations", err))?;
    }

    let substitutes = LOCAL_MACHINE
        .create(SUBSTITUTES_KEY)
        .map_err(|err| map_reg("Updating the Segoe UI substitute", err))?;
    if let Some(substitute) = system_ui
        .substitute
        .as_ref()
        .filter(|value| !value.is_empty())
    {
        substitutes
            .set_string("Segoe UI", substitute)
            .map_err(|err| map_reg("Updating the Segoe UI substitute", err))?;
    } else if let Err(err) = substitutes.remove_value("Segoe UI") {
        let missing = err.to_string().to_ascii_lowercase().contains("cannot find");
        if !missing && !err.to_string().contains("2") {
            return Err(map_reg("Removing the Segoe UI substitute", err));
        }
    }
    Ok(())
}

pub fn restore_from_backup(path: &Path, include_system_ui: bool) -> FontResult<RestoreResult> {
    let target = if path.exists() {
        path.to_path_buf()
    } else if include_system_ui && legacy_segoe_backup().exists() {
        legacy_segoe_backup()
    } else {
        return Err(msg(format!("No backup found at {}", path.display())));
    };

    let data = load_backup(&target)?;
    let mut result = RestoreResult::default();
    if !data.elements.is_empty() {
        let updates = data
            .elements
            .iter()
            .map(|(key, record)| ElementUpdate {
                key: key.clone(),
                face: record.face.clone(),
                size_pt: record.size_pt as f32,
                weight: Some(if record.weight == 0 { 400 } else { record.weight }),
            })
            .collect::<Vec<_>>();
        apply_element_fonts(&updates, false)?;
        result.elements_restored = true;
    }

    if include_system_ui {
        if let Some(system_ui) = &data.system_ui {
            apply_system_ui_record(system_ui, true)?;
            result.system_ui_restored = true;
            result.sign_out_needed = true;
        }
    }
    Ok(result)
}

pub fn restore_original_fonts(include_system_ui: bool) -> FontResult<RestoreResult> {
    let original = original_backup_file();
    let legacy = legacy_segoe_backup();
    if !original.exists() && !legacy.exists() {
        apply_all_elements("Segoe UI", 9.0, false)?;
        if include_system_ui {
            apply_system_ui_record(
                &SystemUiRecord {
                    fonts: default_segoe_files(),
                    substitute: None,
                },
                true,
            )?;
            return Ok(RestoreResult {
                elements_restored: true,
                system_ui_restored: true,
                sign_out_needed: true,
            });
        }
        return Ok(RestoreResult {
            elements_restored: true,
            system_ui_restored: false,
            sign_out_needed: false,
        });
    }
    let path = if original.exists() { original } else { legacy };
    restore_from_backup(&path, include_system_ui)
}

pub fn apply_system_ui_font(font_name: &str) -> FontResult<()> {
    if !is_admin() {
        return Err(admin(
            "Administrator privileges are required to change the system UI font.",
        ));
    }
    ensure_original_backup()?;
    let fonts_key = LOCAL_MACHINE
        .create(FONTS_KEY)
        .map_err(|err| map_reg("Clearing Segoe UI registrations", err))?;
    for name in SEGOE_UI_FONT_VALUES {
        fonts_key
            .set_string(*name, "")
            .map_err(|err| map_reg("Clearing Segoe UI registrations", err))?;
    }
    let substitutes = LOCAL_MACHINE
        .create(SUBSTITUTES_KEY)
        .map_err(|err| map_reg("Setting the Segoe UI substitute", err))?;
    substitutes
        .set_string("Segoe UI", font_name)
        .map_err(|err| map_reg("Setting the Segoe UI substitute", err))?;
    Ok(())
}

pub fn restore_system_ui_font() -> FontResult<()> {
    if !is_admin() {
        return Err(admin(
            "Administrator privileges are required to restore the system UI font.",
        ));
    }
    let original = original_backup_file();
    if original.exists() {
        let data = load_backup(&original)?;
        return apply_system_ui_record(&data.system_ui.unwrap_or_default(), true);
    }
    let legacy = legacy_segoe_backup();
    if legacy.exists() {
        let data = load_backup(&legacy)?;
        return apply_system_ui_record(&data.system_ui.unwrap_or_default(), true);
    }
    apply_system_ui_record(
        &SystemUiRecord {
            fonts: default_segoe_files(),
            substitute: None,
        },
        true,
    )
}

pub fn apply_all_elements(face: &str, size_pt: f32, create_backup: bool) -> FontResult<()> {
    let updates = ELEMENT_ORDER
        .iter()
        .map(|key| ElementUpdate {
            key: (*key).to_owned(),
            face: face.to_owned(),
            size_pt,
            weight: Some(400),
        })
        .collect::<Vec<_>>();
    apply_element_fonts(&updates, create_backup)
}

pub fn restart_explorer() -> FontResult<()> {
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/IM", "explorer.exe"])
        .output();
    std::process::Command::new("explorer.exe")
        .spawn()
        .map_err(|err| msg(format!("Could not start Explorer: {err}")))?;
    Ok(())
}

pub fn relaunch_as_admin() -> FontResult<()> {
    let executable = std::env::current_exe().map_err(|err| msg(err.to_string()))?;
    let params = std::env::args()
        .skip(1)
        .map(|arg| {
            if arg.contains(' ') {
                format!("\"{arg}\"")
            } else {
                arg
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let file = wide(&executable.display().to_string());
    let param_wide = wide(&params);
    let code = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(file.as_ptr()),
            if params.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(param_wide.as_ptr())
            },
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (code.0 as isize) <= 32 {
        return Err(msg("Elevation was cancelled or failed."));
    }
    Ok(())
}

pub fn open_backup_folder() -> FontResult<()> {
    let dir = backup_dir();
    std::fs::create_dir_all(&dir).map_err(|err| msg(err.to_string()))?;
    let path = wide(&dir.display().to_string());
    let code = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (code.0 as isize) <= 32 {
        return Err(msg("Could not open the backup folder."));
    }
    Ok(())
}

unsafe fn measure_units(hdc: HDC, units: &[u16]) -> i32 {
    if units.is_empty() {
        return 0;
    }
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, units, &mut size);
    size.cx
}

/// Render wrapped text as a white alpha mask. The caller tints it with the
/// current theme color, so previews work in both light and dark mode.
pub fn render_text_mask(
    face: &str,
    text: &str,
    pixel_height: i32,
    max_width: i32,
    max_height: i32,
) -> Option<TextMask> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let px = pixel_height.clamp(6, 400);
    let max_w = max_width.clamp(24, 2400);
    let max_h = max_height.clamp(8, 2400);

    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(Some(screen));
        if memory.0.is_null() {
            let _ = ReleaseDC(None, screen);
            return None;
        }

        let mut logfont = LOGFONTW::default();
        logfont.lfHeight = -px;
        logfont.lfWeight = 400;
        logfont.lfCharSet = FONT_CHARSET(1);
        logfont.lfQuality = ANTIALIASED_QUALITY;
        set_face(&mut logfont, face, None, Some(400));
        let font = CreateFontIndirectW(&logfont);
        if font.0.is_null() {
            let _ = DeleteDC(memory);
            let _ = ReleaseDC(None, screen);
            return None;
        }
        let previous_font = SelectObject(memory, font.into());

        let mut metrics = TEXTMETRICW::default();
        let _ = GetTextMetricsW(memory, &mut metrics);
        let line_h = (metrics.tmHeight + metrics.tmExternalLeading).max(px + 2);

        // Greedy word wrapping with a character-level fallback for words wider
        // than the preview card.
        let mut lines: Vec<Vec<u16>> = Vec::new();
        let mut current: Vec<u16> = Vec::new();
        for word in text.split_whitespace() {
            let word_units: Vec<u16> = word.encode_utf16().collect();
            let word_w = measure_units(memory, &word_units);
            if current.is_empty() {
                if word_w <= max_w {
                    current = word_units;
                    continue;
                }
            } else {
                let mut candidate = current.clone();
                candidate.push(b' ' as u16);
                candidate.extend_from_slice(&word_units);
                if measure_units(memory, &candidate) <= max_w {
                    current = candidate;
                    continue;
                }
                lines.push(std::mem::take(&mut current));
                if word_w <= max_w {
                    current = word_units;
                    continue;
                }
            }
            for ch in word.chars() {
                let mut buf = [0u16; 2];
                let units = ch.encode_utf16(&mut buf);
                let mut candidate = current.clone();
                candidate.extend_from_slice(units);
                if measure_units(memory, &candidate) > max_w && !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    current.extend_from_slice(units);
                } else {
                    current = candidate;
                }
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        if lines.is_empty() {
            lines.push(text.encode_utf16().collect());
        }

        let visible_lines = ((max_h + line_h - 1) / line_h).max(1) as usize;
        let shown = lines.len().min(visible_lines);
        let content_w = lines
            .iter()
            .take(shown)
            .map(|line| measure_units(memory, line))
            .max()
            .unwrap_or(1);
        let width = content_w.clamp(1, max_w);
        let height = ((shown as i32) * line_h).min(max_h).max(1);

        let bitmap = CreateCompatibleBitmap(screen, width, height);
        if bitmap.0.is_null() {
            let _ = SelectObject(memory, previous_font);
            let _ = DeleteObject(font.into());
            let _ = DeleteDC(memory);
            let _ = ReleaseDC(None, screen);
            return None;
        }
        let previous_bitmap = SelectObject(memory, bitmap.into());
        let black = CreateSolidBrush(COLORREF(0));
        let bounds = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let _ = FillRect(memory, &bounds, black);
        let _ = SetBkColor(memory, COLORREF(0));
        let _ = SetTextColor(memory, COLORREF(0x00FF_FFFF));
        let _ = SetBkMode(memory, TRANSPARENT);
        for (index, line) in lines.iter().take(shown).enumerate() {
            let y = index as i32 * line_h;
            if y >= height {
                break;
            }
            let _ = TextOutW(memory, 0, y, line);
        }

        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            bmiColors: std::mem::zeroed(),
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let rows = GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut c_void),
            &mut info,
            DIB_RGB_COLORS,
        );

        let _ = SelectObject(memory, previous_font);
        let _ = SelectObject(memory, previous_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteObject(black.into());
        let _ = DeleteDC(memory);
        let _ = ReleaseDC(None, screen);

        if rows == 0 {
            return None;
        }
        let mut rgba = Vec::with_capacity(pixels.len());
        for chunk in pixels.chunks_exact(4) {
            let coverage = chunk[1];
            rgba.extend_from_slice(&[255, 255, 255, coverage]);
        }
        Some(TextMask {
            width: width as usize,
            height: height as usize,
            rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{civil_from_days, get_element_fonts, list_installed_fonts};

    #[test]
    fn unix_epoch_is_1970() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn reads_installed_fonts_without_writing() {
        let fonts = list_installed_fonts().expect("font list");
        assert!(fonts.len() > 10, "expected installed fonts, got {}", fonts.len());
        let elements = get_element_fonts().expect("metrics");
        assert_eq!(elements.len(), 6);
        assert!(elements.iter().all(|element| !element.face.is_empty()));
    }
}
