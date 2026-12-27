//! Layout tools: generate parts from points drawn on the floor plan.

use crate::doors::{self, Open, Top};
use crate::materials::Surface;
use crate::scene::{Kind, Part, Shape, Tree, DEFAULT_COLOR};
use crate::walls::WallStyle;
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// The options of the pieces. They are kept in the settings, so each tool goes
/// on the way it was left.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub height: f32,
    /// Blocks have a height of their own, the last one pulled with the mouse.
    pub block_h: f32,
    pub thickness: f32,
    pub floor: f32,
    pub step: f32,
    pub door_w: f32,
    pub door_h: f32,
    pub win_w: f32,
    pub win_h: f32,
    /// Doors and windows open the wall; otherwise they are solid pieces on it.
    pub negate: bool,
    /// Holes go all the way through, or only this deep.
    pub through: bool,
    pub deep: f32,
    pub top: Top,
    pub room_floor: bool,
    pub room_ceiling: bool,
    pub wall_style: WallStyle,
    /// Height and thickness of each style of wall.
    pub walls: [[f32; 2]; WallStyle::ALL.len()],
    /// Distance between the posts of a fence.
    pub posts: f32,
    /// Level (Y height) at which the floor plan is drawn.
    #[serde(skip)]
    pub base_y: f32,
    pub color: [u8; 3],
    /// Material of the new pieces, and their colors when they are several.
    pub mat: Option<Surface>,
    pub grad: Option<crate::paint::Gradient>,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            height: 12.0,
            block_h: 4.0,
            thickness: 1.0,
            floor: 1.0,
            step: 1.0,
            door_w: 5.0,
            door_h: 8.0,
            win_w: 6.0,
            win_h: 4.0,
            negate: true,
            through: true,
            deep: 1.0,
            top: Top::Flat,
            room_floor: true,
            room_ceiling: false,
            wall_style: WallStyle::Stone,
            walls: WallStyle::ALL.map(WallStyle::size),
            posts: 6.0,
            base_y: 0.0,
            color: DEFAULT_COLOR,
            mat: None,
            grad: None,
        }
    }
}

fn rect(a: Vec3, b: Vec3) -> Option<(Vec3, Vec3)> {
    let lo = a.min(b);
    let hi = a.max(b);
    ((hi.x - lo.x) > 0.01 && (hi.z - lo.z) > 0.01).then_some((lo, hi))
}

fn boxed(name: &str, center: Vec3, size: Vec3, color: [u8; 3]) -> Tree {
    Tree::part(name, Part::block(center, size, color))
}

pub fn block(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (lo, hi) = rect(a, b)?;
    let c = (lo + hi) * 0.5;
    Some(boxed(tr!("Block", "Bloco"), Vec3::new(c.x, y + p.height * 0.5, c.z), Vec3::new(hi.x - lo.x, p.height, hi.z - lo.z), p.color))
}

pub fn floor(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (lo, hi) = rect(a, b)?;
    let c = (lo + hi) * 0.5;
    Some(boxed(tr!("Floor", "Piso"), Vec3::new(c.x, y + p.floor * 0.5, c.z), Vec3::new(hi.x - lo.x, p.floor, hi.z - lo.z), p.color))
}

pub fn room(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (lo, hi) = rect(a, b)?;
    let (w, d, t, h) = (hi.x - lo.x, hi.z - lo.z, p.thickness, p.height);
    if w <= 2.0 * t + 0.01 || d <= 2.0 * t + 0.01 {
        return None;
    }
    let c = (lo + hi) * 0.5;
    // Walls between the four corners, so any of them can be pulled later.
    // Two go around the corner and the other two stop against them.
    let r = t * 0.5;
    let at = |x: f32, z: f32| Vec3::new(x, y, z);
    let (nw, ne, sw, se) = (at(lo.x + r, lo.z + r), at(hi.x - r, lo.z + r), at(lo.x + r, hi.z - r), at(hi.x - r, hi.z - r));
    let wall = |name: &str, a: Vec3, b: Vec3, e: f32| crate::walls::segment(a, b, y, h, t, [e; 2], p.color).map(|w| Tree::part(name, w));
    let mut ch = vec![
        wall(tr!("North wall", "Parede norte"), nw, ne, r)?,
        wall(tr!("South wall", "Parede sul"), sw, se, r)?,
        wall(tr!("West wall", "Parede oeste"), nw, sw, -r)?,
        wall(tr!("East wall", "Parede leste"), ne, se, -r)?,
    ];
    let inner = Vec3::new(w - 2.0 * t, p.floor, d - 2.0 * t);
    if p.room_floor {
        ch.push(boxed(tr!("Floor", "Piso"), Vec3::new(c.x, y + p.floor * 0.5, c.z), inner, p.color));
    }
    if p.room_ceiling {
        ch.push(boxed(tr!("Ceiling", "Teto"), Vec3::new(c.x, y + h - p.floor * 0.5, c.z), inner, p.color));
    }
    Some(Tree::group(tr!("Room", "Sala"), Kind::Model, ch))
}

/// Dominant drag direction: (axis is X?, sign, length, width).
fn run_dir(a: Vec3, b: Vec3) -> Option<(bool, f32, f32, f32)> {
    let d = b - a;
    let along_x = d.x.abs() >= d.z.abs();
    let (run, width) = if along_x { (d.x, d.z.abs()) } else { (d.z, d.x.abs()) };
    (run.abs() > 0.01 && width > 0.01).then_some((along_x, run.signum(), run.abs(), width))
}

/// How many steps stairs this tall have.
pub fn step_count(h: f32, step: f32) -> u32 {
    (h / step.max(0.02)).round().clamp(1.0, 400.0) as u32
}

pub fn stairs(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (along_x, sign, run, width) = run_dir(a, b)?;
    let n = step_count(p.height, p.step) as f32;
    let sh = p.height / n;
    let tread = run / n;
    let c = (a + b) * 0.5;
    let mut ch = Vec::new();
    for i in 0..n as usize {
        let h = (i + 1) as f32 * sh;
        let off = sign * (i as f32 + 0.5) * tread;
        let (pos, size) = if along_x {
            (Vec3::new(a.x + off, y + h * 0.5, c.z), Vec3::new(tread, h, width))
        } else {
            (Vec3::new(c.x, y + h * 0.5, a.z + off), Vec3::new(width, h, tread))
        };
        ch.push(boxed(&trf!("Step {}", "Degrau {}", i + 1), pos, size, p.color));
    }
    Some(Tree::group(tr!("Stairs", "Escada"), Kind::Model, ch))
}

pub fn ramp(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (along_x, sign, run, width) = run_dir(a, b)?;
    let c = (a + b) * 0.5;
    let angle = match (along_x, sign > 0.0) {
        (false, true) => 0.0,
        (true, true) => std::f32::consts::FRAC_PI_2,
        (false, false) => std::f32::consts::PI,
        (true, false) => -std::f32::consts::FRAC_PI_2,
    };
    let part = Part {
        pos: Vec3::new(c.x, y + p.height * 0.5, c.z),
        rot: Quat::from_rotation_y(angle),
        size: Vec3::new(width, p.height, run),
        color: p.color,
        shape: Shape::Wedge,
        negative: false,
        merged: None,
        wall: None,
        open: None,
        tag: 0,
        mat: None,
        grad: None,
    };
    Some(Tree::part(tr!("Ramp", "Rampa"), part))
}

/// Face being drawn on: a point, two axes on the face and the normal.
#[derive(Clone, Copy)]
pub struct Plane {
    pub o: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub n: Vec3,
}

impl Plane {
    pub fn new(o: Vec3, n: Vec3) -> Plane {
        let n = n.normalize_or(Vec3::Y);
        let mut u = Vec3::Y.cross(n);
        if u.length_squared() < 1e-6 {
            u = Vec3::X;
        }
        let u = u.normalize();
        Plane { o, u, v: n.cross(u), n }
    }

    /// Point on the face under the ray, with both coordinates passed through `snap`.
    pub fn point(&self, ro: Vec3, rd: Vec3, snap: impl Fn(f32) -> f32) -> Option<Vec3> {
        let den = rd.dot(self.n);
        if den.abs() < 1e-5 {
            return None;
        }
        let t = (self.o - ro).dot(self.n) / den;
        if t <= 0.0 {
            return None;
        }
        let p = ro + rd * t;
        Some(self.u * snap(p.dot(self.u)) + self.v * snap(p.dot(self.v)) + self.n * self.o.dot(self.n))
    }

    fn axis_aligned(&self) -> bool {
        self.n.abs().max_element() > 0.999
    }
}

/// Block drawn on any face (wall, ceiling, ramp), extruding out of it.
pub fn block_on(pl: &Plane, a: Vec3, b: Vec3, p: &Params) -> Option<Tree> {
    let d = b - a;
    let (du, dv) = (d.dot(pl.u).abs(), d.dot(pl.v).abs());
    if du < 0.01 || dv < 0.01 {
        return None;
    }
    let center = (a + b) * 0.5 + pl.n * (p.height * 0.5);
    let part = if pl.axis_aligned() {
        // Axis-aligned face: unrotated block, with the size already in world axes.
        let size = pl.u.abs() * du + pl.v.abs() * dv + pl.n.abs() * p.height;
        Part::block(center, size, p.color)
    } else {
        let mut part = Part::block(center, Vec3::new(du, dv, p.height), p.color);
        part.rot = Quat::from_mat3(&Mat3::from_cols(pl.u, pl.v, pl.n)).normalize();
        part
    };
    Some(Tree::part(tr!("Block", "Bloco"), part))
}

/// Color of the negative part behind a door or window. It doubles as the
/// mark that tells an opening apart from other cutting parts, so openings in
/// projects saved by older versions can be moved too.
pub const OPENING_COLOR: [u8; 3] = [255, 90, 90];

/// Is this the cutting part of a door or window made with the Door/Window tools?
pub fn is_opening(p: &Part) -> bool {
    p.negative && p.color == OPENING_COLOR && (p.open.is_some() || matches!(p.shape, Shape::Block)) && p.merged.is_none()
}

/// Half the reach of a part along a direction.
pub fn reach(p: &Part, d: Vec3) -> f32 {
    let a = p.axes();
    (0..3).map(|i| a[i].dot(d).abs() * p.size[i] * 0.5).sum()
}

/// The axis of the part that a face normal belongs to, when the face is one
/// of the six sides of its box: (axis index, outward direction).
fn box_face(p: &Part, n: Vec3) -> Option<(usize, Vec3)> {
    let a = p.axes();
    let i = (0..3).max_by(|x, y| a[*x].dot(n).abs().total_cmp(&a[*y].dot(n).abs()))?;
    let d = a[i].dot(n);
    (d.abs() > 0.999).then(|| (i, a[i] * d.signum()))
}

/// The edge direction of the part, lying on the face with normal `n`, that
/// is closest to `want` (either way round). `skip` is the axis of the face.
fn edge_along(p: &Part, n: Vec3, want: Vec3, skip: Option<usize>) -> Option<(usize, Vec3)> {
    let a = p.axes();
    let mut best: Option<(f32, usize, Vec3)> = None;
    for j in 0..3 {
        if skip == Some(j) {
            continue;
        }
        let flat = a[j] - n * a[j].dot(n);
        if flat.length() < 0.5 {
            continue;
        }
        let flat = flat.normalize();
        let d = flat.dot(want);
        if best.map_or(true, |b| d.abs() > b.0) {
            best = Some((d.abs(), j, if d < 0.0 { -flat } else { flat }));
        }
    }
    best.map(|(_, j, v)| (j, v))
}

/// Drawing frame borrowed from a face of another part: Y points out of the
/// face, X and Z run along that part's own edges and the origin is a corner
/// of the face. Whatever is drawn in it lines up with the part, however the
/// part was turned.
#[derive(Clone, Copy)]
pub struct Align {
    pub rot: Quat,
    pub pos: Vec3,
}

impl Align {
    pub fn on_face(part: &Part, point: Vec3, normal: Vec3) -> Align {
        let n = normal.normalize_or(Vec3::Y);
        let face = box_face(part, n);
        let y = face.map_or(n, |f| f.1);
        // Where X would point without the alignment: the part's edge closest to it is used.
        let want = if y.y.abs() > 0.7 { Vec3::X } else { Vec3::Y.cross(y).normalize_or(Vec3::X) };
        let edge = edge_along(part, y, want, face.map(|f| f.0));
        let x = edge.map_or_else(|| Plane::new(point, y).u, |e| e.1);
        let z = x.cross(y);
        let rot = Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize();
        // The grid starts at the corner of the face (the middle of it on slanted faces).
        let mut pos = part.pos + y * (point - part.pos).dot(y);
        if face.is_some() {
            pos -= x * reach(part, x) + z * reach(part, z);
        }
        Align { rot, pos }
    }

    pub fn local(&self, p: Vec3) -> Vec3 {
        self.rot.inverse() * (p - self.pos)
    }

    pub fn local_dir(&self, d: Vec3) -> Vec3 {
        self.rot.inverse() * d
    }

    pub fn world(&self, p: Vec3) -> Vec3 {
        self.pos + self.rot * p
    }

    /// Moves a tree built in the frame's own space out to the world.
    pub fn apply(&self, tree: &mut Tree) {
        tree.each_part_mut(&mut |p| {
            p.pos = self.world(p.pos);
            p.rot = (self.rot * p.rot).normalize();
            straighten(p);
        });
    }
}

/// A plain block turned by whole quarter turns is the same block with its
/// sizes swapped: keep it unrotated, as the drawing tools make it.
fn straighten(p: &mut Part) {
    if !matches!(p.shape, Shape::Block) || p.merged.is_some() {
        return;
    }
    let m = Mat3::from_quat(p.rot);
    if [m.x_axis, m.y_axis, m.z_axis].iter().all(|a| a.abs().max_element() > 0.99999) {
        p.size = m.x_axis.abs() * p.size.x + m.y_axis.abs() * p.size.y + m.z_axis.abs() * p.size.z;
        p.rot = Quat::IDENTITY;
    }
}

/// The rotation made only of quarter turns that is closest to `q`.
pub fn quarter_turns(q: Quat) -> Quat {
    let m = Mat3::from_quat(q).to_cols_array_2d();
    let mut out = [[0.0f32; 3]; 3];
    let (mut cols, mut rows) = ([false; 3], [false; 3]);
    let mut last = 0;
    for _ in 0..3 {
        let mut best = (0, 0, -1.0f32);
        for c in 0..3 {
            for r in 0..3 {
                if !cols[c] && !rows[r] && m[c][r].abs() > best.2 {
                    best = (c, r, m[c][r].abs());
                }
            }
        }
        let (c, r, _) = best;
        out[c][r] = if m[c][r] < 0.0 { -1.0 } else { 1.0 };
        cols[c] = true;
        rows[r] = true;
        last = c;
    }
    let mut s = Mat3::from_cols_array_2d(&out);
    if s.determinant() < 0.0 {
        // A mirror is not a rotation: flip the axis that matched worst.
        out[last] = out[last].map(|v| -v);
        s = Mat3::from_cols_array_2d(&out);
    }
    Quat::from_mat3(&s).normalize()
}

/// Axes of an opening cut through the face with this normal: (across, up,
/// through). Normally the opening stands upright; `aligned` makes it follow
/// the part instead, with its sides along the part's own edges.
pub fn opening_axes(target: &Part, normal: Vec3, aligned: bool) -> Option<(Vec3, Vec3, Vec3)> {
    if !aligned {
        let wall = normal.y.abs() < 0.7;
        let n = if wall { Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero() } else { Vec3::new(0.0, normal.y.signum(), 0.0) };
        if n == Vec3::ZERO {
            return None;
        }
        let pl = Plane::new(Vec3::ZERO, n);
        return Some((pl.u, pl.v, n));
    }
    let n0 = normal.normalize_or_zero();
    if n0 == Vec3::ZERO {
        return None;
    }
    let face = box_face(target, n0);
    let n = face.map_or(n0, |f| f.1);
    let up = Plane::new(Vec3::ZERO, n).v;
    let v = edge_along(target, n, up, face.map(|f| f.0)).map_or(up, |e| e.1);
    Some((v.cross(n), v, n))
}

/// Height of the bottom of an opening above the foot of its wall, measured
/// along the opening's own "up". None on floors and ceilings.
pub fn opening_sill(neg: &Part, wall: &Part) -> Option<f32> {
    let up = neg.axes()[1];
    (up.y > 0.5).then(|| (neg.pos - wall.pos).dot(up) - neg.size.y * 0.5 + reach(wall, up))
}

/// Was the opening made to follow a tilted part (instead of standing upright)?
pub fn opening_tilted(neg: &Part) -> bool {
    let [u, v, n] = neg.axes();
    !(v.y > 0.9999 || (n.y.abs() > 0.9999 && u.x.abs() > 0.9999))
}

/// Where the bottom of an opening goes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sit {
    /// Wherever the mouse is, its middle on it.
    Free,
    /// On the foot of the wall: a door.
    Foot,
}

/// Closer than this to the foot of the wall, a window comes down and is a door.
pub const NEAR_FOOT: f32 = 0.8;

/// Negative part that cuts a door or window into the clicked face, all of it
/// inside the face when it fits. `aligned`: follow the rotation of the part
/// (see `opening_axes`); the grid then starts at the part's own corner.
pub fn opening(target: &Part, point: Vec3, normal: Vec3, size: (f32, f32), open: Open, sit: Sit, snap: f32, aligned: bool) -> Option<Part> {
    let (w, h) = size;
    let (u, v, n) = opening_axes(target, normal, aligned)?;
    if v.y <= 0.5 && sit == Sit::Foot {
        // Doors only make sense on walls.
        return None;
    }
    let edge = |x: f32| if snap > 0.0 { (x / snap).round() * snap } else { x };
    let (ou, ov) = if aligned { (target.pos.dot(u) - reach(target, u), target.pos.dot(v) - reach(target, v)) } else { (0.0, 0.0) };
    // Horizontally and vertically, the edge of the opening lands on the grid.
    // Near an end it stops there instead of coming out of the part.
    let inside = |c: f32, axis: Vec3, size: f32| {
        let (mid, room) = (target.pos.dot(axis), reach(target, axis) - size * 0.5);
        if room > 0.0 { c.clamp(mid - room, mid + room) } else { c }
    };
    let cu = inside(ou + edge(point.dot(u) - ou - w * 0.5) + w * 0.5, u, w);
    let bottom = target.pos.dot(v) - reach(target, v);
    let (cv, height) = match sit {
        Sit::Foot => (bottom - 0.1 + (h + 0.1) * 0.5, h + 0.1),
        Sit::Free => (inside(ov + edge(point.dot(v) - ov - h * 0.5) + h * 0.5, v, h), h),
    };
    Some(cutter(target, (u, v, n), u * cu + v * cv + n * point.dot(n), (w, height), open))
}

/// The cutting part of an opening, with its middle at `at` and these axes.
fn cutter(target: &Part, (u, v, n): (Vec3, Vec3, Vec3), at: Vec3, (w, h): (f32, f32), open: Open) -> Part {
    let mut p = Part::block(at, Vec3::new(w, h, 1.0), OPENING_COLOR);
    p.rot = Quat::from_mat3(&Mat3::from_cols(u, v, n)).normalize();
    p.negative = true;
    // The top of a hatch in the floor has nothing to be an arch of.
    p.open = Some(if v.y > 0.5 { open } else { Open { top: Top::Flat, ..open } });
    set_depth(&mut p, target);
    doors::shape(&mut p);
    p
}

/// A door or window as large as the rectangle drawn between two points of a
/// wall, cut off at its ends: a door when it reaches the foot of it. `free`:
/// how much of the corner under the mouse was already put in place, across and up.
pub fn opening_drawn(target: &Part, a: Vec3, b: Vec3, normal: Vec3, open: Open, snap: f32, aligned: bool, free: [bool; 2]) -> Option<(Part, bool)> {
    let (u, v, n) = opening_axes(target, normal, aligned)?;
    let span = |axis: Vec3, free: bool| {
        let (mid, r) = (target.pos.dot(axis), reach(target, axis));
        let o = if aligned { mid - r } else { 0.0 };
        let grid = |x: f32| if snap > 0.0 { o + ((x - o) / snap).round() * snap } else { x };
        let (p, q) = (grid(a.dot(axis)), if free { b.dot(axis) } else { grid(b.dot(axis)) });
        (p.min(q).max(mid - r), p.max(q).min(mid + r), mid - r)
    };
    let ((u0, u1, _), (mut v0, v1, foot)) = (span(u, free[0]), span(v, free[1]));
    if u1 - u0 < 0.2 || v1 - v0 < 0.2 {
        return None;
    }
    let door = v.y > 0.5 && v0 - foot < NEAR_FOOT.min((v1 - v0) * 0.5);
    if door {
        v0 = foot - 0.1;
    }
    let at = u * ((u0 + u1) * 0.5) + v * ((v0 + v1) * 0.5) + n * a.dot(n);
    Some((cutter(target, (u, v, n), at, (u1 - u0, v1 - v0), open), door))
}

/// A door when it would come closer than `near` to the foot of the wall, and a
/// window anywhere else: the opening and whether it is a door.
pub fn door_or_window(target: &Part, point: Vec3, normal: Vec3, door: (f32, f32), window: (f32, f32), open: Open, snap: f32, aligned: bool, near: f32) -> Option<(Part, bool)> {
    let free = opening(target, point, normal, window, open, Sit::Free, snap, aligned)?;
    if opening_sill(&free, target).map_or(false, |s| s < near) {
        if let Some(p) = opening(target, point, normal, door, open, Sit::Foot, snap, aligned) {
            return Some((p, true));
        }
    }
    Some((free, false))
}

/// Makes a hole as deep as it should be in this part: from a little over the
/// face it opens to (the one its Z points out of) to the depth it was given,
/// or right through.
pub fn set_depth(p: &mut Part, target: &Part) {
    let n = p.axes()[2];
    let (mid, r) = (target.pos.dot(n), reach(target, n));
    let deep = p.open.and_then(|o| o.deep).filter(|d| *d < r * 2.0 - 0.01);
    let (from, to) = match deep {
        Some(d) => (mid + r - d, mid + r + 0.2),
        None => (mid - r - 0.2, mid + r + 0.2),
    };
    p.pos += n * ((from + to) * 0.5 - p.pos.dot(n));
    p.size.z = to - from;
}

/// Example scene to show off the tools.
pub fn demo() -> Vec<Tree> {
    let p = Params::default();
    let v = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    let tint = |mut t: Tree, c: [u8; 3]| {
        t.each_part_mut(&mut |p| p.color = c);
        t
    };
    let mut out = Vec::new();
    let mut base = floor(v(-40.0, -32.0), v(40.0, 32.0), -1.0, &p).unwrap();
    base.name = tr!("Ground", "Chão").into();
    out.push(tint(base, [120, 122, 126]));

    out.push(room(v(-32.0, -24.0), v(-8.0, 0.0), 0.0, &p).unwrap());
    let mut hall = room(v(-8.0, -24.0), v(20.0, -8.0), 0.0, &p).unwrap();
    hall.name = tr!("Hallway", "Corredor").into();
    out.push(hall);

    let high = Params { height: 6.0, ..p.clone() };
    let mut plat = block(v(8.0, 4.0), v(32.0, 24.0), 0.0, &high).unwrap();
    plat.name = tr!("Platform", "Plataforma").into();
    out.push(tint(plat, [108, 142, 191]));
    out.push(tint(stairs(v(-4.0, 10.0), v(8.0, 18.0), 0.0, &high).unwrap(), [224, 152, 72]));
    out.push(tint(ramp(v(14.0, -8.0), v(24.0, 4.0), 0.0, &high).unwrap(), [224, 152, 72]));

    let cover = Params { height: 4.0, ..p.clone() };
    let mut covers = Vec::new();
    for (x, z) in [(-22.0, 10.0), (-14.0, 18.0), (-26.0, 22.0)] {
        covers.push(tint(block(v(x, z), v(x + 4.0, z + 2.0), 0.0, &cover).unwrap(), [122, 176, 122]));
    }
    out.push(Tree::group(tr!("Cover", "Coberturas"), Kind::Folder, covers));

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turned(rot: Quat) -> Part {
        let mut p = Part::block(Vec3::new(10.0, 3.0, -4.0), Vec3::new(8.0, 6.0, 4.0), DEFAULT_COLOR);
        p.rot = rot;
        p
    }

    fn parallel(a: Vec3, b: Vec3) -> bool {
        a.dot(b).abs() > 0.9999
    }

    #[test]
    fn a_door_near_the_end_stays_inside_the_wall() {
        let wall = Part::block(Vec3::new(0.0, 6.0, 0.0), Vec3::new(20.0, 12.0, 1.0), [100; 3]);
        for x in [-30.0, -9.7, 9.7, 30.0] {
            let door = opening(&wall, Vec3::new(x, 3.0, 0.5), Vec3::Z, (5.0, 8.0), Open::default(), Sit::Foot, 1.0, false).unwrap();
            assert!((door.pos.x.abs() - 7.5).abs() < 1e-4, "{}", door.pos.x);
            let window = opening(&wall, Vec3::new(x, 40.0, 0.5), Vec3::Z, (5.0, 4.0), Open::default(), Sit::Free, 1.0, false).unwrap();
            assert!((window.pos.y - 10.0).abs() < 1e-4, "{}", window.pos.y);
        }
        // One that does not fit goes where it was asked.
        let wide = opening(&wall, Vec3::new(4.0, 3.0, 0.5), Vec3::Z, (30.0, 8.0), Open::default(), Sit::Foot, 1.0, false).unwrap();
        assert!((wide.pos.x - 4.0).abs() < 1e-4);
    }

    #[test]
    fn drawing_on_a_turned_part_follows_it() {
        let base = turned(Quat::from_rotation_y(0.5) * Quat::from_rotation_x(0.2));
        let up = base.axes()[1];
        let top = base.pos + up * 3.0;
        let f = Align::on_face(&base, top + base.axes()[0] * 1.3, up);
        // The face is the ground of the frame and its corner is the origin.
        assert!((f.rot * Vec3::Y).dot(up) > 0.9999);
        assert!(f.local(top).y.abs() < 1e-4);
        let c = f.local(top);
        assert!((c.x.abs() - 4.0).abs() < 1e-3 && (c.z.abs() - 2.0).abs() < 1e-3, "corner is not the origin: {c}");
        let mut t = block(Vec3::new(1.0, 0.0, 1.0), Vec3::new(3.0, 0.0, 2.0), 0.0, &Params { height: 5.0, ..Params::default() }).unwrap();
        f.apply(&mut t);
        t.each_part(&mut |p| {
            let a = p.axes();
            let b = base.axes();
            assert!((0..3).all(|i| (0..3).any(|j| parallel(a[i], b[j]))), "the block is not lined up with the part");
            // It rests on the face: its middle is half its height above it.
            assert!(((p.pos - top).dot(up) - 2.5).abs() < 1e-3);
        });
    }

    #[test]
    fn drawing_on_a_straight_part_stays_unrotated() {
        let base = turned(Quat::IDENTITY);
        for n in [Vec3::Y, Vec3::X, Vec3::NEG_Z] {
            let f = Align::on_face(&base, base.pos + n * 4.0, n);
            let mut t = block(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 3.0), 0.0, &Params { height: 1.0, ..Params::default() }).unwrap();
            f.apply(&mut t);
            t.each_part(&mut |p| {
                assert_eq!(p.rot, Quat::IDENTITY, "face {n}");
                let h = p.half_extent();
                assert!((h.dot(n.abs()) - 0.5).abs() < 1e-4, "it does not grow out of face {n}");
            });
        }
    }

    #[test]
    fn opening_follows_a_tilted_wall_only_when_asked() {
        // A wall facing +Z, rolled around its own normal.
        let wall = turned(Quat::from_rotation_z(0.3));
        let point = wall.pos + Vec3::Z * 2.0;
        let plain = opening(&wall, point, Vec3::Z, (2.0, 2.0), Open::default(), Sit::Free, 0.0, false).unwrap();
        assert!(plain.axes()[1].y > 0.9999 && !opening_tilted(&plain));
        let neg = opening(&wall, point, Vec3::Z, (2.0, 2.0), Open::default(), Sit::Free, 0.0, true).unwrap();
        assert!(opening_tilted(&neg));
        assert!(parallel(neg.axes()[0], wall.axes()[0]) && parallel(neg.axes()[1], wall.axes()[1]) && parallel(neg.axes()[2], wall.axes()[2]));
        assert!(neg.axes()[1].dot(wall.axes()[1]) > 0.0, "the opening is upside down");
        // Centered on the clicked point, in the middle of the wall's thickness.
        assert!((neg.pos - wall.pos).length() < 1e-3);
        // A door rests on the foot of the wall, measured along the wall itself.
        let door = opening(&wall, point, Vec3::Z, (2.0, 4.0), Open::default(), Sit::Foot, 1.0, true).unwrap();
        let sill = opening_sill(&door, &wall).unwrap();
        assert!((sill + 0.1).abs() < 1e-3, "sill {sill}");
        // With the grid on, the side of the opening lands a whole step from the wall's own corner.
        let w = opening(&wall, point + wall.axes()[0] * 0.3, Vec3::Z, (2.0, 2.0), Open::default(), Sit::Free, 1.0, true).unwrap();
        let from_corner = (w.pos - wall.pos).dot(w.axes()[0]) - 1.0 + 4.0;
        assert!((from_corner - from_corner.round()).abs() < 1e-3, "{from_corner}");
    }

    #[test]
    fn quarter_turns_picks_the_closest_square_rotation() {
        for (ax, quarters) in [(Vec3::Y, 1), (Vec3::X, 2), (Vec3::Z, 3), (Vec3::Y, 0)] {
            let exact = Quat::from_axis_angle(ax, quarters as f32 * std::f32::consts::FRAC_PI_2);
            let near = (Quat::from_rotation_y(0.2) * Quat::from_rotation_x(-0.15) * exact).normalize();
            let got = quarter_turns(near);
            assert!(got.dot(exact).abs() > 0.9999, "{ax} x{quarters}");
        }
        // Halfway cases still give a proper rotation, never a mirror.
        let m = Mat3::from_quat(quarter_turns(Quat::from_euler(glam::EulerRot::YXZ, 0.785, 0.785, 0.785)));
        assert!((m.determinant() - 1.0).abs() < 1e-4);
    }
}
