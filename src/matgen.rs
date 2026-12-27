//! The materials that come with the app, drawn by code: each one is a
//! function that says, for a point of the tile, how high the surface is, its
//! color and how it takes the light. Everything repeats without a seam.

use std::f32::consts::TAU;

/// The images of a material, ready for the graphics card: `color` carries the
/// shade of the grooves in its alpha, `detail` the slope of the surface (two
/// channels), how rough it is and how metallic.
#[derive(Clone, Default)]
pub struct Maps {
    pub w: u32,
    pub h: u32,
    pub color: Vec<[u8; 4]>,
    pub detail: Vec<[u8; 4]>,
    /// Light of its own, when it has any.
    pub glow: Option<Vec<[u8; 4]>>,
    /// Middle color, which tinting is relative to.
    pub avg: [f32; 3],
}

impl Maps {
    pub fn average(&mut self) {
        let mut s = [0f64; 3];
        for c in &self.color {
            for k in 0..3 {
                s[k] += c[k] as f64;
            }
        }
        let n = self.color.len().max(1) as f64 * 255.0;
        self.avg = s.map(|v| (v / n) as f32);
    }

    /// Halves the size until it fits in `side`.
    pub fn shrunk(&self, side: u32) -> Maps {
        let mut m = self.clone();
        while m.w.max(m.h) > side && m.w > 1 && m.h > 1 {
            let (w, h) = (m.w / 2, m.h / 2);
            let half = |src: &Vec<[u8; 4]>| -> Vec<[u8; 4]> {
                let at = |x: u32, y: u32| src[(y * m.w + x) as usize];
                (0..w * h)
                    .map(|i| {
                        let (x, y) = (i % w * 2, i / w * 2);
                        let q = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                        std::array::from_fn(|k| (q.iter().map(|c| c[k] as u32).sum::<u32>() / 4) as u8)
                    })
                    .collect()
            };
            m = Maps { w, h, color: half(&m.color), detail: half(&m.detail), glow: m.glow.as_ref().map(half), avg: m.avg };
        }
        m
    }
}

/// A material of the app.
pub struct Stock {
    pub id: &'static str,
    pub en: &'static str,
    pub pt: &'static str,
    /// Studs one tile covers.
    pub tile: f32,
    /// It has a color of its own (wood, brick). The others take the color of the part.
    pub own: bool,
    pub alpha: f32,
    pub glow: f32,
    /// Material of Roblox closest to it (`Enum.Material`).
    pub rbx: u32,
    /// Height of the relief, as a share of the tile.
    depth: f32,
    f: fn(f32, f32) -> Px,
}

struct Px {
    h: f32,
    c: [f32; 3],
    rough: f32,
    metal: f32,
    /// 1 = open, 0 = at the bottom of a groove.
    ao: f32,
    glow: f32,
}

const fn px(h: f32, c: [f32; 3], rough: f32) -> Px {
    Px { h, c, rough, metal: 0.0, ao: 1.0, glow: 0.0 }
}

macro_rules! stock {
    ($id:literal, $en:literal, $pt:literal, $tile:literal, $own:literal, $rbx:literal, $depth:literal, $f:expr) => {
        Stock { id: $id, en: $en, pt: $pt, tile: $tile, own: $own, alpha: 1.0, glow: 0.0, rbx: $rbx, depth: $depth, f: $f }
    };
}

pub const STOCK: &[Stock] = &[
    stock!("smooth", "Smooth plastic", "Plástico liso", 4.0, false, 272, 0.0, |_, _| px(0.0, [0.8; 3], 0.38)),
    stock!("plastic", "Plastic", "Plástico", 4.0, false, 256, 0.0016, plastic),
    stock!("studs", "Studs", "Studs", 2.0, false, 256, 0.030, studs),
    stock!("wood", "Wood", "Madeira", 6.0, true, 512, 0.004, wood),
    stock!("planks", "Wood planks", "Tábuas", 8.0, true, 528, 0.006, planks),
    stock!("brick", "Brick", "Tijolo", 6.0, true, 848, 0.010, brick),
    stock!("concrete", "Concrete", "Concreto", 10.0, true, 816, 0.0028, concrete),
    stock!("plaster", "Plaster", "Reboco", 8.0, false, 2310, 0.0032, plaster),
    stock!("asphalt", "Asphalt", "Asfalto", 8.0, true, 1376, 0.0035, asphalt),
    stock!("pavement", "Pavement", "Calçada", 10.0, true, 836, 0.0036, pavement),
    stock!("cobble", "Cobblestone", "Paralelepípedo", 8.0, true, 880, 0.022, cobble),
    stock!("slate", "Slate", "Ardósia", 8.0, true, 800, 0.014, slate),
    stock!("rock", "Rock", "Rocha", 12.0, true, 896, 0.034, rock),
    stock!("sandstone", "Sandstone", "Arenito", 10.0, true, 912, 0.010, sandstone),
    stock!("marble", "Marble", "Mármore", 10.0, true, 784, 0.0, marble),
    stock!("granite", "Granite", "Granito", 6.0, true, 832, 0.0004, granite),
    stock!("tiles", "Ceramic tiles", "Azulejo", 6.0, true, 2306, 0.0045, tiles),
    stock!("shingles", "Roof shingles", "Telhas", 6.0, true, 2308, 0.018, shingles),
    stock!("grass", "Grass", "Grama", 8.0, true, 1280, 0.014, grass),
    stock!("ground", "Ground", "Terra", 10.0, true, 1360, 0.012, ground),
    stock!("mud", "Mud", "Lama", 10.0, true, 1344, 0.012, mud),
    stock!("sand", "Sand", "Areia", 10.0, true, 1296, 0.007, sand),
    stock!("snow", "Snow", "Neve", 12.0, true, 1328, 0.009, snow),
    Stock { id: "ice", en: "Ice", pt: "Gelo", tile: 10.0, own: true, alpha: 1.0, glow: 0.0, rbx: 1536, depth: 0.003, f: ice },
    Stock { id: "glass", en: "Glass", pt: "Vidro", tile: 8.0, own: false, alpha: 0.34, glow: 0.0, rbx: 1568, depth: 0.0, f: |_, _| px(0.0, [0.86; 3], 0.04) },
    Stock { id: "neon", en: "Neon", pt: "Neon", tile: 4.0, own: false, alpha: 1.0, glow: 1.0, rbx: 288, depth: 0.0, f: |_, _| Px { glow: 1.0, ..px(0.0, [0.9; 3], 0.5) } },
    Stock { id: "lava", en: "Cracked lava", pt: "Lava rachada", tile: 12.0, own: true, alpha: 1.0, glow: 1.0, rbx: 804, depth: 0.026, f: lava },
    stock!("metal", "Metal", "Metal", 6.0, false, 1088, 0.0007, metal),
    stock!("diamond", "Diamond plate", "Chapa xadrez", 4.0, false, 1056, 0.013, diamond),
    stock!("rust", "Corroded metal", "Metal enferrujado", 8.0, true, 1040, 0.005, rust),
    stock!("foil", "Foil", "Papel-alumínio", 5.0, false, 1072, 0.020, foil),
    stock!("fabric", "Fabric", "Tecido", 2.0, false, 1312, 0.012, fabric),
    stock!("carpet", "Carpet", "Carpete", 4.0, false, 2305, 0.016, carpet),
    stock!("leather", "Leather", "Couro", 4.0, true, 2309, 0.007, leather),
    stock!("cardboard", "Cardboard", "Papelão", 6.0, true, 2304, 0.0016, cardboard),
    stock!("rubber", "Rubber", "Borracha", 2.0, false, 2311, 0.012, rubber),
];

impl Stock {
    pub fn label(&self) -> &'static str {
        tr!(self.en, self.pt)
    }

    /// Draws the images, `side` pixels wide and high.
    pub fn draw(&self, side: u32) -> Maps {
        let n = side as usize;
        // Several rows at a time on every core but one.
        let cores = std::thread::available_parallelism().map_or(2, |c| c.get().saturating_sub(1).max(1)).min(n);
        let mut raw: Vec<Px> = Vec::with_capacity(n * n);
        let rows = n.div_ceil(cores);
        std::thread::scope(|s| {
            let jobs: Vec<_> = (0..cores)
                .map(|c| {
                    s.spawn(move || {
                        let (a, b) = ((c * rows).min(n), ((c + 1) * rows).min(n));
                        let mut out = Vec::with_capacity((b - a) * n);
                        for y in a..b {
                            for x in 0..n {
                                out.push((self.f)((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32));
                            }
                        }
                        out
                    })
                })
                .collect();
            for j in jobs {
                raw.extend(j.join().unwrap_or_default());
            }
        });
        let height = |x: usize, y: usize| raw[(y % n) * n + x % n].h;
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let k = self.depth * n as f32 * 0.5;
        let mut m = Maps { w: side, h: side, ..Default::default() };
        m.color.reserve(n * n);
        m.detail.reserve(n * n);
        let lit = raw.iter().any(|p| p.glow > 0.0);
        let mut glow = Vec::new();
        for y in 0..n {
            for x in 0..n {
                let p = &raw[y * n + x];
                let dx = (height(x + 1, y) - height(x + n - 1, y)) * k;
                let dy = (height(x, y + 1) - height(x, y + n - 1)) * k;
                let l = (dx * dx + dy * dy + 1.0).sqrt();
                m.color.push([byte(p.c[0]), byte(p.c[1]), byte(p.c[2]), byte(p.ao)]);
                m.detail.push([byte(0.5 - dx / l * 0.5), byte(0.5 - dy / l * 0.5), byte(p.rough), byte(p.metal)]);
                if lit {
                    glow.push([byte(p.c[0] * p.glow), byte(p.c[1] * p.glow), byte(p.c[2] * p.glow), 255]);
                }
            }
        }
        m.glow = lit.then_some(glow);
        m.average();
        m
    }
}

// ---- noise that repeats ---------------------------------------------------

fn hash(x: i32, y: i32, s: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ s.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

fn rnd(x: i32, y: i32, s: u32) -> f32 {
    (hash(x, y, s) >> 8) as f32 / 16_777_215.0
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn mix3(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    std::array::from_fn(|i| mix(a[i], b[i], k))
}

fn mul3(a: [f32; 3], k: f32) -> [f32; 3] {
    a.map(|v| v * k)
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth noise with `p` cells across the tile.
fn noise(u: f32, v: f32, p: [i32; 2], s: u32) -> f32 {
    let (x, y) = (u * p[0] as f32, v * p[1] as f32);
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let q = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (kx, ky) = (q(fx), q(fy));
    let at = |dx: i32, dy: i32| rnd((ix as i32 + dx).rem_euclid(p[0]), (iy as i32 + dy).rem_euclid(p[1]), s);
    mix(mix(at(0, 0), at(1, 0), kx), mix(at(0, 1), at(1, 1), kx), ky)
}

/// Layers of it, each one twice as fine; around 0.5.
fn fbm(u: f32, v: f32, p: [i32; 2], layers: u32, s: u32) -> f32 {
    let (mut sum, mut amp, mut all, mut p) = (0.0, 1.0, 0.0, p);
    for i in 0..layers {
        sum += noise(u, v, p, s + i * 17) * amp;
        all += amp;
        amp *= 0.5;
        p = [p[0] * 2, p[1] * 2];
    }
    sum / all
}

/// Sharp crests instead of round hills.
fn ridges(u: f32, v: f32, p: [i32; 2], layers: u32, s: u32) -> f32 {
    let (mut sum, mut amp, mut all, mut p) = (0.0, 1.0, 0.0, p);
    for i in 0..layers {
        sum += (1.0 - (noise(u, v, p, s + i * 17) * 2.0 - 1.0).abs()) * amp;
        all += amp;
        amp *= 0.5;
        p = [p[0] * 2, p[1] * 2];
    }
    sum / all
}

/// Scattered points: distance to the closest, to the second closest, and
/// which one it is.
fn cells(u: f32, v: f32, p: [i32; 2], jitter: f32, s: u32) -> (f32, f32, u32) {
    let (x, y) = (u * p[0] as f32, v * p[1] as f32);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let mut best = (f32::MAX, f32::MAX, 0);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (ix + dx, iy + dy);
            let (wx, wy) = (cx.rem_euclid(p[0]), cy.rem_euclid(p[1]));
            let ox = 0.5 + (rnd(wx, wy, s) - 0.5) * jitter;
            let oy = 0.5 + (rnd(wx, wy, s + 1) - 0.5) * jitter;
            let d = ((cx as f32 + ox - x).powi(2) + (cy as f32 + oy - y).powi(2)).sqrt();
            if d < best.0 {
                best = (d, best.0, hash(wx, wy, s + 2));
            } else if d < best.1 {
                best.1 = d;
            }
        }
    }
    best
}

fn unit(id: u32) -> f32 {
    (id >> 8) as f32 / 16_777_215.0
}

/// Bricks laid in rows, each row shifted by `shift` of a brick. Gives the
/// distance to the closest edge (in rows), the brick and the place inside it.
fn laid(u: f32, v: f32, cols: i32, rows: i32, shift: f32, ratio: f32) -> (f32, i32, i32, f32, f32) {
    let y = v * rows as f32;
    let row = y.floor() as i32;
    let x = u * cols as f32 + shift * (row.rem_euclid(2)) as f32;
    let col = x.floor() as i32;
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let d = (fx.min(1.0 - fx) * ratio).min(fy.min(1.0 - fy));
    (d, col.rem_euclid(cols), row.rem_euclid(rows), fx, fy)
}

// ---- the materials --------------------------------------------------------

fn plastic(u: f32, v: f32) -> Px {
    let n = fbm(u, v, [64, 64], 2, 3);
    px(n, [0.8; 3], 0.48 + 0.08 * n)
}

/// Two by two studs, one to each stud of the grid: squares with round corners.
fn studs(u: f32, v: f32) -> Px {
    const RADIUS: f32 = 0.31;
    const CORNER: f32 = 0.13;
    let (x, y) = (((u * 2.0).rem_euclid(1.0) - 0.5).abs(), ((v * 2.0).rem_euclid(1.0) - 0.5).abs());
    let (dx, dy) = (x - (RADIUS - CORNER), y - (RADIUS - CORNER));
    let d = dx.max(0.0).hypot(dy.max(0.0)) - CORNER + dx.max(dy).min(0.0);
    let h = step(0.035, -0.035, d);
    // A little darker where it meets the plate.
    let foot = step(0.10, 0.015, d) * (1.0 - h);
    Px { ao: 1.0 - foot * 0.22, ..px(h, [0.80 * (0.955 + 0.045 * h) * (1.0 - foot * 0.05); 3], 0.40) }
}

/// Fibers along U around a few knots of darker wood.
fn grain(u: f32, v: f32, s: u32) -> (f32, f32) {
    let warp = fbm(u, v, [1, 3], 3, s);
    let ring = ((v * 7.0 + warp * 3.0) * TAU).sin() * 0.5 + 0.5;
    let fiber = fbm(u, v, [5, 96], 3, s + 5);
    let pore = step(0.66, 0.86, noise(u, v, [14, 210], s + 9));
    (ring * 0.34 + fiber * 0.66, pore)
}

fn wood(u: f32, v: f32) -> Px {
    let (g, pore) = grain(u, v, 11);
    let c = mix3([0.44, 0.27, 0.15], [0.72, 0.50, 0.31], step(0.12, 0.9, g));
    Px { ao: 1.0 - pore * 0.25, ..px(g * 0.6 - pore * 0.6, mul3(c, 1.0 - pore * 0.30), 0.56 + 0.18 * (1.0 - g) + pore * 0.1) }
}

fn planks(u: f32, v: f32) -> Px {
    const ROWS: i32 = 6;
    let y = v * ROWS as f32;
    let row = (y.floor() as i32).rem_euclid(ROWS);
    // Two boards in each row, meeting somewhere different every time.
    let at = rnd(row, 0, 71);
    let x = (u - at).rem_euclid(1.0) * 2.0;
    let board = x.floor() as i32;
    let (fx, fy) = (x.fract(), y.fract());
    let d = (fx.min(1.0 - fx) * ROWS as f32 * 0.5).min(fy.min(1.0 - fy));
    let gap = step(0.012, 0.055, d);
    let id = hash(row, board, 72);
    let s = 100 + (id % 5) * 40;
    let (g, pore) = grain(u, v, s);
    let tone = unit(id);
    let c = mix3([0.40, 0.25, 0.14], [0.68, 0.47, 0.29], step(0.1, 0.95, g));
    let c = mul3(mix3(c, [0.52, 0.42, 0.33], tone * 0.35), 0.82 + 0.30 * unit(hash(row, board, 73)));
    // The two nails at each end of a board.
    let nail = [(0.045, 0.22), (0.045, 0.78), (0.955, 0.22), (0.955, 0.78)]
        .iter()
        .map(|(a, b)| (((fx - a) * ROWS as f32 * 0.5).powi(2) + (fy - b).powi(2)).sqrt())
        .fold(9.0, f32::min);
    let nail = 1.0 - step(0.035, 0.055, nail);
    let c = mix3(mul3(c, (1.0 - pore * 0.28) * mix(0.28, 1.0, gap)), [0.24, 0.22, 0.21], nail);
    Px {
        metal: nail * 0.7,
        ao: mix(0.35, 1.0, gap),
        ..px(gap * (0.75 + tone * 0.18) + g * 0.10 - pore * 0.08 - nail * 0.10, c, 0.62 + pore * 0.12 - nail * 0.2)
    }
}

fn brick(u: f32, v: f32) -> Px {
    let wob = (fbm(u, v, [24, 24], 2, 5) - 0.5) * 0.09;
    let (d, col, row, ..) = laid(u, v, 6, 12, 0.5, 2.0);
    let solid = step(0.055, 0.15, d + wob * 0.6);
    let id = hash(col, row, 21);
    let grit = fbm(u, v, [48, 48], 3, 8);
    let hole = step(0.70, 0.82, noise(u, v, [90, 90], 31)) * solid;
    let c = mix3([0.50, 0.21, 0.15], [0.72, 0.37, 0.26], unit(id));
    let c = mix3(c, [0.36, 0.19, 0.16], step(0.86, 0.95, unit(hash(col, row, 22))) * 0.8);
    let c = mul3(c, 0.80 + 0.40 * grit - hole * 0.18);
    let mortar = mul3([0.66, 0.63, 0.58], 0.80 + 0.36 * fbm(u, v, [70, 70], 2, 13));
    Px {
        ao: mix(0.55, 1.0, solid),
        ..px(solid * (0.80 + 0.14 * unit(hash(col, row, 23))) + grit * 0.16 - hole * 0.10, mix3(mortar, c, solid), mix(0.95, 0.80, solid))
    }
}

/// Shared by concrete and pavement: stains, sand and the bubbles of air.
fn cement(u: f32, v: f32, s: u32) -> (f32, f32, f32) {
    let stain = fbm(u, v, [3, 3], 5, s);
    let sand = fbm(u, v, [110, 110], 2, s + 3);
    let (f1, _, id) = cells(u, v, [26, 26], 1.0, s + 7);
    let size = unit(id);
    let hole = if size > 0.60 { 1.0 - step(0.05, 0.06 + 0.10 * size, f1) } else { 0.0 };
    (stain, sand, hole)
}

fn concrete(u: f32, v: f32) -> Px {
    let (stain, sand, hole) = cement(u, v, 41);
    let k = 0.52 + 0.22 * (stain - 0.5) * 2.0 * 0.55 + 0.07 * (sand - 0.5);
    Px { ao: 1.0 - hole * 0.5, ..px(stain * 0.8 + sand * 0.35 - hole, mul3([1.0, 0.985, 0.955], k * (1.0 - hole * 0.32) + 0.06), 0.80 + 0.12 * sand) }
}

fn plaster(u: f32, v: f32) -> Px {
    let sweep = ridges(u + 0.03 * fbm(u, v, [3, 3], 2, 90), v, [9, 14], 3, 51);
    let sand = fbm(u, v, [90, 90], 2, 55);
    let k = 0.80 + 0.06 * (sweep - 0.5) + 0.05 * (sand - 0.5);
    px(sweep * 0.7 + sand * 0.3, [k, k * 0.99, k * 0.965], 0.88)
}

fn asphalt(u: f32, v: f32) -> Px {
    let (f1, f2, id) = cells(u, v, [92, 92], 1.0, 61);
    let stone = step(0.05, 0.30, f2 - f1);
    let worn = fbm(u, v, [4, 4], 4, 64);
    let k = 0.145 + 0.085 * unit(id) * stone + 0.10 * (worn - 0.35);
    Px { ao: mix(0.65, 1.0, stone), ..px(stone * (0.55 + 0.45 * unit(id)), [k, k * 1.01, k * 1.05], 0.90 - 0.12 * worn) }
}

fn pavement(u: f32, v: f32) -> Px {
    let (d, col, row, ..) = laid(u, v, 2, 2, 0.0, 1.0);
    let slab = step(0.006, 0.022, d);
    let (stain, sand, hole) = cement(u, v, 81);
    let k = (0.62 + 0.24 * (stain - 0.5) + 0.12 * (sand - 0.5)) * (0.93 + 0.14 * rnd(col, row, 83));
    Px {
        ao: mix(0.45, 1.0, slab) * (1.0 - hole * 0.4),
        ..px(slab + sand * 0.25 + stain * 0.3 - hole * 0.5, mul3([1.0, 0.98, 0.94], k * mix(0.45, 1.0, slab) * (1.0 - hole * 0.25)), 0.86)
    }
}

fn cobble(u: f32, v: f32) -> Px {
    let wob = 0.012 * (fbm(u, v, [12, 12], 2, 95) - 0.5);
    let (f1, f2, id) = cells(u + wob, v - wob, [8, 9], 0.62, 91);
    let e = f2 - f1;
    let stone = step(0.06, 0.24, e);
    let dome = (1.0 - (f1 * 1.15).powi(2)).max(0.0).sqrt();
    let grit = fbm(u, v, [40, 40], 3, 97);
    let c = mix3([0.36, 0.35, 0.35], [0.58, 0.55, 0.51], unit(id));
    let dirt = mul3([0.27, 0.24, 0.20], 0.7 + 0.6 * grit);
    Px { ao: mix(0.4, 1.0, step(0.02, 0.34, e)), ..px(stone * (0.35 + 0.55 * dome) + grit * 0.12, mix3(dirt, mul3(c, 0.74 + 0.5 * grit), stone), mix(0.95, 0.70, stone)) }
}

fn slate(u: f32, v: f32) -> Px {
    // Sheets that broke at different heights.
    let base = fbm(u, v, [3, 5], 5, 101);
    let n = base * 9.0;
    let lip = step(0.0, 0.22, n.fract());
    let h = (n.floor() + lip) / 9.0;
    let fine = fbm(u, v, [22, 60], 3, 107);
    let k = 0.29 + 0.12 * (fine - 0.5) + 0.16 * (h - 0.5);
    Px { ao: mix(0.72, 1.0, lip), ..px(h * 0.85 + fine * 0.15, [k * 0.96, k * 1.0, k * 1.07], 0.64 + 0.16 * fine) }
}

fn rock(u: f32, v: f32) -> Px {
    let wu = u + 0.05 * (fbm(u, v, [4, 4], 3, 111) - 0.5);
    let wv = v + 0.05 * (fbm(u, v, [4, 4], 3, 113) - 0.5);
    let big = ridges(wu, wv, [3, 3], 5, 115);
    let (f1, f2, id) = cells(wu, wv, [5, 5], 1.0, 117);
    let crack = step(0.0, 0.07, f2 - f1);
    let fine = fbm(u, v, [30, 30], 4, 119);
    let h = big * 0.55 + unit(id) * 0.16 + crack * 0.12 + fine * 0.17 - f1 * 0.10;
    let k = 0.30 + 0.24 * (h - 0.35) + 0.16 * (fine - 0.5);
    let c = mix3([k * 1.03, k, k * 0.95], [k * 0.96, k * 0.99, k * 1.02], unit(id));
    Px { ao: mix(0.55, 1.0, crack) * mix(0.75, 1.0, big), ..px(h, c, 0.86) }
}

fn sandstone(u: f32, v: f32) -> Px {
    let warp = fbm(u, v, [2, 2], 4, 121);
    let y = v * 11.0 + warp * 2.2;
    let layer = fbm(0.5, (y / 11.0).rem_euclid(1.0), [1, 22], 3, 123);
    let sand = fbm(u, v, [100, 100], 2, 125);
    let c = mix3([0.66, 0.46, 0.30], [0.86, 0.71, 0.52], step(0.25, 0.75, layer));
    px(layer * 0.75 + sand * 0.18 + warp * 0.2, mul3(c, 0.90 + 0.20 * sand), 0.90)
}

fn marble(u: f32, v: f32) -> Px {
    let a = fbm(u, v, [2, 2], 5, 131);
    let b = fbm(u + 0.35 * a, v, [2, 2], 5, 133);
    let vein = |x: f32, w: f32| 1.0 - step(0.0, w, (x - 0.5).abs());
    let main = vein(fbm(u + 0.30 * b, v + 0.30 * a, [2, 2], 5, 135), 0.045);
    let thin = vein(fbm(u - 0.25 * a, v + 0.25 * b, [4, 4], 4, 137), 0.022);
    let cloud = step(0.3, 0.7, b);
    let c = mix3([0.93, 0.925, 0.91], [0.84, 0.845, 0.85], cloud);
    let c = mix3(c, [0.42, 0.43, 0.46], (main * 0.70 + thin * 0.32).min(0.85));
    px(0.0, c, 0.14 + 0.05 * main)
}

fn granite(u: f32, v: f32) -> Px {
    let (_, _, a) = cells(u, v, [58, 58], 1.0, 141);
    let (_, _, b) = cells(u, v, [104, 104], 1.0, 143);
    let k = unit(a) * 0.62 + unit(b) * 0.38;
    let c = if k < 0.24 { [0.13, 0.13, 0.14] } else if k < 0.44 { [0.44, 0.42, 0.42] } else if k < 0.74 { [0.63, 0.60, 0.58] } else { [0.78, 0.71, 0.67] };
    let soft = fbm(u, v, [5, 5], 3, 145);
    px(k, mul3(c, 0.90 + 0.2 * soft), 0.24 + 0.10 * k)
}

fn tiles(u: f32, v: f32) -> Px {
    let (d, col, row, ..) = laid(u, v, 4, 4, 0.0, 1.0);
    let t = step(0.018, 0.052, d);
    let glaze = fbm(u, v, [10, 10], 2, 151);
    let k = 0.86 + 0.07 * rnd(col, row, 153);
    let grout = mul3([0.56, 0.55, 0.53], 0.86 + 0.28 * fbm(u, v, [80, 80], 2, 155));
    Px { ao: mix(0.6, 1.0, t), ..px(t + glaze * 0.05, mix3(grout, [k * 0.98, k, k], t), mix(0.92, 0.10 + 0.05 * glaze, t)) }
}

fn shingles(u: f32, v: f32) -> Px {
    let (_, col, row, fx, fy) = laid(u, v, 5, 6, 0.5, 1.2);
    let id = hash(col, row, 161);
    // V grows upwards: each one is thick at the bottom and covers the next below.
    let side = step(0.012, 0.035, fx.min(1.0 - fx));
    let lip = step(0.0, 0.07, fy);
    let grit = fbm(u, v, [90, 90], 2, 163);
    let streak = fbm(u, v, [40, 6], 3, 165);
    let c = mix3([0.30, 0.145, 0.12], [0.47, 0.25, 0.19], unit(id));
    Px {
        ao: mix(0.45, 1.0, side.min(lip)),
        ..px((1.0 - fy) * 0.75 * lip * mix(0.5, 1.0, side) + grit * 0.06, mul3(c, (0.70 + 0.35 * grit + 0.25 * streak) * mix(0.42, 1.0, side.min(lip))), 0.88)
    }
}

fn grass(u: f32, v: f32) -> Px {
    // Blades: thin strands bent in different directions, one layer over another.
    let mut h: f32 = 0.0;
    let mut tone = 0.0;
    for i in 0..4 {
        let s = 171 + i * 11;
        let bend = (fbm(u, v, [7, 7], 2, s) - 0.5) * 0.10;
        let n = if i % 2 == 0 { noise(u + bend, v, [150, 26], s + 1) } else { noise(u, v + bend, [26, 150], s + 1) };
        let n = n * (0.72 + 0.28 * noise(u, v, [40, 40], s + 2));
        if n > h {
            h = n;
            tone = noise(u, v, [60, 60], s + 3);
        }
    }
    let patch = fbm(u, v, [3, 3], 4, 179);
    let k = step(0.25, 0.95, h);
    let c = mix3([0.10, 0.19, 0.06], mix3([0.31, 0.50, 0.16], [0.47, 0.59, 0.22], tone), k);
    Px { ao: mix(0.45, 1.0, k), ..px(h, mul3(mix3(c, [0.42, 0.43, 0.20], step(0.58, 0.78, patch) * 0.45), 0.82 + 0.36 * patch), 0.88) }
}

fn ground(u: f32, v: f32) -> Px {
    let lump = fbm(u, v, [5, 5], 6, 181);
    let (f1, _, id) = cells(u, v, [22, 22], 1.0, 183);
    let r = 0.12 + 0.24 * unit(id.rotate_left(9));
    let pebble = if unit(id) > 0.62 { (1.0 - (f1 / r).powi(2)).max(0.0).sqrt() } else { 0.0 };
    let edge = step(0.0, 0.35, pebble);
    let fine = fbm(u, v, [70, 70], 2, 185);
    let c = mul3(mix3([0.27, 0.185, 0.115], [0.47, 0.345, 0.23], step(0.3, 0.72, lump)), 0.80 + 0.4 * fine);
    let stone = mul3([0.50, 0.46, 0.41], 0.7 + 0.5 * unit(id.rotate_left(5)));
    Px { ao: 0.72 + 0.28 * lump, ..px(lump * 0.8 + pebble * 0.22 + fine * 0.10, mix3(c, stone, edge * 0.8), 0.94 - edge * 0.12) }
}

fn mud(u: f32, v: f32) -> Px {
    let lump = fbm(u, v, [4, 4], 5, 191);
    let wet = 1.0 - step(0.40, 0.50, lump);
    let fine = fbm(u, v, [50, 50], 3, 193);
    let c = mix3([0.33, 0.235, 0.155], [0.17, 0.115, 0.075], wet);
    px(lump.max(0.42) + fine * 0.10 * (1.0 - wet), mul3(c, 0.82 + 0.36 * fine), mix(0.78, 0.10, wet))
}

fn sand(u: f32, v: f32) -> Px {
    let warp = fbm(u, v, [3, 3], 3, 201);
    let wave = ((v * 13.0 + warp * 3.4) * TAU).sin() * 0.5 + 0.5;
    let grit = noise(u, v, [300, 300], 203);
    let h = wave.powf(1.5) * step(0.25, 0.7, fbm(u, v, [3, 3], 2, 207)) * 0.7 + grit * 0.10 + warp * 0.4;
    px(h, mul3([0.85, 0.745, 0.55], 0.82 + 0.14 * wave + 0.14 * grit), 0.94)
}

fn snow(u: f32, v: f32) -> Px {
    let soft = fbm(u, v, [4, 4], 5, 211);
    let grit = noise(u, v, [260, 260], 213);
    let k = 0.90 + 0.07 * soft;
    px(soft + grit * 0.05, [k * 0.97, k * 0.99, k * 1.03], 0.72 - 0.35 * step(0.90, 0.97, grit))
}

fn ice(u: f32, v: f32) -> Px {
    let deep = fbm(u, v, [3, 3], 5, 221);
    let wu = u + 0.05 * deep;
    let (f1, f2, _) = cells(wu, v, [4, 4], 1.0, 223);
    let (g1, g2, _) = cells(u, v + 0.05 * deep, [9, 9], 1.0, 225);
    let crack = (1.0 - step(0.0, 0.035, f2 - f1)) * 0.85 + (1.0 - step(0.0, 0.030, g2 - g1)) * 0.35;
    let frost = step(0.52, 0.80, fbm(u, v, [9, 9], 4, 227));
    let c = mix3([0.46, 0.68, 0.82], [0.72, 0.87, 0.94], deep);
    px(deep - crack * 0.3, mix3(c, [0.93, 0.97, 0.99], (crack * 0.6 + frost * 0.5).min(0.9)), 0.07 + 0.35 * frost + 0.2 * crack)
}

fn lava(u: f32, v: f32) -> Px {
    let w = 0.05 * (fbm(u, v, [5, 5], 4, 231) - 0.5);
    let (f1, f2, id) = cells(u + w, v - w, [5, 5], 0.95, 233);
    let e = f2 - f1 + (fbm(u, v, [22, 22], 3, 235) - 0.5) * 0.10;
    let crust = step(0.05, 0.17, e);
    let heat = (1.0 - step(0.02, 0.24, e)).powf(1.3);
    let grit = fbm(u, v, [26, 26], 4, 237);
    let dark = mul3([0.17, 0.14, 0.135], 0.55 + 0.7 * grit + 0.2 * unit(id));
    let hot = mix3([0.90, 0.20, 0.02], [1.0, 0.80, 0.28], step(0.6, 1.0, heat));
    Px { glow: heat, ao: 1.0, ..px(crust * (0.7 + 0.2 * unit(id)) + grit * 0.25, mix3(dark, hot, heat), mix(0.45, 0.92, crust)) }
}

fn metal(u: f32, v: f32) -> Px {
    let line = fbm(u, v, [3, 260], 2, 241);
    let soft = fbm(u, v, [3, 3], 3, 243);
    let k = 0.76 + 0.07 * (line - 0.5) + 0.04 * (soft - 0.5);
    Px { metal: 1.0, ..px(line, [k; 3], 0.30 + 0.14 * line + 0.08 * (soft - 0.5)) }
}

fn diamond(u: f32, v: f32) -> Px {
    const N: f32 = 6.0;
    // Lozenges on a slant, turned the other way in every second cell.
    let (x, y) = (u * N, v * N);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x.fract() - 0.5, y.fract() - 0.5);
    let (a, b) = if (ix + iy).rem_euclid(2) == 0 { (fx + fy, fx - fy) } else { (fx - fy, fx + fy) };
    let bump = 1.0 - step(0.55, 1.0, ((a * 0.78 * 1.35).powi(2) + (b * 4.6).powi(2)).sqrt() * 1.42);
    let line = fbm(u, v, [120, 6], 2, 251);
    let worn = fbm(u, v, [6, 6], 4, 253);
    let k = 0.66 + 0.16 * bump + 0.06 * (line - 0.5) - 0.10 * (worn - 0.5);
    Px { metal: 1.0, ao: 1.0 - 0.18 * (bump * (1.0 - bump) * 4.0), ..px(bump + line * 0.03, [k; 3], 0.40 - 0.16 * bump + 0.18 * (worn - 0.5)) }
}

fn rust(u: f32, v: f32) -> Px {
    let n = fbm(u, v, [4, 4], 6, 261);
    let r = step(0.44, 0.56, n);
    let fine = fbm(u, v, [40, 40], 4, 263);
    let c = mix3([0.40, 0.17, 0.07], [0.66, 0.34, 0.14], step(0.3, 0.75, fine));
    let steel = mul3([0.47, 0.47, 0.48], 0.88 + 0.24 * fine);
    Px { metal: mix(0.95, 0.08, r), ..px(r * (0.4 + 0.6 * fine), mix3(steel, c, r), mix(0.40, 0.93, r)) }
}

fn foil(u: f32, v: f32) -> Px {
    // Flat facets at all angles.
    let w = 0.03 * fbm(u, v, [5, 5], 2, 271);
    let facet = |p: i32, s: u32| {
        let (f1, f2, id) = cells(u + w, v - w, [p, p], 1.0, s);
        (f1 * (unit(id) - 0.3) + (f2 - f1) * 0.5 * unit(id.rotate_left(7)), f2 - f1)
    };
    let (a, _) = facet(7, 273);
    let (b, _) = facet(15, 275);
    let k = 0.86;
    Px { metal: 1.0, ..px(a * 0.8 + b * 0.35, [k; 3], 0.16) }
}

fn fabric(u: f32, v: f32) -> Px {
    const N: f32 = 28.0;
    let (x, y) = (u * N, v * N);
    let over = (x.floor() as i32 + y.floor() as i32).rem_euclid(2) == 0;
    let (fx, fy) = (x.fract(), y.fract());
    let (across, along) = if over { (fy, fx) } else { (fx, fy) };
    let thread = (across * std::f32::consts::PI).sin();
    let arch = (along * std::f32::consts::PI).sin();
    let fuzz = fbm(u, v, [120, 120], 2, 281);
    let h = thread.powf(0.6) * (0.45 + 0.55 * arch);
    let k = 0.62 + 0.24 * h + 0.10 * (fuzz - 0.5);
    Px { ao: 0.55 + 0.45 * h, ..px(h + fuzz * 0.15, [k; 3], 0.94) }
}

fn carpet(u: f32, v: f32) -> Px {
    let (f1, _, id) = cells(u, v, [64, 64], 0.9, 291);
    let tuft = (1.0 - f1 * f1 * 1.6).max(0.0);
    let lean = fbm(u, v, [5, 5], 3, 293);
    let k = 0.44 + 0.34 * tuft + 0.10 * (unit(id) - 0.5) + 0.12 * (lean - 0.5);
    Px { ao: 0.5 + 0.5 * tuft, ..px(tuft + 0.4 * unit(id), [k; 3], 0.97) }
}

fn leather(u: f32, v: f32) -> Px {
    let w = 0.006 * (fbm(u, v, [30, 30], 2, 301) - 0.5);
    let (f1, f2, id) = cells(u + w, v + w, [44, 44], 0.95, 303);
    let skin = step(0.02, 0.22, f2 - f1);
    let soft = fbm(u, v, [4, 4], 4, 305);
    let c = mul3(mix3([0.27, 0.135, 0.075], [0.42, 0.225, 0.125], soft), mix(0.62, 1.0, skin) * (0.93 + 0.14 * unit(id)));
    Px { ao: mix(0.7, 1.0, skin), ..px(skin * (0.8 + 0.2 * unit(id)) + soft * 0.3, c, mix(0.72, 0.44, skin)) }
}

fn cardboard(u: f32, v: f32) -> Px {
    let rib = (u * 40.0 * TAU).sin() * 0.5 + 0.5;
    let fiber = fbm(u, v, [30, 120], 3, 311);
    let speck = step(0.80, 0.90, noise(u, v, [170, 90], 313));
    let c = mul3([0.70, 0.545, 0.38], 0.90 + 0.05 * rib + 0.16 * (fiber - 0.5) - 0.12 * speck);
    px(rib * 0.6 + fiber * 0.4, c, 0.92)
}

fn rubber(u: f32, v: f32) -> Px {
    const N: f32 = 8.0;
    let (fx, fy) = ((u * N).fract() - 0.5, (v * N).fract() - 0.5);
    let dot = 1.0 - step(0.24, 0.34, (fx * fx + fy * fy).sqrt());
    let fine = fbm(u, v, [90, 90], 2, 321);
    let k = 0.52 + 0.06 * dot + 0.05 * (fine - 0.5);
    Px { ao: 0.82 + 0.18 * dot, ..px(dot + fine * 0.06, [k; 3], 0.70) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tile has no seam: across its border it changes no more than inside.
    #[test]
    fn tiles_without_seam() {
        for s in STOCK {
            let n = 128usize;
            let m = s.draw(n as u32);
            assert_eq!(m.color.len(), n * n, "{}", s.id);
            let diff = |a: [u8; 4], b: [u8; 4]| (0..3).map(|k| (a[k] as f64 - b[k] as f64).abs()).sum::<f64>();
            let (mut seam, mut inside) = (0.0, 0.0);
            for i in 0..n {
                seam += diff(m.color[i * n], m.color[i * n + n - 1]) + diff(m.color[i], m.color[(n - 1) * n + i]);
                for k in [n / 4, n / 2, 3 * n / 4 - 3] {
                    inside += (diff(m.color[i * n + k], m.color[i * n + k - 1]) + diff(m.color[k * n + i], m.color[(k - 1) * n + i])) / 3.0;
                }
            }
            assert!(seam <= inside * 2.6 + n as f64 * 8.0, "{}: {seam} against {inside}", s.id);
        }
    }
}
