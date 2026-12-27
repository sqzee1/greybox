//! Models made in other programs, Blender above all: reading them and turning
//! them into parts. Everything here works on plain data, so a heavy file is
//! read on a thread of its own.

use crate::materials::{self, Guess, Mat, Slot, Src};
use glam::{Mat3, Mat4, Vec2, Vec3};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The files that can be read.
pub const KINDS: [&str; 6] = ["glb", "gltf", "fbx", "obj", "blend", "stl"];

pub fn is_model(p: &Path) -> bool {
    p.extension().is_some_and(|e| KINDS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// Part of a model made of a single material. The points are in the space of
/// the model, one unit for each stud.
#[derive(Default)]
pub struct Piece {
    pub name: String,
    pub color: Option<[u8; 3]>,
    /// Which of the materials of the model.
    pub mat: Option<usize>,
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
    /// For each corner of each face; empty when the file has none.
    pub uv: Vec<[f32; 2]>,
    pub nrm: Vec<Vec3>,
    pub weld: HashMap<[u32; 3], u32>,
    pub bare_uv: bool,
    pub bare_nrm: bool,
}

/// What a material of a file turns into.
pub enum Paint {
    /// One of the app, in the color of the part.
    Stock(&'static str, [u8; 3]),
    Own(Mat, Vec<(Guess, Src, String)>),
}

pub struct Model {
    pub name: String,
    pub pieces: Vec<Piece>,
    pub paints: Vec<Paint>,
    /// How many times larger it became, when its size made no sense in studs.
    pub zoom: f32,
}

struct Corner {
    at: Vec3,
    uv: Option<Vec2>,
    nrm: Option<Vec3>,
}

impl Piece {
    fn new(name: &str, mat: Option<usize>) -> Piece {
        Piece { name: name.into(), mat, ..Default::default() }
    }

    fn face(&mut self, corners: &[Corner]) {
        let mut f: Vec<u32> = Vec::with_capacity(corners.len());
        for c in corners {
            // -0 and 0 are the same place.
            let key = (c.at + Vec3::ZERO).to_array().map(f32::to_bits);
            let verts = &mut self.verts;
            f.push(*self.weld.entry(key).or_insert_with(|| {
                verts.push(c.at);
                verts.len() as u32 - 1
            }));
        }
        // Slivers with no area only get in the way.
        if f.len() < 3 || corners.iter().any(|c| !c.at.is_finite()) || (0..f.len()).any(|i| f[i] == f[(i + 1) % f.len()]) {
            return;
        }
        self.faces.push(f);
        for c in corners {
            self.bare_uv |= c.uv.is_none();
            self.bare_nrm |= c.nrm.is_none();
            self.uv.push(c.uv.unwrap_or_default().to_array());
            self.nrm.push(c.nrm.unwrap_or_default());
        }
    }

    fn finish(&mut self) {
        self.weld = HashMap::new();
        if self.bare_uv {
            self.uv = Vec::new();
        }
        if self.bare_nrm {
            self.nrm = Vec::new();
        }
    }

    fn join(&mut self, other: Piece) {
        let base = self.verts.len() as u32;
        self.verts.extend(other.verts);
        self.faces.extend(other.faces.into_iter().map(|f| f.into_iter().map(|i| i + base).collect::<Vec<u32>>()));
        for (a, b) in [(&mut self.bare_uv, other.bare_uv), (&mut self.bare_nrm, other.bare_nrm)] {
            *a |= b;
        }
        self.uv.extend(other.uv);
        self.nrm.extend(other.nrm);
    }
}

impl Model {
    pub fn tris(&self) -> usize {
        self.pieces.iter().flat_map(|p| &p.faces).map(|f| f.len() - 2).sum()
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.pieces.iter().flat_map(|p| &p.verts).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), v| (lo.min(*v), hi.max(*v)))
    }

    fn settle(mut self) -> Result<Model, String> {
        self.pieces.retain(|p| !p.faces.is_empty());
        if self.pieces.is_empty() {
            return Err(tr!("there is no mesh in the file", "não há nenhuma malha no arquivo").into());
        }
        // A whole scene of objects: one part for each material is enough.
        if self.pieces.len() > MANY {
            let mut by: Vec<Piece> = Vec::new();
            for p in std::mem::take(&mut self.pieces) {
                match by.iter_mut().find(|q| q.mat == p.mat && q.color == p.color) {
                    Some(q) => q.join(p),
                    None => by.push(p),
                }
            }
            self.pieces = by;
        }
        self.pieces.iter_mut().for_each(Piece::finish);
        let tris = self.tris();
        if tris > MOST_TRIS {
            return Err(trf!("it has {tris} triangles, and the most is {MOST_TRIS}: use the Decimate modifier first", "ele tem {tris} triângulos, e o máximo é {MOST_TRIS}: use antes o modificador Decimate"));
        }
        // Centimetres taken for metres and the like.
        let (lo, hi) = self.bounds();
        let long = (hi - lo).max_element();
        self.zoom = 1.0;
        while long > 0.0 && long * self.zoom < 0.5 {
            self.zoom *= 10.0;
        }
        while long * self.zoom > 1000.0 {
            self.zoom *= 0.1;
        }
        if self.zoom != 1.0 {
            self.pieces.iter_mut().flat_map(|p| &mut p.verts).for_each(|v| *v *= self.zoom);
        }
        Ok(self)
    }
}

const MANY: usize = 300;
const MOST_TRIS: usize = 1_500_000;

/// Reads a model of any of the kinds, by what is inside the file.
pub fn read(path: &Path) -> Result<Model, String> {
    let ext = path.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    let name = path.file_stem().map_or("Model".into(), |s| s.to_string_lossy().to_string());
    let mut head = [0u8; 20];
    {
        use std::io::Read;
        let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let _ = f.read(&mut head).map_err(|e| e.to_string())?;
    }
    let mut m = match ext.as_str() {
        _ if head.starts_with(b"glTF") => read_gltf(path),
        _ if head.starts_with(b"Kaydara FBX") => read_ufbx(path),
        // Compressed ones (zstd, gzip) start with something else.
        _ if head.starts_with(b"BLENDER") => read_blend(path),
        "blend" => read_blend(path),
        "gltf" | "glb" => read_gltf(path),
        "stl" => read_stl(path),
        _ => read_ufbx(path),
    }?;
    m.name = name;
    m.settle()
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn to_srgb(v: f32) -> f32 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// A material with only numbers in it is one of the app when that says it all.
fn paint(mut mat: Mat, glow: [u8; 3], images: Vec<(Guess, Src, String)>) -> Paint {
    let glows = glow != [0; 3];
    if images.is_empty() && mat.alpha > 0.99 {
        if glows {
            return Paint::Stock("neon", glow);
        }
        if mat.metal < 0.5 {
            return Paint::Stock("smooth", mat.color);
        }
    }
    // The same material of the same file is always the same one.
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&mat.name, mat.color, [mat.rough, mat.metal, mat.relief, mat.glow, mat.alpha].map(f32::to_bits), mat.flip).hash(&mut h);
    for (g, src, _) in &images {
        format!("{g:?}").hash(&mut h);
        if let Ok(d) = src.read() {
            d.hash(&mut h);
        }
    }
    let slug: String = mat.name.chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect::<String>().to_lowercase();
    mat.id = format!("m-{slug}-{:010x}", h.finish() & 0xFF_FFFF_FFFF);
    Paint::Own(mat, images)
}

/// Extension of an image by what it starts with.
fn kind_of(data: &[u8]) -> &'static str {
    match data {
        [0x89, b'P', ..] => "png",
        [0xFF, 0xD8, ..] => "jpg",
        [b'R', b'I', b'F', b'F', ..] => "webp",
        [b'B', b'M', ..] => "bmp",
        _ => "tga",
    }
}

// ---- glTF -------------------------------------------------------------------

fn read_gltf(path: &Path) -> Result<Model, String> {
    let g = gltf::Gltf::open(path).map_err(|e| {
        let e = e.to_string();
        if e.contains("draco") {
            tr!("it is compressed with Draco: export it again without compression", "ele está comprimido com Draco: exporte de novo sem compressão").to_string()
        } else {
            e
        }
    })?;
    let base = path.parent().filter(|p| !p.as_os_str().is_empty());
    let bufs = gltf::import_buffers(&g.document, base.or(Some(Path::new("."))), g.blob.clone()).map_err(|e| e.to_string())?;
    let doc = &g.document;
    let image = |t: gltf::Texture| -> Option<Src> {
        let data = match t.source().source() {
            gltf::image::Source::View { view, .. } => bufs.get(view.buffer().index())?.0.get(view.offset()..view.offset() + view.length())?.to_vec(),
            gltf::image::Source::Uri { uri, .. } => match uri.strip_prefix("data:") {
                Some(d) => materials::from_base64(d.split_once("base64,")?.1)?,
                None => std::fs::read(base.unwrap_or(Path::new(".")).join(unescape(uri))).ok()?,
            },
        };
        Some(Src::Data(Arc::new(data)))
    };
    let mut paints = Vec::new();
    // Where the images of each material sit on it: offset, turn and scale.
    let mut laid: Vec<Option<(Vec2, f32, Vec2, u32)>> = Vec::new();
    for m in doc.materials() {
        let pbr = m.pbr_metallic_roughness();
        let [r, gr, b, a] = pbr.base_color_factor();
        let see = m.transmission().map_or(0.0, |t| t.transmission_factor());
        let mut mat = Mat { name: m.name().unwrap_or("Material").to_string(), color: [r, gr, b].map(|v| byte(to_srgb(v))), rough: pbr.roughness_factor(), metal: pbr.metallic_factor(), ..Mat::default() };
        mat.alpha = if m.alpha_mode() == gltf::material::AlphaMode::Blend { a } else { 1.0 } * (1.0 - 0.75 * see);
        let mut images = Vec::new();
        let mut add = |g: Guess, s: Src| {
            let ext = s.read().map_or("png", |d| kind_of(&d));
            images.push((g, s, ext.to_string()));
        };
        let info = pbr.base_color_texture();
        laid.push(info.as_ref().map(|i| match i.texture_transform() {
            Some(t) => (Vec2::from(t.offset()), t.rotation(), Vec2::from(t.scale()), t.tex_coord().unwrap_or(i.tex_coord())),
            None => (Vec2::ZERO, 0.0, Vec2::ONE, i.tex_coord()),
        }));
        if let Some(s) = info.and_then(|i| image(i.texture())) {
            add(Guess::One(Slot::Color), s);
        }
        if let Some(n) = m.normal_texture() {
            mat.relief = n.scale();
            if let Some(s) = image(n.texture()) {
                add(Guess::One(Slot::Normal), s);
            }
        }
        if let Some(s) = pbr.metallic_roughness_texture().and_then(|i| image(i.texture())) {
            if let Ok([_, g, b]) = materials::channels(&s) {
                add(Guess::One(Slot::Rough), g);
                add(Guess::One(Slot::Metal), b);
            }
        }
        if let Some(s) = m.occlusion_texture().and_then(|o| image(o.texture())) {
            if let Ok([r, ..]) = materials::channels(&s) {
                add(Guess::One(Slot::Occlusion), r);
            }
        }
        let glow = m.emissive_factor().map(|v| byte(to_srgb(v)));
        if glow != [0; 3] {
            if let Some(s) = m.emissive_texture().and_then(|i| image(i.texture())) {
                add(Guess::One(Slot::Glow), s);
            }
        }
        let (rough, metal) = (mat.rough, mat.metal);
        paints.push((paint(mat, glow, images), rough, metal));
    }
    let mut model = Model { name: String::new(), pieces: Vec::new(), paints: paints.into_iter().map(|p| p.0).collect(), zoom: 1.0 };

    // Where everything is, bones included.
    let mut world: HashMap<usize, Mat4> = HashMap::new();
    let mut order: Vec<gltf::Node> = Vec::new();
    let mut todo: Vec<(gltf::Node, Mat4)> = match doc.default_scene().or_else(|| doc.scenes().next()) {
        Some(s) => s.nodes().map(|n| (n, Mat4::IDENTITY)).collect(),
        None => doc.nodes().map(|n| (n, Mat4::IDENTITY)).collect(),
    };
    todo.reverse();
    while let Some((n, up)) = todo.pop() {
        let at = up * Mat4::from_cols_array_2d(&n.transform().matrix());
        if world.insert(n.index(), at).is_some() {
            continue;
        }
        let mut kids: Vec<_> = n.children().map(|c| (c, at)).collect();
        kids.reverse();
        todo.extend(kids);
        order.push(n);
    }
    for n in order {
        let Some(mesh) = n.mesh() else { continue };
        let name = n.name().or(mesh.name()).unwrap_or("Mesh");
        let bones: Option<Vec<Mat4>> = n.skin().map(|s| {
            let inv: Vec<Mat4> = s.reader(|b| bufs.get(b.index()).map(|d| &d.0[..])).read_inverse_bind_matrices().map_or(Vec::new(), |r| r.map(|m| Mat4::from_cols_array_2d(&m)).collect());
            s.joints().enumerate().map(|(i, j)| world.get(&j.index()).copied().unwrap_or_default() * inv.get(i).copied().unwrap_or_default()).collect()
        });
        let place = world[&n.index()];
        for p in mesh.primitives() {
            use gltf::mesh::Mode;
            let rd = p.reader(|b| bufs.get(b.index()).map(|d| &d.0[..]));
            let Some(pos) = rd.read_positions() else { continue };
            let pos: Vec<Vec3> = pos.map(Vec3::from).collect();
            let which = p.material().index();
            let lay = which.and_then(|i| laid.get(i).copied().flatten());
            let nrm: Option<Vec<Vec3>> = rd.read_normals().map(|r| r.map(Vec3::from).collect());
            let uv: Option<Vec<Vec2>> = rd.read_tex_coords(lay.map_or(0, |l| l.3)).map(|r| {
                r.into_f32()
                    .map(|t| {
                        let mut t = Vec2::from(t);
                        if let Some((o, a, s, _)) = lay {
                            let v = t * s;
                            let (sin, cos) = a.sin_cos();
                            t = o + Vec2::new(v.x * cos + v.y * sin, -v.x * sin + v.y * cos);
                        }
                        // Here the images start at the bottom.
                        Vec2::new(t.x, 1.0 - t.y)
                    })
                    .collect()
            });
            let sway: Option<Vec<Mat4>> = bones.as_ref().and_then(|b| {
                let (j, w) = (rd.read_joints(0)?.into_u16(), rd.read_weights(0)?.into_f32());
                Some(j.zip(w).map(|(j, w)| (0..4).fold(Mat4::ZERO, |m, k| m + b.get(j[k] as usize).copied().unwrap_or(place) * w[k])).collect())
            });
            let at = |i: usize| sway.as_ref().and_then(|s| s.get(i)).copied().unwrap_or(place);
            let ids: Vec<u32> = rd.read_indices().map_or_else(|| (0..pos.len() as u32).collect(), |r| r.into_u32().collect());
            let tris: Vec<[u32; 3]> = match p.mode() {
                Mode::Triangles => ids.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
                Mode::TriangleStrip => ids.windows(3).enumerate().map(|(i, c)| if i % 2 == 0 { [c[0], c[1], c[2]] } else { [c[1], c[0], c[2]] }).collect(),
                Mode::TriangleFan => ids.windows(2).skip(1).map(|c| [ids[0], c[0], c[1]]).collect(),
                _ => continue,
            };
            let mut out = Piece::new(name, which);
            if let (None, Some(c)) = (which, rd.read_colors(0)) {
                let all: Vec<Vec3> = c.into_rgb_f32().map(Vec3::from).collect();
                out.color = Some((all.iter().sum::<Vec3>() / all.len().max(1) as f32).to_array().map(|v| byte(to_srgb(v))));
            }
            // A mirrored object has its triangles inside out.
            let flip = Mat3::from_mat4(at(ids.first().map_or(0, |i| *i as usize))).determinant() < 0.0;
            for mut t in tris {
                if flip {
                    t.swap(1, 2);
                }
                if t.iter().any(|i| *i as usize >= pos.len()) {
                    continue;
                }
                out.face(&t.map(|i| {
                    let i = i as usize;
                    let m = at(i);
                    let nm = Mat3::from_mat4(m);
                    let nm = Mat3::from_cols(nm.y_axis.cross(nm.z_axis), nm.z_axis.cross(nm.x_axis), nm.x_axis.cross(nm.y_axis)) * if flip { -1.0 } else { 1.0 };
                    Corner { at: m.transform_point3(pos[i]), uv: uv.as_ref().and_then(|u| u.get(i).copied()), nrm: nrm.as_ref().and_then(|n| n.get(i)).map(|n| (nm * *n).normalize_or_zero()) }
                }));
            }
            // Primitives of the same material of an object go together.
            match model.pieces.iter_mut().find(|q| q.name == name && q.mat == which && which.is_some() && q.color == out.color) {
                Some(q) => q.join(out),
                None => model.pieces.push(out),
            }
        }
    }
    Ok(model)
}

/// "%20" and the like, in the address of a file.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---- FBX and OBJ --------------------------------------------------------------

fn read_ufbx(path: &Path) -> Result<Model, String> {
    let file = path.to_str().ok_or("path")?;
    let opts = ufbx::LoadOpts {
        load_external_files: true,
        ignore_missing_external_files: true,
        evaluate_skinning: true,
        use_blender_pbr_material: true,
        target_axes: ufbx::CoordinateAxes::right_handed_y_up(),
        target_unit_meters: 1.0,
        ..Default::default()
    };
    let scene = ufbx::load_file(file, opts).map_err(|e| e.description.to_string())?;
    let dir = path.parent().unwrap_or(Path::new("."));
    // Blender writes its colors as light, the others as they are seen.
    let blender = scene.metadata.creator.contains("Blender") || std::fs::read(path.with_extension("mtl")).is_ok_and(|b| b.starts_with(b"# Blender"));
    let mut model = Model { name: String::new(), pieces: Vec::new(), paints: Vec::new(), zoom: 1.0 };
    let mut known: HashMap<u32, usize> = HashMap::new();
    for node in &scene.nodes {
        let Some(mesh) = &node.mesh else { continue };
        if !node.visible {
            continue;
        }
        let world = &node.geometry_to_world;
        // Bent by its bones: the points may be in the world already.
        let (pos, nrm) = if mesh.skinned_position.exists { (&mesh.skinned_position, &mesh.skinned_normal) } else { (&mesh.vertex_position, &mesh.vertex_normal) };
        let there = mesh.skinned_position.exists && !mesh.skinned_is_local;
        let nm = ufbx::matrix_for_normals(world);
        let flip = !there && ufbx::matrix_determinant(world) < 0.0;
        let name = if node.element.name.is_empty() { "Mesh" } else { node.element.name.as_ref() };
        let mut by: HashMap<u32, usize> = HashMap::new();
        for (fi, f) in mesh.faces.iter().enumerate() {
            let slot = mesh.face_material.get(fi).copied().unwrap_or(0);
            let k = *by.entry(slot).or_insert_with(|| {
                let m = if node.materials.count > slot as usize { Some(&node.materials[slot as usize]) } else { mesh.materials.get(slot as usize).map(|m| m.as_ref()) };
                let mat = m.map(|m| {
                    *known.entry(m.element.element_id).or_insert_with(|| {
                        model.paints.push(ufbx_paint(m, dir, blender));
                        model.paints.len() - 1
                    })
                });
                model.pieces.push(Piece::new(name, mat));
                model.pieces.len() - 1
            });
            let v3 = |v: ufbx::Vec3| Vec3::new(v.x as f32, v.y as f32, v.z as f32);
            let mut corners: Vec<Corner> = (f.index_begin as usize..(f.index_begin + f.num_indices) as usize)
                .map(|i| {
                    let p = pos.values[pos.indices[i] as usize];
                    let n = nrm.exists.then(|| nrm.values[nrm.indices[i] as usize]);
                    let t = mesh.vertex_uv.exists.then(|| mesh.vertex_uv.values[mesh.vertex_uv.indices[i] as usize]);
                    Corner {
                        at: v3(if there { p } else { ufbx::transform_position(world, p) }),
                        nrm: n.map(|n| v3(if there { n } else { ufbx::transform_direction(&nm, n) }).normalize_or_zero()),
                        uv: t.map(|t| Vec2::new(t.x as f32, t.y as f32)),
                    }
                })
                .collect();
            if flip {
                corners.reverse();
            }
            model.pieces[k].face(&corners);
        }
    }
    Ok(model)
}

fn ufbx_paint(m: &ufbx::Material, dir: &Path, blender: bool) -> Paint {
    let v = |c: &ufbx::MaterialMap| c.value_vec4.x as f32;
    let rgb = |c: &ufbx::MaterialMap, k: f32| [c.value_vec4.x, c.value_vec4.y, c.value_vec4.z].map(|v| byte(if blender { to_srgb(v as f32 * k) } else { v as f32 * k }));
    let p = &m.pbr;
    let mut mat = Mat { name: if m.element.name.is_empty() { "Material".into() } else { m.element.name.to_string() }, ..Mat::default() };
    let factor = if p.base_factor.has_value { v(&p.base_factor) } else { 1.0 };
    if p.base_color.has_value {
        mat.color = rgb(&p.base_color, factor);
    }
    mat.rough = if p.roughness.has_value { v(&p.roughness).clamp(0.0, 1.0) } else { 0.75 };
    mat.metal = if p.metalness.has_value { v(&p.metalness).clamp(0.0, 1.0) } else { 0.0 };
    if p.opacity.has_value {
        mat.alpha = v(&p.opacity).clamp(0.0, 1.0);
    }
    let mut images: Vec<(Guess, Src, String)> = Vec::new();
    let mut add = |c: &ufbx::MaterialMap, g: Guess| -> bool {
        let Some((src, stem)) = c.texture.as_ref().and_then(|t| ufbx_image(t, dir)) else { return false };
        // What the name says goes before what the file says: a bump slot has
        // a normal map in it more often than not.
        let g = match (g, materials::guess(&stem).0) {
            (Guess::One(Slot::Normal), Some(n @ (Guess::NormalDx | Guess::One(Slot::Height)))) => n,
            (g, _) => g,
        };
        let ext = src.read().map_or("png", |d| kind_of(&d));
        images.push((g, src, ext.to_string()));
        true
    };
    if add(&p.base_color, Guess::One(Slot::Color)) && mat.color == [0; 3] {
        mat.color = [255; 3];
    }
    if !add(&p.normal_map, Guess::One(Slot::Normal)) && !add(&m.fbx.normal_map, Guess::One(Slot::Normal)) {
        add(&m.fbx.bump, Guess::One(Slot::Normal));
    }
    if add(&p.roughness, Guess::One(Slot::Rough)) || add(&p.glossiness, Guess::Gloss) {
        mat.rough = 1.0;
    }
    if add(&p.metalness, Guess::One(Slot::Metal)) {
        mat.metal = 1.0;
    }
    add(&p.ambient_occlusion, Guess::One(Slot::Occlusion));
    let lit = add(&p.emission_color, Guess::One(Slot::Glow));
    let glow = if lit { [255; 3] } else { rgb(&p.emission_color, if p.emission_factor.has_value { v(&p.emission_factor).min(1.0) } else { 1.0 }) };
    paint(mat, if p.emission_color.has_value || lit { glow } else { [0; 3] }, images)
}

/// The image of a texture: inside the file, or where it may have been left.
fn ufbx_image(t: &ufbx::Texture, dir: &Path) -> Option<(Src, String)> {
    let t = if t.has_file { t } else { t.file_textures.iter().next().map_or(t, |t| t.as_ref()) };
    let slashed = |s: &str| s.replace('\\', "/");
    let names = [slashed(&t.relative_filename), slashed(&t.filename), slashed(&t.absolute_filename)];
    let file = names.iter().filter_map(|n| n.rsplit('/').next()).find(|n| !n.is_empty()).unwrap_or("").to_string();
    let stem = Path::new(&file).file_stem().map_or(String::new(), |s| s.to_string_lossy().to_string());
    let inside: &[u8] = t.content.as_ref();
    if !inside.is_empty() {
        return Some((Src::Data(Arc::new(inside.to_vec())), stem));
    }
    let mut tries: Vec<PathBuf> = names.iter().filter(|n| !n.is_empty()).map(|n| dir.join(n)).collect();
    for sub in ["", "textures", "Textures", "tex", "images", "maps"] {
        tries.push(dir.join(sub).join(&file));
    }
    let found = tries.into_iter().find(|p| !file.is_empty() && p.is_file())?;
    Some((Src::Data(Arc::new(std::fs::read(found).ok()?)), stem))
}

// ---- STL ----------------------------------------------------------------------

fn read_stl(path: &Path) -> Result<Model, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    // They stand on Z.
    let up = |v: [f32; 3]| Vec3::new(v[0], v[2], -v[1]);
    let mut p = Piece::new("Mesh", None);
    let mut tri = |t: [Vec3; 3]| p.face(&t.map(|at| Corner { at, uv: None, nrm: None }));
    let n = b.get(80..84).map_or(0, |c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize);
    if b.len() == n.saturating_mul(50).saturating_add(84) {
        for c in b[84..].chunks_exact(50) {
            let f = |k: usize| f32::from_le_bytes([c[k], c[k + 1], c[k + 2], c[k + 3]]);
            tri([0, 1, 2].map(|i| up([f(12 + i * 12), f(16 + i * 12), f(20 + i * 12)])));
        }
    } else {
        let text = String::from_utf8_lossy(&b);
        let mut at: Vec<Vec3> = Vec::new();
        for l in text.lines() {
            let mut w = l.split_whitespace();
            if w.next() == Some("vertex") {
                let v: Vec<f32> = w.filter_map(|x| x.parse().ok()).collect();
                if let [x, y, z] = v[..] {
                    at.push(up([x, y, z]));
                }
            }
        }
        at.chunks_exact(3).for_each(|c| tri([c[0], c[1], c[2]]));
    }
    Ok(Model { name: String::new(), pieces: vec![p], paints: Vec::new(), zoom: 1.0 })
}

// ---- .blend -------------------------------------------------------------------

/// The Blender installed in this computer.
fn blender() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "blender.exe" } else { "blender" };
    let mut tries: Vec<PathBuf> = std::env::var_os("PATH").map_or(Vec::new(), |p| std::env::split_paths(&p).map(|d| d.join(exe)).collect());
    if cfg!(windows) {
        let root = std::env::var_os("ProgramFiles").map_or(PathBuf::from("C:\\Program Files"), PathBuf::from).join("Blender Foundation");
        let mut all: Vec<PathBuf> = std::fs::read_dir(root).map_or(Vec::new(), |d| d.flatten().map(|e| e.path().join(exe)).collect());
        // The newest one first.
        all.sort();
        all.reverse();
        tries.extend(all);
    }
    tries.push("/Applications/Blender.app/Contents/MacOS/Blender".into());
    tries.push("/snap/bin/blender".into());
    tries.into_iter().find(|p| p.is_file())
}

/// Only Blender reads its own files: it runs hidden and hands over a .glb.
fn read_blend(path: &Path) -> Result<Model, String> {
    let exe = blender().ok_or(tr!("Blender is not installed here: export the model as .glb or .fbx", "o Blender não está instalado aqui: exporte o modelo em .glb ou .fbx"))?;
    let out = std::env::temp_dir().join(format!("greybox-{}-{:x}.glb", std::process::id(), {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut h);
        h.finish()
    }));
    const CODE: &str = "import bpy, sys\nbpy.ops.export_scene.gltf(filepath=sys.argv[-1], export_format='GLB', export_apply=True, use_visible=True, export_animations=False, export_yup=True)";
    let mut cmd = std::process::Command::new(exe);
    // Scripts kept in the file do not run: it may come from anywhere.
    cmd.args(["--background", "--factory-startup", "--disable-autoexec"]).arg(path).args(["--python-expr", CODE, "--"]).arg(&out);
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let mut run = cmd.spawn().map_err(|e| e.to_string())?;
    let t0 = std::time::Instant::now();
    loop {
        match run.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed().as_secs() < 180 => std::thread::sleep(std::time::Duration::from_millis(60)),
            _ => {
                let _ = run.kill();
                let _ = run.wait();
                break;
            }
        }
    }
    let m = if out.is_file() { read_gltf(&out) } else { Err(tr!("Blender could not open the file", "o Blender não conseguiu abrir o arquivo").into()) };
    let _ = std::fs::remove_file(&out);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("greybox-models-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// What the app writes it reads back the same, in every kind of file.
    #[test]
    fn reads_what_it_exports() {
        use crate::scene::{Part, Shape, Tree};
        use std::rc::Rc;
        let mut a = Part::block(Vec3::new(3.0, 4.0, -2.0), Vec3::new(8.0, 6.0, 2.0), [200, 60, 40]);
        a.rot = glam::Quat::from_rotation_y(0.6);
        a.mat = Some(Rc::new(materials::Surface { id: "brick".into(), scale: 1.0, turn: 0.0, tint: false }));
        let mut b = Part::block(Vec3::new(-6.0, 1.0, 5.0), Vec3::new(4.0, 2.0, 4.0), [40, 90, 200]);
        b.shape = Shape::Wedge;
        let trees = [Tree::part("Wall", a), Tree::part("Ramp", b)];
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        trees.iter().for_each(|t| t.each_part(&mut |p| p.world_verts().iter().for_each(|v| (lo, hi) = (lo.min(*v), hi.max(*v)))));
        let lib = crate::materials::Library::new(None);
        let dir = folder("round");
        use crate::export::Format;
        for f in [Format::Glb, Format::Gltf, Format::Fbx, Format::Obj] {
            let file = dir.join(format!("m m.{}", f.ext()));
            crate::export::export(&trees, &file, f, 1.0, crate::export::Rbx::default(), &lib).unwrap();
            let m = read(&file).unwrap_or_else(|e| panic!("{}: {e}", f.ext()));
            let (l, h) = m.bounds();
            assert!(l.distance(lo) < 1e-3 && h.distance(hi) < 1e-3, "{}: {l} {h} instead of {lo} {hi}", f.ext());
            assert_eq!((m.pieces.len(), m.name.as_str(), m.zoom), (2, "m m", 1.0), "{}", f.ext());
            let wall = m.pieces.iter().find(|p| p.name.contains("Wall")).expect("name");
            let Paint::Own(_, images) = &m.paints[wall.mat.unwrap()] else { panic!("{}: no images", f.ext()) };
            let has = |s: Slot| images.iter().any(|i| i.0 == Guess::One(s));
            assert!(has(Slot::Color) && has(Slot::Normal) && has(Slot::Rough), "{}", f.ext());
            let corners: usize = wall.faces.iter().map(|f| f.len()).sum();
            assert_eq!(wall.uv.len(), corners);
            assert!(wall.nrm.len() == corners && wall.nrm.iter().all(|n| (n.length() - 1.0).abs() < 1e-3));
            // Faces look outwards.
            let mid = (wall.verts.iter().sum::<Vec3>()) / wall.verts.len() as f32;
            for (k, face) in wall.faces.iter().enumerate() {
                let [a, b, c] = [0, 1, 2].map(|i| wall.verts[face[i] as usize]);
                let n = (b - a).cross(c - a);
                assert!(n.dot(a - mid) > 0.0, "{}: face {k} is inside out", f.ext());
            }
            let ramp = m.pieces.iter().find(|p| p.name.contains("Ramp")).unwrap();
            let Paint::Stock("smooth", c) = &m.paints[ramp.mat.unwrap()] else { panic!("{}: not plain", f.ext()) };
            assert!(c.iter().zip([40, 90, 200]).all(|(a, b)| a.abs_diff(b) <= 1), "{}: {c:?}", f.ext());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_stl_and_resizes() {
        let dir = folder("stl");
        let file = dir.join("t.stl");
        std::fs::write(&file, "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 0.02 0 0\nvertex 0 0 0.04\nendloop\nendfacet\nendsolid\n").unwrap();
        let m = read(&file).unwrap();
        assert_eq!(m.tris(), 1);
        assert_eq!(m.zoom, 100.0);
        assert!((m.bounds().1 - Vec3::new(2.0, 4.0, 0.0)).length() < 1e-3, "it stands up");
        std::fs::write(&file, "nothing").unwrap();
        assert!(read(&file).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
