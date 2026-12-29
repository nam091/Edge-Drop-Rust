//! Floating popups: card context menu, note editor, clear menu, language and
//! indicator-style pickers, and the welcome tour.
#![allow(deprecated)]

use edge_drop_core::i18n;
use edge_drop_core::model::{ClipboardItem, ItemData};
use edge_drop_core::settings::CopyIndicatorStyle;
use egui::{
    Color32, Context, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::App;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, BtnKind, ButtonSpec};

#[derive(Clone)]
enum MenuAction {
    Paste(bool),
    OpenLink,
    CopyCleanLink,
    EditNote,
    Preview,
    Pin,
    Delete,
    SaveDownloads,
    Reveal(String),
    CopyPath(String),
}

struct Entry {
    action: Option<MenuAction>,
    icon: Option<Icon>,
    label: String,
    danger: bool,
    separator: bool,
}

impl Entry {
    fn item(icon: Icon, label: String, action: MenuAction) -> Self {
        Self {
            action: Some(action),
            icon: Some(icon),
            label,
            danger: false,
            separator: false,
        }
    }
    fn danger(icon: Icon, label: String, action: MenuAction) -> Self {
        Self {
            action: Some(action),
            icon: Some(icon),
            label,
            danger: true,
            separator: false,
        }
    }
    fn sep() -> Self {
        Self {
            action: None,
            icon: None,
            label: String::new(),
            danger: false,
            separator: true,
        }
    }
}

fn menu_entries(app: &App, item: &ClipboardItem) -> Vec<Entry> {
    let mut entries = Vec::new();
    entries.push(Entry::item(
        Icon::ArrowUp,
        app.t("menu.paste"),
        MenuAction::Paste(false),
    ));
    if matches!(item.data, ItemData::Text { .. }) {
        entries.push(Entry::item(
            Icon::TypeText,
            app.t("menu.pastePlain"),
            MenuAction::Paste(true),
        ));
    }
    if let ItemData::Text {
        text, is_url: true, ..
    } = &item.data
    {
        entries.push(Entry::sep());
        entries.push(Entry::item(
            Icon::External,
            app.t("menu.openLink"),
            MenuAction::OpenLink,
        ));
        entries.push(Entry::item(
            Icon::Link,
            app.t("menu.copyCleanLink"),
            MenuAction::CopyCleanLink,
        ));
        let _ = text;
    }
    entries.push(Entry::sep());
    entries.push(Entry::item(
        Icon::Pencil,
        if item.note.is_some() {
            app.t("menu.editNote")
        } else {
            app.t("menu.addNote")
        },
        MenuAction::EditNote,
    ));
    entries.push(Entry::item(
        Icon::Eye,
        app.t("menu.preview"),
        MenuAction::Preview,
    ));
    entries.push(Entry::item(
        if item.pinned {
            Icon::PinFill
        } else {
            Icon::Pin
        },
        if item.pinned {
            app.t("item.unpin")
        } else {
            app.t("item.pin")
        },
        MenuAction::Pin,
    ));
    match &item.data {
        ItemData::Image { .. } | ItemData::ImageCollection { .. } | ItemData::Files { .. } => {
            entries.push(Entry::sep());
            entries.push(Entry::item(
                Icon::Download,
                app.t("menu.saveToDownloads"),
                MenuAction::SaveDownloads,
            ));
            if let ItemData::Files { paths, .. } = &item.data {
                if paths.len() == 1 {
                    entries.push(Entry::item(
                        Icon::Folder,
                        app.t("menu.showInFolder"),
                        MenuAction::Reveal(paths[0].clone()),
                    ));
                    entries.push(Entry::item(
                        Icon::Copy,
                        app.t("menu.copyPath"),
                        MenuAction::CopyPath(paths[0].clone()),
                    ));
                }
            }
        }
        ItemData::Text { .. } => {}
    }
    entries.push(Entry::sep());
    entries.push(Entry::danger(
        Icon::Trash,
        app.t("item.delete"),
        MenuAction::Delete,
    ));
    entries
}

fn apply_menu_action(app: &mut App, ctx: &Context, item: &ClipboardItem, action: MenuAction) {
    match action {
        MenuAction::Paste(plain) => app.paste_item(&item.id, plain),
        MenuAction::OpenLink => app.open_link(&item.id),
        MenuAction::CopyCleanLink => app.copy_clean_link(&item.id),
        MenuAction::EditNote => {
            app.note_draft = item.note.clone().unwrap_or_default();
            if let Some(menu) = &mut app.menu {
                menu.note_mode = true;
                menu.pos = Pos2::new(menu.pos.x.min(200.0), menu.pos.y);
            }
            app.note_focus = true;
        }
        MenuAction::Preview => {
            app.preview_id = Some(item.id.clone());
            app.preview_open_since = edge_drop_core::ids::now_ms();
        }
        MenuAction::Pin => app.toggle_pin(&item.id),
        MenuAction::Delete => app.delete_item(&item.id),
        MenuAction::SaveDownloads => app.save_to_downloads(&item.id),
        MenuAction::Reveal(path) => app.reveal_item(&path),
        MenuAction::CopyPath(path) => {
            app.copy_text_clipboard(&path, false);
        }
    }
    let _ = ctx;
}

impl App {
    pub fn draw_card_menu(&mut self, ctx: &Context) {
        let Some(menu) = self.menu.clone() else {
            self.menu_rect = None;
            return;
        };
        let Some(item) = self.store.get(&menu.item_id).cloned() else {
            self.menu = None;
            self.menu_rect = None;
            return;
        };
        let theme = self.theme;
        let win = self.window_logical_rect();
        let win_rect =
            Rect::from_min_size(Pos2::ZERO, Vec2::new(win.width as f32, win.height as f32));

        if menu.note_mode {
            let width = 244.0;
            let height = 162.0;
            let pos = clamp_menu_pos(menu.pos, width, height, win_rect);
            let mut draft = self.note_draft.clone();
            let mut close = false;
            let mut save = false;
            let mut remove = false;
            let mut focus_now = self.note_focus;
            egui::Area::new(egui::Id::new("note-editor"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                    let painter = ui.painter().clone();
                    painter.rect(
                        rect,
                        CornerRadius::same(14),
                        theme::BG_ELEVATED,
                        Stroke::new(1.0, theme::HAIRLINE_STRONG),
                        StrokeKind::Inside,
                    );
                    let title = if item.note.is_some() {
                        self.t("menu.editNote")
                    } else {
                        self.t("menu.addNote")
                    };
                    let title_g = theme::layout_single(
                        ui,
                        &title,
                        theme.semi(12.5),
                        theme::TEXT,
                        width - 28.0,
                    );
                    painter.galley(
                        Pos2::new(rect.left() + 14.0, rect.top() + 12.0),
                        title_g,
                        theme::TEXT,
                    );
                    let input = Rect::from_min_size(
                        Pos2::new(rect.left() + 12.0, rect.top() + 38.0),
                        Vec2::new(width - 24.0, 36.0),
                    );
                    painter.rect(
                        input,
                        CornerRadius::same(9),
                        theme::BG_INPUT,
                        Stroke::new(1.0, theme::alpha(theme::ACCENT_LIGHT, 130)),
                        StrokeKind::Inside,
                    );
                    let text_rect = input.shrink2(Vec2::new(8.0, 4.0));
                    let hint = self.t("menu.notePlaceholder");
                    let edit = egui::TextEdit::singleline(&mut draft)
                        .frame(egui::Frame::NONE)
                        .hint_text(
                            egui::RichText::new(hint)
                                .color(theme::TEXT_4)
                                .font(theme.ui(12.0)),
                        )
                        .font(theme.ui(12.0))
                        .text_color(theme::TEXT)
                        .margin(egui::Margin::symmetric(0, 8))
                        .desired_width(f32::INFINITY)
                        .char_limit(edge_drop_core::store::NOTE_MAX);
                    let resp = ui.put(text_rect, edit);
                    if focus_now {
                        resp.request_focus();
                        focus_now = false;
                    }
                    let hint_g = theme::layout_single(
                        ui,
                        &self.t("menu.noteHint"),
                        theme.ui(10.5),
                        theme::TEXT_4,
                        width - 28.0,
                    );
                    painter.galley(
                        Pos2::new(rect.left() + 14.0, input.bottom() + 7.0),
                        hint_g,
                        theme::TEXT_4,
                    );
                    let btn_y = rect.bottom() - 38.0;
                    let remove_label = self.t("menu.removeNote");
                    if item.note.is_some()
                        && widgets::button(
                            ui,
                            Rect::from_min_size(
                                Pos2::new(rect.left() + 12.0, btn_y),
                                Vec2::new(78.0, 28.0),
                            ),
                            "note-remove",
                            &ButtonSpec::label(&remove_label, theme.med(11.0), BtnKind::Danger),
                            true,
                        )
                        .clicked()
                    {
                        remove = true;
                    }
                    let cancel_label = self.t("menu.cancel");
                    let cancel_rect = Rect::from_min_size(
                        Pos2::new(rect.right() - 12.0 - 128.0, btn_y),
                        Vec2::new(58.0, 28.0),
                    );
                    if widgets::button(
                        ui,
                        cancel_rect,
                        "note-cancel",
                        &ButtonSpec::label(&cancel_label, theme.med(11.0), BtnKind::Surface),
                        true,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                    let save_label = self.t("menu.save");
                    let save_rect = Rect::from_min_size(
                        Pos2::new(rect.right() - 12.0 - 64.0, btn_y),
                        Vec2::new(64.0, 28.0),
                    );
                    if widgets::button(
                        ui,
                        save_rect,
                        "note-save",
                        &ButtonSpec::label(&save_label, theme.med(11.0), BtnKind::Primary),
                        true,
                    )
                    .clicked()
                    {
                        save = true;
                    }
                    if ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) && resp.has_focus() {
                        save = true;
                    }
                    self.menu_rect = Some(rect);
                });
            self.note_draft = draft;
            self.note_focus = focus_now;
            if remove {
                self.set_note(&item.id, None);
            } else if save {
                let value = self.note_draft.trim().to_string();
                let note = if value.is_empty() { None } else { Some(value) };
                self.set_note(&item.id, note);
            } else if close {
                self.menu = None;
                self.note_focus = false;
            }
            return;
        }

        let entries = menu_entries(self, &item);
        let width = 222.0;
        let mut height = 8.0;
        for e in &entries {
            height += if e.separator { 9.0 } else { 32.0 };
        }
        height += 8.0;
        let pos = clamp_menu_pos(menu.pos, width, height, win_rect);
        let mut chosen: Option<MenuAction> = None;
        egui::Area::new(egui::Id::new("card-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect(
                    rect,
                    CornerRadius::same(14),
                    theme::BG_ELEVATED,
                    Stroke::new(1.0, theme::HAIRLINE_STRONG),
                    StrokeKind::Inside,
                );
                let mut y = rect.top() + 8.0;
                for (i, e) in entries.iter().enumerate() {
                    if e.separator {
                        painter.line_segment(
                            [
                                Pos2::new(rect.left() + 12.0, y + 4.0),
                                Pos2::new(rect.right() - 12.0, y + 4.0),
                            ],
                            Stroke::new(1.0, theme::HAIRLINE),
                        );
                        y += 9.0;
                        continue;
                    }
                    let row = Rect::from_min_size(
                        Pos2::new(rect.left() + 5.0, y),
                        Vec2::new(width - 10.0, 32.0),
                    );
                    let resp =
                        ui.interact(row, ui.scope_id().with(("menu-item", i)), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        theme::fill(ui.painter(), row, 9.0, theme::BG_CHIP);
                    }
                    let fg = if e.danger {
                        theme::DANGER
                    } else if resp.hovered() {
                        theme::TEXT
                    } else {
                        theme::TEXT_2
                    };
                    if let Some(icon) = e.icon {
                        icons::draw(
                            ui.painter(),
                            icon,
                            Rect::from_center_size(
                                Pos2::new(row.left() + 18.0, row.center().y),
                                Vec2::splat(15.0),
                            ),
                            fg,
                            1.6,
                        );
                    }
                    let g = theme::layout_single(ui, &e.label, theme.med(12.0), fg, width - 56.0);
                    ui.painter().galley(
                        Pos2::new(row.left() + 36.0, row.center().y - g.size().y / 2.0),
                        g,
                        fg,
                    );
                    if resp.clicked() {
                        if let Some(action) = e.action.clone() {
                            chosen = Some(action);
                        }
                    }
                    y += 32.0;
                }
                self.menu_rect = Some(rect);
            });
        if let Some(action) = chosen {
            if !matches!(action, MenuAction::EditNote) {
                self.menu = None;
                self.note_focus = false;
            }
            apply_menu_action(self, ctx, &item, action);
        }
    }

    pub fn draw_clear_menu(&mut self, ctx: &Context) {
        if !self.clear_menu_open {
            self.clear_menu_rect = None;
            return;
        }
        let theme = self.theme;
        let win = self.window_logical_rect();
        let win_rect =
            Rect::from_min_size(Pos2::ZERO, Vec2::new(win.width as f32, win.height as f32));
        let width = 196.0;
        let height = 8.0 + 32.0 * 4.0 + 9.0 + 8.0;
        let anchor = self.clear_anchor.unwrap_or(Pos2::new(20.0, 200.0));
        let pos = clamp_menu_pos(anchor, width, height, win_rect);
        let now = edge_drop_core::ids::now_ms();
        let armed = self.clear_armed_at.is_some_and(|at| now - at < 3000);
        if self.clear_armed_at.is_some() && !armed {
            self.clear_armed_at = None;
        }
        let armed_now = self.clear_armed_at.is_some();
        let entries: Vec<(Icon, String, Option<u32>, bool)> = vec![
            (Icon::Clock, self.t("item.clearLast1h"), Some(1), false),
            (Icon::Clock, self.t("item.clearLast6h"), Some(6), false),
            (Icon::Clock, self.t("item.clearLast24h"), Some(24), false),
            (
                Icon::Trash,
                if armed_now {
                    self.t("item.clearAllConfirm")
                } else {
                    self.t("item.clearAll")
                },
                Some(0),
                true,
            ),
        ];
        let mut chosen: Option<u32> = None;
        egui::Area::new(egui::Id::new("clear-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect(
                    rect,
                    CornerRadius::same(14),
                    theme::BG_ELEVATED,
                    Stroke::new(1.0, theme::HAIRLINE_STRONG),
                    StrokeKind::Inside,
                );
                let mut y = rect.top() + 8.0;
                for (i, (icon, label, hours, danger)) in entries.iter().enumerate() {
                    if i == 3 {
                        painter.line_segment(
                            [
                                Pos2::new(rect.left() + 12.0, y + 4.0),
                                Pos2::new(rect.right() - 12.0, y + 4.0),
                            ],
                            Stroke::new(1.0, theme::HAIRLINE),
                        );
                        y += 9.0;
                    }
                    let row = Rect::from_min_size(
                        Pos2::new(rect.left() + 5.0, y),
                        Vec2::new(width - 10.0, 32.0),
                    );
                    let resp =
                        ui.interact(row, ui.scope_id().with(("clear-item", i)), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        theme::fill(
                            ui.painter(),
                            row,
                            9.0,
                            if *danger {
                                theme::DANGER_SOFT
                            } else {
                                theme::BG_CHIP
                            },
                        );
                    }
                    let fg = if *danger {
                        theme::DANGER
                    } else if resp.hovered() {
                        theme::TEXT
                    } else {
                        theme::TEXT_2
                    };
                    icons::draw(
                        ui.painter(),
                        *icon,
                        Rect::from_center_size(
                            Pos2::new(row.left() + 18.0, row.center().y),
                            Vec2::splat(14.0),
                        ),
                        fg,
                        1.6,
                    );
                    let g = theme::layout_single(ui, label, theme.med(12.0), fg, width - 56.0);
                    ui.painter().galley(
                        Pos2::new(row.left() + 36.0, row.center().y - g.size().y / 2.0),
                        g,
                        fg,
                    );
                    if resp.clicked() {
                        chosen = *hours;
                    }
                    y += 32.0;
                }
                self.clear_menu_rect = Some(rect);
            });
        if let Some(hours) = chosen {
            if hours == 0 {
                if armed_now {
                    self.clear_recent(0);
                    self.clear_menu_open = false;
                    self.clear_armed_at = None;
                } else {
                    self.clear_armed_at = Some(now);
                }
            } else {
                self.clear_recent(hours);
                self.clear_menu_open = false;
                self.clear_armed_at = None;
            }
        }
    }

    pub fn draw_language_menu(&mut self, ctx: &Context) {
        if !self.lang_menu_open {
            self.lang_menu_rect = None;
            return;
        }
        let theme = self.theme;
        let win = self.window_logical_rect();
        let win_rect =
            Rect::from_min_size(Pos2::ZERO, Vec2::new(win.width as f32, win.height as f32));
        let width = 268.0;
        let max_height = 306.0;
        let anchor = self.lang_anchor.unwrap_or(Pos2::new(20.0, 120.0));
        let pos = clamp_menu_pos(anchor, width, max_height, win_rect);
        let mut entries: Vec<(String, String, String)> = Vec::new();
        entries.push((
            "system".into(),
            self.t("behaviour.systemDefault"),
            String::new(),
        ));
        for lang in i18n::languages() {
            if lang.code == "system" {
                continue;
            }
            let native = if lang.native_name.trim().is_empty() {
                lang.name.clone()
            } else {
                lang.native_name.clone()
            };
            entries.push((lang.code.clone(), native, lang.name.clone()));
        }
        let current = self.settings.language.clone();
        let mut chosen: Option<String> = None;
        egui::Area::new(egui::Id::new("language-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(width, max_height), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect(
                    rect,
                    CornerRadius::same(14),
                    theme::BG_ELEVATED,
                    Stroke::new(1.0, theme::HAIRLINE_STRONG),
                    StrokeKind::Inside,
                );
                let inner = rect.shrink2(Vec2::new(6.0, 6.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_clip_rect(inner);
                        egui::ScrollArea::vertical()
                            .id_salt("language-list")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(inner.width());
                                for (code, native, english) in &entries {
                                    let row = ui.allocate_exact_size(
                                        Vec2::new(inner.width(), 32.0),
                                        Sense::click(),
                                    );
                                    let (row_rect, resp) = row;
                                    let selected = *code == current;
                                    if resp.hovered() {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        theme::fill(ui.painter(), row_rect, 8.0, theme::BG_CHIP);
                                    } else if selected {
                                        theme::fill(
                                            ui.painter(),
                                            row_rect,
                                            8.0,
                                            theme::ACCENT_SOFT,
                                        );
                                    }
                                    let fg = if selected { theme::TEXT } else { theme::TEXT_2 };
                                    let g = theme::layout_single(
                                        ui,
                                        native,
                                        theme.med(12.0),
                                        fg,
                                        inner.width() - 60.0,
                                    );
                                    ui.painter().galley(
                                        Pos2::new(
                                            row_rect.left() + 10.0,
                                            row_rect.center().y - g.size().y / 2.0,
                                        ),
                                        g,
                                        fg,
                                    );
                                    if !english.is_empty() && english != native {
                                        let eg = theme::layout_single(
                                            ui,
                                            english,
                                            theme.ui(10.0),
                                            theme::TEXT_4,
                                            80.0,
                                        );
                                        ui.painter().galley(
                                            Pos2::new(
                                                row_rect.right() - eg.size().x - 26.0,
                                                row_rect.center().y - eg.size().y / 2.0,
                                            ),
                                            eg,
                                            theme::TEXT_4,
                                        );
                                    }
                                    if selected {
                                        icons::draw(
                                            ui.painter(),
                                            Icon::Check,
                                            Rect::from_center_size(
                                                Pos2::new(
                                                    row_rect.right() - 12.0,
                                                    row_rect.center().y,
                                                ),
                                                Vec2::splat(12.0),
                                            ),
                                            theme::ACCENT_LIGHT,
                                            1.8,
                                        );
                                    }
                                    if resp.clicked() {
                                        chosen = Some(code.clone());
                                    }
                                }
                            });
                    },
                );
                self.lang_menu_rect = Some(rect);
            });
        if let Some(code) = chosen {
            self.lang_menu_open = false;
            if code != self.settings.language {
                self.patch_settings(ctx, |s| s.language = code);
            }
        }
    }

    pub fn draw_style_menu(&mut self, ctx: &Context) {
        if !self.style_menu_open {
            self.style_menu_rect = None;
            return;
        }
        let theme = self.theme;
        let win = self.window_logical_rect();
        let win_rect =
            Rect::from_min_size(Pos2::ZERO, Vec2::new(win.width as f32, win.height as f32));
        let width = 214.0;
        let height = 8.0 + 4.0 * 34.0 + 8.0;
        let anchor = self.style_anchor.unwrap_or(Pos2::new(20.0, 120.0));
        let pos = clamp_menu_pos(anchor, width, height, win_rect);
        let options = [
            (CopyIndicatorStyle::Logo, Icon::Logo, "appearance.logoStyle"),
            (
                CopyIndicatorStyle::Check,
                Icon::Check,
                "appearance.tickStyle",
            ),
            (CopyIndicatorStyle::Copy, Icon::Copy, "appearance.copyStyle"),
            (
                CopyIndicatorStyle::Sparkle,
                Icon::Sparkle,
                "appearance.sparkleStyle",
            ),
        ];
        let mut chosen: Option<CopyIndicatorStyle> = None;
        egui::Area::new(egui::Id::new("style-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect(
                    rect,
                    CornerRadius::same(14),
                    theme::BG_ELEVATED,
                    Stroke::new(1.0, theme::HAIRLINE_STRONG),
                    StrokeKind::Inside,
                );
                let mut y = rect.top() + 8.0;
                for (i, (style, icon, key)) in options.iter().enumerate() {
                    let row = Rect::from_min_size(
                        Pos2::new(rect.left() + 5.0, y),
                        Vec2::new(width - 10.0, 34.0),
                    );
                    let resp =
                        ui.interact(row, ui.scope_id().with(("style-item", i)), Sense::click());
                    let selected = self.settings.copy_indicator_style == *style;
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        theme::fill(ui.painter(), row, 9.0, theme::BG_CHIP);
                    } else if selected {
                        theme::fill(ui.painter(), row, 9.0, theme::ACCENT_SOFT);
                    }
                    let fg = if selected { theme::TEXT } else { theme::TEXT_2 };
                    icons::draw(
                        ui.painter(),
                        *icon,
                        Rect::from_center_size(
                            Pos2::new(row.left() + 20.0, row.center().y),
                            Vec2::splat(15.0),
                        ),
                        if selected { theme::ACCENT_LIGHT } else { fg },
                        1.7,
                    );
                    let label = self.t(key);
                    let g = theme::layout_single(ui, &label, theme.med(12.0), fg, width - 72.0);
                    ui.painter().galley(
                        Pos2::new(row.left() + 40.0, row.center().y - g.size().y / 2.0),
                        g,
                        fg,
                    );
                    if selected {
                        icons::draw(
                            ui.painter(),
                            Icon::Check,
                            Rect::from_center_size(
                                Pos2::new(row.right() - 14.0, row.center().y),
                                Vec2::splat(12.0),
                            ),
                            theme::ACCENT_LIGHT,
                            1.8,
                        );
                    }
                    if resp.clicked() {
                        chosen = Some(*style);
                    }
                    y += 34.0;
                }
                self.style_menu_rect = Some(rect);
            });
        if let Some(style) = chosen {
            self.style_menu_open = false;
            self.patch_settings(ctx, |s| s.copy_indicator_style = style);
        }
    }

    pub fn draw_onboarding(&mut self, ui: &mut Ui, ctx: &Context, _full: Rect) {
        let Some(page) = self.onboarding_page else {
            return;
        };
        let theme = self.theme;
        let panel = self.geometry.panel_in_window(false);
        let panel_rect = Rect::from_min_size(
            Pos2::new(panel.x as f32, panel.y as f32),
            Vec2::new(panel.width as f32, panel.height as f32),
        );
        let pages = [
            (
                "onboarding.welcomeTitle",
                "onboarding.welcomeDesc",
                Icon::Logo,
            ),
            (
                "onboarding.collectTitle",
                "onboarding.collectDesc",
                Icon::Copy,
            ),
            (
                "onboarding.dropInTitle",
                "onboarding.dropInDesc",
                Icon::Download,
            ),
            (
                "onboarding.dragTitle",
                "onboarding.dragDesc",
                Icon::External,
            ),
            (
                "onboarding.stacksTitle",
                "onboarding.stacksDesc",
                Icon::Files,
            ),
            (
                "onboarding.previewTitle",
                "onboarding.previewDesc",
                Icon::Eye,
            ),
            ("onboarding.findTitle", "onboarding.findDesc", Icon::Search),
            (
                "onboarding.configTitle",
                "onboarding.configDesc",
                Icon::Sliders,
            ),
        ];
        let total = pages.len();
        let page = page.min(total - 1);
        let (title_key, desc_key, icon) = pages[page];
        let title = self.t(title_key);
        let desc = self.t(desc_key);
        let mut next = false;
        let mut back = false;
        let mut skip = false;
        let mut started = false;

        egui::Area::new(egui::Id::new("onboarding"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel_rect.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(panel_rect.size(), Sense::click());
                let painter = ui.painter().clone();
                painter.rect(
                    rect,
                    CornerRadius {
                        nw: if self.settings.stick_position == StickPosition::Left {
                            0
                        } else {
                            24
                        },
                        sw: if self.settings.stick_position == StickPosition::Left {
                            0
                        } else {
                            24
                        },
                        ne: if self.settings.stick_position == StickPosition::Right {
                            0
                        } else {
                            24
                        },
                        se: if self.settings.stick_position == StickPosition::Right {
                            0
                        } else {
                            24
                        },
                    },
                    theme::BG_PANEL,
                    Stroke::new(1.0, theme::HAIRLINE_STRONG),
                    StrokeKind::Inside,
                );
                let pad = 22.0;
                let x = rect.left() + pad;
                let w = rect.width() - pad * 2.0;
                // Top row: wordmark + skip.
                let logo_rect =
                    Rect::from_min_size(Pos2::new(x, rect.top() + 18.0), Vec2::splat(26.0));
                theme::fill(&painter, logo_rect, 8.0, theme::ACCENT_SOFT);
                icons::draw(
                    &painter,
                    Icon::Logo,
                    Rect::from_center_size(logo_rect.center(), Vec2::splat(15.0)),
                    theme::ACCENT_LIGHT,
                    1.7,
                );
                let brand = "Edge-Drop";
                let brand_g = theme::layout_single(ui, brand, theme.bold(13.5), theme::TEXT, 120.0);
                painter.galley(
                    Pos2::new(
                        logo_rect.right() + 8.0,
                        logo_rect.center().y - brand_g.size().y / 2.0,
                    ),
                    brand_g,
                    theme::TEXT,
                );
                let skip_label = self.t("onboarding.skip");
                let skip_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - pad - 54.0, rect.top() + 18.0),
                    Vec2::new(54.0, 26.0),
                );
                if widgets::button(
                    ui,
                    skip_rect,
                    "ob-skip",
                    &ButtonSpec::label(&skip_label, theme.med(11.5), BtnKind::Ghost),
                    true,
                )
                .clicked()
                {
                    skip = true;
                }

                // Illustration tile.
                let art = Rect::from_min_size(Pos2::new(x, rect.top() + 78.0), Vec2::new(w, 142.0));
                painter.rect(
                    art,
                    CornerRadius::same(20),
                    Color32::from_rgb(13, 13, 18),
                    Stroke::new(1.0, theme::HAIRLINE),
                    StrokeKind::Inside,
                );
                let glow_center = art.center();
                for i in 0..3 {
                    let r = 52.0 - i as f32 * 12.0;
                    painter.circle_filled(
                        glow_center,
                        r,
                        theme::alpha(theme::ACCENT, 16 + i as u8 * 10),
                    );
                }
                let icon_tile = Rect::from_center_size(glow_center, Vec2::splat(62.0));
                theme::fill(&painter, icon_tile, 18.0, Color32::from_rgb(24, 22, 34));
                theme::outline(
                    &painter,
                    icon_tile,
                    18.0,
                    theme::alpha(theme::ACCENT_LIGHT, 120),
                    1.2,
                );
                icons::draw(
                    &painter,
                    icon,
                    Rect::from_center_size(glow_center, Vec2::splat(30.0)),
                    theme::ACCENT_LIGHT,
                    1.7,
                );

                // Title + description.
                let title_g = theme::layout(ui, &title, theme.bold(20.0), theme::TEXT, w, 2);
                let title_rect = theme::galley_at(
                    &painter,
                    Pos2::new(x, art.bottom() + 22.0),
                    title_g,
                    theme::TEXT,
                );
                let desc_g = theme::layout(ui, &desc, theme.ui(12.5), theme::TEXT_2, w, 5);
                let desc_rect = theme::galley_at(
                    &painter,
                    Pos2::new(x, title_rect.bottom() + 8.0),
                    desc_g,
                    theme::TEXT_2,
                );

                if page == total - 1 {
                    // Pro tips list on the final page.
                    let tips = [
                        self.t("onboarding.proTip1"),
                        self.t("onboarding.proTip2"),
                        self.t("onboarding.proTip3"),
                        self.t("onboarding.proTip4"),
                    ];
                    let mut ty = desc_rect.bottom() + 12.0;
                    for tip in &tips {
                        let g = theme::layout(ui, tip, theme.ui(11.0), theme::TEXT_3, w - 14.0, 2);
                        let dot_pos = Pos2::new(x + 4.0, ty + 7.0);
                        painter.circle_filled(dot_pos, 2.2, theme::ACCENT_LIGHT);
                        let h = g.size().y;
                        painter.galley(Pos2::new(x + 14.0, ty), g, theme::TEXT_3);
                        ty += h + 6.0;
                    }
                }

                // Dots.
                let dots_y = rect.bottom() - 66.0;
                let dot_spacing = 12.0;
                let dots_w = (total as f32 - 1.0) * dot_spacing;
                for i in 0..total {
                    let cx = rect.center().x - dots_w / 2.0 + i as f32 * dot_spacing;
                    if i == page {
                        painter.circle_filled(Pos2::new(cx, dots_y), 3.2, theme::ACCENT_LIGHT);
                    } else {
                        painter.circle_filled(
                            Pos2::new(cx, dots_y),
                            2.4,
                            Color32::from_white_alpha(60),
                        );
                    }
                }

                // Buttons.
                let btn_y = rect.bottom() - 48.0;
                if page > 0 {
                    let back_label = self.t("onboarding.back");
                    let back_rect = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(84.0, 34.0));
                    if widgets::button(
                        ui,
                        back_rect,
                        "ob-back",
                        &ButtonSpec::icon_label(
                            Icon::ChevronLeft,
                            &back_label,
                            theme.med(12.0),
                            BtnKind::Surface,
                        ),
                        true,
                    )
                    .clicked()
                    {
                        back = true;
                    }
                }
                let primary_label = if page + 1 >= total {
                    self.t("onboarding.getStarted")
                } else {
                    self.t("onboarding.next")
                };
                let primary_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - pad - 124.0, btn_y),
                    Vec2::new(124.0, 34.0),
                );
                let primary_icon = if page + 1 >= total {
                    Icon::Check
                } else {
                    Icon::ChevronRight
                };
                if widgets::button(
                    ui,
                    primary_rect,
                    "ob-next",
                    &ButtonSpec::icon_label(
                        primary_icon,
                        &primary_label,
                        theme.med(12.0),
                        BtnKind::Primary,
                    ),
                    true,
                )
                .clicked()
                {
                    if page + 1 >= total {
                        started = true;
                    } else {
                        next = true;
                    }
                }
            });

        if skip || started {
            self.finish_onboarding();
            self.close_shelf();
        } else if next {
            self.onboarding_page = Some((page + 1).min(total - 1));
            ctx.request_repaint();
        } else if back {
            self.onboarding_page = Some(page.saturating_sub(1));
            ctx.request_repaint();
        }
        let _ = ui;
    }
}

fn clamp_menu_pos(pos: Pos2, width: f32, height: f32, bounds: Rect) -> Pos2 {
    let max_x = (bounds.right() - width - 8.0).max(8.0);
    let max_y = (bounds.bottom() - height - 8.0).max(8.0);
    Pos2::new(pos.x.clamp(8.0, max_x), pos.y.clamp(8.0, max_y))
}

use edge_drop_core::settings::StickPosition;
