//! SysFont — Windows system fonts, drawn as a native egui launcher.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fonts;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Id, Layout, PointerButton, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};
use fonts::{BackupInfo, ElementFont, ElementUpdate, FontError, RestoreResult, SnapshotInfo};

const BG: Color32 = Color32::from_rgb(246, 245, 242);
const INK: Color32 = Color32::from_rgb(22, 22, 22);
const MUTED: Color32 = Color32::from_rgb(120, 116, 110);
const LINE: Color32 = Color32::from_rgb(220, 218, 212);
const BLACK: Color32 = Color32::from_rgb(17, 17, 17);
const GREEN: Color32 = Color32::from_rgb(21, 122, 72);
const GREEN_BG: Color32 = Color32::from_rgb(230, 241, 234);
const AMBER: Color32 = Color32::from_rgb(146, 90, 20);
const AMBER_BG: Color32 = Color32::from_rgb(248, 238, 220);
const BLUE: Color32 = Color32::from_rgb(52, 86, 148);
const BLUE_BG: Color32 = Color32::from_rgb(230, 236, 246);

const SIZES: &[i32] = &[6, 7, 8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 36, 48, 72];
const CONTROL_H: f32 = 34.0;

struct ElementMeta {
    key: &'static str,
    label: &'static str,
    description: &'static str,
    accent: Color32,
}

const ELEMENTS: &[ElementMeta] = &[
    ElementMeta {
        key: "caption",
        label: "Title bars",
        description: "Window title bar text",
        accent: Color32::from_rgb(196, 92, 42),
    },
    ElementMeta {
        key: "sm_caption",
        label: "Palette titles",
        description: "Small caption and floating palette titles",
        accent: Color32::from_rgb(15, 122, 110),
    },
    ElementMeta {
        key: "menu",
        label: "Menus",
        description: "Menu bar and context menu text",
        accent: Color32::from_rgb(168, 50, 110),
    },
    ElementMeta {
        key: "message",
        label: "Message boxes",
        description: "Dialog and message box body text",
        accent: Color32::from_rgb(46, 120, 70),
    },
    ElementMeta {
        key: "status",
        label: "Status bar",
        description: "Status bar and tooltip-style chrome",
        accent: Color32::from_rgb(50, 80, 160),
    },
    ElementMeta {
        key: "icon",
        label: "Desktop icons",
        description: "Desktop and folder icon labels",
        accent: Color32::from_rgb(120, 80, 40),
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Elements,
    System,
    Backup,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Grid,
    Table,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardFilter {
    All,
    Edited,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortMode {
    Suite,
    Name,
}

struct Draft {
    face: String,
    size_pt: f32,
    applied_face: String,
    applied_size: f32,
    font_query: String,
}

impl Draft {
    fn from_element(element: &ElementFont) -> Self {
        Self {
            face: element.face.clone(),
            size_pt: element.size_pt,
            applied_face: element.face.clone(),
            applied_size: element.size_pt,
            font_query: String::new(),
        }
    }

    fn dirty(&self) -> bool {
        !self.face.eq_ignore_ascii_case(&self.applied_face)
            || (self.size_pt - self.applied_size).abs() > 0.2
    }
}

enum Action {
    Elevate,
    ApplySystem(String),
    RestoreSystem,
    SaveOriginal,
    RestoreOriginal { include_system: bool },
    RestoreSnapshot { path: PathBuf, include_system: bool },
    RestartExplorer,
}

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

struct SysFontApp {
    page: Page,
    view: ViewMode,
    filter: CardFilter,
    sort: SortMode,
    search: String,
    fonts: Vec<String>,
    drafts: HashMap<String, Draft>,
    system_face: String,
    system_active: Option<String>,
    all_face: String,
    all_size: f32,
    all_query: String,
    admin: bool,
    backup: Option<BackupInfo>,
    snapshots: Vec<SnapshotInfo>,
    snapshot_label: String,
    snapshot_index: usize,
    system_query: String,
    notice: Option<Notice>,
    dialog: Option<Dialog>,
    checked: Instant,
    previews: HashMap<String, egui::TextureHandle>,
    preview_miss: HashMap<String, ()>,
}

impl SysFontApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_style(&cc.egui_ctx);
        let mut app = Self {
            page: Page::Elements,
            view: ViewMode::Grid,
            filter: CardFilter::All,
            sort: SortMode::Suite,
            search: String::new(),
            fonts: Vec::new(),
            drafts: HashMap::new(),
            system_face: "Segoe UI".to_owned(),
            system_active: None,
            all_face: "Segoe UI".to_owned(),
            all_size: 9.0,
            all_query: String::new(),
            admin: fonts::is_admin(),
            backup: None,
            snapshots: Vec::new(),
            snapshot_label: String::new(),
            snapshot_index: 0,
            system_query: String::new(),
            notice: None,
            dialog: None,
            checked: Instant::now(),
            previews: HashMap::new(),
            preview_miss: HashMap::new(),
        };
        app.reload();
        let _ = fonts::ensure_original_backup();
        app.refresh_backup();
        app
    }

    fn reload(&mut self) {
        self.admin = fonts::is_admin();
        self.fonts = fonts::list_installed_fonts().unwrap_or_default();
        match fonts::get_element_fonts() {
            Ok(elements) => {
                for element in elements {
                    self.drafts.insert(element.key.clone(), Draft::from_element(&element));
                }
            }
            Err(err) => self.fail(err),
        }
        self.system_active = fonts::get_system_ui_substitute();
        if let Some(active) = &self.system_active {
            self.system_face = active.clone();
        } else if self.fonts.iter().any(|font| font == "Segoe UI") {
            self.system_face = "Segoe UI".to_owned();
        }
        self.checked = Instant::now();
        self.previews.clear();
    }

    fn refresh_backup(&mut self) {
        self.backup = fonts::get_original_backup_info();
        self.snapshots = fonts::list_snapshots();
        if self.snapshot_index >= self.snapshots.len() {
            self.snapshot_index = 0;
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

    fn run_action(&mut self, action: Action) {
        let close = matches!(action, Action::Elevate);
        let outcome = match action {
            Action::Elevate => fonts::relaunch_as_admin().map(|()| "Relaunching with Administrator rights.".to_owned()),
            Action::ApplySystem(face) => fonts::apply_system_ui_font(&face)
                .map(|()| format!("System UI font mapping updated to {face}. Sign out for it to take effect.")),
            Action::RestoreSystem => fonts::restore_system_ui_font()
                .map(|()| "Segoe UI restored. Sign out for the change to take effect.".to_owned()),
            Action::SaveOriginal => fonts::save_original_backup(true)
                .map(|path| format!("Original fonts saved to {}", path.display())),
            Action::RestoreOriginal { include_system } => fonts::restore_original_fonts(include_system)
                .map(|result| result_text(&result)),
            Action::RestoreSnapshot { path, include_system } => {
                fonts::restore_from_backup(&path, include_system).map(|result| result_text(&result))
            }
            Action::RestartExplorer => fonts::restart_explorer().map(|()| "Explorer is restarting.".to_owned()),
        };
        match outcome {
            Ok(text) => {
                self.reload();
                self.refresh_backup();
                self.ok(text);
                if close {
                    // The elevated process replaces this one.
                }
            }
            Err(err) => self.fail(err),
        }
        if close && self.notice.as_ref().is_some_and(|n| !n.error) {
            std::process::exit(0);
        }
    }

    fn edited_count(&self) -> usize {
        ELEMENTS
            .iter()
            .filter(|meta| self.drafts.get(meta.key).is_some_and(|d| d.dirty()))
            .count()
    }

    fn visible_keys(&self) -> Vec<&'static str> {
        let needle = self.search.trim().to_lowercase();
        let mut keys: Vec<&ElementMeta> = ELEMENTS
            .iter()
            .filter(|meta| {
                if self.filter == CardFilter::Edited
                    && !self.drafts.get(meta.key).is_some_and(|d| d.dirty())
                {
                    return false;
                }
                if needle.is_empty() {
                    return true;
                }
                let face = self
                    .drafts
                    .get(meta.key)
                    .map(|d| d.face.to_lowercase())
                    .unwrap_or_default();
                meta.label.to_lowercase().contains(&needle)
                    || meta.description.to_lowercase().contains(&needle)
                    || face.contains(&needle)
            })
            .collect();
        if self.sort == SortMode::Name {
            keys.sort_by(|a, b| a.label.cmp(b.label));
        }
        keys.into_iter().map(|meta| meta.key).collect()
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
        lines.push("Sign out for the system UI change to take full effect.");
    }
    if lines.is_empty() {
        "Nothing to restore.".to_owned()
    } else {
        lines.join(" ")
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
    if let Ok(bold) = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts.font_data.insert(
            "Segoe UI Bold".to_owned(),
            std::sync::Arc::new(FontData::from_owned(bold)),
        );
        fonts.families.insert(
            FontFamily::Name("bold".into()),
            vec!["Segoe UI Bold".to_owned()],
        );
    }
    ctx.set_fonts(fonts);
}

fn apply_style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Light);
    let mut style = (*ctx.global_style()).clone();
    style.visuals.window_fill = BG;
    style.visuals.panel_fill = BG;
    style.visuals.extreme_bg_color = Color32::WHITE;
    style.visuals.override_text_color = Some(INK);
    style.visuals.widgets.noninteractive.bg_fill = BG;
    style.visuals.widgets.noninteractive.weak_bg_fill = BG;
    style.visuals.widgets.noninteractive.fg_stroke.color = INK;
    style.visuals.widgets.inactive.bg_fill = Color32::WHITE;
    style.visuals.widgets.inactive.weak_bg_fill = Color32::WHITE;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    style.visuals.widgets.inactive.fg_stroke.color = INK;
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(250, 249, 246);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(250, 249, 246);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(186, 182, 174));
    style.visuals.widgets.hovered.fg_stroke.color = INK;
    style.visuals.widgets.active.bg_fill = Color32::WHITE;
    style.visuals.widgets.active.weak_bg_fill = Color32::WHITE;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, BLACK);
    style.visuals.widgets.active.fg_stroke.color = INK;
    style.visuals.selection.bg_fill = Color32::from_rgb(232, 230, 224);
    style.visuals.selection.stroke.color = INK;
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.interact_size.y = CONTROL_H;
    style.visuals.window_corner_radius = CornerRadius::same(8);
    for widgets in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widgets.corner_radius = CornerRadius::same(4);
    }
    ctx.all_styles_mut(|shared| {
        shared.visuals.panel_fill = BG;
        shared.visuals.window_fill = BG;
        shared.visuals.extreme_bg_color = Color32::WHITE;
        shared.visuals.override_text_color = Some(INK);
    });
    ctx.set_global_style(style);
}

impl eframe::App for SysFontApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let app_rect = ui.max_rect();
        ui.painter().rect_filled(app_rect, 0.0, BG);
        let title_h = 46.0;
        let title_rect = Rect::from_min_size(app_rect.min, vec2(app_rect.width(), title_h));
        self.title_bar(ui, title_rect);

        let content = Rect::from_min_max(
            pos2(app_rect.min.x, title_rect.max.y),
            app_rect.max,
        );
        let footer_h = 32.0;
        let footer = Rect::from_min_max(
            pos2(content.min.x, content.max.y - footer_h),
            content.max,
        );
        let body = Rect::from_min_max(content.min, pos2(content.max.x, footer.min.y));

        let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body));
        self.body(&mut body_ui);
        let clip = ui.clip_rect();
        let footer = Rect::from_min_max(pos2(clip.left(), clip.bottom() - footer_h), clip.right_bottom());
        self.footer(ui, footer);

        if self.dialog.is_some() {
            self.dialog_ui(ui);
        }
        self.window_controls(ui, title_rect);
    }
}

impl SysFontApp {
    fn title_bar(&mut self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, BG);
        painter.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(1.0, LINE),
        );

        let buttons_w = 46.0 * 3.0;
        let drag_rect = Rect::from_min_max(rect.min, pos2(rect.right() - buttons_w, rect.bottom()));
        let response = ui.interact(drag_rect, Id::new("title_bar"), Sense::click_and_drag());
        if response.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        if response.drag_started_by(PointerButton::Primary) {
            ui.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let brand = drag_rect.shrink2(vec2(12.0, 0.0));
        let mut bar = ui.new_child(
            UiBuilder::new()
                .max_rect(brand)
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 8.0;

        bar.add_space(4.0);
        bar.label(RichText::new("SYS").family(FontFamily::Name("bold".into())).size(15.0).color(INK));
        bar.add_space(-6.0);
        bar.label(RichText::new("FONT").family(FontFamily::Name("bold".into())).size(15.0).color(Color32::from_rgb(15, 122, 110)));

        bar.add_space(10.0);
        if pill(&mut bar, "ELEMENTS", self.page == Page::Elements).clicked() {
            self.page = Page::Elements;
        }
        if text_tab(&mut bar, "SYSTEM", self.page == Page::System).clicked() {
            self.page = Page::System;
        }
        if text_tab(&mut bar, "BACKUP", self.page == Page::Backup).clicked() {
            self.page = Page::Backup;
        }
        bar.add_space(18.0);
        if quiet(&mut bar, "RELOAD").clicked() {
            self.reload();
            self.refresh_backup();
            self.ok("Read the current Windows fonts.");
        }
        if self.page == Page::Elements {
            if text_tab(&mut bar, "GRID", self.view == ViewMode::Grid).clicked() {
                self.view = ViewMode::Grid;
            }
            if text_tab(&mut bar, "TABLE", self.view == ViewMode::Table).clicked() {
                self.view = ViewMode::Table;
            }
        }
    }

    fn window_controls(&mut self, ui: &mut Ui, rect: Rect) {
        ui.set_clip_rect(ui.max_rect());
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let kinds = [
            Chrome::Min,
            if maximized { Chrome::Restore } else { Chrome::Max },
            Chrome::Close,
        ];
        let width = rect.height();
        for (index, kind) in kinds.into_iter().enumerate() {
            let x = rect.right() - width * (kinds.len() - index) as f32;
            let button = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
            if !chrome_at(ui, button, kind).clicked() {
                continue;
            }
            let command = match kind {
                Chrome::Min => ViewportCommand::Minimized(true),
                Chrome::Max | Chrome::Restore => ViewportCommand::Maximized(!maximized),
                Chrome::Close => ViewportCommand::Close,
            };
            ui.send_viewport_cmd(command);
        }
    }

    fn body(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        if let Some(notice) = &self.notice {
            let h = 36.0;
            let banner = Rect::from_min_size(rect.min, vec2(rect.width(), h));
            let fill = if notice.error { Color32::from_rgb(253, 236, 232) } else { Color32::from_rgb(232, 243, 236) };
            let ink = if notice.error { Color32::from_rgb(140, 42, 28) } else { GREEN };
            ui.painter().rect_filled(banner, 0.0, fill);
            ui.painter().text(
                banner.left_center() + vec2(18.0, 0.0),
                Align2::LEFT_CENTER,
                &notice.text,
                FontId::proportional(13.0),
                ink,
            );
            let close = Rect::from_min_size(
                pos2(banner.max.x - 36.0, banner.min.y),
                vec2(36.0, h),
            );
            let close_resp = ui.interact(close, Id::new("notice_close"), Sense::click());
            ui.painter().text(close.center(), Align2::CENTER_CENTER, "x", FontId::proportional(14.0), ink);
            if close_resp.clicked() {
                self.notice = None;
            }
        }

        let notice_h = if self.notice.is_some() { 36.0 } else { 0.0 };
        let below = Rect::from_min_max(pos2(rect.min.x, rect.min.y + notice_h), rect.max);
        let filter_h = if self.page == Page::Elements { 96.0 } else { 0.0 };
        let filter = Rect::from_min_size(below.min, vec2(below.width(), filter_h));
        let scroll = Rect::from_min_max(pos2(below.min.x, filter.max.y), below.max);

        if self.page == Page::Elements {
            let mut filter_ui = ui.new_child(UiBuilder::new().max_rect(filter.shrink2(vec2(16.0, 8.0))));
            self.filter_bar(&mut filter_ui);
            ui.painter().line_segment(
                [filter.left_bottom(), filter.right_bottom()],
                Stroke::new(1.0, LINE),
            );
        }

        let mut scroll_ui = ui.new_child(UiBuilder::new().max_rect(scroll));
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut scroll_ui, |ui| {
                ui.set_width(scroll.width());
                match self.page {
                    Page::Elements => self.elements_page(ui),
                    Page::System => self.system_page(ui),
                    Page::Backup => self.backup_page(ui),
                }
            });
    }

    fn filter_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), rect.height() * 0.5));
        let bottom = Rect::from_min_max(pos2(rect.left(), top.bottom()), rect.max);
        self.filter_tools(ui, top);
        self.apply_all_bar(ui, bottom);
    }

    fn filter_tools(&mut self, ui: &mut Ui, rect: Rect) {
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 8.0;
        let all = ELEMENTS.len();
        let edited = self.edited_count();
        if chip(&mut row, &format!("ALL  {all}"), self.filter == CardFilter::All).clicked() {
            self.filter = CardFilter::All;
        }
        if chip(&mut row, &format!("EDITED  {edited}"), self.filter == CardFilter::Edited).clicked() {
            self.filter = CardFilter::Edited;
        }

        row.add_space(12.0);
        row.label(RichText::new("SORT").size(11.0).color(MUTED));
        let sort_label = match self.sort {
            SortMode::Suite => "Suite order",
            SortMode::Name => "Name",
        };
        dropdown(&mut row, "sort", sort_label, 140.0, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.selectable_value(&mut self.sort, SortMode::Suite, "Suite order");
            ui.selectable_value(&mut self.sort, SortMode::Name, "Name");
        });

        let edited_now = self.edited_count();
        let apply_label = if edited_now == 0 {
            "APPLY".to_owned()
        } else {
            format!("APPLY  {edited_now}")
        };
        if black_button(&mut row, &apply_label, 120.0).clicked() {
            self.apply_visible();
        }
        row.add_space(16.0);
        let search_w = 220.0_f32.min(row.available_width().max(120.0));
        row.add(text_field(&mut self.search, "Search elements", search_w));
        row.add_space(12.0);
        let account = if self.admin { "ADMINISTRATOR" } else { "STANDARD USER" };
        let account_color = if self.admin { GREEN } else { AMBER };
        row.label(RichText::new(account).size(11.0).color(account_color));
    }

    fn apply_all_bar(&mut self, ui: &mut Ui, rect: Rect) {
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 8.0;
        row.label(RichText::new("EVERY ELEMENT").size(11.0).color(MUTED));
        let selected = self.all_face.clone();
        let mut query = std::mem::take(&mut self.all_query);
        let chosen = font_combo(&mut row, "apply-all", &self.fonts, &selected, &mut query, 260.0);
        self.all_query = query;
        if let Some(face) = chosen {
            self.all_face = face;
        }
        let current = self.all_size.round() as i32;
        dropdown(
            &mut row,
            "apply-all-size",
            &format!("{current} pt"),
            88.0,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                for size in SIZES {
                    if ui.selectable_label(current == *size, format!("{size} pt")).clicked() {
                        self.all_size = *size as f32;
                    }
                }
            },
        );
        if black_button(&mut row, "APPLY TO ALL", 150.0).clicked() {
            self.apply_to_all();
        }
        row.label(RichText::new("Sets title bars, menus, icons, and the rest.").size(12.0).color(MUTED));
    }

    fn apply_to_all(&mut self) {
        let face = self.all_face.trim().to_owned();
        if face.is_empty() {
            self.fail(FontError::Message("Choose a font family first.".into()));
            return;
        }
        let size = self.all_size;
        for meta in ELEMENTS {
            if let Some(draft) = self.drafts.get_mut(meta.key) {
                draft.face = face.clone();
                draft.size_pt = size;
            }
        }
        match fonts::apply_all_elements(&face, size, true) {
            Ok(()) => {
                self.reload();
                self.refresh_backup();
                self.ok(format!("All elements set to {face} ({size:.0} pt)."));
            }
            Err(err) => self.fail(err),
        }
    }

    fn apply_visible(&mut self) {
        let updates = self
            .visible_keys()
            .into_iter()
            .filter_map(|key| {
                let draft = self.drafts.get(key)?;
                Some(ElementUpdate {
                    key: key.to_owned(),
                    face: draft.face.clone(),
                    size_pt: draft.size_pt,
                    weight: Some(400),
                })
            })
            .collect::<Vec<_>>();
        match fonts::apply_element_fonts(&updates, true) {
            Ok(()) => {
                self.reload();
                self.refresh_backup();
                self.ok("Element fonts were updated.");
            }
            Err(err) => self.fail(err),
        }
    }

    fn apply_one(&mut self, key: &str) {
        let Some(draft) = self.drafts.get(key) else {
            return;
        };
        let update = ElementUpdate {
            key: key.to_owned(),
            face: draft.face.clone(),
            size_pt: draft.size_pt,
            weight: Some(400),
        };
        match fonts::apply_element_fonts(std::slice::from_ref(&update), true) {
            Ok(()) => {
                self.reload();
                self.refresh_backup();
                self.ok("Element font was updated.");
            }
            Err(err) => self.fail(err),
        }
    }

    fn elements_page(&mut self, ui: &mut Ui) {
        let keys = self.visible_keys();
        if keys.is_empty() {
            ui.add_space(28.0);
            ui.label(RichText::new("No elements match this filter.").color(MUTED));
            return;
        }
        match self.view {
            ViewMode::Grid => self.element_grid(ui, &keys),
            ViewMode::Table => self.element_table(ui, &keys),
        }
    }

    fn element_grid(&mut self, ui: &mut Ui, keys: &[&str]) {
        let width = ui.clip_rect().width().max(1.0);
        let cols = if width >= 960.0 {
            3
        } else if width >= 680.0 {
            2
        } else {
            1
        };
        let col_w = width / cols as f32;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for chunk in keys.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for key in chunk {
                        let inner = ui.vertical(|ui| {
                            ui.set_min_width(col_w);
                            ui.set_max_width(col_w);
                            self.element_card(ui, key, col_w);
                        });
                        let rect = inner.response.rect;
                        let painter = ui.painter();
                        painter.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0, LINE));
                        painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, LINE));
                    }
                });
            }
        });
        let grid = ui.min_rect();
        ui.painter().line_segment([grid.left_top(), grid.right_top()], Stroke::new(1.0, LINE));
    }

    fn element_card(&mut self, ui: &mut Ui, key: &str, col_w: f32) {
        let Some(meta) = ELEMENTS.iter().find(|meta| meta.key == key) else {
            return;
        };
        let index = ELEMENTS.iter().position(|meta| meta.key == key).unwrap_or(0) + 1;
        let inner_w = (col_w - 36.0).max(80.0);
        Frame::new().inner_margin(18).show(ui, |ui| {
            ui.set_max_width(inner_w);
            ui.horizontal(|ui| {
                badge(ui, index, meta.accent);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("CLASSIC").size(11.0).color(MUTED));
                });
            });
            ui.add_space(10.0);
            wordmark(ui, meta.label, meta.accent);
            ui.label(RichText::new(meta.description).size(13.0).color(MUTED));
            ui.add_space(8.0);

            let dirty = self.drafts.get(key).is_some_and(|d| d.dirty());
            let face = self.drafts.get(key).map(|d| d.face.clone()).unwrap_or_default();
            let size = self.drafts.get(key).map(|d| d.size_pt).unwrap_or(9.0);
            if dirty {
                pill_label(ui, "EDITED", AMBER, AMBER_BG);
            } else {
                pill_label(ui, "IN USE", GREEN, GREEN_BG);
            }
            ui.label(
                RichText::new(format!("{face}  ·  {size:.0} pt"))
                    .size(12.0)
                    .color(MUTED),
            );
            ui.add_space(6.0);
            self.sample(ui, &face, inner_w);
            ui.add_space(8.0);
            self.font_picker(ui, key, inner_w);
            self.size_picker(ui, key);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = if dirty { "APPLY" } else { "APPLIED" };
                let width = (inner_w - 48.0).max(80.0);
                let clicked = if dirty {
                    black_button(ui, label, width).clicked()
                } else {
                    outline_button(ui, label, width).clicked()
                };
                if clicked {
                    self.apply_one(key);
                }
                ui.menu_button(RichText::new("···").size(16.0), |ui| {
                    if ui.button("Reset to applied").clicked() {
                        if let Some(draft) = self.drafts.get_mut(key) {
                            draft.face = draft.applied_face.clone();
                            draft.size_pt = draft.applied_size;
                            draft.font_query.clear();
                        }
                        ui.close();
                    }
                });
            });
        });
    }

    fn sample(&mut self, ui: &mut Ui, face: &str, width: f32) {
        if face.is_empty() || self.preview_miss.contains_key(face) {
            return;
        }
        if !self.previews.contains_key(face) {
            match fonts::render_sample(face, "The quick brown fox") {
                Some(image) => {
                    let color = egui::ColorImage::from_rgba_unmultiplied(
                        [image.width, image.height],
                        &image.rgba,
                    );
                    let texture = ui.ctx().load_texture(
                        format!("preview-{face}"),
                        color,
                        egui::TextureOptions::LINEAR,
                    );
                    self.previews.insert(face.to_owned(), texture);
                }
                None => {
                    self.preview_miss.insert(face.to_owned(), ());
                    return;
                }
            }
        }
        if let Some(texture) = self.previews.get(face).cloned() {
            let height = (width * (44.0 / 520.0)).clamp(22.0, 36.0);
            ui.add(
                egui::Image::from_texture(&texture)
                    .fit_to_exact_size(vec2(width, height))
                    .corner_radius(4.0),
            );
        }
    }

    fn font_picker(&mut self, ui: &mut Ui, key: &str, width: f32) {
        let Some(draft) = self.drafts.get(key) else {
            return;
        };
        let selected = draft.face.clone();
        let mut query = draft.font_query.clone();
        let chosen = font_combo(ui, ("face", key), &self.fonts, &selected, &mut query, width);
        if let Some(draft) = self.drafts.get_mut(key) {
            draft.font_query = query;
            if let Some(face) = chosen {
                draft.face = face;
            }
        }
    }

    fn size_picker(&mut self, ui: &mut Ui, key: &str) {
        let Some(draft) = self.drafts.get_mut(key) else {
            return;
        };
        let current = draft.size_pt.round() as i32;
        dropdown(ui, ("size", key), &format!("{current} pt"), 96.0, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            for size in SIZES {
                if ui.selectable_label(current == *size, format!("{size} pt")).clicked() {
                    draft.size_pt = *size as f32;
                }
            }
        });
    }

    fn element_table(&mut self, ui: &mut Ui, keys: &[&str]) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.label(RichText::new("ELEMENT").size(11.0).color(MUTED));
        });
        for key in keys.iter().copied() {
            let Some(meta) = ELEMENTS.iter().find(|meta| meta.key == key) else {
                continue;
            };
            let dirty = self.drafts.get(key).is_some_and(|draft| draft.dirty());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.set_min_height(40.0);
                ui.add_space(12.0);
                let (rect, _) = ui.allocate_exact_size(vec2(8.0, 28.0), Sense::hover());
                ui.painter().rect_filled(rect, 2.0, meta.accent);
                ui.add_sized(
                    vec2(150.0, 28.0),
                    egui::Label::new(RichText::new(meta.label).family(FontFamily::Name("bold".into())).size(14.0)),
                );
                self.font_picker(ui, key, 240.0);
                self.size_picker(ui, key);
                ui.add_space(8.0);
                if dirty {
                    ui.label(RichText::new("EDITED").size(11.0).color(AMBER));
                } else {
                    ui.label(RichText::new("IN USE").size(11.0).color(GREEN));
                }
                let clicked = if dirty {
                    black_button(ui, "APPLY", 88.0).clicked()
                } else {
                    outline_button(ui, "APPLIED", 96.0).clicked()
                };
                if clicked {
                    self.apply_one(key);
                }
            });
            let rule = ui.min_rect();
            ui.painter().line_segment(
                [rule.left_bottom(), rule.right_bottom()],
                Stroke::new(1.0, LINE),
            );
        }
    }

    fn system_page(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        let width = ui.available_width();
        let cols = if width >= 860.0 { 2 } else { 1 };
        ui.columns(cols, |cols| {
            let left = &mut cols[0];
            card_shell(left, |ui| {
                section_kicker(ui, "01", Color32::from_rgb(15, 122, 110), "SHELL");
                wordmark(ui, "System UI", Color32::from_rgb(15, 122, 110));
                ui.label(
                    RichText::new("Replace Segoe UI across Explorer and classic shell chrome. This needs Administrator rights and a sign-out.")
                        .size(13.0)
                        .color(MUTED),
                );
                ui.add_space(8.0);
                let active = self
                    .system_active
                    .clone()
                    .unwrap_or_else(|| "Segoe UI (default)".to_owned());
                pill_label(ui, "ACTIVE", BLUE, BLUE_BG);
                ui.label(RichText::new(active).size(13.0).color(INK));
                ui.add_space(8.0);
                self.sample(ui, &self.system_face.clone(), 360.0);
                ui.add_space(8.0);
                self.system_font_picker(ui);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if black_button(ui, "APPLY SUBSTITUTE", 180.0).clicked() {
                        self.ask_apply_system();
                    }
                    if outline_button(ui, "RESTORE SEGOE UI", 170.0).clicked() {
                        self.ask_restore_system();
                    }
                });
            });
            if cols.len() > 1 {
                card_shell(&mut cols[1], |ui| self.system_notes(ui));
            }
        });
        if cols == 1 {
            card_shell(ui, |ui| self.system_notes(ui));
        }
    }

    fn system_notes(&mut self, ui: &mut Ui) {
        section_kicker(ui, "02", Color32::from_rgb(168, 50, 110), "NOTE");
        wordmark(ui, "Before you apply", Color32::from_rgb(168, 50, 110));
        ui.label(RichText::new("Prefer a complete UI font. Decorative or symbol fonts can make Windows hard to read.").color(MUTED));
        ui.add_space(6.0);
        ui.label(RichText::new("Modern WinUI and Store apps often ignore this substitute.").color(MUTED));
        ui.add_space(6.0);
        ui.label(RichText::new("A sign-out is what makes the mapping take effect. Restarting Explorer is only a partial refresh.").color(MUTED));
        ui.add_space(12.0);
        if outline_button(ui, "RESTART EXPLORER", 180.0).clicked() {
            self.dialog = Some(Dialog {
                title: "Restart Explorer".into(),
                body: "Explorer will close and reopen. Unsaved Explorer windows may be lost.".into(),
                primary: "Restart".into(),
                secondary: None,
                on_primary: Action::RestartExplorer,
                on_secondary: None,
            });
        }
        if !self.admin {
            ui.add_space(8.0);
            if black_button(ui, "RUN AS ADMIN", 160.0).clicked() {
                self.dialog = Some(elevate_dialog());
            }
        }
    }

    fn system_font_picker(&mut self, ui: &mut Ui) {
        let selected = self.system_face.clone();
        let mut query = std::mem::take(&mut self.system_query);
        let width = ui.available_width().min(360.0);
        let chosen = font_combo(ui, "system-face", &self.fonts, &selected, &mut query, width);
        self.system_query = query;
        if let Some(face) = chosen {
            self.system_face = face;
        }
    }

    fn ask_apply_system(&mut self) {
        let face = self.system_face.trim().to_owned();
        if face.is_empty() {
            self.fail(FontError::Message("Choose a font family first.".into()));
            return;
        }
        if face.eq_ignore_ascii_case("segoe ui") && self.system_active.is_none() {
            self.ok("Segoe UI is already the default. Use Restore only after a substitute.");
            return;
        }
        if !self.admin {
            self.dialog = Some(elevate_dialog());
            return;
        }
        self.dialog = Some(Dialog {
            title: "Replace Segoe UI".into(),
            body: format!("Replace Segoe UI with “{face}”?\n\nThe original backup is kept. Sign out for the change to fully apply."),
            primary: "Apply".into(),
            secondary: None,
            on_primary: Action::ApplySystem(face),
            on_secondary: None,
        });
    }

    fn ask_restore_system(&mut self) {
        if !self.admin {
            self.dialog = Some(elevate_dialog());
            return;
        }
        self.dialog = Some(Dialog {
            title: "Restore Segoe UI".into(),
            body: "Restore the default Segoe UI system font mapping?".into(),
            primary: "Restore".into(),
            secondary: None,
            on_primary: Action::RestoreSystem,
            on_secondary: None,
        });
    }

    fn backup_page(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        if ui.available_width() >= 860.0 {
            ui.columns(2, |cols| {
                self.original_card(&mut cols[0]);
                self.snapshot_card(&mut cols[1]);
            });
        } else {
            self.original_card(ui);
            self.snapshot_card(ui);
        }
    }

    fn original_card(&mut self, ui: &mut Ui) {
        let saved = self.backup.is_some();
        let when = self
            .backup
            .as_ref()
            .and_then(|info| info.created_at.clone())
            .unwrap_or_else(|| "unknown time".into());
        let path = self
            .backup
            .as_ref()
            .map(|info| info.path.display().to_string())
            .unwrap_or_default();
        let substitute = self.backup.as_ref().and_then(|info| info.substitute.clone());
        let mut save = false;
        let mut restore = false;
        let mut open = false;
        card_shell(ui, |ui| {
            section_kicker(ui, "01", Color32::from_rgb(46, 120, 70), "BASELINE");
            wordmark(ui, "Original backup", Color32::from_rgb(46, 120, 70));
            if saved {
                pill_label(ui, "SAVED", GREEN, GREEN_BG);
                ui.label(RichText::new(when).size(13.0).color(MUTED));
                ui.label(RichText::new(path).size(12.0).color(MUTED));
                if let Some(name) = substitute {
                    ui.label(RichText::new(format!("System UI in this backup: {name}")).size(12.0).color(MUTED));
                }
            } else {
                pill_label(ui, "MISSING", AMBER, AMBER_BG);
                ui.label(RichText::new("No baseline yet. It is created automatically on the first change, or you can save one now.").color(MUTED));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                save = black_button(ui, "SAVE ORIGINAL", 150.0).clicked();
                restore = outline_button(ui, "RESTORE", 110.0).clicked();
                open = outline_button(ui, "OPEN FOLDER", 130.0).clicked();
            });
        });
        if save {
            if saved {
                self.dialog = Some(Dialog {
                    title: "Overwrite original?".into(),
                    body: "An original backup already exists. Overwrite it with the fonts currently in use?".into(),
                    primary: "Overwrite".into(),
                    secondary: None,
                    on_primary: Action::SaveOriginal,
                    on_secondary: None,
                });
            } else if let Err(err) = fonts::save_original_backup(true) {
                self.fail(err);
            } else {
                self.refresh_backup();
                self.ok("Original fonts saved.");
            }
        }
        if restore {
            self.ask_restore_original();
        }
        if open {
            if let Err(err) = fonts::open_backup_folder() {
                self.fail(err);
            }
        }
    }

    fn snapshot_card(&mut self, ui: &mut Ui) {
        card_shell(ui, |ui| self.snapshot_card_contents(ui));
    }

    fn snapshot_card_contents(&mut self, ui: &mut Ui) {
        section_kicker(ui, "02", Color32::from_rgb(50, 80, 160), "SNAPSHOT");
        wordmark(ui, "Named snapshots", Color32::from_rgb(50, 80, 160));
        ui.label(RichText::new("Extra save points before trying a new look.").color(MUTED));
        ui.add_space(8.0);
        let label_w = ui.available_width();
        ui.add(text_field(&mut self.snapshot_label, "Label, e.g. before Consolas", label_w));
        if black_button(ui, "SAVE SNAPSHOT", 160.0).clicked() {
            let label = {
                let trimmed = self.snapshot_label.trim();
                if trimmed.is_empty() { None } else { Some(trimmed.to_owned()) }
            };
            match fonts::save_named_snapshot(label.as_deref()) {
                Ok(path) => {
                    self.snapshot_label.clear();
                    self.refresh_backup();
                    self.ok(format!("Saved {}", path.display()));
                }
                Err(err) => self.fail(err),
            }
        }
        ui.add_space(6.0);
        if self.snapshots.is_empty() {
            ui.label(RichText::new("No snapshots yet").color(MUTED));
        } else {
            let labels: Vec<String> = self
                .snapshots
                .iter()
                .map(|snap| snap.label.clone())
                .collect();
            let current = labels.get(self.snapshot_index).cloned().unwrap_or_default();
            let snap_w = ui.available_width();
            dropdown(ui, "snapshots", &current, snap_w, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                for (index, label) in labels.iter().enumerate() {
                    ui.selectable_value(&mut self.snapshot_index, index, label);
                }
            });
            if let Some(created) = self.snapshots.get(self.snapshot_index).and_then(|s| s.created_at.clone()) {
                ui.label(RichText::new(created).size(12.0).color(MUTED));
            }
            if outline_button(ui, "RESTORE SNAPSHOT", 180.0).clicked() {
                self.ask_restore_snapshot();
            }
        }
    }

    fn ask_restore_original(&mut self) {
        if self.admin {
            self.dialog = Some(Dialog {
                title: "Restore original fonts".into(),
                body: "Restore element fonts and the system UI mapping from the original backup?".into(),
                primary: "Restore all".into(),
                secondary: Some("Elements only".into()),
                on_primary: Action::RestoreOriginal { include_system: true },
                on_secondary: Some(Action::RestoreOriginal { include_system: false }),
            });
        } else {
            self.dialog = Some(Dialog {
                title: "Admin recommended".into(),
                body: "Restoring the system UI mapping needs Administrator rights. You can relaunch elevated, or restore only title bars, menus, and icons.".into(),
                primary: "Run as admin".into(),
                secondary: Some("Elements only".into()),
                on_primary: Action::Elevate,
                on_secondary: Some(Action::RestoreOriginal { include_system: false }),
            });
        }
    }

    fn ask_restore_snapshot(&mut self) {
        let Some(snap) = self.snapshots.get(self.snapshot_index) else {
            self.ok("Save a snapshot first.");
            return;
        };
        let path = snap.path.clone();
        let name = snap.label.clone();
        if self.admin {
            self.dialog = Some(Dialog {
                title: "Restore snapshot".into(),
                body: format!("Restore fonts from {name}?"),
                primary: "Restore all".into(),
                secondary: Some("Elements only".into()),
                on_primary: Action::RestoreSnapshot { path: path.clone(), include_system: true },
                on_secondary: Some(Action::RestoreSnapshot { path, include_system: false }),
            });
        } else {
            self.dialog = Some(Dialog {
                title: "Admin recommended".into(),
                body: format!("“{name}” may include a system UI mapping. Relaunch elevated to restore everything, or restore only element fonts."),
                primary: "Run as admin".into(),
                secondary: Some("Elements only".into()),
                on_primary: Action::Elevate,
                on_secondary: Some(Action::RestoreSnapshot { path, include_system: false }),
            });
        }
    }

    fn footer(&self, ui: &mut Ui, rect: Rect) {
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::new("footer"),
        ));
        painter.rect_filled(rect, 0.0, BG);
        painter.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, LINE));
        let ago = self.checked.elapsed().as_secs();
        let checked = if ago < 5 {
            "CHECKED JUST NOW".to_owned()
        } else if ago < 90 {
            format!("CHECKED {ago}S AGO")
        } else {
            format!("CHECKED {} MIN AGO", ago / 60)
        };
        let account = if self.admin { "ADMINISTRATOR" } else { "STANDARD USER" };
        let account_color = if self.admin { GREEN } else { AMBER };
        painter.text(
            rect.left_center() + vec2(16.0, 0.0),
            Align2::LEFT_CENTER,
            format!("{checked}   ·   USING WIN32"),
            FontId::proportional(11.0),
            MUTED,
        );
        painter.text(
            rect.right_center() + vec2(-16.0, 0.0),
            Align2::RIGHT_CENTER,
            account,
            FontId::proportional(11.0),
            account_color,
        );
    }

    fn dialog_ui(&mut self, ui: &mut Ui) {
        let screen = ui.max_rect();
        let shade = ui.interact(screen, Id::new("dialog_shade"), Sense::click());
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(40));
        let _ = shade;

        let size = vec2(420.0, 220.0);
        let rect = Rect::from_center_size(screen.center(), size);
        ui.painter().rect_filled(rect, 8.0, Color32::WHITE);
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, LINE), StrokeKind::Inside);

        let Some(dialog) = self.dialog.as_ref().and_then(Dialog::clone_fields) else {
            return;
        };
        let mut panel = ui.new_child(UiBuilder::new().max_rect(rect.shrink(18.0)));
        panel.label(RichText::new(&dialog.title).family(FontFamily::Name("bold".into())).size(18.0));
        panel.add_space(8.0);
        panel.label(RichText::new(&dialog.body).size(13.0).color(MUTED));
        panel.add_space(16.0);
        let mut choice = 0;
        panel.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if black_button(ui, &dialog.primary, 140.0).clicked() {
                choice = 1;
            }
            if let Some(secondary) = &dialog.secondary {
                if outline_button(ui, secondary, 150.0).clicked() {
                    choice = 2;
                }
            }
            if quiet(ui, "CANCEL").clicked() {
                choice = 3;
            }
        });
        match choice {
            1 => {
                self.dialog = None;
                self.run_action(dialog.on_primary);
            }
            2 => {
                if let Some(action) = dialog.on_secondary {
                    self.dialog = None;
                    self.run_action(action);
                }
            }
            3 => self.dialog = None,
            _ => {}
        }
    }
}

struct DialogFields {
    title: String,
    body: String,
    primary: String,
    secondary: Option<String>,
    on_primary: Action,
    on_secondary: Option<Action>,
}

impl Dialog {
    fn clone_fields(&self) -> Option<DialogFields> {
        Some(DialogFields {
            title: self.title.clone(),
            body: self.body.clone(),
            primary: self.primary.clone(),
            secondary: self.secondary.clone(),
            on_primary: match &self.on_primary {
                Action::Elevate => Action::Elevate,
                Action::ApplySystem(face) => Action::ApplySystem(face.clone()),
                Action::RestoreSystem => Action::RestoreSystem,
                Action::SaveOriginal => Action::SaveOriginal,
                Action::RestoreOriginal { include_system } => Action::RestoreOriginal { include_system: *include_system },
                Action::RestoreSnapshot { path, include_system } => Action::RestoreSnapshot {
                    path: path.clone(),
                    include_system: *include_system,
                },
                Action::RestartExplorer => Action::RestartExplorer,
            },
            on_secondary: self.on_secondary.as_ref().map(|action| match action {
                Action::Elevate => Action::Elevate,
                Action::ApplySystem(face) => Action::ApplySystem(face.clone()),
                Action::RestoreSystem => Action::RestoreSystem,
                Action::SaveOriginal => Action::SaveOriginal,
                Action::RestoreOriginal { include_system } => Action::RestoreOriginal { include_system: *include_system },
                Action::RestoreSnapshot { path, include_system } => Action::RestoreSnapshot {
                    path: path.clone(),
                    include_system: *include_system,
                },
                Action::RestartExplorer => Action::RestartExplorer,
            }),
        })
    }
}

fn elevate_dialog() -> Dialog {
    Dialog {
        title: "Administrator required".into(),
        body: "Changing the system UI font needs Administrator rights.".into(),
        primary: "Run as admin".into(),
        secondary: None,
        on_primary: Action::Elevate,
        on_secondary: None,
    }
}

fn font_combo(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    fonts: &[String],
    selected: &str,
    query: &mut String,
    width: f32,
) -> Option<String> {
    let mut chosen = None;
    let response = dropdown_button(ui, id, selected, width);
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(width.max(240.0))
        .show(|ui| {
            ui.set_min_width(width.max(240.0));
            let filter = ui.add(text_field(query, "Type to filter", width.max(220.0)));
            filter.request_focus();
            let needle = query.to_lowercase();
            let mut shown = 0;
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for font in fonts.iter().filter(|font| {
                    needle.is_empty() || font.to_lowercase().contains(&needle)
                }) {
                    shown += 1;
                    if ui.selectable_label(font == selected, font).clicked() {
                        chosen = Some(font.clone());
                        ui.close();
                    }
                }
                if shown == 0 {
                    ui.label(RichText::new("No matching fonts").color(MUTED));
                }
            });
        });
    chosen
}

#[derive(Clone, Copy)]
enum Chrome {
    Min,
    Max,
    Restore,
    Close,
}

fn chrome_at(ui: &mut Ui, rect: Rect, kind: Chrome) -> egui::Response {
    let id = Id::new((
        "chrome",
        match kind {
            Chrome::Min => "min",
            Chrome::Max => "max",
            Chrome::Restore => "restore",
            Chrome::Close => "close",
        },
    ));
    let response = ui.interact(rect, id, Sense::click());
    if response.hovered() {
        let fill = match kind {
            Chrome::Close => Color32::from_rgb(196, 43, 28),
            _ => Color32::from_rgb(232, 230, 224),
        };
        ui.painter().rect_filled(rect, 0.0, fill);
    }
    let color = if response.hovered() && matches!(kind, Chrome::Close) {
        Color32::WHITE
    } else {
        INK
    };
    let stroke = Stroke::new(1.4, color);
    let center = rect.center();
    let painter = ui.painter();
    match kind {
        Chrome::Min => {
            painter.line_segment([center - vec2(5.0, 0.0), center + vec2(5.0, 0.0)], stroke);
        }
        Chrome::Max => {
            painter.rect_stroke(
                Rect::from_center_size(center, vec2(10.0, 10.0)),
                0.0,
                stroke,
                StrokeKind::Inside,
            );
        }
        Chrome::Restore => {
            let back = Rect::from_min_size(center - vec2(2.0, 6.0), vec2(8.0, 8.0));
            let front = Rect::from_min_size(center - vec2(6.0, 2.0), vec2(8.0, 8.0));
            painter.rect_stroke(back, 0.0, stroke, StrokeKind::Inside);
            painter.rect_filled(front, 0.0, BG);
            painter.rect_stroke(front, 0.0, stroke, StrokeKind::Inside);
        }
        Chrome::Close => {
            painter.line_segment([center - vec2(4.5, 4.5), center + vec2(4.5, 4.5)], stroke);
            painter.line_segment([center - vec2(4.5, -4.5), center + vec2(4.5, -4.5)], stroke);
        }
    }
    response
}

fn pill(ui: &mut Ui, text: &str, active: bool) -> egui::Response {
    let rich = RichText::new(text).size(12.0).color(if active { Color32::WHITE } else { INK });
    let button = egui::Button::new(rich).corner_radius(4.0).min_size(vec2(0.0, 28.0));
    let response = ui.add(button);
    if active {
        ui.painter().rect_filled(response.rect, 4.0, BLACK);
        ui.painter().text(
            response.rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(12.0),
            Color32::WHITE,
        );
    }
    response
}

fn text_tab(ui: &mut Ui, text: &str, active: bool) -> egui::Response {
    let color = if active { INK } else { MUTED };
    let rich = RichText::new(text).size(12.0).color(color);
    ui.add(egui::Button::new(rich).frame(false).min_size(vec2(0.0, 28.0)))
}

fn chip(ui: &mut Ui, text: &str, active: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).size(12.0).color(INK))
        .fill(if active { Color32::WHITE } else { BG })
        .stroke(Stroke::new(1.0, if active { BLACK } else { LINE }))
        .corner_radius(4.0)
        .min_size(vec2(0.0, CONTROL_H));
    ui.add(button)
}

fn quiet(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.0).color(MUTED))
            .frame(false)
            .min_size(vec2(0.0, 28.0)),
    )
}

fn black_button(ui: &mut Ui, text: &str, width: f32) -> egui::Response {
    ui.add_sized(
        vec2(width, CONTROL_H),
        egui::Button::new(RichText::new(text).size(12.0).color(Color32::WHITE))
            .fill(BLACK)
            .stroke(Stroke::NONE)
            .corner_radius(4.0)
            .min_size(vec2(width, CONTROL_H)),
    )
}

fn outline_button(ui: &mut Ui, text: &str, width: f32) -> egui::Response {
    ui.add_sized(
        vec2(width, CONTROL_H),
        egui::Button::new(RichText::new(text).size(12.0).color(INK))
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(4.0)
            .min_size(vec2(width, CONTROL_H)),
    )
}

fn text_field<'a>(value: &'a mut String, hint: &'a str, width: f32) -> TextEdit<'a> {
    TextEdit::singleline(value)
        .hint_text(hint)
        .desired_width(width)
        .min_size(vec2(width, CONTROL_H))
        .vertical_align(Align::Center)
        .margin(egui::Margin::symmetric(10, 0))
}

fn dropdown(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    width: f32,
    close: egui::PopupCloseBehavior,
    add_contents: impl FnOnce(&mut Ui),
) {
    let response = dropdown_button(ui, salt, label, width);
    egui::Popup::menu(&response)
        .close_behavior(close)
        .width(width.max(140.0))
        .show(add_contents);
}

fn dropdown_button(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    width: f32,
) -> egui::Response {
    let widget_id = ui.make_persistent_id(salt);
    let (_, rect) = ui.allocate_space(vec2(width, CONTROL_H));
    let response = ui.interact(rect, widget_id, Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), widget_id.with("popup"));
    let fill = if response.hovered() {
        Color32::from_rgb(250, 249, 246)
    } else {
        Color32::WHITE
    };
    let stroke = if open || response.hovered() {
        Stroke::new(1.0, BLACK)
    } else {
        Stroke::new(1.0, LINE)
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    ui.painter().rect_stroke(rect, 4.0, stroke, StrokeKind::Inside);

    let text_rect = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.top()),
        pos2(rect.right() - 22.0, rect.bottom()),
    );
    let painter = ui.painter().with_clip_rect(text_rect);
    let galley = painter.layout_no_wrap(label.to_owned(), FontId::proportional(13.0), INK);
    painter.galley(
        pos2(text_rect.left(), text_rect.center().y - galley.size().y * 0.5),
        galley,
        INK,
    );
    let x = rect.right() - 14.0;
    let y = rect.center().y;
    let chevron = Stroke::new(1.4, MUTED);
    ui.painter().line_segment([pos2(x - 3.5, y - 1.5), pos2(x, y + 2.0)], chevron);
    ui.painter().line_segment([pos2(x + 3.5, y - 1.5), pos2(x, y + 2.0)], chevron);
    response
}

fn badge(ui: &mut Ui, index: usize, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
    ui.painter().rect_filled(rect, 3.0, accent);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("{index:02}"),
        FontId::proportional(11.0),
        Color32::WHITE,
    );
}

fn wordmark(ui: &mut Ui, label: &str, accent: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        match label.split_once(' ') {
            Some((first, rest)) => {
                ui.label(RichText::new(first).family(FontFamily::Name("bold".into())).size(22.0).color(accent));
                ui.label(RichText::new(rest).family(FontFamily::Name("bold".into())).size(22.0).color(INK));
            }
            None => {
                ui.label(RichText::new(label).family(FontFamily::Name("bold".into())).size(22.0).color(accent));
            }
        }
    });
}

fn pill_label(ui: &mut Ui, text: &str, ink: Color32, fill: Color32) {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::proportional(11.0),
        ink,
    );
    let size = galley.size() + vec2(16.0, 8.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 3.0, fill);
    ui.painter().galley(rect.min + vec2(8.0, 4.0), galley, ink);
}

fn section_kicker(ui: &mut Ui, index: &str, accent: Color32, tag: &str) {
    ui.horizontal(|ui| {
        badge(ui, index.parse().unwrap_or(1), accent);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(tag).size(11.0).color(MUTED));
        });
    });
    ui.add_space(8.0);
}

fn card_shell(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let response = Frame::new()
        .inner_margin(20)
        .stroke(Stroke::new(1.0, LINE))
        .show(ui, contents);
    let _ = response;
}

fn main() -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title("SysFont")
        .with_inner_size([1180.0, 780.0])
        .with_min_inner_size([960.0, 640.0])
        .with_decorations(false);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "SysFont",
        options,
        Box::new(|cc| Ok(Box::new(SysFontApp::new(cc)))),
    )
}
