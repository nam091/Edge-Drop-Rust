//! Emoji library view: category bar and a virtualized grid of Twemoji images.

use edge_drop_core::emoji::{self, Emoji};
use egui::{
    Color32, Context, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::App;
use crate::theme;
use edge_drop_platform::PlatformApi;

const CELL: f32 = 42.0;

impl App {
    pub fn draw_emoji_view(&mut self, ui: &mut Ui, ctx: &Context, area: Rect, horizontal: bool) {
        let _ = horizontal;
        let theme = self.theme;
        let cat_h = 30.0;
        let cat_rect = Rect::from_min_size(area.min, Vec2::new(area.width(), cat_h));
        let grid_rect =
            Rect::from_min_max(Pos2::new(area.left(), area.top() + cat_h + 8.0), area.max);

        // Category bar.
        let mut categories: Vec<(String, String)> = Vec::new();
        if !self.emoji_recents.is_empty() {
            categories.push(("recents".into(), self.t("emoji.recents")));
        }
        for cat in emoji::CATEGORIES {
            categories.push((cat.key.to_string(), self.t(cat.label_key)));
        }
        if !categories.iter().any(|(k, _)| k == &self.emoji_category) {
            self.emoji_category = categories
                .first()
                .map(|(k, _)| k.clone())
                .unwrap_or_else(|| "smileys".into());
        }
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(cat_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.set_clip_rect(cat_rect);
                egui::ScrollArea::horizontal()
                    .id_salt("emoji-categories")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let mut chosen: Option<String> = None;
                            for (key, label) in &categories {
                                let galley = theme::layout_single(
                                    ui,
                                    label,
                                    theme.med(11.5),
                                    theme::TEXT,
                                    160.0,
                                );
                                let w = galley.size().x + 20.0;
                                let (pill, resp) =
                                    ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
                                let selected = &self.emoji_category == key;
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                let painter = ui.painter();
                                let fill = if selected {
                                    theme::ACCENT_SOFT
                                } else if resp.hovered() {
                                    theme::BG_CHIP
                                } else {
                                    theme::BG_INPUT
                                };
                                let stroke = if selected {
                                    theme::alpha(theme::ACCENT_LIGHT, 140)
                                } else {
                                    theme::HAIRLINE
                                };
                                painter.rect(
                                    pill,
                                    CornerRadius::same(9),
                                    fill,
                                    Stroke::new(1.0, stroke),
                                    StrokeKind::Inside,
                                );
                                let fg = if selected { theme::TEXT } else { theme::TEXT_2 };
                                let g = theme::layout_single(
                                    ui,
                                    label,
                                    if selected {
                                        theme.semi(11.5)
                                    } else {
                                        theme.med(11.5)
                                    },
                                    fg,
                                    w - 6.0,
                                );
                                painter.galley(
                                    Pos2::new(
                                        pill.center().x - g.size().x / 2.0,
                                        pill.center().y - g.size().y / 2.0,
                                    ),
                                    g,
                                    fg,
                                );
                                if resp.clicked() {
                                    chosen = Some(key.clone());
                                }
                            }
                            if let Some(k) = chosen {
                                self.emoji_category = k;
                                self.emoji_scroll_reset = true;
                                if self.settings.sound_effects && !self.demo {
                                    self.platform.play_sound(edge_drop_platform::Sound::Click);
                                }
                            }
                        });
                    });
            },
        );

        // Items in the selected category.
        let items: Vec<&Emoji> = if self.emoji_category == "recents" {
            self.emoji_recents
                .iter()
                .filter_map(|u| emoji::find_by_unified(u))
                .collect()
        } else {
            emoji::by_category(&self.emoji_category)
        };

        if items.is_empty() {
            let msg = if self.emoji_category == "recents" {
                self.t("emoji.emptyRecents")
            } else {
                self.t("emptyState.noResultsFound")
            };
            let g = theme::layout(
                ui,
                &msg,
                theme.ui(12.0),
                theme::TEXT_3,
                area.width() - 30.0,
                3,
            );
            ui.painter().galley(
                Pos2::new(area.center().x - g.size().x / 2.0, grid_rect.top() + 40.0),
                g,
                theme::TEXT_3,
            );
            return;
        }

        let cols = ((grid_rect.width() - 4.0) / CELL).floor().max(1.0) as usize;
        let rows = items.len().div_ceil(cols);
        let total_h = rows as f32 * CELL + 6.0;
        let category = self.emoji_category.clone();
        let reset = self.emoji_scroll_reset;
        self.emoji_scroll_reset = false;
        let mut clicked: Option<String> = None;
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(grid_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(grid_rect);
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt(("emoji-grid", category.as_str()))
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    );
                if reset {
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                scroll.show_viewport(ui, |ui, viewport| {
                    let (content_rect, _) = ui
                        .allocate_exact_size(Vec2::new(grid_rect.width(), total_h), Sense::hover());
                    let first_row = (viewport.min.y / CELL).floor().max(0.0) as usize;
                    let last_row = (((viewport.max.y / CELL).ceil() as usize) + 1).min(rows);
                    for row in first_row..last_row {
                        for col in 0..cols {
                            let idx = row * cols + col;
                            if idx >= items.len() {
                                break;
                            }
                            let e = items[idx];
                            let cell = Rect::from_min_size(
                                Pos2::new(
                                    content_rect.left()
                                        + col as f32 * CELL
                                        + (grid_rect.width() - cols as f32 * CELL) / 2.0,
                                    content_rect.top() + row as f32 * CELL,
                                ),
                                Vec2::splat(CELL),
                            );
                            let resp = ui.interact(
                                cell,
                                ui.scope_id().with(("emoji", e.u.as_str())),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                theme::fill(
                                    ui.painter(),
                                    cell.shrink(1.0),
                                    10.0,
                                    theme::BG_CARD_HOVER,
                                );
                            }
                            let inner = Rect::from_center_size(cell.center(), Vec2::splat(30.0));
                            if let Some(tex) = self.emoji_texture(ctx, &e.img) {
                                ui.painter().image(
                                    tex.id(),
                                    inner,
                                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                let g = theme::layout_single(
                                    ui,
                                    &e.name,
                                    theme.ui(8.0),
                                    theme::TEXT_4,
                                    CELL - 4.0,
                                );
                                ui.painter().galley(
                                    Pos2::new(
                                        cell.center().x - g.size().x / 2.0,
                                        cell.center().y - g.size().y / 2.0,
                                    ),
                                    g,
                                    theme::TEXT_4,
                                );
                            }
                            let resp = resp.on_hover_text(&e.name);
                            if resp.clicked() {
                                clicked = Some(e.u.clone());
                            }
                        }
                    }
                });
            },
        );
        if let Some(unified) = clicked {
            self.use_emoji(&unified);
        }
    }
}
