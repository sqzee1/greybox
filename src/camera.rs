//! Free perspective camera (Roblox Studio style) and orthographic views.

use glam::{Mat4, Vec2, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Persp,
    Top,
    Front,
    Side,
}

#[derive(Clone)]
pub struct Camera {
    pub view: View,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    /// Focus point in the orthographic views.
    pub center: Vec3,
    /// Visible height (in studs) in the orthographic views.
    pub ortho_h: f32,
}

/// A place for the camera: its position, or the center and height of a flat view.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub at: Vec3,
    pub ortho_h: f32,
}

/// The camera gliding from one place to another.
#[derive(Clone, Copy)]
pub struct Fly {
    from: Spot,
    to: Spot,
    t0: f64,
    len: f32,
    view: View,
}

impl Fly {
    /// `slow`: how many times longer than usual it takes.
    pub fn new(cam: &Camera, to: Spot, now: f64, slow: f32) -> Fly {
        Fly { from: cam.spot(), to, t0: now, len: 0.55 * slow, view: cam.view }
    }

    /// Moves the camera along; false when it got there.
    pub fn step(&self, cam: &mut Camera, now: f64) -> bool {
        if cam.view != self.view {
            return false;
        }
        let t = ((now - self.t0) as f32 / self.len.max(1e-3)).clamp(0.0, 1.0);
        // Leaves softly and arrives even more so.
        let s = t.powf(0.8);
        let k = s * s * s * (s * (s * 6.0 - 15.0) + 10.0);
        let h = self.from.ortho_h * (self.to.ortho_h / self.from.ortho_h).powf(k);
        cam.go(Spot { at: self.from.at.lerp(self.to.at, k), ortho_h: h });
        t < 1.0
    }
}

const NEAR: f32 = 0.25;
const FAR: f32 = 8000.0;

impl Camera {
    pub fn new() -> Camera {
        Camera {
            view: View::Persp,
            pos: Vec3::new(22.0, 18.0, 30.0),
            yaw: -0.62,
            pitch: -0.45,
            fov: 60f32.to_radians(),
            center: Vec3::ZERO,
            ortho_h: 60.0,
        }
    }

    pub fn is_ortho(&self) -> bool {
        self.view != View::Persp
    }

    pub fn forward(&self) -> Vec3 {
        match self.view {
            View::Persp => {
                let (sy, cy) = self.yaw.sin_cos();
                let (sp, cp) = self.pitch.sin_cos();
                Vec3::new(sy * cp, sp, -cy * cp)
            }
            View::Top => Vec3::NEG_Y,
            View::Front => Vec3::NEG_Z,
            View::Side => Vec3::NEG_X,
        }
    }

    pub fn right(&self) -> Vec3 {
        match self.view {
            View::Persp => Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()),
            View::Top | View::Front => Vec3::X,
            View::Side => Vec3::NEG_Z,
        }
    }

    pub fn up(&self) -> Vec3 {
        match self.view {
            View::Persp => self.right().cross(self.forward()),
            View::Top => Vec3::NEG_Z,
            View::Front | View::Side => Vec3::Y,
        }
    }

    pub fn eye(&self) -> Vec3 {
        if self.is_ortho() {
            self.center - self.forward() * (FAR * 0.5)
        } else {
            self.pos
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = Mat4::look_to_rh(self.eye(), self.forward(), self.up());
        let proj = if self.is_ortho() {
            let h = self.ortho_h * 0.5;
            let w = h * aspect;
            Mat4::orthographic_rh_gl(-w, w, -h, h, NEAR, FAR)
        } else {
            Mat4::perspective_rh_gl(self.fov, aspect, NEAR, FAR)
        };
        proj * view
    }

    /// World ray for a point in NDC (-1..1, y up).
    pub fn ray(&self, ndc: Vec2, aspect: f32) -> (Vec3, Vec3) {
        if self.is_ortho() {
            let h = self.ortho_h * 0.5;
            let o = self.eye() + self.right() * (ndc.x * h * aspect) + self.up() * (ndc.y * h);
            (o, self.forward())
        } else {
            let t = (self.fov * 0.5).tan();
            let d = self.forward() + self.right() * (ndc.x * t * aspect) + self.up() * (ndc.y * t);
            (self.pos, d.normalize())
        }
    }

    /// World size of one pixel at position `p` (for fixed screen-size gizmos).
    pub fn world_per_px(&self, p: Vec3, viewport_h: f32) -> f32 {
        if self.is_ortho() {
            self.ortho_h / viewport_h
        } else {
            let dist = (p - self.pos).dot(self.forward()).max(0.5);
            dist * 2.0 * (self.fov * 0.5).tan() / viewport_h
        }
    }

    /// Where the camera has to be, still looking the same way, for a box to
    /// fill most of a view this wide for its height.
    pub fn framed(&self, lo: Vec3, hi: Vec3, aspect: f32) -> Spot {
        const FILL: f32 = 0.78;
        let c = (lo + hi) * 0.5;
        let half = ((hi - lo) * 0.5).max(Vec3::splat(0.4));
        let (r, u, f) = (self.right(), self.up(), self.forward());
        let corners = (0..8).map(|i| half * Vec3::new([-1.0, 1.0][i & 1], [-1.0, 1.0][i >> 1 & 1], [-1.0, 1.0][i >> 2]));
        if self.is_ortho() {
            let h = corners.map(|d| d.dot(u).abs().max(d.dot(r).abs() / aspect)).fold(0.0, f32::max);
            return Spot { at: c, ortho_h: (h * 2.0 / FILL).max(3.0) };
        }
        let t = (self.fov * 0.5).tan() * FILL;
        // Far enough for each corner to be inside the view, and none too close to the eye.
        let dist = corners.map(|d| (d.dot(u).abs() / t).max(d.dot(r).abs() / (t * aspect)).max(1.5) - d.dot(f)).fold(0.0, f32::max);
        Spot { at: c - f * dist, ortho_h: self.ortho_h }
    }

    pub fn go(&mut self, s: Spot) {
        if self.is_ortho() {
            self.center = s.at;
            self.ortho_h = s.ortho_h;
        } else {
            self.pos = s.at;
        }
    }

    fn spot(&self) -> Spot {
        Spot { at: if self.is_ortho() { self.center } else { self.pos }, ortho_h: self.ortho_h }
    }

    pub fn set_view(&mut self, v: View) {
        if v == self.view {
            return;
        }
        if self.view == View::Persp {
            // Carries the observed point over to the orthographic view.
            let f = self.forward();
            let dist = if f.y < -0.05 { (self.pos.y / -f.y).clamp(5.0, 400.0) } else { 40.0 };
            self.center = self.pos + f * dist;
            self.ortho_h = (dist * 1.2).clamp(10.0, 2000.0);
        } else if v == View::Persp {
            let dist = (self.ortho_h * 0.9).clamp(8.0, 1500.0);
            let target = Vec3::new(self.center.x, self.center.y.max(0.0), self.center.z);
            let target = if self.view == View::Top { Vec3::new(target.x, 0.0, target.z) } else { target };
            self.view = View::Persp;
            self.pos = target - self.forward() * dist;
        }
        self.view = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The largest share of the view the box takes, across or up.
    fn fill(cam: &Camera, lo: Vec3, hi: Vec3, aspect: f32) -> f32 {
        let m = cam.view_proj(aspect);
        (0..8)
            .map(|i| {
                let p = Vec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2]);
                let q = m.project_point3(p);
                q.x.abs().max(q.y.abs())
            })
            .fold(0.0, f32::max)
    }

    #[test]
    fn what_is_framed_fills_most_of_the_view() {
        for view in [View::Persp, View::Top, View::Side] {
            for (lo, hi) in [(Vec3::ZERO, Vec3::new(40.0, 2.0, 3.0)), (Vec3::new(5.0, 0.0, 5.0), Vec3::new(9.0, 30.0, 9.0)), (Vec3::ZERO, Vec3::splat(4.0))] {
                for aspect in [0.7, 1.8] {
                    let mut cam = Camera { view, ..Camera::new() };
                    cam.go(cam.framed(lo, hi, aspect));
                    let f = fill(&cam, lo, hi, aspect);
                    assert!(f < 0.8 && f > 0.6, "{view:?} {lo} {hi} {aspect}: {f}");
                }
            }
        }
    }

    #[test]
    fn the_camera_glides_and_arrives() {
        let mut cam = Camera::new();
        let to = cam.framed(Vec3::ZERO, Vec3::splat(6.0), 1.6);
        let fly = Fly::new(&cam, to, 10.0, 1.0);
        let start = cam.pos;
        assert!(fly.step(&mut cam, 10.02) && cam.pos.distance(start) < 0.5, "it starts softly");
        assert!(!fly.step(&mut cam, 11.0));
        assert!(cam.pos.distance(to.at) < 1e-4);
    }
}
