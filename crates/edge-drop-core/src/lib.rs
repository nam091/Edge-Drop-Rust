//! Pure-Rust core for Edge-Drop, a clipboard shelf that lives on the edge of the screen.
//!
//! This crate holds every piece of behavior that does not need an operating system:
//! the clipboard item model and history store, content signatures, offline link
//! detection and previews, color parsing, code detection, search, formatting,
//! translations, emoji metadata, display geometry and the edge-hover state machine.
//! The platform crate adds Win32 clipboard/tray/hotkey/window integration and the
//! app crate draws the shelf with egui.

pub mod clipboard_rules;
pub mod code_detect;
pub mod color;
pub mod edge_hover;
pub mod emoji;
pub mod file_kind;
pub mod format;
pub mod geometry;
pub mod hotkey;
pub mod i18n;
pub mod ids;
pub mod link_text;
pub mod model;
pub mod search;
pub mod settings;
pub mod signature;
pub mod store;
pub mod url_preview;
pub mod url_preview_data;
