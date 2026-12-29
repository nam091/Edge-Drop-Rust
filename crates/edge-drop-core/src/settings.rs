//! Persisted user settings with the same defaults and clamping rules as the
//! original app, stored as a small JSON object.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::{
    Rect, HISTORY_LIMIT_MAX, HISTORY_LIMIT_MIN, HOVER_OPEN_DELAY_MAX, HOVER_OPEN_DELAY_MIN,
    HOVER_OPEN_DELAY_STEP,
};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum StickPosition {
    Left,
    Right,
    Top,
}

impl StickPosition {
    pub fn label_key(self) -> &'static str {
        match self {
            StickPosition::Left => "position.leftEdge",
            StickPosition::Right => "position.rightEdge",
            StickPosition::Top => "position.triggerZone",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TriggerAlignment {
    Top,
    Center,
    Bottom,
    Left,
    Right,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum UiStyle {
    Modern,
    Compact,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CopyIndicatorStyle {
    Logo,
    Check,
    Copy,
    Sparkle,
}

/// Clamp and snap a stored hover delay to the slider grid.
pub fn normalize_hover_open_delay(value: f64) -> u32 {
    let n = if value.is_finite() { value } else { 0.0 };
    let snapped = ((n / HOVER_OPEN_DELAY_STEP as f64).round() * HOVER_OPEN_DELAY_STEP as f64)
        .clamp(HOVER_OPEN_DELAY_MIN as f64, HOVER_OPEN_DELAY_MAX as f64);
    snapped as u32
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Fraction of the screen height the hot zone occupies (0.2 - 0.6).
    pub hot_zone_height: f64,
    /// Physical thickness (in pixels) of the screen edge hover trigger.
    pub hot_zone_width: f64,
    /// Maximum number of unpinned history items kept.
    pub history_limit: u32,
    /// Fraction of the screen height the panel occupies (0.4 - 1.0).
    pub panel_height: f64,
    /// When true, newly captured items are not recorded.
    pub incognito: bool,
    /// Start minimized when the OS logs in.
    pub launch_at_login: bool,
    /// Reduce motion for the panel animations.
    pub reduce_motion: bool,
    /// Clear unpinned items on app restart.
    pub clear_unpinned_on_restart: bool,
    /// Hours after which unpinned items are automatically purged (0 = Never).
    pub auto_delete_hours: u32,
    /// Visual density of cards.
    pub ui_style: UiStyle,
    /// Whether the welcome tour has been completed.
    pub tutorial_completed: bool,
    /// Welcome tour version the user has finished.
    pub onboarding_version: Option<u32>,
    /// Screen edge the shelf docks to.
    pub stick_position: StickPosition,
    /// Chosen display id, if pinned to a specific monitor.
    pub stick_display_id: Option<i64>,
    /// Persisted work area of the chosen display for cross-reboot matching.
    pub stick_display_work_area: Option<Rect>,
    /// DPI scale factor of the chosen display.
    pub stick_display_scale_factor: Option<f64>,
    /// Suppress edge hover while a fullscreen app or game is active.
    pub suppress_in_fullscreen: bool,
    /// Show the visual edge indicator when something is copied.
    pub show_copy_indicator: bool,
    /// Style of the copy indicator.
    pub copy_indicator_style: CopyIndicatorStyle,
    /// Vertical offset fraction along the screen edge (0 = top, 0.5 = center, 1 = bottom).
    pub vertical_offset: f64,
    /// Horizontal offset fraction along the screen edge for a top dock.
    pub horizontal_offset: f64,
    /// Alignment of the hover trigger strip relative to the shelf.
    pub trigger_alignment: TriggerAlignment,
    /// Illuminate a beacon when touching the edge away from the shelf.
    pub show_edge_location_hint: bool,
    /// Play subtle audio feedback for toggles, sliders and clicks.
    pub sound_effects: bool,
    /// Last version the user opened the changelog for.
    pub last_seen_changelog_version: Option<String>,
    /// When true, hovering near the edge opens the shelf.
    pub hover_activation: bool,
    /// Extra wait (ms) at the edge before a hover opens the shelf.
    pub hover_open_delay: u32,
    /// Font size scale multiplier (0.85 = small, 1.0 = normal, 1.15 = large).
    pub font_size_scale: f64,
    /// Active UI language code (`system` or a code like `en`, `vi`).
    pub language: String,
    /// Pasting an unpinned item moves it to the top of Recent.
    pub move_pasted_to_top: bool,
    /// Global hotkey that toggles the shelf, e.g. `Alt+C`.
    pub toggle_hotkey: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hot_zone_height: 0.25,
            hot_zone_width: 3.0,
            history_limit: 250,
            panel_height: 0.5,
            incognito: false,
            launch_at_login: true,
            reduce_motion: false,
            clear_unpinned_on_restart: false,
            auto_delete_hours: 0,
            ui_style: UiStyle::Modern,
            tutorial_completed: false,
            onboarding_version: None,
            stick_position: StickPosition::Left,
            stick_display_id: None,
            stick_display_work_area: None,
            stick_display_scale_factor: None,
            suppress_in_fullscreen: true,
            show_copy_indicator: true,
            copy_indicator_style: CopyIndicatorStyle::Logo,
            vertical_offset: 0.5,
            horizontal_offset: 0.5,
            trigger_alignment: TriggerAlignment::Center,
            show_edge_location_hint: false,
            sound_effects: true,
            last_seen_changelog_version: None,
            hover_activation: true,
            hover_open_delay: 0,
            font_size_scale: 1.0,
            language: "system".to_string(),
            move_pasted_to_top: true,
            toggle_hotkey: "Alt+C".to_string(),
        }
    }
}

impl Settings {
    /// Clamp and validate every field, mirroring the original store's merge.
    pub fn normalize(&mut self) {
        self.hot_zone_height = self.hot_zone_height.clamp(0.2, 0.6);
        self.hot_zone_width = self.hot_zone_width.clamp(1.0, 8.0);
        self.history_limit = self
            .history_limit
            .clamp(HISTORY_LIMIT_MIN, HISTORY_LIMIT_MAX);
        self.panel_height = self.panel_height.clamp(0.4, 1.0);
        if !self.vertical_offset.is_finite() {
            self.vertical_offset = 0.5;
        }
        self.vertical_offset = self.vertical_offset.clamp(0.0, 1.0);
        if !self.horizontal_offset.is_finite() {
            self.horizontal_offset = 0.5;
        }
        self.horizontal_offset = self.horizontal_offset.clamp(0.0, 1.0);
        self.hover_open_delay = normalize_hover_open_delay(self.hover_open_delay as f64);
        if !self.font_size_scale.is_finite() {
            self.font_size_scale = 1.0;
        }
        self.font_size_scale = self.font_size_scale.clamp(0.85, 1.15);
        if self.language.trim().is_empty() {
            self.language = "system".to_string();
        }
        if self.toggle_hotkey.trim().is_empty() {
            self.toggle_hotkey = "Alt+C".to_string();
        }
        if let Some(scale) = self.stick_display_scale_factor {
            if !scale.is_finite() || scale <= 0.0 {
                self.stick_display_scale_factor = None;
            }
        }
    }

    /// Load settings from JSON, merging the stored fields onto the defaults.
    /// A damaged file falls back to defaults rather than taking the app down.
    pub fn from_json_str(raw: &str) -> Self {
        let Ok(stored) = serde_json::from_str::<serde_json::Value>(raw) else {
            return Self::default();
        };
        let mut base = serde_json::to_value(Self::default()).unwrap_or(serde_json::Value::Null);
        if let (Some(base_map), Some(patch_map)) = (base.as_object_mut(), stored.as_object()) {
            for (key, value) in patch_map {
                base_map.insert(key.clone(), value.clone());
            }
        }
        let mut settings: Settings = serde_json::from_value(base).unwrap_or_default();
        settings.normalize();
        settings
    }

    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(raw) => Self::from_json_str(&raw),
            Err(_) => Self::default(),
        }
    }

    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json_pretty())?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_original() {
        let s = Settings::default();
        assert_eq!(s.history_limit, 250);
        assert_eq!(s.hot_zone_height, 0.25);
        assert_eq!(s.panel_height, 0.5);
        assert_eq!(s.toggle_hotkey, "Alt+C");
        assert!(s.launch_at_login);
        assert!(s.hover_activation);
        assert!(s.move_pasted_to_top);
    }

    #[test]
    fn normalizes_out_of_range_values() {
        let mut s = Settings {
            hot_zone_height: 5.0,
            history_limit: 10,
            vertical_offset: -1.0,
            hover_open_delay: 1234,
            language: "  ".into(),
            ..Default::default()
        };
        s.normalize();
        assert_eq!(s.hot_zone_height, 0.6);
        assert_eq!(s.history_limit, HISTORY_LIMIT_MIN);
        assert_eq!(s.vertical_offset, 0.0);
        assert_eq!(s.hover_open_delay, 1000);
        assert_eq!(s.language, "system");
    }

    #[test]
    fn hover_delay_snaps_to_grid() {
        assert_eq!(normalize_hover_open_delay(0.0), 0);
        assert_eq!(normalize_hover_open_delay(74.0), 50);
        assert_eq!(normalize_hover_open_delay(75.0), 100);
        assert_eq!(normalize_hover_open_delay(9999.0), 1000);
        assert_eq!(normalize_hover_open_delay(-50.0), 0);
        assert_eq!(normalize_hover_open_delay(f64::NAN), 0);
    }

    #[test]
    fn partial_json_keeps_defaults() {
        let s = Settings::from_json_str(r#"{"historyLimit": 500, "stickPosition": "right"}"#);
        assert_eq!(s.history_limit, 500);
        assert_eq!(s.stick_position, StickPosition::Right);
        assert_eq!(s.panel_height, 0.5);
    }

    #[test]
    fn damaged_json_falls_back_to_defaults() {
        let s = Settings::from_json_str("{not json");
        assert_eq!(s, Settings::default());
    }
}
