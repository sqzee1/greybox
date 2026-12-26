//! Drawing pieces into the scene: where the point under the mouse lands, the
//! base of a block and its height, stairs that arrive exactly at a platform,
//! walls and fences point by point, doors, windows, holes and presets; and
//! the points of a wall, which can be pulled around afterwards.
//!
//! How it feels to build follows Pentagon Builder by Deimox.

use crate::app::{App, Tool};
use crate::audio::Sfx;
use crate::doors::{self, Open};
use crate::layout::{self, Align, Params, Plane};
use crate::recipe::{placed, Made, Recipe};
use crate::scene::*;
use crate::snap::{self, Mark, Targets};
use crate::viewport::{axis_snap, line_param, place, Drag, Hit, In, Vp};
use crate::walls::{self, Run};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::PI;
use std::rc::Rc;

/// Another wall that ends at the same point: it and the direction it goes
/// from there.
struct End {
    id: Id,
    is_b: bool,
    away: Vec3,
}

/// A wall or a fence being laid down, point by point.
#[derive(Clone, Copy)]
pub struct Laying {
    /// The model it is, as soon as it has two points.
    pub id: Option<Id>,
    /// The first point, its level and the frame it is drawn in.
    pub start: Vec3,
    pub y: f32,
    pub frame: Option<Align>,
    /// New points go before the first one instead of after the last.
    pub front: bool,
    /// Points added since it was picked up.
    pub added: usize,
}

/// A point of a run being pulled.
pub struct RunDrag {
    pub before: Scene,
    pub id: Id,
    /// The run as it was, and with the new point when one was made.
    pub made: Made,
    pub run: Run,
    from: Vec<Vec<usize>>,
    pub k: usize,
    pub to: Vec2,
    targets: Rc<Targets>,
    new: bool,
    /// Where the button went down, and if the mouse left there.
    press: eframe::egui::Pos2,
    moved: bool,
    pub pushed: bool,
}

/// A point on the ground of a run.
fn flat(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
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
        if all {
            self.fence_lines(&mut t, None);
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

    /// How deep a cut goes into something this thick.
    fn cut_depth(&self, thick: f32) -> f32 {
        if self.params.through { thick } else { self.params.deep.min(thick) }
    }

    /// The height key over something that cuts: the mouse says how deep.
    fn pull_depth(&mut self, inp: &In, v: &Vp, at: Vec3, axis: Vec3, thick: f32, ro: Vec3, rd: Vec3, step: f32) -> Vec3 {
        let (anchor, raw) = self.lift.unwrap_or((at, self.cut_depth(thick)));
        let raw = if rd.dot(axis).abs() < 0.9 {
            line_param(ro, rd, anchor, axis).abs()
        } else {
            // Looking straight at the face, up and down do it.
            raw - inp.delta.y * self.cam.world_per_px(anchor, v.rect.height())
        };
        self.lift = Some((anchor, raw));
        self.params.deep = snap::grid(raw, step).max(if step > 0.0 { step } else { 0.1 });
        self.params.through = self.params.deep >= thick - 0.01;
        self.guides.clear();
        anchor
    }

    fn depth_note(&self) -> String {
        if self.params.through {
            tr!(" · goes through", " · atravessa").into()
        } else {
            trf!(" · {:.2} deep", " · {:.2} de profundidade", self.params.deep)
        }
    }

    pub fn layout_input(&mut self, inp: &In, over: bool, v: &Vp, ro: Vec3, rd: Vec3, now: f64) {
        self.hover = None;
        let hit = if over { self.pick(ro, rd, false) } else { None };
        // Ctrl may be the key that pulls the height; then it does not touch the grid.
        let busy = !matches!(self.drag, Drag::None) || self.laying.is_some();
        let invert = inp.mods.command && !(busy && self.lift_down(inp.mods));
        let step = self.grid_step(invert);
        match self.tool {
            Tool::Door => return self.opening_tool(inp, hit, step, now),
            Tool::Hole => return self.hole_tool(inp, over, v, hit, ro, rd, step, now),
            Tool::Stamp => return self.stamp_tool(inp, over, v, hit, ro, rd, step, now),
            Tool::Brush => return self.brush_tool(inp, over, ro, rd, now),
            _ => {}
        }
        let tool = self.tool;
        // The run being drawn does not hide where its next point goes; where
        // it was touched only tells if that is its first corner.
        let own = self.laying.and_then(|l| l.id).filter(|id| tool == Tool::Wall && hit.as_ref().map_or(false, |h| self.scene.is_ancestor(*id, h.id)));
        let touched = hit.as_ref().filter(|_| own.is_some()).map(|h| h.point);
        let hit = hit.filter(|_| own.is_none());

        // Align key: the frame of the face under the mouse, so the new piece follows that part.
        let hover_frame = match &hit {
            Some(h) if inp.align => self.scene.part(h.id).map(|p| (h.id, Align::on_face(p, h.point, h.normal))),
            _ => None,
        };
        // A drawing that started in a frame stays in it; otherwise the align key picks one.
        let frame = match (&self.drag, self.laying) {
            (Drag::Draw { frame, .. }, _) => *frame,
            (_, Some(l)) if tool == Tool::Wall => l.frame,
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
        let y = match (&self.drag, self.laying) {
            _ if frame.is_some() => 0.0,
            (Drag::Draw { y, .. }, _) => *y,
            (_, Some(l)) if tool == Tool::Wall => l.y,
            _ => match &hit {
                Some(h) if !self.cam.is_ortho() && h.normal.y > 0.9 => h.point.y,
                _ => self.params.base_y,
            },
        };
        let drawing = matches!(self.drag, Drag::Draw { .. });
        if !over && !drawing {
            return;
        }
        let found = self.draw_point(inp, v, hit.as_ref(), ro, rd, frame.is_some(), face.as_ref(), y, step);
        // Past the horizon there is no ground: what is being drawn stays where
        // it was, so its height can still be pulled and it can be let go of.
        let held = drawing || (self.laying.is_some() && self.lift.is_some());
        let Some((raw, mut pt)) = found.or(self.draw_last.filter(|_| held)) else { return };
        self.draw_last = Some((raw, pt));

        // How thick the part it was started on is, for what cuts into it.
        let thick = match &self.drag {
            Drag::Draw { on, plane, .. } => on.and_then(|id| self.scene.part(id)).map(|p| layout::reach(p, plane.map_or(frame_up, |p| p.n)) * 2.0),
            _ => None,
        };
        let cutting = thick.filter(|_| tool == Tool::Block && self.cfg.cut_mode);

        // Height key: locks the base where it is and the mouse then pulls the height.
        let can_lift = drawing || (tool == Tool::Wall && self.laying.is_some());
        let mut lifted = false;
        if can_lift && self.lift_down(inp.mods) {
            let axis = face.map_or(Vec3::Y, |f| f.n);
            if let Some(thick) = cutting {
                pt = self.pull_depth(inp, v, pt, axis, thick, ro, rd, step);
            } else {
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
            }
            lifted = true;
        } else {
            self.lift = None;
        }
        let world = |p: Vec3| frame.map_or(p, |f| f.world(p));
        self.cursor_pt = Some(world(pt));
        let height = *self.height_of(tool);
        let lift_note = if cutting.is_some() {
            self.depth_note()
        } else if lifted {
            trf!(" · height {:.2}", " · altura {:.2}", height)
        } else {
            String::new()
        };

        if tool == Tool::Wall {
            return self.wall_tool(inp, over, v, raw, pt, touched, y, frame, lifted, lift_note, step, now);
        }
        if inp.p_pressed && over && matches!(self.drag, Drag::None) {
            self.drag = Drag::Draw { start: pt, y, plane: face, frame, on: hit.as_ref().map(|h| h.id) };
        }
        let Drag::Draw { start, y, plane, .. } = self.drag else { return };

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
        let h = match cutting {
            Some(t) => -self.cut_depth(t),
            None => rise.unwrap_or(height),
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
        let Some(t) = tree else { return };
        let id = self.create_tree(&t, plane.as_ref().map_or(frame_up, |pl| pl.n), now);
        self.expanded.remove(&id);
    }

    /// The height each tool draws with.
    fn height_of(&mut self, tool: Tool) -> &mut f32 {
        match tool {
            Tool::Floor => &mut self.params.floor,
            Tool::Block => &mut self.params.block_h,
            Tool::Wall => &mut self.params.walls[self.params.wall_style.index()][0],
            _ => &mut self.params.height,
        }
    }

    /// What the tool makes between two points. `thick`: of the part it is drawn on.
    fn piece_tree(&self, tool: Tool, a: Vec3, b: Vec3, y: f32, plane: Option<&Plane>, h: f32, thick: Option<f32>) -> Option<Tree> {
        let p = Params { height: h, ..self.params.clone() };
        if tool == Tool::Block {
            let cut = self.cfg.cut_mode.then(|| thick.unwrap_or(0.0));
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

    // ---- doors, windows and holes ----------------------------------------------

    /// What the options say about the opening that is about to be made.
    pub fn open_params(&self) -> Open {
        Open { top: self.params.top, deep: (!self.params.through).then_some(self.params.deep) }
    }

    /// A door where it touches the foot of the wall, a window anywhere else.
    fn opening_tool(&mut self, inp: &In, hit: Option<Hit>, step: f32, now: f64) {
        let Some(h) = hit else { return };
        let up = self.scene.node(h.id).parent;
        if matches!(self.scene.node(up).recipe.as_deref(), Some(Recipe::Door(_))) {
            // One that is there already: a click picks it, to be changed.
            self.hover = Some(up);
            if inp.p_pressed {
                self.set_sel(vec![up]);
            }
            return;
        }
        let Some(part) = self.scene.part(h.id).filter(|p| !p.negative) else { return };
        let p = &self.params;
        // With the align key the opening follows the part, however it was turned.
        let n = if inp.align { h.normal } else { axis_snap(h.normal) };
        let Some((neg, door)) = layout::door_or_window(part, h.point, n, (p.door_w, p.door_h), (p.win_w, p.win_h), self.open_params(), step, inp.align, layout::NEAR_FOOT) else { return };
        let name = if door { tr!("Door", "Porta") } else { tr!("Window", "Janela") };
        let solid = (!p.negate).then(|| doors::piece(&neg, part, None));
        self.measure = Some(match self.opening_measure(h.id, &neg) {
            Some(m) => format!("{name} · {m}"),
            None => name.into(),
        });
        if let Some(t) = solid {
            if inp.p_pressed {
                let id = self.create_tree(&t, n, now);
                self.expanded.remove(&id);
            } else {
                self.show(&t);
            }
            return;
        }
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

    /// A rectangle drawn on any face and cut into what is there, right through
    /// or as deep as the height key says.
    fn hole_tool(&mut self, inp: &In, over: bool, v: &Vp, hit: Option<Hit>, ro: Vec3, rd: Vec3, step: f32, now: f64) {
        let (plane, on, start) = match &self.drag {
            Drag::Draw { plane: Some(pl), on: Some(on), start, .. } => (*pl, *on, Some(*start)),
            _ => {
                let Some(h) = hit.filter(|h| self.scene.part(h.id).map_or(false, |p| !p.negative)) else { return };
                (Plane::new(h.point, axis_snap(h.normal)), h.id, None)
            }
        };
        let Some((_, mut pt)) = self.draw_point(inp, v, None, ro, rd, false, Some(&plane), 0.0, step) else { return };
        let Some(start) = start else {
            self.cursor_pt = Some(pt);
            if inp.p_pressed && over {
                self.drag = Drag::Draw { start: pt, y: 0.0, plane: Some(plane), frame: None, on: Some(on) };
            }
            return;
        };
        let thick = self.scene.part(on).map_or(0.0, |p| layout::reach(p, plane.n) * 2.0);
        if self.lift_down(inp.mods) {
            pt = self.pull_depth(inp, v, pt, plane.n, thick, ro, rd, step);
        } else {
            self.lift = None;
        }
        self.cursor_pt = Some(pt);
        let d = pt - start;
        self.measure = Some(format!("{:.2} × {:.2}{}", d.dot(plane.u).abs(), d.dot(plane.v).abs(), self.depth_note()));
        let deep = self.open_params().deep;
        let neg = self.scene.part(on).and_then(|p| walls::hole(p, &plane, start, pt, deep));
        if inp.p_down {
            // Only as deep as this part, nothing behind it is touched.
            self.live_only = deep.map(|_| on);
            self.preview.extend(neg);
            return;
        }
        self.drag = Drag::None;
        self.lift = None;
        let Some(n) = neg else { return };
        if deep.is_none() {
            self.create_tree(&Tree::part(tr!("Hole", "Vão"), n), plane.n, now);
            return;
        }
        let before = self.scene.clone();
        if let Ok(idx) = self.add_opening(on, tr!("Hole", "Vão"), n.clone()) {
            self.opening_cut(on, &n, now);
            self.scene_changed_from(before);
            self.set_sel(vec![self.click_target(on, false)]);
            self.open_sel = Some((on, idx));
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

    // ---- walls and fences ----------------------------------------------------

    /// The run being laid down, once it has two points.
    fn laid(&self) -> Option<(Id, Made, Run)> {
        let id = self.laying?.id?;
        let m = self.made(id)?;
        match &*m.recipe {
            Recipe::Run(r) => Some((id, m.clone(), r.clone())),
            _ => None,
        }
    }

    /// Every point of the run being drawn, the one that closes it first.
    pub fn laid_points(&self) -> Vec<Vec3> {
        match (&self.laying, self.laid()) {
            (Some(l), Some((_, m, r))) => {
                let mut out: Vec<Vec3> = (0..r.pts.len()).map(|k| m.at.world(r.at(k))).collect();
                if l.front {
                    out.reverse();
                }
                out
            }
            (Some(l), None) => vec![l.frame.map_or(l.start, |f| f.world(l.start))],
            _ => Vec::new(),
        }
    }

    /// Is this part one of the stretches of a run?
    pub fn in_run(&self, id: Id) -> bool {
        self.scene.get(id).and_then(|n| self.scene.get(n.parent)).map_or(false, |m| matches!(m.recipe.as_deref(), Some(Recipe::Run(_))))
    }

    /// Every run that can be clicked now.
    fn runs(&self) -> Vec<Id> {
        let mut out: Vec<Id> = self.flat.iter().filter(|f| f.pickable && self.scene.exists(f.id) && self.in_run(f.id)).map(|f| self.scene.node(f.id).parent).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Fences have no wall in them to line up with: their points count.
    fn fence_lines(&self, t: &mut Targets, skip: Option<Id>) {
        for id in self.runs().into_iter().filter(|i| Some(*i) != skip) {
            let Some(m) = self.made(id) else { continue };
            if let Recipe::Run(r) = &*m.recipe {
                if r.style == walls::WallStyle::Fence {
                    for i in 0..r.segs() {
                        t.add_line(m.at.world(r.at(i)), m.at.world(r.at(i + 1)));
                    }
                }
            }
        }
    }

    /// The loose end of a run at this point: it and whether it is its first one.
    fn loose_end(&self, at: Vec3) -> Option<(Id, bool, Run)> {
        for id in self.runs() {
            let Some(m) = self.made(id) else { continue };
            let Recipe::Run(r) = &*m.recipe else { continue };
            if r.closed || (m.at.rot * Vec3::Y).y < 0.9999 {
                continue;
            }
            for (k, front) in [(r.pts.len() - 1, false), (0, true)] {
                if m.at.world(r.at(k)).distance(at) < 0.05 {
                    return Some((id, front, r.clone()));
                }
            }
        }
        None
    }

    /// Point by point; the stretch being drawn is shown until the next click.
    fn wall_tool(&mut self, inp: &In, over: bool, v: &Vp, raw: Vec3, mut pt: Vec3, touched: Option<Vec3>, y: f32, frame: Option<Align>, lifted: bool, note: String, step: f32, now: f64) {
        let world = |p: Vec3| frame.map_or(p, |f| f.world(p));
        let back = |p: Vec3| frame.map_or(p, |f| f.local(p));
        let laid = self.laid();
        if self.laying.map_or(false, |l| l.id.is_some()) && laid.is_none() {
            self.end_wall();
            return;
        }
        // The point it goes on from, and the one that closes it.
        let (from, first) = match (&self.laying, &laid) {
            (Some(l), Some((_, m, r))) => {
                let ends = [r.at(0), r.at(r.pts.len() - 1)].map(|p| back(m.at.world(p)));
                let (a, b) = if l.front { (ends[0], ends[1]) } else { (ends[1], ends[0]) };
                (Some(a), Some(b).filter(|_| r.pts.len() > 2))
            }
            (Some(l), None) => (Some(l.start), None),
            _ => (None, None),
        };
        let locked = inp.mods.shift && from.is_some() && !lifted;
        if locked {
            let a = from.unwrap();
            let d = raw - a;
            let ang = (d.z.atan2(d.x) / (PI / 4.0)).round() * (PI / 4.0);
            pt = a + Vec3::new(ang.cos(), 0.0, ang.sin()) * snap::grid(d.length(), step);
            self.guides.clear();
        } else if !lifted && !inp.mods.alt {
            // Ends and middle lines of other walls pull the point, the first one of this run too.
            let px = self.cam.world_per_px(world(raw), v.rect.height()) * 13.0;
            let tol = px.min(step.max(0.6) * 0.95);
            let thick = self.params.walls[self.params.wall_style.index()][1];
            let on_first = |p: &Vec3| touched.map_or(false, |q| flat(back(q)).distance(flat(*p)) < thick + 0.2);
            let own = first.filter(|p| p.distance(raw) < tol * 1.4 || on_first(p)).map(Mark::Vertex);
            let mark = own.or_else(|| if frame.is_none() { self.targets_all().wall_end(raw, tol) } else { None });
            if let Some(m) = mark.filter(|m| from.map_or(true, |a| a.distance(m.point()) > 0.05)) {
                pt = m.point();
                self.mark = Some(m);
                self.guides.clear();
            }
        }
        self.cursor_pt = Some(world(pt));
        let Some(a) = from else {
            if inp.p_pressed && over {
                let mut l = Laying { id: None, start: pt, y, frame, front: false, added: 0 };
                // At the loose end of another one, it goes on from there, just like it.
                if let Some((id, front, r)) = self.loose_end(world(pt)).filter(|_| !self.cfg.cut_mode) {
                    (l.id, l.front) = (Some(id), front);
                    self.params.wall_style = r.style;
                    self.params.walls[r.style.index()] = [r.h, r.t];
                    self.params.posts = r.posts;
                    self.set_sel(vec![id]);
                }
                self.laying = Some(l);
                self.sound(Sfx::Snap, 1.0);
            }
            return;
        };
        let Some(l) = self.laying else { return };
        self.measure = Some(format!("{:.2}{note}", (pt - a).length()));
        let clicked = inp.p_pressed && over;
        if a.distance(pt) < 0.05 {
            if clicked {
                // Clicking the last point again ends it.
                self.end_wall();
            }
            return;
        }
        let closing = first.map_or(false, |f| f.distance(pt) < 0.02);
        let up = frame.map_or(Vec3::Y, |f| f.rot * Vec3::Y);
        let base = Align { rot: frame.map_or(Quat::IDENTITY, |f| f.rot), pos: world(Vec3::new(0.0, y, 0.0)) };
        let [h, t] = self.params.walls[self.params.wall_style.index()];
        if self.cfg.cut_mode {
            // Each stretch takes away what it goes through.
            let mut run = Run::new(vec![flat(a), flat(pt)], &self.params);
            run.tips = [t * 0.5; 2];
            let mut tree = self.as_cut(Recipe::Run(run).tree(tr!("Cut", "Recorte"), &base));
            tree.recipe = None;
            tree.each_part_mut(&mut |p| p.tag = 0);
            if clicked {
                self.create_tree(&tree, up, now);
                self.lift = None;
                self.laying = Some(Laying { start: pt, added: l.added + 1, ..l });
            } else {
                self.show(&tree);
            }
            return;
        }
        // The run as it will be, and which of its stretches is new.
        let (mut run, back_to, at) = match &laid {
            None => (Run::new(vec![flat(a), flat(pt)], &self.params), Vec::new(), base),
            Some((_, m, r)) => {
                let p = flat(m.at.local(world(pt)));
                let (n, f) = if closing { r.with_closed(true) } else { r.with_end(p, l.front) };
                (n, f, m.at)
            }
        };
        (run.h, run.t, run.style, run.posts) = (h, t, self.params.wall_style, self.params.posts);
        let own = l.id.unwrap_or(Id::MAX);
        if !run.closed && up.y > 0.9999 {
            let last = run.pts.len() - 1;
            run.tips = [(0, run.dir(0)), (last, -run.dir(run.segs() - 1))].map(|(k, d)| self.meets(at.world(run.at(k)), at.rot * d, t, own));
        }
        let new = if l.front && !closing { 0 } else { run.segs() - 1 };
        let whole = Recipe::Run(run.clone());
        if !clicked {
            let changed = laid.as_ref().map_or(true, |(_, _, r)| (r.h, r.t, r.style, r.posts) != (h, t, run.style, run.posts));
            let end = run.at(if l.front { 0 } else { run.pts.len() - 1 });
            for p in whole.pieces() {
                let near = flat(p.part.pos).distance(flat(end)) < 0.01;
                if changed || p.seg == Some(new) || (p.seg.is_none() && near) {
                    self.preview.push(placed(&p.part, &at));
                }
            }
            return;
        }
        match &laid {
            None => {
                let id = self.create_tree(&whole.tree(run.style.name(), &at), up, now);
                self.expanded.remove(&id);
                self.laying = Some(Laying { id: Some(id), added: l.added + 1, ..l });
            }
            Some((id, m, _)) => {
                self.push_undo();
                let ids = self.remake(*id, m, whole, &at, &back_to);
                self.pieces_placed(&ids, up, now);
                self.laying = Some(Laying { added: l.added + 1, ..l });
            }
        }
        self.lift = None;
        if closing {
            self.end_wall();
        }
    }

    pub fn end_wall(&mut self) {
        self.laying = None;
        self.lift = None;
    }

    /// Backspace while drawing walls: the last point goes away.
    pub fn wall_back(&mut self) {
        let Some(mut l) = self.laying else { return };
        if l.added == 0 {
            self.end_wall();
        } else {
            let start = self.cfg.cut_mode.then_some(l.start);
            self.undo();
            l.added -= 1;
            l.id = l.id.filter(|id| self.scene.exists(*id));
            // Cuts have no points to go back to.
            self.laying = start.is_none().then_some(l);
        }
        self.sound(Sfx::Undo, 1.0);
    }

    /// The next style, for the walls to come and the one being drawn.
    pub fn next_wall_style(&mut self, now: f64) {
        self.params.wall_style = self.params.wall_style.next();
        self.restyle_laid();
        self.say(self.params.wall_style.name(), false, now);
    }

    /// The run being drawn takes the style and measures of the options.
    pub fn restyle_laid(&mut self) {
        let Some((id, m, r)) = self.laid() else { return };
        let p = &self.params;
        let [h, t] = p.walls[p.wall_style.index()];
        let new = Run { style: p.wall_style, h, t, posts: p.posts, ..r.clone() };
        if new != r {
            self.push_undo();
            self.rename_run(id, &r, &new);
            self.remake(id, &m, Recipe::Run(new), &m.at, &r.same());
            if let Some(l) = &mut self.laying {
                l.added += 1;
            }
        }
    }

    /// A run called after its style gets the name of the new one.
    fn rename_run(&mut self, id: Id, old: &Run, new: &Run) {
        if old.style != new.style && self.scene.node(id).name == old.style.name() {
            self.scene.node_mut(id).name = new.style.name().into();
        }
    }

    /// How far past `at` a wall `t` thick, going away towards `away`, has to go
    /// to close the corner with other walls that end there.
    fn meets(&self, at: Vec3, away: Vec3, t: f32, skip: Id) -> f32 {
        self.wall_ends(at, skip).iter().map(|e| walls::corner(t, away, e.away)).fold(0.0, f32::max)
    }

    /// The run whose points can be pulled: the only thing selected, or the one
    /// the selected part belongs to.
    pub fn run_selected(&self) -> Option<(Id, Made, Run)> {
        let [id] = self.sel[..] else { return None };
        if self.open_sel.is_some() || self.edit.is_some() {
            return None;
        }
        let id = if self.in_run(id) { self.scene.node(id).parent } else { id };
        let m = self.made(id)?;
        match &*m.recipe {
            Recipe::Run(r) => Some((id, m.clone(), r.clone())),
            _ => None,
        }
    }

    /// Where the balls of the selected run go: its points and then the middles
    /// of its stretches, which become points when they are pulled.
    pub fn run_balls(&self) -> (Vec<Vec3>, Vec<Vec3>) {
        let Some((_, m, r)) = self.run_selected() else { return Default::default() };
        let up = Vec3::Y * (r.h * 0.5);
        let xf = self.sel.first().and_then(|id| self.fx.xf(*id, self.now)).filter(|_| matches!(self.drag, Drag::None));
        let at = |p: Vec3| {
            let w = m.at.world(p + up);
            xf.map_or(w, |x| x.transform_point3(w))
        };
        let gone = |s: usize| !m.pieces.iter().zip(&m.ids).any(|(p, i)| p.seg == Some(s) && i.is_some());
        ((0..r.pts.len()).map(|k| at(r.at(k))).collect(), (0..r.segs()).filter(|s| !gone(*s)).map(|s| at((r.at(s) + r.at(s + 1)) * 0.5)).collect())
    }

    /// Grabs a point of the selected run, or makes one in the middle of a stretch.
    pub fn grab_run(&mut self, ball: usize, press: eframe::egui::Pos2) -> Option<Drag> {
        let (id, made, r) = self.run_selected()?;
        let (run, from, k) = if ball < r.pts.len() {
            (r.clone(), r.same(), ball)
        } else {
            let gone = |s: usize| !made.pieces.iter().zip(&made.ids).any(|(p, i)| p.seg == Some(s) && i.is_some());
            let s = (0..r.segs()).filter(|s| !gone(*s)).nth(ball - r.pts.len())?;
            let (n, f) = r.with_point(s, (r.pts[s] + r.pts[(s + 1) % r.pts.len()]) * 0.5);
            (n, f, s + 1)
        };
        let mut t = Targets::default();
        for f in self.flat.iter().filter(|f| f.pickable && self.scene.get(f.id).map_or(false, |n| n.parent != id)) {
            if let Some(p) = self.scene.part(f.id).filter(|p| !p.negative) {
                t.add(p);
            }
        }
        self.fence_lines(&mut t, Some(id));
        // Its own other points, to close it or to line up with them.
        for (_, p) in r.pts.iter().enumerate().filter(|(i, _)| ball >= r.pts.len() || *i != k) {
            let w = made.at.world(Vec3::new(p.x, 0.0, p.y));
            t.add_point_box(w);
        }
        let new = ball >= r.pts.len();
        Some(Drag::RunPoint(Box::new(RunDrag { before: self.scene.clone(), id, to: run.pts[k], made, run, from, k, targets: Rc::new(t), new, press, moved: false, pushed: false })))
    }

    pub fn run_point_input(&mut self, inp: &In, v: &Vp, ro: Vec3, rd: Vec3, now: f64) {
        let Drag::RunPoint(mut d) = std::mem::replace(&mut self.drag, Drag::None) else { return };
        let at = d.made.at;
        if !inp.p_down {
            if d.pushed || d.new {
                let mut run = Run { ..d.run.clone() };
                run.pts[d.k] = d.to;
                let last = run.pts.len() - 1;
                let shut = !run.closed && last > 2 && (d.k == 0 || d.k == last) && run.pts[0].distance(run.pts[last]) < 0.02;
                self.scene = d.before.clone();
                self.retip(d.id, &at, &mut run);
                if shut {
                    // One end on the other: the run closes there.
                    let (r, _) = run.without(last).unwrap_or_else(|| (run.clone(), run.same()));
                    let (r, from) = Run { closed: false, ..r }.with_closed(true);
                    let from = from.into_iter().enumerate().map(|(i, f)| if f.is_empty() { d.from.last().cloned().unwrap_or_default() } else { d.from[i].clone() }).collect::<Vec<_>>();
                    self.remake(d.id, &d.made, Recipe::Run(r), &at, &from);
                } else {
                    self.remake(d.id, &d.made, Recipe::Run(run), &at, &d.from);
                }
                self.scene_changed_from(d.before);
                let mut parts = Vec::new();
                self.scene.parts_under(d.id, &mut parts);
                self.settle_parts(&parts, now);
            }
            // The point stays picked: Delete takes it out.
            self.run_pt = Some((d.id, d.k));
            self.dirty = true;
            return;
        }
        let step = self.grid_step(inp.mods.command);
        let up = at.rot * Vec3::Y;
        let home = at.world(Vec3::new(d.run.pts[d.k].x, 0.0, d.run.pts[d.k].y));
        let mut to = d.to;
        let den = rd.dot(up);
        // The ball is halfway up the wall, and that is the height the mouse moves it at.
        let half = up * (d.run.h * 0.5);
        let away = (home + half - ro).dot(up);
        d.moved = d.moved || inp.pos.map_or(false, |p| p.distance(d.press) > 4.0);
        if d.moved && den.abs() > 1e-4 && away / den > 0.0 {
            let raw = ro + rd * (away / den) - half;
            if up.y > 0.9999 {
                let mut p = Vec3::new(snap::grid(raw.x, step), home.y, snap::grid(raw.z, step));
                let tol = self.pull(raw, v, step);
                if inp.mods.shift {
                    // Multiples of 45° from the point before it.
                    let n = d.run.pts.len();
                    let o = if d.k > 0 { d.k - 1 } else if d.run.closed { n - 1 } else { 1 };
                    let o = at.world(d.run.at(o));
                    let l = raw - o;
                    let ang = (l.z.atan2(l.x) / (PI / 4.0)).round() * (PI / 4.0);
                    p = o + Vec3::new(ang.cos(), 0.0, ang.sin()) * snap::grid(l.length(), step);
                } else if !inp.mods.alt {
                    let last = d.run.pts.len() - 1;
                    let other = (!d.run.closed && last > 2 && (d.k == 0 || d.k == last)).then(|| at.world(d.run.at(last - d.k)));
                    if let Some(o) = other.filter(|o| o.distance(raw) < tol.max(0.3) * 1.4) {
                        p = o;
                        self.mark = Some(Mark::Vertex(o));
                    } else if let Some(m) = d.targets.wall_end(raw, tol.max(0.3)) {
                        p = m.point();
                        self.mark = Some(m);
                    } else if self.cfg.guides {
                        let (s, on, guides) = d.targets.align(raw, raw, [true, false, true], tol);
                        for i in [0, 2] {
                            if on[i] {
                                p[i] = raw[i] + s[i];
                            }
                        }
                        self.guides = guides;
                    }
                }
                to = flat(at.local(p));
            } else {
                let l = at.local(raw);
                to = Vec2::new(snap::grid(l.x, step), snap::grid(l.z, step));
            }
        }
        if to.distance(d.to) > 1e-4 {
            let mut run = d.run.clone();
            run.pts[d.k] = to;
            // Two points in the same place are only fine when that closes it.
            let n = run.pts.len();
            let near = |a: usize, b: usize| run.pts[a].distance(run.pts[b]) < 0.2;
            let squeezed = (d.k > 0 && near(d.k, d.k - 1)) || (d.k + 1 < n && near(d.k, d.k + 1)) || (run.closed && (d.k == 0 || d.k == n - 1) && near(0, n - 1));
            if !squeezed {
                self.scene = d.before.clone();
                self.retip(d.id, &at, &mut run);
                self.remake(d.id, &d.made, Recipe::Run(run), &at, &d.from);
                self.modified = true;
                (d.to, d.pushed) = (to, true);
            }
        }
        let here = at.world(Vec3::new(d.to.x, 0.0, d.to.y));
        self.measure = Some({
            let n = d.run.pts.len();
            let len = |o: usize| trf!("{:.2}", "{:.2}", d.to.distance(d.run.pts[o]));
            let prev = (d.k > 0).then(|| d.k - 1).or(d.run.closed.then(|| n - 1));
            let next = (d.k + 1 < n).then(|| d.k + 1).or(d.run.closed.then_some(0));
            [prev, next].into_iter().flatten().map(len).collect::<Vec<_>>().join(" · ")
        });
        self.cursor_pt = Some(here);
        self.drag = Drag::RunPoint(d);
    }

    /// Works out again how far the loose ends go to meet other walls.
    fn retip(&self, id: Id, at: &Align, run: &mut Run) {
        if run.closed || run.segs() == 0 || (at.rot * Vec3::Y).y < 0.9999 {
            return;
        }
        let last = run.pts.len() - 1;
        run.tips = [(0, run.dir(0)), (last, -run.dir(run.segs() - 1))].map(|(k, d)| self.meets(at.world(run.at(k)), at.rot * d, run.t, id));
    }

    /// Changes the selected run from the panel, as one step of the history.
    pub fn change_run(&mut self, id: Id, new: Run, from: Vec<Vec<usize>>) {
        let Some(m) = self.made(id) else { return };
        if let Recipe::Run(old) = &*m.recipe {
            self.rename_run(id, old, &new);
        }
        let mut new = new;
        self.retip(id, &m.at, &mut new);
        self.remake(id, &m, Recipe::Run(new), &m.at, &from);
    }

    /// The picked point of the selected run, if it can be taken out.
    pub fn picked_point(&self) -> Option<(Id, usize, Run)> {
        let (id, k) = self.run_pt?;
        self.run_selected().filter(|s| s.0 == id && k < s.2.pts.len()).map(|s| (id, k, s.2))
    }

    /// Delete with a point of a run picked takes out only the point.
    pub fn remove_run_point(&mut self) -> bool {
        let Some((id, k, r)) = self.picked_point() else { return false };
        let Some((new, from)) = r.without(k) else { return false };
        self.push_undo();
        self.change_run(id, new, from);
        self.run_pt = None;
        self.sound(Sfx::Remove, 1.0);
        true
    }

    /// A double click on a run makes a point there.
    pub fn split_run(&mut self, id: Id, at: Vec3, now: f64) -> bool {
        let Some(m) = self.made(id) else { return false };
        let Recipe::Run(r) = &*m.recipe else { return false };
        let p = m.at.local(at);
        let near = |s: usize| snap::on_segment(Vec3::new(p.x, 0.0, p.z), r.at(s), r.at(s + 1));
        let Some(s) = (0..r.segs()).min_by(|a, b| {
            let d = |s: usize| near(s).distance(Vec3::new(p.x, 0.0, p.z));
            d(*a).total_cmp(&d(*b))
        }) else {
            return false;
        };
        let (a, len) = (r.at(s), r.at(s).distance(r.at(s + 1)));
        let along = snap::grid(near(s).distance(a), self.grid_step(false));
        if along < 0.2 || along > len - 0.2 {
            return false;
        }
        let (new, from) = r.with_point(s, flat(a + r.dir(s) * along));
        self.push_undo();
        self.remake(id, &m, Recipe::Run(new), &m.at, &from);
        self.set_sel(vec![id]);
        self.run_pt = Some((id, s + 1));
        self.sound(Sfx::Cut, 1.0);
        self.say(tr!("Point added: pull the white balls to bend the wall there.", "Ponto criado: puxe as bolinhas brancas para dobrar a parede ali."), false, now);
        true
    }

    /// The walls that end at this point.
    fn wall_ends(&self, at: Vec3, skip: Id) -> Vec<End> {
        let mut out = Vec::new();
        // `skip` can be a wall or the run it belongs to.
        for f in self.flat.iter().filter(|f| f.pickable && f.id != skip && self.scene.get(f.id).map_or(false, |n| n.parent != skip)) {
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
            let Some(p) = self.scene.part(id).filter(|p| p.wall.is_some() && !self.in_run(id)) else { continue };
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
        let p = self.scene.part(id).filter(|p| p.wall.is_some() && !self.in_run(id))?;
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
        for e in self.wall_ends(at, id).into_iter().filter(|e| !self.in_run(e.id)) {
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
