//! The "invisible until you approach the edge" state machine.
//!
//! Opening: the cursor must dwell in the thin trigger strip along the docked
//! edge inside the hot zone for `DWELL_MS` (+ the user's open delay).
//! Closing: dead-band hysteresis. While open, the cursor staying inside the
//! panel (or the preview flyout / card menu) keeps it open; leaving it starts a
//! `GRACE_MS` close timer that cancels if the cursor comes back.
//!
//! The state machine is pure: feed it the cursor position (screen coordinates)
//! and the current time; it reports open/interactive transitions.

use crate::geometry::{ShelfGeometry, TriggerZone};
use crate::model::Rect;
use crate::settings::Settings;

pub const TRIGGER_PX: f64 = 3.0;
pub const DWELL_MS: i64 = 40;
pub const GRACE_MS: i64 = 250;
pub const BUFFER_PX: f64 = 30.0;
pub const FLYOUT_BUFFER: f64 = 24.0;
pub const CARD_MENU_BUFFER: f64 = 12.0;
pub const EDGE_HINT_MS: i64 = 450;
pub const POSITION_STAY_MS: i64 = 1750;

/// Everything the state machine needs for one tick.
pub struct EdgeHoverInput<'a> {
    pub now_ms: i64,
    pub cursor: (f64, f64),
    pub geometry: &'a ShelfGeometry,
    pub settings: &'a Settings,
    /// Preview flyout is open (widens the keep-open region).
    pub has_flyout: bool,
    /// Screen rectangle of the preview flyout, when open.
    pub flyout_rect: Option<Rect>,
    /// Screen rectangle of the card context menu / note editor, when open.
    pub menu_rect: Option<Rect>,
    /// A drag gesture holds the shelf open.
    pub drag_active: bool,
    /// A fullscreen app or game is in the foreground.
    pub fullscreen: bool,
    /// A slider is being dragged inside the panel.
    pub slider_active: bool,
    /// Timestamp of the last position/display change, if recent.
    pub position_changed_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EdgeHoverOutput {
    pub open: bool,
    pub interactive: bool,
    /// A beacon pulse should be drawn on the edge to hint the dock position.
    pub edge_hint: bool,
    /// The shelf opened on this tick.
    pub opened: bool,
    /// The shelf closed on this tick.
    pub closed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct EdgeHover {
    open: bool,
    dwell_start: Option<i64>,
    grace_start: Option<i64>,
    edge_hint_until: i64,
    hint_fired: bool,
}

impl EdgeHover {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Open immediately (hotkey, tray, drag-in).
    pub fn force_open(&mut self) -> bool {
        self.dwell_start = None;
        self.grace_start = None;
        let was = self.open;
        self.open = true;
        !was
    }

    /// Close immediately (hotkey, tray, action).
    pub fn force_close(&mut self) -> bool {
        self.dwell_start = None;
        self.grace_start = None;
        let was = self.open;
        self.open = false;
        was
    }

    /// Advance the state machine by one cursor sample.
    pub fn update(&mut self, input: &EdgeHoverInput<'_>) -> EdgeHoverOutput {
        let now = input.now_ms;
        let (cx, cy) = input.cursor;
        let g = input.geometry;
        let s = input.settings;
        let work = g.work;
        let trigger_px = s.hot_zone_width.clamp(1.0, 8.0);
        let hover_enabled = s.hover_activation && !input.fullscreen;

        let mut opened = false;
        let mut closed = false;

        // ── edge hint (when touching the edge away from the hot zone) ──
        let in_edge_near = match (g.stick_position, g.trigger_zone) {
            (crate::settings::StickPosition::Top, _) => {
                cy >= work.y - BUFFER_PX && cy <= work.y + trigger_px + 25.0
            }
            (crate::settings::StickPosition::Right, _) => {
                let dist = work.right() - cx;
                dist >= -BUFFER_PX && dist <= trigger_px + 25.0
            }
            _ => cx >= work.x - BUFFER_PX && cx <= work.x + trigger_px + 25.0,
        };
        if !in_edge_near {
            self.hint_fired = false;
        }
        let in_trigger = |cx: f64, cy: f64| -> bool {
            match (g.stick_position, g.trigger_zone) {
                (crate::settings::StickPosition::Top, TriggerZone::Horizontal { left, right }) => {
                    cy >= work.y - BUFFER_PX
                        && cy <= work.y + trigger_px
                        && cx >= left
                        && cx <= right
                }
                (crate::settings::StickPosition::Right, TriggerZone::Vertical { top, bottom }) => {
                    let dist = work.right() - cx;
                    dist >= -BUFFER_PX && dist <= trigger_px && cy >= top && cy <= bottom
                }
                (_, TriggerZone::Vertical { top, bottom }) => {
                    cx >= work.x - BUFFER_PX
                        && cx <= work.x + trigger_px
                        && cy >= top
                        && cy <= bottom
                }
                (_, TriggerZone::Horizontal { left, right }) => {
                    cy >= work.y - BUFFER_PX
                        && cy <= work.y + trigger_px
                        && cx >= left
                        && cx <= right
                }
            }
        };

        if !self.open {
            let at_trigger = in_trigger(cx, cy);
            if at_trigger && hover_enabled {
                let started = *self.dwell_start.get_or_insert(now);
                let dwell = DWELL_MS + s.hover_open_delay as i64;
                if now - started >= dwell {
                    self.dwell_start = None;
                    self.grace_start = None;
                    self.open = true;
                    opened = true;
                }
            } else {
                self.dwell_start = None;
            }

            if in_edge_near
                && !at_trigger
                && hover_enabled
                && s.show_edge_location_hint
                && !self.hint_fired
            {
                self.hint_fired = true;
                self.edge_hint_until = now + EDGE_HINT_MS;
            }
            let edge_hint = now < self.edge_hint_until;
            return EdgeHoverOutput {
                open: self.open,
                interactive: self.open,
                edge_hint,
                opened,
                closed: false,
            };
        }

        // ── open: decide whether the cursor is still "on" the shelf ──
        self.dwell_start = None;

        // A held drag keeps the shelf open.
        if input.drag_active || input.slider_active {
            self.grace_start = None;
            return self.output(now, false, false);
        }
        // A position/display change keeps it open briefly while things settle.
        if let Some(changed_at) = input.position_changed_at {
            if now - changed_at < POSITION_STAY_MS {
                self.grace_start = None;
                return self.output(now, false, false);
            }
        }
        // The card menu (or its note editor) is part of the shelf while hovered.
        if let Some(menu) = input.menu_rect {
            if cx >= menu.x - CARD_MENU_BUFFER
                && cx <= menu.right() + CARD_MENU_BUFFER
                && cy >= menu.y - CARD_MENU_BUFFER
                && cy <= menu.bottom() + CARD_MENU_BUFFER
            {
                self.grace_start = None;
                return self.output(now, false, false);
            }
        }

        let flyout_reach = input
            .flyout_rect
            .map(|r| match g.stick_position {
                crate::settings::StickPosition::Left => r.right() - g.panel.x,
                crate::settings::StickPosition::Right => g.panel.right() - r.x,
                crate::settings::StickPosition::Top => g.panel.height + r.height,
            })
            .unwrap_or(0.0);
        let wide = if input.has_flyout {
            (g.panel_width + crate::geometry::FLYOUT_TOTAL).max(flyout_reach + 18.0)
        } else {
            g.panel_width
        };
        let keep_open = wide - 15.0;
        let start_close = wide + 20.0;

        let in_flyout = |cx: f64, cy: f64| -> bool {
            match input.flyout_rect {
                Some(r) if input.has_flyout => {
                    cx >= r.x - FLYOUT_BUFFER
                        && cx <= r.right() + FLYOUT_BUFFER
                        && cy >= r.y - FLYOUT_BUFFER
                        && cy <= r.bottom() + FLYOUT_BUFFER
                }
                _ => false,
            }
        };

        let (inside, outside) = match g.stick_position {
            crate::settings::StickPosition::Top => {
                let dist_top = cy - work.y;
                let base_blade_h = g.top_panel_height;
                let keep_depth = base_blade_h;
                let start_close_depth = base_blade_h + 40.0;
                let inside_x = cx >= g.panel.x - BUFFER_PX && cx <= g.panel.right() + BUFFER_PX;
                let outside_x = cx < g.panel.x - (BUFFER_PX + 40.0)
                    || cx > g.panel.right() + (BUFFER_PX + 40.0);
                let inside = (dist_top >= -BUFFER_PX && dist_top <= keep_depth && inside_x)
                    || in_flyout(cx, cy);
                let outside = dist_top > start_close_depth || dist_top < -BUFFER_PX || outside_x;
                (inside, outside)
            }
            crate::settings::StickPosition::Right => {
                let dist = work.right() - cx;
                let in_preview_col = dist > keep_open;
                let inside_y = if in_preview_col {
                    in_flyout(cx, cy)
                } else {
                    cy >= g.mid_y - g.panel_half_h && cy <= g.mid_y + g.panel_half_h
                };
                let inside = dist >= -BUFFER_PX && dist <= keep_open && inside_y;
                let outside = dist > start_close || dist < -BUFFER_PX || !inside_y;
                (inside, outside)
            }
            _ => {
                let dx = cx - g.panel.x;
                let in_preview_col = dx > keep_open;
                let inside_y = if in_preview_col {
                    in_flyout(cx, cy)
                } else {
                    cy >= g.mid_y - g.panel_half_h && cy <= g.mid_y + g.panel_half_h
                };
                let inside = dx >= -BUFFER_PX && dx <= keep_open && inside_y;
                let outside = dx > start_close || dx < -BUFFER_PX || !inside_y;
                (inside, outside)
            }
        };

        if inside {
            self.grace_start = None;
        } else if outside {
            let started = *self.grace_start.get_or_insert(now);
            if now - started >= GRACE_MS {
                self.grace_start = None;
                self.open = false;
                closed = true;
            }
        }

        self.output(now, opened, closed)
    }

    fn output(&self, now: i64, opened: bool, closed: bool) -> EdgeHoverOutput {
        EdgeHoverOutput {
            open: self.open,
            interactive: self.open,
            edge_hint: now < self.edge_hint_until,
            opened,
            closed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::compute_shelf;
    use crate::settings::StickPosition;

    fn setup(position: StickPosition) -> (ShelfGeometry, Settings) {
        let s = Settings {
            stick_position: position,
            ..Default::default()
        };
        let work = Rect::new(0.0, 0.0, 1920.0, 1040.0);
        let g = compute_shelf(work, &s);
        (g, s)
    }

    fn input<'a>(
        now: i64,
        cursor: (f64, f64),
        g: &'a ShelfGeometry,
        s: &'a Settings,
    ) -> EdgeHoverInput<'a> {
        EdgeHoverInput {
            now_ms: now,
            cursor,
            geometry: g,
            settings: s,
            has_flyout: false,
            flyout_rect: None,
            menu_rect: None,
            drag_active: false,
            fullscreen: false,
            slider_active: false,
            position_changed_at: None,
        }
    }

    #[test]
    fn dwell_opens_left_shelf() {
        let (g, s) = setup(StickPosition::Left);
        let mut h = EdgeHover::new();
        // Cursor at the edge, inside the hot zone.
        let out = h.update(&input(1000, (1.0, 520.0), &g, &s));
        assert!(!out.open);
        let out = h.update(&input(1039, (1.0, 520.0), &g, &s));
        assert!(!out.open);
        let out = h.update(&input(1040, (1.0, 520.0), &g, &s));
        assert!(out.open && out.opened && out.interactive);
    }

    #[test]
    fn open_delay_extends_dwell() {
        let (g, mut s) = setup(StickPosition::Left);
        s.hover_open_delay = 200;
        let mut h = EdgeHover::new();
        assert!(!h.update(&input(0, (0.0, 520.0), &g, &s)).open);
        assert!(!h.update(&input(100, (0.0, 520.0), &g, &s)).open);
        assert!(!h.update(&input(239, (0.0, 520.0), &g, &s)).open);
        assert!(h.update(&input(240, (0.0, 520.0), &g, &s)).open);
    }

    #[test]
    fn leaving_edge_cancels_dwell() {
        let (g, s) = setup(StickPosition::Left);
        let mut h = EdgeHover::new();
        h.update(&input(0, (0.0, 520.0), &g, &s));
        h.update(&input(20, (100.0, 520.0), &g, &s));
        assert!(!h.update(&input(60, (0.0, 520.0), &g, &s)).open);
        assert!(h.update(&input(100, (0.0, 520.0), &g, &s)).open);
    }

    #[test]
    fn hysteresis_keeps_open_in_dead_band_then_closes_after_grace() {
        let (g, s) = setup(StickPosition::Left);
        let mut h = EdgeHover::new();
        h.force_open();
        // Inside the blade: stays open.
        let out = h.update(&input(100, (200.0, 520.0), &g, &s));
        assert!(out.open);
        // Dead band (keep_open 325 .. start_close 360): stays open, no timer.
        let out = h.update(&input(120, (350.0, 520.0), &g, &s));
        assert!(out.open);
        // Outside the start-close threshold: grace timer starts.
        let out = h.update(&input(200, (500.0, 520.0), &g, &s));
        assert!(out.open);
        // Returns before grace expires: cancels close.
        let out = h.update(&input(300, (200.0, 520.0), &g, &s));
        assert!(out.open);
        // Leaves again and waits out the grace period.
        h.update(&input(400, (500.0, 520.0), &g, &s));
        let out = h.update(&input(649, (500.0, 520.0), &g, &s));
        assert!(out.open);
        let out = h.update(&input(650, (500.0, 520.0), &g, &s));
        assert!(!out.open && out.closed && !out.interactive);
    }

    #[test]
    fn fullscreen_or_disabled_hover_does_not_open() {
        let (g, s) = setup(StickPosition::Left);
        let mut h = EdgeHover::new();
        let mut inp = input(0, (0.0, 520.0), &g, &s);
        inp.fullscreen = true;
        assert!(!h.update(&inp).open);
        assert!(!h.update(&input(100, (0.0, 520.0), &g, &s)).open);
        let (g2, mut s2) = setup(StickPosition::Left);
        s2.hover_activation = false;
        assert!(!h.update(&input(200, (0.0, 520.0), &g2, &s2)).open);
    }

    #[test]
    fn right_dock_trigger_and_keep_open() {
        let (g, s) = setup(StickPosition::Right);
        let mut h = EdgeHover::new();
        assert!(!h.update(&input(0, (1919.0, 520.0), &g, &s)).open);
        assert!(h.update(&input(40, (1919.0, 520.0), &g, &s)).open);
        // Cursor at x=1700 (220 from right) is inside the panel.
        assert!(h.update(&input(60, (1700.0, 520.0), &g, &s)).open);
        // Cursor at x=1200 is far away.
        h.update(&input(100, (1200.0, 520.0), &g, &s));
        assert!(!h.update(&input(350, (1200.0, 520.0), &g, &s)).open);
    }

    #[test]
    fn top_dock_trigger() {
        let (g, s) = setup(StickPosition::Top);
        let mut h = EdgeHover::new();
        let mid_x = g.panel.x + g.panel.width / 2.0;
        assert!(!h.update(&input(0, (mid_x, 1.0), &g, &s)).open);
        assert!(h.update(&input(40, (mid_x, 1.0), &g, &s)).open);
        // Outside the trigger width: no reopen after closing.
        h.force_close();
        assert!(!h.update(&input(100, (g.panel.x + 5.0, 1.0), &g, &s)).open);
    }

    #[test]
    fn menu_rect_holds_shelf_open() {
        let (g, s) = setup(StickPosition::Left);
        let mut h = EdgeHover::new();
        h.force_open();
        let menu = Rect::new(250.0, 400.0, 220.0, 200.0);
        let mut inp = input(0, (450.0, 500.0), &g, &s);
        inp.menu_rect = Some(menu);
        assert!(h.update(&inp).open);
        let out = h.update(&input(1000, (450.0, 500.0), &g, &s));
        assert!(out.open);
        let out = h.update(&input(1300, (450.0, 500.0), &g, &s));
        assert!(!out.open);
    }
}
