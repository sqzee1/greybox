//! The color of a part: a single one, several along one of its sides, or none,
//! which leaves its material as it is. And the controls that pick it, the same
//! in the options bar and in the properties.

use crate::app::App;
use crate::audio::Sfx;
use crate::materials::Surface;
use crate::panels::{self, rgb, semi};
use crate::scene::*;
use crate::theme::Theme;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

/// Colors along one of the sides of a part, as the ones of Roblox.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Gradient {
    /// Where each color is, from 0 to 1, in order.
    pub stops: Vec<(f32, [u8; 3])>,
    /// 0, 1, 2: along the width, the height or the depth of the part.
    pub axis: u8,
}

/// As many as a ColorSequence takes.
const MOST: usize = 20;

fn lerp(a: [u8; 3], b: [u8; 3], k: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k + 0.5) as u8)
}

impl Gradient {
    pub fn new(c: [u8; 3], axis: u8) -> Gradient {
        // To a darker one, or to a lighter one when it is already dark.
        let light = c.iter().map(|v| *v as u32).sum::<u32>() > 330;
        let to = if light { lerp(c, [20, 22, 34], 0.72) } else { lerp(c, [255; 3], 0.75) };
        Gradient { stops: vec![(0.0, c), (1.0, to)], axis }
    }

    pub fn axis(&self) -> usize {
        self.axis.min(2) as usize
    }

    pub fn at(&self, t: f32) -> [u8; 3] {
        let Some(i) = self.stops.iter().position(|s| s.0 > t) else { return self.stops.last().map_or(DEFAULT_COLOR, |s| s.1) };
        if i == 0 {
            return self.stops[0].1;
        }
        let (a, b) = (self.stops[i - 1], self.stops[i]);
        lerp(a.1, b.1, (t - a.0) / (b.0 - a.0).max(1e-6))
    }

    /// The color all of it together looks like.
    pub fn middle(&self) -> [u8; 3] {
        let mut sum = [0.0; 3];
        const N: usize = 32;
        for i in 0..N {
            let c = self.at((i as f32 + 0.5) / N as f32);
            (0..3).for_each(|k| sum[k] += c[k] as f32);
        }
        sum.map(|v| (v / N as f32 + 0.5) as u8)
    }

    pub fn flipped(&self) -> Gradient {
        Gradient { stops: self.stops.iter().rev().map(|(t, c)| (1.0 - t, *c)).collect(), axis: self.axis }
    }

    fn sort(&mut self) {
        self.stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    /// The stretches between its colors: from, to and the color at each end.
    pub fn bands(&self) -> Vec<(f32, f32, [u8; 3], [u8; 3])> {
        let mut out = Vec::with_capacity(self.stops.len() + 1);
        let mut last = (0.0, self.stops.first().map_or(DEFAULT_COLOR, |s| s.1));
        for s in self.stops.iter().copied().chain([(1.0, self.stops.last().map_or(DEFAULT_COLOR, |s| s.1))]) {
            if s.0 > last.0 + 1e-5 {
                out.push((last.0, s.0, last.1, s.1));
            }
            last = s;
        }
        out
    }

    /// Cuts a polygon of a mesh (its sides go from -0.5 to 0.5) where the
    /// colors change and gives each piece with the color of its corners.
    pub fn cut(&self, bands: &[(f32, f32, [u8; 3], [u8; 3])], ring: &[Vec3], mut f: impl FnMut(&[Vec3], &[[u8; 3]])) {
        let ax = self.axis();
        let t = |p: &Vec3| p[ax] + 0.5;
        let (lo, hi) = ring.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(t(p)), b.max(t(p))));
        let (mut pts, mut cols, mut tmp) = (Vec::with_capacity(8), Vec::with_capacity(8), Vec::with_capacity(8));
        let n = bands.len();
        for (i, (from, to, a, b)) in bands.iter().enumerate() {
            // What is past the ends takes the color of the end.
            let (from_, to_) = (if i == 0 { f32::MIN } else { *from }, if i + 1 == n { f32::MAX } else { *to });
            let flat = hi - lo < 1e-6;
            if hi < from_ || lo > to_ || (!flat && (hi <= from_ || lo >= to_)) || (flat && i > 0 && lo <= from_) {
                continue;
            }
            pts.clear();
            pts.extend_from_slice(ring);
            for (limit, keep_low) in [(from_, false), (to_, true)] {
                if (keep_low && hi <= limit) || (!keep_low && lo >= limit) {
                    continue;
                }
                tmp.clear();
                for k in 0..pts.len() {
                    let (p, q): (Vec3, Vec3) = (pts[k], pts[(k + 1) % pts.len()]);
                    let inside = |v: &Vec3| if keep_low { t(v) <= limit } else { t(v) >= limit };
                    if inside(&p) {
                        tmp.push(p);
                    }
                    if inside(&p) != inside(&q) {
                        // From the same end on both sides of an edge, so the
                        // two faces that share it meet at the same point.
                        let (x, y) = if t(&p) < t(&q) { (p, q) } else { (q, p) };
                        let mut m = x + (y - x) * ((limit - t(&x)) / (t(&y) - t(&x)));
                        m[ax] = limit - 0.5;
                        tmp.push(m);
                    }
                }
                std::mem::swap(&mut pts, &mut tmp);
            }
            if pts.len() < 3 {
                continue;
            }
            cols.clear();
            cols.extend(pts.iter().map(|p| lerp(*a, *b, ((t(p) - from) / (to - from)).clamp(0.0, 1.0))));
            f(&pts, &cols);
        }
    }
}

/// What was picked in the controls of the color.
#[derive(Clone, PartialEq, Debug)]
pub enum Pick {
    Color([u8; 3]),
    Gradient(Gradient),
    /// The material as it is.
    None,
}

/// How something is painted now.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Coat {
    pub color: [u8; 3],
    pub grad: Option<Gradient>,
    /// Nothing over the colors of its material.
    pub bare: bool,
    /// The side that is longest, where a new gradient goes.
    pub axis: u8,
}

impl Pick {
    /// `neutral`: there is no material, or it has no color of its own.
    fn on(&self, color: &mut [u8; 3], grad: &mut Option<Rc<Gradient>>, tint: Option<&mut bool>, neutral: bool) {
        let over = !matches!(self, Pick::None);
        match self {
            Pick::Color(c) => (*color, *grad) = (*c, None),
            Pick::Gradient(g) => (*color, *grad) = (g.middle(), Some(Rc::new(g.clone()))),
            Pick::None => {
                *grad = None;
                if neutral {
                    *color = DEFAULT_COLOR;
                }
            }
        }
        if let Some(t) = tint {
            *t = over;
        }
    }
}

/// The longest side of a part.
fn longest(s: Vec3) -> u8 {
    if s.y >= s.x && s.y >= s.z {
        1
    } else if s.x >= s.z {
        0
    } else {
        2
    }
}

impl App {
    /// Has this material no color of its own? No material has none either.
    fn neutral(&self, m: Option<&Surface>) -> bool {
        m.and_then(|m| self.mats.get(&m.id)).is_none_or(|e| !e.own_color())
    }

    /// Is there a color over the ones this material has?
    pub fn tinted(&self, m: Option<&Surface>) -> bool {
        m.is_some_and(|m| m.tint) && !self.neutral(m)
    }

    pub fn coat_of(&self, p: &Part) -> Coat {
        let bare = p.mat.as_ref().is_some_and(|m| !m.tint) && !self.neutral(p.mat.as_deref());
        Coat { color: p.color, grad: p.grad.as_deref().cloned(), bare, axis: longest(p.size) }
    }

    /// How the next pieces will be painted.
    pub fn coat_next(&self) -> Coat {
        let p = &self.params;
        let bare = p.mat.as_ref().is_some_and(|m| !m.tint) && !self.neutral(p.mat.as_ref());
        Coat { color: p.color, grad: p.grad.clone(), bare, axis: 1 }
    }

    /// Paints some parts. It is one step of the history for as long as the
    /// mouse is held.
    pub fn paint_parts(&mut self, parts: &[Id], pick: &Pick) {
        let list: Vec<(Id, bool)> = parts.iter().filter_map(|id| self.scene.part(*id).map(|p| (*id, self.neutral(p.mat.as_deref())))).collect();
        if list.is_empty() {
            return;
        }
        self.begin_prop_edit();
        for (id, neutral) in list {
            let Some(p) = self.scene.part_mut(id) else { continue };
            let mut mat = p.mat.as_deref().cloned();
            pick.on(&mut p.color, &mut p.grad, mat.as_mut().map(|m| &mut m.tint), neutral);
            if mat.as_ref() != p.mat.as_deref() {
                p.mat = mat.map(Rc::new);
            }
        }
        self.touch();
    }

    /// The pieces to come are painted like this.
    pub fn paint_next(&mut self, pick: &Pick) {
        let neutral = self.neutral(self.params.mat.as_ref());
        let p = &mut self.params;
        let mut grad = p.grad.take().map(Rc::new);
        pick.on(&mut p.color, &mut grad, p.mat.as_mut().map(|m| &mut m.tint), neutral);
        p.grad = grad.map(|g| (*g).clone());
    }

    /// Picked in the options bar: for what is selected and for what comes next.
    pub fn paint_both(&mut self, pick: &Pick) {
        self.paint_next(pick);
        let parts = self.selected_parts();
        self.paint_parts(&parts, pick);
    }

    /// The same with a material.
    pub fn dress_both(&mut self, id: Option<String>) {
        let tint = self.tinted(self.params.mat.as_ref());
        self.params.mat = id.clone().map(|id| Surface { id, scale: 1.0, turn: 0.0, tint });
        if self.selected_parts().is_empty() {
            self.sound(Sfx::Paint, 1.0);
        } else {
            self.apply_material(id);
        }
    }
}

// ---- the controls ------------------------------------------------------------

/// The gradient as a picture.
pub fn strip(p: &egui::Painter, r: Rect, g: &Gradient) {
    let mut m = egui::Mesh::default();
    for (a, b, c, d) in g.bands() {
        let i = m.vertices.len() as u32;
        let x = |t: f32| r.left() + r.width() * t;
        for (x, y, c) in [(x(a), r.top(), c), (x(b), r.top(), d), (x(b), r.bottom(), d), (x(a), r.bottom(), c)] {
            m.colored_vertex(pos2(x, y), rgb(c));
        }
        m.add_triangle(i, i + 1, i + 2);
        m.add_triangle(i, i + 2, i + 3);
    }
    p.add(egui::Shape::mesh(m));
}

/// A square with a line across: no color.
fn no_color(p: &egui::Painter, r: Rect, t: &Theme) {
    p.rect_filled(r, 5.0, t.field);
    let k = r.shrink(4.0);
    p.line_segment([k.left_bottom(), k.right_top()], Stroke::new(1.6_f32, Color32::from_rgb(232, 88, 88)));
}

/// A sample of how something is painted, to be clicked.
pub fn sample(ui: &mut egui::Ui, t: &Theme, c: &Coat, size: egui::Vec2) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    if c.bare {
        no_color(p, r, t);
    } else if let Some(g) = &c.grad {
        strip(p, r, g);
    } else {
        p.rect_filled(r, 6.0, rgb(c.color));
    }
    let line = Stroke::new(1.0_f32, if resp.hovered() { t.text } else { t.border });
    p.rect_stroke(r, if c.grad.is_some() && !c.bare { 0.0 } else { 6.0 }, line, StrokeKind::Inside);
    resp
}

/// The quick colors, with "no color" before them.
pub fn quick(ui: &mut egui::Ui, t: &Theme, c: &Coat) -> Option<Pick> {
    let now = if c.bare || c.grad.is_some() { None } else { Some(c.color) };
    let mut out = None;
    let mut none = |ui: &mut egui::Ui, size: f32| {
        let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
        no_color(ui.painter(), r, t);
        let (line, kind) = if c.bare { (Stroke::new(2.0_f32, t.accent), StrokeKind::Outside) } else { (Stroke::new(1.0_f32, if resp.hovered() { t.text } else { t.border }), StrokeKind::Inside) };
        ui.painter().rect_stroke(r, 5.0, line, kind);
        if resp.on_hover_text(tr!("No color: the material as it is", "Sem cor: o material como ele é")).clicked() {
            out = Some(Pick::None);
        }
    };
    panels::palette_grid(ui, t, now, Some(&mut none)).map(Pick::Color).or(out)
}

/// Everything there is to pick a color with, for a popup: one color or a
/// gradient with a mark for each of its colors.
pub fn picker(ui: &mut egui::Ui, t: &Theme, salt: &str, c: &Coat) -> Option<Pick> {
    const W: f32 = 248.0;
    ui.set_width(W);
    let mut out = None;
    let id = ui.make_persistent_id((salt, "stop"));
    let grad = c.grad.is_some() && !c.bare;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let w = (W - 4.0) * 0.5;
        for (on, name) in [(false, tr!("One color", "Uma cor")), (true, tr!("Gradient", "Gradiente"))] {
            let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
            let sel = on == grad;
            ui.painter().rect_filled(r, 7.0, if sel { t.accent.gamma_multiply(0.85) } else if resp.hovered() { t.hover } else { t.field });
            let ink = if sel { Color32::WHITE } else { t.text };
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(12.5), ink);
            if resp.clicked() && !sel {
                out = Some(if on { Pick::Gradient(Gradient::new(c.color, c.axis)) } else { Pick::Color(c.grad.as_ref().and_then(|g| g.stops.first()).map_or(c.color, |s| s.1)) });
                ui.data_mut(|d| d.insert_temp(id, 0usize));
            }
        }
    });
    ui.add_space(4.0);
    let Some(g) = c.grad.as_ref().filter(|_| grad) else {
        if let Some(p) = quick(ui, t, c) {
            out = Some(p);
        }
        ui.add_space(4.0);
        if let Some(p) = wheel(ui, salt, c.color) {
            out = Some(Pick::Color(p));
        }
        return out;
    };
    let mut new = g.clone();
    let mut sel = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(g.stops.len() - 1);
    marks(ui, t, &mut new, &mut sel);
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, name) in [tr!("Width", "Largura"), tr!("Height", "Altura"), tr!("Depth", "Fundo")].into_iter().enumerate() {
            if ui.selectable_label(new.axis() == i, name).on_hover_text(tr!("The side of the part the colors go along", "O lado da peça por onde as cores vão")).clicked() {
                new.axis = i as u8;
            }
        }
        if ui.button(tr!("Flip", "Inverter")).on_hover_text(tr!("From the last color to the first", "Da última cor para a primeira")).clicked() {
            new = new.flipped();
            sel = new.stops.len() - 1 - sel;
        }
    });
    ui.horizontal(|ui| {
        let mut at = new.stops[sel].0 * 100.0;
        if ui.add_sized([58.0, 22.0], egui::DragValue::new(&mut at).range(0.0..=100.0).speed(0.5).max_decimals(1).suffix("%")).changed() {
            sel = put(&mut new, sel, at / 100.0);
        }
        let can = new.stops.len() > 2;
        if ui.add_enabled(can, egui::Button::new(tr!("Remove", "Remover"))).on_hover_text(tr!("Takes this color out (or right-click its mark)", "Tira esta cor (ou botão direito na setinha dela)")).clicked() {
            new.stops.remove(sel);
            sel = sel.min(new.stops.len() - 1);
        }
    });
    ui.add_space(4.0);
    let here = new.stops[sel].1;
    if let Some(p) = panels::palette_grid(ui, t, Some(here), None) {
        new.stops[sel].1 = p;
    }
    ui.add_space(4.0);
    if let Some(p) = wheel(ui, salt, here) {
        new.stops[sel].1 = p;
    }
    ui.data_mut(|d| d.insert_temp(id, sel));
    if new != *g {
        out = Some(Pick::Gradient(new));
    }
    out
}

/// Moves a color to another place, past the others if need be. Returns its number.
fn put(g: &mut Gradient, i: usize, at: f32) -> usize {
    let c = g.stops[i].1;
    g.stops[i].0 = at.clamp(0.0, 1.0);
    let mut me = i;
    while me > 0 && g.stops[me - 1].0 > g.stops[me].0 {
        g.stops.swap(me - 1, me);
        me -= 1;
    }
    while me + 1 < g.stops.len() && g.stops[me + 1].0 < g.stops[me].0 {
        g.stops.swap(me + 1, me);
        me += 1;
    }
    debug_assert_eq!(g.stops[me].1, c);
    me
}

/// The strip with a mark under each color: drag to move, click the strip to
/// add one, right-click to take one out.
fn marks(ui: &mut egui::Ui, t: &Theme, g: &mut Gradient, sel: &mut usize) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click_and_drag());
    let bar = Rect::from_min_max(r.min + vec2(7.0, 0.0), pos2(r.right() - 7.0, r.top() + 24.0));
    let at = |x: f32| ((x - bar.left()) / bar.width()).clamp(0.0, 1.0);
    let x = |t: f32| bar.left() + bar.width() * t;
    let hold = resp.id.with("held");
    let near = |g: &Gradient, p: egui::Pos2| {
        let d = |i: &usize| (x(g.stops[*i].0) - p.x).abs();
        (0..g.stops.len()).filter(|i| d(i) < 9.0).min_by(|a, b| d(a).total_cmp(&d(b)))
    };
    let press = ui.input(|i| i.pointer.press_origin());
    if resp.drag_started() || resp.clicked() {
        if let Some(p) = press.or(resp.interact_pointer_pos()) {
            let held = near(g, p).or_else(|| {
                (g.stops.len() < MOST).then(|| {
                    let k = at(p.x);
                    let c = g.at(k);
                    g.stops.push((k, c));
                    g.sort();
                    g.stops.iter().position(|s| *s == (k, c)).unwrap_or(0)
                })
            });
            if let Some(i) = held {
                *sel = i;
                if resp.drag_started() {
                    ui.data_mut(|d| d.insert_temp(hold, true));
                }
            }
        }
    }
    if resp.dragged() && ui.data(|d| d.get_temp::<bool>(hold)).unwrap_or(false) {
        if let Some(p) = resp.interact_pointer_pos() {
            // Whole hundredths: easier to leave where one wants.
            *sel = put(g, *sel, (at(p.x) * 100.0).round() / 100.0);
        }
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<bool>(hold));
    }
    if resp.secondary_clicked() && g.stops.len() > 2 {
        if let Some(i) = resp.interact_pointer_pos().and_then(|p| near(g, p)) {
            g.stops.remove(i);
            if *sel >= i && *sel > 0 {
                *sel -= 1;
            }
        }
    }
    let p = ui.painter();
    strip(p, bar, g);
    p.rect_stroke(bar, 0.0, Stroke::new(1.0_f32, t.border), StrokeKind::Outside);
    for (i, (k, c)) in g.stops.iter().enumerate() {
        let (cx, y) = (x(*k), bar.bottom() + 1.0);
        let on = i == *sel;
        let edge = Stroke::new(if on { 2.0 } else { 1.0_f32 }, if on { t.accent } else { t.text_dim });
        let pts = vec![pos2(cx, y), pos2(cx + 6.0, y + 7.0), pos2(cx + 6.0, y + 17.0), pos2(cx - 6.0, y + 17.0), pos2(cx - 6.0, y + 7.0)];
        p.add(egui::Shape::convex_polygon(pts, rgb(*c), edge));
    }
    resp.on_hover_text(tr!("Click the strip to add a color · drag the marks · right-click takes one out", "Clique na faixa para pôr uma cor · arraste as setinhas · botão direito tira uma"));
}

/// The square with every color and the field for its code.
fn wheel(ui: &mut egui::Ui, salt: &str, c: [u8; 3]) -> Option<[u8; 3]> {
    let mut out = None;
    ui.horizontal(|ui| {
        out = panels::color_field(ui, salt, c);
    });
    if let Some(k) = shades(ui, salt, c) {
        out = Some(k);
    }
    out.filter(|o| *o != c)
}

/// A square with every shade of a color and, under it, the strip with all the
/// colors there are.
fn shades(ui: &mut egui::Ui, salt: &str, c: [u8; 3]) -> Option<[u8; 3]> {
    use egui::ecolor::Hsva;
    let id = ui.make_persistent_id((salt, "shade"));
    let to = |h: Hsva| {
        let k = Color32::from(h);
        [k.r(), k.g(), k.b()]
    };
    // Gray has no color of its own: the last one picked is kept.
    let mut now = ui.data(|d| d.get_temp::<Hsva>(id)).filter(|h| to(*h) == c).unwrap_or_else(|| Hsva::from(rgb(c)));
    let was = now;
    let w = ui.available_width();
    let (r, square) = ui.allocate_exact_size(vec2(w, 118.0), Sense::click_and_drag());
    let (b, strip) = ui.allocate_exact_size(vec2(w, 14.0), Sense::click_and_drag());
    let grab = |resp: &egui::Response, r: Rect| {
        let p = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on() || resp.clicked())?;
        Some([((p.x - r.left()) / r.width()).clamp(0.0, 1.0), ((p.y - r.top()) / r.height()).clamp(0.0, 1.0)])
    };
    if let Some([x, y]) = grab(&square, r) {
        (now.s, now.v) = (x, 1.0 - y);
    }
    if let Some([x, _]) = grab(&strip, b) {
        // The end of the strip is the same red as its start.
        now.h = x.min(0.999);
    }
    let pure = |h: f32| Color32::from(Hsva::new(h, 1.0, 1.0, 1.0));
    let mut m = egui::Mesh::default();
    const N: u32 = 16;
    for j in 0..=N {
        for i in 0..=N {
            let (x, y) = (i as f32 / N as f32, j as f32 / N as f32);
            m.colored_vertex(pos2(r.left() + r.width() * x, r.top() + r.height() * y), Hsva::new(now.h, x, 1.0 - y, 1.0).into());
            if i < N && j < N {
                let k = j * (N + 1) + i;
                m.add_triangle(k, k + 1, k + N + 1);
                m.add_triangle(k + 1, k + N + 1, k + N + 2);
            }
        }
    }
    const M: u32 = 36;
    let from = m.vertices.len() as u32;
    for i in 0..=M {
        let x = i as f32 / M as f32;
        m.colored_vertex(pos2(b.left() + b.width() * x, b.top()), pure(x));
        m.colored_vertex(pos2(b.left() + b.width() * x, b.bottom()), pure(x));
        if i < M {
            let k = from + i * 2;
            m.add_triangle(k, k + 1, k + 2);
            m.add_triangle(k + 1, k + 2, k + 3);
        }
    }
    let p = ui.painter();
    p.add(egui::Shape::mesh(m));
    for (at, fill) in [(pos2(r.left() + r.width() * now.s, r.top() + r.height() * (1.0 - now.v)), Color32::from(now)), (pos2(b.left() + b.width() * now.h, b.center().y), pure(now.h))] {
        p.circle(at, 7.0, fill, Stroke::new(2.0_f32, Color32::WHITE));
        p.circle_stroke(at, 8.5, Stroke::new(1.0_f32, Color32::from_black_alpha(140)));
    }
    ui.data_mut(|d| d.insert_temp(id, now));
    (now != was).then(|| to(now))
}

/// A sample that opens the picker. `above`: the popup goes over it.
pub fn button(ui: &mut egui::Ui, t: &Theme, salt: &str, c: &Coat, size: egui::Vec2, above: bool) -> Option<Pick> {
    let resp = sample(ui, t, c, size).on_hover_text(tr!("One color or a gradient", "Uma cor ou um gradiente"));
    let id = ui.make_persistent_id(salt);
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let side = if above { egui::AboveOrBelow::Above } else { egui::AboveOrBelow::Below };
    egui::popup::popup_above_or_below_widget(ui, id, &resp, side, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| picker(ui, t, salt, c)).flatten()
}

/// Title of the color in a section, with what it is now.
pub fn name(c: &Coat) -> egui::RichText {
    let text = if c.bare {
        tr!("No color", "Sem cor").to_string()
    } else if c.grad.is_some() {
        tr!("Gradient", "Gradiente").to_string()
    } else {
        format!("#{:02X}{:02X}{:02X}", c.color[0], c.color[1], c.color[2])
    };
    semi(text, 12.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rainbow() -> Gradient {
        Gradient { stops: vec![(0.0, [100; 3]), (0.3, [255, 0, 0]), (0.6, [255, 128, 0]), (1.0, [0, 0, 255])], axis: 0 }
    }

    #[test]
    fn colors_along_the_gradient() {
        let g = rainbow();
        assert_eq!(g.at(-1.0), [100; 3]);
        assert_eq!(g.at(0.3), [255, 0, 0]);
        assert_eq!(g.at(0.45), [255, 64, 0]);
        assert_eq!(g.at(2.0), [0, 0, 255]);
        assert_eq!(g.flipped().at(0.0), [0, 0, 255]);
        assert_eq!(g.flipped().flipped().at(0.45), g.at(0.45));
    }

    #[test]
    fn cutting_keeps_the_whole_face_and_its_colors() {
        let g = rainbow();
        let bands = g.bands();
        assert_eq!(bands.len(), 3);
        let area = |p: &[Vec3]| (1..p.len() - 1).map(|i| (p[i] - p[0]).cross(p[i + 1] - p[0]).z * 0.5).sum::<f32>();
        // A square seen from the front, and one across the gradient.
        let ring = [Vec3::new(-0.5, -0.5, 0.5), Vec3::new(0.5, -0.5, 0.5), Vec3::new(0.5, 0.5, 0.5), Vec3::new(-0.5, 0.5, 0.5)];
        let (mut all, mut n) = (0.0, 0);
        g.cut(&bands, &ring, |p, c| {
            all += area(p);
            n += 1;
            for (p, c) in p.iter().zip(c) {
                let want = g.at(p.x + 0.5);
                assert!((0..3).all(|k| (want[k] as i32 - c[k] as i32).abs() <= 1), "{p} {c:?} {want:?}");
            }
        });
        assert_eq!(n, 3);
        assert!((all - 1.0).abs() < 1e-5, "{all}");
        for x in [-0.5, -0.2, 0.0, 0.5] {
            let ring = [Vec3::new(x, -0.5, -0.5), Vec3::new(x, 0.5, -0.5), Vec3::new(x, 0.5, 0.5), Vec3::new(x, -0.5, 0.5)];
            let mut n = 0;
            g.cut(&bands, &ring, |p, _| {
                assert_eq!(p.len(), 4);
                n += 1;
            });
            assert_eq!(n, 1, "at {x}");
        }
    }

    #[test]
    fn a_hard_edge_has_no_band_of_its_own() {
        let g = Gradient { stops: vec![(0.0, [0; 3]), (0.5, [0; 3]), (0.5, [255; 3]), (1.0, [255; 3])], axis: 1 };
        assert_eq!(g.bands().len(), 2);
        assert_eq!((g.at(0.49), g.at(0.51)), ([0; 3], [255; 3]));
    }

    #[test]
    fn marks_can_go_past_each_other() {
        let mut g = rainbow();
        let i = put(&mut g, 1, 0.8);
        assert_eq!(i, 2);
        assert_eq!(g.stops[2], (0.8, [255, 0, 0]));
        assert!(g.stops.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    #[test]
    fn no_color_leaves_the_material_as_it_is() {
        let (mut c, mut g, mut tint) = ([9; 3], None, false);
        Pick::Color([1, 2, 3]).on(&mut c, &mut g, Some(&mut tint), false);
        assert!(tint && c == [1, 2, 3]);
        Pick::Gradient(rainbow()).on(&mut c, &mut g, Some(&mut tint), false);
        assert!(tint && g.is_some());
        Pick::None.on(&mut c, &mut g, Some(&mut tint), false);
        assert!(!tint && g.is_none());
        // Without colors of its own to show, it goes back to the usual gray.
        Pick::None.on(&mut c, &mut g, None, true);
        assert_eq!(c, DEFAULT_COLOR);
    }
}
