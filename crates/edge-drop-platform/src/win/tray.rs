//! System tray icon and context menu (via `tray-icon` + `muda`).

use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

use edge_drop_core::i18n;
use edge_drop_core::settings::StickPosition;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::{PlatformEvent, TrayState};

static EVENT_SENDER: OnceLock<Mutex<Option<Sender<PlatformEvent>>>> = OnceLock::new();

fn set_sender(tx: Sender<PlatformEvent>) {
    let cell = EVENT_SENDER.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = cell.lock() {
        *guard = Some(tx);
    }
}

fn sender() -> Option<Sender<PlatformEvent>> {
    EVENT_SENDER
        .get()
        .and_then(|cell| cell.lock().ok())
        .and_then(|guard| guard.clone())
}

fn taskbar_is_light() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("SystemUsesLightTheme"))
        .map(|v| v == 1)
        .unwrap_or(false)
}

fn icon_from_png(bytes: &[u8]) -> Option<Icon> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let resized = image::imageops::resize(&img, 32, 32, image::imageops::FilterType::Lanczos3);
    Icon::from_rgba(resized.into_raw(), 32, 32).ok()
}

struct TrayItems {
    incognito: CheckMenuItem,
    hover: CheckMenuItem,
    pos_left: CheckMenuItem,
    pos_right: CheckMenuItem,
    pos_top: CheckMenuItem,
}

pub struct Tray {
    icon: TrayIcon,
    _menu: Menu,
    items: TrayItems,
}

pub fn init(tx: Sender<PlatformEvent>, state: &TrayState) -> Option<Tray> {
    set_sender(tx);
    let lang = if state.lang.is_empty() {
        "en".to_string()
    } else {
        state.lang.clone()
    };
    let t = |key: &str| i18n::t(&lang, key);

    let show = MenuItem::with_id("show", t("tray.showClipboard"), true, None);
    let settings = MenuItem::with_id("settings", t("tray.settings"), true, None);
    let incognito = CheckMenuItem::with_id(
        "incognito",
        t("tray.incognito"),
        true,
        state.incognito,
        None,
    );
    let hover = CheckMenuItem::with_id(
        "hover",
        t("tray.hoverTrigger"),
        true,
        state.hover_activation,
        None,
    );
    let pos_left = CheckMenuItem::with_id(
        "pos-left",
        t("tray.left"),
        true,
        state.position == Some(StickPosition::Left),
        None,
    );
    let pos_right = CheckMenuItem::with_id(
        "pos-right",
        t("tray.right"),
        true,
        state.position == Some(StickPosition::Right),
        None,
    );
    let pos_top = CheckMenuItem::with_id(
        "pos-top",
        t("tray.triggerZone"),
        true,
        state.position == Some(StickPosition::Top),
        None,
    );
    let pos_menu =
        Submenu::with_items(t("tray.stickTo"), true, &[&pos_left, &pos_right, &pos_top]).ok()?;
    let clear = MenuItem::with_id("clear", t("item.clear"), true, None);
    let quit = MenuItem::with_id("quit", t("tray.quit"), true, None);

    let menu = Menu::new();
    menu.append_items(&[
        &show,
        &settings,
        &PredefinedMenuItem::separator(),
        &incognito,
        &hover,
        &pos_menu,
        &PredefinedMenuItem::separator(),
        &clear,
        &quit,
    ])
    .ok()?;

    let icon_bytes: &[u8] = if taskbar_is_light() {
        include_bytes!("../../assets/tray-dark.png")
    } else {
        include_bytes!("../../assets/tray.png")
    };
    let icon = icon_from_png(icon_bytes)?;
    let tooltip = if state.tooltip.is_empty() {
        "Edge-Drop".to_string()
    } else {
        state.tooltip.clone()
    };
    let tray_icon = TrayIconBuilder::new()
        .with_icon(icon)
        .with_menu(Box::new(menu.clone()))
        .with_tooltip(tooltip)
        .build()
        .ok()?;

    let _ = MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        let mapped = match event.id.0.as_str() {
            "show" => Some(PlatformEvent::TrayShow),
            "settings" => Some(PlatformEvent::TraySettings),
            "incognito" => Some(PlatformEvent::TrayToggleIncognito),
            "hover" => Some(PlatformEvent::TrayToggleHover),
            "pos-left" => Some(PlatformEvent::TraySetPosition(StickPosition::Left)),
            "pos-right" => Some(PlatformEvent::TraySetPosition(StickPosition::Right)),
            "pos-top" => Some(PlatformEvent::TraySetPosition(StickPosition::Top)),
            "clear" => Some(PlatformEvent::TrayClearHistory),
            "quit" => Some(PlatformEvent::TrayQuit),
            _ => None,
        };
        if let Some(ev) = mapped {
            if let Some(tx) = sender() {
                let _ = tx.send(ev);
            }
        }
    })));

    Some(Tray {
        icon: tray_icon,
        _menu: menu,
        items: TrayItems {
            incognito,
            hover,
            pos_left,
            pos_right,
            pos_top,
        },
    })
}

impl Tray {
    pub fn update(&self, state: &TrayState) {
        self.items.incognito.set_checked(state.incognito);
        self.items.hover.set_checked(state.hover_activation);
        self.items
            .pos_left
            .set_checked(state.position == Some(StickPosition::Left));
        self.items
            .pos_right
            .set_checked(state.position == Some(StickPosition::Right));
        self.items
            .pos_top
            .set_checked(state.position == Some(StickPosition::Top));
        let tooltip = if state.tooltip.is_empty() {
            "Edge-Drop"
        } else {
            &state.tooltip
        };
        let _ = self.icon.set_tooltip(Some(tooltip));
    }
}
