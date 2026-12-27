//! Gestures that take over the mouse and the keyboard until they are
//! confirmed or cancelled, as in Blender: move, rotate and scale (parts or
//! what is picked in a mesh), extrude, inset, bevel, loop cut, slide, knife
//! and mirror. X, Y and Z lock an axis, digits type an exact value, a click
//! or Enter confirms, Esc or the right button puts everything back.
//!
//! How each one answers to the mouse follows Pentagon Builder by Deimox.

use crate::app::App;
use crate::audio::Sfx;
use crate::editmesh::{El, Elem, MeshEdit};
use crate::meshops::{self, Edge, KnifeKeep, Made, M};
use crate::scene::*;
use crate::snap::{self, Guide, Mark, Targets};
use crate::viewport::{line_param, stretched, Handling, In, Start, Vp};
use eframe::egui::{self, Key, Pos2};
use glam::{Mat3, Quat, Vec3};
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Move,
    Rotate,
    Scale,
    Extrude,
    Inset,
    Bevel,
    /// Bevel of vertices.
    Chamfer,
    LoopCut,
    Slide,
    Knife,
    Mirror,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Lock {
    None,
    /// Only along this axis (the part's own when the flag is on).
    Axis(usize, bool),
    /// Every direction but this axis.
    Plane(usize, bool),
    Along(Vec3),
}

/// How far the gesture went.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    shift: Vec3,
    turn: Quat,
    scale: Vec3,
    /// Width, thickness or slide, for the operations with a single number.
    amount: f32,
}

impl Pose {
    const REST: Pose = Pose { shift: Vec3::ZERO, turn: Quat::IDENTITY, scale: Vec3::ONE, amount: 0.0 };

    /// Comes closer to `to`. Returns true when it got there.
    fn toward(&mut self, to: &Pose, k: f32) -> bool {
        self.shift = self.shift.lerp(to.shift, k);
        self.scale = self.scale.lerp(to.scale, k);
        self.turn = self.turn.slerp(to.turn, k);
        self.amount += (to.amount - self.amount) * k;
        let left = self.shift.distance(to.shift).max(self.scale.distance(to.scale)).max((self.amount - to.amount).abs()).max(self.turn.angle_between(to.turn));
        if left < 2e-3 {
            *self = *to;
        }
        left < 2e-3
    }
}

/// One of the parts whose mesh is being changed.
struct Piece {
    /// Index among the parts being edited.
    item: usize,
    part: Id,
    base: M,
    moved: Vec<u32>,
    /// Where each vertex can slide to, one way and the other.
    rails: Vec<(u32, Vec3, Vec3)>,
}

enum Body {
    Parts(Vec<Start>),
    Mesh(Vec<Piece>),
}

/// Loop cut: the edge that is cut, once it is chosen.
#[derive(Clone, Copy, PartialEq)]
struct Ringed {
    item: usize,
    edge: Edge,
    placed: bool,
}

pub struct Modal {
    pub op: Op,
    before: Scene,
    kept: Option<MeshEdit>,
    kept_sel: Vec<Id>,
    body: Body,
    lo: Vec3,
    hi: Vec3,
    /// Middle of what is picked.
    mid: Vec3,
    /// The parts rest on something, so a free move follows the surfaces.
    rest: bool,
    from: Pos2,
    /// Axes of the part, for the local space.
    own: [Vec3; 3],
    lock: Lock,
    typed: String,
    /// Started by dragging: letting go confirms.
    drag: bool,
    trackball: bool,
    /// The parts being moved are fresh copies.
    dup: bool,
    count: u32,
    clamp: bool,
    each: bool,
    to: Pose,
    shown: Pose,
    ring: Option<Ringed>,
    cut_from: Option<(Vec3, Vec3)>,
    keep: u8,
    targets: Rc<Targets>,
}

/// The last thing done to parts, to do it again.
#[derive(Clone, Copy)]
pub enum Again {
    Move(Vec3, bool),
    Turn(Quat, bool),
}

/// Index of the world axis this direction runs along.
fn world_axis(d: Vec3) -> Option<usize> {
    (0..3).find(|i| d[*i].abs() > 0.9999)
}

/// The factor that takes `extent` to a whole number of steps.
fn snap_factor(f: f32, extent: f32, step: f32) -> f32 {
    if step <= 0.0 || extent < 1e-3 {
        return f;
    }
    let s = snap::grid(extent * f, step);
    (if s < step * 0.5 { step.min(extent) } else { s }) / extent
}

/// What was typed so far as a number.
fn number(s: &str) -> Option<f32> {
    s.replace(',', ".").parse().ok()
}

const AXIS: [&str; 3] = ["X", "Y", "Z"];

impl Modal {
    fn axis(&self, i: usize, local: bool) -> Vec3 {
        if local {
            self.own[i]
        } else {
            [Vec3::X, Vec3::Y, Vec3::Z][i]
        }
    }

    fn turned(&self) -> bool {
        self.own.iter().any(|a| world_axis(*a).is_none())
    }

    fn mesh(&self) -> bool {
        matches!(self.body, Body::Mesh(_))
    }

    /// Point that stays put while turning or scaling. Parts stand on their
    /// foot, so they turn and grow from there.
    fn pivot(&self) -> Vec3 {
        let upright = match (self.op, self.lock) {
            (Op::Scale, _) => true,
            (Op::Rotate, Lock::Axis(i, local)) => self.axis(i, local).y.abs() > 0.99,
            (Op::Rotate, Lock::None) => !self.trackball,
            _ => false,
        };
        if self.mesh() || !upright {
            self.mid
        } else {
            Vec3::new(self.mid.x, self.lo.y, self.mid.z)
        }
    }

    /// Locks an axis; the same key again tries the other space, then lets go.
    fn toggle_lock(&mut self, i: usize, plane: bool, local: bool) {
        let make = |l: bool| if plane { Lock::Plane(i, l) } else { Lock::Axis(i, l) };
        self.lock = if self.lock == make(local) && self.turned() {
            make(!local)
        } else if self.lock == make(local) || self.lock == make(!local) {
            Lock::None
        } else {
            make(local)
        };
    }

    /// The mouse wheel changes a number of this gesture instead of zooming.
    pub fn takes_wheel(&self) -> bool {
        matches!(self.op, Op::Bevel | Op::LoopCut)
    }
}

impl App {
    pub fn grid_step(&self, invert: bool) -> f32 {
        if self.cfg.move_snap_on != invert {
            self.cfg.move_snap.max(0.0)
        } else {
            0.0
        }
    }

    pub fn turn_step(&self, invert: bool) -> f32 {
        if self.cfg.rot_snap_on != invert {
            self.cfg.rot_snap.to_radians()
        } else {
            0.0
        }
    }

    /// How close, in studs, something has to be to pull what is being moved.
    pub fn pull(&self, at: Vec3, v: &Vp, step: f32) -> f32 {
        let tol = self.cam.world_per_px(at, v.rect.height()) * 9.0;
        if step > 0.0 {
            tol.min(step * 0.49)
        } else {
            tol
        }
    }

    /// Starts a gesture on what is selected. `lock`: direction it is held to.
    pub fn begin(&mut self, op: Op, now: f64) -> bool {
        if self.modal.is_some() {
            return false;
        }
        self.drop_drag();
        let made = if self.edit.is_some() { self.begin_mesh(op) } else { self.begin_parts(op) };
        match made {
            Ok(m) => {
                self.modal = Some(m);
                true
            }
            Err(e) => {
                self.say(e, true, now);
                self.sound(Sfx::Error, 1.0);
                false
            }
        }
    }

    /// The same, held to a direction and confirmed by letting go of the mouse.
    pub fn begin_drag(&mut self, op: Op, along: Option<Vec3>, from: Pos2, now: f64) {
        if self.begin(op, now) {
            if let Some(m) = &mut self.modal {
                m.drag = true;
                m.from = from;
                m.lock = along.map_or(Lock::None, Lock::Along);
            }
        }
    }

    fn blank(&self, op: Op, body: Body, lo: Vec3, hi: Vec3, mid: Vec3, own: [Vec3; 3], targets: Rc<Targets>) -> Modal {
        Modal {
            op,
            before: self.scene.clone(),
            kept: self.edit.clone(),
            kept_sel: self.sel.clone(),
            body,
            lo,
            hi,
            mid,
            rest: false,
            from: self.mouse,
            own,
            lock: Lock::None,
            typed: String::new(),
            drag: false,
            trackball: false,
            dup: false,
            count: 1,
            clamp: true,
            each: false,
            to: Pose::REST,
            shown: Pose::REST,
            ring: None,
            cut_from: None,
            keep: 0,
            targets,
        }
    }

    fn begin_parts(&mut self, op: Op) -> Result<Modal, &'static str> {
        let starts = self.starts();
        let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
        let Some((lo, hi)) = self.scene.bounds(&ids) else {
            return Err(tr!("Select a part first.", "Selecione uma peça primeiro."));
        };
        if !matches!(op, Op::Move | Op::Rotate | Op::Scale | Op::Mirror) {
            return Err(tr!("Press Tab to edit the mesh first.", "Aperte Tab para entrar na malha primeiro."));
        }
        let own = match starts.as_slice() {
            [s] => {
                let m = Mat3::from_quat(s.rot);
                [m.x_axis, m.y_axis, m.z_axis]
            }
            _ => [Vec3::X, Vec3::Y, Vec3::Z],
        };
        let mid = (lo + hi) * 0.5;
        let foot = Vec3::new(mid.x, lo.y, mid.z);
        let rest = lo.y.abs() < 0.05 || self.pick(foot + Vec3::Y * 0.1, Vec3::NEG_Y, true).map_or(false, |h| (h.point.y - lo.y).abs() < 0.05);
        let targets = self.targets();
        self.follow = None;
        if op == Op::Move {
            self.begin_follow(&ids);
        }
        Ok(Modal { rest, ..self.blank(op, Body::Parts(starts), lo, hi, mid, own, targets) })
    }

    fn begin_mesh(&mut self, op: Op) -> Result<Modal, &'static str> {
        let Some(edit) = &self.edit else { return Err("") };
        let mode = edit.mode;
        let mut pieces = Vec::new();
        let mut normal = Vec3::ZERO;
        let mut targets = Targets::default();
        for f in self.flat.iter().filter(|f| f.pickable && !edit.items.iter().any(|i| i.part == f.id)) {
            if let Some(p) = self.scene.part(f.id) {
                targets.add(p);
            }
        }
        let mut made: Vec<(usize, Made)> = Vec::new();
        for (item, it) in edit.items.iter().enumerate() {
            let Some(p) = self.scene.part(it.part) else { continue };
            let mut base = p.to_mesh();
            let mut moved = it.touched(&base, mode);
            let mut rails = Vec::new();
            match op {
                Op::LoopCut | Op::Knife | Op::Mirror => {}
                _ if moved.is_empty() => continue,
                Op::Extrude => {
                    let r = match mode {
                        Elem::Face => {
                            normal += it.faces.iter().map(|f| base.normal(&base.f[*f])).sum::<Vec3>();
                            meshops::extrude_faces(&base, &it.faces)?
                        }
                        Elem::Edge => meshops::extrude_edges(&base, &it.edges)?,
                        Elem::Vertex => return Err(tr!("Pick faces or edges to extrude (3 or 2).", "Escolha faces ou arestas para extrudar (3 ou 2).")),
                    };
                    base = r.m.clone();
                    moved = r.verts.clone();
                    made.push((item, r));
                }
                Op::Slide => {
                    let edges = it.edges_in(&base, mode);
                    rails = meshops::slide_rails(&base, &edges).unwrap_or_default();
                    if rails.is_empty() {
                        return Err(tr!("Pick edges to slide.", "Escolha arestas para deslizar."));
                    }
                }
                Op::Inset if mode != Elem::Face => return Err(tr!("Inset works on faces (3).", "O inset funciona em faces (3).")),
                Op::Bevel if it.edges_in(&base, mode).is_empty() => return Err(tr!("Pick edges to bevel (2).", "Escolha arestas para chanfrar (2).")),
                _ => {}
            }
            let still: std::collections::HashSet<u32> = moved.iter().copied().collect();
            targets.add_points(base.v.iter().enumerate().filter(|(i, _)| !still.contains(&(*i as u32))).map(|(_, v)| *v));
            pieces.push(Piece { item, part: it.part, base, moved, rails });
        }
        if pieces.is_empty() {
            return Err(tr!("Pick something in the mesh first.", "Escolha algo na malha primeiro."));
        }
        let all: Vec<Vec3> = pieces.iter().flat_map(|p| p.moved.iter().map(|i| p.base.v[*i as usize])).collect();
        let (lo, hi) = all.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p)));
        let mid = all.iter().sum::<Vec3>() / all.len().max(1) as f32;
        let own = match pieces.as_slice() {
            [p] => self.scene.part(p.part).map_or([Vec3::X, Vec3::Y, Vec3::Z], Part::axes),
            _ => [Vec3::X, Vec3::Y, Vec3::Z],
        };
        let mut m = self.blank(op, Body::Mesh(pieces), lo, hi, mid, own, Rc::new(targets));
        if op == Op::Extrude && normal.length() > 0.1 {
            m.lock = Lock::Along(normal.normalize());
        }
        if op == Op::Bevel {
            m.count = self.bevel_segments;
        }
        for (item, r) in made {
            self.put_made(item, r);
        }
        Ok(m)
    }

    /// Copies the selection and moves the copies.
    pub fn duplicate_move(&mut self, now: f64) {
        let (before, sel) = (self.scene.clone(), self.sel.clone());
        if self.modal.is_some() || !self.copy_in_place() {
            return;
        }
        if self.begin(Op::Move, now) {
            if let Some(m) = &mut self.modal {
                (m.before, m.kept_sel, m.dup) = (before, sel, true);
            }
        }
    }

    /// Does the last move or turn again (copying again, if it was a copy).
    pub fn repeat_last(&mut self, now: f64) {
        let Some(a) = self.again else {
            self.say(tr!("Nothing to repeat yet: move, rotate or duplicate a part first.", "Nada para repetir ainda: mova, gire ou duplique uma peça antes."), true, now);
            return;
        };
        if self.sel.is_empty() || self.edit.is_some() {
            return;
        }
        let before = self.scene.clone();
        let (Again::Move(_, dup) | Again::Turn(_, dup)) = a;
        if dup {
            self.copy_in_place();
        }
        let ids = self.selected_parts();
        let Some((lo, hi)) = self.scene.bounds(&ids) else { return };
        let c = (lo + hi) * 0.5;
        match a {
            Again::Move(d, _) => self.shift_parts(&ids, d),
            Again::Turn(q, _) => {
                for id in &ids {
                    if let Some(p) = self.scene.part_mut(*id) {
                        p.pos = c + q * (p.pos - c);
                        p.rot = (q * p.rot).normalize();
                    }
                }
            }
        }
        self.glide_from(&before, &ids);
        self.landed(&ids, now);
        self.scene_changed_from(before);
        self.sound(Sfx::Place, 1.0);
    }

    // ---- keys --------------------------------------------------------------

    /// The keyboard while a gesture is on.
    pub fn modal_keys(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let keys: Vec<(Key, egui::Modifiers, bool)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, repeat, .. } => Some((*key, *modifiers, *repeat)),
                    _ => None,
                })
                .collect()
        });
        let local = self.cfg.axis_local;
        for (key, mods, repeat) in keys {
            let Some(m) = &mut self.modal else { return };
            let axis = match key {
                Key::X => Some(0),
                Key::Y => Some(1),
                Key::Z => Some(2),
                _ => None,
            };
            let digit = (Key::Num0..=Key::Num9).contains(&key).then(|| (b'0' + (key as u8 - Key::Num0 as u8)) as char);
            match key {
                Key::Escape => self.modal_cancel(),
                Key::Enter | Key::Space => self.modal_confirm(now),
                _ if digit.is_some() => m.typed.push(digit.unwrap()),
                Key::Period | Key::Comma if !m.typed.contains('.') => m.typed.push('.'),
                Key::Minus => m.typed = m.typed.strip_prefix('-').map_or_else(|| format!("-{}", m.typed), str::to_string),
                Key::Backspace => {
                    m.typed.pop();
                }
                _ if repeat || mods.command || mods.alt => {}
                _ if axis.is_some() && m.op == Op::Mirror => {
                    let i = axis.unwrap();
                    self.mirror_now(i, now);
                }
                Key::X if m.op == Op::Knife => m.keep = (m.keep + 1) % 3,
                _ if axis.is_some() => {
                    if matches!(m.op, Op::Move | Op::Rotate | Op::Scale | Op::Extrude) {
                        let local = local || (m.op == Op::Scale && !m.mesh());
                        m.toggle_lock(axis.unwrap(), mods.shift && m.op != Op::Rotate, local);
                        m.trackball = false;
                    }
                }
                Key::C if m.op == Op::Bevel || m.op == Op::Chamfer => m.clamp = !m.clamp,
                Key::I if m.op == Op::Inset => m.each = !m.each,
                Key::G | Key::R | Key::T if matches!(m.op, Op::Move | Op::Rotate | Op::Scale) => self.modal_switch(key),
                _ => {}
            }
        }
        if let Some(m) = &mut self.modal {
            if m.takes_wheel() {
                let (wheel, up, down) = ctx.input(|i| (i.raw_scroll_delta.y, i.key_pressed(Key::PageUp), i.key_pressed(Key::PageDown)));
                let d = if wheel > 0.0 || up { 1 } else if wheel < 0.0 || down { -1 } else { 0 };
                m.count = (m.count as i32 + d).clamp(1, 32) as u32;
            }
        }
    }

    /// G, R and T change what is being done, from where everything was.
    fn modal_switch(&mut self, key: Key) {
        let mouse = self.mouse;
        let Some(mut m) = self.modal.take() else { return };
        let op = match key {
            Key::G => Op::Move,
            Key::R => Op::Rotate,
            _ => Op::Scale,
        };
        if op == m.op && op == Op::Move && m.mesh() {
            // G twice: slides along the neighboring edges.
            let _ = self.modal_put(&mut m, &Pose::REST);
            match self.begin_mesh(Op::Slide) {
                Ok(s) => {
                    self.modal = Some(Modal { before: m.before, kept: m.kept, ..s });
                    return;
                }
                Err(_) => {}
            }
        } else if op == m.op && op == Op::Rotate {
            m.trackball = !m.trackball;
        }
        if op != m.op {
            let _ = self.modal_put(&mut m, &Pose::REST);
            m.op = op;
            if let (Op::Move, None, Body::Parts(starts)) = (op, &self.follow, &m.body) {
                let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
                self.begin_follow(&ids);
            }
        }
        (m.from, m.lock, m.to, m.shown) = (mouse, Lock::None, Pose::REST, Pose::REST);
        m.typed.clear();
        self.modal = Some(m);
    }

    /// The parts a gesture is moving or stretching, and what is around them.
    pub fn modal_moving(&self) -> Option<(Vec<Id>, Rc<Targets>)> {
        let m = self.modal.as_ref()?;
        match &m.body {
            Body::Parts(s) if matches!(m.op, Op::Move | Op::Scale) && m.to != Pose::REST => Some((s.iter().map(|s| s.id).collect(), m.targets.clone())),
            _ => None,
        }
    }

    pub fn modal_cancel(&mut self) {
        let Some(m) = self.modal.take() else { return };
        self.follow = None;
        let now_at: Vec<(Id, crate::fx::Pose)> = match &m.body {
            Body::Parts(s) => s.iter().take(400).filter_map(|s| self.scene.part(s.id).map(|p| (s.id, crate::fx::Pose::of(p)))).collect(),
            _ => Vec::new(),
        };
        self.scene = m.before;
        self.edit = m.kept;
        self.sel = m.kept_sel;
        self.dirty = true;
        if let Body::Parts(starts) = &m.body {
            // They glide back to where they were.
            for s in starts.iter().take(400) {
                if let Some(p) = now_at.iter().find(|p| p.0 == s.id) {
                    self.fx.glide(s.id, p.1, false);
                }
            }
        }
        self.sound(Sfx::Deselect, 1.0);
    }

    pub fn modal_confirm(&mut self, now: f64) {
        let Some(mut m) = self.modal.take() else { return };
        // Not chosen yet where to cut.
        if m.op == Op::LoopCut && !m.ring.map_or(false, |r| r.placed) || m.op == Op::Mirror || m.op == Op::Knife {
            self.modal = Some(m);
            return;
        }
        let to = m.to;
        if to == Pose::REST && !matches!(m.op, Op::Extrude | Op::LoopCut) && !m.dup {
            let _ = self.modal_put(&mut m, &Pose::REST);
            self.scene = m.before;
            self.dirty = true;
            return;
        }
        let _ = self.modal_put(&mut m, &to);
        match &m.body {
            Body::Mesh(_) => {
                if self.cfg.auto_merge && matches!(m.op, Op::Move | Op::Slide | Op::Extrude | Op::Scale) {
                    self.weld_edit(false, now);
                }
                if m.op == Op::LoopCut {
                    if let Some(e) = &mut self.edit {
                        e.mode = Elem::Edge;
                    }
                }
                if m.op == Op::Bevel {
                    self.bevel_segments = m.count;
                }
            }
            Body::Parts(starts) => {
                let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
                match m.op {
                    Op::Move => self.again = Some(Again::Move(to.shift, m.dup)),
                    Op::Rotate => self.again = Some(Again::Turn(to.turn, m.dup)),
                    _ => {}
                }
                self.landed(&ids, now);
            }
        }
        self.scene_changed_from(m.before);
        let s = match m.op {
            Op::Extrude => Sfx::Extrude,
            Op::Inset | Op::Bevel | Op::Chamfer | Op::LoopCut => Sfx::Cut,
            _ => Sfx::Drop,
        };
        self.sound(s, 1.0);
    }

    // ---- mouse -------------------------------------------------------------

    /// One frame of the gesture.
    pub fn modal_input(&mut self, inp: &In, v: &Vp, mouse: Pos2, now: f64) {
        self.hover = None;
        let Some(mut m) = self.modal.take() else { return };
        if inp.s_click {
            // The right button accepts a loop cut in the middle; anything else goes back.
            self.swallow_right = true;
            if m.op == Op::LoopCut && m.ring.map_or(false, |r| r.placed) {
                m.to.amount = 0.0;
                self.modal = Some(m);
                self.modal_confirm(now);
            } else {
                self.modal = Some(m);
                self.modal_cancel();
            }
            return;
        }
        let ready = match m.op {
            Op::LoopCut => self.loop_input(&mut m, inp, v, mouse),
            Op::Knife => {
                self.modal = Some(m);
                self.knife_input(inp, v, mouse, now);
                return;
            }
            Op::Mirror => {
                self.measure = Some(tr!("Mirror: press X, Y or Z", "Espelhar: aperte X, Y ou Z").into());
                false
            }
            _ => {
                m.to = self.modal_goal(&mut m, inp, v, mouse);
                true
            }
        };
        if ready {
            // Meshes glide on their own; parts are smoothed when they are drawn.
            let k = if self.cfg.effects && m.mesh() { 1.0 - (-inp.dt / (0.028 * self.cfg.anim_len())).exp() } else { 1.0 };
            let (to, was) = (m.to, m.shown);
            if !m.shown.toward(&to, k) {
                self.want_frame = true;
            }
            if m.shown != was || m.op == Op::Inset || m.takes_wheel() {
                let pose = m.shown;
                if let Err(e) = self.modal_put(&mut m, &pose) {
                    self.modal = Some(m);
                    self.modal_cancel();
                    self.say(e, true, now);
                    return;
                }
            }
        }
        let done = if m.drag { !inp.p_down } else { inp.p_pressed && ready };
        self.modal = Some(m);
        if done {
            self.modal_confirm(now);
        }
    }

    /// Where the mouse (or what was typed) takes the gesture.
    fn modal_goal(&mut self, m: &mut Modal, inp: &In, v: &Vp, mouse: Pos2) -> Pose {
        let typed = number(&m.typed);
        let step = self.grid_step(inp.mods.command);
        let pivot = m.pivot();
        let c = v.project(pivot).unwrap_or(v.rect.center());
        let (r0, r1) = ((m.from - c).length(), (mouse - c).length());
        let wpp = self.cam.world_per_px(pivot, v.rect.height());
        let mut out = Pose::REST;
        let axis_name = |l: Lock| match l {
            Lock::Axis(i, local) => format!("{}{} ", AXIS[i], if local && m.turned() { tr!(" local", " local") } else { "" }),
            Lock::Plane(i, _) => format!("{}{} ", AXIS[(i + 1) % 3], AXIS[(i + 2) % 3]),
            _ => String::new(),
        };
        let name = axis_name(m.lock);
        let typing = if m.typed.is_empty() { String::new() } else { format!(" [{}]", m.typed) };
        match m.op {
            Op::Move | Op::Extrude => {
                let d = self.move_goal(m, inp, v, mouse, typed, step);
                out.shift = d;
                let text = match m.lock {
                    Lock::Axis(i, local) => format!("{name}{:+.2}", d.dot(m.axis(i, local))),
                    Lock::Along(n) => format!("{:+.2}", d.dot(n)),
                    _ => format!("{:+.2}  {:+.2}  {:+.2}", d.x, d.y, d.z),
                };
                self.measure = Some(text + &typing);
            }
            Op::Rotate => {
                let to_eye = if self.cam.is_ortho() { -self.cam.forward() } else { (self.cam.pos - pivot).normalize_or_zero() };
                if m.trackball && typed.is_none() {
                    // Rolls the thing under the mouse like a ball.
                    let s = self.turn_step(inp.mods.command);
                    let d = (mouse - m.from) * 0.4f32.to_radians();
                    out.turn = (Quat::from_axis_angle(self.cam.up(), snap::grid(d.x, s)) * Quat::from_axis_angle(self.cam.right(), snap::grid(d.y, s))).normalize();
                    self.measure = Some(tr!("Free turn", "Giro livre").into());
                } else {
                    let axis = match m.lock {
                        Lock::Axis(i, local) | Lock::Plane(i, local) => m.axis(i, local),
                        _ if m.mesh() || self.cam.is_ortho() => axis_near(to_eye),
                        _ => Vec3::Y,
                    };
                    let a = |p: Pos2| (-(p.y - c.y)).atan2(p.x - c.x);
                    let raw = if r0 < 12.0 { (mouse.x - m.from.x) * -0.01 } else { ((a(mouse) - a(m.from) + PI).rem_euclid(TAU) - PI) * if axis.dot(to_eye) >= 0.0 { 1.0 } else { -1.0 } };
                    let ang = typed.map_or_else(|| snap::grid(raw, self.turn_step(inp.mods.command)), f32::to_radians);
                    out.turn = Quat::from_axis_angle(axis, ang);
                    self.measure = Some(format!("{name}{:.0}°{typing}", ang.to_degrees()));
                }
            }
            Op::Scale => {
                let f = if r0 < 12.0 { 1.0 + (mouse.x - m.from.x) * 0.01 } else { r1 / r0 };
                let size = m.hi - m.lo;
                // A part that was turned is measured along its own sides.
                let own = match &m.body {
                    Body::Parts(s) if s.len() == 1 => s[0].size,
                    _ => size,
                };
                let extent = match m.lock {
                    Lock::Axis(i, true) => own[i],
                    Lock::Axis(i, false) => size[i],
                    _ => own.max_element(),
                };
                let f = typed.unwrap_or_else(|| snap_factor(f, extent, step));
                let f = if m.mesh() { f } else { f.max(1e-3) };
                out.scale = match m.lock {
                    Lock::Axis(i, _) => Vec3::ONE.with_axis(i, f),
                    Lock::Plane(i, _) => Vec3::splat(f).with_axis(i, 1.0),
                    _ => Vec3::splat(f),
                };
                self.measure = Some(format!("{name}× {f:.2}  ({:.2}){typing}", extent * f));
            }
            Op::Inset | Op::Bevel | Op::Chamfer => {
                // Closer to the middle is a wider inset; away from it, a wider bevel.
                let px = if m.op == Op::Inset { r0 - r1 } else { r1 - r0 };
                let fine = if step > 0.0 { step * 0.125 } else { 0.0 };
                out.amount = typed.unwrap_or_else(|| snap::grid(px * wpp, fine)).max(0.0);
                let mut t = format!("{:.3}", out.amount).trim_end_matches('0').trim_end_matches('.').to_string();
                if m.op == Op::Bevel {
                    t += &if m.count == 1 { tr!(" · 1 segment", " · 1 segmento").to_string() } else { trf!(" · {} segments", " · {} segmentos", m.count) };
                }
                if m.op == Op::Inset && m.each {
                    t += tr!(" · each face", " · cada face");
                }
                if m.op != Op::Inset && !m.clamp {
                    t += tr!(" · no limit", " · sem limite");
                }
                self.measure = Some(t + &typing);
            }
            Op::Slide => {
                if let Body::Mesh(pieces) = &m.body {
                    let at = pieces.iter().flat_map(|p| p.rails.iter().map(|r| (p.base.v[r.0 as usize], r.1, r.2))).min_by(|a, b| {
                        let d = |p: Vec3| v.project(p).map_or(f32::MAX, |s| s.distance(m.from));
                        d(a.0).total_cmp(&d(b.0))
                    });
                    if let Some((p, a, b)) = at {
                        out.amount = typed.unwrap_or_else(|| slide_along(v, p, a, b, m.from, mouse)).clamp(-1.0, 1.0);
                    }
                    self.measure = Some(format!("{:.0}%{typing}", out.amount * 100.0));
                }
            }
            _ => {}
        }
        out
    }

    fn move_goal(&mut self, m: &Modal, inp: &In, v: &Vp, mouse: Pos2, typed: Option<f32>, step: f32) -> Vec3 {
        let mid = if m.mesh() { m.mid } else { Vec3::new(m.mid.x, m.lo.y, m.mid.z) };
        let at = v.project(mid).unwrap_or(v.rect.center()) + (mouse - m.from);
        let (ro, rd) = self.cam.ray(v.ndc(at), v.aspect);
        let tol = self.pull(mid, v, step);
        let on = |app: &App| app.cfg.guides && !inp.mods.alt;
        // Another corner under the mouse: what is held lines up with it.
        let corner = if m.mesh() && self.cfg.snap_vertex && !m.drag || m.mesh() && self.cfg.snap_vertex && m.lock == Lock::None { self.corner_under(m, v, mouse) } else { None };
        let line = match m.lock {
            Lock::Axis(i, local) => Some(m.axis(i, local)),
            Lock::Along(n) => Some(n),
            Lock::None if typed.is_some() => Some(Vec3::X),
            _ => None,
        };
        if let Some(dir) = line {
            if let Some(t) = typed {
                return dir * t;
            }
            if let Some((shift, p)) = corner {
                self.mark = Some(Mark::Vertex(p));
                return dir * shift.dot(dir);
            }
            let raw = if rd.dot(dir).abs() > 0.985 {
                // Looking straight down the axis: up on the screen is forward.
                (m.from.y - mouse.y) * self.cam.world_per_px(mid, v.rect.height())
            } else {
                line_param(ro, rd, mid, dir)
            };
            if let Some(i) = world_axis(dir).filter(|_| on(self)) {
                let mut free = [false; 3];
                free[i] = true;
                let (d, hit, guides) = m.targets.align(m.lo + dir * raw, m.hi + dir * raw, free, tol);
                if hit[i] {
                    self.guides = guides;
                    return dir * (raw + d.dot(dir));
                }
            }
            return dir * snap::grid(raw, step);
        }
        if let Some((shift, p)) = corner {
            self.mark = Some(Mark::Vertex(p));
            return match m.lock {
                Lock::Plane(i, local) => shift - m.axis(i, local) * shift.dot(m.axis(i, local)),
                _ => shift,
            };
        }
        if !m.mesh() && m.lock == Lock::None && (m.rest || self.cam.is_ortho()) {
            // Slides over whatever is under it, as when dragging it.
            let targets = m.targets.clone();
            let half = (m.hi - m.lo) * 0.5;
            return self.free_delta(ro, rd, mid, m.mid, half, step, tol, Some(&*targets).filter(|_| on(self))).unwrap_or(m.to.shift);
        }
        let n = match m.lock {
            Lock::Plane(i, local) => m.axis(i, local),
            _ if m.mesh() || rd.y.abs() < 0.08 => self.cam.forward(),
            _ => Vec3::Y,
        };
        let den = rd.dot(n);
        if den.abs() < 0.03 {
            return m.to.shift;
        }
        let raw = ro + rd * ((mid - ro).dot(n) / den) - mid;
        if raw.length() > 4000.0 {
            return m.to.shift;
        }
        let mut d = snap::grid3(raw, step);
        let flat = world_axis(n);
        if on(self) {
            let free = std::array::from_fn(|i| flat != Some(i));
            let (pulled, hit, guides) = m.targets.align(m.lo + raw, m.hi + raw, free, tol);
            for i in 0..3 {
                if hit[i] {
                    d[i] = raw[i] + pulled[i];
                }
            }
            self.guides = guides;
        }
        // Snapping each coordinate must not leave the plane.
        d - n * d.dot(n)
    }

    /// The still corner under the mouse, and the move that takes there the
    /// vertex that was grabbed.
    fn corner_under(&self, m: &Modal, v: &Vp, mouse: Pos2) -> Option<(Vec3, Vec3)> {
        let near = |pts: &mut dyn Iterator<Item = Vec3>, at: Pos2, tol: f32| {
            pts.filter_map(|p| v.project(p).map(|s| (s.distance(at), p))).filter(|d| d.0 <= tol).min_by(|a, b| a.0.total_cmp(&b.0)).map(|d| d.1)
        };
        let to = near(&mut m.targets.verts.iter().copied(), mouse, 12.0)?;
        let Body::Mesh(pieces) = &m.body else { return None };
        let grabbed = near(&mut pieces.iter().flat_map(|p| p.moved.iter().map(|i| p.base.v[*i as usize])), m.from, f32::MAX)?;
        Some((to - grabbed, to))
    }

    // ---- writing to the scene ----------------------------------------------

    /// Puts what is being changed in this pose, always from where it started.
    fn modal_put(&mut self, m: &mut Modal, pose: &Pose) -> Result<(), &'static str> {
        let pivot = m.pivot();
        let local = matches!(m.lock, Lock::Axis(_, true) | Lock::Plane(_, true)) || !m.mesh();
        let axes = if local { m.own } else { [Vec3::X, Vec3::Y, Vec3::Z] };
        match &m.body {
            Body::Parts(starts) => {
                let glide = starts.len() <= 400;
                for s in starts {
                    let Some(p) = self.scene.part_mut(s.id) else { continue };
                    if glide {
                        self.fx.glide(s.id, crate::fx::Pose::of(p), true);
                    }
                    (p.pos, p.rot, p.size) = (s.pos, s.rot, s.size);
                    match m.op {
                        Op::Move => p.pos += pose.shift,
                        Op::Rotate => {
                            p.pos = pivot + pose.turn * (s.pos - pivot);
                            p.rot = (pose.turn * s.rot).normalize();
                        }
                        Op::Scale => (p.pos, p.size) = stretched(s, pivot, axes, pose.scale),
                        _ => {}
                    }
                }
                if m.op == Op::Move {
                    self.follow_moved(pose.shift);
                }
            }
            Body::Mesh(pieces) => {
                let mut made: Vec<(usize, Made)> = Vec::new();
                for p in pieces {
                    let mut out = p.base.clone();
                    let edit = m.kept.as_ref().and_then(|e| e.items.get(p.item).map(|i| (i, e.mode)));
                    match m.op {
                        Op::Slide => {
                            for (i, a, b) in &p.rails {
                                let to = if pose.amount < 0.0 { *a } else { *b };
                                out.v[*i as usize] = p.base.v[*i as usize].lerp(to, pose.amount.abs());
                            }
                        }
                        Op::Inset | Op::Bevel | Op::Chamfer => {
                            let Some((it, mode)) = edit else { continue };
                            let r = match m.op {
                                Op::Inset => meshops::inset(&p.base, &it.faces, pose.amount, 0.0, m.each)?,
                                Op::Bevel => meshops::bevel(&p.base, &it.edges_in(&p.base, mode), pose.amount, m.count, m.clamp)?,
                                _ => meshops::bevel_verts(&p.base, &it.touched(&p.base, mode), pose.amount, m.clamp)?,
                            };
                            made.push((p.item, r));
                            continue;
                        }
                        Op::LoopCut => {
                            if let Some(r) = m.ring.filter(|r| r.placed && r.item == p.item) {
                                made.push((p.item, meshops::loop_cut(&p.base, r.edge, m.count, pose.amount)?));
                            }
                            continue;
                        }
                        _ => {
                            for i in &p.moved {
                                let d = p.base.v[*i as usize] - pivot;
                                let grown = (0..3).map(|k| axes[k] * (d.dot(axes[k]) * pose.scale[k])).sum::<Vec3>();
                                out.v[*i as usize] = pivot + pose.turn * grown + pose.shift;
                            }
                        }
                    }
                    if let Some(q) = self.scene.part_mut(p.part) {
                        q.set_mesh(&out);
                    }
                }
                for (item, r) in made {
                    self.put_made(item, r);
                }
            }
        }
        self.dirty_dyn = true;
        self.modified = true;
        Ok(())
    }

    // ---- loop cut ----------------------------------------------------------

    /// Choosing the ring and sliding it. Returns true once it is chosen.
    fn loop_input(&mut self, m: &mut Modal, inp: &In, v: &Vp, mouse: Pos2) -> bool {
        let Body::Mesh(pieces) = &m.body else { return false };
        if let Some(r) = m.ring.filter(|r| r.placed) {
            let Some(p) = pieces.iter().find(|p| p.item == r.item) else { return false };
            let (a, b) = (p.base.v[r.edge.0 as usize], p.base.v[r.edge.1 as usize]);
            let typed = number(&m.typed);
            // Half the way between two cuts is as far as they can go.
            m.to.amount = typed.unwrap_or_else(|| slide_along(v, (a + b) * 0.5, a, b, m.from, mouse)).clamp(-0.98, 0.98);
            self.measure = Some(trf!("{} cuts · {:.0}%", "{} cortes · {:.0}%", m.count, m.to.amount * 100.0));
            return true;
        }
        let (ro, rd) = self.cam.ray(v.ndc(mouse), v.aspect);
        let found = self.element_at(Elem::Edge, v, mouse, ro, rd);
        m.ring = match found {
            Some((item, El::E(edge))) => Some(Ringed { item, edge, placed: false }),
            _ => None,
        };
        self.measure = Some(if m.count == 1 { tr!("1 cut (mouse wheel)", "1 corte (roda do mouse)").to_string() } else { trf!("{} cuts (mouse wheel)", "{} cortes (roda do mouse)", m.count) });
        let Some(r) = m.ring else { return false };
        let Some(p) = pieces.iter().find(|p| p.item == r.item) else { return false };
        if let Ok(cut) = meshops::loop_cut(&p.base, r.edge, m.count, 0.0) {
            self.guides = cut.edges.iter().map(|(a, b)| Guide { a: cut.m.v[*a as usize], b: cut.m.v[*b as usize] }).collect();
            if inp.p_pressed {
                m.ring = Some(Ringed { placed: true, ..r });
                m.from = mouse;
                // Shown right away, even before it slides.
                m.shown.amount = 1e-4;
                self.sound(Sfx::Cut, 1.0);
            }
        }
        false
    }

    // ---- knife -------------------------------------------------------------

    /// Point under the mouse on the parts being edited, pulled to their
    /// corners, the middle of their edges and the grid; and the face there.
    fn knife_point(&mut self, inp: &In, v: &Vp, mouse: Pos2) -> Option<(Vec3, Vec3)> {
        let (ro, rd) = self.cam.ray(v.ndc(mouse), v.aspect);
        let ids: Vec<Id> = self.edit.as_ref()?.items.iter().map(|i| i.part).collect();
        let parts: Vec<&Part> = ids.iter().filter_map(|id| self.scene.part(*id)).collect();
        let hit = parts.iter().filter_map(|p| p.ray(ro, rd)).min_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f32, Vec3)> = None;
        for p in &parts {
            let w = p.world_verts();
            let mids = p.shape.mesh().edges().into_iter().map(|(a, b)| (w[a as usize] + w[b as usize]) * 0.5).collect::<Vec<_>>();
            for q in w.iter().chain(&mids) {
                if let Some(s) = v.project(*q) {
                    let d = s.distance(mouse);
                    if d < 11.0 && best.map_or(true, |b| d < b.0) {
                        best = Some((d, *q));
                    }
                }
            }
        }
        let n = hit.map_or(-self.cam.forward(), |h| h.1);
        if let Some((_, q)) = best {
            self.mark = Some(Mark::Vertex(q));
            return Some((q, n));
        }
        let (t, n) = hit?;
        let p = ro + rd * t;
        let g = snap::grid3(p, self.grid_step(inp.mods.command));
        // Along the face only.
        Some((g - n * (g - p).dot(n), n))
    }

    fn knife_input(&mut self, inp: &In, v: &Vp, mouse: Pos2, now: f64) {
        let at = self.knife_point(inp, v, mouse);
        let Some(m) = &mut self.modal else { return };
        let keep = [tr!("cut in two", "cortar em duas partes"), tr!("remove one side", "tirar um lado"), tr!("remove the other side", "tirar o outro lado")][m.keep as usize];
        self.measure = Some(trf!("Knife: {} · X changes", "Faca: {} · X troca", keep));
        let Some((p, n)) = at else { return };
        let Some((a, na)) = m.cut_from else {
            self.cursor_pt = Some(p);
            if inp.p_pressed {
                m.cut_from = Some((p, n));
                self.sound(Sfx::Snap, 1.0);
            }
            return;
        };
        self.guides = vec![Guide { a, b: p }];
        let side = (p - a).cross(na).normalize_or_zero();
        if side == Vec3::ZERO {
            return;
        }
        let k = m.keep;
        let Body::Mesh(pieces) = &m.body else { return };
        for q in pieces {
            self.guides.extend(meshops::knife_lines(&q.base, a, side).into_iter().map(|(a, b)| Guide { a, b }));
        }
        if !inp.p_pressed {
            return;
        }
        let (dir, how) = match k {
            0 => (side, KnifeKeep::Both),
            1 => (side, KnifeKeep::Front),
            _ => (-side, KnifeKeep::Front),
        };
        let cut: Vec<(usize, Made)> = pieces.iter().filter_map(|q| meshops::knife(&q.base, a, dir, how).ok().map(|r| (q.item, r))).collect();
        let Some(m) = self.modal.take() else { return };
        if cut.is_empty() {
            self.say(tr!("The cut does not go through the part.", "O corte não atravessa a peça."), true, now);
            return;
        }
        if let Some(e) = &mut self.edit {
            e.mode = Elem::Edge;
            e.items.iter_mut().for_each(|i| i.clear());
        }
        for (item, r) in cut {
            self.put_made(item, r);
        }
        self.scene_changed_from(m.before);
        self.sound(Sfx::Cut, 1.0);
    }

    // ---- mirror ------------------------------------------------------------

    fn mirror_now(&mut self, axis: usize, now: f64) {
        let Some(m) = self.modal.take() else { return };
        let n = [Vec3::X, Vec3::Y, Vec3::Z][axis];
        match &m.body {
            Body::Mesh(pieces) => {
                // What is picked, or the whole mesh when nothing is.
                let some = pieces.iter().any(|p| !p.moved.is_empty());
                let mid = if some { m.mid } else { self.scene.bounds(&pieces.iter().map(|p| p.part).collect::<Vec<_>>()).map_or(m.mid, |(lo, hi)| (lo + hi) * 0.5) };
                for p in pieces {
                    let mut out = p.base.clone();
                    if some && p.moved.len() < p.base.v.len() {
                        for i in &p.moved {
                            let q = &mut out.v[*i as usize];
                            *q -= n * (2.0 * (*q - mid).dot(n));
                        }
                    } else {
                        out = meshops::mirror(&out, mid, n);
                    }
                    if let Some(q) = self.scene.part_mut(p.part) {
                        q.set_mesh(&out);
                    }
                }
            }
            Body::Parts(starts) => {
                let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
                let made = self.made_among(&ids);
                for s in starts {
                    if let Some(p) = self.scene.part_mut(s.id) {
                        p.mirror(m.mid, axis);
                    }
                }
                for (id, old) in &made {
                    self.mirror_made(*id, old, m.mid, axis);
                }
                self.landed(&ids, now);
            }
        }
        self.scene_changed_from(m.before);
        self.sound(Sfx::Turn, 1.0);
    }

    // ---- what is shown -----------------------------------------------------

    /// For the sounds and for smoothing.
    pub fn modal_handling(&self) -> Option<Handling> {
        let m = self.modal.as_ref()?;
        Some(match m.op {
            Op::Rotate => Handling::Turn,
            Op::Scale | Op::Inset | Op::Bevel | Op::Chamfer => Handling::Stretch,
            Op::Knife | Op::Mirror => Handling::None,
            Op::LoopCut if m.ring.map_or(true, |r| !r.placed) => Handling::None,
            _ => Handling::Move,
        })
    }

    /// Lines through the pivot for the axes the gesture is held to.
    pub fn modal_axes(&self) -> Vec<(Vec3, Vec3, usize)> {
        let Some(m) = &self.modal else { return Vec::new() };
        let c = m.pivot() + if m.op == Op::Move { m.to.shift } else { Vec3::ZERO };
        match m.lock {
            Lock::Axis(i, l) => vec![(c, m.axis(i, l), i)],
            Lock::Plane(i, l) => vec![(c, m.axis((i + 1) % 3, l), (i + 1) % 3), (c, m.axis((i + 2) % 3, l), (i + 2) % 3)],
            Lock::Along(n) => vec![(c, n, 3)],
            Lock::None => Vec::new(),
        }
    }

    /// The point a turn or a scale goes around.
    pub fn modal_anchor(&self) -> Option<Vec3> {
        self.modal.as_ref().filter(|m| matches!(m.op, Op::Rotate | Op::Scale) && !m.drag).map(|m| m.pivot())
    }

    /// What the keys do during the gesture, one thing between each " · ".
    pub fn modal_hint(&self) -> Option<String> {
        let m = self.modal.as_ref()?;
        let end = tr!("click or Enter confirms · right-click or Esc cancels", "clique ou Enter confirma · botão direito ou Esc cancela");
        let own = match m.op {
            Op::Move if m.mesh() => tr!("X, Y, Z lock an axis · Shift + axis locks the other two · type a number for an exact distance · over a corner it snaps to it · G again slides along the edges · Ctrl inverts the grid", "X, Y, Z travam o eixo · Shift + eixo trava os outros dois · digite um número para a distância exata · sobre um canto ele encaixa · G de novo desliza pelas arestas · Ctrl inverte a grade"),
            Op::Move => tr!("X, Y, Z lock an axis · Shift + axis locks the other two · type a number for an exact distance · Ctrl inverts the grid · Alt ignores the guides · R rotates, T scales", "X, Y, Z travam o eixo · Shift + eixo trava os outros dois · digite um número para a distância exata · Ctrl inverte a grade · Alt ignora as guias · R gira, T escala"),
            Op::Rotate => tr!("X, Y, Z choose the axis · R again turns freely · type the degrees · Ctrl inverts the snap", "X, Y, Z escolhem o eixo · R de novo gira livre · digite os graus · Ctrl inverte o encaixe"),
            Op::Scale => tr!("X, Y, Z lock an axis · Shift + axis locks the other two · type the factor · Ctrl inverts the grid", "X, Y, Z travam o eixo · Shift + eixo trava os outros dois · digite o fator · Ctrl inverte a grade"),
            Op::Extrude => tr!("Move the mouse to pull the new part out · X, Y, Z change the direction · type a number for an exact distance", "Mova o mouse para puxar a parte nova · X, Y, Z trocam a direção · digite um número para a distância exata"),
            Op::Inset => tr!("Move towards the middle to make it wider · I: each face on its own · type the width", "Mova para o meio para alargar · I: cada face separada · digite a largura"),
            Op::Bevel => tr!("Move away from the middle to make it wider · mouse wheel: segments · C removes the limit · type the width", "Afaste o mouse do meio para alargar · roda do mouse: segmentos · C tira o limite · digite a largura"),
            Op::Chamfer => tr!("Move away from the middle to cut more · C removes the limit · type the width", "Afaste o mouse do meio para cortar mais · C tira o limite · digite a largura"),
            Op::LoopCut if m.ring.map_or(false, |r| r.placed) => tr!("Move to slide the cut · right-click leaves it in the middle · Esc cancels", "Mova para deslizar o corte · botão direito deixa no meio · Esc cancela"),
            Op::LoopCut => tr!("Point at an edge and click · mouse wheel: number of cuts", "Aponte para uma aresta e clique · roda do mouse: quantidade de cortes"),
            Op::Slide => tr!("Move to slide along the neighboring edges · type a number from -1 to 1", "Mova para deslizar pelas arestas vizinhas · digite um número de -1 a 1"),
            Op::Knife => tr!("Click two points: the cut goes straight through the part · X: keep both sides or only one · Ctrl inverts the grid", "Clique em dois pontos: o corte atravessa a peça · X: manter os dois lados ou só um · Ctrl inverte a grade"),
            Op::Mirror => tr!("X, Y or Z: mirror across that axis", "X, Y ou Z: espelhar nesse eixo"),
        };
        Some(if m.op == Op::LoopCut && m.ring.map_or(false, |r| r.placed) { own.to_string() } else { format!("{own} · {end}") })
    }
}

/// The world axis closest to this direction, keeping its sense, when it is
/// close enough; otherwise the direction itself.
fn axis_near(d: Vec3) -> Vec3 {
    let a = d.abs();
    let i = (0..3).max_by(|x, y| a[*x].total_cmp(&a[*y])).unwrap();
    if a[i] > 0.8 {
        Vec3::ZERO.with_axis(i, d[i].signum())
    } else {
        d
    }
}

/// How far along the way from `p` to `b` (or back to `a`, negative) the
/// mouse went on the screen.
fn slide_along(v: &Vp, p: Vec3, a: Vec3, b: Vec3, from: Pos2, mouse: Pos2) -> f32 {
    let (Some(p), Some(a), Some(b)) = (v.project(p), v.project(a), v.project(b)) else { return 0.0 };
    let d = mouse - from;
    let t = |to: Pos2| {
        let l = to - p;
        d.dot(l) / l.length_sq().max(16.0)
    };
    let (ta, tb) = (t(a), t(b));
    if tb >= ta { tb.max(0.0) } else { -ta.max(0.0) }
}

trait WithAxis {
    fn with_axis(self, i: usize, v: f32) -> Vec3;
}

impl WithAxis for Vec3 {
    fn with_axis(mut self, i: usize, v: f32) -> Vec3 {
        self[i] = v;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_numbers() {
        for (s, n) in [("3", Some(3.0)), ("-2.5", Some(-2.5)), ("1,25", Some(1.25)), (".5", Some(0.5)), ("", None), ("-", None)] {
            assert_eq!(number(s), n, "{s}");
        }
    }

    #[test]
    fn scaling_lands_on_the_grid() {
        assert!((snap_factor(1.3, 4.0, 1.0) - 1.25).abs() < 1e-5);
        assert!((snap_factor(0.01, 4.0, 1.0) - 0.25).abs() < 1e-5, "never disappears");
        assert_eq!(snap_factor(1.3, 4.0, 0.0), 1.3);
    }

    #[test]
    fn the_pose_glides_and_ends_exactly_there() {
        let to = Pose { shift: Vec3::new(4.0, 0.0, -2.0), turn: Quat::from_rotation_y(1.0), scale: Vec3::splat(2.0), amount: 0.5 };
        let mut p = Pose::REST;
        assert!(!p.toward(&to, 0.4));
        assert!(p.shift.x > 1.0 && p.shift.x < 4.0);
        assert!((0..60).any(|_| p.toward(&to, 0.4)));
        assert_eq!(p, to);
    }
}
