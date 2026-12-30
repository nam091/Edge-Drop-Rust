//! Application state, window geometry and the platform/clipboard wiring.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use edge_drop_core::clipboard_rules::format_tabular_data_for_clipboard;
use edge_drop_core::emoji;
use edge_drop_core::geometry::{compute_shelf, ShelfGeometry};
use edge_drop_core::i18n;
use edge_drop_core::ids::{create_id, now_ms};
use edge_drop_core::model::{
    ClipboardItem, DisplayInfo, DragRequest, ImageFields, ImageSource, ItemData, Rect as CoreRect,
    TypeFilter, MAX_STACK,
};
use edge_drop_core::search::{matches_words, query_words, search_text};
use edge_drop_core::settings::Settings;
use edge_drop_core::store::ItemStore;
use edge_drop_core::url_preview;
use edge_drop_platform::watcher::{ClipboardWatcher, WatcherEvent};
use edge_drop_platform::{ClipboardWrite, Platform, PlatformApi, PlatformEvent, Sound, TrayState};
use eframe::CreationContext;
use egui::{ColorImage, Context, Pos2, Rect, TextureHandle, TextureOptions, Vec2, ViewportCommand};

use crate::theme::{self, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    List,
    Settings,
    Emoji,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Behaviour,
    Position,
    Appearance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub tone: ToastTone,
    pub created_at: i64,
}

#[derive(Clone, Debug)]
pub struct CardMenu {
    pub item_id: String,
    pub pos: Pos2,
    pub note_mode: bool,
}

#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    pub demo: bool,
    pub open: bool,
    pub preview: bool,
    pub settings: bool,
    pub emoji: bool,
    pub autostart: bool,
    pub screenshot: Option<PathBuf>,
}

/// Set once the first frame has painted, so startup panics show a dialog while
/// later panics only go to the log.
pub static WINDOW_READY: AtomicBool = AtomicBool::new(false);

pub struct App {
    pub platform: Platform,
    pub watcher: ClipboardWatcher<Box<dyn edge_drop_platform::watcher::ClipboardBackend>>,
    pub store: ItemStore,
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub lang: String,
    pub theme: Theme,
    pub displays: Vec<DisplayInfo>,
    pub display: DisplayInfo,
    pub geometry: ShelfGeometry,
    pub hover: edge_drop_core::edge_hover::EdgeHover,
    pub open: bool,
    pub hold_open: bool,
    pub anim_open: f32,
    pub anim_last: i64,
    pub query: String,
    pub filter: TypeFilter,
    pub view: View,
    pub settings_tab: SettingsTab,
    pub preview_id: Option<String>,
    pub menu: Option<CardMenu>,
    pub note_draft: String,
    pub note_focus: bool,
    pub toasts: Vec<Toast>,
    pub expanded: Option<String>,
    pub copy_indicator_at: Option<i64>,
    pub edge_hint_until: i64,
    pub onboarding_page: Option<usize>,
    pub emoji_category: String,
    pub emoji_recents: Vec<String>,
    pub emoji_textures: HashMap<String, TextureHandle>,
    pub emoji_scroll_reset: bool,
    pub recording_hotkey: bool,
    pub hotkey_draft: String,
    pub clear_menu_open: bool,
    pub clear_armed_at: Option<i64>,
    pub lang_menu_open: bool,
    pub style_menu_open: bool,
    pub image_textures: HashMap<String, TextureHandle>,
    pub image_failed: HashSet<String>,
    pub applied_window: Option<(Pos2, Vec2)>,
    pub passthrough: Option<bool>,
    pub fullscreen: bool,
    pub last_fullscreen_check: i64,
    pub last_displays_refresh: i64,
    pub last_prune: i64,
    pub position_changed_at: Option<i64>,
    pub slider_active: bool,
    pub event_tx: Sender<PlatformEvent>,
    pub event_rx: Receiver<PlatformEvent>,
    pub hotkey_paused: Arc<AtomicBool>,
    pub demo: bool,
    pub opts: StartOptions,
    pub frames: u64,
    pub screenshot_requested: bool,
    pub screenshot_done: Option<Arc<std::sync::Mutex<bool>>>,
    pub drag_hover: bool,
    pub paste_guard_at: i64,
    pub pending_resync_at: Option<i64>,
    pub internal_copy_guard_at: i64,
    pub list_reset_scroll: bool,
    pub hovered_item: Option<String>,
    pub preview_open_since: i64,
    pub scroll_to_top: bool,
    pub pin_glow: Option<(bool, i64)>,
    pub copied_flash: Option<(String, i64)>,
    pub clipboard_activity_at: i64,
    pub card_rects: Vec<(String, Rect)>,
    pub split_drag: Option<DragRequest>,
    pub drag_started_at: Option<(String, Pos2, DragRequest)>,
    pub menu_rect: Option<Rect>,
    pub clear_menu_rect: Option<Rect>,
    pub search_focused: bool,
    pub pinned_collapsed: bool,
    pub lang_anchor: Option<Pos2>,
    pub style_anchor: Option<Pos2>,
    pub clear_anchor: Option<Pos2>,
    pub lang_menu_rect: Option<Rect>,
    pub style_menu_rect: Option<Rect>,
}

impl App {
    pub fn new(cc: &CreationContext<'_>, opts: StartOptions) -> Self {
        let ctx = &cc.egui_ctx;
        theme::install_fonts(ctx);
        let theme = Theme::new(1.0);
        theme::apply_style(ctx, &theme);

        let platform = Platform::new();
        let first = platform.acquire_single_instance();
        if !first && !opts.demo {
            platform.signal_existing_instance();
            std::process::exit(0);
        }
        if opts.demo && !first {
            // A demo instance may run next to the real app; do not signal it.
        }

        let data_dir = platform.data_dir();
        let _ = std::fs::create_dir_all(&data_dir);
        let settings_path = data_dir.join("settings.json");
        let mut settings = Settings::load(&settings_path);
        settings.normalize();
        if opts.demo {
            settings.tutorial_completed = true;
            settings.onboarding_version = Some(1);
            settings.incognito = false;
            settings.hover_activation = true;
            settings.show_copy_indicator = true;
            settings.language = if settings.language.is_empty() {
                "system".into()
            } else {
                settings.language.clone()
            };
        }
        if !opts.demo && settings.launch_at_login {
            platform.set_launch_at_login(true);
        }
        let system_locale = platform.system_locale();
        let lang = i18n::resolve_language(&settings.language, &system_locale);

        let displays = platform.displays();
        let display = pick_display(&displays, &settings);
        let geometry = compute_shelf(logical_work(&display), &settings);

        let mut store = ItemStore::new(data_dir.clone(), platform.store_crypto());
        store.load();
        let now = now_ms();
        if !opts.demo {
            if settings.clear_unpinned_on_restart {
                store.clear_unpinned();
            }
            if settings.auto_delete_hours > 0 {
                store.prune_expired(settings.auto_delete_hours, now);
            }
        }

        let (event_tx, event_rx) = mpsc::channel();
        let hotkey_paused = Arc::new(AtomicBool::new(false));
        let mut watcher = ClipboardWatcher::new(platform.watcher_backend(), 170);
        watcher.start();
        watcher.set_paused(settings.incognito || opts.demo);

        let show_onboarding = !settings.tutorial_completed && !opts.demo;
        let mut app = Self {
            platform,
            watcher,
            store,
            settings,
            settings_path,
            lang,
            theme,
            displays,
            display,
            geometry,
            hover: edge_drop_core::edge_hover::EdgeHover::new(),
            open: false,
            hold_open: false,
            anim_open: 0.0,
            anim_last: now,
            query: String::new(),
            filter: TypeFilter::All,
            view: View::List,
            settings_tab: SettingsTab::Behaviour,
            preview_id: None,
            menu: None,
            note_draft: String::new(),
            note_focus: false,
            toasts: Vec::new(),
            expanded: None,
            copy_indicator_at: None,
            edge_hint_until: 0,
            onboarding_page: if show_onboarding { Some(0) } else { None },
            emoji_category: "smileys".into(),
            emoji_recents: Vec::new(),
            emoji_textures: HashMap::new(),
            emoji_scroll_reset: false,
            recording_hotkey: false,
            hotkey_draft: String::new(),
            clear_menu_open: false,
            clear_armed_at: None,
            lang_menu_open: false,
            style_menu_open: false,
            image_textures: HashMap::new(),
            image_failed: HashSet::new(),
            applied_window: None,
            passthrough: None,
            fullscreen: false,
            last_fullscreen_check: 0,
            last_displays_refresh: 0,
            last_prune: now,
            position_changed_at: None,
            slider_active: false,
            event_tx,
            event_rx,
            hotkey_paused,
            demo: opts.demo,
            opts: opts.clone(),
            frames: 0,
            screenshot_requested: false,
            screenshot_done: None,
            drag_hover: false,
            paste_guard_at: 0,
            pending_resync_at: None,
            internal_copy_guard_at: 0,
            list_reset_scroll: false,
            hovered_item: None,
            preview_open_since: now,
            scroll_to_top: false,
            pin_glow: None,
            copied_flash: None,
            clipboard_activity_at: 0,
            card_rects: Vec::new(),
            split_drag: None,
            drag_started_at: None,
            menu_rect: None,
            clear_menu_rect: None,
            search_focused: false,
            pinned_collapsed: false,
            lang_anchor: None,
            style_anchor: None,
            clear_anchor: None,
            lang_menu_rect: None,
            style_menu_rect: None,
        };

        app.load_emoji_recents();
        app.start_services();

        if opts.demo {
            app.seed_demo();
        }
        let manual_launch = !opts.autostart;
        if opts.open
            || opts.preview
            || opts.settings
            || opts.emoji
            || opts.screenshot.is_some()
            || manual_launch
        {
            app.hover.force_open();
            app.open = true;
            app.hold_open = true;
            app.anim_open = 1.0;
        }
        if opts.settings {
            app.view = View::Settings;
        }
        if opts.emoji {
            app.view = View::Emoji;
        }
        if opts.preview {
            let chosen = app
                .filtered_items()
                .iter()
                .find(|it| matches!(it.data, ItemData::Text { is_url: true, .. }))
                .cloned()
                .or_else(|| app.store.items().first().cloned());
            if let Some(item) = chosen {
                app.preview_id = Some(item.id.clone());
            }
        }
        if app.onboarding_page.is_some() {
            app.open = true;
            app.hold_open = true;
            app.hover.force_open();
            app.anim_open = 1.0;
        }
        app.apply_window(ctx, true);
        app
    }

    fn start_services(&mut self) {
        let _ = self.platform.hotkey_start(
            &self.settings.toggle_hotkey,
            Arc::clone(&self.hotkey_paused),
            self.event_tx.clone(),
        );
        let tray_state = self.tray_state();
        self.platform.tray_init(self.event_tx.clone(), tray_state);
    }

    pub fn tray_state(&self) -> TrayState {
        TrayState {
            incognito: self.settings.incognito,
            hover_activation: self.settings.hover_activation,
            position: Some(self.settings.stick_position),
            tooltip: "Edge-Drop".to_string(),
            lang: self.lang.clone(),
        }
    }

    pub fn t(&self, key: &str) -> String {
        i18n::t(&self.lang, key)
    }

    pub fn t_args(&self, key: &str, params: &[(&str, &str)]) -> String {
        i18n::t_args(&self.lang, key, params)
    }

    pub fn t_plural(&self, key: &str, count: i64, params: &[(&str, &str)]) -> String {
        i18n::t_plural(&self.lang, key, count, params)
    }

    pub fn preview_open(&self) -> bool {
        self.open && self.preview_id.is_some()
    }

    pub fn window_logical_rect(&self) -> CoreRect {
        self.geometry.window_rect(self.preview_open())
    }

    pub fn apply_window(&mut self, ctx: &Context, force: bool) {
        let win = self.window_logical_rect();
        let pos = Pos2::new(win.x as f32, win.y as f32);
        let size = Vec2::new(win.width.max(1.0) as f32, win.height.max(1.0) as f32);
        let needs = match self.applied_window {
            None => true,
            Some((p, s)) => {
                (p.x - pos.x).abs() > 0.6
                    || (p.y - pos.y).abs() > 0.6
                    || (s.x - size.x).abs() > 0.6
                    || (s.y - size.y).abs() > 0.6
            }
        };
        if needs || force {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            self.applied_window = Some((pos, size));
        }
        let want_passthrough = !self.open;
        if self.passthrough != Some(want_passthrough) {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(want_passthrough));
            self.passthrough = Some(want_passthrough);
        }
    }

    pub fn refresh_geometry(&mut self) {
        let display = pick_display(&self.displays, &self.settings);
        let work = logical_work(&display);
        self.geometry = compute_shelf(work, &self.settings);
        self.display = display;
    }

    pub fn save_settings(&mut self) {
        self.settings.normalize();
        let _ = self.settings.save(&self.settings_path);
    }

    pub fn patch_settings(&mut self, ctx: &Context, f: impl FnOnce(&mut Settings)) {
        let prev_hotkey = self.settings.toggle_hotkey.clone();
        let prev_incognito = self.settings.incognito;
        let prev_lang = self.settings.language.clone();
        let prev_scale = self.settings.font_size_scale;
        let prev_pos = self.settings.stick_position;
        let prev_hover = self.settings.hover_activation;
        f(&mut self.settings);
        self.settings.normalize();
        if self.settings.toggle_hotkey != prev_hotkey {
            if self.platform.hotkey_update(&self.settings.toggle_hotkey) {
                let accel = self.settings.toggle_hotkey.clone();
                let msg = self.t_args("toast.shortcutUpdated", &[("shortcut", &accel)]);
                self.toast(msg, ToastTone::Info);
            } else {
                self.settings.toggle_hotkey = prev_hotkey;
            }
        }
        if self.settings.incognito != prev_incognito {
            self.watcher
                .set_paused(self.settings.incognito || self.demo);
            self.platform.tray_update(&self.tray_state());
        }
        if self.settings.hover_activation != prev_hover {
            self.platform.tray_update(&self.tray_state());
        }
        if self.settings.language != prev_lang {
            let locale = self.platform.system_locale();
            self.lang = i18n::resolve_language(&self.settings.language, &locale);
            self.platform
                .tray_init(self.event_tx.clone(), self.tray_state());
        }
        if (self.settings.font_size_scale - prev_scale).abs() > 1e-9 {
            self.theme = Theme::new(self.settings.font_size_scale);
            theme::apply_style(ctx, &self.theme);
        }
        if self.settings.stick_position != prev_pos {
            self.position_changed_at = Some(now_ms());
            self.refresh_geometry();
            self.platform.tray_update(&self.tray_state());
        }
        if self.settings.launch_at_login {
            // Best effort sync; the platform reports false on unsupported targets.
            let _ = self.platform.is_launch_at_login();
        }
        self.save_settings();
        ctx.request_repaint();
    }

    pub fn set_launch_at_login(&mut self, enabled: bool) {
        if self.platform.set_launch_at_login(enabled) || !enabled {
            self.patch_settings_now(|s| s.launch_at_login = enabled);
        } else {
            let msg = self.t("toast.launchUpdateFailed");
            self.toast(msg, ToastTone::Error);
            self.patch_settings_now(|s| s.launch_at_login = false);
        }
    }

    fn patch_settings_now(&mut self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.settings);
        self.save_settings();
        self.platform.tray_update(&self.tray_state());
    }

    pub fn toast(&mut self, message: String, tone: ToastTone) {
        self.toasts.push(Toast {
            message,
            tone,
            created_at: now_ms(),
        });
        if self.toasts.len() > 4 {
            let remove = self.toasts.len() - 4;
            self.toasts.drain(0..remove);
        }
    }

    pub fn open_shelf(&mut self, hold: bool) {
        let was = self.open;
        self.hover.force_open();
        self.open = true;
        if hold {
            self.hold_open = true;
        }
        if !was {
            if self.settings.sound_effects && !self.demo {
                self.platform.play_sound(Sound::Open);
            }
            self.list_reset_scroll = true;
        }
    }

    pub fn close_shelf(&mut self) {
        self.hover.force_close();
        self.open = false;
        self.hold_open = false;
        self.close_overlays();
    }

    pub fn toggle_shelf(&mut self) {
        if self.open {
            self.close_shelf();
        } else {
            self.open_shelf(true);
        }
    }

    pub fn close_overlays(&mut self) {
        self.preview_id = None;
        self.menu = None;
        self.recording_hotkey = false;
        self.clear_menu_open = false;
        self.clear_armed_at = None;
        self.lang_menu_open = false;
        self.style_menu_open = false;
        self.expanded = None;
        self.split_drag = None;
        self.drag_started_at = None;
        self.view = View::List;
        self.query.clear();
        self.filter = TypeFilter::All;
        self.emoji_scroll_reset = true;
    }

    /* --------------------------- event handling --------------------------- */

    pub fn handle_platform_events(&mut self, ctx: &Context) {
        let mut events: Vec<PlatformEvent> = self.platform.poll_events();
        events.extend(self.event_rx.try_iter());
        for event in events {
            match event {
                PlatformEvent::HotkeyToggle => self.toggle_shelf(),
                PlatformEvent::TrayShow => self.toggle_shelf(),
                PlatformEvent::TraySettings => {
                    self.open_shelf(true);
                    self.view = View::Settings;
                    self.preview_id = None;
                }
                PlatformEvent::TrayToggleIncognito => {
                    let next = !self.settings.incognito;
                    self.patch_settings(ctx, |s| s.incognito = next);
                }
                PlatformEvent::TrayToggleHover => {
                    let next = !self.settings.hover_activation;
                    self.patch_settings(ctx, |s| s.hover_activation = next);
                }
                PlatformEvent::TraySetPosition(pos) => {
                    self.patch_settings(ctx, |s| s.stick_position = pos);
                }
                PlatformEvent::TrayClearHistory => {
                    self.store.clear_unpinned();
                    self.watcher.resync_signature();
                }
                PlatformEvent::TrayQuit => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                PlatformEvent::SecondInstanceShow => {
                    self.open_shelf(true);
                }
            }
        }
    }

    pub fn poll_clipboard(&mut self, ctx: &Context, now: i64) {
        if let Some(at) = self.pending_resync_at {
            if now >= at {
                self.pending_resync_at = None;
                self.watcher.resync_signature();
                self.watcher
                    .set_paused(self.settings.incognito || self.demo);
            }
        }
        if self.demo {
            return;
        }
        let events = self.watcher.poll(now);
        for event in events {
            match event {
                WatcherEvent::CopyHint => {
                    self.clipboard_activity_at = now;
                    if self.settings.show_copy_indicator {
                        self.copy_indicator_at = Some(now);
                        ctx.request_repaint();
                    }
                }
                WatcherEvent::Captured(captured) => {
                    let limit = self.settings.history_limit;
                    let (outcome, _evicted) =
                        self.store
                            .add(captured.data, limit, now, captured.image_png.as_deref());
                    let _ = outcome;
                    self.scroll_to_top = true;
                    ctx.request_repaint();
                }
            }
        }
    }

    /* ----------------------------- clipboard ----------------------------- */

    pub fn write_item_clipboard(&mut self, id: &str, plain: bool) -> bool {
        let Some(item) = self.store.get(id).cloned() else {
            return false;
        };
        let write = match &item.data {
            ItemData::Text { text, html, .. } => {
                let full = self.store.get_full_text(id);
                let raw_text = if full.is_empty() { text.clone() } else { full };
                let (text_out, html_out) =
                    format_tabular_data_for_clipboard(&raw_text, html.as_deref());
                ClipboardWrite::Text {
                    text: text_out,
                    html: if plain { None } else { html_out },
                    plain,
                }
            }
            ItemData::Image {
                image_id,
                width,
                height,
                ext,
                ..
            } => {
                let Some(path) = self
                    .store
                    .resolve_stored_image_path(image_id, ext.as_deref())
                else {
                    return false;
                };
                let Ok(png) = std::fs::read(path) else {
                    return false;
                };
                ClipboardWrite::Image {
                    png,
                    width: *width,
                    height: *height,
                }
            }
            ItemData::ImageCollection { images } => {
                let mut paths = Vec::new();
                for img in images {
                    if let Some(path) = self
                        .store
                        .resolve_stored_image_path(&img.image_id, img.ext.as_deref())
                    {
                        paths.push(path.to_string_lossy().to_string());
                    }
                }
                if paths.len() == 1 {
                    if let Ok(png) = std::fs::read(&paths[0]) {
                        ClipboardWrite::Image {
                            png,
                            width: images[0].width,
                            height: images[0].height,
                        }
                    } else {
                        return false;
                    }
                } else if !paths.is_empty() {
                    ClipboardWrite::Files { paths }
                } else {
                    return false;
                }
            }
            ItemData::Files { paths, .. } => {
                let valid: Vec<String> = paths
                    .iter()
                    .filter(|p| Path::new(p).exists())
                    .cloned()
                    .collect();
                if valid.is_empty() {
                    return false;
                }
                ClipboardWrite::Files { paths: valid }
            }
        };
        let ok = self.platform.write_clipboard(&write);
        if ok {
            self.internal_copy_guard_at = now_ms();
            self.watcher.resync_signature();
        }
        ok
    }

    pub fn write_subitem_clipboard(&mut self, req: &DragRequest) -> bool {
        let Some(item) = self.store.get(&req.id).cloned() else {
            return false;
        };
        let write = match &item.data {
            ItemData::ImageCollection { images } => {
                let Some(image_id) = req.image_id.as_deref() else {
                    return false;
                };
                let Some(img) = images.iter().find(|i| i.image_id == image_id) else {
                    return false;
                };
                let Some(path) = self
                    .store
                    .resolve_stored_image_path(&img.image_id, img.ext.as_deref())
                else {
                    return false;
                };
                let Ok(png) = std::fs::read(path) else {
                    return false;
                };
                ClipboardWrite::Image {
                    png,
                    width: img.width,
                    height: img.height,
                }
            }
            ItemData::Files { .. } => {
                let Some(paths) = req.paths.clone().filter(|p| !p.is_empty()) else {
                    return false;
                };
                ClipboardWrite::Files { paths }
            }
            _ => return false,
        };
        let ok = self.platform.write_clipboard(&write);
        if ok {
            self.internal_copy_guard_at = now_ms();
            self.watcher.resync_signature();
        }
        ok
    }

    pub fn copy_item(&mut self, id: &str) {
        let available = self.store.get(id).is_some();
        if !available {
            return;
        }
        if self.write_item_clipboard(id, false) {
            self.copied_flash = Some((id.to_string(), now_ms()));
            if self.settings.sound_effects && !self.demo {
                self.platform.play_sound(Sound::Copy);
            }
        } else {
            let msg = self.t("toast.imageUnavailable");
            self.toast(msg, ToastTone::Error);
        }
    }

    pub fn copy_subitem(&mut self, req: &DragRequest) {
        if self.write_subitem_clipboard(req) {
            self.copied_flash = Some((req.id.clone(), now_ms()));
            if self.settings.sound_effects && !self.demo {
                self.platform.play_sound(Sound::Copy);
            }
        } else {
            let msg = self.t("toast.imageUnavailable");
            self.toast(msg, ToastTone::Error);
        }
    }

    pub fn paste_item(&mut self, id: &str, plain: bool) {
        let now = now_ms();
        if now - self.paste_guard_at < 450 {
            return;
        }
        self.paste_guard_at = now;
        let Some(item) = self.store.get(id).cloned() else {
            return;
        };
        let message_unavailable = match &item.data {
            ItemData::Image { image_id, ext, .. } => self
                .store
                .resolve_stored_image_path(image_id, ext.as_deref())
                .is_none(),
            ItemData::ImageCollection { images } => images.iter().all(|img| {
                self.store
                    .resolve_stored_image_path(&img.image_id, img.ext.as_deref())
                    .is_none()
            }),
            ItemData::Files { paths, .. } => paths.iter().all(|p| !Path::new(p).exists()),
            ItemData::Text { .. } => false,
        };
        if message_unavailable {
            let msg = if matches!(item.data, ItemData::Files { .. }) {
                self.t("toast.fileUnavailable")
            } else {
                self.t("toast.imageUnavailable")
            };
            self.toast(msg, ToastTone::Error);
            return;
        }
        self.watcher.set_paused(true);
        self.close_shelf();
        let wrote = self.write_item_clipboard(id, plain);
        if !wrote {
            self.pending_resync_at = Some(now + 350);
            let msg = self.t("toast.imageUnavailable");
            self.toast(msg, ToastTone::Error);
            return;
        }
        if self.settings.move_pasted_to_top {
            self.store.touch(id, now, true);
        }
        if !self.demo {
            self.platform.paste_to_last_foreground(plain);
        }
        self.pending_resync_at = Some(now + 350);
    }

    pub fn paste_subitem(&mut self, req: &DragRequest) {
        let now = now_ms();
        if now - self.paste_guard_at < 450 {
            return;
        }
        self.paste_guard_at = now;
        self.watcher.set_paused(true);
        self.close_shelf();
        if !self.write_subitem_clipboard(req) {
            self.pending_resync_at = Some(now + 350);
            let msg = self.t("toast.fileUnavailable");
            self.toast(msg, ToastTone::Error);
            return;
        }
        if !self.demo {
            self.platform.paste_to_last_foreground(false);
        }
        self.pending_resync_at = Some(now + 350);
    }

    pub fn toggle_pin(&mut self, id: &str) {
        let Some(item) = self.store.get(id) else {
            return;
        };
        let next = !item.pinned;
        if self.store.set_pinned(id, next) {
            self.pin_glow = Some((next, now_ms()));
            let msg = if next {
                self.t("toast.itemPinned")
            } else {
                self.t("toast.itemUnpinned")
            };
            self.toast(msg, ToastTone::Info);
        }
    }

    pub fn delete_item(&mut self, id: &str) {
        if self.store.delete(id).is_some() {
            if self.preview_id.as_deref() == Some(id) {
                self.preview_id = None;
            }
            if self.menu.as_ref().map(|m| m.item_id.as_str()) == Some(id) {
                self.menu = None;
            }
            self.watcher.resync_signature();
            let msg = self.t("toast.itemDeleted");
            self.toast(msg, ToastTone::Info);
        }
    }

    pub fn clear_recent(&mut self, hours: u32) {
        if hours == 0 {
            self.store.clear_unpinned();
        } else {
            self.store.clear_recent(hours, now_ms());
        }
        self.preview_id = None;
        self.menu = None;
        self.watcher.resync_signature();
    }

    pub fn set_note(&mut self, id: &str, note: Option<String>) {
        let normalized = edge_drop_core::store::normalize_note(note.as_deref());
        if self.store.set_note(id, normalized.as_deref()) {
            if self.menu.as_ref().map(|m| m.item_id.as_str()) == Some(id) {
                self.menu = None;
            }
        } else {
            let msg = self.t("toast.noteFailed");
            self.toast(msg, ToastTone::Error);
        }
    }

    pub fn copy_text_clipboard(&mut self, text: &str, quiet: bool) -> bool {
        let ok = self.platform.write_clipboard(&ClipboardWrite::Text {
            text: text.to_string(),
            html: None,
            plain: true,
        });
        if ok {
            self.internal_copy_guard_at = now_ms();
            self.watcher.resync_signature();
            if !quiet {
                let msg = self.t("toast.copiedToClipboard");
                self.toast(msg, ToastTone::Info);
            }
        }
        ok
    }

    pub fn copy_clean_link(&mut self, id: &str) {
        let Some(item) = self.store.get(id).cloned() else {
            return;
        };
        if let ItemData::Text { text, .. } = item.data {
            let clean = url_preview::clean_link(text.trim());
            if self.platform.write_clipboard(&ClipboardWrite::Text {
                text: clean,
                html: None,
                plain: true,
            }) {
                self.internal_copy_guard_at = now_ms();
                self.watcher.resync_signature();
                let msg = self.t("toast.copiedToClipboard");
                self.toast(msg, ToastTone::Info);
            }
        }
    }

    pub fn open_link(&mut self, id: &str) {
        let Some(item) = self.store.get(id).cloned() else {
            return;
        };
        if let ItemData::Text { text, is_url, .. } = item.data {
            let target = if is_url {
                text.trim().to_string()
            } else {
                url_preview::external_href(text.trim())
            };
            if !self.platform.open_external(&target) {
                let msg = self.t("toast.copiedToClipboard");
                self.toast(msg, ToastTone::Info);
            }
        }
    }

    pub fn reveal_item(&mut self, path: &str) {
        if !self.platform.reveal_in_folder(path) {
            let msg = self.t("toast.fileUnavailable");
            self.toast(msg, ToastTone::Error);
        }
    }

    pub fn save_to_downloads(&mut self, id: &str) {
        let Some(item) = self.store.get(id).cloned() else {
            return;
        };
        let dir = self.platform.downloads_dir();
        let _ = std::fs::create_dir_all(&dir);
        match &item.data {
            ItemData::Image {
                image_id,
                ext,
                source,
                file_name,
                ..
            } => {
                let Some(path) = self
                    .store
                    .resolve_stored_image_path(image_id, ext.as_deref())
                else {
                    let msg = self.t("toast.imageUnavailable");
                    self.toast(msg, ToastTone::Error);
                    return;
                };
                let pretty = edge_drop_core::format::format_image_display_name(
                    &path.to_string_lossy(),
                    Some(item.captured_at),
                    *source,
                    file_name.as_deref(),
                    &self.lang,
                );
                let target = unique_download_path(&dir, &pretty, "png");
                match std::fs::copy(&path, &target) {
                    Ok(_) => {
                        let name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let msg = self.t_args("toast.savedToDownloads", &[("name", &name)]);
                        self.toast(msg, ToastTone::Info);
                    }
                    Err(_) => {
                        let msg = self.t("toast.saveImagesFailed");
                        self.toast(msg, ToastTone::Error);
                    }
                }
            }
            ItemData::ImageCollection { images } => {
                let mut count = 0;
                for img in images {
                    if let Some(path) = self
                        .store
                        .resolve_stored_image_path(&img.image_id, img.ext.as_deref())
                    {
                        let pretty = edge_drop_core::format::format_image_display_name(
                            &path.to_string_lossy(),
                            Some(item.captured_at),
                            img.source,
                            img.file_name.as_deref(),
                            &self.lang,
                        );
                        let target = unique_download_path(&dir, &pretty, "png");
                        if std::fs::copy(&path, &target).is_ok() {
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    let msg = self.t_plural("count.savedToDownloads", count, &[]);
                    self.toast(msg, ToastTone::Info);
                } else {
                    let msg = self.t("toast.saveImagesFailed");
                    self.toast(msg, ToastTone::Error);
                }
            }
            ItemData::Files { paths, .. } => {
                let mut saved = 0;
                let mut last_name = String::new();
                for p in paths {
                    let src = Path::new(p);
                    if !src.is_file() {
                        continue;
                    }
                    let Some(name) = src.file_name().map(|n| n.to_string_lossy().to_string())
                    else {
                        continue;
                    };
                    let target = unique_download_path(&dir, &name, "");
                    if std::fs::copy(src, &target).is_ok() {
                        saved += 1;
                        last_name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                    }
                }
                if saved > 0 {
                    let msg = self.t_args("toast.savedToDownloads", &[("name", &last_name)]);
                    self.toast(msg, ToastTone::Info);
                } else {
                    let msg = self.t("toast.fileUnavailable");
                    self.toast(msg, ToastTone::Error);
                }
            }
            ItemData::Text { .. } => {}
        }
    }

    pub fn split_subitem(&mut self, req: &DragRequest) {
        let now = now_ms();
        if self.store.split(req, now) {
            self.expanded = None;
        }
    }

    pub fn remove_subitem(&mut self, req: &DragRequest) {
        if self.store.remove_subitem(req) {
            self.expanded = None;
        }
    }

    pub fn add_files(&mut self, paths: Vec<String>) {
        let clean: Vec<String> = paths
            .into_iter()
            .filter(|p| !p.trim().is_empty() && Path::new(p).exists())
            .collect();
        if clean.is_empty() {
            return;
        }
        let now = now_ms();
        let limit = self.settings.history_limit;
        for chunk in clean.chunks(MAX_STACK) {
            let entries = chunk
                .iter()
                .map(|p| ItemStore::file_entry(p))
                .collect::<Vec<_>>();
            let data = ItemData::Files {
                paths: chunk.to_vec(),
                entries,
            };
            let (_, _) = self.store.add(data, limit, now, None);
        }
        self.scroll_to_top = true;
    }

    /* ------------------------------ textures ----------------------------- */

    pub fn image_texture(
        &mut self,
        ctx: &Context,
        image_id: &str,
        ext: Option<&str>,
    ) -> Option<TextureHandle> {
        if let Some(handle) = self.image_textures.get(image_id) {
            return Some(handle.clone());
        }
        if self.image_failed.contains(image_id) {
            return None;
        }
        let Some(path) = self.store.resolve_stored_image_path(image_id, ext) else {
            self.image_failed.insert(image_id.to_string());
            return None;
        };
        let Ok(bytes) = std::fs::read(path) else {
            self.image_failed.insert(image_id.to_string());
            return None;
        };
        let Ok(decoded) = image::load_from_memory(&bytes) else {
            self.image_failed.insert(image_id.to_string());
            return None;
        };
        let rgba = decoded.to_rgba8();
        let (w, h) = rgba.dimensions();
        let (w, h, data) = if w.max(h) > 1100 {
            let scale = 1100.0 / w.max(h) as f32;
            let nw = ((w as f32 * scale).round() as u32).max(1);
            let nh = ((h as f32 * scale).round() as u32).max(1);
            let resized =
                image::imageops::resize(&rgba, nw, nh, image::imageops::FilterType::Triangle);
            (nw, nh, resized.into_raw())
        } else {
            (w, h, rgba.into_raw())
        };
        let color = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
        let handle = ctx.load_texture(format!("img:{image_id}"), color, TextureOptions::LINEAR);
        if self.image_textures.len() > 120 {
            self.image_textures.clear();
        }
        self.image_textures
            .insert(image_id.to_string(), handle.clone());
        Some(handle)
    }

    pub fn emoji_texture(&mut self, ctx: &Context, img: &str) -> Option<TextureHandle> {
        if let Some(handle) = self.emoji_textures.get(img) {
            return Some(handle.clone());
        }
        let bytes = crate::emoji_images::png_for(img)?;
        let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = decoded.dimensions();
        let color = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], decoded.as_raw());
        let handle = ctx.load_texture(format!("emoji:{img}"), color, TextureOptions::LINEAR);
        self.emoji_textures.insert(img.to_string(), handle.clone());
        Some(handle)
    }

    /* ------------------------------- emoji ------------------------------- */

    fn recents_path(&self) -> PathBuf {
        self.platform.data_dir().join("emoji_recents.json")
    }

    pub fn load_emoji_recents(&mut self) {
        let path = self.recents_path();
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
                self.emoji_recents = list.into_iter().take(64).collect();
            }
        }
    }

    fn save_emoji_recents(&self) {
        if let Ok(json) = serde_json::to_string(&self.emoji_recents) {
            let _ = std::fs::write(self.recents_path(), json);
        }
    }

    pub fn use_emoji(&mut self, unified: &str) {
        let Some(e) = emoji::find_by_unified(unified) else {
            return;
        };
        let glyph = emoji::glyph_string(e);
        if self.platform.write_clipboard(&ClipboardWrite::Text {
            text: glyph.clone(),
            html: None,
            plain: true,
        }) {
            self.internal_copy_guard_at = now_ms();
            self.watcher.resync_signature();
            self.emoji_recents.retain(|u| u != unified);
            self.emoji_recents.insert(0, unified.to_string());
            self.emoji_recents.truncate(48);
            self.save_emoji_recents();
            if !self.demo {
                self.platform.paste_to_last_foreground(false);
                self.close_shelf();
            }
            self.toast(self.t("toast.copiedToClipboard"), ToastTone::Info);
        }
    }

    /* ------------------------------ onboarding ---------------------------- */

    pub fn finish_onboarding(&mut self) {
        self.onboarding_page = None;
        self.patch_settings_now(|s| {
            s.tutorial_completed = true;
            s.onboarding_version = Some(1);
        });
    }

    /* ------------------------------ filtering ----------------------------- */

    pub fn item_matches_filter(&self, item: &ClipboardItem) -> bool {
        match self.filter {
            TypeFilter::All => true,
            TypeFilter::Text => match &item.data {
                ItemData::Text {
                    text,
                    is_url,
                    is_color,
                    ..
                } => !*is_url && !*is_color && edge_drop_core::color::parse_color(text).is_none(),
                _ => false,
            },
            TypeFilter::Links => matches!(&item.data, ItemData::Text { is_url: true, .. }),
            TypeFilter::Images => match &item.data {
                ItemData::Image { .. } | ItemData::ImageCollection { .. } => true,
                ItemData::Files { .. } => is_image_only_file_item(item),
                _ => false,
            },
            TypeFilter::Files => match &item.data {
                ItemData::Files { .. } => !is_image_only_file_item(item),
                _ => false,
            },
            TypeFilter::Colors => match &item.data {
                ItemData::Text { text, is_color, .. } => {
                    *is_color || edge_drop_core::color::parse_color(text).is_some()
                }
                _ => false,
            },
        }
    }

    pub fn item_matches_query(
        &self,
        item: &ClipboardItem,
        words: &[edge_drop_core::search::SearchWord],
    ) -> bool {
        if words.is_empty() {
            return true;
        }
        let content: String = match &item.data {
            ItemData::Text { text, .. } => text.clone(),
            ItemData::Files { paths, .. } => paths
                .iter()
                .map(|p| edge_drop_core::format::basename(p))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        let title = match &item.data {
            ItemData::Text { link_title, .. } => link_title.as_deref(),
            _ => None,
        };
        let text = search_text([Some(content.as_str()), title, item.note.as_deref()]);
        matches_words(&text, words)
    }

    pub fn filtered_items(&self) -> Vec<ClipboardItem> {
        let words = query_words(&self.query);
        let mut pinned = Vec::new();
        let mut recent = Vec::new();
        for item in self.store.items() {
            if !self.item_matches_filter(item) {
                continue;
            }
            if !self.item_matches_query(item, &words) {
                continue;
            }
            if item.pinned {
                pinned.push(item.clone());
            } else {
                recent.push(item.clone());
            }
        }
        pinned.extend(recent);
        pinned
    }

    /* -------------------------------- demo -------------------------------- */

    fn seed_demo(&mut self) {
        if !self.store.is_empty() {
            return;
        }
        let now = now_ms();
        let limit = 500u32;

        let link = "https://github.com/nam091/Edge-Drop-Rust";
        let mut data = ItemData::text(link, None, true, false);
        if let ItemData::Text { link_title, .. } = &mut data {
            *link_title = Some("nam091/Edge-Drop-Rust: Clipboard shelf for Windows".into());
        }
        let (link_outcome, _) = self.store.add(data, limit, now - 12_000, None);
        let link_id = match link_outcome {
            edge_drop_core::store::AddOutcome::Added { id } => Some(id),
            edge_drop_core::store::AddOutcome::Bumped { id } => Some(id),
        };

        let (outcome, _) = self.store.add(
            ItemData::text(
                "Sketch out the release notes for the new clipboard shelf — keep it short, friendly and focused on what changed.",
                None,
                false,
                false,
            ),
            limit,
            now - 95_000,
            None,
        );
        if let edge_drop_core::store::AddOutcome::Added { id } = outcome {
            self.store.set_note(&id, Some("Release plan"));
        }

        let (outcome, _) = self.store.add(
            ItemData::text("#8B5CF6", None, false, true),
            limit,
            now - 180_000,
            None,
        );
        if let edge_drop_core::store::AddOutcome::Added { id } = outcome {
            self.store.set_pinned(&id, true);
        }

        let code = "fn main() {\n    let shelf = Shelf::open(Edge::Left);\n    for item in shelf.items() {\n        println!(\"{}\", item.kind());\n    }\n}";
        self.store.add(
            ItemData::text(code, None, false, false),
            limit,
            now - 260_000,
            None,
        );

        // Demo image: a soft violet gradient PNG.
        let (w, h) = (640u32, 400u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let fx = x as f32 / w as f32;
                let fy = y as f32 / h as f32;
                let r = (60.0 + 110.0 * fx + 30.0 * fy) as u8;
                let g = (36.0 + 60.0 * fy + 20.0 * (1.0 - fx)) as u8;
                let b = (120.0 + 110.0 * (1.0 - fy) + 20.0 * fx) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let img = image::RgbaImage::from_raw(w, h, rgba).unwrap();
        let mut png = Vec::new();
        {
            let mut cursor = std::io::Cursor::new(&mut png);
            let _ =
                image::DynamicImage::ImageRgba8(img).write_to(&mut cursor, image::ImageFormat::Png);
        }
        if !png.is_empty() {
            let image_id = create_id();
            let mut fields = ImageFields::new(image_id, w, h, png.len() as u64);
            fields.source = Some(ImageSource::Screenshot);
            let data = ItemData::image(fields);
            self.store.add(data, limit, now - 340_000, Some(&png));
        }

        // Demo files: small real files in the data directory.
        let demo_dir = self.platform.data_dir().join("demo-files");
        let _ = std::fs::create_dir_all(&demo_dir);
        let names = ["Q3-roadmap.pdf", "Launch-checklist.txt", "Brand-assets.zip"];
        let mut paths = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let p = demo_dir.join(name);
            if !p.exists() {
                let _ = std::fs::write(&p, format!("Edge-Drop demo file {}\n", i + 1));
            }
            paths.push(p.to_string_lossy().to_string());
        }
        let entries = paths.iter().map(|p| ItemStore::file_entry(p)).collect();
        self.store.add(
            ItemData::Files { paths, entries },
            limit,
            now - 420_000,
            None,
        );

        if let Some(id) = link_id {
            self.store.set_pinned(&id, true);
        }
    }
}

fn pick_display(displays: &[DisplayInfo], settings: &Settings) -> DisplayInfo {
    if let Some(id) = settings.stick_display_id {
        if let Some(found) = displays.iter().find(|d| d.id == id) {
            return found.clone();
        }
    }
    if let Some(saved) = settings.stick_display_work_area {
        if let Some(found) = displays.iter().find(|d| {
            (d.work_area.width - saved.width).abs() < 2.0
                && (d.work_area.height - saved.height).abs() < 2.0
        }) {
            return found.clone();
        }
    }
    displays
        .iter()
        .find(|d| d.is_primary)
        .cloned()
        .unwrap_or_else(|| {
            displays.first().cloned().unwrap_or(DisplayInfo {
                id: 1,
                bounds: CoreRect::new(0.0, 0.0, 1920.0, 1080.0),
                work_area: CoreRect::new(0.0, 0.0, 1920.0, 1040.0),
                is_primary: true,
                name: "Primary".into(),
                scale_factor: 1.0,
            })
        })
}

pub fn logical_work(display: &DisplayInfo) -> CoreRect {
    let scale = if display.scale_factor > 0.1 {
        display.scale_factor
    } else {
        1.0
    };
    CoreRect::new(
        display.work_area.x / scale,
        display.work_area.y / scale,
        display.work_area.width / scale,
        display.work_area.height / scale,
    )
}

pub fn is_image_only_file_item(item: &ClipboardItem) -> bool {
    let ItemData::Files { paths, entries } = &item.data else {
        return false;
    };
    if paths.is_empty() {
        return false;
    }
    if entries.iter().any(|e| e.is_directory == Some(true)) {
        return false;
    }
    paths
        .iter()
        .all(|p| edge_drop_core::file_kind::is_image_path(p))
}

fn unique_download_path(dir: &Path, name: &str, default_ext: &str) -> PathBuf {
    let trimmed = name.trim().trim_matches('"');
    let mut candidate_name = if trimmed.is_empty() {
        format!(
            "file.{}",
            if default_ext.is_empty() {
                "bin"
            } else {
                default_ext
            }
        )
    } else {
        trimmed.to_string()
    };
    if Path::new(&candidate_name).extension().is_none() && !default_ext.is_empty() {
        candidate_name = format!("{candidate_name}.{default_ext}");
    }
    let mut target = dir.join(&candidate_name);
    if !target.exists() {
        return target;
    }
    let path = Path::new(&candidate_name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    for i in 1..10_000 {
        let next = if ext.is_empty() {
            format!("{stem} ({i})")
        } else {
            format!("{stem} ({i}).{ext}")
        };
        target = dir.join(next);
        if !target.exists() {
            return target;
        }
    }
    target
}

pub fn screen_cursor(platform: &Platform, display: &DisplayInfo) -> (f64, f64) {
    let (cx, cy) = platform.cursor_position();
    let scale = if display.scale_factor > 0.1 {
        display.scale_factor
    } else {
        1.0
    };
    (cx as f64 / scale, cy as f64 / scale)
}
