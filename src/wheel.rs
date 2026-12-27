//! The radial menus: hold the key, point at a slice, let go.
//!
//! A slice may open another wheel, which stays open and is used with clicks:
//! left picks, the center goes back, right on a piece keeps it among the
//! favorites. Shape, sizes and timings come from Pentagon Builder by Deimox.

use crate::app::{Act, App, Opt, Tool};
use crate::art;
use crate::audio::Sfx;
use crate::camera::View;
use crate::editmesh::MeshOp;
use crate::icons::{self, Icon};
use crate::keys::Cmd;
use crate::meshops::MergeAt;
use crate::theme::mix;
use crate::viewport::Handling;
use crate::weather::{Shade, WEATHERS};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Key, Pos2, Rect, Sense, Stroke};
use std::f32::consts::{PI, TAU};

const RADIUS: f32 = 104.0;
const ITEM: f32 = 27.0;
const ITEM_THUMB: f32 = 38.0;
/// Inside this distance from the center nothing is chosen.
const DEAD: f32 = 24.0;
const LABEL_MAX: f32 = 116.0;
const HOVER_OUT: f32 = 4.0;
const HOVER_SCALE: f32 = 1.1;
const OPEN: f32 = 0.11;
const CLOSE: f32 = 0.08;
const CASCADE: f32 = 0.012;
const ENTER: f32 = 0.08;
/// Letting go of the key before this is a tap.
const TAP: f64 = 0.14;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Menu {
    Build,
    Presets,
    Favorites,
    View,
    Weather,
    Tools,
    Snap,
    MeshDelete,
    MeshMerge,
}

#[derive(Clone)]
enum Face {
    Icon(Icon),
    Preset(usize),
}

#[derive(Clone, PartialEq)]
enum Pick {
    /// A piece, by its id: goes to "last" and can be a favorite.
    Piece(String),
    Act(Act),
    Cmd(Cmd),
    Sub(Menu),
}

#[derive(Clone)]
struct Slice {
    label: String,
    face: Face,
    pick: Pick,
    /// The option in use.
    marked: bool,
    enabled: bool,
}

struct Level {
    menu: Menu,
    slices: Vec<Slice>,
    center: Pos2,
    /// Opened by a key that is still down.
    held: Option<Key>,
    /// Where the mouse was: nothing lights up until it moves.
    from: Pos2,
    moved: bool,
    t0: f64,
    hover: Option<usize>,
    glow: Vec<f32>,
    /// Direction of the pointer drawn on the ring, and how visible it is.
    angle: f32,
    angle_a: f32,
}

struct Closing {
    level: Level,
    t0: f64,
    chosen: Option<usize>,
}

struct Press {
    cmd: Cmd,
    key: Key,
    at: Pos2,
    t0: f64,
}

#[derive(Default)]
pub struct Wheel {
    levels: Vec<Level>,
    closing: Option<Closing>,
    press: Option<Press>,
}

impl Wheel {
    pub fn busy(&self) -> bool {
        !self.levels.is_empty()
    }
}

/// Slice in the direction of `d` from the center, or none too close to it.
/// The first one is at the top and they go clockwise.
fn slice_at(d: egui::Vec2, n: usize) -> Option<usize> {
    if n == 0 || d.length() < DEAD {
        return None;
    }
    let step = TAU / n as f32;
    Some((d.x.atan2(-d.y) / step).round().rem_euclid(n as f32) as usize % n)
}

/// Distance of the slices from the center so that `n` of them fit side by side.
fn radius(n: usize, item: f32) -> f32 {
    if n < 2 {
        return RADIUS;
    }
    RADIUS.max((2.0 * item * HOVER_SCALE + 12.0) / (2.0 * (PI / n as f32).sin()))
}

fn dir(i: usize, n: usize) -> egui::Vec2 {
    let a = TAU * i as f32 / n.max(1) as f32;
    vec2(a.sin(), -a.cos())
}

impl Level {
    fn item_r(&self) -> f32 {
        if self.slices.iter().any(|s| matches!(s.face, Face::Preset(_))) {
            ITEM_THUMB
        } else {
            ITEM
        }
    }

    fn radius(&self) -> f32 {
        radius(self.slices.len(), self.item_r())
    }

    fn ring(&self) -> f32 {
        self.radius() + self.item_r() * HOVER_SCALE + 9.0
    }
}

/// Moves the center so the whole wheel and its labels fit on the screen.
fn fit(at: Pos2, screen: Rect, ring: f32) -> Pos2 {
    let m = ring + 47.0;
    let side = |v: f32, lo: f32, hi: f32| if hi - lo < 2.0 * m { (lo + hi) * 0.5 } else { v.clamp(lo + m, hi - m) };
    pos2(side(at.x, screen.left(), screen.right()), side(at.y, screen.top(), screen.bottom()))
}

impl Tool {
    /// The pieces that can be drawn, and the id they are saved under.
    pub const PIECES: [(Tool, &'static str); 9] = [
        (Tool::Block, "block"),
        (Tool::Ramp, "ramp"),
        (Tool::Wall, "wall"),
        (Tool::Room, "room"),
        (Tool::Floor, "floor"),
        (Tool::Stairs, "stairs"),
        (Tool::Door, "door"),
        (Tool::Brush, "brush"),
        (Tool::Hole, "hole"),
    ];
}

impl App {
    /// Name, picture and action of a piece from its saved id.
    fn piece(&self, id: &str) -> Option<(String, Face, Act)> {
        if let Some(name) = id.strip_prefix("preset:") {
            let i = self.presets.iter().position(|p| p.name == name)?;
            return Some((name.to_string(), Face::Preset(i), Act::Stamp(i)));
        }
        let (tool, _) = Tool::PIECES.into_iter().find(|(_, s)| *s == id)?;
        let (icon, name) = Self::face_of(tool);
        Some((name.to_string(), Face::Icon(icon), Act::Tool(tool)))
    }

    fn piece_slice(&self, id: &str) -> Option<Slice> {
        let (label, face, act) = self.piece(id)?;
        let marked = match act {
            Act::Tool(t) => self.tool == t,
            Act::Stamp(i) => self.tool == Tool::Stamp && self.preset_sel == Some(i),
            _ => false,
        };
        Some(Slice { label, face, pick: Pick::Piece(id.to_string()), marked, enabled: true })
    }

    fn slices(&self, menu: Menu) -> Vec<Slice> {
        let sl = |label: &str, icon: Icon, pick: Pick| Slice { label: label.to_string(), face: Face::Icon(icon), pick, marked: false, enabled: true };
        match menu {
            Menu::Build => {
                let mut out = Vec::new();
                let last = self.piece_slice(&self.cfg.last_piece).or_else(|| self.piece_slice("block"));
                out.extend(last.map(|s| Slice { label: trf!("Last: {}", "Última: {}", s.label), marked: false, ..s }));
                out.extend(Tool::PIECES.iter().filter_map(|(_, id)| self.piece_slice(id)));
                out.push(Slice { enabled: !self.presets.is_empty(), ..sl("Presets", Icon::Library, Pick::Sub(Menu::Presets)) });
                let some = self.cfg.favorites.iter().any(|f| self.piece(f).is_some());
                out.push(Slice { enabled: some, ..sl(tr!("Favorites", "Favoritos"), Icon::Star, Pick::Sub(Menu::Favorites)) });
                out
            }
            Menu::Presets => {
                let mut out: Vec<Slice> = self.presets.iter().take(10).filter_map(|p| self.piece_slice(&format!("preset:{}", p.name))).collect();
                out.push(sl(tr!("More…", "Mais…"), Icon::Library, Pick::Act(Act::Library)));
                out
            }
            Menu::Favorites => self.cfg.favorites.iter().filter_map(|f| self.piece_slice(f)).take(11).collect(),
            Menu::View => {
                let mut out = Vec::new();
                for (s, icon) in [(Shade::Normal, Icon::Shade), (Shade::Cel, Icon::Cel), (Shade::Flat, Icon::Flat), (Shade::XRay, Icon::XRay)] {
                    out.push(Slice { marked: self.shade == s, ..sl(s.name(), icon, Pick::Act(Act::Shade(s))) });
                }
                out.push(Slice { marked: self.cfg.wireframe, ..sl("Wireframe", Icon::Wire, Pick::Cmd(Cmd::Wireframe)) });
                out.push(Slice { marked: self.cfg.shadows, ..sl(tr!("Shadows", "Sombras"), Icon::Shadow, Pick::Cmd(Cmd::Shadows)) });
                out.push(sl(tr!("Focus", "Focar"), Icon::Focus, Pick::Cmd(Cmd::Focus)));
                for (v, icon, name) in [
                    (View::Persp, Icon::Block, tr!("3D view", "Vista 3D")),
                    (View::Top, Icon::Floor, tr!("Plan", "Planta")),
                    (View::Front, Icon::Front, tr!("Front", "Frente")),
                    (View::Side, Icon::Side, tr!("Side", "Lado")),
                ] {
                    out.push(Slice { marked: self.cam.view == v, ..sl(name, icon, Pick::Act(Act::View(v))) });
                }
                out.push(sl(tr!("Weather", "Clima"), Icon::Sun, Pick::Sub(Menu::Weather)));
                out
            }
            Menu::Weather => {
                let mut out: Vec<Slice> = WEATHERS
                    .iter()
                    .enumerate()
                    .map(|(i, w)| Slice { marked: self.cfg.weather_on && self.cfg.weather == w.id, ..sl(w.name(), w.icon(), Pick::Act(Act::Weather(Some(i)))) })
                    .collect();
                out.push(Slice { marked: !self.cfg.weather_on, ..sl(tr!("Off", "Desligado"), Icon::Off, Pick::Act(Act::Weather(None))) });
                out.push(sl(tr!("Music…", "Música…"), Icon::Note, Pick::Act(Act::Ambience(1))));
                out
            }
            _ => self.more_slices(menu),
        }
    }

    /// The slices of the wheels that open with a key and are used with clicks.
    fn more_slices(&self, menu: Menu) -> Vec<Slice> {
        let sl = |label: &str, icon: Icon, pick: Pick| Slice { label: label.to_string(), face: Face::Icon(icon), pick, marked: false, enabled: true };
        let mesh = |op: MeshOp| Pick::Cmd(Cmd::Mesh(op));
        match menu {
            Menu::Tools => [(Tool::Select, Cmd::ToolSelect), (Tool::Move, Cmd::ToolMove), (Tool::Scale, Cmd::ToolScale), (Tool::Rotate, Cmd::ToolRotate)]
                .into_iter()
                .map(|(t, c)| Slice { marked: self.tool == t, ..sl(Self::face_of(t).1, Self::face_of(t).0, Pick::Cmd(c)) })
                .collect(),
            Menu::Snap => {
                let c = &self.cfg;
                [
                    (Opt::Grid, tr!("Grid", "Grade"), Icon::Grid, c.move_snap_on),
                    (Opt::Guides, tr!("Guides", "Guias"), Icon::Focus, c.guides),
                    (Opt::Vertex, tr!("Corners", "Cantos"), Icon::Vertex, c.snap_vertex),
                    (Opt::Collide, tr!("Neighbours", "Vizinhas"), Icon::Collide, c.collide),
                    (Opt::Surface, tr!("Surface", "Superfície"), Icon::Ramp, c.follow_surface),
                    (Opt::Merge, tr!("Merge vertices", "Fundir vértices"), Icon::Union, c.auto_merge),
                ]
                .into_iter()
                .map(|(o, name, icon, on)| Slice { marked: on, ..sl(name, icon, Pick::Act(Act::Flip(o))) })
                .collect()
            }
            Menu::MeshDelete => vec![
                sl(tr!("Vertices", "Vértices"), Icon::Vertex, mesh(MeshOp::DeleteVerts)),
                sl(tr!("Edges", "Arestas"), Icon::Edge, mesh(MeshOp::DeleteEdges)),
                sl("Faces", Icon::Face, mesh(MeshOp::DeleteFaces)),
                sl(tr!("Dissolve", "Dissolver"), Icon::Union, mesh(MeshOp::Dissolve)),
            ],
            _ => vec![
                sl(tr!("At the center", "No centro"), Icon::Focus, mesh(MeshOp::Merge(MergeAt::Center))),
                sl(tr!("At the first", "No primeiro"), Icon::Prev, mesh(MeshOp::Merge(MergeAt::First))),
                sl(tr!("At the last", "No último"), Icon::Next, mesh(MeshOp::Merge(MergeAt::Last))),
                sl(tr!("Each group", "Cada grupo"), Icon::Model, mesh(MeshOp::Merge(MergeAt::Collapse))),
                sl(tr!("Close ones", "Os próximos"), Icon::Union, mesh(MeshOp::Weld)),
            ],
        }
    }

    pub fn open_wheel(&mut self, menu: Menu, at: Pos2, held: Option<Key>, screen: Rect, now: f64) {
        let slices = self.slices(menu);
        if slices.is_empty() {
            return;
        }
        let nested = self.wheel.busy();
        let n = slices.len();
        let mut l = Level {
            menu,
            slices,
            center: at,
            held,
            from: at,
            moved: held.is_none() && !nested,
            // A wheel inside another is already half open.
            t0: if nested { now - (OPEN * 0.5) as f64 } else { now },
            hover: None,
            glow: vec![0.0; n],
            angle: 0.0,
            angle_a: 0.0,
        };
        l.center = fit(at, screen, l.ring());
        self.wheel.levels.push(l);
        self.sound(Sfx::WheelOpen, 1.0);
    }

    /// The key side of the wheels. Returns true while one is open: the other
    /// shortcuts wait.
    pub fn wheel_keys(&mut self, ctx: &egui::Context, typing: bool) -> bool {
        let (now, mouse, screen, esc, focused) = ctx.input(|i| (i.time, i.pointer.latest_pos(), i.screen_rect(), i.key_pressed(Key::Escape), i.focused));
        if self.wheel.busy() {
            if esc {
                self.wheel_back(now);
            } else if !focused {
                self.close_wheel(None, now);
            }
            return true;
        }
        if self.wheel.press.is_none() && !typing && self.handling() == Handling::None {
            let pressed = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none() => {
                        let mesh = self.edit.is_some();
                        [Cmd::BuildWheel, Cmd::Wireframe].into_iter().find(|c| self.keys.find(crate::keys::Combo::plain(*key), mesh) == Some(*c)).map(|c| (c, *key))
                    }
                    _ => None,
                })
            });
            if let Some((cmd, key)) = pressed {
                self.wheel.press = Some(Press { cmd, key, at: mouse.filter(|p| screen.contains(*p)).unwrap_or(screen.center()), t0: now });
            }
        }
        let Some(p) = &self.wheel.press else { return false };
        let (cmd, key, at, t0) = (p.cmd, p.key, p.at, p.t0);
        let down = ctx.input(|i| i.key_down(key));
        let flicked = mouse.map_or(false, |m| m.distance(at) > DEAD);
        if !down && !flicked {
            self.wheel.press = None;
            if focused {
                self.wheel_tap(cmd);
            }
        } else if now - t0 > TAP || flicked {
            self.wheel.press = None;
            self.open_wheel(if cmd == Cmd::BuildWheel { Menu::Build } else { Menu::View }, at, Some(key), screen, now);
            return true;
        } else {
            ctx.request_repaint();
        }
        false
    }

    /// The key was tapped instead of held.
    fn wheel_tap(&mut self, cmd: Cmd) {
        if cmd != Cmd::BuildWheel {
            self.run_cmd(cmd);
            return;
        }
        let id = self.cfg.last_piece.clone();
        if let Some((_, _, act)) = self.piece(&id).or_else(|| self.piece("block")) {
            // Tapping again puts the piece away.
            let using = match act {
                Act::Tool(t) => self.tool == t,
                _ => self.tool == Tool::Stamp,
            };
            self.acts.push(if using { Act::Tool(Tool::Select) } else { act });
        }
    }

    fn wheel_back(&mut self, now: f64) {
        if self.wheel.levels.len() > 1 {
            self.wheel.levels.pop();
            if let Some(l) = self.wheel.levels.last_mut() {
                l.held = None;
                l.moved = false;
                l.t0 = now - (OPEN * 0.5) as f64;
            }
            self.sound(Sfx::WheelClose, 1.0);
        } else {
            self.close_wheel(None, now);
        }
    }

    fn close_wheel(&mut self, chosen: Option<usize>, now: f64) {
        if let Some(level) = self.wheel.levels.pop() {
            self.wheel.closing = Some(Closing { level, t0: now, chosen });
        }
        self.wheel.levels.clear();
        self.sound(if chosen.is_some() { Sfx::WheelConfirm } else { Sfx::WheelClose }, 1.0);
    }

    fn wheel_pick(&mut self, i: usize, screen: Rect, now: f64) {
        let Some(l) = self.wheel.levels.last() else { return };
        let (pick, center) = (l.slices[i].pick.clone(), l.center);
        if let Pick::Sub(menu) = pick {
            self.open_wheel(menu, center, None, screen, now);
            return;
        }
        self.close_wheel(Some(i), now);
        match pick {
            Pick::Piece(id) => {
                if let Some((_, _, act)) = self.piece(&id) {
                    self.cfg.last_piece = id;
                    self.acts.push(act);
                }
            }
            Pick::Act(a) => self.acts.push(a),
            Pick::Cmd(c) => self.run_cmd(c),
            Pick::Sub(_) => {}
        }
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.cfg.favorites.iter().any(|f| f == id)
    }

    pub fn toggle_favorite(&mut self, id: &str) {
        if self.is_favorite(id) {
            self.cfg.favorites.retain(|f| f != id);
        } else {
            self.cfg.favorites.push(id.to_string());
        }
        self.cfg.save();
        self.sound(Sfx::Swap, 1.0);
    }

    /// The mouse side of the wheels, and their drawing.
    pub fn wheel_ui(&mut self, ctx: &egui::Context) {
        let (now, dt, screen) = ctx.input(|i| (i.time, i.stable_dt.min(0.05), i.screen_rect()));
        if let Some(c) = &self.wheel.closing {
            if now - c.t0 > CLOSE as f64 {
                self.wheel.closing = None;
            } else {
                let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("wheel_closing")));
                self.paint_wheel(&p, &c.level, screen, now, Some((((now - c.t0) as f32 / CLOSE).min(1.0), c.chosen)));
            }
            ctx.request_repaint();
        }
        if !self.wheel.busy() {
            return;
        }
        ctx.request_repaint();

        // Covers the window, so nothing under the wheel sees the mouse.
        let resp = egui::Area::new(egui::Id::new("wheel"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| ui.allocate_response(screen.size(), Sense::click()))
            .inner;
        let (mouse, left, right) = ctx.input(|i| {
            use egui::PointerButton::*;
            (i.pointer.latest_pos().unwrap_or(screen.center()), i.pointer.button_pressed(Primary), i.pointer.button_pressed(Secondary))
        });
        let mut fresh = false;
        if let Some(l) = self.wheel.levels.last_mut() {
            l.moved |= mouse.distance(l.from) > 5.0;
            let n = l.slices.len();
            let hover = slice_at(mouse - l.center, n).filter(|i| l.moved && l.slices[*i].enabled);
            fresh = hover != l.hover && hover.is_some();
            l.hover = hover;
            for (i, g) in l.glow.iter_mut().enumerate() {
                let to = if hover == Some(i) { 1.0 } else { 0.0 };
                *g += (to - *g) * (dt * 22.0).min(1.0);
            }
            if let Some(i) = hover {
                let to = TAU * i as f32 / n as f32;
                // The short way around; straight there when it was not showing.
                let d = (to - l.angle + PI).rem_euclid(TAU) - PI;
                l.angle += if l.angle_a < 0.05 { d } else { d * (dt * 26.0).min(1.0) };
            }
            let to = if hover.is_some() { 1.0 } else { 0.0 };
            l.angle_a += (to - l.angle_a) * (dt * 24.0).min(1.0);
        }
        if fresh {
            self.sound(Sfx::WheelSlice, 1.0);
        }

        let l = self.wheel.levels.last().expect("a wheel is open");
        let released = l.held.map_or(false, |k| !ctx.input(|i| i.key_down(k)));
        let (hover, center) = (l.hover, l.center);
        let piece = hover.and_then(|i| match &l.slices[i].pick {
            Pick::Piece(id) => Some(id.clone()),
            _ => None,
        });
        let p = ctx.layer_painter(resp.layer_id);
        self.paint_wheel(&p, l, screen, now, None);
        if released || left {
            match hover {
                Some(i) => self.wheel_pick(i, screen, now),
                None if released => self.close_wheel(None, now),
                // A click in the middle goes back.
                None if mouse.distance(center) < DEAD => self.wheel_back(now),
                None => {}
            }
        } else if right {
            match piece {
                Some(id) => {
                    self.toggle_favorite(&id);
                    let menu = self.wheel.levels.last().map(|l| l.menu);
                    if let Some(menu) = menu {
                        let slices = self.slices(menu);
                        if slices.is_empty() {
                            self.wheel_back(now);
                        } else if let Some(l) = self.wheel.levels.last_mut() {
                            l.glow.resize(slices.len(), 0.0);
                            l.hover = None;
                            l.slices = slices;
                        }
                    }
                }
                None => self.wheel_back(now),
            }
        }
    }

    /// `closing`: how far it has closed (0 to 1) and the slice that was picked.
    fn paint_wheel(&self, p: &egui::Painter, l: &Level, screen: Rect, now: f64, closing: Option<(f32, Option<usize>)>) {
        let t = self.theme();
        let age = (now - l.t0) as f32;
        let k = (age / OPEN).clamp(0.0, 1.0);
        let u = k - 1.0;
        // Overshoots a little as it opens.
        let opened = 1.0 + 2.70158 * u * u * u + 1.70158 * u * u;
        let (scale, fade) = match closing {
            None => (0.85 + 0.15 * opened, k),
            Some((c, _)) => (1.0 - 0.15 * c * c, 1.0 - c * c),
        };
        let (c, n, item, ring) = (l.center, l.slices.len(), l.item_r() * scale, l.ring() * scale);
        let rad = l.radius() * scale;
        let step = TAU / n.max(1) as f32;
        let bright = if t.dark { mix(t.accent, Color32::WHITE, 0.45) } else { t.accent };
        let on_bright = if t.dark { mix(t.accent, Color32::BLACK, 0.78) } else { t.on_accent };
        let a = |c: Color32, k: f32| c.gamma_multiply((k * fade).clamp(0.0, 1.0));

        p.circle_filled(c, ring + 7.0, a(t.panel, 0.84));
        p.circle_stroke(c, ring + 7.0, Stroke::new(1.0_f32, a(t.border, 0.9)));
        p.circle_stroke(c, rad, Stroke::new(1.0_f32, a(t.text, 0.08)));
        if closing.is_none() && l.angle_a > 0.01 {
            let half = step * 0.5 - 0.04;
            let pts = (0..=24).map(|i| c + egui::Vec2::angled(l.angle - PI * 0.5 - half + 2.0 * half * i as f32 / 24.0) * ring).collect();
            p.add(egui::Shape::line(pts, Stroke::new(3.0_f32, a(bright, l.angle_a))));
            let d = egui::Vec2::angled(l.angle - PI * 0.5);
            p.line_segment([c + d * 14.0, c + d * 30.0], Stroke::new(3.0_f32, a(bright, l.angle_a)));
        }

        for (i, s) in l.slices.iter().enumerate() {
            // One after the other, each sliding in from the side.
            let e = ((age - i as f32 * CASCADE) / ENTER).clamp(0.0, 1.0);
            let e = if closing.is_some() { 1.0 } else { 1.0 - (1.0 - e).powi(3) };
            let g = l.glow.get(i).copied().unwrap_or(0.0);
            let (mut size, mut alpha) = (1.0, e * if s.enabled { 1.0 } else { 0.4 });
            if let Some((c, chosen)) = closing {
                if chosen == Some(i) {
                    size = 1.0 + 0.08 * (PI * c).sin();
                } else if chosen.is_some() {
                    size = 1.0 - 0.2 * c;
                    alpha *= 1.0 - c;
                }
            }
            let ang = step * i as f32 - (1.0 - e) * 0.35;
            let d = vec2(ang.sin(), -ang.cos());
            let at = c + d * (rad * (0.72 + 0.28 * e) + HOVER_OUT * g);
            let r = item * size * (1.0 + (HOVER_SCALE - 1.0) * g);
            p.circle_filled(at, r, a(mix(t.widget, bright, g), alpha));
            if s.marked {
                p.circle_stroke(at, r + 3.0, Stroke::new(1.5_f32, a(bright, alpha)));
            }
            let fg = mix(t.text, on_bright, g);
            match &s.face {
                Face::Icon(icon) => {
                    let side = 24.0 * r / ITEM;
                    icons::paint(p, Rect::from_center_size(at, vec2(side, side)), *icon, a(fg, alpha));
                }
                Face::Preset(i) => {
                    let side = r * 1.32;
                    if let Some(th) = self.thumb(*i) {
                        th.paint(p, Rect::from_center_size(at, vec2(side, side)), alpha * fade, self.mats.shot(th.key));
                    }
                }
            }
            if matches!(s.pick, Pick::Sub(_)) {
                for x in [-4.5, 0.0, 4.5] {
                    p.circle_filled(at + vec2(x, r * 0.74), 1.4, a(fg, alpha));
                }
            }
            if let Pick::Piece(id) = &s.pick {
                if self.is_favorite(id) {
                    icons::paint(p, Rect::from_center_size(at + vec2(0.72, -0.72) * r, vec2(13.0, 13.0)), Icon::Star, a(Color32::from_rgb(255, 217, 138), alpha));
                }
            }
            self.wheel_label(p, l, s, dir(i, n), c, ring, screen, g, a(Color32::WHITE, alpha).a() as f32 / 255.0);
        }

        p.circle_filled(c, 10.0 * scale, a(t.widget, 1.0));
        p.circle_stroke(c, 10.0 * scale, Stroke::new(1.0_f32, a(t.border, 1.0)));
        let title = match l.menu {
            Menu::Build => tr!("Build", "Construir"),
            Menu::Presets => "Presets",
            Menu::Favorites => tr!("Favorites", "Favoritos"),
            Menu::View => tr!("View", "Vista"),
            Menu::Weather => tr!("Weather", "Clima"),
            Menu::Tools => tr!("Tools", "Ferramentas"),
            Menu::Snap => tr!("Snap to", "Encaixar"),
            Menu::MeshDelete => tr!("Delete", "Excluir"),
            Menu::MeshMerge => tr!("Merge", "Fundir"),
        };
        p.text(c - vec2(0.0, 24.0), Align2::CENTER_CENTER, title, FontId::new(12.5, crate::theme::semibold()), a(t.text, 1.0));
        if l.held.is_none() && closing.is_none() {
            icons::paint(p, Rect::from_center_size(c, vec2(9.0, 9.0)), if self.wheel.levels.len() > 1 { Icon::Back } else { Icon::Close }, a(t.text_dim, 1.0));
        }
    }

    /// Name of a slice in a pill outside the wheel, in the slice's direction.
    fn wheel_label(&self, p: &egui::Painter, l: &Level, s: &Slice, d: egui::Vec2, c: Pos2, ring: f32, screen: Rect, glow: f32, alpha: f32) {
        let t = self.theme();
        let color = mix(t.text_dim, t.text, 0.4 + 0.6 * glow);
        let mut job = egui::text::LayoutJob::simple_singleline(s.label.clone(), FontId::proportional(12.0), color.gamma_multiply(alpha));
        job.wrap = egui::text::TextWrapping::truncate_at_width(LABEL_MAX);
        let galley = p.layout_job(job);
        let size = galley.size() + vec2(16.0, 8.0);
        let _ = l;
        let at = c + d * (ring + 13.0) + vec2(d.x * size.x * 0.5, d.y * size.y * 0.5);
        let mut r = Rect::from_center_size(at, size);
        let inside = screen.shrink(4.0);
        r = r.translate(vec2((inside.left() - r.left()).max(0.0) - (r.right() - inside.right()).max(0.0), (inside.top() - r.top()).max(0.0) - (r.bottom() - inside.bottom()).max(0.0)));
        p.rect_filled(r, 9.0, mix(t.panel, t.hover, glow).gamma_multiply(alpha * 0.92));
        p.galley(r.center() - galley.size() * 0.5, galley, color);
    }

    /// The thumbnail of a preset, made the first time it is asked for.
    pub fn thumb(&self, i: usize) -> Option<std::rc::Rc<art::Thumb>> {
        let preset = self.presets.get(i)?;
        let key = art::thumb_key(preset, &self.mats);
        let mut all = self.thumbs.borrow_mut();
        Some(all.entry(key).or_insert_with(|| std::rc::Rc::new(art::Thumb::new(preset, key, &self.mats))).clone())
    }

    /// Title with the key of the wheel, for the button that opens it.
    pub fn wheel_tip(&self) -> String {
        let k = self.keys.text(Cmd::BuildWheel);
        if k.is_empty() {
            tr!("Build wheel", "Roda de construir").to_string()
        } else {
            trf!("Build wheel: hold {k}, point at a piece and let go. A tap picks the last one.", "Roda de construir: segure {k}, aponte para a peça e solte. Um toque pega a última.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_slice_is_up_and_they_go_clockwise() {
        for n in [2, 5, 8, 11] {
            for i in 0..n {
                assert_eq!(slice_at(dir(i, n) * 90.0, n), Some(i), "slice {i} of {n}");
            }
        }
        assert_eq!(slice_at(vec2(60.0, 0.0), 4), Some(1));
        assert_eq!(slice_at(vec2(5.0, 5.0), 4), None);
        assert_eq!(slice_at(vec2(60.0, 0.0), 0), None);
    }

    #[test]
    fn slices_never_touch_and_the_wheel_fits_the_screen() {
        for n in 2..=14 {
            for item in [ITEM, ITEM_THUMB] {
                let r = radius(n, item);
                let apart = ((dir(0, n) - dir(1, n)) * r).length();
                assert!(apart > 2.0 * item * HOVER_SCALE, "{n} slices are {apart} apart");
            }
        }
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0));
        assert_eq!(fit(pos2(10.0, 690.0), screen, 140.0), pos2(187.0, 513.0));
        assert_eq!(fit(pos2(500.0, 300.0), screen, 140.0), pos2(500.0, 300.0));
    }
}
