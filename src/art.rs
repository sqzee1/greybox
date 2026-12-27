//! Small pictures drawn in code: the low-poly cards of the weather and music
//! window and the thumbnails of the presets.
//!
//! The low-poly drawings come from Pentagon Builder by Deimox.

use crate::materials::{Library, Look};
use crate::matgen::Maps;
use crate::paint::Gradient;
use crate::presets::Preset;
use crate::scene::Part;
use crate::theme::mix;
use crate::weather::{Fall, Weather};
use eframe::egui::{self, pos2, vec2, Color32, Mesh, Pos2, Rect};
use glam::{Vec2, Vec3};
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

/// A preset seen from a corner: flat triangles in a 1x1 square and, when it
/// has materials or gradients, what is needed to draw it with them.
pub struct Thumb {
    pub key: u64,
    flat: Vec<([Pos2; 3], [u8; 3])>,
    pub shot: std::cell::RefCell<Option<Shot>>,
}

/// Identifies what a preset looks like, to know when its thumbnail is out of date.
pub fn thumb_key(p: &Preset, lib: &Library) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut s = std::collections::hash_map::DefaultHasher::new();
    p.tree.each_part(&mut |q| {
        for v in q.pos.to_array().into_iter().chain(q.size.to_array()).chain(q.rot.to_array()) {
            v.to_bits().hash(&mut s);
        }
        q.color.hash(&mut s);
        if let Some(m) = &q.mat {
            (&m.id, m.scale.to_bits(), m.turn.to_bits(), m.tint, lib.get(&m.id).map(|e| e.rev)).hash(&mut s);
        }
        if let Some(g) = &q.grad {
            g.axis.hash(&mut s);
            g.stops.iter().for_each(|k| (k.0.to_bits(), k.1).hash(&mut s));
        }
    });
    s.finish()
}

/// Where the thumbnails are seen from.
fn corner() -> [Vec3; 3] {
    let to_eye = Vec3::new(0.62, 0.62, 0.62).normalize();
    let right = Vec3::Y.cross(to_eye).normalize();
    [right, to_eye.cross(right), to_eye]
}

/// How light a face is there.
fn lamp(n: Vec3) -> f32 {
    0.55 + 0.5 * n.dot(Vec3::new(0.35, 0.85, 0.55).normalize()).max(0.0)
}

impl Thumb {
    pub fn new(preset: &Preset, key: u64, lib: &Library) -> Thumb {
        let mut parts: Vec<Part> = Vec::new();
        preset.tree.each_part(&mut |p| {
            if !p.negative {
                parts.push(p.clone());
            }
        });
        // The big pieces tell what it is; the small ones would not be seen.
        parts.sort_by(|a, b| (b.size.x * b.size.y * b.size.z).total_cmp(&(a.size.x * a.size.y * a.size.z)));
        parts.truncate(90);
        let [right, up, to_eye] = corner();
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
                let mid = f.iter().map(|i| wv[*i as usize]).sum::<Vec3>() / f.len() as f32;
                let pts = f.iter().map(|i| wv[*i as usize]).map(|v| pos2(v.dot(right), -v.dot(up))).collect();
                faces.push((mid.dot(to_eye), pts, p.color.map(|c| (c as f32 * lamp(n)).min(255.0) as u8)));
            }
        }
        faces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut all = Rect::NOTHING;
        faces.iter().flat_map(|f| &f.1).for_each(|p| all.extend_with(*p));
        let k = 1.0 / all.width().max(all.height()).max(1e-3);
        let fit = |p: Pos2| ((p - all.center()) * k + vec2(0.5, 0.5)).to_pos2();
        let mut flat = Vec::new();
        for (_, pts, color) in &faces {
            for i in 1..pts.len() - 1 {
                flat.push(([fit(pts[0]), fit(pts[i]), fit(pts[i + 1])], *color));
            }
        }
        let rich = !faces.is_empty() && parts.iter().any(|p| p.mat.is_some() || p.grad.is_some());
        let shot = rich.then(|| Shot::new(&parts, lib, k, |v| fit(pos2(v.dot(right), -v.dot(up)))));
        Thumb { key, flat, shot: shot.into() }
    }

    /// `picture`: how it looks with its materials, once that is drawn.
    pub fn paint(&self, p: &egui::Painter, r: Rect, alpha: f32, picture: Option<egui::TextureId>) {
        if let Some(id) = picture {
            p.image(id, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(alpha));
            return;
        }
        let mut m = Mesh::default();
        for (t, color) in &self.flat {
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

/// A triangle of a preset with materials.
struct Tri {
    /// On the picture, from 0 to 1, and how close it is.
    p: [Vec3; 3],
    uv: [Vec2; 3],
    /// Where each corner is along the gradient.
    t: [f32; 3],
    lit: f32,
    look: usize,
}

/// How the triangles of a part are painted.
struct Coating {
    color: [f32; 3],
    grad: Option<Gradient>,
    /// Which of the materials, and whether the color goes over it.
    mat: Option<(usize, bool)>,
    /// How much of a tile fits in the width of the picture.
    tiles: f32,
}

/// All that is needed to draw a preset with its materials in another thread.
pub struct Shot {
    tris: Vec<Tri>,
    looks: Vec<Coating>,
    /// The materials, by their number in the library.
    pub mats: Vec<u32>,
}

impl Shot {
    fn new(parts: &[Part], lib: &Library, k: f32, fit: impl Fn(Vec3) -> Pos2) -> Shot {
        let to_eye = corner()[2];
        let mut s = Shot { tris: Vec::new(), looks: Vec::new(), mats: Vec::new() };
        for p in parts {
            let slot = p.mat.as_ref().and_then(|m| Some((m, lib.slot(&m.id)?)));
            let mat = slot.map(|(m, slot)| {
                let i = s.mats.iter().position(|q| *q == slot).unwrap_or_else(|| {
                    s.mats.push(slot);
                    s.mats.len() - 1
                });
                (i, m.tint || lib.entry(slot).is_some_and(|e| !e.own_color()))
            });
            let bare = mat.is_some_and(|m| !m.1);
            let tile = slot.map_or(1.0, |(m, slot)| lib.entry(slot).map_or(8.0, |e| e.mat.tile) * m.scale).max(0.01);
            let look = s.looks.len();
            s.looks.push(Coating { color: p.color.map(|c| c as f32 / 255.0), grad: p.grad.as_deref().filter(|_| !bare).cloned(), mat, tiles: 1.0 / (k * tile).max(1e-6) });
            // The same coordinates the exported files have.
            let m = crate::export::ExMesh::new(&Part { grad: None, ..p.clone() }, 1.0, lib, &mut Default::default());
            let ax = p.grad.as_ref().map_or(0, |g| g.axis());
            let mut at = 0;
            for f in &m.faces {
                let w: Vec<Vec3> = f.iter().map(|i| p.pos + p.rot * m.verts[*i as usize]).collect();
                for i in 1..f.len().saturating_sub(1) {
                    let q = [0, i, i + 1];
                    let n = (w[q[1]] - w[0]).cross(w[q[2]] - w[0]).normalize_or_zero();
                    if n.dot(to_eye) <= 1e-3 {
                        continue;
                    }
                    s.tris.push(Tri {
                        p: q.map(|i| {
                            let v = fit(w[i]);
                            Vec3::new(v.x, v.y, w[i].dot(to_eye))
                        }),
                        uv: q.map(|i| m.uvs[at + i]),
                        t: q.map(|i| m.verts[f[i] as usize][ax] / p.size[ax].max(1e-6) + 0.5),
                        lit: lamp(n),
                        look,
                    });
                }
                at += f.len();
            }
        }
        s
    }

    /// Draws it, `side` pixels wide and high, with the images of its materials.
    pub fn draw(&self, side: u32, maps: &[std::sync::Arc<Maps>], looks: &[Look]) -> Vec<[u8; 4]> {
        const AA: usize = 2;
        let n = side as usize * AA;
        // A pattern too fine to be seen is drawn larger, and the images are
        // brought down to about the size they show at.
        let sized: Vec<(f32, Maps)> = self
            .looks
            .iter()
            .map(|l| {
                let Some((i, _)) = l.mat else { return (1.0, Maps::default()) };
                let px = n as f32 / l.tiles.max(1e-6);
                let grow = (n as f32 * 0.55 / px).max(1.0);
                (1.0 / grow, maps[i].shrunk(((px * grow) as u32).clamp(8, 256)))
            })
            .collect();
        let mut depth = vec![f32::MIN; n * n];
        let mut out = vec![[0f32; 4]; n * n];
        for t in &self.tris {
            let q = t.p.map(|p| p.truncate() * n as f32);
            let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
            if area.abs() < 1e-4 {
                continue;
            }
            let lo = q[0].min(q[1]).min(q[2]).floor().max(Vec2::ZERO);
            let hi = q[0].max(q[1]).max(q[2]).ceil().min(Vec2::splat(n as f32));
            let l = &self.looks[t.look];
            let (grow, m) = &sized[t.look];
            for y in lo.y as usize..hi.y as usize {
                for x in lo.x as usize..hi.x as usize {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let w = [(q[1] - p).perp_dot(q[2] - p) / area, (q[2] - p).perp_dot(q[0] - p) / area, (q[0] - p).perp_dot(q[1] - p) / area];
                    // A hair over the edge, so there are no lines between triangles.
                    if w.iter().any(|w| *w < -1e-3) {
                        continue;
                    }
                    let z = t.p[0].z * w[0] + t.p[1].z * w[1] + t.p[2].z * w[2];
                    let i = y * n + x;
                    if z <= depth[i] {
                        continue;
                    }
                    depth[i] = z;
                    let over = l.grad.as_ref().map_or(l.color, |g| g.at(t.t[0] * w[0] + t.t[1] * w[1] + t.t[2] * w[2]).map(|c| c as f32 / 255.0));
                    let (mut c, mut lit, mut alpha) = (over, t.lit, 1.0);
                    if let (Some((k, tint)), false) = (l.mat, m.color.is_empty()) {
                        let uv = (t.uv[0] * w[0] + t.uv[1] * w[1] + t.uv[2] * w[2]) * *grow;
                        let (u, v) = ((uv.x.rem_euclid(1.0) * m.w as f32) as u32 % m.w, (uv.y.rem_euclid(1.0) * m.h as f32) as u32 % m.h);
                        let j = (v * m.w + u) as usize;
                        let (b, d, look) = (m.color[j], m.detail[j], &looks[k]);
                        let f = [b[0], b[1], b[2]].map(|v| v as f32 / 255.0);
                        c = if tint { over.map(|o| o * crate::materials::shade(f, m.avg)) } else { std::array::from_fn(|i| f[i] * look.color[i]) };
                        // The relief, with the light from above on the left.
                        let bump = ((d[0] as f32 - 127.5) * -0.5 + (d[1] as f32 - 127.5) * 0.8) / 127.5 * look.relief;
                        lit *= (1.0 + bump * 0.9).clamp(0.55, 1.35) * (0.45 + 0.55 * b[3] as f32 / 255.0);
                        if let Some(g) = &m.glow {
                            let g = g[j].map(|v| v as f32 / 255.0 * look.glow);
                            c = std::array::from_fn(|i| c[i] + if tint { over[i] * g[0].max(g[1]).max(g[2]) } else { g[i] });
                        }
                        alpha = look.alpha.max(0.45);
                    }
                    out[i] = [c[0] * lit, c[1] * lit, c[2] * lit, alpha];
                }
            }
        }
        let side = side as usize;
        (0..side * side)
            .map(|i| {
                let (x, y) = (i % side * AA, i / side * AA);
                let mut s = [0f32; 4];
                for k in 0..AA * AA {
                    let c = out[(y + k / AA) * n + x + k % AA];
                    (0..3).for_each(|j| s[j] += c[j].min(1.0) * c[3]);
                    s[3] += c[3];
                }
                let a = s[3].max(1e-6);
                [s[0] / a * 255.0, s[1] / a * 255.0, s[2] / a * 255.0, s[3] / (AA * AA) as f32 * 255.0].map(|v| (v + 0.5) as u8)
            })
            .collect()
    }
}
