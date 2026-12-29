//! Clipboard cards: measurement and custom painting for every item kind.

use edge_drop_core::code_detect::detect_code;
use edge_drop_core::color::parse_color;
use edge_drop_core::file_kind::{self, FileKind};
use edge_drop_core::format::{basename, format_bytes, relative_time};
use edge_drop_core::ids::now_ms;
use edge_drop_core::model::{ClipboardItem, DragRequest, ItemData};
use edge_drop_core::settings::UiStyle;
use edge_drop_core::url_preview;
use egui::{
    Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui,
    Vec2,
};

use crate::app::App;
use crate::icons::{self, Icon};
use crate::theme::{self, Theme};
use crate::widgets::{self, BtnKind, ButtonSpec};
use edge_drop_platform::PlatformApi;

const PAD_X: f32 = 14.0;
const PAD_TOP: f32 = 12.0;
const PAD_BOTTOM: f32 = 10.0;
const FOOTER_H: f32 = 16.0;
const FOOTER_GAP: f32 = 7.0;
const NOTE_H: f32 = 17.0;
const NOTE_GAP: f32 = 5.0;
const SUB_ROW_H: f32 = 40.0;
const SUB_ROW_GAP: f32 = 4.0;

fn is_compact(app: &App) -> bool {
    app.settings.ui_style == UiStyle::Compact
}

fn pad_top(app: &App) -> f32 {
    if is_compact(app) {
        9.0
    } else {
        PAD_TOP
    }
}

fn pad_bottom(app: &App) -> f32 {
    if is_compact(app) {
        8.0
    } else {
        PAD_BOTTOM
    }
}

fn preview_font(app: &App) -> egui::FontId {
    if is_compact(app) {
        app.theme.ui(12.0)
    } else {
        app.theme.ui(13.5)
    }
}

fn preview_rows(app: &App) -> usize {
    if is_compact(app) {
        2
    } else {
        3
    }
}

fn image_height(app: &App) -> f32 {
    if is_compact(app) {
        96.0
    } else {
        142.0
    }
}

pub fn is_bundle(item: &ClipboardItem) -> bool {
    match &item.data {
        ItemData::ImageCollection { images } => images.len() > 1,
        ItemData::Files { paths, .. } => paths.len() > 1,
        _ => false,
    }
}

pub fn text_preview_of(item: &ClipboardItem) -> Option<&str> {
    match &item.data {
        ItemData::Text {
            text,
            preview_text,
            has_full_payload,
            ..
        } => Some(if *has_full_payload {
            preview_text.as_deref().unwrap_or(text)
        } else {
            text
        }),
        _ => None,
    }
}

struct LinkParts {
    top: String,
    body: String,
    link: Option<String>,
    domain: String,
}

fn link_parts(text: &str, link_title: Option<&str>) -> LinkParts {
    let info = url_preview::parse_url_preview(text.trim());
    let top = if let Some(sub) = info.subtitle.as_deref().filter(|s| !s.is_empty()) {
        format!("{} · {}", info.service_name, sub)
    } else {
        info.service_name.clone()
    };
    let link = if info.display_url.is_empty() {
        text.trim().to_string()
    } else {
        info.display_url.clone()
    };
    let candidate = link_title
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            info.title
                .clone()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();
    let lower = candidate.to_lowercase();
    let has_title = !candidate.is_empty()
        && lower != link.to_lowercase()
        && lower != info.domain.to_lowercase()
        && lower != info.service_name.to_lowercase();
    if has_title {
        LinkParts {
            top,
            body: candidate,
            link: Some(link),
            domain: info.domain,
        }
    } else {
        LinkParts {
            top,
            body: link,
            link: None,
            domain: info.domain,
        }
    }
}

fn color_of(item: &ClipboardItem) -> Option<edge_drop_core::color::ColorInfo> {
    match &item.data {
        ItemData::Text { text, is_color, .. } => {
            let parsed = parse_color(text);
            if parsed.is_some() || *is_color {
                parsed
            } else {
                None
            }
        }
        _ => None,
    }
}

fn code_of(item: &ClipboardItem) -> Option<edge_drop_core::code_detect::CodeDetectionResult> {
    match &item.data {
        ItemData::Text {
            text,
            is_url,
            is_color,
            ..
        } => {
            if *is_url || *is_color || parse_color(text).is_some() {
                return None;
            }
            let detected = detect_code(text);
            if detected.is_code {
                Some(detected)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn code_line_height(theme: &Theme, compact: bool) -> f32 {
    theme.mono(if compact { 10.5 } else { 11.5 }).size * 1.5
}

fn sub_rows_height(app: &App, item: &ClipboardItem) -> f32 {
    if app.expanded.as_deref() != Some(item.id.as_str()) {
        return 0.0;
    }
    let count = match &item.data {
        ItemData::ImageCollection { images } => images.len(),
        ItemData::Files { paths, .. } => paths.len(),
        _ => return 0.0,
    };
    if count == 0 {
        return 0.0;
    }
    6.0 + count as f32 * (SUB_ROW_H + SUB_ROW_GAP)
}

pub fn measure_card(app: &App, ui: &Ui, item: &ClipboardItem, width: f32) -> f32 {
    let theme = app.theme;
    let compact = is_compact(app);
    let inner_w = (width - PAD_X * 2.0).max(40.0);
    let mut h = pad_top(app) + pad_bottom(app) + FOOTER_H + FOOTER_GAP;
    if item.note.is_some() {
        h += NOTE_H + NOTE_GAP;
    }
    match &item.data {
        ItemData::Text {
            text,
            is_url,
            is_color,
            link_title,
            ..
        } => {
            if *is_url {
                let parts = link_parts(text, link_title.as_deref());
                let top_h = 14.0;
                let body_g = theme::layout(
                    ui,
                    &parts.body,
                    theme.semi(if compact { 12.0 } else { 13.0 }),
                    theme::TEXT,
                    inner_w,
                    2,
                );
                let link_h = if parts.link.is_some() {
                    2.0 + 14.0
                } else {
                    0.0
                };
                h += top_h + 3.0 + body_g.size().y + link_h;
            } else if *is_color || parse_color(text).is_some() {
                h += 40.0;
            } else if detect_code(text).is_code {
                let lines = text.lines().count().clamp(1, 5) as f32;
                h += lines * code_line_height(&theme, compact) + 20.0;
            } else {
                let preview = text_preview_of(item).unwrap_or(text);
                let g = theme::layout(
                    ui,
                    preview,
                    preview_font(app),
                    theme::TEXT_2,
                    inner_w,
                    preview_rows(app),
                );
                h += g.size().y;
            }
        }
        ItemData::Image { .. } => {
            h += image_height(app);
        }
        ItemData::ImageCollection { .. } => {
            h += image_height(app);
        }
        ItemData::Files { paths, .. } => {
            if paths.len() <= 1 {
                h += 104.0;
            } else {
                let rows = if paths.len() <= 2 { 1.0 } else { 2.0 };
                h += rows * 70.0 + 6.0;
            }
        }
    }
    h += sub_rows_height(app, item);
    h.ceil()
}

/* ------------------------------ paint helpers ----------------------------- */

fn meta_badge(
    ui: &Ui,
    painter: &egui::Painter,
    pos: Pos2,
    label: &str,
    fg: Color32,
    bg: Color32,
    theme: &Theme,
) -> f32 {
    let galley = theme::layout_single(ui, label, theme.semi(9.5), fg, 120.0);
    let width = galley.size().x + 12.0;
    let rect = Rect::from_min_size(pos, Vec2::new(width, 16.0));
    theme::fill(painter, rect, 5.0, bg);
    painter.galley(
        Pos2::new(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        fg,
    );
    width
}

fn fit_rect(bounds: Rect, aspect: f32) -> Rect {
    let aspect = if aspect.is_finite() && aspect > 0.01 {
        aspect
    } else {
        1.0
    };
    let bw = bounds.width();
    let bh = bounds.height();
    let (w, h) = if bw / bh > aspect {
        (bh * aspect, bh)
    } else {
        (bw, bw / aspect)
    };
    Rect::from_center_size(bounds.center(), Vec2::new(w, h))
}

fn paint_image_fit(painter: &egui::Painter, tex: &TextureHandle, bounds: Rect, radius: f32) {
    let size = tex.resolution_vec2();
    let aspect = size.x / size.y.max(1.0);
    let target = fit_rect(bounds, aspect);
    theme::fill(painter, bounds, radius, Color32::from_rgb(12, 12, 15));
    let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
    painter.image(tex.id(), target, uv, Color32::WHITE);
}

fn paint_image_cover(painter: &egui::Painter, tex: &TextureHandle, bounds: Rect, radius: f32) {
    let size = tex.resolution_vec2();
    let aspect = size.x / size.y.max(1.0);
    let target_aspect = bounds.width() / bounds.height().max(1.0);
    let (u0, v0, u1, v1) = if aspect > target_aspect {
        let frac = target_aspect / aspect;
        let inset = (1.0 - frac) / 2.0;
        (inset, 0.0, 1.0 - inset, 1.0)
    } else {
        let frac = aspect / target_aspect;
        let inset = (1.0 - frac) / 2.0;
        (0.0, inset, 1.0, 1.0 - inset)
    };
    theme::fill(painter, bounds, radius, Color32::from_rgb(12, 12, 15));
    let uv = Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u1, v1));
    painter.image(tex.id(), bounds, uv, Color32::WHITE);
}

fn paint_placeholder(painter: &egui::Painter, bounds: Rect, radius: f32, icon: Icon) {
    theme::fill(painter, bounds, radius, Color32::from_rgb(15, 15, 18));
    theme::outline(painter, bounds, radius, theme::HAIRLINE, 1.0);
    icons::draw(
        painter,
        icon,
        Rect::from_center_size(bounds.center(), Vec2::splat(22.0)),
        theme::TEXT_3,
        1.6,
    );
}

fn draw_file_tile(
    ui: &Ui,
    painter: &egui::Painter,
    rect: Rect,
    path: &str,
    is_dir: bool,
    theme: &Theme,
) {
    let kind = file_kind::file_kind_of(path, is_dir);
    let rgb = kind.color();
    let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    let bg = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 36);
    theme::fill(painter, rect, 10.0, bg);
    theme::outline(painter, rect, 10.0, theme::alpha(color, 90), 1.0);
    match kind {
        FileKind::Folder => {
            icons::draw(
                painter,
                Icon::Folder,
                Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.5)),
                color,
                1.7,
            );
        }
        FileKind::Image => {
            icons::draw(
                painter,
                Icon::Image,
                Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.5)),
                color,
                1.7,
            );
        }
        FileKind::Audio | FileKind::Video => {
            icons::draw(
                painter,
                Icon::Play,
                Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.4)),
                color,
                1.6,
            );
        }
        _ => {
            let ext = file_kind::ext_of(path);
            let label = if ext.is_empty() {
                "FILE".to_string()
            } else {
                ext.to_uppercase().chars().take(4).collect()
            };
            let galley = theme::layout_single(
                ui,
                &label,
                theme.bold((rect.width() * 0.24).clamp(8.0, 13.0)),
                color,
                rect.width() - 4.0,
            );
            painter.galley(
                Pos2::new(
                    rect.center().x - galley.size().x / 2.0,
                    rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                color,
            );
        }
    }
}

fn file_entry_for(item: &ClipboardItem, index: usize) -> Option<&edge_drop_core::model::FileEntry> {
    match &item.data {
        ItemData::Files { entries, .. } => entries.get(index),
        _ => None,
    }
}

fn is_dir_entry(item: &ClipboardItem, index: usize, path: &str) -> bool {
    if let Some(entry) = file_entry_for(item, index) {
        if let Some(dir) = entry.is_directory {
            return dir;
        }
    }
    std::path::Path::new(path).is_dir()
}

fn entry_size(item: &ClipboardItem, index: usize, path: &str) -> u64 {
    if let Some(entry) = file_entry_for(item, index) {
        if entry.size > 0 {
            return entry.size;
        }
    }
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/* --------------------------------- footer -------------------------------- */

struct FooterInfo {
    badge: String,
    detail: String,
    badge_color: Option<Color32>,
}

fn footer_info(app: &App, item: &ClipboardItem) -> FooterInfo {
    let lang = &app.lang;
    match &item.data {
        ItemData::Text {
            text,
            is_url,
            is_color: _,
            link_title,
            ..
        } => {
            if *is_url {
                let parts = link_parts(text, link_title.as_deref());
                FooterInfo {
                    badge: app.t("badge.links"),
                    detail: parts.domain,
                    badge_color: Some(theme::ACCENT_LIGHT),
                }
            } else if let Some(color) = color_of(item) {
                FooterInfo {
                    badge: app.t("badge.color"),
                    detail: color.secondary_text,
                    badge_color: Some(theme::TEXT_2),
                }
            } else if let Some(code) = code_of(item) {
                FooterInfo {
                    badge: app.t("badge.code"),
                    detail: code.display_name,
                    badge_color: Some(Color32::from_rgb(129, 140, 248)),
                }
            } else {
                let chars = text.chars().count();
                let _ = chars;
                FooterInfo {
                    badge: app.t("badge.text"),
                    detail: String::new(),
                    badge_color: None,
                }
            }
        }
        ItemData::Image {
            width,
            height,
            bytes,
            ..
        } => FooterInfo {
            badge: app.t("badge.image"),
            detail: format!("{} × {} · {}", width, height, format_bytes(*bytes, lang)),
            badge_color: Some(Color32::from_rgb(6, 182, 212)),
        },
        ItemData::ImageCollection { images } => {
            let count = images.len() as i64;
            FooterInfo {
                badge: app.t("badge.image"),
                detail: app.t_plural("count.images", count, &[]),
                badge_color: Some(Color32::from_rgb(6, 182, 212)),
            }
        }
        ItemData::Files { paths, .. } => {
            if paths.len() == 1 {
                let path = &paths[0];
                let is_dir = is_dir_entry(item, 0, path);
                let kind = file_kind::file_kind_of(path, is_dir);
                let rgb = kind.color();
                let size = entry_size(item, 0, path);
                FooterInfo {
                    badge: app.t(kind.badge_key()),
                    detail: if is_dir {
                        String::new()
                    } else {
                        format_bytes(size, lang)
                    },
                    badge_color: Some(Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
                }
            } else {
                let count = paths.len() as i64;
                FooterInfo {
                    badge: app.t("badge.folder"),
                    detail: app.t_plural("count.files", count, &[]),
                    badge_color: Some(Color32::from_rgb(251, 191, 36)),
                }
            }
        }
    }
}

fn paint_footer(
    app: &App,
    ui: &Ui,
    painter: &egui::Painter,
    item: &ClipboardItem,
    x: f32,
    y: f32,
    width: f32,
) {
    let theme = app.theme;
    let now = now_ms();
    let time_text = relative_time(item.captured_at, now, &app.lang);
    let time_galley = theme::layout_single(ui, &time_text, theme.ui(10.5), theme::TEXT_4, 92.0);
    let time_x = x + width - time_galley.size().x;
    painter.galley(
        Pos2::new(time_x, y + (FOOTER_H - time_galley.size().y) / 2.0),
        time_galley.clone(),
        theme::TEXT_4,
    );
    let info = footer_info(app, item);
    let badge_fg = info.badge_color.unwrap_or(theme::TEXT_2);
    let badge_w = meta_badge(
        ui,
        painter,
        Pos2::new(x, y),
        &info.badge,
        badge_fg,
        Color32::from_rgb(31, 31, 35),
        &theme,
    );
    let mut detail = info.detail;
    if item.hit_count > 1 {
        if !detail.is_empty() {
            detail.push_str(" · ");
        }
        detail.push('×');
        detail.push_str(&item.hit_count.to_string());
    }
    let copied = app
        .copied_flash
        .as_ref()
        .is_some_and(|(id, at)| id == &item.id && now - *at < 900);
    if copied {
        detail = if detail.is_empty() {
            app.t("item.copied")
        } else {
            format!("{} · {}", detail, app.t("item.copied"))
        };
    }
    let detail_x = x + badge_w + 6.0;
    let max_w = (time_x - 8.0 - detail_x).max(0.0);
    if max_w > 12.0 && !detail.is_empty() {
        let fg = if copied {
            theme::SUCCESS
        } else {
            theme::TEXT_3
        };
        let galley = theme::layout_single(ui, &detail, theme.ui(10.5), fg, max_w);
        painter.galley(
            Pos2::new(detail_x, y + (FOOTER_H - galley.size().y) / 2.0),
            galley,
            fg,
        );
    }
}

fn paint_note(
    app: &App,
    ui: &Ui,
    painter: &egui::Painter,
    note: &str,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let theme = app.theme;
    icons::draw(
        painter,
        Icon::Pencil,
        Rect::from_center_size(Pos2::new(x + 6.0, y + 9.0), Vec2::splat(11.0)),
        theme::ACCENT_LIGHT,
        1.5,
    );
    let galley = theme::layout_single(
        ui,
        note,
        theme.semi(11.5),
        theme::ACCENT_LIGHT,
        width - 16.0,
    );
    painter.galley(
        Pos2::new(x + 15.0, y + 9.0 - galley.size().y / 2.0),
        galley,
        theme::ACCENT_LIGHT,
    );
    NOTE_H + NOTE_GAP
}

/* --------------------------------- drawing -------------------------------- */

pub fn draw_card(app: &mut App, ui: &mut Ui, item: &ClipboardItem, rect: Rect) {
    let theme = app.theme;
    let compact = is_compact(app);
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let width = rect.width();
    let inner_x = rect.left() + PAD_X;
    let inner_w = width - PAD_X * 2.0;
    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        app.hovered_item = Some(item.id.clone());
    }
    let previewing = app.preview_id.as_deref() == Some(item.id.as_str());
    let menu_target = app.menu.as_ref().map(|m| m.item_id.as_str()) == Some(item.id.as_str());
    let show_actions = hovered || previewing || menu_target;
    let expanded = app.expanded.as_deref() == Some(item.id.as_str());

    // Card background.
    let bg = if hovered || previewing {
        theme::BG_CARD_HOVER
    } else if item.pinned {
        theme::BG_CARD_PINNED
    } else {
        theme::BG_CARD
    };
    painter.rect(
        rect,
        CornerRadius::same(16),
        bg,
        Stroke::new(
            1.0,
            if hovered || previewing {
                theme::HAIRLINE_STRONG
            } else {
                theme::HAIRLINE
            },
        ),
        StrokeKind::Inside,
    );

    let mut y = rect.top() + pad_top(app);
    if let Some(note) = item.note.as_deref() {
        if !note.is_empty() {
            y += paint_note(app, ui, &painter, note, inner_x, y, inner_w);
        }
    }

    match &item.data {
        ItemData::Text {
            text,
            is_url,
            is_color: _,
            link_title,
            ..
        } => {
            if *is_url {
                let parts = link_parts(text, link_title.as_deref());
                let tile = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::splat(34.0));
                theme::fill(&painter, tile, 10.0, theme::BG_INPUT);
                theme::outline(&painter, tile, 10.0, theme::HAIRLINE, 1.0);
                icons::draw(
                    &painter,
                    Icon::Link,
                    Rect::from_center_size(tile.center(), Vec2::splat(16.0)),
                    theme::ACCENT_LIGHT,
                    1.7,
                );
                let tx = inner_x + 44.0;
                let tw = inner_w - 44.0;
                let top_g =
                    theme::layout_single(ui, &parts.top, theme.semi(10.5), theme::TEXT_3, tw);
                let top_rect = theme::galley_at(&painter, Pos2::new(tx, y), top_g, theme::TEXT_3);
                let body_g = theme::layout(
                    ui,
                    &parts.body,
                    theme.semi(if compact { 12.0 } else { 13.0 }),
                    theme::TEXT,
                    tw,
                    2,
                );
                let body_rect = theme::galley_at(
                    &painter,
                    Pos2::new(tx, top_rect.bottom() + 3.0),
                    body_g,
                    theme::TEXT,
                );
                if let Some(link) = &parts.link {
                    let link_g = theme::layout_single(ui, link, theme.ui(10.5), theme::TEXT_4, tw);
                    theme::galley_at(
                        &painter,
                        Pos2::new(tx, body_rect.bottom() + 2.0),
                        link_g,
                        theme::TEXT_4,
                    );
                }
                let content_h = (top_rect.height()
                    + 3.0
                    + body_rect.height()
                    + if parts.link.is_some() { 16.0 } else { 0.0 })
                .max(34.0);
                y += content_h;
            } else if let Some(color) = color_of(item) {
                let swatch = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::splat(40.0));
                let fill_color = Color32::from_rgba_unmultiplied(
                    color.r,
                    color.g,
                    color.b,
                    (color.a.clamp(0.0, 1.0) * 255.0) as u8,
                );
                theme::fill(&painter, swatch, 12.0, Color32::from_rgb(40, 40, 44));
                theme::fill(&painter, swatch.shrink(2.0), 10.0, fill_color);
                theme::outline(&painter, swatch, 12.0, theme::HAIRLINE_STRONG, 1.0);
                let tx = inner_x + 52.0;
                let hex_g = theme::layout_single(
                    ui,
                    &color.display_text,
                    theme.mono(if compact { 12.5 } else { 14.0 }),
                    theme::TEXT,
                    inner_w - 52.0,
                );
                let hex_rect =
                    theme::galley_at(&painter, Pos2::new(tx, y + 4.0), hex_g, theme::TEXT);
                let sec_g = theme::layout_single(
                    ui,
                    &color.secondary_text,
                    theme.ui(11.0),
                    theme::TEXT_3,
                    inner_w - 52.0,
                );
                theme::galley_at(
                    &painter,
                    Pos2::new(tx, hex_rect.bottom() + 4.0),
                    sec_g,
                    theme::TEXT_3,
                );
                y += 40.0;
            } else if let Some(code) = code_of(item) {
                let line_h = code_line_height(&theme, compact);
                let lines: Vec<&str> = text.lines().take(5).collect();
                let block_h = lines.len().max(1) as f32 * line_h + 20.0;
                let block = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, block_h));
                theme::fill(&painter, block, 10.0, Color32::from_rgb(13, 13, 17));
                theme::outline(&painter, block, 10.0, theme::HAIRLINE, 1.0);
                let mono = theme.mono(if compact { 10.5 } else { 11.5 });
                let total_lines = text.lines().count();
                let mut ly = y + 10.0;
                for (idx, line) in lines.iter().enumerate() {
                    let num = format!("{:>2}", idx + 1);
                    let num_g =
                        theme::layout_single(ui, &num, theme.mono(9.5), theme::TEXT_4, 22.0);
                    painter.galley(Pos2::new(inner_x + 8.0, ly), num_g, theme::TEXT_4);
                    let display = if idx == 4 && total_lines > 5 {
                        format!("{} …", line)
                    } else {
                        (*line).to_string()
                    };
                    let g = theme::layout_single(
                        ui,
                        &display,
                        mono.clone(),
                        Color32::from_rgb(201, 209, 217),
                        inner_w - 40.0,
                    );
                    painter.galley(Pos2::new(inner_x + 32.0, ly), g, theme::TEXT);
                    ly += line_h;
                }
                let _ = code;
                y += block_h;
            } else {
                let preview = text_preview_of(item).unwrap_or(text);
                let g = theme::layout(
                    ui,
                    preview,
                    preview_font(app),
                    if hovered { theme::TEXT } else { theme::TEXT_2 },
                    inner_w,
                    preview_rows(app),
                );
                let gh = g.size().y;
                painter.galley(Pos2::new(inner_x, y), g, theme::TEXT_2);
                y += gh;
            }
        }
        ItemData::Image { image_id, ext, .. } => {
            let h = image_height(app);
            let bounds = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, h));
            if let Some(tex) = app.image_texture(&ctx, image_id, ext.as_deref()) {
                paint_image_fit(&painter, &tex, bounds, 12.0);
            } else {
                paint_placeholder(&painter, bounds, 12.0, Icon::Image);
            }
            y += h;
        }
        ItemData::ImageCollection { images } => {
            let h = image_height(app);
            let bounds = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::new(inner_w, h));
            let n = images.len();
            if n == 0 {
                paint_placeholder(&painter, bounds, 12.0, Icon::Image);
            } else if n == 1 {
                let img = &images[0];
                if let Some(tex) = app.image_texture(&ctx, &img.image_id, img.ext.as_deref()) {
                    paint_image_fit(&painter, &tex, bounds, 12.0);
                } else {
                    paint_placeholder(&painter, bounds, 12.0, Icon::Image);
                }
            } else {
                let cols = 2;
                let rows = if n <= 2 { 1 } else { 2 };
                let gap = 4.0;
                let cw = (inner_w - gap * (cols - 1) as f32) / cols as f32;
                let ch = (h - gap * (rows - 1) as f32) / rows as f32;
                let mut painted = 0;
                for row in 0..rows {
                    for col in 0..cols {
                        let idx = row * cols + col;
                        if idx >= n {
                            break;
                        }
                        if idx >= 4 && !(rows == 2 && idx == 3) {
                            continue;
                        }
                        let cell = Rect::from_min_size(
                            Pos2::new(
                                inner_x + col as f32 * (cw + gap),
                                y + row as f32 * (ch + gap),
                            ),
                            Vec2::new(cw, ch),
                        );
                        let img = &images[idx];
                        if let Some(tex) =
                            app.image_texture(&ctx, &img.image_id, img.ext.as_deref())
                        {
                            paint_image_cover(&painter, &tex, cell, 10.0);
                        } else {
                            paint_placeholder(&painter, cell, 10.0, Icon::Image);
                        }
                        painted += 1;
                        if idx == 3 && n > 4 {
                            theme::fill(&painter, cell, 10.0, Color32::from_black_alpha(150));
                            let more = format!("+{}", n - 4);
                            let g =
                                theme::layout_single(ui, &more, theme.semi(16.0), theme::TEXT, cw);
                            painter.galley(
                                Pos2::new(
                                    cell.center().x - g.size().x / 2.0,
                                    cell.center().y - g.size().y / 2.0,
                                ),
                                g,
                                theme::TEXT,
                            );
                        }
                    }
                }
                let _ = painted;
            }
            y += h;
        }
        ItemData::Files { paths, .. } => {
            let single = paths.len() == 1;
            if single {
                let path = &paths[0];
                let is_dir = is_dir_entry(item, 0, path);
                let kind = file_kind::file_kind_of(path, is_dir);
                let name = basename(path);
                let tile = Rect::from_min_size(Pos2::new(inner_x, y), Vec2::splat(46.0));
                draw_file_tile(ui, &painter, tile, path, is_dir, &theme);
                let tx = inner_x + 58.0;
                let tw = inner_w - 58.0;
                let name_g = theme::layout(
                    ui,
                    &name,
                    theme.semi(if compact { 12.5 } else { 13.5 }),
                    theme::TEXT,
                    tw,
                    2,
                );
                let name_rect =
                    theme::galley_at(&painter, Pos2::new(tx, y + 2.0), name_g, theme::TEXT);
                let size = entry_size(item, 0, path);
                let meta = if is_dir {
                    app.t(kind.label_key())
                } else {
                    format!(
                        "{} · {}",
                        app.t(kind.label_key()),
                        format_bytes(size, &app.lang)
                    )
                };
                let meta_g = theme::layout_single(ui, &meta, theme.ui(11.0), theme::TEXT_3, tw);
                theme::galley_at(
                    &painter,
                    Pos2::new(tx, name_rect.bottom() + 4.0),
                    meta_g,
                    theme::TEXT_3,
                );
                y += 104.0;
            } else {
                let n = paths.len();
                let cols = 2;
                let rows = if n <= 2 { 1 } else { 2 };
                let gap = 6.0;
                let cw = (inner_w - gap) / 2.0;
                let ch = 70.0;
                for (idx, path) in paths.iter().take(4).enumerate() {
                    let row = idx / cols;
                    let col = idx % cols;
                    if row >= rows {
                        break;
                    }
                    let cell = Rect::from_min_size(
                        Pos2::new(
                            inner_x + col as f32 * (cw + gap),
                            y + row as f32 * (ch + gap),
                        ),
                        Vec2::new(cw, ch),
                    );
                    theme::fill(&painter, cell, 11.0, Color32::from_rgb(15, 15, 18));
                    theme::outline(&painter, cell, 11.0, theme::HAIRLINE, 1.0);
                    let is_dir = is_dir_entry(item, idx, path);
                    let tile = Rect::from_min_size(
                        Pos2::new(cell.left() + 10.0, cell.top() + 9.0),
                        Vec2::splat(26.0),
                    );
                    draw_file_tile(ui, &painter, tile, path, is_dir, &theme);
                    let name = basename(path);
                    let name_g =
                        theme::layout_single(ui, &name, theme.med(10.5), theme::TEXT_2, cw - 20.0);
                    painter.galley(
                        Pos2::new(cell.left() + 10.0, cell.top() + 40.0),
                        name_g,
                        theme::TEXT_2,
                    );
                    let size = entry_size(item, idx, path);
                    let size_g = theme::layout_single(
                        ui,
                        &format_bytes(size, &app.lang),
                        theme.ui(9.5),
                        theme::TEXT_4,
                        cw - 20.0,
                    );
                    painter.galley(
                        Pos2::new(cell.left() + 10.0, cell.top() + 54.0),
                        size_g,
                        theme::TEXT_4,
                    );
                    if idx == 3 && n > 4 {
                        theme::fill(&painter, cell, 11.0, Color32::from_black_alpha(160));
                        let more = format!("+{}", n - 4);
                        let g = theme::layout_single(ui, &more, theme.semi(14.0), theme::TEXT, cw);
                        painter.galley(
                            Pos2::new(
                                cell.center().x - g.size().x / 2.0,
                                cell.center().y - g.size().y / 2.0,
                            ),
                            g,
                            theme::TEXT,
                        );
                    }
                }
                y += rows as f32 * 70.0 + 6.0;
            }
        }
    }

    // Footer.
    let footer_y = rect.bottom() - pad_bottom(app) - FOOTER_H - sub_rows_height(app, item);
    paint_footer(app, ui, &painter, item, inner_x, footer_y, inner_w);

    let _ = y;
    // Expanded sub-item rows.
    let sub_rows_top = footer_y - sub_rows_height(app, item) + 6.0;
    let mut sub_action: Option<SubAction> = None;
    if expanded && sub_rows_height(app, item) > 0.0 {
        let mut ry = sub_rows_top;
        match &item.data {
            ItemData::ImageCollection { images } => {
                for (idx, img) in images.iter().enumerate() {
                    let row =
                        Rect::from_min_size(Pos2::new(inner_x, ry), Vec2::new(inner_w, SUB_ROW_H));
                    theme::fill(&painter, row, 10.0, Color32::from_rgb(15, 15, 18));
                    theme::outline(&painter, row, 10.0, theme::HAIRLINE, 1.0);
                    let row_hovered = ui.rect_contains_pointer(row);
                    if row_hovered {
                        painter.rect_filled(
                            row,
                            CornerRadius::same(10),
                            Color32::from_white_alpha(6),
                        );
                    }
                    let thumb = Rect::from_min_size(
                        Pos2::new(row.left() + 6.0, row.top() + 6.0),
                        Vec2::splat(28.0),
                    );
                    if let Some(tex) = app.image_texture(&ctx, &img.image_id, img.ext.as_deref()) {
                        paint_image_cover(&painter, &tex, thumb, 7.0);
                    } else {
                        paint_placeholder(&painter, thumb, 7.0, Icon::Image);
                    }
                    let title = app.t_args("item.imageN", &[("n", &(idx + 1).to_string())]);
                    let title_g = theme::layout_single(
                        ui,
                        &title,
                        theme.med(11.5),
                        theme::TEXT_2,
                        inner_w - 118.0,
                    );
                    painter.galley(
                        Pos2::new(thumb.right() + 8.0, row.center().y - title_g.size().y / 2.0),
                        title_g,
                        theme::TEXT_2,
                    );
                    let detail = format!("{} × {}", img.width, img.height);
                    let detail_g =
                        theme::layout_single(ui, &detail, theme.ui(10.0), theme::TEXT_4, 70.0);
                    let detail_x = thumb.right() + 8.0 + inner_w - 118.0 + 4.0;
                    let _ = detail_x;
                    let _ = detail_g;
                    let btns = [
                        (Icon::Copy, "sub-copy", BtnKind::Ghost),
                        (Icon::External, "sub-split", BtnKind::Ghost),
                        (Icon::Close, "sub-remove", BtnKind::Ghost),
                    ];
                    for (bi, (icon, key, kind)) in btns.iter().enumerate() {
                        let brect = Rect::from_center_size(
                            Pos2::new(row.right() - 18.0 - (2 - bi) as f32 * 26.0, row.center().y),
                            Vec2::splat(24.0),
                        );
                        let resp = widgets::button(
                            ui,
                            brect,
                            (key, &item.id, idx),
                            &ButtonSpec::icon(*icon, *kind),
                            true,
                        );
                        if resp.clicked() {
                            let req = DragRequest {
                                id: item.id.clone(),
                                paths: None,
                                image_id: Some(img.image_id.clone()),
                                split_placement_after: false,
                            };
                            sub_action = Some(match *key {
                                "sub-copy" => SubAction::Copy(req),
                                "sub-split" => SubAction::Split(req),
                                _ => SubAction::Remove(req),
                            });
                        }
                    }
                    let row_resp = ui.interact(
                        row,
                        ui.scope_id().with(("sub-row-img", &item.id, idx)),
                        Sense::click(),
                    );
                    if row_resp.clicked()
                        && sub_action.is_none()
                        && !row_hovered_buttons(
                            ui,
                            row,
                            &[Icon::Copy, Icon::External, Icon::Close],
                            &item.id,
                            idx,
                        )
                    {
                        sub_action = Some(SubAction::Paste(DragRequest {
                            id: item.id.clone(),
                            paths: None,
                            image_id: Some(img.image_id.clone()),
                            split_placement_after: false,
                        }));
                    }
                    ry += SUB_ROW_H + SUB_ROW_GAP;
                }
            }
            ItemData::Files { paths, .. } => {
                for (idx, path) in paths.iter().enumerate() {
                    let row =
                        Rect::from_min_size(Pos2::new(inner_x, ry), Vec2::new(inner_w, SUB_ROW_H));
                    theme::fill(&painter, row, 10.0, Color32::from_rgb(15, 15, 18));
                    theme::outline(&painter, row, 10.0, theme::HAIRLINE, 1.0);
                    let row_hovered = ui.rect_contains_pointer(row);
                    if row_hovered {
                        painter.rect_filled(
                            row,
                            CornerRadius::same(10),
                            Color32::from_white_alpha(6),
                        );
                    }
                    let is_dir = is_dir_entry(item, idx, path);
                    let tile = Rect::from_min_size(
                        Pos2::new(row.left() + 6.0, row.top() + 6.0),
                        Vec2::splat(28.0),
                    );
                    draw_file_tile(ui, &painter, tile, path, is_dir, &theme);
                    let name = basename(path);
                    let name_g = theme::layout_single(
                        ui,
                        &name,
                        theme.med(11.5),
                        theme::TEXT_2,
                        inner_w - 120.0,
                    );
                    painter.galley(
                        Pos2::new(tile.right() + 8.0, row.center().y - name_g.size().y / 2.0),
                        name_g,
                        theme::TEXT_2,
                    );
                    let btns = [
                        (Icon::Copy, "fsub-copy", BtnKind::Ghost),
                        (Icon::External, "fsub-split", BtnKind::Ghost),
                        (Icon::Close, "fsub-remove", BtnKind::Ghost),
                    ];
                    for (bi, (icon, key, kind)) in btns.iter().enumerate() {
                        let brect = Rect::from_center_size(
                            Pos2::new(row.right() - 18.0 - (2 - bi) as f32 * 26.0, row.center().y),
                            Vec2::splat(24.0),
                        );
                        let resp = widgets::button(
                            ui,
                            brect,
                            (key, &item.id, idx),
                            &ButtonSpec::icon(*icon, *kind),
                            true,
                        );
                        if resp.clicked() {
                            let req = DragRequest {
                                id: item.id.clone(),
                                paths: Some(vec![path.clone()]),
                                image_id: None,
                                split_placement_after: false,
                            };
                            sub_action = Some(match *key {
                                "fsub-copy" => SubAction::Copy(req),
                                "fsub-split" => SubAction::Split(req),
                                _ => SubAction::Remove(req),
                            });
                        }
                    }
                    let row_resp = ui.interact(
                        row,
                        ui.scope_id().with(("sub-row-file", &item.id, idx)),
                        Sense::click(),
                    );
                    if row_resp.clicked() && sub_action.is_none() {
                        let over_btn = ui
                            .ctx()
                            .pointer_interact_pos()
                            .is_some_and(|p| p.x > row.right() - 96.0);
                        if !over_btn {
                            sub_action = Some(SubAction::Paste(DragRequest {
                                id: item.id.clone(),
                                paths: Some(vec![path.clone()]),
                                image_id: None,
                                split_placement_after: false,
                            }));
                        }
                    }
                    ry += SUB_ROW_H + SUB_ROW_GAP;
                }
            }
            _ => {}
        }
    }

    // Hover action pill.
    let mut action_rect: Option<Rect> = None;
    let mut action_clicked = false;
    let mut pending_action: Option<CardAction> = None;
    if show_actions {
        let pill_w = 4.0 * 25.0 + 6.0;
        let pill = Rect::from_min_size(
            Pos2::new(rect.right() - 8.0 - pill_w, rect.top() + 8.0),
            Vec2::new(pill_w, 28.0),
        );
        action_rect = Some(pill);
        theme::fill(&painter, pill, 14.0, theme::ACT_SURFACE);
        theme::outline(&painter, pill, 14.0, theme::HAIRLINE, 1.0);
        let buttons = [
            (Icon::Copy, "card-copy"),
            (Icon::Eye, "card-preview"),
            (
                if item.pinned {
                    Icon::PinFill
                } else {
                    Icon::Pin
                },
                "card-pin",
            ),
            (Icon::Trash, "card-delete"),
        ];
        for (i, (icon, key)) in buttons.iter().enumerate() {
            let brect = Rect::from_center_size(
                Pos2::new(pill.left() + 3.0 + 12.5 + i as f32 * 25.0, pill.center().y),
                Vec2::splat(24.0),
            );
            let is_delete = *key == "card-delete";
            let is_pin = *key == "card-pin";
            let resp = ui.interact(brect, ui.scope_id().with((key, &item.id)), Sense::click());
            let hovered_btn = resp.hovered();
            if hovered_btn {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                theme::fill(
                    ui.painter(),
                    brect,
                    if is_delete { 8.0 } else { 12.0 },
                    if is_delete {
                        theme::DANGER_SOFT
                    } else {
                        theme::ACT_SURFACE_HOVER
                    },
                );
            }
            let fg = if is_delete && hovered_btn {
                theme::DANGER
            } else if is_pin && item.pinned {
                theme::ACCENT_LIGHT
            } else if hovered_btn {
                theme::TEXT
            } else {
                theme::TEXT_2
            };
            icons::draw(
                ui.painter(),
                *icon,
                Rect::from_center_size(brect.center(), Vec2::splat(14.0)),
                fg,
                1.7,
            );
            let tip = match *key {
                "card-copy" => app.t("item.copy"),
                "card-preview" => app.t("menu.preview"),
                "card-pin" => {
                    if item.pinned {
                        app.t("item.unpin")
                    } else {
                        app.t("item.pin")
                    }
                }
                _ => app.t("item.delete"),
            };
            let resp = resp.on_hover_text(tip);
            if resp.clicked() {
                action_clicked = true;
                pending_action = Some(match *key {
                    "card-copy" => CardAction::Copy,
                    "card-preview" => CardAction::Preview,
                    "card-pin" => CardAction::Pin,
                    _ => CardAction::Delete,
                });
            }
        }
    }

    // Card-level interaction.
    let card_resp = ui.interact(rect, ui.scope_id().with(("card", &item.id)), Sense::click());
    if hovered && !action_clicked {
        let over_actions = ui
            .ctx()
            .pointer_interact_pos()
            .is_some_and(|p| action_rect.is_some_and(|r| r.contains(p)));
        if !over_actions {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    if card_resp.secondary_clicked() {
        let pos = ui
            .ctx()
            .pointer_interact_pos()
            .unwrap_or_else(|| rect.left_top() + Vec2::new(40.0, 40.0));
        app.menu = Some(crate::app::CardMenu {
            item_id: item.id.clone(),
            pos,
            note_mode: false,
        });
        app.note_focus = false;
        app.note_draft = item.note.clone().unwrap_or_default();
        app.clear_menu_open = false;
        app.lang_menu_open = false;
        app.style_menu_open = false;
        return;
    }
    if !action_clicked {
        if let Some(action) = pending_action {
            apply_card_action(app, item, action);
            return;
        }
    }
    if let Some(sub) = sub_action {
        match sub {
            SubAction::Copy(req) => app.copy_subitem(&req),
            SubAction::Paste(req) => app.paste_subitem(&req),
            SubAction::Split(req) => app.split_subitem(&req),
            SubAction::Remove(req) => app.remove_subitem(&req),
        }
        return;
    }
    if action_clicked {
        return;
    }
    if card_resp.clicked() {
        let over_actions = ui
            .ctx()
            .pointer_interact_pos()
            .is_some_and(|p| action_rect.is_some_and(|r| r.contains(p)));
        if over_actions {
            return;
        }
        if previewing {
            app.preview_id = None;
            return;
        }
        let bundle = is_bundle(item);
        if bundle && !expanded {
            app.expanded = Some(item.id.clone());
            if app.settings.sound_effects && !app.demo {
                app.platform.play_sound(edge_drop_platform::Sound::Toggle);
            }
        } else if bundle && expanded {
            app.expanded = None;
        } else {
            let plain = ui.ctx().input(|i| i.modifiers.shift);
            app.paste_item(&item.id, plain);
        }
    }
}

fn row_hovered_buttons(ui: &Ui, row: Rect, _icons: &[Icon], _id: &str, _idx: usize) -> bool {
    ui.ctx()
        .pointer_interact_pos()
        .is_some_and(|p| p.x > row.right() - 96.0)
}

enum SubAction {
    Copy(DragRequest),
    Paste(DragRequest),
    Split(DragRequest),
    Remove(DragRequest),
}

enum CardAction {
    Copy,
    Preview,
    Pin,
    Delete,
}

fn apply_card_action(app: &mut App, item: &ClipboardItem, action: CardAction) {
    match action {
        CardAction::Copy => app.copy_item(&item.id),
        CardAction::Preview => {
            if app.preview_id.as_deref() == Some(item.id.as_str()) {
                app.preview_id = None;
            } else {
                app.preview_id = Some(item.id.clone());
                app.preview_open_since = now_ms();
                app.menu = None;
                app.expanded = None;
            }
        }
        CardAction::Pin => app.toggle_pin(&item.id),
        CardAction::Delete => app.delete_item(&item.id),
    }
}
