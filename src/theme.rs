//! Theme tokens, custom-drawn controls, and vector icons for Windows Font Changer.

use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Label, Margin,
    Painter, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Theme, Ui, Vec2,
    WidgetInfo, WidgetType,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub card: Color32,
    pub wash: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub tint: Color32,
    pub focus: Color32,
    pub warn_ink: Color32,
    pub warn_bg: Color32,
    pub danger_ink: Color32,
    pub danger_bg: Color32,
    pub success_ink: Color32,
    pub success_bg: Color32,
}

pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Light => Palette {
            bg: Color32::from_rgb(247, 249, 252),
            ink: Color32::from_rgb(27, 35, 49),
            muted: Color32::from_rgb(84, 96, 115),
            card: Color32::from_rgb(255, 255, 255),
            wash: Color32::from_rgb(238, 241, 247),
            line: Color32::from_rgb(211, 218, 230),
            accent: Color32::from_rgb(35, 79, 170),
            accent_hover: Color32::from_rgb(27, 64, 143),
            on_accent: Color32::from_rgb(255, 255, 255),
            tint: Color32::from_rgb(232, 239, 255),
            focus: Color32::from_rgb(35, 79, 170),
            warn_ink: Color32::from_rgb(121, 65, 0),
            warn_bg: Color32::from_rgb(255, 242, 218),
            danger_ink: Color32::from_rgb(160, 35, 35),
            danger_bg: Color32::from_rgb(253, 235, 232),
            success_ink: Color32::from_rgb(28, 102, 62),
            success_bg: Color32::from_rgb(230, 244, 236),
        },
        Theme::Dark => Palette {
            bg: Color32::from_rgb(17, 21, 29),
            ink: Color32::from_rgb(238, 241, 248),
            muted: Color32::from_rgb(175, 185, 203),
            card: Color32::from_rgb(25, 31, 42),
            wash: Color32::from_rgb(36, 45, 59),
            line: Color32::from_rgb(61, 73, 92),
            accent: Color32::from_rgb(157, 184, 255),
            accent_hover: Color32::from_rgb(187, 204, 255),
            on_accent: Color32::from_rgb(21, 33, 68),
            tint: Color32::from_rgb(39, 54, 83),
            focus: Color32::from_rgb(157, 184, 255),
            warn_ink: Color32::from_rgb(255, 208, 134),
            warn_bg: Color32::from_rgb(59, 44, 24),
            danger_ink: Color32::from_rgb(255, 181, 175),
            danger_bg: Color32::from_rgb(68, 34, 36),
            success_ink: Color32::from_rgb(164, 230, 188),
            success_bg: Color32::from_rgb(25, 54, 40),
        },
    }
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

pub fn bold_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).family(bold_family()).size(size).color(color)
}

pub fn panel_frame(p: Palette) -> Frame {
    Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(10)
        .inner_margin(Margin::same(14))
}

pub fn install_styles(ctx: &egui::Context) {
    for theme in [Theme::Light, Theme::Dark] {
        ctx.set_style_of(theme, build_style(theme));
    }
}

fn build_style(theme: Theme) -> egui::Style {
    let p = palette(theme);
    let mut style = egui::Style::default();
    style.visuals = match theme {
        Theme::Light => egui::Visuals::light(),
        Theme::Dark => egui::Visuals::dark(),
    };
    style.text_styles = [
        (TextStyle::Heading, bold(22.0)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, bold(13.0)),
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace)),
    ]
    .into_iter()
    .collect();
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.interact_size = vec2(36.0, CONTROL_H_FALLBACK);
    style.spacing.scroll = egui::style::ScrollStyle::floating();

    let v = &mut style.visuals;
    v.override_text_color = Some(p.ink);
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.faint_bg_color = p.wash;
    v.extreme_bg_color = p.card;
    v.code_bg_color = p.wash;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.selection.bg_fill = p.tint;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.error_fg_color = p.danger_ink;
    v.warn_fg_color = p.warn_ink;

    for (widgets, fill, stroke_color, stroke_width, text) in [
        (&mut v.widgets.noninteractive, p.card, p.line, 1.0, p.ink),
        (&mut v.widgets.inactive, p.card, p.line, 1.0, p.ink),
        (&mut v.widgets.hovered, p.wash, p.accent, 1.0, p.ink),
        (&mut v.widgets.active, p.tint, p.focus, 2.0, p.ink),
        (&mut v.widgets.open, p.card, p.accent, 1.0, p.ink),
    ] {
        widgets.bg_fill = fill;
        widgets.weak_bg_fill = fill;
        widgets.bg_stroke = Stroke::new(stroke_width, stroke_color);
        widgets.fg_stroke = Stroke::new(1.0, text);
        widgets.corner_radius = CornerRadius::same(7);
    }
    style
}

const CONTROL_H_FALLBACK: f32 = 34.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Window,
    Palette,
    Menu,
    Message,
    Status,
    Folder,
    Shield,
    Backup,
    Chevron,
    Close,
}

pub fn paint_icon(
    painter: &Painter,
    center: Pos2,
    size: f32,
    icon: Icon,
    color: Color32,
) {
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    let s = |x: f32, y: f32| pos2(rect.left() + x * size, rect.top() + y * size);
    let stroke = Stroke::new((size * 0.085).clamp(1.2, 1.8), color);
    match icon {
        Icon::Window => {
            painter.rect_stroke(
                Rect::from_min_max(s(0.1, 0.16), s(0.9, 0.84)),
                2.0,
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([s(0.1, 0.38), s(0.9, 0.38)], stroke);
            painter.line_segment([s(0.26, 0.27), s(0.4, 0.27)], stroke);
            painter.line_segment([s(0.26, 0.59), s(0.7, 0.59)], stroke);
            painter.line_segment([s(0.26, 0.73), s(0.52, 0.73)], stroke);
        }
        Icon::Palette => {
            painter.rect_stroke(
                Rect::from_min_max(s(0.2, 0.24), s(0.84, 0.82)),
                2.0,
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([s(0.2, 0.44), s(0.84, 0.44)], stroke);
            painter.line_segment([s(0.4, 0.12), s(0.66, 0.12)], stroke);
            painter.line_segment([s(0.34, 0.6), s(0.66, 0.6)], stroke);
        }
        Icon::Menu => {
            painter.line_segment([s(0.14, 0.22), s(0.86, 0.22)], stroke);
            painter.line_segment([s(0.14, 0.5), s(0.86, 0.5)], stroke);
            painter.line_segment([s(0.14, 0.78), s(0.68, 0.78)], stroke);
        }
        Icon::Message => {
            painter.rect_stroke(
                Rect::from_min_max(s(0.1, 0.14), s(0.9, 0.68)),
                2.0,
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([s(0.25, 0.68), s(0.25, 0.86)], stroke);
            painter.line_segment([s(0.25, 0.86), s(0.45, 0.68)], stroke);
            painter.line_segment([s(0.25, 0.33), s(0.74, 0.33)], stroke);
            painter.line_segment([s(0.25, 0.49), s(0.58, 0.49)], stroke);
        }
        Icon::Status => {
            painter.rect_stroke(
                Rect::from_min_max(s(0.1, 0.14), s(0.9, 0.86)),
                2.0,
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([s(0.1, 0.65), s(0.9, 0.65)], stroke);
            painter.line_segment([s(0.26, 0.76), s(0.52, 0.76)], stroke);
            painter.line_segment([s(0.26, 0.38), s(0.68, 0.38)], stroke);
        }
        Icon::Folder => {
            let pts = [
                s(0.08, 0.3),
                s(0.08, 0.82),
                s(0.92, 0.82),
                s(0.92, 0.36),
                s(0.48, 0.36),
                s(0.4, 0.26),
                s(0.08, 0.26),
            ];
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
            painter.line_segment([s(0.08, 0.3), s(0.08, 0.26)], stroke);
        }
        Icon::Shield => {
            let pts = [
                s(0.5, 0.08),
                s(0.84, 0.2),
                s(0.84, 0.5),
                s(0.78, 0.68),
                s(0.64, 0.82),
                s(0.5, 0.9),
                s(0.36, 0.82),
                s(0.22, 0.68),
                s(0.16, 0.5),
                s(0.16, 0.2),
                s(0.5, 0.08),
            ];
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
            painter.line_segment([s(0.33, 0.5), s(0.45, 0.62)], stroke);
            painter.line_segment([s(0.45, 0.62), s(0.68, 0.37)], stroke);
        }
        Icon::Backup => {
            painter.circle_stroke(rect.center(), size * 0.3, stroke);
            painter.line_segment([s(0.68, 0.18), s(0.78, 0.3)], stroke);
            painter.line_segment([s(0.78, 0.3), s(0.64, 0.34)], stroke);
            painter.line_segment([s(0.5, 0.32), s(0.5, 0.52)], stroke);
            painter.line_segment([s(0.5, 0.52), s(0.63, 0.59)], stroke);
        }
        Icon::Chevron => {
            painter.line_segment([s(0.22, 0.38), s(0.5, 0.64)], stroke);
            painter.line_segment([s(0.5, 0.64), s(0.78, 0.38)], stroke);
        }
        Icon::Close => {
            painter.line_segment([s(0.22, 0.22), s(0.78, 0.78)], stroke);
            painter.line_segment([s(0.78, 0.22), s(0.22, 0.78)], stroke);
        }
    }
}

fn focus_ring(painter: &Painter, rect: Rect, p: Palette) {
    painter.rect_stroke(
        rect.expand(3.0),
        9.0,
        Stroke::new(2.0, p.focus),
        StrokeKind::Inside,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Ghost,
}

pub fn button_size(ui: &Ui, text: &str, kind: BtnKind) -> Vec2 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), bold(13.0), Color32::WHITE);
    let pad_x = if kind == BtnKind::Ghost { 9.0 } else { 12.0 };
    vec2(galley.size().x.ceil() + pad_x * 2.0, CONTROL_H_FALLBACK)
}

pub fn button(ui: &mut Ui, text: &str, kind: BtnKind, enabled: bool) -> Response {
    let p = palette(ui.ctx().theme());
    let size = button_size(ui, text, kind);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let focused = enabled && response.has_focus();

    let (fill, border, text_color) = match kind {
        BtnKind::Primary if enabled => (
            if pressed {
                p.accent
            } else if hovered {
                p.accent_hover
            } else {
                p.accent
            },
            None,
            p.on_accent,
        ),
        BtnKind::Primary => (p.wash, Some(Stroke::new(1.0, p.line)), p.muted),
        BtnKind::Secondary if enabled => (
            if pressed {
                p.tint
            } else if hovered {
                p.wash
            } else {
                p.card
            },
            Some(Stroke::new(1.0, if hovered { p.accent } else { p.line })),
            p.ink,
        ),
        BtnKind::Secondary => (p.card, Some(Stroke::new(1.0, p.line)), p.muted),
        BtnKind::Ghost if enabled => (
            if pressed {
                p.tint
            } else if hovered {
                p.wash
            } else {
                Color32::TRANSPARENT
            },
            None,
            p.ink,
        ),
        BtnKind::Ghost => (Color32::TRANSPARENT, None, p.muted),
    };

    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, 7.0, fill);
    }
    if let Some(stroke) = border {
        painter.rect_stroke(rect, 7.0, stroke, StrokeKind::Inside);
    }
    if focused {
        focus_ring(painter, rect, p);
    }
    let galley = painter.layout_no_wrap(text.to_owned(), bold(13.0), text_color);
    painter.galley(
        rect.center() - galley.size() * 0.5,
        galley,
        text_color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, text));
    response
}

pub fn nav_tab(ui: &mut Ui, icon: Icon, label: &str, active: bool) -> Response {
    let p = palette(ui.ctx().theme());
    let galley_width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), bold(13.0), Color32::WHITE)
        .size()
        .x;
    let size = vec2((16.0 + 16.0 + 7.0 + galley_width + 16.0).ceil(), 36.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    let focused = response.has_focus();
    let fill = if active {
        p.tint
    } else if hovered {
        p.wash
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, 7.0, fill);
    }
    if focused {
        focus_ring(painter, rect, p);
    }
    let color = if active { p.accent } else { p.ink };
    paint_icon(
        painter,
        pos2(rect.left() + 24.0, rect.center().y),
        16.0,
        icon,
        color,
    );
    let galley = painter.layout_no_wrap(label.to_owned(), bold(13.0), color);
    painter.galley(
        pos2(
            rect.left() + 16.0 + 16.0 + 7.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, active, label));
    response
}

pub fn select_button(
    ui: &mut Ui,
    label: &str,
    width: f32,
    enabled: bool,
    p: Palette,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, CONTROL_H_FALLBACK), sense);
    let hovered = enabled && response.hovered();
    let focused = enabled && response.has_focus();
    let fill = if hovered { p.wash } else { p.card };
    let border = if hovered { p.accent } else { p.line };
    let text_color = if enabled { p.ink } else { p.muted };
    let painter = ui.painter();
    painter.rect_filled(rect, 7.0, fill);
    painter.rect_stroke(rect, 7.0, Stroke::new(1.0, border), StrokeKind::Inside);
    if focused {
        focus_ring(painter, rect, p);
    }
    let text_rect = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.top()),
        pos2(rect.right() - 26.0, rect.bottom()),
    );
    let clipped = painter.with_clip_rect(text_rect);
    let galley = clipped.layout_no_wrap(label.to_owned(), FontId::proportional(13.0), text_color);
    clipped.galley(
        pos2(
            text_rect.left(),
            text_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );
    paint_icon(
        painter,
        pos2(rect.right() - 16.0, rect.center().y),
        13.0,
        Icon::Chevron,
        p.muted,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, enabled, label));
    response
}

pub fn list_option(ui: &mut Ui, label: &str, selected: bool, p: Palette) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let hovered = response.hovered();
    let focused = response.has_focus();
    let fill = if selected {
        p.tint
    } else if hovered {
        p.wash
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, 6.0, fill);
    }
    if focused {
        painter.rect_stroke(rect, 6.0, Stroke::new(2.0, p.focus), StrokeKind::Inside);
    }
    let color = if selected { p.accent } else { p.ink };
    let clipped = painter.with_clip_rect(rect.shrink2(vec2(8.0, 0.0)));
    let galley = clipped.layout_no_wrap(label.to_owned(), FontId::proportional(13.0), color);
    clipped.galley(
        pos2(
            rect.left() + 8.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, label));
    response
}

pub fn radio_option(
    ui: &mut Ui,
    title: &str,
    detail: Option<&str>,
    selected: bool,
    p: Palette,
) -> Response {
    let width = ui.available_width();
    let text_x = 26.0;
    let wrap_w = (width - text_x - 8.0).max(80.0);
    let title_color = if selected { p.accent } else { p.ink };
    let title_galley = ui.painter().layout(
        title.to_owned(),
        bold(13.5),
        title_color,
        wrap_w,
    );
    let detail_galley = detail.map(|text| {
        ui.painter()
            .layout(text.to_owned(), FontId::proportional(11.5), p.muted, wrap_w)
    });
    let detail_h = detail_galley
        .as_ref()
        .map_or(0.0, |g| g.size().y + 2.0);
    let content_h = title_galley.size().y + detail_h;
    let height = (content_h + 14.0).max(36.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hovered = response.hovered();
    let focused = response.has_focus();
    let fill = if selected {
        p.tint
    } else if hovered {
        p.wash
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, 7.0, fill);
    }
    if focused {
        painter.rect_stroke(rect, 7.0, Stroke::new(2.0, p.focus), StrokeKind::Inside);
    }
    let center_y = if detail.is_some() {
        rect.top() + 15.0
    } else {
        rect.center().y
    };
    let circle = pos2(rect.left() + 12.0, center_y);
    let ring = if selected { p.accent } else { p.muted };
    painter.circle_stroke(circle, 6.5, Stroke::new(1.5, ring));
    if selected {
        painter.circle_filled(circle, 3.2, p.accent);
    }
    let title_y = rect.top() + 7.0;
    let title_h = title_galley.size().y;
    painter.galley(pos2(rect.left() + text_x, title_y), title_galley, title_color);
    if let Some(galley) = detail_galley {
        painter.galley(
            pos2(rect.left() + text_x, title_y + title_h + 2.0),
            galley,
            p.muted,
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, title));
    response
}

pub fn badge(ui: &mut Ui, text: &str, ink: Color32, fill: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), bold(10.5), ink);
    let size = galley.size() + vec2(12.0, 5.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 4.0, fill);
    ui.painter()
        .galley(pos2(rect.left() + 6.0, rect.center().y - galley.size().y * 0.5), galley, ink);
}

pub fn paragraph(ui: &mut Ui, text: impl Into<String>, size: f32, color: Color32) {
    ui.add(Label::new(RichText::new(text).size(size).color(color)).wrap());
}

pub fn list_item_simple(
    ui: &mut Ui,
    width: f32,
    label: &str,
    icon: Option<Icon>,
    highlighted: bool,
    p: Palette,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
    let hovered = response.hovered();
    let focused = response.has_focus();
    let fill = if highlighted {
        p.tint
    } else if hovered {
        p.wash
    } else {
        Color32::TRANSPARENT
    };
    let color = if highlighted { p.accent } else { p.ink };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, 7.0, fill);
    }
    if focused {
        painter.rect_stroke(rect, 7.0, Stroke::new(2.0, p.focus), StrokeKind::Inside);
    }
    let mut text_x = rect.left() + 10.0;
    if let Some(icon) = icon {
        paint_icon(painter, pos2(rect.left() + 18.0, rect.center().y), 15.0, icon, color);
        text_x = rect.left() + 34.0;
    }
    let clipped = painter.with_clip_rect(Rect::from_min_max(
        pos2(text_x, rect.top()),
        pos2(rect.right() - 8.0, rect.bottom()),
    ));
    let galley = clipped.layout_no_wrap(label.to_owned(), bold(13.0), color);
    clipped.galley(
        pos2(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    response
}
