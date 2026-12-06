//! Exportação para FBX, glTF/GLB, OBJ e RBXM.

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
            Format::Glb => "GLB (glTF binário)",
            Format::Gltf => "glTF (+ .bin)",
            Format::Obj => "OBJ (+ .mtl)",
            Format::Rbxm => "RBXM (Roblox Studio)",
        }
    }

    pub fn from_ext(ext: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.ext().eq_ignore_ascii_case(ext))
    }
}

/// Malha de uma peça pronta para exportar (vértices locais já na escala final).
pub struct ExMesh {
    pub pos: Vec3,
    pub rot: Quat,
    pub color: [u8; 3],
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
    /// Fator para UV: 1 unidade de UV = 1 stud.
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

    /// Mesma projeção de grade usada na viewport.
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

/// Lista as cores distintas (um material por cor).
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

/// Exporta as árvores dadas. Retorna um resumo para mostrar ao usuário.
pub fn export(trees: &[Tree], path: &Path, fmt: Format, scale: f32) -> Result<String, String> {
    let io = |e: std::io::Error| format!("Não foi possível gravar o arquivo: {e}");
    if fmt == Format::Rbxm {
        // No Roblox a unidade é o stud: o mapa sai sempre 1 para 1, sem escala.
        let _ = scale;
        let (bytes, stats) = rbxm::write(trees, 1.0);
        if stats.instances == 0 {
            return Err("Não há peças visíveis para exportar.".into());
        }
        std::fs::write(path, bytes).map_err(io)?;
        let mut msg = format!("{} instâncias exportadas", stats.instances);
        if stats.approx > 0 {
            msg += &format!(" · {} malha(s) editada(s) viraram blocos aproximados", stats.approx);
        }
        if stats.unions > 0 {
            msg += &format!(" · {} união(ões) exportadas como modelo com as peças de origem", stats.unions);
        }
        return Ok(msg);
    }
    let mut nodes = Vec::new();
    collect(trees, scale, &mut nodes);
    let (parts, tris) = count(&nodes);
    if parts == 0 {
        return Err("Não há peças visíveis para exportar.".into());
    }
    match fmt {
        Format::Obj => obj::write(&nodes, path).map_err(io)?,
        Format::Gltf => gltf::write(&nodes, path, false).map_err(io)?,
        Format::Glb => gltf::write(&nodes, path, true).map_err(io)?,
        Format::Fbx => std::fs::write(path, fbx::write(&nodes)).map_err(io)?,
        Format::Rbxm => unreachable!(),
    }
    Ok(format!("{parts} peças · {tris} triângulos"))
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
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("rbxm inválido");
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
        assert_eq!(models, 1 + 3); // raiz + Sala + Corredor + Escada
        assert_eq!(folders, 2);

        // A plataforma azul: posição, tamanho e cor devem bater.
        let plat = dom.descendants().find(|i| i.name == "Plataforma").unwrap();
        let get = |name: &str| plat.properties.iter().find(|(k, _)| k.as_str() == name).map(|(_, v)| v.clone());
        match get("CFrame") {
            Some(Variant::CFrame(cf)) => {
                assert_eq!((cf.position.x, cf.position.y, cf.position.z), (20.0, 3.0, 14.0));
                assert_eq!(cf.orientation.x.x, 1.0);
            }
            other => panic!("CFrame ausente: {other:?}"),
        }
        match get("Size") {
            Some(Variant::Vector3(s)) => assert_eq!((s.x, s.y, s.z), (24.0, 6.0, 20.0)),
            other => panic!("Size ausente: {other:?}"),
        }
        match get("Color") {
            Some(Variant::Color3uint8(c)) => assert_eq!((c.r, c.g, c.b), (108, 142, 191)),
            other => panic!("Color ausente: {other:?}"),
        }
        assert!(matches!(get("Anchored"), Some(Variant::Bool(true))));

        // A rampa é girada: a matriz de rotação precisa sobreviver à viagem.
        let ramp = dom.descendants().find(|i| i.class.as_str() == "WedgePart").unwrap();
        match ramp.properties.iter().find(|(k, _)| k.as_str() == "CFrame").map(|(_, v)| v.clone()) {
            Some(Variant::CFrame(cf)) => {
                // Rampa do exemplo sobe na direção +Z (rotação identidade).
                assert!((cf.orientation.z.z - 1.0).abs() < 1e-5, "{:?}", cf.orientation);
            }
            other => panic!("CFrame ausente: {other:?}"),
        }
    }

    /// O RBXM sai sempre 1 para 1 em studs, qualquer que seja a escala pedida.
    #[test]
    fn rbxm_ignores_scale() {
        let dir = std::env::temp_dir().join(format!("greybox_rbxm_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let trees = layout::demo();
        let (a, b) = (dir.join("a.rbxm"), dir.join("b.rbxm"));
        export(&trees, &a, Format::Rbxm, 1.0).unwrap();
        export(&trees, &b, Format::Rbxm, 0.28).unwrap();
        let (a, b) = (std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
        assert!(a == b, "a escala alterou o RBXM");
        assert!(a == rbxm_bytes(&trees));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rbxm_many_parts_compress() {
        // Muitas peças iguais exercitam o compressor LZ4 com repetições longas.
        let p = layout::Params::default();
        let mut trees = Vec::new();
        for i in 0..500 {
            trees.push(layout::pillar(glam::Vec3::new(i as f32 * 3.0, 0.0, (i % 7) as f32), 0.0, &p));
        }
        let bytes = rbxm_bytes(&trees);
        let dom = rbx_binary::from_reader(bytes.as_slice()).expect("rbxm inválido");
        assert_eq!(dom.descendants().filter(|i| i.class.as_str() == "Part").count(), 500);
        let last = dom.descendants().filter(|i| i.class.as_str() == "Part").last().unwrap();
        match last.properties.iter().find(|(k, _)| k.as_str() == "CFrame").map(|(_, v)| v.clone()) {
            Some(Variant::CFrame(cf)) => assert_eq!(cf.position.x, 499.0 * 3.0),
            other => panic!("CFrame ausente: {other:?}"),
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

    /// Cena com peças giradas, rampa, união com corte e pastas aninhadas.
    fn rich_scene() -> Vec<Tree> {
        let p = layout::Params::default();
        let mut trees = layout::demo();
        trees.push(layout::wall(Vec3::new(30.0, 0.0, -30.0), Vec3::new(38.0, 0.0, -22.0), 0.0, &p).unwrap());
        let mut tilted = Part::block(Vec3::new(-36.0, 9.0, 28.0), Vec3::new(2.0, 6.0, 4.0), [196, 84, 84]);
        tilted.rot = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.5) * Quat::from_rotation_z(-0.3);
        trees.push(Tree::part("Inclinado", tilted));

        // Parede com porta recortada (união com peça negativa).
        let wall = Part::block(Vec3::new(0.0, 6.0, 30.0), Vec3::new(20.0, 12.0, 1.0), [163, 162, 165]);
        let door = layout::opening(&wall, Vec3::new(2.0, 3.0, 30.5), Vec3::Z, 5.0, 8.0, None, 1.0).unwrap();
        let polys = csg::subtract(csg::part_polys(&wall), csg::part_polys(&door));
        let (c, size, mesh) = csg::to_mesh(&polys).unwrap();
        let mut sources = vec![Tree::part("Parede", wall), Tree::part("Porta", door)];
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
        trees.push(Tree::group("Fachada", Kind::Folder, vec![Tree::part("Parede com porta", merged)]));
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
            let path = dir.join(format!("cena.{}", fmt.ext()));
            let msg = export(&trees, &path, fmt, 1.0).unwrap();
            println!("{}: {msg}", fmt.ext());
            assert!(std::fs::metadata(&path).unwrap().len() > 500);
        }
        std::fs::write(
            dir.join("cena.greybox"),
            format!("{{\"greybox\":1,\"root\":{}}}", serde_json::to_string(&trees).unwrap()),
        )
        .unwrap();
    }
}
