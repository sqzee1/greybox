//! Vector icons drawn with the painter (no images or extra fonts).

use eframe::egui::{self, pos2, Color32, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Select,
    Move,
    Scale,
    Rotate,
    Block,
    Wall,
    Room,
    Floor,
    Stairs,
    Ramp,
    Door,
    Hole,
    Brush,
    Vertex,
    Edge,
    Face,
    Union,
    Subtract,
    Separate,
    Model,
    Folder,
    Ungroup,
    Mesh,
    Wire,
    PickPart,
    Preset,
    Grid,
    Angle,
    Collide,
    Search,
    Plus,
    Export,
    Menu,
    List,
    Star,
    Library,
    Wheel,
    Close,
    Back,
    Focus,
    Front,
    Side,
    Shade,
    Cel,
    Flat,
    XRay,
    Shadow,
    Sun,
    Dusk,
    Moon,
    Snow,
    Rain,
    Fog,
    Leaf,
    Cactus,
    Wave,
    Flower,
    Planet,
    Off,
    Note,
    Camera,
    Speaker,
    Play,
    Pause,
    Next,
    Prev,
    Material,
    Ruler,
    WallStone,
    WallFence,
    WallPlain,
    WallLow,
    WallBattle,
}

pub fn paint(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    // Bigger icons (the palette tiles) get a slightly heavier line.
    let s = Stroke::new((r.width() / 11.0).clamp(1.3, 1.9), color);
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    // Soft tint for the face that looks at the viewer, to give the solids some body.
    let tint = |pts: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(pts.iter().map(|(x, y)| at(*x, *y)).collect(), color.gamma_multiply(0.16), Stroke::NONE));
    };
    // Points of an ellipse arc, in degrees (0 = right, 90 = down).
    let arc = |cx: f32, cy: f32, rx: f32, ry: f32, from: f32, to: f32| -> Vec<(f32, f32)> {
        (0..=24)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / 24.0).to_radians();
                (cx + rx * a.cos(), cy + ry * a.sin())
            })
            .collect()
    };
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), s));
    };
    let closed = |pts: &[(f32, f32)]| {
        p.add(Shape::closed_line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), s));
    };
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
    match icon {
        Icon::Select => closed(&[(0.22, 0.08), (0.22, 0.8), (0.41, 0.63), (0.55, 0.93), (0.68, 0.87), (0.54, 0.58), (0.8, 0.58)]),
        Icon::Move => {
            line(&[(0.5, 0.06), (0.5, 0.94)]);
            line(&[(0.06, 0.5), (0.94, 0.5)]);
            line(&[(0.37, 0.2), (0.5, 0.06), (0.63, 0.2)]);
            line(&[(0.37, 0.8), (0.5, 0.94), (0.63, 0.8)]);
            line(&[(0.2, 0.37), (0.06, 0.5), (0.2, 0.63)]);
            line(&[(0.8, 0.37), (0.94, 0.5), (0.8, 0.63)]);
        }
        Icon::Scale => {
            rect(0.08, 0.5, 0.5, 0.92);
            line(&[(0.5, 0.5), (0.92, 0.08)]);
            line(&[(0.62, 0.08), (0.92, 0.08), (0.92, 0.38)]);
        }
        Icon::Rotate => {
            let pts: Vec<(f32, f32)> = (0..=20)
                .map(|i| {
                    let a = (-50.0 + i as f32 * 14.0f32).to_radians();
                    (0.5 + 0.38 * a.cos(), 0.52 + 0.38 * a.sin())
                })
                .collect();
            line(&pts);
            line(&[(0.52, 0.2), (0.74, 0.23), (0.72, 0.0)]);
        }
        Icon::Block => {
            tint(&[(0.5, 0.06), (0.92, 0.27), (0.5, 0.48), (0.08, 0.27)]);
            closed(&[(0.5, 0.06), (0.92, 0.27), (0.5, 0.48), (0.08, 0.27)]);
            line(&[(0.08, 0.27), (0.08, 0.73), (0.5, 0.94), (0.92, 0.73), (0.92, 0.27)]);
            line(&[(0.5, 0.48), (0.5, 0.94)]);
        }
        Icon::Wall => {
            closed(&[(0.06, 0.3), (0.7, 0.1), (0.94, 0.2), (0.94, 0.72), (0.3, 0.92), (0.06, 0.82)]);
            line(&[(0.06, 0.3), (0.3, 0.4), (0.94, 0.2)]);
            line(&[(0.3, 0.4), (0.3, 0.92)]);
        }
        Icon::Ruler => {
            closed(&[(0.04, 0.72), (0.72, 0.04), (0.96, 0.28), (0.28, 0.96)]);
            for k in 0..4 {
                let k = 0.17 + k as f32 * 0.17;
                let l = if (k * 100.0) as i32 % 2 == 0 { 0.13 } else { 0.09 };
                line(&[(0.04 + k * 0.8, 0.72 - k * 0.8), (0.04 + k * 0.8 + l, 0.72 - k * 0.8 + l)]);
            }
        }
        Icon::WallStone => {
            rect(0.04, 0.26, 0.96, 0.82);
            line(&[(0.04, 0.54), (0.96, 0.54)]);
            line(&[(0.36, 0.26), (0.36, 0.54)]);
            line(&[(0.7, 0.26), (0.7, 0.54)]);
            line(&[(0.52, 0.54), (0.52, 0.82)]);
        }
        Icon::WallFence => {
            for x in [0.12, 0.5, 0.88] {
                line(&[(x, 0.16), (x, 0.88)]);
            }
            line(&[(0.02, 0.36), (0.98, 0.36)]);
            line(&[(0.02, 0.64), (0.98, 0.64)]);
        }
        Icon::WallPlain => {
            tint(&[(0.06, 0.12), (0.94, 0.12), (0.94, 0.86), (0.06, 0.86)]);
            rect(0.06, 0.12, 0.94, 0.86);
        }
        Icon::WallLow => {
            tint(&[(0.04, 0.54), (0.96, 0.54), (0.96, 0.86), (0.04, 0.86)]);
            rect(0.04, 0.54, 0.96, 0.86);
        }
        Icon::WallBattle => closed(&[
            (0.04, 0.86),
            (0.04, 0.18),
            (0.28, 0.18),
            (0.28, 0.42),
            (0.42, 0.42),
            (0.42, 0.18),
            (0.6, 0.18),
            (0.6, 0.42),
            (0.74, 0.42),
            (0.74, 0.18),
            (0.96, 0.18),
            (0.96, 0.86),
        ]),
        Icon::Room => {
            rect(0.08, 0.08, 0.92, 0.92);
            line(&[(0.08, 0.55), (0.42, 0.55)]);
            line(&[(0.66, 0.55), (0.92, 0.55)]);
            line(&[(0.55, 0.08), (0.55, 0.3)]);
        }
        Icon::Floor => {
            closed(&[(0.5, 0.26), (0.94, 0.48), (0.5, 0.7), (0.06, 0.48)]);
            line(&[(0.06, 0.48), (0.06, 0.6), (0.5, 0.82), (0.94, 0.6), (0.94, 0.48)]);
        }
        Icon::Stairs => closed(&[(0.06, 0.92), (0.06, 0.66), (0.35, 0.66), (0.35, 0.4), (0.64, 0.4), (0.64, 0.14), (0.94, 0.14), (0.94, 0.92)]),
        Icon::Ramp => closed(&[(0.06, 0.86), (0.94, 0.86), (0.94, 0.2)]),
        Icon::Door => {
            line(&[(0.2, 0.94), (0.2, 0.08), (0.8, 0.08), (0.8, 0.94)]);
            line(&[(0.06, 0.94), (0.94, 0.94)]);
            p.circle_filled(at(0.64, 0.55), r.width() * 0.07, color);
        }
        Icon::Brush => {
            // A handle, the band and the bristles.
            line(&[(0.92, 0.08), (0.52, 0.48)]);
            closed(&[(0.42, 0.42), (0.58, 0.58), (0.5, 0.66), (0.34, 0.5)]);
            tint(&[(0.34, 0.5), (0.5, 0.66), (0.34, 0.86), (0.08, 0.92), (0.14, 0.66)]);
            closed(&[(0.34, 0.5), (0.5, 0.66), (0.34, 0.86), (0.08, 0.92), (0.14, 0.66)]);
        }
        Icon::Hole => {
            // A wall with a piece missing.
            closed(&[(0.06, 0.12), (0.94, 0.12), (0.94, 0.88), (0.06, 0.88)]);
            tint(&[(0.3, 0.34), (0.7, 0.34), (0.7, 0.66), (0.3, 0.66)]);
            closed(&[(0.3, 0.34), (0.7, 0.34), (0.7, 0.66), (0.3, 0.66)]);
            line(&[(0.3, 0.34), (0.42, 0.44), (0.42, 0.66)]);
            line(&[(0.42, 0.44), (0.7, 0.44)]);
        }
        Icon::Vertex | Icon::Edge | Icon::Face => {
            // The same square, with the kind of element filled in.
            let c = [(0.18, 0.18), (0.82, 0.18), (0.82, 0.82), (0.18, 0.82)];
            if icon == Icon::Face {
                p.add(Shape::convex_polygon(c.iter().map(|(x, y)| at(*x, *y)).collect(), color.gamma_multiply(0.6), Stroke::NONE));
            }
            closed(&c);
            if icon == Icon::Edge {
                p.line_segment([at(0.18, 0.18), at(0.18, 0.82)], Stroke::new(s.width * 2.6, color));
            }
            if icon == Icon::Vertex {
                p.circle_filled(at(0.18, 0.18), r.width() * 0.17, color);
            }
        }
        Icon::Union => closed(&[(0.08, 0.08), (0.6, 0.08), (0.6, 0.4), (0.92, 0.4), (0.92, 0.92), (0.4, 0.92), (0.4, 0.6), (0.08, 0.6)]),
        Icon::Subtract => {
            // A block with a corner bitten out by another one (dotted).
            closed(&[(0.08, 0.08), (0.66, 0.08), (0.66, 0.34), (0.34, 0.34), (0.34, 0.66), (0.08, 0.66)]);
            for (a, b) in [((0.72, 0.4), (0.92, 0.4)), ((0.92, 0.4), (0.92, 0.62)), ((0.92, 0.7), (0.92, 0.92)), ((0.92, 0.92), (0.7, 0.92)), ((0.62, 0.92), (0.4, 0.92)), ((0.4, 0.92), (0.4, 0.72))] {
                line(&[a, b]);
            }
        }
        Icon::Separate => {
            rect(0.06, 0.06, 0.48, 0.48);
            rect(0.56, 0.56, 0.94, 0.94);
        }
        Icon::Model => {
            rect(0.08, 0.3, 0.68, 0.92);
            line(&[(0.3, 0.3), (0.3, 0.08), (0.92, 0.08), (0.92, 0.7), (0.68, 0.7)]);
        }
        Icon::Folder => closed(&[(0.06, 0.2), (0.4, 0.2), (0.5, 0.34), (0.94, 0.34), (0.94, 0.84), (0.06, 0.84)]),
        Icon::Ungroup => {
            for (x, y) in [(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)] {
                let (dx, dy) = (if x < 0.5 { 0.24 } else { -0.24 }, if y < 0.5 { 0.24 } else { -0.24 });
                line(&[(x + dx, y), (x, y), (x, y + dy)]);
            }
            rect(0.38, 0.38, 0.62, 0.62);
        }
        Icon::Preset => {
            closed(&[(0.36, 0.06), (0.64, 0.06), (0.64, 0.42), (0.86, 0.58), (0.86, 0.72), (0.14, 0.72), (0.14, 0.58), (0.36, 0.42)]);
            line(&[(0.1, 0.92), (0.9, 0.92)]);
        }
        Icon::Grid => {
            rect(0.1, 0.1, 0.9, 0.9);
            line(&[(0.1, 0.5), (0.9, 0.5)]);
            line(&[(0.5, 0.1), (0.5, 0.9)]);
        }
        Icon::Angle => {
            line(&[(0.9, 0.84), (0.1, 0.84), (0.72, 0.14)]);
            line(&arc(0.1, 0.84, 0.44, 0.44, -48.0, 0.0));
        }
        Icon::Collide => {
            rect(0.06, 0.3, 0.46, 0.9);
            rect(0.54, 0.1, 0.94, 0.9);
            line(&[(0.5, 0.02), (0.5, 0.98)]);
        }
        Icon::Search => {
            closed(&arc(0.43, 0.43, 0.3, 0.3, 0.0, 360.0));
            line(&[(0.65, 0.65), (0.92, 0.92)]);
        }
        Icon::Plus => {
            line(&[(0.5, 0.14), (0.5, 0.86)]);
            line(&[(0.14, 0.5), (0.86, 0.5)]);
        }
        Icon::Export => {
            line(&[(0.5, 0.64), (0.5, 0.08)]);
            line(&[(0.28, 0.3), (0.5, 0.08), (0.72, 0.3)]);
            line(&[(0.1, 0.56), (0.1, 0.9), (0.9, 0.9), (0.9, 0.56)]);
        }
        Icon::Menu => {
            for y in [0.22, 0.5, 0.78] {
                line(&[(0.1, y), (0.9, y)]);
            }
        }
        Icon::List => {
            for (y, x) in [(0.18, 0.08), (0.5, 0.3), (0.82, 0.3)] {
                p.circle_filled(at(x + 0.04, y), r.width() * 0.07, color);
                line(&[(x + 0.24, y), (0.94, y)]);
            }
        }
        Icon::Star => {
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let (a, k) = ((i as f32 * 36.0 - 90.0).to_radians(), if i % 2 == 0 { 0.5 } else { 0.21 });
                    at(0.5 + k * a.cos(), 0.53 + k * a.sin())
                })
                .collect();
            // Filled as five kites around the center, since a star is not convex.
            for i in 0..5 {
                p.add(Shape::convex_polygon(vec![at(0.5, 0.53), pts[(i * 2 + 9) % 10], pts[i * 2], pts[i * 2 + 1]], color, Stroke::NONE));
            }
        }
        Icon::Library => {
            rect(0.08, 0.08, 0.43, 0.43);
            rect(0.57, 0.08, 0.92, 0.43);
            rect(0.08, 0.57, 0.43, 0.92);
            line(&[(0.745, 0.57), (0.745, 0.92)]);
            line(&[(0.57, 0.745), (0.92, 0.745)]);
        }
        Icon::Wheel => {
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                p.circle_filled(at(0.5 + 0.38 * a.cos(), 0.5 + 0.38 * a.sin()), r.width() * 0.085, color);
            }
            line(&[(0.5, 0.36), (0.5, 0.64)]);
            line(&[(0.36, 0.5), (0.64, 0.5)]);
        }
        Icon::Close => {
            line(&[(0.18, 0.18), (0.82, 0.82)]);
            line(&[(0.82, 0.18), (0.18, 0.82)]);
        }
        Icon::Back => {
            line(&[(0.9, 0.5), (0.1, 0.5)]);
            line(&[(0.45, 0.14), (0.1, 0.5), (0.45, 0.86)]);
        }
        Icon::Focus => {
            for (x, y) in [(0.08, 0.08), (0.92, 0.08), (0.92, 0.92), (0.08, 0.92)] {
                let (dx, dy) = (if x < 0.5 { 0.24 } else { -0.24 }, if y < 0.5 { 0.24 } else { -0.24 });
                line(&[(x + dx, y), (x, y), (x, y + dy)]);
            }
            p.circle_filled(at(0.5, 0.5), r.width() * 0.13, color);
        }
        Icon::Front | Icon::Side => {
            // The cube with the face that is looked at filled in.
            let face: [(f32, f32); 4] = if icon == Icon::Front { [(0.08, 0.27), (0.5, 0.48), (0.5, 0.94), (0.08, 0.73)] } else { [(0.5, 0.48), (0.92, 0.27), (0.92, 0.73), (0.5, 0.94)] };
            p.add(Shape::convex_polygon(face.iter().map(|(x, y)| at(*x, *y)).collect(), color.gamma_multiply(0.45), Stroke::NONE));
            closed(&[(0.5, 0.06), (0.92, 0.27), (0.92, 0.73), (0.5, 0.94), (0.08, 0.73), (0.08, 0.27)]);
            line(&[(0.08, 0.27), (0.5, 0.48), (0.92, 0.27)]);
            line(&[(0.5, 0.48), (0.5, 0.94)]);
        }
        Icon::Shade | Icon::Cel | Icon::Flat | Icon::XRay => {
            // A ball lit the way each mode lights the parts.
            let ball = arc(0.5, 0.5, 0.42, 0.42, 0.0, 360.0);
            let part = |from: f32, to: f32, k: f32| {
                let pts = arc(0.5, 0.5, 0.42, 0.42, from, to).iter().map(|(x, y)| at(*x, *y)).collect();
                p.add(Shape::convex_polygon(pts, color.gamma_multiply(k), Stroke::NONE));
            };
            match icon {
                Icon::Shade => {
                    for i in 0..5 {
                        part(45.0 - 82.0 + i as f32 * 12.0, 45.0 + 82.0 - i as f32 * 12.0, 0.2);
                    }
                }
                Icon::Cel => {
                    part(-45.0, 135.0, 0.45);
                    part(-5.0, 95.0, 0.6);
                }
                Icon::Flat => part(0.0, 360.0, 0.55),
                _ => {
                    line(&arc(0.5, 0.5, 0.42, 0.15, 0.0, 360.0));
                    line(&arc(0.5, 0.5, 0.15, 0.42, 0.0, 360.0));
                }
            }
            closed(&ball);
        }
        Icon::Shadow => {
            rect(0.2, 0.08, 0.66, 0.6);
            p.add(Shape::convex_polygon([(0.2, 0.6), (0.66, 0.6), (0.94, 0.88), (0.48, 0.88)].iter().map(|(x, y)| at(*x, *y)).collect(), color.gamma_multiply(0.5), Stroke::NONE));
        }
        Icon::Sun | Icon::Dusk => {
            let (cy, rays) = if icon == Icon::Sun { (0.5, 0..8) } else { (0.66, 4..9) };
            let around = if icon == Icon::Sun { arc(0.5, cy, 0.2, 0.2, 0.0, 360.0) } else { arc(0.5, cy, 0.22, 0.22, 180.0, 360.0) };
            line(&around);
            for i in rays {
                let a = (i as f32 * 45.0).to_radians();
                line(&[(0.5 + 0.33 * a.cos(), cy + 0.33 * a.sin()), (0.5 + 0.46 * a.cos(), cy + 0.46 * a.sin())]);
            }
            if icon == Icon::Dusk {
                line(&[(0.04, 0.68), (0.96, 0.68)]);
                line(&[(0.26, 0.86), (0.74, 0.86)]);
            }
        }
        Icon::Moon => {
            let mut pts = arc(0.5, 0.5, 0.4, 0.4, 7.9, 267.6);
            // The inner edge: a smaller circle biting the big one.
            pts.extend(arc(0.72, 0.3, 0.31, 0.31, 220.1, 55.3));
            closed(&pts);
        }
        Icon::Snow => {
            for i in 0..3 {
                let a = (i as f32 * 60.0 + 30.0).to_radians();
                let d = |k: f32, t: f32| (0.5 + k * a.cos() - t * a.sin(), 0.5 + k * a.sin() + t * a.cos());
                line(&[d(-0.44, 0.0), d(0.44, 0.0)]);
                for s in [-1.0, 1.0] {
                    line(&[d(s * 0.42, 0.13), d(s * 0.27, 0.0), d(s * 0.42, -0.13)]);
                }
            }
        }
        Icon::Rain | Icon::Fog => {
            // The same cloud, with drops or with layers of mist under it.
            let mut pts = arc(0.3, 0.42, 0.17, 0.17, 90.0, 270.0);
            pts.extend(arc(0.52, 0.32, 0.21, 0.21, 190.0, 340.0));
            pts.extend(arc(0.74, 0.43, 0.16, 0.16, 290.0, 450.0));
            closed(&pts);
            if icon == Icon::Rain {
                for x in [0.3, 0.52, 0.74] {
                    line(&[(x, 0.7), (x - 0.08, 0.92)]);
                }
            } else {
                line(&[(0.12, 0.74), (0.7, 0.74)]);
                line(&[(0.3, 0.9), (0.88, 0.9)]);
            }
        }
        Icon::Leaf => {
            closed(&[(0.14, 0.86), (0.16, 0.44), (0.44, 0.16), (0.88, 0.1), (0.84, 0.54), (0.56, 0.84)]);
            line(&[(0.14, 0.86), (0.62, 0.38)]);
        }
        Icon::Cactus => {
            closed(&[(0.4, 0.92), (0.4, 0.16), (0.5, 0.06), (0.6, 0.16), (0.6, 0.92)]);
            line(&[(0.4, 0.66), (0.18, 0.6), (0.18, 0.36)]);
            line(&[(0.6, 0.56), (0.82, 0.5), (0.82, 0.26)]);
        }
        Icon::Wave => {
            for y in [0.34, 0.58, 0.82] {
                let pts: Vec<(f32, f32)> = (0..=24).map(|i| (0.06 + 0.88 * i as f32 / 24.0, y - 0.09 * (i as f32 / 24.0 * 4.0 * std::f32::consts::PI).sin())).collect();
                line(&pts);
            }
        }
        Icon::Flower => {
            for i in 0..5 {
                let a = (i as f32 * 72.0 - 90.0).to_radians();
                closed(&arc(0.5 + 0.26 * a.cos(), 0.5 + 0.26 * a.sin(), 0.17, 0.17, 0.0, 360.0));
            }
            p.circle_filled(at(0.5, 0.5), r.width() * 0.09, color);
        }
        Icon::Planet => {
            closed(&arc(0.5, 0.5, 0.26, 0.26, 0.0, 360.0));
            let pts: Vec<(f32, f32)> = arc(0.0, 0.0, 0.48, 0.13, -36.0, 216.0).iter().map(|(x, y)| (0.5 + x * 0.94 + y * 0.34, 0.5 + y * 0.94 - x * 0.34)).collect();
            line(&pts);
        }
        Icon::Off => {
            closed(&arc(0.5, 0.5, 0.4, 0.4, 0.0, 360.0));
            line(&[(0.22, 0.78), (0.78, 0.22)]);
        }
        Icon::Note => {
            line(&[(0.36, 0.78), (0.36, 0.16), (0.86, 0.06), (0.86, 0.68)]);
            p.circle_filled(at(0.24, 0.79), r.width() * 0.14, color);
            p.circle_filled(at(0.74, 0.69), r.width() * 0.14, color);
        }
        Icon::Camera => {
            closed(&[(0.06, 0.28), (0.3, 0.28), (0.38, 0.14), (0.62, 0.14), (0.7, 0.28), (0.94, 0.28), (0.94, 0.84), (0.06, 0.84)]);
            p.circle_stroke(at(0.5, 0.55), r.width() * 0.17, s);
        }
        Icon::Material => {
            // A ball with a smaller one coming out of it.
            p.circle_stroke(at(0.5, 0.5), r.width() * 0.44, s);
            p.circle_stroke(at(0.40, 0.40), r.width() * 0.22, s);
            p.circle_filled(at(0.40, 0.40), r.width() * 0.10, color);
        }
        Icon::Speaker => {
            closed(&[(0.06, 0.36), (0.24, 0.36), (0.48, 0.14), (0.48, 0.86), (0.24, 0.64), (0.06, 0.64)]);
            line(&arc(0.5, 0.5, 0.2, 0.22, -50.0, 50.0));
            line(&arc(0.5, 0.5, 0.42, 0.42, -50.0, 50.0));
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(vec![at(0.24, 0.08), at(0.92, 0.5), at(0.24, 0.92)], color, Stroke::NONE));
        }
        Icon::Pause => {
            p.rect_filled(Rect::from_min_max(at(0.16, 0.1), at(0.4, 0.9)), 1.5, color);
            p.rect_filled(Rect::from_min_max(at(0.6, 0.1), at(0.84, 0.9)), 1.5, color);
        }
        Icon::Next | Icon::Prev => {
            let x = |v: f32| if icon == Icon::Next { v } else { 1.0 - v };
            p.add(Shape::convex_polygon(vec![at(x(0.1), 0.12), at(x(0.74), 0.5), at(x(0.1), 0.88)], color, Stroke::NONE));
            line(&[(x(0.86), 0.12), (x(0.86), 0.88)]);
        }
        Icon::Wire => {
            // A cube seen from a corner, all edges showing.
            closed(&[(0.5, 0.06), (0.9, 0.28), (0.9, 0.72), (0.5, 0.94), (0.1, 0.72), (0.1, 0.28)]);
            line(&[(0.1, 0.28), (0.5, 0.5), (0.9, 0.28)]);
            line(&[(0.5, 0.5), (0.5, 0.94)]);
        }
        Icon::PickPart => {
            // A model (the outer frame) with one of its parts picked out.
            rect(0.08, 0.08, 0.92, 0.92);
            tint(&[(0.3, 0.4), (0.66, 0.4), (0.66, 0.76), (0.3, 0.76)]);
            tint(&[(0.3, 0.4), (0.66, 0.4), (0.66, 0.76), (0.3, 0.76)]);
            rect(0.3, 0.4, 0.66, 0.76);
        }
        Icon::Mesh => {
            rect(0.18, 0.18, 0.82, 0.82);
            for (x, y) in [(0.18, 0.18), (0.82, 0.18), (0.82, 0.82), (0.18, 0.82)] {
                p.circle_filled(at(x, y), r.width() * 0.11, color);
            }
        }
    }
}
