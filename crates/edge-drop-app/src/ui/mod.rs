//! Shelf window: panel chrome, header, search, list and the eframe update loop.

pub mod card;
pub mod emoji_view;
pub mod flyout;
pub mod overlays;
pub mod settings;

use std::sync::atomic::Ordering;
use std::time::Duration;

use edge_drop_core::edge_hover::EdgeHoverInput;
use edge_drop_core::ids::now_ms;
use edge_drop_core::model::{ClipboardItem, TypeFilter};
use edge_drop_core::settings::StickPosition;
use egui::{
    Align, Color32, Context, CornerRadius, CursorIcon, Layout, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, ViewportCommand,
};

use crate::app::{screen_cursor, App, ToastTone, View};
use crate::icons::{self, Icon};
use crate::theme::{self, Theme};
use crate::widgets::{self, BtnKind, ButtonSpec};
use edge_drop_platform::PlatformApi;

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

const FILTERS: [(TypeFilter, Icon, &str); 6] = [
    (TypeFilter::All, Icon::Clock, "filters.all"),
    (TypeFilter::Text, Icon::TypeText, "filters.text"),
    (TypeFilter::Links, Icon::Link, "filters.links"),
    (TypeFilter::Images, Icon::Image, "filters.images"),
    (TypeFilter::Files, Icon::Files, "filters.files"),
    (TypeFilter::Colors, Icon::Palette, "filters.colors"),
];

impl App {
    pub fn cursor_in_shelf(&self, cursor: (f64, f64), margin: f64) -> bool {
        let p = self.geometry.panel;
        if cursor.0 >= p.x - margin
            && cursor.0 <= p.right() + margin
            && cursor.1 >= p.y - margin
            && cursor.1 <= p.bottom() + margin
        {
            return true;
        }
        if self.preview_open() {
            let f = self.geometry.flyout_rect();
            if cursor.0 >= f.x - margin
                && cursor.0 <= f.right() + margin
                && cursor.1 >= f.y - margin
                && cursor.1 <= f.bottom() + margin
            {
                return true;
            }
        }
        false
    }

    pub fn set_filter(&mut self, filter: TypeFilter) {
        if self.filter == filter && self.view == View::List {
            return;
        }
        self.filter = filter;
        self.view = View::List;
        self.expanded = None;
        self.menu = None;
        self.preview_id = None;
        self.emoji_scroll_reset = true;
        self.scroll_to_top = true;
        if self.settings.sound_effects && !self.demo {
            self.platform.play_sound(edge_drop_platform::Sound::Click);
        }
    }

    pub fn open_settings(&mut self) {
        self.view = View::Settings;
        self.preview_id = None;
        self.menu = None;
        self.expanded = None;
        self.recording_hotkey = false;
        self.clear_menu_open = false;
        if self.settings.sound_effects && !self.demo {
            self.platform.play_sound(edge_drop_platform::Sound::Click);
        }
    }

    pub fn open_emoji(&mut self) {
        if self.view == View::Emoji {
            self.view = View::List;
        } else {
            self.view = View::Emoji;
            self.preview_id = None;
            self.menu = None;
            self.expanded = None;
            self.recording_hotkey = false;
            if self.emoji_recents.is_empty() {
                self.emoji_category = "smileys".into();
            } else {
                self.emoji_category = "recents".into();
            }
            self.emoji_scroll_reset = true;
        }
        if self.settings.sound_effects && !self.demo {
            self.platform.play_sound(edge_drop_platform::Sound::Click);
        }
    }

    /* ------------------------------ panel shell --------------------------- */

    fn panel_corners(&self) -> CornerRadius {
        match self.settings.stick_position {
            StickPosition::Left => CornerRadius {
                nw: 0,
                sw: 0,
                ne: 24,
                se: 24,
            },
            StickPosition::Right => CornerRadius {
                nw: 24,
                sw: 24,
                ne: 0,
                se: 0,
            },
            StickPosition::Top => CornerRadius {
                nw: 0,
                ne: 0,
                sw: 24,
                se: 24,
            },
        }
    }

    pub fn draw_panel(&mut self, ui: &mut Ui, ctx: &Context, panel: Rect) {
        let painter = ui.painter().clone();
        painter.rect(
            panel,
            self.panel_corners(),
            theme::BG_PANEL,
            Stroke::new(1.0, theme::HAIRLINE),
            StrokeKind::Inside,
        );
        let old_clip = ui.clip_rect();
        ui.set_clip_rect(old_clip.intersect(panel));

        let horizontal = self.settings.stick_position == StickPosition::Top;
        let pad = 14.0;
        let header = Rect::from_min_size(
            Pos2::new(panel.left() + pad, panel.top() + 10.0),
            Vec2::new(panel.width() - pad * 2.0, 32.0),
        );

        match self.view {
            View::List => self.draw_header_list(ui, ctx, header, horizontal),
            View::Settings => self.draw_header_settings(ui, ctx, header),
            View::Emoji => self.draw_header_emoji(ui, ctx, header),
        }

        match self.view {
            View::List => {
                let (search_rect, content) = if horizontal {
                    (
                        None,
                        Rect::from_min_max(
                            Pos2::new(panel.left() + pad, header.bottom() + 8.0),
                            Pos2::new(panel.right() - pad, panel.bottom() - 10.0),
                        ),
                    )
                } else {
                    let search = Rect::from_min_size(
                        Pos2::new(panel.left() + pad, header.bottom() + 8.0),
                        Vec2::new(panel.width() - pad * 2.0, 34.0),
                    );
                    let content = Rect::from_min_max(
                        Pos2::new(panel.left() + pad, search.bottom() + 8.0),
                        Pos2::new(panel.right() - pad, panel.bottom() - 42.0),
                    );
                    (Some(search), content)
                };
                if let Some(search) = search_rect {
                    self.draw_search(ui, search);
                }
                self.draw_list(ui, ctx, content, horizontal);
                if !horizontal {
                    self.draw_footer_list(ui, ctx, panel);
                }
            }
            View::Settings => {
                let content = Rect::from_min_max(
                    Pos2::new(panel.left() + pad, header.bottom() + 8.0),
                    Pos2::new(panel.right() - pad, panel.bottom() - 46.0),
                );
                self.draw_settings(ui, ctx, content, horizontal);
                self.draw_footer_settings(ui, ctx, panel);
            }
            View::Emoji => {
                let content = Rect::from_min_max(
                    Pos2::new(panel.left() + pad, header.bottom() + 8.0),
                    Pos2::new(panel.right() - pad, panel.bottom() - 12.0),
                );
                self.draw_emoji_view(ui, ctx, content, horizontal);
            }
        }

        ui.set_clip_rect(old_clip);
    }

    fn draw_header_list(&mut self, ui: &mut Ui, ctx: &Context, header: Rect, horizontal: bool) {
        let painter = ui.painter().clone();
        let gear_size = 30.0;
        let emoji_size = 30.0;
        let gear_rect = Rect::from_min_size(
            Pos2::new(
                header.right() - gear_size,
                header.center().y - gear_size / 2.0,
            ),
            Vec2::splat(gear_size),
        );
        let emoji_rect = Rect::from_min_size(
            Pos2::new(gear_rect.left() - 4.0 - emoji_size, gear_rect.top()),
            Vec2::splat(emoji_size),
        );
        let filters_rect = if horizontal {
            let clear_size = 30.0;
            let clear_rect = Rect::from_min_size(
                Pos2::new(emoji_rect.left() - 4.0 - clear_size, emoji_rect.top()),
                Vec2::splat(clear_size),
            );
            let clearable = self
                .filtered_items()
                .iter()
                .filter(|it| !it.pinned && it.note.is_none())
                .count();
            let resp = widgets::button(
                ui,
                clear_rect,
                "hdr-clear",
                &ButtonSpec::icon(Icon::Trash, BtnKind::Ghost),
                clearable > 0,
            );
            if resp.clicked() {
                self.clear_menu_open = !self.clear_menu_open;
                self.clear_armed_at = None;
                self.clear_anchor = Some(Pos2::new(
                    clear_rect.left() - 130.0,
                    clear_rect.bottom() + 6.0,
                ));
            }
            let _ = resp.on_hover_text(self.t("item.clear"));
            let search_left = header.left() + 6.0 * 80.0 + 10.0;
            let search_right = clear_rect.left() - 10.0;
            if search_right - search_left > 140.0 {
                let search = Rect::from_min_max(
                    Pos2::new(search_left, header.top() + 1.0),
                    Pos2::new(search_right, header.bottom() - 1.0),
                );
                self.draw_search(ui, search);
            }
            Rect::from_min_size(header.min, Vec2::new(6.0 * 80.0, header.height()))
        } else {
            Rect::from_min_size(
                header.min,
                Vec2::new(emoji_rect.left() - 6.0 - header.left(), header.height()),
            )
        };
        self.draw_filter_bar(ui, filters_rect, horizontal);

        let emoji_resp = widgets::button(
            ui,
            emoji_rect,
            "emoji-toggle",
            &ButtonSpec::icon(Icon::Smile, BtnKind::Ghost),
            true,
        );
        if emoji_resp.clicked() {
            self.open_emoji();
        }
        let _ = emoji_resp.on_hover_text(self.t("emoji.open"));

        let gear_resp = widgets::button(
            ui,
            gear_rect,
            "gear-toggle",
            &ButtonSpec::icon(Icon::Gear, BtnKind::Ghost),
            true,
        );
        if gear_resp.clicked() {
            self.open_settings();
        }
        let _ = gear_resp.on_hover_text(self.t("header.settings"));
        let _ = (painter, ctx);
    }

    fn draw_header_settings(&mut self, ui: &mut Ui, _ctx: &Context, header: Rect) {
        let title = self.t("header.settings");
        let galley = theme::layout_single(
            ui,
            &title,
            self.theme.semi(15.0),
            theme::TEXT,
            header.width() - 44.0,
        );
        ui.painter().galley(
            Pos2::new(header.left(), header.center().y - galley.size().y / 2.0),
            galley,
            theme::TEXT,
        );
        let close_rect = Rect::from_min_size(
            Pos2::new(header.right() - 30.0, header.center().y - 15.0),
            Vec2::splat(30.0),
        );
        let resp = widgets::button(
            ui,
            close_rect,
            "settings-close",
            &ButtonSpec::icon(Icon::Close, BtnKind::Surface),
            true,
        );
        if resp.clicked() {
            self.view = View::List;
            self.recording_hotkey = false;
            self.lang_menu_open = false;
            self.style_menu_open = false;
        }
        let _ = resp.on_hover_text(self.t("header.close"));
    }

    fn draw_header_emoji(&mut self, ui: &mut Ui, _ctx: &Context, header: Rect) {
        let back_rect = Rect::from_min_size(
            Pos2::new(header.left(), header.center().y - 15.0),
            Vec2::splat(30.0),
        );
        let resp = widgets::button(
            ui,
            back_rect,
            "emoji-back",
            &ButtonSpec::icon(Icon::ChevronLeft, BtnKind::Ghost),
            true,
        );
        if resp.clicked() {
            self.view = View::List;
        }
        let _ = resp.on_hover_text(self.t("emoji.backToClipboard"));
        let title = self.t("emoji.open");
        let galley = theme::layout_single(
            ui,
            &title,
            self.theme.semi(15.0),
            theme::TEXT,
            header.width() - 80.0,
        );
        ui.painter().galley(
            Pos2::new(
                header.left() + 38.0,
                header.center().y - galley.size().y / 2.0,
            ),
            galley,
            theme::TEXT,
        );
        let gear_rect = Rect::from_min_size(
            Pos2::new(header.right() - 30.0, header.center().y - 15.0),
            Vec2::splat(30.0),
        );
        let gear = widgets::button(
            ui,
            gear_rect,
            "emoji-gear",
            &ButtonSpec::icon(Icon::Gear, BtnKind::Ghost),
            true,
        );
        if gear.clicked() {
            self.open_settings();
        }
        let _ = gear.on_hover_text(self.t("header.settings"));
    }

    fn draw_filter_bar(&mut self, ui: &mut Ui, rect: Rect, with_labels: bool) {
        let painter = ui.painter().clone();
        theme::fill(&painter, rect, 10.0, theme::BG_INPUT);
        if rect.width() <= 1.0 {
            return;
        }
        let n = FILTERS.len() as f32;
        let seg_w = (rect.width() - 4.0) / n;
        let mut chosen: Option<TypeFilter> = None;
        for (i, (filter, icon, key)) in FILTERS.iter().enumerate() {
            let seg = Rect::from_min_size(
                Pos2::new(rect.left() + 2.0 + seg_w * i as f32, rect.top() + 2.0),
                Vec2::new(seg_w, rect.height() - 4.0),
            );
            let resp = ui.interact(
                seg,
                ui.scope_id().with(("filter", filter.key())),
                Sense::click(),
            );
            let selected = self.view == View::List && self.filter == *filter;
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let painter = ui.painter();
            if selected {
                theme::fill(painter, seg, 8.0, Color32::from_rgb(46, 46, 54));
                theme::outline(painter, seg, 8.0, theme::HAIRLINE_STRONG, 1.0);
            } else if resp.hovered() {
                theme::fill(painter, seg, 8.0, Color32::from_white_alpha(10));
            }
            let fg = if selected { theme::TEXT } else { theme::TEXT_3 };
            let label = self.t(key);
            if with_labels {
                let font = if selected {
                    self.theme.semi(12.0)
                } else {
                    self.theme.med(12.0)
                };
                let galley = theme::layout_single(ui, &label, font, fg, seg.width() - 24.0);
                let total = 14.0 + 6.0 + galley.size().x;
                let start = seg.center().x - total / 2.0;
                icons::draw(
                    ui.painter(),
                    *icon,
                    Rect::from_center_size(
                        Pos2::new(start + 7.0, seg.center().y),
                        Vec2::splat(14.0),
                    ),
                    fg,
                    1.7,
                );
                ui.painter().galley(
                    Pos2::new(start + 20.0, seg.center().y - galley.size().y / 2.0),
                    galley,
                    fg,
                );
            } else {
                icons::draw(
                    ui.painter(),
                    *icon,
                    Rect::from_center_size(seg.center(), Vec2::splat(15.0)),
                    fg,
                    1.7,
                );
            }
            let resp = resp.on_hover_text(label);
            if resp.clicked() {
                chosen = Some(*filter);
            }
        }
        if let Some(f) = chosen {
            self.set_filter(f);
        }
    }

    fn draw_search(&mut self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter().clone();
        theme::fill(&painter, rect, 10.0, theme::BG_INPUT);
        theme::outline(&painter, rect, 10.0, theme::HAIRLINE, 1.0);
        icons::draw(
            &painter,
            Icon::Search,
            Rect::from_center_size(
                Pos2::new(rect.left() + 18.0, rect.center().y),
                Vec2::splat(14.0),
            ),
            theme::TEXT_3,
            1.7,
        );
        let text_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 33.0, rect.top() + 2.0),
            Pos2::new(rect.right() - 28.0, rect.bottom() - 2.0),
        );
        let hint = self.t("header.searchPlaceholder");
        let edit = egui::TextEdit::singleline(&mut self.query)
            .frame(egui::Frame::NONE)
            .hint_text(
                egui::RichText::new(hint)
                    .color(theme::TEXT_4)
                    .font(self.theme.ui(13.0)),
            )
            .font(self.theme.ui(13.0))
            .text_color(theme::TEXT)
            .margin(egui::Margin::symmetric(0, 7))
            .desired_width(f32::INFINITY);
        let response = ui.put(text_rect, edit);
        self.search_focused = response.has_focus();
        if response.has_focus() {
            theme::outline(&painter, rect, 10.0, theme::alpha(theme::ACCENT, 150), 1.0);
        }
        if !self.query.is_empty() {
            let clear_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 16.0, rect.center().y),
                Vec2::splat(22.0),
            );
            let resp = widgets::button(
                ui,
                clear_rect,
                "search-clear",
                &ButtonSpec::icon(Icon::Close, BtnKind::Ghost),
                true,
            );
            if resp.clicked() {
                self.query.clear();
                self.scroll_to_top = true;
            }
        }
    }

    fn draw_footer_list(&mut self, ui: &mut Ui, ctx: &Context, panel: Rect) {
        let pad = 14.0;
        let footer = Rect::from_min_size(
            Pos2::new(panel.left() + pad, panel.bottom() - 38.0),
            Vec2::new(panel.width() - pad * 2.0, 28.0),
        );
        let items = self.filtered_items();
        let count = items.len();
        let count_rect = Rect::from_min_size(
            Pos2::new(footer.left(), footer.center().y - 12.0),
            Vec2::new(38.0, 24.0),
        );
        theme::fill(ui.painter(), count_rect, 12.0, theme::BG_CARD);
        let galley = theme::layout_single(
            ui,
            &count.to_string(),
            self.theme.semi(11.5),
            theme::TEXT_2,
            34.0,
        );
        ui.painter().galley(
            Pos2::new(
                count_rect.center().x - galley.size().x / 2.0,
                count_rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            theme::TEXT_2,
        );

        let clearable = items
            .iter()
            .filter(|it| !it.pinned && it.note.is_none())
            .count();
        let clear_rect = Rect::from_min_size(
            Pos2::new(footer.right() - 82.0, footer.center().y - 14.0),
            Vec2::new(82.0, 28.0),
        );
        let clear_label = self.t("item.clear");
        let resp = widgets::button(
            ui,
            clear_rect,
            "clear-menu-btn",
            &ButtonSpec::icon_label(
                Icon::Trash,
                &clear_label,
                self.theme.med(12.0),
                BtnKind::Ghost,
            ),
            clearable > 0,
        );
        if resp.clicked() {
            self.clear_menu_open = !self.clear_menu_open;
            self.clear_armed_at = None;
            self.clear_anchor = Some(Pos2::new(clear_rect.right() - 196.0, footer.top() - 186.0));
        }
        let _ = ctx;
    }

    fn draw_footer_settings(&mut self, ui: &mut Ui, ctx: &Context, panel: Rect) {
        let pad = 14.0;
        let footer = Rect::from_min_size(
            Pos2::new(panel.left() + pad, panel.bottom() - 40.0),
            Vec2::new(panel.width() - pad * 2.0, 28.0),
        );
        let quit_label = self.t("tray.quit");
        let quit_rect = Rect::from_min_size(
            Pos2::new(footer.left(), footer.center().y - 14.0),
            Vec2::new((footer.width() * 0.62).min(210.0), 28.0),
        );
        let resp = widgets::button(
            ui,
            quit_rect,
            "settings-quit",
            &ButtonSpec::icon_label(
                Icon::Power,
                &quit_label,
                self.theme.med(12.0),
                BtnKind::Surface,
            ),
            true,
        );
        if resp.clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let _ = resp.on_hover_text(self.t("footer.quitDesc"));
        let version = format!("v{}", env!("CARGO_PKG_VERSION"));
        let galley = theme::layout_single(ui, &version, self.theme.mono(10.5), theme::TEXT_4, 80.0);
        ui.painter().galley(
            Pos2::new(
                footer.right() - galley.size().x,
                footer.center().y - galley.size().y / 2.0,
            ),
            galley,
            theme::TEXT_4,
        );
    }

    /* --------------------------------- list ------------------------------- */

    fn draw_section_header(
        &mut self,
        ui: &mut Ui,
        width: f32,
        key: &str,
        icon: Icon,
        count: usize,
        collapsible: bool,
    ) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
        let label = self.t(key);
        let painter = ui.painter();
        icons::draw(
            painter,
            icon,
            Rect::from_center_size(
                Pos2::new(rect.left() + 8.0, rect.center().y),
                Vec2::splat(12.0),
            ),
            theme::TEXT_3,
            1.6,
        );
        let galley = theme::layout_single(
            ui,
            &label,
            self.theme.semi(10.5),
            theme::TEXT_3,
            width - 80.0,
        );
        painter.galley(
            Pos2::new(rect.left() + 20.0, rect.center().y - galley.size().y / 2.0),
            galley,
            theme::TEXT_3,
        );
        let count_text = count.to_string();
        let count_galley =
            theme::layout_single(ui, &count_text, self.theme.med(10.5), theme::TEXT_4, 40.0);
        painter.galley(
            Pos2::new(
                rect.left() + 26.0 + 0.0,
                rect.center().y - count_galley.size().y / 2.0,
            ),
            count_galley,
            theme::TEXT_4,
        );
        if collapsible {
            let chevron = if self.pinned_collapsed {
                Icon::ChevronRight
            } else {
                Icon::ChevronDown
            };
            icons::draw(
                ui.painter(),
                chevron,
                Rect::from_center_size(
                    Pos2::new(rect.right() - 8.0, rect.center().y),
                    Vec2::splat(12.0),
                ),
                theme::TEXT_3,
                1.6,
            );
            if resp.clicked() {
                self.pinned_collapsed = !self.pinned_collapsed;
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        ui.add_space(2.0);
    }

    fn draw_list_card(&mut self, ui: &mut Ui, item: &ClipboardItem, width: f32) {
        let height = card::measure_card(self, ui, item, width);
        let (rect, _resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        self.card_rects.push((item.id.clone(), rect));
        card::draw_card(self, ui, item, rect);
        ui.add_space(8.0);
    }

    fn draw_list(&mut self, ui: &mut Ui, ctx: &Context, area: Rect, horizontal: bool) {
        let items = self.filtered_items();
        self.card_rects.clear();
        if items.is_empty() {
            self.draw_empty_state(ui, area);
            return;
        }
        let width = area.width();
        if horizontal {
            let reset = self.list_reset_scroll || self.scroll_to_top;
            self.list_reset_scroll = false;
            self.scroll_to_top = false;
            let mut scroll = egui::ScrollArea::horizontal()
                .id_salt("shelf-list-horizontal")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);
            if reset {
                scroll = scroll.horizontal_scroll_offset(0.0);
            }
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(area)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.set_clip_rect(area);
                    scroll.show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for item in &items {
                                let card_w = 268.0;
                                let h = card::measure_card(self, ui, item, card_w)
                                    .min((area.height() - 10.0).max(80.0));
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::new(card_w, h), Sense::hover());
                                self.card_rects.push((item.id.clone(), rect));
                                card::draw_card(self, ui, item, rect);
                            }
                        });
                        ui.add_space(10.0);
                    });
                },
            );
            return;
        }
        let pinned_count = items.iter().take_while(|it| it.pinned).count();
        let reset = self.list_reset_scroll || self.scroll_to_top;
        self.list_reset_scroll = false;
        self.scroll_to_top = false;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("shelf-list-vertical")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);
        if reset {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(area)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(area);
                scroll.show(ui, |ui| {
                    ui.set_width(width);
                    if pinned_count > 0 {
                        self.draw_section_header(
                            ui,
                            width,
                            "item.pinned",
                            Icon::PinFill,
                            pinned_count,
                            true,
                        );
                        if !self.pinned_collapsed {
                            for item in &items[..pinned_count] {
                                self.draw_list_card(ui, item, width);
                            }
                        }
                        ui.add_space(4.0);
                    }
                    if pinned_count < items.len() {
                        if pinned_count > 0 {
                            self.draw_section_header(
                                ui,
                                width,
                                "item.recent",
                                Icon::Clock,
                                items.len() - pinned_count,
                                false,
                            );
                        }
                        for item in &items[pinned_count..] {
                            self.draw_list_card(ui, item, width);
                        }
                    }
                    ui.add_space(12.0);
                });
            },
        );
        let _ = ctx;
    }

    fn draw_empty_state(&mut self, ui: &mut Ui, area: Rect) {
        let painter = ui.painter().clone();
        let has_query = !self.query.trim().is_empty();
        let (title, hint) = if has_query {
            (
                self.t("emptyState.noResultsFound"),
                self.t("emptyState.noResultsHint"),
            )
        } else {
            match self.filter {
                TypeFilter::All => (
                    self.t("emptyState.shelfEmpty"),
                    self.t("emptyState.shelfEmptyHint"),
                ),
                TypeFilter::Text => (self.t("emptyState.noneText"), self.t("emptyState.hintText")),
                TypeFilter::Links => (
                    self.t("emptyState.noneLinks"),
                    self.t("emptyState.hintLinks"),
                ),
                TypeFilter::Images => (
                    self.t("emptyState.noneImages"),
                    self.t("emptyState.hintImages"),
                ),
                TypeFilter::Files => (
                    self.t("emptyState.noneFiles"),
                    self.t("emptyState.hintFiles"),
                ),
                TypeFilter::Colors => (
                    self.t("emptyState.noneColors"),
                    self.t("emptyState.hintColors"),
                ),
            }
        };
        let center = Pos2::new(area.center().x, area.top() + area.height() * 0.34);
        let tile = Rect::from_center_size(center - Vec2::new(0.0, 40.0), Vec2::splat(60.0));
        theme::fill(&painter, tile, 20.0, theme::BG_CARD);
        theme::outline(&painter, tile, 20.0, theme::HAIRLINE, 1.0);
        icons::draw(
            &painter,
            if has_query { Icon::Search } else { Icon::Logo },
            Rect::from_center_size(tile.center(), Vec2::splat(26.0)),
            theme::TEXT_3,
            1.6,
        );
        let title_galley = theme::layout_single(
            ui,
            &title,
            self.theme.semi(14.0),
            theme::TEXT_2,
            area.width() - 24.0,
        );
        painter.galley(
            Pos2::new(center.x - title_galley.size().x / 2.0, tile.bottom() + 14.0),
            title_galley,
            theme::TEXT_2,
        );
        let hint_galley = theme::layout(
            ui,
            &hint,
            self.theme.ui(12.0),
            theme::TEXT_3,
            area.width() - 48.0,
            3,
        );
        painter.galley(
            Pos2::new(center.x - hint_galley.size().x / 2.0, tile.bottom() + 38.0),
            hint_galley,
            theme::TEXT_3,
        );
    }

    /* ----------------------------- edge + copy ---------------------------- */

    pub fn draw_edge_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        let painter = ui.painter().clone();
        let win = self.window_logical_rect();
        let trigger = self.geometry.trigger_zone;
        let bar_color = Color32::from_rgb(0, 0, 0);
        let hint_active = now_ms() < self.edge_hint_until;
        let thickness = self.settings.hot_zone_width.clamp(2.0, 6.0) as f32;
        match (self.settings.stick_position, trigger) {
            (
                StickPosition::Top,
                edge_drop_core::geometry::TriggerZone::Horizontal { left, right },
            ) => {
                let x0 = (left - win.x) as f32;
                let x1 = (right - win.x) as f32;
                let rect = Rect::from_min_max(Pos2::new(x0, 0.0), Pos2::new(x1, thickness));
                painter.rect_filled(
                    rect,
                    CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 8,
                        se: 8,
                    },
                    bar_color,
                );
                if hint_active {
                    let glow =
                        Rect::from_min_max(Pos2::new(x0, 0.0), Pos2::new(x1, thickness + 2.0));
                    theme::fill(&painter, glow, 4.0, theme::alpha(theme::ACCENT, 160));
                }
            }
            (pos, edge_drop_core::geometry::TriggerZone::Vertical { top, bottom }) => {
                let y0 = (top - win.y) as f32;
                let y1 = (bottom - win.y) as f32;
                if pos == StickPosition::Right {
                    let rect = Rect::from_min_max(
                        Pos2::new(win.width as f32 - thickness, y0),
                        Pos2::new(win.width as f32, y1),
                    );
                    painter.rect_filled(
                        rect,
                        CornerRadius {
                            nw: 8,
                            sw: 8,
                            ne: 0,
                            se: 0,
                        },
                        bar_color,
                    );
                    if hint_active {
                        let glow = Rect::from_min_max(
                            Pos2::new(win.width as f32 - thickness - 2.0, y0),
                            Pos2::new(win.width as f32, y1),
                        );
                        theme::fill(&painter, glow, 4.0, theme::alpha(theme::ACCENT, 160));
                    }
                } else {
                    let rect = Rect::from_min_max(Pos2::new(0.0, y0), Pos2::new(thickness, y1));
                    painter.rect_filled(
                        rect,
                        CornerRadius {
                            nw: 0,
                            ne: 8,
                            sw: 0,
                            se: 8,
                        },
                        bar_color,
                    );
                    if hint_active {
                        let glow =
                            Rect::from_min_max(Pos2::new(0.0, y0), Pos2::new(thickness + 2.0, y1));
                        theme::fill(&painter, glow, 4.0, theme::alpha(theme::ACCENT, 160));
                    }
                }
            }
            _ => {}
        }
        let _ = ctx;
    }

    pub fn draw_copy_indicator(&mut self, ui: &mut Ui, ctx: &Context) {
        let now = now_ms();
        let Some(shown_at) = self.copy_indicator_at else {
            return;
        };
        let elapsed = now - shown_at;
        if !(0..=950).contains(&elapsed) {
            self.copy_indicator_at = None;
            return;
        }
        let t = elapsed as f32 / 950.0;
        let alpha = if t < 0.12 {
            t / 0.12
        } else if t > 0.7 {
            (1.0 - t) / 0.3
        } else {
            1.0
        }
        .clamp(0.0, 1.0);
        let win = self.window_logical_rect();
        let trigger = self.geometry.trigger_zone;
        let painter = ui.painter().clone();
        let (center, edge): (Pos2, StickPosition) = match (self.settings.stick_position, trigger) {
            (
                StickPosition::Top,
                edge_drop_core::geometry::TriggerZone::Horizontal { left, right },
            ) => (
                Pos2::new(((left + right) / 2.0 - win.x) as f32, 0.0),
                StickPosition::Top,
            ),
            (pos, edge_drop_core::geometry::TriggerZone::Vertical { top, bottom }) => {
                let y = ((top + bottom) / 2.0 - win.y) as f32;
                if pos == StickPosition::Right {
                    (Pos2::new(win.width as f32, y), StickPosition::Right)
                } else {
                    (Pos2::new(0.0, y), StickPosition::Left)
                }
            }
            _ => return,
        };
        let size = Vec2::new(30.0, 30.0);
        let rect = match edge {
            StickPosition::Left => {
                Rect::from_min_size(Pos2::new(0.0, center.y - 15.0), Vec2::new(36.0, 30.0))
            }
            StickPosition::Right => {
                Rect::from_min_size(Pos2::new(center.x - 36.0, center.y - 15.0), size)
            }
            StickPosition::Top => {
                Rect::from_min_size(Pos2::new(center.x - 15.0, 0.0), Vec2::new(30.0, 36.0))
            }
        };
        let glow_rect = rect.expand(6.0);
        theme::fill(
            &painter,
            glow_rect,
            22.0,
            theme::alpha(theme::ACCENT, (70.0 * alpha) as u8),
        );
        theme::fill(
            &painter,
            rect,
            16.0,
            theme::alpha(Color32::from_rgb(14, 12, 20), (245.0 * alpha) as u8),
        );
        theme::outline(
            &painter,
            rect,
            16.0,
            theme::alpha(theme::ACCENT_LIGHT, (180.0 * alpha) as u8),
            1.2,
        );
        let icon = match self.settings.copy_indicator_style {
            edge_drop_core::settings::CopyIndicatorStyle::Logo => Icon::Logo,
            edge_drop_core::settings::CopyIndicatorStyle::Check => Icon::Check,
            edge_drop_core::settings::CopyIndicatorStyle::Copy => Icon::Copy,
            edge_drop_core::settings::CopyIndicatorStyle::Sparkle => Icon::Sparkle,
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        icons::draw(
            &painter,
            icon,
            icon_rect,
            theme::alpha(Color32::WHITE, (235.0 * alpha) as u8),
            1.8,
        );
        let _ = ctx;
    }

    pub fn draw_toasts(&mut self, ui: &mut Ui, ctx: &Context, panel: Rect) {
        let now = now_ms();
        self.toasts.retain(|t| {
            let ttl = if t.tone == ToastTone::Error {
                3400
            } else {
                2600
            };
            now - t.created_at < ttl
        });
        if self.toasts.is_empty() {
            return;
        }
        let painter = ui.painter().clone();
        let horizontal = self.settings.stick_position == StickPosition::Top;
        let count = self.toasts.len().min(3);
        for i in 0..count {
            let toast = &self.toasts[self.toasts.len() - count + i];
            let age = (now - toast.created_at).max(0) as f32;
            let ttl = if toast.tone == ToastTone::Error {
                3400.0
            } else {
                2600.0
            };
            let remaining = ttl - age;
            let alpha = (age / 140.0).min(1.0) * (remaining / 220.0).clamp(0.0, 1.0);
            let width = (panel.width() - 48.0).min(300.0);
            let rect = if horizontal {
                Rect::from_min_size(
                    Pos2::new(
                        panel.center().x - width / 2.0 + i as f32 * 8.0,
                        panel.bottom() - 46.0 - i as f32 * 40.0,
                    ),
                    Vec2::new(width, 34.0),
                )
            } else {
                Rect::from_min_size(
                    Pos2::new(
                        panel.center().x - width / 2.0,
                        panel.bottom() - 78.0 - i as f32 * 40.0,
                    ),
                    Vec2::new(width, 34.0),
                )
            };
            theme::fill(
                &painter,
                rect,
                12.0,
                theme::alpha(theme::BG_ELEVATED, (245.0 * alpha) as u8),
            );
            theme::outline(
                &painter,
                rect,
                12.0,
                theme::alpha(theme::HAIRLINE_STRONG, (40.0 * alpha) as u8),
                1.0,
            );
            let icon = if toast.tone == ToastTone::Error {
                Icon::Info
            } else {
                Icon::Check
            };
            let fg = if toast.tone == ToastTone::Error {
                theme::DANGER
            } else {
                theme::SUCCESS
            };
            icons::draw(
                &painter,
                icon,
                Rect::from_center_size(
                    Pos2::new(rect.left() + 18.0, rect.center().y),
                    Vec2::splat(14.0),
                ),
                theme::alpha(fg, (255.0 * alpha) as u8),
                1.8,
            );
            let galley = theme::layout_single(
                ui,
                &toast.message,
                self.theme.med(12.0),
                theme::alpha(theme::TEXT, (240.0 * alpha) as u8),
                rect.width() - 46.0,
            );
            painter.galley(
                Pos2::new(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0),
                galley,
                theme::TEXT,
            );
        }
        let _ = ctx;
    }

    /* -------------------------------- frame ------------------------------- */

    fn handle_keyboard(&mut self, ctx: &Context, now: i64) {
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if self.onboarding_page.is_some() {
            if escape {
                self.finish_onboarding();
            }
            return;
        }
        if self.recording_hotkey {
            if escape {
                self.recording_hotkey = false;
            }
            return;
        }
        if !escape {
            return;
        }
        if self.menu.is_some() {
            self.menu = None;
            self.note_focus = false;
            return;
        }
        if self.clear_menu_open {
            self.clear_menu_open = false;
            self.clear_armed_at = None;
            return;
        }
        if self.lang_menu_open {
            self.lang_menu_open = false;
            return;
        }
        if self.style_menu_open {
            self.style_menu_open = false;
            return;
        }
        if self.preview_id.is_some() {
            self.preview_id = None;
            return;
        }
        if self.view != View::List {
            self.view = View::List;
            self.recording_hotkey = false;
            return;
        }
        if !self.query.is_empty() {
            self.query.clear();
            self.scroll_to_top = true;
            return;
        }
        if self.open {
            self.close_shelf();
        }
        let _ = now;
    }

    fn handle_frame_input(&mut self, ctx: &Context, now: i64) {
        // Dropped files from Explorer.
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            let paths: Vec<String> = dropped
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            self.add_files(paths);
            self.open_shelf(true);
        }
        self.drag_hover = ctx.input(|i| !i.raw.hovered_files.is_empty());

        if self
            .copied_flash
            .as_ref()
            .is_some_and(|(_, at)| now - *at > 900)
        {
            self.copied_flash = None;
        }
        if let Some((_, at)) = self.pin_glow {
            if now - at > 1000 {
                self.pin_glow = None;
            }
        }
        if let Some(at) = self.copy_indicator_at {
            if now - at > 1000 {
                self.copy_indicator_at = None;
            }
        }
        let _ = ctx;
    }

    fn update_click_through_and_hover(&mut self, ctx: &Context, now: i64) {
        let (cx, cy) = screen_cursor(&self.platform, &self.display);
        let cursor = (cx, cy);
        let in_shelf = self.cursor_in_shelf(cursor, 24.0);
        if self.hold_open {
            if in_shelf && self.open {
                self.hold_open = false;
            } else {
                self.hover.force_open();
            }
        }
        let preview_open = self.preview_open();
        let win = self.window_logical_rect();
        let menu_rect = self.menu.as_ref().and_then(|_m| {
            let rect = self.menu_rect?;
            Some(edge_drop_core::model::Rect::new(
                win.x + rect.min.x as f64,
                win.y + rect.min.y as f64,
                rect.width() as f64,
                rect.height() as f64,
            ))
        });
        let input = EdgeHoverInput {
            now_ms: now,
            cursor,
            geometry: &self.geometry,
            settings: &self.settings,
            has_flyout: preview_open,
            flyout_rect: if preview_open {
                Some(self.geometry.flyout_rect())
            } else {
                None
            },
            menu_rect,
            drag_active: self.drag_hover || self.split_drag.is_some(),
            fullscreen: self.fullscreen,
            slider_active: self.slider_active,
            position_changed_at: self.position_changed_at,
        };
        let out = self.hover.update(&input);
        if out.edge_hint {
            self.edge_hint_until = now + edge_drop_core::edge_hover::EDGE_HINT_MS;
        }
        if out.opened {
            self.open = true;
            if self.settings.sound_effects && !self.demo {
                self.platform.play_sound(edge_drop_platform::Sound::Open);
            }
            self.list_reset_scroll = true;
        }
        if out.closed {
            self.open = false;
            self.close_overlays();
        }
        if !self.open && self.preview_id.is_some() {
            self.preview_id = None;
        }
        let _ = ctx;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let now = now_ms();
        let dt = ((now - self.anim_last).clamp(0, 100)) as f32 / 1000.0;
        self.anim_last = now;
        self.frames += 1;
        crate::app::WINDOW_READY.store(true, Ordering::SeqCst);
        self.theme = Theme::new(self.settings.font_size_scale);

        self.handle_platform_events(ctx);
        self.poll_clipboard(ctx, now);

        if now - self.last_displays_refresh > 2000 {
            self.last_displays_refresh = now;
            let displays = self.platform.displays();
            if displays != self.displays {
                self.displays = displays;
                self.refresh_geometry();
            }
        }
        if now - self.last_fullscreen_check > 250 {
            self.last_fullscreen_check = now;
            self.fullscreen =
                self.settings.suppress_in_fullscreen && self.platform.is_fullscreen_active();
        }
        if now - self.last_prune > 30_000 {
            self.last_prune = now;
            if self.settings.auto_delete_hours > 0
                && !self.demo
                && self
                    .store
                    .prune_expired(self.settings.auto_delete_hours, now)
            {
                self.watcher.resync_signature();
            }
        }
        self.platform.poll_foreground();

        self.handle_frame_input(ctx, now);
        self.handle_keyboard(ctx, now);
        self.update_click_through_and_hover(ctx, now);

        let target = if self.open { 1.0 } else { 0.0 };
        if self.settings.reduce_motion {
            self.anim_open = target;
        } else if (self.anim_open - target).abs() > 0.001 {
            let speed = dt / 0.18;
            if self.anim_open < target {
                self.anim_open = (self.anim_open + speed).min(target);
            } else {
                self.anim_open = (self.anim_open - speed).max(target);
            }
        } else {
            self.anim_open = target;
        }

        self.apply_window(ctx, false);

        let full = ui.max_rect();
        let pointer_pressed = ctx.input(|i| i.pointer.any_pressed());
        if pointer_pressed {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if let Some(menu) = &self.menu {
                    let rect = self.menu_rect;
                    let outside = rect.map(|r| !r.contains(pos)).unwrap_or(true);
                    if outside {
                        if menu.note_mode {
                            self.note_focus = false;
                        }
                        self.menu = None;
                    }
                }
                if self.clear_menu_open {
                    if let Some(rect) = self.clear_menu_rect {
                        if !rect.contains(pos) {
                            self.clear_menu_open = false;
                            self.clear_armed_at = None;
                        }
                    }
                }
                if self.lang_menu_open {
                    if let Some(rect) = self.lang_menu_rect {
                        if !rect.contains(pos) {
                            self.lang_menu_open = false;
                        }
                    }
                }
                if self.style_menu_open {
                    if let Some(rect) = self.style_menu_rect {
                        if !rect.contains(pos) {
                            self.style_menu_open = false;
                        }
                    }
                }
            }
        }

        {
            let ui = &mut *ui;
            let window_visible = self.anim_open > 0.002 || self.open;
            if window_visible {
                let preview = self.preview_open();
                let panel = self.geometry.panel_in_window(preview);
                let mut panel_rect = Rect::from_min_size(
                    Pos2::new(panel.x as f32, panel.y as f32),
                    Vec2::new(panel.width as f32, panel.height as f32),
                );
                let eased = ease_out(self.anim_open);
                let offset = match self.settings.stick_position {
                    StickPosition::Left => Vec2::new(-(1.0 - eased) * panel_rect.width(), 0.0),
                    StickPosition::Right => Vec2::new((1.0 - eased) * panel_rect.width(), 0.0),
                    StickPosition::Top => Vec2::new(0.0, -(1.0 - eased) * panel_rect.height()),
                };
                panel_rect = panel_rect.translate(offset);
                if self.anim_open < 0.65 {
                    self.draw_edge_bar(ui, ctx);
                }
                if self.open && self.anim_open >= 0.999 {
                    self.draw_panel(ui, ctx, panel_rect);
                } else if self.anim_open > 0.002 {
                    // Sliding panel: draw it non-interactively by temporarily
                    // pretending it is open so content paints while sliding.
                    let was_open = self.open;
                    self.draw_panel(ui, ctx, panel_rect);
                    let _ = was_open;
                }
                if preview && self.open {
                    let fly = self.geometry.flyout_in_window(true);
                    let fly_rect = Rect::from_min_size(
                        Pos2::new(fly.x as f32, fly.y as f32),
                        Vec2::new(fly.width as f32, fly.height as f32),
                    );
                    if let Some(item) = self
                        .preview_id
                        .as_deref()
                        .and_then(|id| self.store.get(id).cloned())
                    {
                        flyout::draw_flyout(self, ui, fly_rect, &item);
                    }
                }
            } else {
                self.draw_edge_bar(ui, ctx);
            }
            self.draw_copy_indicator(ui, ctx);
            if self.open {
                let preview = self.preview_open();
                let panel = self.geometry.panel_in_window(preview);
                let panel_rect = Rect::from_min_size(
                    Pos2::new(panel.x as f32, panel.y as f32),
                    Vec2::new(panel.width as f32, panel.height as f32),
                );
                self.draw_toasts(ui, ctx, panel_rect);
            }
            if self.open && self.onboarding_page.is_some() {
                self.draw_onboarding(ui, ctx, full);
            }
        }

        self.draw_card_menu(ctx);
        self.draw_clear_menu(ctx);
        self.draw_language_menu(ctx);
        self.draw_style_menu(ctx);

        self.apply_window(ctx, false);

        let typing = ctx.memory(|m| m.focused().is_some());
        self.hotkey_paused.store(
            typing || self.recording_hotkey || self.note_focus,
            Ordering::SeqCst,
        );

        if let Some(path) = self.opts.screenshot.clone() {
            if !self.screenshot_requested && self.frames >= 16 {
                self.screenshot_requested = true;
                let flag = std::sync::Arc::new(std::sync::Mutex::new(false));
                self.screenshot_done = Some(flag.clone());
                let target = path.clone();
                ctx.request_screenshot(move |image| {
                    let size = image.resolution();
                    let mut bytes = Vec::with_capacity(size[0] * size[1] * 4);
                    for px in image.pixels() {
                        let [r, g, b, a] = px.to_array();
                        if a > 0 && a < 255 {
                            let f = 255.0 / a as f32;
                            bytes.push((r as f32 * f).min(255.0) as u8);
                            bytes.push((g as f32 * f).min(255.0) as u8);
                            bytes.push((b as f32 * f).min(255.0) as u8);
                            bytes.push(a);
                        } else {
                            bytes.extend_from_slice(&[r, g, b, a]);
                        }
                    }
                    if let Some(img) =
                        image::RgbaImage::from_raw(size[0] as u32, size[1] as u32, bytes)
                    {
                        let _ = img.save(&target);
                    }
                    if let Ok(mut done) = flag.lock() {
                        *done = true;
                    }
                });
            }
            if let Some(flag) = &self.screenshot_done {
                let done = flag.lock().map(|g| *g).unwrap_or(false);
                if done && self.frames > 22 {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }

        let busy = self.open
            || self.anim_open > 0.002
            || self.copy_indicator_at.is_some()
            || !self.toasts.is_empty()
            || self.opts.screenshot.is_some();
        ctx.request_repaint_after(if busy {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(33)
        });
    }
}
