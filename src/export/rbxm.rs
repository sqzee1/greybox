//! Roblox binary model (.rbxm): Part, WedgePart, Model, Folder and Texture.
//!
//! Edited meshes have no Part equivalent: they become a block the size of
//! their bounding box. A union whose cuts are blocks lined up with the parts
//! they cut comes out already cut: each block is split into the smaller
//! blocks left around the holes, so a stairwell or a doorway is open in
//! Studio. The top of an arch becomes a few steps. Any other union becomes a Model with the source parts (negative
//! ones translucent, ready for Union/Negate in Studio).
//!
//! With a texture asset id, every face of every solid part gets a Texture
//! with the prototype grid, tiled in studs like in the app.

use crate::scene::{boxes_overlap, union_sources, Kind, Part, Shape, Tree};
use glam::{Mat3, Quat, Vec3};

const PART: usize = 0;
const WEDGE: usize = 1;
const MODEL: usize = 2;
const FOLDER: usize = 3;
const TEXTURE: usize = 4;
const CLASS_NAMES: [&str; 5] = ["Part", "WedgePart", "Model", "Folder", "Texture"];
/// Studs covered by one tile of the grid image (8 x 8 cells of one stud).
pub const GRID_TILE: f32 = 8.0;
/// NormalId of the faces across each local axis: (+, -).
const FACES: [(u32, u32); 3] = [(0, 3), (1, 4), (2, 5)];

struct Inst {
    class: usize,
    name: String,
    parent: i32,
    pos: Vec3,
    rot: Quat,
    size: Vec3,
    color: [u8; 3],
    transparency: f32,
    /// Texture only: the NormalId of its face.
    face: u32,
}

#[derive(Default)]
pub struct Stats {
    pub instances: usize,
    pub approx: usize,
    /// Unions exported as their source parts (not cut).
    pub unions: usize,
    /// Unions exported already cut into blocks.
    pub cut: usize,
    pub textures: usize,
}

/// What is left of the box `lo..hi` after taking `bmin..bmax` out of it: up
/// to six smaller boxes around the hole.
fn subtract_box(mut lo: Vec3, mut hi: Vec3, bmin: Vec3, bmax: Vec3, out: &mut Vec<(Vec3, Vec3)>) {
    const E: f32 = 1e-4;
    if (0..3).any(|k| bmin[k] >= hi[k] - E || bmax[k] <= lo[k] + E) {
        out.push((lo, hi));
        return;
    }
    for k in 0..3 {
        if bmin[k] > lo[k] + E {
            let mut h = hi;
            h[k] = bmin[k];
            out.push((lo, h));
            lo[k] = bmin[k];
        }
        if bmax[k] < hi[k] - E {
            let mut l = lo;
            l[k] = bmax[k];
            out.push((l, hi));
            hi[k] = bmax[k];
        }
    }
}

/// Does it have the outline of a rounded or pointed door?
fn arched(p: &Part) -> bool {
    p.merged.is_none() && p.open.is_some() && matches!(p.shape, Shape::Mesh(_))
}

/// The source parts of a union, split into solid and negative ones. `false`
/// when one of them is itself a union (a negative one) or a negative part
/// that is not a block.
fn leaves(t: &Tree, pos: &mut Vec<(String, Part)>, neg: &mut Vec<Part>) -> bool {
    match &t.kind {
        Kind::Part(p) => {
            if arched(p) && p.negative {
                // An arch, as blocks one over the other.
                neg.extend(crate::doors::bands(p));
                return true;
            }
            if p.merged.is_some() || (p.negative && !matches!(p.shape, Shape::Block)) {
                return false;
            }
            if p.negative {
                neg.push(p.clone());
            } else {
                pos.push((t.name.clone(), p.clone()));
            }
            true
        }
        _ => t.children.iter().all(|c| leaves(c, pos, neg)),
    }
}

struct Ctx {
    insts: Vec<Inst>,
    scale: f32,
    stats: Stats,
}

impl Ctx {
    fn push(&mut self, class: usize, name: &str, parent: i32) -> i32 {
        self.insts.push(Inst {
            class,
            name: name.to_string(),
            parent,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            size: Vec3::ONE,
            color: [163, 162, 165],
            transparency: 0.0,
            face: 0,
        });
        self.insts.len() as i32 - 1
    }

    /// Exports a union already cut, when every cut is a block lined up with
    /// the blocks it runs into. Returns `false` (and exports nothing) if not.
    fn cut_union(&mut self, name: &str, p: &Part, parent: i32) -> bool {
        let (mut pos, mut neg) = (Vec::new(), Vec::new());
        for t in union_sources(p) {
            if !leaves(&t, &mut pos, &mut neg) {
                return false;
            }
        }
        let mut plan: Vec<Option<Vec<(Vec3, Vec3)>>> = Vec::new();
        for (_, sp) in &pos {
            let hits: Vec<&Part> = neg.iter().filter(|n| boxes_overlap(sp, n)).collect();
            if hits.is_empty() {
                plan.push(None);
                continue;
            }
            if !matches!(sp.shape, Shape::Block) {
                return false;
            }
            let inv = sp.rot.inverse();
            let mut boxes = vec![(-sp.size * 0.5, sp.size * 0.5)];
            for n in hits {
                // The cut, seen from the block: it has to lie along its axes.
                let m = Mat3::from_quat((inv * n.rot).normalize());
                let cols = [m.x_axis.abs(), m.y_axis.abs(), m.z_axis.abs()];
                if cols.iter().any(|c| c.max_element() < 0.9995) {
                    return false;
                }
                let half = (cols[0] * n.size.x + cols[1] * n.size.y + cols[2] * n.size.z) * 0.5;
                let c = inv * (n.pos - sp.pos);
                let mut next = Vec::new();
                for (lo, hi) in boxes {
                    subtract_box(lo, hi, c - half, c + half, &mut next);
                }
                boxes = next;
            }
            plan.push(Some(boxes));
        }
        self.stats.cut += 1;
        let id = self.push(MODEL, name, parent);
        for ((n, sp), boxes) in pos.iter().zip(plan) {
            match boxes {
                None => self.part(n, sp, id),
                Some(boxes) => {
                    for (lo, hi) in boxes {
                        let piece = Part { pos: sp.pos + sp.rot * ((lo + hi) * 0.5), size: hi - lo, ..sp.clone() };
                        self.part(n, &piece, id);
                    }
                }
            }
        }
        true
    }

    fn part(&mut self, name: &str, p: &Part, parent: i32) {
        if p.merged.is_some() && !p.negative && self.cut_union(name, p, parent) {
            return;
        }
        if let Some(m) = &p.merged {
            // Union: exports the source parts, repositioned, inside a Model.
            self.stats.unions += 1;
            let id = self.push(MODEL, name, parent);
            let s = p.size / m.size0;
            for src in &m.sources {
                let mut t = src.clone();
                t.each_part_mut(&mut |sp| crate::scene::place_source(sp, p, s));
                self.tree(&t, id);
            }
            if p.negative {
                // A whole negative union: marks every part as negative.
                let from = id as usize + 1;
                for i in &mut self.insts[from..] {
                    if i.class <= WEDGE {
                        i.transparency = 0.6;
                    }
                }
            }
            return;
        }
        if arched(p) && !p.negative {
            // The leaf or the glass of a rounded door, also as blocks.
            let id = self.push(MODEL, name, parent);
            for b in crate::doors::bands(p) {
                self.part(name, &b, id);
            }
            return;
        }
        let class = match p.shape {
            Shape::Wedge => WEDGE,
            Shape::Block => PART,
            Shape::Mesh(_) => {
                self.stats.approx += 1;
                PART
            }
        };
        let id = self.push(class, name, parent) as usize;
        let scale = self.scale;
        let inst = &mut self.insts[id];
        inst.pos = p.pos * scale;
        inst.rot = p.rot.normalize();
        inst.size = (p.size * scale).max(Vec3::splat(0.001));
        inst.color = p.color;
        if p.negative {
            inst.transparency = 0.6;
            inst.color = [255, 90, 90];
            inst.name = trf!("{name} (negative)", "{name} (negativa)");
        }
    }

    fn tree(&mut self, t: &Tree, parent: i32) {
        if !t.visible {
            return;
        }
        match &t.kind {
            Kind::Part(p) => self.part(&t.name, p, parent),
            Kind::Model | Kind::Folder => {
                let class = if matches!(t.kind, Kind::Model) { MODEL } else { FOLDER };
                let id = self.push(class, &t.name, parent);
                for c in &t.children {
                    self.tree(c, id);
                }
            }
        }
    }
}

// ---- encoding -------------------------------------------------------------

fn string(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u32).to_le_bytes());
    out.extend(s.as_bytes());
}

/// Writes 4-byte integers as interleaved big-endian (all the first bytes,
/// then all the second bytes...).
fn interleave(out: &mut Vec<u8>, values: &[u32]) {
    for shift in [24, 16, 8, 0] {
        out.extend(values.iter().map(|v| (v >> shift) as u8));
    }
}

fn zigzag(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

fn ints(out: &mut Vec<u8>, values: &[i32]) {
    let t: Vec<u32> = values.iter().map(|v| zigzag(*v)).collect();
    interleave(out, &t);
}

/// Referents: accumulated differences, then zigzag + interleaved.
fn referents(out: &mut Vec<u8>, values: &[i32]) {
    let mut prev = 0;
    let deltas: Vec<i32> = values
        .iter()
        .map(|v| {
            let d = v - prev;
            prev = *v;
            d
        })
        .collect();
    ints(out, &deltas);
}

/// Float in Roblox's format: sign bit rotated to the end.
fn floats(out: &mut Vec<u8>, values: &[f32]) {
    let t: Vec<u32> = values.iter().map(|v| v.to_bits().rotate_left(1)).collect();
    interleave(out, &t);
}

/// Simple, greedy LZ4 compression (block format).
fn lz4(src: &[u8]) -> Vec<u8> {
    fn emit(out: &mut Vec<u8>, lit: &[u8], m: Option<(usize, usize)>) {
        let ll = lit.len();
        let ml = m.map_or(0, |(_, l)| l - 4);
        out.push(((ll.min(15) as u8) << 4) | ml.min(15) as u8);
        let ext = |out: &mut Vec<u8>, mut r: usize| {
            while r >= 255 {
                out.push(255);
                r -= 255;
            }
            out.push(r as u8);
        };
        if ll >= 15 {
            ext(out, ll - 15);
        }
        out.extend_from_slice(lit);
        if let Some((off, _)) = m {
            out.extend((off as u16).to_le_bytes());
            if ml >= 15 {
                ext(out, ml - 15);
            }
        }
    }
    let n = src.len();
    let mut out = Vec::with_capacity(n / 2 + 16);
    let mut table = vec![0u32; 1 << 14];
    let mut anchor = 0;
    let mut i = 0;
    if n > 12 {
        let limit = n - 12;
        while i < limit {
            let seq = u32::from_le_bytes([src[i], src[i + 1], src[i + 2], src[i + 3]]);
            let h = (seq.wrapping_mul(2654435761) >> 18) as usize;
            let cand = table[h] as usize;
            table[h] = (i + 1) as u32;
            if cand > 0 {
                let c = cand - 1;
                if i - c <= 65535 && src[c..c + 4] == src[i..i + 4] {
                    let max = n - 5 - i;
                    let mut len = 4;
                    while len < max && src[c + len] == src[i + len] {
                        len += 1;
                    }
                    emit(&mut out, &src[anchor..i], Some((i - c, len)));
                    i += len;
                    anchor = i;
                    continue;
                }
            }
            i += 1;
        }
    }
    emit(&mut out, &src[anchor..], None);
    out
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    let comp = lz4(data);
    out.extend(name);
    out.extend((comp.len() as u32).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(comp);
}

fn prop_header(class: usize, name: &str, ty: u8) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend((class as u32).to_le_bytes());
    string(&mut d, name);
    d.push(ty);
    d
}

/// `texture`: content id of the grid image ("rbxassetid://..."), put on the
/// faces of every solid part that are at least one stud wide.
pub fn write(trees: &[Tree], scale: f32, texture: Option<&str>) -> (Vec<u8>, Stats) {
    let mut ctx = Ctx { insts: Vec::new(), scale, stats: Stats::default() };
    let root = ctx.push(MODEL, "Greybox", -1);
    for t in trees {
        ctx.tree(t, root);
    }
    if texture.is_some() {
        for id in 0..ctx.insts.len() {
            let (class, size, solid) = (ctx.insts[id].class, ctx.insts[id].size, ctx.insts[id].transparency == 0.0);
            if class > WEDGE || !solid {
                continue;
            }
            for (axis, (plus, minus)) in FACES.iter().enumerate() {
                let (a, b) = (size[(axis + 1) % 3], size[(axis + 2) % 3]);
                if a.min(b) < 1.0 {
                    continue;
                }
                for face in [*plus, *minus] {
                    let t = ctx.push(TEXTURE, "Grid", id as i32) as usize;
                    ctx.insts[t].face = face;
                    ctx.stats.textures += 1;
                }
            }
        }
    }
    let insts = &ctx.insts;
    let mut stats = ctx.stats;
    stats.instances = insts.len() - 1 - stats.textures;

    // Only the classes actually used go into the file, with compact ids.
    let used: Vec<usize> = (0..CLASS_NAMES.len()).filter(|c| insts.iter().any(|i| i.class == *c)).collect();

    let mut out = Vec::new();
    out.extend(b"<roblox!\x89\xff\x0d\x0a\x1a\x0a");
    out.extend(0u16.to_le_bytes());
    out.extend((used.len() as u32).to_le_bytes());
    out.extend((insts.len() as u32).to_le_bytes());
    out.extend([0u8; 8]);

    let members = |class: usize| -> Vec<usize> { (0..insts.len()).filter(|i| insts[*i].class == class).collect() };

    for (cid, class) in used.iter().enumerate() {
        let ids = members(*class);
        let mut d = Vec::new();
        d.extend((cid as u32).to_le_bytes());
        string(&mut d, CLASS_NAMES[*class]);
        d.push(0);
        d.extend((ids.len() as u32).to_le_bytes());
        referents(&mut d, &ids.iter().map(|i| *i as i32).collect::<Vec<_>>());
        chunk(&mut out, b"INST", &d);
    }

    for (cid, class) in used.iter().enumerate() {
        let ids = members(*class);
        let list: Vec<&Inst> = ids.iter().map(|i| &insts[*i]).collect();

        let mut d = prop_header(cid, "Name", 0x01);
        for i in &list {
            string(&mut d, &i.name);
        }
        chunk(&mut out, b"PROP", &d);

        if *class == TEXTURE {
            let mut d = prop_header(cid, "Texture", 0x01);
            for _ in &list {
                string(&mut d, texture.unwrap_or_default());
            }
            chunk(&mut out, b"PROP", &d);

            let mut d = prop_header(cid, "Face", 0x12);
            interleave(&mut d, &list.iter().map(|i| i.face).collect::<Vec<_>>());
            chunk(&mut out, b"PROP", &d);

            for name in ["StudsPerTileU", "StudsPerTileV"] {
                let mut d = prop_header(cid, name, 0x04);
                floats(&mut d, &vec![GRID_TILE * scale; list.len()]);
                chunk(&mut out, b"PROP", &d);
            }
            continue;
        }
        if *class > WEDGE {
            continue;
        }

        let mut d = prop_header(cid, "Anchored", 0x02);
        d.extend(list.iter().map(|_| 1u8));
        chunk(&mut out, b"PROP", &d);

        let mut d = prop_header(cid, "CFrame", 0x10);
        for i in &list {
            let m = Mat3::from_quat(i.rot);
            d.push(0);
            for r in 0..3 {
                let row = m.row(r);
                for v in [row.x, row.y, row.z] {
                    d.extend(v.to_le_bytes());
                }
            }
        }
        for axis in 0..3 {
            floats(&mut d, &list.iter().map(|i| i.pos[axis]).collect::<Vec<_>>());
        }
        chunk(&mut out, b"PROP", &d);

        let mut d = prop_header(cid, "size", 0x0E);
        for axis in 0..3 {
            floats(&mut d, &list.iter().map(|i| i.size[axis]).collect::<Vec<_>>());
        }
        chunk(&mut out, b"PROP", &d);

        let mut d = prop_header(cid, "Color3uint8", 0x1A);
        for ch in 0..3 {
            d.extend(list.iter().map(|i| i.color[ch]));
        }
        chunk(&mut out, b"PROP", &d);

        let mut d = prop_header(cid, "Transparency", 0x04);
        floats(&mut d, &list.iter().map(|i| i.transparency).collect::<Vec<_>>());
        chunk(&mut out, b"PROP", &d);

        // Material = SmoothPlastic (272); smooth surfaces.
        for (name, value) in [("Material", 272u32), ("TopSurface", 0), ("BottomSurface", 0)] {
            let mut d = prop_header(cid, name, 0x12);
            interleave(&mut d, &vec![value; list.len()]);
            chunk(&mut out, b"PROP", &d);
        }
    }

    let mut d = vec![0u8];
    d.extend((insts.len() as u32).to_le_bytes());
    referents(&mut d, &(0..insts.len() as i32).collect::<Vec<_>>());
    referents(&mut d, &insts.iter().map(|i| i.parent).collect::<Vec<_>>());
    chunk(&mut out, b"PRNT", &d);

    out.extend(b"END\0");
    out.extend(0u32.to_le_bytes());
    out.extend(9u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(b"</roblox>");
    (out, stats)
}
