//! 3D viewport: camera, selection, gizmos, layout tools and mesh editing.

use crate::app::{Act, App, Elem, FlatPart, Tool};
use crate::keys::Cmd;
use crate::layout::Plane;
use crate::camera::View;
use crate::layout;
use crate::mesh::PolyMesh;
use crate::render::{self, push_seg, FrameParams, LineVtx, MeshBuf, Vtx};
use crate::scene::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use glam::{Mat4, Quat, Vec2, Vec3};

/// Range of the fly speed (units per second), shared with the settings window.
pub const CAM_SPEED_MIN: f32 = 4.0;
pub const CAM_SPEED_MAX: f32 = 400.0;
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub struct Hit {
    pub id: Id,
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Clone)]
pub struct Start {
    id: Id,
    pos: Vec3,
    rot: Quat,
    size: Vec3,
}

#[derive(Clone, Copy, PartialEq)]
pub enum AxisKind {
    Move,
    Scale,
    Rotate,
}

pub struct AxisDrag {
    kind: AxisKind,
    idx: usize,
    dir: Vec3,
    sign: f32,
    t0: f32,
    value: f32,
    starts: Vec<Start>,
    single: bool,
    center: Vec3,
    half: Vec3,
    pushed: bool,
}

pub enum Drag {
    None,
    Look,
    Pan { dist: f32 },
    Press { start: Pos2, hit: Option<Vec3>, toggle_off: Option<Id> },
    BoxSelect { start: Pos2 },
    Free { starts: Vec<Start>, grab: Vec3, center0: Vec3, half: Vec3, pushed: bool },
    Axis(AxisDrag),
    /// Layout drawing: `plane` is the face (wall, ceiling) when it is not the ground.
    Draw { start: Vec3, y: f32, plane: Option<Plane> },
    EditMove { axis: Vec3, origin: Vec3, t0: f32, start: Vec<Vec3>, moved: Vec<u32>, pushed: bool },
}

struct In {
    pos: Option<Pos2>,
    delta: egui::Vec2,
    p_pressed: bool,
    p_down: bool,
    s_pressed: bool,
    s_down: bool,
    m_pressed: bool,
    m_down: bool,
    scroll: f32,
    raw_scroll: f32,
    mods: egui::Modifiers,
    dt: f32,
}

struct Vp {
    rect: Rect,
    m: Mat4,
    aspect: f32,
}

impl Vp {
    fn project(&self, p: Vec3) -> Option<Pos2> {
        let c = self.m * p.extend(1.0);
        if c.w <= 1e-4 {
            return None;
        }
        Some(pos2(
            self.rect.left() + (c.x / c.w * 0.5 + 0.5) * self.rect.width(),
            self.rect.top() + (0.5 - c.y / c.w * 0.5) * self.rect.height(),
        ))
    }

    fn ndc(&self, p: Pos2) -> Vec2 {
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

const AXIS_COLORS: [Color32; 3] = [Color32::from_rgb(232, 76, 82), Color32::from_rgb(76, 176, 96), Color32::from_rgb(66, 142, 255)];
const HOT: Color32 = Color32::from_rgb(255, 214, 72);

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_sq();
    let t = if l2 < 1e-6 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
    (a + ab * t).distance(p)
}

/// Parameter along the line (lo + s·ld) of the point closest to the ray.
fn line_param(ro: Vec3, rd: Vec3, lo: Vec3, ld: Vec3) -> f32 {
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

fn axis_snap(n: Vec3) -> Vec3 {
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

fn rgba(c: [u8; 3], a: u8) -> [u8; 4] {
    [c[0], c[1], c[2], a]
}

fn col(c: Color32, a: u8) -> [u8; 4] {
    [c.r(), c.g(), c.b(), a]
}

fn push_part(part: &Part, color: [u8; 4], buf: &mut MeshBuf) {
    let mesh = part.shape.mesh();
    let base = buf.verts.len() as u32;
    let goff = part.rot.inverse() * part.pos;
    for v in &mesh.verts {
        let l = *v * part.size;
        let w = part.pos + part.rot * l;
        buf.verts.push(Vtx { pos: w.to_array(), grid: (l + goff).to_array(), color });
    }
    for f in &mesh.faces {
        for i in 1..f.len().saturating_sub(1) {
            buf.idx.extend([base + f[0], base + f[i], base + f[i + 1]]);
        }
    }
}

fn push_box(out: &mut Vec<LineVtx>, c: Vec3, axes: [Vec3; 3], half: Vec3, color: [u8; 4], w: f32) {
    let corner = |i: usize| {
        c + axes[0] * if i & 1 != 0 { half.x } else { -half.x }
            + axes[1] * if i & 2 != 0 { half.y } else { -half.y }
            + axes[2] * if i & 4 != 0 { half.z } else { -half.z }
    };
    for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
        push_seg(out, corner(a), corner(b), color, w);
    }
}

fn push_outline(out: &mut Vec<LineVtx>, part: &Part, color: [u8; 4], w: f32) {
    if matches!(part.shape, Shape::Block) || part.merged.is_some() {
        push_box(out, part.pos, part.axes(), part.size * 0.5, color, w);
    } else {
        let m = part.shape.mesh();
        let wv = part.world_verts();
        for (a, b) in m.edges() {
            push_seg(out, wv[a as usize], wv[b as usize], color, w);
        }
    }
}

fn elem_verts(mesh: &PolyMesh, mode: Elem, elems: &[usize]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    let mut add = |i: u32| {
        if !out.contains(&i) {
            out.push(i);
        }
    };
    let edges = if mode == Elem::Edge { mesh.edges() } else { Vec::new() };
    for e in elems {
        match mode {
            Elem::Vertex => add(*e as u32),
            Elem::Edge => {
                if let Some((a, b)) = edges.get(*e) {
                    add(*a);
                    add(*b);
                }
            }
            Elem::Face => {
                if let Some(f) = mesh.faces.get(*e) {
                    f.iter().for_each(|i| add(*i));
                }
            }
        }
    }
    out
}

impl App {
    pub fn snap(&self, v: f32) -> f32 {
        if self.cfg.move_snap_on && self.cfg.move_snap > 0.0 {
            (v / self.cfg.move_snap).round() * self.cfg.move_snap
        } else {
            v
        }
    }

    pub fn pick(&self, ro: Vec3, rd: Vec3, skip_selected: bool) -> Option<Hit> {
        let mut best: Option<(f32, Id, Vec3)> = None;
        for f in &self.flat {
            if !f.pickable || (skip_selected && f.selected) {
                continue;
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

    fn starts(&self) -> Vec<Start> {
        self.selected_parts()
            .into_iter()
            .filter_map(|id| self.scene.part(id).map(|p| Start { id, pos: p.pos, rot: p.rot, size: p.size }))
            .collect()
    }

    fn gizmo_frame(&self) -> Option<Frame> {
        let parts = self.selected_parts();
        if parts.len() == 1 {
            let p = self.scene.part(parts[0])?;
            return Some(Frame { center: p.pos, axes: p.axes(), half: p.size * 0.5, single: true });
        }
        let (lo, hi) = self.scene.bounds(&parts)?;
        Some(Frame { center: (lo + hi) * 0.5, axes: [Vec3::X, Vec3::Y, Vec3::Z], half: (hi - lo) * 0.5, single: false })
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

    fn gizmo_hit(&self, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3) -> Option<Drag> {
        let f = self.gizmo_frame()?;
        let (idx, dir) = self.handle_at(v, &f, mouse)?;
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
        }))
    }

    fn update_axis(&mut self, d: &mut AxisDrag, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3, mods: egui::Modifiers) {
        let delta = match d.kind {
            AxisKind::Rotate => {
                let c = v.project(d.center).unwrap_or(v.rect.center());
                let a = (-(mouse.y - c.y)).atan2(mouse.x - c.x);
                let mut da = ((a - d.t0 + PI).rem_euclid(TAU) - PI) * d.sign;
                if self.cfg.rot_snap_on {
                    let s = self.cfg.rot_snap.to_radians();
                    da = (da / s).round() * s;
                }
                da
            }
            _ => self.snap(line_param(ro, rd, d.center, d.dir) - d.t0),
        };
        let sym = mods.command && d.kind == AxisKind::Scale;
        self.measure = Some(match d.kind {
            AxisKind::Rotate => format!("{:.0}°", delta.to_degrees()),
            AxisKind::Move => format!("{:+.2}", delta),
            AxisKind::Scale => format!("{:+.2}", delta * if sym { 2.0 } else { 1.0 }),
        });
        if delta == d.value && d.pushed {
            return;
        }
        if delta == 0.0 && !d.pushed {
            return;
        }
        d.value = delta;
        if !d.pushed {
            self.push_undo();
            d.pushed = true;
        }
        let k = if sym { 2.0 } else { 1.0 };
        for s in &d.starts {
            let Some(p) = self.scene.part_mut(s.id) else { continue };
            match d.kind {
                AxisKind::Move => p.pos = s.pos + d.dir * delta,
                AxisKind::Rotate => {
                    let q = Quat::from_axis_angle(d.dir, delta);
                    p.pos = d.center + q * (s.pos - d.center);
                    p.rot = (q * s.rot).normalize();
                }
                AxisKind::Scale if d.single => {
                    let new = (s.size[d.idx] + delta * k).max(MIN_SIZE);
                    let real = new - s.size[d.idx];
                    p.size = s.size;
                    p.size[d.idx] = new;
                    p.pos = if sym { s.pos } else { s.pos + d.dir * (real * 0.5) };
                }
                AxisKind::Scale => {
                    // Several items: uniform scale from the opposite face (like models in Roblox).
                    let ext = (d.half[d.idx] * 2.0).max(1e-3);
                    let f = ((ext + delta * k) / ext).max(0.01);
                    let anchor = if sym { d.center } else { d.center - d.dir * d.half[d.idx] };
                    p.pos = anchor + (s.pos - anchor) * f;
                    p.size = (s.size * f).max(Vec3::splat(MIN_SIZE));
                }
            }
        }
        self.dirty_dyn = true;
        self.modified = true;
    }

    fn begin_free(&mut self, grab: Vec3) -> Drag {
        let starts = self.starts();
        let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
        match self.scene.bounds(&ids) {
            Some((lo, hi)) => Drag::Free { starts, grab, center0: (lo + hi) * 0.5, half: (hi - lo) * 0.5, pushed: false },
            None => Drag::None,
        }
    }

    /// Offset for a free drag: slides over the surfaces under the mouse.
    fn free_delta(&self, ro: Vec3, rd: Vec3, grab: Vec3, center0: Vec3, half: Vec3) -> Option<Vec3> {
        if self.cam.is_ortho() {
            let n = self.cam.forward();
            let p = ro + rd * ((grab - ro).dot(n) / rd.dot(n));
            let mut d = p - grab;
            let mut free = [false; 3];
            for i in 0..3 {
                free[i] = n[i].abs() < 0.5;
                d[i] = if free[i] { self.snap(d[i]) } else { 0.0 };
            }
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
            let mut free = [false; 3];
            for i in 0..3 {
                free[i] = n[i].abs() < 0.5;
                if free[i] {
                    d[i] = self.snap(d[i]);
                }
            }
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
                if p.negative || !straight || matches!(p.shape, Shape::Wedge) {
                    continue;
                }
                if let (Shape::Mesh(_), None) = (&p.shape, &p.merged) {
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
                let t = self.select_target(f.id, false);
                if !sel.contains(&t) {
                    sel.push(t);
                }
            }
        }
        self.set_sel(sel);
    }

    fn create_tree(&mut self, t: &Tree) -> Id {
        self.push_undo();
        let parent = self.insert_parent();
        let id = self.scene.insert_tree(parent, None, t);
        self.set_sel(vec![id]);
        self.touch();
        id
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
        if matches!(self.drag, Drag::None) && over {
            if inp.s_pressed && !ortho {
                self.drag = Drag::Look;
            } else if inp.m_pressed || inp.s_pressed {
                let dist = ray.map_or(30.0, |(o, d)| self.scene_dist(o, d));
                self.drag = Drag::Pan { dist };
            }
        }
        match self.drag {
            Drag::Look => {
                if !inp.s_down {
                    self.drag = Drag::None;
                    self.save_speed();
                } else {
                    self.cam.yaw += inp.delta.x * 0.0045;
                    self.cam.pitch = (self.cam.pitch - inp.delta.y * 0.0045).clamp(-1.55, 1.55);
                }
            }
            Drag::Pan { dist } => {
                if !(inp.s_down || inp.m_down) {
                    self.drag = Drag::None;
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
        if inp.s_down && (over || matches!(self.drag, Drag::Look | Drag::Pan { .. })) {
            // Raw wheel: one notch (about 40 points) is roughly 20% faster or slower.
            if inp.raw_scroll != 0.0 {
                let speed = (self.cfg.cam_speed * (inp.raw_scroll * 0.0045).exp()).clamp(CAM_SPEED_MIN, CAM_SPEED_MAX);
                self.cfg.cam_speed = speed;
                self.speed_scrolled = true;
                self.speed_scroll_t = now;
                self.say(trf!("Camera speed: {speed:.0}", "Velocidade da câmera: {speed:.0}"), false, now);
            }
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

        if ctx.wants_keyboard_input() || inp.mods.command || inp.mods.ctrl || inp.mods.alt {
            return;
        }
        let (fwd, side, vert) = ctx.input(|i| {
            let k = |c: Cmd| self.keys.held(i, c) as i32 as f32;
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

    fn transform_input(&mut self, resp: &egui::Response, inp: &In, over: bool, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3) {
        let multi = inp.mods.shift || inp.mods.command;
        if matches!(self.drag, Drag::None) {
            self.hover = if over { self.pick(ro, rd, false).map(|h| self.select_target(h.id, inp.mods.alt)) } else { None };
            if over && inp.p_pressed {
                if let Some(d) = self.gizmo_hit(v, mouse, ro, rd) {
                    self.drag = d;
                } else if let Some(h) = self.pick(ro, rd, false) {
                    let target = self.select_target(h.id, inp.mods.alt);
                    let mut toggle_off = None;
                    if !self.sel.contains(&target) {
                        if multi {
                            self.sel.push(target);
                        } else {
                            self.sel = vec![target];
                        }
                        self.dirty = true;
                    } else if multi {
                        toggle_off = Some(target);
                    }
                    self.drag = Drag::Press { start: mouse, hit: Some(h.point), toggle_off };
                } else {
                    self.drag = Drag::Press { start: mouse, hit: None, toggle_off: None };
                }
            }
        }

        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.drag = match drag {
            Drag::Press { start, hit, toggle_off } => {
                if !inp.p_down {
                    if let Some(t) = toggle_off {
                        self.sel.retain(|s| *s != t);
                        self.dirty = true;
                    } else if hit.is_none() && !multi && !self.sel.is_empty() {
                        self.set_sel(Vec::new());
                    }
                    Drag::None
                } else if (mouse - start).length() > 4.0 {
                    match hit {
                        Some(grab) => self.begin_free(grab),
                        None => Drag::BoxSelect { start },
                    }
                } else {
                    Drag::Press { start, hit, toggle_off }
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
            Drag::Free { starts, grab, center0, half, mut pushed } => {
                if !inp.p_down {
                    Drag::None
                } else {
                    if let Some(delta) = self.free_delta(ro, rd, grab, center0, half) {
                        if !pushed && delta.length_squared() > 0.0 {
                            self.push_undo();
                            pushed = true;
                        }
                        if pushed {
                            for s in &starts {
                                if let Some(p) = self.scene.part_mut(s.id) {
                                    p.pos = s.pos + delta;
                                }
                            }
                            self.dirty_dyn = true;
                            self.modified = true;
                        }
                    }
                    Drag::Free { starts, grab, center0, half, pushed }
                }
            }
            Drag::Axis(mut d) => {
                if !inp.p_down {
                    Drag::None
                } else {
                    self.update_axis(&mut d, v, mouse, ro, rd, inp.mods);
                    Drag::Axis(d)
                }
            }
            other => other,
        };

        if resp.double_clicked() {
            match self.pick(ro, rd, false) {
                Some(h) => {
                    let target = self.select_target(h.id, false);
                    if matches!(self.scene.node(target).kind, Kind::Model) {
                        self.edit_root = target;
                        self.expanded.insert(target);
                        self.reveal(target);
                        let inner = self.select_target(h.id, false);
                        self.set_sel(vec![inner]);
                    }
                }
                None => {
                    if self.edit_root != ROOT {
                        self.acts.push(Act::ExitModel);
                    }
                }
            }
        }
        if resp.secondary_clicked() && !self.speed_scrolled {
            if let Some(h) = self.pick(ro, rd, false) {
                let target = self.select_target(h.id, inp.mods.alt);
                if !self.sel.contains(&target) {
                    self.set_sel(vec![target]);
                }
            }
        }
    }

    fn layout_input(&mut self, resp: &egui::Response, inp: &In, over: bool, v: &Vp, ro: Vec3, rd: Vec3, now: f64) {
        self.hover = None;
        let hit = if over { self.pick(ro, rd, false) } else { None };
        let tool = self.tool;
        let step = if self.cfg.move_snap_on { self.cfg.move_snap } else { 0.0 };

        if matches!(tool, Tool::Door | Tool::Window) {
            let Some(h) = hit else { return };
            let Some(part) = self.scene.part(h.id) else { return };
            let p = &self.params;
            let (w, hh, sill, name) = if tool == Tool::Door {
                (p.door_w, p.door_h, None, tr!("Door", "Porta"))
            } else {
                (p.win_w, p.win_h, Some(p.win_fixed.then_some(p.win_sill)), tr!("Window", "Janela"))
            };
            let Some(neg) = layout::opening(part, h.point, axis_snap(h.normal), w, hh, sill, step) else { return };
            if inp.p_pressed {
                let before = self.scene.clone();
                let parent = self.scene.node(h.id).parent;
                let idx = self.scene.index_in_parent(h.id);
                let nid = self.scene.add(parent, Some(idx + 1), name, Kind::Part(neg));
                match self.merge_nodes(&[h.id, nid]) {
                    Ok(id) => {
                        self.scene_changed_from(before);
                        let target = self.select_target(id, false);
                        self.set_sel(vec![target]);
                    }
                    Err(e) => {
                        self.scene = before;
                        self.say(e, true, now);
                    }
                }
            } else {
                self.preview.push(neg);
            }
            return;
        }

        if tool == Tool::Stamp {
            let Some(preset) = self.preset_sel.and_then(|i| self.presets.get(i)) else {
                self.tool = Tool::Select;
                return;
            };
            if !over {
                return;
            }
            // Rests on the face under the mouse (ground, top, wall or ceiling); over empty space, on the drawing level.
            let (point, normal) = match &hit {
                Some(h) => (h.point, axis_snap(h.normal)),
                None => {
                    let y = self.params.base_y;
                    if rd.y.abs() < 1e-5 || (y - ro.y) / rd.y <= 0.0 {
                        return;
                    }
                    (ro + rd * ((y - ro.y) / rd.y), Vec3::Y)
                }
            };
            let tree = preset.place(self.stamp_seed, self.stamp_yaw, point, normal, step);
            if inp.p_pressed {
                let id = self.create_tree(&tree);
                self.expanded.remove(&id);
                self.reroll_stamp();
            } else {
                tree.each_part(&mut |p| self.preview.push(p.clone()));
            }
            return;
        }

        // The block can be drawn on any face: walls, ceilings and ramps.
        let face = match (&self.drag, &hit) {
            (Drag::Draw { plane, .. }, _) => *plane,
            (_, Some(h)) if tool == Tool::Block && !self.cam.is_ortho() && axis_snap(h.normal).y < 0.9 => Some(Plane::new(h.point, axis_snap(h.normal))),
            _ => None,
        };
        // Drawing plane: the configured level or, in the 3D view, the top of the part under the mouse.
        let y = match (&self.drag, self.wall_from) {
            (Drag::Draw { y, .. }, _) => *y,
            (_, Some((_, y))) if tool == Tool::Wall => y,
            _ => match &hit {
                Some(h) if !self.cam.is_ortho() && h.normal.y > 0.9 => h.point.y,
                _ => self.params.base_y,
            },
        };
        let pt = match &face {
            Some(pl) => pl.point(ro, rd, |x| self.snap(x)),
            None if rd.y.abs() > 1e-5 && (y - ro.y) / rd.y > 0.0 => {
                let p = ro + rd * ((y - ro.y) / rd.y);
                Some(Vec3::new(self.snap(p.x), y, self.snap(p.z)))
            }
            None => None,
        };
        let drawing = matches!(self.drag, Drag::Draw { .. });
        if !over && !drawing {
            return;
        }
        let Some(mut pt) = pt else { return };

        // Height key: locks the base where it is and the mouse then pulls the height.
        let can_lift = drawing || (tool == Tool::Wall && self.wall_from.is_some());
        let mut lifted = false;
        if can_lift && self.lift_down(inp.mods) {
            let axis = face.map_or(Vec3::Y, |f| f.n);
            let cur = if tool == Tool::Floor { self.params.floor } else { self.params.height };
            let (anchor, raw) = self.lift.unwrap_or((pt, cur));
            let raw = if rd.dot(axis).abs() < 0.97 {
                line_param(ro, rd, anchor, axis)
            } else {
                // Looking straight down the axis (floor plan): vertical mouse movement counts as height.
                raw - inp.delta.y * self.cam.world_per_px(anchor, v.rect.height())
            };
            self.lift = Some((anchor, raw));
            pt = anchor;
            let h = self.snap(raw).max(if step > 0.0 { step } else { 0.1 });
            if tool == Tool::Floor {
                self.params.floor = h;
            } else {
                self.params.height = h;
            }
            lifted = true;
        } else {
            self.lift = None;
        }
        self.cursor_pt = Some(pt);
        let lift_note = |app: &App| {
            if lifted {
                trf!(" · height {:.2}", " · altura {:.2}", if tool == Tool::Floor { app.params.floor } else { app.params.height })
            } else {
                String::new()
            }
        };

        match tool {
            Tool::Wall => {
                if let Some((a, _)) = self.wall_from {
                    if inp.mods.shift && !lifted {
                        let d = pt - a;
                        let ang = (d.z.atan2(d.x) / (PI / 4.0)).round() * (PI / 4.0);
                        let len = self.snap(d.length());
                        pt = a + Vec3::new(ang.cos(), 0.0, ang.sin()) * len;
                        self.cursor_pt = Some(pt);
                    }
                    let wall = layout::wall(a, pt, y, &self.params);
                    self.measure = Some(format!("{:.2}{}", (pt - a).length(), lift_note(self)));
                    if inp.p_pressed && over {
                        match &wall {
                            Some(t) => {
                                self.create_tree(t);
                                self.wall_from = Some((pt, y));
                                self.lift = None;
                            }
                            // Clicking the last point again ends the sequence.
                            None => self.wall_from = None,
                        }
                    } else if let Some(t) = &wall {
                        t.each_part(&mut |p| self.preview.push(p.clone()));
                    }
                } else if inp.p_pressed && over {
                    self.wall_from = Some((pt, y));
                }
                if resp.secondary_clicked() && !self.speed_scrolled {
                    self.wall_from = None;
                }
            }
            Tool::Pillar => {
                let t = layout::pillar(pt, y, &self.params);
                if inp.p_pressed && over {
                    self.create_tree(&t);
                } else {
                    t.each_part(&mut |p| self.preview.push(p.clone()));
                }
            }
            _ => {
                if inp.p_pressed && over && matches!(self.drag, Drag::None) {
                    self.drag = Drag::Draw { start: pt, y, plane: face };
                }
                if let Drag::Draw { start, y, plane } = self.drag {
                    let p = &self.params;
                    let tree = match (tool, &plane) {
                        (Tool::Block, Some(pl)) => layout::block_on(pl, start, pt, p),
                        (Tool::Block, None) => layout::block(start, pt, y, p),
                        (Tool::Room, _) => layout::room(start, pt, y, p),
                        (Tool::Floor, _) => layout::floor(start, pt, y, p),
                        (Tool::Stairs, _) => layout::stairs(start, pt, y, p),
                        (Tool::Ramp, _) => layout::ramp(start, pt, y, p),
                        _ => None,
                    };
                    let d = pt - start;
                    let (a, b) = match &plane {
                        Some(pl) => (d.dot(pl.u).abs(), d.dot(pl.v).abs()),
                        None => (d.x.abs(), d.z.abs()),
                    };
                    self.measure = Some(format!("{a:.2} × {b:.2}{}", lift_note(self)));
                    if !inp.p_down {
                        self.drag = Drag::None;
                        self.lift = None;
                        if let Some(t) = &tree {
                            let id = self.create_tree(t);
                            self.expanded.remove(&id);
                        }
                    } else if let Some(t) = &tree {
                        t.each_part(&mut |p| self.preview.push(p.clone()));
                    }
                }
            }
        }
    }

    fn edit_input(&mut self, inp: &In, over: bool, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3) {
        self.hover = None;
        let Some(edit) = &self.edit else { return };
        let (pid, mode) = (edit.part, edit.mode);
        let Some(part) = self.scene.part(pid) else {
            self.edit = None;
            return;
        };
        let mesh = part.shape.mesh();
        let wv = part.world_verts();
        let axes = part.axes();
        let sel_verts = elem_verts(&mesh, mode, &edit.elems);

        if matches!(self.drag, Drag::None) && over && inp.p_pressed {
            // Gizmo arrows take priority over element selection.
            let mut started = false;
            if !sel_verts.is_empty() {
                let origin = sel_verts.iter().map(|i| wv[*i as usize]).sum::<Vec3>() / sel_verts.len() as f32;
                let px = self.cam.world_per_px(origin, v.rect.height());
                for axis in axes {
                    let (Some(a), Some(b)) = (v.project(origin), v.project(origin + axis * (60.0 * px))) else { continue };
                    if seg_dist(mouse, a, b) < 9.0 && mouse.distance(a) > 6.0 {
                        self.drag = Drag::EditMove {
                            axis,
                            origin,
                            t0: line_param(ro, rd, origin, axis),
                            start: wv.clone(),
                            moved: sel_verts.clone(),
                            pushed: false,
                        };
                        started = true;
                        break;
                    }
                }
            }
            if !started {
                let picked = self.edit_pick(&mesh, &wv, mode, v, mouse, ro, rd);
                let edit = self.edit.as_mut().unwrap();
                match picked {
                    Some(e) => {
                        if inp.mods.shift || inp.mods.command {
                            if let Some(i) = edit.elems.iter().position(|x| *x == e) {
                                edit.elems.remove(i);
                            } else {
                                edit.elems.push(e);
                            }
                        } else {
                            edit.elems = vec![e];
                        }
                    }
                    None => {
                        if !(inp.mods.shift || inp.mods.command) {
                            edit.elems.clear();
                        }
                    }
                }
            }
        }

        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.drag = match drag {
            Drag::EditMove { axis, origin, t0, start, moved, mut pushed } => {
                if !inp.p_down {
                    Drag::None
                } else {
                    let d = self.snap(line_param(ro, rd, origin, axis) - t0);
                    self.measure = Some(format!("{:+.2}", d));
                    if d != 0.0 || pushed {
                        if !pushed {
                            self.push_undo();
                            pushed = true;
                        }
                        let mut verts = start.clone();
                        for i in &moved {
                            verts[*i as usize] += axis * d;
                        }
                        if let Some(p) = self.scene.part_mut(pid) {
                            p.set_world_verts(&verts);
                        }
                        self.dirty_dyn = true;
                        self.modified = true;
                    }
                    Drag::EditMove { axis, origin, t0, start, moved, pushed }
                }
            }
            other => other,
        };
    }

    fn edit_pick(&self, mesh: &PolyMesh, wv: &[Vec3], mode: Elem, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3) -> Option<usize> {
        match mode {
            Elem::Vertex => {
                let mut best: Option<(f32, usize)> = None;
                for (i, w) in wv.iter().enumerate() {
                    if let Some(s) = v.project(*w) {
                        let d = s.distance(mouse);
                        if d < 12.0 && best.map_or(true, |b| d < b.0) {
                            best = Some((d, i));
                        }
                    }
                }
                best.map(|b| b.1)
            }
            Elem::Edge => {
                let mut best: Option<(f32, usize)> = None;
                for (i, (a, b)) in mesh.edges().iter().enumerate() {
                    if let (Some(a), Some(b)) = (v.project(wv[*a as usize]), v.project(wv[*b as usize])) {
                        let d = seg_dist(mouse, a, b);
                        if d < 9.0 && best.map_or(true, |x| d < x.0) {
                            best = Some((d, i));
                        }
                    }
                }
                best.map(|b| b.1)
            }
            Elem::Face => self.edit.as_ref().and_then(|e| self.scene.part(e.part)).and_then(|p| p.ray_face(ro, rd)),
        }
    }

    // ---- draw batches ------------------------------------------------------

    fn walk_flat(&self, id: Id, sel: &HashSet<Id>, mut selected: bool, mut inside: bool, mut locked: bool, out: &mut Vec<FlatPart>) {
        let n = self.scene.node(id);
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
            self.walk_flat(*c, sel, selected, inside, locked, out);
        }
    }

    fn build_batches(&mut self) {
        if self.dirty {
            if !self.scene.exists(self.edit_root) {
                self.edit_root = ROOT;
            }
            let sel: HashSet<Id> = self.sel.iter().copied().collect();
            let mut flat = std::mem::take(&mut self.flat);
            flat.clear();
            self.walk_flat(ROOT, &sel, false, false, false, &mut flat);
            self.flat = flat;
        }
        let do_static = self.dirty;
        let do_dyn = self.dirty || self.dirty_dyn || !self.preview.is_empty() || self.preview_drawn;
        if !do_static && !do_dyn {
            return;
        }
        let t = self.theme();
        let mut bufs: [MeshBuf; 4] = Default::default();
        for f in &self.flat {
            if (f.selected && !do_dyn) || (!f.selected && !do_static) {
                continue;
            }
            let Some(p) = self.scene.part(f.id) else { continue };
            let base = if f.selected { render::DYN_OPAQUE } else { render::STATIC_OPAQUE };
            if p.negative {
                push_part(p, [255, 84, 84, if f.dim { 50 } else { 105 }], &mut bufs[base + 1]);
            } else if f.dim {
                // Outside the model being edited: faded toward the background color.
                let bg = t.sky_bottom;
                let mix = |a: u8, b: u8| ((a as u16 * 2 + b as u16 * 3) / 5) as u8;
                push_part(p, [mix(p.color[0], bg.r()), mix(p.color[1], bg.g()), mix(p.color[2], bg.b()), 255], &mut bufs[base]);
            } else {
                push_part(p, rgba(p.color, 255), &mut bufs[base]);
            }
        }
        if do_dyn {
            for p in &self.preview {
                let c = if p.negative { [255, 84, 84, 120] } else { col(t.accent, 110) };
                push_part(p, c, &mut bufs[render::DYN_ALPHA]);
            }
        }
        let [so, sa, d_o, da] = bufs;
        if let Ok(mut r) = self.renderer.lock() {
            if do_static {
                r.pending[render::STATIC_OPAQUE] = Some(so);
                r.pending[render::STATIC_ALPHA] = Some(sa);
            }
            if do_dyn {
                r.pending[render::DYN_OPAQUE] = Some(d_o);
                r.pending[render::DYN_ALPHA] = Some(da);
            }
        }
        self.preview_drawn = !self.preview.is_empty();
        self.dirty = false;
        self.dirty_dyn = false;
    }

    fn build_lines(&self, v: &Vp) -> Vec<LineVtx> {
        let t = self.theme();
        let mut out = Vec::new();
        let accent = col(t.accent, 255);
        let editing = self.edit.as_ref().map(|e| e.part);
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
                        if editing != Some(*id) {
                            push_outline(&mut out, p, accent, 2.0);
                        }
                    }
                    _ => {
                        let mut ids = Vec::new();
                        self.scene.parts_under(*id, &mut ids);
                        if let Some((lo, hi)) = self.scene.bounds(&ids) {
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
        for p in &self.preview {
            push_outline(&mut out, p, if p.negative { [255, 84, 84, 255] } else { accent }, 1.6);
        }
        if let Some(c) = self.cursor_pt {
            let s = (self.cam.world_per_px(c, v.rect.height()) * 9.0).max(0.05);
            push_seg(&mut out, c - Vec3::X * s, c + Vec3::X * s, accent, 2.0);
            push_seg(&mut out, c - Vec3::Z * s, c + Vec3::Z * s, accent, 2.0);
        }
        if let Some((a, _)) = self.wall_from {
            let s = (self.cam.world_per_px(a, v.rect.height()) * 5.0).max(0.03);
            push_box(&mut out, a, [Vec3::X, Vec3::Y, Vec3::Z], Vec3::new(s, 0.0, s), accent, 2.0);
        }
        out
    }

    // ---- frame -------------------------------------------------------------

    pub fn viewport(&mut self, ui: &mut egui::Ui) {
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

        let (inp, now) = ui.input(|i| {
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
                    m_pressed: p.button_pressed(Middle),
                    m_down: p.button_down(Middle),
                    scroll: i.smooth_scroll_delta.y,
                    raw_scroll: i.raw_scroll_delta.y,
                    mods: i.modifiers,
                    dt: i.stable_dt.min(0.1),
                },
                i.time,
            )
        });
        let over = resp.hovered() && inp.pos.map_or(false, |p| rect.contains(p) && !self.overlay_rects.iter().any(|r| r.contains(p)));

        let aspect = rect.width() / rect.height();
        let pre = Vp { rect, aspect, m: self.cam.view_proj(aspect) };
        self.camera_input(ui.ctx(), &inp, over, &pre);
        let v = Vp { rect, aspect, m: self.cam.view_proj(aspect) };

        self.cursor_pt = None;
        self.measure = None;
        self.preview.clear();
        if let Some(mouse) = inp.pos {
            let (ro, rd) = self.cam.ray(v.ndc(mouse), aspect);
            if self.edit.is_some() {
                self.edit_input(&inp, over, &v, mouse, ro, rd);
            } else if self.tool.is_layout() {
                self.layout_input(&resp, &inp, over, &v, ro, rd, now);
            } else {
                self.transform_input(&resp, &inp, over, &v, mouse, ro, rd);
            }
        }
        if (!self.tool.is_layout() || self.edit.is_some()) && !(self.speed_scrolled && !ui.ctx().is_context_menu_open()) {
            resp.context_menu(|ui| {
                ui.set_min_width(220.0);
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

        self.build_batches();
        let lines = self.build_lines(&v);
        let error = match self.renderer.lock() {
            Ok(mut r) => {
                r.pending_lines = Some(lines);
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
        let params = FrameParams {
            view_proj: v.m,
            eye: self.cam.eye(),
            fwd: self.cam.forward(),
            ortho: self.cam.is_ortho(),
            show_grid: self.cfg.show_grid,
            tex_grid: self.cfg.tex_grid,
            grid_origin,
            grid_u,
            grid_v,
            grid_color: [t.grid.r() as f32 / 255.0, t.grid.g() as f32 / 255.0, t.grid.b() as f32 / 255.0, 0.42],
            depth,
            grid_extent: if self.cam.is_ortho() { self.cam.ortho_h * aspect.max(1.0) * 1.6 } else { 900.0 },
        };
        let renderer = self.renderer.clone();
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let px = info.viewport_in_pixels();
                if let Ok(mut r) = renderer.lock() {
                    r.paint(painter.gl(), [px.width_px as f32, px.height_px as f32], &params);
                }
            })),
        });

        self.overlay(ui, &v, &inp, over);
        self.viewport_ui(ui, rect, error);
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

        if let Some(edit) = &self.edit {
            if let Some(part) = self.scene.part(edit.part) {
                let mesh = part.shape.mesh();
                let wv = part.world_verts();
                let sv: Vec<Option<Pos2>> = wv.iter().map(|w| v.project(*w)).collect();
                let edges = mesh.edges();
                for (a, b) in &edges {
                    if let (Some(a), Some(b)) = (sv[*a as usize], sv[*b as usize]) {
                        p.line_segment([a, b], Stroke::new(1.3_f32, t.accent.gamma_multiply(0.9)));
                    }
                }
                match edit.mode {
                    Elem::Vertex => {
                        for (i, s) in sv.iter().enumerate() {
                            if let Some(s) = s {
                                let on = edit.elems.contains(&i);
                                p.circle_filled(*s, if on { 5.5 } else { 4.0 }, if on { HOT } else { t.accent });
                                p.circle_stroke(*s, if on { 5.5 } else { 4.0 }, Stroke::new(1.0_f32, Color32::from_black_alpha(160)));
                            }
                        }
                    }
                    Elem::Edge => {
                        for e in &edit.elems {
                            if let Some((a, b)) = edges.get(*e) {
                                if let (Some(a), Some(b)) = (sv[*a as usize], sv[*b as usize]) {
                                    p.line_segment([a, b], Stroke::new(3.5_f32, HOT));
                                }
                            }
                        }
                    }
                    Elem::Face => {
                        for e in &edit.elems {
                            if let Some(f) = mesh.faces.get(*e) {
                                let pts: Vec<Pos2> = f.iter().filter_map(|i| sv[*i as usize]).collect();
                                if pts.len() == f.len() {
                                    p.add(egui::Shape::convex_polygon(pts, HOT.gamma_multiply(0.35), Stroke::new(2.0_f32, HOT)));
                                }
                            }
                        }
                    }
                }
                let sel = elem_verts(&mesh, edit.mode, &edit.elems);
                if !sel.is_empty() {
                    let (origin, active) = match &self.drag {
                        Drag::EditMove { axis, start, moved, .. } => {
                            let _ = start;
                            (moved.iter().map(|i| wv[*i as usize]).sum::<Vec3>() / moved.len() as f32, Some(*axis))
                        }
                        _ => (sel.iter().map(|i| wv[*i as usize]).sum::<Vec3>() / sel.len() as f32, None),
                    };
                    let px = self.cam.world_per_px(origin, v.rect.height());
                    for (i, axis) in part.axes().into_iter().enumerate() {
                        let (Some(a), Some(b)) = (v.project(origin), v.project(origin + axis * (60.0 * px))) else { continue };
                        let hot = active == Some(axis) || (active.is_none() && over && seg_dist(mouse, a, b) < 9.0 && mouse.distance(a) > 6.0);
                        arrow(&p, a, b, if hot { HOT } else { AXIS_COLORS[i] });
                    }
                }
            }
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
                            p.add(egui::Shape::line(pts, Stroke::new(if hot { 3.0 } else { 2.0_f32 }, if hot { HOT } else { AXIS_COLORS[i] })));
                        }
                    }
                    _ => {
                        for h in self.handles(v, &f) {
                            let (Some(a), Some(b)) = (v.project(h.a), v.project(h.b)) else { continue };
                            let c = if is_hot(h.idx, h.dir) { HOT } else { AXIS_COLORS[h.idx] };
                            if self.tool == Tool::Move {
                                arrow(&p, a, b, c);
                            } else {
                                p.line_segment([a, b], Stroke::new(2.0_f32, c));
                                p.circle_filled(b, 6.5, c);
                                p.circle_stroke(b, 6.5, Stroke::new(1.0_f32, Color32::from_black_alpha(140)));
                            }
                        }
                    }
                }
            }
        }

        if let Some(text) = &self.measure {
            let pos = mouse + vec2(16.0, 18.0);
            let galley = p.layout_no_wrap(text.clone(), FontId::proportional(12.5), t.text);
            let r = Rect::from_min_size(pos, galley.size()).expand2(vec2(7.0, 4.0));
            p.rect_filled(r, 6.0, t.window.gamma_multiply(0.94));
            p.galley(pos, galley, t.text);
        }
    }

    /// Floating controls over the viewport.
    fn viewport_ui(&mut self, ui: &mut egui::Ui, rect: Rect, error: Option<String>) {
        let t = self.theme();
        let mut rects = Vec::new();
        let frame = egui::Frame::new().fill(t.panel.gamma_multiply(0.94)).stroke(Stroke::new(1.0_f32, t.border)).corner_radius(8).inner_margin(egui::Margin::same(4));

        let r = Rect::from_min_size(rect.left_top() + vec2(10.0, 10.0), vec2(320.0, 34.0));
        let out = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(r), |ui| {
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (view, label, tip) in [
                        (View::Persp, "3D", tr!("Perspective view", "Vista em perspectiva")),
                        (View::Top, tr!("Plan", "Planta"), tr!("Top-down view, like a 2D floor plan", "Vista de cima, como uma planta 2D")),
                        (View::Front, tr!("Front", "Frente"), tr!("Front view", "Vista frontal")),
                        (View::Side, tr!("Side", "Lado"), tr!("Side view", "Vista lateral")),
                    ] {
                        if ui.selectable_label(self.cam.view == view, label).on_hover_text(tip).clicked() {
                            self.acts.push(Act::View(view));
                        }
                    }
                });
            })
            .response
            .rect
        });
        rects.push(out.inner);

        if self.edit_root != ROOT && self.scene.exists(self.edit_root) {
            let name = self.scene.node(self.edit_root).name.clone();
            let r = Rect::from_center_size(pos2(rect.center().x, rect.top() + 27.0), vec2(420.0, 34.0));
            let out = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Center)), |ui| {
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(tr!("Editing model", "Editando modelo")).color(t.text_dim));
                        ui.label(egui::RichText::new(name).strong().color(t.accent));
                        if ui.button(tr!("Exit", "Sair")).on_hover_text(tr!("Go back to selecting the whole model (Esc)", "Voltar a selecionar o modelo inteiro (Esc)")).clicked() {
                            self.acts.push(Act::ExitModel);
                        }
                    });
                })
                .response
                .rect
            });
            rects.push(out.inner);
        }

        if let Some(e) = error {
            ui.painter_at(rect).text(
                rect.center(),
                Align2::CENTER_CENTER,
                trf!("Could not start the renderer:\n{e}", "Não foi possível iniciar o renderizador:\n{e}"),
                FontId::proportional(14.0),
                Color32::from_rgb(235, 110, 110),
            );
        }
        if matches!(self.tool, Tool::Block | Tool::Wall | Tool::Room | Tool::Floor | Tool::Stairs | Tool::Ramp | Tool::Pillar)
            && matches!(self.cam.view, View::Front | View::Side)
            && self.tool != Tool::Stamp
        {
            ui.painter_at(rect).text(
                pos2(rect.center().x, rect.bottom() - 18.0),
                Align2::CENTER_BOTTOM,
                tr!("Draw in the 3D view or the Plan view", "Desenhe na vista 3D ou na Planta"),
                FontId::proportional(13.0),
                t.text_dim,
            );
        }
        self.overlay_rects = rects;
    }
}

fn arrow(p: &egui::Painter, a: Pos2, b: Pos2, c: Color32) {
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
