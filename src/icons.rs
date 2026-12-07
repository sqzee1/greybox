//! Vector icons drawn with the painter (no images or extra fonts).

use eframe::egui::{self, pos2, Color32, Rect, Shape, Stroke};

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
    Pillar,
    Door,
    Window,
    Union,
    Negate,
    Separate,
    Model,
    Folder,
    Ungroup,
    Mesh,
    Preset,
    Cylinder,
    Triangle,
    Hexagon,
    Cone,
    Pyramid,
    Sphere,
    Grid,
    Angle,
    Collide,
    Search,
    Plus,
    Export,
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
        Icon::Pillar => {
            rect(0.36, 0.06, 0.64, 0.92);
            line(&[(0.18, 0.92), (0.82, 0.92)]);
            line(&[(0.24, 0.06), (0.76, 0.06)]);
        }
        Icon::Door => {
            line(&[(0.2, 0.94), (0.2, 0.08), (0.8, 0.08), (0.8, 0.94)]);
            line(&[(0.06, 0.94), (0.94, 0.94)]);
            p.circle_filled(at(0.64, 0.55), r.width() * 0.07, color);
        }
        Icon::Window => {
            rect(0.1, 0.18, 0.9, 0.82);
            line(&[(0.5, 0.18), (0.5, 0.82)]);
            line(&[(0.1, 0.5), (0.9, 0.5)]);
        }
        Icon::Union => closed(&[(0.08, 0.08), (0.6, 0.08), (0.6, 0.4), (0.92, 0.4), (0.92, 0.92), (0.4, 0.92), (0.4, 0.6), (0.08, 0.6)]),
        Icon::Negate => {
            rect(0.1, 0.1, 0.9, 0.9);
            line(&[(0.3, 0.5), (0.7, 0.5)]);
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
        Icon::Cylinder => {
            let top = arc(0.5, 0.24, 0.36, 0.15, 0.0, 360.0);
            tint(&top);
            closed(&top);
            line(&arc(0.5, 0.76, 0.36, 0.15, 0.0, 180.0));
            line(&[(0.14, 0.24), (0.14, 0.76)]);
            line(&[(0.86, 0.24), (0.86, 0.76)]);
        }
        Icon::Triangle => {
            // A triangular prism lying down, its triangle facing the viewer.
            tint(&[(0.06, 0.88), (0.62, 0.88), (0.34, 0.36)]);
            closed(&[(0.06, 0.88), (0.62, 0.88), (0.34, 0.36)]);
            line(&[(0.34, 0.36), (0.66, 0.12), (0.94, 0.64), (0.62, 0.88)]);
        }
        Icon::Hexagon => {
            let top = [(0.28, 0.12), (0.72, 0.12), (0.94, 0.28), (0.72, 0.44), (0.28, 0.44), (0.06, 0.28)];
            tint(&top);
            closed(&top);
            line(&[(0.06, 0.28), (0.06, 0.7), (0.28, 0.86), (0.72, 0.86), (0.94, 0.7), (0.94, 0.28)]);
            line(&[(0.28, 0.44), (0.28, 0.86)]);
            line(&[(0.72, 0.44), (0.72, 0.86)]);
        }
        Icon::Cone => {
            let mut body = vec![(0.5, 0.08)];
            body.extend(arc(0.5, 0.76, 0.38, 0.15, 0.0, 180.0));
            tint(&body);
            closed(&body);
        }
        Icon::Pyramid => {
            tint(&[(0.5, 0.08), (0.46, 0.92), (0.06, 0.7)]);
            closed(&[(0.5, 0.08), (0.94, 0.66), (0.46, 0.92), (0.06, 0.7)]);
            line(&[(0.5, 0.08), (0.46, 0.92)]);
        }
        Icon::Sphere => {
            let round = arc(0.5, 0.5, 0.42, 0.42, 0.0, 360.0);
            tint(&round);
            closed(&round);
            line(&arc(0.5, 0.5, 0.42, 0.15, 0.0, 180.0));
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
        Icon::Mesh => {
            rect(0.18, 0.18, 0.82, 0.82);
            for (x, y) in [(0.18, 0.18), (0.82, 0.18), (0.82, 0.82), (0.18, 0.82)] {
                p.circle_filled(at(x, y), r.width() * 0.11, color);
            }
        }
    }
}
