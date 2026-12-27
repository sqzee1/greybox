//! 3D viewport: camera, selection, gizmos and everything that is drawn.

use crate::app::{Act, App, FlatPart, Tool};
use crate::audio::Sfx;
use crate::camera::View;
use crate::editmesh::{El, Elem};
use crate::fx::Pose;
use crate::keys::Cmd;
use crate::layout::{self, Align, Plane};
use crate::materials::Library;
use crate::panels;
use crate::render::{self, push_seg, FrameParams, MeshBuf, Seg, Vtx};
use crate::solids::{Inst, Insts, Solids};
use crate::scene::*;
use crate::snap::{self, Mark, Targets};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use glam::{Affine3A, Mat4, Quat, Vec2, Vec3};

/// Range of the fly speed (units per second), shared with the settings window.
pub const CAM_SPEED_MIN: f32 = 4.0;
pub const CAM_SPEED_MAX: f32 = 400.0;
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::sync::Arc;

pub struct Hit {
    pub id: Id,
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Clone)]
pub struct Start {
    pub id: Id,
    pub pos: Vec3,
    pub rot: Quat,
    pub size: Vec3,
}

#[derive(Clone, Copy, PartialEq)]
pub enum AxisKind {
    Move,
    Scale,
    Rotate,
}

pub struct AxisDrag {
    pub kind: AxisKind,
    idx: usize,
    pub dir: Vec3,
    sign: f32,
    t0: f32,
    value: f32,
    pub starts: Vec<Start>,
    single: bool,
    center: Vec3,
    half: Vec3,
    pub pushed: bool,
    /// The part was created by this drag, one step thick, with Shift held.
    fresh: bool,
    /// Scale keys held at the last update: (both sides, keep proportions).
    keys: (bool, bool),
    pub targets: Rc<Targets>,
    /// Middle of the box around what is moved, when it started.
    home: Vec3,
    /// Where the button went down; none once the mouse has really left there.
    press: Option<Pos2>,
}

/// A part after a scale drag: the selection is stretched by `f` along each
/// axis of the gizmo, around `anchor`. With a turned part the stretch is
/// spread over its own axes, since a part can only grow along them.
pub fn stretched(s: &Start, anchor: Vec3, axes: [Vec3; 3], f: Vec3) -> (Vec3, Vec3) {
    let grow = |v: Vec3| axes[0] * (v.dot(axes[0]) * f.x) + axes[1] * (v.dot(axes[1]) * f.y) + axes[2] * (v.dot(axes[2]) * f.z);
    let m = glam::Mat3::from_quat(s.rot);
    let size = s.size * Vec3::new(grow(m.x_axis).length(), grow(m.y_axis).length(), grow(m.z_axis).length());
    (anchor + grow(s.pos - anchor), size.max(Vec3::splat(MIN_SIZE)))
}

pub enum Drag {
    None,
    Look,
    Pan { dist: f32 },
    /// `was`: what is under the mouse was already selected.
    Press { start: Pos2, hit: Option<(Vec3, Id)>, toggle_off: Option<Id>, was: bool },
    BoxSelect { start: Pos2 },
    /// `lead` is the rotation of the part the mouse grabbed.
    Free { starts: Vec<Start>, grab: Vec3, center0: Vec3, half: Vec3, lead: Quat, pushed: bool, targets: Rc<Targets> },
    Axis(AxisDrag),
    /// Layout drawing: `plane` is the face (wall, ceiling) when it is not the ground.
    /// With a `frame`, everything is drawn in that frame's own space.
    /// `on`: the part it was started over. `rise`: the base is done and the
    /// mouse, with no button held, pulls the height until the next click.
    Draw { start: Vec3, y: f32, plane: Option<Plane>, frame: Option<Align>, on: Option<Id>, rise: Option<crate::drawing::Rise> },
    /// Pressed on an element of a mesh; `was`: it was already picked.
    EditPress { start: Pos2, el: Option<(usize, El)>, was: bool },
    /// Pulling the corner where these walls meet: each as it was, and whether
    /// it is its second point that moves.
    WallEnd { before: Scene, at: Vec3, to: Vec3, walls: Vec<(Id, Part, bool)>, targets: Rc<Targets>, pushed: bool },
    /// Pulling a point of a wall or fence.
    RunPoint(Box<crate::drawing::RunDrag>),
    /// Sweeping with the preset brush.
    Brush(Box<crate::brush::Stroke>),
    /// Pressed on a door or window: a click selects it, moving the mouse starts carrying it.
    OpenPress { start: Pos2, id: Id, idx: usize },
    /// Carrying a door or window to another spot. `before` is the scene with
    /// the opening still in place and `off` keeps it from jumping under the mouse.
    /// `tilted`: it follows a turned part, and keeps doing so wherever it goes.
    /// `from`: the part it was in. `solid`: it is a solid door, and which.
    Opening { before: Scene, from: Id, name: String, neg: Part, door: bool, off: Vec2, tilted: bool, solid: Option<Tree> },
    /// Pulling one side of a cut, or how deep it goes.
    OpenSize(Box<crate::cuts::SizeDrag>),
    /// Drawing a door or window from this point of that part. `big`: the mouse
    /// left the point, so it is as large as what was drawn and not the usual size.
    OpenDraw { on: Id, start: Vec3, n: Vec3, aligned: bool, press: Pos2, big: bool },
}

impl Drag {
    /// Has it moved anything yet?
    pub fn changed(&self) -> bool {
        match self {
            Drag::Free { pushed, .. } | Drag::WallEnd { pushed, .. } => *pushed,
            Drag::Axis(d) => d.pushed,
            Drag::RunPoint(d) => d.pushed,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Handling {
    #[default]
    None,
    Move,
    Stretch,
    Turn,
}

pub struct In {
    pub pos: Option<Pos2>,
    pub delta: egui::Vec2,
    pub p_pressed: bool,
    pub p_down: bool,
    pub s_pressed: bool,
    pub s_down: bool,
    /// The right button was clicked: pressed and let go without looking around.
    pub s_click: bool,
    pub m_pressed: bool,
    pub m_down: bool,
    pub scroll: f32,
    pub raw_scroll: f32,
    pub mods: egui::Modifiers,
    /// The key that makes what is drawn or dragged follow the part under the mouse.
    pub align: bool,
    pub dt: f32,
}

pub struct Vp {
    pub rect: Rect,
    pub m: Mat4,
    pub aspect: f32,
}

impl Vp {
    pub fn project(&self, p: Vec3) -> Option<Pos2> {
        let c = self.m * p.extend(1.0);
        if c.w <= 1e-4 {
            return None;
        }
        Some(pos2(
            self.rect.left() + (c.x / c.w * 0.5 + 0.5) * self.rect.width(),
            self.rect.top() + (0.5 - c.y / c.w * 0.5) * self.rect.height(),
        ))
    }

    pub fn ndc(&self, p: Pos2) -> Vec2 {
        Vec2::new(
            (p.x - self.rect.left()) / self.rect.width() * 2.0 - 1.0,
            1.0 - (p.y - self.rect.top()) / self.rect.height() * 2.0,
        )
    }
}

struct Frame {
    center: Vec3,
    axes: [Vec3; 3],
    half: Vec3,
    single: bool,
}

struct Handle {
    idx: usize,
    dir: Vec3,
    a: Vec3,
    b: Vec3,
}

pub const AXIS_COLORS: [Color32; 3] = [Color32::from_rgb(232, 76, 82), Color32::from_rgb(76, 176, 96), Color32::from_rgb(66, 142, 255)];
pub const HOT: Color32 = Color32::from_rgb(255, 214, 72);

pub fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_sq();
    let t = if l2 < 1e-6 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
    (a + ab * t).distance(p)
}

/// Parameter along the line (lo + s·ld) of the point closest to the ray.
pub fn line_param(ro: Vec3, rd: Vec3, lo: Vec3, ld: Vec3) -> f32 {
    let w = lo - ro;
    let (a, b, c) = (ld.dot(ld), ld.dot(rd), rd.dot(rd));
    let (d, e) = (ld.dot(w), rd.dot(w));
    let den = a * c - b * b;
    if den.abs() < 1e-6 {
        0.0
    } else {
        (b * e - c * d) / den
    }
}

pub fn axis_snap(n: Vec3) -> Vec3 {
    let a = n.abs();
    let m = a.max_element();
    if m > 0.96 {
        let mut out = Vec3::ZERO;
        for i in 0..3 {
            if a[i] == m {
                out[i] = n[i].signum();
                break;
            }
        }
        out
    } else {
        n
    }
}

/// Snaps the free axes of an offset for a box (its middle and half size), to
/// the parts around before the grid.
fn settle(raw: Vec3, free: [bool; 3], b: (Vec3, Vec3), step: f32, tol: f32, around: Option<&Targets>) -> (Vec3, Vec<snap::Guide>) {
    let mut d = Vec3::from_array(std::array::from_fn(|i| if free[i] { snap::grid(raw[i], step) } else { raw[i] }));
    let Some(t) = around else { return (d, Vec::new()) };
    let c = b.0 + raw;
    let (p, hit, guides) = t.align(c - b.1, c + b.1, free, tol);
    for i in 0..3 {
        if hit[i] {
            d[i] = raw[i] + p[i];
        }
    }
    (d, guides)
}

/// Takes a tree drawn in a frame's own space out to the world.
pub fn place(mut t: Tree, frame: &Option<Align>) -> Tree {
    if let Some(f) = frame {
        f.apply(&mut t);
    }
    t
}

fn rgba(c: [u8; 3], a: u8) -> [u8; 4] {
    [c[0], c[1], c[2], a]
}

fn col(c: Color32, a: u8) -> [u8; 4] {
    [c.r(), c.g(), c.b(), a]
}

/// How a part shows its material: which one, tiles per stud, turn and whether
/// the color of the part goes over it.
#[derive(Clone, Copy)]
struct Dress {
    mat: u32,
    k: f32,
    turn: f32,
    tint: bool,
}

/// What is about to be drawn: triangles in place and parts made of shared
/// meshes, for each batch.
struct Heap<'a> {
    bufs: [MeshBuf; render::BATCHES],
    insts: [Insts; render::BATCHES],
    tris: [usize; render::BATCHES],
    solids: &'a mut Solids,
    /// The shape changes all the time: a shared mesh would not last.
    brief: bool,
}

impl Heap<'_> {
    /// Adds a part to a batch. `tone` and `xf` as in `push_part`; `plain`:
    /// `tone` leaves the colors as they are.
    fn put(&mut self, batch: usize, p: &Part, tone: &dyn Fn([u8; 3]) -> [u8; 4], plain: bool, xf: Option<Affine3A>, dress: Option<Dress>) {
        let grad = p.grad.is_some() && !p.negative && dress.is_none_or(|d| d.tint);
        // Colors that change on the way cannot come from the mesh.
        let shared = if self.brief || grad && !plain { None } else { self.solids.of(p, grad) };
        let Some((solid, tris)) = shared else { return push_part(p, tone, xf, dress, &mut self.bufs[batch]) };
        let mesh = p.shape.mesh();
        let mut kind = if dress.is_some_and(|d| d.tint) { render::TINTED } else { 0 };
        let mut uv = dress.map_or([0.0; 2], |d| [d.k, d.turn]);
        if let Some(s) = &mesh.skin {
            if !s.nrm.is_empty() {
                kind |= render::HAS_NORMAL;
            }
            if let Some(d) = dress.filter(|_| !s.uv.is_empty()) {
                // The pattern of the model itself: only the scale of the part counts.
                let k = p.mat.as_ref().map_or(1.0, |m| 1.0 / m.scale.max(0.01));
                kind |= render::HAS_UV;
                uv = [d.turn.cos() * k, d.turn.sin() * k];
            }
        }
        self.insts[batch].push(dress.map(|d| d.mat), solid, Inst::new(p, xf, tone(p.color), grad, kind, uv));
        self.tris[batch] += tris;
    }
}

/// `tone`: what a color of the part turns into here. `xf` moves the part from
/// where it is, while it is being animated.
fn push_part(part: &Part, tone: &dyn Fn([u8; 3]) -> [u8; 4], xf: Option<Affine3A>, dress: Option<Dress>, buf: &mut MeshBuf) {
    let color = tone(part.color);
    let grad = part.grad.as_deref().filter(|_| !part.negative && dress.is_none_or(|d| d.tint));
    let mesh = part.shape.mesh();
    let base = buf.verts.len() as u32;
    let goff = part.rot.inverse() * part.pos;
    let kind = if dress.is_some_and(|d| d.tint) { render::TINTED } else { 0 };
    let laid = dress.map_or([0.0; 2], |d| [d.k, d.turn]);
    let lane = dress.map(|d| d.mat);
    if let Some(skin) = &mesh.skin {
        // An imported model: every corner of a face is a point of its own.
        let corners: usize = mesh.faces.iter().map(|f| f.len()).sum();
        let (has_uv, has_nrm) = (skin.uv.len() == corners && dress.is_some(), skin.nrm.len() == corners);
        let kind = kind | if has_uv { render::HAS_UV } else { 0 } | if has_nrm { render::HAS_NORMAL } else { 0 };
        let inv = 1.0 / part.size.max(Vec3::splat(1e-6));
        let turn = dress.map_or(0.0, |d| d.turn);
        let (sin, cos) = turn.sin_cos();
        // The pattern of the model itself: only the scale of the part counts.
        let scale = part.mat.as_ref().map_or(1.0, |m| 1.0 / m.scale.max(0.01));
        let mut at = 0;
        let mut ring: Vec<u32> = Vec::new();
        buf.verts.reserve(corners);
        let from = buf.lane(lane).len();
        for f in &mesh.faces {
            let first = buf.verts.len() as u32;
            for (i, vi) in f.iter().enumerate() {
                let color = grad.map_or(color, |g| tone(g.at(mesh.verts[*vi as usize][g.axis()] + 0.5)));
                let l = mesh.verts[*vi as usize] * part.size;
                let mut w = part.pos + part.rot * l;
                if let Some(m) = &xf {
                    w = m.transform_point3(w);
                }
                let mut nrm = [0, 0, 0, kind];
                if has_nrm {
                    let n = skin.nrm[at + i];
                    let n = Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32) * inv;
                    let n = (part.rot * n).normalize_or_zero() * 127.0;
                    nrm = [n.x as i8, n.y as i8, n.z as i8, kind];
                }
                let uv = if has_uv {
                    let [u, v] = skin.uv[at + i];
                    [(u * cos - v * sin) * scale, (u * sin + v * cos) * scale]
                } else {
                    laid
                };
                buf.verts.push(Vtx { pos: w.to_array(), grid: (l + goff).to_array(), color, nrm, uv });
            }
            ring.clear();
            ring.extend(0..f.len() as u32);
            let out = buf.lane(lane);
            if f.len() == 3 {
                out.extend([first, first + 1, first + 2]);
            } else {
                crate::mesh::split_face(&ring, |i| mesh.verts[f[i as usize] as usize] * part.size, |a, b, c| out.extend([first + a, first + b, first + c]));
            }
            at += f.len();
        }
        if mesh.open() {
            // Seen from behind as well.
            let out = buf.lane(lane);
            let back: Vec<u32> = out[from..].chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).collect();
            out.extend(back);
        }
        return;
    }
    let vert = |v: Vec3, color: [u8; 4]| {
        let l = v * part.size;
        let mut w = part.pos + part.rot * l;
        if let Some(m) = &xf {
            w = m.transform_point3(w);
        }
        Vtx { pos: w.to_array(), grid: (l + goff).to_array(), color, nrm: [0, 0, 0, kind], uv: laid }
    };
    if let Some(g) = grad {
        // The faces are cut where the colors change.
        let bands = g.bands();
        let mut tris = Vec::new();
        for f in &mesh.faces {
            let at = |i: u32| mesh.verts[i as usize];
            tris.clear();
            if f.len() == 4 && crate::mesh::is_convex(f, |i| at(i) * part.size) {
                tris.push(vec![at(f[0]), at(f[1]), at(f[2]), at(f[3])]);
            } else {
                crate::mesh::split_face(f, |i| at(i) * part.size, |a, b, c| tris.push(vec![at(a), at(b), at(c)]));
            }
            for ring in &tris {
                g.cut(&bands, ring, |pts, cols| {
                    let first = buf.verts.len() as u32;
                    buf.verts.extend(pts.iter().zip(cols).map(|(p, c)| vert(*p, tone(*c))));
                    let out = buf.lane(lane);
                    (2..pts.len() as u32).for_each(|i| out.extend([first, first + i - 1, first + i]));
                });
            }
        }
        return;
    }
    buf.verts.extend(mesh.verts.iter().map(|v| vert(*v, color)));
    let out = buf.lane(lane);
    for f in &mesh.faces {
        crate::mesh::split_face(f, |i| mesh.verts[i as usize] * part.size, |a, b, c| out.extend([base + a, base + b, base + c]));
    }
}

/// The material of a part as the 3D view needs it, and how solid it is. Asks
/// for the images of the material the first time it is seen.
fn dress(lib: &mut Library, p: &Part) -> (Option<Dress>, u8) {
    let Some(m) = &p.mat else { return (None, 255) };
    let Some(e) = lib.get(&m.id) else { return (None, 255) };
    let alpha = (e.mat.alpha.clamp(0.02, 1.0) * 255.0) as u8;
    let d = Dress { mat: 0, k: 1.0 / (e.mat.tile * m.scale).max(0.01), turn: m.turn.to_radians(), tint: m.tint || !e.own_color() };
    (lib.need(&m.id).map(|mat| Dress { mat, ..d }), alpha)
}

/// Every polygon edge of a part, for the wireframe: dark on light parts,
/// light on dark ones.
fn push_wire(part: &Part, out: &mut Vec<Seg>) {
    let [r, g, b] = part.color.map(|c| c as f32 / 255.0);
    let bright = !part.negative && 0.299 * r + 0.587 * g + 0.114 * b > 0.42;
    let color = if bright { [0, 0, 0, 165] } else { [255, 255, 255, 135] };
    let wv = part.world_verts();
    for (a, b) in part.shape.mesh().outline().iter().copied() {
        push_seg(out, wv[a as usize], wv[b as usize], color, 1.15);
    }
}

/// Moves the segments added since `from` along with an animated part.
fn move_segs(out: &mut [Seg], from: usize, xf: Option<Affine3A>) {
    if let Some(m) = xf {
        for s in &mut out[from..] {
            s.a = m.transform_point3(Vec3::from(s.a)).to_array();
            s.b = m.transform_point3(Vec3::from(s.b)).to_array();
        }
    }
}

/// Short thick strokes at the corners of a box, like the marks around a photo.
fn push_corners(out: &mut Vec<Seg>, c: Vec3, axes: [Vec3; 3], half: Vec3, color: [u8; 4], w: f32) {
    for i in 0..8 {
        let s = Vec3::new(if i & 1 != 0 { 1.0 } else { -1.0 }, if i & 2 != 0 { 1.0 } else { -1.0 }, if i & 4 != 0 { 1.0 } else { -1.0 });
        let p = c + axes[0] * (half.x * s.x) + axes[1] * (half.y * s.y) + axes[2] * (half.z * s.z);
        for k in 0..3 {
            let len = (half[k] * 0.44).min(1.25);
            push_seg(out, p, p - axes[k] * (s[k] * len), color, w);
        }
    }
}

fn push_box(out: &mut Vec<Seg>, c: Vec3, axes: [Vec3; 3], half: Vec3, color: [u8; 4], w: f32) {
    let corner = |i: usize| {
        c + axes[0] * if i & 1 != 0 { half.x } else { -half.x }
            + axes[1] * if i & 2 != 0 { half.y } else { -half.y }
            + axes[2] * if i & 4 != 0 { half.z } else { -half.z }
    };
    for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
        push_seg(out, corner(a), corner(b), color, w);
    }
}

fn push_outline(out: &mut Vec<Seg>, part: &Part, color: [u8; 4], w: f32) {
    if matches!(part.shape, Shape::Block) || part.merged.is_some() {
        push_box(out, part.pos, part.axes(), part.size * 0.5, color, w);
        return;
    }
    let m = part.shape.mesh();
    let wv = part.world_verts();
    for (a, b) in m.outline().iter().copied() {
        push_seg(out, wv[a as usize], wv[b as usize], color, w);
    }
}

impl App {
    pub fn snap(&self, v: f32) -> f32 {
        if self.cfg.move_snap_on && self.cfg.move_snap > 0.0 {
            (v / self.cfg.move_snap).round() * self.cfg.move_snap
        } else {
            v
        }
    }

    /// Has the mouse gone far enough from where it was pressed to be dragging,
    /// and not just clicking with an unsteady hand? A quick click gets more room.
    pub fn dragged(&self, from: Pos2, to: Pos2) -> bool {
        let quick = self.now - self.press_t < 0.16;
        from.distance(to) > self.cfg.drag_px * if quick { 2.0 } else { 1.0 }
    }

    pub fn pick(&self, ro: Vec3, rd: Vec3, skip_selected: bool) -> Option<Hit> {
        let _t = crate::clock::span("pick");
        let mut best: Option<(f32, Id, Vec3)> = None;
        let along = rd.normalize_or_zero();
        let balls = if self.dirty { &[][..] } else { &self.balls[..] };
        for (i, f) in self.flat.iter().enumerate() {
            if !f.pickable || (skip_selected && f.selected) {
                continue;
            }
            // Most parts are nowhere near the ray.
            if let Some((at, reach)) = balls.get(i) {
                let to = *at - ro;
                let ahead = to.dot(along);
                if to.length_squared() - ahead * ahead > *reach || ahead < 0.0 && ahead * ahead > *reach {
                    continue;
                }
            }
            let Some(p) = self.scene.part(f.id) else { continue };
            if let Some((t, n)) = p.ray(ro, rd) {
                if best.map_or(true, |b| t < b.0) {
                    best = Some((t, f.id, n));
                }
            }
        }
        best.map(|(t, id, n)| Hit { id, point: ro + rd * t, normal: n })
    }

    /// What a click on a part selects: the outermost model inside the model
    /// being edited, or the part itself (Alt).
    pub fn select_target(&self, part: Id, direct: bool) -> Id {
        let mut best = part;
        if direct {
            return best;
        }
        let mut cur = self.scene.node(part).parent;
        while cur != ROOT && cur != self.edit_root {
            if matches!(self.scene.node(cur).kind, Kind::Model) {
                best = cur;
            }
            cur = self.scene.node(cur).parent;
        }
        best
    }

    /// What a click selects, following the "model parts" mode: with it on a
    /// click goes straight to the part, and Alt does the opposite either way.
    pub fn click_target(&self, part: Id, alt: bool) -> Id {
        self.select_target(part, alt != self.cfg.pick_parts)
    }

    fn scene_dist(&self, ro: Vec3, rd: Vec3) -> f32 {
        if let Some(h) = self.pick(ro, rd, false) {
            return (h.point - ro).length();
        }
        if rd.y.abs() > 1e-4 {
            let t = -ro.y / rd.y;
            if t > 0.0 {
                return t.min(2000.0);
            }
        }
        30.0
    }

    pub fn starts(&self) -> Vec<Start> {
        self.selected_parts()
            .into_iter()
            .filter_map(|id| self.scene.part(id).map(|p| Start { id, pos: p.pos, rot: p.rot, size: p.size }))
            .collect()
    }

    fn gizmo_frame(&self) -> Option<Frame> {
        let parts = self.selected_parts();
        // The frame follows a part that is still gliding to its place.
        let shown = |id: Id, p: Vec3| self.fx.xf(id, self.now).map_or(p, |m| m.transform_point3(p));
        if parts.len() == 1 {
            let p = self.scene.part(parts[0])?;
            let center = shown(parts[0], p.pos);
            if !matches!(self.tool, Tool::Move | Tool::Rotate) || self.cfg.axis_local {
                return Some(Frame { center, axes: p.axes(), half: p.size * 0.5, single: true });
            }
            let (lo, hi) = p.aabb();
            return Some(Frame { center, axes: [Vec3::X, Vec3::Y, Vec3::Z], half: (hi - lo) * 0.5, single: true });
        }
        let (lo, hi) = self.shown_bounds(&parts)?;
        Some(Frame { center: (lo + hi) * 0.5, axes: [Vec3::X, Vec3::Y, Vec3::Z], half: (hi - lo) * 0.5, single: false })
    }

    /// The box around these parts where they are drawn, not where they will end up.
    fn shown_bounds(&self, ids: &[Id]) -> Option<(Vec3, Vec3)> {
        if !self.fx.moving() || ids.len() > 400 {
            return self.scene.bounds(ids);
        }
        ids.iter()
            .filter_map(|id| {
                let p = self.scene.part(*id)?;
                let (lo, hi) = p.aabb();
                let d = self.fx.gliding(*id).map_or(Vec3::ZERO, |m| m.transform_point3(p.pos) - p.pos);
                Some((lo + d, hi + d))
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// The balls on the faces of the selected part, in the Select tool:
    /// (axis, direction, point). The ends of a wall have balls of their own.
    fn face_balls(&self, v: &Vp) -> Vec<(usize, Vec3, Vec3)> {
        if self.tool != Tool::Select || self.edit.is_some() || self.open_sel.is_some() || self.modal.is_some() {
            return Vec::new();
        }
        let [id] = self.sel[..] else { return Vec::new() };
        let Some(p) = self.scene.part(id) else { return Vec::new() };
        // The points of a run say where it goes; a stretch of it has no sides to pull.
        if self.run_selected().is_some() {
            return Vec::new();
        }
        let wall = self.wall_selected().is_some();
        let center = self.fx.gliding(id).map_or(p.pos, |m| m.transform_point3(p.pos));
        let px = self.cam.world_per_px(center, v.rect.height());
        // Far away there is no room for them.
        if p.size.max_element() < 26.0 * px {
            return Vec::new();
        }
        let axes = p.axes();
        let flat = self.cam.is_ortho().then(|| self.cam.forward());
        (0..3)
            .filter(|i| !(wall && *i == 0) && flat.map_or(true, |f| axes[*i].dot(f).abs() < 0.9))
            .flat_map(|i| [1.0, -1.0].map(|s| (i, axes[i] * s, center + axes[i] * (s * (p.size[i] * 0.5 + 9.0 * px)))))
            .collect()
    }

    /// The ball under the mouse, the nearest one first.
    fn ball_at(&self, v: &Vp, mouse: Pos2) -> Option<usize> {
        let balls = self.face_balls(v);
        let eye = self.cam.eye();
        (0..balls.len())
            .filter(|i| v.project(balls[*i].2).map_or(false, |s| s.distance(mouse) < 10.0))
            .min_by(|a, b| balls[*a].2.distance(eye).total_cmp(&balls[*b].2.distance(eye)))
    }

    /// The point of the selected run under the mouse; after its points come the
    /// middles of its stretches.
    fn run_ball_at(&self, v: &Vp, mouse: Pos2) -> Option<usize> {
        if self.tool != Tool::Select || self.modal.is_some() {
            return None;
        }
        let (pts, mids) = self.run_balls();
        pts.iter().chain(&mids).position(|p| v.project(*p).map_or(false, |s| s.distance(mouse) < 11.0))
    }

    /// The end of the selected wall under the mouse.
    fn wall_ball_at(&self, v: &Vp, mouse: Pos2) -> Option<usize> {
        if self.tool != Tool::Select || self.modal.is_some() {
            return None;
        }
        self.wall_balls().iter().position(|p| v.project(*p).map_or(false, |s| s.distance(mouse) < 11.0))
    }

    /// Pulls a face by its ball. With Shift a new block comes out of it.
    fn grab_ball(&mut self, v: &Vp, i: usize, ro: Vec3, rd: Vec3, extrude: bool) -> Option<Drag> {
        let (idx, dir, _) = *self.face_balls(v).get(i)?;
        let id = *self.sel.first()?;
        let mut pushed = false;
        if extrude {
            let p = self.scene.part(id)?.clone();
            let step = self.grid_step(false).max(0.1);
            let name = self.scene.node(id).name.clone();
            let parent = self.scene.node(id).parent;
            let mut new = Part { shape: Shape::Block, merged: None, wall: None, ..p.clone() };
            new.size[idx] = step;
            new.pos = p.pos + dir * ((p.size[idx] + step) * 0.5);
            self.push_undo();
            pushed = true;
            let at = self.scene.index_in_parent(id);
            let new = self.scene.add(parent, Some(at + 1), &name, Kind::Part(new));
            self.set_sel(vec![new]);
            self.touch();
            self.relist(self.now);
            self.sound(Sfx::Extrude, 1.0);
        }
        let id = *self.sel.first()?;
        let p = self.scene.part(id)?;
        let (center, half, home) = (p.pos, p.size * 0.5, p.pos);
        Some(Drag::Axis(AxisDrag {
            kind: AxisKind::Scale,
            idx,
            dir,
            sign: 1.0,
            // A new part is as thick as the mouse went, and it already has a step.
            t0: line_param(ro, rd, center, dir) + if extrude { p.size[idx] } else { 0.0 },
            value: 0.0,
            starts: self.starts(),
            single: true,
            center,
            half,
            pushed,
            fresh: extrude,
            keys: (false, false),
            targets: self.targets(),
            home,
            press: (!extrude).then_some(self.mouse),
        }))
    }

    fn handles(&self, v: &Vp, f: &Frame) -> Vec<Handle> {
        let px = self.cam.world_per_px(f.center, v.rect.height());
        let mut out = Vec::new();
        for i in 0..3 {
            for s in [1.0, -1.0] {
                let dir = f.axes[i] * s;
                let (a, len) = match self.tool {
                    Tool::Move => (f.center + dir * (f.half[i] + 10.0 * px), 64.0),
                    _ => (f.center + dir * f.half[i], 30.0),
                };
                out.push(Handle { idx: i, dir, a, b: a + dir * (len * px) });
            }
        }
        out
    }

    fn ring_radius(&self, v: &Vp, f: &Frame) -> f32 {
        let px = self.cam.world_per_px(f.center, v.rect.height());
        (f.half.length() + 14.0 * px).max(48.0 * px)
    }

    fn ring_points(f: &Frame, i: usize, r: f32) -> Vec<Vec3> {
        let (u, w) = (f.axes[(i + 1) % 3], f.axes[(i + 2) % 3]);
        (0..=64)
            .map(|k| {
                let a = k as f32 / 64.0 * TAU;
                f.center + (u * a.cos() + w * a.sin()) * r
            })
            .collect()
    }

    /// Gizmo handle under the mouse: (axis index, direction).
    fn handle_at(&self, v: &Vp, f: &Frame, mouse: Pos2) -> Option<(usize, Vec3)> {
        let mut best: Option<(f32, usize, Vec3)> = None;
        match self.tool {
            Tool::Move | Tool::Scale => {
                for h in self.handles(v, f) {
                    let (Some(a), Some(b)) = (v.project(h.a), v.project(h.b)) else { continue };
                    let d = if self.tool == Tool::Move { seg_dist(mouse, a, b) } else { mouse.distance(b) };
                    if d < 10.0 && best.map_or(true, |x| d < x.0) {
                        best = Some((d, h.idx, h.dir));
                    }
                }
            }
            Tool::Rotate => {
                let r = self.ring_radius(v, f);
                for i in 0..3 {
                    let pts: Vec<Pos2> = Self::ring_points(f, i, r).iter().filter_map(|p| v.project(*p)).collect();
                    for w in pts.windows(2) {
                        let d = seg_dist(mouse, w[0], w[1]);
                        if d < 8.0 && best.map_or(true, |x| d < x.0) {
                            best = Some((d, i, f.axes[i]));
                        }
                    }
                }
            }
            _ => {}
        }
        best.map(|b| (b.1, b.2))
    }

    fn gizmo_hit(&mut self, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3) -> Option<Drag> {
        let f = self.gizmo_frame()?;
        let (idx, dir) = self.handle_at(v, &f, mouse)?;
        let home = self.scene.bounds(&self.selected_parts()).map_or(f.center, |(lo, hi)| (lo + hi) * 0.5);
        let kind = match self.tool {
            Tool::Move => AxisKind::Move,
            Tool::Scale => AxisKind::Scale,
            _ => AxisKind::Rotate,
        };
        let (t0, sign) = if kind == AxisKind::Rotate {
            let c = v.project(f.center).unwrap_or(v.rect.center());
            let to_cam = if self.cam.is_ortho() { -self.cam.forward() } else { (self.cam.pos - f.center).normalize_or_zero() };
            ((-(mouse.y - c.y)).atan2(mouse.x - c.x), if dir.dot(to_cam) >= 0.0 { 1.0 } else { -1.0 })
        } else {
            (line_param(ro, rd, f.center, dir), 1.0)
        };
        Some(Drag::Axis(AxisDrag {
            kind,
            idx,
            dir,
            sign,
            t0,
            value: 0.0,
            starts: self.starts(),
            single: f.single,
            center: f.center,
            half: f.half,
            pushed: false,
            fresh: false,
            keys: (false, false),
            targets: self.targets(),
            home,
            press: Some(mouse),
        }))
    }

    fn update_axis(&mut self, d: &mut AxisDrag, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3, mods: egui::Modifiers) {
        if let Some(p) = d.press {
            // A handle is grabbed on purpose, so it takes half of what a part does.
            if p.distance(mouse) < self.cfg.drag_px * 0.5 {
                return;
            }
            d.press = None;
        }
        let delta = match d.kind {
            AxisKind::Rotate => {
                let c = v.project(d.center).unwrap_or(v.rect.center());
                let a = (-(mouse.y - c.y)).atan2(mouse.x - c.x);
                snap::grid(((a - d.t0 + PI).rem_euclid(TAU) - PI) * d.sign, self.turn_step(mods.command))
            }
            _ => {
                let raw = line_param(ro, rd, d.center, d.dir) - d.t0;
                let step = self.grid_step(mods.command);
                let mut out = snap::grid(raw, step);
                // The side that moves lines up with the parts around.
                if let Some(i) = (0..3).find(|i| d.dir[*i].abs() > 0.999).filter(|_| self.cfg.guides && !(mods.alt && d.kind == AxisKind::Move)) {
                    let tol = self.pull(d.center, v, step);
                    let b = self.scene.bounds(&d.starts.iter().map(|s| s.id).collect::<Vec<_>>()).unwrap_or((d.center, d.center));
                    if d.kind == AxisKind::Move {
                        let free = std::array::from_fn(|k| k == i);
                        let e = (b.1 - b.0) * 0.5;
                        let c = d.home + d.dir * raw;
                        let (p, hit, g) = d.targets.align(c - e, c + e, free, tol);
                        if hit[i] {
                            out = raw + p.dot(d.dir);
                            self.guides = g;
                        }
                    } else {
                        let side = d.center[i] + d.dir[i] * (d.half[d.idx] + raw);
                        if let Some((at, g)) = d.targets.align_at(i, side, b, tol) {
                            out = (at - d.center[i]) * d.dir[i] - d.half[d.idx];
                            self.guides = vec![g];
                        } else {
                            // As long as another part around.
                            let from = d.center[i] - d.dir[i] * d.half[d.idx];
                            if let Some((at, g)) = d.targets.same_size(i, from, side, b, tol).filter(|_| !mods.shift) {
                                out = (at - d.center[i]) * d.dir[i] - d.half[d.idx];
                                self.alike.push(g);
                            }
                        }
                    }
                }
                out
            }
        };
        // Scale: only the dragged axis changes, however many parts are selected.
        // Shift grows both sides at once; Alt keeps the proportions (every axis follows).
        let sym = mods.shift && d.kind == AxisKind::Scale && !d.fresh;
        let whole = mods.alt && d.kind == AxisKind::Scale && !d.fresh;
        self.measure = Some(match d.kind {
            AxisKind::Rotate => format!("{:.0}°", delta.to_degrees()),
            AxisKind::Move => format!("{:+.2}", delta),
            AxisKind::Scale => format!("{:+.2}", delta * if sym { 2.0 } else { 1.0 }),
        });
        if delta == d.value && d.pushed && d.keys == (sym, whole) {
            return;
        }
        if delta == 0.0 && !d.pushed {
            return;
        }
        d.value = delta;
        d.keys = (sym, whole);
        if !d.pushed {
            self.push_undo();
            d.pushed = true;
            if d.kind == AxisKind::Move {
                let ids: Vec<Id> = d.starts.iter().map(|s| s.id).collect();
                self.begin_follow(&ids);
            }
        }
        let k = if sym { 2.0 } else { 1.0 };
        // The gizmo of one part follows that part; with several it follows the world.
        let axes = match (d.single, d.starts.first()) {
            (true, Some(s)) => {
                let m = glam::Mat3::from_quat(s.rot);
                [m.x_axis, m.y_axis, m.z_axis]
            }
            _ => [Vec3::X, Vec3::Y, Vec3::Z],
        };
        let ext = (d.half[d.idx] * 2.0).max(1e-3);
        let min = if d.fresh { 1.0 } else if d.single { MIN_SIZE / ext } else { 0.01 };
        let f = ((ext + delta * k) / ext).max(min);
        let mut by_axis = Vec3::ONE;
        by_axis[d.idx] = f;
        let factor = if whole { Vec3::splat(f) } else { by_axis };
        let anchor = if sym { d.center } else { d.center - d.dir * d.half[d.idx] };
        let glide = d.starts.len() <= 400;
        for s in &d.starts {
            let Some(p) = self.scene.part_mut(s.id) else { continue };
            if glide {
                self.fx.glide(s.id, Pose::of(p), true);
            }
            match d.kind {
                AxisKind::Move => p.pos = s.pos + d.dir * delta,
                AxisKind::Rotate => {
                    let q = Quat::from_axis_angle(d.dir, delta);
                    p.pos = d.center + q * (s.pos - d.center);
                    p.rot = (q * s.rot).normalize();
                }
                AxisKind::Scale => (p.pos, p.size) = stretched(s, anchor, axes, factor),
            }
        }
        if d.kind == AxisKind::Move {
            self.follow_moved(d.dir * delta);
        }
        self.dirty_dyn = true;
        self.modified = true;
    }

    fn begin_free(&mut self, grab: Vec3, part: Id) -> Drag {
        let starts = self.starts();
        let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
        let lead = self.scene.part(part).map_or(Quat::IDENTITY, |p| p.rot);
        match self.scene.bounds(&ids) {
            Some((lo, hi)) => Drag::Free { starts, grab, center0: (lo + hi) * 0.5, half: (hi - lo) * 0.5, lead, pushed: false, targets: self.targets() },
            None => Drag::None,
        }
    }

    /// Free drag with the align key held: the selection takes the rotation of
    /// the part under the mouse and rests on the face it points at. Returns
    /// the turn to apply and where the middle of the selection goes.
    fn align_drag(&mut self, ro: Vec3, rd: Vec3, starts: &[Start], grab: Vec3, center0: Vec3, lead: Quat) -> Option<(Quat, Vec3)> {
        let h = self.pick(ro, rd, true)?;
        let f = Align::on_face(self.scene.part(h.id)?, h.point, h.normal);
        self.hover = Some(h.id);
        // The closest way of lining the grabbed part up with the other one, so it is not flipped over.
        let turn = (f.rot * layout::quarter_turns(f.rot.inverse() * lead) * lead.inverse()).normalize();
        let inv = f.rot.inverse();
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for s in starts {
            let m = glam::Mat3::from_quat(inv * turn * s.rot);
            let e = m.x_axis.abs() * s.size.x * 0.5 + m.y_axis.abs() * s.size.y * 0.5 + m.z_axis.abs() * s.size.z * 0.5;
            let c = inv * (turn * (s.pos - center0));
            lo = lo.min(c - e);
            hi = hi.max(c + e);
        }
        let m = f.local(h.point);
        let g = inv * (turn * (center0 - grab));
        // Sits on the face, with its corner on that part's own grid.
        let mut p = Vec3::new(m.x + g.x, -lo.y, m.z + g.z);
        p.x += self.snap(p.x + lo.x) - (p.x + lo.x);
        p.z += self.snap(p.z + lo.z) - (p.z + lo.z);
        Some((turn, f.world(p)))
    }

    /// Offset for a free drag: slides over the surfaces under the mouse, and
    /// lines up with the parts around it, when there are any to look at.
    pub fn free_delta(&mut self, ro: Vec3, rd: Vec3, grab: Vec3, center0: Vec3, half: Vec3, step: f32, tol: f32, around: Option<&Targets>) -> Option<Vec3> {
        if self.cam.is_ortho() {
            let n = self.cam.forward();
            let p = ro + rd * ((grab - ro).dot(n) / rd.dot(n));
            let free: [bool; 3] = std::array::from_fn(|i| n[i].abs() < 0.5);
            let raw = Vec3::from_array(std::array::from_fn(|i| if free[i] { p[i] - grab[i] } else { 0.0 }));
            let (d, guides) = settle(raw, free, (center0, half), step, tol, around);
            self.guides = guides;
            return Some(self.push_out(center0 + d, half, free) - center0);
        }
        let (p, n) = match self.pick(ro, rd, true) {
            Some(h) => (h.point, h.normal),
            None => {
                if rd.y > -1e-4 || ro.y <= 0.0 {
                    return None;
                }
                (ro + rd * (-ro.y / rd.y), Vec3::Y)
            }
        };
        let n = axis_snap(n);
        let off = center0 - grab;
        let c = p + (off - n * off.dot(n)) + n * half.dot(n.abs());
        let mut d = c - center0;
        if n.abs().max_element() > 0.999 {
            let free: [bool; 3] = std::array::from_fn(|i| n[i].abs() < 0.5);
            let (to, guides) = settle(d, free, (center0, half), step, tol, around);
            self.guides = guides;
            d = to;
            d = self.push_out(center0 + d, half, free) - center0;
        }
        Some(d)
    }

    /// With "Collide" on, pushes the dragged box out of neighboring parts,
    /// sliding it along the free axes until it sits flush against them.
    fn push_out(&self, mut c: Vec3, half: Vec3, free: [bool; 3]) -> Vec3 {
        const EPS: f32 = 0.02;
        if !self.cfg.collide {
            return c;
        }
        for _ in 0..4 {
            let mut moved = false;
            for f in &self.flat {
                if !f.pickable || f.selected {
                    continue;
                }
                let Some(p) = self.scene.part(f.id) else { continue };
                // Only straight parts: ramps, edited meshes and rotated parts do not block.
                let straight = p.axes().iter().all(|a| a.abs().max_element() > 0.999);
                // Blocks and unions stop the drag at their box; slopes do not.
                let boxy = matches!(p.shape, Shape::Block) || p.merged.is_some();
                if p.negative || !straight || !boxy {
                    continue;
                }
                // Unions: the openings (doors, windows) let things through.
                if let Some(m) = &p.merged {
                    let s = p.size / m.size0;
                    let mut in_gap = false;
                    for src in &m.sources {
                        src.each_part(&mut |sp| {
                            if sp.negative {
                                let mut w = sp.clone();
                                place_source(&mut w, p, s);
                                let (lo, hi) = w.aabb();
                                in_gap |= c.cmpge(lo - half).all() && c.cmple(hi + half).all();
                            }
                        });
                    }
                    if in_gap {
                        continue;
                    }
                }
                let (lo, hi) = p.aabb();
                let (blo, bhi) = (c - half, c + half);
                if (bhi - lo).min(hi - blo).min_element() <= EPS {
                    continue;
                }
                let mut best: Option<(usize, f32)> = None;
                for i in 0..3 {
                    if !free[i] {
                        continue;
                    }
                    let (plus, minus) = (hi[i] - blo[i], bhi[i] - lo[i]);
                    let d = if plus < minus { plus } else { -minus };
                    // Does not teleport to the other side of large parts.
                    if d.abs() <= half[i] * 2.0 + EPS && best.map_or(true, |b| d.abs() < b.1.abs()) {
                        best = Some((i, d));
                    }
                }
                if let Some((i, d)) = best {
                    c[i] += d;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        c
    }

    fn finish_box(&mut self, v: &Vp, r: Rect, add: bool) {
        let mut sel = if add { self.sel.clone() } else { Vec::new() };
        for f in &self.flat {
            if !f.pickable {
                continue;
            }
            let Some(p) = self.scene.part(f.id) else { continue };
            if v.project(p.pos).map_or(false, |s| r.contains(s)) {
                let t = self.click_target(f.id, false);
                if !sel.contains(&t) {
                    sel.push(t);
                }
            }
        }
        self.set_sel(sel);
    }

    /// What the mouse is doing to the parts, for the sounds.
    pub fn handling(&self) -> Handling {
        if let Some(h) = self.modal_handling() {
            return h;
        }
        match &self.drag {
            Drag::Free { pushed: true, .. } | Drag::Opening { .. } | Drag::WallEnd { pushed: true, .. } => Handling::Move,
            Drag::RunPoint(d) if d.pushed => Handling::Move,
            Drag::Axis(d) if d.pushed => match d.kind {
                AxisKind::Move => Handling::Move,
                AxisKind::Scale => Handling::Stretch,
                AxisKind::Rotate => Handling::Turn,
            },
            Drag::Draw { .. } | Drag::OpenSize(_) | Drag::OpenDraw { big: true, .. } => Handling::Stretch,
            _ if self.laying.is_some() && !self.preview.is_empty() => Handling::Stretch,
            _ => Handling::None,
        }
    }

    // ---- input -------------------------------------------------------------

    /// Saves the fly speed once the right button that changed it is released.
    fn save_speed(&mut self) {
        if self.speed_scrolled {
            self.cfg.save();
        }
    }

    fn camera_input(&mut self, ctx: &egui::Context, inp: &In, over: bool, v: &Vp) {
        let ortho = self.cam.is_ortho();
        let ray = inp.pos.map(|p| self.cam.ray(v.ndc(p), v.aspect));
        if matches!(self.cam_drag, Drag::None) && over {
            if inp.s_pressed && !ortho {
                self.cam_drag = Drag::Look;
            } else if inp.m_pressed || inp.s_pressed {
                let dist = ray.map_or(30.0, |(o, d)| self.scene_dist(o, d));
                self.cam_drag = Drag::Pan { dist };
            }
        }
        match self.cam_drag {
            Drag::Look => {
                if !inp.s_down {
                    self.cam_drag = Drag::None;
                    self.save_speed();
                } else {
                    self.cam.yaw += inp.delta.x * 0.0045;
                    self.cam.pitch = (self.cam.pitch - inp.delta.y * 0.0045).clamp(-1.55, 1.55);
                }
            }
            Drag::Pan { dist } => {
                if !(inp.s_down || inp.m_down) {
                    self.cam_drag = Drag::None;
                    self.save_speed();
                } else {
                    let (r, u) = (self.cam.right(), self.cam.up());
                    if ortho {
                        let k = self.cam.ortho_h / v.rect.height();
                        self.cam.center += (-r * inp.delta.x + u * inp.delta.y) * k;
                    } else {
                        let k = dist * 2.0 * (self.cam.fov * 0.5).tan() / v.rect.height();
                        self.cam.pos += (-r * inp.delta.x + u * inp.delta.y) * k;
                    }
                }
            }
            _ => {}
        }

        if inp.s_pressed {
            self.speed_scrolled = false;
        }
        // Right button held + wheel: change the fly speed instead of zooming.
        let now = ctx.input(|i| i.time);
        if inp.s_down && (over || matches!(self.cam_drag, Drag::Look | Drag::Pan { .. })) {
            // Raw wheel: one notch (about 40 points) is roughly 20% faster or slower.
            if inp.raw_scroll != 0.0 {
                let speed = (self.cfg.cam_speed * (inp.raw_scroll * 0.0045).exp()).clamp(CAM_SPEED_MIN, CAM_SPEED_MAX);
                self.cfg.cam_speed = speed;
                self.speed_scrolled = true;
                self.speed_scroll_t = now;
                self.say(trf!("Camera speed: {speed:.0}", "Velocidade da câmera: {speed:.0}"), false, now);
            }
        } else if self.modal.as_ref().map_or(false, |m| m.takes_wheel()) || (self.tool == Tool::Brush && inp.mods.shift) || self.steps_wheel(inp) {
            // The wheel changes a number of what is being done.
        } else if over && inp.scroll != 0.0 && now - self.speed_scroll_t > 0.5 {
            if let (Some(p), Some((o, d))) = (inp.pos, ray) {
                if ortho {
                    let h = self.cam.ortho_h;
                    let new_h = (h * (-inp.scroll * 0.004).exp()).clamp(2.0, 6000.0);
                    let n = v.ndc(p);
                    let off = self.cam.right() * (n.x * h * 0.5 * v.aspect) + self.cam.up() * (n.y * h * 0.5);
                    self.cam.center += off * (1.0 - new_h / h);
                    self.cam.ortho_h = new_h;
                } else {
                    let dist = self.scene_dist(o, d).clamp(2.0, 3000.0);
                    self.cam.pos += d * (dist * (1.0 - (-inp.scroll * 0.004).exp()));
                }
            }
        }

        if ctx.wants_keyboard_input() || self.wheel.busy() || inp.mods.command || inp.mods.ctrl || inp.mods.alt {
            return;
        }
        let (fwd, side, vert) = ctx.input(|i| {
            let k = |c: Cmd| self.keys.held(i, c, &self.eaten) as i32 as f32;
            (k(Cmd::CamForward) - k(Cmd::CamBack), k(Cmd::CamRight) - k(Cmd::CamLeft), k(Cmd::CamUp) - k(Cmd::CamDown))
        });
        if fwd != 0.0 || side != 0.0 || vert != 0.0 {
            let slow = if inp.mods.shift { 0.25 } else { 1.0 };
            if ortho {
                let k = self.cam.ortho_h * 0.9 * inp.dt * slow;
                self.cam.center += (self.cam.right() * side + self.cam.up() * fwd) * k;
                self.cam.ortho_h = (self.cam.ortho_h * (-vert * 1.5 * inp.dt).exp()).clamp(2.0, 6000.0);
            } else {
                let dir = (self.cam.forward() * fwd + self.cam.right() * side + Vec3::Y * vert).normalize_or_zero();
                self.cam.pos += dir * (self.cfg.cam_speed * slow * inp.dt);
            }
            ctx.request_repaint();
        }
    }

    /// The parts under the ray, nearest first, as a click would select them.
    fn stack_at(&self, ro: Vec3, rd: Vec3, alt: bool) -> Vec<Id> {
        let mut all: Vec<(f32, Id)> = self.flat.iter().filter(|f| f.pickable).filter_map(|f| self.scene.part(f.id)?.ray(ro, rd).map(|h| (h.0, f.id))).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<Id> = Vec::new();
        for (_, id) in all {
            let t = self.click_target(id, alt);
            if !out.contains(&t) {
                out.push(t);
            }
        }
        out
    }

    /// What is missing for a corner of the parts being dragged (moved by `d`
    /// from where they started) to touch a corner or an edge of another part.
    /// The guides come first: this is for what is turned.
    fn catch_corner(&mut self, starts: &[Start], d: Vec3, targets: &Targets, tol: f32) -> Vec3 {
        if !self.cfg.snap_vertex || !self.guides.is_empty() || starts.len() > 8 {
            return Vec3::ZERO;
        }
        let mut pts = Vec::new();
        for s in starts {
            if let Some(p) = self.scene.part(s.id) {
                pts.extend(p.to_mesh().v.iter().map(|v| *v - p.pos + s.pos + d));
            }
        }
        let Some((shift, mark)) = targets.magnet(&pts, tol, true, true).filter(|_| pts.len() < 400) else { return Vec3::ZERO };
        self.mark = Some(mark);
        shift
    }

    fn transform_input(&mut self, resp: &egui::Response, inp: &In, over: bool, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3, now: f64) {
        let multi = inp.mods.shift || inp.mods.command;
        if matches!(self.drag, Drag::None) {
            let end = if over { self.wall_ball_at(v, mouse) } else { None };
            let point = if over { self.run_ball_at(v, mouse) } else { None };
            let ball = if over && end.is_none() && point.is_none() { self.ball_at(v, mouse) } else { None };
            let busy = end.is_some() || point.is_some() || ball.is_some();
            self.hover = if over && !busy { self.pick(ro, rd, false).map(|h| self.click_target(h.id, inp.mods.alt)) } else { None };
            if over && inp.p_pressed {
                if point.is_none() {
                    self.run_pt = None;
                }
                if let Some(d) = end.and_then(|i| self.grab_wall_end(i)).or_else(|| point.and_then(|i| self.grab_run(i, mouse, inp.mods.alt))) {
                    self.drag = d;
                } else if let Some(d) = ball.and_then(|i| self.grab_ball(v, i, ro, rd, inp.mods.shift)) {
                    self.drag = d;
                } else if let Some(d) = self.gizmo_hit(v, mouse, ro, rd) {
                    self.drag = d;
                } else if let Some(h) = self.pick(ro, rd, false) {
                    let target = self.click_target(h.id, inp.mods.alt);
                    if target == h.id && self.select_target(h.id, false) != h.id {
                        // A part picked out of a model shows up in the explorer.
                        self.reveal(target);
                    }
                    let mut toggle_off = None;
                    // Something behind it may be what is selected, after clicking twice here.
                    let deep = !multi && self.stack_at(ro, rd, inp.mods.alt).iter().any(|t| self.sel.contains(t));
                    let was = self.sel.contains(&target) || deep;
                    if !was {
                        if multi {
                            self.sel.push(target);
                        } else {
                            self.sel = vec![target];
                        }
                        self.open_sel = None;
                        self.dirty = true;
                    } else if multi {
                        toggle_off = Some(target);
                    } else {
                        // Off its door or window, the wall itself is what counts.
                        self.open_sel = None;
                    }
                    self.drag = Drag::Press { start: mouse, hit: Some((h.point, h.id)), toggle_off, was };
                } else {
                    self.drag = Drag::Press { start: mouse, hit: None, toggle_off: None, was: false };
                }
            }
        }

        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.drag = match drag {
            Drag::Press { start, hit, toggle_off, was } => {
                if !inp.p_down {
                    if let Some(t) = toggle_off {
                        self.sel.retain(|s| *s != t);
                        self.dirty = true;
                    } else if hit.is_none() && !multi && !self.sel.is_empty() {
                        self.set_sel(Vec::new());
                    } else if was && !multi {
                        // Clicking again in the same place picks what is behind.
                        let again = self.last_click.map_or(false, |(p, t)| p.distance(mouse) < 5.0 && now - t > 0.45);
                        let stack = self.stack_at(ro, rd, inp.mods.alt);
                        if let Some(first) = stack.first() {
                            let at = stack.iter().position(|t| self.sel.contains(t)).unwrap_or(0);
                            let next = if again { stack[(at + 1) % stack.len()] } else if self.sel.len() > 1 { *first } else { stack[at] };
                            if self.sel != [next] {
                                self.set_sel(vec![next]);
                                self.reveal(next);
                            }
                        }
                    }
                    self.last_click = Some((mouse, now));
                    Drag::None
                } else if self.dragged(start, mouse) {
                    match hit {
                        Some((grab, part)) => {
                            // Shift leaves a copy behind.
                            let copied = inp.mods.shift && !inp.mods.command && {
                                self.push_undo();
                                self.copy_in_place()
                            };
                            // A door or window slides along its wall; Alt lifts it off.
                            let slide = if copied || multi || inp.mods.alt { None } else {
                                let (ro, rd) = self.cam.ray(v.ndc(start), v.aspect);
                                self.carry_door(ro, rd)
                            };
                            // A piece of a wall takes the stretches around it along.
                            let piece = if copied || multi { None } else { self.grab_piece(grab, start, rd) };
                            if let Some(d) = slide.or(piece) {
                                self.drag = d;
                                return;
                            }
                            match self.begin_free(grab, part) {
                                Drag::Free { starts, grab, center0, half, lead, targets, .. } => Drag::Free { starts, grab, center0, half, lead, pushed: copied, targets },
                                d => d,
                            }
                        }
                        None => Drag::BoxSelect { start },
                    }
                } else {
                    Drag::Press { start, hit, toggle_off, was }
                }
            }
            Drag::BoxSelect { start } => {
                if !inp.p_down {
                    self.finish_box(v, Rect::from_two_pos(start, mouse), multi);
                    Drag::None
                } else {
                    Drag::BoxSelect { start }
                }
            }
            Drag::Free { starts, grab, center0, half, lead, mut pushed, targets } => {
                self.hover = None;
                if !inp.p_down {
                    if pushed {
                        let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
                        self.landed(&ids, now);
                    }
                    Drag::None
                } else {
                    let step = self.grid_step(inp.mods.command);
                    let tol = self.pull(grab, v, step);
                    let around = Some(&*targets).filter(|_| self.cfg.guides && !inp.mods.alt);
                    let aligned = if inp.align { self.align_drag(ro, rd, &starts, grab, center0, lead) } else { None };
                    // Turn and offset for every part, around the middle of the selection.
                    let to = match aligned {
                        Some((turn, pivot)) => Some((turn, pivot)),
                        None => self.free_delta(ro, rd, grab, center0, half, step, tol, around).map(|d| {
                            let d = d + if inp.mods.alt { Vec3::ZERO } else { self.catch_corner(&starts, d, &targets, tol) };
                            (Quat::IDENTITY, center0 + d)
                        }),
                    };
                    if let Some((turn, pivot)) = to {
                        if !pushed && (aligned.is_some() || (pivot - center0).length_squared() > 0.0) {
                            self.push_undo();
                            pushed = true;
                            let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
                            self.begin_follow(&ids);
                        }
                        if pushed {
                            for s in &starts {
                                if let Some(p) = self.scene.part_mut(s.id) {
                                    if starts.len() <= 400 {
                                        self.fx.glide(s.id, Pose::of(p), true);
                                    }
                                    p.pos = pivot + turn * (s.pos - center0);
                                    p.rot = if aligned.is_some() { (turn * s.rot).normalize() } else { s.rot };
                                }
                            }
                            let d = pivot - center0;
                            if aligned.is_none() {
                                self.follow_moved(d);
                            }
                            self.measure = Some(format!("{:+.2}  {:+.2}  {:+.2}", d.x, d.y, d.z));
                            self.dirty_dyn = true;
                            self.modified = true;
                        }
                    }
                    Drag::Free { starts, grab, center0, half, lead, pushed, targets }
                }
            }
            Drag::Axis(mut d) => {
                if !inp.p_down {
                    if d.pushed {
                        let ids: Vec<Id> = d.starts.iter().map(|s| s.id).collect();
                        self.landed(&ids, now);
                    }
                    Drag::None
                } else {
                    self.update_axis(&mut d, v, mouse, ro, rd, inp.mods);
                    Drag::Axis(d)
                }
            }
            other => other,
        };
        if matches!(self.drag, Drag::WallEnd { .. }) {
            self.wall_end_input(inp, v, ro, rd, now);
        }
        if matches!(self.drag, Drag::RunPoint(_)) {
            self.run_point_input(inp, v, ro, rd, now);
            return;
        }

        // A third quick click still counts (a click just before makes it "triple").
        if resp.double_clicked() || resp.triple_clicked() {
            match self.pick(ro, rd, false) {
                Some(h) => {
                    let target = self.select_target(h.id, false);
                    if self.in_run(h.id) && self.scene.node(h.id).parent == target && self.run_ball_at(v, mouse).is_none() && self.split_run(target, h.point, now) {
                        // A wall or a fence gets a new point there; Enter goes inside it.
                    } else if matches!(self.scene.node(target).kind, Kind::Model) {
                        self.edit_root = target;
                        self.expanded.insert(target);
                        self.reveal(target);
                        let inner = self.click_target(h.id, false);
                        self.set_sel(vec![inner]);
                    } else if self.scene.part(target).map_or(false, |p| p.merged.is_some()) {
                        // A union opens up so its parts and cuts can be changed.
                        self.acts.push(Act::EnterModel(target));
                    } else {
                        // A wall gets a new point there, to be bent at.
                        self.split_wall(target, h.point, now);
                    }
                }
                None => {
                    if self.edit_root != ROOT {
                        self.acts.push(Act::ExitModel);
                    }
                }
            }
        }
        if inp.s_click {
            if let Some(h) = self.pick(ro, rd, false) {
                self.menu_at = Some((h.id, h.point));
                let target = self.click_target(h.id, inp.mods.alt);
                if !self.sel.contains(&target) {
                    self.set_sel(vec![target]);
                }
            }
        }
    }

    // ---- draw batches ------------------------------------------------------

    /// Lists the visible parts. `stray` gets the unions opened for editing
    /// that the user is no longer inside of.
    fn walk_flat(&self, id: Id, sel: &HashSet<Id>, mut selected: bool, mut inside: bool, mut locked: bool, out: &mut Vec<FlatPart>, stray: &mut Vec<Id>) {
        let n = self.scene.node(id);
        if n.fused && id != self.edit_root && !self.scene.is_ancestor(id, self.edit_root) {
            stray.push(id);
        }
        if !n.visible {
            return;
        }
        selected |= sel.contains(&id);
        inside |= id == self.edit_root;
        locked |= n.locked;
        if let Kind::Part(_) = n.kind {
            out.push(FlatPart { id, selected, dim: !inside, pickable: inside && !locked });
        }
        for c in &n.children {
            self.walk_flat(*c, sel, selected, inside, locked, out, stray);
        }
    }

    /// Lists again the parts there are, after something came or went.
    pub fn relist(&mut self, now: f64) {
        let _t = crate::clock::span("relist");
        if !self.scene.exists(self.edit_root) {
            self.edit_root = ROOT;
        }
        let mut flat = std::mem::take(&mut self.flat);
        // A second pass only when a union that was open has to be joined first.
        for _ in 0..2 {
            let sel: HashSet<Id> = self.sel.iter().copied().collect();
            let mut stray = Vec::new();
            flat.clear();
            self.walk_flat(ROOT, &sel, false, false, false, &mut flat, &mut stray);
            if stray.is_empty() {
                break;
            }
            self.close_unions(&stray, now);
        }
        self.flat = flat;
        self.walk_root = self.edit_root;
        (self.near, self.near_all, self.joins_seen, self.rest_gaps) = (None, None, None, None);
        self.dirty = true;
    }

    fn build_batches(&mut self, now: f64) {
        // Images of materials that arrived since the last frame.
        if !self.mats.fresh.is_empty() || self.mats.looks_new {
            if let Ok(mut r) = self.renderer.lock() {
                r.pending_mats.append(&mut self.mats.fresh);
                if std::mem::take(&mut self.mats.looks_new) {
                    r.looks = self.mats.list.iter().enumerate().map(|(i, e)| (i as u32, e.look())).collect();
                }
            }
        }
        // What is dimmed and what can be picked follows the model being edited.
        self.dirty |= self.walk_root != self.edit_root;
        if self.dirty {
            self.relist(now);
        }
        if self.dirty_dyn {
            (self.near, self.near_all, self.joins_seen, self.rest_gaps) = (None, None, None, None);
        }
        // A part being animated is drawn with the selected ones, every frame.
        self.dirty |= std::mem::take(&mut self.fx.started);
        let do_static = self.dirty;
        let do_dyn = self.dirty || self.dirty_dyn || self.fx.moving() || !self.preview.is_empty() || self.preview_drawn;
        if !do_static && !do_dyn {
            return;
        }
        let t = self.theme();
        let _t = crate::clock::span(if do_static { "build all" } else { "build moving" });
        let mut heap = Heap { bufs: Default::default(), insts: Default::default(), tris: Default::default(), solids: &mut self.solids, brief: false };
        // Polygon edges of the static and of the selected parts.
        let photo = self.photo.is_some();
        let wire_on = if photo { self.cfg.photo.wireframe } else { self.cfg.wireframe };
        let mut wire: [Vec<Seg>; 2] = Default::default();
        if do_static {
            self.movers.clear();
            self.balls.clear();
        }
        let mut still: Option<(Vec3, Vec3)> = None;
        let some: Vec<usize> = if do_static { (0..self.flat.len()).collect() } else { self.movers.clone() };
        for i in some {
            let f = &self.flat[i];
            let xf = self.fx.xf(f.id, now);
            // A part being cut is drawn as it will be, every time it changes.
            let live = self.live.parts.get(&f.id);
            let moves = f.selected || xf.is_some() || live.is_some();
            if do_static {
                // What moves can be anywhere the next time it is aimed at.
                let mut ball = (Vec3::ZERO, f32::INFINITY);
                if moves {
                    self.movers.push(i);
                } else if let Some(p) = self.scene.part(f.id) {
                    let (lo, hi) = p.aabb();
                    still = Some(still.map_or((lo, hi), |b| (b.0.min(lo), b.1.max(hi))));
                    // A little more than half of the diagonal, for rounding far from the middle.
                    ball = (p.pos, p.size.length_squared() * 0.2501 + 0.01 + p.pos.length_squared() * 1e-7);
                }
                self.balls.push(ball);
            }
            if !moves && !do_static {
                continue;
            }
            let Some(p) = live.or_else(|| self.scene.part(f.id)) else { continue };
            if photo && p.negative {
                // Cuts still to be made are a tool, not part of the scene.
                continue;
            }
            heap.brief = live.is_some() || moves && self.edit.as_ref().is_some_and(|e| e.items.iter().any(|i| i.part == f.id));
            let base = if moves { render::DYN_OPAQUE } else { render::STATIC_OPAQUE };
            if wire_on {
                let out = &mut wire[moves as usize];
                let from = out.len();
                push_wire(p, out);
                move_segs(out, from, xf);
            }
            if p.negative {
                heap.put(base + 1, p, &|_| [255, 84, 84, if f.dim { 50 } else { 105 }], false, xf, None);
            } else if f.dim && !photo {
                // Outside the model being edited: faded toward the background color.
                let bg = t.sky_bottom;
                let mix = |a: u8, b: u8| ((a as u16 * 2 + b as u16 * 3) / 5) as u8;
                heap.put(base, p, &|c| [mix(c[0], bg.r()), mix(c[1], bg.g()), mix(c[2], bg.b()), 255], false, xf, None);
            } else {
                let (dress, alpha) = dress(&mut self.mats, p);
                heap.put(if alpha < 255 { base + 1 } else { base }, p, &|c| rgba(c, alpha), true, xf, dress);
            }
        }
        heap.brief = false;
        if do_dyn {
            // Inside a hole that is already shown, the part that cuts it is only a hint.
            let faint = !self.live.parts.is_empty();
            for (i, p) in self.preview.iter().enumerate() {
                let c = if p.negative { [255, 84, 84, if faint { 34 } else { 96 }] } else { col(t.accent, 54) };
                heap.put(render::PREVIEW, p, &|_| c, false, self.fx.preview_xf(i), None);
            }
            for (p, m) in self.fx.ghosts(now) {
                let (d, a) = dress(&mut self.mats, p);
                let i = if p.negative || a < 255 { render::DYN_ALPHA } else { render::DYN_OPAQUE };
                heap.put(i, p, &|c| if p.negative { [255, 84, 84, 105] } else { rgba(c, a) }, true, Some(m), d.filter(|_| !p.negative));
            }
        }
        let Heap { bufs, mut insts, tris, .. } = heap;
        insts.iter_mut().for_each(Insts::sort);
        let count = |i: usize| bufs[i].tris() + tris[i] + bufs[i + 1].tris() + tris[i + 1];
        if do_static {
            self.tris[0] = count(render::STATIC_OPAQUE);
            self.still_box = still;
            self.solids.sweep();
        }
        if do_dyn {
            self.tris[1] = count(render::DYN_OPAQUE);
        }
        let [wire_static, wire_dyn] = wire;
        if let Ok(mut r) = self.renderer.lock() {
            r.pending_solids.append(&mut self.solids.fresh);
            r.gone_solids.append(&mut self.solids.gone);
            for (i, (buf, list)) in bufs.into_iter().zip(insts).enumerate() {
                let fixed = matches!(i, render::STATIC_OPAQUE | render::STATIC_ALPHA);
                if if fixed { do_static } else { do_dyn } {
                    r.pending[i] = Some(buf);
                    r.pending_insts[i] = Some(list);
                }
            }
            if do_static {
                r.pending_wire[0] = Some(wire_static);
            }
            if do_dyn {
                r.pending_wire[1] = Some(wire_dyn);
            }
        }
        // The shadow map is fitted around everything that can cast a shadow.
        let ids: Vec<Id> = self.movers.iter().map(|i| self.flat[*i].id).collect();
        let all = self.still_box.into_iter().chain(self.scene.bounds(&ids)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        self.light = all.map(|(lo, hi)| render::Light::fit(lo.min(Vec3::ZERO), hi.max(Vec3::ZERO)));
        self.preview_drawn = !self.preview.is_empty();
        self.dirty = false;
        self.dirty_dyn = false;
    }

    fn build_lines(&self, v: &Vp, now: f64) -> Vec<Seg> {
        let _t = crate::clock::span("lines");
        let t = self.theme();
        let mut out = Vec::new();
        let accent = col(t.accent, 255);
        let editing = |id: Id| self.edit.as_ref().map_or(false, |e| e.items.iter().any(|i| i.part == id));
        let n_sel = self.flat.iter().filter(|f| f.selected).count();
        if n_sel > 400 {
            let ids: Vec<Id> = self.flat.iter().filter(|f| f.selected).map(|f| f.id).collect();
            if let Some((lo, hi)) = self.scene.bounds(&ids) {
                push_box(&mut out, (lo + hi) * 0.5, [Vec3::X, Vec3::Y, Vec3::Z], (hi - lo) * 0.5, accent, 2.0);
            }
        } else {
            for id in &self.sel {
                let Some(n) = self.scene.get(*id) else { continue };
                match &n.kind {
                    Kind::Part(p) => {
                        if !editing(*id) {
                            let from = out.len();
                            push_outline(&mut out, p, accent, 2.0);
                            move_segs(&mut out, from, self.fx.xf(*id, now));
                        }
                    }
                    _ => {
                        let mut ids = Vec::new();
                        self.scene.parts_under(*id, &mut ids);
                        if let Some((lo, hi)) = self.shown_bounds(&ids) {
                            push_box(&mut out, (lo + hi) * 0.5, [Vec3::X, Vec3::Y, Vec3::Z], (hi - lo) * 0.5, accent, 2.0);
                        }
                    }
                }
            }
        }
        if let Some(h) = self.hover.filter(|h| !self.sel.contains(h)) {
            let c = col(t.text, 150);
            match self.scene.get(h).map(|n| &n.kind) {
                Some(Kind::Part(p)) => push_outline(&mut out, p, c, 1.5),
                Some(_) => {
                    let mut ids = Vec::new();
                    self.scene.parts_under(h, &mut ids);
                    if let Some((lo, hi)) = self.scene.bounds(&ids) {
                        push_box(&mut out, (lo + hi) * 0.5, [Vec3::X, Vec3::Y, Vec3::Z], (hi - lo) * 0.5, c, 1.5);
                    }
                }
                None => {}
            }
        }
        // Outline of the model being edited.
        if self.edit_root != ROOT && self.scene.exists(self.edit_root) {
            let mut ids = Vec::new();
            self.scene.parts_under(self.edit_root, &mut ids);
            if let Some((lo, hi)) = self.scene.bounds(&ids) {
                push_box(&mut out, (lo + hi) * 0.5, [Vec3::X, Vec3::Y, Vec3::Z], (hi - lo) * 0.5 + Vec3::splat(0.15), col(t.accent, 110), 1.2);
            }
        }
        // The piece about to be placed: thin edges and marks at its corners.
        for (i, p) in self.preview.iter().enumerate() {
            let c = if p.negative { [255, 84, 84, 255] } else { accent };
            let from = out.len();
            push_outline(&mut out, p, c, 1.25);
            if self.preview.len() == 1 {
                push_corners(&mut out, p.pos, p.axes(), p.size * 0.5, c, 2.8);
            }
            move_segs(&mut out, from, self.fx.preview_xf(i));
        }
        if self.preview.len() > 1 {
            if let Some((lo, hi)) = self.preview.iter().map(Part::aabb).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
                push_corners(&mut out, (lo + hi) * 0.5, [Vec3::X, Vec3::Y, Vec3::Z], (hi - lo) * 0.5, accent, 2.8);
            }
        }
        // Doors and windows: the one under the mouse and the selected one.
        if let Some(p) = &self.hover_open {
            push_box(&mut out, p.pos, p.axes(), p.size * 0.5, col(HOT, 255), 2.0);
        }
        if let Some((_, _, p)) = self.selected_opening() {
            if matches!(p.shape, Shape::Block) {
                push_box(&mut out, p.pos, p.axes(), p.size * 0.5, col(HOT, 255), 2.6);
            } else {
                push_outline(&mut out, &p, col(HOT, 255), 2.2);
            }
        }
        if let Some((ring, erase)) = self.brush_circle() {
            let c = if erase { [255, 84, 84, 255] } else { accent };
            ring.windows(2).for_each(|w| push_seg(&mut out, w[0], w[1], c, 2.2));
        }
        // The cursor cross and the wall corner turn with the frame being followed.
        let axes = |f: &Option<Align>| f.map_or([Vec3::X, Vec3::Y, Vec3::Z], |f| [f.rot * Vec3::X, f.rot * Vec3::Y, f.rot * Vec3::Z]);
        if let Some(c) = self.cursor_pt {
            let [x, _, z] = axes(&self.cursor_frame);
            let s = (self.cam.world_per_px(c, v.rect.height()) * 9.0).max(0.05);
            push_seg(&mut out, c - x * s, c + x * s, accent, 2.0);
            push_seg(&mut out, c - z * s, c + z * s, accent, 2.0);
        }
        if self.laying.is_some() {
            // Every corner of the run, the first one larger: clicking it closes the walls.
            for (i, a) in self.laid_points().into_iter().enumerate() {
                let s = (self.cam.world_per_px(a, v.rect.height()) * if i == 0 { 7.0 } else { 4.5 }).max(0.03);
                push_box(&mut out, a, axes(&self.laying.and_then(|l| l.frame)), Vec3::new(s, 0.0, s), accent, 2.0);
            }
        }
        // What the gesture was lined up with, and what caught it.
        for g in &self.guides {
            push_seg(&mut out, g.a, g.b, col(HOT, 230), 1.6);
            for p in [g.a, g.b] {
                let s = self.cam.world_per_px(p, v.rect.height()) * 3.0;
                push_box(&mut out, p, [Vec3::X, Vec3::Y, Vec3::Z], Vec3::splat(s), col(HOT, 230), 1.4);
            }
        }
        if let Some(m) = &self.mark {
            if let Mark::Edge(_, a, b) = m {
                push_seg(&mut out, *a, *b, col(HOT, 255), 2.2);
            }
            let p = m.point();
            let s = self.cam.world_per_px(p, v.rect.height()) * 6.0;
            push_box(&mut out, p, [Vec3::X, Vec3::Y, Vec3::Z], Vec3::splat(s), col(HOT, 255), 2.2);
        }
        // The axes the gesture is held to go right across the scene.
        for (c, d, i) in self.modal_axes() {
            push_seg(&mut out, c - d * 600.0, c + d * 600.0, col(*AXIS_COLORS.get(i).unwrap_or(&HOT), 200), 1.6);
        }
        out
    }

    // ---- frame -------------------------------------------------------------

    pub fn viewport(&mut self, ui: &mut egui::Ui) {
        let _t = crate::clock::span("viewport");
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        if rect.width() < 16.0 || rect.height() < 16.0 {
            return;
        }
        let t = self.theme();
        {
            let mut m = egui::Mesh::default();
            m.colored_vertex(rect.left_top(), t.sky_top);
            m.colored_vertex(rect.right_top(), t.sky_top);
            m.colored_vertex(rect.right_bottom(), t.sky_bottom);
            m.colored_vertex(rect.left_bottom(), t.sky_bottom);
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            ui.painter().add(egui::Shape::mesh(m));
        }

        let typing = ui.ctx().wants_keyboard_input();
        let (mut inp, now) = ui.input(|i| {
            use egui::PointerButton::*;
            let p = &i.pointer;
            (
                In {
                    pos: p.latest_pos(),
                    delta: p.delta(),
                    p_pressed: p.button_pressed(Primary),
                    p_down: p.button_down(Primary),
                    s_pressed: p.button_pressed(Secondary),
                    s_down: p.button_down(Secondary),
                    s_click: false,
                    m_pressed: p.button_pressed(Middle),
                    m_down: p.button_down(Middle),
                    scroll: i.smooth_scroll_delta.y,
                    // With Shift the wheel goes sideways.
                    raw_scroll: i.raw_scroll_delta.y + if i.modifiers.shift { i.raw_scroll_delta.x } else { 0.0 },
                    mods: i.modifiers,
                    // Holding the key does the opposite of what is on.
                    align: (!typing && self.modal.is_none() && self.keys.held(i, Cmd::Align, &self.eaten)) != self.cfg.follow_surface,
                    dt: i.stable_dt.min(0.1),
                },
                i.time,
            )
        });
        let photo = self.photo.is_some();
        if photo {
            // Nothing to pick here: both buttons look around.
            inp.s_pressed |= inp.p_pressed;
            inp.s_down |= inp.p_down;
        }
        let over = resp.hovered() && !self.wheel.busy() && inp.pos.map_or(false, |p| rect.contains(p) && !self.overlay_rects.iter().any(|r| r.contains(p)));

        let aspect = rect.width() / rect.height();
        let pre = Vp { rect, aspect, m: self.cam.view_proj(aspect) };
        self.aspect = aspect;
        if let Some(f) = self.fly {
            let going = f.step(&mut self.cam, now);
            if !going {
                self.fly = None;
            }
            ui.ctx().request_repaint();
        }
        let was = (self.cam.pos, self.cam.yaw, self.cam.pitch, self.cam.center, self.cam.ortho_h);
        let posing = self.posing();
        if !posing {
            self.camera_input(ui.ctx(), &inp, over, &pre);
        }
        if was != (self.cam.pos, self.cam.yaw, self.cam.pitch, self.cam.center, self.cam.ortho_h) {
            // Whoever moves the camera takes it from there.
            self.fly = None;
        }
        let v = Vp { rect, aspect, m: self.cam.view_proj(aspect) };

        self.cursor_pt = None;
        self.cursor_frame = None;
        self.measure = None;
        self.preview.clear();
        self.guides.clear();
        self.alike.clear();
        self.mark = None;
        self.live_only = None;
        self.brush_ring = None;
        self.want_frame = self.fly.is_some();
        self.now = now;
        self.fx.slow = self.cfg.anim_len();
        if inp.p_pressed {
            self.press_t = now;
        }
        inp.s_click = resp.secondary_clicked() && !self.speed_scrolled;
        if inp.s_pressed {
            self.swallow_right = false;
        }
        if inp.s_click && !photo && self.modal.is_none() && self.edit.is_none() && !inp.mods.shift && (self.tool.is_layout() || !matches!(self.drag, Drag::None)) {
            // Right-click is one step back: the point, the wall, the tool.
            self.escape();
            self.swallow_right = true;
        }
        if let Some(mouse) = inp.pos.filter(|_| !photo) {
            self.mouse = mouse;
            let (ro, rd) = self.cam.ray(v.ndc(mouse), aspect);
            if self.modal.is_some() {
                self.modal_input(&inp, &v, mouse, now);
            } else if self.edit.is_some() {
                self.edit_input(&inp, over, &v, mouse, ro, rd, now);
            } else if (matches!(self.tool, Tool::Select | Tool::Door) || self.tool == Tool::Hole && !matches!(self.drag, Drag::Draw { .. })) && self.opening_input(&inp, over, &v, mouse, ro, rd, now) {
                // The mouse is busy with a hole that already exists.
            } else if self.tool.is_layout() {
                self.layout_input(&inp, over, &v, ro, rd, now);
            } else {
                self.transform_input(&resp, &inp, over, &v, mouse, ro, rd, now);
            }
        }
        let menu = !photo && !self.swallow_right && !self.speed_scrolled && (!self.tool.is_layout() || self.edit.is_some() || inp.mods.shift);
        if menu || ui.ctx().is_context_menu_open() {
            resp.context_menu(|ui| {
                ui.set_min_width(220.0);
                if self.edit.is_some() {
                    self.mesh_items(ui);
                    return;
                }
                self.selection_items(ui);
                ui.separator();
                for (label, cmd) in [
                    (tr!("Duplicate", "Duplicar"), Cmd::Duplicate),
                    (tr!("Delete", "Excluir"), Cmd::Delete),
                    (tr!("Focus", "Focar"), Cmd::Focus),
                    (tr!("Save as Preset", "Salvar como preset"), Cmd::SavePreset),
                ] {
                    if ui.add(egui::Button::new(label).shortcut_text(self.keys.text(cmd))).clicked() {
                        self.run_cmd(cmd);
                        ui.close_menu();
                    }
                }
            });
        }

        if !photo {
            self.measure_gaps(&inp);
        }
        let alike = std::mem::take(&mut self.alike);
        self.gaps.extend(alike);
        self.update_live(now);
        if self.handling() == Handling::None {
            self.fx.let_go();
        }
        let scene = &self.scene;
        let mut rested = self.fx.follow(inp.dt, |id| scene.part(id).map(Pose::of));
        let shown: Vec<Pose> = self.preview.iter().map(Pose::of).collect();
        let mut moving = self.fx.follow_preview(&shown, inp.dt) || self.want_frame;
        let (anims, over_now) = self.fx.tick(now);
        moving |= anims;
        rested |= over_now;
        // What has come to rest goes back to the batch it belongs to.
        self.dirty |= rested;
        // While a picture is taken what it shows stays as it is.
        if !posing || self.dirty {
            self.build_batches(now);
        }
        let lines = if photo { Vec::new() } else { self.build_lines(&v, now) };

        // Air: the weather fading in or out, the dust in it and the effects.
        let (look, fading) = self.air.update(&self.cfg.weather, self.cfg.weather_on, self.shade, now);
        let mut bits = Vec::new();
        self.fx.draw(now, t.accent, &mut bits);
        let focused = ui.input(|i| i.focused);
        let floating = if self.cam.is_ortho() {
            None
        } else {
            if now - self.look_dist.1 > 0.2 {
                self.look_dist = (self.scene_dist(self.cam.pos, self.cam.forward()).clamp(6.0, 600.0), now);
            }
            let (eye, fwd, r, u) = (self.cam.pos, self.cam.forward(), self.cam.right(), self.cam.up());
            let show = if photo { self.cfg.photo.air } else { self.cfg.particles };
            self.air.dust(&look, show, eye, fwd, self.look_dist.0, r, u, now, &mut bits)
        };
        if moving || fading {
            ui.ctx().request_repaint();
        } else if let Some(ms) = floating.filter(|_| focused) {
            // Slow dust needs few frames; what falls needs them all.
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(ms));
        }
        let error = match self.renderer.lock() {
            Ok(mut r) => {
                r.pending_lines = Some(lines);
                if !posing {
                    r.pending_fx = Some(bits);
                }
                r.error.clone()
            }
            Err(_) => None,
        };

        let (grid_origin, grid_u, grid_v) = match self.cam.view {
            View::Front => (Vec3::new(self.cam.center.x, self.cam.center.y, 0.0), Vec3::X, Vec3::Y),
            View::Side => (Vec3::new(0.0, self.cam.center.y, self.cam.center.z), Vec3::Z, Vec3::Y),
            _ => {
                let e = if self.cam.is_ortho() { self.cam.center } else { self.cam.pos };
                let y = if self.tool.is_layout() { self.params.base_y } else { 0.0 };
                (Vec3::new(e.x, y, e.z), Vec3::X, Vec3::Z)
            }
        };
        // Depth range for shading the orthographic views.
        let mut depth = [0.0, 1.0, 0.0];
        if self.cam.is_ortho() {
            let ids: Vec<Id> = self.flat.iter().map(|f| f.id).collect();
            if let Some((lo, hi)) = self.scene.bounds(&ids) {
                let n = -self.cam.forward();
                let (c, e) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
                let (mid, ext) = (c.dot(n), e.dot(n.abs()));
                depth = [mid - ext, mid + ext, 1.0];
            }
        }
        let c = &self.cfg;
        // What is drawn over the scene: the photo mode has its own choices.
        let (show_grid, tex_grid, wire) =
            if photo { (c.photo.ground_grid, c.photo.part_grid, c.photo.wireframe) } else { (c.show_grid, c.tex_grid, c.wireframe) };
        let params = FrameParams {
            view_proj: v.m,
            eye: self.cam.eye(),
            fwd: self.cam.forward(),
            ortho: self.cam.is_ortho(),
            show_grid,
            // The grid texture would hide the polygon edges.
            tex_grid: tex_grid && !wire,
            wire,
            light: self.light.filter(|_| self.cfg.shadows && !self.cam.is_ortho()),
            shade: self.shade,
            look,
            fog_range: self.air.fog_range(&look),
            env: {
                // The sky of the weather or, without it, a clear studio.
                let studio = [Vec3::new(0.80, 0.84, 0.90), Vec3::new(0.64, 0.66, 0.68), Vec3::new(0.33, 0.32, 0.31)];
                let sky = [look.sky[0], look.sky[1], look.sky[2]];
                std::array::from_fn(|i| studio[i].lerp(sky[i], look.sky_a * 0.8))
            },
            edge_glow: {
                let k = ui.ctx().animate_bool_with_time(egui::Id::new("mesh_edit_glow"), self.edit.is_some(), 0.25);
                [0.95, 0.635, 0.36, 0.34 * k]
            },
            fine: None,
            px_per_stud: {
                let h = rect.height() * ui.ctx().pixels_per_point();
                if self.cam.is_ortho() { h / self.cam.ortho_h } else { h * 0.5 / (self.cam.fov * 0.5).tan() }
            },
            fog: {
                let c = |a: u8, b: u8| (a as f32 + b as f32) / 510.0;
                [c(t.sky_top.r(), t.sky_bottom.r()), c(t.sky_top.g(), t.sky_bottom.g()), c(t.sky_top.b(), t.sky_bottom.b()), if self.cam.is_ortho() { 0.0 } else { 0.28 * (1.0 - look.sky_a) }]
            },
            grid_origin,
            grid_u,
            grid_v,
            grid_color: {
                // Over the sky of the weather the lines are a pale tint of its light.
                let k = if self.cam.is_ortho() { 0.0 } else { look.sky_a };
                let own = Vec3::new(t.grid.r() as f32, t.grid.g() as f32, t.grid.b() as f32) / 255.0;
                let c = own.lerp(look.sky[1].lerp(Vec3::ONE, 0.35), k);
                [c.x, c.y, c.z, 0.42]
            },
            depth,
            grid_extent: if self.cam.is_ortho() { self.cam.ortho_h * aspect.max(1.0) * 1.6 } else { 900.0 },
        };
        if photo && !moving {
            self.photo_shot(&params, rect, ui.ctx().pixels_per_point());
        }
        let renderer = self.renderer.clone();
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let px = info.viewport_in_pixels();
                if let Ok(mut r) = renderer.lock() {
                    r.paint(painter.gl(), [px.left_px, px.from_bottom_px, px.width_px, px.height_px], &params);
                }
            })),
        });

        if !photo {
            self.overlay(ui, &v, &inp, over);
            self.viewport_ui(ui, rect, error);
        }
    }

    // ---- 2D overlay --------------------------------------------------------

    fn overlay(&mut self, ui: &egui::Ui, v: &Vp, inp: &In, over: bool) {
        let t = self.theme();
        let p = ui.painter_at(v.rect);
        let mouse = inp.pos.unwrap_or(v.rect.center());

        if let Drag::BoxSelect { start } = self.drag {
            let r = Rect::from_two_pos(start, mouse);
            p.rect_filled(r, 2.0, t.accent.gamma_multiply(0.18));
            p.rect_stroke(r, 2.0, Stroke::new(1.0_f32, t.accent), egui::StrokeKind::Inside);
        }

        if self.edit.is_some() {
            self.edit_overlay(ui, &p, v, mouse, over);
        } else if self.modal.is_some() {
            // The gesture has the mouse: no handles.
        } else if !self.tool.is_layout() && self.tool != Tool::Select {
            if let Some(f) = self.gizmo_frame() {
                let active = match &self.drag {
                    Drag::Axis(d) => Some((d.idx, d.dir)),
                    Drag::None if over => self.handle_at(v, &f, mouse),
                    _ => None,
                };
                let is_hot = |idx: usize, dir: Vec3| active.map_or(false, |(i, d)| i == idx && (self.tool == Tool::Rotate || d.dot(dir) > 0.9));
                match self.tool {
                    Tool::Rotate => {
                        let r = self.ring_radius(v, &f);
                        for i in 0..3 {
                            let pts: Vec<Pos2> = Self::ring_points(&f, i, r).iter().filter_map(|w| v.project(*w)).collect();
                            let hot = is_hot(i, f.axes[i]);
                            let k = grow(ui, ("ring", i), hot);
                            p.add(egui::Shape::line(pts, Stroke::new(2.0 + 1.6 * k, crate::theme::mix(AXIS_COLORS[i], HOT, k))));
                        }
                    }
                    _ => {
                        for (n, h) in self.handles(v, &f).into_iter().enumerate() {
                            let (Some(a), Some(b)) = (v.project(h.a), v.project(h.b)) else { continue };
                            let k = grow(ui, ("handle", n), is_hot(h.idx, h.dir));
                            let c = crate::theme::mix(AXIS_COLORS[h.idx], HOT, k);
                            let b = a + (b - a) * (1.0 + 0.16 * k);
                            if self.tool == Tool::Move {
                                arrow(&p, a, b, c);
                            } else {
                                p.line_segment([a, b], Stroke::new(2.0_f32, c));
                                ball(&p, b, 6.5 * (1.0 + 0.35 * k), c);
                            }
                        }
                    }
                }
            }
        }

        self.ball_overlay(ui, &p, v, mouse, over);
        self.paint_gaps(&p, v, t);
        self.paint_ruler(&p, v, t);
        // From the pivot to the mouse, as far as the turn or the scale goes.
        if let Some(c) = self.modal_anchor().and_then(|c| v.project(c)) {
            p.extend(egui::Shape::dashed_line(&[c, mouse], Stroke::new(1.5_f32, t.text.gamma_multiply(0.7)), 5.0, 4.0));
            p.circle_filled(c, 3.0, HOT);
        }

        if let Some(text) = &self.measure {
            let pos = mouse + vec2(16.0, 18.0);
            let galley = p.layout_no_wrap(text.clone(), FontId::proportional(12.5), t.text);
            let r = Rect::from_min_size(pos, galley.size()).expand2(vec2(7.0, 4.0));
            p.rect_filled(r, 6.0, t.window.gamma_multiply(0.94));
            p.galley(pos, galley, t.text);
        }
    }

    /// The balls: on the faces of a part, at the ends of a wall and around a hole.
    fn ball_overlay(&self, ui: &egui::Ui, p: &egui::Painter, v: &Vp, mouse: Pos2, over: bool) {
        if self.edit.is_some() || self.modal.is_some() {
            return;
        }
        if let Drag::WallEnd { to, walls, .. } = &self.drag {
            let h = walls[0].1.size.y * 0.5;
            if let Some(s) = v.project(*to + Vec3::Y * h) {
                ball(p, s, 8.0, HOT);
            }
            return;
        }
        if let Drag::RunPoint(d) = &self.drag {
            let at = d.mv.made.at.world(Vec3::new(d.to.x, d.mv.run.h * 0.5, d.to.y));
            if let Some(s) = v.project(at).filter(|_| !d.piece) {
                ball(p, s, 8.0, HOT);
            }
            return;
        }
        if let Drag::Axis(d) = &self.drag {
            // The one being pulled stays on its face.
            if let (Tool::Select, Some(q)) = (self.tool, self.sel.first().and_then(|id| self.scene.part(*id))) {
                let at = q.pos + d.dir * (q.size[d.idx] * 0.5);
                if let Some(s) = v.project(self.sel.first().and_then(|id| self.fx.gliding(*id)).map_or(at, |m| m.transform_point3(at))) {
                    ball(p, s, 8.0, HOT);
                }
            }
            return;
        }
        if let Drag::OpenSize(d) = &self.drag {
            draw_grip(p, v, &d.shown, HOT, 1.35);
            return;
        }
        if !matches!(self.drag, Drag::None) || !matches!(self.tool, Tool::Select | Tool::Door | Tool::Hole) {
            return;
        }
        let (holes, hot_hole) = self.opening_grips(v, mouse);
        for (i, g) in holes.iter().enumerate() {
            let k = grow(ui, ("hole", i), over && hot_hole == Some(i));
            draw_grip(p, v, g, crate::theme::mix(AXIS_COLORS[g.axis], HOT, k), 1.0 + 0.35 * k);
        }
        if self.tool != Tool::Select || !holes.is_empty() {
            return;
        }
        let end = if over { self.wall_ball_at(v, mouse) } else { None };
        for (i, at) in self.wall_balls().into_iter().enumerate() {
            if let Some(s) = v.project(at) {
                let k = grow(ui, ("wall_end", i), end == Some(i));
                ball(p, s, 7.0 * (1.0 + 0.35 * k), crate::theme::mix(Color32::WHITE, HOT, k));
            }
        }
        // The points of a run, and between them the diamonds that become points.
        let hot_pt = if over { self.run_ball_at(v, mouse) } else { None };
        let (pts, mids) = self.run_balls();
        let picked = self.picked_point().map(|p| p.1);
        for (i, at) in mids.iter().enumerate() {
            if let Some(s) = v.project(*at) {
                let k = grow(ui, ("run_mid", i), hot_pt == Some(pts.len() + i));
                diamond(p, s, 6.0 * (1.0 + 0.35 * k), crate::theme::mix(Color32::from_rgb(120, 180, 255), HOT, k));
            }
        }
        for (i, at) in pts.iter().enumerate() {
            if let Some(s) = v.project(*at) {
                let k = grow(ui, ("run_pt", i), hot_pt == Some(i));
                ball(p, s, 7.0 * (1.0 + 0.35 * k), crate::theme::mix(if picked == Some(i) { HOT } else { Color32::WHITE }, HOT, k));
            }
        }
        let hot = if over && end.is_none() { self.ball_at(v, mouse) } else { None };
        let mut balls: Vec<(usize, (usize, Vec3, Vec3))> = self.face_balls(v).into_iter().enumerate().collect();
        let eye = self.cam.eye();
        balls.sort_by(|a, b| b.1 .2.distance(eye).total_cmp(&a.1 .2.distance(eye)));
        for (n, (i, dir, at)) in balls {
            if let Some(s) = v.project(at) {
                let k = grow(ui, ("face", n), hot == Some(n));
                // The ones behind the part are fainter.
                let back = dir.dot(if self.cam.is_ortho() { -self.cam.forward() } else { eye - at }) < 0.0;
                let c = crate::theme::mix(AXIS_COLORS[i], HOT, k);
                ball(p, s, 5.5 * (1.0 + 0.35 * k), if back && k < 0.5 { c.gamma_multiply(0.4) } else { c });
            }
        }
    }

    /// Floating controls over the viewport.
    fn viewport_ui(&mut self, ui: &mut egui::Ui, rect: Rect, error: Option<String>) {
        let t = self.theme();
        let mut rects = Vec::new();
        let glass = t.panel.gamma_multiply(0.94);
        let frame = egui::Frame::new().fill(glass).stroke(Stroke::new(1.0_f32, t.border)).corner_radius(10);

        // Centered at the top: what is being edited, with the way out.
        let mut top = self.shell.top;
        let pill = frame.inner_margin(egui::Margin::symmetric(8, 4));
        if self.edit_root != ROOT && self.scene.exists(self.edit_root) && rect.width() > 560.0 {
            let node = self.scene.node(self.edit_root);
            let (name, fused) = (node.name.clone(), node.fused);
            let mut exit = false;
            rects.push(centered_pill(ui, rect, pill, "model", top, |ui| {
                if fused {
                    // A union opened up: its parts are loose until the user is done.
                    ui.label(egui::RichText::new(tr!("Editing union", "Editando união")).color(t.text_dim));
                    ui.label(panels::semi(name, 13.0).color(t.accent));
                    exit = panels::accent_btn(ui, t, None, tr!("Done", "Concluir"))
                        .on_hover_text(tr!("Joins the parts again (Esc). Red parts are cuts: move, resize or delete them.", "Junta as peças de novo (Esc). As peças vermelhas são recortes: mova, redimensione ou apague."))
                        .clicked();
                } else {
                    ui.label(egui::RichText::new(tr!("Editing model", "Editando modelo")).color(t.text_dim));
                    ui.label(panels::semi(name, 13.0).color(t.accent));
                    exit = ui.button(tr!("Exit", "Sair")).on_hover_text(tr!("Go back to selecting the whole model (Esc)", "Voltar a selecionar o modelo inteiro (Esc)")).clicked();
                }
            }));
            if exit {
                self.acts.push(Act::ExitModel);
            }
            top += 42.0;
        }
        if let Some((mode, count)) = self.edit.as_ref().map(|e| (e.mode, e.count())) {
            let mut done = false;
            let mut to = None;
            rects.push(centered_pill(ui, rect, pill, "mesh", top, |ui| {
                ui.label(panels::semi(tr!("Edit Mesh", "Editar malha"), 13.0).color(t.accent));
                let modes = [(Elem::Vertex, tr!("Vertices", "Vértices")), (Elem::Edge, tr!("Edges", "Arestas")), (Elem::Face, tr!("Faces", "Faces"))];
                to = panels::segmented(ui, t, "elems", &modes, mode, false, t.field);
                ui.label(egui::RichText::new(trf!("Picked: {count}", "Escolhidos: {count}")).color(t.text_dim));
                done = panels::accent_btn(ui, t, None, tr!("Done", "Concluir")).clicked();
            }));
            if let Some(mode) = to {
                self.set_mesh_mode(mode);
            }
            if done {
                self.acts.push(Act::EditMesh);
            }
        }

        rects.push(self.axis_gizmo(ui, rect));

        if let Some(e) = error {
            ui.painter_at(rect).text(
                rect.center(),
                Align2::CENTER_CENTER,
                trf!("Could not start the renderer:\n{e}", "Não foi possível iniciar o renderizador:\n{e}"),
                FontId::proportional(14.0),
                Color32::from_rgb(235, 110, 110),
            );
        }
        if self.tool.is_layout() && !matches!(self.tool, Tool::Door | Tool::Hole | Tool::Stamp | Tool::Brush | Tool::Ruler) && matches!(self.cam.view, View::Front | View::Side) {
            let p = ui.painter_at(rect);
            let galley = p.layout_no_wrap(tr!("Draw in the 3D view or the Plan view", "Desenhe na vista 3D ou na Planta").to_string(), FontId::proportional(12.5), t.text);
            let r = Rect::from_center_size(pos2(rect.center().x, self.shell.stack_top - 28.0), galley.size() + vec2(24.0, 12.0));
            p.rect_filled(r, 9.0, glass);
            p.rect_stroke(r, 9.0, Stroke::new(1.0_f32, t.border), egui::StrokeKind::Inside);
            p.galley(r.center() - galley.size() * 0.5, galley, t.text);
        }
        self.overlay_rects = rects;
    }

    /// The three axes as the camera sees them. Clicking a letter looks along
    /// that axis; clicking it again goes back to the 3D view.
    fn axis_gizmo(&mut self, ui: &mut egui::Ui, rect: Rect) -> Rect {
        let t = self.theme();
        let side = if self.shell.right_open { crate::shell::PROPS_W + 8.0 } else { 0.0 };
        let c = pos2(rect.right() - 50.0 - side, self.shell.top + 38.0);
        let area = Rect::from_center_size(c, vec2(76.0, 76.0));
        if rect.width() < 420.0 || rect.height() < 220.0 {
            return Rect::NOTHING;
        }
        let (right, up, fwd) = (self.cam.right(), self.cam.up(), self.cam.forward());
        let p = ui.painter_at(rect);
        let hovered = ui.rect_contains_pointer(area);
        p.circle_filled(c, 37.0, t.panel.gamma_multiply(if hovered { 0.6 } else { 0.28 }));
        let views = [View::Side, View::Top, View::Front];
        let mut ends: Vec<(f32, Pos2, usize, bool)> = Vec::new();
        for (i, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
            for positive in [true, false] {
                let d = if positive { axis } else { -axis };
                ends.push((d.dot(fwd), c + vec2(d.dot(right), -d.dot(up)) * 25.0, i, positive));
            }
        }
        // Far ends first, so the near ones are drawn over them.
        ends.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, at, i, positive) in ends {
            let color = AXIS_COLORS[i];
            if !positive {
                p.circle_filled(at, 4.5, crate::theme::mix(t.panel, color, 0.55));
                continue;
            }
            let resp = ui.interact(Rect::from_center_size(at, vec2(19.0, 19.0)), ui.id().with(("axis", i)), Sense::click());
            let on = self.cam.view == views[i];
            p.line_segment([c, at], Stroke::new(2.0_f32, color));
            p.circle_filled(at, if resp.hovered() { 9.5 } else { 8.5 }, color);
            if on {
                p.circle_stroke(at, 10.5, Stroke::new(1.5_f32, t.text));
            }
            p.text(at, Align2::CENTER_CENTER, ["X", "Y", "Z"][i], FontId::new(10.5, crate::theme::semibold()), Color32::from_gray(20));
            let tip = [tr!("Side view", "Vista lateral"), tr!("Plan, seen from above", "Planta, vista de cima"), tr!("Front view", "Vista frontal")][i];
            if resp.on_hover_text(tip).clicked() {
                self.acts.push(Act::View(if on { View::Persp } else { views[i] }));
            }
        }
        area
    }
}

/// How far a handle has grown under the mouse, from 0 to 1.
fn grow(ui: &egui::Ui, key: (&str, usize), hot: bool) -> f32 {
    ui.ctx().animate_bool_with_time(egui::Id::new(("viewport_handle", key)), hot, 0.08)
}

fn ball(p: &egui::Painter, at: Pos2, r: f32, c: Color32) {
    p.circle_filled(at, r + 1.4, Color32::from_black_alpha((c.a() as f32 * 0.6) as u8));
    p.circle_filled(at, r, c);
    p.circle_filled(at - vec2(r, r) * 0.3, r * 0.28, Color32::from_white_alpha((c.a() as f32 * 0.45) as u8));
}

/// A handle of a door, window or hole: a ball, with an arrow if it is the depth.
fn draw_grip(p: &egui::Painter, v: &Vp, g: &crate::cuts::Grip, c: Color32, k: f32) {
    let Some((s, tips)) = g.on_screen(v) else { return };
    for b in tips {
        // A dark line below keeps it readable over any color.
        p.line_segment([s, b], Stroke::new(5.0_f32, Color32::from_black_alpha(110)));
        arrow(p, s, s + (b - s) * (0.9 + 0.1 * k), c);
    }
    ball(p, s, 6.0 * k, c);
}

fn diamond(p: &egui::Painter, at: Pos2, r: f32, c: Color32) {
    let shape = |r: f32| vec![at + vec2(0.0, -r), at + vec2(r, 0.0), at + vec2(0.0, r), at + vec2(-r, 0.0)];
    p.add(egui::Shape::convex_polygon(shape(r + 1.8), Color32::from_black_alpha(150), Stroke::NONE));
    p.add(egui::Shape::convex_polygon(shape(r), c, Stroke::NONE));
}

/// A floating bar centered at the top of the viewport. Its width is only
/// known after it is laid out, so it is centered using last frame's width.
fn centered_pill(ui: &mut egui::Ui, rect: Rect, frame: egui::Frame, key: &str, top: f32, add: impl FnOnce(&mut egui::Ui)) -> Rect {
    let id = egui::Id::new(("viewport_pill", key));
    let w: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(280.0);
    let at = Rect::from_min_size(pos2(rect.center().x - w * 0.5, top), vec2(520.0, 36.0));
    let out = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(at), |ui| frame.show(ui, |ui| ui.horizontal(add)).response.rect).inner;
    if (out.width() - w).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, out.width()));
        ui.ctx().request_repaint();
    }
    out
}

/// Covers the four corners of `rect` with the backdrop color, leaving a
/// rounded rectangle, and outlines it.
pub fn round_corners(p: &egui::Painter, rect: Rect, r: f32, bg: Color32, border: Color32) {
    let mut m = egui::Mesh::default();
    for (corner, sx, sy) in [(rect.left_top(), 1.0, 1.0), (rect.right_top(), -1.0, 1.0), (rect.right_bottom(), -1.0, -1.0), (rect.left_bottom(), 1.0, -1.0)] {
        let center = corner + vec2(sx * r, sy * r);
        let base = m.vertices.len() as u32;
        m.colored_vertex(corner, bg);
        const N: u32 = 8;
        for k in 0..=N {
            let a = k as f32 / N as f32 * std::f32::consts::FRAC_PI_2;
            m.colored_vertex(center - vec2(sx * r * a.sin(), sy * r * a.cos()), bg);
        }
        for k in 0..N {
            m.add_triangle(base, base + 1 + k, base + 2 + k);
        }
    }
    p.add(egui::Shape::mesh(m));
    p.rect_stroke(rect, r, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
}

pub fn arrow(p: &egui::Painter, a: Pos2, b: Pos2, c: Color32) {
    let d = b - a;
    let len = d.length();
    if len < 2.0 {
        return;
    }
    let dir = d / len;
    let n = vec2(-dir.y, dir.x);
    let head = (len * 0.3).min(13.0);
    let base = b - dir * head;
    p.line_segment([a, base], Stroke::new(2.5_f32, c));
    p.add(egui::Shape::convex_polygon(vec![b, base + n * head * 0.42, base - n * head * 0.42], c, Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(pos: Vec3, rot: Quat, size: Vec3) -> Start {
        Start { id: Id::default(), pos, rot, size }
    }

    const WORLD: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

    #[test]
    fn scale_changes_only_the_dragged_axis() {
        // Two parts side by side, stretched to twice the width from the left face of the selection.
        let anchor = Vec3::new(-2.0, 0.0, 0.0);
        let f = Vec3::new(2.0, 1.0, 1.0);
        let (pos, size) = stretched(&start(Vec3::new(4.0, 3.0, 5.0), Quat::IDENTITY, Vec3::new(4.0, 6.0, 2.0)), anchor, WORLD, f);
        assert!((size - Vec3::new(8.0, 6.0, 2.0)).length() < 1e-4, "{size}");
        assert!((pos - Vec3::new(10.0, 3.0, 5.0)).length() < 1e-4, "{pos}");
        // A part turned a quarter: its own Z lies along the world X, so that is the side that grows.
        let turned = start(Vec3::ZERO, Quat::from_rotation_y(PI / 2.0), Vec3::new(4.0, 6.0, 2.0));
        let (pos, size) = stretched(&turned, anchor, WORLD, f);
        assert!((size - Vec3::new(4.0, 6.0, 4.0)).length() < 1e-4, "{size}");
        assert!((pos - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-4, "{pos}");
    }

    #[test]
    fn scale_with_proportions_changes_every_axis() {
        let s = start(Vec3::new(4.0, 3.0, 5.0), Quat::from_rotation_y(0.7), Vec3::new(4.0, 6.0, 2.0));
        let (pos, size) = stretched(&s, Vec3::ZERO, WORLD, Vec3::splat(0.5));
        assert!((size - Vec3::new(2.0, 3.0, 1.0)).length() < 1e-4, "{size}");
        assert!((pos - Vec3::new(2.0, 1.5, 2.5)).length() < 1e-4, "{pos}");
    }

    #[test]
    fn scale_of_one_turned_part_follows_its_own_axes() {
        let rot = Quat::from_rotation_y(0.6);
        let s = start(Vec3::new(1.0, 2.0, 3.0), rot, Vec3::new(4.0, 6.0, 2.0));
        let m = glam::Mat3::from_quat(rot);
        let axes = [m.x_axis, m.y_axis, m.z_axis];
        let anchor = s.pos - axes[0] * 2.0;
        let (pos, size) = stretched(&s, anchor, axes, Vec3::new(1.5, 1.0, 1.0));
        assert!((size - Vec3::new(6.0, 6.0, 2.0)).length() < 1e-4, "{size}");
        assert!((pos - (s.pos + axes[0] * 1.0)).length() < 1e-4, "{pos}");
    }
}
