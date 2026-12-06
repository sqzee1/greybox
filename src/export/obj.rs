//! Wavefront OBJ with an .mtl file (one material per color).

use super::{mat_name, materials, ExKind, ExNode};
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

fn write_nodes(w: &mut impl Write, nodes: &[ExNode], prefix: &str, st: &mut State) -> std::io::Result<()> {
    for n in nodes {
        let name = if prefix.is_empty() { clean(&n.name) } else { format!("{prefix}/{}", clean(&n.name)) };
        match &n.kind {
            ExKind::Group(ch) => write_nodes(w, ch, &name, st)?,
            ExKind::Mesh(m) => {
                writeln!(w, "o {name}")?;
                for v in &m.verts {
                    let p = m.pos + m.rot * *v;
                    writeln!(w, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z)?;
                }
                writeln!(w, "usemtl {}", mat_name(m.color))?;
                for f in &m.faces {
                    let ln = m.face_normal(f);
                    let wn = m.rot * ln;
                    writeln!(w, "vn {:.6} {:.6} {:.6}", wn.x, wn.y, wn.z)?;
                    for i in f {
                        let uv = m.uv(ln, m.verts[*i as usize]);
                        writeln!(w, "vt {:.6} {:.6}", uv.x, uv.y)?;
                    }
                    write!(w, "f")?;
                    for (k, i) in f.iter().enumerate() {
                        write!(w, " {}/{}/{}", st.v + *i as usize + 1, st.vt + k + 1, st.vn + 1)?;
                    }
                    writeln!(w)?;
                    st.vt += f.len();
                    st.vn += 1;
                }
                st.v += m.verts.len();
            }
        }
    }
    Ok(())
}

pub fn write(nodes: &[ExNode], path: &Path) -> std::io::Result<()> {
    let mtl_path = path.with_extension("mtl");
    let mtl_name = mtl_path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();

    let mut w = BufWriter::new(std::fs::File::create(path)?);
    writeln!(w, "# Greybox")?;
    writeln!(w, "mtllib {mtl_name}")?;
    write_nodes(&mut w, nodes, "", &mut State { v: 0, vt: 0, vn: 0 })?;
    w.flush()?;

    let mut colors = Vec::new();
    materials(nodes, &mut colors);
    let mut m = BufWriter::new(std::fs::File::create(mtl_path)?);
    for c in colors {
        writeln!(m, "newmtl {}", mat_name(c))?;
        writeln!(m, "Kd {:.4} {:.4} {:.4}", c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0)?;
        writeln!(m, "Ka 0 0 0\nKs 0 0 0\nNs 10\nd 1\nillum 1\n")?;
    }
    m.flush()
}
