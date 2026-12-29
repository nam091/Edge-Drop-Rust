//! Portable fallback used on non-Windows platforms (development, tests).
//! The clipboard is in-memory; tray and global hotkeys are no-ops.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use edge_drop_core::clipboard_rules::{RawClipboard, RawImage};
use edge_drop_core::model::{DisplayInfo, Rect};

use crate::{ClipboardWrite, DragPayload, PlatformApi, PlatformEvent, Sound, TrayState};

pub struct Platform {
    clipboard: Arc<Mutex<RawClipboard>>,
    sequence: Arc<AtomicU32>,
}

impl Platform {
    pub fn new() -> Self {
        Self {
            clipboard: Arc::new(Mutex::new(RawClipboard::default())),
            sequence: Arc::new(AtomicU32::new(1)),
        }
    }

    pub fn watcher_backend(&self) -> Box<dyn crate::watcher::ClipboardBackend> {
        Box::new(FallbackClipboard {
            clipboard: Arc::clone(&self.clipboard),
            sequence: Arc::clone(&self.sequence),
        })
    }

    fn bump(&self) {
        self.sequence.fetch_add(1, Ordering::SeqCst);
    }
}

impl Default for Platform {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformApi for Platform {
    fn new() -> Self {
        Platform::new()
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        vec![DisplayInfo {
            id: 1,
            bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
            work_area: Rect::new(0.0, 0.0, 1920.0, 1040.0),
            is_primary: true,
            name: "Primary".into(),
            scale_factor: 1.0,
        }]
    }

    fn cursor_position(&self) -> (i32, i32) {
        (200, 200)
    }

    fn is_fullscreen_active(&self) -> bool {
        false
    }

    fn system_locale(&self) -> String {
        std::env::var("LANG")
            .or_else(|_| std::env::var("LC_ALL"))
            .unwrap_or_else(|_| "en_US".into())
            .split('.')
            .next()
            .unwrap_or("en_US")
            .replace('_', "-")
    }

    fn poll_foreground(&self) {}

    fn paste_to_last_foreground(&self, _plain: bool) {}

    fn read_clipboard_raw(&self) -> RawClipboard {
        self.clipboard.lock().map(|c| c.clone()).unwrap_or_default()
    }

    fn clipboard_sequence(&self) -> u32 {
        self.sequence.load(Ordering::SeqCst)
    }

    fn write_clipboard(&self, content: &ClipboardWrite) -> bool {
        let mut raw = self.clipboard.lock().unwrap();
        *raw = match content {
            ClipboardWrite::Text { text, html, .. } => RawClipboard {
                formats: {
                    let mut f = vec!["text/plain".to_string()];
                    if html.is_some() {
                        f.push("text/html".into());
                    }
                    f
                },
                text: text.clone(),
                html: html.clone().unwrap_or_default(),
                ..Default::default()
            },
            ClipboardWrite::Image { png, width, height } => RawClipboard {
                formats: vec!["image/png".into()],
                image: Some(RawImage {
                    width: *width,
                    height: *height,
                    png: png.clone(),
                }),
                ..Default::default()
            },
            ClipboardWrite::Files { paths } => RawClipboard {
                formats: vec!["text/plain".into(), "text/uri-list".into()],
                files: Some(paths.clone()),
                text: paths.join("\r\n"),
                ..Default::default()
            },
        };
        drop(raw);
        self.bump();
        true
    }

    fn hotkey_start(
        &self,
        _accelerator: &str,
        _paused: Arc<AtomicBool>,
        _tx: mpsc::Sender<PlatformEvent>,
    ) -> bool {
        false
    }

    fn hotkey_update(&self, _accelerator: &str) -> bool {
        false
    }

    fn tray_init(&self, _tx: mpsc::Sender<PlatformEvent>, _state: TrayState) {}

    fn tray_update(&self, _state: &TrayState) {}

    fn set_launch_at_login(&self, _enabled: bool) -> bool {
        false
    }

    fn is_launch_at_login(&self) -> bool {
        false
    }

    fn reveal_in_folder(&self, _path: &str) -> bool {
        false
    }

    fn open_external(&self, target: &str) -> bool {
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .is_ok()
    }

    fn downloads_dir(&self) -> PathBuf {
        dirs_home().join("Downloads")
    }

    fn data_dir(&self) -> PathBuf {
        if let Ok(dir) = std::env::var("EDGE_DROP_DATA_DIR") {
            return PathBuf::from(dir);
        }
        dirs_home().join(".local/share/edge-drop")
    }

    fn store_crypto(&self) -> Option<Box<dyn edge_drop_core::store::StoreCrypto + Send + Sync>> {
        None
    }

    fn play_sound(&self, _sound: Sound) {}

    fn acquire_single_instance(&self) -> bool {
        true
    }

    fn signal_existing_instance(&self) {}

    fn take_second_instance_signal(&self) -> bool {
        false
    }

    fn start_drag(&self, _payload: &DragPayload) -> bool {
        false
    }

    fn poll_events(&self) -> Vec<PlatformEvent> {
        Vec::new()
    }
}

pub struct FallbackClipboard {
    clipboard: Arc<Mutex<RawClipboard>>,
    sequence: Arc<AtomicU32>,
}

impl crate::watcher::ClipboardBackend for FallbackClipboard {
    fn sequence_number(&self) -> u32 {
        self.sequence.load(Ordering::SeqCst)
    }

    fn read_raw(&self) -> RawClipboard {
        self.clipboard.lock().map(|c| c.clone()).unwrap_or_default()
    }

    fn files_content_key(&self) -> Option<String> {
        let raw = self.read_raw();
        raw.files.map(|files| format!("files|{}", files.join("\n")))
    }

    fn has_file_name_w(&self) -> bool {
        self.read_raw().files.is_some()
    }

    fn text_content(&self) -> Option<String> {
        let text = self.read_raw().text;
        if text.trim().is_empty() {
            None
        } else {
            Some(text)
        }
    }
}

fn dirs_home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
