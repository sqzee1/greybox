//! Simple polygon mesh used by parts. Vertices are normalized to
//! -0.5..0.5 and scaled by the part's `size`.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PolyMesh {
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
}

impl PolyMesh {
    pub fn block() -> PolyMesh {
        let verts = (0..8)
            .map(|i| {
                Vec3::new(
                    if i & 1 != 0 { 0.5 } else { -0.5 },
                    if i & 2 != 0 { 0.5 } else { -0.5 },
                    if i & 4 != 0 { 0.5 } else { -0.5 },
                )
            })
            .collect();
        let faces = vec![
            vec![1, 3, 7, 5], // +X
            vec![0, 4, 6, 2], // -X
            vec![2, 6, 7, 3], // +Y
            vec![0, 1, 5, 4], // -Y
            vec![4, 5, 7, 6], // +Z
            vec![0, 2, 3, 1], // -Z
        ];
        PolyMesh { verts, faces }
    }

    /// Wedge following Roblox's WedgePart convention: the high side is at +Z.
    pub fn wedge() -> PolyMesh {
        let verts = vec![
            Vec3::new(-0.5, -0.5, -0.5),
            Vec3::new(0.5, -0.5, -0.5),
            Vec3::new(-0.5, -0.5, 0.5),
            Vec3::new(0.5, -0.5, 0.5),
            Vec3::new(-0.5, 0.5, 0.5),
            Vec3::new(0.5, 0.5, 0.5),
        ];
        let faces = vec![
            vec![0, 1, 3, 2], // base
            vec![2, 3, 5, 4], // back
            vec![0, 4, 5, 1], // slope
            vec![0, 2, 4],    // side -X
            vec![1, 5, 3],    // side +X
        ];
        PolyMesh { verts, faces }
    }

    pub fn edges(&self) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for f in &self.faces {
            for i in 0..f.len() {
                let (a, b) = (f[i], f[(i + 1) % f.len()]);
                let e = if a < b { (a, b) } else { (b, a) };
                if seen.insert(e) {
                    out.push(e);
                }
            }
        }
        out
    }

    /// Face normal (Newell's method) with vertices scaled by `size`.
    pub fn face_normal(&self, face: usize, size: Vec3) -> Vec3 {
        let f = &self.faces[face];
        let mut n = Vec3::ZERO;
        for i in 0..f.len() {
            let a = self.verts[f[i] as usize] * size;
            let b = self.verts[f[(i + 1) % f.len()] as usize] * size;
            n += Vec3::new(
                (a.y - b.y) * (a.z + b.z),
                (a.z - b.z) * (a.x + b.x),
                (a.x - b.x) * (a.y + b.y),
            );
        }
        n.normalize_or_zero()
    }

    /// The faces, with the ones that are not convex split into triangles.
    pub fn convex_faces(&self, size: Vec3) -> Vec<Vec<u32>> {
        let mut out = Vec::with_capacity(self.faces.len());
        for f in &self.faces {
            if is_convex(f, |i| self.verts[i as usize] * size) {
                out.push(f.clone());
            } else {
                split_face(f, |i| self.verts[i as usize] * size, |a, b, c| out.push(vec![a, b, c]));
            }
        }
        out
    }

    /// Compares with another mesh of the same topology within a tolerance.
    pub fn approx_eq(&self, other: &PolyMesh, eps: f32) -> bool {
        self.faces == other.faces
            && self.verts.len() == other.verts.len()
            && self
                .verts
                .iter()
                .zip(&other.verts)
                .all(|(a, b)| (*a - *b).abs().max_element() < eps)
    }
}

thread_local! {
    static BLOCK: Rc<PolyMesh> = Rc::new(PolyMesh::block());
    static WEDGE: Rc<PolyMesh> = Rc::new(PolyMesh::wedge());
}

pub fn block_mesh() -> Rc<PolyMesh> {
    BLOCK.with(|m| m.clone())
}

pub fn wedge_mesh() -> Rc<PolyMesh> {
    WEDGE.with(|m| m.clone())
}

fn newell(f: &[u32], at: &impl Fn(u32) -> Vec3) -> Vec3 {
    let mut n = Vec3::ZERO;
    for i in 0..f.len() {
        let (a, b) = (at(f[i]), at(f[(i + 1) % f.len()]));
        n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
    }
    n
}

/// No corner of the face bends inwards.
pub fn is_convex(f: &[u32], at: impl Fn(u32) -> Vec3) -> bool {
    let n = f.len();
    if n < 4 {
        return true;
    }
    let nor = newell(f, &at).normalize_or_zero();
    (0..n).all(|i| {
        let (a, b, c) = (at(f[i]), at(f[(i + 1) % n]), at(f[(i + 2) % n]));
        (b - a).normalize_or_zero().cross((c - b).normalize_or_zero()).dot(nor) > -1e-3
    })
}

/// Splits a face into triangles. A fan is enough for the convex ones; the
/// others lose one ear at a time.
pub fn split_face(f: &[u32], at: impl Fn(u32) -> Vec3, mut tri: impl FnMut(u32, u32, u32)) {
    if is_convex(f, &at) {
        for i in 1..f.len().saturating_sub(1) {
            tri(f[0], f[i], f[i + 1]);
        }
        return;
    }
    let nor = newell(f, &at).normalize_or_zero();
    let mut left = f.to_vec();
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|i| {
            let (ia, ib, ic) = (left[(i + n - 1) % n], left[*i], left[(i + 1) % n]);
            let (a, b, c) = (at(ia), at(ib), at(ic));
            if (b - a).cross(c - b).dot(nor) <= 1e-7 {
                return false;
            }
            // Nothing else of the face inside the triangle.
            left.iter().filter(|v| ![ia, ib, ic].contains(v)).all(|v| {
                let p = at(*v);
                let side = |u: Vec3, w: Vec3| (w - u).cross(p - u).dot(nor);
                !(side(a, b) >= -1e-7 && side(b, c) >= -1e-7 && side(c, a) >= -1e-7)
            })
        });
        // A face crossed over itself has no ears: any corner will do.
        let i = ear.unwrap_or(0);
        tri(left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
        left.remove(i);
    }
    if let [a, b, c] = left[..] {
        tri(a, b, c);
    }
}

/// Ray/triangle intersection (front faces only). Returns `t`.
pub fn ray_tri(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det < 1e-9 {
        return None;
    }
    let s = o - a;
    let u = s.dot(p);
    if u < 0.0 || u > det {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q);
    if v < 0.0 || u + v > det {
        return None;
    }
    let t = e2.dot(q) / det;
    (t > 1e-5).then_some(t)
}

/// Shapes that existed for a short while (prisms, cones, spheres). Projects
/// saved with them still open: each one becomes a plain mesh.
pub mod legacy {
    use super::PolyMesh;
    use glam::Vec3;
    use std::f32::consts::{FRAC_PI_2, PI, TAU};

    /// Regular polygon with `n` sides stretched to span -0.5..0.5 on X and Z,
    /// with a flat side facing +Z or -Z.
    fn unit_polygon(n: u8) -> Vec<(f32, f32)> {
        let n = n.clamp(3, 64) as usize;
        let start = FRAC_PI_2 + PI / n as f32;
        let pts: Vec<(f32, f32)> = (0..n).map(|k| (start + TAU * k as f32 / n as f32).sin_cos()).map(|(s, c)| (c, s)).collect();
        let (mut lo, mut hi) = ((f32::INFINITY, f32::INFINITY), (f32::NEG_INFINITY, f32::NEG_INFINITY));
        for p in &pts {
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
        pts.iter().map(|p| ((p.0 - lo.0) / (hi.0 - lo.0) - 0.5, (p.1 - lo.1) / (hi.1 - lo.1) - 0.5)).collect()
    }

    pub fn prism(n: u8) -> PolyMesh {
        let ring = unit_polygon(n);
        let n = ring.len() as u32;
        let mut verts: Vec<Vec3> = ring.iter().map(|p| Vec3::new(p.0, -0.5, p.1)).collect();
        verts.extend(ring.iter().map(|p| Vec3::new(p.0, 0.5, p.1)));
        let mut faces = vec![(0..n).collect::<Vec<u32>>(), (0..n).rev().map(|k| k + n).collect()];
        for a in 0..n {
            let b = (a + 1) % n;
            faces.push(vec![a, a + n, b + n, b]);
        }
        PolyMesh { verts, faces }
    }

    pub fn cone(n: u8) -> PolyMesh {
        let ring = unit_polygon(n);
        let n = ring.len() as u32;
        let mid = ring.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
        let mut verts: Vec<Vec3> = ring.iter().map(|p| Vec3::new(p.0, -0.5, p.1)).collect();
        verts.push(Vec3::new(mid.0 / n as f32, 0.5, mid.1 / n as f32));
        let mut faces = vec![(0..n).collect::<Vec<u32>>()];
        for a in 0..n {
            faces.push(vec![a, n, (a + 1) % n]);
        }
        PolyMesh { verts, faces }
    }

    pub fn sphere() -> PolyMesh {
        const SEG: u32 = 16;
        const RINGS: u32 = 8;
        let mut verts = vec![Vec3::new(0.0, -0.5, 0.0)];
        for i in 1..RINGS {
            let lat = -FRAC_PI_2 + PI * i as f32 / RINGS as f32;
            let (y, r) = (0.5 * lat.sin(), 0.5 * lat.cos());
            for j in 0..SEG {
                let a = TAU * j as f32 / SEG as f32;
                verts.push(Vec3::new(r * a.cos(), y, r * a.sin()));
            }
        }
        verts.push(Vec3::new(0.0, 0.5, 0.0));
        let top = verts.len() as u32 - 1;
        let at = |ring: u32, j: u32| 1 + (ring - 1) * SEG + j % SEG;
        let mut faces = Vec::new();
        for j in 0..SEG {
            faces.push(vec![0, at(1, j), at(1, j + 1)]);
            for i in 1..RINGS - 1 {
                faces.push(vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
            faces.push(vec![top, at(RINGS - 1, j + 1), at(RINGS - 1, j)]);
        }
        PolyMesh { verts, faces }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_that_bends_inwards_is_split_into_ears() {
        // An L, five units of area.
        let v = [(0.0, 0.0), (3.0, 0.0), (3.0, 1.0), (1.0, 1.0), (1.0, 3.0), (0.0, 3.0)].map(|(x, z)| Vec3::new(x, 0.0, -z));
        let f = [0u32, 1, 2, 3, 4, 5];
        assert!(!is_convex(&f, |i| v[i as usize]));
        let (mut area, mut n) = (0.0, 0);
        split_face(&f, |i| v[i as usize], |a, b, c| {
            let x = (v[b as usize] - v[a as usize]).cross(v[c as usize] - v[a as usize]) * 0.5;
            assert!(x.y > 0.0, "turned over");
            area += x.y;
            n += 1;
        });
        assert!((area - 5.0f32).abs() < 1e-4 && n == 4);
    }

    /// A project saved while cylinders, cones and spheres existed must still
    /// open, with faces that point outwards (or the part renders inside out).
    #[test]
    fn removed_shapes_still_load_as_meshes() {
        for m in [legacy::prism(3), legacy::prism(6), legacy::prism(32), legacy::cone(4), legacy::cone(32), legacy::sphere()] {
            for (i, f) in m.faces.iter().enumerate() {
                let mid = f.iter().map(|v| m.verts[*v as usize]).sum::<Vec3>() / f.len() as f32;
                let n = m.face_normal(i, Vec3::ONE);
                assert!(n.dot(mid) > 0.01, "face {i} points inwards: normal {n}, center {mid}");
            }
            let lo = m.verts.iter().fold(Vec3::splat(9.0), |a, v| a.min(*v));
            let hi = m.verts.iter().fold(Vec3::splat(-9.0), |a, v| a.max(*v));
            assert!((lo + Vec3::splat(0.5)).abs().max_element() < 1e-5 && (hi - Vec3::splat(0.5)).abs().max_element() < 1e-5);
        }
        for (text, mesh) in [("\"Block\"", false), ("\"Wedge\"", false), ("{\"Prism\":4}", false), ("{\"Prism\":32}", true), ("{\"Cone\":4}", true), ("\"Sphere\"", true)] {
            let shape: crate::scene::Shape = serde_json::from_str(text).unwrap();
            assert_eq!(matches!(shape, crate::scene::Shape::Mesh(_)), mesh, "{text}");
        }
    }
}
