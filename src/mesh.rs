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
        for f in &self.faces {
            for i in 0..f.len() {
                let (a, b) = (f[i], f[(i + 1) % f.len()]);
                let e = if a < b { (a, b) } else { (b, a) };
                if !out.contains(&e) {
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

/// Fewest and most sides a prism or cone can have.
pub const MIN_SIDES: u8 = 3;
pub const MAX_SIDES: u8 = 64;
/// From this many sides on, a prism reads as a cylinder (and a cone as a cone).
pub const ROUND_SIDES: u8 = 16;

/// Regular polygon with `n` sides on the XZ plane, before it is stretched to
/// fill the unit square. The first side is flat against +Z or -Z, so 4 sides
/// give an axis-aligned square and 6 sides a hexagon with flat fronts.
fn polygon(n: u8) -> Vec<(f32, f32)> {
    let n = n.clamp(MIN_SIDES, MAX_SIDES) as usize;
    let start = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI / n as f32;
    (0..n)
        .map(|k| {
            let a = start + std::f32::consts::TAU * k as f32 / n as f32;
            (a.cos(), a.sin())
        })
        .collect()
}

fn extent(pts: &[(f32, f32)]) -> ((f32, f32), (f32, f32)) {
    let (mut lo, mut hi) = ((f32::INFINITY, f32::INFINITY), (f32::NEG_INFINITY, f32::NEG_INFINITY));
    for p in pts {
        lo = (lo.0.min(p.0), lo.1.min(p.1));
        hi = (hi.0.max(p.0), hi.1.max(p.1));
    }
    (lo, hi)
}

/// Depth divided by width of the box around a regular polygon: the size ratio
/// a part needs for its base to be regular (1 for a square, 0.866 for a hexagon).
pub fn regular_aspect(n: u8) -> f32 {
    let (lo, hi) = extent(&polygon(n));
    (hi.1 - lo.1) / (hi.0 - lo.0)
}

/// Width of the box around a regular polygon whose corners are 1 away from
/// the center (2 for a hexagon, less when a flat side faces left and right).
pub fn regular_width(n: u8) -> f32 {
    let (lo, hi) = extent(&polygon(n));
    hi.0 - lo.0
}

/// The polygon stretched to span exactly -0.5..0.5 on both axes, so the
/// part's `size` is its real bounding box.
fn unit_polygon(n: u8) -> Vec<(f32, f32)> {
    let pts = polygon(n);
    let (lo, hi) = extent(&pts);
    pts.iter().map(|p| ((p.0 - lo.0) / (hi.0 - lo.0) - 0.5, (p.1 - lo.1) / (hi.1 - lo.1) - 0.5)).collect()
}

impl PolyMesh {
    /// Upright prism with an `n`-sided base: 3 = triangle, 6 = hexagon, many = cylinder.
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

    /// Cone with an `n`-sided base: 4 = pyramid, many = round cone.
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

    /// Sphere made of latitude rings (16 segments around, 8 rings).
    pub fn sphere() -> PolyMesh {
        const SEG: u32 = 16;
        const RINGS: u32 = 8;
        let mut verts = vec![Vec3::new(0.0, -0.5, 0.0)];
        for i in 1..RINGS {
            let lat = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / RINGS as f32;
            let (y, r) = (0.5 * lat.sin(), 0.5 * lat.cos());
            for j in 0..SEG {
                let a = std::f32::consts::TAU * j as f32 / SEG as f32;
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

thread_local! {
    static BLOCK: Rc<PolyMesh> = Rc::new(PolyMesh::block());
    static WEDGE: Rc<PolyMesh> = Rc::new(PolyMesh::wedge());
    static SPHERE: Rc<PolyMesh> = Rc::new(PolyMesh::sphere());
    /// Prisms and cones already built, by (is cone, sides).
    static SIDED: std::cell::RefCell<std::collections::HashMap<(bool, u8), Rc<PolyMesh>>> = Default::default();
}

pub fn prism_mesh(n: u8) -> Rc<PolyMesh> {
    let n = n.clamp(MIN_SIDES, MAX_SIDES);
    SIDED.with(|c| c.borrow_mut().entry((false, n)).or_insert_with(|| Rc::new(PolyMesh::prism(n))).clone())
}

pub fn cone_mesh(n: u8) -> Rc<PolyMesh> {
    let n = n.clamp(MIN_SIDES, MAX_SIDES);
    SIDED.with(|c| c.borrow_mut().entry((true, n)).or_insert_with(|| Rc::new(PolyMesh::cone(n))).clone())
}

pub fn sphere_mesh() -> Rc<PolyMesh> {
    SPHERE.with(|m| m.clone())
}

pub fn block_mesh() -> Rc<PolyMesh> {
    BLOCK.with(|m| m.clone())
}

pub fn wedge_mesh() -> Rc<PolyMesh> {
    WEDGE.with(|m| m.clone())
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every face must point away from the center, or the part renders inside out.
    fn outward(m: &PolyMesh) {
        for (i, f) in m.faces.iter().enumerate() {
            let mid = f.iter().map(|v| m.verts[*v as usize]).sum::<Vec3>() / f.len() as f32;
            let n = m.face_normal(i, Vec3::ONE);
            assert!(n.dot(mid) > 0.01, "face {i} points inwards: normal {n}, center {mid}");
        }
    }

    #[test]
    fn solids_fill_the_unit_box_and_face_outwards() {
        for n in [3, 4, 5, 6, 8, 32, 64] {
            for m in [PolyMesh::prism(n), PolyMesh::cone(n)] {
                outward(&m);
                let lo = m.verts.iter().fold(Vec3::splat(9.0), |a, v| a.min(*v));
                let hi = m.verts.iter().fold(Vec3::splat(-9.0), |a, v| a.max(*v));
                assert!((lo + Vec3::splat(0.5)).abs().max_element() < 1e-5, "{n} sides: min {lo}");
                assert!((hi - Vec3::splat(0.5)).abs().max_element() < 1e-5, "{n} sides: max {hi}");
            }
        }
        outward(&PolyMesh::sphere());
        // Four sides are exactly the block's footprint.
        assert!((regular_aspect(4) - 1.0).abs() < 1e-5);
        assert!((regular_aspect(6) - 0.866).abs() < 1e-3);
    }
}
