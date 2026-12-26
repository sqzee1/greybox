//! Little animations that answer what the user does: a piece drops in and
//! settles, a ring and some dust spread where it lands, a removed one shrinks
//! away, and whatever is moved, turned or stretched glides from one grid step
//! to the next. They are drawn over the real scene and never change it.
//!
//! Timings and curves come from Pentagon Builder by Deimox.

use crate::render::FxVtx;
use crate::scene::{Id, Part};
use eframe::egui::Color32;
use glam::{Affine3A, Mat3, Quat, Vec3};
use std::collections::HashMap;
use std::f32::consts::TAU;

/// Studs in a meter: the effects were designed in meters.
const M: f32 = 1.0 / crate::audio::METERS;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Falls a little and settles with a short bounce.
    Drop,
    /// One of many: grows into place while falling.
    Cascade,
    /// Grows in place.
    Pop,
    /// A small squash, for something that was already there.
    Settle,
}

impl Kind {
    fn length(self) -> f64 {
        match self {
            Kind::Drop => 0.2,
            Kind::Cascade => 0.22,
            Kind::Pop => 0.26,
            Kind::Settle => 0.2,
        }
    }
}

#[derive(Clone, Copy)]
struct Anim {
    t0: f64,
    /// How much slower than usual it plays.
    slow: f32,
    kind: Kind,
    /// Point that stays put, and the direction the piece grows in.
    base: Vec3,
    up: Vec3,
}

/// Where a part is, how it is turned and how large it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
    pub size: Vec3,
}

impl Pose {
    pub fn of(p: &Part) -> Pose {
        Pose { pos: p.pos, rot: p.rot, size: p.size }
    }

    /// Takes something that is in this pose to where `at` is.
    fn to(&self, at: &Pose) -> Affine3A {
        let grow = Affine3A::from_scale(at.size / self.size.max(Vec3::splat(1e-4)));
        Affine3A::from_rotation_translation(at.rot, at.pos) * grow * Affine3A::from_rotation_translation(self.rot, self.pos).inverse()
    }

    /// Comes closer to `to`; the farther it is, the faster it goes. Returns
    /// true when it arrives.
    fn chase(&mut self, to: &Pose, dt: f32, tau: f32) -> bool {
        // Turning and stretching count as the distance the corners travel.
        let far = self.pos.distance(to.pos).max(self.size.distance(to.size)).max(self.rot.angle_between(to.rot) * to.size.max_element() * 0.5);
        if far < 0.004 {
            *self = *to;
            return true;
        }
        let k = 1.0 - (-dt / (tau / (1.0 + far / 12.0))).exp();
        self.pos = self.pos.lerp(to.pos, k);
        self.size = self.size.lerp(to.size, k);
        self.rot = self.rot.slerp(to.rot, k).normalize();
        false
    }
}

struct Glide {
    at: Pose,
    xf: Affine3A,
    tau: f32,
    /// Kept while the gesture that moves it goes on, even when it stands still.
    held: bool,
    still: bool,
}

/// A removed piece on its way out.
struct Ghost {
    t0: f64,
    slow: f32,
    parts: Vec<Part>,
    center: Vec3,
}

struct Ring {
    t0: f64,
    center: Vec3,
    up: Vec3,
    radius: f32,
}

struct Bit {
    t0: f64,
    pos: Vec3,
    vel: Vec3,
    size: f32,
}

pub struct Fx {
    anims: HashMap<Id, Anim>,
    glides: HashMap<Id, Glide>,
    /// The pieces about to be placed, as they are shown.
    pre: Vec<(Pose, Affine3A)>,
    /// Length of the animations: 1 is the usual, 2 is twice as slow.
    pub slow: f32,
    ghosts: Vec<Ghost>,
    rings: Vec<Ring>,
    bits: Vec<Bit>,
    rng: crate::presets::Rng,
    pub on: bool,
    /// A piece has just started to move: it has to leave the static batch.
    pub started: bool,
}

const GHOST: f32 = 0.14;
const RING: f32 = 0.38;
const BIT: f32 = 0.45;

fn back_out(t: f32) -> f32 {
    let u = t - 1.0;
    1.0 + 2.70158 * u * u * u + 1.70158 * u * u
}

fn back_in(t: f32) -> f32 {
    2.70158 * t * t * t - 1.70158 * t * t
}

/// Scales by `side` around the axis and by `along` in its direction.
fn squash(up: Vec3, side: f32, along: f32) -> Mat3 {
    let k = along - side;
    Mat3::from_cols(Vec3::X * side + up * (k * up.x), Vec3::Y * side + up * (k * up.y), Vec3::Z * side + up * (k * up.z))
}

impl Anim {
    fn at(&self, now: f64) -> Affine3A {
        let s = (now - self.t0) as f32 / self.slow;
        let t = (s / self.kind.length() as f32).clamp(0.0, 1.0);
        let (side, along, lift) = match self.kind {
            Kind::Drop => {
                let e = back_out(t);
                let fall = (s / 0.16).clamp(0.0, 1.0);
                (0.92 + 0.08 * e, 0.6 + 0.4 * e, 0.35 * M * (1.0 - fall * fall))
            }
            Kind::Cascade if s < 0.0 => (0.001, 0.001, 0.0),
            Kind::Cascade => {
                let e = back_out(t);
                (0.7 + 0.3 * e, 0.4 + 0.6 * e, 0.6 * M * (1.0 - (t * 1.6).min(1.0)))
            }
            Kind::Pop => {
                let e = 0.05 + 0.95 * back_out(t);
                (e, e, 0.0)
            }
            Kind::Settle => {
                let k = if s < 0.06 { (s / 0.06).max(0.0) } else { 1.0 - back_out(((s - 0.06) / 0.14).min(1.0)) };
                (1.0 + 0.03 * k, 1.0 - 0.03 * k, 0.0)
            }
        };
        let m = squash(self.up, side, along);
        Affine3A::from_mat3_translation(m, self.base - m * self.base + self.up * lift)
    }
}

fn bounds(parts: &[(Id, Part)]) -> Option<(Vec3, Vec3)> {
    parts.iter().map(|(_, p)| p.aabb()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

impl Fx {
    pub fn new(on: bool) -> Fx {
        Fx { anims: HashMap::new(), glides: HashMap::new(), pre: Vec::new(), slow: 1.0, ghosts: Vec::new(), rings: Vec::new(), bits: Vec::new(), rng: crate::presets::Rng::new(4242), on, started: false }
    }

    /// The face of the box `lo..hi` a piece growing towards `up` stands on:
    /// its center and how far it spreads.
    fn foot(lo: Vec3, hi: Vec3, up: Vec3) -> (Vec3, Vec3) {
        let (c, h) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        (c - up * h.dot(up.abs()), h - h * up.abs())
    }

    pub fn clear(&mut self) {
        self.anims.clear();
        self.glides.clear();
        self.pre.clear();
        self.ghosts.clear();
        self.rings.clear();
        self.bits.clear();
    }

    fn animate(&mut self, id: Id, a: Anim) {
        self.anims.insert(id, Anim { slow: self.slow, ..a });
        self.started = true;
    }

    /// The part was in this pose and will be drawn going from it to wherever
    /// it is now. One that is already on its way just goes on.
    pub fn glide(&mut self, id: Id, from: Pose, held: bool) {
        if !self.on {
            return;
        }
        let tau = if held { 0.035 } else { 0.07 };
        if let Some(g) = self.glides.get_mut(&id) {
            g.held |= held;
            g.tau = tau;
            return;
        }
        self.glides.insert(id, Glide { at: from, xf: Affine3A::IDENTITY, tau, held, still: false });
        self.started = true;
    }

    /// The gesture ended: what it moved comes to rest.
    pub fn let_go(&mut self) {
        self.glides.values_mut().for_each(|g| g.held = false);
    }

    /// Moves everything that glides a little closer to where it belongs.
    /// Returns true when some part has just come to rest.
    pub fn follow(&mut self, dt: f32, pose: impl Fn(Id) -> Option<Pose>) -> bool {
        let n = self.glides.len();
        let slow = self.slow;
        self.glides.retain(|id, g| {
            let Some(to) = pose(*id) else { return false };
            g.still = g.at.chase(&to, dt, g.tau * slow);
            g.xf = to.to(&g.at);
            g.held || !g.still
        });
        self.glides.len() < n
    }

    /// The same for the pieces about to be placed. Returns true while they move.
    pub fn follow_preview(&mut self, to: &[Pose], dt: f32) -> bool {
        if !self.on {
            self.pre.clear();
            return false;
        }
        let tau = 0.024 * self.slow;
        self.pre.truncate(to.len());
        let mut busy = false;
        for (i, p) in to.iter().enumerate() {
            if i >= self.pre.len() {
                self.pre.push((*p, Affine3A::IDENTITY));
                continue;
            }
            let (at, xf) = &mut self.pre[i];
            // Jumping to another wall is not a move to follow.
            if at.rot.angle_between(p.rot) > 0.9 || at.pos.distance(p.pos) > 60.0 {
                *at = *p;
            }
            busy |= !at.chase(p, dt, tau);
            *xf = p.to(at);
        }
        busy
    }

    /// Only the way a part is still going, without the other animations.
    pub fn gliding(&self, id: Id) -> Option<Affine3A> {
        self.glides.get(&id).map(|g| g.xf)
    }

    pub fn preview_xf(&self, i: usize) -> Option<Affine3A> {
        self.pre.get(i).map(|p| p.1)
    }

    /// A new piece landed. `up` is the direction it came from: away from the
    /// surface it was drawn on.
    pub fn placed(&mut self, parts: &[(Id, Part)], up: Vec3, now: f64) {
        let Some((lo, hi)) = bounds(parts).filter(|_| self.on) else { return };
        let (foot, spread) = Fx::foot(lo, hi, up);
        if parts.len() == 1 || parts.len() > 160 {
            for (id, _) in parts {
                self.animate(*id, Anim { t0: now, slow: 1.0, kind: Kind::Drop, base: foot, up });
            }
            self.land(foot, spread, up, now + 0.16 * self.slow as f64);
        } else {
            // A room, stairs or a preset puts itself together piece by piece.
            let step = (0.32 / parts.len() as f64).min(0.045) * self.slow as f64;
            for (i, (id, p)) in parts.iter().enumerate() {
                let (lo, hi) = p.aabb();
                let (base, _) = Fx::foot(lo, hi, up);
                self.animate(*id, Anim { t0: now + i as f64 * step, slow: 1.0, kind: Kind::Cascade, base, up });
            }
            self.land(foot, spread, up, now + parts.len() as f64 * step * 0.6 + 0.14);
        }
    }

    /// Copies: they grow in place.
    pub fn popped(&mut self, parts: &[(Id, Part)], now: f64) {
        let Some((lo, hi)) = bounds(parts).filter(|_| self.on) else { return };
        let (foot, spread) = Fx::foot(lo, hi, Vec3::Y);
        for (id, _) in parts {
            self.animate(*id, Anim { t0: now, slow: 1.0, kind: Kind::Pop, base: foot, up: Vec3::Y });
        }
        self.ring(foot, spread, Vec3::Y, now);
    }

    /// Something that was already there changed or was let go of.
    pub fn settled(&mut self, parts: &[(Id, Part)], now: f64) {
        let Some((lo, hi)) = bounds(parts).filter(|_| self.on) else { return };
        let (base, _) = Fx::foot(lo, hi, Vec3::Y);
        for (id, _) in parts {
            self.animate(*id, Anim { t0: now, slow: 1.0, kind: Kind::Settle, base, up: Vec3::Y });
        }
    }

    /// Pieces that are already gone from the scene shrink away.
    pub fn removed(&mut self, parts: Vec<Part>, now: f64) {
        if !self.on || parts.is_empty() || parts.len() > 2000 {
            return;
        }
        let (lo, hi) = parts.iter().map(Part::aabb).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap();
        self.ghosts.push(Ghost { t0: now, slow: self.slow, parts, center: (lo + hi) * 0.5 });
    }

    /// Ring and dust of an opening being cut.
    pub fn cut(&mut self, p: &Part, now: f64) {
        if !self.on {
            return;
        }
        let (lo, hi) = p.aabb();
        let (foot, spread) = Fx::foot(lo, hi, Vec3::Y);
        self.puff(foot, spread, Vec3::Y, 1.0, now);
    }

    fn ring(&mut self, foot: Vec3, spread: Vec3, up: Vec3, now: f64) {
        let radius = spread.max_element() * 1.2 + 0.4 * M;
        self.rings.push(Ring { t0: now, center: foot + up * 0.06, up, radius });
    }

    fn land(&mut self, foot: Vec3, spread: Vec3, up: Vec3, now: f64) {
        self.ring(foot, spread, up, now);
        self.puff(foot, spread, up, 1.0, now);
    }

    /// A handful of little cubes hopping off the ground.
    fn puff(&mut self, foot: Vec3, spread: Vec3, up: Vec3, k: f32, now: f64) {
        // Big pieces throw bigger bits, or they would not be seen from afar.
        let scale = k * (spread.max_element() / (2.0 * M)).clamp(1.0, 3.5);
        let r = &mut self.rng;
        for _ in 0..14 {
            // Around the edge, where the piece does not hide them.
            let mut at = Vec3::new(r.signed(), r.signed(), r.signed());
            let big = if r.next() < 0.5 { spread.x.max(spread.y) } else { spread.z };
            if spread.x >= spread.y && big == spread.z {
                at.z = at.z.signum();
            } else {
                at.x = at.x.signum();
            }
            let pos = foot + at * spread.max(Vec3::splat(0.2 * M) * (Vec3::ONE - up.abs())) + up * 0.1;
            let out = at * (Vec3::ONE - up.abs());
            let dir = (up + out * 0.7 + Vec3::new(r.signed(), r.signed(), r.signed()) * 0.35).normalize_or(up);
            self.bits.push(Bit { t0: now, pos, vel: dir * (1.0 + 1.2 * r.next()) * M * scale.sqrt(), size: 0.06 * M * (0.5 + 0.5 * r.next()) * scale });
        }
    }

    /// Transform of a part this frame, if it is moving.
    pub fn xf(&self, id: Id, now: f64) -> Option<Affine3A> {
        let anim = self.anims.get(&id).map(|a| a.at(now));
        match (anim, self.glides.get(&id)) {
            (Some(a), Some(g)) => Some(a * g.xf),
            (a, g) => a.or(g.map(|g| g.xf)),
        }
    }

    /// Drops what has ended. Returns (something is still moving, some part has
    /// just come to rest).
    pub fn tick(&mut self, now: f64) -> (bool, bool) {
        let before = self.anims.len() + self.ghosts.len();
        self.anims.retain(|_, a| now - a.t0 < a.kind.length() * a.slow as f64);
        self.ghosts.retain(|g| now - g.t0 < (GHOST * g.slow) as f64);
        let slow = self.slow;
        self.rings.retain(|r| now - r.t0 < (RING * slow) as f64);
        self.bits.retain(|b| now - b.t0 < (BIT * slow) as f64);
        let left = self.anims.len() + self.ghosts.len();
        let gliding = self.glides.values().any(|g| !g.still);
        (gliding || left + self.rings.len() + self.bits.len() > 0, left < before)
    }

    /// Parts are being drawn somewhere other than where they are.
    pub fn moving(&self) -> bool {
        !self.anims.is_empty() || !self.ghosts.is_empty() || !self.glides.is_empty()
    }

    /// The removed pieces and where to draw them.
    pub fn ghosts(&self, now: f64) -> impl Iterator<Item = (&Part, Affine3A)> {
        self.ghosts.iter().flat_map(move |g| {
            let t = ((now - g.t0) as f32 / (GHOST * g.slow)).clamp(0.0, 1.0);
            let k = (1.0 - 0.99 * back_in(t)).max(0.01);
            let m = Affine3A::from_mat3_translation(Mat3::from_diagonal(Vec3::splat(k)), g.center * (1.0 - k));
            g.parts.iter().map(move |p| (p, m))
        })
    }

    /// Rings and bits of dust.
    pub fn draw(&self, now: f64, accent: Color32, out: &mut Vec<FxVtx>) {
        for r in &self.rings {
            let t = (now - r.t0) as f32 / (RING * self.slow);
            if t < 0.0 {
                continue;
            }
            let e = 1.0 - (1.0 - t).powi(3);
            let rad = r.radius * (0.3 + 0.9 * e);
            let color = [accent.r(), accent.g(), accent.b(), (0.8 * (1.0 - e) * 255.0) as u8];
            let u = if r.up.y.abs() > 0.9 { Vec3::X } else { Vec3::Y.cross(r.up).normalize_or(Vec3::X) };
            let v = r.up.cross(u);
            const N: usize = 48;
            let at = |i: usize, k: f32| {
                let a = i as f32 / N as f32 * TAU;
                FxVtx { pos: (r.center + (u * a.cos() + v * a.sin()) * rad * k).to_array(), uv: [0.0; 2], color }
            };
            for i in 0..N {
                let (a, b, c, d) = (at(i, 0.92), at(i, 1.0), at(i + 1, 1.0), at(i + 1, 0.92));
                out.extend([a, b, c, a, c, d]);
            }
        }
        for b in &self.bits {
            let s = (now - b.t0) as f32 / self.slow;
            if s < 0.0 {
                continue;
            }
            let pos = b.pos + b.vel * s + Vec3::NEG_Y * (0.5 * 9.0 * M * s * s);
            let h = b.size * 0.5 * (1.0 - s / BIT);
            cube(out, pos, h);
        }
    }
}

/// A small box, its top lighter than its sides.
fn cube(out: &mut Vec<FxVtx>, c: Vec3, h: f32) {
    for (n, u, v, l) in [
        (Vec3::Y, Vec3::X, Vec3::Z, 214),
        (Vec3::X, Vec3::Y, Vec3::Z, 178),
        (Vec3::NEG_X, Vec3::Y, Vec3::Z, 168),
        (Vec3::Z, Vec3::X, Vec3::Y, 190),
        (Vec3::NEG_Z, Vec3::X, Vec3::Y, 158),
    ] {
        let p = |x: f32, y: f32| FxVtx { pos: (c + (n + u * x + v * y) * h).to_array(), uv: [0.0; 2], color: [l, l, l + 6, 217] };
        let (a, b, d, e) = (p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0));
        out.extend([a, b, d, a, d, e]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: f32) -> Part {
        Part::block(Vec3::new(x, 2.0, 0.0), Vec3::new(4.0, 4.0, 4.0), [100; 3])
    }

    #[test]
    fn a_piece_drops_and_ends_exactly_in_place() {
        let mut fx = Fx::new(true);
        let id = Id::default();
        fx.placed(&[(id, block(3.0))], Vec3::Y, 10.0);
        let top = Vec3::new(3.0, 4.0, 0.0);
        let start = fx.xf(id, 10.0).unwrap().transform_point3(top);
        assert!((start.y - top.y).abs() > 0.2, "{start}");
        let end = fx.xf(id, 10.2).unwrap().transform_point3(top);
        assert!((end - top).length() < 1e-3, "{end}");
        let (busy, rested) = fx.tick(10.25);
        assert!(busy && rested && fx.xf(id, 10.25).is_none(), "the ring and the dust go on a little longer");
        assert_eq!(fx.tick(11.0), (false, false));
    }

    #[test]
    fn pieces_on_a_wall_come_from_the_wall() {
        let mut fx = Fx::new(true);
        let id = Id::default();
        fx.placed(&[(id, block(3.0))], Vec3::X, 0.0);
        // The side against the wall stays on the plane x = 1 when it settles.
        let p = fx.xf(id, 0.2).unwrap().transform_point3(Vec3::new(1.0, 0.0, 0.0));
        assert!((p.x - 1.0).abs() < 1e-3);
        let mid = fx.xf(id, 0.0).unwrap().transform_point3(Vec3::new(1.0, 2.0, 0.0));
        assert!(mid.x > 1.5 && (mid.y - 2.0).abs() < 1e-3, "{mid}");
    }

    #[test]
    fn a_moved_part_glides_there_and_stops_exactly() {
        let mut fx = Fx::new(true);
        let (from, to) = (block(0.0), block(5.0));
        fx.glide(7, Pose::of(&from), true);
        let mut last = 0.0;
        for _ in 0..60 {
            fx.follow(1.0 / 60.0, |_| Some(Pose::of(&to)));
            let x = fx.xf(7, 0.0).unwrap().transform_point3(to.pos).x;
            assert!(x >= last - 1e-4 && x <= 5.001, "{x} after {last}");
            last = x;
        }
        assert!((last - 5.0).abs() < 1e-5);
        // Held: still followed, but it no longer asks for frames.
        assert!(fx.moving() && !fx.tick(0.0).0);
        fx.let_go();
        assert!(fx.follow(0.016, |_| Some(Pose::of(&to))) && !fx.moving());
    }

    #[test]
    fn slower_effects_take_longer() {
        let mut fx = Fx::new(true);
        fx.slow = 2.0;
        fx.placed(&[(1, block(0.0))], Vec3::Y, 0.0);
        fx.tick(0.3);
        assert!(fx.xf(1, 0.3).is_some());
        fx.tick(0.41);
        assert!(fx.xf(1, 0.41).is_none());
    }

    #[test]
    fn turned_off_nothing_moves() {
        let mut fx = Fx::new(false);
        fx.placed(&[(Id::default(), block(0.0))], Vec3::Y, 0.0);
        fx.removed(vec![block(0.0)], 0.0);
        assert_eq!(fx.tick(0.0), (false, false));
    }
}
