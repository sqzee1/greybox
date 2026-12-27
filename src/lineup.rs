//! Lining up what is already there: sides, middles and heights of the
//! selection, the same distance between its parts, and dropping it on what is
//! below. The last thing selected is the one that stays.

use crate::app::App;
use crate::panels;
use crate::scene::*;
use crate::snap::{Gap, Targets};
use crate::theme::Theme;
use crate::viewport::{AxisKind, Drag, In, Vp, AXIS_COLORS, HOT};
use eframe::egui::{self, vec2, Color32, FontId, Rect, Sense, Stroke};
use glam::Vec3;

/// One of the things selected: its parts and the box around them.
struct Item {
    parts: Vec<Id>,
    lo: Vec3,
    hi: Vec3,
}

impl Item {
    /// Its low side, middle or high side.
    fn at(&self, axis: usize, side: i8) -> f32 {
        match side {
            -1 => self.lo[axis],
            0 => (self.lo[axis] + self.hi[axis]) * 0.5,
            _ => self.hi[axis],
        }
    }
}

/// How far each of these, given as low and high side, has to go for all of
/// them to be equally apart. The first and the last one stay.
fn spread(b: &[(f32, f32)]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..b.len()).collect();
    order.sort_by(|x, y| (b[*x].0 + b[*x].1).total_cmp(&(b[*y].0 + b[*y].1)));
    let mut out = vec![0.0; b.len()];
    let (Some(first), Some(last)) = (order.first(), order.last()) else { return out };
    let filled: f32 = b.iter().map(|s| s.1 - s.0).sum();
    let gap = (b[*last].1 - b[*first].0 - filled) / (b.len() as f32 - 1.0).max(1.0);
    let mut at = b[*first].0;
    for i in order {
        out[i] = at - b[i].0;
        at += b[i].1 - b[i].0 + gap;
    }
    out
}

impl App {
    fn items(&self) -> Vec<Item> {
        // In the order they were selected.
        let tops = self.scene.top_level(&self.sel);
        let mut order: Vec<Id> = self.sel.iter().copied().filter(|s| tops.contains(s)).collect();
        order.dedup();
        order
            .into_iter()
            .filter_map(|id| {
                let mut parts = Vec::new();
                self.scene.parts_under(id, &mut parts);
                let (lo, hi) = self.scene.bounds(&parts)?;
                Some(Item { parts, lo, hi })
            })
            .collect()
    }

    /// Puts the side (-1 low, 0 middle, 1 high) of everything selected where
    /// the one of the last thing selected is. On its own, it goes to what is
    /// below it.
    pub fn line_up(&mut self, axis: usize, side: i8, now: f64) {
        let items = self.items();
        let Some(last) = items.last() else { return };
        let before = self.scene.clone();
        let (to, rest) = if items.len() > 1 {
            (last.at(axis, side), &items[..items.len() - 1])
        } else {
            let Some((lo, hi)) = self.below(last) else {
                self.say(tr!("There is nothing below it to line up with.", "Não há nada embaixo dela para alinhar."), true, now);
                return;
            };
            (Item { parts: Vec::new(), lo, hi }.at(axis, side), &items[..])
        };
        let moves: Vec<(Vec<Id>, Vec3)> = rest.iter().map(|i| (i.parts.clone(), Vec3::AXES[axis] * (to - i.at(axis, side)))).collect();
        self.put_moves(before, moves);
    }

    /// Leaves the same distance between everything selected.
    pub fn space_out(&mut self, axis: usize) {
        let items = self.items();
        let b: Vec<(f32, f32)> = items.iter().map(|i| (i.lo[axis], i.hi[axis])).collect();
        let before = self.scene.clone();
        let moves = items.iter().zip(spread(&b)).map(|(i, d)| (i.parts.clone(), Vec3::AXES[axis] * d)).collect();
        self.put_moves(before, moves);
    }

    /// Everything selected goes down, or up, to rest on what is below it.
    pub fn drop_down(&mut self, now: f64) {
        let mut items = self.items();
        items.sort_by(|a, b| a.lo.y.total_cmp(&b.lo.y));
        let before = self.scene.clone();
        let mut moves = Vec::new();
        for i in &items {
            let top = self.floor_under(i);
            moves.push((i.parts.clone(), Vec3::Y * (top - i.lo.y)));
        }
        if moves.iter().all(|m| m.1.length() < 1e-4) {
            self.say(tr!("It is already resting there.", "Já está apoiada."), false, now);
            return;
        }
        self.put_moves(before, moves);
    }

    fn put_moves(&mut self, before: Scene, moves: Vec<(Vec<Id>, Vec3)>) {
        let mut ids = Vec::new();
        for (parts, d) in moves.into_iter().filter(|m| m.1.length() > 1e-5) {
            self.shift_parts(&parts, d);
            ids.extend(parts);
        }
        if ids.is_empty() {
            return;
        }
        self.glide_from(&before, &ids);
        let now = self.now;
        self.landed(&ids, now);
        self.scene_changed_from(before);
        self.sound(crate::audio::Sfx::Snap, 1.0);
    }

    /// The height of what is right under it, touched at any of a few points.
    fn floor_under(&self, i: &Item) -> f32 {
        let mut top: f32 = 0.0;
        let mut any = false;
        for x in [0.02, 0.25, 0.5, 0.75, 0.98] {
            for z in [0.02, 0.25, 0.5, 0.75, 0.98] {
                let p = Vec3::new(i.lo.x + (i.hi.x - i.lo.x) * x, i.lo.y + 0.05, i.lo.z + (i.hi.z - i.lo.z) * z);
                if let Some(h) = self.pick(p, Vec3::NEG_Y, true) {
                    top = if any { top.max(h.point.y) } else { h.point.y };
                    any = true;
                }
            }
        }
        // Below the ground with nothing there, it comes up to it.
        top
    }

    /// The box of the part it stands on.
    fn below(&self, i: &Item) -> Option<(Vec3, Vec3)> {
        let c = (i.lo + i.hi) * 0.5;
        let h = self.pick(Vec3::new(c.x, i.lo.y + 0.05, c.z), Vec3::NEG_Y, true)?;
        self.scene.part(h.id).map(Part::aabb)
    }

    // ---- distances ---------------------------------------------------------------

    /// What is being moved, stretched or drawn: how far it is from the parts
    /// around, on the axes it goes along.
    pub fn measure_gaps(&mut self, inp: &In) {
        let _t = crate::clock::span("gaps");
        self.gaps.clear();
        if !self.cfg.guides || !self.cfg.distances || inp.mods.alt {
            return;
        }
        let flat = if self.cam.is_ortho() {
            let f = self.cam.forward();
            [0, 1, 2].map(|i| f[i].abs() < 0.5)
        } else {
            [true, false, true]
        };
        let all = if matches!(self.drag, Drag::Draw { .. }) { Some(self.targets_all()) } else { None };
        let around = |b: Option<(Vec3, Vec3)>| b.filter(|b| b.0.is_finite() && b.1.is_finite());
        let found = match &self.drag {
            Drag::Free { pushed: true, starts, targets, .. } if self.follow.is_none() => {
                let ids: Vec<Id> = starts.iter().map(|s| s.id).collect();
                around(self.scene.bounds(&ids)).map(|b| (b, targets.clone(), flat))
            }
            Drag::Axis(d) if d.pushed && d.kind != AxisKind::Rotate && self.follow.is_none() => {
                let ids: Vec<Id> = d.starts.iter().map(|s| s.id).collect();
                let on = [0, 1, 2].map(|i| d.dir[i].abs() > 0.999);
                around(self.scene.bounds(&ids)).map(|b| (b, d.targets.clone(), on))
            }
            Drag::Draw { .. } if !self.preview.is_empty() => {
                let b = self.preview.iter().map(Part::aabb).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
                around(b).and_then(|b| all.map(|t| (b, t, flat)))
            }
            Drag::None if self.modal.is_some() && self.follow.is_none() => self.modal_moving().and_then(|(ids, targets)| {
                around(self.scene.bounds(&ids)).map(|b| (b, targets, [true; 3]))
            }),
            _ => None,
        };
        if let Some(((lo, hi), t, axes)) = found {
            self.gaps = t.gaps(lo, hi, axes);
        } else if matches!(self.drag, Drag::None) && self.modal.is_none() && self.edit.is_none() && !self.tool.is_layout() && self.open_sel.is_none() {
            self.gaps = self.still_gaps();
        }
    }

    /// Nothing is moving: how far what is selected is from the part under the
    /// mouse or, without one, from what is around it.
    fn still_gaps(&mut self) -> Vec<Gap> {
        let parts = self.selected_parts();
        let me = self.scene.bounds(&parts).filter(|b| b.0.is_finite() && b.1.is_finite());
        let Some(me) = me else { return Vec::new() };
        if let Some(id) = self.hover.filter(|id| self.scene.exists(*id)) {
            let mut under = Vec::new();
            self.scene.parts_under(id, &mut under);
            if !under.is_empty() && !under.iter().any(|id| parts.contains(id)) {
                if let Some(it) = self.scene.bounds(&under) {
                    return apart(me, it);
                }
            }
        }
        if let Some(g) = &self.rest_gaps {
            return g.clone();
        }
        let around: Vec<(Vec3, Vec3)> = self.flat.iter().filter(|f| f.pickable && !f.selected).filter_map(|f| self.scene.part(f.id)).filter(|p| !p.negative).map(Part::aabb).collect();
        let near = Targets::boxes(&around).gaps(me.0, me.1, [true, false, true]);
        let g = rest_gaps(me, near, &around);
        self.rest_gaps = Some(g.clone());
        g
    }

    pub fn paint_gaps(&self, p: &egui::Painter, v: &Vp, t: &Theme) {
        for g in &self.gaps {
            let (Some(a), Some(b)) = (v.project(g.a), v.project(g.b)) else { continue };
            let c = if g.even { HOT } else { t.accent };
            paint_gap(p, a, b, &format!("{}{}", if g.even { "= " } else { "" }, crate::ruler::num(g.len())), c, t);
        }
    }

    // ---- the panel ---------------------------------------------------------------

    /// Buttons that line up what is selected.
    pub fn align_section(&mut self, ui: &mut egui::Ui, t: &Theme) {
        let many = self.scene.top_level(&self.sel).len();
        if !self.fold(ui, t, "align", tr!("ALIGN", "ALINHAR"), true) {
            return;
        }
        let now = self.now;
        let sides = [
            [tr!("Left sides", "Lados esquerdos"), tr!("Middles", "Meios"), tr!("Right sides", "Lados direitos")],
            [tr!("Bases", "Bases"), tr!("Middles", "Meios"), tr!("Tops (same height)", "Topos (mesma altura)")],
            [tr!("Backs", "Fundos"), tr!("Middles", "Meios"), tr!("Fronts", "Frentes")],
        ];
        for axis in [0, 1, 2] {
            if many == 1 && axis == 1 {
                // On what is below, it rests: that is the button under these.
                continue;
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                panels::field_label(ui, egui::RichText::new(["X", "Y", "Z"][axis]).size(12.5).strong(), Some(18.0), AXIS_COLORS[axis]);
                for side in [-1i8, 0, 1] {
                    if align_btn(ui, t, axis, Some(side), true).on_hover_text(sides[axis][(side + 1) as usize]).clicked() {
                        self.line_up(axis, side, now);
                    }
                }
                if many > 1 {
                    let tip = tr!("Same distance between them (three or more)", "Mesma distância entre elas (três ou mais)");
                    if align_btn(ui, t, axis, None, many > 2).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                        self.space_out(axis);
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            let key = self.keys.text(crate::keys::Cmd::DropDown);
            if ui.button(tr!("Rest on what is below", "Apoiar no que está embaixo")).on_hover_text(key).clicked() {
                self.drop_down(now);
            }
        });
        let note = if many > 1 {
            tr!("The last one selected stays where it is.", "A última selecionada fica parada.")
        } else {
            tr!("Lines up with the part it stands on.", "Alinha com a peça em que está apoiada.")
        };
        ui.label(egui::RichText::new(note).size(11.0).color(t.text_dim));
    }
}

type Bounds = (Vec3, Vec3);

/// Farther than this from an edge it says nothing.
const FAR: f32 = 80.0;

/// The stretch of an axis between `from` and `to`, at the height `y` and in
/// the middle of `mid` on the other side.
fn stretch(i: usize, from: f32, to: f32, y: f32, mid: f32) -> Option<Gap> {
    let mut a = Vec3::splat(mid);
    a.y = y + 0.04;
    let mut b = a;
    (a[i], b[i]) = (from.min(to), from.max(to));
    ((to - from).abs() > 0.01 && (to - from).abs() <= FAR).then_some(Gap { a, b, even: false })
}

/// Does `a` stand on `b`?
fn stands(a: &Bounds, b: &Bounds) -> bool {
    (a.0.y - b.1.y).abs() < 0.06 && [0, 2].iter().all(|i| a.0[*i] < b.1[*i] - 0.01 && a.1[*i] > b.0[*i] + 0.01)
}

/// Is `a` over `b` and nowhere past its edges?
fn within(a: &Bounds, b: &Bounds) -> bool {
    stands(a, b) && [0, 2].iter().all(|i| a.0[*i] > b.0[*i] - 0.01 && a.1[*i] < b.1[*i] + 0.01)
}

/// The distances around something that is still: to its neighbors, from its
/// sides to the edges of what it stands on, and from what stands on it to its
/// own edges.
fn rest_gaps(me: Bounds, near: Vec<Gap>, around: &[Bounds]) -> Vec<Gap> {
    let mut out = near;
    let area = |b: &Bounds| (b.1.x - b.0.x) * (b.1.z - b.0.z);
    if let Some(base) = around.iter().filter(|b| within(&me, b)).min_by(|a, b| area(a).total_cmp(&area(b))) {
        for i in [0, 2] {
            let j = 2 - i;
            let mid = (me.0[j] + me.1[j]) * 0.5;
            for (side, edge, low) in [(me.0[i], base.0[i], true), (me.1[i], base.1[i], false)] {
                // A neighbor in between says it already.
                let taken = out.iter().any(|g| {
                    let on = (g.a - g.b).abs();
                    on[i] > on[j] && (if low { g.b[i] } else { g.a[i] } - side).abs() < 0.02 && g.a.distance(g.b) <= (side - edge).abs() + 0.01
                });
                if !taken {
                    out.extend(stretch(i, side, edge, me.0.y, mid));
                }
            }
        }
    }
    // The one closest to each edge.
    let on_me: Vec<&Bounds> = around.iter().filter(|b| within(b, &me)).collect();
    for i in [0, 2] {
        let j = 2 - i;
        for low in [true, false] {
            let d = |b: &Bounds| if low { b.0[i] - me.0[i] } else { me.1[i] - b.1[i] };
            if let Some(b) = on_me.iter().filter(|b| d(b) > 0.01).min_by(|a, b| d(a).total_cmp(&d(b))) {
                let mid = (b.0[j] + b.1[j]) * 0.5;
                out.extend(if low { stretch(i, me.0[i], b.0[i], me.1.y, mid) } else { stretch(i, b.1[i], me.1[i], me.1.y, mid) });
            }
        }
    }
    out
}

/// How far two boxes are from each other: the space between them or, when one
/// stands on the other or they touch, between their sides.
fn apart(a: Bounds, b: Bounds) -> Vec<Gap> {
    let mut out = Vec::new();
    // The middle of what they share, or of what is between them.
    let mid = Vec3::from_array(std::array::from_fn(|i| {
        let (lo, hi) = (a.0[i].max(b.0[i]), a.1[i].min(b.1[i]));
        (lo + hi) * 0.5
    }));
    for i in 0..3 {
        let (from, to) = if b.0[i] >= a.1[i] { (a.1[i], b.0[i]) } else { (b.1[i], a.0[i]) };
        if to - from > 0.01 {
            let (mut p, mut q) = (mid, mid);
            (p[i], q[i]) = (from, to);
            out.push(Gap { a: p, b: q, even: false });
        }
    }
    if out.is_empty() {
        let small = if (a.1 - a.0).element_product() <= (b.1 - b.0).element_product() { a } else { b };
        let y = if stands(&a, &b) { b.1.y } else if stands(&b, &a) { a.1.y } else { a.1.y.max(b.1.y) };
        for i in [0, 2] {
            let j = 2 - i;
            let m = (small.0[j] + small.1[j]) * 0.5;
            for (p, q) in [(a.0[i], b.0[i]), (a.1[i], b.1[i])] {
                let mut s = Vec3::splat(m);
                s.y = y + 0.04;
                let mut e = s;
                (s[i], e[i]) = (p.min(q), p.max(q));
                if e[i] - s[i] > 0.01 {
                    out.push(Gap { a: s, b: e, even: false });
                }
            }
        }
    }
    out
}

/// A distance on the screen: a line with ends, and the number in the middle.
pub fn paint_gap(p: &egui::Painter, a: egui::Pos2, b: egui::Pos2, text: &str, c: Color32, t: &Theme) {
    let d = b - a;
    if d.length() < 6.0 {
        return;
    }
    let n = d.normalized().rot90() * 5.0;
    let under = Stroke::new(3.5_f32, t.window.gamma_multiply(0.55));
    let s = Stroke::new(1.5_f32, c);
    for s in [under, s] {
        p.line_segment([a, b], s);
        p.line_segment([a - n, a + n], s);
        p.line_segment([b - n, b + n], s);
    }
    let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(11.5), if c == HOT { Color32::from_rgb(30, 24, 8) } else { Color32::WHITE });
    let mut r = Rect::from_center_size(a + d * 0.5, galley.size() + vec2(10.0, 4.0));
    if d.length() < r.width() + 14.0 {
        // No room for it on the line: beside it.
        let side = d.normalized().rot90();
        let side = if side.y > 0.0 { -side } else { side };
        r = r.translate(side * (r.height() * 0.5 + r.width() * 0.5 * side.x.abs() + 6.0));
    }
    p.rect_filled(r, 6.0, c);
    p.galley(r.center() - galley.size() * 0.5, galley, Color32::WHITE);
}

/// A button with a picture of two bars against a line; three of them and the
/// same gap when there is no `side`.
fn align_btn(ui: &mut egui::Ui, t: &Theme, axis: usize, side: Option<i8>, on: bool) -> egui::Response {
    let (r, resp) = ui.add_enabled_ui(on, |ui| ui.allocate_exact_size(vec2(34.0, 24.0), Sense::click())).inner;
    let c = if !on {
        t.text_dim.gamma_multiply(0.4)
    } else if resp.hovered() {
        t.accent
    } else {
        t.text
    };
    let back = if resp.hovered() && on { t.hover } else { t.field };
    let p = ui.painter();
    p.rect_filled(r, 6.0, back);
    // Drawn for the X axis; heights are the same picture standing up.
    let up = axis == 1;
    let at = |x: f32, y: f32| r.center() + if up { vec2(y, -x) } else { vec2(x, y) };
    let bar = |x0: f32, x1: f32, y: f32, h: f32| p.rect_filled(Rect::from_two_pos(at(x0, y - h), at(x1, y + h)), 1.0, c.gamma_multiply(0.85));
    match side {
        Some(s) => {
            let x = s as f32 * 8.0;
            p.line_segment([at(x, -8.0), at(x, 8.0)], Stroke::new(1.4_f32, t.accent));
            for (len, y) in [(12.0, -3.6), (7.0, 3.6)] {
                let x0 = match s {
                    -1 => x + 1.5,
                    0 => -len * 0.5,
                    _ => x - 1.5 - len,
                };
                bar(x0, x0 + len, y, 2.0);
            }
        }
        None => {
            for x in [-8.0, 0.0, 8.0] {
                bar(x - 1.6, x + 1.6, 0.0, 6.5);
            }
            for x in [-4.0, 4.0] {
                p.line_segment([at(x - 2.0, 0.0), at(x + 2.0, 0.0)], Stroke::new(1.2_f32, t.accent));
            }
        }
    }
    resp
}

impl Gap {
    pub fn len(&self) -> f32 {
        self.a.distance(self.b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreading_leaves_the_same_gap() {
        // Out of order on purpose.
        let b = [(20.0, 24.0), (0.0, 2.0), (3.0, 9.0)];
        let d = spread(&b);
        assert_eq!((d[0], d[1]), (0.0, 0.0));
        let mid = (b[2].0 + d[2], b[2].1 + d[2]);
        assert!(((mid.0 - 2.0) - (20.0 - mid.1)).abs() < 1e-4, "{mid:?}");
    }
}
