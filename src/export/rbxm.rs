//! Roblox binary model (.rbxm): the map as a blockout, made only of Part and
//! WedgePart, in Models and Folders, with a grid Texture on their faces.
//!
//! Nothing here tries to look like the real thing: that goes as GLB or FBX and
//! takes the place of the boxes in Studio. An edited mesh or an imported model
//! is a single box as big as it is, a gradient is a single color, and the
//! materials are left out unless they are asked for.
//!
//! What matters to walk around the map stays: a union comes out cut, each
//! block split into the smaller ones left around the holes, so a stairwell or
//! a doorway is open. A round hole that is not a door is as big as its box, and
//! one that is not lined up with what it cuts is left out.

use crate::import::around;
use crate::scene::{boxes_overlap, union_sources, Kind, Part, Shape, Tree, DEFAULT_COLOR};
use super::RbxMat;
use glam::{Mat3, Quat, Vec3};
use std::collections::HashMap;

const PART: usize = 0;
const WEDGE: usize = 1;
const MODEL: usize = 2;
const FOLDER: usize = 3;
const TEXTURE: usize = 4;
const CLASS_NAMES: [&str; 5] = ["Part", "WedgePart", "Model", "Folder", "Texture"];
/// The grid of the Baseplate of Roblox Studio: 8 x 8 cells of one stud, white
/// on nothing. Anyone can see it, so nothing has to be uploaded.
const GRID: &str = "rbxassetid://6372755229";
/// It goes on in black and faint, which is how the grid looks in the app.
const GRID_CLEAR: f32 = 0.8;
/// Studs covered by one tile of the grid.
const GRID_TILE: f32 = 8.0;
/// `Enum.Material.SmoothPlastic`, the one of the plain parts.
pub const PLAIN: u32 = 272;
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
    /// `Enum.Material`; the plain parts are smooth plastic.
    material: u32,
    variant: String,
    /// Texture only: the NormalId of its face.
    face: u32,
}

#[derive(Default)]
pub struct Stats {
    pub parts: usize,
    /// Boxes in the place of something with another shape.
    pub approx: usize,
    /// Holes that are not lined up with what they cut.
    pub closed: usize,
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

/// Is there anything solid to show in it?
fn solid(t: &Tree) -> bool {
    t.visible
        && match &t.kind {
            Kind::Part(p) => !p.negative,
            _ => t.children.iter().any(solid),
        }
}

/// A part that cuts, and whether it is a block and not only the box of one.
type Cut = (Part, bool);

/// The source parts of a union, split into the solid ones and the ones that
/// cut. All of them end up as blocks or wedges, except for rounded doors.
fn leaves(t: &Tree, pos: &mut Vec<(String, Part)>, neg: &mut Vec<Cut>, approx: &mut usize) {
    let Kind::Part(p) = &t.kind else {
        return t.children.iter().for_each(|c| leaves(c, pos, neg, approx));
    };
    let boxed = || Part { shape: Shape::Block, merged: None, open: None, ..p.clone() };
    if p.negative {
        if arched(p) {
            // An arch, as blocks one over the other.
            neg.extend(crate::doors::bands(p).into_iter().map(|b| (b, true)));
        } else {
            neg.push((boxed(), p.merged.is_none() && matches!(p.shape, Shape::Block)));
        }
    } else if p.merged.is_some() {
        union_sources(p).iter().for_each(|c| leaves(c, pos, neg, approx));
    } else if let Some(b) = wall(p) {
        pos.extend(b.into_iter().map(|q| (t.name.clone(), q)));
    } else if matches!(p.shape, Shape::Mesh(_)) && !arched(p) {
        *approx += 1;
        pos.push((t.name.clone(), boxed()));
    } else {
        pos.push((t.name.clone(), p.clone()));
    }
}

/// A wall that meets another one at an angle, as blocks and wedges.
fn wall(p: &Part) -> Option<Vec<Part>> {
    p.wall.and_then(|_| crate::walls::bricks(p))
}

/// The box to cut out of a block, seen from the block. `None` when it does not
/// lie along its sides.
fn along(block: &Part, n: &Part) -> Option<(Vec3, Vec3)> {
    let inv = block.rot.inverse();
    let m = Mat3::from_quat((inv * n.rot).normalize());
    let cols = [m.x_axis.abs(), m.y_axis.abs(), m.z_axis.abs()];
    if cols.iter().any(|c| c.max_element() < 0.9995) {
        return None;
    }
    let half = (cols[0] * n.size.x + cols[1] * n.size.y + cols[2] * n.size.z) * 0.5;
    let c = inv * (n.pos - block.pos);
    Some((c - half, c + half))
}

struct Ctx<'a> {
    mats: &'a HashMap<String, RbxMat>,
    insts: Vec<Inst>,
    scale: f32,
    stats: Stats,
}

impl Ctx<'_> {
    fn push(&mut self, class: usize, name: &str, parent: i32) -> i32 {
        self.insts.push(Inst {
            class,
            name: name.to_string(),
            parent,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            size: Vec3::ONE,
            color: DEFAULT_COLOR,
            transparency: 0.0,
            material: PLAIN,
            variant: String::new(),
            face: 0,
        });
        self.insts.len() as i32 - 1
    }

    /// Several parts in a Model, or the only one there is by itself.
    fn several(&mut self, name: &str, list: Vec<(String, Part)>, parent: i32) {
        match &list[..] {
            [] => {}
            [(_, one)] => self.part(name, one, parent),
            _ => {
                let id = self.push(MODEL, name, parent);
                list.iter().for_each(|(n, p)| self.part(n, p, id));
            }
        }
    }

    /// A union as the blocks that are left of it.
    fn union(&mut self, name: &str, p: &Part, parent: i32) {
        let (mut pos, mut neg) = (Vec::new(), Vec::new());
        for t in union_sources(p) {
            leaves(&t, &mut pos, &mut neg, &mut self.stats.approx);
        }
        // Holes that ran into something, and the ones that got to cut it.
        let (mut hit, mut open) = (vec![false; neg.len()], vec![false; neg.len()]);
        let mut out = Vec::new();
        for (n, mut sp) in pos {
            // It may have been painted after it was made.
            sp.paint_like(p);
            let hits: Vec<usize> = (0..neg.len()).filter(|i| boxes_overlap(&sp, &neg[*i].0)).collect();
            hits.iter().for_each(|i| hit[*i] = true);
            if !matches!(sp.shape, Shape::Block) {
                out.push((n, sp));
                continue;
            }
            let whole = (-sp.size * 0.5, sp.size * 0.5);
            let (mut boxes, mut exact) = (vec![whole], true);
            for i in hits {
                let Some((lo, hi)) = along(&sp, &neg[i].0) else { continue };
                open[i] = true;
                exact &= neg[i].1;
                let mut next = Vec::new();
                boxes.iter().for_each(|b| subtract_box(b.0, b.1, lo, hi, &mut next));
                boxes = next;
            }
            if boxes.is_empty() && !exact {
                // The box of the hole is bigger than the hole.
                boxes = vec![whole];
            }
            out.extend(boxes.into_iter().map(|(lo, hi)| (n.clone(), Part { pos: sp.pos + sp.rot * ((lo + hi) * 0.5), size: hi - lo, ..sp.clone() })));
        }
        self.stats.closed += hit.iter().zip(&open).filter(|(hit, open)| **hit && !**open).count();
        self.several(name, out, parent);
    }

    /// The color a part is seen with.
    fn color(&self, p: &Part) -> [u8; 3] {
        let own = p.mat.as_ref().filter(|s| !s.tint).and_then(|s| self.mats.get(&s.id)?.own);
        own.unwrap_or(p.color)
    }

    fn part(&mut self, name: &str, p: &Part, parent: i32) {
        // What cuts is already out of what it cuts.
        if p.negative {
            return;
        }
        if p.merged.is_some() {
            return self.union(name, p, parent);
        }
        if let Some(list) = if arched(p) { Some(crate::doors::bands(p)) } else { wall(p) } {
            return self.several(name, list.into_iter().map(|b| (name.to_string(), b)).collect(), parent);
        }
        let color = self.color(p);
        if matches!(p.shape, Shape::Mesh(_)) {
            return self.stand_in(name, &Part { color, ..Part::block(p.pos, p.size, color) }, p.rot, parent);
        }
        let id = self.put(if matches!(p.shape, Shape::Wedge) { WEDGE } else { PART }, name, p, parent);
        let inst = &mut self.insts[id];
        inst.color = color;
        if let Some(m) = p.mat.as_ref().and_then(|s| self.mats.get(&s.id)) {
            inst.material = m.token;
            inst.variant = m.variant.clone();
            inst.transparency = 1.0 - m.alpha;
        }
    }

    fn put(&mut self, class: usize, name: &str, p: &Part, parent: i32) -> usize {
        let id = self.push(class, name, parent) as usize;
        let scale = self.scale;
        let inst = &mut self.insts[id];
        inst.pos = p.pos * scale;
        inst.rot = p.rot.normalize();
        inst.size = (p.size * scale).max(Vec3::splat(0.001));
        inst.color = p.color;
        id
    }

    /// A plain box in the place of something more complex.
    fn stand_in(&mut self, name: &str, p: &Part, rot: Quat, parent: i32) {
        self.stats.approx += 1;
        self.put(PART, name, &Part { rot, ..p.clone() }, parent);
    }

    /// Is it a model from another program, in several meshes? A single box
    /// stands for all of it.
    fn import(&mut self, t: &Tree, parent: i32) -> bool {
        let mut parts = Vec::new();
        for c in t.children.iter().filter(|c| c.visible) {
            match &c.kind {
                Kind::Part(p) if matches!(&p.shape, Shape::Mesh(m) if m.skin.is_some()) && !p.negative => parts.push(p),
                _ => return false,
            }
        }
        let Some(s) = around(&parts) else { return false };
        let color = self.color(parts[0]);
        let color = if parts.iter().all(|p| self.color(p) == color) { color } else { DEFAULT_COLOR };
        self.stand_in(&t.name, &Part::block(s.pos, s.size, color), s.rot, parent);
        true
    }

    fn tree(&mut self, t: &Tree, parent: i32) {
        if !solid(t) {
            return;
        }
        match &t.kind {
            Kind::Part(p) => self.part(&t.name, p, parent),
            Kind::Model if self.import(t, parent) => {}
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

/// `texture`: content id of the user's own image ("rbxassetid://...") for the
/// faces of the parts, instead of the grid of Roblox.
pub fn write(trees: &[Tree], scale: f32, texture: Option<&str>, mats: &HashMap<String, RbxMat>) -> (Vec<u8>, Stats) {
    let mut ctx = Ctx { mats, insts: Vec::new(), scale, stats: Stats::default() };
    let root = ctx.push(MODEL, "Greybox", -1);
    for t in trees {
        ctx.tree(t, root);
    }
    for id in 0..ctx.insts.len() {
        let i = &ctx.insts[id];
        // A material takes the place of the grid.
        let (class, size, plain) = (i.class, i.size, i.transparency == 0.0 && i.material == PLAIN && i.variant.is_empty());
        if class > WEDGE {
            continue;
        }
        ctx.stats.parts += 1;
        for (axis, (plus, minus)) in FACES.iter().enumerate().filter(|_| plain) {
            // Less than a cell wide it would only be noise.
            let (a, b) = (size[(axis + 1) % 3], size[(axis + 2) % 3]);
            if a.min(b) < 1.0 {
                continue;
            }
            for face in [*plus, *minus] {
                let t = ctx.push(TEXTURE, "Grid", id as i32) as usize;
                ctx.insts[t].face = face;
            }
        }
    }
    let Ctx { insts, stats, .. } = ctx;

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
                string(&mut d, texture.unwrap_or(GRID));
            }
            chunk(&mut out, b"PROP", &d);

            // An image of the user's already has its own colors.
            if texture.is_none() {
                let mut d = prop_header(cid, "Color3", 0x0C);
                for _ in 0..3 {
                    floats(&mut d, &vec![0.0; list.len()]);
                }
                chunk(&mut out, b"PROP", &d);

                let mut d = prop_header(cid, "Transparency", 0x04);
                floats(&mut d, &vec![GRID_CLEAR; list.len()]);
                chunk(&mut out, b"PROP", &d);
            }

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

        let mut d = prop_header(cid, "Material", 0x12);
        interleave(&mut d, &list.iter().map(|i| i.material).collect::<Vec<_>>());
        chunk(&mut out, b"PROP", &d);
        if list.iter().any(|i| !i.variant.is_empty()) {
            let mut d = prop_header(cid, "MaterialVariantSerialized", 0x01);
            for i in &list {
                string(&mut d, &i.variant);
            }
            chunk(&mut out, b"PROP", &d);
        }
        // Smooth surfaces.
        for name in ["TopSurface", "BottomSurface"] {
            let mut d = prop_header(cid, name, 0x12);
            interleave(&mut d, &vec![0; list.len()]);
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
