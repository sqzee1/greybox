//! Boolean operations (union / subtract) with a BSP tree, in the style of csg.js.

use crate::mesh::PolyMesh;
use crate::scene::Part;
use glam::{DVec3, Vec3};
use std::collections::HashMap;

const EPS: f64 = 1e-5;

#[derive(Clone, Copy)]
struct Plane {
    n: DVec3,
    w: f64,
}

#[derive(Clone)]
pub struct Poly {
    pub v: Vec<DVec3>,
    plane: Plane,
}

impl Poly {
    pub fn new(v: Vec<DVec3>) -> Option<Poly> {
        if v.len() < 3 {
            return None;
        }
        let mut n = DVec3::ZERO;
        for i in 0..v.len() {
            let a = v[i];
            let b = v[(i + 1) % v.len()];
            n += DVec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
        }
        let len = n.length();
        if len < 1e-9 {
            return None;
        }
        let n = n / len;
        Some(Poly { plane: Plane { n, w: n.dot(v[0]) }, v })
    }

    fn flip(&mut self) {
        self.v.reverse();
        self.plane.n = -self.plane.n;
        self.plane.w = -self.plane.w;
    }
}

enum Split {
    CoFront(Poly),
    CoBack(Poly),
    Front(Poly),
    Back(Poly),
    Span(Option<Poly>, Option<Poly>),
}

fn split(plane: &Plane, poly: Poly) -> Split {
    const COPLANAR: u8 = 0;
    const FRONT: u8 = 1;
    const BACK: u8 = 2;
    let mut kind = 0u8;
    let types: Vec<u8> = poly
        .v
        .iter()
        .map(|v| {
            let t = plane.n.dot(*v) - plane.w;
            let ty = if t < -EPS {
                BACK
            } else if t > EPS {
                FRONT
            } else {
                COPLANAR
            };
            kind |= ty;
            ty
        })
        .collect();
    match kind {
        COPLANAR => {
            if plane.n.dot(poly.plane.n) > 0.0 {
                Split::CoFront(poly)
            } else {
                Split::CoBack(poly)
            }
        }
        FRONT => Split::Front(poly),
        BACK => Split::Back(poly),
        _ => {
            let mut f = Vec::with_capacity(poly.v.len() + 1);
            let mut b = Vec::with_capacity(poly.v.len() + 1);
            for i in 0..poly.v.len() {
                let j = (i + 1) % poly.v.len();
                let (ti, tj) = (types[i], types[j]);
                let (vi, vj) = (poly.v[i], poly.v[j]);
                if ti != BACK {
                    f.push(vi);
                }
                if ti != FRONT {
                    b.push(vi);
                }
                if (ti | tj) == 3 {
                    let t = (plane.w - plane.n.dot(vi)) / plane.n.dot(vj - vi);
                    let v = vi.lerp(vj, t);
                    f.push(v);
                    b.push(v);
                }
            }
            let mk = |v: Vec<DVec3>| (v.len() >= 3).then(|| Poly { v, plane: poly.plane });
            Split::Span(mk(f), mk(b))
        }
    }
}

#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<Box<Node>>,
    back: Option<Box<Node>>,
    polys: Vec<Poly>,
}

impl Node {
    fn from(polys: Vec<Poly>) -> Node {
        let mut n = Node::default();
        n.build(polys);
        n
    }

    fn invert(&mut self) {
        for p in &mut self.polys {
            p.flip();
        }
        if let Some(p) = &mut self.plane {
            p.n = -p.n;
            p.w = -p.w;
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn clip_polygons(&self, polys: Vec<Poly>) -> Vec<Poly> {
        let Some(plane) = &self.plane else { return polys };
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in polys {
            match split(plane, p) {
                Split::CoFront(p) | Split::Front(p) => front.push(p),
                Split::CoBack(p) | Split::Back(p) => back.push(p),
                Split::Span(f, b) => {
                    front.extend(f);
                    back.extend(b);
                }
            }
        }
        if let Some(f) = &self.front {
            front = f.clip_polygons(front);
        }
        if let Some(b) = &self.back {
            back = b.clip_polygons(back);
        } else {
            back.clear();
        }
        front.extend(back);
        front
    }

    fn clip_to(&mut self, bsp: &Node) {
        self.polys = bsp.clip_polygons(std::mem::take(&mut self.polys));
        if let Some(f) = &mut self.front {
            f.clip_to(bsp);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(bsp);
        }
    }

    fn all_polygons(&self, out: &mut Vec<Poly>) {
        out.extend(self.polys.iter().cloned());
        if let Some(f) = &self.front {
            f.all_polygons(out);
        }
        if let Some(b) = &self.back {
            b.all_polygons(out);
        }
    }

    fn build(&mut self, polys: Vec<Poly>) {
        if polys.is_empty() {
            return;
        }
        let plane = *self.plane.get_or_insert(polys[0].plane);
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in polys {
            match split(&plane, p) {
                Split::CoFront(p) | Split::CoBack(p) => self.polys.push(p),
                Split::Front(p) => front.push(p),
                Split::Back(p) => back.push(p),
                Split::Span(f, b) => {
                    front.extend(f);
                    back.extend(b);
                }
            }
        }
        if !front.is_empty() {
            self.front.get_or_insert_with(Default::default).build(front);
        }
        if !back.is_empty() {
            self.back.get_or_insert_with(Default::default).build(back);
        }
    }
}

pub fn union(a: Vec<Poly>, b: Vec<Poly>) -> Vec<Poly> {
    let mut a = Node::from(a);
    let mut b = Node::from(b);
    a.clip_to(&b);
    b.clip_to(&a);
    b.invert();
    b.clip_to(&a);
    b.invert();
    let mut bp = Vec::new();
    b.all_polygons(&mut bp);
    a.build(bp);
    let mut out = Vec::new();
    a.all_polygons(&mut out);
    out
}

pub fn subtract(a: Vec<Poly>, b: Vec<Poly>) -> Vec<Poly> {
    let mut a = Node::from(a);
    let mut b = Node::from(b);
    a.invert();
    a.clip_to(&b);
    b.clip_to(&a);
    b.invert();
    b.clip_to(&a);
    b.invert();
    let mut bp = Vec::new();
    b.all_polygons(&mut bp);
    a.build(bp);
    a.invert();
    let mut out = Vec::new();
    a.all_polygons(&mut out);
    out
}

/// Polygons of a part in world space.
pub fn part_polys(part: &Part) -> Vec<Poly> {
    let m = part.shape.mesh();
    let w: Vec<DVec3> = part.world_verts().iter().map(|v| v.as_dvec3()).collect();
    let mut out = Vec::new();
    for f in &m.faces {
        let at = |i: u32| m.verts[i as usize] * part.size;
        if f.len() == 3 || (f.len() == 4 && crate::mesh::is_convex(f, at)) {
            // Edited quads may not be planar: in that case they become two triangles.
            let pts: Vec<DVec3> = f.iter().map(|i| w[*i as usize]).collect();
            if let Some(p) = Poly::new(pts.clone()) {
                let planar = pts.iter().all(|v| (p.plane.n.dot(*v) - p.plane.w).abs() < 1e-4);
                if planar {
                    out.push(p);
                    continue;
                }
            }
        }
        crate::mesh::split_face(f, at, |a, b, c| out.extend(Poly::new(vec![w[a as usize], w[b as usize], w[c as usize]])));
    }
    out
}

/// Converts the result to a normalized mesh: (center, size, mesh).
pub fn to_mesh(polys: &[Poly]) -> Option<(Vec3, Vec3, PolyMesh)> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for p in polys {
        for v in &p.v {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if polys.is_empty() || (hi - lo).min_element() < 1e-6 {
        return None;
    }
    let c = (lo + hi) * 0.5;
    let s = hi - lo;
    let mut index: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut verts: Vec<Vec3> = Vec::new();
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for p in polys {
        let mut f: Vec<u32> = Vec::with_capacity(p.v.len());
        for v in &p.v {
            let key = ((v.x * 1e4).round() as i64, (v.y * 1e4).round() as i64, (v.z * 1e4).round() as i64);
            let i = *index.entry(key).or_insert_with(|| {
                verts.push(((*v - c) / s).as_vec3());
                (verts.len() - 1) as u32
            });
            if f.last() != Some(&i) && f.first() != Some(&i) {
                f.push(i);
            }
        }
        if f.len() >= 3 {
            faces.push(f);
        }
    }
    if faces.is_empty() {
        return None;
    }
    Some((c.as_vec3(), s.as_vec3(), PolyMesh { verts, faces, skin: None }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Part;

    fn volume(polys: &[Poly]) -> f64 {
        let mut v = 0.0;
        for p in polys {
            for i in 1..p.v.len() - 1 {
                v += p.v[0].dot(p.v[i].cross(p.v[i + 1])) / 6.0;
            }
        }
        v
    }

    fn cube(pos: Vec3, size: Vec3) -> Vec<Poly> {
        part_polys(&Part::block(pos, size, [0; 3]))
    }

    #[test]
    fn union_volume() {
        let a = cube(Vec3::ZERO, Vec3::splat(2.0));
        let b = cube(Vec3::new(1.0, 0.0, 0.0), Vec3::splat(2.0));
        assert!((volume(&a) - 8.0).abs() < 1e-6);
        let u = union(a, b);
        assert!((volume(&u) - 12.0).abs() < 1e-6, "volume {}", volume(&u));
    }

    #[test]
    fn subtract_volume() {
        let wall = cube(Vec3::new(0.0, 4.0, 0.0), Vec3::new(10.0, 8.0, 1.0));
        let door = cube(Vec3::new(0.0, 3.0, 0.0), Vec3::new(3.0, 6.0, 1.2));
        let r = subtract(wall, door);
        assert!((volume(&r) - (80.0 - 18.0)).abs() < 1e-6, "volume {}", volume(&r));
        assert!(to_mesh(&r).is_some());
    }

    #[test]
    fn union_flush_faces() {
        let a = cube(Vec3::ZERO, Vec3::splat(2.0));
        let b = cube(Vec3::new(2.0, 0.0, 0.0), Vec3::splat(2.0));
        let u = union(a, b);
        assert!((volume(&u) - 16.0).abs() < 1e-6, "volume {}", volume(&u));
    }
}
