# Architecture

Edge-Drop is a three-crate Cargo workspace:

| Crate | Responsibility | OS calls |
| --- | --- | --- |
| `edge-drop-core` | Domain model, persistence, settings, clipboard classification, search, color/code/link detection, URL preview, i18n, emoji catalog, geometry, edge-hover state machine | none |
| `edge-drop-platform` | Clipboard backend, watcher state machine, Win32 services, portable fallback | isolated here |
| `edge-drop-app` | eframe/egui application, custom painting, interaction, window placement | through the platform trait |

## Data flow

```
OS clipboard ──► ClipboardBackend (platform)
                     │  sequence number + raw snapshot (text/html/image/files/privacy flags)
                     ▼
              ClipboardWatcher (platform)          settles, coalesces, absorbs Explorer late formats
                     │  CopyHint / Captured(ItemData, png)
                     ▼
                ItemStore (core)  ──►  items.json + images/*.png + payloads/*.txt (DPAPI envelope)
                     │
                     ▼
                  App (app)  ──►  filtered_items() ──► cards / preview flyout
                     │
                     └─►  Platform::write_clipboard / paste_to_last_foreground / tray / hotkey
```

### Core (`crates/edge-drop-core`)

- `model.rs` — `ClipboardItem`, `ItemData` (`text`, `image`, `image-collection`, `files`), geometry/display structs, filters.
- `store.rs` — atomic JSON persistence, signature index (dedupe + hit counts), trimming that keeps pinned/noted items, merge/split/remove-subitem, image staging, long-text payload files, DPAPI-compatible encrypted envelope, unreadable-index recovery.
- `settings.rs` — the original default settings and clamping rules, stored as camelCase JSON.
- `clipboard_rules.rs` — decides what a clipboard snapshot means (files vs image vs text), normalizes text, formats tabular clipboard data, honors privacy opt-out formats, detects screenshot intent.
- `url_preview.rs` + `url_preview_data.rs` — offline link parsing for dozens of services (GitHub, YouTube, Reddit, Wikipedia, Spotify, X, Google, Amazon, Figma, Notion, npm, arXiv, …), tracking-parameter stripping, redirect unwrapping, IDN/punycode display.
- `color.rs`, `code_detect.rs`, `file_kind.rs`, `link_text.rs`, `format.rs`, `search.rs` — small pure helpers.
- `hotkey.rs` — accelerator parsing, formatting and Win32 virtual-key mapping.
- `i18n.rs` + `translations/` — 31 embedded dictionaries with plural rules and RTL metadata.
- `emoji.rs` + `data/emoji.json` — 1,911 Twemoji entries with categories and search.
- `geometry.rs` — shelf layout on a display work area for left/right/top docks, preview flyout column, trigger strip.
- `edge_hover.rs` — pure state machine for dwell-to-open, hysteresis, grace-to-close, flyout/menu keep-open regions, fullscreen suppression.

### Platform (`crates/edge-drop-platform`)

- `watcher.rs` — clipboard watcher state machine: polls a backend sequence number, waits for the clipboard to settle, coalesces duplicate events, absorbs Explorer's late format writes, supports pause/incognito and signature resync after internal copies.
- `win/clipboard.rs` — Win32 clipboard: reads `CF_UNICODETEXT`, HTML Format (CF_HTML), PNG and CF_DIB/CF_DIBV5 (decoded to RGBA and re-encoded as PNG), `CF_HDROP`, `FileNameW`; checks `CanIncludeInClipboardHistory`, `CanUploadToCloudClipboard`, `ExcludeClipboardContentFromMonitorProcessing` and viewer-ignore formats; writes text/HTML, images (PNG + DIB) and file drop lists atomically.
- `win/hotkey.rs` — dedicated message-loop thread using `RegisterHotKey` with live re-registration.
- `win/tray.rs` — tray icon and localized context menu via `tray-icon`/`muda`, with checkmarks mirroring settings.
- `win/dpapi.rs` — `CryptProtectData`/`CryptUnprotectData` for the history index.
- `win/sound.rs` — synthesized WAV chimes played with `PlaySound` (memory, async).
- `win/mod.rs` — display enumeration with per-monitor DPI, cursor position, fullscreen detection, foreground tracking, Ctrl+V auto-paste via `SendInput`, single-instance mutex + named event, launch-at-login registry entry, shell integration.
- `fallback.rs` — in-memory clipboard and no-op services so the UI runs on Linux/macOS for development and screenshots.

### App (`crates/edge-drop-app`)

- `main.rs` — CLI flags (`--demo`, `--open`, `--settings`, `--emoji`, `--preview`, `--screenshot`), transparent always-on-top frameless window.
- `app.rs` — application state, platform event pump, clipboard capture, paste/copy orchestration, settings patching, window geometry and click-through management, texture caches, demo seeding.
- `theme.rs` — palette, embedded fonts (Plus Jakarta Sans, JetBrains Mono), egui style, layout helpers.
- `icons.rs` — vector line icons painted with egui shapes.
- `widgets.rs` — custom-painted buttons, toggles, segmented pills, sliders.
- `ui/mod.rs` — shelf shell (header filters, search, list, footer), edge bar, copy indicator, toasts, eframe update loop.
- `ui/card.rs` — card measurement and painting for every item kind, hover actions, expanded sub-item rows.
- `ui/flyout.rs` — preview flyout for text, links, colors, code, images, collections and files.
- `ui/settings.rs` — Behaviour / Position / Appearance settings with language picker, hotkey recorder, sliders.
- `ui/emoji_view.rs` — category bar and virtualized emoji grid.
- `ui/overlays.rs` — context menu, note editor, clear menu, language/style pickers, welcome tour.

## Window model

The window always covers the shelf panel (plus the flyout column when a preview is open). It is transparent, frameless, always on top and excluded from the taskbar. When the shelf is closed the window is click-through and only a thin black edge bar is painted; the cursor is polled globally and fed to `EdgeHover` with the logical work area of the chosen display. Opening the shelf disables click-through, animates the panel in from the docked edge, and restores focus/foreground for auto-paste when an item is clicked.

Geometry is computed in logical pixels (physical work area divided by the display scale factor); Win32 reports physical cursor coordinates and they are divided by the same scale. All painting is custom egui shapes so the visual language (deep black glass, 18px cards, violet accent, hairline borders) matches the original.

## Storage format

`%APPDATA%\Edge-Drop-Rust`:

- `items.json` — `{ v, encrypted, payload }`; with DPAPI available, `payload` is base64 ciphertext of the item list. Older plain arrays are migrated on load.
- `images/<imageId>.<ext>` — captured images.
- `payloads/<itemId>.txt` — full text for items longer than 300 characters.
- `settings.json` — camelCase settings object.
- `emoji_recents.json` — recently used emoji.

Unreadable or corrupt index files are set aside rather than overwritten.
