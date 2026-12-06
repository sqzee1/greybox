//! Renderizador OpenGL: peças em lote com grade de protótipo procedural,
//! grade do chão e linhas grossas para contornos. Nenhuma textura é usada.

use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vtx {
    pub pos: [f32; 3],
    pub grid: [f32; 3],
    pub color: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LineVtx {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub side: [f32; 2],
    pub color: [u8; 4],
}

#[derive(Default)]
pub struct MeshBuf {
    pub verts: Vec<Vtx>,
    pub idx: Vec<u32>,
}

/// Empurra um segmento como um quadrilátero expandido no vertex shader.
pub fn push_seg(out: &mut Vec<LineVtx>, a: Vec3, b: Vec3, color: [u8; 4], width: f32) {
    let (a, b) = (a.to_array(), b.to_array());
    let v = |p: [f32; 3], q: [f32; 3], s: f32| LineVtx { a: p, b: q, side: [s, width], color };
    let (a1, a2, b1, b2) = (v(a, b, 1.0), v(a, b, -1.0), v(b, a, -1.0), v(b, a, 1.0));
    out.extend_from_slice(&[a1, a2, b1, b1, a2, b2]);
}

#[derive(Clone, Copy)]
pub struct FrameParams {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub fwd: Vec3,
    pub ortho: bool,
    pub show_grid: bool,
    pub tex_grid: bool,
    /// Origem e eixos do plano da grade de chão.
    pub grid_origin: Vec3,
    pub grid_u: Vec3,
    pub grid_v: Vec3,
    pub grid_color: [f32; 4],
    pub grid_extent: f32,
    /// Faixa de profundidade da cena ao longo da vista (min, max, intensidade).
    pub depth: [f32; 3],
}

struct GpuMesh {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    count: i32,
}

struct Gl {
    mesh_prog: glow::Program,
    grid_prog: glow::Program,
    line_prog: glow::Program,
    meshes: [GpuMesh; 4],
    grid_vao: glow::VertexArray,
    line_vao: glow::VertexArray,
    line_vbo: glow::Buffer,
    line_count: i32,
}

/// Índices dos lotes.
pub const STATIC_OPAQUE: usize = 0;
pub const STATIC_ALPHA: usize = 1;
pub const DYN_OPAQUE: usize = 2;
pub const DYN_ALPHA: usize = 3;

#[derive(Default)]
pub struct Renderer {
    gl: Option<Gl>,
    pub pending: [Option<MeshBuf>; 4],
    pub pending_lines: Option<Vec<LineVtx>>,
    pub error: Option<String>,
}

const MESH_VS: &str = r#"
uniform mat4 u_vp;
in vec3 a_pos;
in vec3 a_grid;
in vec4 a_color;
out vec3 v_wpos;
out vec3 v_grid;
out vec4 v_color;
void main() {
    v_wpos = a_pos;
    v_grid = a_grid;
    v_color = a_color;
    gl_Position = u_vp * vec4(a_pos, 1.0);
}
"#;

const MESH_FS: &str = r#"
uniform vec3 u_eye;
uniform vec3 u_fwd;
uniform float u_ortho;
uniform float u_gridk;
uniform vec3 u_depth;
in vec3 v_wpos;
in vec3 v_grid;
in vec4 v_color;
out vec4 o_color;

float gridline(vec2 uv, float px) {
    vec2 fw = max(fwidth(uv), vec2(1e-6));
    vec2 d = abs(fract(uv - 0.5) - 0.5) / fw;
    vec2 a = clamp(vec2(px * 0.5 + 0.5) - d, 0.0, 1.0);
    a *= 1.0 - smoothstep(0.12, 0.45, fw);
    return max(a.x, a.y);
}

void main() {
    vec3 n = normalize(cross(dFdx(v_wpos), dFdy(v_wpos)));
    vec3 vd = mix(normalize(u_eye - v_wpos), -u_fwd, u_ortho);
    float flip = dot(n, vd) < 0.0 ? -1.0 : 1.0;
    n *= flip;
    vec3 gn = normalize(cross(dFdx(v_grid), dFdy(v_grid))) * flip;
    vec3 u = abs(gn.y) > 0.999 ? vec3(1.0, 0.0, 0.0) : normalize(cross(vec3(0.0, 1.0, 0.0), gn));
    vec3 v = cross(gn, u);
    vec2 uv = vec2(dot(v_grid, u), dot(v_grid, v));

    float light = 0.60 + 0.16 * n.y + 0.26 * max(dot(n, normalize(vec3(0.42, 0.80, 0.30))), 0.0)
                + 0.05 * abs(n.x);
    vec2 cell = floor(uv * 0.25);
    float chk = mod(cell.x + cell.y, 2.0);
    vec3 col = v_color.rgb * light * (1.0 + (chk - 0.5) * 0.045 * u_gridk);

    // Vistas ortográficas: o que está mais perto da câmera fica mais claro.
    float near = clamp((dot(v_wpos, -u_fwd) - u_depth.x) / max(u_depth.y - u_depth.x, 1e-3), 0.0, 1.0);
    col *= mix(1.0, mix(0.62, 1.12, near), u_depth.z);

    float minor = gridline(uv, 1.0);
    float major = gridline(uv * 0.25, 1.7);
    float lum = dot(v_color.rgb, vec3(0.299, 0.587, 0.114));
    vec3 ink = lum > 0.32 ? col * 0.55 : col + vec3(0.20);
    col = mix(col, ink, max(minor * 0.38, major * 0.85) * u_gridk);
    o_color = vec4(col, v_color.a);
}
"#;

const GRID_VS: &str = r#"
uniform mat4 u_vp;
uniform vec3 u_origin;
uniform vec3 u_u;
uniform vec3 u_v;
uniform float u_extent;
out vec2 v_uv;
out vec2 v_local;
void main() {
    vec2 q = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1)) * 2.0 - 1.0;
    v_local = q;
    vec3 w = u_origin + (u_u * q.x + u_v * q.y) * u_extent;
    v_uv = vec2(dot(w, u_u), dot(w, u_v));
    gl_Position = u_vp * vec4(w, 1.0);
}
"#;

const GRID_FS: &str = r#"
uniform vec4 u_color;
in vec2 v_uv;
in vec2 v_local;
out vec4 o_color;

float gridline(vec2 uv, float px) {
    vec2 fw = max(fwidth(uv), vec2(1e-6));
    vec2 d = abs(fract(uv - 0.5) - 0.5) / fw;
    vec2 a = clamp(vec2(px * 0.5 + 0.5) - d, 0.0, 1.0);
    a *= 1.0 - smoothstep(0.12, 0.45, fw);
    return max(a.x, a.y);
}

void main() {
    float g = max(gridline(v_uv, 1.0) * 0.22, max(gridline(v_uv * 0.25, 1.0) * 0.5, gridline(v_uv * 0.0625, 1.2) * 0.85));
    vec2 fw = max(fwidth(v_uv), vec2(1e-6));
    vec2 ax = clamp(1.6 - abs(v_uv) / fw, 0.0, 1.0);
    vec3 col = u_color.rgb;
    float a = g * u_color.a;
    if (ax.y > 0.0) { col = mix(col, vec3(0.90, 0.30, 0.32), ax.y); a = max(a, ax.y * 0.75); }
    if (ax.x > 0.0) { col = mix(col, vec3(0.30, 0.52, 0.95), ax.x); a = max(a, ax.x * 0.75); }
    float fade = 1.0 - smoothstep(0.25, 1.0, length(v_local));
    o_color = vec4(col, a * fade);
}
"#;

const LINE_VS: &str = r#"
uniform mat4 u_vp;
uniform vec2 u_view;
uniform vec3 u_eye;
uniform vec3 u_fwd;
uniform float u_ortho;
in vec3 a_a;
in vec3 a_b;
in vec2 a_side;
in vec4 a_color;
out vec4 v_color;

vec3 pull(vec3 p) {
    return u_ortho > 0.5 ? p - u_fwd * 0.05 : p + (u_eye - p) * 0.004;
}

void main() {
    v_color = a_color;
    vec4 pa = u_vp * vec4(pull(a_a), 1.0);
    vec4 pb = u_vp * vec4(pull(a_b), 1.0);
    float nearw = 0.05;
    if (pa.w < nearw && pb.w < nearw) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        return;
    }
    if (pa.w < nearw) pa = mix(pa, pb, (nearw - pa.w) / (pb.w - pa.w));
    if (pb.w < nearw) pb = mix(pb, pa, (nearw - pb.w) / (pa.w - pb.w));
    vec2 sa = pa.xy / pa.w * u_view * 0.5;
    vec2 sb = pb.xy / pb.w * u_view * 0.5;
    vec2 d = sb - sa;
    float l = length(d);
    d = l > 1e-5 ? d / l : vec2(1.0, 0.0);
    vec2 off = vec2(-d.y, d.x) * a_side.x * a_side.y * 0.5;
    pa.xy += off / (u_view * 0.5) * pa.w;
    gl_Position = pa;
}
"#;

const LINE_FS: &str = r#"
in vec4 v_color;
out vec4 o_color;
void main() { o_color = v_color; }
"#;

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: tipos `repr(C)` sem padding (só f32/u8/u32 alinhados em 4).
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

unsafe fn compile(gl: &glow::Context, vs: &str, fs: &str, attribs: &[&str]) -> Result<glow::Program, String> {
    let header = if gl.version().is_embedded {
        "#version 300 es\nprecision highp float;\n"
    } else {
        "#version 330 core\n"
    };
    let prog = gl.create_program()?;
    let mut shaders = Vec::new();
    for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
        let sh = gl.create_shader(kind)?;
        gl.shader_source(sh, &format!("{header}{src}"));
        gl.compile_shader(sh);
        if !gl.get_shader_compile_status(sh) {
            return Err(gl.get_shader_info_log(sh));
        }
        gl.attach_shader(prog, sh);
        shaders.push(sh);
    }
    for (i, name) in attribs.iter().enumerate() {
        gl.bind_attrib_location(prog, i as u32, name);
    }
    gl.link_program(prog);
    if !gl.get_program_link_status(prog) {
        return Err(gl.get_program_info_log(prog));
    }
    for sh in shaders {
        gl.detach_shader(prog, sh);
        gl.delete_shader(sh);
    }
    Ok(prog)
}

impl Gl {
    unsafe fn new(gl: &glow::Context) -> Result<Gl, String> {
        let mesh_prog = compile(gl, MESH_VS, MESH_FS, &["a_pos", "a_grid", "a_color"])?;
        let grid_prog = compile(gl, GRID_VS, GRID_FS, &[])?;
        let line_prog = compile(gl, LINE_VS, LINE_FS, &["a_a", "a_b", "a_side", "a_color"])?;
        let make_mesh = || -> Result<GpuMesh, String> {
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            let ebo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            let stride = std::mem::size_of::<Vtx>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::UNSIGNED_BYTE, true, stride, 24);
            Ok(GpuMesh { vao, vbo, ebo, count: 0 })
        };
        let meshes = [make_mesh()?, make_mesh()?, make_mesh()?, make_mesh()?];
        let grid_vao = gl.create_vertex_array()?;
        let line_vao = gl.create_vertex_array()?;
        let line_vbo = gl.create_buffer()?;
        gl.bind_vertex_array(Some(line_vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(line_vbo));
        let stride = std::mem::size_of::<LineVtx>() as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_f32(3, 4, glow::UNSIGNED_BYTE, true, stride, 32);
        gl.bind_vertex_array(None);
        Ok(Gl { mesh_prog, grid_prog, line_prog, meshes, grid_vao, line_vao, line_vbo, line_count: 0 })
    }
}

impl Renderer {
    /// Chamado dentro do callback de pintura do egui (contexto GL ativo).
    pub fn paint(&mut self, gl: &glow::Context, view_px: [f32; 2], p: &FrameParams) {
        if self.error.is_some() {
            return;
        }
        unsafe {
            if self.gl.is_none() {
                match Gl::new(gl) {
                    Ok(g) => self.gl = Some(g),
                    Err(e) => {
                        eprintln!("greybox: erro de shader: {e}");
                        self.error = Some(e);
                        return;
                    }
                }
            }
            let g = self.gl.as_mut().unwrap();

            for (i, slot) in self.pending.iter_mut().enumerate() {
                if let Some(buf) = slot.take() {
                    let m = &mut g.meshes[i];
                    gl.bind_vertex_array(Some(m.vao));
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(m.vbo));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&buf.verts), glow::DYNAMIC_DRAW);
                    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(m.ebo));
                    gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&buf.idx), glow::DYNAMIC_DRAW);
                    m.count = buf.idx.len() as i32;
                }
            }
            if let Some(lines) = self.pending_lines.take() {
                gl.bind_vertex_array(Some(g.line_vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(g.line_vbo));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&lines), glow::DYNAMIC_DRAW);
                g.line_count = lines.len() as i32;
            }

            let vp = p.view_proj.to_cols_array();
            let ortho = if p.ortho { 1.0 } else { 0.0 };
            let uni = |prog, name: &str| gl.get_uniform_location(prog, name);

            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);

            let draw_grid = |gl: &glow::Context| {
                gl.use_program(Some(g.grid_prog));
                gl.uniform_matrix_4_f32_slice(uni(g.grid_prog, "u_vp").as_ref(), false, &vp);
                gl.uniform_3_f32_slice(uni(g.grid_prog, "u_origin").as_ref(), &p.grid_origin.to_array());
                gl.uniform_3_f32_slice(uni(g.grid_prog, "u_u").as_ref(), &p.grid_u.to_array());
                gl.uniform_3_f32_slice(uni(g.grid_prog, "u_v").as_ref(), &p.grid_v.to_array());
                gl.uniform_1_f32(uni(g.grid_prog, "u_extent").as_ref(), p.grid_extent);
                gl.uniform_4_f32_slice(uni(g.grid_prog, "u_color").as_ref(), &p.grid_color);
                gl.bind_vertex_array(Some(g.grid_vao));
                gl.enable(glow::BLEND);
                gl.disable(glow::CULL_FACE);
                gl.depth_mask(false);
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.depth_mask(true);
            };

            // Nas vistas ortográficas a grade fica como fundo, atrás de tudo.
            if p.show_grid && p.ortho {
                gl.disable(glow::DEPTH_TEST);
                draw_grid(gl);
                gl.enable(glow::DEPTH_TEST);
            }

            let mesh_setup = |gl: &glow::Context| {
                gl.use_program(Some(g.mesh_prog));
                gl.uniform_matrix_4_f32_slice(uni(g.mesh_prog, "u_vp").as_ref(), false, &vp);
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_eye").as_ref(), &p.eye.to_array());
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_fwd").as_ref(), &p.fwd.to_array());
                gl.uniform_1_f32(uni(g.mesh_prog, "u_ortho").as_ref(), ortho);
                gl.uniform_1_f32(uni(g.mesh_prog, "u_gridk").as_ref(), if p.tex_grid { 1.0 } else { 0.0 });
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_depth").as_ref(), &p.depth);
                gl.enable(glow::CULL_FACE);
                gl.cull_face(glow::BACK);
                gl.front_face(glow::CCW);
            };
            let draw_mesh = |gl: &glow::Context, i: usize| {
                let m = &g.meshes[i];
                if m.count > 0 {
                    gl.bind_vertex_array(Some(m.vao));
                    gl.draw_elements(glow::TRIANGLES, m.count, glow::UNSIGNED_INT, 0);
                }
            };

            mesh_setup(gl);
            gl.disable(glow::BLEND);
            draw_mesh(gl, STATIC_OPAQUE);
            draw_mesh(gl, DYN_OPAQUE);

            if p.show_grid && !p.ortho {
                draw_grid(gl);
            }

            if g.meshes[STATIC_ALPHA].count > 0 || g.meshes[DYN_ALPHA].count > 0 {
                mesh_setup(gl);
                gl.enable(glow::BLEND);
                gl.depth_mask(false);
                draw_mesh(gl, STATIC_ALPHA);
                draw_mesh(gl, DYN_ALPHA);
                gl.depth_mask(true);
            }

            if g.line_count > 0 {
                gl.use_program(Some(g.line_prog));
                gl.uniform_matrix_4_f32_slice(uni(g.line_prog, "u_vp").as_ref(), false, &vp);
                gl.uniform_2_f32(uni(g.line_prog, "u_view").as_ref(), view_px[0], view_px[1]);
                gl.uniform_3_f32_slice(uni(g.line_prog, "u_eye").as_ref(), &p.eye.to_array());
                gl.uniform_3_f32_slice(uni(g.line_prog, "u_fwd").as_ref(), &p.fwd.to_array());
                gl.uniform_1_f32(uni(g.line_prog, "u_ortho").as_ref(), ortho);
                gl.enable(glow::BLEND);
                gl.disable(glow::CULL_FACE);
                gl.depth_mask(false);
                gl.bind_vertex_array(Some(g.line_vao));
                gl.draw_arrays(glow::TRIANGLES, 0, g.line_count);
                gl.depth_mask(true);
            }

            gl.bind_vertex_array(None);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
        }
    }
}
