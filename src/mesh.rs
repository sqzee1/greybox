//! Simple polygon mesh used by parts. Vertices are normalized to
//! -0.5..0.5 and scaled by the part's `size`.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PolyMesh {
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
    /// What an imported model brings along (see `Skin`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<Rc<Skin>>,
}

/// Texture coordinates and smooth shading of an imported model: one value for
/// each corner of each face, in the order of the faces.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uv: Vec<[f32; 2]>,
    /// Normals, in the space of the unit box, from -127 to 127.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nrm: Vec<[i8; 3]>,
    #[serde(skip)]
    pub quick: Quick,
}

/// What is worked out once from an imported mesh, which may be a heavy one,
/// and kept with it: the edges that show and a tree of boxes to aim at.
#[derive(Default)]
pub struct Quick(std::cell::OnceCell<QuickMesh>);

pub struct QuickMesh {
    lines: Vec<(u32, u32)>,
    /// It has edges with a single face, so both sides of them can be seen.
    open: bool,
    /// Corners and the face each triangle is of, in the order of the tree.
    tris: Vec<([u32; 3], u32)>,
    /// Box, and either the two nodes below or the triangles in it.
    nodes: Vec<(Vec3, Vec3, u32, u32)>,
}

// Only a shortcut: it never makes two meshes different.
impl Clone for Quick {
    fn clone(&self) -> Quick {
        Quick::default()
    }
}

impl PartialEq for Quick {
    fn eq(&self, _: &Quick) -> bool {
        true
    }
}

impl std::fmt::Debug for Quick {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Quick")
    }
}

const LEAF: u32 = 1 << 31;

impl QuickMesh {
    fn new(m: &PolyMesh) -> QuickMesh {
        let at = |i: u32| m.verts[i as usize];
        let mut tris: Vec<([u32; 3], u32)> = Vec::with_capacity(m.faces.len() * 2);
        // Edges between faces that turn, or with a single face.
        let mut sides: std::collections::HashMap<(u32, u32), (Vec3, bool, bool)> = std::collections::HashMap::with_capacity(m.faces.len() * 2);
        for (k, f) in m.faces.iter().enumerate() {
            split_face(f, at, |a, b, c| tris.push(([a, b, c], k as u32)));
            let n = m.face_normal(k, Vec3::ONE);
            for i in 0..f.len() {
                let (a, b) = (f[i], f[(i + 1) % f.len()]);
                sides.entry((a.min(b), a.max(b))).and_modify(|e| (e.1, e.2) = (e.0.dot(n) < 0.86, false)).or_insert((n, true, true));
            }
        }
        let open = sides.values().any(|e| e.2);
        let mut lines: Vec<(u32, u32)> = sides.into_iter().filter(|(_, e)| e.1).map(|(e, _)| e).collect();
        lines.sort_unstable();
        let mut q = QuickMesh { lines, open, tris, nodes: Vec::new() };
        if !q.tris.is_empty() {
            q.nodes.push((Vec3::ZERO, Vec3::ZERO, 0, 0));
            let mut todo = vec![(0usize, 0usize, q.tris.len())];
            while let Some((node, from, to)) = todo.pop() {
                let part = &mut q.tris[from..to];
                let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
                part.iter().flat_map(|t| t.0).for_each(|i| (lo, hi) = (lo.min(at(i)), hi.max(at(i))));
                if to - from <= 6 {
                    q.nodes[node] = (lo, hi, from as u32 | LEAF, to as u32);
                    continue;
                }
                let d = hi - lo;
                let axis = if d.x >= d.y && d.x >= d.z { 0 } else if d.y >= d.z { 1 } else { 2 };
                let mid = part.len() / 2;
                let key = |t: &([u32; 3], u32)| t.0.iter().map(|i| at(*i)[axis]).sum::<f32>();
                part.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
                let kids = q.nodes.len();
                q.nodes.extend([(Vec3::ZERO, Vec3::ZERO, 0, 0); 2]);
                q.nodes[node] = (lo, hi, kids as u32, kids as u32 + 1);
                todo.push((kids, from, from + mid));
                todo.push((kids + 1, from + mid, to));
            }
        }
        q
    }

    fn hit(&self, m: &PolyMesh, o: Vec3, d: Vec3) -> Option<(f32, usize)> {
        let inv = 1.0 / d;
        // Larger numbers, so the smallest triangles are not taken for nothing.
        const K: f32 = 1000.0;
        let (ko, kd) = (o * K, d * K);
        let mut best: Option<(f32, usize)> = None;
        let mut todo = vec![0u32];
        while let Some(k) = todo.pop() {
            let Some((lo, hi, a, b)) = self.nodes.get(k as usize).copied() else { continue };
            // A little larger, for the flat ones.
            let (t1, t2) = ((lo - 1e-5 - o) * inv, (hi + 1e-5 - o) * inv);
            let (near, far) = (t1.min(t2).max_element(), t1.max(t2).min_element());
            if near > far || far < 0.0 || best.is_some_and(|b| near > b.0) {
                continue;
            }
            if a & LEAF == 0 {
                todo.extend([a, b]);
                continue;
            }
            for (t, face) in &self.tris[(a & !LEAF) as usize..b as usize] {
                let [x, y, z] = t.map(|i| m.verts[i as usize] * K);
                if let Some(t) = ray_tri(ko, kd, x, y, z).or_else(|| if self.open { ray_tri(ko, kd, x, z, y) } else { None }) {
                    if best.map_or(true, |b| t < b.0) {
                        best = Some((t, *face as usize));
                    }
                }
            }
        }
        best
    }
}

impl Skin {
    /// The one of the mesh flipped along X, whose faces are written backwards.
    pub fn mirrored(&self, faces: &[Vec<u32>]) -> Skin {
        fn back<T: Copy>(v: &[T], faces: &[Vec<u32>]) -> Vec<T> {
            let mut at = 0;
            let mut out = Vec::with_capacity(v.len());
            for f in faces {
                if let Some(c) = v.get(at..at + f.len()) {
                    out.extend(c.iter().rev());
                }
                at += f.len();
            }
            out
        }
        Skin { uv: back(&self.uv, faces), nrm: back(&self.nrm, faces).into_iter().map(|[x, y, z]| [-x, y, z]).collect(), quick: Quick::default() }
    }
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
        PolyMesh { verts, faces, skin: None }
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
        PolyMesh { verts, faces, skin: None }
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

    fn quick(&self) -> Option<&QuickMesh> {
        self.skin.as_ref().map(|s| s.quick.0.get_or_init(|| QuickMesh::new(self)))
    }

    /// The edges to draw: all of them, or the ones that give an imported
    /// model its shape.
    pub fn outline(&self) -> std::borrow::Cow<'_, [(u32, u32)]> {
        use std::borrow::Cow;
        if let Some(q) = self.quick() {
            return Cow::Borrowed(&q.lines);
        }
        // Nearly every part is one of these two.
        let known = EDGES.with(|e| e.iter().find(|(m, _)| std::ptr::eq(&**m, self)).map(|e| e.1));
        known.map_or_else(|| Cow::Owned(self.edges()), Cow::Borrowed)
    }

    /// An imported mesh that is not closed: leaves, flags, a single plane.
    pub fn open(&self) -> bool {
        self.quick().is_some_and(|q| q.open)
    }

    /// The face hit by a ray in the space of the mesh, when there is a quick
    /// way to know (`None` when there is not).
    pub fn quick_hit(&self, o: Vec3, d: Vec3) -> Option<Option<(f32, usize)>> {
        self.quick().map(|q| q.hit(self, o, d))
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

/// How the meshes go in a file. The ones of imported models are packed, and a
/// mesh that several parts share is written once.
pub mod shared {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Seen {
        out: HashMap<*const PolyMesh, u32>,
        back: HashMap<u32, Rc<PolyMesh>>,
    }

    thread_local! {
        static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) };
    }

    /// Everything written or read inside of `f` is a single file.
    pub fn file<R>(f: impl FnOnce() -> R) -> R {
        SEEN.with(|s| *s.borrow_mut() = Some(Seen::default()));
        let r = f();
        SEEN.with(|s| *s.borrow_mut() = None);
        r
    }

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Same { same: u32 },
        Pack { pack: String, #[serde(default)] id: u32 },
        Plain(PolyMesh),
    }

    pub fn serialize<S: serde::Serializer>(m: &Rc<PolyMesh>, s: S) -> Result<S::Ok, S::Error> {
        if m.skin.is_none() {
            return m.serialize(s);
        }
        let before = SEEN.with(|seen| {
            let mut seen = seen.borrow_mut();
            let Some(seen) = seen.as_mut() else { return Err(0) };
            let next = seen.out.len() as u32 + 1;
            match seen.out.entry(Rc::as_ptr(m)) {
                std::collections::hash_map::Entry::Occupied(e) => Ok(*e.get()),
                std::collections::hash_map::Entry::Vacant(e) => Err(*e.insert(next)),
            }
        });
        match before {
            Ok(same) => Saved::Same { same }.serialize(s),
            Err(id) => Saved::Pack { pack: pack(m), id }.serialize(s),
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Rc<PolyMesh>, D::Error> {
        use serde::de::Error;
        match Saved::deserialize(d)? {
            Saved::Plain(m) => Ok(Rc::new(m)),
            Saved::Pack { pack, id } => {
                let m = Rc::new(unpack(&pack).ok_or_else(|| D::Error::custom("damaged mesh"))?);
                SEEN.with(|s| s.borrow_mut().as_mut().map(|s| s.back.insert(id, m.clone())));
                Ok(m)
            }
            Saved::Same { same } => SEEN.with(|s| s.borrow().as_ref().and_then(|s| s.back.get(&same).cloned())).ok_or_else(|| D::Error::custom("a mesh is missing")),
        }
    }

    fn pack(m: &PolyMesh) -> String {
        let none = Skin::default();
        let skin = m.skin.as_deref().unwrap_or(&none);
        let corners: usize = m.faces.iter().map(|f| f.len()).sum();
        let mut b: Vec<u8> = Vec::with_capacity(16 + m.verts.len() * 12 + corners * 16);
        for n in [m.verts.len(), m.faces.len(), corners, (skin.uv.len() == corners) as usize | ((skin.nrm.len() == corners) as usize) << 1] {
            b.extend((n as u32).to_le_bytes());
        }
        m.verts.iter().flat_map(|v| v.to_array()).for_each(|v| b.extend(v.to_le_bytes()));
        m.faces.iter().for_each(|f| b.extend((f.len() as u16).to_le_bytes()));
        m.faces.iter().flatten().for_each(|i| b.extend(i.to_le_bytes()));
        if skin.uv.len() == corners {
            skin.uv.iter().flatten().for_each(|v| b.extend(v.to_le_bytes()));
        }
        if skin.nrm.len() == corners {
            skin.nrm.iter().flatten().for_each(|v| b.push(*v as u8));
        }
        crate::materials::to_base64(&miniz_oxide::deflate::compress_to_vec_zlib(&b, 4))
    }

    /// The file may come from anywhere: nothing in it is taken for granted.
    fn unpack(text: &str) -> Option<PolyMesh> {
        let b = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&crate::materials::from_base64(text)?, 1 << 30).ok()?;
        let mut rest = &b[..];
        fn take<'a>(rest: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
            let (a, b) = rest.split_at_checked(n)?;
            *rest = b;
            Some(a)
        }
        let word = |c: &[u8]| u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        let head: Vec<usize> = take(&mut rest, 16)?.chunks(4).map(|c| word(c) as usize).collect();
        let [nv, nf, corners, flags] = head[..] else { return None };
        let real = |c: &[u8]| f32::from_bits(word(c));
        let verts: Vec<Vec3> = take(&mut rest, nv.checked_mul(12)?)?.chunks(12).map(|c| Vec3::new(real(c), real(&c[4..]), real(&c[8..]))).collect();
        let lens: Vec<usize> = take(&mut rest, nf.checked_mul(2)?)?.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as usize).collect();
        let ids: Vec<u32> = take(&mut rest, corners.checked_mul(4)?)?.chunks(4).map(word).collect();
        if lens.iter().sum::<usize>() != corners || lens.iter().any(|n| *n < 3) || ids.iter().any(|i| *i as usize >= nv) {
            return None;
        }
        let mut at = 0;
        let faces = lens
            .iter()
            .map(|n| {
                at += n;
                ids[at - n..at].to_vec()
            })
            .collect();
        let uv = if flags & 1 != 0 { take(&mut rest, corners.checked_mul(8)?)?.chunks(8).map(|c| [real(c), real(&c[4..])]).collect() } else { Vec::new() };
        let nrm = if flags & 2 != 0 { take(&mut rest, corners.checked_mul(3)?)?.chunks(3).map(|c| [c[0] as i8, c[1] as i8, c[2] as i8]).collect() } else { Vec::new() };
        Some(PolyMesh { verts, faces, skin: Some(Rc::new(Skin { uv, nrm, quick: Quick::default() })) })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::scene::Shape;

        #[test]
        fn meshes_are_written_once() {
            let mut m = PolyMesh::block();
            m.skin = Some(Rc::new(Skin { uv: (0..24).map(|i| [i as f32, 0.5]).collect(), nrm: vec![[1, -2, 127]; 24], quick: Quick::default() }));
            let m = Rc::new(m);
            let list = vec![Shape::Mesh(m.clone()), Shape::Mesh(m.clone()), Shape::Block, Shape::Mesh(Rc::new(PolyMesh::wedge()))];
            let text = file(|| serde_json::to_string(&list).unwrap());
            assert!(text.matches("pack").count() == 1 && text.contains("\"same\":1"), "{text}");
            let back: Vec<Shape> = file(|| serde_json::from_str(&text).unwrap());
            let (Shape::Mesh(a), Shape::Mesh(b), Shape::Block, Shape::Mesh(c)) = (&back[0], &back[1], &back[2], &back[3]) else { panic!() };
            assert!(Rc::ptr_eq(a, b) && **a == *m && **c == PolyMesh::wedge());
            // By itself, as in a preset, each one goes whole.
            let alone = serde_json::to_string(&list).unwrap();
            assert_eq!(alone.matches("pack").count(), 2);
            assert!(serde_json::from_str::<Vec<Shape>>(&alone).is_ok());
            // A damaged file is an error, not a crash.
            assert!(serde_json::from_str::<Shape>("{\"Mesh\":{\"pack\":\"AAAA\"}}").is_err());
            assert!(serde_json::from_str::<Shape>("{\"Mesh\":{\"same\":7}}").is_err());
        }

        #[test]
        fn quick_way_hits_the_same() {
            let slow = crate::mesh::legacy::sphere();
            let mut quick = slow.clone();
            quick.skin = Some(Rc::new(Skin::default()));
            let part = |m: PolyMesh| crate::scene::Part { shape: Shape::Mesh(Rc::new(m)), ..crate::scene::Part::block(Vec3::new(1.0, 2.0, 3.0), Vec3::new(4.0, 6.0, 5.0), [0; 3]) };
            let (a, b) = (part(slow), part(quick));
            let mut hits = 0;
            for i in 0..400 {
                let o = Vec3::new(-9.0 + (i % 20) as f32 * 0.1, 1.0 + (i / 20) as f32 * 0.17, -8.0);
                let d = (Vec3::new(1.0 + (i % 7) as f32 * 0.3, 2.0, 3.0) - o).normalize();
                let (x, y) = (a.ray_face(o, d), b.ray_face(o, d));
                assert_eq!(x.is_some(), y.is_some());
                if let (Some(x), Some(y)) = (x, y) {
                    assert!((x.0 - y.0).abs() < 1e-3, "{x:?} {y:?}");
                    hits += 1;
                }
            }
            assert!(hits > 50);
        }
    }
}

thread_local! {
    static BLOCK: Rc<PolyMesh> = Rc::new(PolyMesh::block());
    static WEDGE: Rc<PolyMesh> = Rc::new(PolyMesh::wedge());
    static EDGES: [(Rc<PolyMesh>, &'static [(u32, u32)]); 2] = [block_mesh(), wedge_mesh()].map(|m| {
        let edges: &'static [_] = m.edges().leak();
        (m, edges)
    });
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
        PolyMesh { verts, faces, skin: None }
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
        PolyMesh { verts, faces, skin: None }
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
        PolyMesh { verts, faces, skin: None }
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
