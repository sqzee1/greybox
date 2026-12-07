//! Greybox: a lightweight 3D editor for map blockouts.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Declared first so `tr!` / `trf!` are in textual scope for every module below.
#[macro_use]
mod i18n;
mod app;
mod camera;
mod config;
mod csg;
mod devscript;
mod export;
mod icons;
mod keys;
mod layout;
mod mesh;
mod panels;
mod presets;
mod render;
mod scene;
mod theme;
mod viewport;

use eframe::egui;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--export") {
        let (Some(input), Some(output)) = (args.get(2), args.get(3)) else {
            eprintln!("usage: greybox --export <input.greybox | --demo> <output.fbx|glb|gltf|obj|rbxm> [scale]");
            std::process::exit(2);
        };
        let scale = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
        match app::export_cli(input, output, scale) {
            Ok(msg) => println!("{output}: {msg}"),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    let cfg = config::Config::load();
    let mut viewport = egui::ViewportBuilder::default().with_title("Greybox").with_app_id("greybox").with_inner_size([1440.0, 860.0]).with_min_inner_size([820.0, 520.0]);
    // Scripted tests can ask for an exact window size ("1440x860"); a window
    // that cannot be resized is also left alone by tiling window managers.
    let fixed = std::env::var("GREYBOX_SIZE").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])
    });
    if let Some(size) = fixed {
        viewport = viewport.with_inner_size(size).with_min_inner_size(size).with_max_inner_size(size).with_resizable(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        depth_buffer: 24,
        multisampling: match cfg.msaa {
            0 | 1 => 0,
            2 | 3 => 2,
            4..=7 => 4,
            _ => 8,
        },
        renderer: eframe::Renderer::Glow,
        // In scripted tests the window may be hidden; without vsync it does not stall.
        vsync: std::env::var_os("GREYBOX_SCRIPT").is_none(),
        ..Default::default()
    };
    let open = args.get(1).filter(|a| !a.starts_with("--")).cloned();
    eframe::run_native("Greybox", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, cfg, open)))))
}
