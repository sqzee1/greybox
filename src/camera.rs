//! Câmera livre em perspectiva (estilo Roblox Studio) e vistas ortográficas.

use glam::{Mat4, Vec2, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Persp,
    Top,
    Front,
    Side,
}

pub struct Camera {
    pub view: View,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    /// Ponto focado nas vistas ortográficas.
    pub center: Vec3,
    /// Altura visível (em studs) nas vistas ortográficas.
    pub ortho_h: f32,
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

    /// Raio do mundo para um ponto em NDC (-1..1, y para cima).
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

    /// Tamanho no mundo de um pixel na posição `p` (para gizmos de tamanho fixo na tela).
    pub fn world_per_px(&self, p: Vec3, viewport_h: f32) -> f32 {
        if self.is_ortho() {
            self.ortho_h / viewport_h
        } else {
            let dist = (p - self.pos).dot(self.forward()).max(0.5);
            dist * 2.0 * (self.fov * 0.5).tan() / viewport_h
        }
    }

    /// Enquadra uma caixa mantendo a direção atual.
    pub fn frame(&mut self, lo: Vec3, hi: Vec3) {
        let c = (lo + hi) * 0.5;
        let r = ((hi - lo).length() * 0.5).max(1.0);
        if self.is_ortho() {
            self.center = c;
            self.ortho_h = r * 2.6;
        } else {
            let dist = r / (self.fov * 0.5).sin() * 1.15;
            self.pos = c - self.forward() * dist;
        }
    }

    pub fn set_view(&mut self, v: View) {
        if v == self.view {
            return;
        }
        if self.view == View::Persp {
            // Leva o ponto observado para a vista ortográfica.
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
