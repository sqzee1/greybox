//! Export to FBX, glTF/GLB, OBJ and RBXM.

mod fbx;
mod gltf;
mod obj;
mod rbxm;

use crate::scene::{Kind, Tree};
use glam::{Quat, Vec2, Vec3};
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

/// A part's mesh ready for export (local vertices already at the final scale).
pub struct ExMesh {
    pub pos: Vec3,
    pub rot: Quat,
    pub color: [u8; 3],
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
    /// UV factor: 1 UV unit = 1 stud.
    uv_k: f32,
}

impl ExMesh {
    pub fn face_normal(&self, f: &[u32]) -> Vec3 {
        let mut n = Vec3::ZERO;
        for i in 0..f.len() {
            let a = self.verts[f[i] as usize];
            let b = self.verts[f[(i + 1) % f.len()] as usize];
            n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
        }
        let n = n.normalize_or_zero();
        if n == Vec3::ZERO {
            Vec3::Y
        } else {
            n
        }
    }

    /// Same grid projection used in the viewport.
    pub fn uv(&self, n: Vec3, p: Vec3) -> Vec2 {
        let u = if n.y.abs() > 0.999 { Vec3::X } else { Vec3::Y.cross(n).normalize() };
        let v = n.cross(u);
        Vec2::new(p.dot(u), p.dot(v)) * self.uv_k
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

fn collect(trees: &[Tree], scale: f32, out: &mut Vec<ExNode>) {
    for t in trees {
        if !t.visible {
            continue;
        }
        match &t.kind {
            Kind::Part(p) => {
                if p.negative {
                    continue;
                }
                let m = p.shape.mesh();
                out.push(ExNode {
                    name: t.name.clone(),
                    kind: ExKind::Mesh(ExMesh {
                        pos: p.pos * scale,
                        rot: p.rot.normalize(),
                        color: p.color,
                        verts: m.verts.iter().map(|v| *v * p.size * scale).collect(),
                        faces: m.convex_faces(p.size),
                        uv_k: 1.0 / scale,
                    }),
                });
            }
            _ => {
                let mut ch = Vec::new();
                collect(&t.children, scale, &mut ch);
                if !ch.is_empty() {
                    out.push(ExNode { name: t.name.clone(), kind: ExKind::Group(ch) });
                }
            }
        }
    }
}

/// Lists the distinct colors (one material per color).
fn materials(nodes: &[ExNode], out: &mut Vec<[u8; 3]>) {
    for n in nodes {
        match &n.kind {
            ExKind::Group(ch) => materials(ch, out),
            ExKind::Mesh(m) => {
                if !out.contains(&m.color) {
                    out.push(m.color);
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

/// The prototype grid of the app as an image, to upload to Roblox once: one
/// tile is 8 x 8 studs, with a transparent background so the color of the
/// part shows through.
pub const GRID_PNG: &[u8] = include_bytes!("../../assets/grid-texture.png");
pub const GRID_PNG_NAME: &str = "greybox-grid.png";

/// Turns what the user typed (a number, a link or "rbxassetid://...") into a
/// Roblox content id. `None` when there is no number in it.
pub fn rbx_asset(id: &str) -> Option<String> {
    // A link carries the id as its longest run of digits; a bare id is all digits.
    let digits = id.split(|c: char| !c.is_ascii_digit()).max_by_key(|s| s.len()).filter(|s| !s.is_empty())?;
    Some(format!("rbxassetid://{digits}"))
}

/// Exports the given trees. Returns a summary to show the user. `rbx_texture`
/// is the Roblox asset id of the grid image (only used by .rbxm; empty = no
/// texture, and the image is written next to the file, ready to upload).
pub fn export(trees: &[Tree], path: &Path, fmt: Format, scale: f32, rbx_texture: &str) -> Result<String, String> {
    let io = |e: std::io::Error| trf!("Could not write the file: {e}", "Não foi possível gravar o arquivo: {e}");
    if fmt == Format::Rbxm {
        // In Roblox the unit is the stud: the map always comes out 1:1, unscaled.
        let _ = scale;
        let texture = rbx_asset(rbx_texture);
        let (bytes, stats) = rbxm::write(trees, 1.0, texture.as_deref());
        if stats.instances == 0 {
            return Err(tr!("There are no visible parts to export.", "Não há peças visíveis para exportar.").into());
        }
        std::fs::write(path, bytes).map_err(io)?;
        let mut msg = trf!("{} instances exported", "{} instâncias exportadas", stats.instances);
        if stats.approx > 0 {
            msg += &trf!(" · {} edited mesh(es) became approximate blocks", " · {} malha(s) editada(s) viraram blocos aproximados", stats.approx);
        }
        if stats.cut > 0 {
            msg += &trf!(" · {} union(s) exported already cut", " · {} união(ões) exportadas já cortadas", stats.cut);
        }
        if stats.unions > 0 {
            msg += &trf!(" · {} union(s) exported as a model with the source parts", " · {} união(ões) exportadas como modelo com as peças de origem", stats.unions);
        }
        if texture.is_some() {
            msg += &trf!(" · grid texture on {} faces", " · textura de grade em {} faces", stats.textures);
        } else {
            let png = path.with_file_name(GRID_PNG_NAME);
            std::fs::write(&png, GRID_PNG).map_err(io)?;
            msg += &trf!(
                " · no texture: upload {} to Roblox and type its asset id in the export options",
                " · sem textura: envie {} para o Roblox e digite o id do asset nas opções de exportação",
                png.display()
            );
        }
        return Ok(msg);
    }
    let mut nodes = Vec::new();
    collect(trees, scale, &mut nodes);
    let (parts, tris) = count(&nodes);
    if parts == 0 {
        return Err(tr!("There are no visible parts to export.", "Não há peças visíveis para exportar.").into());
    }
    match fmt {
        Format::Obj => obj::write(&nodes, path).map_err(io)?,
        Format::Gltf => gltf::write(&nodes, path, false).map_err(io)?,
        Format::Glb => gltf::write(&nodes, path, true).map_err(io)?,
        Format::Fbx => std::fs::write(path, fbx::write(&nodes)).map_err(io)?,
        Format::Rbxm => unreachable!(),
    }
    Ok(trf!("{parts} parts · {tris} triangles", "{parts} peças · {tris} triângulos"))
}

#[cfg(test)]
pub(crate) fn rbxm_bytes(trees: &[Tree]) -> Vec<u8> {
    rbxm::write(trees, 1.0, None).0
}

#[cfg(test)]
pub(crate) fn rbxm_textured(trees: &[Tree], id: &str) -> Vec<u8> {
    rbxm::write(trees, 1.0, rbx_asset(id).as_deref()).0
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
        let door = Door { w: 5.0, h: 8.0, d: 1.4, door: true, top: Top::Arch };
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

    /// With an asset id, each face of a block gets a Texture with the grid.
    #[test]
    fn rbxm_grid_texture() {
        use crate::scene::Part;
        use glam::Vec3;
        let block = Part::block(Vec3::new(0.0, 4.0, 0.0), Vec3::new(8.0, 8.0, 0.5), [200, 200, 200]);
        let trees = [Tree { name: "Wall".into(), kind: Kind::Part(block), children: Vec::new(), visible: true, locked: false, fused: false, recipe: None }];
        assert_eq!(rbx_asset("https://create.roblox.com/store/asset/123456789/grid").as_deref(), Some("rbxassetid://123456789"));
        assert_eq!(rbx_asset("  "), None);
        let dom = rbx_binary::from_reader(rbxm_textured(&trees, "123456789").as_slice()).expect("invalid rbxm");
        let tex: Vec<_> = dom.descendants().filter(|i| i.class.as_str() == "Texture").collect();
        // Only the two 8 x 8 faces: the others are half a stud wide.
        assert_eq!(tex.len(), 2);
        for t in tex {
            assert_eq!(dom.get_by_ref(t.parent()).unwrap().class.as_str(), "Part");
            assert!(matches!(t.properties.get(&"StudsPerTileU".into()), Some(Variant::Float32(v)) if *v == 8.0));
            let content = format!("{:?}", t.properties.get(&"Texture".into()).or(t.properties.get(&"TextureContent".into())));
            assert!(content.contains("rbxassetid://123456789"), "{content}");
            assert!(t.properties.get(&"Face".into()).is_some());
        }
        assert!(rbx_binary::from_reader(rbxm_bytes(&trees).as_slice()).unwrap().descendants().all(|i| i.class.as_str() != "Texture"));
    }

    #[test]
    fn rbxm_ignores_scale() {
        let dir = std::env::temp_dir().join(format!("greybox_rbxm_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let trees = layout::demo();
        let (a, b) = (dir.join("a.rbxm"), dir.join("b.rbxm"));
        export(&trees, &a, Format::Rbxm, 1.0, "").unwrap();
        export(&trees, &b, Format::Rbxm, 0.28, "").unwrap();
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
        };
        trees.push(Tree::group("Facade", Kind::Folder, vec![Tree::part("Wall with door", merged)]));
        trees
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
        for fmt in Format::ALL {
            let path = dir.join(format!("scene.{}", fmt.ext()));
            let msg = export(&trees, &path, fmt, 1.0, "").unwrap();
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
