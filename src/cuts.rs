//! Everything that takes matter away: doors, windows and holes, negative
//! parts, the Subtract mode, and the cut shown live while any of them moves.
//!
//! A cut is a negative part kept among the sources of the part it goes
//! through, so it can always be picked again, moved, resized, taken out or
//! turned back into a solid part.

use crate::app::{merge_trees, App};
use crate::audio::Sfx;
use crate::csg;
use crate::layout;
use crate::scene::*;
use crate::snap;
use crate::viewport::{axis_snap, line_param, Drag, In, Vp};
use eframe::egui::Pos2;
use glam::{Vec2, Vec3};
use std::collections::HashMap;
use std::rc::Rc;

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
    Some(Part { pos: p.pos + p.rot * c, size, shape: Shape::Mesh(Rc::new(mesh)), merged: None, wall: None, ..p.clone() })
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
                        p.color = part.color;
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
        if self.cut_with(ids, now) > 0 || ids.len() > 400 {
            return;
        }
        let parts: Vec<(Id, Part)> = ids.iter().filter_map(|id| self.scene.part(*id).map(|p| (*id, p.clone()))).collect();
        self.fx.settled(&parts, now);
    }

    /// Turns the selected parts into cuts, which bite at once into whatever
    /// they are in, or a selected cut back into a solid part.
    pub fn negate(&mut self, now: f64) {
        if let Some((id, idx, _)) = self.selected_opening() {
            self.push_undo();
            let color = self.scene.part(id).map_or(DEFAULT_COLOR, |p| p.color);
            if let Some((name, neg)) = self.take_opening(id, idx) {
                let color = if layout::is_opening(&neg) { color } else { neg.color };
                let parent = self.scene.node(id).parent;
                let at = self.scene.index_in_parent(id);
                let new = self.scene.add(parent, Some(at + 1), &name, Kind::Part(Part { negative: false, color, ..neg }));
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

    /// Where the four handles of a cut go: (axis, side, point), on the side of
    /// the wall that faces the camera.
    fn opening_handles(&self, id: Id, neg: &Part) -> Vec<(usize, f32, Vec3)> {
        let Some(wall) = self.scene.part(id) else { return Vec::new() };
        let axes = neg.axes();
        // Through the wall: the axis that sticks out of it the most.
        let through = (0..3).min_by(|a, b| {
            let over = |i: usize| {
                let reach: f32 = wall.axes().iter().zip(wall.size.to_array()).map(|(x, s)| x.dot(axes[i]).abs() * s * 0.5).sum();
                reach - neg.size[i] * 0.5
            };
            over(*a).total_cmp(&over(*b))
        });
        let Some(k) = through else { return Vec::new() };
        let eye = if self.cam.is_ortho() { -self.cam.forward() } else { self.cam.pos - neg.pos };
        let reach: f32 = wall.axes().iter().zip(wall.size.to_array()).map(|(x, s)| x.dot(axes[k]).abs() * s * 0.5).sum();
        let out = axes[k] * axes[k].dot(eye).signum() * reach.min(neg.size[k] * 0.5);
        // The middle of the wall there, not of the hole.
        let mid = neg.pos + axes[k] * (wall.pos - neg.pos).dot(axes[k]) + out;
        (0..3).filter(|i| *i != k).flat_map(|i| [1.0, -1.0].map(|s| (i, s, mid + axes[i] * (s * neg.size[i] * 0.5)))).collect()
    }

    /// The handles to draw, and which one is under the mouse.
    pub fn opening_balls(&self, v: &Vp, mouse: Pos2) -> (Vec<Vec3>, Option<usize>) {
        if !matches!(self.drag, Drag::None) || self.modal.is_some() || self.edit.is_some() {
            return (Vec::new(), None);
        }
        let Some((id, _, neg)) = self.selected_opening() else { return (Vec::new(), None) };
        let all: Vec<Vec3> = self.opening_handles(id, &neg).into_iter().map(|h| h.2).collect();
        let hot = all.iter().position(|p| v.project(*p).map_or(false, |s| s.distance(mouse) < 11.0));
        (all, hot)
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
                if let (_, Some(i)) = self.opening_balls(v, mouse) {
                    self.hover = None;
                    if inp.p_pressed {
                        if let Some(d) = self.begin_resize(i, ro, rd) {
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
            Drag::OpenPress { .. } | Drag::Opening { .. } | Drag::OpenSize { .. } => {}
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
                } else if (mouse - start).length() > 4.0 {
                    // Held by where it was pressed, not by where the mouse already is.
                    let (ro, rd) = self.cam.ray(v.ndc(start), v.aspect);
                    self.begin_carry(id, idx, ro, rd).unwrap_or(Drag::None)
                } else {
                    Drag::OpenPress { start, id, idx }
                }
            }
            Drag::Opening { before, from, name, neg, door, off, tilted } => {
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
                            let (height, sill) = if door { (neg.size.y - 0.1, None) } else { (neg.size.y, Some(None)) };
                            spot = layout::opening(target, point, n, neg.size.x, height, sill, step, aligned).map(|o| (h.id, o));
                        }
                    }
                }
                if inp.p_down {
                    if let Some((id, o)) = &spot {
                        self.measure = self.opening_measure(*id, o);
                        self.live_only = plain.then_some(*id);
                        self.preview.push(o.clone());
                    }
                    Drag::Opening { before, from, name, neg, door, off, tilted }
                } else {
                    // Dropped: cut it into the new spot, or put everything back.
                    let placed = spot.and_then(|(tid, o)| {
                        // A cut that is no longer in the part under the mouse goes to the one it is in.
                        let tid = if self.scene.part(tid).map_or(false, |p| boxes_overlap(p, &o)) { tid } else { from };
                        self.add_opening(tid, &name, o).ok().map(|idx| (tid, idx))
                    });
                    match placed {
                        Some((tid, idx)) => {
                            if let Some(p) = self.openings(tid).into_iter().find(|(i, _)| *i == idx).map(|(_, p)| p) {
                                self.opening_cut(tid, &p, now);
                            }
                            self.scene_changed_from(before);
                            let target = self.click_target(tid, false);
                            self.sel = vec![target];
                            self.open_sel = Some((tid, idx));
                        }
                        None => {
                            self.scene = before;
                            self.dirty = true;
                            self.say(
                                tr!("Drop the opening on a wall, floor or ceiling to move it there.", "Solte a abertura sobre uma parede, piso ou teto para movê-la."),
                                false,
                                now,
                            );
                        }
                    }
                    Drag::None
                }
            }
            Drag::OpenSize { before, id, name, neg, axis, side, at, t0 } => {
                let dir = neg.axes()[axis] * side;
                let raw = line_param(ro, rd, at, dir) - t0;
                let size = (neg.size[axis] + snap::grid(raw, step)).max(if step > 0.0 { step.min(neg.size[axis]) } else { 0.1 });
                let grown = size - neg.size[axis];
                let mut n = neg.clone();
                // Shift grows both sides at once.
                n.size[axis] = if inp.mods.shift { size + grown } else { size }.max(0.1);
                if !inp.mods.shift {
                    n.pos += dir * (grown * 0.5);
                }
                self.measure = Some(format!("{:.2} × {:.2}", n.size.x, n.size.y));
                if inp.p_down {
                    self.live_only = Some(id);
                    self.preview.push(n);
                    Drag::OpenSize { before, id, name, neg, axis, side, at, t0 }
                } else {
                    match self.add_opening(id, &name, n.clone()) {
                        Ok(idx) => {
                            self.opening_cut(id, &n, now);
                            self.scene_changed_from(before);
                            self.open_sel = Some((id, idx));
                        }
                        Err(e) => {
                            self.scene = before;
                            self.dirty = true;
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
            return Some(Drag::Opening { before, from: id, name, neg, door: false, off, tilted: false });
        }
        // A door reaches below the foot of its wall; a window floats.
        let door = layout::opening_sill(&neg, &wall).map_or(false, |s| s < -0.05);
        // Where the mouse holds the opening, on its middle plane seen from the camera's side.
        let [x, y, z] = neg.axes();
        let (facing, across) = if z.dot(rd) < 0.0 { (z, x) } else { (-z, -x) };
        let den = rd.dot(facing);
        let grab = if den.abs() > 1e-5 { ro + rd * ((neg.pos - ro).dot(facing) / den) } else { neg.pos };
        let off = Vec2::new((neg.pos - grab).dot(across), (neg.pos - grab).dot(y));
        let tilted = layout::opening_tilted(&neg);
        Some(Drag::Opening { before, from: id, name, neg, door, off, tilted })
    }

    fn begin_resize(&mut self, handle: usize, ro: Vec3, rd: Vec3) -> Option<Drag> {
        let (id, idx, neg) = self.selected_opening()?;
        let (axis, side, at) = *self.opening_handles(id, &neg).get(handle)?;
        let before = self.scene.clone();
        let (name, neg) = self.take_opening(id, idx)?;
        self.dirty = true;
        let t0 = line_param(ro, rd, at, neg.axes()[axis] * side);
        Some(Drag::OpenSize { before, id, name, neg, axis, side, at, t0 })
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
