//! Preferences saved between sessions.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: String,
    /// Anti-aliasing samples (0, 2, 4 or 8). Takes effect on the next launch.
    pub msaa: u8,
    pub move_snap: f32,
    pub move_snap_on: bool,
    pub rot_snap: f32,
    pub rot_snap_on: bool,
    pub show_grid: bool,
    pub tex_grid: bool,
    /// Polygon edges drawn over the parts.
    pub wireframe: bool,
    /// Sun shadows and soft shade where parts meet.
    pub shadows: bool,
    pub cam_speed: f32,
    /// Speed of the animations: 1 is the usual, 0.5 is half as fast.
    pub anim_speed: f32,
    /// Locked axes and arrows follow the part instead of the world.
    pub axis_local: bool,
    /// Lines up what is moved or drawn with the parts around it.
    pub guides: bool,
    /// How far what is being changed is from the parts around.
    pub distances: bool,
    /// Vertices jump to the corner under the mouse.
    pub snap_vertex: bool,
    /// Vertices left on top of each other become one.
    pub auto_merge: bool,
    /// What is drawn follows the part under the mouse without holding the key.
    pub follow_surface: bool,
    /// What is drawn cuts instead of adding.
    pub cut_mode: bool,
    /// Counts and frame rate at the bottom, and the list of what the keys do.
    pub show_stats: bool,
    pub show_hints: bool,
    /// When dragging, parts rest against their neighbors instead of passing through them.
    pub collide: bool,
    /// A click on a model selects the part under the mouse, not the whole model.
    pub pick_parts: bool,
    /// How far the mouse has to go with the button down, in points, before a
    /// click becomes a drag.
    pub drag_px: f32,
    /// Key that, held while drawing, adjusts the height: "Ctrl", "Shift" or "Alt".
    pub lift_key: String,
    /// Shortcuts that differ from the defaults (command → key combos).
    pub keys: BTreeMap<String, Vec<String>>,
    /// Interface language: "en" or "pt-BR".
    pub language: String,
    /// Roblox asset id of an image for the parts of an .rbxm; empty: the grid.
    pub rbx_texture: String,
    /// The materials of Roblox in an .rbxm, instead of everything in greybox.
    pub rbx_materials: bool,
    /// The other formats: one file for each model.
    pub export_each: bool,
    /// Sky, light and air over the scene; off keeps the plain colors of the theme.
    pub weather_on: bool,
    pub weather: String,
    /// Dust, snow, rain or leaves in the air of the weather.
    pub particles: bool,
    /// How the parts are drawn (see `weather::Shade`).
    pub shade: String,
    /// Pieces drop in, throw dust and shrink away.
    pub effects: bool,
    pub sfx_on: bool,
    pub sfx_volume: f32,
    pub music_on: bool,
    pub music_volume: f32,
    pub music_album: String,
    pub music_track: usize,
    /// The brush that scatters presets.
    pub brush: crate::brush::Brush,
    /// Pieces kept in the favorites of the build wheel, and the last one used.
    pub favorites: Vec<String>,
    pub last_piece: String,
    /// The options of the tools as they were left (see `layout::Params`).
    pub tools: serde_json::Value,
    pub show_explorer: bool,
    pub explorer_w: f32,
    pub photo: crate::photo::PhotoCfg,
    /// Parts of the properties opened or closed by hand.
    pub folds: BTreeMap<String, bool>,
    /// The measures of the ruler stay on the screen with the other tools.
    pub ruler_keep: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: "Graphite".into(),
            msaa: 4,
            move_snap: 1.0,
            move_snap_on: true,
            rot_snap: 15.0,
            rot_snap_on: true,
            show_grid: true,
            tex_grid: true,
            wireframe: false,
            shadows: true,
            cam_speed: 32.0,
            anim_speed: 1.0,
            axis_local: false,
            guides: true,
            distances: true,
            snap_vertex: true,
            auto_merge: false,
            follow_surface: false,
            cut_mode: false,
            show_stats: false,
            show_hints: false,
            collide: true,
            pick_parts: false,
            drag_px: 10.0,
            lift_key: "Ctrl".into(),
            keys: BTreeMap::new(),
            language: "en".into(),
            rbx_texture: String::new(),
            rbx_materials: false,
            export_each: false,
            weather_on: true,
            weather: "day".into(),
            particles: true,
            shade: "normal".into(),
            effects: true,
            sfx_on: true,
            sfx_volume: 0.6,
            music_on: true,
            music_volume: 0.5,
            music_album: crate::audio::AUTUMN.into(),
            music_track: 0,
            brush: Default::default(),
            favorites: Vec::new(),
            last_piece: "block".into(),
            tools: serde_json::Value::Null,
            show_explorer: true,
            explorer_w: 248.0,
            photo: Default::default(),
            folds: BTreeMap::new(),
            ruler_keep: false,
        }
    }
}

/// The app's config folder.
pub fn dir() -> Option<PathBuf> {
    // Allows using another folder (tests, portable installs).
    if let Some(d) = std::env::var_os("GREYBOX_CONFIG_DIR").map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Some(d);
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("greybox"))
}

fn path() -> Option<PathBuf> {
    dir().map(|d| d.join("config.json"))
}

impl Config {
    /// How many times longer than usual the animations take.
    pub fn anim_len(&self) -> f32 {
        1.0 / self.anim_speed.clamp(0.1, 4.0)
    }

    pub fn load() -> Config {
        path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(s) = serde_json::to_vec_pretty(self) {
                let _ = std::fs::write(p, s);
            }
        }
    }
}
