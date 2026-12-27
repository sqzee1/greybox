//! Binary FBX 7.4, with hierarchy, normals, UVs, one material per color and
//! the images of the materials inside the file.
//! File unit: meters (UnitScaleFactor = 100), Y axis up.

use super::{ExKind, ExMat, ExNode, Img};
use glam::EulerRot;

enum Prop {
    Bool(bool),
    I32(i32),
    F64(f64),
    I64(i64),
    Str(Vec<u8>),
    Raw(Vec<u8>),
    F64s(Vec<f64>),
    I32s(Vec<i32>),
}

struct Node {
    name: &'static str,
    props: Vec<Prop>,
    children: Vec<Node>,
}

fn s(v: &str) -> Prop {
    Prop::Str(v.as_bytes().to_vec())
}

/// Object name in the binary format: "Name\0\x01Class".
fn obj_name(name: &str, class: &str) -> Prop {
    let mut b = name.as_bytes().to_vec();
    b.extend([0, 1]);
    b.extend(class.as_bytes());
    Prop::Str(b)
}

fn node(name: &'static str, props: Vec<Prop>, children: Vec<Node>) -> Node {
    Node { name, props, children }
}

fn leaf(name: &'static str, props: Vec<Prop>) -> Node {
    Node { name, props, children: Vec::new() }
}

/// A "P" entry of a Properties70 block.
fn p(name: &str, ty: &str, ty2: &str, flags: &str, values: Vec<Prop>) -> Node {
    let mut props = vec![s(name), s(ty), s(ty2), s(flags)];
    props.extend(values);
    leaf("P", props)
}

fn p_int(name: &str, v: i32) -> Node {
    p(name, "int", "Integer", "", vec![Prop::I32(v)])
}

fn p_f64(name: &str, v: f64) -> Node {
    p(name, "double", "Number", "", vec![Prop::F64(v)])
}

fn p_vec(name: &str, ty: &str, ty2: &str, flags: &str, v: [f64; 3]) -> Node {
    p(name, ty, ty2, flags, vec![Prop::F64(v[0]), Prop::F64(v[1]), Prop::F64(v[2])])
}

fn write_prop(out: &mut Vec<u8>, prop: &Prop) {
    match prop {
        Prop::Bool(v) => {
            out.push(b'C');
            out.push(*v as u8);
        }
        Prop::I32(v) => {
            out.push(b'I');
            out.extend(v.to_le_bytes());
        }
        Prop::F64(v) => {
            out.push(b'D');
            out.extend(v.to_le_bytes());
        }
        Prop::I64(v) => {
            out.push(b'L');
            out.extend(v.to_le_bytes());
        }
        Prop::Str(v) => {
            out.push(b'S');
            out.extend((v.len() as u32).to_le_bytes());
            out.extend(v);
        }
        Prop::Raw(v) => {
            out.push(b'R');
            out.extend((v.len() as u32).to_le_bytes());
            out.extend(v);
        }
        Prop::F64s(v) => {
            out.push(b'd');
            out.extend((v.len() as u32).to_le_bytes());
            out.extend(0u32.to_le_bytes());
            out.extend(((v.len() * 8) as u32).to_le_bytes());
            for x in v {
                out.extend(x.to_le_bytes());
            }
        }
        Prop::I32s(v) => {
            out.push(b'i');
            out.extend((v.len() as u32).to_le_bytes());
            out.extend(0u32.to_le_bytes());
            out.extend(((v.len() * 4) as u32).to_le_bytes());
            for x in v {
                out.extend(x.to_le_bytes());
            }
        }
    }
}

const SENTINEL: [u8; 13] = [0; 13];

fn write_node(out: &mut Vec<u8>, n: &Node, is_last: bool) {
    let start = out.len();
    out.extend([0u8; 12]); // end offset, property count, property list length
    out.push(n.name.len() as u8);
    out.extend(n.name.as_bytes());
    let props_start = out.len();
    for prop in &n.props {
        write_prop(out, prop);
    }
    let props_len = out.len() - props_start;
    if !n.children.is_empty() {
        let last = n.children.len() - 1;
        for (i, c) in n.children.iter().enumerate() {
            write_node(out, c, i == last);
        }
        out.extend(SENTINEL);
    } else if n.props.is_empty() && !is_last {
        out.extend(SENTINEL);
    }
    let end = out.len() as u32;
    out[start..start + 4].copy_from_slice(&end.to_le_bytes());
    out[start + 4..start + 8].copy_from_slice(&(n.props.len() as u32).to_le_bytes());
    out[start + 8..start + 12].copy_from_slice(&(props_len as u32).to_le_bytes());
}

struct Scene {
    objects: Vec<Node>,
    connections: Vec<Node>,
    next_id: i64,
    mat_ids: Vec<i64>,
    textures: usize,
    models: usize,
    geometries: usize,
}

impl Scene {
    fn id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    fn connect(&mut self, child: i64, parent: i64) {
        self.connections.push(leaf("C", vec![s("OO"), Prop::I64(child), Prop::I64(parent)]));
    }

    fn model(&mut self, name: &str, class: &str, pos: [f64; 3], rot: [f64; 3], parent: i64) -> i64 {
        let id = self.id();
        self.models += 1;
        self.objects.push(node(
            "Model",
            vec![Prop::I64(id), obj_name(name, "Model"), s(class)],
            vec![
                leaf("Version", vec![Prop::I32(232)]),
                node(
                    "Properties70",
                    vec![],
                    vec![
                        p_vec("Lcl Translation", "Lcl Translation", "", "A", pos),
                        p_vec("Lcl Rotation", "Lcl Rotation", "", "A", rot),
                        p_vec("Lcl Scaling", "Lcl Scaling", "", "A", [1.0; 3]),
                        p_int("DefaultAttributeIndex", 0),
                        p("InheritType", "enum", "", "", vec![Prop::I32(1)]),
                    ],
                ),
                leaf("MultiLayer", vec![Prop::I32(0)]),
                leaf("MultiTake", vec![Prop::I32(0)]),
                leaf("Shading", vec![Prop::Bool(true)]),
                leaf("Culling", vec![s("CullingOff")]),
            ],
        ));
        self.connect(id, parent);
        id
    }

    fn add(&mut self, n: &ExNode, parent: i64) {
        match &n.kind {
            ExKind::Group(ch) => {
                let id = self.model(&n.name, "Null", [0.0; 3], [0.0; 3], parent);
                for c in ch {
                    self.add(c, id);
                }
            }
            ExKind::Mesh(m) => {
                let (rz, ry, rx) = m.rot.to_euler(EulerRot::ZYX);
                let rot = [rx.to_degrees() as f64, ry.to_degrees() as f64, rz.to_degrees() as f64];
                let model = self.model(&n.name, "Mesh", m.pos.as_dvec3().to_array(), rot, parent);

                let verts: Vec<f64> = m.verts.iter().flat_map(|v| v.as_dvec3().to_array()).collect();
                let mut index = Vec::new();
                let mut normals = Vec::new();
                let mut uvs = Vec::new();
                let mut uv_index = Vec::new();
                let mut at = 0;
                for f in &m.faces {
                    for (k, i) in f.iter().enumerate() {
                        // The last index of each polygon is marked with a bitwise complement.
                        index.push(if k + 1 == f.len() { !(*i as i32) } else { *i as i32 });
                        normals.extend(m.nrms[at].as_dvec3().to_array());
                        let uv = m.uvs[at];
                        at += 1;
                        uv_index.push((uvs.len() / 2) as i32);
                        uvs.extend([uv.x as f64, uv.y as f64]);
                    }
                }
                let layer_elem = |ty: &str| {
                    node("LayerElement", vec![], vec![leaf("Type", vec![s(ty)]), leaf("TypedIndex", vec![Prop::I32(0)])])
                };
                let geo = self.id();
                self.geometries += 1;
                self.objects.push(node(
                    "Geometry",
                    vec![Prop::I64(geo), obj_name(&n.name, "Geometry"), s("Mesh")],
                    vec![
                        leaf("Vertices", vec![Prop::F64s(verts)]),
                        leaf("PolygonVertexIndex", vec![Prop::I32s(index)]),
                        leaf("GeometryVersion", vec![Prop::I32(124)]),
                        node(
                            "LayerElementNormal",
                            vec![Prop::I32(0)],
                            vec![
                                leaf("Version", vec![Prop::I32(101)]),
                                leaf("Name", vec![s("")]),
                                leaf("MappingInformationType", vec![s("ByPolygonVertex")]),
                                leaf("ReferenceInformationType", vec![s("Direct")]),
                                leaf("Normals", vec![Prop::F64s(normals)]),
                            ],
                        ),
                        node(
                            "LayerElementUV",
                            vec![Prop::I32(0)],
                            vec![
                                leaf("Version", vec![Prop::I32(101)]),
                                leaf("Name", vec![s("UVMap")]),
                                leaf("MappingInformationType", vec![s("ByPolygonVertex")]),
                                leaf("ReferenceInformationType", vec![s("IndexToDirect")]),
                                leaf("UV", vec![Prop::F64s(uvs)]),
                                leaf("UVIndex", vec![Prop::I32s(uv_index)]),
                            ],
                        ),
                        node(
                            "LayerElementMaterial",
                            vec![Prop::I32(0)],
                            vec![
                                leaf("Version", vec![Prop::I32(101)]),
                                leaf("Name", vec![s("")]),
                                leaf("MappingInformationType", vec![s("AllSame")]),
                                leaf("ReferenceInformationType", vec![s("IndexToDirect")]),
                                leaf("Materials", vec![Prop::I32s(vec![0])]),
                            ],
                        ),
                        node(
                            "Layer",
                            vec![Prop::I32(0)],
                            vec![
                                leaf("Version", vec![Prop::I32(100)]),
                                layer_elem("LayerElementNormal"),
                                layer_elem("LayerElementUV"),
                                layer_elem("LayerElementMaterial"),
                            ],
                        ),
                    ],
                ));
                self.connect(geo, model);
                let mat = self.mat_ids[m.mat];
                self.connect(mat, model);
            }
        }
    }
}

fn definitions(sc: &Scene) -> Node {
    let object_type = |name: &str, count: usize, template: Option<(&str, Vec<Node>)>| {
        let mut ch = vec![leaf("Count", vec![Prop::I32(count as i32)])];
        if let Some((tname, props)) = template {
            ch.push(node("PropertyTemplate", vec![s(tname)], vec![node("Properties70", vec![], props)]));
        }
        node("ObjectType", vec![s(name)], ch)
    };
    let mut ch = vec![leaf("Version", vec![Prop::I32(100)])];
    let mut total = 1;
    let mut types = vec![object_type("GlobalSettings", 1, None)];
    if sc.geometries > 0 {
        total += sc.geometries;
        types.push(object_type(
            "Geometry",
            sc.geometries,
            Some((
                "FbxMesh",
                vec![
                    p_vec("Color", "ColorRGB", "Color", "", [0.8; 3]),
                    p_vec("BBoxMin", "Vector3D", "Vector", "", [0.0; 3]),
                    p_vec("BBoxMax", "Vector3D", "Vector", "", [0.0; 3]),
                    p("Primary Visibility", "bool", "", "", vec![Prop::I32(1)]),
                    p("Casts Shadows", "bool", "", "", vec![Prop::I32(1)]),
                    p("Receive Shadows", "bool", "", "", vec![Prop::I32(1)]),
                ],
            )),
        ));
    }
    if sc.models > 0 {
        total += sc.models;
        types.push(object_type(
            "Model",
            sc.models,
            Some((
                "FbxNode",
                vec![
                    p("QuaternionInterpolate", "enum", "", "", vec![Prop::I32(0)]),
                    p_vec("RotationOffset", "Vector3D", "Vector", "", [0.0; 3]),
                    p_vec("RotationPivot", "Vector3D", "Vector", "", [0.0; 3]),
                    p_vec("ScalingOffset", "Vector3D", "Vector", "", [0.0; 3]),
                    p_vec("ScalingPivot", "Vector3D", "Vector", "", [0.0; 3]),
                    p("TranslationActive", "bool", "", "", vec![Prop::I32(0)]),
                    p("RotationActive", "bool", "", "", vec![Prop::I32(0)]),
                    p("RotationOrder", "enum", "", "", vec![Prop::I32(0)]),
                    p("InheritType", "enum", "", "", vec![Prop::I32(0)]),
                    p("ScalingActive", "bool", "", "", vec![Prop::I32(0)]),
                    p_vec("PreRotation", "Vector3D", "Vector", "", [0.0; 3]),
                    p_vec("PostRotation", "Vector3D", "Vector", "", [0.0; 3]),
                    p_vec("Lcl Translation", "Lcl Translation", "", "A", [0.0; 3]),
                    p_vec("Lcl Rotation", "Lcl Rotation", "", "A", [0.0; 3]),
                    p_vec("Lcl Scaling", "Lcl Scaling", "", "A", [1.0; 3]),
                    p("Visibility", "Visibility", "", "A", vec![Prop::F64(1.0)]),
                    p("Visibility Inheritance", "Visibility Inheritance", "", "", vec![Prop::I32(1)]),
                    p_int("DefaultAttributeIndex", -1),
                ],
            )),
        ));
    }
    if sc.textures > 0 {
        total += sc.textures * 2;
        types.push(object_type("Texture", sc.textures, None));
        types.push(object_type("Video", sc.textures, None));
    }
    if !sc.mat_ids.is_empty() {
        total += sc.mat_ids.len();
        types.push(object_type(
            "Material",
            sc.mat_ids.len(),
            Some((
                "FbxSurfaceLambert",
                vec![
                    p("ShadingModel", "KString", "", "", vec![s("Lambert")]),
                    p("MultiLayer", "bool", "", "", vec![Prop::I32(0)]),
                    p_vec("EmissiveColor", "Color", "", "A", [0.0; 3]),
                    p("EmissiveFactor", "Number", "", "A", vec![Prop::F64(1.0)]),
                    p_vec("AmbientColor", "Color", "", "A", [0.2; 3]),
                    p("AmbientFactor", "Number", "", "A", vec![Prop::F64(1.0)]),
                    p_vec("DiffuseColor", "Color", "", "A", [0.8; 3]),
                    p("DiffuseFactor", "Number", "", "A", vec![Prop::F64(1.0)]),
                    p_vec("TransparentColor", "Color", "", "A", [0.0; 3]),
                    p("TransparencyFactor", "Number", "", "A", vec![Prop::F64(0.0)]),
                    p("Opacity", "Number", "", "A", vec![Prop::F64(1.0)]),
                ],
            )),
        ));
    }
    ch.push(leaf("Count", vec![Prop::I32(total as i32)]));
    ch.extend(types);
    node("Definitions", vec![], ch)
}

pub fn write(nodes: &[ExNode], mats: &[&ExMat]) -> Vec<u8> {
    let mut sc = Scene {
        objects: Vec::new(),
        connections: Vec::new(),
        next_id: 1_000_000,
        mat_ids: Vec::new(),
        textures: 0,
        models: 0,
        geometries: 0,
    };
    for m in mats {
        let id = sc.id();
        sc.mat_ids.push(id);
        let shiny = m.paint.mat.is_some();
        let mut props = vec![
            p_vec("DiffuseColor", "Color", "", "A", m.color.map(|v| v as f64)),
            p("DiffuseFactor", "Number", "", "A", vec![Prop::F64(1.0)]),
            p_vec("AmbientColor", "Color", "", "A", [0.0; 3]),
        ];
        if shiny {
            // Roughness and metal the way Blender reads and writes them.
            let gloss = 1.0 - m.rough as f64;
            props.extend([
                p_vec("EmissiveColor", "Color", "", "A", m.glow.map(|v| v as f64)),
                p("EmissiveFactor", "Number", "", "A", vec![Prop::F64(1.0)]),
                p_vec("SpecularColor", "Color", "", "A", [0.8; 3]),
                p("SpecularFactor", "Number", "", "A", vec![Prop::F64(0.25)]),
                p("ShininessExponent", "Number", "", "A", vec![Prop::F64(gloss * gloss * 100.0)]),
                p("ReflectionFactor", "Number", "", "A", vec![Prop::F64(m.metal as f64)]),
                p("TransparencyFactor", "Number", "", "A", vec![Prop::F64(1.0 - m.alpha as f64)]),
                p("Opacity", "Number", "", "A", vec![Prop::F64(m.alpha as f64)]),
            ]);
        }
        sc.objects.push(node(
            "Material",
            vec![Prop::I64(id), obj_name(&m.name, "Material"), s("")],
            vec![
                leaf("Version", vec![Prop::I32(102)]),
                leaf("ShadingModel", vec![s(if shiny { "phong" } else { "lambert" })]),
                leaf("MultiLayer", vec![Prop::I32(0)]),
                node("Properties70", vec![], props),
            ],
        ));
        for (k, slot) in [(Img::Color, "DiffuseColor"), (Img::Normal, "NormalMap"), (Img::Rough, "ShininessExponent"), (Img::Metal, "ReflectionFactor"), (Img::Glow, "EmissiveColor")] {
            let Some(data) = m.images.get(&k) else { continue };
            let file = m.file(k);
            let (tex, video) = (sc.id(), sc.id());
            sc.textures += 1;
            sc.objects.push(node(
                "Video",
                vec![Prop::I64(video), obj_name(&file, "Video"), s("Clip")],
                vec![
                    leaf("Type", vec![s("Clip")]),
                    node("Properties70", vec![], vec![p("Path", "KString", "XRefUrl", "", vec![s(&file)])]),
                    leaf("UseMipMap", vec![Prop::I32(0)]),
                    leaf("Filename", vec![s(&file)]),
                    leaf("RelativeFilename", vec![s(&file)]),
                    leaf("Content", vec![Prop::Raw(data.clone())]),
                ],
            ));
            sc.objects.push(node(
                "Texture",
                vec![Prop::I64(tex), obj_name(&file, "Texture"), s("")],
                vec![
                    leaf("Type", vec![s("TextureVideoClip")]),
                    leaf("Version", vec![Prop::I32(202)]),
                    leaf("TextureName", vec![obj_name(&file, "Texture")]),
                    leaf("Media", vec![obj_name(&file, "Video")]),
                    leaf("FileName", vec![s(&file)]),
                    leaf("RelativeFilename", vec![s(&file)]),
                    node("Properties70", vec![], vec![p("UVSet", "KString", "", "", vec![s("UVMap")]), p("UseMaterial", "bool", "", "", vec![Prop::I32(1)])]),
                ],
            ));
            sc.connect(video, tex);
            sc.connections.push(leaf("C", vec![s("OP"), Prop::I64(tex), Prop::I64(id), s(slot)]));
        }
    }
    for n in nodes {
        sc.add(n, 0);
    }

    let doc_id = sc.id();
    let header = node(
        "FBXHeaderExtension",
        vec![],
        vec![
            leaf("FBXHeaderVersion", vec![Prop::I32(1003)]),
            leaf("FBXVersion", vec![Prop::I32(7400)]),
            leaf("EncryptionType", vec![Prop::I32(0)]),
            node(
                "CreationTimeStamp",
                vec![],
                vec![
                    leaf("Version", vec![Prop::I32(1000)]),
                    leaf("Year", vec![Prop::I32(2026)]),
                    leaf("Month", vec![Prop::I32(1)]),
                    leaf("Day", vec![Prop::I32(1)]),
                    leaf("Hour", vec![Prop::I32(0)]),
                    leaf("Minute", vec![Prop::I32(0)]),
                    leaf("Second", vec![Prop::I32(0)]),
                    leaf("Millisecond", vec![Prop::I32(0)]),
                ],
            ),
            leaf("Creator", vec![s("Greybox")]),
            node(
                "SceneInfo",
                vec![obj_name("GlobalInfo", "SceneInfo"), s("UserData")],
                vec![
                    leaf("Type", vec![s("UserData")]),
                    leaf("Version", vec![Prop::I32(100)]),
                    node(
                        "MetaData",
                        vec![],
                        vec![
                            leaf("Version", vec![Prop::I32(100)]),
                            leaf("Title", vec![s("")]),
                            leaf("Subject", vec![s("")]),
                            leaf("Author", vec![s("")]),
                            leaf("Keywords", vec![s("")]),
                            leaf("Revision", vec![s("")]),
                            leaf("Comment", vec![s("")]),
                        ],
                    ),
                ],
            ),
        ],
    );
    let settings = node(
        "GlobalSettings",
        vec![],
        vec![
            leaf("Version", vec![Prop::I32(1000)]),
            node(
                "Properties70",
                vec![],
                vec![
                    p_int("UpAxis", 1),
                    p_int("UpAxisSign", 1),
                    p_int("FrontAxis", 2),
                    p_int("FrontAxisSign", 1),
                    p_int("CoordAxis", 0),
                    p_int("CoordAxisSign", 1),
                    p_int("OriginalUpAxis", -1),
                    p_int("OriginalUpAxisSign", 1),
                    p_f64("UnitScaleFactor", 100.0),
                    p_f64("OriginalUnitScaleFactor", 100.0),
                    p_vec("AmbientColor", "ColorRGB", "Color", "", [0.0; 3]),
                    p("DefaultCamera", "KString", "", "", vec![s("Producer Perspective")]),
                    p("TimeMode", "enum", "", "", vec![Prop::I32(11)]),
                    p("TimeSpanStart", "KTime", "Time", "", vec![Prop::I64(0)]),
                    p("TimeSpanStop", "KTime", "Time", "", vec![Prop::I64(46186158000)]),
                    p_f64("CustomFrameRate", 24.0),
                ],
            ),
        ],
    );
    let documents = node(
        "Documents",
        vec![],
        vec![
            leaf("Count", vec![Prop::I32(1)]),
            node(
                "Document",
                vec![Prop::I64(doc_id), s("Scene"), s("Scene")],
                vec![
                    node(
                        "Properties70",
                        vec![],
                        vec![
                            p("SourceObject", "object", "", "", vec![]),
                            p("ActiveAnimStackName", "KString", "", "", vec![s("")]),
                        ],
                    ),
                    leaf("RootNode", vec![Prop::I64(0)]),
                ],
            ),
        ],
    );
    let defs = definitions(&sc);
    let root = vec![
        header,
        leaf("FileId", vec![Prop::Raw(vec![0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b, 0xfc, 0xf1])]),
        leaf("CreationTime", vec![s("1970-01-01 10:00:00:000")]),
        leaf("Creator", vec![s("Greybox")]),
        settings,
        documents,
        node("References", vec![], vec![]),
        defs,
        node("Objects", vec![], sc.objects),
        node("Connections", vec![], sc.connections),
        node("Takes", vec![], vec![leaf("Current", vec![s("")])]),
    ];

    let mut out = Vec::new();
    out.extend(b"Kaydara FBX Binary  \x00\x1a\x00");
    out.extend(7400u32.to_le_bytes());
    let last = root.len() - 1;
    for (i, n) in root.iter().enumerate() {
        write_node(&mut out, n, i == last);
    }
    out.extend(SENTINEL);
    // Footer in the same format written by Blender's exporter.
    out.extend([0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26, 0x7e]);
    out.extend([0u8; 4]);
    let pad = ((out.len() + 15) & !15) - out.len();
    out.extend(std::iter::repeat(0u8).take(if pad == 0 { 16 } else { pad }));
    out.extend(7400u32.to_le_bytes());
    out.extend([0u8; 120]);
    out.extend([0xf8, 0x5a, 0x8c, 0x6a, 0xde, 0xf5, 0xd9, 0x7e, 0xec, 0xe9, 0x0c, 0xe3, 0x75, 0x8f, 0x29, 0x0b]);
    out
}
