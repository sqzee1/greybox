//! Preferências salvas entre sessões.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: String,
    /// Amostras de anti-aliasing (0, 2, 4 ou 8). Vale a partir da próxima abertura.
    pub msaa: u8,
    pub move_snap: f32,
    pub move_snap_on: bool,
    pub rot_snap: f32,
    pub rot_snap_on: bool,
    pub show_grid: bool,
    pub tex_grid: bool,
    pub cam_speed: f32,
    /// Ao arrastar, as peças encostam nas vizinhas em vez de atravessá-las.
    pub collide: bool,
    /// Tecla que, segurada ao desenhar, ajusta a altura: "Ctrl", "Shift" ou "Alt".
    pub lift_key: String,
    /// Atalhos que diferem do padrão (comando → combinações).
    pub keys: BTreeMap<String, Vec<String>>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: "Grafite".into(),
            msaa: 4,
            move_snap: 1.0,
            move_snap_on: true,
            rot_snap: 15.0,
            rot_snap_on: true,
            show_grid: true,
            tex_grid: true,
            cam_speed: 32.0,
            collide: true,
            lift_key: "Ctrl".into(),
            keys: BTreeMap::new(),
        }
    }
}

/// Pasta de configuração do aplicativo.
pub fn dir() -> Option<PathBuf> {
    // Permite usar outra pasta (testes, instalações portáteis).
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
