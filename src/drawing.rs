//! Drawing pieces into the scene: where the point under the mouse lands, the
//! base and then the height of a block, stairs that arrive exactly at a
//! platform, walls point by point, holes and presets; and the ends of a wall,
//! which can be pulled around afterwards.
//!
//! How it feels to build follows Pentagon Builder by Deimox.

use crate::app::{App, Tool};
use crate::audio::Sfx;
use crate::layout::{self, Align, Params, Plane};
use crate::scene::*;
use crate::snap::{self, Mark, Targets};
use crate::viewport::{axis_snap, line_param, place, Drag, Hit, In, Vp};
use crate::walls::{self, WallStyle};
use eframe::egui::Pos2;
use glam::Vec3;
use std::f32::consts::PI;
use std::rc::Rc;

/// Another wall that ends at the same point: it and the direction it goes
/// from there.
struct End {
    id: Id,
    is_b: bool,
    away: Vec3,
}

/// Is there any part of `b` over this point, seen from above?
fn over(b: (Vec3, Vec3), p: Vec3) -> bool {
    p.x > b.0.x && p.x < b.1.x && p.z > b.0.z && p.z < b.1.z
}

/// Stairs from `a` that reach into a platform stop at the side they climb to.
fn stop_at_ledge(a: Vec3, b: Vec3, ledge: (Vec3, Vec3)) -> Vec3 {
    if over(ledge, a) {
        return b;
    }
    let d = b - a;
    let i = if d.x.abs() >= d.z.abs() { 0 } else { 2 };
    let side = if d[i] > 0.0 { ledge.0[i] } else { ledge.1[i] };
    // Only when that side is on the way.
    let mut out = b;
    if (side - a[i]) * d[i] > 0.0 && (side - a[i]).abs() <= d[i].abs() + 0.31 {
        out[i] = side;
    }
    out
}

/// A block on a rectangle, `h` tall. A negative height goes the other way,
/// into the surface. `cut`: how thick what it is drawn on is, to cut it.
pub fn block(a: Vec3, b: Vec3, y: f32, plane: Option<&Plane>, h: f32, cut: Option<f32>, p: &Params) -> Option<Tree> {
    let (mut from, mut to) = (h.min(0.0), h.max(0.0));
    if let Some(thick) = cut {
        // A little past both faces, so no skin is left over them.
        if h < 0.0 {
            to += 0.1;
        }
        if thick > 0.0 && -from > thick - 0.01 {
            from = -thick - 0.1;
        }
    }
    let q = Params { height: to - from, ..p.clone() };
    let mut t = match plane {
        Some(pl) => layout::block_on(pl, a + pl.n * from, b + pl.n * from, &q)?,
        None => layout::block(a, b, y + from, &q)?,
    };
    if cut.is_some() {
        t.each_part_mut(&mut |p| p.negative = true);
        t.name = tr!("Cut", "Recorte").into();
    }
    Some(t)
}

impl App {
    // ---- what to line up with ------------------------------------------------

    fn make_targets(&self, all: bool) -> Rc<Targets> {
        let mut t = Targets::default();
        for f in self.flat.iter().filter(|f| f.pickable && (all || !f.selected)) {
            if let Some(p) = self.scene.part(f.id).filter(|p| !p.negative) {
                t.add(p);
            }
        }
        Rc::new(t)
    }

    /// The parts around the selection.
    pub fn targets(&mut self) -> Rc<Targets> {
        if self.near.is_none() {
            self.near = Some(self.make_targets(false));
        }
        self.near.clone().unwrap()
    }

    /// Every part, for what is being drawn.
    pub fn targets_all(&mut self) -> Rc<Targets> {
        if self.near_all.is_none() {
            self.near_all = Some(self.make_targets(true));
        }
        self.near_all.clone().unwrap()
    }

    // ---- the point under the mouse ---------------------------------------------

    /// Where the drawing is on the face `plane` or on the level `y`: snapped
    /// to the grid, lined up with the parts around, and stopped by the side of
    /// whatever stands there. Returns it as it is and snapped.
    fn draw_point(&mut self, inp: &In, v: &Vp, hit: Option<&Hit>, ro: Vec3, rd: Vec3, framed: bool, plane: Option<&Plane>, y: f32, step: f32) -> Option<(Vec3, Vec3)> {
        let climbs = matches!(self.tool, Tool::Stairs | Tool::Ramp);
        let mut fixed = [false; 3];
        let (raw, mut p) = match plane {
            Some(pl) => (pl.point(ro, rd, |x| x)?, pl.point(ro, rd, |x| snap::grid(x, step))?),
            None => {
                let side = hit.filter(|h| !framed && !self.cam.is_ortho() && h.point.y > y - 0.01 && (h.normal.y.abs() < 0.1 || climbs && h.normal.y > 0.9 && h.point.y > y + 0.3));
                let raw = match side {
                    Some(h) => {
                        let n = axis_snap(h.normal);
                        fixed = std::array::from_fn(|i| n[i].abs() > 0.999 && i != 1);
                        Vec3::new(h.point.x, y, h.point.z)
                    }
                    None if rd.y.abs() > 1e-5 && (y - ro.y) / rd.y > 0.0 => ro + rd * ((y - ro.y) / rd.y),
                    None => return None,
                };
                let grid = |i: usize| if fixed[i] { raw[i] } else { snap::grid(raw[i], step) };
                (raw, Vec3::new(grid(0), y, grid(2)))
            }
        };
        if self.cfg.guides && !inp.mods.alt && !framed {
            let n = plane.map_or(Vec3::Y, |p| p.n);
            if n.abs().max_element() > 0.999 {
                let free = std::array::from_fn(|i| n[i].abs() < 0.5 && !fixed[i]);
                let tol = self.pull(raw, v, step);
                let (d, hit, guides) = self.targets_all().align(raw, raw, free, tol);
                for i in 0..3 {
                    if hit[i] {
                        p[i] = raw[i] + d[i];
                    }
                }
                self.guides = guides;
            }
        }
        Some((raw, p))
    }

    // ---- drawing -----------------------------------------------------------

    /// Adds what was just drawn. `up` points away from the surface it was
    /// drawn on. Parts that cut do it right away.
    pub fn create_tree(&mut self, t: &Tree, up: Vec3, now: f64) -> Id {
        self.push_undo();
        let parent = self.insert_parent();
        let id = self.scene.insert_tree(parent, None, t);
        self.set_sel(vec![id]);
        self.touch();
        let mut ids = Vec::new();
        self.scene.parts_under(id, &mut ids);
        if self.cut_with(&ids, now) == 0 {
            self.piece_placed(id, up, now);
        }
        id
    }

    /// In Subtract mode everything that is drawn takes matter away.
    fn as_cut(&self, mut t: Tree) -> Tree {
        if self.cfg.cut_mode {
            t.each_part_mut(&mut |p| p.negative = true);
        }
        t
    }

    fn show(&mut self, t: &Tree) {
        t.each_part(&mut |p| self.preview.push(p.clone()));
    }

    pub fn layout_input(&mut self, inp: &In, over: bool, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3, now: f64) {
        self.hover = None;
        let hit = if over { self.pick(ro, rd, false) } else { None };
        // Ctrl may be the key that pulls the height; then it does not touch the grid.
        let busy = !matches!(self.drag, Drag::None) || self.wall_from.is_some();
        let invert = inp.mods.command && !(busy && self.lift_down(inp.mods));
        let step = self.grid_step(invert);
        match self.tool {
            Tool::Door | Tool::Window => return self.opening_tool(inp, hit, step, now),
            Tool::Hole => return self.hole_tool(inp, over, v, hit, ro, rd, step, now),
            Tool::Stamp => return self.stamp_tool(inp, over, v, hit, ro, rd, step, now),
            _ => {}
        }
        if matches!(self.drag, Drag::Pull { .. }) {
            return self.pull_input(inp, over, v, mouse, ro, rd, step, now);
        }
        let tool = self.tool;

        // Align key: the frame of the face under the mouse, so the new piece follows that part.
        let hover_frame = match &hit {
            Some(h) if inp.align => self.scene.part(h.id).map(|p| (h.id, Align::on_face(p, h.point, h.normal))),
            _ => None,
        };
        // A drawing that started in a frame stays in it; otherwise the align key picks one.
        let frame = match (&self.drag, self.wall_from) {
            (Drag::Draw { frame, .. }, _) => *frame,
            (_, Some((_, _, frame))) if tool == Tool::Wall => frame,
            _ => {
                if let Some((id, _)) = &hover_frame {
                    self.hover = Some(*id);
                }
                hover_frame.map(|(_, f)| f)
            }
        };
        self.cursor_frame = frame;
        let frame_up = frame.map_or(Vec3::Y, |f| f.rot * Vec3::Y);
        // In a frame everything below happens in its own space: the face is the ground there.
        let (ro, rd) = frame.map_or((ro, rd), |f| (f.local(ro), f.local_dir(rd)));
        // The block can be drawn on any face: walls, ceilings and ramps.
        let face = match (&self.drag, &hit) {
            _ if frame.is_some() => None,
            (Drag::Draw { plane, .. }, _) => *plane,
            (_, Some(h)) if tool == Tool::Block && !self.cam.is_ortho() && axis_snap(h.normal).y < 0.9 => Some(Plane::new(h.point, axis_snap(h.normal))),
            _ => None,
        };
        // Drawing plane: the configured level or, in the 3D view, the top of the part under the mouse.
        let y = match (&self.drag, self.wall_from) {
            _ if frame.is_some() => 0.0,
            (Drag::Draw { y, .. }, _) => *y,
            (_, Some((_, y, _))) if tool == Tool::Wall => y,
            _ => match &hit {
                Some(h) if !self.cam.is_ortho() && h.normal.y > 0.9 => h.point.y,
                _ => self.params.base_y,
            },
        };
        let drawing = matches!(self.drag, Drag::Draw { .. });
        if !over && !drawing {
            return;
        }
        let Some((raw, mut pt)) = self.draw_point(inp, v, hit.as_ref(), ro, rd, frame.is_some(), face.as_ref(), y, step) else { return };

        // Height key: locks the base where it is and the mouse then pulls the height.
        let can_lift = drawing || (tool == Tool::Wall && self.wall_from.is_some());
        let mut lifted = false;
        if can_lift && self.lift_down(inp.mods) {
            let axis = face.map_or(Vec3::Y, |f| f.n);
            let cur = *self.height_of(tool);
            let (anchor, raw) = self.lift.unwrap_or((pt, cur));
            let raw = if rd.dot(axis).abs() < 0.97 {
                line_param(ro, rd, anchor, axis)
            } else {
                // Looking straight down the axis (floor plan): vertical mouse movement counts as height.
                raw - inp.delta.y * self.cam.world_per_px(frame.map_or(anchor, |f| f.world(anchor)), v.rect.height())
            };
            self.lift = Some((anchor, raw));
            pt = anchor;
            *self.height_of(tool) = snap::grid(raw, step).max(if step > 0.0 { step } else { 0.1 });
            self.guides.clear();
            (lifted, self.lifted) = (true, true);
        } else {
            self.lift = None;
        }
        let world = |p: Vec3| frame.map_or(p, |f| f.world(p));
        self.cursor_pt = Some(world(pt));
        let height = *self.height_of(tool);
        let lift_note = if lifted { trf!(" · height {:.2}", " · altura {:.2}", height) } else { String::new() };

        if tool == Tool::Wall {
            return self.wall_tool(inp, over, v, raw, pt, y, frame, lifted, lift_note, step, now);
        }
        if inp.p_pressed && over && matches!(self.drag, Drag::None) {
            self.lifted = false;
            self.drag = Drag::Draw { start: pt, y, plane: face, frame, on: hit.as_ref().map(|h| h.id) };
        }
        let Drag::Draw { start, y, plane, on, .. } = self.drag else { return };

        // Stairs and ramps end at the side of the platform they reach, as tall as it.
        let mut rise = None;
        if matches!(tool, Tool::Stairs | Tool::Ramp) && frame.is_none() && !inp.mods.alt {
            if let Some(l) = self.targets_all().ledge(pt, y).filter(|l| !self::over(*l, start)) {
                pt = stop_at_ledge(start, pt, l);
                self.cursor_pt = Some(pt);
                if !lifted {
                    rise = Some(l.1.y - y);
                }
            }
        }
        let thick = on.and_then(|id| self.scene.part(id)).map(|p| p.axes().iter().zip(p.size.to_array()).map(|(a, s)| a.dot(plane.map_or(frame_up, |p| p.n)).abs() * s).sum::<f32>());
        let h = match (tool, thick) {
            // A cut starts out going all the way through.
            (Tool::Block, Some(t)) if self.cfg.cut_mode => -t,
            _ => rise.unwrap_or(height),
        };
        let tree = self.piece_tree(tool, start, pt, y, plane.as_ref(), h, thick).map(|t| place(t, &frame));
        let d = pt - start;
        let (a, b) = match &plane {
            Some(pl) => (d.dot(pl.u).abs(), d.dot(pl.v).abs()),
            None => (d.x.abs(), d.z.abs()),
        };
        self.measure = Some(match rise {
            Some(r) => trf!("{a:.2} × {b:.2} · reaches {r:.2}", "{a:.2} × {b:.2} · chega em {r:.2}"),
            None => format!("{a:.2} × {b:.2}{lift_note}"),
        });
        if inp.p_down {
            if let Some(t) = &tree {
                self.show(t);
            }
            return;
        }
        self.drag = Drag::None;
        self.lift = None;
        // The height key already gave it its height.
        let pulled = std::mem::take(&mut self.lifted);
        let Some(t) = tree else { return };
        if self.cfg.pull_height && !pulled && !self.cam.is_ortho() && matches!(tool, Tool::Block | Tool::Stairs | Tool::Ramp) {
            // The base is done: now the mouse says how tall it is.
            self.drag = Drag::Pull { start, end: pt, y, plane, frame, thick, h0: h, t0: None, wheel: 0.0 };
            self.show(&t);
            self.sound(Sfx::Snap, 1.0);
            return;
        }
        let id = self.create_tree(&t, plane.as_ref().map_or(frame_up, |pl| pl.n), now);
        self.expanded.remove(&id);
    }

    /// The height each tool draws with.
    fn height_of(&mut self, tool: Tool) -> &mut f32 {
        match tool {
            Tool::Floor => &mut self.params.floor,
            Tool::Block => &mut self.params.block_h,
            _ => &mut self.params.height,
        }
    }

    /// What the tool makes between two points. `thick`: of the part it is drawn on.
    fn piece_tree(&self, tool: Tool, a: Vec3, b: Vec3, y: f32, plane: Option<&Plane>, h: f32, thick: Option<f32>) -> Option<Tree> {
        let p = Params { height: h, ..self.params.clone() };
        if tool == Tool::Block {
            // Pushed into a part, a block cuts it.
            let cut = if self.cfg.cut_mode { Some(thick.unwrap_or(0.0)) } else { thick.filter(|_| h < 0.0) };
            return block(a, b, y, plane, h, cut, &p);
        }
        match tool {
            Tool::Room => layout::room(a, b, y, &p),
            Tool::Floor => layout::floor(a, b, y, &p),
            Tool::Stairs => layout::stairs(a, b, y, &p),
            Tool::Ramp => layout::ramp(a, b, y, &p),
            _ => None,
        }
        .map(|t| self.as_cut(t))
    }

    /// The base is drawn and the mouse pulls the height, until a click.
    fn pull_input(&mut self, inp: &In, over: bool, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3, step: f32, now: f64) {
        let Drag::Pull { start, end, y, plane, frame, thick, h0: shown, t0, wheel } = &mut self.drag else { return };
        let (start, end, y, plane, frame, thick) = (*start, *end, *y, *plane, *frame, *thick);
        self.cursor_frame = frame;
        let axis = plane.map_or(Vec3::Y, |p| p.n);
        let (lro, lrd) = frame.map_or((ro, rd), |f| (f.local(ro), f.local_dir(rd)));
        let world_end = frame.map_or(end, |f| f.world(end));
        let t = if lrd.dot(axis).abs() < 0.97 { line_param(lro, lrd, end, axis) } else { -mouse.y * self.cam.world_per_px(world_end, v.rect.height()) };
        let first = *t0.get_or_insert(t);
        // The proposed height stays until the mouse asks for another; from there
        // on the top follows it. The wheel takes over from the mouse.
        let moved = first.is_nan() || (t - first).abs() > step.max(0.2) * 0.5;
        if inp.raw_scroll != 0.0 {
            if *wheel == 0.0 && moved {
                *shown = snap::grid(t, step);
            }
            *wheel += inp.raw_scroll.signum() * if step > 0.0 { step } else { 0.25 };
            if *wheel == 0.0 {
                *wheel = 1e-5;
            }
        } else if moved && *wheel == 0.0 {
            *t0 = Some(f32::NAN);
        }
        let (raw, mut h) = if *wheel != 0.0 {
            (*shown + *wheel, snap::grid(*shown + *wheel, step))
        } else if moved {
            (t, snap::grid(t, step))
        } else {
            (*shown, *shown)
        };
        let into = self.tool == Tool::Block;
        if self.cfg.guides && !inp.mods.alt && frame.is_none() {
            if let Some(i) = (0..3).find(|i| axis[*i].abs() > 0.999) {
                let base = if i == 1 && plane.is_none() { y } else { end[i] };
                let tol = self.pull(world_end, v, step);
                let near = (start.min(end), start.max(end));
                if let Some((at, g)) = self.targets_all().align_at(i, base + axis[i] * raw, near, tol) {
                    let to = (at - base) * axis[i];
                    if to.abs() > 0.01 {
                        h = to;
                        self.guides = vec![g];
                    }
                }
            }
        }
        let least = if step > 0.0 { step } else { 0.1 };
        // It takes a clear push to go into the surface instead of out of it.
        if !into || h > -1.5 * least {
            h = h.max(least);
        }
        let d = end - start;
        let (a, b) = match &plane {
            Some(pl) => (d.dot(pl.u).abs(), d.dot(pl.v).abs()),
            None => (d.x.abs(), d.z.abs()),
        };
        let tree = self.piece_tree(self.tool, start, end, y, plane.as_ref(), h, thick).map(|t| place(t, &frame));
        let cuts = tree.as_ref().map_or(false, |t| matches!(&t.kind, Kind::Part(p) if p.negative));
        self.measure = Some(format!("{a:.2} × {b:.2} × {:.2}{}", h.abs(), if cuts { tr!(" · cut", " · recorte") } else { "" }));
        self.cursor_pt = None;
        let done = std::mem::take(&mut self.draw_ok) || (inp.p_pressed && over);
        let Some(t) = tree else {
            self.drag = Drag::None;
            return;
        };
        if !done {
            self.show(&t);
            return;
        }
        self.drag = Drag::None;
        if into && !cuts {
            // The next block starts as tall as this one.
            self.params.block_h = h.abs();
        }
        let up = plane.map_or_else(|| frame.map_or(Vec3::Y, |f| f.rot * Vec3::Y), |p| p.n);
        let id = self.create_tree(&t, up, now);
        self.expanded.remove(&id);
    }

    // ---- doors, windows and holes ----------------------------------------------

    fn opening_tool(&mut self, inp: &In, hit: Option<Hit>, step: f32, now: f64) {
        let Some(h) = hit else { return };
        let Some(part) = self.scene.part(h.id).filter(|p| !p.negative) else { return };
        let p = &self.params;
        let (w, hh, sill, name) = if self.tool == Tool::Door {
            (p.door_w, p.door_h, None, tr!("Door", "Porta"))
        } else {
            (p.win_w, p.win_h, Some(p.win_fixed.then_some(p.win_sill)), tr!("Window", "Janela"))
        };
        // With the align key the opening follows the part, however it was turned.
        let n = if inp.align { h.normal } else { axis_snap(h.normal) };
        let Some(neg) = layout::opening(part, h.point, n, w, hh, sill, step, inp.align) else { return };
        self.measure = self.opening_measure(h.id, &neg);
        if !inp.p_pressed {
            self.live_only = Some(h.id);
            self.preview.push(neg);
            return;
        }
        let before = self.scene.clone();
        match self.add_opening(h.id, name, neg.clone()) {
            Ok(idx) => {
                self.opening_cut(h.id, &neg, now);
                self.scene_changed_from(before);
                let target = self.click_target(h.id, false);
                self.set_sel(vec![target]);
                // The new opening starts selected, ready to be resized or removed.
                self.open_sel = Some((h.id, idx));
            }
            Err(e) => {
                self.scene = before;
                self.say(e, true, now);
            }
        }
    }

    /// A rectangle drawn on any face, cut through everything that is there.
    fn hole_tool(&mut self, inp: &In, over: bool, v: &Vp, hit: Option<Hit>, ro: Vec3, rd: Vec3, step: f32, now: f64) {
        let (plane, on, start) = match &self.drag {
            Drag::Draw { plane: Some(pl), on: Some(on), start, .. } => (*pl, *on, Some(*start)),
            _ => {
                let Some(h) = hit.filter(|h| self.scene.part(h.id).map_or(false, |p| !p.negative)) else { return };
                (Plane::new(h.point, axis_snap(h.normal)), h.id, None)
            }
        };
        let Some((_, pt)) = self.draw_point(inp, v, None, ro, rd, false, Some(&plane), 0.0, step) else { return };
        self.cursor_pt = Some(pt);
        let Some(start) = start else {
            if inp.p_pressed && over {
                self.drag = Drag::Draw { start: pt, y: 0.0, plane: Some(plane), frame: None, on: Some(on) };
            }
            return;
        };
        let d = pt - start;
        self.measure = Some(format!("{:.2} × {:.2}", d.dot(plane.u).abs(), d.dot(plane.v).abs()));
        let neg = self.scene.part(on).and_then(|p| walls::hole(p, &plane, start, pt));
        if inp.p_down {
            self.preview.extend(neg);
            return;
        }
        self.drag = Drag::None;
        if let Some(n) = neg {
            self.create_tree(&Tree::part(tr!("Hole", "Vão"), n), plane.n, now);
        }
    }

    // ---- presets -----------------------------------------------------------

    fn stamp_tool(&mut self, inp: &In, over: bool, v: &Vp, hit: Option<Hit>, ro: Vec3, rd: Vec3, step: f32, now: f64) {
        let frame = match &hit {
            Some(h) if inp.align => self.scene.part(h.id).map(|p| (h.id, Align::on_face(p, h.point, h.normal))),
            _ => None,
        };
        if let Some((id, f)) = &frame {
            self.hover = Some(*id);
            self.cursor_frame = Some(*f);
        }
        if self.preset_sel.map_or(true, |i| i >= self.presets.len()) {
            self.tool = Tool::Select;
            return;
        }
        if !over {
            return;
        }
        // Rests on the face under the mouse (ground, top, wall or ceiling); over empty space, on the drawing level.
        let (point, normal) = match (&frame, &hit) {
            (Some((_, f)), Some(h)) => {
                let p = f.local(h.point);
                (Vec3::new(p.x, 0.0, p.z), Vec3::Y)
            }
            (_, Some(h)) => (h.point, axis_snap(h.normal)),
            (_, None) => {
                let y = self.params.base_y;
                if rd.y.abs() < 1e-5 || (y - ro.y) / rd.y <= 0.0 {
                    return;
                }
                (ro + rd * ((y - ro.y) / rd.y), Vec3::Y)
            }
        };
        let place_at = |app: &App, step: f32| app.presets[app.preset_sel.unwrap()].place(app.stamp_seed, app.stamp_yaw, point, normal, step);
        let mut tree = place_at(self, step);
        if self.cfg.guides && !inp.mods.alt && frame.is_none() && normal.abs().max_element() > 0.999 {
            // Its sides line up with the parts around, instead of the grid.
            let loose = place_at(self, 0.0);
            if let (Some(a), Some(b)) = (tree_box(&loose), tree_box(&tree)) {
                let free = std::array::from_fn(|i| normal[i].abs() < 0.5);
                let tol = self.pull(point, v, step);
                let (d, on, guides) = self.targets_all().align(a.0, a.1, free, tol);
                let mut shift = Vec3::ZERO;
                for i in 0..3 {
                    if on[i] {
                        shift[i] = a.0[i] + d[i] - b.0[i];
                    }
                }
                tree.each_part_mut(&mut |p| p.pos += shift);
                self.guides = guides;
            }
        }
        if let Some((_, f)) = &frame {
            f.apply(&mut tree);
        }
        let tree = self.as_cut(tree);
        if inp.p_pressed {
            let up = frame.as_ref().map_or(normal, |(_, f)| f.rot * Vec3::Y);
            let id = self.create_tree(&tree, up, now);
            self.expanded.remove(&id);
            self.reroll_stamp();
        } else {
            self.show(&tree);
        }
    }

    // ---- walls -------------------------------------------------------------

    /// Point by point; the wall being drawn is shown until the next click.
    fn wall_tool(&mut self, inp: &In, over: bool, v: &Vp, raw: Vec3, mut pt: Vec3, y: f32, frame: Option<Align>, lifted: bool, note: String, step: f32, now: f64) {
        let from = self.wall_from.map(|w| w.0);
        let locked = inp.mods.shift && from.is_some() && !lifted;
        if locked {
            let a = from.unwrap();
            let d = raw - a;
            let ang = (d.z.atan2(d.x) / (PI / 4.0)).round() * (PI / 4.0);
            pt = a + Vec3::new(ang.cos(), 0.0, ang.sin()) * snap::grid(d.length(), step);
            self.guides.clear();
        } else if !lifted && !inp.mods.alt {
            // Ends and middle lines of other walls pull the point, the first one of this run too.
            let px = self.cam.world_per_px(frame.map_or(raw, |f| f.world(raw)), v.rect.height()) * 13.0;
            let tol = px.min(step.max(0.6) * 0.95);
            let own = self.wall_run.first().copied().filter(|p| self.wall_run.len() > 1 && p.distance(raw) < tol * 1.4).map(Mark::Vertex);
            let mark = own.or_else(|| if frame.is_none() { self.targets_all().wall_end(raw, tol) } else { None });
            if let Some(m) = mark.filter(|m| from.map_or(true, |a| a.distance(m.point()) > 0.05)) {
                pt = m.point();
                self.mark = Some(m);
                self.guides.clear();
            }
        }
        self.cursor_pt = Some(frame.map_or(pt, |f| f.world(pt)));
        let Some(a) = from else {
            if inp.p_pressed && over {
                self.wall_from = Some((pt, y, frame));
                self.wall_run.clear();
                self.sound(Sfx::Snap, 1.0);
            }
            return;
        };
        self.measure = Some(format!("{:.2}{note}", (pt - a).length()));
        let closing = self.wall_run.first().map_or(false, |f| f.distance(pt) < 0.02);
        let style = self.params.wall_style;
        let e = [self.end_reach(a, pt - a, frame.is_some()), self.end_reach(pt, a - pt, frame.is_some())];
        let tree = walls::styled(a, pt, y, &self.params, style, e, self.wall_run.is_empty(), closing).map(|t| self.as_cut(place(t, &frame)));
        if !(inp.p_pressed && over) {
            if let Some(t) = &tree {
                self.show(t);
            }
            return;
        }
        let Some(t) = tree else {
            // Clicking the last point again ends the sequence.
            self.end_wall();
            return;
        };
        let id = self.create_tree(&t, frame.map_or(Vec3::Y, |f| f.rot * Vec3::Y), now);
        self.expanded.remove(&id);
        self.lift = None;
        if style == WallStyle::Plain && frame.is_none() && self.scene.exists(id) {
            self.relist(now);
            self.rejoin(&[id]);
        }
        self.wall_run.push(a);
        self.wall_from = Some((pt, y, frame));
        if closing {
            self.end_wall();
        }
    }

    pub fn end_wall(&mut self) {
        self.wall_from = None;
        self.wall_run.clear();
        self.lift = None;
    }

    /// Backspace while drawing walls: the last point goes away, and its wall.
    pub fn wall_back(&mut self) {
        let Some((_, y, frame)) = self.wall_from else { return };
        let mut run = std::mem::take(&mut self.wall_run);
        match run.pop() {
            Some(p) => {
                self.undo();
                self.wall_from = Some((p, y, frame));
                self.wall_run = run;
            }
            None => self.end_wall(),
        }
        self.sound(Sfx::Undo, 1.0);
    }

    /// The walls that end at this point.
    fn wall_ends(&self, at: Vec3, skip: Id) -> Vec<End> {
        let mut out = Vec::new();
        for f in self.flat.iter().filter(|f| f.pickable && f.id != skip) {
            let Some(p) = self.scene.part(f.id).filter(|p| p.wall.is_some()) else { continue };
            if p.pos.distance(at) > p.size.length() {
                continue;
            }
            let Some(l) = walls::wall_line(p) else { continue };
            for (is_b, q) in [(false, l.a), (true, l.b)] {
                if q.distance(at) < 0.05 {
                    out.push(End { id: f.id, is_b, away: if is_b { -l.dir() } else { l.dir() } });
                }
            }
        }
        out
    }

    /// How far past `at` a wall that leaves it towards `away` has to go.
    fn end_reach(&self, at: Vec3, away: Vec3, framed: bool) -> f32 {
        let t = self.params.thickness;
        let away = Vec3::new(away.x, 0.0, away.z).normalize_or_zero();
        if away == Vec3::ZERO {
            return 0.0;
        }
        let ends = if framed { Vec::new() } else { self.wall_ends(at, Id::MAX) };
        if ends.is_empty() {
            return if self.params.extend && (framed || !self.on_wall(at, Id::MAX)) { t * 0.5 } else { 0.0 };
        }
        ends.iter().map(|e| walls::corner(t, away, e.away)).fold(0.0, f32::max)
    }

    /// Is this point in the middle of another wall?
    fn on_wall(&self, at: Vec3, skip: Id) -> bool {
        self.flat.iter().filter(|f| f.pickable && f.id != skip).filter_map(|f| self.scene.part(f.id)).filter(|p| p.wall.is_some()).filter_map(walls::wall_line).any(|l| {
            (l.a.y - at.y).abs() < 0.6 && snap::on_segment(at, l.a, l.b).distance(at) < 0.05
        })
    }

    /// Closes the corners of these walls, and of the ones they meet.
    pub fn rejoin(&mut self, ids: &[Id]) {
        let mut all: Vec<Id> = ids.to_vec();
        for id in ids {
            if let Some(l) = self.scene.part(*id).filter(|p| p.wall.is_some()).and_then(walls::wall_line) {
                for at in [l.a, l.b] {
                    all.extend(self.wall_ends(at, *id).iter().map(|e| e.id));
                }
            }
        }
        all.sort_unstable();
        all.dedup();
        for id in all {
            let Some(p) = self.scene.part(id).filter(|p| p.wall.is_some()) else { continue };
            let Some(l) = walls::wall_line(p) else { continue };
            let mut e = l.e;
            for (k, at, away) in [(0, l.a, l.dir()), (1, l.b, -l.dir())] {
                let ends = self.wall_ends(at, id);
                e[k] = if !ends.is_empty() {
                    ends.iter().map(|x| walls::corner(l.t, away, x.away)).fold(0.0, f32::max)
                } else if self.on_wall(at, id) {
                    0.0
                } else {
                    e[k].min(l.t * 0.5)
                };
            }
            if (e[0] - l.e[0]).abs().max((e[1] - l.e[1]).abs()) < 1e-3 {
                continue;
            }
            if let Some(n) = walls::rebuild(p, l.a, l.b, e, false) {
                if let Some(p) = self.scene.part_mut(id) {
                    *p = n;
                }
            }
        }
        self.dirty = true;
    }

    /// The wall whose ends can be pulled: the only one selected.
    pub fn wall_selected(&self) -> Option<(Id, walls::WallLine)> {
        let [id] = self.sel[..] else { return None };
        if self.open_sel.is_some() || self.edit.is_some() {
            return None;
        }
        let p = self.scene.part(id).filter(|p| p.wall.is_some())?;
        walls::wall_line(p).map(|l| (id, l))
    }

    /// Where the balls at the ends of the selected wall go.
    pub fn wall_balls(&self) -> Vec<Vec3> {
        let Some((id, l)) = self.wall_selected() else { return Vec::new() };
        let xf = self.fx.xf(id, self.now).filter(|_| matches!(self.drag, Drag::None));
        let up = Vec3::Y * (l.h * 0.5);
        [l.a - l.dir() * l.e[0], l.b + l.dir() * l.e[1]].map(|p| xf.map_or(p + up, |m| m.transform_point3(p + up))).to_vec()
    }

    /// Grabs one end of the selected wall, with every wall that meets there.
    pub fn grab_wall_end(&mut self, end: usize) -> Option<Drag> {
        let (id, l) = self.wall_selected()?;
        let at = if end == 0 { l.a } else { l.b };
        let mut walls = vec![(id, self.scene.part(id)?.clone(), end == 1)];
        for e in self.wall_ends(at, id) {
            walls.push((e.id, self.scene.part(e.id)?.clone(), e.is_b));
        }
        let mut t = Targets::default();
        for f in self.flat.iter().filter(|f| f.pickable && !walls.iter().any(|w| w.0 == f.id)) {
            if let Some(p) = self.scene.part(f.id).filter(|p| !p.negative) {
                t.add(p);
            }
        }
        Some(Drag::WallEnd { before: self.scene.clone(), at, to: at, walls, targets: Rc::new(t), pushed: false })
    }

    pub fn wall_end_input(&mut self, inp: &In, v: &Vp, ro: Vec3, rd: Vec3, now: f64) {
        let Drag::WallEnd { before, at, to, walls, targets, mut pushed } = std::mem::replace(&mut self.drag, Drag::None) else { return };
        if !inp.p_down {
            if pushed {
                self.scene_changed_from(before);
                let ids: Vec<Id> = walls.iter().map(|w| w.0).collect();
                self.landed(&ids, now);
            }
            return;
        }
        let step = self.grid_step(inp.mods.command);
        let mut p = to;
        if rd.y.abs() > 1e-4 && (at.y - ro.y) / rd.y > 0.0 {
            let raw = ro + rd * ((at.y - ro.y) / rd.y);
            p = Vec3::new(snap::grid(raw.x, step), at.y, snap::grid(raw.z, step));
            let tol = self.pull(raw, v, step);
            if inp.mods.shift {
                // Multiples of 45° from the other end.
                if let Some(l) = walls::wall_line(&walls[0].1) {
                    let o = if walls[0].2 { l.a } else { l.b };
                    let d = raw - o;
                    let ang = (d.z.atan2(d.x) / (PI / 4.0)).round() * (PI / 4.0);
                    p = o + Vec3::new(ang.cos(), 0.0, ang.sin()) * snap::grid(d.length(), step);
                }
            } else if !inp.mods.alt {
                if let Some(m) = targets.wall_end(raw, tol.max(0.3)) {
                    p = m.point();
                    self.mark = Some(m);
                } else if self.cfg.guides {
                    let (d, on, guides) = targets.align(raw, raw, [true, false, true], tol);
                    for i in [0, 2] {
                        if on[i] {
                            p[i] = raw[i] + d[i];
                        }
                    }
                    self.guides = guides;
                }
            }
        }
        if p != to {
            let made: Option<Vec<(Id, Part)>> = walls
                .iter()
                .map(|(id, old, is_b)| {
                    let l = walls::wall_line(old)?;
                    let (a, b) = if *is_b { (l.a, p) } else { (p, l.b) };
                    // Too short to still be a wall.
                    if a.distance(b) < l.t {
                        return None;
                    }
                    walls::rebuild(old, a, b, l.e, !*is_b).map(|n| (*id, n))
                })
                .collect();
            if let Some(made) = made {
                pushed = true;
                let ids: Vec<Id> = made.iter().map(|m| m.0).collect();
                for (id, n) in made {
                    if let Some(q) = self.scene.part_mut(id) {
                        *q = n;
                    }
                }
                self.rejoin(&ids);
                self.modified = true;
            } else {
                p = to;
            }
        }
        if let Some(l) = self.scene.part(walls[0].0).and_then(walls::wall_line) {
            self.measure = Some(format!("{:.2}", l.len()));
        }
        self.cursor_pt = Some(p);
        self.drag = Drag::WallEnd { before, at, to: p, walls, targets, pushed };
    }

    /// Puts a new point in a wall, cutting it in two that can be bent there.
    pub fn split_wall(&mut self, id: Id, at: Vec3, now: f64) -> bool {
        let Some(p) = self.scene.part(id).filter(|p| p.wall.is_some()) else { return false };
        let Some(l) = walls::wall_line(p) else { return false };
        let s = snap::grid((at - l.a).dot(l.dir()), self.grid_step(false));
        let Some((a, b)) = walls::split(p, s) else { return false };
        self.push_undo();
        let n = self.scene.node(id);
        let (name, parent) = (n.name.clone(), n.parent);
        let i = self.scene.index_in_parent(id);
        if let Some(p) = self.scene.part_mut(id) {
            *p = a;
        }
        let new = self.scene.add(parent, Some(i + 1), &name, Kind::Part(b));
        self.set_sel(vec![id]);
        self.touch();
        let parts: Vec<(Id, Part)> = [id, new].iter().filter_map(|i| self.scene.part(*i).map(|p| (*i, p.clone()))).collect();
        self.fx.settled(&parts, now);
        self.sound(Sfx::Cut, 1.0);
        self.say(tr!("Point added: pull the white balls to bend the wall there.", "Ponto criado: puxe as bolinhas brancas para dobrar a parede ali."), false, now);
        true
    }
}

fn tree_box(t: &Tree) -> Option<(Vec3, Vec3)> {
    let mut b = (Vec3::MAX, Vec3::MIN);
    t.each_part(&mut |p| {
        let (lo, hi) = p.aabb();
        b = (b.0.min(lo), b.1.max(hi));
    });
    (b.0.x <= b.1.x).then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(t: Tree) -> Part {
        let Kind::Part(p) = t.kind else { panic!("one part") };
        p
    }

    #[test]
    fn stairs_stop_at_the_platform_they_climb_to() {
        let ledge = (Vec3::new(10.0, 0.0, -5.0), Vec3::new(20.0, 6.0, 5.0));
        let a = Vec3::new(0.0, 0.0, -2.0);
        // The mouse went over the platform, or is right at its side.
        for x in [10.0, 14.0] {
            assert_eq!(stop_at_ledge(a, Vec3::new(x, 0.0, 2.0), ledge), Vec3::new(10.0, 0.0, 2.0));
        }
        // From the other side.
        assert_eq!(stop_at_ledge(Vec3::new(30.0, 0.0, 0.0), Vec3::new(15.0, 0.0, 3.0), ledge).x, 20.0);
        // Drawn on the platform itself: left alone.
        let on = Vec3::new(12.0, 0.0, 0.0);
        assert_eq!(stop_at_ledge(on, Vec3::new(18.0, 0.0, 3.0), ledge).x, 18.0);
    }

    #[test]
    fn a_block_goes_up_or_into_the_surface() {
        let p = Params::default();
        let (a, b) = (Vec3::new(0.0, 4.0, 0.0), Vec3::new(3.0, 4.0, 2.0));
        let up = part(block(a, b, 4.0, None, 5.0, None, &p).unwrap()).aabb();
        assert!((up.0.y - 4.0).abs() < 1e-4 && (up.1.y - 9.0).abs() < 1e-4);
        // Pushed down into something 6 thick, less than all the way.
        let cut = part(block(a, b, 4.0, None, -2.0, Some(6.0), &p).unwrap());
        let (lo, hi) = cut.aabb();
        assert!(cut.negative && (lo.y - 2.0).abs() < 1e-4 && hi.y > 4.0, "{lo} {hi}");
        // All the way through: it comes out on the other side.
        let cut = part(block(a, b, 4.0, None, -6.0, Some(6.0), &p).unwrap());
        assert!(cut.aabb().0.y < -2.0);
        // On the side of a wall, pushed in along its normal.
        let pl = Plane::new(Vec3::new(0.0, 5.0, 1.0), Vec3::Z);
        let cut = part(block(Vec3::new(0.0, 3.0, 1.0), Vec3::new(2.0, 6.0, 1.0), 0.0, Some(&pl), -1.0, Some(2.0), &p).unwrap());
        let (lo, hi) = cut.aabb();
        assert!(cut.negative && lo.z.abs() < 1e-4 && (hi.z - 1.1).abs() < 1e-4, "{lo} {hi}");
    }
}
