//! Settings view: Behaviour, Position and Appearance tabs.

use edge_drop_core::i18n;
use edge_drop_core::model::{HOVER_OPEN_DELAY_MAX, HOVER_OPEN_DELAY_MIN, HOVER_OPEN_DELAY_STEP};
use edge_drop_core::settings::{CopyIndicatorStyle, StickPosition, TriggerAlignment, UiStyle};
use egui::{
    Color32, Context, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::{App, SettingsTab};
use crate::icons::{self, Icon};
use crate::theme::{self, Theme};
use crate::widgets::{self, BtnKind, ButtonSpec};
use edge_drop_platform::PlatformApi;

const ROW_V_PAD: f32 = 11.0;

fn row_title(ui: &Ui, app: &App, text: &str, width: f32) -> std::sync::Arc<egui::Galley> {
    theme::layout(ui, text, app.theme.semi(13.0), theme::TEXT, width, 2)
}

fn row_desc(ui: &Ui, app: &App, text: &str, width: f32) -> std::sync::Arc<egui::Galley> {
    theme::layout(ui, text, app.theme.ui(11.5), theme::TEXT_3, width, 3)
}

fn paint_row_text(
    ui: &Ui,
    painter: &egui::Painter,
    app: &App,
    rect: Rect,
    title: &str,
    desc: &str,
    text_width: f32,
) -> f32 {
    let title_g = row_title(ui, app, title, text_width);
    let title_rect = theme::galley_at(
        painter,
        Pos2::new(rect.left(), rect.top() + ROW_V_PAD),
        title_g,
        theme::TEXT,
    );
    if desc.is_empty() {
        return title_rect.bottom();
    }
    let desc_g = row_desc(ui, app, desc, text_width);
    let desc_rect = theme::galley_at(
        painter,
        Pos2::new(rect.left(), title_rect.bottom() + 3.0),
        desc_g,
        theme::TEXT_3,
    );
    desc_rect.bottom()
}

fn divider(painter: &egui::Painter, x: f32, y: f32, width: f32) {
    painter.line_segment(
        [Pos2::new(x, y), Pos2::new(x + width, y)],
        Stroke::new(1.0, theme::HAIRLINE),
    );
}

fn pill_control(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    options: &[(String, String)],
    selected: &str,
    theme: &Theme,
    enabled: bool,
) -> Option<String> {
    if options.is_empty() || !enabled {
        // Still paint disabled pills.
    }
    let n = options.len() as f32;
    let gap = 5.0;
    let avail = rect.width() - gap * (n - 1.0);
    let mut widths: Vec<f32> = Vec::new();
    for (_, label) in options {
        let g = theme::layout_single(ui, label, theme.med(11.5), theme::TEXT, 200.0);
        widths.push((g.size().x + 20.0).max(48.0));
    }
    let total: f32 = widths.iter().sum();
    let scale = if total > avail && total > 0.0 {
        avail / total
    } else {
        1.0
    };
    let extra = if total * scale < avail {
        (avail - total * scale) / n
    } else {
        0.0
    };
    let mut x = rect.left();
    let mut chosen = None;
    for (i, (key, label)) in options.iter().enumerate() {
        let w = widths[i] * scale + extra;
        let pill = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, rect.height()));
        x += w + gap;
        let is_selected = key == selected;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(pill, ui.scope_id().with((id, key.as_str())), sense);
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let painter = ui.painter();
        let fill = if !enabled {
            Color32::from_white_alpha(8)
        } else if is_selected {
            theme::ACCENT_SOFT
        } else if resp.hovered() {
            theme::BG_CHIP
        } else {
            theme::BG_INPUT
        };
        let stroke_color = if is_selected && enabled {
            theme::alpha(theme::ACCENT_LIGHT, 140)
        } else {
            theme::HAIRLINE
        };
        painter.rect(
            pill,
            CornerRadius::same(9),
            fill,
            Stroke::new(1.0, stroke_color),
            StrokeKind::Inside,
        );
        let fg = if !enabled {
            theme::TEXT_4
        } else if is_selected {
            theme::TEXT
        } else {
            theme::TEXT_2
        };
        let font = if is_selected {
            theme.semi(11.5)
        } else {
            theme.med(11.5)
        };
        let g = theme::layout_single(ui, label, font, fg, pill.width() - 8.0);
        painter.galley(
            Pos2::new(
                pill.center().x - g.size().x / 2.0,
                pill.center().y - g.size().y / 2.0,
            ),
            g,
            fg,
        );
        if enabled && resp.clicked() && !is_selected {
            chosen = Some(key.clone());
        }
    }
    chosen
}

fn capture_hotkey(app: &mut App, ctx: &Context) {
    if !app.recording_hotkey {
        return;
    }
    let events = ctx.input(|i| i.events.clone());
    for event in events {
        if let egui::Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } = event
        {
            let name = format!("{key:?}");
            if name == "Escape" {
                app.recording_hotkey = false;
                return;
            }
            if is_modifier_only(&name) {
                continue;
            }
            let Some(key_token) = egui_key_to_accel(&name) else {
                continue;
            };
            let mut parts: Vec<String> = Vec::new();
            if modifiers.ctrl {
                parts.push("Ctrl".into());
            }
            if modifiers.alt {
                parts.push("Alt".into());
            }
            if modifiers.shift {
                parts.push("Shift".into());
            }
            if modifiers.mac_cmd {
                parts.push("Win".into());
            }
            let is_function = key_token.starts_with('F')
                && key_token.len() <= 3
                && key_token[1..].chars().all(|c| c.is_ascii_digit());
            if parts.is_empty() && !is_function {
                // Show what is being pressed; wait for a modifier combo.
                app.hotkey_draft = key_token;
                continue;
            }
            parts.push(key_token);
            let accel = parts.join("+");
            if edge_drop_core::hotkey::parse_hotkey(&accel).is_some() {
                app.recording_hotkey = false;
                app.hotkey_draft = accel.clone();
                app.patch_settings(ctx, |s| s.toggle_hotkey = accel);
            }
            return;
        }
    }
}

fn is_modifier_only(name: &str) -> bool {
    name.starts_with("Control")
        || name.starts_with("Shift")
        || name.starts_with("Alt")
        || name.starts_with("Super")
        || name.starts_with("Meta")
        || name.starts_with("Command")
        || name == "MacCmd"
}

fn egui_key_to_accel(name: &str) -> Option<String> {
    if name.len() == 1 && name.chars().all(|c| c.is_ascii_uppercase()) {
        return Some(name.to_string());
    }
    if let Some(rest) = name.strip_prefix("Num") {
        if rest.len() == 1 && rest.chars().all(|c| c.is_ascii_digit()) {
            return Some(rest.to_string());
        }
    }
    if let Some(rest) = name.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Some(format!("F{n}"));
            }
        }
    }
    let token = match name {
        "Space" => "Space",
        "Tab" => "Tab",
        "Enter" => "Enter",
        "Backspace" => "Backspace",
        "Delete" => "Delete",
        "Insert" => "Insert",
        "Home" => "Home",
        "End" => "End",
        "PageUp" => "PageUp",
        "PageDown" => "PageDown",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        "Minus" => "-",
        "Equals" => "=",
        "Plus" => "+",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Backtick" => "`",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        _ => return None,
    };
    Some(token.to_string())
}

impl App {
    pub fn draw_settings(&mut self, ui: &mut Ui, ctx: &Context, area: Rect, horizontal: bool) {
        capture_hotkey(self, ctx);
        self.slider_active = false;
        let theme = self.theme;
        let max_col = if horizontal { 720.0 } else { area.width() };
        let col = Rect::from_min_size(
            Pos2::new(area.center().x - max_col / 2.0, area.top()),
            Vec2::new(max_col, area.height()),
        );

        // Tabs.
        let tabs_h = 34.0;
        let tabs_rect = Rect::from_min_size(col.min, Vec2::new(col.width(), tabs_h));
        let options: Vec<(String, String)> = vec![
            ("behaviour".into(), self.t("tabs.behaviour")),
            ("position".into(), self.t("tabs.position")),
            ("appearance".into(), self.t("tabs.appearance")),
        ];
        let current = match self.settings_tab {
            SettingsTab::Behaviour => "behaviour",
            SettingsTab::Position => "position",
            SettingsTab::Appearance => "appearance",
        };
        if let Some(chosen) = pill_control(
            ui,
            tabs_rect,
            "settings-tabs",
            &options,
            current,
            &theme,
            true,
        ) {
            self.settings_tab = match chosen.as_str() {
                "position" => SettingsTab::Position,
                "appearance" => SettingsTab::Appearance,
                _ => SettingsTab::Behaviour,
            };
            self.lang_menu_open = false;
            self.style_menu_open = false;
            self.recording_hotkey = false;
            if self.settings.sound_effects && !self.demo {
                self.platform.play_sound(edge_drop_platform::Sound::Click);
            }
        }

        let content = Rect::from_min_max(Pos2::new(col.left(), col.top() + tabs_h + 8.0), col.max);
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(content)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(content);
                egui::ScrollArea::vertical()
                    .id_salt(("settings-scroll", current))
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(ui, |ui| {
                        let width = ui.available_width();
                        match self.settings_tab {
                            SettingsTab::Behaviour => self.settings_behaviour(ui, ctx, width),
                            SettingsTab::Position => self.settings_position(ui, ctx, width),
                            SettingsTab::Appearance => self.settings_appearance(ui, ctx, width),
                        }
                        ui.add_space(16.0);
                    });
            },
        );
    }

    fn settings_section(&mut self, ui: &mut Ui, width: f32, key: &str) {
        let label = self.t(key).to_uppercase();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
        let g = theme::layout_single(ui, &label, self.theme.bold(10.0), theme::TEXT_4, width);
        ui.painter().galley(
            Pos2::new(rect.left() + 2.0, rect.bottom() - 20.0),
            g,
            theme::TEXT_4,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn settings_toggle(
        &mut self,
        ui: &mut Ui,
        width: f32,
        id: &str,
        title_key: &str,
        desc_key: &str,
        value: bool,
        enabled: bool,
    ) -> bool {
        let desc = self.t(desc_key);
        self.settings_toggle_desc(ui, width, id, title_key, &desc, value, enabled)
    }

    #[allow(clippy::too_many_arguments)]
    fn settings_toggle_desc(
        &mut self,
        ui: &mut Ui,
        width: f32,
        id: &str,
        title_key: &str,
        desc: &str,
        value: bool,
        enabled: bool,
    ) -> bool {
        let theme = self.theme;
        let title = self.t(title_key);
        let control_w = 56.0;
        let text_w = width - control_w - 10.0;
        let title_g = row_title(ui, &*self, &title, text_w);
        let desc_g = row_desc(ui, &*self, desc, text_w);
        let text_h = title_g.size().y + 3.0 + desc_g.size().y;
        let h = text_h.max(26.0) + ROW_V_PAD * 2.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
        let painter = ui.painter().clone();
        paint_row_text(ui, &painter, self, rect, &title, desc, text_w);
        let toggle_rect = Rect::from_center_size(
            Pos2::new(rect.right() - control_w / 2.0 - 2.0, rect.center().y),
            Vec2::new(44.0, 26.0),
        );
        let clicked = widgets::toggle(ui, toggle_rect, id, value, enabled);
        divider(&painter, rect.left(), rect.bottom(), width);
        let _ = theme;
        clicked
    }

    #[allow(clippy::too_many_arguments)]
    fn settings_pills(
        &mut self,
        ui: &mut Ui,
        width: f32,
        id: &str,
        title_key: &str,
        desc_key: &str,
        options: &[(String, String)],
        selected: &str,
        enabled: bool,
    ) -> Option<String> {
        let theme = self.theme;
        let title = self.t(title_key);
        let desc = self.t(desc_key);
        let title_g = row_title(ui, &*self, &title, width);
        let desc_g = row_desc(ui, &*self, &desc, width);
        let h = title_g.size().y + 3.0 + desc_g.size().y + 9.0 + 32.0 + ROW_V_PAD * 2.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
        let painter = ui.painter().clone();
        let bottom = paint_row_text(ui, &painter, self, rect, &title, &desc, width);
        let control =
            Rect::from_min_size(Pos2::new(rect.left(), bottom + 9.0), Vec2::new(width, 32.0));
        let chosen = pill_control(ui, control, id, options, selected, &theme, enabled);
        divider(&painter, rect.left(), rect.bottom(), width);
        chosen
    }

    #[allow(clippy::too_many_arguments)]
    fn settings_slider(
        &mut self,
        ui: &mut Ui,
        width: f32,
        id: &str,
        title_key: &str,
        desc_key: &str,
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        value_label: &str,
        enabled: bool,
    ) -> Option<f64> {
        let theme = self.theme;
        let title = self.t(title_key);
        let desc = self.t(desc_key);
        let value_w = 86.0;
        let text_w = width - value_w - 8.0;
        let title_g = row_title(ui, &*self, &title, text_w);
        let desc_g = row_desc(ui, &*self, &desc, text_w);
        let h = title_g.size().y + 3.0 + desc_g.size().y + 8.0 + 22.0 + ROW_V_PAD * 2.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
        let painter = ui.painter().clone();
        let bottom = paint_row_text(ui, &painter, self, rect, &title, &desc, text_w);
        let label_g = theme::layout_single(
            ui,
            value_label,
            theme.med(11.5),
            if enabled {
                theme::TEXT_2
            } else {
                theme::TEXT_4
            },
            value_w,
        );
        painter.galley(
            Pos2::new(
                rect.right() - label_g.size().x,
                rect.top() + ROW_V_PAD + 1.0,
            ),
            label_g,
            theme::TEXT_2,
        );
        let track = Rect::from_min_size(
            Pos2::new(rect.left() + 6.0, bottom + 12.0),
            Vec2::new(width - 12.0, 16.0),
        );
        let (changed, dragging) = if enabled {
            widgets::slider(ui, track, id, value, min, max, &theme)
        } else {
            // Draw a disabled track.
            let track_line = Rect::from_min_size(
                Pos2::new(track.left(), track.center().y - 2.0),
                Vec2::new(track.width(), 4.0),
            );
            theme::fill(&painter, track_line, 2.0, Color32::from_rgb(38, 38, 42));
            let t = ((value - min) / (max - min)).clamp(0.0, 1.0) as f32;
            painter.circle_filled(
                Pos2::new(
                    track_line.left() + track_line.width() * t,
                    track_line.center().y,
                ),
                7.0,
                Color32::from_rgb(70, 70, 76),
            );
            (None, false)
        };
        if dragging {
            self.slider_active = true;
        }
        divider(&painter, rect.left(), rect.bottom(), width);
        changed.map(|v| {
            if step > 0.0 {
                ((v / step).round() * step).clamp(min, max)
            } else {
                v.clamp(min, max)
            }
        })
    }

    fn settings_behaviour(&mut self, ui: &mut Ui, ctx: &Context, width: f32) {
        let theme = self.theme;
        self.settings_section(ui, width, "groups.general");

        // Language row.
        {
            let title = self.t("behaviour.languageTitle");
            let desc = self.t("behaviour.languageDesc");
            let title_g = row_title(ui, &*self, &title, width);
            let desc_g = row_desc(ui, &*self, &desc, width);
            let h = title_g.size().y + 3.0 + desc_g.size().y + 9.0 + 34.0 + ROW_V_PAD * 2.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
            let painter = ui.painter().clone();
            let bottom = paint_row_text(ui, &painter, self, rect, &title, &desc, width);
            let btn =
                Rect::from_min_size(Pos2::new(rect.left(), bottom + 9.0), Vec2::new(width, 34.0));
            let current_label = self.current_language_label();
            let active = self.lang_menu_open;
            let resp = ui.interact(btn, ui.scope_id().with("lang-select"), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let painter = ui.painter();
            painter.rect(
                btn,
                CornerRadius::same(10),
                if active {
                    theme::ACCENT_SOFT
                } else if resp.hovered() {
                    theme::BG_CHIP
                } else {
                    theme::BG_INPUT
                },
                Stroke::new(
                    1.0,
                    if active {
                        theme::alpha(theme::ACCENT_LIGHT, 150)
                    } else {
                        theme::HAIRLINE
                    },
                ),
                StrokeKind::Inside,
            );
            icons::draw(
                painter,
                Icon::Globe,
                Rect::from_center_size(
                    Pos2::new(btn.left() + 18.0, btn.center().y),
                    Vec2::splat(15.0),
                ),
                theme::TEXT_2,
                1.7,
            );
            let g = theme::layout_single(
                ui,
                &current_label,
                theme.med(12.0),
                theme::TEXT,
                width - 62.0,
            );
            painter.galley(
                Pos2::new(btn.left() + 34.0, btn.center().y - g.size().y / 2.0),
                g,
                theme::TEXT,
            );
            icons::draw(
                painter,
                Icon::ChevronDown,
                Rect::from_center_size(
                    Pos2::new(btn.right() - 18.0, btn.center().y),
                    Vec2::splat(14.0),
                ),
                theme::TEXT_3,
                1.7,
            );
            if resp.clicked() {
                self.lang_menu_open = !self.lang_menu_open;
                self.style_menu_open = false;
                self.lang_anchor = Some(Pos2::new(btn.left(), btn.bottom() + 4.0));
            }
            divider(painter, rect.left(), rect.bottom(), width);
        }

        if self.settings_toggle(
            ui,
            width,
            "set-launch",
            "behaviour.launchAtLoginTitle",
            "behaviour.launchAtLoginDesc",
            self.settings.launch_at_login,
            true,
        ) {
            let next = !self.settings.launch_at_login;
            self.set_launch_at_login(next);
        }

        self.settings_section(ui, width, "groups.hoverActivation");
        if self.settings_toggle(
            ui,
            width,
            "set-incognito",
            "behaviour.incognitoTitle",
            "behaviour.incognitoDesc",
            self.settings.incognito,
            true,
        ) {
            let next = !self.settings.incognito;
            self.patch_settings(ctx, |s| s.incognito = next);
        }
        let hover_desc = if self.settings.hover_activation {
            self.t("behaviour.hoverActivationDescOn")
        } else {
            self.t_args(
                "behaviour.hoverActivationDescOff",
                &[("shortcut", &self.settings.toggle_hotkey)],
            )
        };
        if self.settings_toggle_desc(
            ui,
            width,
            "set-hover",
            "behaviour.hoverActivationTitle",
            &hover_desc,
            self.settings.hover_activation,
            true,
        ) {
            let next = !self.settings.hover_activation;
            self.patch_settings(ctx, |s| s.hover_activation = next);
        }
        let delay_label = if self.settings.hover_open_delay == 0 {
            self.t("behaviour.hoverDelayInstant")
        } else {
            self.t_args(
                "units.ms",
                &[("n", &self.settings.hover_open_delay.to_string())],
            )
        };
        let delay_val = self.settings.hover_open_delay as f64;
        let hover_enabled = self.settings.hover_activation;
        if let Some(v) = self.settings_slider(
            ui,
            width,
            "set-hover-delay",
            "behaviour.hoverDelayTitle",
            "behaviour.hoverDelayDesc",
            delay_val,
            HOVER_OPEN_DELAY_MIN as f64,
            HOVER_OPEN_DELAY_MAX as f64,
            HOVER_OPEN_DELAY_STEP as f64,
            &delay_label,
            hover_enabled,
        ) {
            self.patch_settings(ctx, |s| s.hover_open_delay = v.round() as u32);
        }

        self.settings_section(ui, width, "groups.keyboardShortcut");
        // Hotkey row.
        {
            let title = self.t("behaviour.toggleHotkeyTitle");
            let desc = self.t("behaviour.toggleHotkeyDesc");
            let title_g = row_title(ui, &*self, &title, width);
            let desc_g = row_desc(ui, &*self, &desc, width);
            let h = title_g.size().y + 3.0 + desc_g.size().y + 9.0 + 34.0 + 30.0 + ROW_V_PAD * 2.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
            let painter = ui.painter().clone();
            let bottom = paint_row_text(ui, &painter, self, rect, &title, &desc, width);
            let btn =
                Rect::from_min_size(Pos2::new(rect.left(), bottom + 9.0), Vec2::new(width, 34.0));
            let recording = self.recording_hotkey;
            let resp = ui.interact(btn, ui.scope_id().with("hotkey-recorder"), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let painter = ui.painter();
            painter.rect(
                btn,
                CornerRadius::same(10),
                if recording {
                    theme::ACCENT_SOFT
                } else {
                    theme::BG_INPUT
                },
                Stroke::new(
                    1.0,
                    if recording {
                        theme::alpha(theme::ACCENT_LIGHT, 180)
                    } else if resp.hovered() {
                        theme::HAIRLINE_STRONG
                    } else {
                        theme::HAIRLINE
                    },
                ),
                StrokeKind::Inside,
            );
            if recording {
                let text = self.t("behaviour.hotkeyRecording");
                let g = theme::layout_single(
                    ui,
                    &text,
                    theme.med(12.0),
                    theme::ACCENT_LIGHT,
                    width - 100.0,
                );
                painter.galley(
                    Pos2::new(btn.left() + 14.0, btn.center().y - g.size().y / 2.0),
                    g,
                    theme::ACCENT_LIGHT,
                );
                let cancel_rect = Rect::from_min_size(
                    Pos2::new(btn.right() - 76.0, btn.center().y - 12.0),
                    Vec2::new(66.0, 24.0),
                );
                let label = self.t("behaviour.hotkeyCancel");
                if widgets::button(
                    ui,
                    cancel_rect,
                    "hotkey-cancel",
                    &ButtonSpec::label(&label, theme.med(11.0), BtnKind::Surface),
                    true,
                )
                .clicked()
                {
                    self.recording_hotkey = false;
                }
            } else {
                // Keycaps for the accelerator.
                let accel = self.settings.toggle_hotkey.clone();
                let mut x = btn.left() + 12.0;
                for part in accel.split('+') {
                    let g = theme::layout_single(ui, part, theme.mono(11.5), theme::TEXT, 120.0);
                    let w = g.size().x + 16.0;
                    let cap = Rect::from_min_size(
                        Pos2::new(x, btn.center().y - 11.0),
                        Vec2::new(w, 22.0),
                    );
                    theme::fill(painter, cap, 6.0, Color32::from_rgb(40, 40, 46));
                    theme::outline(painter, cap, 6.0, theme::HAIRLINE_STRONG, 1.0);
                    painter.galley(
                        Pos2::new(
                            cap.center().x - g.size().x / 2.0,
                            cap.center().y - g.size().y / 2.0,
                        ),
                        g,
                        theme::TEXT,
                    );
                    x += w + 4.0;
                }
                let edit_rect = Rect::from_min_size(
                    Pos2::new(btn.right() - 74.0, btn.center().y - 12.0),
                    Vec2::new(62.0, 24.0),
                );
                let edit_label = self.t("behaviour.hotkeyEdit");
                if widgets::button(
                    ui,
                    edit_rect,
                    "hotkey-edit",
                    &ButtonSpec::label(&edit_label, theme.med(11.0), BtnKind::Surface),
                    true,
                )
                .clicked()
                {
                    self.recording_hotkey = true;
                    self.hotkey_draft.clear();
                }
                if resp.clicked() {
                    self.recording_hotkey = true;
                    self.hotkey_draft.clear();
                }
            }
            if self.settings.toggle_hotkey != "Alt+C" && !recording {
                let reset_label = self.t_args("behaviour.hotkeyReset", &[("shortcut", "Alt+C")]);
                let reset_rect = Rect::from_min_size(
                    Pos2::new(rect.left(), btn.bottom() + 6.0),
                    Vec2::new(width, 24.0),
                );
                let reset_resp = ui.interact(
                    reset_rect,
                    ui.scope_id().with("hotkey-reset"),
                    Sense::click(),
                );
                if reset_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let g = theme::layout_single(
                    ui,
                    &reset_label,
                    theme.med(11.0),
                    theme::ACCENT_LIGHT,
                    width,
                );
                ui.painter().galley(
                    Pos2::new(reset_rect.left(), reset_rect.center().y - g.size().y / 2.0),
                    g,
                    theme::ACCENT_LIGHT,
                );
                if reset_resp.clicked() {
                    self.patch_settings(ctx, |s| s.toggle_hotkey = "Alt+C".into());
                }
            }
            divider(&ui.painter().clone(), rect.left(), rect.bottom(), width);
        }

        if self.settings_toggle(
            ui,
            width,
            "set-fullscreen",
            "behaviour.fullscreenProtectionTitle",
            "behaviour.fullscreenProtectionDesc",
            self.settings.suppress_in_fullscreen,
            true,
        ) {
            let next = !self.settings.suppress_in_fullscreen;
            self.patch_settings(ctx, |s| s.suppress_in_fullscreen = next);
        }

        self.settings_section(ui, width, "groups.clipboardBehaviour");
        if self.settings_toggle(
            ui,
            width,
            "set-clear-restart",
            "behaviour.clearUnpinnedTitle",
            "behaviour.clearUnpinnedDesc",
            self.settings.clear_unpinned_on_restart,
            true,
        ) {
            let next = !self.settings.clear_unpinned_on_restart;
            self.patch_settings(ctx, |s| s.clear_unpinned_on_restart = next);
        }
        if self.settings_toggle(
            ui,
            width,
            "set-move-top",
            "behaviour.movePastedToTopTitle",
            "behaviour.movePastedToTopDesc",
            self.settings.move_pasted_to_top,
            true,
        ) {
            let next = !self.settings.move_pasted_to_top;
            self.patch_settings(ctx, |s| s.move_pasted_to_top = next);
        }
        if self.settings_toggle(
            ui,
            width,
            "set-sound",
            "behaviour.soundEffectsTitle",
            "behaviour.soundEffectsDesc",
            self.settings.sound_effects,
            true,
        ) {
            let next = !self.settings.sound_effects;
            self.patch_settings(ctx, |s| s.sound_effects = next);
        }

        self.settings_section(ui, width, "groups.storageCapacity");
        let auto_opts = vec![
            ("0".to_string(), self.t("behaviour.never")),
            ("1".to_string(), "1 h".to_string()),
            ("6".to_string(), "6 h".to_string()),
            ("24".to_string(), "24 h".to_string()),
            ("168".to_string(), "7 d".to_string()),
        ];
        let selected_auto = self.settings.auto_delete_hours.to_string();
        if let Some(chosen) = self.settings_pills(
            ui,
            width,
            "set-auto-delete",
            "behaviour.autoDeleteTitle",
            "behaviour.autoDeleteDesc",
            &auto_opts,
            &selected_auto,
            true,
        ) {
            if let Ok(hours) = chosen.parse::<u32>() {
                self.patch_settings(ctx, |s| s.auto_delete_hours = hours);
            }
        }
        let limit = self.settings.history_limit;
        if let Some(v) = self.settings_slider(
            ui,
            width,
            "set-history-limit",
            "behaviour.capacityTitle",
            "behaviour.capacityDesc",
            limit as f64,
            edge_drop_core::model::HISTORY_LIMIT_MIN as f64,
            edge_drop_core::model::HISTORY_LIMIT_MAX as f64,
            50.0,
            &limit.to_string(),
            true,
        ) {
            self.patch_settings(ctx, |s| s.history_limit = v.round() as u32);
        }
    }

    fn settings_position(&mut self, ui: &mut Ui, ctx: &Context, width: f32) {
        let theme = self.theme;
        self.settings_section(ui, width, "groups.placement");
        let edge_opts = vec![
            ("left".to_string(), self.t("position.leftEdge")),
            ("right".to_string(), self.t("position.rightEdge")),
            ("top".to_string(), self.t("position.topEdge")),
        ];
        let current_edge = match self.settings.stick_position {
            StickPosition::Left => "left",
            StickPosition::Right => "right",
            StickPosition::Top => "top",
        };
        if let Some(chosen) = self.settings_pills(
            ui,
            width,
            "set-edge",
            "position.edgePlacementTitle",
            "position.edgePlacementDesc",
            &edge_opts,
            current_edge,
            true,
        ) {
            let pos = match chosen.as_str() {
                "right" => StickPosition::Right,
                "top" => StickPosition::Top,
                _ => StickPosition::Left,
            };
            self.patch_settings(ctx, |s| s.stick_position = pos);
        }

        // Display picker.
        {
            let title = self.t("position.displayTitle");
            let desc = self.t("position.displayDesc");
            let title_g = row_title(ui, &*self, &title, width);
            let desc_g = row_desc(ui, &*self, &desc, width);
            let h = title_g.size().y + 3.0 + desc_g.size().y + 9.0 + 32.0 + ROW_V_PAD * 2.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
            let painter = ui.painter().clone();
            let bottom = paint_row_text(ui, &painter, self, rect, &title, &desc, width);
            let displays = self.displays.clone();
            let selected_display = self.display.id;
            let opts: Vec<(String, String)> = displays
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    let label = if d.is_primary && displays.len() <= 3 {
                        self.t("position.primaryDisplay")
                    } else {
                        self.t_args("position.displayN", &[("n", &(i + 1).to_string())])
                    };
                    (d.id.to_string(), label)
                })
                .collect();
            let selected = selected_display.to_string();
            let control =
                Rect::from_min_size(Pos2::new(rect.left(), bottom + 9.0), Vec2::new(width, 32.0));
            if let Some(chosen) =
                pill_control(ui, control, "set-display", &opts, &selected, &theme, true)
            {
                if let Ok(id) = chosen.parse::<i64>() {
                    if let Some(display) = self.displays.iter().find(|d| d.id == id).cloned() {
                        let work = display.work_area;
                        let scale = display.scale_factor;
                        self.patch_settings(ctx, |s| {
                            s.stick_display_id = Some(id);
                            s.stick_display_work_area = Some(work);
                            s.stick_display_scale_factor = Some(scale);
                        });
                    }
                }
            }
            divider(&ui.painter().clone(), rect.left(), rect.bottom(), width);
        }

        let is_top = self.settings.stick_position == StickPosition::Top;
        if is_top {
            let h_off = self.settings.horizontal_offset;
            if let Some(v) = self.settings_slider(
                ui,
                width,
                "set-h-offset",
                "position.horizontalPositionTitle",
                "position.horizontalPositionDesc",
                h_off,
                0.0,
                1.0,
                0.05,
                &format!("{:.0}%", h_off * 100.0),
                true,
            ) {
                self.patch_settings(ctx, |s| s.horizontal_offset = v);
            }
        } else {
            let v_off = self.settings.vertical_offset;
            if let Some(v) = self.settings_slider(
                ui,
                width,
                "set-v-offset",
                "position.verticalPositionTitle",
                "position.verticalPositionDesc",
                v_off,
                0.0,
                1.0,
                0.05,
                &format!("{:.0}%", v_off * 100.0),
                true,
            ) {
                self.patch_settings(ctx, |s| s.vertical_offset = v);
            }
        }

        self.settings_section(ui, width, "groups.triggerPosition");
        let align_opts: Vec<(String, String)> = if is_top {
            vec![
                ("left".into(), self.t("position.left")),
                ("center".into(), self.t("position.center")),
                ("right".into(), self.t("position.right")),
            ]
        } else {
            vec![
                ("top".into(), self.t("position.top")),
                ("center".into(), self.t("position.center")),
                ("bottom".into(), self.t("position.bottom")),
            ]
        };
        let current_align = match self.settings.trigger_alignment {
            TriggerAlignment::Top => "top",
            TriggerAlignment::Center => "center",
            TriggerAlignment::Bottom => "bottom",
            TriggerAlignment::Left => "left",
            TriggerAlignment::Right => "right",
        };
        if let Some(chosen) = self.settings_pills(
            ui,
            width,
            "set-align",
            "position.edgeTriggerPositionTitle",
            "position.edgeTriggerPositionDesc",
            &align_opts,
            current_align,
            true,
        ) {
            let align = match chosen.as_str() {
                "top" => TriggerAlignment::Top,
                "bottom" => TriggerAlignment::Bottom,
                "left" => TriggerAlignment::Left,
                "right" => TriggerAlignment::Right,
                _ => TriggerAlignment::Center,
            };
            self.patch_settings(ctx, |s| s.trigger_alignment = align);
        }

        self.settings_section(ui, width, "groups.hoverZoneLength");
        let hz = self.settings.hot_zone_height;
        let hz_label = if hz >= 0.5 {
            self.t("position.thicknessMax")
        } else if hz >= 0.35 {
            self.t("position.medium")
        } else {
            self.t("position.thicknessMin")
        };
        if let Some(v) = self.settings_slider(
            ui,
            width,
            "set-hotzone",
            "position.hoverAreaSizeTitle",
            "position.hoverAreaSizeDesc",
            hz,
            0.2,
            0.6,
            0.05,
            &hz_label,
            true,
        ) {
            self.patch_settings(ctx, |s| s.hot_zone_height = v);
        }
        let hw = self.settings.hot_zone_width;
        if let Some(v) = self.settings_slider(
            ui,
            width,
            "set-hotwidth",
            "position.edgeTriggerThicknessTitle",
            "position.edgeTriggerThicknessDesc",
            hw,
            1.0,
            8.0,
            1.0,
            &format!("{:.0} px", hw),
            true,
        ) {
            self.patch_settings(ctx, |s| s.hot_zone_width = v);
        }

        if !is_top {
            self.settings_section(ui, width, "groups.panelHeight");
            let ph = self.settings.panel_height;
            if let Some(v) = self.settings_slider(
                ui,
                width,
                "set-panel-height",
                "position.panelHeightTitle",
                "position.panelHeightDesc",
                ph,
                0.4,
                1.0,
                0.05,
                &format!("{:.0}%", ph * 100.0),
                true,
            ) {
                self.patch_settings(ctx, |s| s.panel_height = v);
            }
        }

        self.settings_section(ui, width, "groups.locationHint");
        if self.settings_toggle(
            ui,
            width,
            "set-edge-hint",
            "position.edgeLocationHintTitle",
            "position.edgeLocationHintDesc",
            self.settings.show_edge_location_hint,
            true,
        ) {
            let next = !self.settings.show_edge_location_hint;
            self.patch_settings(ctx, |s| s.show_edge_location_hint = next);
        }
    }

    fn settings_appearance(&mut self, ui: &mut Ui, ctx: &Context, width: f32) {
        let theme = self.theme;
        self.settings_section(ui, width, "groups.copyBeacon");
        if self.settings_toggle(
            ui,
            width,
            "set-copy-indicator",
            "appearance.copyIndicatorTitle",
            "appearance.copyIndicatorDesc",
            self.settings.show_copy_indicator,
            true,
        ) {
            let next = !self.settings.show_copy_indicator;
            self.patch_settings(ctx, |s| s.show_copy_indicator = next);
        }

        // Indicator style picker button.
        {
            let title = self.t("appearance.indicatorStyleTitle");
            let desc = self.t("appearance.indicatorStyleDesc");
            let title_g = row_title(ui, &*self, &title, width);
            let desc_g = row_desc(ui, &*self, &desc, width);
            let h = title_g.size().y + 3.0 + desc_g.size().y + 9.0 + 34.0 + ROW_V_PAD * 2.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
            let painter = ui.painter().clone();
            let bottom = paint_row_text(ui, &painter, self, rect, &title, &desc, width);
            let btn =
                Rect::from_min_size(Pos2::new(rect.left(), bottom + 9.0), Vec2::new(width, 34.0));
            let active = self.style_menu_open;
            let resp = ui.interact(btn, ui.scope_id().with("style-select"), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let painter = ui.painter();
            painter.rect(
                btn,
                CornerRadius::same(10),
                if active {
                    theme::ACCENT_SOFT
                } else if resp.hovered() {
                    theme::BG_CHIP
                } else {
                    theme::BG_INPUT
                },
                Stroke::new(
                    1.0,
                    if active {
                        theme::alpha(theme::ACCENT_LIGHT, 150)
                    } else {
                        theme::HAIRLINE
                    },
                ),
                StrokeKind::Inside,
            );
            let icon = style_icon(self.settings.copy_indicator_style);
            icons::draw(
                painter,
                icon,
                Rect::from_center_size(
                    Pos2::new(btn.left() + 18.0, btn.center().y),
                    Vec2::splat(15.0),
                ),
                theme::ACCENT_LIGHT,
                1.7,
            );
            let label = self.style_label(self.settings.copy_indicator_style);
            let g = theme::layout_single(ui, &label, theme.med(12.0), theme::TEXT, width - 62.0);
            painter.galley(
                Pos2::new(btn.left() + 34.0, btn.center().y - g.size().y / 2.0),
                g,
                theme::TEXT,
            );
            icons::draw(
                painter,
                Icon::ChevronDown,
                Rect::from_center_size(
                    Pos2::new(btn.right() - 18.0, btn.center().y),
                    Vec2::splat(14.0),
                ),
                theme::TEXT_3,
                1.7,
            );
            if resp.clicked() {
                self.style_menu_open = !self.style_menu_open;
                self.lang_menu_open = false;
                self.style_anchor = Some(Pos2::new(btn.left(), btn.bottom() + 4.0));
            }
            divider(&ui.painter().clone(), rect.left(), rect.bottom(), width);
        }

        self.settings_section(ui, width, "appearance.typography");
        let scale = self.settings.font_size_scale;
        let size_opts = vec![
            ("0.85".to_string(), self.t("appearance.small")),
            ("1.0".to_string(), self.t("appearance.normal")),
            ("1.08".to_string(), self.t("appearance.medium")),
            ("1.15".to_string(), self.t("appearance.large")),
        ];
        let selected_scale = size_opts
            .iter()
            .min_by(|a, b| {
                let da = (a.0.parse::<f64>().unwrap_or(1.0) - scale).abs();
                let db = (b.0.parse::<f64>().unwrap_or(1.0) - scale).abs();
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(k, _)| k.clone())
            .unwrap_or_else(|| "1.0".into());
        if let Some(chosen) = self.settings_pills(
            ui,
            width,
            "set-font-scale",
            "appearance.textSizeTitle",
            "appearance.textSizeDesc",
            &size_opts,
            &selected_scale,
            true,
        ) {
            if let Ok(v) = chosen.parse::<f64>() {
                self.patch_settings(ctx, |s| s.font_size_scale = v);
            }
        }

        self.settings_section(ui, width, "appearance.cardViewTitle");
        let style_opts = vec![
            ("modern".to_string(), self.t("appearance.modernCards")),
            ("compact".to_string(), self.t("appearance.compactRows")),
        ];
        let current_style = match self.settings.ui_style {
            UiStyle::Modern => "modern",
            UiStyle::Compact => "compact",
        };
        if let Some(chosen) = self.settings_pills(
            ui,
            width,
            "set-ui-style",
            "appearance.cardViewTitle",
            "appearance.cardViewDesc",
            &style_opts,
            current_style,
            true,
        ) {
            let style = if chosen == "compact" {
                UiStyle::Compact
            } else {
                UiStyle::Modern
            };
            self.patch_settings(ctx, |s| s.ui_style = style);
        }
        let _ = theme;
    }

    pub fn current_language_label(&self) -> String {
        let code = self.settings.language.as_str();
        if code.is_empty() || code == "system" {
            return self.t("behaviour.systemDefault");
        }
        for lang in i18n::languages() {
            if lang.code == code {
                if !lang.native_name.trim().is_empty() {
                    return lang.native_name.clone();
                }
                return lang.name.clone();
            }
        }
        code.to_string()
    }

    pub fn style_label(&self, style: CopyIndicatorStyle) -> String {
        match style {
            CopyIndicatorStyle::Logo => self.t("appearance.logoStyle"),
            CopyIndicatorStyle::Check => self.t("appearance.tickStyle"),
            CopyIndicatorStyle::Copy => self.t("appearance.copyStyle"),
            CopyIndicatorStyle::Sparkle => self.t("appearance.sparkleStyle"),
        }
    }
}

pub fn style_icon(style: CopyIndicatorStyle) -> Icon {
    match style {
        CopyIndicatorStyle::Logo => Icon::Logo,
        CopyIndicatorStyle::Check => Icon::Check,
        CopyIndicatorStyle::Copy => Icon::Copy,
        CopyIndicatorStyle::Sparkle => Icon::Sparkle,
    }
}
