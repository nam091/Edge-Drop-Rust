//! Small custom-painted controls that match the shelf's visual language.

use egui::{Color32, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

use crate::icons::{self, Icon};
use crate::theme::{self, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Ghost,
    Surface,
    Primary,
    Danger,
}

pub struct ButtonSpec<'a> {
    pub icon: Option<Icon>,
    pub label: Option<&'a str>,
    pub kind: BtnKind,
    pub font: FontId,
    pub icon_size: f32,
}

impl<'a> ButtonSpec<'a> {
    pub fn icon(icon: Icon, kind: BtnKind) -> Self {
        Self {
            icon: Some(icon),
            label: None,
            kind,
            font: FontId::default(),
            icon_size: 16.0,
        }
    }

    pub fn label(label: &'a str, font: FontId, kind: BtnKind) -> Self {
        Self {
            icon: None,
            label: Some(label),
            kind,
            font,
            icon_size: 15.0,
        }
    }

    pub fn icon_label(icon: Icon, label: &'a str, font: FontId, kind: BtnKind) -> Self {
        Self {
            icon: Some(icon),
            label: Some(label),
            kind,
            font,
            icon_size: 15.0,
        }
    }
}

pub fn button(
    ui: &mut Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    spec: &ButtonSpec<'_>,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(id), sense);
    let hovered = enabled && response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, fg) = match spec.kind {
        BtnKind::Ghost => {
            let fill = if pressed {
                Color32::from_white_alpha(36)
            } else if hovered {
                Color32::from_white_alpha(20)
            } else {
                Color32::TRANSPARENT
            };
            (fill, if enabled { theme::TEXT } else { theme::TEXT_4 })
        }
        BtnKind::Surface => {
            let fill = if pressed || hovered {
                theme::ACT_SURFACE_HOVER
            } else {
                theme::ACT_SURFACE
            };
            (fill, if enabled { theme::TEXT } else { theme::TEXT_4 })
        }
        BtnKind::Primary => {
            let fill = if pressed {
                Color32::from_rgb(124, 80, 230)
            } else if hovered {
                Color32::from_rgb(150, 108, 250)
            } else {
                theme::ACCENT
            };
            (fill, Color32::WHITE)
        }
        BtnKind::Danger => {
            let fill = if hovered || pressed {
                theme::DANGER_SOFT
            } else {
                theme::ACT_SURFACE
            };
            (fill, theme::DANGER)
        }
    };
    if fill.a() > 0 {
        theme::fill(painter, rect, 9.0, fill);
    }
    let fg = if enabled { fg } else { theme::TEXT_4 };
    let icon_px = spec.icon_size;
    match (spec.icon, spec.label) {
        (Some(icon), Some(label)) => {
            let galley =
                theme::layout_single(ui, label, spec.font.clone(), fg, rect.width() - 12.0);
            let total = icon_px + 6.0 + galley.size().x;
            let start_x = rect.center().x - total / 2.0;
            let icon_rect = Rect::from_center_size(
                Pos2::new(start_x + icon_px / 2.0, rect.center().y),
                Vec2::splat(icon_px),
            );
            icons::draw(painter, icon, icon_rect, fg, 1.7);
            painter.galley(
                Pos2::new(
                    start_x + icon_px + 6.0,
                    rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                fg,
            );
        }
        (Some(icon), None) => {
            let side = icon_px.min(rect.width()).min(rect.height());
            let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(side));
            icons::draw(painter, icon, icon_rect, fg, 1.7);
        }
        (None, Some(label)) => {
            let galley = theme::layout_single(ui, label, spec.font.clone(), fg, rect.width() - 8.0);
            painter.galley(
                Pos2::new(
                    rect.center().x - galley.size().x / 2.0,
                    rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                fg,
            );
        }
        (None, None) => {}
    }
    response
}

pub fn toggle(
    ui: &mut Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    on: bool,
    enabled: bool,
) -> bool {
    let response = ui.interact(
        rect,
        ui.scope_id().with(id),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let track = Rect::from_center_size(rect.center(), Vec2::new(40.0, 23.0));
    let track_fill = if !enabled {
        Color32::from_white_alpha(14)
    } else if on {
        theme::ACCENT
    } else {
        Color32::from_rgb(48, 48, 54)
    };
    theme::fill(painter, track, 12.0, track_fill);
    let knob_x = if on {
        track.right() - 11.5
    } else {
        track.left() + 11.5
    };
    let knob_color = if enabled {
        Color32::WHITE
    } else {
        Color32::from_white_alpha(90)
    };
    painter.circle_filled(Pos2::new(knob_x, track.center().y), 8.5, knob_color);
    enabled && response.clicked()
}

/// Horizontal slider. Returns Some(new value) while dragging/clicking.
pub fn slider(
    ui: &mut Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: f64,
    min: f64,
    max: f64,
    theme: &Theme,
) -> (Option<f64>, bool) {
    let hit = rect.expand2(Vec2::new(8.0, 8.0));
    let response = ui.interact(hit, ui.scope_id().with(id), Sense::click_and_drag());
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mut changed = None;
    if (response.dragged() || response.clicked()) && (max - min).abs() > f64::EPSILON {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0) as f64;
            let new_value = min + t * (max - min);
            if (new_value - value).abs() > 1e-9 {
                changed = Some(new_value);
            }
        }
    }
    let current = changed.unwrap_or(value);
    let t = ((current - min) / (max - min)).clamp(0.0, 1.0) as f32;
    let painter = ui.painter();
    let track = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - 2.0),
        Vec2::new(rect.width(), 4.0),
    );
    theme::fill(painter, track, 2.0, Color32::from_rgb(48, 48, 54));
    let filled = Rect::from_min_size(track.min, Vec2::new(track.width() * t, 4.0));
    if t > 0.0 {
        theme::fill(painter, filled, 2.0, theme::ACCENT);
    }
    let thumb = Pos2::new(track.left() + track.width() * t, track.center().y);
    let hovered = response.hovered() || response.dragged();
    painter.circle_filled(thumb, if hovered { 8.0 } else { 7.0 }, Color32::WHITE);
    painter.circle_stroke(
        thumb,
        if hovered { 8.0 } else { 7.0 },
        Stroke::new(2.0, theme::ACCENT),
    );
    let _ = theme;
    (changed, response.dragged())
}
