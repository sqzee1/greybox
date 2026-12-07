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
                        faces: m.faces.clone(),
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

/// Exports the given trees. Returns a summary to show the user.
pub fn export(trees: &[Tree], path: &Path, fmt: Format, scale: f32) -> Result<String, String> {
    let io = |e: std::io::Error| trf!("Could not write the file: {e}", "Não foi possível gravar o arquivo: {e}");
    if fmt == Format::Rbxm {
        // In Roblox the unit is the stud: the map always comes out 1:1, unscaled.
        let _ = scale;
        let (bytes, stats) = rbxm::write(trees, 1.0);
        if stats.instances == 0 {
            return Err(tr!("There are no visible parts to export.", "Não há peças visíveis para exportar.").into());
        }
        std::fs::write(path, bytes).map_err(io)?;
        let mut msg = trf!("{} instances exported", "{} instâncias exportadas", stats.instances);
        if stats.approx > 0 {
            msg += &trf!(
                " · {} part(s) with no Roblox equivalent became approximate blocks",
                " · {} peça(s) sem equivalente no Roblox viraram blocos aproximados",
                stats.approx
            );
        }
        if stats.unions > 0 {
            msg += &trf!(" · {} union(s) exported as a model with the source parts", " · {} união(ões) exportadas como modelo com as peças de origem", stats.unions);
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
    rbxm::write(trees, 1.0).0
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
        // The hexagon goes out as a Model with three blocks instead of one part.
        assert_eq!(parts + wedges, expected + 2);
        assert_eq!(wedges, 1);
        assert_eq!(models, 1 + 3 + 1); // root + Room + Hallway + Stairs + Hexagon
        assert_eq!(folders, 3);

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

    /// Cylinders and spheres become real Roblox shapes; a hexagon is rebuilt from blocks.
    #[test]
    fn rbxm_shapes() {
        use crate::scene::{Part, Shape};
        use glam::Vec3;
        let solid = |name: &str, shape: Shape, size: Vec3| Tree::part(name, Part { shape, ..Part::block(Vec3::new(0.0, 5.0, 0.0), size, [10, 20, 30]) });
        let trees = vec![
            solid("Cylinder", Shape::Prism(32), Vec3::new(4.0, 10.0, 4.0)),
            solid("Ball", Shape::Sphere, Vec3::splat(6.0)),
            solid("Hexagon", Shape::Prism(6), Vec3::new(8.0, 3.0, 8.0 * crate::mesh::regular_aspect(6))),
            solid("Triangle", Shape::Prism(3), Vec3::new(6.0, 2.0, 5.0)),
            solid("Cone", Shape::Cone(32), Vec3::new(4.0, 6.0, 4.0)),
        ];
        let (bytes, stats) = rbxm::write(&trees, 1.0);
        assert_eq!(stats.approx, 1, "only the cone has no Roblox equivalent");
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("invalid rbxm");
        let prop = |inst: &rbx_dom_weak::Instance, name: &str| inst.properties.iter().find(|(k, _)| k.as_str() == name).map(|(_, v)| v.clone());
        let find = |name: &str| dom.descendants().find(|i| i.name == name).unwrap();

        let cyl = find("Cylinder");
        assert!(matches!(prop(cyl, "Shape"), Some(Variant::Enum(e)) if e.to_u32() == 2), "{:?}", prop(cyl, "Shape"));
        match (prop(cyl, "Size"), prop(cyl, "CFrame")) {
            (Some(Variant::Vector3(s)), Some(Variant::CFrame(cf))) => {
                // Length along the part's X, which points up.
                assert_eq!((s.x, s.y, s.z), (10.0, 4.0, 4.0));
                assert!((cf.orientation.y.x - 1.0).abs() < 1e-5, "{:?}", cf.orientation);
            }
            other => panic!("cylinder: {other:?}"),
        }
        assert!(matches!(prop(find("Ball"), "Shape"), Some(Variant::Enum(e)) if e.to_u32() == 0));

        let hex = find("Hexagon");
        assert_eq!(hex.class.as_str(), "Model");
        assert_eq!(hex.children().len(), 3);
        // Every corner of the prism must land on a corner of one of the blocks.
        for (sides, size) in [(6u8, Vec3::new(8.0, 3.0, 8.0 * crate::mesh::regular_aspect(6))), (8, Vec3::new(5.0, 2.0, 5.0))] {
            let part = Part { shape: Shape::Prism(sides), ..Part::block(Vec3::new(3.0, 1.0, -2.0), size, [1, 2, 3]) };
            let (bytes, _) = rbxm::write(&[Tree::part("P", part.clone())], 1.0);
            let dom = rbx_binary::from_reader(bytes.as_slice()).unwrap();
            let boxes: Vec<(glam::Mat3, Vec3, Vec3)> = dom
                .descendants()
                .filter(|i| i.class.as_str() == "Part")
                .map(|i| match (prop(i, "CFrame"), prop(i, "Size")) {
                    (Some(Variant::CFrame(cf)), Some(Variant::Vector3(s))) => {
                        let o = cf.orientation;
                        // Rows of the matrix: world = position + M * local.
                        let m = glam::Mat3::from_cols(Vec3::new(o.x.x, o.y.x, o.z.x), Vec3::new(o.x.y, o.y.y, o.z.y), Vec3::new(o.x.z, o.y.z, o.z.z));
                        (m, Vec3::new(cf.position.x, cf.position.y, cf.position.z), Vec3::new(s.x, s.y, s.z))
                    }
                    other => panic!("{other:?}"),
                })
                .collect();
            assert_eq!(boxes.len(), sides as usize / 2);
            for v in part.world_verts() {
                let on_corner = boxes.iter().any(|(m, pos, size)| {
                    let l = (m.transpose() * (v - *pos)).abs() - *size * 0.5;
                    l.abs().max_element() < 1e-3
                });
                assert!(on_corner, "{sides} sides: corner {v} is not on any block");
            }
        }
        let tri = find("Triangle");
        assert_eq!(tri.children().len(), 2);
        assert!(tri.children().iter().all(|c| dom.get_by_ref(*c).unwrap().class.as_str() == "WedgePart"));
    }

    /// RBXM always comes out 1:1 in studs, whatever scale is requested.
    #[test]
    fn rbxm_ignores_scale() {
        let dir = std::env::temp_dir().join(format!("greybox_rbxm_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let trees = layout::demo();
        let (a, b) = (dir.join("a.rbxm"), dir.join("b.rbxm"));
        export(&trees, &a, Format::Rbxm, 1.0).unwrap();
        export(&trees, &b, Format::Rbxm, 0.28).unwrap();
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
            trees.push(layout::pillar(glam::Vec3::new(i as f32 * 3.0, 0.0, (i % 7) as f32), 0.0, &p));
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
        trees.push(layout::wall(Vec3::new(30.0, 0.0, -30.0), Vec3::new(38.0, 0.0, -22.0), 0.0, &p).unwrap());
        let mut tilted = Part::block(Vec3::new(-36.0, 9.0, 28.0), Vec3::new(2.0, 6.0, 4.0), [196, 84, 84]);
        tilted.rot = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.5) * Quat::from_rotation_z(-0.3);
        trees.push(Tree::part("Tilted", tilted));

        // Wall with a door cut out (union with a negative part).
        let wall = Part::block(Vec3::new(0.0, 6.0, 30.0), Vec3::new(20.0, 12.0, 1.0), [163, 162, 165]);
        let door = layout::opening(&wall, Vec3::new(2.0, 3.0, 30.5), Vec3::Z, 5.0, 8.0, None, 1.0).unwrap();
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
            let msg = export(&trees, &path, fmt, 1.0).unwrap();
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
