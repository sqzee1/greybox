//! The brush: hold the button and sweep to scatter presets over whatever is
//! there. One sweep is one model and one step of the history; Ctrl turns the
//! brush into an eraser that only touches what was painted. The way it works
//! follows Pentagon Builder by Deimox.

use crate::app::{App, Tool};
use crate::audio::Sfx;
use crate::layout::{Align, Plane};
use crate::panels::{self, section};
use crate::presets::{next_seed, Rng};
use crate::recipe::Recipe;
use crate::scene::*;
use crate::theme::Theme;
use crate::viewport::{axis_snap, Drag, In};
use eframe::egui;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::rc::Rc;

/// How the brush paints; kept between sessions.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Brush {
    pub radius: f32,
    /// Pieces for each 10 × 10 studs, at each touch.
    pub density: f32,
    /// Room left between one piece and the next.
    pub gap: f32,
    pub size: [f32; 2],
    /// How much they lean with the surface: 0 stands upright, 1 follows it.
    pub lean: f32,
    /// Each one turned its own way.
    pub turn: bool,
    /// In patches, this wide, instead of all over.
    pub patches: bool,
    pub patch: f32,
    pub erase: bool,
    /// The presets it scatters, by name, and how often each comes up.
    pub palette: Vec<(String, f32)>,
}

impl Default for Brush {
    fn default() -> Self {
        Brush { radius: 10.0, density: 2.0, gap: 1.0, size: [0.8, 1.2], lean: 0.0, turn: true, patches: false, patch: 24.0, erase: false, palette: Vec::new() }
    }
}

/// Something the brush left: its spot and how much ground it takes.
#[derive(Clone, Copy)]
struct Dot {
    id: Id,
    at: Vec3,
    r: f32,
}

/// The sweep going on.
pub struct Stroke {
    before: Scene,
    /// Its model, as soon as something was painted.
    id: Option<Id>,
    last: Option<Vec3>,
    dots: Vec<Dot>,
    seed: u64,
    pub count: i32,
}

impl Stroke {
    /// The scene as it was before this sweep.
    pub fn before(self) -> Scene {
        self.before
    }
}

/// Smooth noise from 0 to 1 over the ground, one bump each unit.
fn noise(p: Vec3, seed: u32) -> f32 {
    let hash = |x: i32, y: i32, z: i32| {
        let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f) ^ seed.wrapping_mul(0x9e37_79b9);
        h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
        ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.0
    };
    let c = p.floor();
    let f = p - c;
    let s = f * f * (Vec3::splat(3.0) - f * 2.0);
    let (x, y, z) = (c.x as i32, c.y as i32, c.z as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let side = |dy: i32, dz: i32| mix(hash(x, y + dy, z + dz), hash(x + 1, y + dy, z + dz), s.x);
    mix(mix(side(0, 0), side(1, 0), s.y), mix(side(0, 1), side(1, 1), s.y), s.z)
}

impl Brush {
    /// Does a patch grow here?
    fn grows(&self, p: Vec3, roll: f32) -> bool {
        if !self.patches {
            return true;
        }
        let n = noise(p / self.patch.max(0.5) * 2.0, 7);
        let k = ((n - 0.35) / 0.3).clamp(0.0, 1.0);
        roll < k * k * (3.0 - 2.0 * k)
    }

    /// Spots tried at one touch, anywhere in the circle.
    fn spots(&self, at: Vec3, n: Vec3, rng: &mut Rng) -> Vec<Vec3> {
        let want = std::f32::consts::PI * self.radius * self.radius * self.density / 100.0;
        // Less than one a touch still comes out now and then.
        let count = want.floor() as usize + (rng.next() < want.fract()) as usize;
        let pl = Plane::new(at, n);
        (0..count.min(300))
            .map(|_| {
                let (r, a) = (self.radius * rng.next().sqrt(), rng.next() * std::f32::consts::TAU);
                at + pl.u * (r * a.cos()) + pl.v * (r * a.sin())
            })
            .collect()
    }

    fn weight(&self) -> f32 {
        self.palette.iter().map(|p| p.1.max(0.0)).sum()
    }

    /// One of the presets, the heavier ones more often.
    fn choose(&self, roll: f32) -> Option<&str> {
        let mut left = roll * self.weight();
        for (name, w) in self.palette.iter().filter(|p| p.1 > 0.0) {
            left -= w;
            if left <= 0.0 {
                return Some(name);
            }
        }
        self.palette.iter().rev().find(|p| p.1 > 0.0).map(|p| p.0.as_str())
    }
}

/// The box a tree fits in.
fn tree_box(t: &Tree) -> (Vec3, Vec3) {
    let mut b = (Vec3::MAX, Vec3::MIN);
    t.each_part(&mut |p| {
        let (lo, hi) = p.aabb();
        b = (b.0.min(lo), b.1.max(hi));
    });
    b
}

/// Seen from above, about how far it reaches from its middle.
fn footprint((lo, hi): (Vec3, Vec3)) -> f32 {
    ((hi.x - lo.x) + (hi.z - lo.z)) * 0.25
}

impl App {
    /// Everything the brush has painted: the parts, and each piece.
    fn painted(&self) -> (HashSet<Id>, Vec<Dot>) {
        let (mut parts, mut dots) = (HashSet::new(), Vec::new());
        let mut seen: HashSet<Id> = HashSet::new();
        // The list may still be the one from before an undo.
        for f in self.flat.iter().filter(|f| self.scene.exists(f.id)) {
            // The piece is what is right inside the model of the sweep.
            let (mut id, mut found) = (f.id, false);
            while id != ROOT {
                let up = self.scene.node(id).parent;
                if up != ROOT && self.scene.node(up).recipe.as_deref() == Some(&Recipe::Stroke) {
                    found = true;
                    break;
                }
                id = up;
            }
            if !found {
                continue;
            }
            parts.insert(f.id);
            if f.pickable && seen.insert(id) {
                let mut ids = Vec::new();
                self.scene.parts_under(id, &mut ids);
                if let Some((lo, hi)) = self.scene.bounds(&ids) {
                    dots.push(Dot { id, at: Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5), r: footprint((lo, hi)) });
                }
            }
        }
        (parts, dots)
    }

    /// The surface under a ray, looking through what the brush painted.
    fn ground_hit(&self, ro: Vec3, rd: Vec3, skip: &HashSet<Id>) -> Option<(Vec3, Vec3)> {
        let mut best: Option<(f32, Vec3)> = None;
        for f in self.flat.iter().filter(|f| f.pickable && !skip.contains(&f.id)) {
            let Some(p) = self.scene.part(f.id).filter(|p| !p.negative) else { continue };
            // Most parts are nowhere near the ray.
            if ray_box(p.pos, p.rot, p.size + Vec3::splat(0.01), ro, rd).map_or(true, |(t, _)| best.map_or(false, |b| t > b.0)) {
                continue;
            }
            if let Some((t, n)) = p.ray(ro, rd) {
                if best.map_or(true, |b| t < b.0) {
                    best = Some((t, n));
                }
            }
        }
        let y = self.params.base_y;
        let floor = (rd.y.abs() > 1e-5).then(|| (y - ro.y) / rd.y).filter(|t| *t > 0.0 && rd.y < 0.0);
        match (best, floor) {
            (Some((t, n)), f) if f.map_or(true, |f| t <= f + 1e-3) => Some((ro + rd * t, n)),
            (_, Some(f)) => Some((ro + rd * f, Vec3::Y)),
            _ => None,
        }
    }

    /// Starts painting with the chosen presets, or opens the library to choose.
    pub fn pick_brush(&mut self, now: f64) {
        let names: Vec<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        self.cfg.brush.palette.retain(|p| names.contains(&p.0));
        if self.cfg.brush.palette.is_empty() {
            if let Some(p) = self.preset_sel.and_then(|i| self.presets.get(i)) {
                self.cfg.brush.palette.push((p.name.clone(), 1.0));
            }
        }
        self.set_tool(Tool::Brush);
        if self.cfg.brush.palette.is_empty() {
            self.library = true;
            self.say(tr!("Click the presets the brush should scatter.", "Clique nos presets que o pincel deve espalhar."), false, now);
        }
    }

    /// A click on a preset while the brush is in use puts it in or takes it out.
    pub fn toggle_brush_preset(&mut self, i: usize) {
        let Some(name) = self.presets.get(i).map(|p| p.name.clone()) else { return };
        let list = &mut self.cfg.brush.palette;
        match list.iter().position(|p| p.0 == name) {
            Some(k) => drop(list.remove(k)),
            None => list.push((name, 1.0)),
        }
        self.preset_sel = Some(i);
        self.cfg.save();
        self.sound(Sfx::Swap, 1.0);
    }

    pub fn brush_density(&mut self, up: bool, now: f64) {
        let b = &mut self.cfg.brush;
        b.density = (b.density * if up { 1.15 } else { 1.0 / 1.15 }).clamp(0.05, 60.0);
        let d = b.density;
        self.cfg.save();
        self.say(trf!("Brush density: {d:.1}", "Densidade do pincel: {d:.1}"), false, now);
    }

    pub fn brush_tool(&mut self, inp: &In, over: bool, ro: Vec3, rd: Vec3, now: f64) {
        if inp.mods.shift && inp.raw_scroll != 0.0 && over {
            let b = &mut self.cfg.brush;
            b.radius = (b.radius * if inp.raw_scroll > 0.0 { 1.12 } else { 1.0 / 1.12 }).clamp(0.5, 200.0);
            let r = b.radius;
            self.say(trf!("Brush size: {r:.1}", "Tamanho do pincel: {r:.1}"), false, now);
        }
        let erase = self.cfg.brush.erase != inp.mods.command;
        let active = matches!(self.drag, Drag::Brush(_));
        let (skip, dots) = if active || over { self.painted() } else { Default::default() };
        let spot = if over { self.ground_hit(ro, rd, &skip) } else { None };
        if let Some((p, n)) = spot {
            self.brush_ring = Some((p, axis_snap(n), erase));
        }
        if !active {
            if !(inp.p_pressed && over) {
                return;
            }
            if !erase && self.cfg.brush.weight() <= 0.0 {
                self.library = true;
                self.say(tr!("The brush has no presets yet: click some in the library.", "O pincel ainda não tem presets: clique em alguns na biblioteca."), true, now);
                return;
            }
            self.stamp_seed = next_seed(self.stamp_seed);
            self.drag = Drag::Brush(Box::new(Stroke { before: self.scene.clone(), id: None, last: None, dots, seed: self.stamp_seed, count: 0 }));
        }
        let Drag::Brush(mut s) = std::mem::replace(&mut self.drag, Drag::None) else { return };
        if !inp.p_down {
            if s.count != 0 {
                let sel = s.id.filter(|id| self.scene.exists(*id));
                self.scene_changed_from(s.before);
                self.set_sel(sel.into_iter().collect());
            }
            return;
        }
        if let Some((p, n)) = spot {
            let reach = (self.cfg.brush.radius * 0.35).max(0.4);
            let from = s.last.unwrap_or(p);
            // A fast sweep touches everything on the way, not only where the mouse stops.
            let steps = if s.last.is_none() { 1 } else { ((p.distance(from) / reach) as usize).min(12) };
            for k in 1..=steps {
                let at = if s.last.is_none() { p } else { from.lerp(p, k as f32 / steps as f32) };
                if erase {
                    self.rub(&mut s, at, now);
                } else {
                    self.touch_down(&mut s, at, n, &skip, now);
                }
            }
            if steps > 0 {
                s.last = Some(p);
            }
        }
        if s.count != 0 {
            let n = s.count;
            self.measure = Some(if n > 0 { trf!("{n} placed", "{n} colocados") } else { trf!("{} erased", "{} apagados", -n) });
        }
        self.drag = Drag::Brush(s);
    }

    /// One touch of the brush.
    fn touch_down(&mut self, s: &mut Stroke, at: Vec3, n: Vec3, skip: &HashSet<Id>, now: f64) {
        let b = self.cfg.brush.clone();
        let mut rng = Rng::new(s.seed);
        s.seed = next_seed(s.seed);
        let mut new = Vec::new();
        for spot in b.spots(at, n, &mut rng) {
            let (keep, which, seed) = (rng.next(), rng.next(), s.seed ^ (rng.next() * 1e9) as u64);
            if !b.grows(spot, keep) {
                continue;
            }
            let Some(i) = b.choose(which).and_then(|name| self.presets.iter().position(|p| p.name == name)) else { continue };
            // From over the surface down onto it, so it follows bumps and steps.
            let high = b.radius * 0.75 + 1.0;
            let Some((p, normal)) = self.ground_hit(spot + n * high, -n, skip).filter(|h| (h.0 - spot).dot(n).abs() <= high + 0.5) else { continue };
            let k = b.size[0].min(b.size[1]) + (b.size[1] - b.size[0]).abs() * rng.next();
            let mut tree = self.presets[i].place(seed, 0, Vec3::ZERO, Vec3::Y, 0.0);
            let up = Vec3::Y.lerp(normal, b.lean).normalize_or(Vec3::Y);
            let turn = if b.turn { rng.next() * std::f32::consts::TAU } else { 0.0 };
            let rot = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(turn);
            tree.each_part_mut(&mut |q| {
                q.size *= k;
                q.pos *= k;
            });
            Align { rot, pos: p }.apply(&mut tree);
            let r = footprint(tree_box(&tree));
            if s.dots.iter().any(|d| d.at.distance(p) < d.r + r + b.gap) {
                continue;
            }
            let id = match s.id {
                Some(id) => id,
                None => {
                    let mut t = Tree::group(tr!("Brush stroke", "Pincelada"), Kind::Model, Vec::new());
                    t.recipe = Some(Rc::new(Recipe::Stroke));
                    let up = self.insert_parent();
                    *s.id.insert(self.scene.insert_tree(up, None, &t))
                }
            };
            let piece = self.scene.insert_tree(id, None, &tree);
            s.dots.push(Dot { id: piece, at: p, r });
            s.count += 1;
            self.scene.parts_under(piece, &mut new);
        }
        if !new.is_empty() {
            self.pieces_placed(&new, n, now);
            self.dirty = true;
            self.modified = true;
        }
    }

    /// One touch of the eraser.
    fn rub(&mut self, s: &mut Stroke, at: Vec3, now: f64) {
        let r = self.cfg.brush.radius;
        let hit: Vec<Dot> = s.dots.iter().filter(|d| d.at.distance(at) < r).copied().collect();
        if hit.is_empty() {
            return;
        }
        let mut gone = Vec::new();
        for d in &hit {
            if !self.scene.exists(d.id) {
                continue;
            }
            let mut ids = Vec::new();
            self.scene.parts_under(d.id, &mut ids);
            gone.extend(ids.iter().filter_map(|i| self.scene.part(*i).cloned()));
            let up = self.scene.node(d.id).parent;
            self.scene.remove(d.id);
            if up != ROOT && self.scene.node(up).children.is_empty() {
                self.scene.remove(up);
            }
            s.count -= 1;
        }
        s.dots.retain(|d| d.at.distance(at) >= r);
        let scene = &self.scene;
        self.sel.retain(|i| scene.exists(*i));
        self.fx.removed(gone, now);
        self.sound(Sfx::Remove, 1.0);
        self.dirty = true;
        self.modified = true;
    }

    /// The circle of the brush, to be drawn over the scene.
    pub fn brush_circle(&self) -> Option<(Vec<Vec3>, bool)> {
        let (at, n, erase) = self.brush_ring?;
        let pl = Plane::new(at, n);
        let r = self.cfg.brush.radius;
        let pts = (0..=64).map(|i| {
            let a = i as f32 / 64.0 * std::f32::consts::TAU;
            at + n * 0.06 + pl.u * (r * a.cos()) + pl.v * (r * a.sin())
        });
        Some((pts.collect(), erase))
    }

    /// The settings of the brush, in the panel of the presets.
    pub fn brush_props(&mut self, ui: &mut egui::Ui) {
        let t: &Theme = self.theme();
        let using = self.tool == Tool::Brush;
        section(ui, t, tr!("BRUSH", "PINCEL"));
        if !using {
            if panels::accent_btn(ui, t, Some(crate::icons::Icon::Brush), tr!("Paint with the brush", "Pintar com o pincel"))
                .on_hover_text(tr!("Hold the button and sweep over the scene to scatter this preset", "Segure o botão e passe pela cena para espalhar este preset"))
                .clicked()
            {
                if let Some(p) = self.preset_sel.and_then(|i| self.presets.get(i)) {
                    if !self.cfg.brush.palette.iter().any(|b| b.0 == p.name) {
                        self.cfg.brush.palette = vec![(p.name.clone(), 1.0)];
                    }
                }
                self.acts.push(crate::app::Act::Tool(Tool::Brush));
            }
            return;
        }
        let was = self.cfg.brush.clone();
        let b = &mut self.cfg.brush;
        let num = |ui: &mut egui::Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f32, tip: &str| {
            panels::row(ui, |ui| {
                panels::field_label(ui, egui::RichText::new(label).size(12.5), Some(92.0), t.text);
                ui.add(egui::DragValue::new(v).range(range).speed(speed).max_decimals(2)).on_hover_text(tip);
            });
        };
        num(ui, tr!("Size", "Tamanho"), &mut b.radius, 0.5..=200.0, 0.1, tr!("Radius of the circle · Shift + mouse wheel", "Raio do círculo · Shift + roda do mouse"));
        num(ui, tr!("Density", "Densidade"), &mut b.density, 0.05..=60.0, 0.05, tr!("Pieces tried for each 10 × 10 studs · [ and ]", "Peças tentadas a cada 10 × 10 studs · [ e ]"));
        num(ui, tr!("Gap", "Espaço"), &mut b.gap, -20.0..=100.0, 0.05, tr!("Room left between the pieces; below zero they may overlap", "Espaço deixado entre as peças; abaixo de zero elas podem se sobrepor"));
        panels::row(ui, |ui| {
            panels::field_label(ui, egui::RichText::new(tr!("Scale", "Escala")).size(12.5), Some(92.0), t.text);
            for v in &mut b.size {
                ui.add(egui::DragValue::new(v).range(0.05..=20.0).speed(0.01).max_decimals(2)).on_hover_text(tr!("Smallest and largest size", "Menor e maior tamanho"));
            }
        });
        num(ui, tr!("Slope", "Inclinação"), &mut b.lean, 0.0..=1.0, 0.01, tr!("0 stands upright, 1 leans with the surface", "0 fica em pé, 1 inclina junto com a superfície"));
        ui.checkbox(&mut b.turn, tr!("Random turn", "Giro sorteado"));
        ui.checkbox(&mut b.patches, tr!("In patches", "Em manchas")).on_hover_text(tr!("Grows in natural patches instead of evenly", "Nasce em manchas naturais em vez de por igual"));
        if b.patches {
            num(ui, tr!("Patch", "Mancha"), &mut b.patch, 2.0..=400.0, 0.5, tr!("About how wide each patch is", "Mais ou menos a largura de cada mancha"));
        }
        ui.checkbox(&mut b.erase, tr!("Eraser", "Borracha")).on_hover_text(tr!("Takes out only what the brush painted · or hold Ctrl", "Tira só o que o pincel pintou · ou segure Ctrl"));

        section(ui, t, tr!("SCATTERS", "ESPALHA"));
        let mut out = None;
        for (i, (name, w)) in b.palette.iter_mut().enumerate() {
            panels::row(ui, |ui| {
                panels::field_label(ui, egui::RichText::new(name.as_str()).size(12.5), Some(128.0), t.text);
                ui.add(egui::DragValue::new(w).range(0.0..=100.0).speed(0.05).max_decimals(1).suffix("×")).on_hover_text(tr!("How often it comes up", "Com que frequência aparece"));
                if panels::mini_btn(ui, t, crate::icons::Icon::Close, tr!("Take out of the brush", "Tirar do pincel")) {
                    out = Some(i);
                }
            });
        }
        if let Some(i) = out {
            b.palette.remove(i);
        }
        let empty = b.palette.is_empty();
        let changed = *b != was;
        if empty {
            ui.label(egui::RichText::new(tr!("Nothing yet.", "Nada ainda.")).size(12.0).color(t.text_dim));
        }
        if ui.button(tr!("Choose presets…", "Escolher presets…")).clicked() {
            self.library = true;
        }
        if changed {
            self.cfg.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_stay_in_the_circle_and_follow_the_density() {
        let b = Brush { radius: 10.0, density: 5.0, ..Brush::default() };
        let mut rng = Rng::new(3);
        let mut n = 0;
        for _ in 0..50 {
            let s = b.spots(Vec3::new(4.0, 2.0, 1.0), Vec3::Y, &mut rng);
            n += s.len();
            assert!(s.iter().all(|p| p.distance(Vec3::new(4.0, 2.0, 1.0)) <= 10.001 && (p.y - 2.0).abs() < 1e-4));
        }
        // π·10²·5/100 ≈ 15.7 each touch.
        assert!((n as f32 / 50.0 - 15.7).abs() < 0.5, "{n}");
        // On a wall, the circle stands up with it.
        assert!(b.spots(Vec3::ZERO, Vec3::X, &mut rng).iter().all(|p| p.x.abs() < 1e-4));
    }

    #[test]
    fn heavier_presets_come_up_more_often() {
        let b = Brush { palette: vec![("a".into(), 3.0), ("b".into(), 1.0), ("c".into(), 0.0)], ..Brush::default() };
        let mut rng = Rng::new(9);
        let mut n = [0; 3];
        for _ in 0..4000 {
            let got = b.choose(rng.next()).unwrap();
            n[["a", "b", "c"].iter().position(|x| *x == got).unwrap()] += 1;
        }
        assert!(n[2] == 0 && (n[0] as f32 / n[1] as f32 - 3.0).abs() < 0.4, "{n:?}");
        assert_eq!(Brush::default().choose(0.5), None);
    }

    #[test]
    fn patches_leave_empty_ground_between_them() {
        let b = Brush { patches: true, patch: 20.0, ..Brush::default() };
        let (mut yes, mut no) = (0, 0);
        for i in 0..60 {
            for j in 0..60 {
                let p = Vec3::new(i as f32 * 3.0, 0.0, j as f32 * 3.0);
                if b.grows(p, 0.5) { yes += 1 } else { no += 1 }
            }
        }
        assert!(yes > 700 && no > 700, "{yes} {no}");
        // The same spot always gives the same answer.
        assert_eq!(b.grows(Vec3::new(3.0, 0.0, 8.0), 0.4), b.grows(Vec3::new(3.0, 0.0, 8.0), 0.4));
    }
}
