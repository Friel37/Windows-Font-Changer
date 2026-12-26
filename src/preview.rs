//! Cached GDI text masks and approximate Windows chrome comparisons.

use std::collections::HashMap;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Frame, Margin, Painter, Pos2, Rect, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};

use crate::fonts;
use crate::theme::{bold_text, paint_icon, Icon, Palette};

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct MaskKey {
    face: String,
    text: String,
    px: i32,
    max_w: i32,
    max_h: i32,
}

#[derive(Clone)]
pub struct MaskTexture {
    pub texture: TextureHandle,
    pub size: Vec2,
}

pub type MaskCache = HashMap<MaskKey, Option<MaskTexture>>;

pub fn mask_texture(
    ctx: &egui::Context,
    cache: &mut MaskCache,
    face: &str,
    text: &str,
    px_logical: f32,
    max_w: f32,
    max_h: f32,
) -> Option<MaskTexture> {
    let ppp = ctx.pixels_per_point();
    let px = (px_logical * ppp).round().clamp(6.0, 400.0) as i32;
    let max_w_px = ((max_w * ppp).round() as i32).clamp(24, 2400);
    let max_h_px = ((max_h * ppp).round() as i32).clamp(8, 2400);
    let key = MaskKey {
        face: face.trim().to_ascii_lowercase(),
        text: text.to_owned(),
        px,
        max_w: max_w_px,
        max_h: max_h_px,
    };
    if let Some(entry) = cache.get(&key) {
        return entry.clone();
    }
    let entry = fonts::render_text_mask(face, text, px, max_w_px, max_h_px).map(|mask| {
        let image =
            egui::ColorImage::from_rgba_unmultiplied([mask.width, mask.height], &mask.rgba);
        let texture = ctx.load_texture(
            format!("mask-{}-{}", cache.len(), key.px),
            image,
            egui::TextureOptions::LINEAR,
        );
        MaskTexture {
            texture,
            size: vec2(mask.width as f32 / ppp, mask.height as f32 / ppp),
        }
    });
    cache.insert(key, entry.clone());
    entry
}

fn full_uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

fn paint_mask_image(painter: &Painter, texture: &MaskTexture, origin: Pos2, color: Color32) {
    painter.image(
        texture.texture.id(),
        Rect::from_min_size(origin, texture.size),
        full_uv(),
        color,
    );
}

fn px_for_pt(size_pt: f32) -> f32 {
    (size_pt * 96.0 / 72.0).max(6.0)
}

pub struct CardView<'a> {
    pub kicker: &'a str,
    pub setting: &'a str,
    pub face: &'a str,
    pub size_pt: f32,
    pub highlight: bool,
}

pub fn comparison_cards(
    ui: &mut Ui,
    key: &'static str,
    current: CardView<'_>,
    preview: CardView<'_>,
    p: Palette,
    cache: &mut MaskCache,
) {
    let width = ui.available_width();
    if width < 360.0 {
        comparison_card(ui, width, key, &current, false, p, cache);
        ui.add_space(8.0);
        comparison_card(ui, width, key, &preview, true, p, cache);
    } else {
        let card_w = ((width - 8.0) / 2.0).max(100.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            comparison_card(ui, card_w, key, &current, false, p, cache);
            comparison_card(ui, card_w, key, &preview, true, p, cache);
        });
    }
}

fn comparison_card(
    ui: &mut Ui,
    width: f32,
    key: &'static str,
    view: &CardView<'_>,
    is_preview: bool,
    p: Palette,
    cache: &mut MaskCache,
) {
    let highlighted = is_preview && view.highlight;
    let border = if highlighted {
        Stroke::new(1.5, p.accent)
    } else {
        Stroke::new(1.0, p.line)
    };
    Frame::new()
        .fill(p.card)
        .stroke(border)
        .corner_radius(8)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width((width - 2.0).max(80.0));
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                Frame::new()
                    .fill(if highlighted { p.tint } else { p.wash })
                    .inner_margin(Margin::symmetric(9, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                        ui.label(bold_text(
                            view.kicker,
                            10.0,
                            if highlighted { p.accent } else { p.muted },
                        ));
                        ui.add(egui::Label::new(bold_text(view.setting, 13.0, p.ink)).wrap());
                    });
                Frame::new()
                    .fill(p.wash)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            chrome_demo(ui, key, view.face, view.size_pt, p, cache);
                        });
                    });
            });
        });
}

fn paint_window_frame(painter: &Painter, rect: Rect, p: Palette) {
    painter.rect_filled(rect, 5.0, p.card);
    painter.rect_stroke(rect, 5.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
}

fn paint_titlebar(painter: &Painter, chrome: Rect, strip_h: f32, p: Palette) {
    painter.line_segment(
        [
            pos2(chrome.left() + 1.0, chrome.top() + strip_h),
            pos2(chrome.right() - 1.0, chrome.top() + strip_h),
        ],
        Stroke::new(1.0, p.line),
    );
}

fn paint_skeleton(painter: &Painter, area: Rect, p: Palette) {
    if area.height() < 12.0 {
        return;
    }
    let left = area.left() + 10.0;
    let top = area.top() + 8.0;
    let full = (area.width() - 20.0).max(10.0);
    painter.rect_filled(
        Rect::from_min_size(pos2(left, top), vec2(full * 0.68, 3.0)),
        1.5,
        p.line,
    );
    if area.height() >= 22.0 {
        painter.rect_filled(
            Rect::from_min_size(pos2(left, top + 9.0), vec2(full * 0.45, 3.0)),
            1.5,
            p.line,
        );
    }
}

fn chrome_demo(
    ui: &mut Ui,
    key: &'static str,
    face: &str,
    size_pt: f32,
    p: Palette,
    cache: &mut MaskCache,
) {
    let width = ui.available_width().max(60.0);
    let height = if key == "icon" { 94.0 } else { 104.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    let ctx = ui.ctx().clone();
    let painter = ui.painter().with_clip_rect(rect);
    let px = px_for_pt(size_pt);

    match key {
        "icon" => {
            paint_icon(
                &painter,
                pos2(rect.center().x, rect.top() + 27.0),
                30.0,
                Icon::Folder,
                p.accent,
            );
            let max_w = (rect.width() - 8.0).max(40.0);
            let max_h = (rect.height() - 42.0).max(18.0);
            if let Some(tex) =
                mask_texture(&ctx, cache, face, "Documents", px, max_w, max_h)
            {
                let origin = pos2(rect.center().x - tex.size.x * 0.5, rect.top() + 44.0);
                paint_mask_image(&painter, &tex, origin, p.ink);
            }
        }
        "menu" => {
            let panel_w = width.min(190.0).max(96.0);
            let panel = Rect::from_min_size(
                pos2(rect.left(), rect.top() + 2.0),
                vec2(panel_w, height - 4.0),
            );
            painter.rect_filled(panel, 6.0, p.card);
            painter.rect_stroke(panel, 6.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
            let line_h = (px * 1.35).max(18.0);
            let highlight_h = line_h.min((panel.height() - 8.0).max(4.0));
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(panel.left() + 4.0, panel.top() + 4.0),
                    vec2((panel.width() - 8.0).max(1.0), highlight_h),
                ),
                4.0,
                p.tint,
            );
            for (index, item) in ["Open", "Save as…", "Print"].iter().enumerate() {
                let y = panel.top() + 4.0 + index as f32 * line_h;
                if y >= panel.bottom() - 3.0 {
                    break;
                }
                let avail_h = (panel.bottom() - y).max(8.0);
                if let Some(tex) = mask_texture(
                    &ctx,
                    cache,
                    face,
                    item,
                    px,
                    (panel.width() - 20.0).max(20.0),
                    line_h.min(avail_h),
                ) {
                    let offset = ((line_h - tex.size.y).max(0.0) * 0.3).min((avail_h - tex.size.y).max(0.0));
                    paint_mask_image(
                        &painter,
                        &tex,
                        pos2(panel.left() + 10.0, y + offset),
                        p.ink,
                    );
                }
            }
        }
        "message" => {
            let chrome = Rect::from_min_size(
                pos2(rect.left(), rect.top() + 2.0),
                vec2(rect.width(), height - 4.0),
            );
            paint_window_frame(&painter, chrome, p);
            let strip_h = 24.0;
            paint_titlebar(&painter, chrome, strip_h, p);
            painter.text(
                pos2(chrome.left() + 8.0, chrome.top() + strip_h * 0.5),
                Align2::LEFT_CENTER,
                "Notepad",
                FontId::proportional(11.0),
                p.muted,
            );
            paint_icon(
                &painter,
                pos2(chrome.right() - 12.0, chrome.top() + strip_h * 0.5),
                9.0,
                Icon::Close,
                p.muted,
            );
            let body_top = chrome.top() + strip_h + 8.0;
            let max_w = (chrome.width() - 20.0).max(30.0);
            let max_h = (chrome.bottom() - body_top - 6.0).max(12.0);
            if let Some(tex) =
                mask_texture(&ctx, cache, face, "Save changes?", px, max_w, max_h)
            {
                paint_mask_image(
                    &painter,
                    &tex,
                    pos2(chrome.left() + 10.0, body_top),
                    p.ink,
                );
            }
        }
        "status" => {
            let chrome = Rect::from_min_size(
                pos2(rect.left(), rect.top() + 2.0),
                vec2(rect.width(), height - 4.0),
            );
            paint_window_frame(&painter, chrome, p);
            let strip_h = (px * 1.3 + 8.0)
                .clamp(22.0, 58.0)
                .min((chrome.height() - 24.0).max(22.0));
            let footer_top = chrome.bottom() - strip_h;
            let body = Rect::from_min_max(
                pos2(chrome.left(), chrome.top()),
                pos2(chrome.right(), footer_top),
            );
            paint_skeleton(&painter, body, p);
            let footer = Rect::from_min_max(
                pos2(chrome.left() + 1.0, footer_top),
                pos2(chrome.right() - 1.0, chrome.bottom() - 1.0),
            );
            painter.rect_filled(
                footer,
                egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 4,
                    se: 4,
                },
                p.card,
            );
            painter.line_segment(
                [
                    pos2(chrome.left(), footer_top),
                    pos2(chrome.right(), footer_top),
                ],
                Stroke::new(1.0, p.line),
            );
            if let Some(tex) = mask_texture(
                &ctx,
                cache,
                face,
                "3 items",
                px,
                (chrome.width() - 16.0).max(20.0),
                (strip_h - 2.0).max(8.0),
            ) {
                let y = footer_top + ((strip_h - tex.size.y) * 0.5).max(0.0);
                paint_mask_image(
                    &painter,
                    &tex,
                    pos2(chrome.left() + 8.0, y.min(footer_top + strip_h - tex.size.y.max(1.0)).max(footer_top + 1.0)),
                    p.ink,
                );
            }
        }
        "system" => {
            let chrome = Rect::from_min_size(
                pos2(rect.left(), rect.top() + 2.0),
                vec2(rect.width(), height - 4.0),
            );
            paint_window_frame(&painter, chrome, p);
            let strip_h = 24.0;
            paint_titlebar(&painter, chrome, strip_h, p);
            painter.text(
                pos2(chrome.left() + 8.0, chrome.top() + strip_h * 0.5),
                Align2::LEFT_CENTER,
                "File Explorer",
                FontId::proportional(11.0),
                p.muted,
            );
            paint_icon(
                &painter,
                pos2(chrome.right() - 12.0, chrome.top() + strip_h * 0.5),
                9.0,
                Icon::Close,
                p.muted,
            );
            let body_top = chrome.top() + strip_h;
            let body_h = (chrome.bottom() - body_top).max(10.0);
            let center_y = body_top + body_h * 0.5;
            paint_icon(
                &painter,
                pos2(chrome.left() + 19.0, center_y),
                14.0,
                Icon::Folder,
                p.accent,
            );
            let max_w = (chrome.width() - 44.0).max(20.0);
            let max_h = (body_h - 4.0).max(10.0);
            if let Some(tex) =
                mask_texture(&ctx, cache, face, "Documents", px, max_w, max_h)
            {
                let y = body_top + ((body_h - tex.size.y) * 0.5).max(0.0);
                paint_mask_image(
                    &painter,
                    &tex,
                    pos2(chrome.left() + 34.0, y),
                    p.ink,
                );
            }
        }
        _ => {
            let inset = if key == "sm_caption" { 14.0 } else { 0.0 };
            let chrome = Rect::from_min_size(
                pos2(rect.left() + inset, rect.top() + 2.0),
                vec2((rect.width() - inset * 2.0).max(60.0), height - 4.0),
            );
            paint_window_frame(&painter, chrome, p);
            let strip_h = (px * 1.3 + 8.0)
                .clamp(24.0, 64.0)
                .min((chrome.height() - 18.0).max(20.0));
            paint_titlebar(&painter, chrome, strip_h, p);
            paint_icon(
                &painter,
                pos2(chrome.right() - 12.0, chrome.top() + strip_h * 0.5),
                9.0,
                Icon::Close,
                p.muted,
            );
            let text = if key == "sm_caption" { "Tools" } else { "Notepad" };
            let max_w = (chrome.width() - 36.0).max(20.0);
            let max_h = (strip_h - 2.0).max(10.0);
            if let Some(tex) = mask_texture(&ctx, cache, face, text, px, max_w, max_h) {
                let y = (chrome.top() + (strip_h - tex.size.y) * 0.5)
                    .max(chrome.top() + 1.0);
                paint_mask_image(&painter, &tex, pos2(chrome.left() + 8.0, y), p.ink);
            }
            let body = Rect::from_min_max(
                pos2(chrome.left(), chrome.top() + strip_h),
                pos2(chrome.right(), chrome.bottom()),
            );
            paint_skeleton(&painter, body, p);
        }
    }
}
