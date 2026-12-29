//! Global hotkey registration on a dedicated Win32 message-loop thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use edge_drop_core::hotkey::{parse_hotkey, Hotkey};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostThreadMessageW, TranslateMessage, MSG,
};

use crate::PlatformEvent;

const HOTKEY_ID: i32 = 0xE001;
const WM_HOTKEY: u32 = 0x0312;
const WM_APP_UPDATE: u32 = 0x8000 + 1;
const WM_APP_QUIT: u32 = 0x8000 + 2;

struct Shared {
    accel: Option<Hotkey>,
    registered: bool,
}

pub struct HotkeyController {
    thread_id: u32,
    shared: Arc<Mutex<Shared>>,
}

impl HotkeyController {
    pub fn start(
        accelerator: &str,
        paused: Arc<AtomicBool>,
        tx: Sender<PlatformEvent>,
    ) -> Option<Self> {
        let initial = parse_hotkey(accelerator);
        let shared = Arc::new(Mutex::new(Shared {
            accel: initial,
            registered: false,
        }));
        let (id_tx, id_rx) = mpsc::channel::<u32>();
        let shared_thread = Arc::clone(&shared);
        thread::Builder::new()
            .name("edge-drop-hotkey".into())
            .spawn(move || unsafe {
                let tid = GetCurrentThreadId();
                let _ = id_tx.send(tid);
                {
                    let mut guard = shared_thread.lock().unwrap();
                    if let Some(hk) = guard.accel {
                        guard.registered = RegisterHotKey(
                            None,
                            HOTKEY_ID,
                            HOT_KEY_MODIFIERS(hk.modifiers()),
                            hk.virtual_key(),
                        )
                        .is_ok();
                    }
                }
                let mut msg = MSG::default();
                loop {
                    let res = GetMessageW(&mut msg, None, 0, 0);
                    if res.0 <= 0 {
                        break;
                    }
                    match msg.message {
                        WM_HOTKEY => {
                            if msg.wParam.0 as i32 == HOTKEY_ID && !paused.load(Ordering::SeqCst) {
                                let _ = tx.send(PlatformEvent::HotkeyToggle);
                            }
                        }
                        WM_APP_UPDATE => {
                            let mut guard = shared_thread.lock().unwrap();
                            if guard.registered {
                                let _ = UnregisterHotKey(None, HOTKEY_ID);
                                guard.registered = false;
                            }
                            if let Some(hk) = guard.accel {
                                guard.registered = RegisterHotKey(
                                    None,
                                    HOTKEY_ID,
                                    HOT_KEY_MODIFIERS(hk.modifiers()),
                                    hk.virtual_key(),
                                )
                                .is_ok();
                            }
                        }
                        WM_APP_QUIT => break,
                        _ => {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                }
                let mut guard = shared_thread.lock().unwrap();
                if guard.registered {
                    let _ = UnregisterHotKey(None, HOTKEY_ID);
                    guard.registered = false;
                }
            })
            .ok()?;
        let thread_id = id_rx.recv_timeout(Duration::from_secs(2)).ok()?;
        Some(Self { thread_id, shared })
    }

    /// Replace the registered accelerator. Returns true when the string parsed.
    pub fn update(&self, accelerator: &str) -> bool {
        let parsed = parse_hotkey(accelerator);
        if let Ok(mut guard) = self.shared.lock() {
            guard.accel = parsed;
        }
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_APP_UPDATE, WPARAM(0), LPARAM(0));
        }
        parsed.is_some()
    }

    pub fn shutdown(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_APP_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for HotkeyController {
    fn drop(&mut self) {
        self.shutdown();
    }
}
