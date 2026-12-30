#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod emoji_images;
mod icons;
mod theme;
mod ui;
mod widgets;

use std::path::PathBuf;
use std::sync::Arc;

use app::{App, StartOptions};

fn parse_args() -> StartOptions {
    let mut opts = StartOptions::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => opts.demo = true,
            "--open" => opts.open = true,
            "--preview" => opts.preview = true,
            "--settings" => opts.settings = true,
            "--emoji" => opts.emoji = true,
            "--autostart" => opts.autostart = true,
            "--screenshot" => {
                if let Some(path) = args.next() {
                    opts.screenshot = Some(PathBuf::from(path));
                }
            }
            "--version" | "-V" => {
                println!("Edge-Drop {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!(
                    "Edge-Drop {} — clipboard shelf for Windows\n\nOptions:\n  --open            open the shelf on launch\n  --settings        open the settings view\n  --emoji           open the emoji library\n  --preview         preview the first item\n  --demo            seed demo content and use a temporary data folder\n  --screenshot PATH capture the window after startup and exit\n  --version         print the version\n",
                    env!("CARGO_PKG_VERSION")
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    opts
}

fn load_icon() -> Option<Arc<egui::IconData>> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn main() -> eframe::Result {
    let opts = parse_args();
    if opts.demo && std::env::var_os("EDGE_DROP_DATA_DIR").is_none() {
        let dir = if opts.screenshot.is_some() {
            std::env::temp_dir().join(format!("edge-drop-demo-{}", std::process::id()))
        } else {
            std::env::temp_dir().join("edge-drop-demo")
        };
        let _ = std::fs::create_dir_all(&dir);
        std::env::set_var("EDGE_DROP_DATA_DIR", dir);
    }

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let text = format!("Edge-Drop panicked: {info}");
        edge_drop_platform::log_line(&text);
        if !app::WINDOW_READY.load(std::sync::atomic::Ordering::SeqCst) {
            edge_drop_platform::report_error(
                "Edge-Drop",
                &format!(
                    "Edge-Drop failed to start.\n\n{info}\n\nLog: %APPDATA%\\Edge-Drop-Rust\\edge-drop.log"
                ),
            );
        }
        default_hook(info);
    }));

    let opaque = std::env::var("EDGE_DROP_OPAQUE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Edge-Drop")
        .with_decorations(false)
        .with_transparent(!opaque)
        .with_always_on_top()
        .with_taskbar(false)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_inner_size([340.0, 520.0])
        .with_min_inner_size([120.0, 120.0])
        .with_drag_and_drop(true);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    #[cfg(windows)]
    let renderer = if std::env::var("EDGE_DROP_RENDERER")
        .map(|v| v.eq_ignore_ascii_case("wgpu"))
        .unwrap_or(false)
    {
        eframe::Renderer::Wgpu
    } else {
        eframe::Renderer::Glow
    };
    let options = eframe::NativeOptions {
        viewport,
        centered: false,
        #[cfg(windows)]
        renderer,
        ..Default::default()
    };
    let app_opts = opts.clone();
    let result = eframe::run_native(
        "Edge-Drop",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, app_opts.clone())))),
    );
    match result {
        Ok(()) => Ok(()),
        Err(err) => {
            edge_drop_platform::log_line(&format!(
                "window startup failed (opaque={opaque}): {err}"
            ));
            #[cfg(windows)]
            {
                let already_wgpu = std::env::var("EDGE_DROP_RENDERER")
                    .map(|v| v.eq_ignore_ascii_case("wgpu"))
                    .unwrap_or(false);
                let (next_renderer, next_opaque) = if !already_wgpu {
                    (Some("wgpu"), opaque)
                } else if !opaque {
                    (Some("wgpu"), true)
                } else {
                    (None, true)
                };
                if let Some(renderer) = next_renderer {
                    if let Ok(exe) = std::env::current_exe() {
                        let mut cmd = std::process::Command::new(exe);
                        cmd.args(std::env::args_os().skip(1))
                            .env("EDGE_DROP_RENDERER", renderer);
                        if next_opaque {
                            cmd.env("EDGE_DROP_OPAQUE", "1");
                        }
                        if cmd.spawn().is_ok() {
                            edge_drop_platform::log_line(&format!(
                                "retrying with renderer={renderer} opaque={next_opaque}"
                            ));
                            return Ok(());
                        }
                    }
                }
            }
            let message = format!(
                "Edge-Drop could not open its window.\n\n{err}\n\nIf this is a virtual machine or Remote Desktop session, enable 3D acceleration / install the graphics driver, or run with EDGE_DROP_RENDERER=wgpu.\n\nKhông mở được cửa sổ Edge-Drop. Chi tiết đã ghi vào %APPDATA%\\Edge-Drop-Rust\\edge-drop.log."
            );
            edge_drop_platform::report_error("Edge-Drop", &message);
            Err(err)
        }
    }
}
