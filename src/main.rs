//! Greybox: a lightweight 3D editor for map blockouts.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Declared first so `tr!` / `trf!` are in textual scope for every module below.
#[macro_use]
mod i18n;
mod ambience;
mod app;
mod art;
mod audio;
mod brush;
mod camera;
mod clock;
mod config;
mod csg;
mod cuts;
mod devscript;
mod doors;
mod drawing;
mod editmesh;
mod export;
mod feel;
mod fx;
mod icons;
mod joins;
mod import;
mod keys;
mod layout;
mod lineup;
mod materials;
mod matgen;
mod matui;
mod mesh;
mod meshops;
mod modal;
mod models;
mod paint;
mod palette;
mod photo;
mod pop;
mod panels;
mod presets;
mod recipe;
mod render;
mod ruler;
mod scene;
mod shell;
mod snap;
mod solids;
mod theme;
mod viewport;
mod walls;
mod weather;
mod wheel;

use eframe::egui;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--export") {
        let (Some(input), Some(output)) = (args.get(2), args.get(3)) else {
            eprintln!("usage: greybox --export <input.greybox | --demo> <output.fbx|glb|gltf|obj|rbxm> [scale] [--each] [--texture <roblox asset id>] [--materials]");
            std::process::exit(2);
        };
        let scale = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let flag = |f: &str| args.iter().any(|a| a == f);
        // The image for the parts of an .rbxm: the id given here, or the one saved in the app.
        let texture = match args.iter().position(|a| a == "--texture") {
            Some(i) => args.get(i + 1).cloned().unwrap_or_default(),
            None => config::Config::load().rbx_texture,
        };
        let rbx = export::Rbx { texture: &texture, materials: flag("--materials") };
        match app::export_cli(input, output, scale, rbx, flag("--each")) {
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
        event_loop_builder: x11_for_file_drop(),
        ..Default::default()
    };
    let open = args.get(1).filter(|a| !a.starts_with("--")).cloned();
    eframe::run_native("Greybox", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, cfg, open)))))
}

/// winit only delivers dropped files through X11, not native Wayland, so on
/// Linux the window opens through X11 (XWayland under a Wayland desktop) when
/// a display is there. GREYBOX_WAYLAND=1 keeps native Wayland.
#[cfg(target_os = "linux")]
fn x11_for_file_drop() -> Option<eframe::EventLoopBuilderHook> {
    if std::env::var_os("DISPLAY").is_none() || std::env::var_os("GREYBOX_WAYLAND").is_some() {
        return None;
    }
    Some(Box::new(|b| {
        use winit::platform::x11::EventLoopBuilderExtX11;
        b.with_x11();
    }))
}

#[cfg(not(target_os = "linux"))]
fn x11_for_file_drop() -> Option<eframe::EventLoopBuilderHook> {
    None
}
