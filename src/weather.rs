//! Weather and shading modes of the 3D view.
//!
//! A weather is a sky, the light that goes with it, fog towards the horizon,
//! a vignette and something floating or falling in the air. Nothing is drawn
//! behind the scene. Day, dusk and night are the ones of Pentagon Builder by Deimox
//! (see `assets/LICENSE-pentagon-builder.txt`); the others follow their style.
//! With the weather off the view keeps the colors of the interface theme.

use crate::render::FxVtx;
use eframe::egui::Color32;
use glam::Vec3;

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn v(c: Color32) -> Vec3 {
    Vec3::new(c.r() as f32, c.g() as f32, c.b() as f32) / 255.0
}

/// What is in the air.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fall {
    Dust,
    Snow,
    Rain,
    Leaves,
    Petals,
}

pub struct Weather {
    pub id: &'static str,
    pub sky_top: Color32,
    pub sky_horizon: Color32,
    pub ground_horizon: Color32,
    pub ground: Color32,
    fog: Color32,
    /// Light from all around, from the sun and from the side opposite to it.
    ambient: Color32,
    pub sun: Color32,
    fill: Color32,
    /// How strong each of those three is.
    power: [f32; 3],
    vignette: Color32,
    vignette_k: f32,
    pub dust: Color32,
    dust_a: f32,
    pub fall: Fall,
    /// How close the fog is: 1 is the usual, smaller is thicker.
    clear: f32,
}

pub const WEATHERS: &[Weather] = &[
    Weather {
        id: "day",
        sky_top: c(0x7f9fd6),
        sky_horizon: c(0xf2d6c4),
        ground_horizon: c(0xd9c3bd),
        ground: c(0x5d5a73),
        fog: c(0xe8d3cc),
        ambient: c(0xc9c3e0),
        sun: c(0xfff0d9),
        fill: c(0xb9b4ff),
        power: [1.24, 0.46, 0.07],
        vignette: c(0x2a2140),
        vignette_k: 0.32,
        dust: c(0xfff5d9),
        dust_a: 0.55,
        fall: Fall::Dust,
        clear: 1.0,
    },
    Weather {
        id: "dusk",
        sky_top: c(0x6a6fb8),
        sky_horizon: c(0xffb98a),
        ground_horizon: c(0xe0a58f),
        ground: c(0x4a3f5e),
        fog: c(0xf0b79b),
        ambient: c(0xd6b5c8),
        sun: c(0xffd2a1),
        fill: c(0xa48cff),
        power: [1.08, 0.50, 0.14],
        vignette: c(0x3a1f3a),
        vignette_k: 0.32,
        dust: c(0xffd9a6),
        dust_a: 0.6,
        fall: Fall::Dust,
        clear: 1.0,
    },
    Weather {
        id: "night",
        sky_top: c(0x1d1633),
        sky_horizon: c(0x5b3f86),
        ground_horizon: c(0x4a3670),
        ground: c(0x150f24),
        fog: c(0x4f3a78),
        ambient: c(0x8f7ccc),
        sun: c(0xc9b8ff),
        fill: c(0x7fe0d0),
        power: [1.0, 0.34, 0.16],
        vignette: c(0x0c0818),
        vignette_k: 0.45,
        dust: c(0xb3ffeb),
        dust_a: 0.7,
        fall: Fall::Dust,
        clear: 1.0,
    },
    Weather {
        id: "dawn",
        sky_top: c(0x8aa0dc),
        sky_horizon: c(0xffc9c0),
        ground_horizon: c(0xe3bdbd),
        ground: c(0x5f5877),
        fog: c(0xf3cfc6),
        ambient: c(0xd5c6e4),
        sun: c(0xffe0c2),
        fill: c(0x9fc0ff),
        power: [1.18, 0.46, 0.10],
        vignette: c(0x2c2344),
        vignette_k: 0.30,
        dust: c(0xffeedd),
        dust_a: 0.5,
        fall: Fall::Dust,
        clear: 0.8,
    },
    Weather {
        id: "autumn",
        sky_top: c(0x7d93b8),
        sky_horizon: c(0xf6c98f),
        ground_horizon: c(0xcf9a6e),
        ground: c(0x5a3d3a),
        fog: c(0xebc39a),
        ambient: c(0xdcc4b8),
        sun: c(0xffd9a0),
        fill: c(0xa9a0e0),
        power: [1.16, 0.50, 0.08],
        vignette: c(0x3a2018),
        vignette_k: 0.32,
        dust: c(0xe8743b),
        dust_a: 0.95,
        fall: Fall::Leaves,
        clear: 1.0,
    },
    Weather {
        id: "snow",
        sky_top: c(0x9fb6d6),
        sky_horizon: c(0xe9eef6),
        ground_horizon: c(0xd6dfec),
        ground: c(0x8f9bb8),
        fog: c(0xdfe7f2),
        ambient: c(0xcfdaf0),
        sun: c(0xfff4e6),
        fill: c(0xb4c8ff),
        power: [1.26, 0.36, 0.08],
        vignette: c(0x2a3550),
        vignette_k: 0.26,
        dust: c(0xffffff),
        dust_a: 0.9,
        fall: Fall::Snow,
        clear: 0.62,
    },
    Weather {
        id: "rain",
        sky_top: c(0x4d5a78),
        sky_horizon: c(0x97a3b8),
        ground_horizon: c(0x7f8aa0),
        ground: c(0x3a4058),
        fog: c(0x8c98ae),
        ambient: c(0xb4bfd6),
        sun: c(0xd6deea),
        fill: c(0x8fa4d8),
        power: [1.06, 0.22, 0.10],
        vignette: c(0x141a2c),
        vignette_k: 0.42,
        dust: c(0xc6d6f0),
        dust_a: 0.5,
        fall: Fall::Rain,
        clear: 0.6,
    },
    Weather {
        id: "fog",
        sky_top: c(0xa9b5bb),
        sky_horizon: c(0xdde0dc),
        ground_horizon: c(0xccd1cc),
        ground: c(0x6d7a78),
        fog: c(0xd8dcd8),
        ambient: c(0xd2d8d6),
        sun: c(0xfff6e2),
        fill: c(0xb8ccd0),
        power: [1.20, 0.24, 0.06],
        vignette: c(0x2a3434),
        vignette_k: 0.30,
        dust: c(0xffffff),
        dust_a: 0.35,
        fall: Fall::Dust,
        clear: 0.34,
    },
    Weather {
        id: "desert",
        sky_top: c(0x5f9ed0),
        sky_horizon: c(0xf8dca4),
        ground_horizon: c(0xe6bd84),
        ground: c(0x8a5a44),
        fog: c(0xf1d2a0),
        ambient: c(0xe6d2c0),
        sun: c(0xffe6b0),
        fill: c(0xc0a8e0),
        power: [1.16, 0.56, 0.06],
        vignette: c(0x40241a),
        vignette_k: 0.30,
        dust: c(0xffe2a8),
        dust_a: 0.6,
        fall: Fall::Dust,
        clear: 0.9,
    },
    Weather {
        id: "sea",
        sky_top: c(0x3f8fd8),
        sky_horizon: c(0xc9f0ee),
        ground_horizon: c(0x7fd0d4),
        ground: c(0x1f6f94),
        fog: c(0xbfe8ea),
        ambient: c(0xc4dcec),
        sun: c(0xfff3d0),
        fill: c(0x8fe0e8),
        power: [1.24, 0.50, 0.08],
        vignette: c(0x0e2c48),
        vignette_k: 0.30,
        dust: c(0xffffff),
        dust_a: 0.4,
        fall: Fall::Dust,
        clear: 1.0,
    },
    Weather {
        id: "cherry",
        sky_top: c(0x93b4ea),
        sky_horizon: c(0xffdfe6),
        ground_horizon: c(0xecc0cf),
        ground: c(0x6a5a7c),
        fog: c(0xf8d8e0),
        ambient: c(0xdccbe8),
        sun: c(0xfff0e4),
        fill: c(0xffb8d8),
        power: [1.22, 0.42, 0.08],
        vignette: c(0x382040),
        vignette_k: 0.30,
        dust: c(0xffb3cc),
        dust_a: 0.95,
        fall: Fall::Petals,
        clear: 0.9,
    },
    Weather {
        id: "nebula",
        sky_top: c(0x1b1640),
        sky_horizon: c(0x5b3f86),
        ground_horizon: c(0x2e4a88),
        ground: c(0x120d2a),
        fog: c(0x3c3478),
        ambient: c(0x9a8ae0),
        sun: c(0xd8c4ff),
        fill: c(0x62d8e0),
        power: [1.02, 0.36, 0.18],
        vignette: c(0x08061a),
        vignette_k: 0.46,
        dust: c(0x8fe8ff),
        dust_a: 0.8,
        fall: Fall::Dust,
        clear: 1.0,
    },
];

pub fn index_of(id: &str) -> usize {
    WEATHERS.iter().position(|w| w.id == id).unwrap_or(0)
}

impl Weather {
    pub fn name(&self) -> &'static str {
        match self.id {
            "day" => tr!("Day", "Dia"),
            "dusk" => tr!("Dusk", "Entardecer"),
            "dawn" => tr!("Dawn", "Amanhecer"),
            "autumn" => tr!("Autumn", "Outono"),
            "snow" => tr!("Snow", "Neve"),
            "rain" => tr!("Rain", "Chuva"),
            "fog" => tr!("Fog", "Neblina"),
            "desert" => tr!("Desert", "Deserto"),
            "sea" => tr!("Tropical", "Tropical"),
            "cherry" => tr!("Petals", "Pétalas"),
            "nebula" => tr!("Nebula", "Nebulosa"),
            _ => tr!("Haunted night", "Noite assombrada"),
        }
    }

    pub fn icon(&self) -> crate::icons::Icon {
        use crate::icons::Icon;
        match self.id {
            "dusk" | "dawn" => Icon::Dusk,
            "night" => Icon::Moon,
            "autumn" => Icon::Leaf,
            "snow" => Icon::Snow,
            "rain" => Icon::Rain,
            "fog" => Icon::Fog,
            "desert" => Icon::Cactus,
            "sea" => Icon::Wave,
            "cherry" => Icon::Flower,
            "nebula" => Icon::Planet,
            _ => Icon::Sun,
        }
    }
}

/// How the parts are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shade {
    Normal,
    /// Light in flat bands, with an ink line around everything.
    Cel,
    /// No light at all: just the colors.
    Flat,
    /// See-through parts.
    XRay,
}

impl Shade {
    pub const ALL: [Shade; 4] = [Shade::Normal, Shade::Cel, Shade::Flat, Shade::XRay];

    pub fn id(self) -> &'static str {
        match self {
            Shade::Normal => "normal",
            Shade::Cel => "cel",
            Shade::Flat => "flat",
            Shade::XRay => "xray",
        }
    }

    pub fn from_id(id: &str) -> Shade {
        Shade::ALL.into_iter().find(|s| s.id() == id).unwrap_or(Shade::Normal)
    }

    pub fn name(self) -> &'static str {
        match self {
            Shade::Normal => tr!("Normal", "Normal"),
            Shade::Cel => tr!("Cel shading", "Cel shading"),
            Shade::Flat => tr!("Flat", "Chapado"),
            Shade::XRay => tr!("X-ray", "Raio-X"),
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Shade::Normal => tr!("Sun, sky and shadows", "Sol, céu e sombras"),
            Shade::Cel => tr!("Cartoon look: light in bands and an ink outline", "Visual de desenho: luz em faixas e contorno"),
            Shade::Flat => tr!("Only the colors, with no light", "Só as cores, sem luz"),
            Shade::XRay => tr!("See through the parts", "Ver através das peças"),
        }
    }

    /// Modes meant for reading shapes: nothing hazy in front of them.
    fn plain(self) -> bool {
        matches!(self, Shade::Flat | Shade::XRay)
    }
}

/// Everything the renderer needs to know about the air and the light.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// Top, horizon, horizon of the ground, ground.
    pub sky: [Vec3; 4],
    /// How much of the weather's sky covers the theme's background (0 to 1).
    pub sky_a: f32,
    pub ambient: Vec3,
    pub sun: Vec3,
    pub fill: Vec3,
    pub fog: Vec3,
    pub vignette: Vec3,
    pub vignette_k: f32,
    pub saturation: f32,
    pub contrast: f32,
    dust: Vec3,
    dust_a: f32,
    clear: f32,
    /// Fog, vignette and dust: 0 where they would get in the way.
    pub haze: f32,
}

impl Look {
    fn lerp(&self, o: &Look, k: f32) -> Look {
        let f = |a: f32, b: f32| a + (b - a) * k;
        let mut sky = self.sky;
        for i in 0..4 {
            sky[i] = self.sky[i].lerp(o.sky[i], k);
        }
        Look {
            sky,
            sky_a: f(self.sky_a, o.sky_a),
            ambient: self.ambient.lerp(o.ambient, k),
            sun: self.sun.lerp(o.sun, k),
            fill: self.fill.lerp(o.fill, k),
            fog: self.fog.lerp(o.fog, k),
            vignette: self.vignette.lerp(o.vignette, k),
            vignette_k: f(self.vignette_k, o.vignette_k),
            saturation: f(self.saturation, o.saturation),
            contrast: f(self.contrast, o.contrast),
            dust: self.dust.lerp(o.dust, k),
            dust_a: f(self.dust_a, o.dust_a),
            clear: f(self.clear, o.clear),
            haze: f(self.haze, o.haze),
        }
    }
}

fn look_of(w: &Weather, on: bool, shade: Shade) -> Look {
    let base = Look {
        sky: [v(w.sky_top), v(w.sky_horizon), v(w.ground_horizon), v(w.ground)],
        sky_a: 1.0,
        ambient: v(w.ambient) * w.power[0],
        sun: v(w.sun) * w.power[1],
        fill: v(w.fill) * w.power[2],
        fog: v(w.fog),
        vignette: v(w.vignette),
        vignette_k: w.vignette_k,
        saturation: 1.08,
        contrast: 1.03,
        dust: v(w.dust),
        dust_a: w.dust_a,
        clear: w.clear,
        haze: if shade.plain() { 0.0 } else { 1.0 },
    };
    if on {
        return base;
    }
    // Off: the neutral light of the editor over the theme's own background.
    Look {
        sky_a: 0.0,
        ambient: Vec3::new(0.95, 0.98, 1.04),
        sun: Vec3::new(1.05, 1.0, 0.92) * 0.36,
        fill: Vec3::ZERO,
        saturation: 1.0,
        contrast: 1.0,
        haze: 0.0,
        ..base
    }
}

const FADE: f64 = 0.9;
const MOTE_LIFE: f32 = 9.0;

impl Fall {
    /// How many there are at once.
    fn count(self) -> usize {
        match self {
            Fall::Dust => 70,
            Fall::Snow => 340,
            Fall::Rain => 420,
            Fall::Leaves => 54,
            Fall::Petals => 90,
        }
    }
}

struct Mote {
    pos: Vec3,
    vel: Vec3,
    age: f32,
    phase: f32,
}

/// The weather being shown, including the fade from the previous one.
pub struct Air {
    from: Look,
    to: Look,
    t0: f64,
    key: (usize, bool, Shade),
    /// The weather before this one, while it fades out.
    old: usize,
    fall: Fall,
    motes: Vec<Mote>,
    rng: crate::presets::Rng,
    /// Distance to what is being looked at, smoothed.
    dist: f32,
    last: f64,
}

impl Air {
    pub fn new(weather: &str, on: bool, shade: Shade) -> Air {
        let key = (index_of(weather), on, shade);
        let look = look_of(&WEATHERS[key.0], on, shade);
        Air { from: look, to: look, t0: f64::NEG_INFINITY, key, old: key.0, fall: WEATHERS[key.0].fall, motes: Vec::new(), rng: crate::presets::Rng::new(77), dist: 40.0, last: 0.0 }
    }

    /// Moves on to the current settings, fading. Returns the look for this
    /// frame and whether it is still changing.
    pub fn update(&mut self, weather: &str, on: bool, shade: Shade, now: f64) -> (Look, bool) {
        let key = (index_of(weather), on, shade);
        if key != self.key {
            self.from = self.at(now);
            // Turning it off keeps the colors of the sky that is leaving.
            let w = if on { key.0 } else { self.key.0 };
            self.old = self.key.0;
            self.to = look_of(&WEATHERS[w], on, shade);
            self.key = key;
            self.t0 = now;
        }
        (self.at(now), now - self.t0 < FADE)
    }

    fn at(&self, now: f64) -> Look {
        let k = ((now - self.t0) / FADE).clamp(0.0, 1.0) as f32;
        self.from.lerp(&self.to, k * k * (3.0 - 2.0 * k))
    }

    /// Where the fog starts and where it closes, in studs: well past what is
    /// being looked at, so nothing close is ever washed out.
    pub fn fog_range(&self, look: &Look) -> (f32, f32) {
        let far = (1.0 + (1.0 - look.haze) * 12.0) * look.clear;
        // Even the thickest one leaves what is being worked on in the clear.
        (((self.dist * 1.6 + 36.0) * far).max(self.dist * 1.05), ((self.dist * 7.0 + 215.0) * far).max(self.dist * 2.6))
    }

    /// Moves what floats or falls around the point being looked at and draws
    /// it. `right` and `up` are the camera's. Returns how soon it needs
    /// another frame, in milliseconds.
    pub fn dust(&mut self, look: &Look, show: bool, eye: Vec3, fwd: Vec3, dist: f32, right: Vec3, up: Vec3, now: f64, out: &mut Vec<FxVtx>) -> Option<u64> {
        let dt = (now - self.last).clamp(0.0, 0.1) as f32;
        self.last = now;
        self.dist += (dist - self.dist) * (dt * 5.0).min(1.0);
        // One kind leaves before the next one comes.
        let k = ((now - self.t0) / FADE).clamp(0.0, 1.0) as f32;
        let to = WEATHERS[self.key.0].fall;
        let turn = if self.fall != to || WEATHERS[self.old].fall != to { (2.0 * k - 1.0).abs() } else { 1.0 };
        if self.fall != to && k >= 0.5 {
            self.fall = to;
            self.motes.clear();
        }
        let a = look.dust_a * look.haze * turn;
        if !show || look.dust_a * look.haze <= 0.0 {
            self.motes.clear();
            return None;
        }
        let fall = self.fall;
        let r = (self.dist * 0.9).clamp(20.0, 200.0);
        let center = eye + fwd * self.dist.min(r) + Vec3::Y * 4.0;
        // What falls comes from above and is gone at the ground.
        let falls = fall != Fall::Dust;
        let (tall, scale) = (if falls { r * 0.75 } else { r * 0.35 }, (self.dist / 40.0).clamp(0.5, 5.0));
        let first = self.motes.is_empty();
        while self.motes.len() < fall.count() {
            self.motes.push(Mote { pos: Vec3::ZERO, vel: Vec3::ZERO, age: f32::INFINITY, phase: 0.0 });
        }
        let rng = &mut self.rng;
        let size = (self.dist * 0.0042).clamp(0.10, 0.85);
        let t = now as f32;
        let tint = |k: f32| {
            let c = (look.dust * 255.0 * k).min(Vec3::splat(255.0)).to_array();
            [c[0] as u8, c[1] as u8, c[2] as u8]
        };
        for m in &mut self.motes {
            m.age += dt;
            let strayed = (m.pos - center).abs().cmpgt(Vec3::new(r, tall * 1.7, r) * 1.4).any();
            if m.age >= MOTE_LIFE || strayed || (falls && m.pos.y < 0.0 && m.age > 0.0) {
                let y = if falls && !first && !strayed { tall * (0.6 + 0.4 * rng.next()) } else { rng.signed() * tall };
                m.pos = center + Vec3::new(rng.signed() * r, y, rng.signed() * r);
                m.vel = match fall {
                    Fall::Dust => Vec3::new(rng.signed() + 0.3, rng.signed() * 0.6 + 0.6, rng.signed()) * (0.2 + 0.6 * rng.next()),
                    Fall::Snow => Vec3::new(0.7 + 0.5 * rng.signed(), -2.2 - 1.6 * rng.next(), 0.4 * rng.signed()) * scale.sqrt(),
                    Fall::Rain => Vec3::new(3.0, -34.0 - 10.0 * rng.next(), 1.0) * scale,
                    Fall::Leaves | Fall::Petals => Vec3::new(1.5 + 0.8 * rng.signed(), -1.5 - 1.1 * rng.next(), 0.7 * rng.signed()) * scale.sqrt(),
                };
                // The first ones are already in the middle of their lives.
                m.age = if first { MOTE_LIFE * rng.next() } else if strayed { MOTE_LIFE * 0.15 * rng.next() } else { 0.0 };
                m.phase = rng.next() * std::f32::consts::TAU;
            }
            let sway = Vec3::new((t * 0.5 + m.phase).sin(), (t * 0.37 + m.phase * 2.0).sin() * 0.5, (t * 0.43 + m.phase * 3.0).cos());
            m.pos += (m.vel + sway * if fall == Fall::Rain { 0.0 } else if falls { 0.9 } else { 0.45 }) * dt;
            let k = m.age / MOTE_LIFE;
            let ends = if falls { 0.06 } else { 0.25 };
            let alpha = (k / ends).min((1.0 - k) / ends).clamp(0.0, 1.0);
            // Nothing right in front of the lens.
            let near = (((m.pos - eye).dot(fwd) - 3.0) / 6.0).clamp(0.0, 1.0);
            let a = a * alpha * near;
            if a <= 0.004 {
                continue;
            }
            match fall {
                Fall::Dust | Fall::Snow => {
                    let s = size * (0.55 + 0.45 * alpha) * if fall == Fall::Snow { 0.75 + 0.5 * (m.phase * 7.0).sin().abs() } else { 1.0 };
                    let [cr, cg, cb] = tint(1.0);
                    push_glow(out, m.pos, right * s, up * s, [cr, cg, cb, (a * 255.0) as u8]);
                }
                Fall::Rain => {
                    // A streak along the way it falls, always turned to the camera.
                    let d = m.vel.normalize_or_zero();
                    let side = d.cross(m.pos - eye).normalize_or_zero();
                    let [cr, cg, cb] = tint(1.0);
                    push_glow(out, m.pos, side * size * 0.16, d * size * 7.5, [cr, cg, cb, (a * 255.0) as u8]);
                }
                Fall::Leaves | Fall::Petals => {
                    let s = size * if fall == Fall::Leaves { 2.6 } else { 1.7 };
                    // It tumbles as it comes down.
                    let (sa, ca) = (t * 1.4 + m.phase * 3.0).sin_cos();
                    let (sb, cb) = (t * 0.9 + m.phase * 5.0).sin_cos();
                    let u = Vec3::new(ca, sa * 0.6, sb).normalize_or_zero() * s;
                    let w = Vec3::new(-sa * cb, ca * 0.5, cb).normalize_or_zero() * s * 0.45;
                    let shades = if fall == Fall::Leaves { [1.0, 1.25, 0.72] } else { [1.0, 1.08, 0.94] };
                    let c = tint(shades[(m.phase * 10.0) as usize % 3]);
                    let dark = c.map(|x| (x as f32 * 0.82) as u8);
                    let solid = |p: Vec3, c: [u8; 3]| FxVtx { pos: p.to_array(), uv: [0.0; 2], color: [c[0], c[1], c[2], (a * 255.0) as u8] };
                    let (p, q) = (m.pos - u, m.pos + u);
                    out.extend([solid(p, c), solid(q, c), solid(m.pos + w, c), solid(p, dark), solid(q, dark), solid(m.pos - w, dark)]);
                }
            }
        }
        Some(if falls { 16 } else { 33 })
    }
}

/// A soft round dot facing the camera.
fn push_glow(out: &mut Vec<FxVtx>, p: Vec3, r: Vec3, u: Vec3, color: [u8; 4]) {
    let vtx = |x: f32, y: f32| FxVtx { pos: (p + r * x + u * y).to_array(), uv: [x, y], color };
    let (a, b, c, d) = (vtx(-1.0, -1.0), vtx(1.0, -1.0), vtx(1.0, 1.0), vtx(-1.0, 1.0));
    out.extend([a, b, c, a, c, d]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_fades_and_settles() {
        let mut a = Air::new("day", true, Shade::Normal);
        let (day, moving) = a.update("day", true, Shade::Normal, 1.0);
        assert!(!moving && day.sky_a == 1.0);
        let (first, moving) = a.update("night", true, Shade::Normal, 2.0);
        assert!(moving && (first.sky[0] - day.sky[0]).length() < 1e-4, "starts from the old sky");
        let (end, moving) = a.update("night", true, Shade::Normal, 4.0);
        assert!(!moving && end == look_of(&WEATHERS[index_of("night")], true, Shade::Normal));
        a.update("night", false, Shade::Normal, 5.0);
        let (off, _) = a.update("night", false, Shade::Normal, 9.0);
        assert!(off.sky_a == 0.0 && off.haze == 0.0);
        assert!((off.sun - Vec3::new(1.05, 1.0, 0.92) * 0.36).length() < 1e-5, "the plain editor light");
    }

    #[test]
    fn nothing_hazy_in_the_plain_modes() {
        for s in [Shade::Flat, Shade::XRay] {
            assert_eq!(look_of(&WEATHERS[0], true, s).haze, 0.0);
        }
        for s in Shade::ALL {
            assert_eq!(Shade::from_id(s.id()), s);
        }
    }

    #[test]
    fn every_weather_has_its_own_id_and_name() {
        for (i, w) in WEATHERS.iter().enumerate() {
            assert_eq!(index_of(w.id), i);
            assert!(WEATHERS[..i].iter().all(|o| o.name() != w.name()), "{} has the name of another", w.id);
        }
    }

    #[test]
    fn what_falls_stays_above_the_ground() {
        for id in ["snow", "rain", "autumn", "cherry"] {
            let mut a = Air::new(id, true, Shade::Normal);
            let mut out = Vec::new();
            for i in 0..900 {
                out.clear();
                let now = 1.0 + i as f64 / 60.0;
                let (look, _) = a.update(id, true, Shade::Normal, now);
                a.dust(&look, true, Vec3::new(0.0, 12.0, 0.0), Vec3::NEG_Z, 40.0, Vec3::X, Vec3::Y, now, &mut out);
            }
            assert!(!out.is_empty(), "{id}");
            assert!(out.iter().all(|p| p.pos[1] > -3.0), "{id} goes through the ground");
        }
    }

    #[test]
    fn dust_stays_around_the_view() {
        let mut a = Air::new("night", true, Shade::Normal);
        let mut out = Vec::new();
        for i in 0..600 {
            out.clear();
            let now = 1.0 + i as f64 / 60.0;
            let (look, _) = a.update("night", true, Shade::Normal, now);
            a.dust(&look, true, Vec3::new(i as f32, 10.0, 0.0), Vec3::NEG_Z, 40.0, Vec3::X, Vec3::Y, now, &mut out);
        }
        assert!(out.len() > Fall::Dust.count() * 4);
        assert!(out.iter().all(|p| (p.pos[0] - 599.0).abs() < 80.0));
    }
}
