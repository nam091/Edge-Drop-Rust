# Decisions

## Rewrite as a pure Rust workspace

**Choice:** three crates — pure core, OS platform layer, egui app — instead of keeping Electron or using a webview.

**Why:** the original application's value is its behaviour (clipboard classification, URL previews, shelf geometry, hover state machine, store rules), not its runtime. Porting that behaviour into a dependency-free crate makes it testable in milliseconds and keeps all Windows-specific code in one small crate. The result is a single self-contained `.exe` with no Node.js, Chromium or installer runtime.

## eframe/egui with a custom-painted UI

**Choice:** eframe 0.38 with the glow renderer and a fully custom-painted shelf.

**Why:** egui gives a reliable cross-platform window + input layer and works well with transparent frameless always-on-top windows. Custom painting with the painter API avoids fighting a widget toolkit for the original's dark "glass blade" aesthetic, while still using egui's text layout, scrolling and accessibility primitives. Fonts are embedded (Plus Jakarta Sans, JetBrains Mono) so typography is identical on every machine.

## Win32 directly instead of extra wrappers

**Choice:** the `windows` crate directly for clipboard formats, hotkeys, tray, DPAPI, DPI and auto-paste.

**Why:** clipboard privacy flags (`CanIncludeInClipboardHistory`, `ExcludeClipboardContentFromMonitorProcessing`), multi-format atomic writes (PNG + DIB + CF_HDROP) and HTML Format handling are easy to get wrong through abstractions. Direct Win32 calls keep the exact semantics of the original Electron implementation. `tray-icon`/`muda` and `winreg` are used only for the tray menu and registry startup entry.

## Portable fallback for development

**Choice:** an in-memory clipboard and no-op tray/hotkey on non-Windows targets.

**Why:** it lets the whole UI compile and run on Linux for headless screenshot verification without maintaining a second UI. On Windows the real `Platform` is selected at compile time.

## Porting methodology (rust-anything)

**Choice:** follow the whole-app porting approach from `rust-anything` — map the app, separate pure behaviour, port it with tests first, isolate the OS glue behind a narrow interface, then verify by cross-compiling and running.

**Why:** it turns a giant UI port into verifiable pieces. The core crate carries 92 unit tests covering store rules, settings clamping, URL previews, colors, code detection, clipboard classification, search folding, hotkeys, geometry and the edge-hover state machine. The clipboard watcher adds 8 more tests for settle/coalesce/Explorer-late-format behaviour.

## Removed old author and update/funding surface

**Choice:** no original author names, links, funding prompts, Store review prompts or auto-updater.

**Why:** the new project is maintained independently under Nam's account. The updater and Microsoft Store integration were Electron/Store-specific; removing them also removes network calls, leaving the app fully offline. Translations keep the UI text but drop the promo/update footer keys.

## Kept assets

- **Twemoji 64px PNGs** (CC-BY 4.0) are embedded for the emoji picker; attribution is kept in `NOTICE`.
- **Plus Jakarta Sans / JetBrains Mono** (SIL OFL 1.1) are embedded for consistent typography.
- **Application/tray icons** are reused from the original project under Apache-2.0; no author information is embedded in them.

## Known limitations

- **OLE drag-out** from cards to other apps is not wired yet (`win/drag.rs` returns `false`); clicking a card copies + auto-pastes instead. Dropping files *into* the shelf works.
- **Internal drag-to-merge** is not implemented as a pointer gesture; merging is available through the store API but not exposed as a drag gesture in the UI.
- **Windows-only services** (tray, global hotkey, auto-paste, DPAPI) are implemented against Win32 and compile for the Windows target; they are not exercised by the Linux fallback tests.
- **No installer**: distribution is a single portable executable (plus the GitHub Actions build artifact). MSIX/NSIS packaging from the original project is intentionally out of scope.

## Windows renderer fallback and startup diagnostics

**Choice:** the Windows build keeps `glow` (OpenGL) as the primary renderer for per-pixel transparency, and also compiles the `wgpu` renderer. If `eframe::run_native` fails (no OpenGL ICD in a VM, Remote Desktop, or ARM emulation), the app relaunches itself with `EDGE_DROP_RENDERER=wgpu` (Direct3D 12 with the WARP software adapter), then with `EDGE_DROP_OPAQUE=1` if transparency fails. If every attempt fails it shows a native Win32 message box and appends the error to `%APPDATA%\Edge-Drop-Rust\edge-drop.log`, because a `windows_subsystem = "windows"` binary has no console.

**Why:** a GUI-subsystem eframe app that cannot create its GL context otherwise exits silently with no window and no error. Launching by double-click now opens the shelf immediately; only the `--autostart` registry launch starts hidden in the tray.

## Separate data directory from the original Electron app

**Choice:** Windows stores its data in `%APPDATA%\Edge-Drop-Rust`, not `%APPDATA%\Edge-Drop`.

**Why:** the original Electron app used `%APPDATA%\edge-drop`, which is the same folder on case-insensitive Windows. Sharing it meant the Rust app could inherit the old app's `tutorialCompleted: true` (so a double-click launched straight into a hidden tray shelf), read or overwrite its DPAPI-encrypted `items.json` with an incompatible schema, and rewrite its `settings.json`. A distinct folder keeps both installations intact. Launching the executable by hand now opens the shelf immediately; only the `--autostart` registry launch starts hidden.

## Windows toolchain notes

- **MSVC builds link the CRT statically** (`.cargo/config.toml` sets
  `-C target-feature=+crt-static`), so `edge-drop.exe` does not require
  `VCRUNTIME140.dll` to be installed.
- **Rust 1.101.0 has a `windows-gnu` linker regression** where HIGHLOW
  relocations corrupt a TLS access instruction under ASLR and the executable
  crashes with `0xC0000005` before `main()` ([rust-lang/rust#168322](https://github.com/rust-lang/rust/issues/168322)).
  GNU cross-builds should use Rust 1.100.0 or disable dynamic base for the
  linker; MSVC builds are unaffected.
