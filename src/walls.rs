//! Walls that adapt: each one remembers the two points it was drawn between,
//! so corners close at any angle, ends can be pulled around (with the walls
//! joined there) and doors keep their size and place. Also the styles a wall
//! can be drawn in. The behavior follows Pentagon Builder by Deimox.

use crate::app::merge_trees;
use crate::layout::{Params, OPENING_COLOR};
use crate::scene::*;
use glam::{Quat, Vec3};
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WallStyle {
    Plain,
    Pillars,
    Low,
    Fence,
    Battlement,
}

impl WallStyle {
    pub const ALL: [WallStyle; 5] = [WallStyle::Plain, WallStyle::Pillars, WallStyle::Low, WallStyle::Fence, WallStyle::Battlement];

    pub fn name(self) -> &'static str {
        match self {
            WallStyle::Plain => tr!("Plain", "Lisa"),
            WallStyle::Pillars => tr!("With pillars", "Com pilares"),
            WallStyle::Low => tr!("Low wall", "Mureta"),
            WallStyle::Fence => tr!("Fence", "Cerca"),
            WallStyle::Battlement => tr!("Battlements", "Com ameias"),
        }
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

/// The same wall between two other points. Openings keep their size and their
/// distance to the point that stays (`from_b`: the second one); the ones that
/// no longer fit go away.
pub fn rebuild(p: &Part, a: Vec3, b: Vec3, e: [f32; 2], from_b: bool) -> Option<Part> {
    let l = wall_line(p)?;
    let new = segment(a, b, l.a.y, l.h, l.t, e, p.color)?;
    if p.merged.is_none() {
        return Some(new);
    }
    let (old_dir, len) = (l.dir(), Vec3::new(b.x - a.x, 0.0, b.z - a.z).length());
    let old_side = old_dir.cross(Vec3::Y);
    let dir = new.axes()[0];
    let side = dir.cross(Vec3::Y);
    let turn = Quat::from_rotation_y((-dir.z).atan2(dir.x)) * Quat::from_rotation_y((-old_dir.z).atan2(old_dir.x)).inverse();
    let mut out = vec![Tree::part("", new.clone())];
    for mut t in union_sources(p) {
        let Kind::Part(n) = &mut t.kind else { continue };
        if !n.negative {
            out[0].name = t.name;
            continue;
        }
        let d = n.pos - l.a;
        let along = if from_b { len - (l.len() - d.dot(old_dir)) } else { d.dot(old_dir) };
        if along < -e[0] || along > len + e[1] {
            continue;
        }
        n.pos = Vec3::new(a.x, l.a.y, a.z) + dir * along + side * d.dot(old_side) + Vec3::Y * d.y;
        n.rot = (turn * n.rot).normalize();
        out.push(t);
    }
    if out.len() == 1 {
        return Some(new);
    }
    let mut r = merge_trees(&out).ok()?;
    r.wall = Some(e);
    Some(r)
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

fn boxed(name: &str, pos: Vec3, size: Vec3, rot: Quat, color: [u8; 3]) -> Tree {
    let mut p = Part::block(pos, size, color);
    p.rot = rot;
    Tree::part(name, p)
}

/// A wall in one of the styles. `first`: also makes the pillar of `a`; `last`:
/// the one of `b` is there already.
pub fn styled(a: Vec3, b: Vec3, y: f32, p: &Params, style: WallStyle, e: [f32; 2], first: bool, last: bool) -> Option<Tree> {
    let (t, h, c) = (p.thickness, p.height, p.color);
    if style == WallStyle::Plain {
        return Some(Tree::part(tr!("Wall", "Parede"), segment(a, b, y, h, t, e, c)?));
    }
    let base = segment(a, b, y, h, t, [0.0; 2], c)?;
    let (rot, dir, len) = (base.rot, base.axes()[0], base.size.x);
    let at = |s: f32, up: f32| Vec3::new(a.x, y + up, a.z) + dir * s;
    let mut ch = Vec::new();
    let post = |ch: &mut Vec<Tree>, side: f32, tall: f32| {
        for (on, s) in [(first, 0.0), (!last, len)] {
            if on {
                ch.push(boxed(tr!("Pillar", "Pilar"), at(s, tall * 0.5), Vec3::new(side, tall, side), rot, c));
            }
        }
    };
    let name = match style {
        WallStyle::Pillars => {
            ch.push(Tree::part(tr!("Wall", "Parede"), base));
            post(&mut ch, t * 1.8, h + t * 0.5);
            tr!("Wall with pillars", "Parede com pilares")
        }
        WallStyle::Low => {
            let low = (h * 0.3).clamp(1.5, 4.0);
            ch.push(Tree::part(tr!("Wall", "Parede"), segment(a, b, y, low, t, e, c)?));
            ch.push(boxed(tr!("Top", "Tampo"), at(len * 0.5, low + 0.2), Vec3::new(len + t * 1.5, 0.4, t * 1.5), rot, c));
            tr!("Low wall", "Mureta")
        }
        WallStyle::Fence => {
            let tall = (h * 0.4).clamp(2.0, 5.0);
            let n = (len / 5.0).round().max(1.0) as usize;
            let w = (t * 0.6).clamp(0.3, 1.0);
            for i in 0..=n {
                if (i == 0 && !first) || (i == n && last) {
                    continue;
                }
                ch.push(boxed(tr!("Post", "Poste"), at(len * i as f32 / n as f32, tall * 0.5), Vec3::new(w, tall, w), rot, c));
            }
            for k in [0.45, 0.85] {
                ch.push(boxed(tr!("Rail", "Travessa"), at(len * 0.5, tall * k), Vec3::new(len, w * 0.6, w * 0.5), rot, c));
            }
            tr!("Fence", "Cerca")
        }
        WallStyle::Battlement => {
            ch.push(Tree::part(tr!("Wall", "Parede"), Part { wall: Some(e), ..segment(a, b, y, h, t, e, c)? }));
            // Teeth and gaps of the same width, with a tooth at each end.
            let n = ((len / 2.0 - 1.0) * 0.5).round().max(1.0);
            let w = len / (2.0 * n + 1.0);
            for i in 0..=n as usize {
                ch.push(boxed(tr!("Merlon", "Ameia"), at(w * (2.0 * i as f32 + 0.5), h + 0.75), Vec3::new(w, 1.5, t), rot, c));
            }
            tr!("Wall with battlements", "Parede com ameias")
        }
        WallStyle::Plain => unreachable!(),
    };
    Some(Tree::group(name, Kind::Model, ch))
}

/// A cut the size of the rectangle `a`–`b` drawn on a face, through the whole
/// part behind it.
pub fn hole(target: &Part, pl: &crate::layout::Plane, a: Vec3, b: Vec3) -> Option<Part> {
    let d = b - a;
    let (w, h) = (d.dot(pl.u).abs(), d.dot(pl.v).abs());
    if w < 0.05 || h < 0.05 {
        return None;
    }
    // From just over the face to just under the other side of the part.
    let deep = target.axes().iter().zip(target.size.to_array()).map(|(x, s)| x.dot(pl.n).abs() * s).sum::<f32>().max(0.1);
    let c = (a + b) * 0.5 - pl.n * (deep * 0.5);
    let mut p = Part::block(c, Vec3::new(w, h, deep + 0.4), OPENING_COLOR);
    p.rot = Quat::from_mat3(&glam::Mat3::from_cols(pl.u, pl.v, pl.n)).normalize();
    p.negative = true;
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
        let door = layout::opening(&wall, Vec3::new(5.0, 2.0, 0.5), Vec3::Z, 4.0, 8.0, None, 1.0, false).unwrap();
        let mut u = merge_trees(&[Tree::part("W", wall), Tree::part("Door", door)]).unwrap();
        u.wall = Some([0.5; 2]);
        u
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

    #[test]
    fn every_style_makes_something_between_the_points() {
        for s in WallStyle::ALL {
            let t = styled(v(0.0, 0.0), v(20.0, 0.0), 1.0, &Params::default(), s, [0.5; 2], true, false).unwrap();
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            t.each_part(&mut |p| {
                let b = p.aabb();
                (lo, hi) = (lo.min(b.0), hi.max(b.1));
            });
            assert!((lo.y - 1.0).abs() < 1e-3 && lo.x <= 0.01 && hi.x >= 19.99 && hi.y > 2.5, "{s:?} {lo} {hi}");
        }
    }

    #[test]
    fn a_hole_goes_through_the_part_and_no_further() {
        let wall = Part::block(Vec3::new(0.0, 5.0, 0.0), Vec3::new(20.0, 10.0, 2.0), [80; 3]);
        let pl = Plane::new(Vec3::new(0.0, 5.0, 1.0), Vec3::Z);
        let n = hole(&wall, &pl, Vec3::new(-2.0, 2.0, 1.0), Vec3::new(3.0, 8.0, 1.0)).unwrap();
        let (lo, hi) = n.aabb();
        assert!((lo - Vec3::new(-2.0, 2.0, -1.2)).length() < 1e-3 && (hi - Vec3::new(3.0, 8.0, 1.2)).length() < 1e-3, "{lo} {hi}");
    }
}
