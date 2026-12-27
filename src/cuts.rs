//! Everything that takes matter away: doors, windows and holes, negative
//! parts, the Subtract mode, and the cut shown live while any of them moves.
//!
//! A cut is a negative part kept among the sources of the part it goes
//! through, so it can always be picked again, moved, resized, taken out or
//! turned back into a solid part.

use crate::app::{merge_trees, App};
use crate::audio::Sfx;
use crate::csg;
use crate::doors::{self, Door};
use crate::layout;
use crate::recipe::{Made, Recipe};
use crate::scene::*;
use crate::snap;
use crate::viewport::{axis_snap, line_param, seg_dist, Drag, In, Vp};
use eframe::egui::{vec2, Pos2};
use glam::{Vec2, Vec3};
use std::collections::HashMap;
use std::rc::Rc;

/// A handle of a cut: the side it pulls, or how deep it goes.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    pub axis: usize,
    pub side: f32,
    pub at: Vec3,
    /// Only the one for the depth: the tip of its arrow.
    pub tip: Option<Vec3>,
}

impl Grip {
    /// Where it is on the screen, and the tips of its arrows. Seen from the
    /// front there is no room for the arrow of the depth: up and down do it.
    pub fn on_screen(&self, v: &Vp) -> Option<(Pos2, Vec<Pos2>)> {
        let s = v.project(self.at)?;
        let Some(b) = self.tip.and_then(|t| v.project(t)) else { return Some((s, Vec::new())) };
        if s.distance(b) >= 24.0 {
            return Some((s, vec![b]));
        }
        Some((s, vec![s - vec2(0.0, 38.0), s + vec2(0.0, 38.0)]))
    }
}

/// Pulling a handle of a cut. `before` is the scene with it still in place.
pub struct SizeDrag {
    pub before: Scene,
    /// What was selected, to go back to if nothing changes.
    sel: (Vec<Id>, Option<(Id, usize)>),
    id: Id,
    name: String,
    neg: Part,
    grip: Grip,
    /// The handle where it is now.
    pub shown: Grip,
    t0: f32,
    press: Pos2,
    moved: bool,
    /// It is a solid door, and which.
    solid: Option<Tree>,
}

/// Steps of the depth in something this thick: never so large that there is
/// nothing between open and closed.
fn depth_step(step: f32, thick: f32) -> f32 {
    let mut s = step;
    while s > 0.05 && s > thick * 0.26 {
        s *= 0.5;
    }
    s
}

/// The parts as they will be once what is being moved is let go of.
#[derive(Default)]
pub struct Live {
    /// What the cut was made from.
    key: Vec<u32>,
    pub parts: HashMap<Id, Part>,
    /// How long the last one took, and when what cuts last moved.
    took: f32,
    moved: f64,
}

/// Something being carried or resized that cuts only this part.
fn key_of(p: &Part) -> [u32; 10] {
    let (a, b, c) = (p.pos.to_array(), p.rot.to_array(), p.size.to_array());
    let mut out = [0; 10];
    for (o, v) in out.iter_mut().zip(a.into_iter().chain(b).chain(c)) {
        *o = v.to_bits();
    }
    out
}

/// The part with these cuts through it, only to be shown.
fn bitten(p: &Part, cutters: &[&Part]) -> Option<Part> {
    // In the part's own space, as when it is cut for good, so the box stays tight.
    let inv = p.rot.inverse();
    let local = |q: &Part| Part { pos: inv * (q.pos - p.pos), rot: (inv * q.rot).normalize(), ..q.clone() };
    let mut polys = csg::part_polys(&local(p));
    for c in cutters {
        polys = csg::subtract(polys, csg::part_polys(&local(c)));
    }
    let (c, size, mesh) = csg::to_mesh(&polys)?;
    Some(Part { pos: p.pos + p.rot * c, size, shape: Shape::Mesh(Rc::new(mesh)), merged: None, wall: None, open: None, ..p.clone() })
}

impl App {
    // ---- what is cut into a part ---------------------------------------------

    /// The cuts in a part: (index among its sources, cutting part in world space).
    pub fn openings(&self, id: Id) -> Vec<(usize, Part)> {
        let Some(p) = self.scene.part(id) else { return Vec::new() };
        union_sources(p)
            .iter()
            .enumerate()
            .filter_map(|(i, t)| match &t.kind {
                Kind::Part(n) if n.negative => Some((i, n.clone())),
                _ => None,
            })
            .collect()
    }

    /// The selected cut, if it still exists: (part, source index, cutting part).
    pub fn selected_opening(&self) -> Option<(Id, usize, Part)> {
        let (id, idx) = self.open_sel?;
        self.openings(id).into_iter().find(|(i, _)| *i == idx).map(|(i, p)| (id, i, p))
    }

    /// Rebuilds a part from world-space sources, in place (the node keeps its id and name).
    pub fn set_union_sources(&mut self, id: Id, trees: Vec<Tree>) -> Result<(), &'static str> {
        let part = match trees.as_slice() {
            // Nothing left to cut: back to the plain part.
            [Tree { kind: Kind::Part(p), .. }] if !p.negative => p.clone(),
            _ => merge_trees(&trees)?,
        };
        match self.scene.part_mut(id) {
            Some(p) => {
                *p = part;
                Ok(())
            }
            None => Err(tr!("That part no longer exists.", "Essa peça não existe mais.")),
        }
    }

    pub fn sources_of(&self, id: Id) -> Option<Vec<Tree>> {
        let part = self.scene.part(id)?;
        Some(if part.merged.is_some() {
            let mut t = union_sources(part);
            // The part may have been painted since it was cut.
            t.iter_mut().for_each(|t| {
                t.each_part_mut(&mut |p| {
                    if !p.negative {
                        p.paint_like(part);
                    }
                })
            });
            t
        } else {
            vec![Tree::part(&self.scene.node(id).name, part.clone())]
        })
    }

    /// Cuts something out of a part. Returns the cut's index among the sources.
    pub fn add_opening(&mut self, target: Id, name: &str, neg: Part) -> Result<usize, &'static str> {
        let Some(mut trees) = self.sources_of(target) else {
            return Err(tr!("That part no longer exists.", "Essa peça não existe mais."));
        };
        trees.push(Tree::part(name, neg));
        let idx = trees.len() - 1;
        self.set_union_sources(target, trees)?;
        Ok(idx)
    }

    /// Takes a cut out of a part, returning its name and cutting part.
    pub fn take_opening(&mut self, id: Id, idx: usize) -> Option<(String, Part)> {
        let mut trees = self.sources_of(id)?;
        let Kind::Part(neg) = trees.get(idx)?.kind.clone() else { return None };
        let name = trees.remove(idx).name;
        self.set_union_sources(id, trees).ok()?;
        Some((name, neg))
    }

    /// Replaces the cutting part (after a resize, for example).
    pub fn change_opening(&mut self, id: Id, idx: usize, neg: Part) {
        let Some(mut trees) = self.sources_of(id) else { return };
        if let Some(t) = trees.get_mut(idx) {
            t.kind = Kind::Part(neg);
            if self.set_union_sources(id, trees).is_ok() {
                self.touch();
            }
        }
    }

    /// Removes the selected cut, closing the part again.
    pub fn remove_selected_opening(&mut self) -> bool {
        let Some((id, idx, _)) = self.selected_opening() else { return false };
        self.push_undo();
        self.take_opening(id, idx);
        self.open_sel = None;
        self.touch();
        true
    }

    // ---- cutting -------------------------------------------------------------

    /// The negative parts among these cut everything they run into and become
    /// part of it. Returns how many parts were cut.
    pub fn cut_with(&mut self, ids: &[Id], now: f64) -> usize {
        let mut hit: Vec<(Id, usize)> = Vec::new();
        let others: Vec<Id> = self.flat.iter().filter(|f| f.pickable && !ids.contains(&f.id)).map(|f| f.id).collect();
        for &id in ids {
            let Some(neg) = self.scene.part(id).filter(|p| p.negative).cloned() else { continue };
            let name = self.scene.node(id).name.clone();
            let targets: Vec<Id> = others.iter().copied().filter(|t| self.scene.part(*t).map_or(false, |p| !p.negative && boxes_overlap(p, &neg))).collect();
            let mut done = false;
            for t in targets {
                // Fails when nothing would be left: that part stays as it is.
                if let Ok(idx) = self.add_opening(t, &name, neg.clone()) {
                    if !hit.iter().any(|h| h.0 == t) {
                        hit.push((t, idx));
                    }
                    done = true;
                }
            }
            if done {
                self.fx.cut(&neg, now);
                let up = self.scene.node(id).parent;
                self.scene.remove(id);
                // A model may be left empty where the cutting parts were.
                if up != self.edit_root {
                    self.scene.prune_empty(up);
                }
            }
        }
        if hit.is_empty() {
            return 0;
        }
        let scene = &self.scene;
        self.sel.retain(|s| scene.exists(*s));
        if self.sel.is_empty() {
            let (id, idx) = hit[0];
            self.sel = vec![self.click_target(id, false)];
            // The cut starts selected, ready to be moved or resized.
            self.open_sel = Some((id, idx));
        }
        let parts: Vec<(Id, Part)> = hit.iter().filter_map(|(id, _)| self.scene.part(*id).map(|p| (*id, p.clone()))).collect();
        self.fx.settled(&parts, now);
        self.sound(Sfx::Cut, 1.0);
        self.dirty = true;
        self.modified = true;
        hit.len()
    }

    /// Something that was moved, turned or resized was let go of.
    pub fn landed(&mut self, ids: &[Id], now: f64) {
        self.follow = None;
        if self.cut_with(ids, now) > 0 {
            return;
        }
        self.refit(ids);
        self.close_moved(ids);
        if ids.len() > 400 {
            return;
        }
        let parts: Vec<(Id, Part)> = ids.iter().filter_map(|id| self.scene.part(*id).map(|p| (*id, p.clone()))).collect();
        self.fx.settled(&parts, now);
    }

    /// Turns the selected parts into cuts, which bite at once into whatever
    /// they are in, or a selected cut back into a solid part.
    pub fn negate(&mut self, now: f64) {
        if self.door_selected().is_some() {
            self.push_undo();
            self.door_to_hole(now);
            return;
        }
        if self.selected_opening().map_or(false, |(id, _, neg)| self.is_door_hole(id, &neg)) {
            self.push_undo();
            self.hole_to_door(now);
            return;
        }
        if let Some((id, idx, _)) = self.selected_opening() {
            self.push_undo();
            let (color, mat) = self.scene.part(id).map_or((DEFAULT_COLOR, None), |p| (p.color, p.mat.clone()));
            if let Some((name, neg)) = self.take_opening(id, idx) {
                let (color, mat) = if layout::is_opening(&neg) { (color, mat) } else { (neg.color, neg.mat.clone()) };
                let parent = self.scene.node(id).parent;
                let at = self.scene.index_in_parent(id);
                let new = self.scene.add(parent, Some(at + 1), &name, Kind::Part(Part { negative: false, color, mat, ..neg }));
                self.set_sel(vec![new]);
            }
            self.touch();
            return;
        }
        let parts = self.selected_parts();
        if parts.is_empty() {
            self.say(tr!("Select the part that should become a cut.", "Selecione a peça que deve virar recorte."), true, now);
            return;
        }
        self.push_undo();
        for id in &parts {
            if let Some(p) = self.scene.part_mut(*id) {
                p.negative = !p.negative;
            }
        }
        self.touch();
        let negative = parts.iter().any(|id| self.scene.part(*id).map_or(false, |p| p.negative));
        if negative {
            let n = self.cut_with(&parts, now);
            let msg = if n > 0 {
                tr!("Cut. Drag the hole to move it; the same key makes it solid again.", "Recortado. Arraste o buraco para mover; a mesma tecla faz voltar a ser peça.")
            } else {
                tr!("Now it is a cut: drag it into the part it should bite.", "Agora é um recorte: arraste para dentro da peça que ele deve furar.")
            };
            self.say(msg, false, now);
        }
    }

    // ---- doors and windows as pieces -------------------------------------------

    /// Is it an opening on the side of a wall, where a door could go?
    pub fn is_door_hole(&self, wall: Id, neg: &Part) -> bool {
        layout::is_opening(neg) && self.scene.part(wall).map_or(false, |w| layout::opening_sill(neg, w).is_some())
    }

    /// The selected solid door or window, and the wall it stands in.
    pub fn door_selected(&self) -> Option<(Id, Made, Door, Option<Id>)> {
        let [id] = self.sel[..] else { return None };
        if self.open_sel.is_some() || self.edit.is_some() {
            return None;
        }
        let up = self.scene.get(id)?.parent;
        let id = if self.scene.get(up).map_or(false, |n| matches!(n.recipe.as_deref(), Some(Recipe::Door(_)))) { up } else { id };
        let m = self.made(id)?;
        let Recipe::Door(d) = *m.recipe else { return None };
        // The part its middle is in; the thinnest one if there are several.
        let wall = self
            .flat
            .iter()
            .filter(|f| f.pickable && self.scene.get(f.id).map_or(false, |n| n.parent != id))
            .filter_map(|f| self.scene.part(f.id).map(|p| (f.id, p)))
            .filter(|(_, p)| {
                let l = p.rot.inverse() * (m.at.pos - p.pos);
                !p.negative && (l.abs() - p.size * 0.5).max_element() < 0.05
            })
            .min_by(|a, b| a.1.size.min_element().total_cmp(&b.1.size.min_element()))
            .map(|(id, _)| id);
        Some((id, m, d, wall))
    }

    /// The selected solid door becomes an opening in its wall.
    pub fn door_to_hole(&mut self, now: f64) -> bool {
        let Some((id, m, d, wall)) = self.door_selected() else { return false };
        let Some(w) = wall.and_then(|w| self.scene.part(w)) else {
            self.say(tr!("It is not in a wall: there is nothing to open.", "Ela não está numa parede: não há o que abrir."), true, now);
            return false;
        };
        let neg = doors::to_hole(&d, &m.at, w, self.open_params().deep);
        let (wall, name) = (wall.unwrap(), self.scene.node(id).name.clone());
        match self.add_opening(wall, &name, neg.clone()) {
            Ok(idx) => {
                self.scene.remove(id);
                self.set_sel(vec![self.click_target(wall, false)]);
                self.open_sel = Some((wall, idx));
                self.touch();
                self.opening_cut(wall, &neg, now);
                true
            }
            Err(e) => {
                self.say(e, true, now);
                false
            }
        }
    }

    /// The selected opening is filled with a solid door or window.
    pub fn hole_to_door(&mut self, now: f64) {
        let Some((id, idx, _)) = self.selected_opening() else { return };
        let Some((_, neg)) = self.take_opening(id, idx) else { return };
        let Some(wall) = self.scene.part(id) else { return };
        let (t, up) = (doors::piece(&neg, wall, None), neg.axes()[2]);
        let parent = self.insert_parent();
        let new = self.scene.insert_tree(parent, None, &t);
        self.set_sel(vec![new]);
        self.touch();
        self.piece_placed(new, up, now);
    }

    /// Changes a solid door from the panel: it is made again.
    pub fn change_door(&mut self, id: Id, at: layout::Align, new: Door) {
        let Some(m) = self.made(id) else { return };
        let old = self.scene.node(id).name.clone();
        if let Recipe::Door(d) = *m.recipe {
            if old == d.name() {
                self.scene.node_mut(id).name = new.name().into();
            }
        }
        self.remake(id, &m, Recipe::Door(new), &at, &[]);
    }

    /// Puts what was carried or resized where it was let go of: a hole in the
    /// wall, or the solid door it was.
    fn set_down(&mut self, wall: Id, name: &str, neg: Part, solid: &Option<Tree>, now: f64) -> Result<(), &'static str> {
        let Some(like) = solid else {
            let idx = self.add_opening(wall, name, neg.clone())?;
            self.opening_cut(wall, &neg, now);
            self.sel = vec![self.click_target(wall, false)];
            self.open_sel = Some((wall, idx));
            return Ok(());
        };
        let Some(w) = self.scene.part(wall) else { return Err(tr!("That part no longer exists.", "Essa peça não existe mais.")) };
        let (t, up) = (doors::piece(&neg, w, Some(like)), neg.axes()[2]);
        let parent = self.insert_parent();
        let id = self.scene.insert_tree(parent, None, &t);
        self.sel = vec![id];
        self.open_sel = None;
        self.piece_placed(id, up, now);
        Ok(())
    }

    /// What is carried or resized, as it is shown on the way.
    fn show_opening(&mut self, wall: Id, neg: Part, solid: &Option<Tree>) {
        match (solid, self.scene.part(wall)) {
            (Some(like), Some(w)) => doors::piece(&neg, w, Some(like)).each_part(&mut |p| self.preview.push(p.clone())),
            _ => {
                self.live_only = Some(wall);
                self.preview.push(neg);
            }
        }
    }

    // ---- shown live ------------------------------------------------------------

    /// Works out how the parts look with the cuts being drawn or moved.
    pub fn update_live(&mut self, now: f64) {
        let moving = self.modal.is_some() || matches!(self.drag, Drag::Free { .. } | Drag::Axis(_));
        let mut cutters: Vec<Part> = self.preview.iter().filter(|p| p.negative).cloned().collect();
        let mut own: Vec<Id> = Vec::new();
        if moving && self.edit.is_none() {
            own = self.selected_parts();
            cutters.extend(own.iter().filter_map(|id| self.scene.part(*id)).filter(|p| p.negative).cloned());
        }
        if cutters.is_empty() || cutters.len() > 24 {
            if !self.live.parts.is_empty() {
                self.live.parts.clear();
                self.dirty = true;
            }
            self.live.key.clear();
            return;
        }
        let key: Vec<u32> = cutters.iter().flat_map(key_of).chain(self.live_only).collect();
        if key == self.live.key && !self.dirty {
            return;
        }
        if key != self.live.key {
            self.live.moved = now;
        }
        // Heavy parts wait until the mouse stops for a moment.
        if self.live.took > 0.03 && now - self.live.moved < 0.08 && !self.live.key.is_empty() {
            self.live.key.truncate(1);
            self.want_frame = true;
            return;
        }
        self.live.key = key;
        let t0 = std::time::Instant::now();
        let mut out = HashMap::new();
        for f in &self.flat {
            if !f.pickable || own.contains(&f.id) || self.live_only.map_or(false, |o| o != f.id) || out.len() >= 24 {
                continue;
            }
            let Some(p) = self.scene.part(f.id).filter(|p| !p.negative && p.shape.mesh().faces.len() < 4000) else { continue };
            let here: Vec<&Part> = cutters.iter().filter(|c| boxes_overlap(p, c)).collect();
            if here.is_empty() {
                continue;
            }
            if let Some(b) = bitten(p, &here) {
                out.insert(f.id, b);
            }
        }
        self.live.took = t0.elapsed().as_secs_f32();
        // The parts that are cut leave the batch that is not redrawn.
        if out.len() != self.live.parts.len() || out.keys().any(|k| !self.live.parts.contains_key(k)) {
            self.dirty = true;
        }
        self.dirty_dyn = true;
        self.live.parts = out;
    }

    // ---- moving and resizing them ----------------------------------------------

    /// Cut under the ray: (part it is cut into, source index, cutting part).
    /// The ray counts when it crosses the hole or lands on its inner sides.
    pub fn opening_at(&self, ro: Vec3, rd: Vec3) -> Option<(Id, usize, Part)> {
        let nearest = self.pick(ro, rd, false).map(|h| (h.id, (h.point - ro).dot(rd)));
        let mut best: Option<(f32, Id, usize, Part)> = None;
        for f in &self.flat {
            if !f.pickable {
                continue;
            }
            let Some(p) = self.scene.part(f.id) else { continue };
            if p.merged.is_none() {
                continue;
            }
            let Some((u0, u1)) = ray_box(p.pos, p.rot, p.size + Vec3::splat(0.02), ro, rd) else { continue };
            let wall_t = p.ray(ro, rd).map(|h| h.0);
            for (idx, neg) in self.openings(f.id) {
                let Some((t0, t1)) = ray_box(neg.pos, neg.rot, neg.size, ro, rd) else { continue };
                // The stretch of the ray inside both the hole and the wall.
                let (a, b) = (t0.max(u0).max(0.0), t1.min(u1));
                if a >= b || wall_t.map_or(false, |t| t < a - 0.02) {
                    continue;
                }
                // Another part in front of the hole hides it.
                if nearest.map_or(false, |(id, t)| id != f.id && t < a) {
                    continue;
                }
                if best.as_ref().map_or(true, |x| a < x.0) {
                    best = Some((a, f.id, idx, neg));
                }
            }
        }
        best.map(|(_, id, idx, neg)| (id, idx, neg))
    }

    /// The handles of a cut: one on each side, where it opens, and the one for
    /// its depth on its bottom. `px`: what a pixel measures there.
    fn grips_of(&self, id: Id, neg: &Part, solid: Option<(&Door, Vec3)>, px: f32) -> Vec<Grip> {
        let Some(wall) = self.scene.part(id) else { return Vec::new() };
        let axes = neg.axes();
        // Through the wall: the axis that sticks out of it the most.
        let through = if layout::is_opening(neg) {
            Some(2)
        } else {
            (0..3).min_by(|a, b| {
                let over = |i: usize| layout::reach(wall, axes[i]) - neg.size[i] * 0.5;
                over(*a).total_cmp(&over(*b))
            })
        };
        let Some(k) = through else { return Vec::new() };
        let n = axes[k];
        let eye = if self.cam.is_ortho() { -self.cam.forward() } else { self.cam.pos - neg.pos };
        // Both ends of the cut and of the wall, along that axis.
        let (mid, room, c, half) = (wall.pos.dot(n), layout::reach(wall, n), neg.pos.dot(n), neg.size[k] * 0.5);
        let (front, back) = (c + half > mid + room - 0.02, c - half < mid - room + 0.02);
        // The side it opens to; open on both, the one that is seen.
        let out = match (front, back) {
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ if n.dot(eye) < 0.0 => -1.0,
            _ => 1.0,
        };
        let (lo, hi) = ((c - half).max(mid - room), (c + half).min(mid + room));
        let (face, end) = if out > 0.0 { (hi, lo) } else { (lo, hi) };
        let mouth = neg.pos + n * (face - c);
        let mut all: Vec<Grip> = (0..3)
            .filter(|i| *i != k)
            .flat_map(|i| [1.0, -1.0].map(|side| Grip { axis: i, side, at: mouth + axes[i] * (side * neg.size[i] * 0.5), tip: None }))
            .collect();
        // Out of the middle, which is where the whole thing is held.
        let (a, b) = ((k + 1) % 3, (k + 2) % 3);
        let aside = axes[a] * (neg.size[a] * 0.25) - axes[b] * (neg.size[b] * 0.25);
        let end = match solid {
            // The face of the frame.
            Some((d, pos)) => pos.dot(n) + out * d.d * 0.5,
            None => end,
        };
        let at = neg.pos + n * (end - c) + aside;
        let side = if solid.is_some() || layout::is_opening(neg) { out } else { -out };
        all.push(Grip { axis: k, side, at, tip: Some(at + n * (out * 52.0 * px)) });
        all
    }

    /// The selected opening, or the selected solid door as the hole it would
    /// make, with the part it is in and its index there if it is a hole.
    pub fn held_opening(&self) -> Option<(Id, Part, Option<usize>)> {
        if let Some((id, idx, neg)) = self.selected_opening() {
            return Some((id, neg, Some(idx)));
        }
        let (_, m, d, wall) = self.door_selected()?;
        let wall = wall?;
        Some((wall, doors::to_hole(&d, &m.at, self.scene.part(wall)?, None), None))
    }

    /// The handles to draw, and which one is under the mouse.
    pub fn opening_grips(&self, v: &Vp, mouse: Pos2) -> (Vec<Grip>, Option<usize>) {
        if !matches!(self.drag, Drag::None) || self.modal.is_some() || self.edit.is_some() {
            return (Vec::new(), None);
        }
        let Some((id, neg, idx)) = self.held_opening() else { return (Vec::new(), None) };
        let solid = if idx.is_none() { self.door_selected() } else { None };
        let px = self.cam.world_per_px(neg.pos, v.rect.height());
        let all = self.grips_of(id, &neg, solid.as_ref().map(|s| (&s.2, s.1.at.pos)), px);
        // The sides first: they are small, and the arrow is long.
        let hot = all.iter().position(|g| {
            let Some((s, tips)) = g.on_screen(v) else { return false };
            s.distance(mouse) < 11.0 || tips.iter().any(|b| seg_dist(mouse, s, *b) < 9.0)
        });
        (all, hot)
    }

    /// How deep a new cut goes into something this thick. One that does not go
    /// through always leaves something behind it.
    pub fn deep_in(&self, thick: f32) -> Option<f32> {
        self.open_params().deep.map(|d| if d > thick - 0.02 { thick * 0.5 } else { d })
    }

    /// The options of the door tool show the opening or solid door that is
    /// selected, so what is changed there changes it.
    pub fn sync_door_options(&mut self) {
        let Some((id, neg, idx)) = self.held_opening().filter(|h| layout::is_opening(&h.1)) else { return };
        let Some(sill) = self.scene.part(id).and_then(|w| layout::opening_sill(&neg, w)) else { return };
        let (door, open) = (sill < -0.05, neg.open.unwrap_or_default());
        let p = &mut self.params;
        if door {
            (p.door_w, p.door_h) = (neg.size.x, neg.size.y + sill);
        } else {
            (p.win_w, p.win_h) = (neg.size.x, neg.size.y);
        }
        p.top = open.top;
        p.negate = idx.is_some();
        if idx.is_some() {
            p.through = open.deep.is_none();
            p.deep = open.deep.unwrap_or(p.deep);
        }
    }

    /// Something was changed in the options of the door tool: so is what is selected.
    pub fn apply_door_options(&mut self, was: &layout::Params) {
        let Some((id, neg, idx)) = self.held_opening().filter(|h| layout::is_opening(&h.1)) else { return };
        let Some(wall) = self.scene.part(id) else { return };
        let Some(sill) = layout::opening_sill(&neg, wall) else { return };
        let thick = layout::reach(wall, neg.axes()[2]) * 2.0;
        let p = &self.params;
        if p.negate != was.negate {
            self.acts.push(crate::app::Act::Negate);
            return;
        }
        let size = |p: &layout::Params| if sill < -0.05 { (p.door_w, p.door_h) } else { (p.win_w, p.win_h) };
        let what = |p: &layout::Params| (size(p), p.top, p.through, p.deep);
        if what(p) == what(was) {
            return;
        }
        let ((w, h), top) = (size(p), p.top);
        let deep = if idx.is_some() { self.deep_in(thick) } else { None };
        self.begin_prop_edit();
        self.reshape_opening(w, h, None, doors::Open { top, deep }, None);
    }

    /// Gives the selected opening or solid door other measures. Its bottom
    /// stays where it is, or goes to `sill` above the foot of the wall.
    pub fn reshape_opening(&mut self, w: f32, h: f32, sill: Option<f32>, open: doors::Open, thick: Option<f32>) {
        let Some((id, neg, idx)) = self.held_opening() else { return };
        let Some(wall) = self.scene.part(id).map(crate::recipe::uncut) else { return };
        let up = neg.axes()[1];
        let mut n = neg.clone();
        n.size.x = w;
        match layout::opening_sill(&neg, &wall) {
            Some(was) => {
                let sill = sill.unwrap_or(was.max(0.0));
                let low = if sill < 0.01 { -0.1 } else { sill };
                n.size.y = sill + h - low;
                n.pos += up * ((low + sill + h) * 0.5 - (was + neg.size.y * 0.5));
            }
            None => {
                n.size.y = h;
                n.pos += up * ((h - neg.size.y) * 0.5);
            }
        }
        if layout::is_opening(&neg) {
            n.open = Some(open);
            layout::set_depth(&mut n, &wall);
            doors::shape(&mut n);
        }
        match (idx, self.door_selected()) {
            (Some(idx), _) => self.change_opening(id, idx, n),
            (None, Some((door, _, d, _))) => {
                let (d, at) = doors::from_hole(&n, &wall, thick.or(d.thick));
                self.change_door(door, at, d);
            }
            _ => {}
        }
    }

    /// Hovering, selecting, carrying and resizing the cuts that already exist.
    /// Returns true when the mouse belongs to one of them this frame.
    pub fn opening_input(&mut self, inp: &In, over: bool, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3, now: f64) -> bool {
        self.hover_open = None;
        match &self.drag {
            Drag::None => {
                if !over {
                    return false;
                }
                // The handles of the selected one come first.
                if let (all, Some(i)) = self.opening_grips(v, mouse) {
                    self.hover = None;
                    if inp.p_pressed {
                        if let Some(d) = self.begin_resize(all[i], mouse, ro, rd) {
                            self.drag = d;
                        }
                    }
                    return true;
                }
                // Alt reaches whatever is behind the opening.
                if inp.mods.alt {
                    return false;
                }
                let Some((id, idx, neg)) = self.opening_at(ro, rd) else { return false };
                self.hover_open = Some(neg);
                self.hover = None;
                if inp.p_pressed {
                    self.drag = Drag::OpenPress { start: mouse, id, idx };
                }
                return true;
            }
            Drag::OpenPress { .. } | Drag::Opening { .. } | Drag::OpenSize(_) => {}
            _ => return false,
        }
        let step = self.grid_step(inp.mods.command);
        self.hover = None;
        self.drag = match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::OpenPress { start, id, idx } => {
                if !inp.p_down {
                    // A plain click selects the opening (and the part it belongs to).
                    let target = self.click_target(id, false);
                    self.sel = vec![target];
                    self.open_sel = Some((id, idx));
                    self.dirty = true;
                    Drag::None
                } else if self.dragged(start, mouse) {
                    // Held by where it was pressed, not by where the mouse already is.
                    let (ro, rd) = self.cam.ray(v.ndc(start), v.aspect);
                    self.begin_carry(id, idx, ro, rd).unwrap_or(Drag::None)
                } else {
                    Drag::OpenPress { start, id, idx }
                }
            }
            Drag::Opening { before, from, name, neg, door, off, tilted, solid } => {
                let mut spot = None;
                let plain = layout::is_opening(&neg);
                if let Some(h) = if over { self.pick(ro, rd, false) } else { None } {
                    if let Some(target) = self.scene.part(h.id).filter(|t| !t.negative) {
                        let aligned = inp.align || tilted;
                        let n = if aligned { h.normal } else { axis_snap(h.normal) };
                        if !plain {
                            // Any other cut keeps its turn and its depth and slides along the face.
                            spot = Some((h.id, self.slid(&neg, &h.point, h.normal, off, step)));
                        } else if let Some((u, v, _)) = layout::opening_axes(target, n, aligned) {
                            // Same face the opening tool would cut, shifted by where the opening was grabbed.
                            let point = h.point + u * off.x + v * off.y;
                            let size = (neg.size.x, if door { neg.size.y - 0.1 } else { neg.size.y });
                            // A door takes a clear pull to leave the floor and become a window.
                            let near = if door { 2.0 } else { layout::NEAR_FOOT };
                            let open = neg.open.unwrap_or_default();
                            spot = layout::door_or_window(target, point, n, size, size, open, step, aligned, near).map(|(o, _)| (h.id, o));
                        }
                    }
                }
                if inp.p_down {
                    if let Some((id, o)) = spot {
                        self.measure = self.opening_measure(id, &o);
                        self.show_opening(id, o, &solid);
                        if !plain {
                            self.live_only = None;
                        }
                    }
                    Drag::Opening { before, from, name, neg, door, off, tilted, solid }
                } else {
                    // Dropped: put it into the new spot, or everything back.
                    let placed = spot.map_or(false, |(tid, o)| {
                        // A cut that is no longer in the part under the mouse goes to the one it is in.
                        let tid = if self.scene.part(tid).map_or(false, |p| boxes_overlap(p, &o)) { tid } else { from };
                        self.set_down(tid, &name, o, &solid, now).is_ok()
                    });
                    if placed {
                        self.scene_changed_from(before);
                    } else {
                        self.scene = before;
                        self.dirty = true;
                        self.say(
                            tr!("Drop it on a wall, floor or ceiling to move it there.", "Solte sobre uma parede, piso ou teto para mover."),
                            false,
                            now,
                        );
                    }
                    Drag::None
                }
            }
            Drag::OpenSize(mut d) => {
                d.moved |= d.press.distance(mouse) > self.cfg.drag_px * 0.5;
                if !d.moved {
                    if inp.p_down {
                        self.show_opening(d.id, d.neg.clone(), &d.solid);
                        self.drag = Drag::OpenSize(d);
                    } else {
                        // Only a click on the handle.
                        self.unsize(*d);
                    }
                    return true;
                }
                let n = self.sized(&mut d, v, mouse, ro, rd, step, inp.mods.shift);
                if inp.p_down {
                    self.show_opening(d.id, n, &d.solid);
                    Drag::OpenSize(d)
                } else {
                    let d = *d;
                    match self.set_down(d.id, &d.name, n, &d.solid, now) {
                        Ok(()) => self.scene_changed_from(d.before),
                        Err(e) => {
                            self.unsize(d);
                            self.say(e, true, now);
                        }
                    }
                    Drag::None
                }
            }
            other => other,
        };
        true
    }

    /// Distance from a cut to both ends of its wall.
    pub fn opening_measure(&self, id: Id, neg: &Part) -> Option<String> {
        let wall = self.scene.part(id)?;
        let dir = crate::walls::wall_line(wall)?.dir();
        // Up to the ends one can see, corners included.
        let along = |p: &Part| p.axes().iter().zip(p.size.to_array()).map(|(a, s)| a.dot(dir).abs() * s * 0.5).sum::<f32>();
        let (x, room) = ((neg.pos - wall.pos).dot(dir), along(wall) - along(neg));
        Some(format!("← {:.2}   {:.2} →", room + x, room - x))
    }

    /// A cut of any shape moved along the face under the mouse.
    fn slid(&self, neg: &Part, point: &Vec3, n: Vec3, off: Vec2, step: f32) -> Part {
        let pl = layout::Plane::new(*point, axis_snap(n));
        let goal = *point + pl.u * off.x + pl.v * off.y;
        let d = goal - neg.pos;
        let mut out = neg.clone();
        out.pos += pl.u * snap::grid(d.dot(pl.u), step) + pl.v * snap::grid(d.dot(pl.v), step);
        out
    }

    /// Lifts a cut out of its part so it can be carried somewhere else.
    fn begin_carry(&mut self, id: Id, idx: usize, ro: Vec3, rd: Vec3) -> Option<Drag> {
        let before = self.scene.clone();
        let wall = self.scene.part(id)?.clone();
        let (name, neg) = self.take_opening(id, idx)?;
        self.open_sel = None;
        self.dirty = true;
        if !layout::is_opening(&neg) {
            // Held by the face of the part, now closed, that is under the mouse.
            let h = self.scene.part(id)?.ray(ro, rd).map(|(t, n)| (ro + rd * t, n));
            let off = h.map_or(Vec2::ZERO, |(p, n)| {
                let pl = layout::Plane::new(p, axis_snap(n));
                Vec2::new((neg.pos - p).dot(pl.u), (neg.pos - p).dot(pl.v))
            });
            return Some(Drag::Opening { before, from: id, name, neg, door: false, off, tilted: false, solid: None });
        }
        // A door reaches below the foot of its wall; a window floats.
        let door = layout::opening_sill(&neg, &wall).map_or(false, |s| s < -0.05);
        let off = Self::held_by(&neg, ro, rd);
        let tilted = layout::opening_tilted(&neg);
        Some(Drag::Opening { before, from: id, name, neg, door, off, tilted, solid: None })
    }

    /// Where the mouse holds an opening, on its middle plane seen from the camera's side.
    fn held_by(neg: &Part, ro: Vec3, rd: Vec3) -> Vec2 {
        let [x, y, z] = neg.axes();
        let (facing, across) = if z.dot(rd) < 0.0 { (z, x) } else { (-z, -x) };
        let den = rd.dot(facing);
        let grab = if den.abs() > 1e-5 { ro + rd * ((neg.pos - ro).dot(facing) / den) } else { neg.pos };
        Vec2::new((neg.pos - grab).dot(across), (neg.pos - grab).dot(y))
    }

    /// Lifts the selected solid door out of its wall, to slide it along.
    pub fn carry_door(&mut self, ro: Vec3, rd: Vec3) -> Option<Drag> {
        let (id, m, d, wall) = self.door_selected()?;
        let wall = wall?;
        let neg = doors::to_hole(&d, &m.at, self.scene.part(wall)?, None);
        let before = self.scene.clone();
        let tree = self.scene.to_tree(id);
        self.scene.remove(id);
        self.sel.clear();
        self.dirty = true;
        let door = layout::opening_sill(&neg, self.scene.part(wall)?).map_or(false, |s| s < -0.05);
        let (off, tilted) = (Self::held_by(&neg, ro, rd), layout::opening_tilted(&neg));
        Some(Drag::Opening { before, from: wall, name: tree.name.clone(), neg, door, off, tilted, solid: Some(tree) })
    }

    fn begin_resize(&mut self, grip: Grip, press: Pos2, ro: Vec3, rd: Vec3) -> Option<Drag> {
        let (id, neg, idx) = self.held_opening()?;
        let before = self.scene.clone();
        let sel = (self.sel.clone(), self.open_sel);
        let (name, mut neg, solid) = match idx {
            Some(idx) => self.take_opening(id, idx).map(|(name, neg)| (name, neg, None))?,
            None => {
                let door = self.door_selected()?.0;
                let tree = self.scene.to_tree(door);
                self.scene.remove(door);
                self.sel.clear();
                (tree.name.clone(), neg, Some(tree))
            }
        };
        self.dirty = true;
        let mut grip = grip;
        let t0 = line_param(ro, rd, grip.at, neg.axes()[grip.axis] * grip.side);
        if grip.tip.is_some() && solid.is_none() {
            if !layout::is_opening(&neg) {
                // Whatever is beyond the wall does not count.
                let n = neg.axes()[grip.axis] * grip.side;
                let end = neg.pos.dot(n) + neg.size[grip.axis] * 0.5;
                let over = (end - grip.at.dot(n)).max(0.0);
                neg.size[grip.axis] -= over;
                neg.pos -= n * (over * 0.5);
            } else if grip.side < 0.0 {
                // Open on both sides, it closes on the one that is not seen.
                neg.rot = (neg.rot * glam::Quat::from_rotation_y(std::f32::consts::PI)).normalize();
                grip.side = 1.0;
            }
        }
        Some(Drag::OpenSize(Box::new(SizeDrag { before, sel, id, name, neg, grip, shown: grip, t0, press, moved: false, solid })))
    }

    /// Nothing came of pulling that handle: everything as it was.
    pub fn unsize(&mut self, d: SizeDrag) {
        self.scene = d.before;
        (self.sel, self.open_sel) = d.sel;
        self.dirty = true;
    }

    /// The cut as the handle that is being pulled leaves it.
    fn sized(&mut self, d: &mut SizeDrag, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3, step: f32, both: bool) -> Part {
        let g = d.grip;
        let dir = d.neg.axes()[g.axis] * g.side;
        let mut raw = line_param(ro, rd, g.at, dir) - d.t0;
        let plain = layout::is_opening(&d.neg);
        if g.on_screen(v).map_or(false, |s| s.1.len() > 1) {
            // Looking along the arrow: up is deeper, or thicker.
            let up = (d.press.y - mouse.y) * self.cam.world_per_px(g.at, v.rect.height());
            raw = if plain && d.solid.is_none() { -up } else { up };
        }
        let mut n = d.neg.clone();
        let thick = self.scene.part(d.id).map_or(1.0, |w| layout::reach(w, dir) * 2.0);
        d.shown = g;
        if let (Some(_), Some(tree)) = (g.tip, d.solid.as_mut()) {
            // How thick the frame is.
            let Some(Recipe::Door(door)) = tree.recipe.as_deref().cloned() else { return n };
            // Its own `d` stays as it was; `thick` is what changes.
            let was = door.d;
            let even = if thick <= doors::THIN { 2.0 } else { 1.0 };
            let new = snap::grid(was + raw * even, if step > 0.0 { 0.1 } else { 0.0 }).clamp(0.1, 100.0);
            tree.recipe = Some(Rc::new(Recipe::Door(Door { thick: Some(new), ..door })));
            let go = dir * ((new - was) / even);
            d.shown = Grip { at: g.at + go, tip: g.tip.map(|t| t + go), ..g };
            self.measure = Some(trf!("Thickness {new:.2}", "Espessura {new:.2}"));
            return n;
        }
        if g.tip.is_some() && plain {
            let fine = depth_step(step, thick);
            let was = d.neg.open.and_then(|o| o.deep).map_or(thick, |x| x.min(thick));
            let deep = snap::grid(was - raw, fine).clamp(if fine > 0.0 { fine } else { 0.05 }, thick);
            let through = deep > thick - 0.02;
            n.open = Some(doors::Open { deep: (!through).then_some(deep), ..n.open.unwrap_or_default() });
            if let Some(w) = self.scene.part(d.id) {
                layout::set_depth(&mut n, w);
            }
            let go = dir * (was - deep);
            d.shown = Grip { at: g.at + go, tip: g.tip.map(|t| t + go), ..g };
            self.measure = Some(if through { tr!("Goes through", "Atravessa").to_string() } else { trf!("Depth {deep:.2}", "Profundidade {deep:.2}") });
            return n;
        }
        let was = d.neg.size[g.axis];
        let step = if g.tip.is_some() { depth_step(step, thick) } else { step };
        let mut size = (was + snap::grid(raw, step)).max(if step > 0.0 { step.min(was) } else { 0.1 });
        if g.tip.is_some() && size > thick - 0.02 && was <= thick + 0.02 {
            // All the way, and a little more so nothing is left of the wall.
            size += 0.2;
        }
        let grown = size - was;
        // Shift grows both sides at once.
        n.size[g.axis] = if both { size + grown } else { size }.max(0.1);
        if !both {
            n.pos += dir * (grown * 0.5);
        }
        doors::shape(&mut n);
        let go = dir * grown;
        d.shown = Grip { at: g.at + go, tip: g.tip.map(|t| t + go), ..g };
        self.measure = Some(if g.tip.is_some() { trf!("Depth {size:.2}", "Profundidade {size:.2}") } else { format!("{:.2} × {:.2}", n.size.x, n.size.y) });
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    #[test]
    fn the_live_cut_is_the_same_as_the_final_one() {
        let mut wall = Part::block(Vec3::new(3.0, 5.0, 1.0), Vec3::new(20.0, 10.0, 1.0), [90; 3]);
        wall.rot = Quat::from_rotation_y(0.6);
        let mut neg = Part::block(wall.pos + wall.axes()[0] * 2.0, Vec3::new(4.0, 6.0, 3.0), layout::OPENING_COLOR);
        neg.rot = wall.rot;
        neg.negative = true;
        let live = bitten(&wall, &[&neg]).unwrap();
        let done = merge_trees(&[Tree::part("a", wall), Tree::part("b", neg)]).unwrap();
        assert!((live.pos - done.pos).length() < 1e-3 && (live.size - done.size).length() < 1e-3, "{} {}", live.pos, done.pos);
        assert_eq!(live.shape.mesh().faces.len(), done.shape.mesh().faces.len());
    }
}
