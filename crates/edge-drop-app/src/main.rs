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

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Edge-Drop")
        .with_decorations(false)
        .with_transparent(true)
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
    let options = eframe::NativeOptions {
        viewport,
        centered: false,
        ..Default::default()
    };
    let app_opts = opts.clone();
    eframe::run_native(
        "Edge-Drop",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, app_opts.clone())))),
    )
}
