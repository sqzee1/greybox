//! Mesh editing operations: extrude, inset, bevel, loop cut, bridge, knife,
//! dissolve and friends. Pure functions over a list of vertices (in studs) and
//! faces; every one of them returns a new mesh and leaves the old one alone.
//!
//! The set of tools and how each behaves follow Pentagon Builder by Deimox,
//! which in turn follows Blender.

use glam::{Mat3, Vec3};
use std::collections::{BTreeMap, HashMap, HashSet};

pub type Edge = (u32, u32);

/// No edit grows a mesh past this.
const MAX_VERTS: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct M {
    pub v: Vec<Vec3>,
    pub f: Vec<Vec<u32>>,
}

/// What an operation made: the mesh and what to leave selected.
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub m: M,
    pub verts: Vec<u32>,
    pub edges: Vec<Edge>,
    pub faces: Vec<usize>,
}

pub type Res = Result<Made, &'static str>;

pub fn key(a: u32, b: u32) -> Edge {
    (a.min(b), a.max(b))
}

/// Vertices of a face as (this, next) pairs.
fn sides(f: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    (0..f.len()).map(move |i| (f[i], f[(i + 1) % f.len()]))
}

impl M {
    /// Newell normal, with the area as its length (doubled).
    fn area_normal(&self, f: &[u32]) -> Vec3 {
        sides(f).fold(Vec3::ZERO, |n, (a, b)| {
            let (a, b) = (self.v[a as usize], self.v[b as usize]);
            n + Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y))
        })
    }

    pub fn normal(&self, f: &[u32]) -> Vec3 {
        self.area_normal(f).normalize_or_zero()
    }

    pub fn center(&self, idx: &[u32]) -> Vec3 {
        idx.iter().map(|i| self.v[*i as usize]).sum::<Vec3>() / idx.len().max(1) as f32
    }

    pub fn edges(&self) -> Vec<Edge> {
        let mut seen = HashSet::new();
        self.f.iter().flat_map(|f| sides(f)).map(|(a, b)| key(a, b)).filter(|e| seen.insert(*e)).collect()
    }

    pub fn edge_faces(&self) -> HashMap<Edge, Vec<usize>> {
        let mut out: HashMap<Edge, Vec<usize>> = HashMap::new();
        for (i, f) in self.f.iter().enumerate() {
            for (a, b) in sides(f) {
                out.entry(key(a, b)).or_default().push(i);
            }
        }
        out
    }

    fn add(&mut self, p: Vec3) -> u32 {
        self.v.push(p);
        self.v.len() as u32 - 1
    }

    fn face_out(&mut self, mut f: Vec<u32>, out: Vec3) -> usize {
        if self.area_normal(&f).dot(out) < 0.0 {
            f.reverse();
        }
        self.f.push(f);
        self.f.len() - 1
    }

    /// Volume enclosed (six times it): negative when the faces point inwards.
    fn volume6(&self) -> f32 {
        self.f
            .iter()
            .map(|f| (1..f.len().saturating_sub(1)).map(|i| self.v[f[0] as usize].dot(self.v[f[i] as usize].cross(self.v[f[i + 1] as usize]))).sum::<f32>())
            .sum()
    }

    /// Drops repeated corners, faces with fewer than three and vertices no face
    /// uses. Returns where each old vertex and each old face went.
    pub fn clean(&mut self) -> (HashMap<u32, u32>, HashMap<usize, usize>) {
        let mut faces = HashMap::new();
        let mut out = Vec::with_capacity(self.f.len());
        for (i, f) in std::mem::take(&mut self.f).into_iter().enumerate() {
            let f = tidy(f);
            if f.len() >= 3 {
                faces.insert(i, out.len());
                out.push(f);
            }
        }
        let mut map = HashMap::new();
        let mut v = Vec::new();
        for f in &mut out {
            for i in f.iter_mut() {
                *i = *map.entry(*i).or_insert_with(|| {
                    v.push(self.v[*i as usize]);
                    v.len() as u32 - 1
                });
            }
        }
        self.v = v;
        self.f = out;
        (map, faces)
    }

    fn cleaned(mut self, verts: &[u32], edges: &[Edge], faces: &[usize]) -> Res {
        if self.v.len() > MAX_VERTS {
            return Err(tr!("That would make the mesh too heavy.", "Isso deixaria a malha pesada demais."));
        }
        let (vm, fm) = self.clean();
        if self.f.is_empty() {
            return Err(tr!("Nothing would be left of the part.", "Não sobraria nada da peça."));
        }
        Ok(Made {
            verts: verts.iter().filter_map(|i| vm.get(i).copied()).collect(),
            edges: edges.iter().filter_map(|(a, b)| Some(key(*vm.get(a)?, *vm.get(b)?))).filter(|(a, b)| a != b).collect(),
            faces: faces.iter().filter_map(|i| fm.get(i).copied()).collect(),
            m: self,
        })
    }
}

/// A contour without repeated neighbors and without going out and back (a, b, a).
fn tidy(mut f: Vec<u32>) -> Vec<u32> {
    'again: loop {
        let n = f.len();
        if n < 2 {
            return f;
        }
        for i in 0..n {
            let j = (i + 1) % n;
            if f[i] == f[j] {
                f.remove(j);
                continue 'again;
            }
            let k = (i + 2) % n;
            if n > 2 && f[i] == f[k] {
                f.remove(j.max(k));
                f.remove(j.min(k));
                continue 'again;
            }
        }
        return f;
    }
}

// ---- extrude and inset -----------------------------------------------------

/// How many of the given faces touch each edge.
fn usage(m: &M, faces: &[usize]) -> HashMap<Edge, usize> {
    let mut out = HashMap::new();
    for &i in faces {
        for (a, b) in sides(&m.f[i]) {
            *out.entry(key(a, b)).or_insert(0) += 1;
        }
    }
    out
}

/// Lifts the region of faces off the mesh, with walls all around it. Nothing
/// moves yet: the caller decides how far. The map tells the copy of each
/// original vertex of the region.
fn lift(m: &M, faces: &[usize]) -> (M, HashMap<u32, u32>) {
    let mut r = m.clone();
    let used = usage(m, faces);
    let rim: HashSet<u32> = faces.iter().flat_map(|i| sides(&m.f[*i])).filter(|(a, b)| used[&key(*a, *b)] == 1).flat_map(|(a, b)| [a, b]).collect();
    let mut copy: HashMap<u32, u32> = HashMap::new();
    for &i in faces {
        for v in &m.f[i] {
            if !copy.contains_key(v) {
                let c = if rim.contains(v) { r.add(m.v[*v as usize]) } else { *v };
                copy.insert(*v, c);
            }
        }
    }
    let mut walls = Vec::new();
    for &i in faces {
        for (a, b) in sides(&m.f[i]) {
            if used[&key(a, b)] == 1 {
                walls.push(vec![copy[&b], copy[&a], a, b]);
            }
        }
        r.f[i] = m.f[i].iter().map(|v| copy[v]).collect();
    }
    r.f.extend(walls);
    (r, copy)
}

pub fn extrude_faces(m: &M, faces: &[usize]) -> Res {
    if faces.is_empty() {
        return Err(tr!("Pick at least one face.", "Escolha ao menos uma face."));
    }
    let (r, copy) = lift(m, faces);
    let mut verts: Vec<u32> = copy.into_values().collect();
    verts.sort_unstable();
    if r.v.len() > MAX_VERTS {
        return Err(tr!("That would make the mesh too heavy.", "Isso deixaria a malha pesada demais."));
    }
    Ok(Made { m: r, verts, edges: Vec::new(), faces: faces.to_vec() })
}

/// Each edge becomes a strip.
pub fn extrude_edges(m: &M, edges: &[Edge]) -> Res {
    if edges.is_empty() {
        return Err(tr!("Pick faces or edges to extrude.", "Escolha faces ou arestas para extrudar."));
    }
    let mut r = m.clone();
    let mut copy: HashMap<u32, u32> = HashMap::new();
    let mut out = Made::default();
    for &(a, b) in edges {
        for v in [a, b] {
            if !copy.contains_key(&v) {
                let c = r.add(m.v[v as usize]);
                copy.insert(v, c);
                out.verts.push(c);
            }
        }
        // Runs against the face that is already there, so both show the same side.
        let along = m.f.iter().any(|f| sides(f).any(|s| s == (a, b)));
        let (ca, cb) = (copy[&a], copy[&b]);
        r.f.push(if along { vec![b, a, ca, cb] } else { vec![a, b, cb, ca] });
        out.edges.push(key(ca, cb));
    }
    out.m = r;
    Ok(out)
}

/// Average direction the faces look at, weighted by their area.
pub fn mean_normal(m: &M, faces: &[usize]) -> Vec3 {
    faces.iter().map(|i| m.area_normal(&m.f[*i])).sum::<Vec3>().normalize_or(Vec3::Y)
}

/// Shrinks the region of faces by `t` studs from its border and pushes it
/// `depth` along its normal. `each`: every face on its own.
pub fn inset(m: &M, faces: &[usize], t: f32, depth: f32, each: bool) -> Res {
    if faces.is_empty() {
        return Err(tr!("Pick at least one face.", "Escolha ao menos uma face."));
    }
    if each && faces.len() > 1 {
        let mut cur = m.clone();
        let mut verts = Vec::new();
        for f in faces {
            let r = inset(&cur, &[*f], t, depth, false)?;
            cur = r.m;
            verts.extend(r.verts);
        }
        return Ok(Made { m: cur, verts, edges: Vec::new(), faces: faces.to_vec() });
    }
    let used = usage(m, faces);
    let (mut r, copy) = lift(m, faces);
    // For each corner: directions that lead inside from each border edge, and
    // the planes it must not leave.
    let mut inward: HashMap<u32, Vec<Vec3>> = HashMap::new();
    let mut planes: HashMap<u32, Vec<Vec3>> = HashMap::new();
    let mut sum: HashMap<u32, Vec3> = HashMap::new();
    for &i in faces {
        let f = &m.f[i];
        let n = m.normal(f);
        let corner = |k: usize| {
            // A face that is not flat has its own plane at each corner.
            let (p, c, q) = (m.v[f[(k + f.len() - 1) % f.len()] as usize], m.v[f[k] as usize], m.v[f[(k + 1) % f.len()] as usize]);
            let x = (c - p).normalize_or_zero().cross((q - c).normalize_or_zero());
            if x.length() < 0.02 {
                n
            } else {
                let x = x.normalize();
                if x.dot(n) >= 0.0 { x } else { -x }
            }
        };
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            *sum.entry(a).or_insert(Vec3::ZERO) += n;
            let list = planes.entry(a).or_default();
            let cn = corner(k);
            if !list.iter().any(|o| o.dot(cn).abs() > 0.9999) {
                list.push(cn);
            }
            if used[&key(a, b)] == 1 {
                let dir = (m.v[b as usize] - m.v[a as usize]).normalize_or_zero();
                inward.entry(a).or_default().push(cn.cross(dir).normalize_or_zero());
                inward.entry(b).or_default().push(corner((k + 1) % f.len()).cross(dir).normalize_or_zero());
            }
        }
    }
    for (v, c) in &copy {
        let mut d = Vec3::ZERO;
        if let Some(list) = inward.get(v) {
            // Least squares: `t` inside every border, without leaving any plane.
            let outer = |v: Vec3| Mat3::from_cols(v * v.x, v * v.y, v * v.z);
            let mut a = Mat3::from_diagonal(Vec3::splat(1e-6));
            let mut rhs = Vec3::ZERO;
            for l in list {
                a += outer(*l);
                rhs += *l * t;
            }
            for n in &planes[v] {
                a += outer(*n * 2.0);
            }
            d = (a.inverse() * rhs).clamp_length_max(t.abs() * 20.0);
        }
        d += sum[v].normalize_or_zero() * depth;
        r.v[*c as usize] = m.v[*v as usize] + d;
    }
    let mut verts: Vec<u32> = copy.into_values().collect();
    verts.sort_unstable();
    Ok(Made { m: r, verts, edges: Vec::new(), faces: faces.to_vec() })
}

// ---- bevel -----------------------------------------------------------------

struct Fan {
    face: usize,
    prev: u32,
    next: u32,
}

/// The faces around a vertex, in order.
fn fan(m: &M, v: u32, of: &[usize], by_dir: &HashMap<(u32, u32), usize>) -> Option<Vec<Fan>> {
    let first = of[0];
    let mut cur = first;
    let mut out = Vec::new();
    for _ in 0..64 {
        let f = &m.f[cur];
        let i = f.iter().position(|x| *x == v)?;
        let next = f[(i + 1) % f.len()];
        out.push(Fan { face: cur, prev: f[(i + f.len() - 1) % f.len()], next });
        cur = *by_dir.get(&(next, v))?;
        if cur == first {
            return (out.len() == of.len()).then_some(out);
        }
    }
    None
}

fn directed(m: &M) -> HashMap<(u32, u32), usize> {
    m.f.iter().enumerate().flat_map(|(i, f)| sides(f).map(move |s| (s, i))).collect()
}

fn faces_of_verts(m: &M) -> HashMap<u32, Vec<usize>> {
    let mut out: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, f) in m.f.iter().enumerate() {
        for v in f {
            out.entry(*v).or_default().push(i);
        }
    }
    out
}

/// Shortest side that reaches any of these vertices.
fn shortest(m: &M, verts: &HashSet<u32>) -> f32 {
    m.edges().iter().filter(|(a, b)| verts.contains(a) || verts.contains(b)).map(|(a, b)| m.v[*a as usize].distance(m.v[*b as usize])).fold(f32::MAX, f32::min)
}

/// Rounds off edges: each face steps back `width` studs and a strip of
/// `segments` faces joins the two sides, following an arc.
pub fn bevel(m: &M, edges: &[Edge], width: f32, segments: u32, clamp: bool) -> Res {
    let open = tr!("The bevel needs edges with a face on each side.", "O chanfro precisa de arestas com uma face de cada lado.");
    if edges.is_empty() {
        return Err(tr!("Pick at least one edge.", "Escolha ao menos uma aresta."));
    }
    let segments = segments.clamp(1, 32) as usize;
    let by_dir = directed(m);
    let of = faces_of_verts(m);
    let bev: BTreeMap<Edge, ()> = edges.iter().map(|(a, b)| (key(*a, *b), ())).collect();
    if bev.keys().any(|(a, b)| !by_dir.contains_key(&(*a, *b)) || !by_dir.contains_key(&(*b, *a))) {
        return Err(open);
    }
    let verts: HashSet<u32> = bev.keys().flat_map(|(a, b)| [*a, *b]).collect();
    let w = if clamp { width.min(shortest(m, &verts) * 0.45) } else { width };
    if w < 1e-4 {
        return Ok(Made { m: m.clone(), edges: edges.to_vec(), ..Default::default() });
    }
    let mut r = m.clone();
    let mut swap: HashMap<(usize, u32), Vec<u32>> = HashMap::new();
    let mut profiles: HashMap<(u32, Edge), Vec<u32>> = HashMap::new();
    let mut caps: Vec<(Vec<u32>, Vec3)> = Vec::new();
    let mut order: Vec<u32> = verts.into_iter().collect();
    order.sort_unstable();
    for v in order {
        let p = m.v[v as usize];
        let around = fan(m, v, &of[&v], &by_dir).ok_or(open)?;
        let k = around.len();
        let on: Vec<bool> = around.iter().map(|f| bev.contains_key(&key(v, f.next))).collect();
        // Across each face, the way back from the edge that comes in and from the one that goes out.
        let mut back = Vec::new();
        let mut slide = vec![0.0f32; k];
        for (i, f) in around.iter().enumerate() {
            let n = m.normal(&m.f[f.face]);
            let din = (p - m.v[f.prev as usize]).normalize_or_zero();
            let dout = (m.v[f.next as usize] - p).normalize_or_zero();
            let (a1, a2) = (n.cross(din).normalize_or_zero(), n.cross(dout).normalize_or_zero());
            back.push((a1, a2));
            let before = (i + k - 1) % k;
            if on[before] && !on[i] {
                slide[i] = slide[i].max(w / dout.dot(a1).max(0.2));
            } else if on[i] && !on[before] {
                slide[before] = slide[before].max(w / (-din).dot(a2).max(0.2));
            }
        }
        // A point on every edge that is not beveled; the corner itself where nothing slides.
        let mut at = Vec::new();
        for (j, f) in around.iter().enumerate() {
            at.push(if on[j] || slide[j] <= 0.0 {
                v
            } else {
                let to = m.v[f.next as usize] - p;
                let far = if clamp { slide[j].min(to.length() * 0.9) } else { slide[j] };
                r.add(p + to.normalize_or_zero() * far)
            });
        }
        let mut miter: HashMap<usize, u32> = HashMap::new();
        for i in 0..k {
            if on[(i + k - 1) % k] && on[i] {
                let (a1, a2) = back[i];
                let den = (1.0 + a1.dot(a2)).max(0.25);
                let c = r.add(p + (a1 + a2) / den * w);
                miter.insert(i, c);
            }
        }
        let corner = |i: usize| {
            let before = (i + k - 1) % k;
            match (on[before], on[i]) {
                (true, true) => miter[&i],
                (true, false) => at[i],
                _ => at[before],
            }
        };
        let mut curves: HashMap<Edge, Vec<u32>> = HashMap::new();
        let mut ring: Vec<u32> = Vec::new();
        let mut out = Vec3::ZERO;
        for i in 0..k {
            let before = (i + k - 1) % k;
            swap.insert((around[i].face, v), if on[before] || on[i] { vec![corner(i)] } else { vec![at[before], at[i]] });
            out += m.normal(&m.f[around[i].face]);
            if !on[i] {
                ring.push(at[i]);
                continue;
            }
            let (x0, x1) = (corner(i), corner((i + 1) % k));
            // Two edges that meet at a corner share the same curve.
            let curve = match curves.get(&key(x0, x1)) {
                Some(c) if c[0] == x0 => c.clone(),
                Some(c) => c.iter().rev().copied().collect(),
                None => {
                    let mut c = vec![x0];
                    if segments > 1 && x0 != x1 {
                        let (p0, p1) = (r.v[x0 as usize], r.v[x1 as usize]);
                        let nx = around[i].next;
                        let (na, nb) = (m.normal(&m.f[by_dir[&(v, nx)]]), m.normal(&m.f[by_dir[&(nx, v)]]));
                        let weight = (na.angle_between(nb) * 0.5).cos().clamp(0.05, 1.0);
                        for s in 1..segments {
                            let t = s as f32 / segments as f32;
                            let (b0, b1, b2) = ((1.0 - t) * (1.0 - t), 2.0 * weight * t * (1.0 - t), t * t);
                            let q = r.add((p0 * b0 + p * b1 + p1 * b2) / (b0 + b1 + b2));
                            c.push(q);
                        }
                    }
                    if *c.last().unwrap() != x1 {
                        c.push(x1);
                    }
                    curves.insert(key(x0, x1), c.clone());
                    c
                }
            };
            ring.extend(&curve);
            profiles.insert((v, key(v, around[i].next)), curve);
        }
        let ring = tidy(ring);
        if ring.len() >= 3 {
            caps.push((ring, out));
        }
    }
    for (i, f) in r.f.iter_mut().enumerate() {
        *f = tidy(f.iter().flat_map(|v| swap.get(&(i, *v)).cloned().unwrap_or_else(|| vec![*v])).collect());
    }
    let mut made = Vec::new();
    for (a, b) in bev.keys() {
        let (pa, mut pb) = (profiles[&(*a, (*a, *b))].clone(), profiles[&(*b, (*a, *b))].clone());
        pb.reverse();
        if pa.len() != pb.len() {
            return Err(open);
        }
        let out = m.normal(&m.f[by_dir[&(*a, *b)]]) + m.normal(&m.f[by_dir[&(*b, *a)]]);
        for s in 0..pa.len() - 1 {
            let quad = tidy(vec![pa[s], pa[s + 1], pb[s + 1], pb[s]]);
            if quad.len() >= 3 {
                made.push(r.face_out(quad, out));
            }
        }
    }
    for (ring, out) in caps {
        made.push(r.face_out(ring, out));
    }
    r.cleaned(&[], &[], &made)
}

/// Cuts vertices off: each becomes a small face with its corners `width`
/// studs down the edges that reach it.
pub fn bevel_verts(m: &M, verts: &[u32], width: f32, clamp: bool) -> Res {
    let open = tr!("The vertex bevel needs closed corners.", "O chanfro de vértice precisa de cantos fechados.");
    if verts.is_empty() {
        return Err(tr!("Pick at least one vertex.", "Escolha ao menos um vértice."));
    }
    let set: HashSet<u32> = verts.iter().copied().collect();
    let w = if clamp { width.min(shortest(m, &set) * 0.45) } else { width };
    if w < 1e-4 {
        return Ok(Made { m: m.clone(), verts: verts.to_vec(), ..Default::default() });
    }
    let (by_dir, of) = (directed(m), faces_of_verts(m));
    let mut r = m.clone();
    let mut swap: HashMap<(usize, u32), Vec<u32>> = HashMap::new();
    let mut caps = Vec::new();
    for v in verts {
        let around = fan(m, *v, of.get(v).ok_or(open)?, &by_dir).ok_or(open)?;
        let p = m.v[*v as usize];
        let k = around.len();
        let at: Vec<u32> = around.iter().map(|f| r.add(p + (m.v[f.next as usize] - p).normalize_or_zero() * w)).collect();
        for i in 0..k {
            swap.insert((around[i].face, *v), vec![at[(i + k - 1) % k], at[i]]);
        }
        let out = around.iter().map(|f| m.normal(&m.f[f.face])).sum();
        caps.push((at, out));
    }
    for (i, f) in r.f.iter_mut().enumerate() {
        *f = f.iter().flat_map(|v| swap.get(&(i, *v)).cloned().unwrap_or_else(|| vec![*v])).collect();
    }
    let made: Vec<usize> = caps.into_iter().map(|(ring, out)| r.face_out(ring, out)).collect();
    r.cleaned(&[], &[], &made)
}

// ---- loops -----------------------------------------------------------------

pub struct Ring {
    /// Edges crossed, all pointing to the same side of the ring.
    pub edges: Vec<Edge>,
    pub faces: Vec<usize>,
}

/// The edges parallel to this one, walking across four-sided faces only.
pub fn ring(m: &M, e: Edge) -> Ring {
    let by_edge = m.edge_faces();
    let mut dir: HashMap<Edge, Edge> = HashMap::from([(key(e.0, e.1), e)]);
    let mut order = vec![key(e.0, e.1)];
    let mut faces = Vec::new();
    let mut todo = vec![key(e.0, e.1)];
    while let Some(k) = todo.pop() {
        for &fi in by_edge.get(&k).map_or(&[][..], |v| v) {
            let f = &m.f[fi];
            if f.len() != 4 || faces.contains(&fi) {
                continue;
            }
            faces.push(fi);
            let i = (0..4).find(|i| key(f[*i], f[(i + 1) % 4]) == k).unwrap();
            let (p0, p1, p2, p3) = (f[i], f[(i + 1) % 4], f[(i + 2) % 4], f[(i + 3) % 4]);
            let opposite = key(p2, p3);
            if !dir.contains_key(&opposite) {
                // p0 to p1 runs the same way as p3 to p2.
                let d = if dir[&k] == (p0, p1) { (p3, p2) } else { (p2, p3) };
                dir.insert(opposite, d);
                order.push(opposite);
                todo.push(opposite);
            }
        }
    }
    Ring { edges: order.iter().map(|k| dir[k]).collect(), faces }
}

/// The run of edges that continues this one straight through corners where
/// four edges meet (or along the border of an open mesh).
pub fn edge_loop(m: &M, e: Edge) -> Vec<Edge> {
    let by_edge = m.edge_faces();
    let mut near: HashMap<u32, Vec<u32>> = HashMap::new();
    for (a, b) in by_edge.keys() {
        near.entry(*a).or_default().push(*b);
        near.entry(*b).or_default().push(*a);
    }
    let start = key(e.0, e.1);
    let mut out = vec![start];
    let mut seen = HashSet::from([start]);
    let border = by_edge.get(&start).map_or(false, |f| f.len() == 1);
    for (mut from, mut at) in [(start.0, start.1), (start.1, start.0)] {
        loop {
            let here = &by_edge[&key(from, at)];
            let next: Vec<u32> = near[&at]
                .iter()
                .copied()
                .filter(|n| *n != from)
                .filter(|n| {
                    let there = &by_edge[&key(at, *n)];
                    if border {
                        there.len() == 1
                    } else {
                        near[&at].len() == 4 && !there.iter().any(|f| here.contains(f))
                    }
                })
                .collect();
            let [n] = next[..] else { break };
            if !seen.insert(key(at, n)) {
                break;
            }
            out.push(key(at, n));
            (from, at) = (at, n);
        }
    }
    out
}

/// Splits every face of the ring of `e` into `cuts` + 1 strips. `slide` (-1 to
/// 1) pushes the cuts towards one side.
pub fn loop_cut(m: &M, e: Edge, cuts: u32, slide: f32) -> Res {
    let cuts = cuts.clamp(1, 32) as usize;
    let slide = slide.clamp(-0.98, 0.98);
    let ring = ring(m, e);
    if ring.faces.is_empty() {
        return Err(tr!("The loop cut needs four-sided faces next to the edge.", "O corte em anel precisa de faces de quatro lados junto da aresta."));
    }
    if m.v.len() + ring.edges.len() * cuts > MAX_VERTS {
        return Err(tr!("That would make the mesh too heavy.", "Isso deixaria a malha pesada demais."));
    }
    let mut r = m.clone();
    let mut out = Made::default();
    // New vertices on each edge, in the direction of the ring.
    let mut on: HashMap<Edge, ((u32, u32), Vec<u32>)> = HashMap::new();
    for d in &ring.edges {
        let (a, b) = (m.v[d.0 as usize], m.v[d.1 as usize]);
        let list: Vec<u32> = (1..=cuts).map(|j| r.add(a.lerp(b, (j as f32 + slide) / (cuts + 1) as f32))).collect();
        out.verts.extend(&list);
        on.insert(key(d.0, d.1), (*d, list));
    }
    let along = |a: u32, b: u32| -> Vec<u32> {
        let (d, list) = &on[&key(a, b)];
        if *d == (a, b) { list.clone() } else { list.iter().rev().copied().collect() }
    };
    let mut faces = Vec::new();
    for (i, f) in m.f.iter().enumerate() {
        if ring.faces.contains(&i) {
            let k = (0..4).find(|k| on.contains_key(&key(f[*k], f[(k + 1) % 4]))).unwrap();
            let (p0, p1, p2, p3) = (f[k], f[(k + 1) % 4], f[(k + 2) % 4], f[(k + 3) % 4]);
            let (e1, e2) = (along(p0, p1), along(p3, p2));
            let (mut a, mut d) = (p0, p3);
            for j in 0..cuts {
                faces.push(vec![a, e1[j], e2[j], d]);
                out.edges.push(key(e1[j], e2[j]));
                (a, d) = (e1[j], e2[j]);
            }
            faces.push(vec![a, p1, p2, d]);
        } else {
            // A neighbor that only touches a cut edge gets the new vertices on that side.
            faces.push(sides(f).flat_map(|(a, b)| std::iter::once(a).chain(if on.contains_key(&key(a, b)) { along(a, b) } else { Vec::new() })).collect());
        }
    }
    r.f = faces;
    out.m = r;
    Ok(out)
}

/// Where each selected vertex goes when the edges slide over their neighbors:
/// (vertex, towards one side, towards the other).
pub fn slide_rails(m: &M, edges: &[Edge]) -> Option<Vec<(u32, Vec3, Vec3)>> {
    let set: HashSet<Edge> = edges.iter().map(|(a, b)| key(*a, *b)).collect();
    let verts: HashSet<u32> = set.iter().flat_map(|(a, b)| [*a, *b]).collect();
    let by_dir = directed(m);
    // Sides are told apart by the direction each edge is walked in.
    let mut dir: HashMap<Edge, Edge> = HashMap::new();
    for e in &set {
        if dir.contains_key(e) {
            continue;
        }
        dir.insert(*e, *e);
        let mut todo = vec![*e];
        while let Some((a, b)) = todo.pop() {
            for o in &set {
                if dir.contains_key(o) {
                    continue;
                }
                let d = if o.0 == b || o.1 == a {
                    *o
                } else if o.1 == b || o.0 == a {
                    (o.1, o.0)
                } else {
                    continue;
                };
                dir.insert(*o, d);
                todo.push(d);
            }
        }
    }
    let mut rails: HashMap<u32, [Vec<Vec3>; 2]> = HashMap::new();
    for d in dir.values() {
        for (side, (a, b)) in [(0, *d), (1, (d.1, d.0))] {
            let Some(&fi) = by_dir.get(&(a, b)) else { continue };
            let f = &m.f[fi];
            let i = f.iter().position(|x| *x == a)?;
            let (prev, next) = (f[(i + f.len() - 1) % f.len()], f[(i + 2) % f.len()]);
            for (v, to) in [(a, prev), (b, next)] {
                if !verts.contains(&to) {
                    rails.entry(v).or_default()[side].push(m.v[to as usize]);
                }
            }
        }
    }
    let mid = |l: &[Vec3], p: Vec3| if l.is_empty() { p } else { l.iter().sum::<Vec3>() / l.len() as f32 };
    let mut out: Vec<(u32, Vec3, Vec3)> = verts
        .iter()
        .filter_map(|v| {
            let p = m.v[*v as usize];
            let [a, b] = rails.get(v)?;
            Some((*v, mid(a, p), mid(b, p)))
        })
        .collect();
    out.sort_by_key(|r| r.0);
    (!out.is_empty()).then_some(out)
}

// ---- fill, bridge, connect -------------------------------------------------

/// Closed or open chains made of these edges, each a list of vertices in order.
fn chains(edges: &[Edge]) -> Vec<(Vec<u32>, bool)> {
    let mut near: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (a, b) in edges {
        near.entry(*a).or_default().push(*b);
        near.entry(*b).or_default().push(*a);
    }
    let mut out = Vec::new();
    let mut seen: HashSet<u32> = HashSet::new();
    // Ends first, so an open chain is walked from one end to the other.
    let mut starts: Vec<u32> = near.iter().filter(|(_, n)| n.len() == 1).map(|(v, _)| *v).collect();
    starts.extend(near.keys());
    for s in starts {
        if !seen.insert(s) {
            continue;
        }
        let mut path = vec![s];
        let mut closed = false;
        let mut at = s;
        loop {
            match near[&at].iter().find(|n| !seen.contains(n)) {
                Some(n) => {
                    seen.insert(*n);
                    path.push(*n);
                    at = *n;
                }
                None => {
                    closed |= path.len() > 2 && near[&at].contains(&s);
                    break;
                }
            }
        }
        if path.len() > 1 {
            out.push((path, closed));
        }
    }
    out
}

/// Border edges (one face only), as the missing face would walk them.
fn border(m: &M) -> Vec<(u32, u32)> {
    let d = directed(m);
    m.f.iter().flat_map(|f| sides(f)).filter(|(a, b)| !d.contains_key(&(*b, *a))).map(|(a, b)| (b, a)).collect()
}

/// Makes a face out of a hole or out of three or more vertices.
pub fn fill(m: &M, verts: &[u32]) -> Res {
    if verts.len() < 3 {
        return Err(tr!("Pick three or more vertices, or the border of a hole.", "Escolha três ou mais vértices, ou a borda de um buraco."));
    }
    let set: HashSet<u32> = verts.iter().copied().collect();
    let rim: Vec<Edge> = border(m).into_iter().filter(|(a, b)| set.contains(a) && set.contains(b)).collect();
    let dir: HashSet<Edge> = rim.iter().copied().collect();
    let mut r = m.clone();
    let mut faces = Vec::new();
    for (path, closed) in chains(&rim) {
        if closed || path.len() == set.len() {
            let mut p = path;
            if !dir.contains(&(p[0], p[1])) {
                p.reverse();
            }
            r.f.push(p);
            faces.push(r.f.len() - 1);
        }
    }
    if faces.is_empty() {
        // Loose vertices: in order around their center, looking away from the part.
        let c = m.center(verts);
        let e0 = (m.v[verts[0] as usize] - c).normalize_or(Vec3::X);
        let n = verts.iter().map(|v| e0.cross(m.v[*v as usize] - c)).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap().normalize_or(Vec3::Y);
        let e1 = n.cross(e0);
        let mut p = verts.to_vec();
        p.sort_by(|a, b| {
            let ang = |v: &u32| {
                let d = m.v[*v as usize] - c;
                d.dot(e1).atan2(d.dot(e0))
            };
            ang(a).total_cmp(&ang(b))
        });
        let mid = m.v.iter().sum::<Vec3>() / m.v.len() as f32;
        faces.push(r.face_out(p, c - mid));
    }
    Ok(Made { m: r, faces, ..Default::default() })
}

/// Joins two faces, or two borders, with a tunnel or a strip.
pub fn bridge(m: &M, faces: &[usize], edges: &[Edge], cuts: u32) -> Res {
    let ask = tr!("Pick two faces, or the borders of two holes, to bridge.", "Escolha duas faces, ou as bordas de dois buracos, para fazer a ponte.");
    let mut r = m.clone();
    let mut loops: Vec<(Vec<u32>, bool)>;
    if faces.len() >= 2 {
        // Regions of faces: their outlines become the borders.
        let used = usage(m, faces);
        let rim: Vec<Edge> = used.iter().filter(|(_, n)| **n == 1).map(|(e, _)| *e).collect();
        loops = chains(&rim);
        let gone: HashSet<usize> = faces.iter().copied().collect();
        r.f = m.f.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, f)| f.clone()).collect();
    } else {
        let rim: HashSet<Edge> = border(m).into_iter().map(|(a, b)| key(a, b)).collect();
        let list: Vec<Edge> = edges.iter().map(|(a, b)| key(*a, *b)).filter(|e| rim.contains(e)).collect();
        loops = chains(&list);
    }
    if loops.len() != 2 || loops[0].1 != loops[1].1 {
        return Err(ask);
    }
    let closed = loops[0].1;
    let walk: HashSet<(u32, u32)> = border(&r).into_iter().collect();
    // Each border is walked the way its missing face would be.
    for (l, _) in &mut loops {
        if !walk.contains(&(l[0], l[1])) {
            l.reverse();
        }
    }
    let (a, mut b) = (loops[0].0.clone(), loops[1].0.clone());
    b.reverse();
    let pos = |v: u32| m.v[v as usize];
    if closed {
        // Start where the two borders are least twisted.
        let (ca, cb) = (m.center(&a), m.center(&b));
        let n = b.len();
        let best = (0..n)
            .min_by(|x, y| {
                let cost = |s: usize| -> f32 {
                    (0..a.len()).map(|i| (pos(a[i]) - ca).distance_squared(pos(b[(i * n / a.len() + s) % n]) - cb)).sum()
                };
                cost(*x).total_cmp(&cost(*y))
            })
            .unwrap_or(0);
        b.rotate_left(best);
    }
    let cuts = if a.len() == b.len() { cuts as usize } else { 0 };
    // The rows between the two borders.
    let mut rows = vec![a.clone()];
    for k in 1..=cuts {
        let t = k as f32 / (cuts + 1) as f32;
        let row = (0..a.len()).map(|i| r.add(pos(a[i]).lerp(pos(b[i]), t))).collect();
        rows.push(row);
    }
    rows.push(b.clone());
    let from = r.f.len();
    for w in rows.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let (na, nb) = (a.len(), b.len());
        let (ea, eb) = if closed { (na, nb) } else { (na - 1, nb - 1) };
        // Walks both borders at once, taking a triangle from the one that is behind.
        let (mut i, mut j) = (0, 0);
        while i < ea || j < eb {
            let (x, y) = ((i + 1) as f32 / ea as f32, (j + 1) as f32 / eb as f32);
            let (a0, b0) = (a[i % na], b[j % nb]);
            if i < ea && j < eb && (x - y).abs() < 1e-4 {
                r.f.push(vec![a0, a[(i + 1) % na], b[(j + 1) % nb], b0]);
                i += 1;
                j += 1;
            } else if j >= eb || (i < ea && x < y) {
                r.f.push(vec![a0, a[(i + 1) % na], b0]);
                i += 1;
            } else {
                r.f.push(vec![a0, b[(j + 1) % nb], b0]);
                j += 1;
            }
        }
    }
    let made: Vec<usize> = (from..r.f.len()).collect();
    r.cleaned(&[], &[], &made)
}

/// Splits the faces between consecutive vertices of the path.
pub fn connect(m: &M, path: &[u32]) -> Res {
    let mut r = m.clone();
    let mut edges = Vec::new();
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let has = |f: &Vec<u32>| f.contains(&a) && f.contains(&b);
        if r.f.iter().any(|f| sides(f).any(|(x, y)| key(x, y) == key(a, b))) {
            edges.push(key(a, b));
            continue;
        }
        let Some(i) = r.f.iter().position(has) else {
            return Err(tr!("Two vertices in a row have no face in common.", "Dois vértices seguidos não têm uma face em comum."));
        };
        let f = r.f[i].clone();
        let (pa, pb) = (f.iter().position(|v| *v == a).unwrap(), f.iter().position(|v| *v == b).unwrap());
        let (lo, hi) = (pa.min(pb), pa.max(pb));
        r.f[i] = f[lo..=hi].to_vec();
        r.f.push(f[hi..].iter().chain(&f[..=lo]).copied().collect());
        edges.push(key(a, b));
    }
    if edges.is_empty() {
        return Err(tr!("Pick two or more vertices to connect.", "Escolha dois ou mais vértices para ligar."));
    }
    Ok(Made { m: r, verts: path.to_vec(), edges, faces: Vec::new() })
}

/// Four new faces out of each one, meeting in the middle.
pub fn subdivide(m: &M, faces: &[usize]) -> Res {
    let mut r = m.clone();
    let mut mid: HashMap<Edge, u32> = HashMap::new();
    for i in faces {
        for (a, b) in sides(&m.f[*i]) {
            mid.entry(key(a, b)).or_insert_with(|| r.add((m.v[a as usize] + m.v[b as usize]) * 0.5));
        }
    }
    let mut out = Vec::new();
    let mut made = Vec::new();
    for (i, f) in m.f.iter().enumerate() {
        if faces.contains(&i) {
            let c = r.add(m.center(f));
            for k in 0..f.len() {
                let (p, a, n) = (f[(k + f.len() - 1) % f.len()], f[k], f[(k + 1) % f.len()]);
                made.push(out.len());
                out.push(vec![a, mid[&key(a, n)], c, mid[&key(p, a)]]);
            }
        } else {
            out.push(sides(f).flat_map(|(a, b)| std::iter::once(a).chain(mid.get(&key(a, b)).copied())).collect());
        }
    }
    r.f = out;
    r.cleaned(&[], &[], &made)
}

// ---- remove and merge ------------------------------------------------------

pub fn delete(m: &M, verts: &[u32], edges: &[Edge], faces: &[usize]) -> Res {
    let vs: HashSet<u32> = verts.iter().copied().collect();
    let es: HashSet<Edge> = edges.iter().map(|(a, b)| key(*a, *b)).collect();
    let mut r = m.clone();
    r.f = m
        .f
        .iter()
        .enumerate()
        .filter(|(i, f)| !faces.contains(i) && !f.iter().any(|v| vs.contains(v)) && !sides(f).any(|(a, b)| es.contains(&key(a, b))))
        .map(|(_, f)| f.clone())
        .collect();
    r.cleaned(&[], &[], &[])
}

/// Takes out of the faces the vertices left with only two edges, in line.
fn drop_straight(m: &mut M, only: Option<&HashSet<u32>>, bent: bool) {
    let mut near: HashMap<u32, HashSet<u32>> = HashMap::new();
    for f in &m.f {
        for (a, b) in sides(f) {
            near.entry(a).or_default().insert(b);
            near.entry(b).or_default().insert(a);
        }
    }
    let gone: HashSet<u32> = near
        .iter()
        .filter(|(v, n)| {
            if n.len() != 2 || only.map_or(false, |o| !o.contains(v)) {
                return false;
            }
            let p: Vec<Vec3> = n.iter().map(|x| m.v[*x as usize]).collect();
            let c = m.v[**v as usize];
            bent || (p[0] - c).normalize_or_zero().dot((p[1] - c).normalize_or_zero()) < -0.9999
        })
        .map(|(v, _)| *v)
        .collect();
    for f in &mut m.f {
        let g: Vec<u32> = f.iter().copied().filter(|v| !gone.contains(v)).collect();
        if g.len() >= 3 {
            *f = g;
        }
    }
}

/// Joins neighboring faces into one, without a hole.
pub fn dissolve_faces(m: &M, faces: &[usize]) -> Res {
    let mut left: HashSet<usize> = faces.iter().copied().collect();
    let by_edge = m.edge_faces();
    let mut r = m.clone();
    let mut gone = HashSet::new();
    let mut made = Vec::new();
    let mut touched = HashSet::new();
    let mut sorted = faces.to_vec();
    sorted.sort_unstable();
    for s in sorted {
        if !left.remove(&s) {
            continue;
        }
        let mut group = vec![s];
        let mut todo = vec![s];
        while let Some(f) = todo.pop() {
            for (a, b) in sides(&m.f[f]) {
                for o in &by_edge[&key(a, b)] {
                    if left.remove(o) {
                        group.push(*o);
                        todo.push(*o);
                    }
                }
            }
        }
        if group.len() < 2 {
            continue;
        }
        let used = usage(m, &group);
        let next: HashMap<u32, u32> = group.iter().flat_map(|i| sides(&m.f[*i])).filter(|(a, b)| used[&key(*a, *b)] == 1).collect();
        let Some(&first) = next.keys().min() else { continue };
        let mut path = vec![first];
        while let Some(n) = next.get(path.last().unwrap()) {
            if *n == first || path.len() > next.len() {
                break;
            }
            path.push(*n);
        }
        if path.len() != next.len() {
            return Err(tr!("Those faces go around a hole and cannot become one.", "Essas faces dão a volta num buraco e não podem virar uma só."));
        }
        touched.extend(path.iter().copied());
        gone.extend(group);
        made.push(m.f.len() + made.len());
        r.f.push(path);
    }
    if made.is_empty() {
        return Err(tr!("Pick two or more faces that touch.", "Escolha duas ou mais faces que se tocam."));
    }
    for i in gone {
        r.f[i].clear();
    }
    drop_straight(&mut r, Some(&touched), false);
    r.cleaned(&[], &[], &made)
}

/// Removes edges and joins the faces on both sides.
pub fn dissolve_edges(m: &M, edges: &[Edge]) -> Res {
    let mut r = m.clone();
    let mut touched = HashSet::new();
    let mut n = 0;
    for (a, b) in edges {
        let d = directed(&r);
        let (Some(&f), Some(&g)) = (d.get(&(*a, *b)), d.get(&(*b, *a))) else { continue };
        if f == g {
            continue;
        }
        // From b around the first face to a, then from a around the other back to b.
        let turn = |f: &[u32], from: u32| -> Vec<u32> {
            let i = f.iter().position(|v| *v == from).unwrap();
            (0..f.len() - 1).map(|k| f[(i + k) % f.len()]).collect()
        };
        let mut path = turn(&r.f[f], *b);
        path.extend(turn(&r.f[g], *a));
        r.f[f] = tidy(path);
        r.f[g].clear();
        touched.extend([*a, *b]);
        n += 1;
    }
    if n == 0 {
        return Err(tr!("Pick edges between two faces.", "Escolha arestas entre duas faces."));
    }
    r.f.retain(|f| f.len() >= 3);
    drop_straight(&mut r, Some(&touched), true);
    r.cleaned(&[], &[], &[])
}

/// Removes vertices and closes the surface where they were.
pub fn dissolve_verts(m: &M, verts: &[u32]) -> Res {
    let mut r = m.clone();
    for v in verts {
        let (by_dir, of) = (directed(&r), faces_of_verts(&r));
        let Some(list) = of.get(v) else { continue };
        let around = fan(&r, *v, list, &by_dir);
        match around {
            Some(around) => {
                // The outline of all the faces that met at it.
                let out: Vec3 = around.iter().map(|f| r.area_normal(&r.f[f.face])).sum();
                let mut path: Vec<u32> = Vec::new();
                for f in around.iter().rev() {
                    let g = &r.f[f.face];
                    let i = g.iter().position(|x| x == v).unwrap();
                    path.extend((1..g.len() - 1).map(|k| g[(i + k) % g.len()]));
                }
                for f in &around {
                    r.f[f.face].clear();
                }
                let path = tidy(path);
                if path.len() >= 3 {
                    r.face_out(path, out);
                }
            }
            None => {
                for f in &mut r.f {
                    if f.contains(v) {
                        f.retain(|x| x != v);
                    }
                }
            }
        }
        r.f.retain(|f| f.len() >= 3);
    }
    r.cleaned(&[], &[], &[])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MergeAt {
    Center,
    First,
    Last,
    /// Each group joined by edges at its own center.
    Collapse,
}

pub fn merge(m: &M, verts: &[u32], at: MergeAt) -> Res {
    if verts.len() < 2 {
        return Err(tr!("Pick two or more vertices to merge.", "Escolha dois ou mais vértices para fundir."));
    }
    let mut r = m.clone();
    let groups: Vec<Vec<u32>> = if at == MergeAt::Collapse {
        let set: HashSet<u32> = verts.iter().copied().collect();
        let mut near: HashMap<u32, Vec<u32>> = HashMap::new();
        for (a, b) in m.edges() {
            if set.contains(&a) && set.contains(&b) {
                near.entry(a).or_default().push(b);
                near.entry(b).or_default().push(a);
            }
        }
        let mut seen = HashSet::new();
        verts
            .iter()
            .filter_map(|v| {
                if !seen.insert(*v) {
                    return None;
                }
                let mut g = vec![*v];
                let mut i = 0;
                while i < g.len() {
                    for n in near.get(&g[i]).map_or(&[][..], |v| v) {
                        if seen.insert(*n) {
                            g.push(*n);
                        }
                    }
                    i += 1;
                }
                Some(g)
            })
            .collect()
    } else {
        vec![verts.to_vec()]
    };
    let mut to: HashMap<u32, u32> = HashMap::new();
    let mut kept = Vec::new();
    for g in groups {
        let p = match at {
            MergeAt::First => m.v[g[0] as usize],
            MergeAt::Last => m.v[*g.last().unwrap() as usize],
            _ => m.center(&g),
        };
        r.v[g[0] as usize] = p;
        kept.push(g[0]);
        for v in &g {
            to.insert(*v, g[0]);
        }
    }
    for f in &mut r.f {
        for v in f.iter_mut() {
            *v = *to.get(v).unwrap_or(v);
        }
    }
    r.cleaned(&kept, &[], &[])
}

/// Joins vertices that are on top of each other. Returns how many went away.
pub fn weld(m: &M, only: Option<&[u32]>, dist: f32) -> (Made, usize) {
    let list: Vec<u32> = only.map_or_else(|| (0..m.v.len() as u32).collect(), |o| o.to_vec());
    let mut to: HashMap<u32, u32> = HashMap::new();
    let mut kept: Vec<u32> = Vec::new();
    for v in list {
        match kept.iter().find(|k| m.v[**k as usize].distance(m.v[v as usize]) <= dist) {
            Some(k) => {
                to.insert(v, *k);
            }
            None => kept.push(v),
        }
    }
    let n = to.len();
    let mut r = m.clone();
    for f in &mut r.f {
        for v in f.iter_mut() {
            *v = *to.get(v).unwrap_or(v);
        }
    }
    match r.cleaned(&kept, &[], &[]) {
        Ok(out) if n > 0 => (out, n),
        _ => (Made { m: m.clone(), ..Default::default() }, 0),
    }
}

// ---- knife -----------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KnifeKeep {
    Both,
    /// Only what is in front of the plane, with the cut closed.
    Front,
}

/// Cuts the mesh along a plane.
pub fn knife(m: &M, p: Vec3, n: Vec3, keep: KnifeKeep) -> Res {
    const EPS: f32 = 1e-4;
    let n = n.normalize_or(Vec3::Y);
    let d: Vec<f32> = m.v.iter().map(|v| (*v - p).dot(n)).collect();
    let mut r = m.clone();
    let mut on: HashMap<Edge, u32> = HashMap::new();
    let mut faces: Vec<(Vec<u32>, bool)> = Vec::new();
    let mut line: Vec<Edge> = Vec::new();
    let mut fresh: Vec<u32> = Vec::new();
    for f in &m.f {
        let mut g: Vec<(u32, f32)> = Vec::new();
        for (a, b) in sides(f) {
            let (da, db) = (d[a as usize], d[b as usize]);
            g.push((a, if da.abs() <= EPS { 0.0 } else { da }));
            if da.abs() > EPS && db.abs() > EPS && da.signum() != db.signum() {
                let i = *on.entry(key(a, b)).or_insert_with(|| {
                    let i = r.add(m.v[a as usize].lerp(m.v[b as usize], da / (da - db)));
                    fresh.push(i);
                    i
                });
                g.push((i, 0.0));
            }
        }
        let zero: Vec<usize> = (0..g.len()).filter(|i| g[*i].1 == 0.0).collect();
        let (front, back) = (g.iter().any(|x| x.1 > 0.0), g.iter().any(|x| x.1 < 0.0));
        if front && back && zero.len() >= 2 {
            let (lo, hi) = (zero[0], *zero.last().unwrap());
            let a: Vec<(u32, f32)> = g[lo..=hi].to_vec();
            let b: Vec<(u32, f32)> = g[hi..].iter().chain(&g[..=lo]).copied().collect();
            line.push(key(g[lo].0, g[hi].0));
            for part in [a, b] {
                let ahead = part.iter().any(|x| x.1 > 0.0);
                faces.push((part.into_iter().map(|x| x.0).collect(), ahead));
            }
        } else {
            let ahead = front || (!back && m.normal(f).dot(n) < 0.0);
            faces.push((g.into_iter().map(|x| x.0).collect(), ahead));
        }
    }
    if line.is_empty() {
        return Err(tr!("The cut does not go through the part.", "O corte não atravessa a peça."));
    }
    let mut cap = Vec::new();
    if keep == KnifeKeep::Front {
        r.f = faces.into_iter().filter(|(_, ahead)| *ahead).map(|(f, _)| f).collect();
        let on_plane = |v: u32| (r.v[v as usize] - p).dot(n).abs() <= EPS * 4.0;
        let rim: Vec<Edge> = border(&r).into_iter().filter(|(a, b)| on_plane(*a) && on_plane(*b)).map(|(a, b)| key(a, b)).collect();
        for (path, closed) in chains(&rim) {
            if closed {
                cap.push(r.face_out(path, -n));
            }
        }
    } else {
        r.f = faces.into_iter().map(|(f, _)| f).collect();
    }
    r.cleaned(&fresh, &line, &cap)
}

/// Where a plane crosses the faces, as pairs of points.
pub fn knife_lines(m: &M, p: Vec3, n: Vec3) -> Vec<(Vec3, Vec3)> {
    match knife(m, p, n, KnifeKeep::Both) {
        Ok(r) => r.edges.iter().map(|(a, b)| (r.m.v[*a as usize], r.m.v[*b as usize])).collect(),
        Err(_) => Vec::new(),
    }
}

// ---- normals and mirror ----------------------------------------------------

pub fn flip(m: &M, faces: &[usize]) -> M {
    let mut r = m.clone();
    for i in faces {
        r.f[*i].reverse();
    }
    r
}

/// Makes every connected piece agree on which side is out.
pub fn face_outwards(m: &M) -> M {
    let mut r = m.clone();
    let by_edge = m.edge_faces();
    let mut seen = vec![false; m.f.len()];
    for s in 0..m.f.len() {
        if std::mem::replace(&mut seen[s], true) {
            continue;
        }
        let mut group = vec![s];
        let mut i = 0;
        while i < group.len() {
            let f = r.f[group[i]].clone();
            for (a, b) in sides(&f) {
                for &o in &by_edge[&key(a, b)] {
                    if !std::mem::replace(&mut seen[o], true) {
                        // Neighbors walk the shared edge in opposite ways.
                        if sides(&r.f[o]).any(|e| e == (a, b)) {
                            r.f[o].reverse();
                        }
                        group.push(o);
                    }
                }
            }
            i += 1;
        }
        let piece = M { v: r.v.clone(), f: group.iter().map(|i| r.f[*i].clone()).collect() };
        if piece.volume6() < 0.0 {
            for i in group {
                r.f[i].reverse();
            }
        }
    }
    r
}

/// Mirrors the whole mesh across the plane.
pub fn mirror(m: &M, p: Vec3, n: Vec3) -> M {
    M { v: m.v.iter().map(|v| *v - n * (2.0 * (*v - p).dot(n))).collect(), f: m.f.iter().map(|f| f.iter().rev().copied().collect()).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::PolyMesh;

    /// A block 4 × 2 × 6, centered.
    fn block() -> M {
        let b = PolyMesh::block();
        M { v: b.verts.iter().map(|v| *v * Vec3::new(4.0, 2.0, 6.0)).collect(), f: b.faces }
    }

    /// Closed, with every edge walked once each way, and turned outwards.
    fn solid(m: &M) {
        let d = directed(m);
        let n: usize = m.f.iter().map(Vec::len).sum();
        assert_eq!(d.len(), n, "an edge is walked twice the same way: {:?}", m.f);
        for (a, b) in d.keys() {
            assert!(d.contains_key(&(*b, *a)), "edge {a}-{b} has a single face: {:?}", m.f);
        }
        assert!(m.volume6() > 0.0, "inside out");
    }

    fn vol(m: &M) -> f32 {
        m.volume6() / 6.0
    }

    /// Index of the face that looks this way.
    fn facing(m: &M, n: Vec3) -> usize {
        (0..m.f.len()).max_by(|a, b| m.normal(&m.f[*a]).dot(n).total_cmp(&m.normal(&m.f[*b]).dot(n))).unwrap()
    }

    fn top_edge(m: &M) -> Edge {
        let near = |v: &Vec3| v.x > 0.0 && v.y > 0.0;
        m.edges().into_iter().find(|(a, b)| near(&m.v[*a as usize]) && near(&m.v[*b as usize])).unwrap()
    }

    #[test]
    fn extruding_a_face_adds_its_volume() {
        let b = block();
        let mut r = extrude_faces(&b, &[facing(&b, Vec3::Y)]).unwrap();
        assert_eq!((r.m.v.len(), r.m.f.len(), r.verts.len()), (12, 10, 4));
        for v in &r.verts {
            r.m.v[*v as usize].y += 3.0;
        }
        solid(&r.m);
        assert!((vol(&r.m) - (48.0 + 24.0 * 3.0)).abs() < 1e-3);
        // Two neighbors rise together, without a wall between them.
        let two = extrude_faces(&b, &[facing(&b, Vec3::Y), facing(&b, Vec3::X)]).unwrap();
        assert_eq!(two.m.f.len(), 6 + 6);
    }

    #[test]
    fn inset_keeps_the_same_width_on_every_side() {
        let b = block();
        let top = facing(&b, Vec3::Y);
        let r = inset(&b, &[top], 0.5, 0.0, false).unwrap();
        solid(&r.m);
        assert!((vol(&r.m) - 48.0).abs() < 1e-3);
        for v in &r.m.f[top] {
            let p = r.m.v[*v as usize];
            assert!((p.abs() - Vec3::new(1.5, 1.0, 2.5)).length() < 1e-3, "{p}");
        }
        let deep = inset(&b, &[top], 0.5, -1.0, false).unwrap();
        solid(&deep.m);
        assert!(vol(&deep.m) < 48.0);
        let each = inset(&b, &[top, facing(&b, Vec3::X)], 0.25, 0.0, true).unwrap();
        solid(&each.m);
        assert_eq!(each.m.f.len(), 6 + 8);
    }

    #[test]
    fn beveling_takes_material_off_and_stays_closed() {
        let b = block();
        let e = top_edge(&b);
        let one = bevel(&b, &[e], 0.5, 1, false).unwrap();
        solid(&one.m);
        assert!((vol(&one.m) - (48.0 - 0.125 * 6.0)).abs() < 1e-3, "{}", vol(&one.m));
        let round = bevel(&b, &[e], 0.5, 4, false).unwrap();
        solid(&round.m);
        assert!(vol(&round.m) > vol(&one.m), "a rounded edge keeps more than a straight one");
        // Every edge at once, with corners.
        for seg in [1, 3] {
            let all = bevel(&b, &b.edges(), 0.3, seg, true).unwrap();
            solid(&all.m);
            assert!(vol(&all.m) < 48.0 && vol(&all.m) > 40.0);
        }
        let v = bevel_verts(&b, &[0, 7], 0.5, false).unwrap();
        solid(&v.m);
        assert_eq!(v.m.f.len(), 8);
    }

    #[test]
    fn loop_cut_goes_all_the_way_around() {
        let b = block();
        let r = loop_cut(&b, top_edge(&b), 2, 0.0).unwrap();
        solid(&r.m);
        assert_eq!((r.verts.len(), r.edges.len(), r.m.f.len()), (8, 8, 6 + 8));
        assert!((vol(&r.m) - 48.0).abs() < 1e-3);
        for v in &r.verts {
            assert!((r.m.v[*v as usize].z.abs() - 1.0).abs() < 1e-3);
        }
        // Sliding pushes the whole ring to the same side.
        let s = loop_cut(&b, top_edge(&b), 1, 0.5).unwrap();
        let z: Vec<f32> = s.verts.iter().map(|v| s.m.v[*v as usize].z).collect();
        assert!(z.iter().all(|x| (x - z[0]).abs() < 1e-4) && z[0].abs() > 1.0, "{z:?}");
        // Clicking an edge of the new ring gets the whole ring.
        assert_eq!(edge_loop(&s.m, s.edges[0]).len(), 4);
        let rails = slide_rails(&s.m, &s.edges).unwrap();
        assert_eq!(rails.len(), 4);
        assert!(rails.iter().all(|r| (r.1.z - rails[0].1.z).abs() < 1e-4 && (r.1.z + r.2.z).abs() < 1e-3), "{rails:?}");
    }

    #[test]
    fn deleting_and_filling_a_face_gives_the_block_back() {
        let b = block();
        let top = facing(&b, Vec3::Y);
        let open = delete(&b, &[], &[], &[top]).unwrap().m;
        assert_eq!((open.f.len(), open.v.len()), (5, 8));
        let rim: Vec<u32> = (0..8).filter(|i| open.v[*i as usize].y > 0.0).collect();
        let r = fill(&open, &rim).unwrap();
        solid(&r.m);
        assert!((vol(&r.m) - 48.0).abs() < 1e-3);
    }

    #[test]
    fn bridging_opposite_faces_makes_a_tunnel() {
        let b = block();
        // An inset on both sides first, so the block keeps its walls.
        let (u, d) = (facing(&b, Vec3::Y), facing(&b, Vec3::NEG_Y));
        let a = inset(&b, &[u], 0.5, 0.0, false).unwrap();
        let c = inset(&a.m, &[d], 0.5, 0.0, false).unwrap();
        let r = bridge(&c.m, &[u, d], &[], 0).unwrap();
        solid(&r.m);
        assert!((vol(&r.m) - (48.0 - 3.0 * 5.0 * 2.0)).abs() < 1e-2, "{}", vol(&r.m));
        let cuts = bridge(&c.m, &[u, d], &[], 2).unwrap();
        solid(&cuts.m);
        assert_eq!(cuts.faces.len(), 12);
    }

    #[test]
    fn the_knife_splits_or_keeps_one_side() {
        let b = block();
        let both = knife(&b, Vec3::new(1.0, 0.0, 0.0), Vec3::X, KnifeKeep::Both).unwrap();
        solid(&both.m);
        assert_eq!((both.m.f.len(), both.verts.len(), both.edges.len()), (10, 4, 4));
        let front = knife(&b, Vec3::new(1.0, 0.0, 0.0), Vec3::X, KnifeKeep::Front).unwrap();
        solid(&front.m);
        assert!((vol(&front.m) - 12.0).abs() < 1e-3, "{}", vol(&front.m));
        let slant = knife(&b, Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0), KnifeKeep::Front).unwrap();
        solid(&slant.m);
        assert!((vol(&slant.m) - 24.0).abs() < 1e-3);
        assert!(knife(&b, Vec3::X * 9.0, Vec3::X, KnifeKeep::Both).is_err());
    }

    #[test]
    fn dissolving_undoes_a_cut() {
        let b = block();
        let r = loop_cut(&b, top_edge(&b), 1, 0.0).unwrap();
        let back = dissolve_edges(&r.m, &r.edges).unwrap().m;
        solid(&back);
        assert_eq!((back.v.len(), back.f.len()), (8, 6));
        let v = dissolve_verts(&b, &[0]).unwrap().m;
        solid(&v);
        assert_eq!(v.v.len(), 7);
        let split = subdivide(&b, &[facing(&b, Vec3::Y)]).unwrap();
        solid(&split.m);
        let joined = dissolve_faces(&split.m, &split.faces).unwrap().m;
        solid(&joined);
        assert_eq!(joined.f.len(), 6);
    }

    #[test]
    fn merging_and_welding() {
        let b = block();
        let top: Vec<u32> = (0..8).filter(|i| b.v[*i as usize].y > 0.0).collect();
        let r = merge(&b, &top, MergeAt::Center).unwrap();
        solid(&r.m);
        assert_eq!((r.m.v.len(), r.m.f.len()), (5, 5), "a pyramid");
        assert!((vol(&r.m) - 16.0).abs() < 1e-3);
        let mut loose = b.clone();
        for f in &mut loose.f {
            for v in f.iter_mut() {
                let p = loose.v[*v as usize];
                loose.v.push(p);
                *v = loose.v.len() as u32 - 1;
            }
        }
        let (w, n) = weld(&loose, None, 0.01);
        assert!(n >= 16, "{n}");
        solid(&w.m);
        assert_eq!(w.m.v.len(), 8);
    }

    #[test]
    fn connecting_splits_a_face_and_normals_can_be_fixed() {
        let b = block();
        let f = b.f[facing(&b, Vec3::Y)].clone();
        let r = connect(&b, &[f[0], f[2]]).unwrap();
        solid(&r.m);
        assert_eq!(r.m.f.len(), 7);
        let mixed = flip(&b, &[0, 3]);
        solid(&face_outwards(&mixed));
        solid(&mirror(&b, Vec3::ZERO, Vec3::X));
    }
}
