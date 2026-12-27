//! OpenGL renderer: batched parts with a procedural prototype grid texture,
//! soft sun shadows, ambient occlusion, the ground grid and thick lines for
//! outlines and the wireframe, plus the sky, fog and light of the weather and
//! the shading modes.

use crate::weather::{Look, Shade};
use eframe::glow::{self, HasContext};
use crate::matgen::Maps;
use crate::materials;
use crate::solids::{Corner, Inst, Insts, Solid};
use glam::{Mat4, Vec3, Vec4};
use std::collections::HashMap;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vtx {
    pub pos: [f32; 3],
    pub grid: [f32; 3],
    pub color: [u8; 4],
    /// Normal of a smooth surface, and what the vertex carries (`HAS_UV`,
    /// `HAS_NORMAL`, `TINTED`).
    pub nrm: [i8; 4],
    /// Texture coordinates or, without `HAS_UV`, tiles per stud and turn of
    /// the pattern on a part that is textured by its position.
    pub uv: [f32; 2],
}

pub const HAS_UV: i8 = 16;
pub const HAS_NORMAL: i8 = 32;
/// The color goes over the one of the material.
pub const TINTED: i8 = 64;

/// One line segment. It is drawn as an instanced quad that the vertex shader
/// widens on screen, so a segment costs 32 bytes however thick it is.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Seg {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub width: f32,
    pub color: [u8; 4],
}

/// Corner of an unlit triangle: effects and dust. `uv` runs from -1 to 1
/// across a soft round dot; at zero the triangle is solid.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FxVtx {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

#[derive(Default)]
pub struct MeshBuf {
    pub verts: Vec<Vtx>,
    /// Triangles of the plain parts.
    pub idx: Vec<u32>,
    /// Triangles of the ones with a material, for each material.
    pub mats: Vec<(u32, Vec<u32>)>,
}

impl MeshBuf {
    /// The triangles of a material, or of the plain parts.
    pub fn lane(&mut self, mat: Option<u32>) -> &mut Vec<u32> {
        let Some(m) = mat else { return &mut self.idx };
        let i = self.mats.iter().position(|(k, _)| *k == m).unwrap_or_else(|| {
            self.mats.push((m, Vec::new()));
            self.mats.len() - 1
        });
        &mut self.mats[i].1
    }

    pub fn tris(&self) -> usize {
        (self.idx.len() + self.mats.iter().map(|m| m.1.len()).sum::<usize>()) / 3
    }
}

pub fn push_seg(out: &mut Vec<Seg>, a: Vec3, b: Vec3, color: [u8; 4], width: f32) {
    out.push(Seg { a: a.to_array(), b: b.to_array(), width, color });
}

/// Direction towards the sun.
pub fn sun() -> Vec3 {
    Vec3::new(0.42, 0.80, 0.30).normalize()
}

/// Sun's view of the scene, for the shadow map.
#[derive(Clone, Copy, PartialEq)]
pub struct Light {
    pub view_proj: Mat4,
    /// Width of the area the shadow map covers, in studs.
    pub extent: f32,
    /// Distance between the near and far planes, in studs.
    pub range: f32,
}

impl Light {
    /// Fits the shadow map around the scene bounds. The bounds are rounded
    /// outwards so the map only moves when the scene grows a whole step.
    pub fn fit(lo: Vec3, hi: Vec3) -> Light {
        const STEP: f32 = 8.0;
        let lo = (lo / STEP).floor() * STEP;
        let hi = (hi / STEP).ceil() * STEP;
        let view = Mat4::look_to_rh(Vec3::ZERO, -sun(), Vec3::Y);
        let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for i in 0..8 {
            let c = Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
            let v = view.transform_point3(c);
            min = min.min(v);
            max = max.max(v);
        }
        let mid = (min + max) * 0.5;
        let half = ((max.x - min.x).max(max.y - min.y) * 0.5 + 1.0) * 1.01;
        let (near, far) = (-max.z - 1.0, -min.z + 1.0);
        let proj = Mat4::orthographic_rh_gl(mid.x - half, mid.x + half, mid.y - half, mid.y + half, near, far);
        Light { view_proj: proj * view, extent: half * 2.0, range: far - near }
    }

    /// The same light from another point of the sun's disc (`u`, `v` from 0 to
    /// 1). Many of these together make shadows that soften with the distance.
    fn from_disc(self, u: f32, v: f32) -> Light {
        let wide = 0.95f32.to_radians().tan() * self.range / self.extent;
        let (s, c) = (v * std::f32::consts::TAU).sin_cos();
        let lean = u.sqrt() * wide;
        let shear = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::new(c * lean, s * lean, 1.0, 0.0), Vec4::W);
        // What leans out of the map has to fit in it.
        let k = 1.0 / (1.0 + wide);
        Light { view_proj: Mat4::from_scale(Vec3::new(k, k, 1.0)) * shear * self.view_proj, extent: self.extent / k, range: self.range }
    }
}

/// What changes from one exposure of a picture to the next.
#[derive(Clone, Copy)]
pub struct Fine {
    /// Pixels of the picture for each one on screen: lines and soft shade keep
    /// the size they have there.
    scale: f32,
    /// Turns the pattern of the soft shade.
    turn: f32,
}

#[derive(Clone, Copy)]
pub struct FrameParams {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub fwd: Vec3,
    pub ortho: bool,
    pub show_grid: bool,
    pub tex_grid: bool,
    /// Origin and axes of the ground grid plane.
    pub grid_origin: Vec3,
    pub grid_u: Vec3,
    pub grid_v: Vec3,
    pub grid_color: [f32; 4],
    pub grid_extent: f32,
    /// Depth range of the scene along the view (min, max, strength).
    pub depth: [f32; 3],
    /// Polygon edges drawn over the parts.
    pub wire: bool,
    /// Sun shadows and ambient occlusion (`None` = plain lighting).
    pub light: Option<Light>,
    /// Pixels a stud covers on screen (also when it is for a picture): at one stud from the camera in
    /// perspective, anywhere in the orthographic views.
    pub px_per_stud: f32,
    /// Color far parts fade to with the weather off, and how much (0 = no fade).
    pub fog: [f32; 4],
    pub shade: Shade,
    /// Sky, light and air.
    pub look: Look,
    /// Where the fog of the weather starts and where it closes.
    pub fog_range: (f32, f32),
    /// What shiny materials reflect: straight up, at the horizon and down.
    pub env: [Vec3; 3],
    /// Colored corners while the points of a part are being edited: color, strength.
    pub edge_glow: [f32; 4],
    /// Only in the pictures of the photo mode.
    pub fine: Option<Fine>,
}

struct GpuMesh {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    /// All the triangles, and the ones of the plain parts, which come first.
    count: i32,
    plain: i32,
    /// Material, where its triangles start and how many indices they take.
    runs: Vec<(u32, i32, i32)>,
}

/// A mesh that many parts share.
struct GpuSolid {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    count: i32,
}

/// The parts made of shared meshes. The list stays here as well, to tell
/// what changed and to skip the heavy ones that are out of sight.
struct GpuInsts {
    vbo: glow::Buffer,
    insts: Insts,
}

/// Meshes from this many indices on are only drawn where they can be seen.
const WORTH_LOOKING: i32 = 3000;

/// The images of a material on the graphics card.
struct GpuMat {
    color: glow::Texture,
    detail: glow::Texture,
    glow: Option<glow::Texture>,
}

struct GpuLines {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    count: i32,
}

/// Offscreen image the scene is rendered to.
struct Target {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    size: [i32; 2],
}

#[derive(Clone, Copy, PartialEq)]
enum TargetKind {
    /// Depth from the sun, compared and filtered by the GPU.
    Shadow,
    /// Depth from the camera, read as is.
    Depth,
    /// One value per pixel.
    Gray,
    /// An exposure of a picture, all of them added up, and the finished one.
    Color,
    Sum,
    Out,
}

struct Gl {
    mesh_prog: glow::Program,
    grid_prog: glow::Program,
    line_prog: glow::Program,
    depth_prog: glow::Program,
    ground_prog: glow::Program,
    ao_prog: glow::Program,
    sky_prog: glow::Program,
    ink_prog: glow::Program,
    vignette_prog: glow::Program,
    fx_prog: glow::Program,
    back_prog: glow::Program,
    copy_prog: glow::Program,
    meshes: [GpuMesh; BATCHES],
    solids: HashMap<u32, GpuSolid>,
    insts: [GpuInsts; BATCHES],
    fx: GpuLines,
    grid_vao: glow::VertexArray,
    /// Outlines and gizmos (rebuilt every frame), then the wireframe of the
    /// static and of the selected parts.
    lines: [GpuLines; 3],
    /// Scene seen from the sun.
    shadow: Target,
    /// Scene depth seen from the camera, and the ambient occlusion worked out from it.
    scene: Target,
    ao: Target,
    /// The shadow map no longer matches the parts.
    shadow_stale: bool,
    shadow_light: Option<Light>,
    /// What the scene depth was drawn for (camera, ground included), and
    /// whether the occlusion was worked out from it: with nothing moving,
    /// neither is drawn again.
    scene_key: Option<(Mat4, bool)>,
    ao_ready: bool,
    /// Offscreen targets work on this driver.
    soft_ok: bool,
    mats: HashMap<u32, GpuMat>,
    /// How many times sharper textures are kept on slanted surfaces (0 = no support).
    aniso: f32,
}

/// Batch indices.
pub const STATIC_OPAQUE: usize = 0;
pub const STATIC_ALPHA: usize = 1;
pub const DYN_OPAQUE: usize = 2;
pub const DYN_ALPHA: usize = 3;
/// The piece about to be placed: flat color, also seen faintly behind others.
pub const PREVIEW: usize = 4;
pub const BATCHES: usize = 5;

const LINES: usize = 0;
const WIRE_STATIC: usize = 1;
const WIRE_DYN: usize = 2;

#[derive(Default)]
pub struct Renderer {
    gl: Option<Gl>,
    pub pending: [Option<MeshBuf>; BATCHES],
    /// The parts made of shared meshes, those meshes, and the ones to forget.
    pub pending_insts: [Option<Insts>; BATCHES],
    pub pending_solids: Vec<(u32, Solid)>,
    pub gone_solids: Vec<u32>,
    pub pending_fx: Option<Vec<FxVtx>>,
    pub pending_lines: Option<Vec<Seg>>,
    /// Wireframe of the static and of the selected parts.
    pub pending_wire: [Option<Vec<Seg>>; 2],
    /// Images of materials to send to the graphics card, and the numbers that
    /// go with each one.
    pub pending_mats: Vec<(u32, Maps)>,
    pub looks: HashMap<u32, materials::Look>,
    pub error: Option<String>,
    /// The picture being taken, a request to give up on it, and the last one
    /// that was finished.
    pub shot: Option<Shot>,
    pub stop_shot: bool,
    pub picture: Option<Result<Picture, String>>,
}

/// Exposures of a picture.
pub const SHOTS: u32 = 64;

/// A picture in the making. The scene is drawn many times over, each one moved
/// by a fraction of a pixel and lit from another point of the sun, and what
/// comes out is the average of all.
pub struct Shot {
    pub size: [i32; 2],
    params: FrameParams,
    scale: f32,
    /// Background of the theme at the top and at the bottom.
    back: [[f32; 3]; 2],
    pub done: u32,
    spent: f32,
    film: Option<Film>,
}

/// A finished picture: RGBA, starting at the bottom row.
pub struct Picture {
    pub size: [u32; 2],
    pub px: Vec<u8>,
}

struct Film {
    color: Target,
    depth: glow::Renderbuffer,
    sum: Target,
    shadow: Target,
    scene: Target,
    ao: Target,
}

impl Shot {
    /// `scale`: pixels of the picture for each one on screen.
    pub fn new(size: [i32; 2], params: FrameParams, scale: f32, back: [[f32; 3]; 2]) -> Shot {
        Shot { size, params, scale, back, done: 0, spent: 0.0, film: None }
    }

    /// The next exposure.
    fn next(&self) -> FrameParams {
        // Points that spread evenly over four numbers at once.
        const G: f64 = 1.167_303_978_261_418_7;
        let r = |k: i32| (0.5 + (self.done + 1) as f64 * G.powi(-k)).fract() as f32;
        let tent = |u: f32| if u < 0.5 { (2.0 * u).sqrt() - 1.0 } else { 1.0 - (2.0 - 2.0 * u).sqrt() };
        let mut p = self.params;
        let move_by = Vec3::new(tent(r(1)) * 1.8 / self.size[0] as f32, tent(r(2)) * 1.8 / self.size[1] as f32, 0.0);
        p.view_proj = Mat4::from_translation(move_by) * p.view_proj;
        if p.shade == Shade::Normal {
            p.light = p.light.map(|l| l.from_disc(r(3), r(4)));
        }
        p.fine = Some(Fine { scale: self.scale, turn: (self.done as f32 * 0.618_034).fract() });
        p
    }

    /// Half the size, for a card that cannot take the whole; false when there
    /// is nothing left to give up.
    fn halve(&mut self) -> bool {
        if self.size[0].max(self.size[1]) < 1500 {
            return false;
        }
        self.size = self.size.map(|s| (s / 2).max(1));
        self.scale *= 0.5;
        (self.done, self.spent) = (0, 0.0);
        true
    }

    fn swap(&mut self, g: &mut Gl) {
        if let Some(f) = &mut self.film {
            std::mem::swap(&mut f.shadow, &mut g.shadow);
            std::mem::swap(&mut f.scene, &mut g.scene);
            std::mem::swap(&mut f.ao, &mut g.ao);
            (g.scene_key, g.ao_ready) = (None, false);
        }
    }

    unsafe fn free(&mut self, gl: &glow::Context) {
        if let Some(f) = self.film.take() {
            f.free(gl);
        }
    }
}

/// Nothing went wrong in the driver since the last time it was asked.
unsafe fn no_error(gl: &glow::Context) -> bool {
    let first = gl.get_error();
    for _ in 0..16 {
        if gl.get_error() == glow::NO_ERROR {
            break;
        }
    }
    first == glow::NO_ERROR
}

impl Film {
    unsafe fn new(gl: &glow::Context, size: [i32; 2]) -> Result<Film, String> {
        let most = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).min(gl.get_parameter_i32(glow::MAX_RENDERBUFFER_SIZE));
        if size[0].max(size[1]) > most {
            return Err(format!("{}x{} is more than this card takes", size[0], size[1]));
        }
        no_error(gl);
        let mut f = Film {
            color: Target::new(gl)?,
            depth: gl.create_renderbuffer()?,
            sum: Target::new(gl)?,
            shadow: Target::new(gl)?,
            scene: Target::new(gl)?,
            ao: Target::new(gl)?,
        };
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(f.depth));
        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, size[0], size[1]);
        gl.bind_renderbuffer(glow::RENDERBUFFER, None);
        let mut ok = f.color.resize(gl, size, TargetKind::Color);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(f.depth));
        ok &= gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        // These two are made here so a lack of memory shows before the first exposure.
        ok &= f.scene.resize(gl, size, TargetKind::Depth) && f.ao.resize(gl, size, TargetKind::Gray);
        ok &= f.sum.resize(gl, size, TargetKind::Sum);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.bind_texture(glow::TEXTURE_2D, None);
        if !no_error(gl) || !ok {
            f.free(gl);
            return Err(format!("no room for {}x{} on the graphics card", size[0], size[1]));
        }
        Ok(f)
    }

    unsafe fn free(self, gl: &glow::Context) {
        gl.delete_renderbuffer(self.depth);
        for t in [self.color, self.sum, self.shadow, self.scene, self.ao] {
            t.free(gl);
        }
    }
}

/// Parts already in place or, with `u_inst`, one shared mesh for each line of
/// a list of `Inst`.
const MESH_VS: &str = r#"
uniform mat4 u_vp;
uniform int u_inst;
in vec3 a_pos;
in vec3 a_grid;
in vec4 a_color;
in vec4 a_nrm;
in vec2 a_uv;
in vec4 i_x;
in vec4 i_y;
in vec4 i_z;
in vec4 i_size;
in vec4 i_grid;
in vec4 i_color;
in vec2 i_uv;
out vec3 v_wpos;
out vec3 v_grid;
out vec4 v_color;
out vec3 v_nrm;
out vec2 v_uv;
flat out int v_kind;
void main() {
    if (u_inst == 1) {
        vec4 p = vec4(a_pos, 1.0);
        v_wpos = vec3(dot(i_x, p), dot(i_y, p), dot(i_z, p));
        v_grid = a_pos * i_size.xyz + i_grid.xyz;
        v_kind = int(i_size.w + 0.5);
        v_nrm = vec3(0.0);
        if ((v_kind & 2) != 0) {
            vec3 k = max(i_size.xyz, vec3(1e-4));
            vec3 n = a_nrm.xyz / (k * k);
            v_nrm = normalize(vec3(dot(i_x.xyz, n), dot(i_y.xyz, n), dot(i_z.xyz, n)));
        }
        v_uv = (v_kind & 1) != 0 ? vec2(a_uv.x * i_uv.x - a_uv.y * i_uv.y, a_uv.x * i_uv.y + a_uv.y * i_uv.x) : i_uv;
        v_color = vec4(mix(i_color.rgb, a_color.rgb, i_grid.w), i_color.a);
    } else {
        v_nrm = a_nrm.xyz;
        v_uv = a_uv;
        v_kind = int(a_nrm.w * 127.0 / 16.0 + 0.5);
        v_wpos = a_pos;
        v_grid = a_grid;
        v_color = a_color;
    }
    gl_Position = u_vp * vec4(v_wpos, 1.0);
}
"#;

/// Where each input of the parts goes, in both programs that draw them.
const MESH_IN: [&str; 12] = ["a_pos", "a_grid", "a_color", "a_nrm", "a_uv", "i_x", "i_y", "i_z", "i_size", "i_grid", "i_color", "i_uv"];

/// Shared by the parts and the ground: how much sun and sky reach a point.
const SHADE: &str = r#"
uniform sampler2DShadow u_shadow;
uniform sampler2D u_ao;
uniform mat4 u_light;
uniform vec3 u_eye;
uniform vec3 u_fwd;
uniform float u_ortho;
// x: shadows on, y: one shadow texel, z: depth bias, w: ambient occlusion on
uniform vec4 u_soft;
// xy: viewport origin in pixels, zw: 1 / viewport size
uniform vec4 u_frame;
// Width of the lines of the grids: 1 on screen, more in a large picture.
uniform float u_line;

// 1 = in the sun, 0 = in shadow.
float sun_light(vec3 p) {
    if (u_soft.x < 0.5) return 1.0;
    vec3 c = (u_light * vec4(p, 1.0)).xyz;
    if (c.x <= 0.0 || c.x >= 1.0 || c.y <= 0.0 || c.y >= 1.0) return 1.0;
    float z = min(c.z, 1.0) - u_soft.z;
    float s = 0.0;
    for (int x = -1; x <= 1; x++) {
        for (int y = -1; y <= 1; y++) {
            s += texture(u_shadow, vec3(c.xy + vec2(float(x), float(y)) * u_soft.y * 1.35, z));
        }
    }
    return s / 9.0;
}

// 1 = open to the sky, lower in corners and where parts meet. Four filtered
// taps average a 4x4 block, which is exactly the size of the pattern the
// occlusion pass dithers with, so the dither cancels out.
float sky_light() {
    if (u_soft.w < 0.5) return 1.0;
    vec2 uv = (gl_FragCoord.xy - u_frame.xy) * u_frame.zw;
    vec2 t = u_frame.zw;
    return 0.25 * (texture(u_ao, uv + vec2(-1.5, -1.5) * t).r + texture(u_ao, uv + vec2(0.5, -1.5) * t).r
                 + texture(u_ao, uv + vec2(-1.5, 0.5) * t).r + texture(u_ao, uv + vec2(0.5, 0.5) * t).r);
}
"#;

/// Ambient occlusion from the scene depth, one value per pixel.
const AO_VS: &str = r#"
out vec2 v_uv;
void main() {
    v_uv = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(v_uv * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const AO_FS: &str = r#"
uniform sampler2D u_scene;
uniform mat4 u_inv_vp;
uniform vec3 u_eye;
uniform vec3 u_fwd;
uniform float u_ortho;
uniform float u_px_per_stud;
uniform vec2 u_texel;
uniform float u_turn;
in vec2 v_uv;
out vec4 o_color;

const float BAYER[16] = float[16](0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);

vec3 pos_at(vec2 uv, float d) {
    vec4 w = u_inv_vp * vec4(vec3(uv, d) * 2.0 - 1.0, 1.0);
    return w.xyz / w.w;
}

vec3 pos(vec2 uv) {
    return pos_at(uv, texture(u_scene, uv).r);
}

void main() {
    float d = texture(u_scene, v_uv).r;
    o_color = vec4(1.0);
    if (d >= 1.0) return;
    vec3 p = pos_at(v_uv, d);
    float dist = u_ortho > 0.5 ? 1.0 : max(dot(u_fwd, p - u_eye), 0.05);
    float rpx = 1.8 * u_px_per_stud / dist;
    float k = smoothstep(1.5, 5.0, rpx);
    if (k <= 0.0) return;
    rpx = min(rpx, 64.0);
    float reach = rpx * dist / u_px_per_stud;

    // Normal from the neighbours on the same surface (the closer one in
    // depth on each axis), so edges do not get a made-up slope.
    vec2 ox = vec2(u_texel.x, 0.0);
    vec2 oy = vec2(0.0, u_texel.y);
    float dl = texture(u_scene, v_uv - ox).r;
    float dr = texture(u_scene, v_uv + ox).r;
    float db = texture(u_scene, v_uv - oy).r;
    float dt = texture(u_scene, v_uv + oy).r;
    vec3 dx = abs(dl - d) < abs(dr - d) ? p - pos_at(v_uv - ox, dl) : pos_at(v_uv + ox, dr) - p;
    vec3 dy = abs(db - d) < abs(dt - d) ? p - pos_at(v_uv - oy, db) : pos_at(v_uv + oy, dt) - p;
    vec3 n = normalize(cross(dx, dy));

    // A spiral of taps, turned and shifted by a 4x4 pattern.
    ivec2 cell = ivec2(gl_FragCoord.xy) & 3;
    float turn = (BAYER[cell.x + cell.y * 4] / 16.0 + u_turn) * 6.2831853;
    float shift = BAYER[cell.y + cell.x * 4] / 16.0;
    float occ = 0.0;
    for (int i = 0; i < 12; i++) {
        float a = float(i) * 2.399963 + turn;
        float r = sqrt((float(i) + shift) / 12.0) * rpx;
        vec3 v = pos(v_uv + vec2(cos(a), sin(a)) * r * u_texel) - p;
        float l = length(v);
        occ += max(dot(n, v) / max(l, 1e-4) - 0.12, 0.0) * (1.0 - smoothstep(reach * 0.8, reach * 1.8, l));
    }
    o_color = vec4(1.0 - k * min(occ / 12.0 * 2.3, 0.62));
}
"#;

/// Fog, saturation and contrast of the weather, shared by all that is far away.
const AIR: &str = r#"
// rgb: fog color, a: how much of it there is
uniform vec4 u_air;
// Where the fog starts and where it closes
uniform vec2 u_range;
// Saturation and contrast
uniform vec2 u_grade;

float haze(float dist) {
    return u_air.a * pow(smoothstep(u_range.x, u_range.y, dist), 1.6);
}

vec3 grade(vec3 c) {
    c = mix(vec3(dot(c, vec3(0.299, 0.587, 0.114))), c, u_grade.x);
    return clamp((c - 0.5) * u_grade.y + 0.5, 0.0, 1.0);
}
"#;

const MESH_FS: &str = r#"
uniform float u_gridk;
uniform vec3 u_depth;
uniform vec3 u_sun;
uniform vec4 u_fog;
// Light from all around, from the sun and from the side opposite to it
uniform vec3 u_ambient;
uniform vec3 u_sun_color;
uniform vec3 u_fill;
// 0: lit, 1: cel shading, 2: colors only
uniform int u_mode;
uniform float u_alpha;
// The material: its images (color and shade; slope, roughness and metal; own light)
uniform int u_mat;
uniform sampler2D u_tcol;
uniform sampler2D u_tdet;
uniform sampler2D u_tglow;
// Roughness, metal, relief and own light
uniform vec4 u_matk;
// Color over the image; w: it has light of its own
uniform vec4 u_mcol;
uniform vec3 u_mavg;
// What it reflects: above, at the horizon and below
uniform vec3 u_env[3];
in vec3 v_wpos;
in vec3 v_grid;
in vec4 v_color;
in vec3 v_nrm;
in vec2 v_uv;
flat in int v_kind;
out vec4 o_color;

vec3 around(vec3 d, float rough) {
    vec3 up = mix(u_env[1], u_env[0], smoothstep(0.0, 0.75, d.y));
    vec3 down = mix(u_env[1] * 0.8, u_env[2], smoothstep(0.0, 0.25, -d.y));
    vec3 sharp = mix(down, up, smoothstep(-0.02 - rough * 0.8, 0.02 + rough * 0.8, d.y));
    return mix(sharp, (u_env[0] + u_env[1] * 2.0 + u_env[2]) * 0.25, rough * rough * 0.7);
}

float gridline(vec2 uv, float px) {
    vec2 fw = max(fwidth(uv) * u_line, vec2(1e-6));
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
    // Nearly every face lies along an axis of its part. Snapping to it drops
    // the noise of the derivatives, which up close made the lines speckle.
    vec3 ga = abs(gn);
    if (max(ga.x, max(ga.y, ga.z)) > 0.9995) gn = sign(gn) * step(vec3(0.9995), ga);
    vec3 u = abs(gn.y) > 0.999 ? vec3(1.0, 0.0, 0.0) : normalize(cross(vec3(0.0, 1.0, 0.0), gn));
    vec3 v = cross(gn, u);
    vec2 uv = vec2(dot(v_grid, u), dot(v_grid, v));

    // Cool light from the sky all around, warm light from the sun on top of it.
    float solid = step(0.99, v_color.a);
    vec3 face = n;
    if ((v_kind & 2) != 0) {
        vec3 s = normalize(v_nrm);
        if (dot(s, vd) > -0.2) n = s;
    }
    vec3 base = v_color.rgb;
    vec3 own = vec3(0.0);
    float rough = 1.0;
    float metal = 0.0;
    float open = 1.0;
    float alpha = v_color.a;
    if (u_mat == 1) {
        vec2 tuv = v_uv;
        if ((v_kind & 1) == 0) {
            float c = cos(v_uv.y), s = sin(v_uv.y);
            tuv = vec2(uv.x * c - uv.y * s, uv.x * s + uv.y * c) * v_uv.x;
        }
        // The directions of the image on the surface.
        vec3 px = dFdx(v_wpos), py = dFdy(v_wpos);
        vec2 tx = dFdx(tuv), ty = dFdy(tuv);
        vec3 cy = cross(py, face), cx = cross(face, px);
        vec3 tu = cy * tx.x + cx * ty.x;
        vec3 tv = cy * tx.y + cx * ty.y;
        float tl = 1.0 / sqrt(max(max(dot(tu, tu), dot(tv, tv)), 1e-20));
        vec4 tc = texture(u_tcol, tuv);
        vec4 td = texture(u_tdet, tuv);
        bool tinted = (v_kind & 4) != 0;
        // Only the light and dark of the image stay under a color.
        const vec3 W = vec3(0.299, 0.587, 0.114);
        base = tinted ? min(dot(tc.rgb, W) / max(dot(u_mavg, W), 0.05) * v_color.rgb, vec3(1.0)) : tc.rgb * u_mcol.rgb;
        open = tc.a;
        rough = clamp(td.b * u_matk.x, 0.05, 1.0);
        metal = clamp(td.a * u_matk.y, 0.0, 1.0);
        vec2 s = (td.xy * 2.0 - 254.0 / 255.0) * u_matk.z;
        n = normalize(n * sqrt(max(1.0 - dot(s, s), 0.04)) + (tu * s.x + tv * s.y) * tl);
        if (u_mcol.w > 0.5) {
            vec3 g = texture(u_tglow, tuv).rgb;
            own = (tinted ? max(g.r, max(g.g, g.b)) * base : g) * u_matk.w;
        }
    }
    float ndl = max(dot(n, u_sun), 0.0);
    if ((v_kind & 2) == 0 && dot(face, u_sun) <= 0.0) ndl = 0.0;
    float sun = ndl > 0.0 ? ndl * mix(1.0, sun_light(v_wpos + face * 0.03), solid) : 0.0;
    float sky = mix(1.0, sky_light(), solid) * open;
    float amb = 0.60 + 0.10 * n.y + 0.05 * abs(n.x);
    float back = max(dot(n, normalize(vec3(-u_sun.x, 0.25, -u_sun.z))), 0.0);
    vec3 light = (u_ambient * amb + u_fill * back) * sky + u_sun_color * sun * mix(1.0, sky, 0.5);
    if (u_mode == 1) {
        // Four flat bands of light, keeping its color.
        float l = max(dot(light, vec3(0.299, 0.587, 0.114)), 1e-3);
        light *= (floor(min(l, 1.1) / 1.1 * 3.99) + 0.75) / 4.0 * 1.12 / l;
    } else if (u_mode == 2) {
        light = vec3(1.0);
    }
    vec2 cell = floor(uv * 0.25);
    float chk = mod(cell.x + cell.y, 2.0);
    vec3 col = base * light * (1.0 + (chk - 0.5) * 0.045 * u_gridk);
    if (u_mat == 1 && u_mode == 0) {
        float nv = max(dot(n, vd), 0.02);
        vec3 f0 = mix(vec3(0.04), base, metal);
        vec3 fr = f0 + (max(vec3(1.0 - rough), f0) - f0) * pow(1.0 - nv, 5.0) * mix(0.55, 1.0, metal);
        vec3 hv = normalize(vd + u_sun);
        float nh = max(dot(n, hv), 0.0);
        float a2 = rough * rough * rough * rough;
        float dd = nh * nh * (a2 - 1.0) + 1.0;
        float shine = min(a2 / (dd * dd) * 0.25, 9.0);
        vec3 spec = fr * around(reflect(-vd, n), rough) * sky + fr * u_sun_color * (sun * shine);
        col = col * (1.0 - metal * 0.82) + spec;
        // Glass closes up seen from the side.
        alpha = max(alpha, max(fr.r, max(fr.g, fr.b)) * step(alpha, 0.99));
    }
    col = max(col, own * 0.35) + own * 0.75;
    // White surfaces in the sun keep their pattern.
    if (u_mat == 1 && u_mode != 1) col = mix(col, 1.0 - 0.30 * exp((0.70 - col) / 0.30), step(0.70, col));

    // Orthographic views: whatever is closer to the camera is lighter.
    float near = clamp((dot(v_wpos, -u_fwd) - u_depth.x) / max(u_depth.y - u_depth.x, 1e-3), 0.0, 1.0);
    col *= mix(1.0, mix(0.62, 1.12, near), u_depth.z);

    float minor = gridline(uv, 1.0);
    float major = gridline(uv * 0.25, 1.7);
    float lum = dot(base, vec3(0.299, 0.587, 0.114));
    vec3 ink = lum > 0.32 ? col * 0.55 : col + vec3(0.20);
    col = mix(col, ink, max(minor * 0.38, major * 0.85) * u_gridk);

    // Far parts fade a little into the sky.
    float far = distance(u_eye, v_wpos);
    col = mix(col, u_fog.rgb, u_fog.a * smoothstep(140.0, 1500.0, far));
    col = mix(grade(col), u_air.rgb, haze(far));
    o_color = vec4(col, alpha * u_alpha);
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
out vec3 v_w;
void main() {
    vec2 q = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1)) * 2.0 - 1.0;
    v_local = q;
    vec3 w = u_origin + (u_u * q.x + u_v * q.y) * u_extent;
    v_w = w;
    v_uv = vec2(dot(w, u_u), dot(w, u_v));
    gl_Position = u_vp * vec4(w, 1.0);
}
"#;

const GRID_FS: &str = r#"
uniform vec4 u_color;
// Plane normal, towards the camera (zero when the ground takes no shadows).
uniform vec3 u_up;
in vec2 v_uv;
in vec2 v_local;
in vec3 v_w;
out vec4 o_color;

float gridline(vec2 uv, float px) {
    vec2 fw = max(fwidth(uv) * u_line, vec2(1e-6));
    vec2 d = abs(fract(uv - 0.5) - 0.5) / fw;
    vec2 a = clamp(vec2(px * 0.5 + 0.5) - d, 0.0, 1.0);
    a *= 1.0 - smoothstep(0.12, 0.45, fw);
    return max(a.x, a.y);
}

void main() {
    float g = max(gridline(v_uv, 1.0) * 0.22, max(gridline(v_uv * 0.25, 1.0) * 0.5, gridline(v_uv * 0.0625, 1.2) * 0.85));
    vec2 fw = max(fwidth(v_uv) * u_line, vec2(1e-6));
    vec2 ax = clamp(1.6 - abs(v_uv) / fw, 0.0, 1.0) * step(0.001, u_color.a);
    vec3 col = u_color.rgb;
    float a = g * u_color.a;
    if (ax.y > 0.0) { col = mix(col, vec3(0.90, 0.30, 0.32), ax.y); a = max(a, ax.y * 0.75); }
    if (ax.x > 0.0) { col = mix(col, vec3(0.30, 0.52, 0.95), ax.x); a = max(a, ax.x * 0.75); }
    a *= 1.0 - smoothstep(0.25, 1.0, length(v_local));
    float clear = 1.0 - haze(distance(u_eye, v_w));
    a *= clear;

    // The ground has no surface of its own: it only shows the shadows the
    // parts cast on it and the shade where they touch it.
    float dark = 0.0;
    if (dot(u_up, u_up) > 0.5) {
        dark = (1.0 - (1.0 - 0.40 * (1.0 - sun_light(v_w + u_up * 0.03))) * sky_light()) * clear;
    }
    float cover = 1.0 - (1.0 - a) * (1.0 - dark);
    o_color = vec4(col * a / max(cover, 1e-4), cover);
}
"#;

const LINE_VS: &str = r#"
uniform mat4 u_vp;
uniform vec2 u_view;
uniform vec3 u_eye;
uniform vec3 u_fwd;
uniform float u_ortho;
// Distance from which lines start to fade (0 = never).
uniform float u_fade;
in vec3 a_a;
in vec3 a_b;
in float a_width;
in vec4 a_color;
out vec4 v_color;

vec3 pull(vec3 p) {
    return u_ortho > 0.5 ? p - u_fwd * 0.05 : p + (u_eye - p) * 0.004;
}

void main() {
    float end = float(gl_VertexID & 1);
    float side = float((gl_VertexID >> 1) & 1) * 2.0 - 1.0;
    vec4 pa = u_vp * vec4(pull(a_a), 1.0);
    vec4 pb = u_vp * vec4(pull(a_b), 1.0);
    float nearw = 0.05;
    if (pa.w < nearw && pb.w < nearw) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        v_color = a_color;
        return;
    }
    if (pa.w < nearw) pa = mix(pa, pb, (nearw - pa.w) / (pb.w - pa.w));
    if (pb.w < nearw) pb = mix(pb, pa, (nearw - pb.w) / (pa.w - pb.w));
    vec2 sa = pa.xy / pa.w * u_view * 0.5;
    vec2 sb = pb.xy / pb.w * u_view * 0.5;
    vec2 d = sb - sa;
    float l = length(d);
    d = l > 1e-5 ? d / l : vec2(1.0, 0.0);
    vec4 p = end < 0.5 ? pa : pb;
    p.xy += vec2(-d.y, d.x) * side * a_width * 0.5 / (u_view * 0.5) * p.w;
    v_color = a_color;
    if (u_fade > 0.0 && u_ortho < 0.5) v_color.a *= clamp(u_fade / p.w, 0.22, 1.0);
    gl_Position = p;
}
"#;

const LINE_FS: &str = r#"
in vec4 v_color;
out vec4 o_color;
void main() { o_color = v_color; }
"#;

/// The sky, one ray per pixel: a color above, one below and a short passage
/// at the horizon.
const SKY_FS: &str = r#"
uniform mat4 u_inv_vp;
uniform vec3 u_eye;
uniform vec3 u_sky[4];
uniform vec3 u_sun;
uniform vec3 u_sun_color;
uniform float u_amount;
in vec2 v_uv;
out vec4 o_color;
void main() {
    vec4 w = u_inv_vp * vec4(v_uv * 2.0 - 1.0, 0.9, 1.0);
    vec3 dir = normalize(w.xyz / w.w - u_eye);
    // Height of the ray: 0 at the horizon, 1 straight up or down.
    float h = asin(clamp(dir.y, -1.0, 1.0)) / 1.5707963;
    vec3 col = h >= 0.0 ? mix(u_sky[0], u_sky[1], pow(1.0 - h, 8.33)) : mix(u_sky[3], u_sky[2], pow(1.0 + h, 16.7));
    // A soft glow where the light comes from.
    float s = max(dot(dir, u_sun), 0.0);
    col += u_sun_color * (pow(s, 24.0) * 0.16 + pow(s, 400.0) * 0.35);
    // A pinch of noise so the gradient has no bands.
    float n = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    o_color = vec4(grade(col) + (n - 0.5) / 255.0, u_amount);
}
"#;

/// Ink around the shapes for the cel mode. Depth is a straight line across a
/// flat face, so whatever bends it is an edge.
const INK_FS: &str = r#"
uniform sampler2D u_scene;
uniform vec2 u_texel;
uniform float u_px_per_stud;
uniform float u_far;
uniform vec3 u_ink;
in vec2 v_uv;
out vec4 o_color;
void main() {
    float d = texture(u_scene, v_uv).r;
    float l = texture(u_scene, v_uv - vec2(u_texel.x, 0.0)).r;
    float r = texture(u_scene, v_uv + vec2(u_texel.x, 0.0)).r;
    float b = texture(u_scene, v_uv - vec2(0.0, u_texel.y)).r;
    float t = texture(u_scene, v_uv + vec2(0.0, u_texel.y)).r;
    float bend = max(abs(l + r - 2.0 * d), abs(b + t - 2.0 * d));
    float near = 1.0 - min(d, min(min(l, r), min(b, t)));
    if (near <= 0.0) discard;
    float e = smoothstep(0.55, 1.3, bend / near * u_px_per_stud);
    // Far away the lines would run together.
    o_color = vec4(u_ink, e * 0.62 * smoothstep(u_far, u_far * 3.0, near));
}
"#;

const VIGNETTE_FS: &str = r#"
uniform vec4 u_color;
uniform vec2 u_band;
in vec2 v_uv;
out vec4 o_color;
void main() {
    float d = length((v_uv - 0.5) * vec2(1.0, 0.8)) * 1.45;
    o_color = vec4(u_color.rgb, u_color.a * smoothstep(u_band.x, u_band.y, d));
}
"#;

const FX_VS: &str = r#"
uniform mat4 u_vp;
in vec3 a_pos;
in vec2 a_uv;
in vec4 a_color;
out vec2 v_uv;
out vec4 v_color;
void main() {
    v_uv = a_uv;
    v_color = a_color;
    gl_Position = u_vp * vec4(a_pos, 1.0);
}
"#;

const FX_FS: &str = r#"
in vec2 v_uv;
in vec4 v_color;
out vec4 o_color;
void main() {
    float k = max(1.0 - dot(v_uv, v_uv), 0.0);
    o_color = vec4(v_color.rgb, v_color.a * k * k);
}
"#;

/// The background of the theme, which on screen is painted by the interface.
const BACK_FS: &str = r#"
uniform vec3 u_top;
uniform vec3 u_bottom;
in vec2 v_uv;
out vec4 o_color;
void main() { o_color = vec4(mix(u_bottom, u_top, v_uv.y), 1.0); }
"#;

/// An image times a number, with a pinch of noise where it loses precision.
const COPY_FS: &str = r#"
uniform sampler2D u_image;
uniform float u_times;
uniform float u_noise;
in vec2 v_uv;
out vec4 o_color;
float dots(vec2 p) { return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))); }
void main() {
    vec3 c = texelFetch(u_image, ivec2(gl_FragCoord.xy), 0).rgb * u_times;
    float n = dots(gl_FragCoord.xy) + dots(gl_FragCoord.xy + vec2(113.0, 57.0)) - 1.0;
    o_color = vec4(c + n * u_noise, 1.0);
}
"#;

const DEPTH_VS: &str = r#"
uniform mat4 u_vp;
uniform int u_inst;
in vec3 a_pos;
in vec4 i_x;
in vec4 i_y;
in vec4 i_z;
void main() {
    vec4 p = vec4(a_pos, 1.0);
    if (u_inst == 1) p.xyz = vec3(dot(i_x, p), dot(i_y, p), dot(i_z, p));
    gl_Position = u_vp * p;
}
"#;

const DEPTH_FS: &str = r#"
void main() {}
"#;

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: `repr(C)` types without padding (only 4-aligned f32/u8/u32).
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

unsafe fn compile(gl: &glow::Context, vs: &str, fs: &str, attribs: &[&str]) -> Result<glow::Program, String> {
    let header = if gl.version().is_embedded {
        "#version 300 es\nprecision highp float;\nprecision highp sampler2D;\nprecision highp sampler2DShadow;\n"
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

impl Target {
    unsafe fn new(gl: &glow::Context) -> Result<Target, String> {
        Ok(Target { fbo: gl.create_framebuffer()?, tex: gl.create_texture()?, size: [0, 0] })
    }

    /// (Re)allocates the image. Leaves this target bound as the framebuffer;
    /// returns false when the driver refuses it.
    unsafe fn resize(&mut self, gl: &glow::Context, size: [i32; 2], kind: TargetKind) -> bool {
        let (internal, format, ty, filter) = match kind {
            TargetKind::Shadow => (glow::DEPTH_COMPONENT16, glow::DEPTH_COMPONENT, glow::UNSIGNED_SHORT, glow::LINEAR),
            TargetKind::Depth => (glow::DEPTH_COMPONENT24, glow::DEPTH_COMPONENT, glow::UNSIGNED_INT, glow::NEAREST),
            TargetKind::Gray => (glow::R8, glow::RED, glow::UNSIGNED_BYTE, glow::LINEAR),
            TargetKind::Color => (glow::RGB10_A2, glow::RGBA, glow::UNSIGNED_INT_2_10_10_10_REV, glow::NEAREST),
            TargetKind::Sum => (glow::RGBA16F, glow::RGBA, glow::HALF_FLOAT, glow::NEAREST),
            TargetKind::Out => (glow::RGBA8, glow::RGBA, glow::UNSIGNED_BYTE, glow::NEAREST),
        };
        gl.bind_texture(glow::TEXTURE_2D, Some(self.tex));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, internal as i32, size[0], size[1], 0, format, ty, glow::PixelUnpackData::Slice(None));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, filter as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, filter as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        if kind == TargetKind::Shadow {
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL as i32);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
        if !matches!(kind, TargetKind::Shadow | TargetKind::Depth) {
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(self.tex), 0);
            gl.draw_buffers(&[glow::COLOR_ATTACHMENT0]);
        } else {
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(self.tex), 0);
            gl.draw_buffers(&[glow::NONE]);
            gl.read_buffer(glow::NONE);
        }
        self.size = size;
        gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE
    }

    unsafe fn free(self, gl: &glow::Context) {
        gl.delete_framebuffer(self.fbo);
        gl.delete_texture(self.tex);
    }
}

impl Gl {
    /// `from` times a number onto `to`, with the blending that is on.
    unsafe fn copy(&self, gl: &glow::Context, from: &Target, to: &Target, times: f32, noise: f32) {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.fbo));
        gl.viewport(0, 0, to.size[0], to.size[1]);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        gl.use_program(Some(self.copy_prog));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(from.tex));
        let uni = |name: &str| gl.get_uniform_location(self.copy_prog, name);
        gl.uniform_1_i32(uni("u_image").as_ref(), 0);
        gl.uniform_1_f32(uni("u_times").as_ref(), times);
        gl.uniform_1_f32(uni("u_noise").as_ref(), noise);
        gl.bind_vertex_array(Some(self.grid_vao));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.bind_vertex_array(None);
        gl.bind_texture(glow::TEXTURE_2D, None);
    }

    unsafe fn new(gl: &glow::Context) -> Result<Gl, String> {
        let mesh_prog = compile(gl, MESH_VS, &format!("{SHADE}{AIR}{MESH_FS}"), &MESH_IN)?;
        let grid_prog = compile(gl, GRID_VS, &format!("{SHADE}{AIR}{GRID_FS}"), &[])?;
        let line_prog = compile(gl, LINE_VS, LINE_FS, &["a_a", "a_b", "a_width", "a_color"])?;
        let depth_prog = compile(gl, DEPTH_VS, DEPTH_FS, &MESH_IN)?;
        let ground_prog = compile(gl, GRID_VS, DEPTH_FS, &[])?;
        let ao_prog = compile(gl, AO_VS, AO_FS, &[])?;
        let sky_prog = compile(gl, AO_VS, &format!("{AIR}{SKY_FS}"), &[])?;
        let ink_prog = compile(gl, AO_VS, INK_FS, &[])?;
        let vignette_prog = compile(gl, AO_VS, VIGNETTE_FS, &[])?;
        let fx_prog = compile(gl, FX_VS, FX_FS, &["a_pos", "a_uv", "a_color"])?;
        let back_prog = compile(gl, AO_VS, BACK_FS, &[])?;
        let copy_prog = compile(gl, AO_VS, COPY_FS, &[])?;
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
            gl.enable_vertex_attrib_array(3);
            gl.vertex_attrib_pointer_f32(3, 4, glow::BYTE, true, stride, 28);
            gl.enable_vertex_attrib_array(4);
            gl.vertex_attrib_pointer_f32(4, 2, glow::FLOAT, false, stride, 32);
            Ok(GpuMesh { vao, vbo, ebo, count: 0, plain: 0, runs: Vec::new() })
        };
        let meshes = [make_mesh()?, make_mesh()?, make_mesh()?, make_mesh()?, make_mesh()?];
        let make_insts = || Ok::<_, String>(GpuInsts { vbo: gl.create_buffer()?, insts: Insts::default() });
        let insts = [make_insts()?, make_insts()?, make_insts()?, make_insts()?, make_insts()?];
        let fx = GpuLines { vao: gl.create_vertex_array()?, vbo: gl.create_buffer()?, count: 0 };
        gl.bind_vertex_array(Some(fx.vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(fx.vbo));
        for (i, (n, ty, norm, off)) in [(3, glow::FLOAT, false, 0), (2, glow::FLOAT, false, 12), (4, glow::UNSIGNED_BYTE, true, 20)].into_iter().enumerate() {
            gl.enable_vertex_attrib_array(i as u32);
            gl.vertex_attrib_pointer_f32(i as u32, n, ty, norm, std::mem::size_of::<FxVtx>() as i32, off);
        }
        let grid_vao = gl.create_vertex_array()?;
        // One instance per segment; the four corners come from gl_VertexID.
        let make_lines = || -> Result<GpuLines, String> {
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = std::mem::size_of::<Seg>() as i32;
            for (i, (n, ty, norm, off)) in [(3, glow::FLOAT, false, 0), (3, glow::FLOAT, false, 12), (1, glow::FLOAT, false, 24), (4, glow::UNSIGNED_BYTE, true, 28)].into_iter().enumerate() {
                gl.enable_vertex_attrib_array(i as u32);
                gl.vertex_attrib_pointer_f32(i as u32, n, ty, norm, stride, off);
                gl.vertex_attrib_divisor(i as u32, 1);
            }
            Ok(GpuLines { vao, vbo, count: 0 })
        };
        let lines = [make_lines()?, make_lines()?, make_lines()?];
        gl.bind_vertex_array(None);

        // A one-pixel image for now: the real sizes are only known when painting.
        let prev = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
        let (mut shadow, mut scene, mut ao) = (Target::new(gl)?, Target::new(gl)?, Target::new(gl)?);
        let soft_ok = shadow.resize(gl, [1, 1], TargetKind::Shadow) && scene.resize(gl, [1, 1], TargetKind::Depth) && ao.resize(gl, [1, 1], TargetKind::Gray);
        gl.bind_framebuffer(glow::FRAMEBUFFER, prev);
        gl.bind_texture(glow::TEXTURE_2D, None);
        if !soft_ok {
            eprintln!("greybox: depth targets are not supported here, shadows are off");
        }
        Ok(Gl {
            mesh_prog,
            grid_prog,
            line_prog,
            depth_prog,
            ground_prog,
            ao_prog,
            sky_prog,
            ink_prog,
            vignette_prog,
            fx_prog,
            back_prog,
            copy_prog,
            meshes,
            solids: HashMap::new(),
            insts,
            fx,
            grid_vao,
            lines,
            shadow,
            scene,
            ao,
            shadow_stale: true,
            shadow_light: None,
            scene_key: None,
            ao_ready: false,
            soft_ok,
            mats: HashMap::new(),
            aniso: if gl.supported_extensions().iter().any(|e| e.ends_with("texture_filter_anisotropic")) {
                gl.get_parameter_f32(glow::MAX_TEXTURE_MAX_ANISOTROPY_EXT).clamp(1.0, 16.0)
            } else {
                0.0
            },
        })
    }
}

impl GpuSolid {
    unsafe fn new(gl: &glow::Context, s: &Solid) -> Result<GpuSolid, String> {
        let (vao, vbo, ebo) = (gl.create_vertex_array()?, gl.create_buffer()?, gl.create_buffer()?);
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&s.verts), glow::STATIC_DRAW);
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&s.idx), glow::STATIC_DRAW);
        let stride = std::mem::size_of::<Corner>() as i32;
        for (i, n, ty, norm, off) in [(0, 3, glow::FLOAT, false, 0), (3, 4, glow::BYTE, true, 12), (4, 2, glow::FLOAT, false, 16), (2, 4, glow::UNSIGNED_BYTE, true, 24)] {
            gl.enable_vertex_attrib_array(i);
            gl.vertex_attrib_pointer_f32(i, n, ty, norm, stride, off);
        }
        for i in 5..12 {
            gl.enable_vertex_attrib_array(i);
            gl.vertex_attrib_divisor(i, 1);
        }
        gl.bind_vertex_array(None);
        Ok(GpuSolid { vao, vbo, ebo, count: s.idx.len() as i32 })
    }

    unsafe fn free(self, gl: &glow::Context) {
        gl.delete_vertex_array(self.vao);
        gl.delete_buffer(self.vbo);
        gl.delete_buffer(self.ebo);
    }

    /// Draws `n` parts of the list in `list` starting at `from`. Its vertex
    /// array has to be bound.
    unsafe fn draw(&self, gl: &glow::Context, list: glow::Buffer, from: u32, n: u32) {
        let stride = std::mem::size_of::<Inst>() as i32;
        let at = from as i32 * stride;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(list));
        for (i, n, ty, norm, off) in [
            (5, 4, glow::FLOAT, false, 0),
            (6, 4, glow::FLOAT, false, 16),
            (7, 4, glow::FLOAT, false, 32),
            (8, 4, glow::FLOAT, false, 48),
            (9, 4, glow::FLOAT, false, 64),
            (10, 4, glow::UNSIGNED_BYTE, true, 80),
            (11, 2, glow::FLOAT, false, 84),
        ] {
            gl.vertex_attrib_pointer_f32(i, n, ty, norm, stride, at + off);
        }
        gl.draw_elements_instanced(glow::TRIANGLES, self.count, glow::UNSIGNED_INT, 0, n as i32);
    }
}

impl Gl {
    /// Draws the parts of a batch made of shared meshes. `dress` is called
    /// with the material before the parts that have it. `vp`: what is in view.
    unsafe fn draw_insts(&self, gl: &glow::Context, batch: usize, vp: &Mat4, dress: &dyn Fn(Option<u32>)) {
        let b = &self.insts[batch];
        let mut last = None;
        for r in &b.insts.runs {
            let Some(s) = self.solids.get(&r.solid) else { continue };
            if last != Some(r.mat) {
                dress(r.mat);
                last = Some(r.mat);
            }
            gl.bind_vertex_array(Some(s.vao));
            if s.count < WORTH_LOOKING {
                s.draw(gl, b.vbo, r.from, r.n);
                continue;
            }
            // Stretches of the list that can be seen.
            let mut from = None;
            for i in r.from..=r.from + r.n {
                let seen = i < r.from + r.n && b.insts.list[i as usize].seen(vp);
                match (seen, from) {
                    (true, None) => from = Some(i),
                    (false, Some(f)) => {
                        s.draw(gl, b.vbo, f, i - f);
                        from = None;
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Sends an image that repeats to the graphics card, with its smaller versions.
unsafe fn tile_texture(gl: &glow::Context, w: u32, h: u32, px: &[[u8; 4]], aniso: f32) -> Result<glow::Texture, String> {
    let tex = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w as i32, h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(bytes(px))));
    gl.generate_mipmap(glow::TEXTURE_2D);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
    if aniso > 1.0 {
        gl.tex_parameter_f32(glow::TEXTURE_2D, glow::TEXTURE_MAX_ANISOTROPY_EXT, aniso);
    }
    Ok(tex)
}

impl Renderer {
    /// Called inside egui's paint callback (GL context current). `view` is the
    /// viewport in pixels: left, bottom, width, height.
    pub fn paint(&mut self, gl: &glow::Context, view: [i32; 4], p: &FrameParams) {
        if crate::clock::on() {
            // The graphics card works on its own: only waiting for it tells how long it took.
            unsafe { gl.finish() };
            let _t = crate::clock::span("draw (all)");
            self.draw(gl, view, p);
            unsafe { gl.finish() };
        } else {
            self.draw(gl, view, p);
        }
        let Some(mut s) = self.shot.take() else { return };
        unsafe {
            let target = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            gl.disable(glow::SCISSOR_TEST);
            let step = if self.stop_shot { Ok(None) } else { self.expose(gl, &mut s) };
            match step {
                Ok(None) if !self.stop_shot => self.shot = Some(s),
                Ok(pic) => {
                    s.free(gl);
                    self.picture = pic.map(Ok);
                }
                Err(e) => {
                    // Less detail is better than no picture at all.
                    s.free(gl);
                    if s.halve() {
                        eprintln!("greybox: {e}, trying a smaller picture");
                        self.shot = Some(s);
                    } else {
                        self.picture = Some(Err(e));
                    }
                }
            }
            self.stop_shot = false;
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
            gl.viewport(view[0], view[1], view[2], view[3]);
            gl.enable(glow::SCISSOR_TEST);
        }
    }

    /// Adds exposures to a picture for a moment. Gives it back when it is done.
    unsafe fn expose(&mut self, gl: &glow::Context, s: &mut Shot) -> Result<Option<Picture>, String> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        let [w, h] = s.size;
        if s.film.is_none() {
            s.film = Some(Film::new(gl, s.size)?);
        }
        let t0 = std::time::Instant::now();
        // The picture has shadow and depth images of its own: the ones of the
        // screen wait outside.
        let seen = self.gl.as_mut().map(|g| {
            s.swap(g);
            (std::mem::replace(&mut g.shadow_stale, true), g.shadow_light)
        });
        loop {
            let p = s.next();
            let film = s.film.as_ref().unwrap();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(film.color.fbo));
            gl.viewport(0, 0, w, h);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            if let Some(g) = &self.gl {
                gl.use_program(Some(g.back_prog));
                for (name, c) in ["u_top", "u_bottom"].iter().zip(&s.back) {
                    gl.uniform_3_f32_slice(gl.get_uniform_location(g.back_prog, name).as_ref(), c);
                }
                gl.bind_vertex_array(Some(g.grid_vao));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            self.draw(gl, [0, 0, w, h], &p);
            if let Some(g) = &self.gl {
                gl.enable(glow::BLEND);
                gl.blend_func(glow::ONE, glow::ONE);
                g.copy(gl, &film.color, &film.sum, 1.0, 0.0);
            }
            s.done += 1;
            // Without waiting for the card there is no telling how long it takes.
            gl.finish();
            if s.done >= SHOTS || t0.elapsed().as_millis() > 45 {
                break;
            }
        }
        s.spent += t0.elapsed().as_secs_f32();
        if let (Some(g), Some((stale, light))) = (self.gl.as_mut(), seen) {
            s.swap(g);
            (g.shadow_stale, g.shadow_light) = (stale, light);
            (g.scene_key, g.ao_ready) = (None, false);
        }
        // A slow card stops at what already looks right.
        if s.done < SHOTS && (s.done < 16 || s.spent < 15.0) {
            return Ok(None);
        }
        let Some(film) = s.film.take() else { return Ok(None) };
        let sum = film.sum;
        for t in [film.color, film.shadow, film.scene, film.ao] {
            t.free(gl);
        }
        gl.delete_renderbuffer(film.depth);
        let mut out = Target::new(gl)?;
        let ok = out.resize(gl, s.size, TargetKind::Out);
        let mut px = Vec::new();
        if let Some(g) = self.gl.as_ref().filter(|_| ok) {
            gl.disable(glow::BLEND);
            g.copy(gl, &sum, &out, 1.0 / s.done as f32, 1.0 / 255.0);
            px = vec![0u8; w as usize * h as usize * 4];
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
            gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
        }
        let fine = ok && no_error(gl);
        out.free(gl);
        sum.free(gl);
        if !fine {
            return Err("the picture could not be read".into());
        }
        Ok(Some(Picture { size: [w as u32, h as u32], px }))
    }

    /// The scene, once.
    fn draw(&mut self, gl: &glow::Context, view: [i32; 4], p: &FrameParams) {
        let _t = crate::clock::span("draw (gl)");
        if self.error.is_some() {
            return;
        }
        unsafe {
            if self.gl.is_none() {
                match Gl::new(gl) {
                    Ok(g) => self.gl = Some(g),
                    Err(e) => {
                        eprintln!("greybox: shader error: {e}");
                        self.error = Some(e);
                        return;
                    }
                }
            }
            let g = self.gl.as_mut().unwrap();

            for (id, s) in self.pending_solids.drain(..) {
                match GpuSolid::new(gl, &s) {
                    Ok(s) => drop(g.solids.insert(id, s)),
                    Err(e) => eprintln!("greybox: mesh: {e}"),
                }
            }
            for id in self.gone_solids.drain(..) {
                if let Some(s) = g.solids.remove(&id) {
                    s.free(gl);
                }
            }
            for (i, slot) in self.pending_insts.iter_mut().enumerate() {
                let Some(new) = slot.take() else { continue };
                let old = &mut g.insts[i];
                // Nothing to send, and no shadows to draw again.
                if new.runs == old.insts.runs && new.list == old.insts.list {
                    continue;
                }
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(old.vbo));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&new.list), glow::DYNAMIC_DRAW);
                old.insts = new;
                if i == STATIC_OPAQUE || i == DYN_OPAQUE {
                    g.shadow_stale = true;
                    g.scene_key = None;
                }
            }
            for (i, slot) in self.pending.iter_mut().enumerate() {
                if let Some(buf) = slot.take() {
                    let m = &mut g.meshes[i];
                    if buf.verts.is_empty() && m.count == 0 {
                        continue;
                    }
                    gl.bind_vertex_array(Some(m.vao));
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(m.vbo));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&buf.verts), glow::DYNAMIC_DRAW);
                    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(m.ebo));
                    // The plain triangles, then the ones of each material.
                    let mut idx = buf.idx;
                    m.plain = idx.len() as i32;
                    m.runs.clear();
                    for (k, list) in &buf.mats {
                        m.runs.push((*k, idx.len() as i32, list.len() as i32));
                        idx.extend_from_slice(list);
                    }
                    gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&idx), glow::DYNAMIC_DRAW);
                    m.count = idx.len() as i32;
                    // Only solid parts cast shadows.
                    if i == STATIC_OPAQUE || i == DYN_OPAQUE {
                        g.shadow_stale = true;
                        g.scene_key = None;
                    }
                }
            }
            for (k, m) in self.pending_mats.drain(..) {
                let (w, h) = (m.w, m.h);
                let side = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as u32;
                if w > side || h > side {
                    continue;
                }
                let made = (|| {
                    Ok::<_, String>(GpuMat {
                        color: tile_texture(gl, w, h, &m.color, g.aniso)?,
                        detail: tile_texture(gl, w, h, &m.detail, g.aniso)?,
                        glow: m.glow.as_ref().map(|px| tile_texture(gl, w, h, px, g.aniso)).transpose()?,
                    })
                })();
                gl.bind_texture(glow::TEXTURE_2D, None);
                let old = match made {
                    Ok(new) => g.mats.insert(k, new),
                    Err(e) => {
                        eprintln!("greybox: material texture: {e}");
                        None
                    }
                };
                if let Some(o) = old {
                    for t in [Some(o.color), Some(o.detail), o.glow].into_iter().flatten() {
                        gl.delete_texture(t);
                    }
                }
            }
            if let Some(fx) = self.pending_fx.take() {
                if !fx.is_empty() {
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(g.fx.vbo));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&fx), glow::DYNAMIC_DRAW);
                }
                g.fx.count = fx.len() as i32;
            }
            let [wire_static, wire_dyn] = &mut self.pending_wire;
            for (i, slot) in [(LINES, &mut self.pending_lines), (WIRE_STATIC, wire_static), (WIRE_DYN, wire_dyn)] {
                if let Some(segs) = slot.take() {
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(g.lines[i].vbo));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&segs), glow::DYNAMIC_DRAW);
                    g.lines[i].count = segs.len() as i32;
                }
            }

            let looks = &self.looks;
            let fine = p.fine.unwrap_or(Fine { scale: 1.0, turn: 0.0 });
            let vp = p.view_proj.to_cols_array();
            let ortho = if p.ortho { 1.0 } else { 0.0 };
            let uni = |prog, name: &str| gl.get_uniform_location(prog, name);
            let u_inst = [uni(g.depth_prog, "u_inst"), uni(g.mesh_prog, "u_inst")];
            // Everything solid, with the depth program.
            let draw_solids = |gl: &glow::Context, g: &Gl, vp: &Mat4| {
                for i in [STATIC_OPAQUE, DYN_OPAQUE] {
                    if g.meshes[i].count > 0 {
                        gl.bind_vertex_array(Some(g.meshes[i].vao));
                        gl.draw_elements(glow::TRIANGLES, g.meshes[i].count, glow::UNSIGNED_INT, 0);
                    }
                }
                gl.uniform_1_i32(u_inst[0].as_ref(), 1);
                for i in [STATIC_OPAQUE, DYN_OPAQUE] {
                    g.draw_insts(gl, i, vp, &|_| {});
                }
                gl.uniform_1_i32(u_inst[0].as_ref(), 0);
            };

            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.front_face(glow::CCW);

            // The ground under the scene: it has no surface, but it takes the
            // shadows of the parts. Only seen from above.
            let ground = Vec3::new(p.eye.x, 0.0, p.eye.z);
            let ground_setup = |gl: &glow::Context, prog: glow::Program, origin: Vec3| {
                gl.uniform_matrix_4_f32_slice(uni(prog, "u_vp").as_ref(), false, &vp);
                gl.uniform_3_f32_slice(uni(prog, "u_origin").as_ref(), &origin.to_array());
                gl.uniform_3_f32_slice(uni(prog, "u_u").as_ref(), &p.grid_u.to_array());
                gl.uniform_3_f32_slice(uni(prog, "u_v").as_ref(), &p.grid_v.to_array());
                gl.uniform_1_f32(uni(prog, "u_extent").as_ref(), p.grid_extent);
            };

            // ---- offscreen: the scene seen from the sun, its depth from the
            // camera and the ambient occlusion worked out from that depth
            let offscreen = g.soft_ok && !p.ortho && view[2] > 0 && view[3] > 0;
            let mut light = p.light.filter(|_| offscreen && matches!(p.shade, Shade::Normal | Shade::Cel));
            let mut ink = offscreen && p.shade == Shade::Cel;
            let catches = light.is_some() && p.eye.y > 0.0;
            // In flat bands of light the soft shade of the corners only makes noise.
            let want_ao = light.is_some() && !ink;
            if light.is_some() || ink {
                let target = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
                let scissor = gl.is_enabled(glow::SCISSOR_TEST);
                gl.disable(glow::SCISSOR_TEST);
                gl.disable(glow::BLEND);
                gl.enable(glow::CULL_FACE);
                gl.use_program(Some(g.depth_prog));
                let u_vp = uni(g.depth_prog, "u_vp");

                let mut ok = true;
                if let Some(l) = light {
                    // Large scenes get a finer map so the shadows stay sharp.
                    let side = (if p.fine.is_some() { 8192 } else if l.extent > 360.0 { 4096 } else { 2048 }).min(gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE));
                    if g.shadow.size != [side, side] {
                        ok &= g.shadow.resize(gl, [side, side], TargetKind::Shadow);
                        g.shadow_stale = true;
                    }
                    if ok && (g.shadow_stale || g.shadow_light != Some(l)) {
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(g.shadow.fbo));
                        gl.viewport(0, 0, side, side);
                        gl.clear(glow::DEPTH_BUFFER_BIT);
                        // The faces turned away from the sun are the ones drawn, so
                        // a lit face never shadows itself.
                        gl.cull_face(glow::FRONT);
                        gl.uniform_matrix_4_f32_slice(u_vp.as_ref(), false, &l.view_proj.to_cols_array());
                        draw_solids(gl, g, &l.view_proj);
                        g.shadow_stale = false;
                        g.shadow_light = Some(l);
                    }
                }
                let size = [view[2], view[3]];
                if ok && g.scene.size != size {
                    ok &= g.scene.resize(gl, size, TargetKind::Depth) && g.ao.resize(gl, size, TargetKind::Gray);
                    g.scene_key = None;
                }
                if ok && g.scene_key != Some((p.view_proj, catches)) {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(g.scene.fbo));
                    gl.viewport(0, 0, size[0], size[1]);
                    gl.clear(glow::DEPTH_BUFFER_BIT);
                    gl.cull_face(glow::BACK);
                    gl.uniform_matrix_4_f32_slice(u_vp.as_ref(), false, &vp);
                    draw_solids(gl, g, &p.view_proj);
                    if catches {
                        // Pushed back a little so a part lying on the ground wins.
                        gl.use_program(Some(g.ground_prog));
                        ground_setup(gl, g.ground_prog, ground);
                        gl.disable(glow::CULL_FACE);
                        gl.enable(glow::POLYGON_OFFSET_FILL);
                        gl.polygon_offset(1.0, 2.0);
                        gl.bind_vertex_array(Some(g.grid_vao));
                        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                        gl.disable(glow::POLYGON_OFFSET_FILL);
                    }
                    g.scene_key = Some((p.view_proj, catches));
                    g.ao_ready = false;
                }
                if ok && want_ao && !g.ao_ready {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(g.ao.fbo));
                    gl.viewport(0, 0, size[0], size[1]);
                    gl.disable(glow::DEPTH_TEST);
                    gl.disable(glow::CULL_FACE);
                    gl.use_program(Some(g.ao_prog));
                    gl.active_texture(glow::TEXTURE2);
                    gl.bind_texture(glow::TEXTURE_2D, Some(g.scene.tex));
                    gl.active_texture(glow::TEXTURE0);
                    gl.uniform_1_i32(uni(g.ao_prog, "u_scene").as_ref(), 2);
                    gl.uniform_matrix_4_f32_slice(uni(g.ao_prog, "u_inv_vp").as_ref(), false, &p.view_proj.inverse().to_cols_array());
                    gl.uniform_3_f32_slice(uni(g.ao_prog, "u_eye").as_ref(), &p.eye.to_array());
                    gl.uniform_3_f32_slice(uni(g.ao_prog, "u_fwd").as_ref(), &p.fwd.to_array());
                    gl.uniform_1_f32(uni(g.ao_prog, "u_ortho").as_ref(), ortho);
                    gl.uniform_1_f32(uni(g.ao_prog, "u_px_per_stud").as_ref(), p.px_per_stud);
                    gl.uniform_2_f32(uni(g.ao_prog, "u_texel").as_ref(), fine.scale / size[0] as f32, fine.scale / size[1] as f32);
                    gl.uniform_1_f32(uni(g.ao_prog, "u_turn").as_ref(), fine.turn);
                    gl.bind_vertex_array(Some(g.grid_vao));
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                    gl.enable(glow::DEPTH_TEST);
                    g.ao_ready = true;
                }
                if !ok {
                    eprintln!("greybox: offscreen targets failed, shadows are off");
                    g.soft_ok = false;
                    light = None;
                    ink = false;
                }
                gl.bind_framebuffer(glow::FRAMEBUFFER, target);
                gl.viewport(view[0], view[1], view[2], view[3]);
                if scissor {
                    gl.enable(glow::SCISSOR_TEST);
                }
            }
            let catches = catches && light.is_some();

            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(g.shadow.tex));
            gl.active_texture(glow::TEXTURE3);
            gl.bind_texture(glow::TEXTURE_2D, Some(g.ao.tex));
            gl.active_texture(glow::TEXTURE0);

            // Weather: saturation, contrast and fog.
            let look = &p.look;
            let air_setup = |gl: &glow::Context, prog: glow::Program| {
                let [r, gr, b] = look.fog.to_array();
                gl.uniform_4_f32(uni(prog, "u_air").as_ref(), r, gr, b, if p.ortho { 0.0 } else { look.haze });
                gl.uniform_2_f32(uni(prog, "u_range").as_ref(), p.fog_range.0, p.fog_range.1);
                gl.uniform_2_f32(uni(prog, "u_grade").as_ref(), look.saturation, look.contrast);
            };
            // One triangle over the whole view, under a program already set up.
            let cover = |gl: &glow::Context| {
                gl.enable(glow::BLEND);
                gl.disable(glow::DEPTH_TEST);
                gl.disable(glow::CULL_FACE);
                gl.bind_vertex_array(Some(g.grid_vao));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                gl.enable(glow::DEPTH_TEST);
            };
            if look.sky_a > 0.0 && !p.ortho {
                let prog = g.sky_prog;
                gl.use_program(Some(prog));
                air_setup(gl, prog);
                gl.uniform_matrix_4_f32_slice(uni(prog, "u_inv_vp").as_ref(), false, &p.view_proj.inverse().to_cols_array());
                gl.uniform_3_f32_slice(uni(prog, "u_eye").as_ref(), &p.eye.to_array());
                let sky: Vec<f32> = look.sky.iter().flat_map(|c| c.to_array()).collect();
                gl.uniform_3_f32_slice(uni(prog, "u_sky").as_ref(), &sky);
                gl.uniform_3_f32_slice(uni(prog, "u_sun").as_ref(), &sun().to_array());
                gl.uniform_3_f32_slice(uni(prog, "u_sun_color").as_ref(), &look.sun.to_array());
                gl.uniform_1_f32(uni(prog, "u_amount").as_ref(), look.sky_a);
                cover(gl);
            }

            // What the parts and the ground need to know about the light.
            let to_uv = Mat4::from_translation(Vec3::splat(0.5)) * Mat4::from_scale(Vec3::splat(0.5));
            let shade_setup = |gl: &glow::Context, prog: glow::Program| {
                gl.uniform_1_i32(uni(prog, "u_shadow").as_ref(), 1);
                gl.uniform_1_i32(uni(prog, "u_ao").as_ref(), 3);
                gl.uniform_3_f32_slice(uni(prog, "u_eye").as_ref(), &p.eye.to_array());
                gl.uniform_3_f32_slice(uni(prog, "u_fwd").as_ref(), &p.fwd.to_array());
                gl.uniform_1_f32(uni(prog, "u_ortho").as_ref(), ortho);
                gl.uniform_1_f32(uni(prog, "u_line").as_ref(), fine.scale);
                gl.uniform_4_f32(uni(prog, "u_frame").as_ref(), view[0] as f32, view[1] as f32, 1.0 / view[2].max(1) as f32, 1.0 / view[3].max(1) as f32);
                match light {
                    Some(l) => {
                        gl.uniform_matrix_4_f32_slice(uni(prog, "u_light").as_ref(), false, &(to_uv * l.view_proj).to_cols_array());
                        gl.uniform_4_f32(uni(prog, "u_soft").as_ref(), 1.0, 1.0 / g.shadow.size[0].max(1) as f32, 0.02 / l.range, if want_ao { 1.0 } else { 0.0 });
                    }
                    None => gl.uniform_4_f32(uni(prog, "u_soft").as_ref(), 0.0, 0.0, 0.0, 0.0),
                }
            };

            let draw_grid = |gl: &glow::Context, origin: Vec3, lines: bool, up: Vec3| {
                gl.use_program(Some(g.grid_prog));
                shade_setup(gl, g.grid_prog);
                air_setup(gl, g.grid_prog);
                ground_setup(gl, g.grid_prog, origin);
                gl.uniform_3_f32_slice(uni(g.grid_prog, "u_up").as_ref(), &up.to_array());
                let [r, gr, b, a] = p.grid_color;
                gl.uniform_4_f32(uni(g.grid_prog, "u_color").as_ref(), r, gr, b, if lines { a } else { 0.0 });
                gl.bind_vertex_array(Some(g.grid_vao));
                gl.enable(glow::BLEND);
                gl.disable(glow::CULL_FACE);
                gl.depth_mask(false);
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.depth_mask(true);
            };

            // In the orthographic views the grid is a background, behind everything.
            if p.show_grid && p.ortho {
                gl.disable(glow::DEPTH_TEST);
                draw_grid(gl, p.grid_origin, true, Vec3::ZERO);
                gl.enable(glow::DEPTH_TEST);
            }

            let mode = match p.shade {
                Shade::Cel => 1,
                Shade::Flat => 2,
                _ => 0,
            };
            let mesh_setup = |gl: &glow::Context, mode: i32, alpha: f32| {
                gl.use_program(Some(g.mesh_prog));
                shade_setup(gl, g.mesh_prog);
                air_setup(gl, g.mesh_prog);
                gl.uniform_1_i32(uni(g.mesh_prog, "u_mode").as_ref(), mode);
                gl.uniform_1_f32(uni(g.mesh_prog, "u_alpha").as_ref(), alpha);
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_ambient").as_ref(), &look.ambient.to_array());
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_sun_color").as_ref(), &look.sun.to_array());
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_fill").as_ref(), &look.fill.to_array());
                gl.uniform_matrix_4_f32_slice(uni(g.mesh_prog, "u_vp").as_ref(), false, &vp);
                gl.uniform_1_f32(uni(g.mesh_prog, "u_gridk").as_ref(), if p.tex_grid { 1.0 } else { 0.0 });
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_depth").as_ref(), &p.depth);
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_sun").as_ref(), &sun().to_array());
                gl.uniform_4_f32_slice(uni(g.mesh_prog, "u_fog").as_ref(), &p.fog);
                gl.uniform_1_i32(uni(g.mesh_prog, "u_mat").as_ref(), 0);
                for (name, unit) in [("u_tcol", 4), ("u_tdet", 5), ("u_tglow", 6)] {
                    gl.uniform_1_i32(uni(g.mesh_prog, name).as_ref(), unit);
                }
                let env: Vec<f32> = p.env.iter().flat_map(|c| c.to_array()).collect();
                gl.uniform_3_f32_slice(uni(g.mesh_prog, "u_env").as_ref(), &env);
                gl.enable(glow::CULL_FACE);
                gl.cull_face(glow::BACK);
            };
            let [u_mat, u_gridk, u_matk, u_mcol, u_mavg] = ["u_mat", "u_gridk", "u_matk", "u_mcol", "u_mavg"].map(|n| uni(g.mesh_prog, n));
            // Plain parts are drawn with the grid of the blockout, which a
            // material takes the place of. `grid`: how much of it there is.
            let wear = |gl: &glow::Context, mat: Option<u32>, grid: f32| {
                let ready = mat.and_then(|k| g.mats.get(&k).zip(looks.get(&k)));
                if let Some((t, l)) = ready {
                    for (unit, tex) in [(4, Some(t.color)), (5, Some(t.detail)), (6, t.glow)] {
                        gl.active_texture(glow::TEXTURE0 + unit);
                        gl.bind_texture(glow::TEXTURE_2D, tex);
                    }
                    gl.active_texture(glow::TEXTURE0);
                    gl.uniform_4_f32(u_matk.as_ref(), l.rough, l.metal, l.relief, l.glow);
                    gl.uniform_4_f32(u_mcol.as_ref(), l.color[0], l.color[1], l.color[2], if t.glow.is_some() { 1.0 } else { 0.0 });
                    gl.uniform_3_f32_slice(u_mavg.as_ref(), &l.avg);
                }
                gl.uniform_1_i32(u_mat.as_ref(), ready.is_some() as i32);
                gl.uniform_1_f32(u_gridk.as_ref(), if ready.is_some() { 0.0 } else { grid });
            };
            let draw_mesh = |gl: &glow::Context, i: usize| {
                let grid = if p.tex_grid && i != PREVIEW { 1.0 } else { 0.0 };
                let m = &g.meshes[i];
                if m.count > 0 {
                    gl.bind_vertex_array(Some(m.vao));
                    if m.plain > 0 {
                        wear(gl, None, grid);
                        gl.draw_elements(glow::TRIANGLES, m.plain, glow::UNSIGNED_INT, 0);
                    }
                    for (k, from, n) in &m.runs {
                        wear(gl, Some(*k), grid);
                        gl.draw_elements(glow::TRIANGLES, *n, glow::UNSIGNED_INT, from * 4);
                    }
                }
                if !g.insts[i].insts.runs.is_empty() {
                    gl.uniform_1_i32(u_inst[1].as_ref(), 1);
                    g.draw_insts(gl, i, &p.view_proj, &|mat| wear(gl, mat, grid));
                    gl.uniform_1_i32(u_inst[1].as_ref(), 0);
                }
            };
            let any = |i: usize| g.meshes[i].count > 0 || !g.insts[i].insts.runs.is_empty();

            if p.shade == Shade::XRay {
                mesh_setup(gl, mode, 0.4);
                gl.enable(glow::BLEND);
                gl.depth_mask(false);
            } else {
                mesh_setup(gl, mode, 1.0);
                gl.disable(glow::BLEND);
            }
            draw_mesh(gl, STATIC_OPAQUE);
            draw_mesh(gl, DYN_OPAQUE);
            gl.depth_mask(true);

            // The ground: the shadows on it and the grid lines. They share one
            // draw when the grid lies on the ground (it rises while a floor is drawn).
            if !p.ortho {
                let on_ground = p.grid_origin.y == 0.0;
                if catches {
                    gl.enable(glow::POLYGON_OFFSET_FILL);
                    gl.polygon_offset(1.0, 2.0);
                    draw_grid(gl, ground, p.show_grid && on_ground, Vec3::Y);
                    gl.disable(glow::POLYGON_OFFSET_FILL);
                }
                if p.show_grid && !(catches && on_ground) {
                    draw_grid(gl, p.grid_origin, true, Vec3::ZERO);
                }
            }

            if ink {
                let prog = g.ink_prog;
                gl.use_program(Some(prog));
                gl.active_texture(glow::TEXTURE2);
                gl.bind_texture(glow::TEXTURE_2D, Some(g.scene.tex));
                gl.active_texture(glow::TEXTURE0);
                gl.uniform_1_i32(uni(prog, "u_scene").as_ref(), 2);
                gl.uniform_2_f32(uni(prog, "u_texel").as_ref(), fine.scale / view[2] as f32, fine.scale / view[3] as f32);
                gl.uniform_1_f32(uni(prog, "u_px_per_stud").as_ref(), p.px_per_stud);
                // Gone before the edge of the ground, which is no edge at all.
                let far = p.view_proj.project_point3(p.eye + p.fwd * p.grid_extent * 0.6).z * 0.5 + 0.5;
                gl.uniform_1_f32(uni(prog, "u_far").as_ref(), (1.0 - far).max(1e-7));
                gl.uniform_3_f32(uni(prog, "u_ink").as_ref(), 0.05, 0.04, 0.09);
                cover(gl);
            }

            gl.enable(glow::BLEND);
            gl.depth_mask(false);
            if any(STATIC_ALPHA) || any(DYN_ALPHA) {
                mesh_setup(gl, mode, 1.0);
                draw_mesh(gl, STATIC_ALPHA);
                draw_mesh(gl, DYN_ALPHA);
            }
            if any(PREVIEW) {
                mesh_setup(gl, 2, 1.0);
                draw_mesh(gl, PREVIEW);
                // The part of it hidden behind others still shows, fainter.
                gl.uniform_1_f32(uni(g.mesh_prog, "u_alpha").as_ref(), 0.5);
                gl.depth_func(glow::GREATER);
                draw_mesh(gl, PREVIEW);
                gl.depth_func(glow::LEQUAL);
            }
            if g.fx.count > 0 {
                gl.use_program(Some(g.fx_prog));
                gl.uniform_matrix_4_f32_slice(uni(g.fx_prog, "u_vp").as_ref(), false, &vp);
                gl.disable(glow::CULL_FACE);
                gl.bind_vertex_array(Some(g.fx.vao));
                gl.draw_arrays(glow::TRIANGLES, 0, g.fx.count);
            }
            let vignette = |gl: &glow::Context, c: [f32; 4], from: f32, to: f32| {
                if c[3] > 0.0 {
                    gl.use_program(Some(g.vignette_prog));
                    gl.uniform_4_f32_slice(uni(g.vignette_prog, "u_color").as_ref(), &c);
                    gl.uniform_2_f32(uni(g.vignette_prog, "u_band").as_ref(), from, to);
                    cover(gl);
                }
            };
            if !p.ortho {
                let [r, gr, b] = look.vignette.to_array();
                vignette(gl, [r, gr, b, look.vignette_k * look.haze], 0.55, 1.05);
            }
            vignette(gl, p.edge_glow, 0.70, 1.0);
            gl.depth_mask(true);

            gl.use_program(Some(g.line_prog));
            gl.uniform_matrix_4_f32_slice(uni(g.line_prog, "u_vp").as_ref(), false, &vp);
            gl.uniform_2_f32(uni(g.line_prog, "u_view").as_ref(), view[2] as f32 / fine.scale, view[3] as f32 / fine.scale);
            gl.uniform_3_f32_slice(uni(g.line_prog, "u_eye").as_ref(), &p.eye.to_array());
            gl.uniform_3_f32_slice(uni(g.line_prog, "u_fwd").as_ref(), &p.fwd.to_array());
            gl.uniform_1_f32(uni(g.line_prog, "u_ortho").as_ref(), ortho);
            gl.enable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.depth_mask(false);
            let u_fade = uni(g.line_prog, "u_fade");
            let draw_lines = |gl: &glow::Context, i: usize, fade: f32| {
                if g.lines[i].count > 0 {
                    gl.uniform_1_f32(u_fade.as_ref(), fade);
                    gl.bind_vertex_array(Some(g.lines[i].vao));
                    gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, g.lines[i].count);
                }
            };
            if p.wire {
                // Far away the edges crowd together, so they fade with distance.
                draw_lines(gl, WIRE_STATIC, 220.0);
                draw_lines(gl, WIRE_DYN, 220.0);
            }
            draw_lines(gl, LINES, 0.0);
            gl.depth_mask(true);

            gl.bind_vertex_array(None);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
        }
    }
}
