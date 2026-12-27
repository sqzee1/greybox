//! glTF 2.0 (.gltf + .bin) and GLB.

use super::{images_dir, ExKind, ExMat, ExNode, Img};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Default)]
struct Builder {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

impl Builder {
    fn view(&mut self, data: &[u8], target: u32) -> usize {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(data);
        self.views.push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": data.len(), "target": target }));
        self.views.len() - 1
    }

    fn floats(&mut self, data: &[f32], comps: usize, ty: &str, bounds: bool) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_le_bytes()).collect();
        let view = self.view(&bytes, 34962);
        let mut acc = json!({ "bufferView": view, "componentType": 5126, "count": data.len() / comps, "type": ty });
        if bounds {
            let mut lo = vec![f32::INFINITY; comps];
            let mut hi = vec![f32::NEG_INFINITY; comps];
            for c in data.chunks(comps) {
                for i in 0..comps {
                    lo[i] = lo[i].min(c[i]);
                    hi[i] = hi[i].max(c[i]);
                }
            }
            acc["min"] = json!(lo);
            acc["max"] = json!(hi);
        }
        self.accessors.push(acc);
        self.accessors.len() - 1
    }

    fn node(&mut self, n: &ExNode) -> usize {
        match &n.kind {
            ExKind::Group(ch) => {
                let children: Vec<usize> = ch.iter().map(|c| self.node(c)).collect();
                self.nodes.push(json!({ "name": n.name, "children": children }));
            }
            ExKind::Mesh(m) => {
                let mut pos = Vec::new();
                let mut nrm = Vec::new();
                let mut uv = Vec::new();
                let mut idx: Vec<u32> = Vec::new();
                let mut at = 0;
                for f in &m.faces {
                    let base = (pos.len() / 3) as u32;
                    for i in f {
                        pos.extend(m.verts[*i as usize].to_array());
                        nrm.extend(m.nrms[at].to_array());
                        uv.extend([m.uvs[at].x, 1.0 - m.uvs[at].y]);
                        at += 1;
                    }
                    for k in 1..f.len() as u32 - 1 {
                        idx.extend([base, base + k, base + k + 1]);
                    }
                }
                let a_pos = self.floats(&pos, 3, "VEC3", true);
                let a_nrm = self.floats(&nrm, 3, "VEC3", false);
                let a_uv = self.floats(&uv, 2, "VEC2", false);
                let nverts = pos.len() / 3;
                let (bytes, comp): (Vec<u8>, u32) = if nverts <= 65535 {
                    (idx.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect(), 5123)
                } else {
                    (idx.iter().flat_map(|i| i.to_le_bytes()).collect(), 5125)
                };
                let view = self.view(&bytes, 34963);
                self.accessors.push(json!({ "bufferView": view, "componentType": comp, "count": idx.len(), "type": "SCALAR" }));
                let a_idx = self.accessors.len() - 1;
                self.meshes.push(json!({
                    "name": n.name,
                    "primitives": [{
                        "attributes": { "POSITION": a_pos, "NORMAL": a_nrm, "TEXCOORD_0": a_uv },
                        "indices": a_idx,
                        "material": m.mat,
                        "mode": 4
                    }]
                }));
                self.nodes.push(json!({
                    "name": n.name,
                    "mesh": self.meshes.len() - 1,
                    "translation": m.pos.to_array(),
                    "rotation": m.rot.to_array(),
                }));
            }
        }
        self.nodes.len() - 1
    }
}

/// A path inside the document: only plain characters.
fn uri(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_./".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn write(nodes: &[ExNode], looks: &[&ExMat], path: &Path, binary: bool) -> std::io::Result<()> {
    let mut b = Builder::default();
    let roots: Vec<usize> = nodes.iter().map(|n| b.node(n)).collect();
    let (mut images, mut textures) = (Vec::new(), Vec::new());
    let mut strong = false;
    let dir = images_dir(path);
    let mut mats: Vec<Value> = Vec::new();
    for m in looks {
        let mut tex = |k: Img| -> Option<Value> {
            let data = m.images.get(&k)?;
            if binary {
                while b.bin.len() % 4 != 0 {
                    b.bin.push(0);
                }
                b.views.push(json!({ "buffer": 0, "byteOffset": b.bin.len(), "byteLength": data.len() }));
                b.bin.extend_from_slice(data);
                images.push(json!({ "name": m.file(k), "bufferView": b.views.len() - 1, "mimeType": "image/jpeg" }));
            } else {
                let folder = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                images.push(json!({ "uri": uri(&format!("{folder}/{}", m.file(k))) }));
            }
            textures.push(json!({ "sampler": 0, "source": images.len() - 1 }));
            Some(json!({ "index": textures.len() - 1 }))
        };
        let c = m.color.map(srgb_to_linear);
        let mut pbr = json!({ "baseColorFactor": [c[0], c[1], c[2], m.alpha], "metallicFactor": m.metal, "roughnessFactor": m.rough });
        if let Some(t) = tex(Img::Color) {
            pbr["baseColorTexture"] = t;
        }
        let mut out = json!({ "name": m.name });
        if let Some(t) = tex(Img::Orm) {
            pbr["metallicRoughnessTexture"] = t.clone();
            out["occlusionTexture"] = t;
        }
        out["pbrMetallicRoughness"] = pbr;
        if let Some(t) = tex(Img::Normal) {
            out["normalTexture"] = t;
        }
        if m.glow != [0.0; 3] {
            out["emissiveFactor"] = json!(m.glow.map(srgb_to_linear));
            if let Some(t) = tex(Img::Glow) {
                out["emissiveTexture"] = t;
            }
            out["extensions"] = json!({ "KHR_materials_emissive_strength": { "emissiveStrength": 2.0 } });
            strong = true;
        }
        if m.alpha < 0.999 {
            out["alphaMode"] = json!("BLEND");
        }
        mats.push(out);
        if !binary {
            m.save(&dir, &[Img::Color, Img::Normal, Img::Orm, Img::Glow])?;
        }
    }
    while b.bin.len() % 4 != 0 {
        b.bin.push(0);
    }
    let mut buffer = json!({ "byteLength": b.bin.len() });
    if !binary {
        let bin_path = path.with_extension("bin");
        std::fs::write(&bin_path, &b.bin)?;
        buffer["uri"] = json!(uri(&bin_path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
    }
    let mut doc = json!({
        "asset": { "version": "2.0", "generator": "Greybox" },
        "scene": 0,
        "scenes": [{ "name": "Greybox", "nodes": roots }],
        "nodes": b.nodes,
        "meshes": b.meshes,
        "materials": mats,
        "accessors": b.accessors,
        "bufferViews": b.views,
        "buffers": [buffer],
    });
    if !images.is_empty() {
        doc["images"] = json!(images);
        doc["textures"] = json!(textures);
        doc["samplers"] = json!([{ "magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497 }]);
    }
    if strong {
        doc["extensionsUsed"] = json!(["KHR_materials_emissive_strength"]);
    }
    let mut text = serde_json::to_vec(&doc).unwrap_or_default();
    if !binary {
        return std::fs::write(path, text);
    }
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + b.bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((text.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(text);
    out.extend((b.bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(&b.bin);
    std::fs::write(path, out)
}
