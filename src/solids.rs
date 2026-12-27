//! Meshes the graphics card keeps a single copy of, however many parts are
//! made of them: blocks, ramps and heavy models. Each of those parts is only a
//! line in a list (where it is, its size, its color), so moving one never
//! sends its triangles again.

use crate::mesh::{self, PolyMesh};
use crate::paint::Gradient;
use crate::render;
use crate::scene::{Part, Shape};
use glam::{Affine3A, Vec3};
use std::collections::HashMap;
use std::rc::Rc;

/// Corner of a shared mesh, in the space of its unit box.
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Corner {
    pub pos: [f32; 3],
    pub nrm: [i8; 4],
    pub uv: [f32; 2],
    /// Only for meshes with a gradient.
    pub color: [u8; 4],
}

/// The triangles of a shared mesh.
pub struct Solid {
    pub verts: Vec<Corner>,
    pub idx: Vec<u32>,
}

/// A part made of a shared mesh.
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Inst {
    /// From the unit box to the world, by rows.
    pub place: [[f32; 4]; 3],
    pub size: [f32; 3],
    /// See `render::HAS_UV` and the others, over 16.
    pub kind: f32,
    /// Where the pattern of the grid starts on it.
    pub grid: [f32; 3],
    /// 1: the colors are the ones of the mesh.
    pub own: f32,
    pub color: [u8; 4],
    /// Turn and scale of its texture or, without one, tiles per stud and turn.
    pub uv: [f32; 2],
}

/// Parts to draw, the ones with the same material and mesh together.
#[derive(Default)]
pub struct Insts {
    pub list: Vec<Inst>,
    pub runs: Vec<Run>,
    loose: Vec<(Option<u32>, u32, Inst)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Run {
    pub mat: Option<u32>,
    pub solid: u32,
    pub from: u32,
    pub n: u32,
}

impl Insts {
    pub fn push(&mut self, mat: Option<u32>, solid: u32, inst: Inst) {
        self.loose.push((mat, solid, inst));
    }

    /// Puts together the ones that are drawn together.
    pub fn sort(&mut self) {
        self.loose.sort_by_key(|(m, s, _)| (*m, *s));
        for (mat, solid, inst) in self.loose.drain(..) {
            match self.runs.last_mut() {
                Some(r) if (r.mat, r.solid) == (mat, solid) => r.n += 1,
                _ => self.runs.push(Run { mat, solid, from: self.list.len() as u32, n: 1 }),
            }
            self.list.push(inst);
        }
    }
}

/// From this many faces on, a mesh is worth a copy of its own...
const HEAVY: usize = 150;
/// ...and also when it is in this many places.
const MANY: usize = 12;
/// Lists made without using a mesh before its copy is thrown away.
const PATIENCE: u32 = 240;

struct Known {
    id: u32,
    // Holding them keeps the addresses in the key from being used again.
    _mesh: Rc<PolyMesh>,
    _grad: Option<Rc<Gradient>>,
    tris: usize,
    seen: u32,
}

/// Which meshes the graphics card has.
#[derive(Default)]
pub struct Solids {
    known: HashMap<(usize, usize), Known>,
    next: u32,
    turn: u32,
    /// To send to the graphics card, and to throw away there.
    pub fresh: Vec<(u32, Solid)>,
    pub gone: Vec<u32>,
}

impl Solids {
    /// The shared mesh of a part and its triangles, if it is to have one.
    /// `grad`: show the gradient of the part.
    pub fn of(&mut self, p: &Part, grad: bool) -> Option<(u32, usize)> {
        let grad = p.grad.as_ref().filter(|_| grad);
        let mesh = match &p.shape {
            // The faces of these are cut where the colors change.
            _ if grad.is_some() && p.shape.mesh().skin.is_none() => return None,
            Shape::Block => mesh::block_mesh(),
            Shape::Wedge => mesh::wedge_mesh(),
            Shape::Mesh(m) if m.faces.len() >= HEAVY || Rc::strong_count(m) >= MANY => m.clone(),
            Shape::Mesh(_) => return None,
        };
        let key = (Rc::as_ptr(&mesh) as usize, grad.map_or(0, |g| Rc::as_ptr(g) as usize));
        let turn = self.turn;
        if let Some(k) = self.known.get_mut(&key) {
            k.seen = turn;
            return Some((k.id, k.tris));
        }
        let solid = Solid::new(&mesh, grad.map(|g| &**g));
        let (id, tris) = (self.next, solid.idx.len() / 3);
        self.next += 1;
        self.fresh.push((id, solid));
        self.known.insert(key, Known { id, _mesh: mesh, _grad: grad.cloned(), tris, seen: turn });
        Some((id, tris))
    }

    /// After every part was listed again: forgets the meshes nobody uses. Not
    /// at once, since undoing often brings one back.
    pub fn sweep(&mut self) {
        let (turn, gone) = (self.turn, &mut self.gone);
        self.known.retain(|_, k| {
            let keep = turn - k.seen <= PATIENCE;
            if !keep {
                gone.push(k.id);
            }
            keep
        });
        self.turn += 1;
    }
}

impl Solid {
    pub fn new(m: &PolyMesh, grad: Option<&Gradient>) -> Solid {
        let corners: usize = m.faces.iter().map(Vec::len).sum();
        let (uvs, nrms) = m.skin.as_ref().map_or((&[][..], &[][..]), |s| (&s.uv[..], &s.nrm[..]));
        let (uvs, nrms) = (Some(uvs).filter(|u| u.len() == corners), Some(nrms).filter(|n| n.len() == corners));
        let mut s = Solid { verts: Vec::with_capacity(m.verts.len()), idx: Vec::with_capacity(corners * 3 / 2) };
        // The corners already made at each point of the mesh, one after the other.
        const NONE: u32 = u32::MAX;
        let mut first = vec![NONE; m.verts.len()];
        let mut next: Vec<u32> = Vec::with_capacity(m.verts.len());
        let mut at = 0;
        let mut ring: Vec<u32> = Vec::new();
        for f in &m.faces {
            ring.clear();
            for (i, vi) in f.iter().enumerate() {
                let v = m.verts[*vi as usize];
                let n = nrms.map_or([0; 3], |n| n[at + i]);
                let c = Corner {
                    pos: v.to_array(),
                    nrm: [n[0], n[1], n[2], 0],
                    uv: uvs.map_or([0.0; 2], |u| u[at + i]),
                    color: grad.map_or([0; 4], |g| {
                        let [r, g, b] = g.at(v[g.axis()] + 0.5);
                        [r, g, b, 255]
                    }),
                };
                let mut k = first[*vi as usize];
                while k != NONE && s.verts[k as usize] != c {
                    k = next[k as usize];
                }
                if k == NONE {
                    k = s.verts.len() as u32;
                    s.verts.push(c);
                    next.push(std::mem::replace(&mut first[*vi as usize], k));
                }
                ring.push(k);
            }
            match ring[..] {
                [a, b, c] => s.idx.extend([a, b, c]),
                _ => {
                    let (verts, idx) = (&s.verts, &mut s.idx);
                    mesh::split_face(&ring, |i| Vec3::from(verts[i as usize].pos), |a, b, c| idx.extend([a, b, c]));
                }
            }
            at += f.len();
        }
        if m.open() {
            // Seen from behind as well.
            let back: Vec<u32> = s.idx.chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).collect();
            s.idx.extend(back);
        }
        s
    }
}

impl Inst {
    /// `xf` moves the part from where it is, while it is being animated.
    pub fn new(p: &Part, xf: Option<Affine3A>, color: [u8; 4], own: bool, kind: i8, uv: [f32; 2]) -> Inst {
        let m = Affine3A::from_scale_rotation_translation(p.size, p.rot, p.pos);
        let m = xf.map_or(m, |x| x * m);
        let (r, t) = (m.matrix3, m.translation);
        Inst {
            place: std::array::from_fn(|i| [r.x_axis[i], r.y_axis[i], r.z_axis[i], t[i]]),
            size: p.size.to_array(),
            kind: (kind as i32 / render::HAS_UV as i32) as f32,
            grid: (p.rot.inverse() * p.pos).to_array(),
            own: if own { 1.0 } else { 0.0 },
            color,
            uv,
        }
    }

    /// Is any of it inside what `vp` shows?
    pub fn seen(&self, vp: &glam::Mat4) -> bool {
        let rows = self.place;
        let mut out = [0; 6];
        for i in 0..8 {
            let c = [1, 2, 4].map(|b| if i & b != 0 { 0.5 } else { -0.5 });
            let w = rows.map(|r| r[0] * c[0] + r[1] * c[1] + r[2] * c[2] + r[3]);
            let p = *vp * Vec3::from(w).extend(1.0);
            for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                out[k * 2] += (v < -p.w) as u32;
                out[k * 2 + 1] += (v > p.w) as u32;
            }
        }
        !out.contains(&8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Mat4, Quat};

    fn at(i: &Inst, v: Vec3) -> Vec3 {
        Vec3::from(i.place.map(|r| r[0] * v.x + r[1] * v.y + r[2] * v.z + r[3]))
    }

    #[test]
    fn instances_land_where_the_part_is() {
        let mut p = Part::block(Vec3::new(3.0, -2.0, 7.0), Vec3::new(2.0, 5.0, 1.0), [1, 2, 3]);
        p.rot = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.3);
        let i = Inst::new(&p, None, [0; 4], false, render::TINTED, [0.0; 2]);
        assert_eq!(i.kind, 4.0);
        for (v, w) in p.shape.mesh().verts.iter().zip(p.world_verts()) {
            assert!(at(&i, *v).distance(w) < 1e-4);
        }
        let up = Affine3A::from_translation(Vec3::Y * 4.0);
        let j = Inst::new(&p, Some(up), [0; 4], false, 0, [0.0; 2]);
        assert!(at(&j, Vec3::ZERO).distance(p.pos + Vec3::Y * 4.0) < 1e-4);
    }

    #[test]
    fn one_copy_for_each_mesh() {
        let mut s = Solids::default();
        let p = Part::block(Vec3::ZERO, Vec3::ONE, [0; 3]);
        let mut w = p.clone();
        w.shape = Shape::Wedge;
        let a = s.of(&p, true).unwrap();
        assert_eq!((s.of(&p, true).unwrap(), a.1), (a, 12));
        assert_ne!(s.of(&w, true).unwrap().0, a.0);
        assert_eq!(s.fresh.len(), 2);
        // A block is a closed box: each corner is there once.
        assert_eq!(s.fresh[0].1.verts.len(), 8);
        // Only what is no longer used goes away.
        for _ in 0..PATIENCE + 2 {
            s.of(&p, true);
            s.sweep();
        }
        assert_eq!(s.gone, vec![1]);
    }

    #[test]
    fn lists_are_put_together() {
        let p = Part::block(Vec3::ZERO, Vec3::ONE, [0; 3]);
        let i = Inst::new(&p, None, [0; 4], false, 0, [0.0; 2]);
        let mut l = Insts::default();
        for (m, s) in [(None, 1), (Some(3), 0), (None, 0), (Some(3), 0), (None, 1)] {
            l.push(m, s, i);
        }
        l.sort();
        let runs: Vec<_> = l.runs.iter().map(|r| (r.mat, r.solid, r.from, r.n)).collect();
        assert_eq!(runs, [(None, 0, 0, 1), (None, 1, 1, 2), (Some(3), 0, 3, 2)]);
        assert_eq!(l.list.len(), 5);
    }

    #[test]
    fn out_of_sight() {
        let vp = Mat4::perspective_rh_gl(1.0, 1.0, 0.1, 100.0);
        let see = |p: Vec3| Inst::new(&Part::block(p, Vec3::ONE, [0; 3]), None, [0; 4], false, 0, [0.0; 2]).seen(&vp);
        assert!(see(Vec3::new(0.0, 0.0, -5.0)) && see(Vec3::new(0.0, 0.0, -0.3)));
        assert!(!see(Vec3::new(0.0, 0.0, 5.0)) && !see(Vec3::new(20.0, 0.0, -5.0)));
    }
}
