//! The ruler: distances between two points of the scene, with how much of it
//! goes along each axis, and the size of what is under the mouse.

use crate::app::{App, Tool};
use crate::audio::Sfx;
use crate::lineup::paint_gap;
use crate::scene::*;
use crate::snap::{self, Mark};
use crate::theme::Theme;
use crate::viewport::{Hit, In, Vp, AXIS_COLORS};
use eframe::egui::{self, vec2, FontId, Pos2, Stroke};
use glam::Vec3;

#[derive(Default)]
pub struct Ruler {
    pub list: Vec<[Vec3; 2]>,
    /// The first point of the one being made.
    pub start: Option<Vec3>,
    /// Where the button went down, while it is.
    press: Option<Pos2>,
    /// The point under the mouse.
    end: Option<Vec3>,
    /// The sides of the part under the mouse.
    sides: Option<[[Vec3; 2]; 3]>,
}

impl Ruler {
    /// The one being made, or the last one.
    pub fn shown(&self) -> Option<[Vec3; 2]> {
        match (self.start, self.end) {
            (Some(a), Some(b)) => Some([a, b]),
            (Some(a), None) => Some([a, a]),
            _ => self.list.last().copied(),
        }
    }

    /// Stops the one being made. `false` when there was none.
    pub fn cancel(&mut self) -> bool {
        self.press = None;
        self.start.take().is_some()
    }

    pub fn back(&mut self) {
        if !self.cancel() {
            self.list.pop();
        }
    }
}

/// The way from a point to another along the axes: across first, then up.
pub fn legs([a, b]: [Vec3; 2]) -> Vec<(usize, Vec3, Vec3)> {
    let mut out = Vec::new();
    let mut at = a;
    for i in [0, 2, 1] {
        let mut to = at;
        to[i] = b[i];
        if (to[i] - at[i]).abs() > 5e-3 {
            out.push((i, at, to));
        }
        at = to;
    }
    out
}

/// The three sides of a part that meet at its corner closest to the eye.
fn sides(p: &Part, eye: Vec3) -> [[Vec3; 2]; 3] {
    let ax = p.axes();
    let d = eye - p.pos;
    let s: [f32; 3] = std::array::from_fn(|i| if d.dot(ax[i]) >= 0.0 { 0.5 } else { -0.5 });
    let at = |k: [f32; 3]| p.pos + ax[0] * (p.size.x * k[0]) + ax[1] * (p.size.y * k[1]) + ax[2] * (p.size.z * k[2]);
    let corner = at(s);
    std::array::from_fn(|i| {
        let mut k = s;
        k[i] = -k[i];
        [corner, at(k)]
    })
}

/// The point of the line `a + d·t` closest to the ray.
fn along(ro: Vec3, rd: Vec3, a: Vec3, d: Vec3) -> Option<f32> {
    let (w, b) = (ro - a, rd.dot(d));
    let k = 1.0 - b * b;
    (k > 1e-4).then(|| (w.dot(d) - b * w.dot(rd)) / k)
}

impl App {
    /// The corner, middle of an edge or edge close to the mouse on the screen.
    fn catch(&self, v: &Vp, mouse: Pos2, hit: Option<&Hit>, ro: Vec3, rd: Vec3) -> Option<Mark> {
        let far = hit.map_or(f32::MAX, |h| h.point.distance(ro));
        let px = |p: Vec3| self.cam.world_per_px(p, v.rect.height());
        let mut best: Option<(f32, Mark)> = None;
        let mut offer = |d: f32, m: Mark| {
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, m));
            }
        };
        for f in self.flat.iter().filter(|f| f.pickable) {
            let Some(p) = self.scene.part(f.id).filter(|p| !p.negative) else { continue };
            // Only the ones the mouse is over or almost.
            let (r, c) = (p.size.length() * 0.5, p.pos);
            let t = (c - ro).dot(rd).max(0.0);
            if (ro + rd * t).distance(c) > r + 12.0 * px(ro + rd * t) || t - r > far {
                continue;
            }
            let mesh = p.shape.mesh();
            if mesh.verts.len() > 600 {
                continue;
            }
            let w = p.world_verts();
            // What is behind the face under the mouse is not seen.
            let seen = |q: Vec3| q.distance(ro) <= far + 4.0 * px(q).max(0.01);
            for q in w.iter().copied().filter(|q| seen(*q)) {
                if let Some(d) = v.project(q).map(|s| s.distance(mouse)).filter(|d| *d < 11.0) {
                    offer(d * 0.4, Mark::Vertex(q));
                }
            }
            for (a, b) in mesh.outline().iter().map(|(a, b)| (w[*a as usize], w[*b as usize])) {
                let len = a.distance(b);
                if len < 1e-4 {
                    continue;
                }
                let d = (b - a) / len;
                let Some(t) = along(ro, rd, a, d) else { continue };
                let mid = (a + b) * 0.5;
                if let Some(k) = v.project(mid).map(|s| s.distance(mouse)).filter(|k| *k < 9.0 && seen(mid)) {
                    offer(3.0 + k * 0.4, Mark::Vertex(mid));
                }
                let q = a + d * snap::grid(t, self.grid_step(false)).clamp(0.0, len);
                let near = a + d * t.clamp(0.0, len);
                if let Some(k) = v.project(near).map(|s| s.distance(mouse)).filter(|k| *k < 8.0 && seen(near)) {
                    offer(8.0 + k, Mark::Edge(q, a, b));
                }
            }
        }
        best.map(|b| b.1)
    }

    pub fn ruler_tool(&mut self, inp: &In, over: bool, v: &Vp, hit: Option<Hit>, ro: Vec3, rd: Vec3, step: f32) {
        self.ruler.sides = None;
        if !over && self.ruler.press.is_none() {
            // The one being made waits where it was.
            return;
        }
        let Some(mouse) = inp.pos else { return };
        let mark = self.catch(v, mouse, hit.as_ref(), ro, rd);
        // On a face the grid counts, but not across it.
        let face = hit.as_ref().map(|h| {
            let n = h.normal;
            Vec3::from_array(std::array::from_fn(|i| if n[i].abs() > 0.05 { h.point[i] } else { snap::grid(h.point[i], step) }))
        });
        let ground = || {
            let y = self.params.base_y;
            let t = (y - ro.y) / rd.y;
            (rd.y.abs() > 1e-4 && t > 0.0 && t < 5000.0).then(|| snap::grid3(ro + rd * t, step).with_y(y))
        };
        // In a flat view there is no depth to speak of: the point is on the plane of the view.
        let flat = || {
            let f = self.cam.forward();
            let p = ro + rd * (-(ro.dot(f)));
            snap::grid3(p, step)
        };
        let mut pt = mark.map(|m| m.point()).or(face).or_else(|| if self.cam.is_ortho() { Some(flat()) } else { ground() });
        if let (Some(a), true) = (self.ruler.start, inp.mods.shift) {
            // Straight along one axis: the one that goes the way the mouse went.
            pt = match pt.filter(|_| mark.is_some()) {
                Some(p) => {
                    let d = (p - a).abs();
                    let i = (0..3).max_by(|x, y| d[*x].total_cmp(&d[*y])).unwrap_or(0);
                    Some(with(a, i, p[i]))
                }
                None => (0..3)
                    .filter_map(|i| {
                        let t = along(ro, rd, a, [Vec3::X, Vec3::Y, Vec3::Z][i])?;
                        let q = with(a, i, snap::grid(a[i] + t, step));
                        Some((v.project(q)?.distance(mouse), q))
                    })
                    .min_by(|x, y| x.0.total_cmp(&y.0))
                    .map(|b| b.1),
            };
        }
        self.mark = mark;
        self.ruler.end = pt;
        if self.ruler.start.is_none() {
            self.ruler.sides = hit.as_ref().and_then(|h| self.scene.part(h.id)).map(|p| sides(p, self.cam.eye()));
        }
        let Some(pt) = pt else {
            if !inp.p_down {
                self.ruler.press = None;
            }
            return;
        };
        let done = if inp.p_pressed && over {
            self.ruler.press = Some(mouse);
            if self.ruler.start.is_none() {
                self.ruler.start = Some(pt);
                self.sound(Sfx::Snap, 1.0);
                false
            } else {
                true
            }
        } else if !inp.p_down {
            // Or in one go: press at one point and let go at the other.
            self.ruler.press.take().is_some_and(|p| p.distance(mouse) > self.cfg.drag_px.max(8.0)) && self.ruler.start.is_some()
        } else {
            false
        };
        if done {
            if let Some(a) = self.ruler.start.take().filter(|a| a.distance(pt) > 1e-3) {
                self.ruler.list.push([a, pt]);
                self.sound(Sfx::Snap, 1.2);
            }
            self.ruler.press = None;
        }
    }

    pub fn paint_ruler(&self, p: &egui::Painter, v: &Vp, t: &Theme) {
        let using = self.tool == Tool::Ruler && self.edit.is_none();
        if !using && !self.cfg.ruler_keep {
            return;
        }
        let one = |m: [Vec3; 2], live: bool| {
            let legs = legs(m);
            if legs.len() > 1 {
                for (i, a, b) in &legs {
                    if let (Some(a), Some(b)) = (v.project(*a), v.project(*b)) {
                        paint_gap(p, a, b, &num(legs_len(*i, m)), AXIS_COLORS[*i], t);
                    }
                }
            }
            let c = match legs.as_slice() {
                [(i, ..)] => AXIS_COLORS[*i],
                _ => t.accent,
            };
            if let (Some(a), Some(b)) = (v.project(m[0]), v.project(m[1])) {
                if a.distance(b) > 1.0 {
                    paint_gap(p, a, b, &num(m[0].distance(m[1])), c, t);
                }
                for s in [a, b] {
                    p.circle(s, if live { 4.0 } else { 3.2 }, t.window, Stroke::new(1.8_f32, c));
                }
            }
        };
        for m in &self.ruler.list {
            one(*m, false);
        }
        if !using {
            return;
        }
        if let (Some(a), Some(b)) = (self.ruler.start, self.ruler.end) {
            one([a, b], true);
        } else if let Some(s) = &self.ruler.sides {
            for (i, [a, b]) in s.iter().enumerate() {
                if let (Some(sa), Some(sb)) = (v.project(*a), v.project(*b)) {
                    paint_gap(p, sa, sb, &num(a.distance(*b)), AXIS_COLORS[i], t);
                }
            }
        }
        if let Some(s) = self.ruler.end.filter(|_| self.ruler.start.is_none()).and_then(|e| v.project(e)) {
            p.circle(s, 4.0, t.window, Stroke::new(1.8_f32, t.accent));
        }
    }

    /// The numbers, in the options bar.
    pub fn ruler_bar(&mut self, ui: &mut egui::Ui, t: &Theme) {
        let shown = self.ruler.shown();
        let d = shown.map_or(Vec3::ZERO, |[a, b]| (b - a).abs());
        for (name, x, c) in [(tr!("Distance", "Distância"), d.length(), t.text), ("X", d.x, AXIS_COLORS[0]), ("Y", d.y, AXIS_COLORS[1]), ("Z", d.z, AXIS_COLORS[2])] {
            crate::panels::field_label(ui, egui::RichText::new(name).size(12.0), None, if name.len() == 1 { c } else { t.text_dim });
            let (r, _) = ui.allocate_exact_size(vec2(48.0, crate::panels::FIELD_H), egui::Sense::hover());
            let text = if shown.is_some() { num(x) } else { "–".into() };
            ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, text, FontId::new(13.0, crate::theme::semibold()), t.text);
        }
        crate::panels::sep(ui, t);
        if ui.checkbox(&mut self.cfg.ruler_keep, tr!("Keep on screen", "Manter na tela")).on_hover_text(tr!("The measures stay there with the other tools too", "As medidas continuam ali com as outras ferramentas também")).changed() {
            self.cfg.save();
        }
        let any = !self.ruler.list.is_empty() || self.ruler.start.is_some();
        if ui.add_enabled(any, egui::Button::new(tr!("Clear", "Limpar"))).on_hover_text(tr!("Takes every measure out (Backspace: only the last one)", "Tira todas as medidas (Backspace: só a última)")).clicked() {
            self.ruler.list.clear();
            self.ruler.cancel();
        }
    }
}

fn legs_len(i: usize, [a, b]: [Vec3; 2]) -> f32 {
    (b[i] - a[i]).abs()
}

fn with(mut p: Vec3, i: usize, v: f32) -> Vec3 {
    p[i] = v;
    p
}

/// A length without zeros that say nothing.
pub fn num(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_goes_along_each_axis_once() {
        let l = legs([Vec3::new(1.0, 0.0, 2.0), Vec3::new(4.0, 5.0, 2.0)]);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].0, l[1].0), (0, 1));
        assert_eq!(l[1].2, Vec3::new(4.0, 5.0, 2.0));
        assert!(legs([Vec3::ONE, Vec3::ONE]).is_empty());
    }

    #[test]
    fn sides_are_the_ones_in_front() {
        let p = Part::block(Vec3::new(10.0, 2.0, 0.0), Vec3::new(4.0, 4.0, 6.0), [0; 3]);
        let s = sides(&p, Vec3::new(0.0, 20.0, 20.0));
        let c = Vec3::new(8.0, 4.0, 3.0);
        assert!(s.iter().all(|[a, _]| a.distance(c) < 1e-4));
        assert_eq!([0, 1, 2].map(|i| s[i][0].distance(s[i][1]).round()), [4.0, 4.0, 6.0]);
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!((num(12.0), num(0.5), num(3.256), num(100.0)), ("12".into(), "0.5".into(), "3.26".into(), "100".into()));
    }
}
