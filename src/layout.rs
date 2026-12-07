//! Layout tools: generate parts from points drawn on the floor plan.

use crate::scene::{Kind, Part, Shape, Tree, DEFAULT_COLOR};
use glam::{Mat3, Quat, Vec3};

#[derive(Clone)]
pub struct Params {
    pub height: f32,
    pub thickness: f32,
    pub floor: f32,
    pub step: f32,
    pub pillar: f32,
    pub door_w: f32,
    pub door_h: f32,
    pub win_w: f32,
    pub win_h: f32,
    pub win_sill: f32,
    /// Window always at sill height (otherwise it follows the cursor).
    pub win_fixed: bool,
    pub room_floor: bool,
    pub room_ceiling: bool,
    pub extend: bool,
    /// Level (Y height) at which the floor plan is drawn.
    pub base_y: f32,
    pub color: [u8; 3],
    /// Sides of the next prism (3 = triangle, 6 = hexagon, many = cylinder).
    pub sides: u8,
    /// Sides of the next cone (4 = pyramid).
    pub cone_sides: u8,
    /// Keeps the base regular (a round cylinder, an even hexagon) instead of
    /// stretching it to the dragged rectangle.
    pub regular: bool,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            height: 12.0,
            thickness: 1.0,
            floor: 1.0,
            step: 1.0,
            pillar: 2.0,
            door_w: 5.0,
            door_h: 8.0,
            win_w: 6.0,
            win_h: 4.0,
            win_sill: 4.0,
            win_fixed: false,
            room_floor: true,
            room_ceiling: false,
            extend: true,
            base_y: 0.0,
            color: DEFAULT_COLOR,
            sides: 32,
            cone_sides: 32,
            regular: true,
        }
    }
}

fn rect(a: Vec3, b: Vec3) -> Option<(Vec3, Vec3)> {
    let lo = a.min(b);
    let hi = a.max(b);
    ((hi.x - lo.x) > 0.01 && (hi.z - lo.z) > 0.01).then_some((lo, hi))
}

fn boxed(name: &str, center: Vec3, size: Vec3, color: [u8; 3]) -> Tree {
    Tree::part(name, Part::block(center, size, color))
}

pub fn block(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (lo, hi) = rect(a, b)?;
    let c = (lo + hi) * 0.5;
    Some(boxed(tr!("Block", "Bloco"), Vec3::new(c.x, y + p.height * 0.5, c.z), Vec3::new(hi.x - lo.x, p.height, hi.z - lo.z), p.color))
}

/// Prism, cone or sphere standing on the dragged rectangle. With `regular`
/// on, the rectangle grows from the first corner to the shape's natural
/// proportions; a sphere is always as tall as it is wide.
pub fn solid(shape: Shape, a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (lo, hi) = rect(a, b)?;
    let (mut w, mut d) = (hi.x - lo.x, hi.z - lo.z);
    let ball = matches!(shape, Shape::Sphere);
    if p.regular || ball {
        let aspect = shape.sides().map_or(1.0, crate::mesh::regular_aspect);
        w = w.max(d / aspect);
        d = w * aspect;
    }
    let h = if ball { w } else { p.height };
    // Grows away from the corner where the drag started.
    let c = Vec3::new(a.x + w * 0.5 * (b.x - a.x).signum(), y + h * 0.5, a.z + d * 0.5 * (b.z - a.z).signum());
    let name = shape.label();
    let part = Part { shape, ..Part::block(c, Vec3::new(w, h, d), p.color) };
    Some(Tree::part(name, part))
}

pub fn floor(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (lo, hi) = rect(a, b)?;
    let c = (lo + hi) * 0.5;
    Some(boxed(tr!("Floor", "Piso"), Vec3::new(c.x, y + p.floor * 0.5, c.z), Vec3::new(hi.x - lo.x, p.floor, hi.z - lo.z), p.color))
}

pub fn wall(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let d = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    let len = d.length();
    if len < 0.01 {
        return None;
    }
    let mid = (a + b) * 0.5;
    let mut part = Part::block(
        Vec3::new(mid.x, y + p.height * 0.5, mid.z),
        Vec3::new(len + if p.extend { p.thickness } else { 0.0 }, p.height, p.thickness),
        p.color,
    );
    part.rot = Quat::from_rotation_y((-d.z).atan2(d.x));
    Some(Tree::part(tr!("Wall", "Parede"), part))
}

pub fn room(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (lo, hi) = rect(a, b)?;
    let (w, d, t, h) = (hi.x - lo.x, hi.z - lo.z, p.thickness, p.height);
    if w <= 2.0 * t + 0.01 || d <= 2.0 * t + 0.01 {
        return None;
    }
    let c = (lo + hi) * 0.5;
    let cy = y + h * 0.5;
    let mut ch = vec![
        boxed(tr!("North wall", "Parede norte"), Vec3::new(c.x, cy, lo.z + t * 0.5), Vec3::new(w, h, t), p.color),
        boxed(tr!("South wall", "Parede sul"), Vec3::new(c.x, cy, hi.z - t * 0.5), Vec3::new(w, h, t), p.color),
        boxed(tr!("West wall", "Parede oeste"), Vec3::new(lo.x + t * 0.5, cy, c.z), Vec3::new(t, h, d - 2.0 * t), p.color),
        boxed(tr!("East wall", "Parede leste"), Vec3::new(hi.x - t * 0.5, cy, c.z), Vec3::new(t, h, d - 2.0 * t), p.color),
    ];
    let inner = Vec3::new(w - 2.0 * t, p.floor, d - 2.0 * t);
    if p.room_floor {
        ch.push(boxed(tr!("Floor", "Piso"), Vec3::new(c.x, y + p.floor * 0.5, c.z), inner, p.color));
    }
    if p.room_ceiling {
        ch.push(boxed(tr!("Ceiling", "Teto"), Vec3::new(c.x, y + h - p.floor * 0.5, c.z), inner, p.color));
    }
    Some(Tree::group(tr!("Room", "Sala"), Kind::Model, ch))
}

/// Dominant drag direction: (axis is X?, sign, length, width).
fn run_dir(a: Vec3, b: Vec3) -> Option<(bool, f32, f32, f32)> {
    let d = b - a;
    let along_x = d.x.abs() >= d.z.abs();
    let (run, width) = if along_x { (d.x, d.z.abs()) } else { (d.z, d.x.abs()) };
    (run.abs() > 0.01 && width > 0.01).then_some((along_x, run.signum(), run.abs(), width))
}

pub fn stairs(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (along_x, sign, run, width) = run_dir(a, b)?;
    let n = (p.height / p.step.max(0.05)).round().clamp(1.0, 400.0);
    let sh = p.height / n;
    let tread = run / n;
    let c = (a + b) * 0.5;
    let mut ch = Vec::new();
    for i in 0..n as usize {
        let h = (i + 1) as f32 * sh;
        let off = sign * (i as f32 + 0.5) * tread;
        let (pos, size) = if along_x {
            (Vec3::new(a.x + off, y + h * 0.5, c.z), Vec3::new(tread, h, width))
        } else {
            (Vec3::new(c.x, y + h * 0.5, a.z + off), Vec3::new(width, h, tread))
        };
        ch.push(boxed(&trf!("Step {}", "Degrau {}", i + 1), pos, size, p.color));
    }
    Some(Tree::group(tr!("Stairs", "Escada"), Kind::Model, ch))
}

pub fn ramp(a: Vec3, b: Vec3, y: f32, p: &Params) -> Option<Tree> {
    let (along_x, sign, run, width) = run_dir(a, b)?;
    let c = (a + b) * 0.5;
    let angle = match (along_x, sign > 0.0) {
        (false, true) => 0.0,
        (true, true) => std::f32::consts::FRAC_PI_2,
        (false, false) => std::f32::consts::PI,
        (true, false) => -std::f32::consts::FRAC_PI_2,
    };
    let part = Part {
        pos: Vec3::new(c.x, y + p.height * 0.5, c.z),
        rot: Quat::from_rotation_y(angle),
        size: Vec3::new(width, p.height, run),
        color: p.color,
        shape: Shape::Wedge,
        negative: false,
        merged: None,
    };
    Some(Tree::part(tr!("Ramp", "Rampa"), part))
}

pub fn pillar(pt: Vec3, y: f32, p: &Params) -> Tree {
    boxed(tr!("Pillar", "Pilar"), Vec3::new(pt.x, y + p.height * 0.5, pt.z), Vec3::new(p.pillar, p.height, p.pillar), p.color)
}

/// Face being drawn on: a point, two axes on the face and the normal.
#[derive(Clone, Copy)]
pub struct Plane {
    pub o: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub n: Vec3,
}

impl Plane {
    pub fn new(o: Vec3, n: Vec3) -> Plane {
        let n = n.normalize_or(Vec3::Y);
        let mut u = Vec3::Y.cross(n);
        if u.length_squared() < 1e-6 {
            u = Vec3::X;
        }
        let u = u.normalize();
        Plane { o, u, v: n.cross(u), n }
    }

    /// Point on the face under the ray, with both coordinates passed through `snap`.
    pub fn point(&self, ro: Vec3, rd: Vec3, snap: impl Fn(f32) -> f32) -> Option<Vec3> {
        let den = rd.dot(self.n);
        if den.abs() < 1e-5 {
            return None;
        }
        let t = (self.o - ro).dot(self.n) / den;
        if t <= 0.0 {
            return None;
        }
        let p = ro + rd * t;
        Some(self.u * snap(p.dot(self.u)) + self.v * snap(p.dot(self.v)) + self.n * self.o.dot(self.n))
    }

    fn axis_aligned(&self) -> bool {
        self.n.abs().max_element() > 0.999
    }
}

/// Block drawn on any face (wall, ceiling, ramp), extruding out of it.
pub fn block_on(pl: &Plane, a: Vec3, b: Vec3, p: &Params) -> Option<Tree> {
    let d = b - a;
    let (du, dv) = (d.dot(pl.u).abs(), d.dot(pl.v).abs());
    if du < 0.01 || dv < 0.01 {
        return None;
    }
    let center = (a + b) * 0.5 + pl.n * (p.height * 0.5);
    let part = if pl.axis_aligned() {
        // Axis-aligned face: unrotated block, with the size already in world axes.
        let size = pl.u.abs() * du + pl.v.abs() * dv + pl.n.abs() * p.height;
        Part::block(center, size, p.color)
    } else {
        let mut part = Part::block(center, Vec3::new(du, dv, p.height), p.color);
        part.rot = Quat::from_mat3(&Mat3::from_cols(pl.u, pl.v, pl.n)).normalize();
        part
    };
    Some(Tree::part(tr!("Block", "Bloco"), part))
}

/// Color of the negative part behind a door or window. It doubles as the
/// mark that tells an opening apart from other cutting parts, so openings in
/// projects saved by older versions can be moved too.
pub const OPENING_COLOR: [u8; 3] = [255, 90, 90];

/// Is this the cutting part of a door or window made with the Door/Window tools?
pub fn is_opening(p: &Part) -> bool {
    p.negative && p.color == OPENING_COLOR && matches!(p.shape, Shape::Block) && p.merged.is_none()
}

/// Negative part that cuts a door or window into the clicked face.
/// `sill`: None = door (resting on the bottom of the wall); Some(None) = free
/// window, centered on the cursor; Some(Some(h)) = window with a fixed sill.
pub fn opening(target: &Part, point: Vec3, normal: Vec3, w: f32, h: f32, sill: Option<Option<f32>>, snap: f32) -> Option<Part> {
    let wall = normal.y.abs() < 0.7;
    if !wall && !matches!(sill, Some(None)) {
        // Doors and a fixed sill only make sense on walls.
        return None;
    }
    let n = if wall { Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero() } else { Vec3::new(0.0, normal.y.signum(), 0.0) };
    if n == Vec3::ZERO {
        return None;
    }
    let pl = Plane::new(point, n);
    let axes = target.axes();
    let thick: f32 = (0..3).map(|i| axes[i].dot(n).abs() * target.size[i]).sum();
    let edge = |x: f32| if snap > 0.0 { (x / snap).round() * snap } else { x };
    // Horizontally and vertically, the edge of the opening lands on the grid.
    let cu = edge(point.dot(pl.u) - w * 0.5) + w * 0.5;
    let bottom = target.aabb().0.y;
    let (cv, height) = match sill {
        None => (bottom - 0.1 + (h + 0.1) * 0.5, h + 0.1),
        Some(Some(sill)) => (bottom + sill + h * 0.5, h),
        Some(None) => (edge(point.dot(pl.v) - h * 0.5) + h * 0.5, h),
    };
    let center = pl.u * cu + pl.v * cv + n * target.pos.dot(n);
    Some(Part {
        pos: center,
        rot: Quat::from_mat3(&Mat3::from_cols(pl.u, pl.v, n)).normalize(),
        size: Vec3::new(w, height, thick + 0.4),
        color: OPENING_COLOR,
        shape: Shape::Block,
        negative: true,
        merged: None,
    })
}

/// Example scene to show off the tools.
pub fn demo() -> Vec<Tree> {
    let p = Params::default();
    let v = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    let tint = |mut t: Tree, c: [u8; 3]| {
        t.each_part_mut(&mut |p| p.color = c);
        t
    };
    let mut out = Vec::new();
    let mut base = floor(v(-40.0, -32.0), v(40.0, 32.0), -1.0, &p).unwrap();
    base.name = tr!("Ground", "Chão").into();
    out.push(tint(base, [120, 122, 126]));

    out.push(room(v(-32.0, -24.0), v(-8.0, 0.0), 0.0, &p).unwrap());
    let mut hall = room(v(-8.0, -24.0), v(20.0, -8.0), 0.0, &p).unwrap();
    hall.name = tr!("Hallway", "Corredor").into();
    out.push(hall);

    let high = Params { height: 6.0, ..p.clone() };
    let mut plat = block(v(8.0, 4.0), v(32.0, 24.0), 0.0, &high).unwrap();
    plat.name = tr!("Platform", "Plataforma").into();
    out.push(tint(plat, [108, 142, 191]));
    out.push(tint(stairs(v(-4.0, 10.0), v(8.0, 18.0), 0.0, &high).unwrap(), [224, 152, 72]));
    out.push(tint(ramp(v(14.0, -8.0), v(24.0, 4.0), 0.0, &high).unwrap(), [224, 152, 72]));

    let cover = Params { height: 4.0, ..p.clone() };
    let mut covers = Vec::new();
    for (x, z) in [(-22.0, 10.0), (-14.0, 18.0), (-26.0, 22.0)] {
        covers.push(tint(block(v(x, z), v(x + 4.0, z + 2.0), 0.0, &cover).unwrap(), [122, 176, 122]));
    }
    out.push(Tree::group(tr!("Cover", "Coberturas"), Kind::Folder, covers));

    let mut pillars = Vec::new();
    for x in [12.0, 20.0, 28.0] {
        pillars.push(pillar(v(x, 28.0), 0.0, &p));
    }
    out.push(Tree::group(tr!("Pillars", "Pilares"), Kind::Folder, pillars));

    // One of each round or many-sided shape.
    let shape = |shape: Shape, x: f32, z: f32, size: f32, height: f32, color: [u8; 3]| {
        let pp = Params { height, color, ..p.clone() };
        solid(shape, v(x, z), v(x + size, z + size), 0.0, &pp)
    };
    let shapes: Vec<Tree> = [
        shape(Shape::Prism(32), 26.0, -22.0, 8.0, 8.0, [86, 170, 170]),
        shape(Shape::Prism(6), -37.0, 4.0, 7.0, 3.0, [150, 120, 190]),
        shape(Shape::Cone(32), -36.0, 24.0, 5.0, 7.0, [228, 200, 90]),
        shape(Shape::Sphere, -12.0, 26.0, 5.0, 5.0, [196, 84, 84]),
    ]
    .into_iter()
    .flatten()
    .collect();
    out.push(Tree::group(tr!("Shapes", "Formas"), Kind::Folder, shapes));
    out
}
