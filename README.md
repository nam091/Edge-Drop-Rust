# Edge-Drop (Rust)

**A clipboard shelf that lives on the edge of your screen — rewritten from scratch in pure Rust for Windows.**

Edge-Drop keeps everything you copy (text, links, colors, code, images and files) on a slim shelf that slides out of the left, right or top edge of your display. Hover the edge or press `Alt+C`, click a card to paste it straight into the app you came from, pin the things you use often, and find anything again with instant search or notes.

The original Electron/TypeScript application was re-implemented as a single native executable: no Electron runtime, no Node.js, no bundled browser. The core logic is a dependency-free Rust library with unit tests; the Windows integration talks to Win32 directly.

## Screenshots

| Shelf | Preview flyout |
| --- | --- |
| ![Shelf](docs/screenshots/shelf.png) | ![Preview flyout](docs/screenshots/preview.png) |

| Settings | Emoji picker |
| --- | --- |
| ![Settings](docs/screenshots/settings.png) | ![Emoji picker](docs/screenshots/emoji.png) |

## Features

- **Edge-docked shelf** — left, right or top edge, any monitor, adjustable height, trigger zone and hover delay.
- **Clipboard history** — text, links (with offline link previews), colors, detected code, images, image stacks and file bundles.
- **Paste anywhere** — click a card to copy and auto-paste into the previously focused app; `Shift`+click or the context menu pastes as plain text.
- **Search & notes** — accent-insensitive, punctuation-tolerant search across text, file names, link titles and notes; right-click a card to add a note.
- **Preview flyout** — full text, code with line numbers, color formats (HEX/RGB/HSL), large images, image stacks and file bundles with copy/save actions.
- **Emoji library** — 1,900+ Twemoji images across 9 categories with recents; click to paste.
- **Pinning, merging & stacks** — pin favourites, expand file/image bundles, split sub-items out, merge compatible cards.
- **Privacy first** — everything stays on your machine; the history index is encrypted at rest with Windows DPAPI, incognito mode pauses capture, and clipboard privacy opt-out formats are respected.
- **31 UI languages**, including Vietnamese, with system-language detection.
- **Tray icon & global hotkey** — `Alt+C` by default, fully remappable in Settings.
- **Polished dark UI** — bundled Plus Jakarta Sans and JetBrains Mono, compact or modern card layout, optional sound effects, copy indicator on the screen edge, and a first-run welcome tour.

## Download

Grab the latest `edge-drop.exe` from the [Actions](../../actions) build artifacts, or build it yourself:

```powershell
# On Windows with the MSVC toolchain
cargo build --release -p edge-drop-app
# -> target\release\edge-drop.exe
```

Cross-compiling from Linux (GNU toolchain):

```bash
rustup target add x86_64-pc-windows-gnu
sudo apt install gcc-mingw-w64-x86-64
cargo build --release -p edge-drop-app --target x86_64-pc-windows-gnu
# -> target/x86_64-pc-windows-gnu/release/edge-drop.exe
```

> **Rust 1.101.0 GNU linker regression:** binaries linked with the default GNU
> linker crash with `0xC0000005` before `main()` on Windows when ASLR is active
> ([rust-lang/rust#168322](https://github.com/rust-lang/rust/issues/168322)).
> Use Rust 1.100.0 for GNU cross-builds, or pass
> `RUSTFLAGS="-C link-arg=-Wl,--disable-dynamicbase"`, or build with the MSVC
> toolchain (recommended; the repository's `.cargo/config.toml` links the CRT
> statically so the MSVC executable has no extra runtime DLL dependencies).

The executable is self-contained: fonts, emoji, icons and all translations are embedded.

## Troubleshooting

- **Nothing appears after launch:** Edge-Drop falls back from OpenGL (`glow`) to Direct3D (`wgpu`, including software WARP) automatically. If both fail, a message box explains the error and details are written to `%APPDATA%\Edge-Drop-Rust\edge-drop.log`. You can force a renderer with `EDGE_DROP_RENDERER=wgpu` or an opaque window with `EDGE_DROP_OPAQUE=1`.
- **Started at login:** the registry entry passes `--autostart`, so the shelf starts silently in the tray; double-clicking the executable opens the shelf.
- **Windows SmartScreen:** the executable is unsigned, so choose *More info → Run anyway* if Windows shows a warning.

## Usage

| Action | How |
| --- | --- |
| Open / close the shelf | Hover the docked screen edge, or press `Alt+C` |
| Paste a card | Click it (auto-pastes into your previous app) |
| Paste as plain text | `Shift`+click a text card, or right-click → Paste as plain text |
| Copy without closing | Hover a card → copy button |
| Preview | Hover a card → eye button, or right-click → Preview |
| Pin / unpin | Hover a card → pin button |
| Note | Right-click a card → Add note… |
| Filter | Header icons: All, Text, Links, Images, Files, Colors |
| Search | Type in the search box; `Esc` clears then closes |
| Settings | Gear icon in the header |
| Clear history | Trash button in the footer (last hour / 6 hours / 24 hours / all) |

Data lives in `%APPDATA%\Edge-Drop-Rust` (`items.json`, `images/`, `payloads/`, `settings.json`). The folder is deliberately separate from the old Electron app's `%APPDATA%\edge-drop` so the two installations never overwrite each other's history or settings. Large text payloads are kept in separate files and images are stored as PNGs.

## Workspace

```
crates/
  edge-drop-core/      Pure Rust domain logic: model, store, settings, search,
                       color/code/link detection, URL previews, clipboard rules,
                       i18n, emoji catalog, shelf geometry, edge-hover state machine.
                       No OS calls; fully unit tested.
  edge-drop-platform/  OS integration. On Windows: Win32 clipboard formats
                       (CF_UNICODETEXT, HTML, PNG/DIB, CF_HDROP, privacy flags),
                       global hotkeys, tray icon, startup registration, DPAPI,
                       auto-paste, sounds and display enumeration. A portable
                       in-memory fallback keeps the UI runnable on other systems.
  edge-drop-app/       Native UI built with eframe/egui (glow renderer): custom
                       painted shelf, cards, preview flyout, settings, emoji
                       picker, onboarding and overlay menus.
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full design and [docs/DECISIONS.md](docs/DECISIONS.md) for the porting decisions.

### Development

```bash
cargo test --workspace         # unit tests (core + platform watcher)
cargo run -p edge-drop-app -- --demo --open   # try the UI with sample content
cargo run -p edge-drop-app -- --demo --open --screenshot shot.png  # capture a frame and exit
```

Demo flags: `--demo`, `--open`, `--settings`, `--emoji`, `--preview`, `--screenshot <path>`.

### Methodology

The rewrite followed the whole-app porting approach from [rust-anything](https://github.com/erkamyaman/rust-anything):

1. Map the original application into pure behaviour vs. OS glue.
2. Port the pure behaviour first into a testable core crate, keeping the original defaults, clamping rules, serialization formats and edge cases (31 languages, URL preview rules, color parsing, code detection, clipboard classification).
3. Put every OS call behind a narrow platform interface so the app compiles and runs anywhere while Windows gets direct Win32 implementations.
4. Verify with unit tests, cross-compile the real Windows binary, and smoke-test the UI headlessly with `--screenshot`.

## License

Apache License 2.0 — see [LICENSE](LICENSE). Third-party assets are listed in [NOTICE](NOTICE): Twemoji (CC-BY 4.0), Plus Jakarta Sans and JetBrains Mono (SIL OFL 1.1).
