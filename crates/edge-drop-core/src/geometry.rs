//! Screen layout for the shelf: which edge it docks to, where the panel sits
//! on the work area, the invisible hover trigger strip, and the preview flyout.

use crate::model::Rect;
use crate::settings::{Settings, StickPosition, TriggerAlignment};

/// Width of the clipboard shelf panel (logical pixels).
pub const PANEL_WIDTH: f64 = 340.0;
/// Width of the preview flyout column next to the shelf.
pub const FLYOUT_WIDTH: f64 = 440.0;
/// Gap between the shelf and its preview flyout.
pub const FLYOUT_GAP: f64 = 12.0;
/// Total width the preview adds to the window.
pub const FLYOUT_TOTAL: f64 = FLYOUT_WIDTH + FLYOUT_GAP;
/// Height of the horizontal shelf when docked to the top edge.
pub const TOP_PANEL_HEIGHT: f64 = 320.0;
/// Height of the preview flyout when docked to the top edge.
pub const TOP_FLYOUT_HEIGHT: f64 = 420.0;
/// Total height the preview adds when docked to the top edge.
pub const TOP_FLYOUT_TOTAL: f64 = TOP_FLYOUT_HEIGHT + FLYOUT_GAP;
/// Widest the horizontal dock may get.
pub const HORIZONTAL_DOCK_MAX: f64 = 1080.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HorizontalDockMetrics {
    pub dock_width: f64,
    pub dock_x: f64,
    pub dock_center_x: f64,
    pub trigger_width: f64,
    pub trigger_left: f64,
    pub trigger_right: f64,
}

/// Layout metrics for a shelf docked to the top edge.
pub fn horizontal_dock_metrics(
    display_width: f64,
    horizontal_offset: f64,
    hot_zone_height: f64,
    trigger_alignment: TriggerAlignment,
) -> HorizontalDockMetrics {
    let dock_width = (display_width - 60.0).clamp(240.0, HORIZONTAL_DOCK_MAX);
    let pad = if display_width >= dock_width + 60.0 {
        30.0
    } else {
        0.0
    };
    let min_x = pad;
    let max_x = (display_width - dock_width - pad).max(min_x);
    let h_offset = horizontal_offset.clamp(0.0, 1.0);
    let dock_x = min_x + ((max_x - min_x) * h_offset).round();
    let dock_center_x = dock_x + dock_width / 2.0;
    let trigger_width = if hot_zone_height >= 0.55 {
        575.0
    } else if hot_zone_height >= 0.35 {
        400.0
    } else {
        275.0
    };
    let (trigger_left, trigger_right) = match trigger_alignment {
        TriggerAlignment::Top | TriggerAlignment::Left => (dock_x, dock_x + trigger_width),
        TriggerAlignment::Bottom | TriggerAlignment::Right => {
            (dock_x + dock_width - trigger_width, dock_x + dock_width)
        }
        TriggerAlignment::Center => (
            dock_center_x - trigger_width / 2.0,
            dock_center_x + trigger_width / 2.0,
        ),
    };
    HorizontalDockMetrics {
        dock_width,
        dock_x,
        dock_center_x,
        trigger_width,
        trigger_left,
        trigger_right,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TriggerZone {
    /// Left or right dock: trigger strip spans a y range at the screen edge.
    Vertical { top: f64, bottom: f64 },
    /// Top dock: trigger strip spans an x range along the top edge.
    Horizontal { left: f64, right: f64 },
}

/// Full screen layout of the shelf for one display's work area.
#[derive(Clone, Debug, PartialEq)]
pub struct ShelfGeometry {
    pub work: Rect,
    /// The shelf panel in screen coordinates.
    pub panel: Rect,
    pub trigger_zone: TriggerZone,
    /// Screen y of the panel's vertical center.
    pub mid_y: f64,
    /// Half the panel height plus the 24px vertical keep-open margin.
    pub panel_half_h: f64,
    pub panel_width: f64,
    pub top_panel_height: f64,
    pub dock: Option<HorizontalDockMetrics>,
    pub stick_position: StickPosition,
}

impl ShelfGeometry {
    /// The window rectangle in screen coordinates. `preview` widens the window
    /// to hold the flyout column (to the right on the left dock, to the left on
    /// the right dock, and below the panel on the top dock).
    pub fn window_rect(&self, preview: bool) -> Rect {
        match self.stick_position {
            StickPosition::Left => Rect::new(
                self.panel.x,
                self.panel.y,
                self.panel.width + if preview { FLYOUT_TOTAL } else { 0.0 },
                self.panel.height,
            ),
            StickPosition::Right => {
                let extra = if preview { FLYOUT_TOTAL } else { 0.0 };
                Rect::new(
                    self.panel.x - extra,
                    self.panel.y,
                    self.panel.width + extra,
                    self.panel.height,
                )
            }
            StickPosition::Top => Rect::new(
                self.panel.x,
                self.panel.y,
                self.panel.width,
                self.panel.height + if preview { TOP_FLYOUT_TOTAL } else { 0.0 },
            ),
        }
    }

    /// The preview flyout rectangle in screen coordinates (when preview is open).
    pub fn flyout_rect(&self) -> Rect {
        match self.stick_position {
            StickPosition::Left => Rect::new(
                self.panel.right() + FLYOUT_GAP,
                self.panel.y,
                FLYOUT_WIDTH,
                self.panel.height,
            ),
            StickPosition::Right => Rect::new(
                self.panel.x - FLYOUT_GAP - FLYOUT_WIDTH,
                self.panel.y,
                FLYOUT_WIDTH,
                self.panel.height,
            ),
            StickPosition::Top => Rect::new(
                self.panel.x,
                self.panel.bottom() + FLYOUT_GAP,
                self.panel.width,
                TOP_FLYOUT_HEIGHT,
            ),
        }
    }

    /// Panel rectangle in window-local coordinates.
    pub fn panel_in_window(&self, preview: bool) -> Rect {
        let win = self.window_rect(preview);
        Rect::new(
            self.panel.x - win.x,
            self.panel.y - win.y,
            self.panel.width,
            self.panel.height,
        )
    }

    /// Flyout rectangle in window-local coordinates (when preview is open).
    pub fn flyout_in_window(&self, preview: bool) -> Rect {
        let win = self.window_rect(preview);
        let fly = self.flyout_rect();
        Rect::new(fly.x - win.x, fly.y - win.y, fly.width, fly.height)
    }
}

/// Compute the shelf layout for a display work area and settings.
pub fn compute_shelf(work: Rect, settings: &Settings) -> ShelfGeometry {
    let trigger_px = settings.hot_zone_width.clamp(1.0, 8.0);
    let _ = trigger_px;
    match settings.stick_position {
        StickPosition::Top => {
            let dock = horizontal_dock_metrics(
                work.width,
                settings.horizontal_offset,
                settings.hot_zone_height,
                settings.trigger_alignment,
            );
            let panel = Rect::new(
                work.x + dock.dock_x,
                work.y,
                dock.dock_width,
                TOP_PANEL_HEIGHT.min(work.height),
            );
            ShelfGeometry {
                work,
                panel,
                trigger_zone: TriggerZone::Horizontal {
                    left: work.x + dock.trigger_left,
                    right: work.x + dock.trigger_right,
                },
                mid_y: panel.y + panel.height / 2.0,
                panel_half_h: panel.height / 2.0 + 24.0,
                panel_width: panel.width,
                top_panel_height: panel.height,
                dock: Some(dock),
                stick_position: StickPosition::Top,
            }
        }
        side => {
            let panel_h = (work.height * settings.panel_height).clamp(120.0, work.height);
            let min_y = work.y + panel_h / 2.0;
            let max_y = work.y + work.height - panel_h / 2.0;
            let mid_y = min_y + settings.vertical_offset.clamp(0.0, 1.0) * (max_y - min_y);
            let panel_y = mid_y - panel_h / 2.0;
            let panel_x = match side {
                StickPosition::Right => work.right() - PANEL_WIDTH,
                _ => work.x,
            };
            let panel = Rect::new(panel_x, panel_y, PANEL_WIDTH, panel_h);
            let trigger_h = (work.height * settings.hot_zone_height).min(panel_h);
            let (top, bottom) = match settings.trigger_alignment {
                TriggerAlignment::Top => (panel.y, panel.y + trigger_h),
                TriggerAlignment::Bottom => (panel.bottom() - trigger_h, panel.bottom()),
                _ => (mid_y - trigger_h / 2.0, mid_y + trigger_h / 2.0),
            };
            ShelfGeometry {
                work,
                panel,
                trigger_zone: TriggerZone::Vertical { top, bottom },
                mid_y,
                panel_half_h: panel_h / 2.0 + 24.0,
                panel_width: panel.width,
                top_panel_height: TOP_PANEL_HEIGHT,
                dock: None,
                stick_position: side,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work() -> Rect {
        Rect::new(0.0, 0.0, 1920.0, 1040.0)
    }

    #[test]
    fn left_dock_layout() {
        let s = Settings {
            panel_height: 0.5,
            vertical_offset: 0.5,
            ..Default::default()
        };
        let g = compute_shelf(work(), &s);
        assert_eq!(g.panel.x, 0.0);
        assert_eq!(g.panel.width, PANEL_WIDTH);
        assert_eq!(g.panel.height, 520.0);
        assert_eq!(g.panel.y, 260.0);
        assert_eq!(g.mid_y, 520.0);
        match g.trigger_zone {
            TriggerZone::Vertical { top, bottom } => {
                assert!((top - (520.0 - 130.0)).abs() < 1e-9);
                assert!((bottom - (520.0 + 130.0)).abs() < 1e-9);
            }
            _ => panic!("expected vertical trigger"),
        }
    }

    #[test]
    fn right_dock_and_preview_window() {
        let s = Settings {
            stick_position: StickPosition::Right,
            ..Default::default()
        };
        let g = compute_shelf(work(), &s);
        assert_eq!(g.panel.right(), 1920.0);
        let win = g.window_rect(false);
        assert_eq!(win.right(), 1920.0);
        assert_eq!(win.width, PANEL_WIDTH);
        let win_preview = g.window_rect(true);
        assert_eq!(win_preview.width, PANEL_WIDTH + FLYOUT_TOTAL);
        assert_eq!(win_preview.right(), 1920.0);
        let fly = g.flyout_rect();
        assert_eq!(fly.right(), g.panel.x - FLYOUT_GAP);
        assert_eq!(fly.width, FLYOUT_WIDTH);
        let fly_win = g.flyout_in_window(true);
        assert_eq!(fly_win.x, 0.0);
    }

    #[test]
    fn top_dock_metrics() {
        let m = horizontal_dock_metrics(1920.0, 0.5, 0.25, TriggerAlignment::Center);
        assert_eq!(m.dock_width, 1080.0);
        assert_eq!(m.dock_x, 420.0);
        assert_eq!(m.trigger_width, 275.0);
        assert_eq!(m.trigger_left, 420.0 + 540.0 - 137.5);
        let s = Settings {
            stick_position: StickPosition::Top,
            ..Default::default()
        };
        let g = compute_shelf(work(), &s);
        assert_eq!(g.panel.x, 420.0);
        assert_eq!(g.panel.y, 0.0);
        assert_eq!(g.panel.height, TOP_PANEL_HEIGHT);
        match g.trigger_zone {
            TriggerZone::Horizontal { left, right } => {
                assert_eq!(right - left, 275.0);
            }
            _ => panic!("expected horizontal trigger"),
        }
        let win_preview = g.window_rect(true);
        assert_eq!(win_preview.height, TOP_PANEL_HEIGHT + TOP_FLYOUT_TOTAL);
    }
}
