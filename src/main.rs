//! Windows Font Changer — a typography-first UI for changing Windows fonts.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fonts;
mod google_fonts;
mod preview;
mod theme;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Instant;

use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Id, Key, Label, Layout, Margin, PointerButton, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, TextEdit, ThemePreference, Ui, UiBuilder, ViewportCommand,
    WidgetInfo, WidgetType,
};
use fonts::{
    BackupContents, BackupInfo, ElementFont, ElementUpdate, FontError, RestoreResult, SnapshotInfo,
};
use google_fonts::{CatalogFamily, FontStyle, InstalledFonts};
use theme::{
    badge, bold, bold_text, button, button_size, install_styles, list_item_simple, list_option, nav_tab,
    paint_icon, palette, panel_frame, paragraph, radio_option, select_button, BtnKind, Icon,
    Palette,
};

const SIZES: &[i32] = &[
    6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 26, 28, 32, 36, 40, 48, 56, 64, 72,
];
const CONTROL_H: f32 = 34.0;

struct ElementMeta {
    key: &'static str,
    label: &'static str,
    description: &'static str,
    icon: Icon,
}

const ELEMENTS: &[ElementMeta] = &[
    ElementMeta {
        key: "caption",
        label: "Title bars",
        description: "The text in classic window title bars.",
        icon: Icon::Window,
    },
    ElementMeta {
        key: "sm_caption",
        label: "Palette titles",
        description: "The titles of floating tool windows.",
        icon: Icon::Palette,
    },
    ElementMeta {
        key: "menu",
        label: "Menus",
        description: "Items in classic app menus and context menus.",
        icon: Icon::Menu,
    },
    ElementMeta {
        key: "message",
        label: "Message boxes",
        description: "The message text in classic Windows dialogs.",
        icon: Icon::Message,
    },
    ElementMeta {
        key: "status",
        label: "Status bars",
        description: "The text at the bottom of classic app windows.",
        icon: Icon::Status,
    },
    ElementMeta {
        key: "icon",
        label: "Desktop icons",
        description: "The labels under desktop icons.",
        icon: Icon::Folder,
    },
];

fn element_meta(key: &str) -> Option<&'static ElementMeta> {
    ELEMENTS.iter().find(|meta| meta.key == key)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Elements,
    System,
    Backup,
}

#[derive(Clone)]
struct ElementDraft {
    applied_face: String,
    applied_size: f32,
    face: String,
    size_pt: f32,
    query: String,
}

impl ElementDraft {
    fn from_element(element: &ElementFont) -> Self {
        Self {
            applied_face: element.face.clone(),
            applied_size: element.size_pt,
            face: element.face.clone(),
            size_pt: element.size_pt,
            query: String::new(),
        }
    }

    fn dirty(&self) -> bool {
        !self.face.eq_ignore_ascii_case(&self.applied_face)
            || (self.size_pt - self.applied_size).abs() > 0.2
    }

    fn revert(&mut self) {
        self.face = self.applied_face.clone();
        self.size_pt = self.applied_size;
        self.query.clear();
    }
}

#[derive(Clone)]
enum Action {
    Elevate,
    ApplyElements(Vec<&'static str>),
    ApplySystem(String),
    RestoreSavedSystem,
    SaveOriginal,
    RestoreOriginal { include_system: bool },
    RestoreSnapshot { path: PathBuf, include_system: bool },
    RestartExplorer,
    ReloadConfirmed,
    DiscardElementsConfirmed,
    CloseConfirmed,
}

#[derive(Clone)]
struct Dialog {
    title: String,
    body: String,
    primary: String,
    secondary: Option<String>,
    on_primary: Action,
    on_secondary: Option<Action>,
}

struct Notice {
    text: String,
    error: bool,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct GoogleDownloadKey {
    family: String,
    style: FontStyle,
}

#[derive(Clone)]
enum GoogleDownloadState {
    Downloading,
    Failed(String),
}

enum GoogleEvent {
    CatalogLoaded {
        result: Result<google_fonts::CatalogLoad, String>,
        from_cache: bool,
    },
    InstalledLoaded(InstalledFonts),
    DownloadFinished {
        key: GoogleDownloadKey,
        result: Result<google_fonts::InstallOutcome, String>,
        installed: Option<InstalledFonts>,
    },
}

#[derive(Default)]
struct GoogleFontsUi {
    open: bool,
    focus_pending: bool,
    catalog: Vec<CatalogFamily>,
    catalog_loading: bool,
    catalog_from_cache: bool,
    catalog_error: Option<String>,
    catalog_note: Option<String>,
    query: String,
    selected_family: Option<String>,
    selected_style: Option<FontStyle>,
    installed: InstalledFonts,
    downloads: HashMap<GoogleDownloadKey, GoogleDownloadState>,
    notice: Option<(String, bool)>,
}

#[derive(Default)]
struct GoogleDetailAction {
    style: Option<FontStyle>,
    download: Option<FontStyle>,
}

struct WindowsFontChangerApp {
    page: Page,
    selected_element: String,
    elements: HashMap<String, ElementDraft>,
    fonts: Vec<String>,
    system_active: Option<String>,
    system_face: String,
    system_query: String,
    bulk_open: bool,
    bulk_focus_pending: bool,
    bulk_face: String,
    bulk_size: f32,
    bulk_query: String,
    admin: bool,
    backup: Option<BackupInfo>,
    snapshots: Vec<SnapshotInfo>,
    snapshot_label: String,
    selected_snapshot: usize,
    restore_from_snapshot: bool,
    theme_pref: ThemePreference,
    notice: Option<Notice>,
    dialog: Option<Dialog>,
    dialog_focus_pending: bool,
    checked: Instant,
    mask_cache: preview::MaskCache,
    font_popup_focus: Option<Id>,
    google: GoogleFontsUi,
    google_tx: Sender<GoogleEvent>,
    google_rx: Receiver<GoogleEvent>,
    allow_close: bool,
    logo: Option<egui::TextureHandle>,
}

impl WindowsFontChangerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        install_styles(&cc.egui_ctx);
        let ctx = &cc.egui_ctx;
        ctx.set_theme(ThemePreference::System);
        let (google_tx, google_rx) = mpsc::channel();
        let mut app = Self {
            page: Page::Elements,
            selected_element: "caption".to_owned(),
            elements: HashMap::new(),
            fonts: Vec::new(),
            system_active: None,
            system_face: "Segoe UI".to_owned(),
            system_query: String::new(),
            bulk_open: false,
            bulk_focus_pending: false,
            bulk_face: "Segoe UI".to_owned(),
            bulk_size: 9.0,
            bulk_query: String::new(),
            admin: fonts::is_admin(),
            backup: None,
            snapshots: Vec::new(),
            snapshot_label: String::new(),
            selected_snapshot: 0,
            restore_from_snapshot: false,
            theme_pref: ThemePreference::System,
            notice: None,
            dialog: None,
            dialog_focus_pending: false,
            checked: Instant::now(),
            mask_cache: HashMap::new(),
            font_popup_focus: None,
            google: GoogleFontsUi::default(),
            google_tx,
            google_rx,
            allow_close: false,
            logo: load_logo_texture(ctx),
        };
        app.refresh_from_windows(false);
        let _ = fonts::ensure_original_backup();
        app.refresh_backup();
        app
    }

    fn refresh_from_windows(&mut self, keep_drafts: bool) {
        self.admin = fonts::is_admin();
        self.fonts = fonts::list_installed_fonts().unwrap_or_default();
        match fonts::get_element_fonts() {
            Ok(elements) => {
                for element in elements {
                    match self.elements.get_mut(&element.key) {
                        Some(draft) => {
                            let same = draft.face.eq_ignore_ascii_case(&element.face)
                                && (draft.size_pt - element.size_pt).abs() <= 0.2;
                            draft.applied_face = element.face.clone();
                            draft.applied_size = element.size_pt;
                            if !keep_drafts || same {
                                draft.face = element.face;
                                draft.size_pt = element.size_pt;
                                draft.query.clear();
                            }
                        }
                        None => {
                            self.elements
                                .insert(element.key.clone(), ElementDraft::from_element(&element));
                        }
                    }
                }
            }
            Err(err) => self.fail(err),
        }
        self.system_active = fonts::get_system_ui_substitute();
        let applied = self
            .system_active
            .clone()
            .unwrap_or_else(|| "Segoe UI".to_owned());
        if !keep_drafts || self.system_face.trim().eq_ignore_ascii_case(&applied) {
            self.system_face = applied;
            self.system_query.clear();
        }
        self.checked = Instant::now();
    }

    fn refresh_backup(&mut self) {
        self.backup = fonts::get_original_backup_info();
        self.snapshots = fonts::list_snapshots();
        if self.selected_snapshot >= self.snapshots.len() {
            self.selected_snapshot = 0;
        }
        if self.snapshots.is_empty() {
            self.restore_from_snapshot = false;
        }
    }

    fn fail(&mut self, err: FontError) {
        self.notice = Some(Notice {
            text: err.to_string(),
            error: true,
        });
    }

    fn ok(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice {
            text: text.into(),
            error: false,
        });
    }

    fn pending_keys(&self) -> Vec<&'static str> {
        ELEMENTS
            .iter()
            .filter(|meta| self.elements.get(meta.key).is_some_and(ElementDraft::dirty))
            .map(|meta| meta.key)
            .collect()
    }

    fn system_dirty(&self) -> bool {
        let applied = self
            .system_active
            .as_deref()
            .unwrap_or("Segoe UI");
        !self.system_face.trim().eq_ignore_ascii_case(applied)
    }

    fn has_pending(&self) -> bool {
        !self.pending_keys().is_empty() || self.system_dirty()
    }

    fn reload_now(&mut self) {
        self.refresh_from_windows(false);
        self.refresh_backup();
        self.ok("Reloaded the current Windows font settings.");
    }

    fn apply_elements(&mut self, keys: &[&'static str]) {
        let updates: Vec<ElementUpdate> = keys
            .iter()
            .filter_map(|key| {
                let draft = self.elements.get(*key)?;
                if !draft.dirty() {
                    return None;
                }
                Some(ElementUpdate {
                    key: (*key).to_owned(),
                    face: draft.face.trim().to_owned(),
                    size_pt: draft.size_pt,
                    weight: Some(400),
                })
            })
            .collect();
        if updates.is_empty() {
            self.ok("Those element fonts are already applied.");
            return;
        }
        match fonts::apply_element_fonts(&updates, true) {
            Ok(()) => {
                for update in &updates {
                    if let Some(draft) = self.elements.get_mut(&update.key) {
                        draft.applied_face = update.face.clone();
                        draft.applied_size = update.size_pt;
                        draft.face = update.face.clone();
                        draft.size_pt = update.size_pt;
                        draft.query.clear();
                    }
                }
                self.refresh_backup();
                let names: Vec<&str> = updates
                    .iter()
                    .filter_map(|update| element_meta(&update.key).map(|meta| meta.label))
                    .collect();
                self.ok(format!("Applied: {}.", names.join(", ")));
            }
            Err(err) => self.fail(err),
        }
    }

    fn stage_bulk(&mut self, face: &str, size: f32) {
        let face = face.trim().to_owned();
        for meta in ELEMENTS {
            if let Some(draft) = self.elements.get_mut(meta.key) {
                draft.face = face.clone();
                draft.size_pt = size;
                draft.query.clear();
            }
        }
    }

    fn discard_all_elements(&mut self) {
        for draft in self.elements.values_mut() {
            draft.revert();
        }
    }

    fn finish_restore(&mut self, result: &RestoreResult) {
        self.refresh_from_windows(true);
        self.refresh_backup();
        self.ok(result_text(result));
    }

    fn run_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Elevate => match fonts::relaunch_as_admin() {
                Ok(()) => std::process::exit(0),
                Err(err) => self.fail(err),
            },
            Action::ApplyElements(keys) => self.apply_elements(&keys),
            Action::ApplySystem(face) => match fonts::apply_system_ui_font(&face) {
                Ok(()) => {
                    self.system_active = Some(face.clone());
                    self.system_face = face.clone();
                    self.system_query.clear();
                    self.refresh_backup();
                    self.ok(format!(
                        "System UI font mapping updated to {face}. Sign out or restart Windows for it to take full effect."
                    ));
                }
                Err(err) => self.fail(err),
            },
            Action::RestoreSavedSystem => {
                let had_backup = self.backup.is_some();
                match fonts::restore_system_ui_font() {
                    Ok(()) => {
                        self.system_active = fonts::get_system_ui_substitute();
                        self.system_face = self
                            .system_active
                            .clone()
                            .unwrap_or_else(|| "Segoe UI".to_owned());
                        self.system_query.clear();
                        self.refresh_backup();
                        self.ok(if had_backup {
                            "Original backup’s System UI mapping restored. Sign out or restart Windows for the full effect."
                        } else {
                            "Default Segoe UI System UI mapping restored. Sign out or restart Windows for the full effect."
                        });
                    }
                    Err(err) => self.fail(err),
                }
            }
            Action::SaveOriginal => match fonts::save_original_backup(true) {
                Ok(path) => {
                    self.refresh_backup();
                    self.ok(format!("Original backup saved to {}.", path.display()));
                }
                Err(err) => self.fail(err),
            },
            Action::RestoreOriginal { include_system } => {
                match fonts::restore_original_fonts(include_system) {
                    Ok(result) => self.finish_restore(&result),
                    Err(err) => self.fail(err),
                }
            }
            Action::RestoreSnapshot {
                path,
                include_system,
            } => match fonts::restore_from_backup(&path, include_system) {
                Ok(result) => self.finish_restore(&result),
                Err(err) => self.fail(err),
            },
            Action::RestartExplorer => match fonts::restart_explorer() {
                Ok(()) => self.ok(
                    "Explorer is restarting. This only partially refreshes the shell; sign out or restart Windows for the full effect of a System UI change.",
                ),
                Err(err) => self.fail(err),
            },
            Action::ReloadConfirmed => self.reload_now(),
            Action::DiscardElementsConfirmed => {
                self.discard_all_elements();
                self.ok("All element drafts discarded. System UI was not changed.");
            }
            Action::CloseConfirmed => {
                self.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn ask_apply_pending(&mut self) {
        let keys = self.pending_keys();
        if keys.is_empty() {
            return;
        }
        let mut body = if keys.len() == 1 {
            "Only this element will change:".to_owned()
        } else {
            "Only these elements will change:".to_owned()
        };
        for key in &keys {
            let Some(draft) = self.elements.get(*key) else {
                continue;
            };
            let Some(meta) = element_meta(key) else {
                continue;
            };
            body.push_str(&format!(
                "\n\n• {}: {} · {:.0} pt → {} · {:.0} pt",
                meta.label,
                draft.applied_face,
                draft.applied_size,
                draft.face,
                draft.size_pt
            ));
        }
        let word = if keys.len() == 1 { "change" } else { "changes" };
        self.dialog = Some(Dialog {
            title: format!("Apply {} {word}?", keys.len()),
            body,
            primary: format!("Apply {} {word}", keys.len()),
            secondary: None,
            on_primary: Action::ApplyElements(keys),
            on_secondary: None,
        });
        self.dialog_focus_pending = true;
    }

    fn ask_reload(&mut self) {
        if !self.has_pending() {
            self.reload_now();
            return;
        }
        self.dialog = Some(Dialog {
            title: "Reload and discard drafts?".to_owned(),
            body: "Reloading discards every pending element edit and any System UI draft. The applied settings stay as they are.".to_owned(),
            primary: "Discard and reload".to_owned(),
            secondary: None,
            on_primary: Action::ReloadConfirmed,
            on_secondary: None,
        });
        self.dialog_focus_pending = true;
    }

    fn ask_discard_elements(&mut self) {
        self.dialog = Some(Dialog {
            title: "Discard all element drafts?".to_owned(),
            body: "Every pending element edit returns to the applied Windows setting. System UI and the backups stay as they are.".to_owned(),
            primary: "Discard element drafts".to_owned(),
            secondary: None,
            on_primary: Action::DiscardElementsConfirmed,
            on_secondary: None,
        });
        self.dialog_focus_pending = true;
    }

    fn ask_save_original(&mut self) {
        if self.backup.is_some() {
            self.dialog = Some(Dialog {
                title: "Overwrite original backup?".to_owned(),
                body: "An original backup already exists. Overwrite it with the fonts currently in use?\n\nThe previous original backup will be replaced and cannot be recovered from Windows Font Changer.".to_owned(),
                primary: "Overwrite original".to_owned(),
                secondary: None,
                on_primary: Action::SaveOriginal,
                on_secondary: None,
            });
            self.dialog_focus_pending = true;
            return;
        }
        match fonts::save_original_backup(true) {
            Ok(path) => {
                self.refresh_backup();
                self.ok(format!("Original backup saved to {}.", path.display()));
            }
            Err(err) => self.fail(err),
        }
    }

    fn save_snapshot(&mut self) {
        let label = {
            let trimmed = self.snapshot_label.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        };
        match fonts::save_named_snapshot(label.as_deref()) {
            Ok(path) => {
                self.snapshot_label.clear();
                self.refresh_backup();
                self.selected_snapshot = 0;
                self.restore_from_snapshot = !self.snapshots.is_empty();
                self.ok(format!("Snapshot saved to {}.", path.display()));
            }
            Err(err) => self.fail(err),
        }
    }

    fn open_backup_folder(&mut self) {
        if let Err(err) = fonts::open_backup_folder() {
            self.fail(err);
        }
    }

    fn pump_google_events(&mut self, ctx: &egui::Context) {
        loop {
            match self.google_rx.try_recv() {
                Ok(GoogleEvent::CatalogLoaded { result, from_cache }) => {
                    self.google.catalog_loading = false;
                    match result {
                        Ok(load) => {
                            self.google.catalog = load.families;
                            self.google.catalog_from_cache = from_cache;
                            self.google.catalog_error = None;
                            self.google.catalog_note = load.warning;
                            self.ensure_google_selection();
                        }
                        Err(err) => {
                            if self.google.catalog.is_empty() {
                                self.google.catalog_error = Some(format!(
                                    "Couldn't load the Google Fonts catalog. {err}"
                                ));
                            } else {
                                self.google.catalog_error = Some(format!(
                                    "Couldn't refresh the catalog. {err} Showing the previously loaded list."
                                ));
                            }
                        }
                    }
                }
                Ok(GoogleEvent::InstalledLoaded(installed)) => {
                    self.google.installed = installed;
                }
                Ok(GoogleEvent::DownloadFinished {
                    key,
                    result,
                    installed,
                }) => match result {
                    Ok(outcome) => {
                        self.google.downloads.remove(&key);
                        if let Some(installed) = installed {
                            self.google.installed = installed;
                        }
                        self.refresh_from_windows(true);
                        self.mask_cache.clear();
                        let style_label = outcome.style.label();
                        let message = if outcome
                            .installed_family
                            .eq_ignore_ascii_case(&outcome.family)
                        {
                            format!(
                                "Installed {} ({style_label}) for your Windows account. Choose it from the font picker.",
                                outcome.family
                            )
                        } else {
                            format!(
                                "Installed {} ({style_label}) as {} for your Windows account. Choose it from the font picker.",
                                outcome.family, outcome.installed_family
                            )
                        };
                        self.google.notice = Some((message, false));
                    }
                    Err(err) => {
                        self.google
                            .downloads
                            .insert(key, GoogleDownloadState::Failed(err.clone()));
                        self.google.notice = Some((err, true));
                    }
                },
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        // Keep the modal alive if the background worker could not repaint it.
        if self.google.catalog_loading {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn spawn_catalog_fetch(&mut self, ctx: &egui::Context, use_cache: bool) {
        if self.google.catalog_loading {
            return;
        }
        self.google.catalog_loading = true;
        self.google.catalog_error = None;
        self.google.catalog_note = None;
        let tx = self.google_tx.clone();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let event = if use_cache {
                match google_fonts::load_cached_catalog() {
                    Some(families) => GoogleEvent::CatalogLoaded {
                        result: Ok(google_fonts::CatalogLoad {
                            families,
                            warning: None,
                        }),
                        from_cache: true,
                    },
                    None => GoogleEvent::CatalogLoaded {
                        result: google_fonts::fetch_catalog(),
                        from_cache: false,
                    },
                }
            } else {
                GoogleEvent::CatalogLoaded {
                    result: google_fonts::fetch_catalog(),
                    from_cache: false,
                }
            };
            let _ = tx.send(event);
            repaint.request_repaint();
        });
    }

    fn spawn_installed_scan(&mut self, ctx: &egui::Context) {
        let tx = self.google_tx.clone();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let installed = google_fonts::installed_user_fonts();
            let _ = tx.send(GoogleEvent::InstalledLoaded(installed));
            repaint.request_repaint();
        });
    }

    fn spawn_font_download(&mut self, ctx: &egui::Context, family: String, style: FontStyle) {
        let key = GoogleDownloadKey {
            family: family.clone(),
            style: style.clone(),
        };
        if matches!(
            self.google.downloads.get(&key),
            Some(GoogleDownloadState::Downloading)
        ) || self.google.installed.contains(&family, &style)
        {
            return;
        }
        self.google
            .downloads
            .insert(key.clone(), GoogleDownloadState::Downloading);
        self.google.notice = None;
        let tx = self.google_tx.clone();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let result = google_fonts::download_and_install(&family, style);
            let installed = if result.is_ok() {
                Some(google_fonts::installed_user_fonts())
            } else {
                None
            };
            let _ = tx.send(GoogleEvent::DownloadFinished {
                key,
                result,
                installed,
            });
            repaint.request_repaint();
        });
    }

    fn ensure_google_selection(&mut self) {
        let selected_family = self.google.selected_family.clone();
        let family_index = selected_family.as_deref().and_then(|name| {
            self.google
                .catalog
                .iter()
                .position(|family| family.family.eq_ignore_ascii_case(name))
        });
        match family_index {
            Some(index) => {
                let valid = self
                    .google
                    .selected_style
                    .as_ref()
                    .is_some_and(|style| self.google.catalog[index].styles.contains(style));
                if !valid {
                    self.google.selected_style = self.google.catalog[index].default_style();
                }
            }
            None => {
                self.google.selected_family =
                    self.google.catalog.first().map(|family| family.family.clone());
                self.google.selected_style = self
                    .google
                    .catalog
                    .first()
                    .and_then(CatalogFamily::default_style);
            }
        }
    }

    fn open_google_fonts(&mut self, ctx: &egui::Context) {
        self.google.open = true;
        self.google.focus_pending = true;
        self.google.query.clear();
        self.spawn_installed_scan(ctx);
        if self.google.catalog.is_empty() && !self.google.catalog_loading {
            self.spawn_catalog_fetch(ctx, true);
        }
    }

    fn google_fonts_modal(&mut self, ui: &mut Ui, p: Palette) {
        let ctx = ui.ctx().clone();
        self.ensure_google_selection();
        let just_opened = self.google.focus_pending;
        let mut close = false;
        let mut refresh = false;
        let mut dismiss_notice = false;
        let mut select_family: Option<String> = None;
        let mut select_style: Option<FontStyle> = None;
        let mut start_download: Option<(String, FontStyle)> = None;

        egui::Modal::new(Id::new("google_fonts_modal"))
            .backdrop_color(Color32::from_black_alpha(120))
            .frame(
                Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.line))
                    .corner_radius(10)
                    .inner_margin(Margin::same(18)),
            )
            .show(&ctx, |ui| {
                let w = (ctx.content_rect().width() - 48.0).clamp(320.0, 680.0);
                ui.set_width(w);
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

                ui.horizontal(|ui| {
                    ui.label(bold_text("Get Google Fonts", 19.0, p.ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Close", BtnKind::Ghost, true).clicked() {
                            close = true;
                        }
                    });
                });
                paragraph(
                    ui,
                    "Search Google Fonts and install a family for your Windows account. No administrator access is needed, and the font appears in the picker when it’s ready.",
                    12.0,
                    p.muted,
                );

                if let Some((text, error)) = self.google.notice.clone() {
                    let (fill, ink) = if error {
                        (p.danger_bg, p.danger_ink)
                    } else {
                        (p.success_bg, p.success_ink)
                    };
                    Frame::new()
                        .fill(fill)
                        .corner_radius(8)
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let dismiss_w =
                                    button_size(ui, "Dismiss", BtnKind::Ghost).x + 8.0;
                                let label_w = (ui.available_width() - dismiss_w).max(80.0);
                                ui.allocate_ui_with_layout(
                                    vec2(label_w, 0.0),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.set_width(label_w);
                                        ui.add(
                                            Label::new(
                                                RichText::new(&text).size(12.5).color(ink),
                                            )
                                            .wrap(),
                                        );
                                    },
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if button(ui, "Dismiss", BtnKind::Ghost, true).clicked() {
                                        dismiss_notice = true;
                                    }
                                });
                            });
                        });
                }

                let refresh_label = if self.google.catalog_loading {
                    "Refreshing…"
                } else {
                    "Refresh"
                };
                ui.horizontal(|ui| {
                    let refresh_w = button_size(ui, refresh_label, BtnKind::Secondary).x + 8.0;
                    let search_w = (ui.available_width() - refresh_w).max(120.0);
                    let search = ui.add(
                        TextEdit::singleline(&mut self.google.query)
                            .hint_text("Search Google Fonts…")
                            .desired_width(search_w)
                            .min_size(vec2(search_w, 32.0))
                            .vertical_align(Align::Center)
                            .margin(Margin::symmetric(8, 0)),
                    );
                    if just_opened {
                        search.request_focus();
                    }
                    if button(
                        ui,
                        refresh_label,
                        BtnKind::Secondary,
                        !self.google.catalog_loading,
                    )
                    .clicked()
                    {
                        refresh = true;
                    }
                });

                if self.google.catalog_loading {
                    paragraph(ui, "Loading the Google Fonts catalog…", 12.0, p.muted);
                }
                if let Some(error) = self.google.catalog_error.clone() {
                    Frame::new()
                        .fill(p.danger_bg)
                        .corner_radius(7)
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                Label::new(RichText::new(error).size(12.5).color(p.danger_ink))
                                    .wrap(),
                            );
                        });
                } else if let Some(warning) = self.google.catalog_note.clone() {
                    paragraph(ui, warning, 12.0, p.warn_ink);
                } else if self.google.catalog_from_cache && !self.google.catalog.is_empty() {
                    paragraph(
                        ui,
                        "Showing the saved catalog. Choose Refresh to check for updates.",
                        12.0,
                        p.muted,
                    );
                }

                if self.google.catalog.is_empty() {
                    if !self.google.catalog_loading && self.google.catalog_error.is_none() {
                        paragraph(
                            ui,
                            "No catalog loaded yet. Choose Refresh to try again.",
                            12.0,
                            p.muted,
                        );
                    }
                    return;
                }

                let needle = self.google.query.trim().to_lowercase();
                let matching: Vec<&CatalogFamily> = self
                    .google
                    .catalog
                    .iter()
                    .filter(|family| {
                        needle.is_empty() || family.family.to_lowercase().contains(&needle)
                    })
                    .collect();
                let count_text = if needle.is_empty() {
                    format!("{} families", self.google.catalog.len())
                } else {
                    format!(
                        "{} matching {}",
                        matching.len(),
                        if matching.len() == 1 {
                            "family"
                        } else {
                            "families"
                        }
                    )
                };
                paragraph(
                    ui,
                    format!("{count_text} · Pick a family, then a style."),
                    11.5,
                    p.muted,
                );

                let effective_selected = self
                    .google
                    .selected_family
                    .clone()
                    .filter(|name| {
                        matching
                            .iter()
                            .any(|family| family.family.eq_ignore_ascii_case(name))
                    })
                    .or_else(|| matching.first().map(|family| family.family.clone()));
                if let Some(name) = &effective_selected {
                    let current = self.google.selected_family.as_deref();
                    if !current.is_some_and(|current| current.eq_ignore_ascii_case(name)) {
                        select_family = Some(name.clone());
                    }
                }
                let selected_style = self.google.selected_style.clone();
                let detail = effective_selected.as_deref().and_then(|name| {
                    self.google
                        .catalog
                        .iter()
                        .find(|family| family.family.eq_ignore_ascii_case(name))
                });
                let body_w = ui.available_width();
                if body_w >= 520.0 {
                    let list_w = ((body_w - 12.0) * 0.54).clamp(220.0, 360.0);
                    let detail_w = (body_w - list_w - 12.0).max(200.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.allocate_ui_with_layout(
                            vec2(list_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(list_w);
                                if let Some(clicked) = google_family_list_ui(
                                    ui,
                                    &matching,
                                    effective_selected.as_deref(),
                                    &self.google.installed,
                                    p,
                                ) {
                                    select_family = Some(clicked);
                                }
                            },
                        );
                        ui.allocate_ui_with_layout(
                            vec2(detail_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(detail_w);
                                if let Some(family) = detail {
                                    let action = google_family_detail_ui(
                                        ui,
                                        family,
                                        selected_style.as_ref(),
                                        &self.google.installed,
                                        &self.google.downloads,
                                        p,
                                    );
                                    if action.style.is_some() {
                                        select_style = action.style;
                                    }
                                    if let Some(style) = action.download {
                                        start_download = Some((family.family.clone(), style));
                                    }
                                } else if !matching.is_empty() {
                                    paragraph(
                                        ui,
                                        "Select a font family from the list.",
                                        12.0,
                                        p.muted,
                                    );
                                }
                            },
                        );
                    });
                } else {
                    if let Some(clicked) = google_family_list_ui(
                        ui,
                        &matching,
                        effective_selected.as_deref(),
                        &self.google.installed,
                        p,
                    ) {
                        select_family = Some(clicked);
                    }
                    ui.add_space(2.0);
                    if let Some(family) = detail {
                        let action = google_family_detail_ui(
                            ui,
                            family,
                            selected_style.as_ref(),
                            &self.google.installed,
                            &self.google.downloads,
                            p,
                        );
                        if action.style.is_some() {
                            select_style = action.style;
                        }
                        if let Some(style) = action.download {
                            start_download = Some((family.family.clone(), style));
                        }
                    }
                }
            });

        self.google.focus_pending = false;
        if dismiss_notice {
            self.google.notice = None;
        }
        if let Some(family) = select_family {
            self.google.selected_style = self
                .google
                .catalog
                .iter()
                .find(|entry| entry.family.eq_ignore_ascii_case(&family))
                .and_then(CatalogFamily::default_style);
            self.google.selected_family = Some(family);
            self.google.notice = None;
        }
        if let Some(style) = select_style {
            self.google.selected_style = Some(style);
            self.google.notice = None;
        }
        if refresh {
            self.spawn_catalog_fetch(&ctx, false);
        }
        if let Some((family, style)) = start_download {
            self.spawn_font_download(&ctx, family, style);
        }
        if close || (!egui::Popup::is_any_open(&ctx) && ctx.input(|i| i.key_pressed(Key::Escape))) {
            self.google.open = false;
            self.google.notice = None;
        }
    }

    fn ask_apply_system(&mut self) {
        let face = self.system_face.trim().to_owned();
        if face.is_empty() {
            self.fail(FontError::Message("Choose a font family first.".into()));
            return;
        }
        let current = self
            .system_active
            .clone()
            .unwrap_or_else(|| "Segoe UI (default)".to_owned());
        let mut body = format!(
            "System UI mapping: {current} → {face}\n\nThis changes the whole machine. Some modern Windows apps ignore this setting. Sign out or restart Windows for the full effect.\n\nThe original backup is kept."
        );
        if self.admin {
            self.dialog = Some(Dialog {
                title: "Review System UI change".to_owned(),
                body,
                primary: "Apply System UI change".to_owned(),
                secondary: None,
                on_primary: Action::ApplySystem(face),
                on_secondary: None,
            });
        } else {
            body.push_str(
                "\n\nAdministrator access is required. Windows Font Changer will reopen with administrator rights; in the new window, choose and review this font again.",
            );
            self.dialog = Some(Dialog {
                title: "Review System UI change".to_owned(),
                body,
                primary: "Run as admin".to_owned(),
                secondary: None,
                on_primary: Action::Elevate,
                on_secondary: None,
            });
        }
        self.dialog_focus_pending = true;
    }

    fn ask_restore_saved_system(&mut self) {
        let saved = self
            .backup
            .as_ref()
            .and_then(|info| info.substitute.clone());
        let mut body = match (&self.backup, saved) {
            (Some(_), Some(name)) => format!(
                "Restore the System UI mapping saved in the original backup?\n\nThe backup maps Segoe UI to “{name}”. This puts that saved mapping back; it does not necessarily restore the Windows factory font.\n\nSign out or restart Windows for the full effect."
            ),
            (Some(_), None) => "Restore the default Segoe UI mapping from the original backup?\n\nThe original backup has no substitute configured.\n\nSign out or restart Windows for the full effect.".to_owned(),
            (None, _) => "No original backup exists. Restore the default Segoe UI mapping?\n\nSign out or restart Windows for the full effect.".to_owned(),
        };
        if self.admin {
            self.dialog = Some(Dialog {
                title: "Restore saved System UI mapping".to_owned(),
                body,
                primary: "Restore saved mapping".to_owned(),
                secondary: None,
                on_primary: Action::RestoreSavedSystem,
                on_secondary: None,
            });
        } else {
            body.push_str(
                "\n\nAdministrator access is required. Windows Font Changer will reopen with administrator rights.",
            );
            self.dialog = Some(Dialog {
                title: "Restore saved System UI mapping".to_owned(),
                body,
                primary: "Run as admin".to_owned(),
                secondary: None,
                on_primary: Action::Elevate,
                on_secondary: None,
            });
        }
        self.dialog_focus_pending = true;
    }

    fn ask_restart_explorer(&mut self) {
        self.dialog = Some(Dialog {
            title: "Restart Explorer?".to_owned(),
            body: "Explorer will close and reopen. Unsaved Explorer windows may be lost.\n\nThis only partially refreshes the shell. You still need to sign out or restart Windows for the full effect of a System UI change.".to_owned(),
            primary: "Restart Explorer".to_owned(),
            secondary: None,
            on_primary: Action::RestartExplorer,
            on_secondary: None,
        });
        self.dialog_focus_pending = true;
    }

    fn ask_restore(&mut self, include_system: bool) {
        enum Target {
            Snapshot { path: PathBuf, name: String },
            Original { path: PathBuf },
            OriginalMissing,
        }
        let target = if self.restore_from_snapshot {
            let Some(snap) = self.snapshots.get(self.selected_snapshot).cloned() else {
                self.fail(FontError::Message("Select a saved snapshot first.".into()));
                return;
            };
            Target::Snapshot {
                path: snap.path,
                name: snap.label,
            }
        } else if let Some(info) = self.backup.clone() {
            Target::Original { path: info.path }
        } else {
            Target::OriginalMissing
        };

        let fallback = BackupContents {
            elements: ELEMENTS
                .iter()
                .map(|meta| ElementFont {
                    key: meta.key.to_owned(),
                    face: "Segoe UI".to_owned(),
                    size_pt: 9.0,
                    weight: 400,
                })
                .collect(),
            substitute: None,
            has_system_ui: true,
        };
        let (contents, source_name, missing, snapshot_path) = match target {
            Target::Snapshot { path, name } => match fonts::read_backup_contents(&path) {
                Ok(contents) => (contents, name, false, Some(path)),
                Err(err) => {
                    self.fail(err);
                    return;
                }
            },
            Target::Original { path } => match fonts::read_backup_contents(&path) {
                Ok(contents) => (contents, "Original backup".to_owned(), false, None),
                Err(err) => {
                    self.fail(err);
                    return;
                }
            },
            Target::OriginalMissing => (
                fallback,
                "Original backup (not saved)".to_owned(),
                true,
                None,
            ),
        };

        let mut element_changes: Vec<String> = Vec::new();
        for meta in ELEMENTS {
            let Some(target_element) = contents.elements.iter().find(|e| e.key == meta.key) else {
                continue;
            };
            let Some(current) = self.elements.get(meta.key) else {
                continue;
            };
            if !current
                .applied_face
                .eq_ignore_ascii_case(&target_element.face)
                || (current.applied_size - target_element.size_pt).abs() > 0.2
            {
                element_changes.push(format!(
                    "• {}: {} · {:.0} pt → {} · {:.0} pt",
                    meta.label,
                    current.applied_face,
                    current.applied_size,
                    target_element.face,
                    target_element.size_pt
                ));
            }
        }

        let mut body = String::new();
        if missing {
            body.push_str(
                "No original backup is saved. Restoring uses the default fonts: Segoe UI, 9 pt for all six elements.\n\n",
            );
        }
        if element_changes.is_empty() {
            body.push_str("Element fonts already match this backup.");
        } else {
            body.push_str("Element fonts that will change:\n");
            body.push_str(&element_changes.join("\n"));
        }

        let need_admin = include_system && contents.has_system_ui;
        let effective_include_system = need_admin;
        if include_system {
            if contents.has_system_ui {
                let current_map = self
                    .system_active
                    .clone()
                    .unwrap_or_else(|| "Segoe UI (default)".to_owned());
                let target_map = contents
                    .substitute
                    .clone()
                    .unwrap_or_else(|| "Segoe UI (default)".to_owned());
                body.push_str(&format!(
                    "\n\nSystem UI mapping: {current_map} → {target_map}\n{}",
                    match &contents.substitute {
                        Some(name) => format!(
                            "The saved System UI mapping is “{name}”, not necessarily the Windows factory font."
                        ),
                        None => "The saved System UI mapping is the default Segoe UI.".to_owned(),
                    }
                ));
                body.push_str(
                    "\n\nRestoring System UI is a machine-wide change. Sign out or restart Windows for the full effect.",
                );
            } else {
                body.push_str(
                    "\n\nThis backup has no System UI settings, so only element fonts will be restored.",
                );
            }
        } else {
            body.push_str("\n\nSystem UI is not included. Administrator access is not needed.");
        }

        if self.has_pending() {
            if need_admin && !self.admin {
                body.push_str(
                    "\n\nRunning as admin will reopen Windows Font Changer; pending drafts are not carried over to the new window.",
                );
            } else {
                body.push_str(
                    "\n\nPending drafts that still differ from the restored fonts will be kept.",
                );
            }
        }

        let make_action = |include: bool| match &snapshot_path {
            Some(path) => Action::RestoreSnapshot {
                path: path.clone(),
                include_system: include,
            },
            None => Action::RestoreOriginal {
                include_system: include,
            },
        };

        if !effective_include_system {
            self.dialog = Some(Dialog {
                title: format!("Restore elements from {source_name}?"),
                body,
                primary: "Restore elements only".to_owned(),
                secondary: None,
                on_primary: make_action(false),
                on_secondary: None,
            });
        } else if self.admin {
            self.dialog = Some(Dialog {
                title: format!("Review restore from {source_name}"),
                body,
                primary: "Restore elements and System UI".to_owned(),
                secondary: None,
                on_primary: make_action(true),
                on_secondary: None,
            });
        } else {
            body.push_str(
                "\n\nAdministrator access is required to restore System UI.",
            );
            self.dialog = Some(Dialog {
                title: format!("Review restore from {source_name}"),
                body,
                primary: "Run as admin".to_owned(),
                secondary: Some("Restore elements only".to_owned()),
                on_primary: Action::Elevate,
                on_secondary: Some(make_action(false)),
            });
        }
        self.dialog_focus_pending = true;
    }

    fn close_confirm_dialog(&self) -> Dialog {
        let elements = self.pending_keys().len();
        let mut parts = Vec::new();
        if elements > 0 {
            parts.push(format!(
                "{elements} pending element {}",
                if elements == 1 { "edit" } else { "edits" }
            ));
        }
        if self.system_dirty() {
            parts.push("a System UI draft".to_owned());
        }
        Dialog {
            title: "Close Windows Font Changer?".to_owned(),
            body: format!(
                "You have {} that {} not been applied to Windows.\n\nClosing now will discard {}.",
                parts.join(" and "),
                if elements + usize::from(self.system_dirty()) == 1 { "has" } else { "have" },
                if elements + usize::from(self.system_dirty()) == 1 { "it" } else { "them" }
            ),
            primary: "Discard and close".to_owned(),
            secondary: None,
            on_primary: Action::CloseConfirmed,
            on_secondary: None,
        }
    }
}

fn result_text(result: &RestoreResult) -> String {
    let mut lines = Vec::new();
    if result.elements_restored {
        lines.push("Element fonts restored.");
    }
    if result.system_ui_restored {
        lines.push("System UI mapping restored.");
    }
    if result.sign_out_needed {
        lines.push("Sign out or restart Windows for the System UI change to take full effect.");
    }
    if lines.is_empty() {
        "Nothing to restore.".to_owned()
    } else {
        lines.join(" ")
    }
}

fn theme_label(pref: ThemePreference) -> &'static str {
    match pref {
        ThemePreference::System => "System",
        ThemePreference::Light => "Light",
        ThemePreference::Dark => "Dark",
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Ok(regular) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "Segoe UI".to_owned(),
            std::sync::Arc::new(FontData::from_owned(regular)),
        );
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "Segoe UI".to_owned());
        }
    }
    let mut bold_loaded = false;
    if let Ok(bold_data) = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts.font_data.insert(
            "Segoe UI Bold".to_owned(),
            std::sync::Arc::new(FontData::from_owned(bold_data)),
        );
        fonts.families.insert(
            FontFamily::Name("bold".into()),
            vec!["Segoe UI Bold".to_owned()],
        );
        bold_loaded = true;
    }
    if !bold_loaded {
        if let Some(fallback) = fonts.families.get(&FontFamily::Proportional).cloned() {
            fonts
                .families
                .insert(FontFamily::Name("bold".into()), fallback);
        }
    }
    ctx.set_fonts(fonts);
}

fn font_picker_popup(
    ui: &mut Ui,
    fonts: &[String],
    selected: &str,
    query: &mut String,
    width: f32,
    cache: &mut preview::MaskCache,
    popup_focus: &mut Option<Id>,
    open_google_fonts: &mut bool,
    p: Palette,
) -> Option<String> {
    let response = select_button(ui, selected, width, true, p);
    let popup_id = response.id;
    let popup_w = width.clamp(292.0, 400.0);
    let mut chosen = None;
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(popup_w)
        .show(|ui| {
            ui.set_min_width((popup_w - 16.0).max(200.0));
            let search_w = ui.available_width();
            let search = ui.add(
                TextEdit::singleline(query)
                    .hint_text("Search font families…")
                    .desired_width(search_w)
                    .min_size(vec2(search_w, 32.0))
                    .vertical_align(Align::Center)
                    .margin(Margin::symmetric(8, 0)),
            );
            if *popup_focus != Some(popup_id) {
                search.request_focus();
                *popup_focus = Some(popup_id);
            }
            ui.add_space(4.0);
            if list_item_simple(
                ui,
                ui.available_width(),
                "Get Google Fonts…",
                None,
                false,
                p,
            )
            .clicked()
            {
                *open_google_fonts = true;
                ui.close();
                return;
            }
            ui.separator();
            ui.add_space(2.0);
            let needle = query.trim().to_lowercase();
            let matching: Vec<&String> = fonts
                .iter()
                .filter(|font| needle.is_empty() || font.to_lowercase().contains(&needle))
                .collect();
            if matching.is_empty() {
                paragraph(ui, "No matching fonts. Try a different name.", 12.0, p.muted);
                return;
            }
            let search_focused = search.has_focus() || search.lost_focus();
            let (down, up, enter) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowDown),
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::Enter),
                )
            });
            let state_id = popup_id.with("font_search");
            let stored: (String, usize) = ui
                .data(|d| d.get_temp(state_id))
                .unwrap_or_else(|| (query.clone(), 0));
            let mut active = if stored.0 == *query { stored.1 } else { 0 };
            active = active.min(matching.len() - 1);
            if search_focused {
                if down {
                    active = (active + 1).min(matching.len() - 1);
                }
                if up {
                    active = active.saturating_sub(1);
                }
            }
            ui.data_mut(|d| d.insert_temp(state_id, (query.clone(), active)));
            if search_focused && enter {
                chosen = Some(matching[active].clone());
                ui.close();
            }
            let scroll_to = if search_focused && (down || up) {
                Some(active)
            } else {
                None
            };
            let row_h = 42.0;
            ScrollArea::vertical()
                .max_height(236.0)
                .auto_shrink([false, false])
                .show_rows(ui, row_h, matching.len(), |ui, range| {
                    for index in range {
                        let font = matching[index];
                        let row_w = ui.available_width();
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(row_w, row_h - 2.0), Sense::click());
                        if scroll_to == Some(index) {
                            resp.scroll_to_me(Some(Align::Center));
                        }
                        let is_selected = font.eq_ignore_ascii_case(selected);
                        let is_active = index == active;
                        let hovered = resp.hovered();
                        let focused = resp.has_focus();
                        let painter = ui.painter();
                        let fill = if is_selected {
                            p.tint
                        } else if hovered || (search_focused && is_active) {
                            p.wash
                        } else {
                            Color32::TRANSPARENT
                        };
                        if fill != Color32::TRANSPARENT {
                            painter.rect_filled(rect, 6.0, fill);
                        }
                        if search_focused && is_active && !is_selected {
                            painter.rect_stroke(
                                rect.shrink(2.0),
                                6.0,
                                Stroke::new(1.5, p.accent),
                                StrokeKind::Inside,
                            );
                        }
                        if focused {
                            painter.rect_stroke(
                                rect,
                                6.0,
                                Stroke::new(2.0, p.focus),
                                StrokeKind::Inside,
                            );
                        }
                        let sample_w = (row_w * 0.34).clamp(54.0, 84.0);
                        let name_right = (rect.right() - sample_w - 14.0).max(rect.left() + 30.0);
                        let name_rect = Rect::from_min_max(
                            pos2(rect.left() + 8.0, rect.top()),
                            pos2(name_right, rect.bottom()),
                        );
                        let name_color = if is_selected { p.accent } else { p.ink };
                        let clipped = painter.with_clip_rect(name_rect);
                        let galley = clipped.layout_no_wrap(
                            font.clone(),
                            FontId::proportional(13.0),
                            name_color,
                        );
                        clipped.galley(
                            pos2(
                                name_rect.left(),
                                rect.center().y - galley.size().y * 0.5,
                            ),
                            galley,
                            name_color,
                        );
                        if let Some(tex) = preview::mask_texture(
                            ui.ctx(),
                            cache,
                            font,
                            "Aa 012",
                            17.0,
                            sample_w,
                            26.0,
                        ) {
                            let origin = pos2(
                                rect.right() - 8.0 - tex.size.x,
                                rect.center().y - tex.size.y * 0.5,
                            );
                            painter.image(
                                tex.texture.id(),
                                Rect::from_min_size(origin, tex.size),
                                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                if is_selected { p.accent } else { p.muted },
                            );
                        }
                        if hovered {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            chosen = Some(font.clone());
                            ui.close();
                        }
                        resp.widget_info(|| {
                            WidgetInfo::selected(
                                WidgetType::Button,
                                true,
                                is_selected,
                                font,
                            )
                        });
                    }
                });
        });
    chosen
}

fn google_family_list_ui(
    ui: &mut Ui,
    families: &[&CatalogFamily],
    selected: Option<&str>,
    installed: &InstalledFonts,
    p: Palette,
) -> Option<String> {
    if families.is_empty() {
        paragraph(ui, "No Google Fonts match your search.", 12.0, p.muted);
        return None;
    }
    let mut chosen = None;
    ScrollArea::vertical()
        .id_salt("google_fonts_family_list")
        .max_height(300.0)
        .auto_shrink([false, false])
        .show_rows(ui, 32.0, families.len(), |ui, range| {
            for index in range {
                let family = families[index];
                let is_selected =
                    selected.is_some_and(|name| name.eq_ignore_ascii_case(&family.family));
                let label = if installed.has_family(&family.family) {
                    format!("{}  ·  Installed", family.family)
                } else {
                    family.family.clone()
                };
                if list_option(ui, &label, is_selected, p).clicked() {
                    chosen = Some(family.family.clone());
                }
            }
        });
    chosen
}

fn google_family_detail_ui(
    ui: &mut Ui,
    family: &CatalogFamily,
    selected_style: Option<&FontStyle>,
    installed: &InstalledFonts,
    downloads: &HashMap<GoogleDownloadKey, GoogleDownloadState>,
    p: Palette,
) -> GoogleDetailAction {
    let mut action = GoogleDetailAction::default();
    let active_style = selected_style
        .filter(|style| family.styles.contains(style))
        .cloned()
        .or_else(|| family.default_style());
    Frame::new()
        .fill(p.wash)
        .corner_radius(8)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 5.0);
            ui.label(bold_text(&family.family, 16.0, p.ink));
            ui.label(RichText::new(&family.category).size(12.0).color(p.muted));
            ui.add_space(2.0);
            ui.label(bold_text("Style", 11.0, p.muted));
            ScrollArea::vertical()
                .id_salt(("google_fonts_styles", family.family.as_str()))
                .max_height(168.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for style in &family.styles {
                        let key = GoogleDownloadKey {
                            family: family.family.clone(),
                            style: style.clone(),
                        };
                        let state = downloads.get(&key);
                        let is_installed = installed.contains(&family.family, style);
                        let mut label = style.label();
                        match state {
                            Some(GoogleDownloadState::Downloading) => {
                                label.push_str("  ·  Downloading…");
                            }
                            Some(GoogleDownloadState::Failed(_)) => {
                                label.push_str("  ·  Download failed");
                            }
                            None if is_installed => label.push_str("  ·  Installed"),
                            _ => {}
                        }
                        let is_selected = active_style.as_ref() == Some(style);
                        if list_option(ui, &label, is_selected, p).clicked() {
                            action.style = Some(style.clone());
                        }
                    }
                });

            if let Some(style) = active_style {
                let key = GoogleDownloadKey {
                    family: family.family.clone(),
                    style: style.clone(),
                };
                let state = downloads.get(&key);
                let is_installed = installed.contains(&family.family, &style);
                match state {
                    Some(GoogleDownloadState::Downloading) => {
                        paragraph(ui, "Downloading and installing…", 12.0, p.muted);
                    }
                    Some(GoogleDownloadState::Failed(err)) => {
                        Frame::new()
                            .fill(p.danger_bg)
                            .corner_radius(6)
                            .inner_margin(Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(
                                    Label::new(
                                        RichText::new(err.clone()).size(12.0).color(p.danger_ink),
                                    )
                                    .wrap(),
                                );
                            });
                    }
                    _ => {}
                }
                let label = if is_installed {
                    "Installed"
                } else {
                    match state {
                        Some(GoogleDownloadState::Downloading) => "Downloading…",
                        Some(GoogleDownloadState::Failed(_)) => "Retry download",
                        _ => "Download & install",
                    }
                };
                let enabled = !is_installed
                    && !matches!(state, Some(GoogleDownloadState::Downloading));
                if button(ui, label, BtnKind::Primary, enabled).clicked() {
                    action.download = Some(style.clone());
                }
                paragraph(
                    ui,
                    "Installs for your Windows account only. No administrator access is needed.",
                    11.5,
                    p.muted,
                );
            }
        });
    action
}

fn size_picker(ui: &mut Ui, current: f32, width: f32, p: Palette) -> Option<f32> {
    let label = format!("{:.0} pt", current.round());
    let response = select_button(ui, &label, width, true, p);
    let mut chosen = None;
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .width(width.max(108.0))
        .show(|ui| {
            ui.set_min_width((width.max(108.0) - 16.0).max(88.0));
            for size in SIZES {
                if list_option(
                    ui,
                    &format!("{size} pt"),
                    current.round() as i32 == *size,
                    p,
                )
                .clicked()
                {
                    chosen = Some(*size as f32);
                    ui.close();
                }
            }
        });
    chosen
}

impl eframe::App for WindowsFontChangerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pump_google_events(&ctx);
        let theme = ctx.theme();
        if !egui::Popup::is_any_open(&ctx) {
            self.font_popup_focus = None;
        }
        if ui.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.has_pending()
        {
            ui.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.dialog.is_none() {
                self.dialog = Some(self.close_confirm_dialog());
                self.dialog_focus_pending = true;
            }
        }

        let p = palette(theme);
        let app_rect = ui.max_rect();
        ui.painter().rect_filled(app_rect, 0.0, p.bg);
        let title_h = 46.0;
        let nav_h = 44.0;
        let footer_h = 28.0;
        let title_rect = Rect::from_min_size(app_rect.min, vec2(app_rect.width(), title_h));
        let nav_rect = Rect::from_min_size(
            pos2(app_rect.min.x, title_rect.max.y),
            vec2(app_rect.width(), nav_h),
        );
        let footer_rect = Rect::from_min_max(
            pos2(app_rect.min.x, app_rect.max.y - footer_h),
            app_rect.max,
        );
        let body_rect = Rect::from_min_max(
            pos2(app_rect.min.x, nav_rect.max.y),
            pos2(app_rect.max.x, footer_rect.min.y),
        );

        self.title_bar(ui, title_rect, p);
        self.nav_bar(ui, nav_rect, p);
        self.footer_bar(ui, footer_rect, p);
        let mut body_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(body_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        self.body(&mut body_ui, p);
        self.window_controls(ui, title_rect, p);
        if self.bulk_open {
            self.bulk_modal(ui, p);
        }
        if self.google.open {
            self.google_fonts_modal(ui, p);
        }
        if self.dialog.is_some() {
            self.dialog_ui(ui, p);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }
}

#[derive(Clone, Copy)]
enum ChromeKind {
    Min,
    Max,
    Restore,
    Close,
}

impl WindowsFontChangerApp {
    fn title_bar(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let controls_w = 46.0 * 3.0;
        let content = Rect::from_min_max(rect.min, pos2(rect.right() - controls_w, rect.bottom()));
        let drag = ui.interact(content, Id::new("title_bar_drag"), Sense::CLICK | Sense::DRAG);
        if drag.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        if drag.drag_started_by(PointerButton::Primary) {
            ui.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let mut bar = ui.new_child(
            UiBuilder::new()
                .max_rect(content)
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 8.0;
        bar.add_space(12.0);
        let (mark_rect, _) = bar.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
        if let Some(logo) = &self.logo {
            bar.painter().image(
                logo.id(),
                mark_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            bar.painter().rect_filled(mark_rect, 7.0, p.accent);
            let mark_galley = bar
                .painter()
                .layout_no_wrap("Aa".to_owned(), bold(16.0), p.on_accent);
            bar.painter().galley(
                mark_rect.center() - mark_galley.size() * 0.5,
                mark_galley,
                p.on_accent,
            );
        }
        bar.label(bold_text("Windows Font Changer", 15.0, p.ink));

        bar.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(12.0);
            let current = self.theme_pref;
            let response = select_button(ui, theme_label(current), 96.0, true, p);
            let mut chosen = current;
            egui::Popup::menu(&response)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                .width(116.0)
                .show(|ui| {
                    ui.set_min_width(100.0);
                    for pref in [
                        ThemePreference::System,
                        ThemePreference::Light,
                        ThemePreference::Dark,
                    ] {
                        if list_option(ui, theme_label(pref), current == pref, p).clicked() {
                            chosen = pref;
                            ui.close();
                        }
                    }
                });
            if chosen != self.theme_pref {
                self.theme_pref = chosen;
                ui.ctx().set_theme(chosen);
                ui.ctx().request_repaint();
            }
            ui.label(RichText::new("Appearance").size(12.0).color(p.muted));
        });
    }

    fn nav_bar(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, p.bg);
        painter.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(1.0, p.line),
        );
        let inner = rect.shrink2(vec2(14.0, 4.0));
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 6.0;
        for (page, label, icon) in [
            (Page::Elements, "Elements", Icon::Window),
            (Page::System, "System UI", Icon::Shield),
            (Page::Backup, "Backup & Restore", Icon::Backup),
        ] {
            if nav_tab(&mut row, icon, label, self.page == page).clicked() {
                self.page = page;
            }
        }
    }

    fn footer_bar(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, p.bg);
        painter.line_segment(
            [rect.left_top(), rect.right_top()],
            Stroke::new(1.0, p.line),
        );
        let ago = self.checked.elapsed().as_secs();
        let checked = if ago < 5 {
            "just now".to_owned()
        } else if ago < 90 {
            format!("{ago}s ago")
        } else {
            format!("{} min ago", ago / 60)
        };
        let account = if self.admin {
            "Administrator"
        } else {
            "Standard user"
        };
        painter.text(
            rect.left_center() + vec2(16.0, 0.0),
            Align2::LEFT_CENTER,
            format!("Windows settings checked {checked} · {account}"),
            FontId::proportional(11.5),
            p.muted,
        );
        painter.text(
            rect.right_center() + vec2(-16.0, 0.0),
            Align2::RIGHT_CENTER,
            "Previews are approximate",
            FontId::proportional(11.5),
            p.muted,
        );
    }

    fn window_controls(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        ui.set_clip_rect(ui.max_rect());
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let kinds = [
            ChromeKind::Min,
            if maximized {
                ChromeKind::Restore
            } else {
                ChromeKind::Max
            },
            ChromeKind::Close,
        ];
        let width = rect.height();
        for (index, kind) in kinds.into_iter().enumerate() {
            let x = rect.right() - width * (kinds.len() - index) as f32;
            let button_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
            let response = ui.interact(button_rect, Id::new(("window_chrome", index)), Sense::click());
            let hovered = response.hovered();
            if hovered {
                let fill = match kind {
                    ChromeKind::Close => Color32::from_rgb(196, 43, 28),
                    _ => p.wash,
                };
                ui.painter().rect_filled(button_rect, 0.0, fill);
            }
            if response.has_focus() {
                ui.painter().rect_stroke(
                    button_rect.shrink(2.0),
                    2.0,
                    Stroke::new(2.0, p.focus),
                    StrokeKind::Inside,
                );
            }
            let color = if hovered && matches!(kind, ChromeKind::Close) {
                Color32::WHITE
            } else {
                p.ink
            };
            let stroke = Stroke::new(1.4, color);
            let center = button_rect.center();
            let painter = ui.painter();
            match kind {
                ChromeKind::Min => {
                    painter.line_segment(
                        [center - vec2(5.0, 0.0), center + vec2(5.0, 0.0)],
                        stroke,
                    );
                }
                ChromeKind::Max => {
                    painter.rect_stroke(
                        Rect::from_center_size(center, vec2(10.0, 10.0)),
                        0.0,
                        stroke,
                        StrokeKind::Inside,
                    );
                }
                ChromeKind::Restore => {
                    let back = Rect::from_min_size(center - vec2(2.0, 6.0), vec2(8.0, 8.0));
                    let front = Rect::from_min_size(center - vec2(6.0, 2.0), vec2(8.0, 8.0));
                    painter.rect_stroke(back, 0.0, stroke, StrokeKind::Inside);
                    painter.rect_filled(front, 0.0, p.bg);
                    painter.rect_stroke(front, 0.0, stroke, StrokeKind::Inside);
                }
                ChromeKind::Close => {
                    painter.line_segment(
                        [center - vec2(4.5, 4.5), center + vec2(4.5, 4.5)],
                        stroke,
                    );
                    painter.line_segment(
                        [center - vec2(4.5, -4.5), center + vec2(4.5, -4.5)],
                        stroke,
                    );
                }
            }
            if response.clicked() {
                match kind {
                    ChromeKind::Min => ui.send_viewport_cmd(ViewportCommand::Minimized(true)),
                    ChromeKind::Max | ChromeKind::Restore => {
                        ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized))
                    }
                    ChromeKind::Close => {
                        if self.has_pending() {
                            self.dialog = Some(self.close_confirm_dialog());
                            self.dialog_focus_pending = true;
                        } else {
                            self.allow_close = true;
                            ui.send_viewport_cmd(ViewportCommand::Close);
                        }
                    }
                }
            }
        }
    }

    fn body(&mut self, ui: &mut Ui, p: Palette) {
        if let Some((text, error)) = self.notice.as_ref().map(|n| (n.text.clone(), n.error)) {
            let (fill, ink) = if error {
                (p.danger_bg, p.danger_ink)
            } else {
                (p.success_bg, p.success_ink)
            };
            Frame::new()
                .fill(fill)
                .corner_radius(8)
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    ui.horizontal(|ui| {
                        let dismiss_w = button_size(ui, "Dismiss", BtnKind::Ghost).x + 8.0;
                        let label_w = (ui.available_width() - dismiss_w).max(120.0);
                        ui.allocate_ui_with_layout(
                            vec2(label_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(label_w);
                                ui.add(
                                    Label::new(RichText::new(&text).size(13.0).color(ink)).wrap(),
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Dismiss", BtnKind::Ghost, true).clicked() {
                                self.notice = None;
                            }
                        });
                    });
                });
            ui.add_space(4.0);
        }

        let page_rect = ui.available_rect_before_wrap();
        if page_rect.width() <= 0.0 || page_rect.height() <= 0.0 {
            return;
        }
        let side = if page_rect.width() >= 620.0 { 16.0 } else { 10.0 };
        if self.page == Page::Elements {
            let bar_h = if page_rect.width() - side * 2.0 >= 540.0 {
                62.0
            } else {
                100.0
            };
            let bar_rect = Rect::from_min_max(
                pos2(page_rect.left() + side, page_rect.bottom() - 8.0 - bar_h),
                pos2(page_rect.right() - side, page_rect.bottom() - 8.0),
            );
            let scroll_rect =
                Rect::from_min_max(page_rect.min, pos2(page_rect.right(), bar_rect.top() - 4.0));
            self.page_scroll(ui, scroll_rect, p);
            let mut bar_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(bar_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.elements_action_bar(&mut bar_ui, p);
        } else {
            self.page_scroll(ui, page_rect, p);
        }
    }

    fn page_scroll(&mut self, ui: &mut Ui, rect: Rect, p: Palette) {
        let mut scroll_ui = ui.new_child(UiBuilder::new().max_rect(rect));
        ScrollArea::vertical()
            .id_salt(("page_scroll", self.page as u8))
            .auto_shrink([false, false])
            .show(&mut scroll_ui, |ui| {
                ui.set_width(rect.width());
                let side: i8 = if rect.width() >= 620.0 { 16 } else { 10 };
                Frame::new()
                    .inner_margin(Margin {
                        left: side,
                        right: side,
                        top: 12,
                        bottom: 16,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                        match self.page {
                            Page::Elements => self.elements_page(ui, p),
                            Page::System => self.system_page(ui, p),
                            Page::Backup => self.backup_page(ui, p),
                        }
                    });
            });
    }

    fn elements_page(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(bold_text("Elements", 24.0, p.ink));
        paragraph(
            ui,
            "Choose fonts for six individual parts of classic Windows. Edits stay here until you apply them.",
            13.0,
            p.muted,
        );
        ui.add_space(4.0);
        let width = ui.available_width();
        if width >= 640.0 {
            let rail_w = (width * 0.25).clamp(176.0, 232.0);
            let editor_w = (width - rail_w - 12.0).max(200.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.allocate_ui_with_layout(
                    vec2(rail_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(rail_w);
                        self.elements_rail(ui, p, false);
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(editor_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(editor_w);
                        self.element_editor(ui, p);
                    },
                );
            });
        } else {
            self.elements_rail(ui, p, true);
            ui.add_space(6.0);
            self.element_editor(ui, p);
        }
    }

    fn elements_rail(&mut self, ui: &mut Ui, p: Palette, stacked: bool) {
        panel_frame(p).show(ui, |ui| {
            ui.set_width((ui.available_width()).max(100.0));
            ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
            ui.horizontal(|ui| {
                ui.label(bold_text("WINDOWS ELEMENTS", 10.0, p.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(bold_text("06", 10.0, p.muted));
                });
            });
            ui.add_space(2.0);
            if stacked {
                let metas: Vec<&'static ElementMeta> = ELEMENTS.iter().collect();
                ui.columns(2, |cols| {
                    for (index, meta) in metas.iter().enumerate() {
                        let col = &mut cols[index % 2];
                        col.spacing_mut().item_spacing.y = 2.0;
                        let w = col.available_width();
                        self.rail_item(col, meta, w, p);
                    }
                });
            } else {
                for meta in ELEMENTS {
                    let w = ui.available_width();
                    self.rail_item(ui, meta, w, p);
                }
            }
            ui.add_space(2.0);
            ui.separator();
            let w = ui.available_width();
            if list_item_simple(ui, w, "Set all six elements", None, false, p).clicked() {
                self.open_bulk_modal();
            }
        });
    }

    fn rail_item(
        &mut self,
        ui: &mut Ui,
        meta: &'static ElementMeta,
        width: f32,
        p: Palette,
    ) {
        let selected = self.selected_element == meta.key;
        let dirty = self
            .elements
            .get(meta.key)
            .is_some_and(ElementDraft::dirty);
        let (rect, response) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
        let hovered = response.hovered();
        let focused = response.has_focus();
        let fill = if selected {
            p.tint
        } else if hovered {
            p.wash
        } else {
            Color32::TRANSPARENT
        };
        let color = if selected { p.accent } else { p.ink };
        let painter = ui.painter();
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, 7.0, fill);
        }
        if focused {
            painter.rect_stroke(rect, 7.0, Stroke::new(2.0, p.focus), StrokeKind::Inside);
        }
        paint_icon(
            painter,
            pos2(rect.left() + 18.0, rect.center().y),
            15.0,
            meta.icon,
            color,
        );
        let draft_w = if dirty { 38.0 } else { 0.0 };
        let text_rect = Rect::from_min_max(
            pos2(rect.left() + 34.0, rect.top()),
            pos2((rect.right() - draft_w - 6.0).max(rect.left() + 50.0), rect.bottom()),
        );
        let clipped = painter.with_clip_rect(text_rect);
        let galley = clipped.layout_no_wrap(meta.label.to_owned(), bold(13.0), color);
        clipped.galley(
            pos2(
                text_rect.left(),
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            color,
        );
        if dirty {
            let draft_galley =
                painter.layout_no_wrap("Draft".to_owned(), bold(10.5), p.accent);
            painter.galley(
                pos2(
                    rect.right() - 9.0 - draft_galley.size().x,
                    rect.center().y - draft_galley.size().y * 0.5,
                ),
                draft_galley,
                p.accent,
            );
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.clicked() {
            self.selected_element = meta.key.to_owned();
        }
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::Button, true, selected, meta.label)
        });
    }

    fn open_bulk_modal(&mut self) {
        let (face, size) = self
            .elements
            .get(&self.selected_element)
            .map(|draft| (draft.face.clone(), draft.size_pt))
            .unwrap_or_else(|| ("Segoe UI".to_owned(), 9.0));
        self.bulk_face = face;
        self.bulk_size = size;
        self.bulk_query.clear();
        self.bulk_open = true;
        self.bulk_focus_pending = true;
    }

    fn font_field(&mut self, ui: &mut Ui, key: &str, width: f32, p: Palette) {
        ui.label(bold_text("Font family", 11.0, p.ink));
        let selected = self
            .elements
            .get(key)
            .map(|draft| draft.face.clone())
            .unwrap_or_else(|| "Segoe UI".to_owned());
        let mut query = self
            .elements
            .get(key)
            .map(|draft| draft.query.clone())
            .unwrap_or_default();
        let ctx = ui.ctx().clone();
        let mut open_google_fonts = false;
        let chosen = font_picker_popup(
            ui,
            &self.fonts,
            &selected,
            &mut query,
            width,
            &mut self.mask_cache,
            &mut self.font_popup_focus,
            &mut open_google_fonts,
            p,
        );
        if let Some(draft) = self.elements.get_mut(key) {
            draft.query = query;
            if let Some(face) = chosen {
                draft.face = face;
                draft.query.clear();
            }
        }
        if open_google_fonts {
            self.open_google_fonts(&ctx);
        }
    }

    fn element_editor(&mut self, ui: &mut Ui, p: Palette) {
        let key = self.selected_element.clone();
        let Some(meta) = element_meta(&key) else {
            return;
        };
        let meta_key = meta.key;
        let label = meta.label;
        let description = meta.description;
        let Some((applied_face, applied_size, draft_face, draft_size, dirty)) =
            self.elements.get(&key).map(|draft| {
                (
                    draft.applied_face.clone(),
                    draft.applied_size,
                    draft.face.clone(),
                    draft.size_pt,
                    draft.dirty(),
                )
            })
        else {
            return;
        };
        panel_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            ui.horizontal(|ui| {
                ui.label(bold_text(label, 19.0, p.ink));
                if dirty {
                    badge(ui, "Pending edit", p.accent, p.tint);
                }
            });
            paragraph(ui, description, 12.0, p.muted);
            ui.add_space(2.0);

            let available = ui.available_width();
            let size_w = 92.0;
            if available < 330.0 {
                self.font_field(ui, &key, available, p);
                ui.add_space(2.0);
                let current = self.elements.get(&key).map(|d| d.size_pt).unwrap_or(9.0);
                ui.label(bold_text("Point size", 11.0, p.ink));
                if let Some(size) = size_picker(ui, current, available, p) {
                    if let Some(draft) = self.elements.get_mut(&key) {
                        draft.size_pt = size;
                    }
                }
            } else {
                let font_w = (available - size_w - 8.0).max(140.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.allocate_ui_with_layout(
                        vec2(font_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(font_w);
                            self.font_field(ui, &key, font_w, p);
                        },
                    );
                    ui.allocate_ui_with_layout(
                        vec2(size_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(size_w);
                            let current =
                                self.elements.get(&key).map(|d| d.size_pt).unwrap_or(9.0);
                            ui.label(bold_text("Point size", 11.0, p.ink));
                            if let Some(size) = size_picker(ui, current, size_w, p) {
                                if let Some(draft) = self.elements.get_mut(&key) {
                                    draft.size_pt = size;
                                }
                            }
                        },
                    );
                });
            }
            ui.add_space(4.0);

            let current_setting = format!("{applied_face} · {applied_size:.0} pt");
            let preview_setting = format!("{draft_face} · {draft_size:.0} pt");
            let current_view = preview::CardView {
                kicker: "Current",
                setting: &current_setting,
                face: &applied_face,
                size_pt: applied_size,
                highlight: dirty,
            };
            let preview_view = preview::CardView {
                kicker: "Preview",
                setting: &preview_setting,
                face: &draft_face,
                size_pt: draft_size,
                highlight: dirty,
            };
            preview::comparison_cards(
                ui,
                meta_key,
                current_view,
                preview_view,
                p,
                &mut self.mask_cache,
            );
            ui.add_space(4.0);
            paragraph(
                ui,
                "Approximate Windows preview; individual apps may render it differently.",
                12.0,
                p.muted,
            );
            ui.horizontal_wrapped(|ui| {
                if button(ui, "Apply this element", BtnKind::Secondary, dirty).clicked() {
                    self.apply_elements(&[meta_key]);
                }
                if button(ui, "Revert draft", BtnKind::Ghost, dirty).clicked() {
                    if let Some(draft) = self.elements.get_mut(&key) {
                        draft.revert();
                    }
                }
            });
        });
    }

    fn elements_action_bar(&mut self, ui: &mut Ui, p: Palette) {
        let keys = self.pending_keys();
        let count = keys.len();
        let title = if count == 0 {
            "No pending element changes".to_owned()
        } else {
            format!(
                "{count} pending {}",
                if count == 1 { "change" } else { "changes" }
            )
        };
        let summary = if count == 0 {
            "Choose a font or size to start a draft.".to_owned()
        } else {
            keys.iter()
                .filter_map(|key| element_meta(key).map(|meta| meta.label))
                .collect::<Vec<_>>()
                .join(" · ")
        };
        Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                let apply_label = if count == 0 {
                    "Apply changes".to_owned()
                } else {
                    format!(
                        "Apply {count} {}",
                        if count == 1 { "change" } else { "changes" }
                    )
                };
                let wide = ui.available_width() >= 540.0;
                if wide {
                    ui.horizontal(|ui| {
                        let mut buttons_w = button_size(ui, "Reload", BtnKind::Ghost).x
                            + button_size(ui, &apply_label, BtnKind::Primary).x
                            + 16.0;
                        if count > 0 {
                            buttons_w += button_size(ui, "Discard all", BtnKind::Ghost).x;
                        }
                        let info_w = (ui.available_width() - buttons_w - 12.0).max(150.0);
                        ui.allocate_ui_with_layout(
                            vec2(info_w, 40.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(info_w);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(bold_text(&title, 14.0, p.ink));
                                ui.add(
                                    Label::new(RichText::new(&summary).size(12.0).color(p.muted))
                                        .truncate(),
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, &apply_label, BtnKind::Primary, count > 0).clicked() {
                                self.ask_apply_pending();
                            }
                            if count > 0
                                && button(ui, "Discard all", BtnKind::Ghost, true).clicked()
                            {
                                self.ask_discard_elements();
                            }
                            if button(ui, "Reload", BtnKind::Ghost, true).clicked() {
                                self.ask_reload();
                            }
                        });
                    });
                } else {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(bold_text(&title, 14.0, p.ink));
                        ui.add(
                            Label::new(RichText::new(&summary).size(12.0).color(p.muted))
                                .truncate(),
                        );
                        ui.add_space(1.0);
                        ui.horizontal_wrapped(|ui| {
                            if button(ui, &apply_label, BtnKind::Primary, count > 0).clicked() {
                                self.ask_apply_pending();
                            }
                            if count > 0
                                && button(ui, "Discard all", BtnKind::Ghost, true).clicked()
                            {
                                self.ask_discard_elements();
                            }
                            if button(ui, "Reload", BtnKind::Ghost, true).clicked() {
                                self.ask_reload();
                            }
                        });
                    });
                }
            });
    }

    fn system_page(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(bold_text("System UI", 24.0, p.ink));
        paragraph(
            ui,
            "Substitute the font Windows uses for parts of File Explorer and the classic shell.",
            13.0,
            p.muted,
        );
        ui.add_space(4.0);
        panel_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 5.0);
            Frame::new()
                .fill(p.wash)
                .corner_radius(8)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                    ui.label(bold_text("Machine-wide change", 13.0, p.ink));
                    paragraph(
                        ui,
                        "Requires administrator access. Some modern Windows apps ignore this setting.",
                        12.0,
                        p.muted,
                    );
                });

            let selected = self.system_face.clone();
            let mut query = std::mem::take(&mut self.system_query);
            ui.label(bold_text("Replacement font family", 11.0, p.ink));
            let picker_w = ui.available_width().min(420.0);
            let ctx = ui.ctx().clone();
            let mut open_google_fonts = false;
            let chosen = font_picker_popup(
                ui,
                &self.fonts,
                &selected,
                &mut query,
                picker_w,
                &mut self.mask_cache,
                &mut self.font_popup_focus,
                &mut open_google_fonts,
                p,
            );
            self.system_query = query;
            if let Some(face) = chosen {
                self.system_face = face;
                self.system_query.clear();
            }
            if open_google_fonts {
                self.open_google_fonts(&ctx);
            }

            {
                let applied_face = self
                    .system_active
                    .clone()
                    .unwrap_or_else(|| "Segoe UI".to_owned());
                let applied_label = self
                    .system_active
                    .clone()
                    .unwrap_or_else(|| "Segoe UI (default)".to_owned());
                let draft_face = self.system_face.clone();
                let dirty = !draft_face.trim().eq_ignore_ascii_case(&applied_face);
                let current = preview::CardView {
                    kicker: "Current",
                    setting: &applied_label,
                    face: &applied_face,
                    size_pt: 10.0,
                    highlight: dirty,
                };
                let proposed = preview::CardView {
                    kicker: "Preview",
                    setting: &draft_face,
                    face: &draft_face,
                    size_pt: 10.0,
                    highlight: dirty,
                };
                preview::comparison_cards(
                    ui,
                    "system",
                    current,
                    proposed,
                    p,
                    &mut self.mask_cache,
                );
            }
            paragraph(
                ui,
                "Approximate shell preview. This setting changes the family, not the size.",
                12.0,
                p.muted,
            );

            let dirty = self.system_dirty();
            let status = if dirty {
                "Replacement staged · not applied".to_owned()
            } else if self.backup.is_some() {
                "Original backup available".to_owned()
            } else {
                "No original backup yet".to_owned()
            };
            if ui.available_width() >= 470.0 {
                ui.horizontal(|ui| {
                    let buttons_w = button_size(ui, "Review System UI change", BtnKind::Primary).x
                        + button_size(ui, "Revert draft", BtnKind::Ghost).x
                        + 16.0;
                    let info_w = (ui.available_width() - buttons_w - 12.0).max(110.0);
                    ui.allocate_ui_with_layout(
                        vec2(info_w, 34.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(info_w);
                            ui.add(
                                Label::new(RichText::new(&status).size(12.0).color(p.muted))
                                    .truncate(),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Review System UI change", BtnKind::Primary, dirty)
                            .clicked()
                        {
                            self.ask_apply_system();
                        }
                        if button(ui, "Revert draft", BtnKind::Ghost, dirty).clicked() {
                            self.system_face = self
                                .system_active
                                .clone()
                                .unwrap_or_else(|| "Segoe UI".to_owned());
                            self.system_query.clear();
                        }
                    });
                });
            } else {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new(&status).size(12.0).color(p.muted));
                    ui.horizontal_wrapped(|ui| {
                        if button(ui, "Review System UI change", BtnKind::Primary, dirty)
                            .clicked()
                        {
                            self.ask_apply_system();
                        }
                        if button(ui, "Revert draft", BtnKind::Ghost, dirty).clicked() {
                            self.system_face = self
                                .system_active
                                .clone()
                                .unwrap_or_else(|| "Segoe UI".to_owned());
                            self.system_query.clear();
                        }
                    });
                });
            }
        });

        ui.add_space(4.0);
        Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                let note =
                    "Restart Explorer only partially refreshes the shell. Sign out or restart Windows for the full effect of a System UI change.";
                if ui.available_width() >= 700.0 {
                    ui.horizontal(|ui| {
                        let buttons_w = button_size(ui, "Restart Explorer", BtnKind::Secondary).x
                            + button_size(ui, "Restore saved mapping", BtnKind::Ghost).x
                            + 16.0;
                        let info_w = (ui.available_width() - buttons_w - 12.0).max(140.0);
                        ui.allocate_ui_with_layout(
                            vec2(info_w, 34.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_width(info_w);
                                ui.add(
                                    Label::new(RichText::new(note).size(12.0).color(p.muted))
                                        .wrap(),
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Restart Explorer", BtnKind::Secondary, true).clicked()
                            {
                                self.ask_restart_explorer();
                            }
                            if button(ui, "Restore saved mapping", BtnKind::Ghost, true).clicked()
                            {
                                self.ask_restore_saved_system();
                            }
                        });
                    });
                } else {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        paragraph(ui, note, 12.0, p.muted);
                        ui.horizontal_wrapped(|ui| {
                            if button(ui, "Restart Explorer", BtnKind::Secondary, true).clicked()
                            {
                                self.ask_restart_explorer();
                            }
                            if button(ui, "Restore saved mapping", BtnKind::Ghost, true).clicked()
                            {
                                self.ask_restore_saved_system();
                            }
                        });
                    });
                }
            });
    }

    fn backup_page(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(bold_text("Backup & Restore", 24.0, p.ink));
        paragraph(
            ui,
            "Choose a backup and review exactly what it will put back.",
            13.0,
            p.muted,
        );
        ui.add_space(4.0);
        if ui.available_width() >= 720.0 {
            ui.columns(2, |cols| {
                self.original_card(&mut cols[0], p);
                self.snapshots_card(&mut cols[1], p);
            });
        } else {
            self.original_card(ui, p);
            ui.add_space(6.0);
            self.snapshots_card(ui, p);
        }
        ui.add_space(4.0);
        self.restore_bar(ui, p);
    }

    fn original_card(&mut self, ui: &mut Ui, p: Palette) {
        let info = self.backup.clone();
        let selected = !self.restore_from_snapshot;
        panel_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 5.0);
            if radio_option(ui, "Original backup", None, selected, p).clicked() {
                self.restore_from_snapshot = false;
            }
            if let Some(info) = &info {
                ui.horizontal(|ui| {
                    badge(ui, "Saved", p.success_ink, p.success_bg);
                    if let Some(when) = &info.created_at {
                        ui.label(RichText::new(when).size(12.0).color(p.muted));
                    }
                });
                ui.add(
                    Label::new(
                        RichText::new(info.path.display().to_string())
                            .size(11.5)
                            .color(p.muted),
                    )
                    .wrap(),
                );
                let mapping = info
                    .substitute
                    .clone()
                    .unwrap_or_else(|| "Segoe UI (default)".to_owned());
                ui.label(
                    RichText::new(format!("Saved System UI mapping: {mapping}"))
                        .size(12.0)
                        .color(p.ink),
                );
                paragraph(
                    ui,
                    "Captured when Windows Font Changer first ran. It reflects the settings at that point, not necessarily Windows factory settings.",
                    12.0,
                    p.muted,
                );
            } else {
                ui.horizontal(|ui| {
                    badge(ui, "Not saved", p.warn_ink, p.warn_bg);
                });
                paragraph(
                    ui,
                    "No original backup yet. It is created automatically before a font change, or you can save one now.",
                    12.0,
                    p.warn_ink,
                );
            }
            ui.horizontal_wrapped(|ui| {
                let save_label = if info.is_some() {
                    "Update original"
                } else {
                    "Save original"
                };
                if button(ui, save_label, BtnKind::Secondary, true).clicked() {
                    self.ask_save_original();
                }
                if button(ui, "Open folder", BtnKind::Ghost, true).clicked() {
                    self.open_backup_folder();
                }
            });
        });
    }

    fn snapshots_card(&mut self, ui: &mut Ui, p: Palette) {
        let snaps = self.snapshots.clone();
        let selected_index = self.selected_snapshot;
        let from_snapshot = self.restore_from_snapshot;
        panel_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 5.0);
            ui.label(bold_text("Saved snapshots", 16.0, p.ink));
            paragraph(ui, "Extra save points before trying a new look.", 12.0, p.muted);
            let avail = ui.available_width();
            let btn_w = button_size(ui, "Save snapshot", BtnKind::Secondary).x;
            if avail >= 320.0 {
                let input_w = (avail - btn_w - 8.0).max(120.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(input_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(input_w);
                            ui.add(
                                TextEdit::singleline(&mut self.snapshot_label)
                                    .hint_text("Label, e.g. before Consolas")
                                    .desired_width(input_w)
                                    .min_size(vec2(input_w, CONTROL_H))
                                    .vertical_align(Align::Center)
                                    .margin(Margin::symmetric(8, 0)),
                            );
                        },
                    );
                    if button(ui, "Save snapshot", BtnKind::Secondary, true).clicked() {
                        self.save_snapshot();
                    }
                });
            } else {
                ui.add(
                    TextEdit::singleline(&mut self.snapshot_label)
                        .hint_text("Label, e.g. before Consolas")
                        .desired_width(avail)
                        .min_size(vec2(avail, CONTROL_H))
                        .vertical_align(Align::Center)
                        .margin(Margin::symmetric(8, 0)),
                );
                if button(ui, "Save snapshot", BtnKind::Secondary, true).clicked() {
                    self.save_snapshot();
                }
            }
            if snaps.is_empty() {
                paragraph(
                    ui,
                    "No saved snapshots yet. Save one before trying a new font.",
                    12.0,
                    p.muted,
                );
            } else {
                for (index, snap) in snaps.iter().enumerate() {
                    let selected = from_snapshot && selected_index == index;
                    let when = snap
                        .created_at
                        .clone()
                        .unwrap_or_else(|| "time unknown".to_owned());
                    let system = snap
                        .substitute
                        .clone()
                        .unwrap_or_else(|| "Segoe UI (default)".to_owned());
                    let detail = format!("{when} · System UI: {system}");
                    if radio_option(ui, &snap.label, Some(&detail), selected, p).clicked() {
                        self.selected_snapshot = index;
                        self.restore_from_snapshot = true;
                    }
                }
            }
        });
    }

    fn restore_bar(&mut self, ui: &mut Ui, p: Palette) {
        let has_snapshot = self.restore_from_snapshot
            && self.snapshots.get(self.selected_snapshot).is_some();
        let target_name = if self.restore_from_snapshot {
            self.snapshots
                .get(self.selected_snapshot)
                .map(|snap| snap.label.clone())
                .unwrap_or_else(|| "No saved snapshot selected".to_owned())
        } else if self.backup.is_some() {
            "Original backup".to_owned()
        } else {
            "Original backup (not saved)".to_owned()
        };
        let can_restore = if self.restore_from_snapshot {
            has_snapshot
        } else {
            true
        };
        let title = format!("Restore from: {target_name}");
        let detail = if !can_restore {
            "Select a saved snapshot first.".to_owned()
        } else if self.has_pending() {
            "Pending drafts that differ from the restored fonts will be kept.".to_owned()
        } else {
            "Review the exact changes before restoring.".to_owned()
        };
        Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
                if ui.available_width() >= 620.0 {
                    ui.horizontal(|ui| {
                        let buttons_w =
                            button_size(ui, "Restore elements only", BtnKind::Secondary).x
                                + button_size(ui, "Restore elements and System UI", BtnKind::Primary)
                                    .x
                                + 16.0;
                        let info_w = (ui.available_width() - buttons_w - 12.0).max(150.0);
                        ui.allocate_ui_with_layout(
                            vec2(info_w, 40.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(info_w);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(bold_text(&title, 14.0, p.ink));
                                ui.add(
                                    Label::new(RichText::new(&detail).size(12.0).color(p.muted))
                                        .truncate(),
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(
                                ui,
                                "Restore elements and System UI",
                                BtnKind::Primary,
                                can_restore,
                            )
                            .clicked()
                            {
                                self.ask_restore(true);
                            }
                            if button(
                                ui,
                                "Restore elements only",
                                BtnKind::Secondary,
                                can_restore,
                            )
                            .clicked()
                            {
                                self.ask_restore(false);
                            }
                        });
                    });
                } else {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(bold_text(&title, 14.0, p.ink));
                        ui.add(
                            Label::new(RichText::new(&detail).size(12.0).color(p.muted)).truncate(),
                        );
                        ui.add_space(1.0);
                        ui.horizontal_wrapped(|ui| {
                            if button(
                                ui,
                                "Restore elements and System UI",
                                BtnKind::Primary,
                                can_restore,
                            )
                            .clicked()
                            {
                                self.ask_restore(true);
                            }
                            if button(
                                ui,
                                "Restore elements only",
                                BtnKind::Secondary,
                                can_restore,
                            )
                            .clicked()
                            {
                                self.ask_restore(false);
                            }
                        });
                    });
                }
            });
    }

    fn bulk_modal(&mut self, ui: &mut Ui, p: Palette) {
        let ctx = ui.ctx().clone();
        let mut cancel = false;
        let mut stage = false;
        let mut open_google_fonts = false;
        let just_opened = self.bulk_focus_pending;
        egui::Modal::new(Id::new("bulk_modal"))
            .backdrop_color(Color32::from_black_alpha(120))
            .frame(
                Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.line))
                    .corner_radius(10)
                    .inner_margin(Margin::same(18)),
            )
            .show(&ctx, |ui| {
                let w = (ctx.content_rect().width() - 64.0).clamp(260.0, 380.0);
                ui.set_width(w);
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                ui.label(bold_text("Set all six elements", 19.0, p.ink));
                paragraph(
                    ui,
                    "Use one font and size for all six elements. This replaces their pending drafts and doesn’t apply anything to Windows.",
                    13.0,
                    p.ink,
                );
                ui.add_space(2.0);
                let size_w = 92.0;
                let font_w = (w - size_w - 8.0).max(140.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.allocate_ui_with_layout(
                        vec2(font_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(font_w);
                            ui.label(bold_text("Font family", 11.0, p.ink));
                            let selected = self.bulk_face.clone();
                            let mut query = self.bulk_query.clone();
                            let chosen = font_picker_popup(
                                ui,
                                &self.fonts,
                                &selected,
                                &mut query,
                                font_w,
                                &mut self.mask_cache,
                                &mut self.font_popup_focus,
                                &mut open_google_fonts,
                                p,
                            );
                            self.bulk_query = query;
                            if let Some(face) = chosen {
                                self.bulk_face = face;
                                self.bulk_query.clear();
                            }
                        },
                    );
                    ui.allocate_ui_with_layout(
                        vec2(size_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(size_w);
                            ui.label(bold_text("Point size", 11.0, p.ink));
                            if let Some(size) = size_picker(ui, self.bulk_size, size_w, p) {
                                self.bulk_size = size;
                            }
                        },
                    );
                });
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(
                        ui,
                        "Stage for all six",
                        BtnKind::Primary,
                        !self.bulk_face.trim().is_empty(),
                    )
                    .clicked()
                    {
                        stage = true;
                    }
                    let cancel_response = button(ui, "Cancel", BtnKind::Ghost, true);
                    if cancel_response.clicked() {
                        cancel = true;
                    }
                    if just_opened {
                        cancel_response.request_focus();
                    }
                });
            });
        self.bulk_focus_pending = false;
        if open_google_fonts {
            self.open_google_fonts(&ctx);
        }
        if !egui::Popup::is_any_open(&ctx) && ctx.input(|i| i.key_pressed(Key::Escape)) {
            cancel = true;
        }
        if stage {
            let face = self.bulk_face.clone();
            let size = self.bulk_size;
            self.stage_bulk(&face, size);
            self.bulk_open = false;
            self.ok("Font and size staged for all six elements. Settings that already match are left unchanged.");
        } else if cancel {
            self.bulk_open = false;
        }
    }

    fn dialog_ui(&mut self, ui: &mut Ui, p: Palette) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let mut choice: u8 = 0;
        let just_opened = self.dialog_focus_pending;
        egui::Modal::new(Id::new("windows_font_changer_dialog"))
            .backdrop_color(Color32::from_black_alpha(120))
            .frame(
                Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.line))
                    .corner_radius(10)
                    .inner_margin(Margin::same(18)),
            )
            .show(&ctx, |ui| {
                let w = (ctx.content_rect().width() - 56.0).clamp(260.0, 440.0);
                ui.set_width(w);
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                ui.label(bold_text(&dialog.title, 19.0, p.ink));
                ui.add_space(2.0);
                paragraph(ui, &dialog.body, 13.0, p.ink);
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let primary = button(ui, &dialog.primary, BtnKind::Primary, true);
                    if primary.clicked() {
                        choice = 1;
                    }
                    if let Some(secondary) = &dialog.secondary {
                        if button(ui, secondary, BtnKind::Secondary, true).clicked() {
                            choice = 2;
                        }
                    }
                    let cancel = button(ui, "Cancel", BtnKind::Ghost, true);
                    if cancel.clicked() {
                        choice = 3;
                    }
                    if just_opened {
                        cancel.request_focus();
                    }
                });
            });
        self.dialog_focus_pending = false;
        if !egui::Popup::is_any_open(&ctx) && ctx.input(|i| i.key_pressed(Key::Escape)) {
            choice = 3;
        }
        match choice {
            1 => {
                self.dialog = None;
                self.run_action(&ctx, dialog.on_primary);
            }
            2 => {
                if let Some(action) = dialog.on_secondary {
                    self.dialog = None;
                    self.run_action(&ctx, action);
                }
            }
            3 => self.dialog = None,
            _ => {}
        }
    }
}

fn icon_rgba() -> image::RgbaImage {
    image::load_from_memory_with_format(
        include_bytes!("../windows-font-changer.ico"),
        image::ImageFormat::Ico,
    )
    .expect("windows-font-changer.ico")
    .into_rgba8()
}

fn load_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let image = icon_rgba();
    let (width, height) = image.dimensions();
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        image.as_raw(),
    );
    Some(ctx.load_texture(
        "windows-font-changer-logo",
        pixels,
        egui::TextureOptions::LINEAR,
    ))
}

fn app_icon() -> egui::IconData {
    let image = icon_rgba();
    let (width, height) = image.dimensions();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Windows Font Changer")
        .with_inner_size([1060.0, 780.0])
        .with_min_inner_size([620.0, 600.0])
        .with_decorations(false)
        .with_icon(app_icon());
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Windows Font Changer",
        options,
        Box::new(|cc| Ok(Box::new(WindowsFontChangerApp::new(cc)))),
    )
}
