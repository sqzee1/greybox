//! Walls that adapt. A run of wall is one model that remembers the points it
//! was drawn through, its style and its measures: stone wall, fence, plain
//! wall and so on. The walls of a room are parts that remember their two
//! points. Either way corners close at any angle, points can be pulled around
//! and doors keep their size and place. The behavior follows Pentagon Builder
//! by Deimox.

use crate::app::merge_trees;
use crate::layout::{self, Params, OPENING_COLOR};
use crate::mesh::PolyMesh;
use crate::recipe::Piece;
use crate::scene::*;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum WallStyle {
    /// A low stone wall with a pillar at each corner.
    Stone,
    Fence,
    Plain,
    Low,
    Battlement,
}

impl WallStyle {
    pub const ALL: [WallStyle; 5] = [WallStyle::Stone, WallStyle::Fence, WallStyle::Plain, WallStyle::Low, WallStyle::Battlement];

    pub fn name(self) -> &'static str {
        match self {
            WallStyle::Stone => tr!("Stone wall", "Muro"),
            WallStyle::Fence => tr!("Fence", "Cerca"),
            WallStyle::Plain => tr!("Plain wall", "Parede lisa"),
            WallStyle::Low => tr!("Low wall", "Mureta"),
            WallStyle::Battlement => tr!("Battlements", "Muralha"),
        }
    }

    pub fn icon(self) -> crate::icons::Icon {
        use crate::icons::Icon;
        match self {
            WallStyle::Stone => Icon::WallStone,
            WallStyle::Fence => Icon::WallFence,
            WallStyle::Plain => Icon::WallPlain,
            WallStyle::Low => Icon::WallLow,
            WallStyle::Battlement => Icon::WallBattle,
        }
    }

    /// Height and thickness it starts with.
    pub fn size(self) -> [f32; 2] {
        match self {
            WallStyle::Stone => [6.0, 1.5],
            WallStyle::Fence => [4.5, 0.6],
            WallStyle::Plain => [12.0, 1.0],
            WallStyle::Low => [3.0, 1.0],
            WallStyle::Battlement => [12.0, 2.0],
        }
    }

    pub fn index(self) -> usize {
        WallStyle::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn next(self) -> WallStyle {
        WallStyle::ALL[(self.index() + 1) % WallStyle::ALL.len()]
    }
}

/// The two points of a wall, on its foot, and its measures.
#[derive(Clone, Copy, Debug)]
pub struct WallLine {
    pub a: Vec3,
    pub b: Vec3,
    pub t: f32,
    pub h: f32,
    /// How far the wall goes past each point.
    pub e: [f32; 2],
}

impl WallLine {
    pub fn dir(&self) -> Vec3 {
        (self.b - self.a).normalize_or(Vec3::X)
    }

    pub fn len(&self) -> f32 {
        self.a.distance(self.b)
    }
}

/// The only solid source of a part: itself, or the one its openings are cut into.
fn solid(p: &Part) -> bool {
    // A wall whose ends are cut at an angle is a mesh that still knows it is a wall.
    let one = |q: &Part| matches!(q.shape, Shape::Block) || q.wall.is_some();
    match &p.merged {
        None => one(p),
        Some(m) => {
            let mut n = 0;
            m.sources.iter().for_each(|s| s.each_part(&mut |q| n += if q.negative { 0 } else if one(q) { 1 } else { 9 }));
            n == 1
        }
    }
}

/// Reads a part as a wall: the ones drawn as such, and thin upright blocks.
pub fn wall_line(p: &Part) -> Option<WallLine> {
    let [x, y, z] = p.axes();
    if p.negative || y.y < 0.999 || !solid(p) {
        return None;
    }
    let (dir, len, t, e) = match p.wall {
        Some(e) => (x, p.size.x, p.size.z, e),
        None => {
            let (d, len, t) = if p.size.x >= p.size.z { (x, p.size.x, p.size.z) } else { (z, p.size.z, p.size.x) };
            if t > 3.0 || len < t * 2.0 || p.size.y < 3.0 || p.size.y < t * 1.5 {
                return None;
            }
            (d, len, t, [t * 0.5; 2])
        }
    };
    let foot = p.pos - y * (p.size.y * 0.5);
    let (a, b) = (foot - dir * (len * 0.5 - e[0]), foot + dir * (len * 0.5 - e[1]));
    ((b - a).dot(dir) > 0.01).then_some(WallLine { a, b, t, h: p.size.y, e })
}

/// A line that ends a wall at one of its points: what stays of it is where
/// `(p - point) · n >= d`.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Cut {
    pub n: Vec2,
    pub d: f32,
}

/// A wall seen from one of its points.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Arm {
    /// The way it goes from there.
    pub u: Vec2,
    /// Half as thick as it is, and as its top is.
    pub half: f32,
    pub brim: f32,
    pub h: f32,
}

/// Where a wall ends at a point that other walls get to as well, so that they
/// touch there and none goes into another. At right angles one goes around the
/// corner and the others stop at its side, so they are all still blocks; at
/// any other angle they are cut along the line between them.
pub fn meet(me: &Arm, others: &[Arm], brim: bool) -> Vec<Cut> {
    let thick = |a: &Arm| if brim { a.brim } else { a.half };
    // What goes the same way is not a corner.
    let others: Vec<&Arm> = others.iter().filter(|o| o.u.dot(me.u) < 0.985).collect();
    if others.is_empty() {
        return Vec::new();
    }
    let all: Vec<Vec2> = others.iter().map(|o| o.u).chain([me.u]).collect();
    let square = all.iter().all(|a| all.iter().all(|b| a.dot(*b).abs() < 0.02 || a.dot(*b).abs() > 0.9998));
    if square {
        let across: Vec<&&Arm> = others.iter().filter(|o| o.u.dot(me.u).abs() < 0.5).collect();
        let ahead = others.iter().any(|o| o.u.dot(me.u) < -0.5);
        let half = across.iter().map(|o| thick(o)).fold(0.0, f32::max);
        // Which of two lines that cross goes on.
        let line = |u: Vec2| {
            let a = u.y.atan2(u.x).rem_euclid(PI);
            if a > PI - 1e-3 { 0.0 } else { a }
        };
        let d = match across.first() {
            None => 0.0,
            Some(o) => {
                let pair = across.iter().any(|x| x.u.dot(o.u) < -0.5);
                match (ahead, pair) {
                    (true, false) => 0.0,
                    (true, true) if line(me.u) < line(o.u) => 0.0,
                    (false, false) => {
                        // The tall one goes around the corner, or else the one on this side of it.
                        let around = if (me.h - o.h).abs() > 0.01 { me.h > o.h } else { me.u.perp_dot(o.u) > 0.0 };
                        if around { -half } else { half }
                    }
                    _ => half,
                }
            }
        };
        return vec![Cut { n: me.u, d }];
    }
    let mut out = Vec::new();
    for o in others {
        let (a, b, c) = (thick(me), thick(o), me.u.dot(o.u));
        let even = a.max(b) <= a.min(b) * 1.25;
        let n = if c < -0.97 || (!even && c < -0.5) {
            // Almost in line: they end against each other.
            me.u - o.u
        } else {
            // From the inner corner to the outer one.
            let m = me.u * b + o.u * a;
            me.u - m * (me.u.dot(m) / m.length_squared().max(1e-6))
        };
        out.push(Cut { n: n.normalize_or(me.u), d: 0.0 });
        let tip = -(me.u + o.u);
        if tip.length() > 1e-3 {
            // Sharp corners do not stick out like a spike.
            out.push(Cut { n: -tip.normalize(), d: -2.0 * a.max(b) });
        }
    }
    out
}

/// Where something `2 · half` thick, going away along `u`, ends at a square
/// pillar turned to `dir` that reaches `r` to each side.
pub fn at_pillar(u: Vec2, half: f32, dir: Vec2, r: f32) -> Cut {
    let side = dir.perp();
    let (a, b) = (u.dot(dir), u.dot(side));
    let (f, a, b) = if a.abs() >= b.abs() { (dir * a.signum(), a.abs(), b.abs()) } else { (side * b.signum(), b.abs(), a.abs()) };
    if half >= r {
        return Cut { n: u, d: r };
    }
    if r * b / a + half / a <= r + 1e-4 {
        // All of it lands on one side of the pillar.
        return Cut { n: f, d: r };
    }
    // Over a corner: just far enough in for no gap to show.
    let room = |along: f32, across: f32| if along > 1e-4 { (r - half * across) / along } else { f32::MAX };
    Cut { n: u, d: room(a, b).min(room(b, a)).clamp(0.0, r) }
}

/// Something `h` tall and `2 · half` thick that stands from `a` to `b`, ended
/// at each point by lines, or going `past` it where there are none. A block
/// if its ends are square.
pub fn stretch(a: Vec3, b: Vec3, y: f32, h: f32, half: f32, cuts: [&[Cut]; 2], past: [f32; 2], color: [u8; 3]) -> Option<Part> {
    let d = Vec2::new(b.x - a.x, b.z - a.z);
    let len = d.length();
    if len < 0.01 {
        return None;
    }
    let (dir, side) = (d / len, (d / len).perp());
    let far = |i: usize| if cuts[i].is_empty() { past[i] } else { 6.0 * half + 3.0 * cuts[i].iter().fold(0.0, |m: f32, c| m.max(c.d.abs())) + 1.0 };
    // Seen from above, X along the wall from its first point.
    let square = |x0: f32, x1: f32| vec![Vec2::new(x0, -half), Vec2::new(x1, -half), Vec2::new(x1, half), Vec2::new(x0, half)];
    let mut foot = square(-far(0), len + far(1));
    for i in 0..2 {
        for c in cuts[i] {
            let n = Vec2::new(c.n.dot(dir), c.n.dot(side));
            foot = clip(&foot, n, c.d + if i == 1 { len * n.x } else { 0.0 });
        }
    }
    let bounds = |f: &[Vec2]| f.iter().fold((Vec2::MAX, Vec2::MIN), |b, p| (b.0.min(*p), b.1.max(*p)));
    let (mut lo, mut hi) = bounds(&foot);
    if foot.len() < 3 || hi.x - lo.x < 0.02 {
        return None;
    }
    if (lo.y + half).abs() > 1e-3 || (hi.y - half).abs() > 1e-3 {
        // Too short for what is cut off it.
        foot = square(0.0, len);
        (lo, hi) = bounds(&foot);
    }
    let mid = (lo.x + hi.x) * 0.5;
    let at = Vec2::new(a.x, a.z) + dir * mid;
    let size = Vec3::new(hi.x - lo.x, h, half * 2.0);
    let mut p = Part::block(Vec3::new(at.x, y + h * 0.5, at.y), size, color);
    p.rot = Quat::from_rotation_y((-d.y).atan2(d.x));
    if !foot.iter().all(|q| (q.x - lo.x).min(hi.x - q.x) < 1e-3 && half - q.y.abs() < 1e-3) {
        let on: Vec<Vec2> = foot.iter().map(|q| Vec2::new((q.x - mid) / size.x, q.y / size.z)).collect();
        p.shape = Shape::Mesh(Rc::new(prism(&on)));
    }
    p.wall = Some([-lo.x, hi.x - len]);
    Some(p)
}

/// What is left of a convex outline where `p · n >= d`.
fn clip(f: &[Vec2], n: Vec2, d: f32) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::new();
    let mut add = |p: Vec2| {
        if out.last().map_or(true, |q| q.distance(p) > 1e-4) {
            out.push(p);
        }
    };
    for i in 0..f.len() {
        let (p, q) = (f[i], f[(i + 1) % f.len()]);
        let (a, b) = (p.dot(n) - d, q.dot(n) - d);
        if a >= -1e-5 {
            add(p);
        }
        if (a > 1e-5 && b < -1e-5) || (a < -1e-5 && b > 1e-5) {
            add(p + (q - p) * (a / (a - b)));
        }
    }
    if out.len() > 1 && out[0].distance(out[out.len() - 1]) < 1e-4 {
        out.pop();
    }
    out
}

/// An outline on the ground, one unit tall. Counterclockwise from X to Z.
fn prism(on: &[Vec2]) -> PolyMesh {
    let n = on.len() as u32;
    let verts = [-0.5, 0.5].iter().flat_map(|y| on.iter().map(|p| Vec3::new(p.x, *y, p.y))).collect();
    let mut faces: Vec<Vec<u32>> = vec![(0..n).collect(), (n..n * 2).rev().collect()];
    faces.extend((0..n).map(|i| {
        let j = (i + 1) % n;
        vec![j, i, n + i, n + j]
    }));
    PolyMesh { verts, faces, skin: None }
}

/// A part that stands straight up on a convex outline, as blocks and wedges,
/// for what has nothing else. None if it is something different.
pub fn bricks(p: &Part) -> Option<Vec<Part>> {
    let Shape::Mesh(m) = &p.shape else { return None };
    let n = m.verts.len() / 2;
    if p.merged.is_some() || !(3..=12).contains(&n) || m.verts.len() != n * 2 || m.faces.len() != n + 2 {
        return None;
    }
    let straight = (0..n).all(|i| {
        let (a, b) = (m.verts[i], m.verts[i + n]);
        (a.y + 0.5).abs() < 1e-4 && (b.y - 0.5).abs() < 1e-4 && (a.x - b.x).abs().max((a.z - b.z).abs()) < 1e-4
    });
    let foot: Vec<Vec2> = m.verts[..n].iter().map(|v| Vec2::new(v.x * p.size.x, v.z * p.size.z)).collect();
    let turn = |i: usize| (foot[(i + 1) % n] - foot[i]).perp_dot(foot[(i + 2) % n] - foot[(i + 1) % n]);
    if !straight || !((0..n).all(|i| turn(i) > -1e-5) || (0..n).all(|i| turn(i) < 1e-5)) {
        return None;
    }
    let mut zs: Vec<f32> = foot.iter().map(|p| p.y).collect();
    zs.sort_by(f32::total_cmp);
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    // Where a line across it comes in and goes out.
    let span = |z: f32| {
        (0..n).fold((f32::MAX, f32::MIN), |s, i| {
            let (a, b) = (foot[i], foot[(i + 1) % n]);
            if (a.y - z) * (b.y - z) > 0.0 || (a.y - b.y).abs() < 1e-6 {
                return s;
            }
            let x = a.x + (b.x - a.x) * (z - a.y) / (b.y - a.y);
            (s.0.min(x), s.1.max(x))
        })
    };
    let mut out = Vec::new();
    let mut add = |c: Vec2, rot: Quat, size: Vec3, shape: Shape| {
        out.push(Part { pos: p.pos + p.rot * Vec3::new(c.x, 0.0, c.y), rot: (p.rot * rot).normalize(), size, shape, wall: None, open: None, tag: 0, ..p.clone() });
    };
    for w in zs.windows(2) {
        let (z0, z1, dz) = (w[0], w[1], w[1] - w[0]);
        // A hair inside, so a side that lies right there does not count, and out again.
        let k = dz * 1e-2;
        let (a, b) = (span(z0 + k), span(z1 - k));
        let out_to = |near: f32, off: f32| near + (near - off) * k / (dz - 2.0 * k);
        let (l0, r0, l1, r1) = (out_to(a.0, b.0), out_to(a.1, b.1), out_to(b.0, a.0), out_to(b.1, a.1));
        let (l, r) = (l0.max(l1), r0.min(r1));
        if r < l - 1e-3 {
            return None;
        }
        if r - l > 1e-3 {
            add(Vec2::new((l + r) * 0.5, (z0 + z1) * 0.5), Quat::IDENTITY, Vec3::new(r - l, p.size.y, dz), Shape::Block);
        }
        for (x, far, sx, wide_low) in [(l, l0.min(l1), -1.0, l0 < l1), (r, r0.max(r1), 1.0, r0 > r1)] {
            let lx = (far - x).abs();
            if lx < 1e-3 {
                continue;
            }
            // Its right corner, and the way each of its sides goes from there.
            let (z, sz) = if wide_low { (z0, 1.0) } else { (z1, -1.0) };
            let (a, b) = (Vec3::X * sx, Vec3::Z * sz);
            let rot = Quat::from_mat3(&glam::Mat3::from_cols(b.cross(a), a, -b));
            add(Vec2::new(x + sx * lx * 0.5, z + sz * dz * 0.5), rot, Vec3::new(p.size.y, lx, dz), Shape::Wedge);
        }
    }
    Some(out)
}

/// A wall from `a` to `b` on the level `y`, going `e` past each point.
pub fn segment(a: Vec3, b: Vec3, y: f32, h: f32, t: f32, e: [f32; 2], color: [u8; 3]) -> Option<Part> {
    stretch(a, b, y, h, t * 0.5, [&[], &[]], e, color)
}

/// The two points of a part drawn as a wall, whatever way it was turned.
pub fn ends(p: &Part) -> (Vec3, Vec3) {
    let p = crate::recipe::uncut(p);
    let [x, y, _] = p.axes();
    let e = p.wall.unwrap_or_default();
    let foot = p.pos - y * (p.size.y * 0.5);
    (foot - x * (p.size.x * 0.5 - e[0]), foot + x * (p.size.x * 0.5 - e[1]))
}

/// What is cut into a wall, moved to another one. Holes keep their size and
/// their distance to the point that stays (`from_b`: the second one); the ones
/// that no longer fit go away.
pub fn carried(old: &Part, new: &Part, from_b: bool) -> Vec<Tree> {
    if old.merged.is_none() {
        return Vec::new();
    }
    let ((a0, b0), (a1, b1)) = (ends(old), ends(new));
    let (len0, len1) = (a0.distance(b0), a1.distance(b1));
    let (inv, e) = (crate::recipe::uncut(old).rot.inverse(), new.wall.unwrap_or_default());
    let mut out = Vec::new();
    for mut t in union_sources(old) {
        let Kind::Part(n) = &mut t.kind else { continue };
        if !n.negative {
            continue;
        }
        let mut p = inv * (n.pos - a0);
        if from_b {
            p.x += len1 - len0;
        }
        if p.x < -e[0] || p.x > len1 + e[1] || p.y - n.size.y * 0.5 > new.size.y {
            continue;
        }
        n.pos = a1 + new.rot * p;
        n.rot = (new.rot * inv * n.rot).normalize();
        if layout::is_opening(n) && (old.size.z - new.size.z).abs() > 1e-3 {
            layout::set_depth(n, new);
        }
        out.push(t);
    }
    out
}

/// A plain wall with these holes cut into it.
pub fn with_cuts(wall: Part, name: &str, mut cuts: Vec<Tree>) -> Part {
    if cuts.is_empty() {
        return wall;
    }
    cuts.insert(0, Tree::part(name, wall.clone()));
    match merge_trees(&cuts) {
        Ok(p) => Part { wall: wall.wall, tag: wall.tag, ..p },
        Err(_) => wall,
    }
}

/// The same wall between two other points, with its holes (see `carried`).
pub fn rebuild(p: &Part, a: Vec3, b: Vec3, e: [f32; 2], from_b: bool) -> Option<Part> {
    rebuild_to(p, a, b, [&[], &[]], e, from_b)
}

/// The same, with its ends cut (see `stretch`).
pub fn rebuild_to(p: &Part, a: Vec3, b: Vec3, cuts: [&[Cut]; 2], e: [f32; 2], from_b: bool) -> Option<Part> {
    let l = wall_line(p)?;
    let new = Part { tag: p.tag, mat: p.mat.clone(), grad: p.grad.clone(), ..stretch(a, b, l.a.y, l.h, l.t * 0.5, cuts, e, p.color)? };
    let name = union_sources(p).into_iter().find(|t| matches!(&t.kind, Kind::Part(q) if !q.negative)).map_or(String::new(), |t| t.name);
    let old = Part { wall: Some(l.e), ..p.clone() };
    let cuts = carried(&old, &new, from_b);
    Some(with_cuts(new, &name, cuts))
}

/// Cuts a wall in two at a distance from its first point.
pub fn split(p: &Part, at: f32) -> Option<(Part, Part)> {
    let l = wall_line(p)?;
    if at < 0.2 || at > l.len() - 0.2 {
        return None;
    }
    let m = l.a + l.dir() * at;
    Some((rebuild(p, l.a, m, [l.e[0], 0.0], false)?, rebuild(p, m, l.b, [0.0, l.e[1]], true)?))
}

/// The part of a run each piece is: they keep their colors apart.
const WALL: u8 = 0;
const POST: u8 = 1;
const RAIL: u8 = 2;
const TOP: u8 = 3;

/// A run of wall through any number of points, on the ground of its own space.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Run {
    pub pts: Vec<Vec2>,
    pub closed: bool,
    pub style: WallStyle,
    pub h: f32,
    pub t: f32,
    /// Distance between the posts of a fence.
    pub posts: f32,
    /// How far it goes past its loose ends.
    #[serde(default)]
    pub tips: [f32; 2],
    pub color: [u8; 3],
    /// What else gets to its points (see joins.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<Joint>,
}

/// What a run finds at one of its points, in its own space.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Joint {
    pub k: usize,
    /// Walls of others that end or turn there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arms: Vec<Arm>,
    /// Something of others stands there: what ends the stretch before the
    /// point, and the one after it.
    #[serde(default)]
    pub stops: [Vec<Cut>; 2],
    /// The pillar or the post there is not this run's.
    #[serde(default)]
    pub bare: bool,
}

impl Joint {
    /// The same, but for rounding.
    pub fn like(&self, o: &Joint) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 2e-3;
        let v = |a: Vec2, b: Vec2| near(a.x, b.x) && near(a.y, b.y);
        self.k == o.k
            && self.bare == o.bare
            && self.arms.len() == o.arms.len()
            && self.arms.iter().zip(&o.arms).all(|(a, b)| v(a.u, b.u) && near(a.half, b.half) && near(a.brim, b.brim) && near(a.h, b.h))
            && self.stops.iter().zip(&o.stops).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| v(a.n, b.n) && near(a.d, b.d)))
    }
}

impl Run {
    /// The same run with another style. At its usual measures it takes the ones of the new one.
    pub fn restyled(&self, style: WallStyle) -> Run {
        let [h, t] = if [self.h, self.t] == self.style.size() { style.size() } else { [self.h, self.t] };
        Run { style, h, t, ..self.clone() }
    }

    pub fn new(pts: Vec<Vec2>, p: &Params) -> Run {
        let [h, t] = p.walls[p.wall_style.index()];
        Run { pts, closed: false, style: p.wall_style, h, t, posts: p.posts, tips: [0.0; 2], color: p.color, joints: Vec::new() }
    }

    pub fn at(&self, k: usize) -> Vec3 {
        let p = self.pts[k % self.pts.len()];
        Vec3::new(p.x, 0.0, p.y)
    }

    /// How many stretches it has.
    pub fn segs(&self) -> usize {
        if self.closed { self.pts.len() } else { self.pts.len().saturating_sub(1) }
    }

    pub fn dir(&self, seg: usize) -> Vec3 {
        (self.at(seg + 1) - self.at(seg)).normalize_or(Vec3::X)
    }

    /// The stretches that meet at a point.
    pub fn around(&self, k: usize) -> (Option<usize>, Option<usize>) {
        let (n, s) = (self.pts.len(), self.segs());
        let before = if k > 0 { Some(k - 1) } else { self.closed.then_some(n - 1) };
        (before, Some(k).filter(|k| *k < s))
    }

    fn joint(&self, k: usize) -> Option<&Joint> {
        self.joints.iter().find(|j| j.k == k)
    }

    /// Half as thick as the stretches are, and as their tops are.
    pub fn halves(&self) -> (f32, f32) {
        match self.style {
            WallStyle::Fence => (self.t * 0.2, self.t * 0.2),
            WallStyle::Low => (self.t * 0.5, self.t * 0.75),
            _ => (self.t * 0.5, self.t * 0.5),
        }
    }

    /// Its own stretches as they leave one of its points: the one before it and the one after.
    pub fn arms(&self, k: usize) -> [Option<Arm>; 2] {
        let (before, after) = self.around(k);
        let (half, brim) = self.halves();
        let arm = |u: Vec3| Arm { u: Vec2::new(u.x, u.z), half, brim, h: self.h };
        [before.map(|s| arm(-self.dir(s))), after.map(|s| arm(self.dir(s)))]
    }

    /// The pillar or the post at a point, if this run has one there: how it is
    /// turned and how far it reaches.
    pub fn pillar(&self, k: usize) -> Option<(Vec2, f32)> {
        let j = self.joint(k);
        if j.map_or(false, |j| j.bare) {
            return None;
        }
        let r = match self.style {
            // Not in the middle of a straight line, unless something joins there.
            WallStyle::Stone if self.turns(k) || j.map_or(false, |j| !j.arms.is_empty()) => self.t * 0.7,
            WallStyle::Fence => self.t * 0.5,
            _ => return None,
        };
        let d = self.dir(self.around(k).1.or(self.around(k).0).unwrap_or(0));
        Some((Vec2::new(d.x, d.z), r))
    }

    /// What ends a stretch at its first point (0) or its second (1), as thick as its top or not.
    fn ended(&self, seg: usize, end: usize, brim: bool) -> Vec<Cut> {
        let k = (seg + end) % self.pts.len();
        let arms = self.arms(k);
        // Seen from the point, this is the stretch after it if it starts there.
        let mine = 1 - end;
        let Some(me) = arms[mine] else { return Vec::new() };
        let j = self.joint(k);
        if let Some(stop) = j.map(|j| &j.stops[mine]).filter(|s| !s.is_empty()) {
            return stop.clone();
        }
        if let Some((dir, r)) = self.pillar(k) {
            return vec![at_pillar(me.u, me.half, dir, r)];
        }
        let mut others: Vec<Arm> = arms[end].into_iter().collect();
        others.extend(j.iter().flat_map(|j| &j.arms));
        meet(&me, &others, brim)
    }

    /// Is there a corner at this point, or an end?
    fn turns(&self, k: usize) -> bool {
        match self.around(k) {
            (Some(a), Some(b)) => self.dir(a).dot(self.dir(b)) < 0.996,
            _ => true,
        }
    }

    pub fn build(&self) -> Vec<Piece> {
        let (h, t, c) = (self.h.max(0.2), self.t.max(0.05), self.color);
        let mut out: Vec<Piece> = Vec::new();
        let rot_of = |d: Vec3| Quat::from_rotation_y((-d.z).atan2(d.x));
        let boxed = |pos: Vec3, size: Vec3, d: Vec3| Part { rot: rot_of(d), ..Part::block(pos, size, c) };
        let mut add = |name: &str, role: u8, seg: Option<usize>, pt: Option<usize>, part: Part| out.push(Piece { name: name.into(), part, role, seg, pt });
        for i in 0..self.segs() {
            let (a, b, d) = (self.at(i), self.at(i + 1), self.dir(i));
            let len = a.distance(b);
            let tip = |k: usize| if !self.closed && ((k == 0 && i == 0) || (k == 1 && i + 1 == self.segs())) { self.tips[k] } else { 0.0 };
            let tips = [tip(0), tip(1)];
            let ends = [self.ended(i, 0, false), self.ended(i, 1, false)];
            let wall = |h: f32| stretch(a, b, 0.0, h, t * 0.5, [&ends[0], &ends[1]], tips, c);
            let name = tr!("Wall", "Parede");
            // Tops, teeth and rails are not walls of their own.
            let extra = |p: Option<Part>| p.map(|p| Part { wall: None, ..p });
            match self.style {
                WallStyle::Stone | WallStyle::Plain => wall(h).into_iter().for_each(|p| add(name, WALL, Some(i), None, p)),
                WallStyle::Low => {
                    let cap = (h * 0.15).clamp(0.2, 0.5);
                    wall(h - cap).into_iter().for_each(|p| add(name, WALL, Some(i), None, p));
                    let ends = [self.ended(i, 0, true), self.ended(i, 1, true)];
                    // A loose end has as much brim as the sides.
                    if let Some(p) = extra(stretch(a, b, h - cap, cap, t * 0.75, [&ends[0], &ends[1]], tips.map(|e| e + t * 0.25), c)) {
                        add(tr!("Top", "Tampo"), TOP, Some(i), None, p);
                    }
                }
                WallStyle::Fence => {
                    let n = (len / self.posts.max(1.0)).round().max(1.0) as usize;
                    for k in 1..n {
                        add(tr!("Post", "Poste"), POST, Some(i), None, boxed(a + d * (len * k as f32 / n as f32) + Vec3::Y * (h * 0.5), Vec3::new(t, h, t), d));
                    }
                    let tall = (h * 0.12).min(0.6);
                    for y in [0.42, 0.82] {
                        if let Some(p) = extra(stretch(a, b, h * y - tall * 0.5, tall, t * 0.2, [&ends[0], &ends[1]], tips, c)) {
                            add(tr!("Rail", "Travessa"), RAIL, Some(i), None, p);
                        }
                    }
                }
                WallStyle::Battlement => {
                    wall(h).into_iter().for_each(|p| add(name, WALL, Some(i), None, p));
                    // Teeth and gaps of about the same width, with a tooth at each end.
                    let n = ((len / 2.0 - 1.0) * 0.5).round().max(1.0);
                    let w = len / (2.0 * n + 1.0);
                    for k in 0..=n as usize {
                        // The first and the last end like the wall below them.
                        let first = if k == 0 { &ends[0][..] } else { &[] };
                        let last = if k == n as usize { &ends[1][..] } else { &[] };
                        let from = a + d * (w * 2.0 * k as f32);
                        if let Some(p) = extra(stretch(from, from + d * w, h, 1.5, t * 0.5, [first, last], [0.0; 2], c)) {
                            add(tr!("Merlon", "Ameia"), TOP, Some(i), None, p);
                        }
                    }
                }
            }
        }
        for k in 0..self.pts.len() {
            let Some((d, r)) = self.pillar(k) else { continue };
            let (name, tall) = if self.style == WallStyle::Stone { (tr!("Pillar", "Pilar"), h + 0.4) } else { (tr!("Post", "Poste"), h) };
            add(name, POST, None, Some(k), boxed(self.at(k) + Vec3::Y * (tall * 0.5), Vec3::new(r * 2.0, tall, r * 2.0), Vec3::new(d.x, 0.0, d.y)));
        }
        out
    }

    pub fn scaled(&self, k: Vec3) -> Run {
        // The thickness only changes when it grows both ways.
        let (lo, hi) = (k.x.min(k.z), k.x.max(k.z));
        let t = if lo > 1.0 { lo } else if hi < 1.0 { hi } else { 1.0 };
        Run { pts: self.pts.iter().map(|p| Vec2::new(p.x * k.x, p.y * k.z)).collect(), h: self.h * k.y, t: self.t * t, joints: Vec::new(), ..self.clone() }
    }

    /// Where each stretch comes from when none was added or taken out.
    pub fn same(&self) -> Vec<Vec<usize>> {
        (0..self.segs()).map(|i| vec![i]).collect()
    }

    /// A new point in the middle of a stretch.
    pub fn with_point(&self, seg: usize, p: Vec2) -> (Run, Vec<Vec<usize>>) {
        let mut r = self.clone();
        r.joints.clear();
        r.pts.insert(seg + 1, p);
        let from = (0..r.segs()).map(|i| vec![if i <= seg { i } else { i - 1 }]).collect();
        (r, from)
    }

    /// One more point after the last one, or before the first.
    pub fn with_end(&self, p: Vec2, front: bool) -> (Run, Vec<Vec<usize>>) {
        let mut r = self.clone();
        let mut from = self.same();
        r.joints.clear();
        if front {
            r.pts.insert(0, p);
            from.insert(0, Vec::new());
        } else {
            r.pts.push(p);
            from.push(Vec::new());
        }
        (r, from)
    }

    /// Without one of its points; the stretches it joined become one.
    pub fn without(&self, k: usize) -> Option<(Run, Vec<Vec<usize>>)> {
        if self.pts.len() < 3 || k >= self.pts.len() {
            return None;
        }
        let mut r = self.clone();
        let mut from = self.same();
        r.joints.clear();
        r.pts.remove(k);
        match self.around(k) {
            (Some(a), Some(b)) => {
                let gone = from.remove(b);
                let a = if a > b { a - 1 } else { a };
                from[a].extend(gone);
            }
            (Some(a), None) => drop(from.remove(a)),
            (None, Some(b)) => drop(from.remove(b)),
            _ => {}
        }
        if r.pts.len() < 3 && r.closed {
            // Two points have nothing to close.
            r.closed = false;
            from.truncate(1);
        }
        Some((r, from))
    }

    /// Seen in a mirror across its own X: it goes the other way around.
    pub fn mirrored(&self) -> (Run, Vec<Vec<usize>>) {
        let n = self.pts.len();
        let pts = self.pts.iter().rev().map(|p| Vec2::new(-p.x, p.y)).collect();
        let r = Run { pts, tips: [self.tips[1], self.tips[0]], joints: Vec::new(), ..self.clone() };
        let from = (0..self.segs()).map(|i| vec![(2 * n - 2 - i) % n]).collect();
        (r, from)
    }

    /// Closed, or opened between the last point and the first.
    pub fn with_closed(&self, on: bool) -> (Run, Vec<Vec<usize>>) {
        let mut r = self.clone();
        let mut from = self.same();
        r.joints.clear();
        r.closed = on && r.pts.len() > 2;
        if r.closed && !self.closed {
            from.push(Vec::new());
        }
        from.truncate(r.segs());
        (r, from)
    }
}

/// A cut the size of the rectangle `a`–`b` drawn on a face: `deep` into the
/// part behind it, or right through.
pub fn hole(target: &Part, pl: &crate::layout::Plane, a: Vec3, b: Vec3, deep: Option<f32>) -> Option<Part> {
    let d = b - a;
    let (w, h) = (d.dot(pl.u).abs(), d.dot(pl.v).abs());
    if w < 0.05 || h < 0.05 {
        return None;
    }
    // The middle of the face is halfway into the part until its depth is set.
    let mut p = Part::block((a + b) * 0.5, Vec3::new(w, h, 1.0), OPENING_COLOR);
    p.rot = Quat::from_mat3(&glam::Mat3::from_cols(pl.u, pl.v, pl.n)).normalize();
    p.negative = true;
    p.open = Some(crate::doors::Open { deep, ..Default::default() });
    layout::set_depth(&mut p, target);
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{self, Plane};

    fn v(x: f32, z: f32) -> Vec3 {
        Vec3::new(x, 0.0, z)
    }

    #[test]
    fn a_wall_remembers_its_points() {
        let p = Params::default();
        let w = segment(v(2.0, 3.0), v(12.0, -5.0), 0.0, p.height, 1.0, [0.5, 0.2], [9; 3]).unwrap();
        let l = wall_line(&w).unwrap();
        assert!(l.a.distance(v(2.0, 3.0)) < 1e-3 && l.b.distance(v(12.0, -5.0)) < 1e-3, "{l:?}");
        // Any thin block counts as a wall; a crate does not.
        assert!(wall_line(&Part::block(Vec3::Y * 4.0, Vec3::new(1.0, 8.0, 20.0), [0; 3])).is_some());
        assert!(wall_line(&Part::block(Vec3::Y * 4.0, Vec3::splat(8.0), [0; 3])).is_none());
    }

    fn volume(p: &Part) -> f32 {
        let m = p.shape.mesh();
        let at = |i: u32| m.verts[i as usize] * p.size;
        let mut v = 0.0;
        for f in &m.faces {
            crate::mesh::split_face(f, at, |a, b, c| v += at(a).dot(at(b).cross(at(c))) / 6.0);
        }
        v
    }

    /// How much of the volume of two parts is in both.
    fn shared(a: &Part, b: &Part) -> f32 {
        let both = |p: &Part, neg: bool| Tree::part("x", Part { negative: neg, wall: None, ..p.clone() });
        match merge_trees(&[both(a, false), both(b, true)]) {
            Ok(rest) => volume(a) - volume(&rest),
            Err(_) => volume(a),
        }
    }

    fn arm(deg: f32, half: f32) -> Arm {
        Arm { u: Vec2::from_angle(deg.to_radians()), half, brim: half, h: 6.0 }
    }

    /// Walls from the middle to 20 away, each with what `meet` cuts off it.
    fn star(arms: &[Arm]) -> Vec<Part> {
        arms.iter()
            .enumerate()
            .map(|(i, a)| {
                let others: Vec<Arm> = arms.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, o)| *o).collect();
                let cuts = meet(a, &others, false);
                stretch(Vec3::ZERO, v(a.u.x * 20.0, a.u.y * 20.0), 0.0, a.h, a.half, [&cuts, &[]], [0.0; 2], [9; 3]).unwrap()
            })
            .collect()
    }

    #[test]
    fn walls_that_meet_touch_and_never_go_into_each_other() {
        for angles in [&[0.0, 90.0][..], &[0.0, 270.0], &[0.0, 180.0], &[0.0, 135.0], &[0.0, 60.0], &[20.0, 250.0], &[0.0, 90.0, 180.0], &[0.0, 90.0, 180.0, 270.0], &[0.0, 120.0, 240.0], &[10.0, 70.0, 200.0]] {
            let arms: Vec<Arm> = angles.iter().map(|a| arm(*a, 0.5)).collect();
            let parts = star(&arms);
            for p in &parts {
                assert!(volume(p) > 0.0 && wall_line(p).unwrap().a.length() < 1e-3, "{angles:?}");
            }
            for i in 0..parts.len() {
                for j in 0..i {
                    let s = shared(&parts[i], &parts[j]);
                    assert!(s < 0.02, "{angles:?}: {i} and {j} share {s}");
                }
            }
            // No gap either: the point itself and just around it are covered.
            for q in 0..12 {
                let at = Vec2::from_angle(q as f32 * 0.5236 + 0.1) * 0.12;
                let covered = parts.iter().any(|p| p.ray(Vec3::new(at.x, 20.0, at.y), Vec3::NEG_Y).is_some());
                assert!(covered, "{angles:?}: a gap at {at}");
            }
        }
    }

    #[test]
    fn right_angles_leave_plain_blocks() {
        for angles in [&[0.0, 90.0][..], &[30.0, 120.0, 210.0], &[45.0, 135.0, 225.0, 315.0]] {
            let arms: Vec<Arm> = angles.iter().map(|a| arm(*a, 0.7)).collect();
            assert!(star(&arms).iter().all(|p| matches!(p.shape, Shape::Block)), "{angles:?}");
        }
        // The tall one goes around the corner.
        let (mut a, b) = (arm(0.0, 0.5), arm(90.0, 0.5));
        a.h = 3.0;
        assert!(meet(&a, &[b], false)[0].d > 0.0 && meet(&b, &[a], false)[0].d < 0.0);
    }

    #[test]
    fn a_cut_wall_is_blocks_and_wedges_for_roblox() {
        for angles in [&[0.0, 135.0][..], &[0.0, 60.0], &[0.0, 120.0, 240.0], &[25.0, 190.0]] {
            for p in star(&angles.iter().map(|a| arm(*a, 0.5)).collect::<Vec<_>>()) {
                let Some(b) = bricks(&p) else {
                    assert!(matches!(p.shape, Shape::Block));
                    continue;
                };
                assert!(b.len() > 1 && b.iter().all(|q| !matches!(q.shape, Shape::Mesh(_))));
                let sum: f32 = b.iter().map(volume).sum();
                assert!((sum - volume(&p)).abs() < volume(&p) * 2e-3, "{angles:?}: {sum} of {}", volume(&p));
                // Each piece is inside the wall.
                for q in &b {
                    assert!((shared(q, &p) - volume(q)).abs() < 0.03, "{angles:?}");
                }
            }
        }
    }

    #[test]
    fn stretches_stop_at_the_pillars() {
        for turn in [0.0f32, 40.0, 90.0, 130.0] {
            let end = Vec2::new(20.0, 0.0) + Vec2::from_angle(turn.to_radians()) * 15.0;
            for style in [WallStyle::Stone, WallStyle::Fence] {
                let all = run(style, &[(0.0, 0.0), (20.0, 0.0), (end.x, end.y)], false).build();
                for post in all.iter().filter(|p| p.pt.is_some()) {
                    for p in all.iter().filter(|p| p.role == WALL || p.role == RAIL) {
                        // Over a corner of the pillar a little of it goes in.
                        let s = shared(&p.part, &post.part) / p.part.size.y;
                        assert!(s < 0.55 * post.part.size.x * post.part.size.x * 0.5 && (turn % 90.0 != 0.0 || s < 0.01), "{style:?} {turn}: {s}");
                    }
                }
            }
        }
    }

    fn with_door() -> Part {
        let wall = segment(v(0.0, 0.0), v(20.0, 0.0), 0.0, 12.0, 1.0, [0.5; 2], [80; 3]).unwrap();
        let door = layout::opening(&wall, Vec3::new(5.0, 2.0, 0.5), Vec3::Z, (4.0, 8.0), Default::default(), layout::Sit::Foot, 1.0, false).unwrap();
        with_cuts(wall, "W", vec![Tree::part("Door", door)])
    }

    fn door_of(p: &Part) -> Part {
        union_sources(p).iter().find_map(|t| match &t.kind {
            Kind::Part(n) if n.negative => Some(n.clone()),
            _ => None,
        }).unwrap()
    }

    #[test]
    fn pulling_an_end_keeps_the_door() {
        let u = with_door();
        let l = wall_line(&u).unwrap();
        assert!(l.a.length() < 1e-3 && l.b.distance(v(20.0, 0.0)) < 1e-3);
        let was = door_of(&u);
        // Turned a quarter around the first point: the door goes along.
        let r = rebuild(&u, v(0.0, 0.0), v(0.0, 30.0), [0.5; 2], false).unwrap();
        let door = door_of(&r);
        assert!((door.pos.z - was.pos.x).abs() < 1e-3 && door.pos.x.abs() < 1e-3, "{}", door.pos);
        assert!((door.size - was.size).length() < 1e-3);
        assert!(wall_line(&r).unwrap().b.distance(v(0.0, 30.0)) < 1e-3);
        // Too short for the door: only the wall is left.
        assert!(rebuild(&u, v(0.0, 0.0), v(3.0, 0.0), [0.0; 2], false).unwrap().merged.is_none());
    }

    #[test]
    fn a_new_point_splits_the_wall_and_the_door_stays_put() {
        let u = with_door();
        let (a, b) = split(&u, 12.0).unwrap();
        assert!(a.merged.is_some() && b.merged.is_none());
        assert!(door_of(&a).pos.distance(door_of(&u).pos) < 1e-3);
        assert!(wall_line(&a).unwrap().b.distance(wall_line(&b).unwrap().a) < 1e-3);
        assert!(split(&u, 0.0).is_none());
    }

    fn run(style: WallStyle, pts: &[(f32, f32)], closed: bool) -> Run {
        let p = Params { wall_style: style, ..Params::default() };
        Run { closed, ..Run::new(pts.iter().map(|p| Vec2::new(p.0, p.1)).collect(), &p) }
    }

    #[test]
    fn every_style_makes_something_between_the_points() {
        for s in WallStyle::ALL {
            let r = run(s, &[(0.0, 0.0), (20.0, 0.0), (20.0, 14.0)], false);
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for p in r.build() {
                assert!(p.part.size.min_element() > 0.0);
                let b = p.part.aabb();
                (lo, hi) = (lo.min(b.0), hi.max(b.1));
            }
            assert!(lo.y.abs() < 1e-3 && lo.x <= 0.01 && lo.x > -1.6 && hi.x >= 20.0 && hi.z >= 13.99 && hi.y >= s.size()[0] - 0.01, "{s:?} {lo} {hi}");
            // Every tag is its own.
            let mut tags: Vec<u32> = crate::recipe::Recipe::Run(r).pieces().iter().map(|p| p.part.tag).collect();
            let n = tags.len();
            tags.sort_unstable();
            tags.dedup();
            assert_eq!(n, tags.len());
        }
    }

    #[test]
    fn a_fence_has_a_post_at_every_point_and_between_them() {
        let r = run(WallStyle::Fence, &[(0.0, 0.0), (18.0, 0.0), (18.0, 12.0)], false);
        let posts: Vec<Vec3> = r.build().iter().filter(|p| p.role == POST).map(|p| p.part.pos).collect();
        // Three points, two between the first two and one between the others.
        assert_eq!(posts.len(), 6);
        for x in [0.0, 6.0, 12.0, 18.0] {
            assert!(posts.iter().any(|p| (p.x - x).abs() < 1e-3 && p.z.abs() < 1e-3));
        }
        // Closed, there is one more stretch.
        assert_eq!(run(WallStyle::Fence, &[(0.0, 0.0), (18.0, 0.0), (18.0, 12.0)], true).segs(), 3);
    }

    #[test]
    fn pillars_only_where_the_wall_turns_or_ends() {
        let n = |pts: &[(f32, f32)], closed| run(WallStyle::Stone, pts, closed).build().iter().filter(|p| p.role == POST).count();
        assert_eq!(n(&[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)], false), 2);
        assert_eq!(n(&[(0.0, 0.0), (10.0, 0.0), (10.0, 9.0)], false), 3);
        assert_eq!(n(&[(0.0, 0.0), (10.0, 0.0), (10.0, 9.0), (0.0, 9.0)], true), 4);
    }

    #[test]
    fn points_come_and_go_and_the_stretches_know_where_they_come_from() {
        let sq = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let r = run(WallStyle::Plain, &sq, true);
        let (m, from) = r.with_point(1, Vec2::new(12.0, 5.0));
        assert_eq!((m.segs(), from), (5, vec![vec![0], vec![1], vec![1], vec![2], vec![3]]));
        let (m, from) = m.without(2).unwrap();
        assert_eq!((m.pts.clone(), from), (r.pts.clone(), vec![vec![0], vec![1, 2], vec![3], vec![4]]));
        // Without the first point, the last stretch reaches the second one.
        let (m, from) = r.without(0).unwrap();
        assert_eq!((m.segs(), from), (3, vec![vec![1], vec![2], vec![3, 0]]));
        let open = run(WallStyle::Plain, &sq, false);
        assert_eq!(open.without(0).unwrap().1, vec![vec![1], vec![2]]);
        assert_eq!(open.without(3).unwrap().1, vec![vec![0], vec![1]]);
        assert_eq!(open.with_closed(true).1.len(), 4);
        assert_eq!(r.with_closed(false).1.len(), 3);
        assert_eq!(open.with_end(Vec2::ZERO, true).1[0], Vec::<usize>::new());
    }

    #[test]
    fn a_hole_goes_through_the_part_and_no_further() {
        let wall = Part::block(Vec3::new(0.0, 5.0, 0.0), Vec3::new(20.0, 10.0, 2.0), [80; 3]);
        let pl = Plane::new(Vec3::new(0.0, 5.0, 1.0), Vec3::Z);
        let n = hole(&wall, &pl, Vec3::new(-2.0, 2.0, 1.0), Vec3::new(3.0, 8.0, 1.0), None).unwrap();
        let (lo, hi) = n.aabb();
        assert!((lo - Vec3::new(-2.0, 2.0, -1.2)).length() < 1e-3 && (hi - Vec3::new(3.0, 8.0, 1.2)).length() < 1e-3, "{lo} {hi}");
        let n = hole(&wall, &pl, Vec3::new(-2.0, 2.0, 1.0), Vec3::new(3.0, 8.0, 1.0), Some(0.5)).unwrap();
        assert!((n.aabb().0.z - 0.5).abs() < 1e-3, "only half a stud deep");
    }
}
