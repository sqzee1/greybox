//! Lining things up: the grid, the guides (sides and middles of the parts
//! around) and the magnets (their corners and edges).

use crate::scene::Part;
use crate::walls::{wall_line, WallLine};
use glam::Vec3;

/// Another part a gesture can line up with.
struct Other {
    lo: Vec3,
    hi: Vec3,
    verts: std::ops::Range<usize>,
    edges: std::ops::Range<usize>,
}

/// Everything a gesture can line up with, listed once when it starts.
#[derive(Default)]
pub struct Targets {
    parts: Vec<Other>,
    /// Corners and edges as they are drawn.
    pub verts: Vec<Vec3>,
    edges: Vec<(Vec3, Vec3)>,
    walls: Vec<WallLine>,
}

/// A line that shows what something was lined up with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub a: Vec3,
    pub b: Vec3,
}

/// What a magnet caught.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Vertex(Vec3),
    Edge(Vec3, Vec3, Vec3),
}

impl Mark {
    pub fn point(&self) -> Vec3 {
        match self {
            Mark::Vertex(p) | Mark::Edge(p, ..) => *p,
        }
    }
}

/// Parts farther than this from what is being moved do not attract it.
const REACH: f32 = 60.0;

pub fn grid(v: f32, step: f32) -> f32 {
    if step > 0.0 {
        (v / step).round() * step
    } else {
        v
    }
}

pub fn grid3(v: Vec3, step: f32) -> Vec3 {
    Vec3::new(grid(v.x, step), grid(v.y, step), grid(v.z, step))
}

/// The point of the segment closest to `p`.
pub fn on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let d = b - a;
    a + d * ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0)
}

impl Targets {
    pub fn add(&mut self, p: &Part) {
        let (lo, hi) = p.aabb();
        let (v0, e0) = (self.verts.len(), self.edges.len());
        // Heavy meshes (a wall full of windows) only offer their box.
        let mesh = p.shape.mesh();
        if mesh.verts.len() <= 256 {
            let w = p.world_verts();
            self.edges.extend(mesh.edges().into_iter().map(|(a, b)| (w[a as usize], w[b as usize])));
            self.verts.extend(w);
        }
        self.parts.push(Other { lo, hi, verts: v0..self.verts.len(), edges: e0..self.edges.len() });
        self.walls.extend(wall_line(p));
    }

    /// A line that attracts like a wall without being one (a fence).
    pub fn add_line(&mut self, a: Vec3, b: Vec3) {
        self.walls.push(WallLine { a, b, t: 0.0, h: 0.0, e: [0.0; 2] });
    }

    /// A single point to line up with.
    pub fn add_point_box(&mut self, p: Vec3) {
        self.parts.push(Other { lo: p, hi: p, verts: 0..0, edges: 0..0 });
    }

    /// Loose points (the vertices of the mesh being edited that stay put).
    pub fn add_points(&mut self, pts: impl Iterator<Item = Vec3>) {
        self.verts.extend(pts);
    }

    /// Moves the box `lo..hi` so that its sides or its middle line up with
    /// those of the parts around, on the free axes. Each axis is pulled by at
    /// most `tol`.
    pub fn align(&self, lo: Vec3, hi: Vec3, free: [bool; 3], tol: f32) -> (Vec3, [bool; 3], Vec<Guide>) {
        let mut shift = Vec3::ZERO;
        let mut hit = [false; 3];
        let mut found: Vec<(usize, f32, (Vec3, Vec3))> = Vec::new();
        for i in 0..3 {
            if !free[i] {
                continue;
            }
            let mine = [lo[i], hi[i], (lo[i] + hi[i]) * 0.5];
            let mut best: Option<(f32, f32, f32, (Vec3, Vec3))> = None;
            for o in &self.parts {
                let away = gap((o.lo, o.hi), (lo, hi));
                if away > REACH {
                    continue;
                }
                let theirs = [o.lo[i], o.hi[i], (o.lo[i] + o.hi[i]) * 0.5];
                for (k, m) in mine.iter().enumerate() {
                    for (l, t) in theirs.iter().enumerate() {
                        // The middle only looks for another middle.
                        if (k == 2) != (l == 2) {
                            continue;
                        }
                        let d = t - m;
                        // Among equals, the nearest part.
                        let cost = d.abs() + away * 1e-4 + if k == 2 { 1e-3 } else { 0.0 };
                        if d.abs() <= tol && best.map_or(true, |x| cost < x.0) {
                            best = Some((cost, d, *t, (o.lo, o.hi)));
                        }
                    }
                }
            }
            if let Some((_, d, at, b)) = best {
                shift[i] = d;
                hit[i] = true;
                found.push((i, at, b));
            }
        }
        let (lo, hi) = (lo + shift, hi + shift);
        let guides = found.into_iter().map(|(i, at, b)| line(i, at, b, (lo, hi))).collect();
        (shift, hit, guides)
    }

    /// The same for one coordinate of a box (a side being pulled, the top of
    /// something being raised).
    pub fn align_at(&self, axis: usize, at: f32, near: (Vec3, Vec3), tol: f32) -> Option<(f32, Guide)> {
        let mut best: Option<(f32, f32, (Vec3, Vec3))> = None;
        for o in &self.parts {
            // How far apart they are, leaving out the axis being pulled.
            let (mut b0, mut n0) = ((o.lo, o.hi), near);
            (b0.0[axis], b0.1[axis], n0.0[axis], n0.1[axis]) = (0.0, 0.0, 0.0, 0.0);
            let away = gap(b0, n0);
            if away > REACH {
                continue;
            }
            for t in [o.lo[axis], o.hi[axis]] {
                let cost = (t - at).abs() + away * 1e-4;
                if (t - at).abs() <= tol && best.map_or(true, |x| cost < x.0) {
                    best = Some((cost, t, (o.lo, o.hi)));
                }
            }
        }
        best.map(|(_, t, b)| {
            let mut me = near;
            (me.0[axis], me.1[axis]) = (me.0[axis].min(t), me.1[axis].max(t));
            (t, line(axis, t, b, me))
        })
    }

    /// The smallest move that puts one of the points on a corner, or on an
    /// edge when there is no corner at hand.
    pub fn magnet(&self, pts: &[Vec3], tol: f32, corners: bool, edges: bool) -> Option<(Vec3, Mark)> {
        let (lo, hi) = pts.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p)));
        let near: Vec<&Other> = self.parts.iter().filter(|o| gap((o.lo, o.hi), (lo, hi)) <= tol).collect();
        let mut best: Option<(f32, Vec3, Mark)> = None;
        if corners {
            for t in near.iter().flat_map(|o| &self.verts[o.verts.clone()]) {
                for p in pts {
                    let d = p.distance(*t);
                    if d <= tol && best.map_or(true, |b| d < b.0) {
                        best = Some((d, *t - *p, Mark::Vertex(*t)));
                    }
                }
            }
        }
        if edges && best.is_none() {
            for (a, b) in near.iter().flat_map(|o| &self.edges[o.edges.clone()]) {
                for p in pts {
                    let q = on_segment(*p, *a, *b);
                    let d = p.distance(q);
                    if d <= tol && best.map_or(true, |b| d < b.0) {
                        best = Some((d, q - *p, Mark::Edge(q, *a, *b)));
                    }
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// The end of a wall near `p`, or the closest point of its middle line.
    pub fn wall_end(&self, p: Vec3, tol: f32) -> Option<Mark> {
        let flat = |v: Vec3| Vec3::new(v.x, p.y, v.z);
        let level = self.walls.iter().filter(|w| (w.a.y - p.y).abs() < 0.6);
        let ends = level.clone().flat_map(|w| [w.a, w.b]).map(flat).map(|e| (e.distance(p), e)).filter(|e| e.0 <= tol * 1.4);
        if let Some((_, e)) = ends.min_by(|a, b| a.0.total_cmp(&b.0)) {
            return Some(Mark::Vertex(e));
        }
        level
            .map(|w| (on_segment(p, flat(w.a), flat(w.b)), flat(w.a), flat(w.b)))
            .filter(|(q, ..)| q.distance(p) <= tol)
            .min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)))
            .map(|(q, a, b)| Mark::Edge(q, a, b))
    }

    /// The part that stands where stairs drawn on the level `y` arrive: the
    /// lowest one that is higher than them at that point.
    pub fn ledge(&self, at: Vec3, y: f32) -> Option<(Vec3, Vec3)> {
        self.parts
            .iter()
            .filter(|o| o.hi.y > y + 0.5 && o.lo.x < at.x + 0.3 && o.hi.x > at.x - 0.3 && o.lo.z < at.z + 0.3 && o.hi.z > at.z - 0.3)
            .map(|o| (o.lo, o.hi))
            .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
    }
}

/// Distance between two boxes (0 when they touch).
fn gap(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> f32 {
    (a.0 - b.1).max(b.0 - a.1).max(Vec3::ZERO).length()
}

/// The line at `at` on axis `i` that runs from one box to the other.
fn line(i: usize, at: f32, a: (Vec3, Vec3), b: (Vec3, Vec3)) -> Guide {
    // Along the direction in which the boxes are farthest apart.
    let (ca, cb) = ((a.0 + a.1) * 0.5, (b.0 + b.1) * 0.5);
    let d = (ca - cb).abs();
    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
    let (along, other) = if d[j] >= d[k] { (j, k) } else { (k, j) };
    let (mut p, mut q) = (Vec3::ZERO, Vec3::ZERO);
    (p[i], q[i]) = (at, at);
    p[along] = a.0[along].min(b.0[along]);
    q[along] = a.1[along].max(b.1[along]);
    // Just over the ground when it runs along it.
    let v = if other == 1 { b.0[1] + 0.03 } else { cb[other] };
    (p[other], q[other]) = (v, v);
    Guide { a: p, b: q }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(parts: &[(Vec3, Vec3)]) -> Targets {
        let mut t = Targets::default();
        for (c, s) in parts {
            t.add(&Part::block(*c, *s, [0; 3]));
        }
        t
    }

    #[test]
    fn a_box_lines_up_with_the_side_or_the_middle_of_another() {
        let t = targets(&[(Vec3::new(0.0, 2.0, 0.0), Vec3::new(8.3, 4.0, 4.0))]);
        // Its left side is 0.2 away from the other's right side (4.15).
        let (d, hit, g) = t.align(Vec3::new(4.35, 0.0, 10.0), Vec3::new(6.35, 2.0, 12.0), [true, false, true], 0.3);
        assert!((d.x + 0.2).abs() < 1e-4 && hit[0] && !hit[1], "{d}");
        assert_eq!(g.len(), 1);
        assert!((g[0].a.x - 4.15).abs() < 1e-4);
        // Middle with middle.
        let (d, hit, _) = t.align(Vec3::new(-0.9, 4.0, -9.0), Vec3::new(1.1, 5.0, -8.0), [true, false, false], 0.3);
        assert!((d.x + 0.1).abs() < 1e-4 && hit[0]);
        // Too far to matter.
        let (d, ..) = t.align(Vec3::new(5.0, 0.0, 10.0), Vec3::new(6.0, 2.0, 12.0), [true; 3], 0.3);
        assert_eq!(d.x, 0.0);
    }

    #[test]
    fn pulling_a_height_stops_at_the_top_of_the_neighbor() {
        let t = targets(&[(Vec3::new(10.0, 3.7, 0.0), Vec3::new(8.0, 7.4, 8.0))]);
        let stairs = (Vec3::new(-2.0, 0.0, -2.0), Vec3::new(6.0, 7.0, 2.0));
        let (y, _) = t.align_at(1, 7.2, stairs, 0.4).unwrap();
        assert!((y - 7.4).abs() < 1e-4);
        assert!(t.align_at(1, 5.0, stairs, 0.4).is_none());
        assert!((t.ledge(Vec3::new(6.0, 0.0, 0.0), 0.0).unwrap().1.y - 7.4).abs() < 1e-4);
        assert!(t.ledge(Vec3::new(-6.0, 0.0, 0.0), 0.0).is_none());
    }

    #[test]
    fn magnets_prefer_corners_to_edges() {
        let t = targets(&[(Vec3::new(0.0, 2.0, 0.0), Vec3::splat(4.0))]);
        let (d, m) = t.magnet(&[Vec3::new(2.2, 0.1, 2.1), Vec3::new(9.0, 0.0, 0.0)], 0.5, true, true).unwrap();
        assert_eq!(m, Mark::Vertex(Vec3::new(2.0, 0.0, 2.0)));
        assert!((d - Vec3::new(-0.2, -0.1, -0.1)).length() < 1e-5);
        let (d, m) = t.magnet(&[Vec3::new(2.2, 2.3, 2.0)], 0.5, true, true).unwrap();
        assert!(matches!(m, Mark::Edge(..)) && (d - Vec3::new(-0.2, 0.0, 0.0)).length() < 1e-5, "{d}");
        assert!(t.magnet(&[Vec3::new(5.0, 2.0, 2.0)], 0.5, true, true).is_none());
    }

    #[test]
    fn walls_are_joined_by_their_middle_line() {
        let mut t = Targets::default();
        t.add(&crate::walls::segment(Vec3::ZERO, Vec3::new(20.0, 0.0, 0.0), 0.0, 12.0, 1.0, [0.5; 2], [0; 3]).unwrap());
        assert!(matches!(t.wall_end(Vec3::new(20.3, 0.0, 0.2), 0.5), Some(Mark::Vertex(e)) if (e - Vec3::new(20.0, 0.0, 0.0)).length() < 1e-3));
        assert!(matches!(t.wall_end(Vec3::new(7.0, 0.0, 0.3), 0.5), Some(Mark::Edge(q, ..)) if (q - Vec3::new(7.0, 0.0, 0.0)).length() < 1e-3));
        assert!(t.wall_end(Vec3::new(7.0, 0.0, 3.0), 0.5).is_none());
    }
}
