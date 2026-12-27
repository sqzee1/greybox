//! Drawing pieces into the scene: where the point under the mouse lands, the
//! base of a block and its height, stairs that arrive exactly at a platform,
//! walls and fences point by point, doors, windows, holes and presets; and
//! the points of a wall, which can be pulled around afterwards.
//!
//! How it feels to build follows Pentagon Builder by Deimox.

use crate::app::{App, Tool};
use crate::audio::Sfx;
use crate::doors::{self, Open};
use crate::joins::RunMove;
use crate::layout::{self, Align, Params, Plane};
use crate::recipe::{placed, Made, Recipe};
use crate::scene::*;
use crate::snap::{self, Mark, Targets};
use crate::viewport::{axis_snap, line_param, place, Drag, Hit, In, Vp};
use crate::walls::{self, Run};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::PI;
use std::rc::Rc;

/// Another wall that ends at the same point.
struct End {
    id: Id,
    is_b: bool,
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

/// The height of what is being drawn, once its base is done.
#[derive(Clone, Copy)]
pub struct Rise {
    /// The corner where the base ended: the height is measured over it.
    end: Vec3,
    /// Where the mouse was then, and if it left there.
    from: eframe::egui::Pos2,
    moved: bool,
    /// The height the tool had before.
    pub was: f32,
    /// The height key was used: letting it go is enough.
    key: bool,
}

/// The mouse pulling a height over a point.
#[derive(Clone, Copy)]
pub struct Lift {
    at: Vec3,
    /// The height before it snaps to anything.
    raw: f32,
    /// The one it started from.
    was: f32,
}

/// A point of a run being pulled, or a piece of it with the points it is on.
pub struct RunDrag {
    pub mv: RunMove,
    /// The point the mouse has, and where it is now.
    pub k: usize,
    pub to: Vec2,
    /// From that point to where it was grabbed.
    hold: Vec3,
    /// It was grabbed by a piece and not by one of the balls.
    pub piece: bool,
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
        let _t = crate::clock::span("targets");
        let mut t = Targets::default();
        for f in self.flat.iter().filter(|f| f.pickable && (all || !f.selected)) {
            if let Some(p) = self.scene.part(f.id).filter(|p| !p.negative) {
                t.add(p);
            }
        }
        if all {
            self.fence_lines(&mut t, &[]);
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
                let free: [bool; 3] = std::array::from_fn(|i| n[i].abs() < 0.5 && !fixed[i]);
                let tol = self.pull(raw, v, step);
                let (d, hit, guides) = self.targets_all().align(raw, raw, free, tol);
                self.guides = guides;
                let start = if let Drag::Draw { start, .. } = self.drag { Some(start) } else { None };
                for i in 0..3 {
                    if hit[i] {
                        p[i] = raw[i] + d[i];
                    } else if let Some(s) = start.filter(|_| free[i]) {
                        // As long as another part around.
                        if let Some((at, g)) = self.targets_all().same_size(i, s[i], raw[i], (s.min(raw), s.max(raw)), tol) {
                            p[i] = at;
                            self.alike.push(g);
                        }
                    }
                }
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
        let mut dressed = None;
        if matches!(self.tool, Tool::Block | Tool::Floor | Tool::Wall | Tool::Room | Tool::Stairs | Tool::Ramp) && (self.params.mat.is_some() || self.params.grad.is_some()) {
            let (m, g) = (self.params.mat.clone().map(Rc::new), self.params.grad.clone().map(Rc::new));
            let t = dressed.insert(t.clone());
            t.each_part_mut(&mut |p| {
                if !p.negative {
                    (p.mat, p.grad) = (m.clone(), g.clone());
                }
            });
        }
        let id = self.scene.insert_tree(parent, None, dressed.as_ref().unwrap_or(t));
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
        let deep = self.cut_depth(thick);
        let l = self.lift.unwrap_or(Lift { at, raw: deep, was: deep });
        let anchor = l.at;
        let raw = if rd.dot(axis).abs() < 0.9 {
            line_param(ro, rd, anchor, axis).abs()
        } else {
            // Looking straight at the face, up and down do it.
            l.raw - inp.delta.y * self.cam.world_per_px(anchor, v.rect.height())
        };
        self.lift = Some(Lift { raw, ..l });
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
            Tool::Door => return self.opening_tool(inp, hit, ro, rd, step, now),
            Tool::Hole => return self.hole_tool(inp, over, v, hit, ro, rd, step, now),
            Tool::Stamp => return self.stamp_tool(inp, over, v, hit, ro, rd, step, now),
            Tool::Brush => return self.brush_tool(inp, over, ro, rd, now),
            Tool::Ruler => return self.ruler_tool(inp, over, v, hit, ro, rd, step),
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
        let laying = tool == Tool::Wall && self.laying.is_some();
        if !over && !drawing && !laying {
            return;
        }
        let rise = if let Drag::Draw { rise, .. } = &self.drag { *rise } else { None };
        let found = match rise {
            // The base stays as it was left.
            Some(r) => Some((r.end, r.end)),
            // With the mouse on the options, the stretch being drawn waits
            // where it was, already with what is chosen there.
            None if laying && !over => self.draw_last,
            None => self.draw_point(inp, v, hit.as_ref(), ro, rd, frame.is_some(), face.as_ref(), y, step),
        };
        // Past the horizon there is no ground: what is being drawn stays where
        // it was, so its height can still be pulled and it can be let go of.
        let held = drawing || (laying && self.lift.is_some());
        let Some((raw, mut pt)) = found.or(self.draw_last.filter(|_| held)) else { return };
        // Walls catch on more than the grid: the height goes over that point.
        let base = self.draw_last.replace((raw, pt)).filter(|_| laying).map_or(pt, |l| l.1);

        // How thick the part it was started on is, for what cuts into it.
        let thick = match &self.drag {
            Drag::Draw { on, plane, .. } => on.and_then(|id| self.scene.part(id)).map(|p| layout::reach(p, plane.map_or(frame_up, |p| p.n)) * 2.0),
            _ => None,
        };
        let cutting = thick.filter(|_| tool == Tool::Block && self.cfg.cut_mode);

        // The mouse pulls the height once the base is done, or as soon as the
        // height key is held, which locks the base where it is. Letting go of
        // that key puts the piece there right away.
        let key = (drawing || laying) && self.lift_down(inp.mods);
        let mut let_go = false;
        let mut lifted = false;
        if let Drag::Draw { rise: Some(r), .. } = &mut self.drag {
            // Until the mouse leaves the corner it is as tall as the last one.
            r.moved = r.moved || inp.pos.map_or(false, |p| p.distance(r.from) > 5.0);
            r.key |= key;
            let_go = r.key && !key;
            lifted = !r.moved && !key || !over;
        } else if let Some(l) = self.lift.filter(|_| !key) {
            let changed = cutting.is_some() || (*self.height_of(tool) - l.was).abs() > 1e-4;
            if drawing || (laying && changed) {
                (pt, let_go, lifted) = (l.at, true, true);
            }
        }
        if lifted {
            // As it is.
            if let_go {
                self.guides.clear();
            }
        } else if key || rise.is_some() {
            let axis = face.map_or(Vec3::Y, |f| f.n);
            if let Some(thick) = cutting {
                pt = self.pull_depth(inp, v, pt, axis, thick, ro, rd, step);
            } else {
                let cur = *self.height_of(tool);
                let l = self.lift.unwrap_or(Lift { at: base, raw: cur, was: cur });
                let anchor = l.at;
                let raw = if rd.dot(axis).abs() < 0.97 {
                    line_param(ro, rd, anchor, axis)
                } else {
                    // Looking straight down the axis (floor plan): vertical mouse movement counts as height.
                    l.raw - inp.delta.y * self.cam.world_per_px(frame.map_or(anchor, |f| f.world(anchor)), v.rect.height())
                };
                self.lift = Some(Lift { raw, ..l });
                pt = anchor;
                self.guides.clear();
                let mut to = snap::grid(raw, step).max(if step > 0.0 { step } else { 0.1 });
                if self.cfg.guides && !inp.mods.alt && frame.is_none() && axis == Vec3::Y {
                    // As tall as a part around, or up to its foot.
                    let from = if let Drag::Draw { start, .. } = self.drag { start } else { anchor };
                    let tol = self.pull(anchor + axis * raw, v, step);
                    if let Some((at, g)) = self.targets_all().align_at(1, y + raw, (from.min(anchor), from.max(anchor)), tol).filter(|h| h.0 - y > 0.05) {
                        to = at - y;
                        self.guides.push(g);
                    }
                }
                *self.height_of(tool) = to;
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
            self.wall_tool(inp, over, let_go, v, raw, pt, touched, y, frame, lifted, lift_note, step, now);
            if let_go {
                self.lift = None;
            }
            return;
        }
        if inp.p_pressed && over && matches!(self.drag, Drag::None) {
            self.drag = Drag::Draw { start: pt, y, plane: face, frame, on: hit.as_ref().map(|h| h.id), rise: None };
        }
        let Drag::Draw { start, y, plane, .. } = self.drag else {
            if tool == Tool::Stairs && inp.mods.shift && over {
                let h = self.params.height;
                let n = layout::step_count(h, self.params.step) as i32;
                let new = (n + self.notches(inp)).clamp(1, 400);
                if new != n {
                    self.params.step = h / new as f32;
                    self.sound(Sfx::Snap, 1.0);
                    self.say(trf!("{new} steps", "{new} degraus"), false, now);
                }
            }
            return;
        };

        // Stairs and ramps end at the side of the platform they reach, as tall as it.
        let mut reach = None;
        if matches!(tool, Tool::Stairs | Tool::Ramp) && frame.is_none() && !inp.mods.alt {
            if let Some(l) = self.targets_all().ledge(pt, y).filter(|l| !self::over(*l, start)) {
                pt = stop_at_ledge(start, pt, l);
                self.cursor_pt = Some(pt);
                if !lifted {
                    reach = Some(l.1.y - y);
                }
            }
        }
        let h = match cutting {
            Some(t) => -self.cut_depth(t),
            None => reach.unwrap_or(height),
        };
        let mut note = lift_note;
        if tool == Tool::Stairs {
            let n = layout::step_count(h, self.params.step);
            let new = (n as i32 + self.notches(inp)).clamp(1, 400) as u32;
            if new != n {
                self.params.step = h / new as f32;
                self.sound(Sfx::Snap, 1.0);
            }
            note = if new == 1 { trf!(" · 1 step{note}", " · 1 degrau{note}") } else { trf!(" · {new} steps{note}", " · {new} degraus{note}") };
        }
        let tree = self.piece_tree(tool, start, pt, y, plane.as_ref(), h, thick).map(|t| place(t, &frame));
        let d = pt - start;
        let (a, b) = match &plane {
            Some(pl) => (d.dot(pl.u).abs(), d.dot(pl.v).abs()),
            None => (d.x.abs(), d.z.abs()),
        };
        self.measure = Some(match reach {
            Some(r) => trf!("{a:.2} × {b:.2}{note} · reaches {r:.2}", "{a:.2} × {b:.2}{note} · chega em {r:.2}"),
            None => format!("{a:.2} × {b:.2}{note}"),
        });
        // Without a base yet there is nothing to put there.
        let done = match rise {
            Some(_) => let_go || inp.p_pressed && over,
            None => !inp.p_down || let_go && tree.is_some(),
        };
        if let_go && !done {
            self.lift = None;
        }
        if !done {
            if let Some(t) = &tree {
                self.show(t);
            }
            return;
        }
        // Cuts already know how deep they go, floors have their thickness and
        // stairs that reach a platform are as tall as it.
        let pulls = matches!(tool, Tool::Block | Tool::Room | Tool::Stairs | Tool::Ramp) && cutting.is_none() && reach.is_none();
        if let (true, None, false, Some(t)) = (pulls, rise, lifted, &tree) {
            self.show(t);
            if let Drag::Draw { rise, .. } = &mut self.drag {
                *rise = Some(Rise { end: pt, from: self.mouse, moved: false, was: height, key: false });
            }
            return;
        }
        self.drag = Drag::None;
        self.lift = None;
        let Some(t) = tree else { return };
        let id = self.create_tree(&t, plane.as_ref().map_or(frame_up, |pl| pl.n), now);
        self.expanded.remove(&id);
        if let Some(r) = rise.filter(|_| plane.is_some()) {
            // How far something sticks out of a wall says nothing about the
            // height of the next one on the ground.
            *self.height_of(tool) = r.was;
        }
    }

    /// Is the mouse pulling the height of a piece whose base is done?
    pub fn rising(&self) -> bool {
        matches!(self.drag, Drag::Draw { rise: Some(_), .. })
    }

    /// Does the wheel change how many steps the stairs being drawn have?
    pub fn steps_wheel(&self, inp: &In) -> bool {
        self.tool == Tool::Stairs && (matches!(self.drag, Drag::Draw { .. }) || inp.mods.shift)
    }

    /// Whole notches of the wheel, never more than one at a time.
    fn notches(&mut self, inp: &In) -> i32 {
        if inp.raw_scroll == 0.0 {
            return 0;
        }
        if inp.raw_scroll * self.notch < 0.0 {
            self.notch = 0.0;
        }
        self.notch += inp.raw_scroll;
        if self.notch.abs() < 25.0 {
            return 0;
        }
        let d = self.notch.signum() as i32;
        self.notch = 0.0;
        d
    }

    /// The height each tool draws with.
    pub fn height_of(&mut self, tool: Tool) -> &mut f32 {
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

    /// A door where it touches the foot of the wall, a window anywhere else. A
    /// click places the usual size; dragging draws it as large as one wants.
    fn opening_tool(&mut self, inp: &In, hit: Option<Hit>, ro: Vec3, rd: Vec3, step: f32, now: f64) {
        if let Drag::OpenDraw { on, start, n, aligned, press, big } = self.drag {
            let Some(part) = self.scene.part(on) else {
                self.drag = Drag::None;
                return;
            };
            let big = big || inp.pos.map_or(false, |p| self.dragged(press, p));
            let open = Open { deep: self.deep_in(layout::reach(part, n) * 2.0), ..self.open_params() };
            let found = if big {
                let den = rd.dot(n);
                let there = (den.abs() > 1e-4).then(|| (start - ro).dot(n) / den).filter(|t| *t > 0.0).map(|t| ro + rd * t);
                there.and_then(|b| layout::opening_drawn(part, start, b, n, open, step, aligned, [false; 2]))
            } else {
                self.usual_opening(part, start, n, open, step, aligned)
            };
            if inp.p_down {
                if let Some((neg, door)) = &found {
                    self.show_new_opening(on, neg, *door, big);
                }
                self.drag = Drag::OpenDraw { on, start, n, aligned, press, big };
                return;
            }
            self.drag = Drag::None;
            if let Some((neg, door)) = found {
                self.place_opening(on, neg, door, n, now);
            }
            return;
        }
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
        // With the align key the opening follows the part, however it was turned.
        let n = if inp.align { h.normal } else { axis_snap(h.normal) };
        let open = Open { deep: self.deep_in(layout::reach(part, n) * 2.0), ..self.open_params() };
        let Some((neg, door)) = self.usual_opening(part, h.point, n, open, step, inp.align) else { return };
        self.show_new_opening(h.id, &neg, door, false);
        if inp.p_pressed {
            self.drag = Drag::OpenDraw { on: h.id, start: h.point, n, aligned: inp.align, press: self.mouse, big: false };
        }
    }

    /// The size of the options, around a point of a wall.
    fn usual_opening(&self, part: &Part, at: Vec3, n: Vec3, open: Open, step: f32, aligned: bool) -> Option<(Part, bool)> {
        let p = &self.params;
        layout::door_or_window(part, at, n, (p.door_w, p.door_h), (p.win_w, p.win_h), open, step, aligned, layout::NEAR_FOOT)
    }

    /// Shows a door or window before it is there.
    fn show_new_opening(&mut self, on: Id, neg: &Part, door: bool, drawn: bool) {
        let name = if door { tr!("Door", "Porta") } else { tr!("Window", "Janela") };
        let mut text = name.to_string();
        if drawn {
            let low = if door { 0.1 } else { 0.0 };
            text += &format!(" · {:.2} × {:.2}", neg.size.x, neg.size.y - low);
        }
        if let Some(m) = self.opening_measure(on, neg) {
            text += &format!(" · {m}");
        }
        self.measure = Some(text);
        let solid = if self.params.negate { None } else { self.scene.part(on).map(|w| doors::piece(neg, w, None)) };
        match solid {
            Some(t) => self.show(&t),
            None => {
                self.live_only = Some(on);
                self.preview.push(neg.clone());
            }
        }
    }

    fn place_opening(&mut self, on: Id, neg: Part, door: bool, n: Vec3, now: f64) {
        let Some(part) = self.scene.part(on) else { return };
        if !self.params.negate {
            let t = doors::piece(&neg, part, None);
            let id = self.create_tree(&t, n, now);
            self.expanded.remove(&id);
            return;
        }
        let before = self.scene.clone();
        match self.add_opening(on, if door { tr!("Door", "Porta") } else { tr!("Window", "Janela") }, neg.clone()) {
            Ok(idx) => {
                self.opening_cut(on, &neg, now);
                self.scene_changed_from(before);
                let target = self.click_target(on, false);
                self.set_sel(vec![target]);
                // The new opening starts selected, ready to be resized or removed.
                self.open_sel = Some((on, idx));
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
                self.drag = Drag::Draw { start: pt, y: 0.0, plane: Some(plane), frame: None, on: Some(on), rise: None };
            }
            return;
        };
        let thick = self.scene.part(on).map_or(0.0, |p| layout::reach(p, plane.n) * 2.0);
        let mut let_go = false;
        if self.lift_down(inp.mods) {
            pt = self.pull_depth(inp, v, pt, plane.n, thick, ro, rd, step);
        } else if let Some(l) = self.lift.take() {
            (pt, let_go) = (l.at, true);
        }
        self.cursor_pt = Some(pt);
        let d = pt - start;
        self.measure = Some(format!("{:.2} × {:.2}{}", d.dot(plane.u).abs(), d.dot(plane.v).abs(), self.depth_note()));
        let deep = self.deep_in(thick);
        let neg = self.scene.part(on).and_then(|p| walls::hole(p, &plane, start, pt, deep));
        if inp.p_down && !(let_go && neg.is_some()) {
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
    pub fn runs(&self) -> Vec<Id> {
        let mut out: Vec<Id> = self.flat.iter().filter(|f| f.pickable && self.scene.exists(f.id) && self.in_run(f.id)).map(|f| self.scene.node(f.id).parent).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Fences have no wall in them to line up with: their points count.
    fn fence_lines(&self, t: &mut Targets, skip: &[Id]) {
        for id in self.runs().into_iter().filter(|i| !skip.contains(i)) {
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

    /// The loose end of a run of this style at this point: it and whether it is its first one.
    fn loose_end(&self, at: Vec3, style: walls::WallStyle) -> Option<(Id, bool, Run)> {
        for id in self.runs() {
            let Some(m) = self.made(id) else { continue };
            let Recipe::Run(r) = &*m.recipe else { continue };
            if r.closed || r.style != style || (m.at.rot * Vec3::Y).y < 0.9999 {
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
    fn wall_tool(&mut self, inp: &In, over: bool, let_go: bool, v: &Vp, raw: Vec3, mut pt: Vec3, touched: Option<Vec3>, y: f32, frame: Option<Align>, lifted: bool, note: String, step: f32, now: f64) {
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
        } else if !lifted && !inp.mods.alt && over {
            // Ends and middle lines of other walls pull the point, the first one of this run too.
            let px = self.cam.world_per_px(world(raw), v.rect.height()) * 13.0;
            let tol = px.min(step.max(0.6) * 0.95);
            let thick = self.params.walls[self.params.wall_style.index()][1];
            let on_first = |p: &Vec3| touched.map_or(false, |q| flat(back(q)).distance(flat(*p)) < thick + 0.2);
            let own = first.filter(|p| p.distance(raw) < tol * 1.4 || on_first(p)).map(Mark::Vertex);
            let mark = own.or_else(|| if frame.is_none() { self.targets_all().wall_end(raw, tol, step) } else { None });
            if let Some(m) = mark.filter(|m| from.map_or(true, |a| a.distance(m.point()) > 0.05)) {
                pt = m.point();
                self.mark = Some(m);
                self.guides.clear();
            }
        }
        self.cursor_pt = Some(world(pt));
        self.draw_last = Some((raw, pt));
        let Some(a) = from else {
            if inp.p_pressed && over {
                let mut l = Laying { id: None, start: pt, y, frame, front: false, added: 0 };
                // At the loose end of another one, it goes on from there, just like it.
                // The style chosen in the options stays: another one starts its own run there.
                let style = self.params.wall_style;
                if let Some((id, front, r)) = self.loose_end(world(pt), style).filter(|_| !self.cfg.cut_mode) {
                    (l.id, l.front) = (Some(id), front);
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
        // Letting go of the height key leaves the stretch there, like a click.
        let clicked = inp.p_pressed && over || let_go;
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
        run.tips = [0.0; 2];
        run.joints = self.joins().joints(own, &at, &run);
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
                self.rejoin_runs(&[id]);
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
            // A number being dragged is one step.
            let step = !self.prop_session;
            self.begin_prop_edit();
            self.rename_run(id, &r, &new);
            self.remake(id, &m, Recipe::Run(new), &m.at, &r.same());
            if let Some(l) = self.laying.as_mut().filter(|_| step) {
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

    /// Grabs a point of the selected run, or makes one in the middle of a
    /// stretch. `alone`: other walls that end there stay where they are.
    pub fn grab_run(&mut self, ball: usize, press: eframe::egui::Pos2, alone: bool) -> Option<Drag> {
        let (id, made, r) = self.run_selected()?;
        let new = ball >= r.pts.len();
        let (run, from, k) = if !new {
            (r.clone(), r.same(), ball)
        } else {
            let gone = |s: usize| !made.pieces.iter().zip(&made.ids).any(|(p, i)| p.seg == Some(s) && i.is_some());
            let s = (0..r.segs()).filter(|s| !gone(*s)).nth(ball - r.pts.len())?;
            let (n, f) = r.with_point(s, (r.pts[s] + r.pts[(s + 1) % r.pts.len()]) * 0.5);
            (n, f, s + 1)
        };
        // The ball is halfway up the wall, and that is the height the mouse moves it at.
        let hold = made.at.rot * Vec3::Y * (r.h * 0.5);
        let mv = self.run_move(id, made, run, from, vec![k], alone);
        Some(self.run_drag(mv, k, hold, false, new, press))
    }

    /// Grabs pieces of a run, which move with the points they stand on.
    pub fn grab_piece(&mut self, grab: Vec3, press: eframe::egui::Pos2, rd: Vec3) -> Option<Drag> {
        let ids = self.selected_parts();
        let (id, made, run, ks) = self.run_points(&ids)?;
        // Seen from the side there is no ground to move it on.
        if rd.dot(made.at.rot * Vec3::Y).abs() < 0.05 {
            return None;
        }
        let g = made.at.local(grab);
        let home = |k: &usize| run.pts[*k].distance(flat(g));
        let k = ks.iter().copied().min_by(|a, b| home(a).total_cmp(&home(b)))?;
        let hold = grab - made.at.world(run.at(k));
        let from = run.same();
        let mv = self.run_move(id, made, run, from, ks, false);
        Some(self.run_drag(mv, k, hold, true, false, press))
    }

    fn run_drag(&self, mv: RunMove, k: usize, hold: Vec3, piece: bool, new: bool, press: eframe::egui::Pos2) -> Drag {
        let mut skip = mv.linked();
        skip.push(mv.id);
        let mut t = Targets::default();
        for f in self.flat.iter().filter(|f| f.pickable && self.scene.get(f.id).map_or(false, |n| !skip.contains(&n.parent))) {
            if let Some(p) = self.scene.part(f.id).filter(|p| !p.negative) {
                t.add(p);
            }
        }
        self.fence_lines(&mut t, &skip);
        // Its own other points, to close it or to line up with them.
        for (_, p) in mv.run.pts.iter().enumerate().filter(|(i, _)| !mv.ks.contains(i)) {
            t.add_point_box(mv.made.at.world(Vec3::new(p.x, 0.0, p.y)));
        }
        Drag::RunPoint(Box::new(RunDrag { k, to: mv.run.pts[k], hold, piece, mv, targets: Rc::new(t), new, press, moved: piece, pushed: false }))
    }

    pub fn run_point_input(&mut self, inp: &In, v: &Vp, ro: Vec3, rd: Vec3, now: f64) {
        let Drag::RunPoint(mut d) = std::mem::replace(&mut self.drag, Drag::None) else { return };
        let at = d.mv.made.at;
        let (id, n) = (d.mv.id, d.mv.run.pts.len());
        let last = n - 1;
        let start = d.mv.run.pts[d.k];
        // One end can be pulled over the other.
        let far = (!d.mv.run.closed && last > 2 && d.mv.ks.len() == 1 && (d.k == 0 || d.k == last)).then(|| d.mv.run.pts[last - d.k]);
        if !inp.p_down {
            if d.pushed || d.new {
                if !d.pushed {
                    self.run_moved(&d.mv, Vec2::ZERO);
                }
                if let (Some(_), Some(m)) = (far.filter(|o| o.distance(d.to) < 0.02), self.made(id)) {
                    // One end on the other: the run closes there.
                    if let Recipe::Run(r) = (*m.recipe).clone() {
                        if let Some((r, _)) = r.without(last) {
                            let (r, from) = r.with_closed(true);
                            let from: Vec<Vec<usize>> = from.into_iter().enumerate().map(|(i, f)| vec![if f.is_empty() { last - 1 } else { i }]).collect();
                            self.remake(id, &m, Recipe::Run(r), &at, &from);
                        }
                    }
                }
                self.scene_changed_from(d.mv.before);
                let mut parts = Vec::new();
                self.scene.parts_under(id, &mut parts);
                self.settle_parts(&parts, now);
            }
            if !d.piece {
                // The point stays picked: Delete takes it out.
                self.run_pt = Some((id, d.k));
            }
            self.dirty = true;
            return;
        }
        let step = self.grid_step(inp.mods.command);
        let up = at.rot * Vec3::Y;
        let home = at.world(Vec3::new(start.x, 0.0, start.y));
        let mut to = d.to;
        let den = rd.dot(up);
        let away = (home + d.hold - ro).dot(up);
        d.moved = d.moved || inp.pos.map_or(false, |p| p.distance(d.press) > self.cfg.drag_px * 0.5);
        if d.moved && den.abs() > 1e-4 && away / den > 0.0 {
            let raw = ro + rd * (away / den) - d.hold;
            if up.y > 0.9999 {
                let mut p = Vec3::new(snap::grid(raw.x, step), home.y, snap::grid(raw.z, step));
                let tol = self.pull(raw, v, step);
                if inp.mods.shift && d.piece {
                    // Only along one of the axes.
                    let l = raw - home;
                    p = if l.x.abs() > l.z.abs() { Vec3::new(p.x, home.y, home.z) } else { Vec3::new(home.x, home.y, p.z) };
                } else if inp.mods.shift {
                    // Multiples of 45° from the point before it.
                    let o = if d.k > 0 { d.k - 1 } else if d.mv.run.closed { last } else { 1 };
                    let o = at.world(d.mv.run.at(o));
                    let l = raw - o;
                    let ang = (l.z.atan2(l.x) / (PI / 4.0)).round() * (PI / 4.0);
                    p = o + Vec3::new(ang.cos(), 0.0, ang.sin()) * snap::grid(l.length(), step);
                } else if !inp.mods.alt {
                    let other = far.map(|o| at.world(Vec3::new(o.x, 0.0, o.y)));
                    if let Some(o) = other.filter(|o| o.distance(raw) < tol.max(0.3) * 1.4) {
                        p = o;
                        self.mark = Some(Mark::Vertex(o));
                    } else if let Some(m) = d.targets.wall_end(raw, tol.max(0.3), step) {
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
        // Two points in the same place are only fine when that closes it.
        if to.distance(d.to) > 1e-4 {
            if self.run_moved(&d.mv, to - start) {
                (d.to, d.pushed) = (to, true);
            } else if d.pushed {
                self.run_moved(&d.mv, d.to - start);
            }
        }
        let by = d.to - start;
        // How long the stretches that change are now.
        let moved = |k: usize| d.mv.ks.contains(&(k % n));
        let point = |k: usize| d.mv.run.pts[k % n] + if moved(k) { by } else { Vec2::ZERO };
        let long: Vec<String> = (0..d.mv.run.segs()).filter(|s| moved(*s) != moved(s + 1)).take(4).map(|s| format!("{:.2}", point(s).distance(point(s + 1)))).collect();
        self.measure = Some(long.join(" · ")).filter(|s| !s.is_empty()).or_else(|| Some(format!("{:+.2}  {:+.2}", by.x, by.y)));
        self.cursor_pt = Some(at.world(Vec3::new(d.to.x, 0.0, d.to.y)));
        self.drag = Drag::RunPoint(d);
    }

    /// The walls to come are like this one. The one being drawn would go back
    /// to the options otherwise.
    pub fn next_like(&mut self, r: &Run) {
        let p = &mut self.params;
        p.wall_style = r.style;
        p.walls[r.style.index()] = [r.h, r.t];
        p.posts = r.posts;
    }

    /// Changes the selected run from the panel, as one step of the history.
    pub fn change_run(&mut self, id: Id, new: Run, from: Vec<Vec<usize>>) {
        let Some(m) = self.made(id) else { return };
        if let Recipe::Run(old) = &*m.recipe {
            self.rename_run(id, old, &new);
        }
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
                    out.push(End { id: f.id, is_b });
                }
            }
        }
        out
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
                if let Some(m) = targets.wall_end(raw, tol.max(0.3), step) {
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
