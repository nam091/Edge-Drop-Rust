//! Operating-system integration for Edge-Drop.
//!
//! On Windows this crate talks to Win32 directly: clipboard formats (text,
//! HTML, PNG/DIB images, CF_HDROP file lists, privacy opt-out flags), global
//! hotkeys, the system tray, startup registration, DPAPI-protected history,
//! auto-paste, OLE drag-out, sounds and monitor geometry. On other platforms
//! it falls back to an in-memory clipboard so the UI and core can be developed
//! and tested anywhere.

pub mod watcher;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::Platform;

#[cfg(not(windows))]
mod fallback;
#[cfg(not(windows))]
pub use fallback::Platform;

use edge_drop_core::clipboard_rules::RawClipboard;
use edge_drop_core::settings::StickPosition;

/// Events raised by background platform services (hotkey, tray, second instance).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformEvent {
    /// Global hotkey pressed.
    HotkeyToggle,
    /// Tray menu: show / toggle the shelf.
    TrayShow,
    /// Tray menu: open settings.
    TraySettings,
    /// Tray menu: toggle incognito capture.
    TrayToggleIncognito,
    /// Tray menu: toggle hover activation.
    TrayToggleHover,
    /// Tray menu: dock the shelf to an edge.
    TraySetPosition(StickPosition),
    /// Tray menu: quit the app.
    TrayQuit,
    /// A second launch asked this instance to show the shelf.
    SecondInstanceShow,
    /// Tray menu: clear unpinned history.
    TrayClearHistory,
}

/// Content written to the system clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardWrite {
    Text {
        text: String,
        html: Option<String>,
        plain: bool,
    },
    Image {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
    Files {
        paths: Vec<String>,
    },
}

/// Content handed to a native OS drag-out gesture.
#[derive(Clone, Debug)]
pub enum DragPayload {
    Text {
        text: String,
        html: Option<String>,
    },
    Image {
        png: Vec<u8>,
        width: u32,
        height: u32,
        /// Suggested file name when dropped into Explorer.
        file_name: String,
    },
    Files {
        paths: Vec<String>,
    },
}

/// Short UI sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Open,
    Copy,
    Toggle,
    Click,
}

/// Tray menu state used to draw checkmarks.
#[derive(Clone, Debug, Default)]
pub struct TrayState {
    pub incognito: bool,
    pub hover_activation: bool,
    pub position: Option<StickPosition>,
    pub tooltip: String,
    /// Resolved UI language code for the menu labels.
    pub lang: String,
}

/// Platform services. Methods are cheap except where noted.
pub trait PlatformApi: Sized {
    fn new() -> Self;
    /// All displays with physical pixel bounds and scale factor.
    fn displays(&self) -> Vec<edge_drop_core::model::DisplayInfo>;
    /// Physical screen cursor position.
    fn cursor_position(&self) -> (i32, i32);
    /// True when a fullscreen app/game owns the foreground window.
    fn is_fullscreen_active(&self) -> bool;
    /// OS UI language, e.g. `vi-VN`.
    fn system_locale(&self) -> String;
    /// Track the last foreground window of another process (for auto-paste).
    fn poll_foreground(&self);
    /// Send Ctrl+V to the last foreground window of another process.
    fn paste_to_last_foreground(&self, plain: bool);
    /// Read the raw clipboard snapshot.
    fn read_clipboard_raw(&self) -> RawClipboard;
    /// Windows clipboard sequence number (0 when unsupported).
    fn clipboard_sequence(&self) -> u32;
    /// Write content to the clipboard.
    fn write_clipboard(&self, content: &ClipboardWrite) -> bool;
    /// Parse an accelerator and register it as the global toggle hotkey.
    fn hotkey_start(
        &self,
        accelerator: &str,
        paused: std::sync::Arc<std::sync::atomic::AtomicBool>,
        tx: std::sync::mpsc::Sender<PlatformEvent>,
    ) -> bool;
    /// Change the global hotkey; returns true when registered.
    fn hotkey_update(&self, accelerator: &str) -> bool;
    /// Create the tray icon (Windows) forwarding menu events through `tx`.
    fn tray_init(&self, tx: std::sync::mpsc::Sender<PlatformEvent>, state: TrayState);
    /// Update tray checkmarks/tooltip.
    fn tray_update(&self, state: &TrayState);
    /// Enable/disable launching at login.
    fn set_launch_at_login(&self, enabled: bool) -> bool;
    /// Whether the app is registered to launch at login.
    fn is_launch_at_login(&self) -> bool;
    /// Show/select a path in the file manager.
    fn reveal_in_folder(&self, path: &str) -> bool;
    /// Open a URL or file with the default handler.
    fn open_external(&self, target: &str) -> bool;
    /// The user's Downloads folder.
    fn downloads_dir(&self) -> std::path::PathBuf;
    /// Directory for app data (items.json, settings.json, images).
    fn data_dir(&self) -> std::path::PathBuf;
    /// DPAPI-like at-rest encryption for the history index, when available.
    fn store_crypto(&self) -> Option<Box<dyn edge_drop_core::store::StoreCrypto + Send + Sync>>;
    /// Play a short UI sound.
    fn play_sound(&self, sound: Sound);
    /// Take the single-instance lock. Returns false when another instance runs.
    fn acquire_single_instance(&self) -> bool;
    /// Ask the already-running instance to show the shelf.
    fn signal_existing_instance(&self);
    /// True once when a second launch signaled this instance.
    fn take_second_instance_signal(&self) -> bool;
    /// Start an OLE drag of `payload` (blocks until the drop finishes).
    fn start_drag(&self, payload: &DragPayload) -> bool;
    /// Called once per frame to flush tray events into `PlatformEvent`s.
    fn poll_events(&self) -> Vec<PlatformEvent>;
}

/// Convenience constructor.
pub fn create() -> Platform {
    Platform::new()
}
