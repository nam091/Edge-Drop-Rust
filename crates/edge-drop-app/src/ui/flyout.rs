//! The preview flyout column: full-size view of the item being previewed.

use edge_drop_core::code_detect::detect_code;
use edge_drop_core::color::{color_formats, parse_color};
use edge_drop_core::file_kind::{self, FileKind};
use edge_drop_core::format::{basename, format_bytes, format_image_display_name, relative_time};
use edge_drop_core::ids::now_ms;
use edge_drop_core::model::{ClipboardItem, DragRequest, ItemData};
use edge_drop_core::url_preview;
use egui::{Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::app::App;
use crate::icons::{self, Icon};
use crate::theme::{self, Theme};
use crate::widgets::{self, BtnKind, ButtonSpec};

const PAD: f32 = 18.0;
const HEADER_H: f32 = 54.0;

fn header_icon(item: &ClipboardItem) -> Icon {
    match &item.data {
        ItemData::Text {
            is_url,
            is_color,
            text,
            ..
        } => {
            if *is_url {
                Icon::Link
            } else if *is_color || parse_color(text).is_some() {
                Icon::Palette
            } else {
                Icon::TypeText
            }
        }
        ItemData::Image { .. } | ItemData::ImageCollection { .. } => Icon::Image,
        ItemData::Files { .. } => Icon::Folder,
    }
}

fn header_title(app: &App, item: &ClipboardItem) -> String {
    match &item.data {
        ItemData::Text {
            text,
            is_url,
            is_color,
            link_title,
            ..
        } => {
            if *is_url {
                let info = url_preview::parse_url_preview(text.trim());
                link_title
                    .clone()
                    .filter(|t| !t.trim().is_empty())
                    .or(info.title)
                    .unwrap_or(info.service_name)
            } else if *is_color || parse_color(text).is_some() {
                app.t("item.linkItem").replace("Link", "Color")
            } else if detect_code(text).is_code {
                let code = detect_code(text);
                if code.display_name == "Code" {
                    app.t("fileKinds.code")
                } else {
                    code.display_name
                }
            } else {
                app.t("item.textItem")
            }
        }
        ItemData::Image {
            width,
            height,
            source,
            ..
        } => {
            let label = match source {
                Some(edge_drop_core::model::ImageSource::Image) => app.t("item.imageItem"),
                _ => app.t("item.screenshot"),
            };
            format!("{} · {} × {}", label, width, height)
        }
        ItemData::ImageCollection { images } => {
            app.t_plural("count.images", images.len() as i64, &[])
        }
        ItemData::Files { paths, .. } => {
            if paths.len() == 1 {
                basename(&paths[0])
            } else {
                app.t_plural("count.files", paths.len() as i64, &[])
            }
        }
    }
}

fn header_detail(app: &App, item: &ClipboardItem) -> String {
    match &item.data {
        ItemData::Text {
            is_url: true, text, ..
        } => {
            let info = url_preview::parse_url_preview(text.trim());
            info.domain
        }
        ItemData::Text {
            text,
            is_url: false,
            ..
        } => {
            let chars = text.chars().count();
            format!("{} chars", chars)
        }
        ItemData::Image { bytes, .. } => format_bytes(*bytes, &app.lang),
        ItemData::ImageCollection { images } => {
            let total: u64 = images.iter().map(|i| i.bytes).sum();
            format_bytes(total, &app.lang)
        }
        ItemData::Files { paths, .. } => {
            let total: u64 = paths
                .iter()
                .filter_map(|p| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .sum();
            format_bytes(total, &app.lang)
        }
    }
}

fn action_button(
    app: &App,
    ui: &mut Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: Icon,
    label: &str,
    kind: BtnKind,
) -> bool {
    let spec = ButtonSpec::icon_label(icon, label, app.theme.med(11.5), kind);
    widgets::button(ui, rect, id, &spec, true).clicked()
}

pub fn draw_flyout(app: &mut App, ui: &mut Ui, rect: Rect, item: &ClipboardItem) {
    let theme = app.theme;
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    painter.rect(
        rect,
        CornerRadius::same(20),
        theme::BG_FLYOUT,
        Stroke::new(1.0, theme::HAIRLINE_STRONG),
        StrokeKind::Inside,
    );
    let old_clip = ui.clip_rect();
    ui.set_clip_rect(old_clip.intersect(rect));

    // Header.
    let header_rect = Rect::from_min_size(
        Pos2::new(rect.left() + PAD, rect.top() + 12.0),
        Vec2::new(rect.width() - PAD * 2.0, 38.0),
    );
    let icon_tile = Rect::from_min_size(header_rect.min, Vec2::splat(34.0));
    theme::fill(&painter, icon_tile, 10.0, theme::BG_CARD);
    theme::outline(&painter, icon_tile, 10.0, theme::HAIRLINE, 1.0);
    icons::draw(
        &painter,
        header_icon(item),
        Rect::from_center_size(icon_tile.center(), Vec2::splat(17.0)),
        theme::TEXT_2,
        1.7,
    );
    let close_rect = Rect::from_min_size(
        Pos2::new(header_rect.right() - 28.0, header_rect.top() + 3.0),
        Vec2::splat(28.0),
    );
    let copy_rect = Rect::from_min_size(
        Pos2::new(close_rect.left() - 6.0 - 68.0, header_rect.top() + 2.0),
        Vec2::new(68.0, 30.0),
    );
    let title_x = icon_tile.right() + 10.0;
    let title_w = (copy_rect.left() - 8.0 - title_x).max(40.0);
    let title_text = header_title(app, item);
    let detail_text = header_detail(app, item);
    let time_text = relative_time(item.captured_at, now_ms(), &app.lang);
    let title_g = theme::layout_single(ui, &title_text, theme.semi(14.0), theme::TEXT, title_w);
    painter.galley(
        Pos2::new(title_x, header_rect.top() + 1.0),
        title_g,
        theme::TEXT,
    );
    let sub_text = if detail_text.is_empty() {
        time_text
    } else {
        format!("{} · {}", detail_text, time_text)
    };
    let sub_g = theme::layout_single(ui, &sub_text, theme.ui(11.0), theme::TEXT_3, title_w);
    painter.galley(
        Pos2::new(title_x, header_rect.top() + 21.0),
        sub_g,
        theme::TEXT_3,
    );

    let copy_label = app.t("item.copy");
    if action_button(
        app,
        ui,
        copy_rect,
        "flyout-copy",
        Icon::Copy,
        &copy_label,
        BtnKind::Surface,
    ) {
        app.copy_item(&item.id);
    }
    let close_resp = widgets::button(
        ui,
        close_rect,
        "flyout-close",
        &ButtonSpec::icon(Icon::Close, BtnKind::Ghost),
        true,
    );
    if close_resp.clicked() {
        app.preview_id = None;
        ui.set_clip_rect(old_clip);
        return;
    }
    let _ = close_resp.on_hover_text(app.t("menu.closePreview"));

    let body = Rect::from_min_max(
        Pos2::new(rect.left() + PAD, rect.top() + HEADER_H + 10.0),
        Pos2::new(rect.right() - PAD, rect.bottom() - 14.0),
    );

    match &item.data {
        ItemData::Text {
            text,
            is_url,
            is_color,
            link_title,
            ..
        } => {
            if *is_url {
                draw_link_flyout(app, ui, body, item, text, link_title.as_deref());
            } else if *is_color || parse_color(text).is_some() {
                draw_color_flyout(app, ui, body, item, text);
            } else if detect_code(text).is_code {
                draw_code_flyout(app, ui, body, item, text);
            } else {
                draw_text_flyout(app, ui, body, item, text);
            }
        }
        ItemData::Image { .. } => {
            draw_image_flyout(app, ui, &ctx, body, item);
        }
        ItemData::ImageCollection { images } => {
            draw_collection_flyout(app, ui, &ctx, body, item, images);
        }
        ItemData::Files { paths, .. } => {
            draw_files_flyout(app, ui, &ctx, body, item, paths);
        }
    }
    ui.set_clip_rect(old_clip);
    let _ = theme;
}

fn draw_link_flyout(
    app: &mut App,
    ui: &mut Ui,
    body: Rect,
    item: &ClipboardItem,
    text: &str,
    link_title: Option<&str>,
) {
    let theme = app.theme;
    let painter = ui.painter().clone();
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
    let body_text = if has_title {
        candidate.clone()
    } else {
        link.clone()
    };

    // Hero card.
    let hero = Rect::from_min_size(body.min, Vec2::new(body.width(), 158.0));
    theme::fill(&painter, hero, 16.0, theme::BG_CARD);
    theme::outline(&painter, hero, 16.0, theme::HAIRLINE, 1.0);
    let tile = Rect::from_min_size(
        Pos2::new(hero.left() + 18.0, hero.top() + 18.0),
        Vec2::splat(38.0),
    );
    theme::fill(&painter, tile, 11.0, theme::ACCENT_SOFT);
    icons::draw(
        &painter,
        Icon::Link,
        Rect::from_center_size(tile.center(), Vec2::splat(18.0)),
        theme::ACCENT_LIGHT,
        1.8,
    );
    let top_g = theme::layout_single(
        ui,
        &top,
        theme.semi(11.0),
        theme::ACCENT_LIGHT,
        hero.width() - 86.0,
    );
    painter.galley(
        Pos2::new(tile.right() + 10.0, tile.center().y - top_g.size().y / 2.0),
        top_g,
        theme::ACCENT_LIGHT,
    );
    let title_g = theme::layout(
        ui,
        &body_text,
        theme.semi(18.0),
        theme::TEXT,
        hero.width() - 36.0,
        3,
    );
    let title_rect = theme::galley_at(
        &painter,
        Pos2::new(hero.left() + 18.0, tile.bottom() + 14.0),
        title_g,
        theme::TEXT,
    );
    if has_title {
        let url_g = theme::layout_single(
            ui,
            &link,
            theme.mono(11.0),
            theme::TEXT_3,
            hero.width() - 36.0,
        );
        painter.galley(
            Pos2::new(hero.left() + 18.0, title_rect.bottom() + 6.0),
            url_g,
            theme::TEXT_3,
        );
    }

    let btn_y = hero.bottom() + 12.0;
    let btn_w = (body.width() - 8.0) / 2.0;
    let open_rect = Rect::from_min_size(Pos2::new(body.left(), btn_y), Vec2::new(btn_w, 36.0));
    let copy_rect = Rect::from_min_size(
        Pos2::new(body.left() + btn_w + 8.0, btn_y),
        Vec2::new(btn_w, 36.0),
    );
    let open_label = app.t("flyout.openLink");
    if action_button(
        app,
        ui,
        open_rect,
        "flyout-open-link",
        Icon::External,
        &open_label,
        BtnKind::Primary,
    ) {
        app.open_link(&item.id);
    }
    let copy_label = app.t("flyout.copyText");
    if action_button(
        app,
        ui,
        copy_rect,
        "flyout-copy-link",
        Icon::Copy,
        &copy_label,
        BtnKind::Surface,
    ) {
        app.copy_item(&item.id);
    }
    let clean_y = btn_y + 44.0;
    let clean_rect = Rect::from_min_size(
        Pos2::new(body.left(), clean_y),
        Vec2::new(body.width(), 34.0),
    );
    let clean_label = app.t("menu.copyCleanLink");
    if action_button(
        app,
        ui,
        clean_rect,
        "flyout-clean-link",
        Icon::Sparkle,
        &clean_label,
        BtnKind::Surface,
    ) {
        app.copy_clean_link(&item.id);
    }

    let raw_label = app.t("flyout.copyContent");
    let raw_y = clean_y + 46.0;
    let raw_g = theme::layout_single(
        ui,
        &raw_label,
        theme.semi(10.5),
        theme::TEXT_3,
        body.width(),
    );
    painter.galley(Pos2::new(body.left(), raw_y), raw_g, theme::TEXT_3);
    let raw_rect = Rect::from_min_max(
        Pos2::new(body.left(), raw_y + 20.0),
        Pos2::new(body.right(), body.bottom()),
    );
    theme::fill(&painter, raw_rect, 12.0, theme::BG_CARD);
    theme::outline(&painter, raw_rect, 12.0, theme::HAIRLINE, 1.0);
    let raw_text = item_text_full(app, item);
    let galley = theme::layout(
        ui,
        &raw_text,
        theme.mono(11.0),
        theme::TEXT_2,
        raw_rect.width() - 24.0,
        8,
    );
    painter.galley(
        Pos2::new(raw_rect.left() + 12.0, raw_rect.top() + 10.0),
        galley,
        theme::TEXT_2,
    );
}

fn item_text_full(app: &App, item: &ClipboardItem) -> String {
    match &item.data {
        ItemData::Text { text, .. } => {
            let full = app.store.get_full_text(&item.id);
            if full.is_empty() {
                text.clone()
            } else {
                full
            }
        }
        _ => String::new(),
    }
}

fn draw_color_flyout(app: &mut App, ui: &mut Ui, body: Rect, item: &ClipboardItem, text: &str) {
    let theme = app.theme;
    let painter = ui.painter().clone();
    let Some(color) = parse_color(text) else {
        return;
    };
    let swatch = Rect::from_min_size(body.min, Vec2::new(body.width(), 168.0));
    theme::fill(&painter, swatch, 18.0, Color32::from_rgb(30, 30, 34));
    let fill_color = Color32::from_rgba_unmultiplied(
        color.r,
        color.g,
        color.b,
        (color.a.clamp(0.0, 1.0) * 255.0) as u8,
    );
    theme::fill(&painter, swatch.shrink(3.0), 15.0, fill_color);
    theme::outline(&painter, swatch, 18.0, theme::HAIRLINE_STRONG, 1.0);
    let big = theme::layout_single(
        ui,
        &color.display_text,
        theme.mono(20.0),
        if color.is_light {
            Color32::from_rgb(15, 15, 20)
        } else {
            Color32::WHITE
        },
        swatch.width() - 40.0,
    );
    painter.galley(
        Pos2::new(
            swatch.center().x - big.size().x / 2.0,
            swatch.center().y - big.size().y / 2.0,
        ),
        big,
        theme::TEXT,
    );

    let formats = color_formats(text);
    let mut y = swatch.bottom() + 14.0;
    let rows: Vec<(&str, String)> = if let Some(f) = formats {
        vec![("HEX", f.hex), ("RGB", f.rgb), ("HSL", f.hsl)]
    } else {
        vec![("CSS", color.display_text.clone())]
    };
    for (idx, (name, value)) in rows.iter().enumerate() {
        let row = Rect::from_min_size(Pos2::new(body.left(), y), Vec2::new(body.width(), 44.0));
        theme::fill(&painter, row, 12.0, theme::BG_CARD);
        theme::outline(&painter, row, 12.0, theme::HAIRLINE, 1.0);
        let name_g = theme::layout_single(ui, name, theme.semi(10.0), theme::TEXT_3, 50.0);
        painter.galley(
            Pos2::new(row.left() + 14.0, row.center().y - name_g.size().y / 2.0),
            name_g,
            theme::TEXT_3,
        );
        let value_g = theme::layout_single(
            ui,
            value,
            theme.mono(12.0),
            theme::TEXT,
            row.width() - 112.0,
        );
        painter.galley(
            Pos2::new(row.left() + 62.0, row.center().y - value_g.size().y / 2.0),
            value_g,
            theme::TEXT,
        );
        let copy_rect = Rect::from_center_size(
            Pos2::new(row.right() - 24.0, row.center().y),
            Vec2::splat(28.0),
        );
        let resp = widgets::button(
            ui,
            copy_rect,
            ("color-copy", idx),
            &ButtonSpec::icon(Icon::Copy, BtnKind::Ghost),
            true,
        );
        if resp.clicked() {
            app.copy_text_clipboard(value, false);
        }
        y += 50.0;
    }
    let paste_rect = Rect::from_min_size(
        Pos2::new(body.left(), y + 4.0),
        Vec2::new(body.width(), 38.0),
    );
    let label = app.t("flyout.clickToPaste");
    if action_button(
        app,
        ui,
        paste_rect,
        "color-paste",
        Icon::Check,
        &label,
        BtnKind::Primary,
    ) {
        app.paste_item(&item.id, false);
    }
}

fn draw_code_flyout(app: &mut App, ui: &mut Ui, body: Rect, item: &ClipboardItem, text: &str) {
    let theme = app.theme;
    let painter = ui.painter().clone();
    let code = detect_code(text);
    let full = item_text_full(app, item);
    let lines: Vec<&str> = full.lines().collect();
    let line_h = theme.mono(12.0).size * 1.55;
    let copy_rect = Rect::from_min_size(
        Pos2::new(body.right() - 128.0, body.top()),
        Vec2::new(128.0, 32.0),
    );
    let label = app.t("flyout.copyCode");
    if action_button(
        app,
        ui,
        copy_rect,
        "code-copy",
        Icon::Copy,
        &label,
        BtnKind::Surface,
    ) {
        app.copy_item(&item.id);
    }
    let name = if code.display_name == "Code" {
        app.t("fileKinds.code")
    } else {
        code.display_name
    };
    let label_g = theme::layout_single(
        ui,
        &name,
        theme.semi(11.0),
        theme::TEXT_3,
        body.width() - 140.0,
    );
    painter.galley(
        Pos2::new(body.left(), body.top() + 8.0),
        label_g,
        theme::TEXT_3,
    );

    let block = Rect::from_min_max(Pos2::new(body.left(), body.top() + 40.0), body.max);
    theme::fill(&painter, block, 14.0, Color32::from_rgb(11, 11, 15));
    theme::outline(&painter, block, 14.0, theme::HAIRLINE, 1.0);
    let inner = block.shrink2(Vec2::new(14.0, 12.0));
    let max_rows = ((inner.height() / line_h).floor() as usize).max(1);
    let mono = theme.mono(12.0);
    let mut ly = inner.top();
    let visible = lines.len().min(max_rows);
    for (idx, line) in lines.iter().take(visible).enumerate() {
        let num = format!("{:>3}", idx + 1);
        let num_g = theme::layout_single(ui, &num, theme.mono(10.0), theme::TEXT_4, 34.0);
        painter.galley(Pos2::new(inner.left(), ly), num_g, theme::TEXT_4);
        let display = if idx + 1 == max_rows && lines.len() > max_rows {
            format!("{} …", line)
        } else {
            (*line).to_string()
        };
        let g = theme::layout_single(
            ui,
            &display,
            mono.clone(),
            Color32::from_rgb(214, 222, 235),
            inner.width() - 38.0,
        );
        painter.galley(Pos2::new(inner.left() + 38.0, ly), g, theme::TEXT);
        ly += line_h;
    }
    let click_rect = Rect::from_min_size(
        Pos2::new(body.left(), body.bottom() - 38.0),
        Vec2::new(body.width(), 38.0),
    );
    let hint = app.t("flyout.clickToPaste");
    let hint_g = theme::layout_single(ui, &hint, theme.ui(10.5), theme::TEXT_4, body.width());
    painter.galley(
        Pos2::new(
            click_rect.center().x - hint_g.size().x / 2.0,
            click_rect.center().y - hint_g.size().y / 2.0,
        ),
        hint_g,
        theme::TEXT_4,
    );
    let resp = ui.interact(
        block,
        ui.scope_id().with(("code-block", &item.id)),
        Sense::click(),
    );
    if resp.clicked() {
        app.paste_item(&item.id, false);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

fn draw_text_flyout(app: &mut App, ui: &mut Ui, body: Rect, item: &ClipboardItem, text: &str) {
    let theme = app.theme;
    let full = item_text_full(app, item);
    let _ = text;
    let footer_h = 44.0;
    let text_area = Rect::from_min_max(body.min, Pos2::new(body.right(), body.bottom() - footer_h));
    theme::fill(ui.painter(), text_area, 14.0, theme::BG_CARD);
    theme::outline(ui.painter(), text_area, 14.0, theme::HAIRLINE, 1.0);
    let scroll_rect = text_area.shrink2(Vec2::new(16.0, 14.0));
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(scroll_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_clip_rect(scroll_rect);
            egui::ScrollArea::vertical()
                .id_salt(("flyout-text", &item.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(scroll_rect.width() - 6.0);
                    let galley = theme::layout(
                        ui,
                        &full,
                        theme.ui(13.5),
                        theme::TEXT_2,
                        scroll_rect.width() - 8.0,
                        10_000,
                    );
                    let size = galley.size();
                    let (galley_rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    ui.painter().galley(galley_rect.min, galley, theme::TEXT_2);
                });
        },
    );
    let click_resp = ui.interact(
        text_area,
        ui.scope_id().with(("flyout-text-click", &item.id)),
        Sense::click(),
    );
    if click_resp.clicked() {
        app.paste_item(&item.id, false);
    }
    let hint = app.t("flyout.clickToPaste");
    let hint_g = theme::layout_single(ui, &hint, theme.ui(10.5), theme::TEXT_4, body.width());
    ui.painter().galley(
        Pos2::new(
            body.center().x - hint_g.size().x / 2.0,
            body.bottom() - 30.0,
        ),
        hint_g,
        theme::TEXT_4,
    );
    let copy_rect = Rect::from_min_size(
        Pos2::new(body.right() - 132.0, body.bottom() - 38.0),
        Vec2::new(132.0, 34.0),
    );
    let label = app.t("flyout.copyText");
    if action_button(
        app,
        ui,
        copy_rect,
        "flyout-text-copy",
        Icon::Copy,
        &label,
        BtnKind::Surface,
    ) {
        app.copy_item(&item.id);
    }
    let _ = footer_h;
}

fn draw_image_flyout(
    app: &mut App,
    ui: &mut Ui,
    ctx: &egui::Context,
    body: Rect,
    item: &ClipboardItem,
) {
    let theme = app.theme;
    let painter = ui.painter().clone();
    let ItemData::Image {
        image_id,
        ext,
        width,
        height,
        source,
        file_name,
        ..
    } = &item.data
    else {
        return;
    };
    let actions_h = 44.0;
    let image_area =
        Rect::from_min_max(body.min, Pos2::new(body.right(), body.bottom() - actions_h));
    theme::fill(&painter, image_area, 16.0, Color32::from_rgb(11, 11, 15));
    theme::outline(&painter, image_area, 16.0, theme::HAIRLINE, 1.0);
    if let Some(tex) = app.image_texture(ctx, image_id, ext.as_deref()) {
        let size = tex.resolution_vec2();
        let aspect = size.x / size.y.max(1.0);
        let target_bounds = image_area.shrink(12.0);
        let bw = target_bounds.width();
        let bh = target_bounds.height();
        let (w, h) = if bw / bh > aspect {
            (bh * aspect, bh)
        } else {
            (bw, bw / aspect)
        };
        let target = Rect::from_center_size(target_bounds.center(), Vec2::new(w, h));
        painter.image(
            tex.id(),
            target,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        icons::draw(
            &painter,
            Icon::Image,
            Rect::from_center_size(image_area.center(), Vec2::splat(40.0)),
            theme::TEXT_3,
            1.6,
        );
    }
    let name = {
        let path = app
            .store
            .resolve_stored_image_path(image_id, ext.as_deref())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        format_image_display_name(
            &path,
            Some(item.captured_at),
            *source,
            file_name.as_deref(),
            &app.lang,
        )
    };
    let name_g = theme::layout_single(
        ui,
        &name,
        theme.med(11.0),
        theme::TEXT_3,
        body.width() - 180.0,
    );
    painter.galley(
        Pos2::new(body.left() + 2.0, body.bottom() - 30.0),
        name_g,
        theme::TEXT_3,
    );
    let _ = (width, height);
    let save_rect = Rect::from_min_size(
        Pos2::new(body.right() - 144.0, body.bottom() - 38.0),
        Vec2::new(144.0, 34.0),
    );
    let save_label = app.t("menu.saveToDownloads");
    if action_button(
        app,
        ui,
        save_rect,
        "flyout-img-save",
        Icon::Download,
        &save_label,
        BtnKind::Surface,
    ) {
        app.save_to_downloads(&item.id);
    }
    let copy_rect = Rect::from_min_size(
        Pos2::new(body.right() - 288.0, body.bottom() - 38.0),
        Vec2::new(136.0, 34.0),
    );
    let copy_label = app.t("flyout.copyImage");
    if action_button(
        app,
        ui,
        copy_rect,
        "flyout-img-copy",
        Icon::Copy,
        &copy_label,
        BtnKind::Surface,
    ) {
        app.copy_item(&item.id);
    }
    let resp = ui.interact(
        image_area,
        ui.scope_id().with(("flyout-img-click", &item.id)),
        Sense::click(),
    );
    if resp.clicked() {
        app.paste_item(&item.id, false);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

fn draw_collection_flyout(
    app: &mut App,
    ui: &mut Ui,
    ctx: &egui::Context,
    body: Rect,
    item: &ClipboardItem,
    images: &[edge_drop_core::model::ImageFields],
) {
    let theme = app.theme;
    let top_h = 40.0;
    let copy_rect = Rect::from_min_size(
        Pos2::new(body.right() - 120.0, body.top()),
        Vec2::new(120.0, 32.0),
    );
    let copy_label = app.t("flyout.copySelected").replace("Selected", "All");
    if action_button(
        app,
        ui,
        copy_rect,
        "flyout-coll-copyall",
        Icon::Copy,
        &copy_label,
        BtnKind::Surface,
    ) {
        app.copy_item(&item.id);
    }
    let save_rect = Rect::from_min_size(
        Pos2::new(body.right() - 268.0, body.top()),
        Vec2::new(140.0, 32.0),
    );
    let save_label = app.t("menu.saveToDownloads");
    if action_button(
        app,
        ui,
        save_rect,
        "flyout-coll-save",
        Icon::Download,
        &save_label,
        BtnKind::Surface,
    ) {
        app.save_to_downloads(&item.id);
    }
    let grid_area = Rect::from_min_max(Pos2::new(body.left(), body.top() + top_h), body.max);
    let scroll_rect = grid_area;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(scroll_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_clip_rect(scroll_rect);
            egui::ScrollArea::vertical()
                .id_salt(("flyout-collection", &item.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let gap = 10.0;
                    let card_w = (scroll_rect.width() - gap - 6.0) / 2.0;
                    let card_h = 168.0;
                    let rows = images.len().div_ceil(2);
                    for row in 0..rows {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for col in 0..2 {
                                let idx = row * 2 + col;
                                if idx >= images.len() {
                                    break;
                                }
                                let img = &images[idx];
                                let (rect, _) = ui
                                    .allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
                                let hovered = ui.rect_contains_pointer(rect);
                                let painter = ui.painter().clone();
                                painter.rect(
                                    rect,
                                    CornerRadius::same(14),
                                    if hovered {
                                        theme::BG_CARD_HOVER
                                    } else {
                                        theme::BG_CARD
                                    },
                                    Stroke::new(
                                        1.0,
                                        if hovered {
                                            theme::HAIRLINE_STRONG
                                        } else {
                                            theme::HAIRLINE
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                let thumb = Rect::from_min_size(
                                    Pos2::new(rect.left() + 8.0, rect.top() + 8.0),
                                    Vec2::new(card_w - 16.0, card_h - 50.0),
                                );
                                if let Some(tex) =
                                    app.image_texture(ctx, &img.image_id, img.ext.as_deref())
                                {
                                    let size = tex.resolution_vec2();
                                    let aspect = size.x / size.y.max(1.0);
                                    let bw = thumb.width();
                                    let bh = thumb.height();
                                    let (w, h) = if bw / bh > aspect {
                                        (bh * aspect, bh)
                                    } else {
                                        (bw, bw / aspect)
                                    };
                                    let target =
                                        Rect::from_center_size(thumb.center(), Vec2::new(w, h));
                                    painter.image(
                                        tex.id(),
                                        target,
                                        Rect::from_min_max(
                                            Pos2::new(0.0, 0.0),
                                            Pos2::new(1.0, 1.0),
                                        ),
                                        Color32::WHITE,
                                    );
                                } else {
                                    icons::draw(
                                        &painter,
                                        Icon::Image,
                                        Rect::from_center_size(thumb.center(), Vec2::splat(26.0)),
                                        theme::TEXT_3,
                                        1.6,
                                    );
                                }
                                let badge = format!(
                                    "{} / {} · {} × {}",
                                    idx + 1,
                                    images.len(),
                                    img.width,
                                    img.height
                                );
                                let badge_g = theme::layout_single(
                                    ui,
                                    &badge,
                                    theme.med(10.0),
                                    theme::TEXT_3,
                                    card_w - 50.0,
                                );
                                painter.galley(
                                    Pos2::new(rect.left() + 10.0, rect.bottom() - 28.0),
                                    badge_g,
                                    theme::TEXT_3,
                                );
                                let size_g = theme::layout_single(
                                    ui,
                                    &format_bytes(img.bytes, &app.lang),
                                    theme.ui(10.0),
                                    theme::TEXT_4,
                                    52.0,
                                );
                                painter.galley(
                                    Pos2::new(
                                        rect.right() - 10.0 - size_g.size().x,
                                        rect.bottom() - 28.0,
                                    ),
                                    size_g,
                                    theme::TEXT_4,
                                );
                                let copy_btn = Rect::from_center_size(
                                    Pos2::new(rect.right() - 22.0, rect.top() + 22.0),
                                    Vec2::splat(26.0),
                                );
                                let resp = widgets::button(
                                    ui,
                                    copy_btn,
                                    ("coll-copy", idx),
                                    &ButtonSpec::icon(Icon::Copy, BtnKind::Surface),
                                    true,
                                );
                                if resp.clicked() {
                                    let req = DragRequest {
                                        id: item.id.clone(),
                                        paths: None,
                                        image_id: Some(img.image_id.clone()),
                                        split_placement_after: false,
                                    };
                                    app.paste_subitem(&req);
                                }
                                let card_resp = ui.interact(
                                    rect,
                                    ui.scope_id().with(("coll-card", idx)),
                                    Sense::click(),
                                );
                                if card_resp.clicked()
                                    && !copy_btn.contains(
                                        ui.ctx().pointer_interact_pos().unwrap_or(Pos2::ZERO),
                                    )
                                {
                                    let req = DragRequest {
                                        id: item.id.clone(),
                                        paths: None,
                                        image_id: Some(img.image_id.clone()),
                                        split_placement_after: false,
                                    };
                                    app.paste_subitem(&req);
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                    ui.add_space(6.0);
                });
        },
    );
}

fn draw_files_flyout(
    app: &mut App,
    ui: &mut Ui,
    _ctx: &egui::Context,
    body: Rect,
    item: &ClipboardItem,
    paths: &[String],
) {
    let theme = app.theme;
    let top_h = 40.0;
    if paths.len() > 1 {
        let copy_rect = Rect::from_min_size(
            Pos2::new(body.right() - 120.0, body.top()),
            Vec2::new(120.0, 32.0),
        );
        let label = app.t("flyout.copySelected").replace("Selected", "All");
        if action_button(
            app,
            ui,
            copy_rect,
            "flyout-files-copyall",
            Icon::Copy,
            &label,
            BtnKind::Surface,
        ) {
            app.copy_item(&item.id);
        }
        let save_rect = Rect::from_min_size(
            Pos2::new(body.right() - 268.0, body.top()),
            Vec2::new(140.0, 32.0),
        );
        let save_label = app.t("menu.saveToDownloads");
        if action_button(
            app,
            ui,
            save_rect,
            "flyout-files-save",
            Icon::Download,
            &save_label,
            BtnKind::Surface,
        ) {
            app.save_to_downloads(&item.id);
        }
    }
    let list_area = Rect::from_min_max(
        Pos2::new(
            body.left(),
            body.top() + if paths.len() > 1 { top_h } else { 0.0 },
        ),
        body.max,
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(list_area)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_clip_rect(list_area);
            egui::ScrollArea::vertical()
                .id_salt(("flyout-files", &item.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(list_area.width() - 6.0);
                    for (idx, path) in paths.iter().enumerate() {
                        let row_h = 58.0;
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(list_area.width() - 6.0, row_h),
                            Sense::hover(),
                        );
                        let hovered = ui.rect_contains_pointer(rect);
                        let painter = ui.painter().clone();
                        painter.rect(
                            rect,
                            CornerRadius::same(13),
                            if hovered {
                                theme::BG_CARD_HOVER
                            } else {
                                theme::BG_CARD
                            },
                            Stroke::new(
                                1.0,
                                if hovered {
                                    theme::HAIRLINE_STRONG
                                } else {
                                    theme::HAIRLINE
                                },
                            ),
                            StrokeKind::Inside,
                        );
                        let is_dir = std::path::Path::new(path).is_dir();
                        let tile = Rect::from_min_size(
                            Pos2::new(rect.left() + 9.0, rect.top() + 10.0),
                            Vec2::splat(38.0),
                        );
                        draw_file_icon(ui, &painter, tile, path, is_dir, &theme);
                        let name = basename(path);
                        let name_g = theme::layout_single(
                            ui,
                            &name,
                            theme.med(12.0),
                            theme::TEXT,
                            rect.width() - 130.0,
                        );
                        painter.galley(
                            Pos2::new(tile.right() + 10.0, rect.top() + 11.0),
                            name_g,
                            theme::TEXT,
                        );
                        let kind = file_kind::file_kind_of(path, is_dir);
                        let meta = if is_dir {
                            app.t(kind.label_key())
                        } else {
                            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                            format!(
                                "{} · {}",
                                app.t(kind.label_key()),
                                format_bytes(size, &app.lang)
                            )
                        };
                        let meta_g = theme::layout_single(
                            ui,
                            &meta,
                            theme.ui(10.5),
                            theme::TEXT_3,
                            rect.width() - 130.0,
                        );
                        painter.galley(
                            Pos2::new(tile.right() + 10.0, rect.top() + 30.0),
                            meta_g,
                            theme::TEXT_3,
                        );
                        let copy_rect = Rect::from_center_size(
                            Pos2::new(rect.right() - 24.0, rect.center().y),
                            Vec2::splat(28.0),
                        );
                        let reveal_rect = Rect::from_center_size(
                            Pos2::new(rect.right() - 56.0, rect.center().y),
                            Vec2::splat(28.0),
                        );
                        let resp = widgets::button(
                            ui,
                            copy_rect,
                            ("file-copy", idx),
                            &ButtonSpec::icon(Icon::Copy, BtnKind::Ghost),
                            true,
                        );
                        if resp.clicked() {
                            app.copy_text_clipboard(path, false);
                        }
                        let reveal = widgets::button(
                            ui,
                            reveal_rect,
                            ("file-reveal", idx),
                            &ButtonSpec::icon(Icon::Folder, BtnKind::Ghost),
                            true,
                        );
                        if reveal.clicked() {
                            app.reveal_item(path);
                        }
                        let row_resp = ui.interact(
                            rect,
                            ui.scope_id().with(("file-row", idx)),
                            Sense::click(),
                        );
                        if row_resp.clicked() {
                            let req = DragRequest {
                                id: item.id.clone(),
                                paths: Some(vec![path.clone()]),
                                image_id: None,
                                split_placement_after: false,
                            };
                            app.paste_subitem(&req);
                        }
                        ui.add_space(8.0);
                    }
                    ui.add_space(6.0);
                });
        },
    );
}

fn draw_file_icon(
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
    theme::fill(
        painter,
        rect,
        10.0,
        Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 36),
    );
    theme::outline(painter, rect, 10.0, theme::alpha(color, 90), 1.0);
    match kind {
        FileKind::Folder => icons::draw(
            painter,
            Icon::Folder,
            Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
            color,
            1.7,
        ),
        FileKind::Image => icons::draw(
            painter,
            Icon::Image,
            Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
            color,
            1.7,
        ),
        _ => {
            let ext = file_kind::ext_of(path);
            let label = if ext.is_empty() {
                "FILE".to_string()
            } else {
                ext.to_uppercase().chars().take(4).collect()
            };
            let galley =
                theme::layout_single(ui, &label, theme.bold(10.0), color, rect.width() - 4.0);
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
