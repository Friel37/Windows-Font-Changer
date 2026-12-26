//! Google Fonts catalog fetching, font download, and per-user installation.
//!
//! Downloads use public Google Fonts endpoints (no API key). Installed fonts are
//! copied to `%LOCALAPPDATA%\Microsoft\Windows\Fonts` and registered under
//! `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts`, so no
//! administrator rights are required.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::AddFontResourceW;
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_FONTCHANGE,
};
use windows_registry::CURRENT_USER;

const CATALOG_URL: &str = "https://fonts.google.com/metadata/fonts";
const CSS_URL: &str = "https://fonts.googleapis.com/css2";
const USER_AGENT: &str = "Windows Font Changer/1.0";
const FONTS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
const MAX_CATALOG_BYTES: u64 = 16 * 1024 * 1024;
const MAX_CSS_BYTES: u64 = 256 * 1024;
const MAX_FONT_BYTES: usize = 64 * 1024 * 1024;
const CACHE_VERSION: u32 = 1;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FontStyle {
    pub weight: u16,
    pub italic: bool,
}

impl FontStyle {
    pub fn label(&self) -> String {
        let base = match self.weight {
            100 => "Thin",
            200 => "Extra Light",
            300 => "Light",
            400 => "Regular",
            500 => "Medium",
            600 => "Semi Bold",
            700 => "Bold",
            800 => "Extra Bold",
            900 => "Black",
            other => {
                return if self.italic {
                    format!("W{other} Italic")
                } else {
                    format!("W{other}")
                };
            }
        };
        if self.italic {
            if self.weight == 400 {
                "Italic".to_owned()
            } else {
                format!("{base} Italic")
            }
        } else {
            base.to_owned()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogFamily {
    pub family: String,
    pub category: String,
    pub styles: Vec<FontStyle>,
}

impl CatalogFamily {
    /// Prefer Regular when opening a family, otherwise its first style.
    pub fn default_style(&self) -> Option<FontStyle> {
        self.styles
            .iter()
            .find(|style| style.weight == 400 && !style.italic)
            .or_else(|| self.styles.first())
            .cloned()
    }
}

pub struct CatalogLoad {
    pub families: Vec<CatalogFamily>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug)]
pub struct InstallOutcome {
    pub family: String,
    pub style: FontStyle,
    pub installed_family: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontKind {
    TrueType,
    OpenType,
}

impl FontKind {
    fn extension(self) -> &'static str {
        match self {
            Self::TrueType => "ttf",
            Self::OpenType => "otf",
        }
    }

    fn registry_label(self) -> &'static str {
        match self {
            Self::TrueType => "TrueType",
            Self::OpenType => "OpenType",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontMetadata {
    pub family: String,
    pub subfamily: String,
    pub weight: u16,
    pub italic: bool,
    pub kind: FontKind,
}

impl FontMetadata {
    pub fn style(&self) -> FontStyle {
        FontStyle {
            weight: self.weight,
            italic: self.italic,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct InstalledFonts {
    by_family: HashMap<String, BTreeSet<FontStyle>>,
}

impl InstalledFonts {
    pub fn contains(&self, family: &str, style: &FontStyle) -> bool {
        self.by_family
            .get(&normalize_family_name(family))
            .is_some_and(|styles| styles.contains(style))
    }

    pub fn has_family(&self, family: &str) -> bool {
        self.by_family.contains_key(&normalize_family_name(family))
    }

    fn insert(&mut self, metadata: &FontMetadata) {
        self.by_family
            .entry(normalize_family_name(&metadata.family))
            .or_default()
            .insert(metadata.style());
    }
}

#[derive(Serialize, Deserialize)]
struct CatalogCache {
    version: u32,
    families: Vec<CatalogFamily>,
}

#[derive(Deserialize)]
struct MetadataFile {
    #[serde(rename = "familyMetadataList", default)]
    families: Vec<MetadataFamily>,
}

#[derive(Deserialize)]
struct MetadataFamily {
    family: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    fonts: BTreeMap<String, serde_json::Value>,
}

fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"))
}

pub fn user_fonts_dir() -> PathBuf {
    local_app_data()
        .join("Microsoft")
        .join("Windows")
        .join("Fonts")
}

pub fn cache_dir() -> PathBuf {
    local_app_data()
        .join("Windows Font Changer")
        .join("google-fonts")
}

pub fn cache_file() -> PathBuf {
    cache_dir().join("catalog.json")
}

pub fn load_cached_catalog() -> Option<Vec<CatalogFamily>> {
    let bytes = fs::read(cache_file()).ok()?;
    let cache: CatalogCache = serde_json::from_slice(&bytes).ok()?;
    if cache.version != CACHE_VERSION || cache.families.is_empty() {
        return None;
    }
    Some(cache.families)
}

pub fn save_cached_catalog(families: &[CatalogFamily]) -> Result<(), String> {
    let cache = CatalogCache {
        version: CACHE_VERSION,
        families: families.to_vec(),
    };
    let bytes = serde_json::to_vec(&cache)
        .map_err(|err| format!("Could not encode the Google Fonts catalog: {err}"))?;
    write_atomic(&cache_file(), &bytes)
        .map_err(|err| format!("Could not save the Google Fonts catalog: {err}"))
}

pub fn fetch_catalog() -> Result<CatalogLoad, String> {
    let bytes = http_get(CATALOG_URL, MAX_CATALOG_BYTES)?;
    let families = parse_catalog(&bytes)?;
    let warning = save_cached_catalog(&families).err();
    Ok(CatalogLoad { families, warning })
}

pub fn parse_catalog(bytes: &[u8]) -> Result<Vec<CatalogFamily>, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "The Google Fonts catalog was not valid UTF-8.".to_owned())?;
    let text = text.trim_start();
    let text = text.strip_prefix(")]}'").unwrap_or(text).trim_start();
    let file: MetadataFile = serde_json::from_str(text)
        .map_err(|err| format!("Could not read the Google Fonts catalog: {err}"))?;
    let mut families = Vec::new();
    let mut seen = BTreeSet::new();
    for meta in file.families {
        let family = meta.family.trim();
        if family.is_empty() {
            continue;
        }
        let mut styles: Vec<FontStyle> = meta
            .fonts
            .keys()
            .filter_map(|key| parse_style_key(key))
            .collect();
        styles.sort();
        styles.dedup();
        if styles.is_empty() {
            continue;
        }
        if !seen.insert(normalize_family_name(family)) {
            continue;
        }
        let category = if meta.category.trim().is_empty() {
            "Other".to_owned()
        } else {
            meta.category.trim().to_owned()
        };
        families.push(CatalogFamily {
            family: family.to_owned(),
            category,
            styles,
        });
    }
    if families.is_empty() {
        return Err("The Google Fonts catalog didn't contain any usable families.".to_owned());
    }
    families.sort_by(|a, b| {
        normalize_family_name(&a.family)
            .cmp(&normalize_family_name(&b.family))
            .then_with(|| a.family.cmp(&b.family))
    });
    Ok(families)
}

pub fn parse_style_key(key: &str) -> Option<FontStyle> {
    let (digits, italic) = match key.strip_suffix('i') {
        Some(rest) => (rest, true),
        None => (key, false),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let weight: u16 = digits.parse().ok()?;
    if !(1..=1000).contains(&weight) {
        return None;
    }
    Some(FontStyle { weight, italic })
}

pub fn font_url_for_style(family: &str, style: FontStyle) -> Result<String, String> {
    let encoded = encode_query_component(family.trim());
    let axis = format!(
        "ital,wght@{},{}",
        if style.italic { 1 } else { 0 },
        style.weight
    );
    let url = format!("{CSS_URL}?family={encoded}:{axis}");
    let bytes = http_get(&url, MAX_CSS_BYTES)
        .map_err(|err| format!("Could not get {family} from Google Fonts: {err}"))?;
    let css = std::str::from_utf8(&bytes)
        .map_err(|_| "Google Fonts returned an unreadable font stylesheet.".to_owned())?;
    let raw = parse_css_font_url(css, style.weight, style.italic)?;
    validate_font_url(&raw)
}

pub fn parse_css_font_url(css: &str, weight: u16, italic: bool) -> Result<String, String> {
    let mut fallback = None;
    let mut saw_font_face = false;
    let mut rest = css;
    while let Some(index) = rest.find("@font-face") {
        let after = &rest[index + "@font-face".len()..];
        let Some(open) = after.find('{') else {
            break;
        };
        let body_start = open + 1;
        let Some(close) = after[body_start..].find('}') else {
            break;
        };
        let block = &after[body_start..body_start + close];
        rest = &after[body_start + close + 1..];
        saw_font_face = true;

        let style_property = css_property(block, "font-style").unwrap_or_else(|| "normal".to_owned());
        let style_lower = style_property.to_ascii_lowercase();
        let block_italic = style_lower.contains("italic") || style_lower.contains("oblique");
        let block_weight = css_property(block, "font-weight")
            .and_then(|value| parse_css_weight(&value))
            .unwrap_or(weight);
        let Some(url) = extract_css_font_url(block) else {
            continue;
        };
        if block_italic == italic && block_weight == weight {
            return Ok(url);
        }
        if fallback.is_none() {
            fallback = Some(url);
        }
    }
    if !saw_font_face {
        return Err("Google Fonts returned an unexpected stylesheet (no @font-face rules).".to_owned());
    }
    if let Some(url) = fallback {
        return Ok(url);
    }
    Err(
        "Google Fonts returned a web font (WOFF/WOFF2) instead of an installable TTF or OTF file."
            .to_owned(),
    )
}

fn css_property(block: &str, name: &str) -> Option<String> {
    for declaration in block.split(';') {
        let Some((key, value)) = declaration.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case(name) {
            return Some(value.trim().to_owned());
        }
    }
    None
}

fn parse_css_weight(value: &str) -> Option<u16> {
    let lower = value.trim().to_ascii_lowercase();
    match lower.as_str() {
        "normal" => Some(400),
        "bold" => Some(700),
        _ => lower.parse::<u16>().ok().filter(|weight| *weight > 0),
    }
}

fn extract_css_font_url(block: &str) -> Option<String> {
    let src = css_property(block, "src")?;
    let lower = src.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(relative) = lower[cursor..].find("url(") {
        let start = cursor + relative + 4;
        let Some(end_relative) = src[start..].find(')') else {
            break;
        };
        let end = start + end_relative;
        let raw = src[start..end]
            .trim()
            .trim_matches(|ch| ch == '"' || ch == '\'')
            .trim();
        let path_lower = raw
            .split('?')
            .next()
            .unwrap_or(raw)
            .to_ascii_lowercase();
        let is_web_font = path_lower.ends_with(".woff") || path_lower.ends_with(".woff2");
        let looks_installable = path_lower.ends_with(".ttf")
            || path_lower.ends_with(".otf")
            || lower[end..].contains("truetype")
            || lower[end..].contains("opentype");
        if !is_web_font && looks_installable {
            return Some(raw.to_owned());
        }
        cursor = end + 1;
    }
    None
}

pub fn validate_font_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err("Google Fonts returned a font URL that isn't HTTPS.".to_owned());
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return Err("Google Fonts returned an incomplete font URL.".to_owned());
    };
    if !authority.eq_ignore_ascii_case("fonts.gstatic.com") {
        return Err(format!(
            "Google Fonts returned a font from an unexpected host ({authority})."
        ));
    }
    if path.is_empty()
        || path.contains("..")
        || path.contains('\\')
        || path.contains('?')
        || path.contains('#')
        || path
            .chars()
            .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\'' | '(' | ')'))
    {
        return Err("Google Fonts returned an invalid font URL.".to_owned());
    }
    let extension_ok = path
        .rsplit('.')
        .next()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf"));
    if !extension_ok {
        return Err("Google Fonts didn't return a TTF or OTF font file.".to_owned());
    }
    Ok(format!("https://fonts.gstatic.com/{path}"))
}

fn encode_query_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(*byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn http_get(url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(25))
        .timeout_write(Duration::from_secs(10))
        .redirects(5)
        .build();
    let response = agent
        .get(url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(http_error)?;
    if let Some(length) = response
        .header("Content-Length")
        .and_then(|value| value.trim().parse::<u64>().ok())
    {
        if length > max_bytes {
            return Err("Google Fonts returned a response that is too large.".to_owned());
        }
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Could not read the Google Fonts response: {err}"))?;
    if bytes.len() as u64 > max_bytes {
        return Err("Google Fonts returned a response that is too large.".to_owned());
    }
    Ok(bytes)
}

fn http_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, _) => match code {
            400 => "Google Fonts rejected the request (HTTP 400). That font style may no longer be available.".to_owned(),
            404 => "Google Fonts couldn't find that font (HTTP 404).".to_owned(),
            429 => "Google Fonts is rate limiting requests (HTTP 429). Try again in a few minutes.".to_owned(),
            500..=599 => format!("Google Fonts is having trouble right now (HTTP {code}). Try again later."),
            _ => format!("Google Fonts returned HTTP {code}."),
        },
        ureq::Error::Transport(transport) => {
            let text = transport.to_string();
            let lower = text.to_ascii_lowercase();
            if lower.contains("redirect") {
                "Google Fonts redirected too many times.".to_owned()
            } else if lower.contains("timed out") || lower.contains("timeout") {
                "The connection to Google Fonts timed out. Check your internet connection and try again.".to_owned()
            } else if lower.contains("dns") || lower.contains("resolve") {
                "Couldn't find Google Fonts. Check your internet connection.".to_owned()
            } else {
                format!("Couldn't reach Google Fonts: {text}")
            }
        }
    }
}

pub fn download_and_install(family: &str, style: FontStyle) -> Result<InstallOutcome, String> {
    let url = font_url_for_style(family, style)?;
    let bytes = http_get(&url, MAX_FONT_BYTES as u64)
        .map_err(|err| format!("Could not download {family}: {err}"))?;
    let metadata = inspect_font(&bytes)
        .map_err(|err| format!("Google Fonts returned an invalid font file: {err}"))?;
    install_font_bytes(&bytes, &metadata)?;
    Ok(InstallOutcome {
        family: family.to_owned(),
        style,
        installed_family: metadata.family.clone(),
    })
}

pub fn install_font_bytes(bytes: &[u8], metadata: &FontMetadata) -> Result<PathBuf, String> {
    let dir = user_fonts_dir();
    fs::create_dir_all(&dir).map_err(|err| {
        format!(
            "Could not create the user fonts folder ({}): {err}",
            dir.display()
        )
    })?;

    let mut reused_target = None;
    for attempt in 0..1000u32 {
        let path = dir.join(candidate_file_name(metadata, attempt));
        if !path.exists() {
            break;
        }
        if fs::read(&path)
            .map(|existing| existing == bytes)
            .unwrap_or(false)
        {
            reused_target = Some(path);
            break;
        }
    }
    let (target, reused) = match reused_target {
        Some(path) => (path, true),
        None => (plan_install(metadata, &dir, |path| path.exists()), false),
    };

    if !reused {
        write_atomic(&target, bytes).map_err(|err| format!("Could not save the font file: {err}"))?;
    }

    let value_name = registry_value_name(metadata);
    let data = target.display().to_string();
    let key = CURRENT_USER
        .create(FONTS_KEY)
        .map_err(|err| format!("Could not update the per-user font registry: {err}"))?;
    if let Err(err) = key.set_string(&value_name, &data) {
        if !reused {
            let _ = fs::remove_file(&target);
        }
        return Err(format!(
            "Could not register the font for your Windows account: {err}"
        ));
    }

    let wide_path: Vec<u16> = target
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let added = unsafe { AddFontResourceW(PCWSTR(wide_path.as_ptr())) };
    if added == 0 {
        let _ = key.remove_value(&value_name);
        if !reused {
            let _ = fs::remove_file(&target);
        }
        return Err("Windows could not load the downloaded font file.".to_owned());
    }
    broadcast_font_change();
    Ok(target)
}

fn broadcast_font_change() {
    unsafe {
        let mut result = 0usize;
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_FONTCHANGE,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            1000,
            Some(&mut result as *mut usize),
        );
    }
}

pub fn installed_user_fonts() -> InstalledFonts {
    let mut installed = InstalledFonts::default();
    let dir = user_fonts_dir();
    let Ok(key) = CURRENT_USER.open(FONTS_KEY) else {
        return installed;
    };
    let Ok(values) = key.values() else {
        return installed;
    };
    for (_name, value) in values {
        let Ok(data) = String::try_from(value) else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() {
            continue;
        }
        let raw_path = PathBuf::from(data);
        let path = if raw_path.is_absolute() {
            raw_path
        } else {
            dir.join(raw_path)
        };
        if !path_in_user_fonts_dir(&path, &dir) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if bytes.len() > MAX_FONT_BYTES {
            continue;
        }
        let Ok(metadata) = inspect_font(&bytes) else {
            continue;
        };
        installed.insert(&metadata);
    }
    installed
}

fn path_in_user_fonts_dir(path: &Path, dir: &Path) -> bool {
    let (Ok(path), Ok(dir)) = (fs::canonicalize(path), fs::canonicalize(dir)) else {
        return false;
    };
    let Some(parent) = path.parent() else {
        return false;
    };
    parent
        .as_os_str()
        .to_string_lossy()
        .eq_ignore_ascii_case(&dir.as_os_str().to_string_lossy())
}

pub fn inspect_font(bytes: &[u8]) -> Result<FontMetadata, String> {
    if bytes.len() < 12 {
        return Err("The file is too small to be a font.".to_owned());
    }
    if bytes.len() > MAX_FONT_BYTES {
        return Err("The font file is too large.".to_owned());
    }
    let kind = match &bytes[..4] {
        [0x00, 0x01, 0x00, 0x00] | b"true" => FontKind::TrueType,
        b"OTTO" => FontKind::OpenType,
        b"ttcf" => return Err("Font collections (.ttc) aren't supported.".to_owned()),
        b"wOFF" | b"wOF2" => return Err("Web fonts (WOFF/WOFF2) can't be installed as system fonts.".to_owned()),
        _ => return Err("The downloaded file isn't a TrueType or OpenType font.".to_owned()),
    };

    let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
    if num_tables == 0 || num_tables > 512 {
        return Err("The font file has an invalid table directory.".to_owned());
    }
    let directory_end = 12usize
        .checked_add(
            num_tables
                .checked_mul(16)
                .ok_or_else(|| "The font file has an invalid table directory.".to_owned())?,
        )
        .ok_or_else(|| "The font file has an invalid table directory.".to_owned())?;
    if directory_end > bytes.len() {
        return Err("The font file is truncated.".to_owned());
    }

    let mut tables: HashMap<[u8; 4], (usize, usize)> = HashMap::new();
    for index in 0..num_tables {
        let record = 12 + index * 16;
        let tag = [
            bytes[record],
            bytes[record + 1],
            bytes[record + 2],
            bytes[record + 3],
        ];
        let offset = u32::from_be_bytes([
            bytes[record + 8],
            bytes[record + 9],
            bytes[record + 10],
            bytes[record + 11],
        ]) as usize;
        let length = u32::from_be_bytes([
            bytes[record + 12],
            bytes[record + 13],
            bytes[record + 14],
            bytes[record + 15],
        ]) as usize;
        if length == 0 {
            continue;
        }
        let end = offset
            .checked_add(length)
            .ok_or_else(|| "The font file has an invalid table directory.".to_owned())?;
        if offset < directory_end || end > bytes.len() {
            return Err("The font file has an invalid table directory.".to_owned());
        }
        tables.insert(tag, (offset, length));
    }

    for required in [b"head", b"name", b"cmap", b"maxp"] {
        if !tables.contains_key(required) {
            return Err("The font file is missing a required table.".to_owned());
        }
    }
    if tables.contains_key(b"fvar") {
        return Err(
            "Google Fonts returned a variable font instead of a static style; a static TTF or OTF is required for a Windows system font."
                .to_owned(),
        );
    }

    let (head_offset, head_length) = tables[b"head"];
    if head_length < 54 {
        return Err("The font's head table is invalid.".to_owned());
    }
    let head = &bytes[head_offset..head_offset + head_length];
    let magic = u32::from_be_bytes([head[12], head[13], head[14], head[15]]);
    if magic != 0x5F0F_3CF5 {
        return Err("The font's head table is invalid.".to_owned());
    }
    let units_per_em = u16::from_be_bytes([head[18], head[19]]);
    if !(16..=16384).contains(&units_per_em) {
        return Err("The font's head table is invalid.".to_owned());
    }
    let mac_style = u16::from_be_bytes([head[44], head[45]]);

    let (name_offset, name_length) = tables[b"name"];
    let names = parse_name_table(&bytes[name_offset..name_offset + name_length])?;
    let family = names
        .get(&16)
        .or_else(|| names.get(&1))
        .cloned()
        .ok_or_else(|| "The font file doesn't contain a font family name.".to_owned())?;
    let subfamily = names
        .get(&17)
        .or_else(|| names.get(&2))
        .cloned()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Regular".to_owned());

    let mut weight = None;
    let mut italic = mac_style & 0x0002 != 0;
    if let Some(&(os2_offset, os2_length)) = tables.get(b"OS/2") {
        let os2 = &bytes[os2_offset..os2_offset + os2_length];
        if os2_length >= 6 {
            let class = u16::from_be_bytes([os2[4], os2[5]]);
            if (1..=1000).contains(&class) {
                weight = Some(class);
            }
        }
        if os2_length >= 64 {
            let selection = u16::from_be_bytes([os2[62], os2[63]]);
            if selection & 0x0001 != 0 || selection & 0x0200 != 0 {
                italic = true;
            }
        }
    }
    let lower_subfamily = subfamily.to_ascii_lowercase();
    if lower_subfamily.contains("italic") || lower_subfamily.contains("oblique") {
        italic = true;
    }
    let weight = weight.unwrap_or_else(|| weight_from_subfamily(&subfamily));

    Ok(FontMetadata {
        family,
        subfamily,
        weight,
        italic,
        kind,
    })
}

fn parse_name_table(table: &[u8]) -> Result<BTreeMap<u16, String>, String> {
    if table.len() < 6 {
        return Err("The font's name table is invalid.".to_owned());
    }
    let format = u16::from_be_bytes([table[0], table[1]]);
    if format > 1 {
        return Err("The font's name table is invalid.".to_owned());
    }
    let count = u16::from_be_bytes([table[2], table[3]]) as usize;
    let string_offset = u16::from_be_bytes([table[4], table[5]]) as usize;
    if count > 4096 {
        return Err("The font's name table is invalid.".to_owned());
    }
    let records_end = 6usize
        .checked_add(
            count
                .checked_mul(12)
                .ok_or_else(|| "The font's name table is invalid.".to_owned())?,
        )
        .ok_or_else(|| "The font's name table is invalid.".to_owned())?;
    if records_end > table.len() || string_offset > table.len() {
        return Err("The font's name table is invalid.".to_owned());
    }

    let mut best: BTreeMap<u16, (i32, String)> = BTreeMap::new();
    for index in 0..count {
        let record = 6 + index * 12;
        let platform = u16::from_be_bytes([table[record], table[record + 1]]);
        let _encoding = u16::from_be_bytes([table[record + 2], table[record + 3]]);
        let language = u16::from_be_bytes([table[record + 4], table[record + 5]]);
        let name_id = u16::from_be_bytes([table[record + 6], table[record + 7]]);
        if !matches!(name_id, 1 | 2 | 16 | 17) {
            continue;
        }
        let length = u16::from_be_bytes([table[record + 8], table[record + 9]]) as usize;
        let offset = u16::from_be_bytes([table[record + 10], table[record + 11]]) as usize;
        let start = string_offset
            .checked_add(offset)
            .ok_or_else(|| "The font's name table is invalid.".to_owned())?;
        let end = start
            .checked_add(length)
            .ok_or_else(|| "The font's name table is invalid.".to_owned())?;
        if end > table.len() {
            return Err("The font's name table is invalid.".to_owned());
        }
        let raw = &table[start..end];
        let decoded = match platform {
            0 | 3 => {
                if raw.len() % 2 != 0 {
                    return Err("The font's name table is invalid.".to_owned());
                }
                let units: Vec<u16> = raw
                    .chunks_exact(2)
                    .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                    .collect();
                String::from_utf16(&units)
                    .map_err(|_| "The font's name table is invalid.".to_owned())?
            }
            1 => raw.iter().map(|byte| *byte as char).collect(),
            _ => continue,
        };
        let decoded = decoded.trim_matches(|ch: char| ch == '\0' || ch.is_whitespace());
        if decoded.is_empty() {
            continue;
        }
        let rank = name_rank(platform, language);
        let replace = best
            .get(&name_id)
            .map(|(current_rank, _)| rank > *current_rank)
            .unwrap_or(true);
        if replace {
            best.insert(name_id, (rank, decoded.to_owned()));
        }
    }

    Ok(best
        .into_iter()
        .map(|(name_id, (_rank, value))| (name_id, value))
        .collect())
}

fn name_rank(platform: u16, language: u16) -> i32 {
    match (platform, language) {
        (3, 0x0409) => 100,
        (3, 0) => 90,
        (3, _) => 70,
        (0, _) => 60,
        (1, 0) => 50,
        (1, _) => 30,
        _ => 10,
    }
}

fn weight_from_subfamily(subfamily: &str) -> u16 {
    let compact: String = subfamily
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    if compact.contains("thin") {
        100
    } else if compact.contains("extralight") || compact.contains("ultralight") {
        200
    } else if compact.contains("semibold") || compact.contains("demibold") {
        600
    } else if compact.contains("extrabold") || compact.contains("ultrabold") {
        800
    } else if compact.contains("black") || compact.contains("heavy") {
        900
    } else if compact.contains("bold") {
        700
    } else if compact.contains("medium") {
        500
    } else if compact.contains("light") {
        300
    } else {
        400
    }
}

pub fn sanitize_file_stem(input: &str) -> String {
    let mut output = String::new();
    let mut last_separator = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            output.push(ch);
            last_separator = false;
        } else if ch.is_whitespace()
            || matches!(
                ch,
                '.' | '(' | ')' | ',' | '\'' | '"' | '&' | '+' | '[' | ']' | '{' | '}'
            )
        {
            if !last_separator && !output.is_empty() {
                output.push(' ');
                last_separator = true;
            }
        } else if !last_separator && !output.is_empty() {
            output.push('_');
            last_separator = false;
        }
    }
    let mut stem = output.trim().to_owned();
    if stem.len() > 80 {
        stem.truncate(80);
        stem = stem.trim().to_owned();
    }
    if stem.is_empty() {
        stem = "font".to_owned();
    }
    let upper = stem.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit());
    if reserved {
        stem = format!("font-{stem}");
    }
    stem
}

pub fn candidate_file_name(metadata: &FontMetadata, attempt: u32) -> String {
    let display = if metadata.subfamily.trim().is_empty()
        || metadata.subfamily.eq_ignore_ascii_case("Regular")
    {
        metadata.family.clone()
    } else {
        format!("{} {}", metadata.family, metadata.subfamily)
    };
    let stem = sanitize_file_stem(&display);
    let suffix = if attempt == 0 {
        String::new()
    } else {
        format!("-{}", attempt + 1)
    };
    format!("{stem}{suffix}.{}", metadata.kind.extension())
}

pub fn plan_install<F>(metadata: &FontMetadata, dir: &Path, mut occupied: F) -> PathBuf
where
    F: FnMut(&Path) -> bool,
{
    for attempt in 0..1000u32 {
        let path = dir.join(candidate_file_name(metadata, attempt));
        if !occupied(&path) {
            return path;
        }
    }
    dir.join(candidate_file_name(metadata, 999))
}

pub fn registry_value_name(metadata: &FontMetadata) -> String {
    let display = if metadata.subfamily.trim().is_empty()
        || metadata.subfamily.eq_ignore_ascii_case("Regular")
    {
        metadata.family.clone()
    } else {
        format!("{} {}", metadata.family, metadata.subfamily)
    };
    format!("{} ({})", display, metadata.kind.registry_label())
}

fn normalize_family_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "The destination folder is invalid.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|err| format!("Could not create {}: {err}", parent.display()))?;
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".wfc-temp-{}-{}-{}.tmp",
        std::process::id(),
        counter,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0)
    ));
    let result = (|| -> Result<(), String> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|err| format!("{err}"))?;
        file.write_all(bytes)
            .map_err(|err| format!("{err}"))?;
        file.sync_all().map_err(|err| format!("{err}"))?;
        drop(file);
        fs::rename(&temp, target).map_err(|err| format!("{err}"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_u16(buffer: &mut Vec<u8>, value: u16) {
        buffer.extend_from_slice(&value.to_be_bytes());
    }

    fn push_u32(buffer: &mut Vec<u8>, value: u32) {
        buffer.extend_from_slice(&value.to_be_bytes());
    }

    fn build_name_table(family: &str, subfamily: &str) -> Vec<u8> {
        let records = [
            (3u16, 1u16, 0x0409u16, 1u16, family),
            (3, 1, 0x0409, 2, subfamily),
            (3, 1, 0x0409, 16, family),
            (3, 1, 0x0409, 17, subfamily),
        ];
        let mut strings = Vec::new();
        let mut table = Vec::new();
        push_u16(&mut table, 0);
        push_u16(&mut table, records.len() as u16);
        push_u16(&mut table, (6 + records.len() * 12) as u16);
        for (platform, encoding, language, name_id, value) in records {
            let encoded: Vec<u8> = value
                .encode_utf16()
                .flat_map(|unit| unit.to_be_bytes())
                .collect();
            push_u16(&mut table, platform);
            push_u16(&mut table, encoding);
            push_u16(&mut table, language);
            push_u16(&mut table, name_id);
            push_u16(&mut table, encoded.len() as u16);
            push_u16(&mut table, strings.len() as u16);
            strings.extend_from_slice(&encoded);
        }
        table.extend_from_slice(&strings);
        table
    }

    fn build_test_font(family: &str, subfamily: &str, weight: u16, italic: bool) -> Vec<u8> {
        let name = build_name_table(family, subfamily);

        let mut head = vec![0u8; 54];
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        if italic {
            head[44..46].copy_from_slice(&0x0002u16.to_be_bytes());
        }

        let mut os2 = vec![0u8; 78];
        os2[4..6].copy_from_slice(&weight.to_be_bytes());
        let mut selection = 0u16;
        if italic {
            selection |= 0x0001;
        }
        if weight >= 700 {
            selection |= 0x0020;
        }
        os2[62..64].copy_from_slice(&selection.to_be_bytes());

        let cmap = vec![0u8; 4];
        let maxp = vec![0u8; 6];

        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
            (b"OS/2", os2),
            (b"cmap", cmap),
            (b"head", head),
            (b"maxp", maxp),
            (b"name", name),
        ];
        tables.sort_by(|a, b| a.0.cmp(b.0));

        let num_tables = tables.len() as u16;
        let mut font = Vec::new();
        push_u32(&mut font, 0x0001_0000);
        push_u16(&mut font, num_tables);
        push_u16(&mut font, 0);
        push_u16(&mut font, 0);
        push_u16(&mut font, 0);

        let directory_end = 12 + tables.len() * 16;
        let mut data = Vec::new();
        let mut records = Vec::new();
        for (tag, table) in &tables {
            while data.len() % 4 != 0 {
                data.push(0);
            }
            let offset = directory_end + data.len();
            records.push((*tag, offset as u32, table.len() as u32));
            data.extend_from_slice(table);
        }
        for (tag, offset, length) in records {
            font.extend_from_slice(tag.as_slice());
            push_u32(&mut font, 0);
            push_u32(&mut font, offset);
            push_u32(&mut font, length);
        }
        font.extend_from_slice(&data);
        font
    }

    #[test]
    fn parses_style_keys() {
        assert_eq!(parse_style_key("400"), Some(FontStyle { weight: 400, italic: false }));
        assert_eq!(parse_style_key("700i"), Some(FontStyle { weight: 700, italic: true }));
        assert_eq!(parse_style_key("0"), None);
        assert_eq!(parse_style_key("abc"), None);
        assert_eq!(parse_style_key("400ii"), None);
        assert_eq!(parse_style_key(""), None);
    }

    #[test]
    fn parses_catalog_metadata_and_strips_prefix() {
        let json = r#")]}'
        {"familyMetadataList":[
            {"family":"Zeta","category":"Serif","fonts":{"400":{},"700i":{}}},
            {"family":"Alpha","category":"Sans Serif","fonts":{"400":{},"400i":{}}},
            {"family":"Empty","fonts":{}},
            {"family":"Zeta","category":"Serif","fonts":{"400":{}}}
        ]}"#;
        let families = parse_catalog(json.as_bytes()).expect("catalog");
        assert_eq!(families.len(), 2);
        assert_eq!(families[0].family, "Alpha");
        assert_eq!(families[0].category, "Sans Serif");
        assert_eq!(
            families[0].styles,
            vec![
                FontStyle { weight: 400, italic: false },
                FontStyle { weight: 400, italic: true }
            ]
        );
        assert_eq!(families[1].family, "Zeta");
        assert_eq!(families[1].category, "Serif");
    }

    #[test]
    fn rejects_empty_or_malformed_catalog() {
        assert!(parse_catalog(b"not json").is_err());
        assert!(parse_catalog(br#"{"familyMetadataList":[]}"#).is_err());
    }

    #[test]
    fn parses_css_font_urls() {
        let css = r#"
        @font-face {
          font-family: 'Roboto';
          font-style: normal;
          font-weight: 400;
          src: url(https://fonts.gstatic.com/s/roboto/v51/regular.ttf) format('truetype');
        }
        @font-face {
          font-family: 'Roboto';
          font-style: italic;
          font-weight: 700;
          src: url("https://fonts.gstatic.com/s/roboto/v51/bold-italic.ttf") format('truetype');
        }"#;
        assert_eq!(
            parse_css_font_url(css, 400, false).unwrap(),
            "https://fonts.gstatic.com/s/roboto/v51/regular.ttf"
        );
        assert_eq!(
            parse_css_font_url(css, 700, true).unwrap(),
            "https://fonts.gstatic.com/s/roboto/v51/bold-italic.ttf"
        );
        assert!(parse_css_font_url("body {}", 400, false).is_err());
        let woff_only = "@font-face { font-style: normal; font-weight: 400; src: url(https://fonts.gstatic.com/s/a/b.woff2) format('woff2'); }";
        assert!(parse_css_font_url(woff_only, 400, false).is_err());
    }

    #[test]
    fn validates_font_url_host_and_extension() {
        assert_eq!(
            validate_font_url("https://fonts.gstatic.com/s/anton/v27/anton.ttf").unwrap(),
            "https://fonts.gstatic.com/s/anton/v27/anton.ttf"
        );
        assert!(validate_font_url("http://fonts.gstatic.com/s/a.ttf").is_err());
        assert!(validate_font_url("https://evil.example/s/a.ttf").is_err());
        assert!(validate_font_url("https://fonts.gstatic.com/s/../secret.ttf").is_err());
        assert!(validate_font_url("https://fonts.gstatic.com/s/a.woff2").is_err());
    }

    #[test]
    fn sanitizes_file_names() {
        assert_eq!(sanitize_file_stem("Roboto"), "Roboto");
        assert_eq!(sanitize_file_stem("Open Sans Semi Bold"), "Open Sans Semi Bold");
        let sanitized = sanitize_file_stem("A/B..\\C: \"Demo\" <x>");
        for forbidden in ['/', '\\', ':', '"', '<', '>', '.'] {
            assert!(!sanitized.contains(forbidden), "unexpected {forbidden:?} in {sanitized:?}");
        }
        assert!(!sanitized.contains(".."));
        assert_eq!(sanitize_file_stem("   "), "font");
        assert_eq!(sanitize_file_stem("CON"), "font-CON");
        assert_eq!(sanitize_file_stem("com1"), "font-com1");
        assert!(!sanitize_file_stem("...").contains('.'));
        assert!(sanitize_file_stem(&"a".repeat(200)).len() <= 80);
    }

    #[test]
    fn inspects_valid_font_metadata() {
        let bytes = build_test_font("Test Family", "Bold Italic", 700, true);
        let metadata = inspect_font(&bytes).expect("valid synthetic font");
        assert_eq!(metadata.family, "Test Family");
        assert_eq!(metadata.subfamily, "Bold Italic");
        assert_eq!(metadata.weight, 700);
        assert!(metadata.italic);
        assert_eq!(metadata.kind, FontKind::TrueType);
        assert_eq!(metadata.style(), FontStyle { weight: 700, italic: true });
    }

    #[test]
    fn infers_weight_and_italic_without_os2() {
        let mut bytes = build_test_font("Test Family", "SemiBold", 400, false);
        // Rename the OS/2 table tag so weight falls back to the subfamily name.
        let os2_position = bytes
            .windows(4)
            .position(|window| window == b"OS/2")
            .expect("OS/2 tag");
        bytes[os2_position..os2_position + 4].copy_from_slice(b"XXXX");
        let metadata = inspect_font(&bytes).expect("font without OS/2");
        assert_eq!(metadata.weight, 600);
        assert!(!metadata.italic);
    }

    #[test]
    fn rejects_non_fonts_and_corrupt_fonts() {
        assert!(inspect_font(b"").is_err());
        assert!(inspect_font(b"<!DOCTYPE html><html>error</html>").is_err());
        assert!(inspect_font(b"wOF2\x00\x01\x00\x00").is_err());
        assert!(inspect_font(b"ttcf\x00\x01\x00\x00").is_err());
        let mut font = build_test_font("Test Family", "Regular", 400, false);
        // Truncate the font body while keeping the directory intact.
        font.truncate(font.len() - 5);
        assert!(inspect_font(&font).is_err());

        let mut wrong_magic = build_test_font("Test Family", "Regular", 400, false);
        let head_offset = {
            let record = wrong_magic
                .windows(4)
                .position(|window| window == b"head")
                .expect("head tag");
            u32::from_be_bytes([
                wrong_magic[record + 8],
                wrong_magic[record + 9],
                wrong_magic[record + 10],
                wrong_magic[record + 11],
            ]) as usize
        };
        wrong_magic[head_offset + 12..head_offset + 16].copy_from_slice(&0u32.to_be_bytes());
        assert!(inspect_font(&wrong_magic).is_err());
    }

    #[test]
    fn plans_install_names_and_registry_values() {
        let bytes = build_test_font("Test Family", "Regular", 400, false);
        let metadata = inspect_font(&bytes).unwrap();
        assert_eq!(candidate_file_name(&metadata, 0), "Test Family.ttf");
        assert_eq!(candidate_file_name(&metadata, 1), "Test Family-2.ttf");
        assert_eq!(registry_value_name(&metadata), "Test Family (TrueType)");

        let bold = inspect_font(&build_test_font("Test Family", "Bold", 700, false)).unwrap();
        assert_eq!(candidate_file_name(&bold, 0), "Test Family Bold.ttf");
        assert_eq!(registry_value_name(&bold), "Test Family Bold (TrueType)");

        let dir = Path::new(r"C:\example\fonts");
        let planned = plan_install(&metadata, dir, |path| {
            path.file_name().and_then(|name| name.to_str()) == Some("Test Family.ttf")
        });
        assert_eq!(planned, dir.join("Test Family-2.ttf"));
    }
}
