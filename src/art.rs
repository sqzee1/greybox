//! Small pictures drawn in code: the low-poly cards of the weather and music
//! window and the thumbnails of the presets.
//!
//! The low-poly drawings come from Pentagon Builder by Deimox.

use crate::presets::Preset;
use crate::scene::Part;
use crate::theme::mix;
use crate::weather::{Fall, Weather};
use eframe::egui::{self, pos2, vec2, Color32, Mesh, Pos2, Rect};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

/// Stable pseudo-random value from 0 to 1 for a point and a seed.
fn h(x: i32, y: i32, s: i32) -> f32 {
    let n = (x as i64 * 374761393 + y as i64 * 668265263 + s as i64 * 2147483) & 0x7fffffff;
    let n = ((n ^ (n >> 13)) * 1274126177) & 0x7fffffff;
    (n % 10007) as f32 / 10007.0
}

/// Lighter for `f` above zero, darker below.
fn lit(c: Color32, f: f32) -> Color32 {
    let to = if f >= 0.0 { Color32::WHITE } else { Color32::BLACK };
    let k = mix(c, to, f.abs());
    Color32::from_rgba_premultiplied(k.r().min(c.a()), k.g().min(c.a()), k.b().min(c.a()), c.a())
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

struct Sheet<'a> {
    m: &'a mut Mesh,
    r: Rect,
}

impl Sheet<'_> {
    /// Point given in fractions of the picture.
    fn at(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.r.left() + x * self.r.width(), self.r.top() + y * self.r.height())
    }

    fn sub(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), vec2(w * self.r.width(), h * self.r.height()))
    }

    fn tri(&mut self, a: Pos2, b: Pos2, d: Pos2, color: Color32) {
        let i = self.m.vertices.len() as u32;
        for p in [a, b, d] {
            self.m.colored_vertex(p, color);
        }
        self.m.add_triangle(i, i + 1, i + 2);
    }

    /// Grid of shaken triangles, each a little lighter or darker: the faceted background.
    fn facets(&mut self, r: Rect, nx: i32, ny: i32, seed: i32, vary: f32, color: impl Fn(f32, f32) -> Color32) {
        let p = |i: i32, j: i32| {
            let (mut u, mut v) = (i as f32 / nx as f32, j as f32 / ny as f32);
            if i > 0 && i < nx && j > 0 && j < ny {
                u += (h(i, j, seed) - 0.5) * 0.7 / nx as f32;
                v += (h(i, j, seed + 1) - 0.5) * 0.7 / ny as f32;
            }
            pos2(r.left() + u * r.width(), r.top() + v * r.height())
        };
        for j in 0..ny {
            for i in 0..nx {
                let (a, b, d, e) = (p(i, j), p(i + 1, j), p(i, j + 1), p(i + 1, j + 1));
                let tris = if (i + j) % 2 == 0 { [[a, b, e], [a, e, d]] } else { [[a, b, d], [b, e, d]] };
                for (k, t) in tris.into_iter().enumerate() {
                    let mid = (t[0].to_vec2() + t[1].to_vec2() + t[2].to_vec2()) / 3.0 - r.min.to_vec2();
                    let base = color(mid.x / r.width(), mid.y / r.height());
                    self.tri(t[0], t[1], t[2], lit(base, (h(i * 2 + k as i32, j, seed + 7) - 0.5) * 2.0 * vary));
                }
            }
        }
    }

    /// Faceted mountains: each slope lighter on the side of the light.
    fn ridge(&mut self, r: Rect, heights: &[f32], color: Color32, seed: i32) {
        let n = heights.len();
        let pts: Vec<Pos2> = heights.iter().enumerate().map(|(i, v)| pos2(r.left() + r.width() * i as f32 / (n - 1) as f32, r.bottom() - r.height() * v)).collect();
        for i in 0..n - 1 {
            let (a, b) = (pts[i], pts[i + 1]);
            let mid = pos2((a.x + b.x) * 0.5 + (h(i as i32, 3, seed) - 0.5) * r.width() / n as f32 * 0.4, r.bottom());
            self.tri(a, b, mid, lit(color, if a.y > b.y { 0.12 } else { -0.1 }));
            self.tri(pos2(a.x, r.bottom()), a, mid, lit(color, 0.02));
            self.tri(mid, b, pos2(b.x, r.bottom()), lit(color, -0.16));
        }
    }

    fn disc(&mut self, at: Pos2, radius: f32, color: Color32, sides: i32) {
        for k in 0..sides {
            let p = |k: i32| at + egui::Vec2::angled(TAU * k as f32 / sides as f32) * radius;
            self.tri(at, p(k), p(k + 1), lit(color, if k % 2 == 0 { 0.08 } else { -0.05 }));
        }
    }

    fn star(&mut self, at: Pos2, s: f32, color: Color32) {
        for (a, b) in [(vec2(0.0, -s), vec2(s * 0.35, 0.0)), (vec2(-s, 0.0), vec2(0.0, s * 0.35))] {
            self.tri(at + a, at + b, at - b, color);
            self.tri(at - a, at + b, at - b, color);
        }
    }

    fn pine(&mut self, base: Pos2, tall: f32, color: Color32) {
        for k in 0..3 {
            let y0 = base.y - tall * (0.15 + 0.28 * k as f32);
            let y1 = y0 - tall * 0.45;
            let w = tall * 0.32 * (1.0 - 0.25 * k as f32);
            self.tri(pos2(base.x - w, y0), pos2(base.x, y1), pos2(base.x, y0), lit(color, 0.06));
            self.tri(pos2(base.x, y1), pos2(base.x + w, y0), pos2(base.x, y0), lit(color, -0.08));
        }
    }
}

/// Card of a weather: its sky, the sun or the moon, mountains and pines, as in
/// Pentagon Builder, and what falls.
pub fn weather(p: &egui::Painter, r: Rect, w: &Weather) {
    let mut m = Mesh::default();
    let mut s = Sheet { m: &mut m, r };
    let sky = s.sub(0.0, 0.0, 1.0, 0.72);
    s.facets(sky, 7, 4, w.id.len() as i32 * 97, 0.05, |_, v| mix(w.sky_top, w.sky_horizon, v.powf(1.3)));
    match w.id {
        "night" | "nebula" => {
            for k in 0..9 {
                let at = s.at(h(k, 1, 5), h(k, 2, 5) * 0.45);
                s.star(at, r.width() * (0.012 + 0.012 * h(k, 3, 5)), Color32::from_white_alpha(217));
            }
            let moon = s.at(0.72, 0.22);
            s.disc(moon, r.width() * 0.11, c(0xe9e2ff), 9);
            s.disc(moon + vec2(0.05, -0.025) * r.width(), r.width() * 0.095, mix(w.sky_top, w.sky_horizon, 0.2), 9);
        }
        "rain" | "fog" => {}
        "dusk" | "dawn" => {
            let at = s.at(0.5, 0.66);
            s.disc(at, r.width() * 0.2, mix(c(0xffb070), w.sun, 0.3), 10);
        }
        _ => {
            let at = s.at(0.74, 0.24);
            s.disc(at, r.width() * 0.1, mix(w.sun, c(0xffe08a), 0.5), 8);
        }
    }
    let far = s.sub(0.0, 0.38, 1.0, 0.36);
    s.ridge(far, &[0.25, 0.7, 0.4, 0.95, 0.5, 0.75, 0.3], mix(w.ground_horizon, w.sky_top, 0.25), 11);
    let near = s.sub(0.0, 0.55, 1.0, 0.3);
    s.ridge(near, &[0.5, 0.2, 0.8, 0.35, 0.65, 0.15], mix(w.ground_horizon, w.ground, 0.45), 23);
    let floor = s.sub(0.0, 0.84, 1.0, 0.16);
    s.facets(floor, 6, 1, 31, 0.07, |_, _| w.ground);
    for k in 0..4 {
        let at = s.at(0.08 + 0.25 * k as f32 + 0.08 * h(k, 9, 3), 0.92);
        s.pine(at, r.height() * (0.22 + 0.08 * h(k, 8, 3)), lit(w.ground, -0.25));
    }
    for k in 0..26 {
        let (x, y, z) = (h(k, 1, 61), h(k, 2, 61), h(k, 3, 61));
        let at = s.at(x, y * 0.9);
        match w.fall {
            Fall::Dust => break,
            Fall::Snow => s.disc(at, r.width() * (0.006 + 0.008 * z), Color32::from_white_alpha(230), 6),
            Fall::Rain => {
                let d = vec2(-0.012, 0.075) * r.width();
                s.tri(at, at + d, at + vec2(0.008, 0.0) * r.width(), w.dust.gamma_multiply(0.7));
            }
            Fall::Leaves | Fall::Petals if k < 9 => {
                let (t, a) = (r.width() * if w.fall == Fall::Leaves { 0.035 } else { 0.024 }, z * TAU);
                let color = lit(w.dust, [0.0, 0.25, -0.2][k as usize % 3]);
                s.tri(at + egui::Vec2::angled(a) * t, at + egui::Vec2::angled(a + 2.4) * t * 0.6, at + egui::Vec2::angled(a + 3.9) * t * 0.6, color);
            }
            _ => {}
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Album cover: autumn hills and falling leaves, or shapes for the user's own music.
pub fn cover(p: &egui::Painter, r: Rect, album: &str) {
    let mut m = Mesh::default();
    let mut s = Sheet { m: &mut m, r };
    if album == crate::audio::AUTUMN {
        let (a, b, d) = (c(0xf4b26b), c(0xc2553a), c(0x5a2a3a));
        s.facets(r, 6, 6, 41, 0.06, |_, v| if v < 0.6 { mix(a, b, v * 1.2) } else { mix(b, d, (v - 0.6) * 2.5) });
        let sun = s.at(0.5, 0.48);
        s.disc(sun, r.width() * 0.22, c(0xffd88a), 10);
        let far = s.sub(0.0, 0.5, 1.0, 0.3);
        s.ridge(far, &[0.3, 0.75, 0.45, 0.9, 0.35], c(0x8a3b35), 43);
        let near = s.sub(0.0, 0.68, 1.0, 0.32);
        s.ridge(near, &[0.6, 0.3, 0.8, 0.4, 0.7, 0.5], c(0x4a2233), 47);
        for k in 0..5 {
            let at = s.at(0.1 + 0.8 * h(k, 1, 9), 0.06 + 0.3 * h(k, 2, 9));
            let (t, a) = (r.width() * 0.06, h(k, 3, 9) * TAU);
            let leaf = [c(0xffcf6b), c(0xe8743b), c(0xb8392f)][k as usize % 3];
            s.tri(at + egui::Vec2::angled(a) * t, at + egui::Vec2::angled(a + 2.4) * t * 0.6, at + egui::Vec2::angled(a + 3.9) * t * 0.6, leaf);
        }
    } else {
        let (a, b, d) = (c(0x1b1640), c(0x5b3f86), c(0x2e6fa8));
        s.facets(r, 6, 6, 53, 0.09, |u, v| {
            let k = (1.0 - (u + v - 1.0).abs() * 1.6).clamp(0.0, 1.0);
            mix(mix(a, b, k), d, (u - v).clamp(0.0, 1.0) * 0.7)
        });
        for k in 0..14 {
            let at = s.at(h(k, 1, 13), h(k, 2, 13));
            s.star(at, r.width() * (0.01 + 0.018 * h(k, 3, 13)), Color32::from_white_alpha(128 + (127.0 * h(k, 4, 13)) as u8));
        }
        let (at, rad) = (s.at(0.56, 0.56), r.width() * 0.2);
        s.disc(at, rad, c(0xb98cff), 10);
        let ring = |k: i32, f: f32, g: f32| {
            let a = PI * k as f32 / 12.0;
            at + vec2(a.cos() * rad * f, a.sin() * rad * g)
        };
        for k in 0..12 {
            s.tri(ring(k, 1.7, 0.42), ring(k + 1, 1.7, 0.42), ring(k, 1.3, 0.28), c(0x7fe0d0));
            s.tri(ring(k + 1, 1.7, 0.42), ring(k + 1, 1.3, 0.28), ring(k, 1.3, 0.28), c(0x7fe0d0));
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// A preset seen from a corner, kept as flat triangles in a 1x1 square.
pub struct Thumb(Vec<([Pos2; 3], [u8; 3])>);

/// Identifies what a preset looks like, to know when its thumbnail is out of date.
pub fn thumb_key(p: &Preset) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut s = std::collections::hash_map::DefaultHasher::new();
    p.tree.each_part(&mut |q| {
        for v in q.pos.to_array().into_iter().chain(q.size.to_array()).chain(q.rot.to_array()) {
            v.to_bits().hash(&mut s);
        }
        q.color.hash(&mut s);
    });
    s.finish()
}

impl Thumb {
    pub fn new(preset: &Preset) -> Thumb {
        let mut parts: Vec<Part> = Vec::new();
        preset.tree.each_part(&mut |p| {
            if !p.negative {
                parts.push(p.clone());
            }
        });
        // The big pieces tell what it is; the small ones would not be seen.
        parts.sort_by(|a, b| (b.size.x * b.size.y * b.size.z).total_cmp(&(a.size.x * a.size.y * a.size.z)));
        parts.truncate(90);
        let to_eye = Vec3::new(0.62, 0.62, 0.62).normalize();
        let right = Vec3::Y.cross(to_eye).normalize();
        let up = to_eye.cross(right);
        let light = Vec3::new(0.35, 0.85, 0.55).normalize();
        let mut faces: Vec<(f32, Vec<Pos2>, [u8; 3])> = Vec::new();
        for p in &parts {
            let wv = p.world_verts();
            for f in &p.shape.mesh().convex_faces(p.size) {
                if f.len() < 3 {
                    continue;
                }
                let (a, b, d) = (wv[f[0] as usize], wv[f[1] as usize], wv[f[2] as usize]);
                let n = (b - a).cross(d - a).normalize_or_zero();
                if n.dot(to_eye) <= 1e-3 {
                    continue;
                }
                let k = 0.55 + 0.5 * n.dot(light).max(0.0);
                let mid = f.iter().map(|i| wv[*i as usize]).sum::<Vec3>() / f.len() as f32;
                let pts = f.iter().map(|i| wv[*i as usize]).map(|v| pos2(v.dot(right), -v.dot(up))).collect();
                faces.push((mid.dot(to_eye), pts, p.color.map(|c| (c as f32 * k).min(255.0) as u8)));
            }
        }
        faces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut all = Rect::NOTHING;
        faces.iter().flat_map(|f| &f.1).for_each(|p| all.extend_with(*p));
        let k = 1.0 / all.width().max(all.height()).max(1e-3);
        let fit = |p: Pos2| ((p - all.center()) * k + vec2(0.5, 0.5)).to_pos2();
        let mut out = Vec::new();
        for (_, pts, color) in &faces {
            for i in 1..pts.len() - 1 {
                out.push(([fit(pts[0]), fit(pts[i]), fit(pts[i + 1])], *color));
            }
        }
        Thumb(out)
    }

    pub fn paint(&self, p: &egui::Painter, r: Rect, alpha: f32) {
        let mut m = Mesh::default();
        for (t, color) in &self.0 {
            let i = m.vertices.len() as u32;
            let color = Color32::from_rgb(color[0], color[1], color[2]).gamma_multiply(alpha);
            for v in t {
                m.colored_vertex(pos2(r.left() + v.x * r.width(), r.top() + v.y * r.height()), color);
            }
            m.add_triangle(i, i + 1, i + 2);
        }
        p.add(egui::Shape::mesh(m));
    }
}
