//! Panels, windows and menus come in the way pieces do: they grow a little too
//! much and settle. Works on whole layers of the interface after they are
//! drawn, so nothing else has to know about it.

use eframe::egui::{self, emath::TSTransform, Id, LayerId, Order, Pos2, Rect, Vec2};
use std::collections::HashMap;

/// How long the way in takes, in seconds.
const LEN: f32 = 0.46;

#[derive(Clone, Copy)]
struct Pop {
    born: f64,
    /// How much smaller it starts.
    depth: f32,
    /// Last pass it was on screen.
    seen: u64,
    pivot: Pos2,
    /// Where it comes sliding from.
    from: Vec2,
    done: bool,
}

#[derive(Clone, Default)]
struct Pops(HashMap<Id, Pop>);

/// 0 at the start, 1 at the end and a bit over it on the way.
fn spring(t: f32) -> f32 {
    1.0 - (-5.2 * t).exp() * (8.6 * t).cos() * (1.0 - t)
}

/// The point that stays where it is while a panel grows: the edge of the
/// window it leans on, and its center otherwise.
fn lean(r: Rect, screen: Rect) -> (Pos2, Vec2) {
    let side = |lo: f32, hi: f32, from: f32, to: f32, near: f32| {
        let (a, b) = (lo - from < near, to - hi < near);
        match (a, b) {
            (true, false) => (lo, -1.0),
            (false, true) => (hi, 1.0),
            _ => ((lo + hi) * 0.5, 0.0),
        }
    };
    let (x, dx) = side(r.left(), r.right(), screen.left(), screen.right(), 40.0);
    let (y, dy) = side(r.top(), r.bottom(), screen.top(), screen.bottom(), 40.0);
    // The bars go up and down, the side panels sideways, however tall.
    let (y, dy) = if dx != 0.0 && r.height() > r.width() { (r.center().y, 0.0) } else { (y, dy) };
    let from = if dy != 0.0 { Vec2::new(0.0, dy) } else { Vec2::new(dx, 0.0) };
    (Pos2::new(x, y), from * 16.0)
}

fn placed(p: &Pop, t: f32) -> TSTransform {
    let k = spring(t);
    let scale = 1.0 - p.depth * (1.0 - k);
    TSTransform::new(p.pivot.to_vec2() * (1.0 - scale) + p.from * (p.depth / 0.18) * (1.0 - k), scale)
}

/// A light bounce for a panel that is already there and now shows something else.
pub fn nudge(ctx: &egui::Context, id: Id) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        if let Some(p) = d.get_temp_mut_or_default::<Pops>(Id::NULL).0.get_mut(&id).filter(|p| p.done) {
            (p.born, p.depth, p.done) = (now, 0.035, false);
        }
    });
}

/// To be called once everything was drawn. `slow`: how many times longer than
/// usual the animations take.
pub fn run(ctx: &egui::Context, on: bool, slow: f32) {
    let (now, mouse, screen) = ctx.input(|i| (i.time, i.pointer.latest_pos(), i.screen_rect()));
    let pass = ctx.cumulative_pass_nr();
    // These come in by themselves.
    let own = [Id::new("wheel"), Id::new("photo_bar")];
    let shown: Vec<(LayerId, Rect)> = ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|l| matches!(l.order, Order::Middle | Order::Foreground | Order::Tooltip) && !own.contains(&l.id))
            .filter_map(|l| Some((l, m.area_rect(l.id)?)))
            .collect()
    });
    let mut moves = Vec::new();
    ctx.data_mut(|d| {
        let pops = &mut d.get_temp_mut_or_default::<Pops>(Id::NULL).0;
        for (l, r) in shown {
            // On the first pass there is no size yet.
            if r.width() < 1.0 || r.height() < 1.0 {
                continue;
            }
            let fresh = pops.get(&l.id).map_or(true, |p| pass > p.seen + 2);
            if fresh {
                let menu = l.order != Order::Middle && l.id != Id::new("toast") && l.id != Id::new("command_search");
                // Menus open from the mouse.
                let (pivot, from) = match mouse.filter(|_| menu) {
                    Some(m) => (r.clamp(m), Vec2::ZERO),
                    None => lean(r, screen),
                };
                pops.insert(l.id, Pop { born: now, depth: if l.order == Order::Tooltip { 0.10 } else { 0.18 }, seen: pass, pivot, from, done: !on });
            }
            let Some(p) = pops.get_mut(&l.id) else { continue };
            p.seen = pass;
            if p.done {
                continue;
            }
            if p.depth < 0.1 && l.order == Order::Middle {
                (p.pivot, _) = lean(r, screen);
                p.from = Vec2::ZERO;
            }
            let t = (now - p.born) as f32 / (LEN * slow).max(0.01);
            p.done = !on || t >= 1.0;
            moves.push((l, if p.done { TSTransform::IDENTITY } else { placed(p, t.max(0.0)) }));
        }
        pops.retain(|_, p| pass <= p.seen + 600);
    });
    let busy = moves.iter().any(|m| m.1 != TSTransform::IDENTITY);
    for (l, t) in moves {
        ctx.set_transform_layer(l, t);
    }
    if busy {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_past_the_end_and_stops_there() {
        assert!(spring(0.0).abs() < 1e-6 && (spring(1.0) - 1.0).abs() < 1e-6);
        let top = (0..100).map(|i| spring(i as f32 / 100.0)).fold(0.0, f32::max);
        assert!(top > 1.05 && top < 1.2, "{top}");
    }

    #[test]
    fn panels_grow_from_the_edge_they_lean_on() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0));
        let props = Rect::from_min_max(Pos2::new(712.0, 58.0), Pos2::new(988.0, 788.0));
        let (pivot, from) = lean(props, screen);
        assert!(pivot.x == 988.0 && from.x > 0.0 && from.y == 0.0);
        let dock = Rect::from_min_max(Pos2::new(300.0, 740.0), Pos2::new(700.0, 788.0));
        let (pivot, from) = lean(dock, screen);
        assert!(pivot == Pos2::new(500.0, 788.0) && from.y > 0.0);
        // The point it grows from stays where it is.
        let p = Pop { born: 0.0, depth: 0.18, seen: 0, pivot, from: Vec2::ZERO, done: false };
        assert!((placed(&p, 0.1) * pivot - pivot).length() < 1e-3);
    }

    #[test]
    fn a_panel_bounces_in_once() {
        let ctx = egui::Context::default();
        let layer = LayerId::new(Order::Middle, Id::new("panel"));
        let frame = |t: f64, show: bool| {
            let _ = ctx.run(egui::RawInput { time: Some(t), screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(500.0))), ..Default::default() }, |ctx| {
                if show {
                    egui::Area::new(Id::new("panel")).fixed_pos(Pos2::new(200.0, 200.0)).show(ctx, |ui| ui.label("hello"));
                }
                run(ctx, true, 1.0);
            });
            ctx.layer_transform_to_global(layer).map_or(1.0, |t| t.scaling)
        };
        assert!((0..4).map(|i| frame(1.0 + i as f64 * 0.016, true)).fold(1.0, f32::min) < 0.95);
        frame(2.0, true);
        assert_eq!(frame(2.1, true), 1.0);
        // Gone and back again: once more.
        for i in 0..5 {
            frame(3.0 + i as f64 * 0.016, false);
        }
        assert!((0..4).map(|i| frame(4.0 + i as f64 * 0.016, true)).fold(1.0, f32::min) < 0.95);
    }
}
