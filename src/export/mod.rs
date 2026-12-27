//! Export to FBX, glTF/GLB, OBJ and RBXM.

mod each;
mod fbx;
mod gltf;
mod obj;
mod rbxm;

use crate::materials::{self, Library, RawMat};
use crate::paint::Gradient;
use crate::scene::{Kind, Part, Tree, DEFAULT_COLOR};
use glam::{Quat, Vec2, Vec3};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Fbx,
    Glb,
    Gltf,
    Obj,
    Rbxm,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Fbx, Format::Glb, Format::Gltf, Format::Obj, Format::Rbxm];

    pub fn ext(self) -> &'static str {
        match self {
            Format::Fbx => "fbx",
            Format::Glb => "glb",
            Format::Gltf => "gltf",
            Format::Obj => "obj",
            Format::Rbxm => "rbxm",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Fbx => "FBX (Unreal, Unity, Blender)",
            Format::Glb => tr!("GLB (binary glTF)", "GLB (glTF binário)"),
            Format::Gltf => "glTF (+ .bin)",
            Format::Obj => "OBJ (+ .mtl)",
            Format::Rbxm => "RBXM (Roblox Studio)",
        }
    }

    pub fn from_ext(ext: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.ext().eq_ignore_ascii_case(ext))
    }
}

/// What a part looks like: its color, and its material and whether the color
/// goes over it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Paint {
    pub color: [u8; 3],
    pub mat: Option<(u32, bool)>,
    /// Which of the gradients, for a part with no material.
    pub grad: Option<usize>,
}

/// All the looks of what is being exported, each one once.
#[derive(Default)]
pub struct Paints {
    pub list: Vec<Paint>,
    pub grads: Vec<Gradient>,
    /// Gradients over a material: they come out in a single color.
    pub flat: usize,
}

/// A material as the files keep it.
pub struct ExMat {
    pub paint: Paint,
    pub name: String,
    /// Color as numbers, for when there is no image.
    pub color: [f32; 3],
    pub alpha: f32,
    pub rough: f32,
    pub metal: f32,
    pub glow: [f32; 3],
    /// JPEG images: color, normal, shade + roughness + metal, own light, and
    /// roughness and metal by themselves.
    pub images: HashMap<Img, Vec<u8>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Img {
    Color,
    Normal,
    Orm,
    Glow,
    Rough,
    Metal,
}

impl Img {
    fn suffix(self) -> &'static str {
        match self {
            Img::Color => "color",
            Img::Normal => "normal",
            Img::Orm => "orm",
            Img::Glow => "emission",
            Img::Rough => "roughness",
            Img::Metal => "metallic",
        }
    }
}

impl ExMat {
    fn new(paint: Paint, raw: Option<RawMat>, grad: Option<Gradient>) -> ExMat {
        let c = paint.color.map(|c| c as f32 / 255.0);
        let mut out = ExMat { paint, name: mat_name(paint.color), color: c, alpha: 1.0, rough: 0.9, metal: 0.0, glow: [0.0; 3], images: HashMap::new() };
        if let Some(g) = grad {
            // A strip with its colors; the coordinates go along it.
            let mark = g.stops.iter().flat_map(|s| s.1.into_iter().chain((s.0 * 1000.0).to_bits().to_le_bytes())).fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
            out.name = format!("GB_gradient_{mark:08X}");
            out.color = [1.0; 3];
            let px: Vec<[u8; 4]> = (0..STRIP * 16).map(|i| g.at(((i % STRIP) as f32 + 0.5) / STRIP as f32)).map(|c| [c[0], c[1], c[2], 255]).collect();
            out.images.insert(Img::Color, materials::jpeg(STRIP, 16, &px));
            return out;
        }
        let tint = paint.mat.is_some_and(|m| m.1);
        let Some((raw, maps)) = raw.and_then(|r| r.maps().map(|m| (r, m))) else { return out };
        let clean: String = raw.id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        out.name = if tint { format!("GB_{clean}_{:02X}{:02X}{:02X}", paint.color[0], paint.color[1], paint.color[2]) } else { format!("GB_{clean}") };
        let l = raw.look;
        out.alpha = l.alpha;
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        // The numbers of the material go into the images, so every program shows the same.
        let shown = |p: [u8; 4]| -> [u8; 4] {
            let f = [p[0], p[1], p[2]].map(|v| v as f32 / 255.0);
            let k: [f32; 3] = if tint { c.map(|c| c * materials::shade(f, maps.avg)) } else { std::array::from_fn(|i| f[i] * l.color[i]) };
            [byte(k[0]), byte(k[1]), byte(k[2]), 255]
        };
        let color: Vec<[u8; 4]> = maps.color.iter().map(|p| shown(*p)).collect();
        let normal: Vec<[u8; 4]> = maps
            .detail
            .iter()
            .map(|d| {
                let v = Vec2::new(d[0] as f32 - 127.5, d[1] as f32 - 127.5) / 127.5 * l.relief;
                let n = Vec3::new(v.x, v.y, (1.0 - v.length_squared()).max(0.04).sqrt()).normalize();
                [byte(n.x * 0.5 + 0.5), byte(n.y * 0.5 + 0.5), byte(n.z * 0.5 + 0.5), 255]
            })
            .collect();
        let orm: Vec<[u8; 4]> = maps.color.iter().zip(&maps.detail).map(|(c, d)| [c[3], byte(d[2] as f32 / 255.0 * l.rough), byte(d[3] as f32 / 255.0 * l.metal), 255]).collect();
        let glow: Option<Vec<[u8; 4]>> = maps.glow.as_ref().filter(|_| l.glow > 0.0).map(|g| {
            g.iter()
                .map(|p| {
                    let k: [f32; 3] = if tint { c.map(|c| c * p[0].max(p[1]).max(p[2]) as f32 / 255.0) } else { std::array::from_fn(|i| p[i] as f32 / 255.0) };
                    [byte(k[0] * l.glow), byte(k[1] * l.glow), byte(k[2] * l.glow), 255]
                })
                .collect()
        });
        // An image of a single color is only a number.
        let flat = |v: &[[u8; 4]]| v.iter().all(|p| *p == v[0]);
        let f = |v: u8| v as f32 / 255.0;
        out.color = if flat(&color) { [f(color[0][0]), f(color[0][1]), f(color[0][2])] } else { [1.0; 3] };
        (out.rough, out.metal) = if flat(&orm) { (f(orm[0][1]), f(orm[0][2])) } else { (1.0, 1.0) };
        let mut put = |k: Img, px: &[[u8; 4]]| {
            if !flat(px) {
                out.images.insert(k, materials::jpeg(maps.w, maps.h, &materials::flipped(maps.w, px)));
            }
        };
        put(Img::Color, &color);
        put(Img::Normal, &normal);
        put(Img::Orm, &orm);
        put(Img::Rough, &orm.iter().map(|p| [p[1], p[1], p[1], 255]).collect::<Vec<_>>());
        put(Img::Metal, &orm.iter().map(|p| [p[2], p[2], p[2], 255]).collect::<Vec<_>>());
        if let Some(g) = &glow {
            put(Img::Glow, g);
            out.glow = if flat(g) { [f(g[0][0]), f(g[0][1]), f(g[0][2])] } else { [1.0; 3] };
        }
        out
    }

    pub fn file(&self, k: Img) -> String {
        format!("{}_{}.jpg", self.name, k.suffix())
    }

    /// Writes some of the images into a folder.
    fn save(&self, dir: &Path, which: &[Img]) -> std::io::Result<()> {
        for k in which {
            if let Some(data) = self.images.get(k) {
                std::fs::create_dir_all(dir)?;
                std::fs::write(dir.join(self.file(*k)), data)?;
            }
        }
        Ok(())
    }
}

/// Width of the image of a gradient.
const STRIP: u32 = 512;

/// Folder the images of an exported file go to, next to it.
fn images_dir(path: &Path) -> std::path::PathBuf {
    path.with_file_name(format!("{}_textures", path.file_stem().map_or("greybox".into(), |s| s.to_string_lossy())))
}

/// A part's mesh ready for export (local vertices already at the final scale).
pub struct ExMesh {
    pub pos: Vec3,
    pub rot: Quat,
    /// Which of the materials.
    pub mat: usize,
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
    /// Texture coordinates and normals, for each corner of each face.
    pub uvs: Vec<Vec2>,
    pub nrms: Vec<Vec3>,
    /// The normals change inside a face.
    pub smooth: bool,
}

fn face_normal(verts: &[Vec3], f: &[u32]) -> Vec3 {
    let mut n = Vec3::ZERO;
    for i in 0..f.len() {
        let a = verts[f[i] as usize];
        let b = verts[f[(i + 1) % f.len()] as usize];
        n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
    }
    let n = n.normalize_or_zero();
    if n == Vec3::ZERO {
        Vec3::Y
    } else {
        n
    }
}

impl ExMesh {
    /// The same picture the 3D view shows: the grid and the materials go by
    /// the place of the part, the models by their own coordinates.
    pub fn new(p: &Part, scale: f32, lib: &Library, paints: &mut Paints) -> ExMesh {
        let m = p.shape.mesh();
        let entry = p.mat.as_ref().and_then(|s| Some((s, lib.slot(&s.id)?)));
        let paint = match entry {
            Some((s, slot)) => {
                let tint = s.tint || lib.entry(slot).is_some_and(|e| !e.own_color());
                paints.flat += (tint && p.grad.is_some()) as usize;
                Paint { color: if tint { p.color } else { [255; 3] }, mat: Some((slot, tint)), grad: None }
            }
            None => Paint { color: p.color, mat: None, grad: None },
        };
        // A gradient is one more image, and says where each point is on it.
        let grad = p.grad.as_deref().filter(|_| entry.is_none());
        let paint = Paint {
            grad: grad.map(|g| {
                paints.grads.iter().position(|q| q.stops == g.stops).unwrap_or_else(|| {
                    paints.grads.push(g.clone());
                    paints.grads.len() - 1
                })
            }),
            ..paint
        };
        let mats = &mut paints.list;
        let mat = mats.iter().position(|q| *q == paint).unwrap_or_else(|| {
            mats.push(paint);
            mats.len() - 1
        });
        // Turn, tiles per stud and where the pattern starts.
        let (turn, k, from) = match entry {
            Some((s, slot)) => (s.turn.to_radians(), 1.0 / (lib.entry(slot).map_or(8.0, |e| e.mat.tile) * s.scale).max(0.01), p.rot.inverse() * p.pos),
            None => (0.0, 1.0, Vec3::ZERO),
        };
        let (sin, cos) = turn.sin_cos();
        let spin = |v: Vec2| Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
        let place = |n: Vec3, v: Vec3| {
            if let Some(g) = grad {
                return Vec2::new((0.5 + (v[g.axis()] + 0.5).clamp(0.0, 1.0) * (STRIP - 1) as f32) / STRIP as f32, 0.5);
            }
            let u = if n.y.abs() > 0.999 { Vec3::X } else { Vec3::Y.cross(n).normalize() };
            let w = n.cross(u);
            let v = v * p.size + from;
            spin(Vec2::new(v.dot(u), v.dot(w))) * k
        };
        let mut out = ExMesh {
            pos: p.pos * scale,
            rot: p.rot.normalize(),
            mat,
            verts: m.verts.iter().map(|v| *v * p.size * scale).collect(),
            faces: Vec::new(),
            uvs: Vec::new(),
            nrms: Vec::new(),
            smooth: false,
        };
        let corners: usize = m.faces.iter().map(|f| f.len()).sum();
        let skin = m.skin.as_ref().filter(|s| s.uv.len() == corners || s.nrm.len() == corners);
        let Some(skin) = skin else {
            for f in m.convex_faces(p.size) {
                let n = face_normal(&out.verts, &f);
                out.uvs.extend(f.iter().map(|i| place(n, m.verts[*i as usize])));
                out.nrms.extend(f.iter().map(|_| n));
                out.faces.push(f);
            }
            return out;
        };
        let (has_uv, has_nrm) = (skin.uv.len() == corners && entry.is_some(), skin.nrm.len() == corners);
        out.smooth = has_nrm;
        let own = entry.map_or(1.0, |(s, _)| 1.0 / s.scale.max(0.01));
        let inv = 1.0 / p.size.max(Vec3::splat(1e-6));
        let mut at = 0;
        for f in &m.faces {
            let flat = face_normal(&out.verts, f);
            let ring: Vec<u32> = (0..f.len() as u32).collect();
            let mut add = |c: &[u32]| {
                out.faces.push(c.iter().map(|i| f[*i as usize]).collect());
                for i in c {
                    let i = *i as usize;
                    out.uvs.push(if has_uv { spin(Vec2::from(skin.uv[at + i])) * own } else { place(flat, m.verts[f[i] as usize]) });
                    out.nrms.push(if has_nrm { (Vec3::from(skin.nrm[at + i].map(|v| v as f32)) * inv).normalize_or(flat) } else { flat });
                }
            };
            let pos = |i: u32| m.verts[f[i as usize] as usize] * p.size;
            if crate::mesh::is_convex(&ring, pos) {
                add(&ring);
            } else {
                crate::mesh::split_face(&ring, pos, |a, b, c| add(&[a, b, c]));
            }
            at += f.len();
        }
        out
    }

    pub fn tri_count(&self) -> usize {
        self.faces.iter().map(|f| f.len().saturating_sub(2)).sum()
    }
}

pub enum ExKind {
    Group(Vec<ExNode>),
    Mesh(ExMesh),
}

pub struct ExNode {
    pub name: String,
    pub kind: ExKind,
}

fn collect(trees: &[Tree], scale: f32, lib: &Library, mats: &mut Paints, out: &mut Vec<ExNode>) {
    for t in trees {
        if !t.visible {
            continue;
        }
        match &t.kind {
            Kind::Part(p) => {
                if p.negative {
                    continue;
                }
                out.push(ExNode { name: t.name.clone(), kind: ExKind::Mesh(ExMesh::new(p, scale, lib, mats)) });
            }
            _ => {
                let mut ch = Vec::new();
                collect(&t.children, scale, lib, mats, &mut ch);
                if !ch.is_empty() {
                    out.push(ExNode { name: t.name.clone(), kind: ExKind::Group(ch) });
                }
            }
        }
    }
}

fn mat_name(c: [u8; 3]) -> String {
    format!("GB_{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn count(nodes: &[ExNode]) -> (usize, usize) {
    let mut parts = 0;
    let mut tris = 0;
    for n in nodes {
        match &n.kind {
            ExKind::Group(ch) => {
                let (p, t) = count(ch);
                parts += p;
                tris += t;
            }
            ExKind::Mesh(m) => {
                parts += 1;
                tris += m.tri_count();
            }
        }
    }
    (parts, tris)
}

/// What only an .rbxm has to choose.
#[derive(Clone, Copy, Default)]
pub struct Rbx<'a> {
    /// Asset id of the user's own image for the parts; empty: the grid that
    /// Roblox Studio already has.
    pub texture: &'a str,
    /// The materials of Roblox closest to the ones of the parts, instead of
    /// everything in greybox.
    pub materials: bool,
}

/// Turns what the user typed (a number, a link or "rbxassetid://...") into a
/// Roblox content id. `None` when there is no number in it.
pub fn rbx_asset(id: &str) -> Option<String> {
    // A link carries the id as its longest run of digits; a bare id is all digits.
    let digits = id.split(|c: char| !c.is_ascii_digit()).max_by_key(|s| s.len()).filter(|s| !s.is_empty())?;
    Some(format!("rbxassetid://{digits}"))
}

/// What a material becomes in Roblox: only the see-through ones make a
/// difference in a map that is all in greybox.
pub struct RbxMat {
    slot: u32,
    /// `Enum.Material`.
    pub token: u32,
    /// Name of the MaterialVariant, for the ones made by the user.
    pub variant: String,
    /// Color that makes it look like it does here, when it has one of its own.
    pub own: Option<[u8; 3]>,
    pub alpha: f32,
}

fn rbx_materials(trees: &[Tree], lib: &Library, real: bool) -> HashMap<String, RbxMat> {
    crate::app::used_materials(trees)
        .into_iter()
        .filter_map(|id| {
            let slot = lib.slot(&id)?;
            let e = lib.entry(slot)?;
            if !real {
                return Some((id, RbxMat { slot, token: rbxm::PLAIN, variant: String::new(), own: e.own_color().then_some(DEFAULT_COLOR), alpha: e.mat.alpha }));
            }
            let avg = lib.raw(slot).and_then(|r| r.avg()).map_or([163.0; 3], |a| a.map(|v| v * 255.0));
            let own = e.own_color().then(|| std::array::from_fn(|i| (avg[i] * e.mat.color[i] as f32 / 255.0) as u8));
            let variant = if e.stock().is_some() { String::new() } else { e.mat.name.clone() };
            Some((id, RbxMat { slot, token: e.mat.rbx, variant, own, alpha: e.mat.alpha }))
        })
        .collect()
}

fn cannot(e: std::io::Error) -> String {
    trf!("Could not write the file: {e}", "Não foi possível gravar o arquivo: {e}")
}

fn nothing() -> String {
    tr!("There are no visible parts to export.", "Não há peças visíveis para exportar.").into()
}

/// The materials of what was collected. The images of each one are worked out
/// side by side.
fn looks(paints: &Paints, lib: &Library) -> Vec<ExMat> {
    std::thread::scope(|s| {
        let mut out = Vec::new();
        // A few at a time: each one takes its share of memory.
        for some in paints.list.chunks(4) {
            let jobs: Vec<_> = some
                .iter()
                .map(|p| {
                    let (p, raw) = (*p, p.mat.and_then(|m| lib.raw(m.0)));
                    let grad = p.grad.map(|i| paints.grads[i].clone());
                    s.spawn(move || ExMat::new(p, raw, grad))
                })
                .collect();
            out.extend(jobs.into_iter().map(|j| j.join().expect("material thread")));
        }
        out
    })
}

fn save(nodes: &[ExNode], mats: &[&ExMat], path: &Path, fmt: Format) -> Result<(), String> {
    match fmt {
        Format::Obj => obj::write(nodes, mats, path),
        Format::Gltf => gltf::write(nodes, mats, path, false),
        Format::Glb => gltf::write(nodes, mats, path, true),
        Format::Fbx => std::fs::write(path, fbx::write(nodes, mats)),
        Format::Rbxm => unreachable!(),
    }
    .map_err(cannot)
}

fn flat_note(paints: &Paints) -> String {
    match paints.flat {
        0 => String::new(),
        n => trf!(" · {} gradient(s) over a material in a single color", " · {} degradê(s) sobre material numa cor só", n),
    }
}

/// Exports the given trees. Returns a summary to show the user.
pub fn export(trees: &[Tree], path: &Path, fmt: Format, scale: f32, rbx: Rbx, lib: &Library) -> Result<String, String> {
    if fmt == Format::Rbxm {
        // In Roblox the unit is the stud: the map always comes out 1:1, unscaled.
        return export_rbxm(trees, path, rbx, lib);
    }
    let (mut nodes, mut paints) = (Vec::new(), Paints::default());
    collect(trees, scale, lib, &mut paints, &mut nodes);
    let (parts, tris) = count(&nodes);
    if parts == 0 {
        return Err(nothing());
    }
    save(&nodes, &looks(&paints, lib).iter().collect::<Vec<_>>(), path, fmt)?;
    Ok(trf!("{parts} parts · {tris} triangles", "{parts} peças · {tris} triângulos") + &flat_note(&paints))
}

fn export_rbxm(trees: &[Tree], path: &Path, rbx: Rbx, lib: &Library) -> Result<String, String> {
    let mats = rbx_materials(trees, lib, rbx.materials);
    let (bytes, stats) = rbxm::write(trees, 1.0, rbx_asset(rbx.texture).as_deref(), &mats);
    if stats.parts == 0 {
        return Err(nothing());
    }
    std::fs::write(path, bytes).map_err(cannot)?;
    let mut msg = trf!("{} parts in greybox", "{} peças em greybox", stats.parts);
    if stats.approx > 0 {
        msg += &trf!(" · {} box(es) in the place of models", " · {} caixa(s) no lugar de modelos", stats.approx);
    }
    if stats.closed > 0 {
        msg += &trf!(" · {} slanted hole(s) left closed", " · {} furo(s) inclinado(s) ficaram fechados", stats.closed);
    }
    let own: Vec<u32> = mats.values().filter(|m| !m.variant.is_empty()).map(|m| m.slot).collect();
    if !own.is_empty() {
        // Roblox takes images only through its own site: they go next to the file.
        let dir = images_dir(path);
        for s in &own {
            ExMat::new(Paint { color: [255; 3], mat: Some((*s, false)), grad: None }, lib.raw(*s), None).save(&dir, &[Img::Color, Img::Normal, Img::Rough, Img::Metal]).map_err(cannot)?;
        }
        msg += &trf!(
            " · the images of {} material(s) of yours are in {}: make a MaterialVariant with the same name in the Material Manager",
            " · as imagens de {} material(is) seu(s) estão em {}: crie um MaterialVariant com o mesmo nome no Material Manager",
            own.len(),
            dir.display()
        );
    }
    Ok(msg)
}

/// Exports each model to a file of its own in a folder, at the place it has on
/// the map. Several that are the same are a single file.
pub fn export_each(trees: &[Tree], dir: &Path, fmt: Format, scale: f32, lib: &Library) -> Result<String, String> {
    let mut paints = Paints::default();
    let (mut files, mut parts, mut tris, mut copies) = (Vec::new(), 0, 0, 0);
    for m in each::models(trees) {
        let mut nodes = Vec::new();
        collect(std::slice::from_ref(m.tree), scale, lib, &mut paints, &mut nodes);
        let (p, t) = count(&nodes);
        (parts, tris, copies) = (parts + p, tris + t, copies + m.copies);
        files.push((m.file, nodes));
    }
    if parts == 0 {
        return Err(nothing());
    }
    let looks = looks(&paints, lib);
    std::fs::create_dir_all(dir).map_err(cannot)?;
    let n = files.len();
    for (name, mut nodes) in files {
        // Only the materials this one has.
        let mut used = Vec::new();
        each::renumber(&mut nodes, &mut used);
        save(&nodes, &used.iter().map(|i| &looks[*i]).collect::<Vec<_>>(), &dir.join(format!("{name}.{}", fmt.ext())), fmt)?;
    }
    let mut msg = trf!("{n} files · {parts} parts · {tris} triangles", "{n} arquivos · {parts} peças · {tris} triângulos");
    if copies > 0 {
        msg += &trf!(" · {} equal copies not repeated", " · {} cópias iguais não repetidas", copies);
    }
    Ok(msg + &flat_note(&paints))
}

#[cfg(test)]
pub(crate) fn rbxm_bytes(trees: &[Tree]) -> Vec<u8> {
    rbxm::write(trees, 1.0, None, &HashMap::new()).0
}

#[cfg(test)]
pub(crate) fn rbxm_textured(trees: &[Tree], id: &str) -> Vec<u8> {
    rbxm::write(trees, 1.0, rbx_asset(id).as_deref(), &HashMap::new()).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout;
    use rbx_dom_weak::types::Variant;

    #[test]
    fn rbxm_roundtrip() {
        let trees = layout::demo();
        let bytes = rbxm_bytes(&trees);
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
        let root = dom.get_by_ref(dom.root().children()[0]).unwrap();
        assert_eq!(root.class.as_str(), "Model");
        assert_eq!(root.name, "Greybox");

        let mut parts = 0;
        let mut wedges = 0;
        let mut models = 0;
        let mut folders = 0;
        for inst in dom.descendants() {
            match inst.class.as_str() {
                "Part" => parts += 1,
                "WedgePart" => wedges += 1,
                "Model" => models += 1,
                "Folder" => folders += 1,
                _ => {}
            }
        }
        let mut expected = 0;
        for t in &trees {
            t.each_part(&mut |_| expected += 1);
        }
        assert_eq!(parts + wedges, expected);
        assert_eq!(wedges, 1);
        assert_eq!(models, 1 + 3); // root + Room + Hallway + Stairs
        assert_eq!(folders, 1);

        // The blue platform: position, size and color must match.
        let plat = dom.descendants().find(|i| i.name == "Platform").unwrap();
        let get = |name: &str| plat.properties.iter().find(|(k, _)| k.as_str() == name).map(|(_, v)| v.clone());
        match get("CFrame") {
            Some(Variant::CFrame(cf)) => {
                assert_eq!((cf.position.x, cf.position.y, cf.position.z), (20.0, 3.0, 14.0));
                assert_eq!(cf.orientation.x.x, 1.0);
            }
            other => panic!("missing CFrame: {other:?}"),
        }
        match get("Size") {
            Some(Variant::Vector3(s)) => assert_eq!((s.x, s.y, s.z), (24.0, 6.0, 20.0)),
            other => panic!("missing Size: {other:?}"),
        }
        match get("Color") {
            Some(Variant::Color3uint8(c)) => assert_eq!((c.r, c.g, c.b), (108, 142, 191)),
            other => panic!("missing Color: {other:?}"),
        }
        assert!(matches!(get("Anchored"), Some(Variant::Bool(true))));

        // The ramp is rotated: the rotation matrix must survive the round trip.
        let ramp = dom.descendants().find(|i| i.class.as_str() == "WedgePart").unwrap();
        match ramp.properties.iter().find(|(k, _)| k.as_str() == "CFrame").map(|(_, v)| v.clone()) {
            Some(Variant::CFrame(cf)) => {
                // The example ramp rises toward +Z (identity rotation).
                assert!((cf.orientation.z.z - 1.0).abs() < 1e-5, "{:?}", cf.orientation);
            }
            other => panic!("missing CFrame: {other:?}"),
        }
    }

    /// RBXM always comes out 1:1 in studs, whatever scale is requested.
    /// A slab with a hole cut through it comes out as the blocks around the
    /// hole, with nothing left where the hole is.
    #[test]
    fn rbxm_cuts_block_unions() {
        use crate::scene::Part;
        use glam::Vec3;
        let tree = |name: &str, p: Part| Tree { name: name.into(), kind: Kind::Part(p), children: Vec::new(), visible: true, locked: false, fused: false, recipe: None };
        let slab = Part::block(Vec3::new(0.0, -1.0, 0.0), Vec3::new(20.0, 2.0, 12.0), [200, 200, 200]);
        let mut hole = Part::block(Vec3::new(3.0, -1.0, 1.0), Vec3::new(4.0, 6.0, 5.0), [255, 0, 0]);
        hole.negative = true;
        let union = crate::app::merge_trees(&[tree("Ground", slab), tree("Well", hole)]).unwrap();
        let bytes = rbxm_bytes(&[tree("Ground", union)]);
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
        let mut volume = 0.0;
        let mut parts = 0;
        for inst in dom.descendants().filter(|i| i.class.as_str() == "Part") {
            let (Some(Variant::Vector3(s)), Some(Variant::CFrame(cf)), Some(Variant::Float32(tr))) =
                (inst.properties.get(&"Size".into()), inst.properties.get(&"CFrame".into()), inst.properties.get(&"Transparency".into()))
            else {
                panic!("part without size, cframe or transparency");
            };
            assert_eq!(*tr, 0.0, "no translucent negative part is left");
            // No piece reaches into the hole (x 1..5, z -1.5..3.5).
            let (lo, hi) = (cf.position.x - s.x / 2.0, cf.position.x + s.x / 2.0);
            let (lz, hz) = (cf.position.z - s.z / 2.0, cf.position.z + s.z / 2.0);
            assert!(hi <= 1.001 || lo >= 4.999 || hz <= -1.499 || lz >= 3.499, "a piece covers the hole");
            volume += s.x * s.y * s.z;
            parts += 1;
        }
        assert_eq!(parts, 4);
        assert!((volume - (20.0 * 2.0 * 12.0 - 4.0 * 2.0 * 5.0)).abs() < 1e-2, "volume {volume}");
    }

    /// The leaf of a round-topped door comes out rounded, not as its box.
    #[test]
    fn rbxm_keeps_round_doors() {
        use crate::doors::{Door, Top};
        use crate::recipe::Recipe;
        let door = Door { w: 5.0, h: 8.0, d: 1.4, door: true, top: Top::Arch, thick: None };
        let tree = Recipe::Door(door).tree("Door", &crate::layout::Align { rot: glam::Quat::IDENTITY, pos: glam::Vec3::new(0.0, 4.0, 0.0) });
        let dom = rbx_binary::from_reader(rbxm_bytes(&[tree]).as_slice()).expect("invalid rbxm");
        let mut leaf = 0;
        for i in dom.descendants().filter(|i| i.class.as_str() == "Part") {
            let (Some(Variant::Vector3(s)), Some(Variant::CFrame(cf))) = (i.properties.get(&"Size".into()), i.properties.get(&"CFrame".into())) else { panic!("part without size") };
            // Near the top corners of the opening there must be nothing.
            let square = cf.orientation.x.x.abs() > 0.999;
            assert!(!square || cf.position.x + s.x / 2.0 < 2.2 || cf.position.y + s.y / 2.0 < 6.5, "a corner sticks out: {s:?} at {:?}", cf.position);
            leaf += (i.name == tr!("Leaf", "Folha")) as usize;
        }
        assert!(leaf > 3, "{leaf} pieces");
    }

    /// Each face of a block gets a Texture: the grid of Roblox, or an image of
    /// the user's.
    #[test]
    fn rbxm_grid_texture() {
        use crate::scene::Part;
        use glam::Vec3;
        let block = Part::block(Vec3::new(0.0, 4.0, 0.0), Vec3::new(8.0, 8.0, 0.5), [200, 200, 200]);
        let trees = [Tree::part("Wall", block)];
        assert_eq!(rbx_asset("https://create.roblox.com/store/asset/123456789/grid").as_deref(), Some("rbxassetid://123456789"));
        assert_eq!(rbx_asset("  "), None);
        for (bytes, id, clear) in [(rbxm_textured(&trees, "123456789"), "rbxassetid://123456789", 0.0), (rbxm_bytes(&trees), "rbxassetid://6372755229", 0.8)] {
            let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
            let tex: Vec<_> = dom.descendants().filter(|i| i.class.as_str() == "Texture").collect();
            // Only the two 8 x 8 faces: the others are half a stud wide.
            assert_eq!(tex.len(), 2);
            for t in tex {
                assert_eq!(dom.get_by_ref(t.parent()).unwrap().class.as_str(), "Part");
                assert!(matches!(t.properties.get(&"StudsPerTileU".into()), Some(Variant::Float32(v)) if *v == 8.0));
                let content = format!("{:?}", t.properties.get(&"Texture".into()).or(t.properties.get(&"TextureContent".into())));
                assert!(content.contains(id), "{content}");
                assert!(t.properties.get(&"Face".into()).is_some());
                match (t.properties.get(&"Transparency".into()), t.properties.get(&"Color3".into())) {
                    (Some(Variant::Float32(v)), Some(Variant::Color3(c))) => assert!(*v == clear && (c.r, c.g, c.b) == (0.0, 0.0, 0.0)),
                    (v, c) => assert!(clear == 0.0 && v.is_none() && c.is_none(), "{v:?} {c:?}"),
                }
            }
        }
    }

    /// What has a shape of its own is a single plain box, as big as it is.
    #[test]
    fn rbxm_is_all_greybox() {
        use crate::mesh::{PolyMesh, Skin};
        use crate::scene::{Part, Shape, DEFAULT_COLOR};
        use glam::{Quat, Vec3};
        use std::rc::Rc;
        let ball = |skin: bool| Shape::Mesh(Rc::new(PolyMesh { skin: skin.then(|| Rc::new(Skin::default())), ..crate::mesh::legacy::sphere() }));
        let brick = || Some(Rc::new(materials::Surface { id: "brick".into(), scale: 1.0, turn: 0.0, tint: false }));
        let at = |x: f32, y: f32, size: Vec3, shape: Shape| Part { shape, mat: brick(), ..Part::block(Vec3::new(x, y, 0.0), size, [9, 200, 9]) };
        let turned = |p: Part| Part { rot: Quat::from_rotation_y(0.5), ..p };
        // A car in two meshes, an edited mesh and a brick block.
        let car = vec![Tree::part("low", at(0.0, 1.0, Vec3::new(8.0, 2.0, 4.0), ball(true))), Tree::part("high", at(1.0, 3.0, Vec3::new(4.0, 2.0, 4.0), ball(true)))];
        let mut hole = at(40.0, 1.0, Vec3::splat(2.0), Shape::Block);
        hole.negative = true;
        let trees = [
            Tree::group("Car", Kind::Model, car),
            Tree::part("Rock", turned(at(20.0, 3.0, Vec3::new(6.0, 4.0, 5.0), ball(false)))),
            Tree::part("Wall", at(30.0, 3.0, Vec3::new(6.0, 4.0, 1.0), Shape::Block)),
            // It cuts nothing: nothing of it goes.
            Tree::group("Lost", Kind::Model, vec![Tree::part("Hole", hole)]),
        ];
        let lib = Library::new(None);
        let (bytes, stats) = rbxm::write(&trees, 1.0, None, &rbx_materials(&trees, &lib, false));
        assert_eq!((stats.parts, stats.approx, stats.closed), (3, 2, 0));
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
        let mut got = Vec::new();
        for i in dom.descendants().filter(|i| ["Part", "WedgePart", "Model"].contains(&i.class.as_str())).skip(1) {
            let (Some(Variant::Vector3(s)), Some(Variant::CFrame(c)), Some(Variant::Color3uint8(k)), Some(Variant::Enum(m))) =
                (i.properties.get(&"Size".into()), i.properties.get(&"CFrame".into()), i.properties.get(&"Color".into()), i.properties.get(&"Material".into()))
            else {
                panic!("{} is a {}", i.name, i.class)
            };
            assert_eq!((m.to_u32(), [k.r, k.g, k.b]), (rbxm::PLAIN, DEFAULT_COLOR));
            got.push((i.name.clone(), (s.x, s.y, s.z), (c.position.x, c.position.y), c.orientation.x.x));
        }
        got.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(got[0], ("Car".into(), (8.0, 4.0, 4.0), (0.0, 2.0), 1.0));
        assert_eq!((got[1].0.as_str(), got[1].1), ("Rock", (6.0, 4.0, 5.0)));
        assert!((got[1].3 - 0.5f32.cos()).abs() < 1e-5);
        assert_eq!((got[2].0.as_str(), got[2].1), ("Wall", (6.0, 4.0, 1.0)));
    }

    /// Round holes are as big as their box; the ones at an angle stay closed.
    #[test]
    fn rbxm_odd_holes() {
        use crate::scene::{Part, Shape};
        use glam::{Quat, Vec3};
        use std::rc::Rc;
        let wall = Part::block(Vec3::new(0.0, 5.0, 0.0), Vec3::new(20.0, 10.0, 1.0), [200, 200, 200]);
        let volume = |hole: Part| {
            let union = crate::app::merge_trees(&[Tree::part("Wall", wall.clone()), Tree::part("Hole", Part { negative: true, ..hole })]).unwrap();
            let (bytes, stats) = rbxm::write(&[Tree::part("Wall", union)], 1.0, None, &HashMap::new());
            let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
            let sum: f32 = dom
                .descendants()
                .filter_map(|i| match i.properties.get(&"Size".into()) {
                    Some(Variant::Vector3(s)) => Some(s.x * s.y * s.z),
                    _ => None,
                })
                .sum();
            (sum.round(), stats.parts, stats.closed)
        };
        let round = Part { shape: Shape::Mesh(Rc::new(crate::mesh::legacy::sphere())), ..Part::block(Vec3::new(0.0, 5.0, 0.0), Vec3::splat(4.0), [0; 3]) };
        assert_eq!(volume(round), (200.0 - 16.0, 4, 0));
        let slanted = Part { rot: Quat::from_rotation_z(0.6), ..Part::block(Vec3::new(0.0, 5.0, 0.0), Vec3::splat(4.0), [0; 3]) };
        assert_eq!(volume(slanted), (200.0, 1, 1));
    }

    /// Materials become the ones of Roblox, and take the place of the grid.
    #[test]
    fn rbxm_materials() {
        use crate::scene::Part;
        use glam::Vec3;
        let lib = Library::new(None);
        let trees: Vec<Tree> = [("brick", false), ("brick", true), ("glass", false)]
            .iter()
            .map(|(id, tint)| {
                let mut p = Part::block(Vec3::new(0.0, 4.0, 0.0), Vec3::splat(8.0), [10, 200, 30]);
                p.mat = Some(std::rc::Rc::new(materials::Surface { id: id.to_string(), scale: 1.0, turn: 0.0, tint: *tint }));
                Tree { name: "P".into(), kind: Kind::Part(p), children: Vec::new(), visible: true, locked: false, fused: false, recipe: None }
            })
            .collect();
        let mats = rbx_materials(&trees, &lib, true);
        let bytes = rbxm::write(&trees, 1.0, Some("rbxassetid://1"), &mats).0;
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
        assert!(dom.descendants().all(|i| i.class.as_str() != "Texture"));
        let got: Vec<(u32, bool, bool)> = dom
            .descendants()
            .filter(|i| i.class.as_str() == "Part")
            .map(|i| {
                let Some(Variant::Enum(m)) = i.properties.get(&"Material".into()) else { panic!("no material") };
                let Some(Variant::Float32(t)) = i.properties.get(&"Transparency".into()) else { panic!("no transparency") };
                let own = match i.properties.get(&"Color".into()) {
                    Some(Variant::Color3uint8(c)) => (c.r, c.g, c.b) == (10, 200, 30),
                    other => panic!("no color: {other:?}"),
                };
                (m.to_u32(), *t > 0.0, own)
            })
            .collect();
        // Without them it is all plain, and only the glass is see-through.
        let plain = rbx_materials(&trees, &lib, false);
        assert!(plain.values().all(|m| m.token == rbxm::PLAIN && m.variant.is_empty()));
        assert!(plain["glass"].alpha < 1.0 && plain["brick"].alpha == 1.0);
        // Brick keeps its red unless the part gives it a color; glass takes the part's.
        assert_eq!(got, [(848, false, false), (848, false, true), (1568, true, true)]);
    }

    #[test]
    fn rbxm_ignores_scale() {
        let dir = std::env::temp_dir().join(format!("greybox_rbxm_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let trees = layout::demo();
        let (a, b) = (dir.join("a.rbxm"), dir.join("b.rbxm"));
        export(&trees, &a, Format::Rbxm, 1.0, Rbx::default(), &Library::new(None)).unwrap();
        export(&trees, &b, Format::Rbxm, 0.28, Rbx::default(), &Library::new(None)).unwrap();
        let (a, b) = (std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
        assert!(a == b, "the scale changed the RBXM");
        assert!(a == rbxm_bytes(&trees));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rbxm_many_parts_compress() {
        // Many identical parts exercise the LZ4 compressor with long repeats.
        let p = layout::Params::default();
        let mut trees = Vec::new();
        for i in 0..500 {
            let at = glam::Vec3::new(i as f32 * 3.0, 0.0, (i % 7) as f32);
            let half = glam::Vec3::new(1.0, 0.0, 1.0);
            trees.push(layout::block(at - half, at + half, 0.0, &p).unwrap());
        }
        let bytes = rbxm_bytes(&trees);
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
        assert_eq!(dom.descendants().filter(|i| i.class.as_str() == "Part").count(), 500);
        let last = dom.descendants().filter(|i| i.class.as_str() == "Part").last().unwrap();
        match last.properties.iter().find(|(k, _)| k.as_str() == "CFrame").map(|(_, v)| v.clone()) {
            Some(Variant::CFrame(cf)) => assert_eq!(cf.position.x, 499.0 * 3.0),
            other => panic!("missing CFrame: {other:?}"),
        }
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;
    use crate::scene::{Kind, Part, Shape};
    use crate::{csg, layout};
    use glam::{Quat, Vec3};
    use std::rc::Rc;

    /// Scene with rotated parts, a ramp, a union with a cut and nested folders.
    fn rich_scene() -> Vec<Tree> {
        let p = layout::Params::default();
        let mut trees = layout::demo();
        let run = crate::walls::Run::new(vec![glam::Vec2::new(30.0, -30.0), glam::Vec2::new(38.0, -22.0)], &p);
        trees.push(crate::recipe::Recipe::Run(run).tree("Wall", &layout::Align { rot: glam::Quat::IDENTITY, pos: Vec3::ZERO }));
        let mut tilted = Part::block(Vec3::new(-36.0, 9.0, 28.0), Vec3::new(2.0, 6.0, 4.0), [196, 84, 84]);
        tilted.mat = Some(Rc::new(materials::Surface { id: "brick".into(), scale: 1.0, turn: 30.0, tint: false }));
        tilted.rot = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.5) * Quat::from_rotation_z(-0.3);
        trees.push(Tree::part("Tilted", tilted));

        // Wall with a door cut out (union with a negative part).
        let wall = Part::block(Vec3::new(0.0, 6.0, 30.0), Vec3::new(20.0, 12.0, 1.0), [163, 162, 165]);
        let door = layout::opening(&wall, Vec3::new(2.0, 3.0, 30.5), Vec3::Z, (5.0, 8.0), Default::default(), layout::Sit::Foot, 1.0, false).unwrap();
        let polys = csg::subtract(csg::part_polys(&wall), csg::part_polys(&door));
        let (c, size, mesh) = csg::to_mesh(&polys).unwrap();
        let mut sources = vec![Tree::part("Wall", wall), Tree::part("Door", door)];
        for s in &mut sources {
            s.each_part_mut(&mut |p| p.pos -= c);
        }
        let merged = Part {
            pos: c,
            rot: Quat::IDENTITY,
            size,
            color: [163, 162, 165],
            shape: Shape::Mesh(Rc::new(mesh)),
            negative: false,
            merged: Some(Rc::new(crate::scene::Merged { sources, size0: size })),
            wall: None,
            open: None,
            tag: 0,
            mat: None,
            grad: None,
        };
        trees.push(Tree::group("Facade", Kind::Folder, vec![Tree::part("Wall with door", merged)]));
        trees
    }

    #[test]
    fn gradients_in_every_format() {
        use crate::paint::Gradient;
        use crate::scene::{Part, Shape};
        use std::rc::Rc;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/export_test");
        std::fs::create_dir_all(&dir).unwrap();
        let grad = |axis| Rc::new(Gradient { stops: vec![(0.0, [120, 120, 125]), (0.33, [220, 40, 40]), (0.66, [250, 150, 40]), (1.0, [50, 90, 230])], axis });
        let part = |x: f32, axis, shape| {
            let mut p = Part::block(Vec3::new(x, 4.0, 0.0), Vec3::splat(8.0), [9, 9, 9]);
            p.grad = Some(grad(axis));
            p.shape = shape;
            Tree::part("G", p)
        };
        let trees = vec![part(-15.0, 0, Shape::Block), part(-5.0, 1, Shape::Block), part(5.0, 2, Shape::Block), part(15.0, 0, Shape::Wedge)];
        let lib = Library::new(None);
        for fmt in Format::ALL {
            let path = dir.join(format!("grad.{}", fmt.ext()));
            export(&trees, &path, fmt, 1.0, Rbx::default(), &lib).unwrap();
        }
        // In a greybox each one is a single part, in a single color.
        let bytes = std::fs::read(dir.join("grad.rbxm")).unwrap();
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
        let count = |c: &str| dom.descendants().filter(|i| i.class.as_str() == c).count();
        assert_eq!((count("Part"), count("WedgePart"), count("Model")), (3, 1, 1));
        // The others carry an image with the colors in a row.
        assert!(std::fs::read_to_string(dir.join("grad.mtl")).unwrap().contains("map_Kd grad_textures/"));
        let (doc, _, images) = ::gltf::import(dir.join("grad.glb")).unwrap();
        assert!(!images.is_empty() && doc.materials().all(|m| m.pbr_metallic_roughness().base_color_texture().is_some()));
    }

    /// A folder with a file for each model, the equal ones only once, each at
    /// its place on the map.
    #[test]
    fn one_file_per_model() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/export_test/each");
        let _ = std::fs::remove_dir_all(&dir);
        let mat = |id: &str| Some(Rc::new(materials::Surface { id: id.into(), scale: 1.0, turn: 0.0, tint: false }));
        let crate_ = |at: Vec3, turn: f32| {
            let rot = Quat::from_rotation_y(turn);
            let part = |off: Vec3, size: Vec3, id: &str| Part { rot, mat: mat(id), ..Part::block(at + rot * off, size, [200, 150, 90]) };
            vec![Tree::part("box", part(Vec3::ZERO, Vec3::splat(4.0), "brick")), Tree::part("lid", part(Vec3::new(1.0, 2.5, 0.0), Vec3::new(4.0, 1.0, 4.0), "glass"))]
        };
        let mut hidden = Tree::part("Hidden", Part::block(Vec3::ZERO, Vec3::ONE, [0; 3]));
        hidden.visible = false;
        let trees = vec![
            Tree::group("Crate 1", Kind::Model, crate_(Vec3::new(10.0, 2.0, 5.0), 0.3)),
            Tree::group(
                "Props",
                Kind::Folder,
                vec![
                    Tree::group("Crate 2", Kind::Model, crate_(Vec3::new(-30.0, 2.0, 5.0), 1.9)),
                    Tree::part("crate", Part::block(Vec3::new(0.0, 1.0, 0.0), Vec3::splat(2.0), [1, 2, 3])),
                    Tree::part("a/b: c?", Part::block(Vec3::new(0.0, 1.0, 9.0), Vec3::splat(3.0), [1, 2, 3])),
                ],
            ),
            hidden,
        ];
        let lib = Library::new(None);
        for fmt in [Format::Glb, Format::Fbx, Format::Obj, Format::Gltf] {
            let to = dir.join(fmt.ext());
            export_each(&trees, &to, fmt, 1.0, &lib).unwrap();
            let mut names: Vec<String> = std::fs::read_dir(&to).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(&format!(".{}", fmt.ext()))).collect();
            names.sort();
            assert_eq!(names, ["Crate", "a_b_ c_", "crate (2)"].map(|n| format!("{n}.{}", fmt.ext())));
        }
        // Only its own two materials, and where it was.
        let (doc, _, _) = ::gltf::import(dir.join("glb/Crate.glb")).unwrap();
        assert_eq!(doc.materials().count(), 2);
        let root = doc.default_scene().unwrap().nodes().next().unwrap();
        let first = root.children().next().unwrap();
        assert_eq!((root.name(), first.transform().decomposed().0), (Some("Crate 1"), [10.0, 2.0, 5.0]));
        assert_eq!(::gltf::import(dir.join("glb/a_b_ c_.glb")).unwrap().0.materials().count(), 1);
        assert!(export_each(&trees[2..], &dir.join("none"), Format::Glb, 1.0, &lib).is_err() && !dir.join("none").exists());
    }

    #[test]
    fn write_all_formats() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/export_test");
        std::fs::create_dir_all(&dir).unwrap();
        let trees = rich_scene();
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut n = 0;
        for t in &trees {
            t.each_part(&mut |p| {
                for v in p.world_verts() {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                n += 1;
            });
        }
        std::fs::write(dir.join("expected.txt"), format!("{n} {} {} {} {} {} {}\n", lo.x, lo.y, lo.z, hi.x, hi.y, hi.z)).unwrap();
        let lib = Library::new(None);
        for fmt in Format::ALL {
            let path = dir.join(format!("scene.{}", fmt.ext()));
            let msg = export(&trees, &path, fmt, 1.0, Rbx::default(), &lib).unwrap();
            println!("{}: {msg}", fmt.ext());
            assert!(std::fs::metadata(&path).unwrap().len() > 500);
        }
        std::fs::write(
            dir.join("scene.greybox"),
            format!("{{\"greybox\":1,\"root\":{}}}", serde_json::to_string(&trees).unwrap()),
        )
        .unwrap();
    }
}
