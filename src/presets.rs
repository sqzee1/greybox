//! Presets: saved structures that can be stamped into the scene with one click,
//! with rotation, size and color randomized each time.

use crate::scene::{Kind, Part, Tree, MIN_SIZE};
use glam::{EulerRot, Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Variations randomized each time the preset is placed.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rand {
    /// Maximum rotation to each side, in degrees, per axis (X, Y, Z).
    pub rot: [f32; 3],
    /// If greater than zero, the random rotation snaps to multiples of this angle.
    pub rot_step: f32,
    /// Minimum and maximum size factor per axis.
    pub size_min: [f32; 3],
    pub size_max: [f32; 3],
    /// Uses the same factor (the X axis one) on all three axes.
    pub uniform: bool,
    /// Hue (degrees), saturation and brightness (0 to 1) variation to each side.
    pub hue: f32,
    pub sat: f32,
    pub light: f32,
}

impl Default for Rand {
    fn default() -> Self {
        Rand { rot: [0.0; 3], rot_step: 0.0, size_min: [1.0; 3], size_max: [1.0; 3], uniform: false, hue: 0.0, sat: 0.0, light: 0.0 }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    /// Parts relative to the center of the base (the point that touches where you click).
    pub tree: Tree,
    #[serde(default)]
    pub rand: Rand,
}

/// Small deterministic generator: the preview shows exactly what will be placed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }

    /// Value between -1 and 1.
    pub fn signed(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}

pub fn next_seed(seed: u64) -> u64 {
    seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)
}

fn rgb_to_hsv(c: [u8; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max < 1e-6 { 0.0 } else { d / max }, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [((r + m) * 255.0).round() as u8, ((g + m) * 255.0).round() as u8, ((b + m) * 255.0).round() as u8]
}

pub fn shift_color(c: [u8; 3], dh: f32, ds: f32, dv: f32) -> [u8; 3] {
    let (h, s, v) = rgb_to_hsv(c);
    hsv_to_rgb(h + dh, (s + ds).clamp(0.0, 1.0), (v + dv).clamp(0.0, 1.0))
}

fn bounds(trees: &[Tree]) -> Option<(Vec3, Vec3)> {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let mut any = false;
    for t in trees {
        t.each_part(&mut |p| {
            for v in p.world_verts() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
            any = true;
        });
    }
    any.then_some((lo, hi))
}

impl Preset {
    /// Creates a preset from scene items (in world coordinates).
    pub fn from_trees(name: &str, mut trees: Vec<Tree>) -> Option<Preset> {
        let (lo, hi) = bounds(&trees)?;
        let origin = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
        for t in &mut trees {
            t.each_part_mut(&mut |p| p.pos -= origin);
        }
        let tree = if trees.len() == 1 { trees.pop()? } else { Tree::group(name, Kind::Model, trees) };
        Some(Preset { name: name.to_string(), tree, rand: Rand::default() })
    }

    pub fn size(&self) -> Vec3 {
        bounds(std::slice::from_ref(&self.tree)).map_or(Vec3::ZERO, |(lo, hi)| hi - lo)
    }

    pub fn count(&self) -> usize {
        let mut n = 0;
        self.tree.each_part(&mut |_| n += 1);
        n
    }

    pub fn color(&self) -> [u8; 3] {
        let mut c = None;
        self.tree.each_part(&mut |p| {
            if c.is_none() && !p.negative {
                c = Some(p.color);
            }
        });
        c.unwrap_or(crate::scene::DEFAULT_COLOR)
    }

    /// Builds a copy resting on the given point, on the surface with normal
    /// `normal`. `yaw` is quarter turns chosen by the user.
    pub fn place(&self, seed: u64, yaw: i32, point: Vec3, normal: Vec3, snap: f32) -> Tree {
        let mut rng = Rng::new(seed);
        let r = &self.rand;
        let mut ang = [0.0f32; 3];
        for i in 0..3 {
            let mut a = r.rot[i] * rng.signed();
            if r.rot_step > 0.0 {
                a = (a / r.rot_step).round() * r.rot_step;
            }
            ang[i] = a.to_radians();
        }
        let k = [rng.next(), rng.next(), rng.next()];
        let mut s = Vec3::ONE;
        for i in 0..3 {
            let j = if r.uniform { 0 } else { i };
            let (a, b) = (r.size_min[j].min(r.size_max[j]), r.size_min[j].max(r.size_max[j]));
            s[i] = (a + (b - a) * k[j]).max(0.01);
        }
        let (dh, ds, dv) = (r.hue * rng.signed(), r.sat * rng.signed(), r.light * rng.signed());
        let recolor = dh != 0.0 || ds != 0.0 || dv != 0.0;
        let rot = Quat::from_rotation_y(yaw as f32 * std::f32::consts::FRAC_PI_2) * Quat::from_euler(EulerRot::YXZ, ang[1], ang[0], ang[2]);

        let mut tree = self.tree.clone();
        tree.each_part_mut(&mut |p: &mut Part| {
            let m = Mat3::from_quat(p.rot);
            p.size = (p.size * Vec3::new((m.x_axis * s).length(), (m.y_axis * s).length(), (m.z_axis * s).length())).max(Vec3::splat(MIN_SIZE));
            p.pos = rot * (p.pos * s);
            p.rot = (rot * p.rot).normalize();
            if recolor && !p.negative {
                p.color = shift_color(p.color, dh, ds, dv);
            }
        });

        // Rests on the surface and, if the grid is on, aligns the corner to it.
        let n = normal.normalize_or(Vec3::Y);
        let mut lo = Vec3::splat(f32::MAX);
        let mut dmin = f32::MAX;
        tree.each_part(&mut |p| {
            for v in p.world_verts() {
                lo = lo.min(v);
                dmin = dmin.min(v.dot(n));
            }
        });
        let mut off = point - n * dmin;
        if snap > 0.0 && n.abs().max_element() > 0.999 {
            for i in 0..3 {
                if n[i].abs() < 0.5 {
                    let corner = lo[i] + off[i];
                    off[i] += (corner / snap).round() * snap - corner;
                }
            }
        }
        tree.each_part_mut(&mut |p| p.pos += off);
        tree
    }
}

fn file() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("presets.json"))
}

/// The user's presets; the first time, a few examples.
pub fn load() -> Vec<Preset> {
    match file().and_then(|p| std::fs::read(p).ok()) {
        Some(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        None => builtin(),
    }
}

pub fn save(list: &[Preset]) {
    if let Some(p) = file() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_vec(list) {
            let _ = std::fs::write(p, s);
        }
    }
}

pub fn builtin() -> Vec<Preset> {
    let block = |name: &str, size: Vec3, color: [u8; 3]| Tree::part(name, Part::block(Vec3::new(0.0, size.y * 0.5, 0.0), size, color));
    let one = |name: &str, size: Vec3, color: [u8; 3], rand: Rand| Preset { name: name.to_string(), tree: block(name, size, color), rand };
    let tree = Tree::group(
        tr!("Tree", "Árvore"),
        Kind::Model,
        vec![
            Tree::part(tr!("Trunk", "Tronco"), Part::block(Vec3::new(0.0, 4.0, 0.0), Vec3::new(2.0, 8.0, 2.0), [140, 105, 80])),
            Tree::part(tr!("Canopy", "Copa"), Part::block(Vec3::new(0.0, 11.0, 0.0), Vec3::new(6.0, 6.0, 6.0), [60, 120, 80])),
        ],
    );
    vec![
        one(tr!("Blue block 8×8", "Bloco azul 8×8"), Vec3::new(8.0, 4.0, 8.0), [108, 142, 191], Rand::default()),
        one(tr!("Crate", "Caixote"), Vec3::splat(4.0), [140, 105, 80], Rand { rot: [0.0, 20.0, 0.0], light: 0.05, ..Rand::default() }),
        one(tr!("Cover", "Cobertura"), Vec3::new(8.0, 4.0, 2.0), [122, 176, 122], Rand::default()),
        one(
            tr!("Rock", "Pedra"),
            Vec3::new(4.0, 3.0, 4.0),
            [99, 95, 98],
            Rand { rot: [8.0, 180.0, 8.0], size_min: [0.6, 0.6, 0.6], size_max: [1.6, 1.4, 1.6], light: 0.08, ..Rand::default() },
        ),
        Preset {
            name: tr!("Tree", "Árvore").to_string(),
            tree,
            rand: Rand { rot: [0.0, 180.0, 0.0], size_min: [0.8; 3], size_max: [1.3; 3], uniform: true, hue: 14.0, light: 0.08, ..Rand::default() },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(t: &Tree) -> (Vec3, Vec3) {
        bounds(std::slice::from_ref(t)).unwrap()
    }

    #[test]
    fn fixed_preset_lands_on_the_grid() {
        let scene = vec![Tree::part("b", Part::block(Vec3::new(13.0, 6.0, -7.0), Vec3::new(8.0, 4.0, 8.0), [10, 20, 30]))];
        let p = Preset::from_trees("b", scene).unwrap();
        assert_eq!(p.size(), Vec3::new(8.0, 4.0, 8.0));
        let (lo, hi) = span(&p.place(1, 0, Vec3::new(3.3, 2.0, 5.6), Vec3::Y, 1.0));
        assert!((lo - Vec3::new(-1.0, 2.0, 2.0)).length() < 1e-4, "{lo}");
        assert!((hi - Vec3::new(7.0, 6.0, 10.0)).length() < 1e-4, "{hi}");
        // On a wall (+X), the part rests against its side without passing through.
        let (lo, _) = span(&p.place(1, 0, Vec3::new(10.0, 3.0, 0.0), Vec3::X, 1.0));
        assert!((lo.x - 10.0).abs() < 1e-4);
    }

    #[test]
    fn random_ranges_are_respected_and_repeatable() {
        let mut p = builtin().remove(0);
        p.rand = Rand { rot: [0.0, 180.0, 0.0], rot_step: 90.0, size_min: [0.5, 1.0, 2.0], size_max: [0.5, 3.0, 2.0], hue: 40.0, ..Rand::default() };
        let mut heights = Vec::new();
        for seed in 1..40u64 {
            let t = p.place(seed, 0, Vec3::ZERO, Vec3::Y, 0.0);
            let (lo, hi) = span(&t);
            let d = hi - lo;
            assert!(lo.y.abs() < 1e-4);
            assert!(d.y >= 4.0 - 1e-3 && d.y <= 12.0 + 1e-3, "{d}");
            // 8 × 0.5 and 8 × 2, in either order because of the 90° turns.
            assert!(((d.x - 4.0).abs() < 1e-3 && (d.z - 16.0).abs() < 1e-3) || ((d.x - 16.0).abs() < 1e-3 && (d.z - 4.0).abs() < 1e-3), "{d}");
            heights.push(d.y);
            let again = span(&p.place(seed, 0, Vec3::ZERO, Vec3::Y, 0.0));
            assert_eq!((lo, hi), again);
        }
        let (min, max) = heights.iter().fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(*h), b.max(*h)));
        assert!(max - min > 3.0, "heights barely vary: {min}..{max}");
    }

    #[test]
    fn color_shift_keeps_grey_grey_and_moves_hue() {
        assert_eq!(shift_color([120, 120, 120], 90.0, 0.0, 0.0), [120, 120, 120]);
        assert_eq!(shift_color([255, 0, 0], 120.0, 0.0, 0.0), [0, 255, 0]);
        assert_eq!(shift_color([10, 200, 30], 0.0, 0.0, 0.0), [10, 200, 30]);
    }
}
