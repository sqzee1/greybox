//! Malha poligonal simples usada pelas peças. Os vértices ficam normalizados
//! em -0.5..0.5 e são escalados pelo `size` da peça.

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

    /// Rampa no padrão do WedgePart do Roblox: lado alto em +Z.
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
            vec![2, 3, 5, 4], // fundo
            vec![0, 4, 5, 1], // rampa
            vec![0, 2, 4],    // lado -X
            vec![1, 5, 3],    // lado +X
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

    /// Normal da face (método de Newell) com os vértices escalados por `size`.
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

    /// Compara com outra malha de mesma topologia dentro de uma tolerância.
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

/// Interseção raio x triângulo (apenas faces de frente). Retorna `t`.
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
