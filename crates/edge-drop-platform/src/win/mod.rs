//! Windows implementation of the platform services.

mod clipboard;
mod dpapi;
mod drag;
mod hotkey;
mod sound;
mod tray;

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use edge_drop_core::clipboard_rules::RawClipboard;
use edge_drop_core::hotkey::Hotkey;
use edge_drop_core::model::{DisplayInfo, Rect};
use edge_drop_core::settings::StickPosition;
use edge_drop_core::store::StoreCrypto;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, POINT, RECT,
    WAIT_OBJECT_0, WIN32_ERROR,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcessId, OpenEventW, SetEvent, WaitForSingleObject,
    EVENT_MODIFY_STATE, INFINITE,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_V,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindowRect, GetWindowThreadProcessId,
    IsWindowVisible, SetForegroundWindow, SW_SHOWNORMAL,
};

use crate::watcher::ClipboardBackend;
use crate::{ClipboardWrite, DragPayload, PlatformApi, PlatformEvent, Sound, TrayState};

use windows::Win32::System::Threading::SYNCHRONIZATION_ACCESS_RIGHTS;
const SYNCHRONIZE: SYNCHRONIZATION_ACCESS_RIGHTS = SYNCHRONIZATION_ACCESS_RIGHTS(0x0010_0000);
const MONITORINFOF_PRIMARY: u32 = 1;
const SHOW_EVENT_NAME: &str = "Local\\EdgeDropRustShow";
const INSTANCE_MUTEX_NAME: &str = "Local\\EdgeDropRustSingleInstance";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn handle_from_isize(value: isize) -> HANDLE {
    HANDLE(value as *mut core::ffi::c_void)
}

pub struct Platform {
    instance_mutex: HANDLE,
    is_first_instance: bool,
    show_event: HANDLE,
    event_tx: Mutex<Option<Sender<PlatformEvent>>>,
    event_rx: Mutex<Receiver<PlatformEvent>>,
    hotkey: Mutex<Option<hotkey::HotkeyController>>,
    hotkey_paused: Arc<AtomicBool>,
    tray: Mutex<Option<tray::Tray>>,
    last_foreground: AtomicIsize,
    self_pid: u32,
}

impl Platform {
    pub fn new() -> Self {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let (tx, rx) = mpsc::channel();
        let mutex_name = wide(INSTANCE_MUTEX_NAME);
        let mut is_first_instance = true;
        let instance_mutex = unsafe {
            let _ = windows::Win32::Foundation::SetLastError(WIN32_ERROR(0));
            match CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) {
                Ok(handle) => {
                    if GetLastError() == ERROR_ALREADY_EXISTS {
                        is_first_instance = false;
                    }
                    handle
                }
                Err(_) => HANDLE(std::ptr::null_mut()),
            }
        };
        let event_name = wide(SHOW_EVENT_NAME);
        let show_event = unsafe {
            CreateEventW(None, false, false, PCWSTR(event_name.as_ptr()))
                .unwrap_or(HANDLE(std::ptr::null_mut()))
        };
        if is_first_instance && !show_event.0.is_null() {
            let event_raw = show_event.0 as isize;
            let tx_wait = tx.clone();
            let _ = thread::Builder::new()
                .name("edge-drop-show-listener".into())
                .spawn(move || loop {
                    let handle = handle_from_isize(event_raw);
                    let result = unsafe { WaitForSingleObject(handle, INFINITE) };
                    if result == WAIT_OBJECT_0 {
                        let _ = tx_wait.send(PlatformEvent::SecondInstanceShow);
                    } else {
                        break;
                    }
                });
        }
        Self {
            instance_mutex,
            is_first_instance,
            show_event,
            event_tx: Mutex::new(Some(tx)),
            event_rx: Mutex::new(rx),
            hotkey: Mutex::new(None),
            hotkey_paused: Arc::new(AtomicBool::new(false)),
            tray: Mutex::new(None),
            last_foreground: AtomicIsize::new(0),
            self_pid: unsafe { GetCurrentProcessId() },
        }
    }

    /// Backend for the clipboard watcher state machine.
    pub fn watcher_backend(&self) -> Box<dyn ClipboardBackend> {
        Box::new(clipboard::SystemClipboard)
    }

    /// True when this process owns the single-instance mutex.
    pub fn is_first_instance(&self) -> bool {
        self.is_first_instance
    }

    fn paste_with_keys(&self) {
        unsafe {
            let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: if up {
                            KEYEVENTF_KEYUP
                        } else {
                            KEYBD_EVENT_FLAGS(0)
                        },
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let inputs = [
                key(VK_CONTROL, false),
                key(VK_V, false),
                key(VK_V, true),
                key(VK_CONTROL, true),
            ];
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

impl Default for Platform {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Platform {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.hotkey.lock() {
            if let Some(controller) = guard.take() {
                controller.shutdown();
            }
        }
        if let Ok(mut guard) = self.tray.lock() {
            guard.take();
        }
        unsafe {
            if !self.show_event.0.is_null() {
                let _ = CloseHandle(self.show_event);
            }
            if !self.instance_mutex.0.is_null() {
                let _ = CloseHandle(self.instance_mutex);
            }
        }
    }
}

impl PlatformApi for Platform {
    fn new() -> Self {
        Platform::new()
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        let mut monitors: Vec<HMONITOR> = Vec::new();
        unsafe extern "system" fn collect(
            hmon: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> windows::core::BOOL {
            let list = &mut *(lparam.0 as *mut Vec<HMONITOR>);
            list.push(hmon);
            windows::core::BOOL(1)
        }
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(collect),
                LPARAM(&mut monitors as *mut _ as isize),
            );
        }
        let mut result = Vec::new();
        for (index, hmon) in monitors.into_iter().enumerate() {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            let ok = unsafe {
                GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut MONITORINFO).as_bool()
            };
            if !ok {
                continue;
            }
            let name_len = info.szDevice.iter().position(|c| *c == 0).unwrap_or(32);
            let name = String::from_utf16_lossy(&info.szDevice[..name_len]);
            let mut dx = 96u32;
            let mut dy = 96u32;
            let scale = unsafe {
                if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx > 0 {
                    dx as f64 / 96.0
                } else {
                    1.0
                }
            };
            let m = &info.monitorInfo;
            let bounds = Rect::new(
                m.rcMonitor.left as f64,
                m.rcMonitor.top as f64,
                (m.rcMonitor.right - m.rcMonitor.left) as f64,
                (m.rcMonitor.bottom - m.rcMonitor.top) as f64,
            );
            let work_area = Rect::new(
                m.rcWork.left as f64,
                m.rcWork.top as f64,
                (m.rcWork.right - m.rcWork.left) as f64,
                (m.rcWork.bottom - m.rcWork.top) as f64,
            );
            let is_primary = (m.dwFlags & MONITORINFOF_PRIMARY) != 0;
            result.push(DisplayInfo {
                id: (index + 1) as i64,
                bounds,
                work_area,
                is_primary,
                name: if name.is_empty() {
                    format!("Display {}", index + 1)
                } else {
                    name
                },
                scale_factor: scale,
            });
        }
        if result.is_empty() {
            result.push(DisplayInfo {
                id: 1,
                bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
                work_area: Rect::new(0.0, 0.0, 1920.0, 1040.0),
                is_primary: true,
                name: "Primary".into(),
                scale_factor: 1.0,
            });
        }
        result
    }

    fn cursor_position(&self) -> (i32, i32) {
        let mut point = POINT::default();
        if unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point) }.is_ok() {
            (point.x, point.y)
        } else {
            (0, 0)
        }
    }

    fn is_fullscreen_active(&self) -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() || hwnd == GetShellWindow() {
                return false;
            }
            if !IsWindowVisible(hwnd).as_bool() {
                return false;
            }
            let mut class_buf = [0u16; 128];
            let len = GetClassNameW(hwnd, &mut class_buf);
            if len > 0 {
                let class = String::from_utf16_lossy(&class_buf[..len as usize]);
                if matches!(
                    class.as_str(),
                    "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
                ) {
                    return false;
                }
            }
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                return false;
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO::default();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return false;
            }
            let m = info.rcMonitor;
            rect.left <= m.left
                && rect.top <= m.top
                && rect.right >= m.right
                && rect.bottom >= m.bottom
        }
    }

    fn system_locale(&self) -> String {
        let mut buf = [0u16; 85];
        let len = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
        if len > 1 {
            String::from_utf16_lossy(&buf[..(len as usize - 1).min(buf.len())])
        } else {
            "en-US".into()
        }
    }

    fn poll_foreground(&self) {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid != 0 && pid != self.self_pid {
                self.last_foreground.store(fg.0 as isize, Ordering::SeqCst);
            }
        }
    }

    fn paste_to_last_foreground(&self, _plain: bool) {
        let prev = self.last_foreground.load(Ordering::SeqCst);
        if prev != 0 {
            unsafe {
                let _ = SetForegroundWindow(HWND(prev as *mut core::ffi::c_void));
            }
            thread::sleep(Duration::from_millis(70));
        }
        self.paste_with_keys();
    }

    fn read_clipboard_raw(&self) -> RawClipboard {
        clipboard::read_raw()
    }

    fn clipboard_sequence(&self) -> u32 {
        clipboard::sequence_number()
    }

    fn write_clipboard(&self, content: &ClipboardWrite) -> bool {
        clipboard::write(content)
    }

    fn hotkey_start(
        &self,
        accelerator: &str,
        paused: Arc<AtomicBool>,
        tx: Sender<PlatformEvent>,
    ) -> bool {
        // Keep our paused flag in sync with the caller's.
        self.hotkey_paused
            .store(paused.load(Ordering::SeqCst), Ordering::SeqCst);
        match hotkey::HotkeyController::start(accelerator, paused, tx) {
            Some(controller) => {
                if let Ok(mut guard) = self.hotkey.lock() {
                    *guard = Some(controller);
                }
                true
            }
            None => false,
        }
    }

    fn hotkey_update(&self, accelerator: &str) -> bool {
        let parsed: Option<Hotkey> = edge_drop_core::hotkey::parse_hotkey(accelerator);
        if let Ok(guard) = self.hotkey.lock() {
            if let Some(controller) = guard.as_ref() {
                return controller.update(accelerator);
            }
        }
        parsed.is_some()
    }

    fn tray_init(&self, tx: Sender<PlatformEvent>, state: TrayState) {
        if let Ok(mut guard) = self.event_tx.lock() {
            *guard = Some(tx.clone());
        }
        let mut guard = match self.tray.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        guard.take();
        *guard = tray::init(tx, &state);
    }

    fn tray_update(&self, state: &TrayState) {
        if let Ok(guard) = self.tray.lock() {
            if let Some(tray) = guard.as_ref() {
                tray.update(state);
            }
        }
    }

    fn set_launch_at_login(&self, enabled: bool) -> bool {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
        use winreg::RegKey;
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_SET_VALUE,
        ) else {
            return false;
        };
        if enabled {
            let value = format!("\"{}\" --autostart", exe.display());
            key.set_value("EdgeDrop", &value).is_ok()
        } else {
            match key.delete_value("EdgeDrop") {
                Ok(()) => true,
                Err(err) => err.kind() == std::io::ErrorKind::NotFound,
            }
        }
    }

    fn is_launch_at_login(&self) -> bool {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .and_then(|key| key.get_value::<String, _>("EdgeDrop"))
            .is_ok()
    }

    fn reveal_in_folder(&self, path: &str) -> bool {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let clean = path.trim().trim_matches('"');
        if clean.is_empty() {
            return false;
        }
        let arg = if std::path::Path::new(clean).is_dir() {
            format!("/select,\"{clean}\"")
        } else {
            format!("/select,\"{clean}\"")
        };
        Command::new("explorer")
            .raw_arg(arg)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .is_ok()
    }

    fn open_external(&self, target: &str) -> bool {
        let op = wide("open");
        let file = wide(target);
        unsafe {
            let result = ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            result.0 as isize > 32
        }
    }

    fn downloads_dir(&self) -> PathBuf {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Downloads")
    }

    fn data_dir(&self) -> PathBuf {
        if let Ok(dir) = std::env::var("EDGE_DROP_DATA_DIR") {
            return PathBuf::from(dir);
        }
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Edge-Drop")
    }

    fn store_crypto(&self) -> Option<Box<dyn StoreCrypto + Send + Sync>> {
        Some(Box::new(dpapi::Dpapi))
    }

    fn play_sound(&self, sound: Sound) {
        sound::play(sound);
    }

    fn acquire_single_instance(&self) -> bool {
        self.is_first_instance
    }

    fn signal_existing_instance(&self) {
        let name = wide(SHOW_EVENT_NAME);
        unsafe {
            if let Ok(event) = OpenEventW(
                EVENT_MODIFY_STATE | SYNCHRONIZE,
                false,
                PCWSTR(name.as_ptr()),
            ) {
                let _ = SetEvent(event);
                let _ = CloseHandle(event);
            }
        }
    }

    fn take_second_instance_signal(&self) -> bool {
        false
    }

    fn start_drag(&self, payload: &DragPayload) -> bool {
        drag::start_drag(payload)
    }

    fn poll_events(&self) -> Vec<PlatformEvent> {
        match self.event_rx.lock() {
            Ok(rx) => rx.try_iter().collect(),
            Err(_) => Vec::new(),
        }
    }
}

impl ClipboardBackend for Platform {
    fn sequence_number(&self) -> u32 {
        clipboard::sequence_number()
    }

    fn read_raw(&self) -> RawClipboard {
        clipboard::read_raw()
    }

    fn files_content_key(&self) -> Option<String> {
        clipboard::files_content_key()
    }

    fn has_file_name_w(&self) -> bool {
        clipboard::has_file_name_w()
    }

    fn text_content(&self) -> Option<String> {
        clipboard::text_content()
    }
}

// Keep the unused-import checker quiet for StickPosition in this module.
#[allow(dead_code)]
fn _stick_position_used(_p: StickPosition) {}
