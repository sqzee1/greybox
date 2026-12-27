//! Wavefront OBJ with an .mtl file (one material per color) and the images
//! of the materials in a folder.

use super::{images_dir, ExKind, ExMat, ExNode, Img};
use std::io::{BufWriter, Write};
use std::path::Path;

struct State {
    v: usize,
    vt: usize,
    vn: usize,
}

fn clean(name: &str) -> String {
    name.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect()
}

fn write_nodes(w: &mut impl Write, nodes: &[ExNode], mats: &[&ExMat], prefix: &str, st: &mut State) -> std::io::Result<()> {
    for n in nodes {
        let name = if prefix.is_empty() { clean(&n.name) } else { format!("{prefix}/{}", clean(&n.name)) };
        match &n.kind {
            ExKind::Group(ch) => write_nodes(w, ch, mats, &name, st)?,
            ExKind::Mesh(m) => {
                writeln!(w, "o {name}")?;
                for v in &m.verts {
                    let p = m.pos + m.rot * *v;
                    writeln!(w, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z)?;
                }
                writeln!(w, "usemtl {}", mats[m.mat].name)?;
                let mut at = 0;
                for f in &m.faces {
                    // One normal for the whole face, or one for each corner.
                    let normals = if m.smooth { f.len() } else { 1 };
                    for n in &m.nrms[at..at + normals] {
                        let wn = m.rot * *n;
                        writeln!(w, "vn {:.6} {:.6} {:.6}", wn.x, wn.y, wn.z)?;
                    }
                    for uv in &m.uvs[at..at + f.len()] {
                        writeln!(w, "vt {:.6} {:.6}", uv.x, uv.y)?;
                    }
                    at += f.len();
                    write!(w, "f")?;
                    for (k, i) in f.iter().enumerate() {
                        write!(w, " {}/{}/{}", st.v + *i as usize + 1, st.vt + k + 1, st.vn + if m.smooth { k } else { 0 } + 1)?;
                    }
                    writeln!(w)?;
                    st.vt += f.len();
                    st.vn += normals;
                }
                st.v += m.verts.len();
            }
        }
    }
    Ok(())
}

pub fn write(nodes: &[ExNode], mats: &[&ExMat], path: &Path) -> std::io::Result<()> {
    let mtl_path = path.with_extension("mtl");
    let mtl_name = mtl_path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();

    let mut w = BufWriter::new(std::fs::File::create(path)?);
    writeln!(w, "# Greybox")?;
    writeln!(w, "mtllib {mtl_name}")?;
    write_nodes(&mut w, nodes, mats, "", &mut State { v: 0, vt: 0, vn: 0 })?;
    w.flush()?;

    let dir = images_dir(path);
    let folder = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut m = BufWriter::new(std::fs::File::create(mtl_path)?);
    for l in mats {
        writeln!(m, "newmtl {}", l.name)?;
        writeln!(m, "Kd {:.4} {:.4} {:.4}", l.color[0], l.color[1], l.color[2])?;
        writeln!(m, "Ka 0 0 0\nKs 0 0 0\nNs 10\nd {:.3}\nillum 1", l.alpha)?;
        if l.paint.mat.is_some() {
            // Roughness and metal, as the programs that know PBR in .mtl read them.
            writeln!(m, "Pr {:.3}\nPm {:.3}\nKe {:.3} {:.3} {:.3}", l.rough, l.metal, l.glow[0], l.glow[1], l.glow[2])?;
        }
        // The colors of a gradient are an image too.
        if !l.images.is_empty() {
            for (k, name) in [(Img::Color, "map_Kd"), (Img::Normal, "norm"), (Img::Rough, "map_Pr"), (Img::Metal, "map_Pm"), (Img::Glow, "map_Ke")] {
                if l.images.contains_key(&k) {
                    writeln!(m, "{name} {folder}/{}", l.file(k))?;
                }
            }
            l.save(&dir, &[Img::Color, Img::Normal, Img::Rough, Img::Metal, Img::Glow])?;
        }
        writeln!(m)?;
    }
    m.flush()
}
