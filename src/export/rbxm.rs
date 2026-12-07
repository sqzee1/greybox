//! Roblox binary model (.rbxm): Part, WedgePart, Model and Folder.
//!
//! Blocks, ramps, cylinders and spheres map straight to Roblox parts. Even
//! regular prisms (hexagon, octagon) and triangles are rebuilt out of blocks
//! and wedges inside a Model. Edited meshes, cones and odd prisms have no Part
//! equivalent: they become a block the size of their bounding box. Unions
//! become a Model with the source parts (negative ones come out translucent,
//! ready for Union/Negate in Studio).

use crate::mesh::{regular_aspect, regular_width, ROUND_SIDES};
use crate::scene::{Kind, Part, Shape, Tree};
use glam::{Mat3, Quat, Vec3};

const PART: usize = 0;
const WEDGE: usize = 1;
const MODEL: usize = 2;
const FOLDER: usize = 3;
const CLASS_NAMES: [&str; 4] = ["Part", "WedgePart", "Model", "Folder"];

struct Inst {
    class: usize,
    name: String,
    parent: i32,
    pos: Vec3,
    rot: Quat,
    size: Vec3,
    color: [u8; 3],
    transparency: f32,
    /// Roblox `PartType`: 0 = Ball, 1 = Block, 2 = Cylinder.
    shape: u32,
}

const BALL: u32 = 0;
const BLOCK: u32 = 1;
const CYLINDER: u32 = 2;

#[derive(Default)]
pub struct Stats {
    pub instances: usize,
    pub approx: usize,
    pub unions: usize,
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
            shape: BLOCK,
        });
        self.insts.len() as i32 - 1
    }

    fn part(&mut self, name: &str, p: &Part, parent: i32) {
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
        let round = (p.size.x - p.size.z).abs() <= 1e-3 * p.size.x.max(p.size.z);
        match p.shape {
            Shape::Wedge => self.leaf(WEDGE, BLOCK, name, p, parent, Vec3::ZERO, Quat::IDENTITY, p.size),
            Shape::Block | Shape::Prism(4) => self.leaf(PART, BLOCK, name, p, parent, Vec3::ZERO, Quat::IDENTITY, p.size),
            Shape::Sphere => {
                if !round || (p.size.x - p.size.y).abs() > 1e-3 * p.size.x {
                    self.stats.approx += 1;
                }
                self.leaf(PART, BALL, name, p, parent, Vec3::ZERO, Quat::IDENTITY, p.size);
            }
            // Roblox cylinders lie along their X axis: stand it up.
            Shape::Prism(n) if n >= ROUND_SIDES => {
                if !round {
                    self.stats.approx += 1;
                }
                let up = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
                self.leaf(PART, CYLINDER, name, p, parent, Vec3::ZERO, up, Vec3::new(p.size.y, p.size.x, p.size.z));
            }
            // Triangle: two wedges back to back, standing on their sides.
            Shape::Prism(3) => {
                let id = self.push(MODEL, name, parent);
                let size = Vec3::new(p.size.y, p.size.x * 0.5, p.size.z);
                for side in [1.0_f32, -1.0] {
                    let rot = Quat::from_mat3(&Mat3::from_cols(Vec3::new(0.0, -side, 0.0), Vec3::new(side, 0.0, 0.0), Vec3::Z));
                    self.leaf(WEDGE, BLOCK, name, p, id, Vec3::new(side * p.size.x * 0.25, 0.0, 0.0), rot, size);
                }
            }
            // Regular prism with an even number of sides: one block per pair of opposite sides.
            Shape::Prism(n) if n % 2 == 0 && (p.size.z / p.size.x - regular_aspect(n)).abs() < 2e-3 => {
                let id = self.push(MODEL, name, parent);
                let step = std::f32::consts::PI / n as f32;
                // Distance from the center to a corner of the base.
                let radius = p.size.x / regular_width(n);
                let size = Vec3::new(2.0 * radius * step.sin(), p.size.y, 2.0 * radius * step.cos());
                for j in 0..n / 2 {
                    let normal = std::f32::consts::FRAC_PI_2 + step + 2.0 * step * (j as f32 + 0.5);
                    let rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 - normal);
                    self.leaf(PART, BLOCK, name, p, id, Vec3::ZERO, rot, size);
                }
            }
            _ => {
                self.stats.approx += 1;
                self.leaf(PART, BLOCK, name, p, parent, Vec3::ZERO, Quat::IDENTITY, p.size);
            }
        }
    }

    /// One Roblox part placed inside `p`: `offset` and `rot` are in the part's own space.
    #[allow(clippy::too_many_arguments)]
    fn leaf(&mut self, class: usize, shape: u32, name: &str, p: &Part, parent: i32, offset: Vec3, rot: Quat, size: Vec3) {
        let id = self.push(class, name, parent) as usize;
        let scale = self.scale;
        let base = p.rot.normalize();
        let inst = &mut self.insts[id];
        inst.shape = shape;
        inst.pos = (p.pos + base * offset) * scale;
        inst.rot = (base * rot).normalize();
        inst.size = (size * scale).max(Vec3::splat(0.001));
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

pub fn write(trees: &[Tree], scale: f32) -> (Vec<u8>, Stats) {
    let mut ctx = Ctx { insts: Vec::new(), scale, stats: Stats::default() };
    let root = ctx.push(MODEL, "Greybox", -1);
    for t in trees {
        ctx.tree(t, root);
    }
    let insts = &ctx.insts;
    let mut stats = ctx.stats;
    stats.instances = insts.len() - 1;

    // Only the classes actually used go into the file, with compact ids.
    let used: Vec<usize> = (0..4).filter(|c| insts.iter().any(|i| i.class == *c)).collect();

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

        if *class == PART {
            let mut d = prop_header(cid, "shape", 0x12);
            interleave(&mut d, &list.iter().map(|i| i.shape).collect::<Vec<_>>());
            chunk(&mut out, b"PROP", &d);
        }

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
