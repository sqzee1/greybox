//! Walls that adapt. A run of wall is one model that remembers the points it
//! was drawn through, its style and its measures: stone wall, fence, plain
//! wall and so on. The walls of a room are parts that remember their two
//! points. Either way corners close at any angle, points can be pulled around
//! and doors keep their size and place. The behavior follows Pentagon Builder
//! by Deimox.

use crate::app::merge_trees;
use crate::layout::{self, Params, OPENING_COLOR};
use crate::recipe::Piece;
use crate::scene::*;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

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
    match &p.merged {
        None => matches!(p.shape, Shape::Block),
        Some(m) => {
            let mut n = 0;
            m.sources.iter().for_each(|s| s.each_part(&mut |q| n += if q.negative { 0 } else if matches!(q.shape, Shape::Block) { 1 } else { 9 }));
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

/// How far two walls that meet have to go past the corner so that their outer
/// sides touch. `u` and `w` point away from it, along each wall.
pub fn corner(t: f32, u: Vec3, w: Vec3) -> f32 {
    let turn = PI - u.angle_between(w);
    if turn > 2.9 {
        return 0.0;
    }
    // Sharper than that, the corner would stick out like a spike.
    (t * 0.5 * (turn * 0.5).tan()).min(t)
}

/// A wall from `a` to `b` on the level `y`, going `e` past each point.
pub fn segment(a: Vec3, b: Vec3, y: f32, h: f32, t: f32, e: [f32; 2], color: [u8; 3]) -> Option<Part> {
    let d = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    let len = d.length();
    if len < 0.01 {
        return None;
    }
    let dir = d / len;
    let mid = (a + b) * 0.5 + dir * ((e[1] - e[0]) * 0.5);
    let mut p = Part::block(Vec3::new(mid.x, y + h * 0.5, mid.z), Vec3::new(len + e[0] + e[1], h, t), color);
    p.rot = Quat::from_rotation_y((-d.z).atan2(d.x));
    p.wall = Some(e);
    Some(p)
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
    let l = wall_line(p)?;
    let new = Part { tag: p.tag, ..segment(a, b, l.a.y, l.h, l.t, e, p.color)? };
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
    /// How far it goes past its loose ends, where another wall is met.
    #[serde(default)]
    pub tips: [f32; 2],
    pub color: [u8; 3],
}

impl Run {
    pub fn new(pts: Vec<Vec2>, p: &Params) -> Run {
        let [h, t] = p.walls[p.wall_style.index()];
        Run { pts, closed: false, style: p.wall_style, h, t, posts: p.posts, tips: [0.0; 2], color: p.color }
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
    fn around(&self, k: usize) -> (Option<usize>, Option<usize>) {
        let (n, s) = (self.pts.len(), self.segs());
        let before = if k > 0 { Some(k - 1) } else { self.closed.then_some(n - 1) };
        (before, Some(k).filter(|k| *k < s))
    }

    /// How far a stretch `t` thick goes past each of its points.
    fn reach(&self, seg: usize, t: f32) -> [f32; 2] {
        let d = self.dir(seg);
        [
            self.around(seg).0.map_or(self.tips[0], |o| corner(t, d, -self.dir(o))),
            self.around((seg + 1) % self.pts.len()).1.map_or(self.tips[1], |o| corner(t, -d, self.dir(o))),
        ]
    }

    /// Is there a pillar at this point? Not in the middle of a straight line.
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
        let mut add = |name: &str, role: u8, seg: Option<usize>, part: Part| out.push(Piece { name: name.into(), part, role, seg });
        for i in 0..self.segs() {
            let (a, b, d) = (self.at(i), self.at(i + 1), self.dir(i));
            let len = a.distance(b);
            let mid = (a + b) * 0.5;
            let wall = |h: f32, e: [f32; 2]| segment(a, b, 0.0, h, t, e, c);
            let name = tr!("Wall", "Parede");
            match self.style {
                WallStyle::Stone => wall(h, [0.0; 2]).into_iter().for_each(|p| add(name, WALL, Some(i), p)),
                WallStyle::Plain => wall(h, self.reach(i, t)).into_iter().for_each(|p| add(name, WALL, Some(i), p)),
                WallStyle::Low => {
                    let cap = (h * 0.15).clamp(0.2, 0.5);
                    wall(h - cap, self.reach(i, t)).into_iter().for_each(|p| add(name, WALL, Some(i), p));
                    let mut e = self.reach(i, t * 1.5);
                    // A loose end has as much brim as the sides.
                    if !self.closed && i == 0 {
                        e[0] = e[0].max(t * 0.25);
                    }
                    if !self.closed && i + 1 == self.segs() {
                        e[1] = e[1].max(t * 0.25);
                    }
                    if let Some(mut p) = segment(a, b, h - cap, cap, t * 1.5, e, c) {
                        p.wall = None;
                        add(tr!("Top", "Tampo"), TOP, Some(i), p);
                    }
                }
                WallStyle::Fence => {
                    let n = (len / self.posts.max(1.0)).round().max(1.0) as usize;
                    for k in 1..n {
                        add(tr!("Post", "Poste"), POST, Some(i), boxed(a + d * (len * k as f32 / n as f32) + Vec3::Y * (h * 0.5), Vec3::new(t, h, t), d));
                    }
                    for y in [0.42, 0.82] {
                        add(tr!("Rail", "Travessa"), RAIL, Some(i), boxed(mid + Vec3::Y * (h * y), Vec3::new(len, (h * 0.12).min(0.6), t * 0.4), d));
                    }
                }
                WallStyle::Battlement => {
                    wall(h, self.reach(i, t)).into_iter().for_each(|p| add(name, WALL, Some(i), p));
                    // Teeth and gaps of about the same width, with a tooth at each end.
                    let n = ((len / 2.0 - 1.0) * 0.5).round().max(1.0);
                    let w = len / (2.0 * n + 1.0);
                    for k in 0..=n as usize {
                        add(tr!("Merlon", "Ameia"), TOP, Some(i), boxed(a + d * (w * (2.0 * k as f32 + 0.5)) + Vec3::Y * (h + 0.75), Vec3::new(w, 1.5, t), d));
                    }
                }
            }
        }
        for k in 0..self.pts.len() {
            let d = self.dir(self.around(k).1.or(self.around(k).0).unwrap_or(0));
            let p = self.at(k);
            match self.style {
                WallStyle::Stone if self.turns(k) => {
                    let tall = h + 0.4;
                    add(tr!("Pillar", "Pilar"), POST, None, boxed(p + Vec3::Y * (tall * 0.5), Vec3::new(t * 1.4, tall, t * 1.4), d));
                }
                WallStyle::Fence => add(tr!("Post", "Poste"), POST, None, boxed(p + Vec3::Y * (h * 0.5), Vec3::new(t, h, t), d)),
                _ => {}
            }
        }
        out
    }

    pub fn scaled(&self, k: Vec3) -> Run {
        // The thickness only changes when it grows both ways.
        let (lo, hi) = (k.x.min(k.z), k.x.max(k.z));
        let t = if lo > 1.0 { lo } else if hi < 1.0 { hi } else { 1.0 };
        Run { pts: self.pts.iter().map(|p| Vec2::new(p.x * k.x, p.y * k.z)).collect(), h: self.h * k.y, t: self.t * t, ..self.clone() }
    }

    /// Where each stretch comes from when none was added or taken out.
    pub fn same(&self) -> Vec<Vec<usize>> {
        (0..self.segs()).map(|i| vec![i]).collect()
    }

    /// A new point in the middle of a stretch.
    pub fn with_point(&self, seg: usize, p: Vec2) -> (Run, Vec<Vec<usize>>) {
        let mut r = self.clone();
        r.pts.insert(seg + 1, p);
        let from = (0..r.segs()).map(|i| vec![if i <= seg { i } else { i - 1 }]).collect();
        (r, from)
    }

    /// One more point after the last one, or before the first.
    pub fn with_end(&self, p: Vec2, front: bool) -> (Run, Vec<Vec<usize>>) {
        let mut r = self.clone();
        let mut from = self.same();
        if front {
            r.pts.insert(0, p);
            r.tips[0] = 0.0;
            from.insert(0, Vec::new());
        } else {
            r.pts.push(p);
            r.tips[1] = 0.0;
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
        let r = Run { pts, tips: [self.tips[1], self.tips[0]], ..self.clone() };
        let from = (0..self.segs()).map(|i| vec![(2 * n - 2 - i) % n]).collect();
        (r, from)
    }

    /// Closed, or opened between the last point and the first.
    pub fn with_closed(&self, on: bool) -> (Run, Vec<Vec<usize>>) {
        let mut r = self.clone();
        let mut from = self.same();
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

    #[test]
    fn corners_close_at_any_angle() {
        assert!((corner(1.0, Vec3::X, Vec3::Z) - 0.5).abs() < 1e-4);
        assert!(corner(1.0, Vec3::X, Vec3::NEG_X).abs() < 1e-4, "in line there is nothing to close");
        // The outer sides of both walls end at the same point.
        for ang in [0.6f32, 1.2, 2.0, 2.6] {
            let (u, w) = (Vec3::X, Vec3::new(ang.cos(), 0.0, ang.sin()));
            let e = corner(1.0, u, w);
            let (side_u, side_w) = (Vec3::NEG_Z, Vec3::Y.cross(w) * -1.0);
            let end = |d: Vec3, s: Vec3| -d * e + s * 0.5;
            let gap = [side_w, -side_w].map(|s| end(u, side_u).distance(end(w, s)));
            assert!(e >= 1.0 || gap[0].min(gap[1]) < 1e-3, "{ang}: {gap:?}");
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
