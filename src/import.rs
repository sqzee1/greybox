//! Bringing models into the scene: placing them in the world, or in the place
//! of the parts that are there, with the size those have.

use crate::app::{App, Ask, Tool};
use crate::audio::Sfx;
use crate::keys::Cmd;
use crate::materials::Surface;
use crate::mesh::{PolyMesh, Quick, Skin};
use crate::models::{self, Model, Paint};
use crate::scene::{Id, Kind, Part, Scene, Shape, Tree, DEFAULT_COLOR, MIN_SIZE, ROOT};
use crate::theme::Theme;
use eframe::egui;
use glam::{Quat, Vec3};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;

/// What to do with a model once it is read.
#[derive(Clone)]
pub enum Goal {
    /// Into the world, on the ground at this point.
    Place(Vec3),
    /// In the place of these.
    Replace(Vec<Id>),
}

/// A piece ready to go into the scene, as many times as wanted.
struct Slab {
    name: String,
    mesh: Rc<PolyMesh>,
    mid: Vec3,
    size: Vec3,
    color: [u8; 3],
    mat: Option<Rc<Surface>>,
}

pub struct Ready {
    pub name: String,
    slabs: Vec<Slab>,
    mid: Vec3,
    size: Vec3,
}

/// A box with a place, a turn and a size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub pos: Vec3,
    pub rot: Quat,
    pub size: Vec3,
}

/// How a model was put in the place of something, to be able to change it.
#[derive(Clone)]
pub struct Fitted {
    id: Id,
    model: Rc<Ready>,
    spot: Spot,
    /// Quarter turns.
    turn: u8,
    /// Its own proportions, inside of the box.
    keep: bool,
    /// The box it ended up with, to tell if it was changed since.
    made: Spot,
}

/// What was asked for in the properties. It waits for the panels to be done
/// with the parts it takes away.
pub enum Swap {
    To(Rc<Ready>, Vec<Id>),
    Fit(Vec<Fitted>),
    Block,
}

pub struct Loading {
    rx: mpsc::Receiver<Result<Model, String>>,
    goal: Goal,
    name: String,
    since: f64,
}

/// Points and normals of a mesh made of loose triangles, in its unit box.
fn boxed(p: models::Piece) -> (PolyMesh, Vec3, Vec3) {
    let (lo, hi) = p.verts.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let (mid, size) = ((lo + hi) * 0.5, (hi - lo).max(Vec3::splat(1e-4)));
    let verts = p.verts.iter().map(|v| (*v - mid) / size).collect();
    // Resizing the box turns the normals the other way around.
    let nrm = p
        .nrm
        .iter()
        .map(|n| {
            let n = *n * size;
            let n = n / n.abs().max_element().max(1e-12) * 127.0;
            [n.x as i8, n.y as i8, n.z as i8]
        })
        .collect();
    (PolyMesh { verts, faces: p.faces, skin: Some(Rc::new(Skin { uv: p.uv, nrm, quick: Quick::default() })) }, mid, size)
}

impl Ready {
    /// The model inside of a box.
    fn fit(&self, s: &Spot, turn: u8, keep: bool) -> (Tree, Spot) {
        let odd = turn % 2 == 1;
        let own = self.size.max(Vec3::splat(1e-4));
        let own = if odd { Vec3::new(own.z, own.y, own.x) } else { own };
        let mut k = s.size / own;
        // What is flat stays flat instead of being stretched out of nothing.
        for i in 0..3 {
            if own[i] < 1e-3 {
                k[i] = 1.0;
            }
        }
        let mut made = *s;
        if keep {
            let least = (0..3).filter(|i| own[*i] >= 1e-3).map(|i| k[i]).fold(f32::INFINITY, f32::min);
            k = Vec3::splat(if least.is_finite() { least } else { 1.0 });
            made.size = own * k;
            // Standing on the bottom of the box.
            made.pos += s.rot * Vec3::Y * ((made.size.y - s.size.y) * 0.5);
        }
        (self.build(&made, if odd { Vec3::new(k.z, k.y, k.x) } else { k }, turn), made)
    }

    fn build(&self, at: &Spot, k: Vec3, turn: u8) -> Tree {
        let rot = (at.rot * Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2)).normalize();
        let part = |s: &Slab| {
            let mut p = Part::block(at.pos + rot * ((s.mid - self.mid) * k), (s.size * k).max(Vec3::splat(1e-3)), s.color);
            p.rot = rot;
            p.shape = Shape::Mesh(s.mesh.clone());
            p.mat = s.mat.clone();
            p
        };
        match &self.slabs[..] {
            [one] => Tree::part(&self.name, part(one)),
            all => Tree::group(&self.name, Kind::Model, all.iter().map(|s| Tree::part(&s.name, part(s))).collect()),
        }
    }
}

/// The box around something in the scene, turned as its parts are when they
/// are all turned the same way.
pub fn spot_of(scene: &Scene, id: Id) -> Option<Spot> {
    if let Some(p) = scene.part(id) {
        return Some(Spot { pos: p.pos, rot: p.rot, size: p.size });
    }
    let mut ids = Vec::new();
    scene.parts_under(id, &mut ids);
    around(&ids.iter().filter_map(|i| scene.part(*i)).filter(|p| !p.negative).collect::<Vec<_>>())
}

/// The box around some parts.
pub fn around(parts: &[&Part]) -> Option<Spot> {
    let rot = parts.first()?.rot;
    let same = parts.iter().all(|p| p.rot.angle_between(rot) < 1e-3);
    let rot = if same { rot } else { Quat::IDENTITY };
    let inv = rot.inverse();
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for p in parts {
        let mut q = Part::block(p.pos, p.size, p.color);
        (q.pos, q.rot) = (inv * p.pos, (inv * p.rot).normalize());
        let (a, b) = q.aabb();
        (lo, hi) = (lo.min(a), hi.max(b));
    }
    Some(Spot { pos: rot * ((lo + hi) * 0.5), rot, size: hi - lo })
}

fn close(a: &Spot, b: &Spot) -> bool {
    let tol = 1e-2 * (1.0 + a.size.max_element() * 0.01);
    a.pos.distance(b.pos) < tol && a.size.distance(b.size) < tol && a.rot.angle_between(b.rot) < 1e-2
}

impl App {
    /// Starts reading model files, each on its own thread.
    pub fn import_models(&mut self, files: Vec<PathBuf>, goal: Goal, ctx: &egui::Context, now: f64) {
        let mut at = 0.0;
        for file in files {
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            let name = file.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
            let goal = match &goal {
                // Side by side when there are several.
                Goal::Place(p) => Goal::Place(*p + Vec3::X * at),
                g => g.clone(),
            };
            at += 10.0;
            std::thread::spawn(move || {
                // A file no one expected must not take the app with it.
                let res = std::panic::catch_unwind(|| models::read(&file)).unwrap_or_else(|_| Err(tr!("the file is damaged", "o arquivo está danificado").into()));
                let _ = tx.send(res);
                ctx.request_repaint();
            });
            self.loading.push(Loading { rx, goal, name, since: now });
        }
    }

    /// Takes in the models that are ready.
    pub fn poll_models(&mut self, ctx: &egui::Context, now: f64) {
        for s in std::mem::take(&mut self.swaps) {
            match s {
                Swap::To(m, ids) => {
                    self.replace_with(&m, &ids, now);
                }
                Swap::Fit(f) => {
                    self.push_undo();
                    self.put_models(f, now);
                }
                Swap::Block => self.back_to_block(now),
            }
        }
        if self.loading.is_empty() {
            return;
        }
        let mut done = Vec::new();
        self.loading.retain(|l| match l.rx.try_recv() {
            Ok(r) => {
                done.push((l.goal.clone(), l.name.clone(), r));
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (goal, name, res) in done {
            match res {
                Ok(m) => self.take_model(m, goal, now),
                Err(e) => {
                    self.say(trf!("Could not read {name}: {e}", "Não deu para ler {name}: {e}"), true, now);
                    self.sound(Sfx::Error, 1.0);
                }
            }
        }
        if let Some(l) = self.loading.first().filter(|l| now - l.since > 0.25) {
            let name = l.name.clone();
            self.say(trf!("Reading {name}…", "Lendo {name}…"), false, now);
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    fn take_model(&mut self, m: Model, goal: Goal, now: f64) {
        let (tris, zoom) = (m.tris(), m.zoom);
        let (lo, hi) = m.bounds();
        let mut paints: Vec<([u8; 3], Option<Rc<Surface>>)> = Vec::new();
        let mut lost = 0;
        for p in m.paints {
            let on = |id: &str| Some(Rc::new(Surface { id: id.into(), scale: 1.0, turn: 0.0, tint: false }));
            paints.push(match p {
                Paint::Stock(id, c) => (c, on(id)),
                Paint::Own(mat, images) => {
                    let color = mat.color;
                    match self.mats.adopt(mat, images, false) {
                        Ok(slot) => (color, on(&self.mats.list[slot as usize].mat.id)),
                        Err(_) => {
                            lost += 1;
                            (color, on("smooth"))
                        }
                    }
                }
            });
        }
        let slabs: Vec<Slab> = m
            .pieces
            .into_iter()
            .map(|p| {
                let (color, mat) = p.mat.and_then(|i| paints.get(i).cloned()).unwrap_or_else(|| (DEFAULT_COLOR, Some(Rc::new(Surface { id: "smooth".into(), scale: 1.0, turn: 0.0, tint: false }))));
                let (name, color) = (p.name.clone(), p.color.unwrap_or(color));
                let (mesh, mid, size) = boxed(p);
                Slab { name, mesh: Rc::new(mesh), mid, size, color, mat }
            })
            .collect();
        let ready = Rc::new(Ready { name: m.name, slabs, mid: (lo + hi) * 0.5, size: hi - lo });
        self.models.retain(|r| r.name != ready.name);
        self.models.insert(0, ready.clone());
        self.models.truncate(12);
        let mut msg = trf!("{} · {} parts, {tris} triangles", "{} · {} peças, {tris} triângulos", ready.name, ready.slabs.len());
        if zoom != 1.0 && matches!(goal, Goal::Place(_)) {
            msg += &trf!(" · resized {zoom}× to make sense here", " · redimensionado {zoom}× para fazer sentido aqui");
        }
        if lost > 0 {
            msg += &trf!(" · {lost} material(s) could not be read", " · {lost} material(is) não puderam ser lidos");
        }
        match goal {
            Goal::Place(at) => self.place_model(&ready, at, now),
            Goal::Replace(ids) => {
                if !self.replace_with(&ready, &ids, now) {
                    return;
                }
            }
        }
        self.say(msg, false, now);
    }

    fn place_model(&mut self, m: &Rc<Ready>, at: Vec3, now: f64) {
        self.push_undo();
        let spot = Spot { pos: at + Vec3::Y * (m.size.y * 0.5), rot: Quat::IDENTITY, size: m.size };
        let (tree, _) = m.fit(&spot, 0, false);
        let parent = self.insert_parent();
        let id = self.scene.insert_tree(parent, None, &tree);
        // Ready to be moved, whatever was being built.
        if self.tool.is_layout() {
            self.set_tool(Tool::Select);
        }
        self.set_sel(vec![id]);
        self.reveal(id);
        self.touch();
        self.relist(now);
        self.piece_placed(id, Vec3::Y, now);
    }

    /// Puts a model in the place of each of these.
    pub fn replace_with(&mut self, m: &Rc<Ready>, ids: &[Id], now: f64) -> bool {
        let ids: Vec<Id> = self.scene.top_level(ids).into_iter().filter(|id| *id != ROOT && self.scene.exists(*id)).collect();
        let todo: Vec<Fitted> = ids.iter().filter_map(|id| Some((*id, spot_of(&self.scene, *id)?))).map(|(id, spot)| Fitted { id, model: m.clone(), spot, turn: 0, keep: false, made: spot }).collect();
        if todo.is_empty() {
            self.say(tr!("What was going to be replaced is no longer there.", "O que ia ser substituído não está mais lá."), true, now);
            return false;
        }
        self.push_undo();
        self.put_models(todo, now);
        true
    }

    /// Takes out what is there and puts the model in with these options.
    fn put_models(&mut self, todo: Vec<Fitted>, now: f64) {
        let mut sel = Vec::new();
        for mut f in todo {
            if !self.scene.exists(f.id) {
                continue;
            }
            let (tree, made) = f.model.fit(&f.spot, f.turn, f.keep);
            let parent = self.scene.node(f.id).parent;
            let index = self.scene.index_in_parent(f.id);
            // What a wall or stairs were made by no longer holds.
            if parent != ROOT {
                self.scene.node_mut(parent).recipe = None;
            }
            self.fitted.retain(|o| o.id != f.id);
            self.scene.remove(f.id);
            f.id = self.scene.insert_tree(parent, Some(index), &tree);
            f.made = made;
            sel.push(f.id);
            self.fitted.push(f);
        }
        let old = self.fitted.len().saturating_sub(400);
        self.fitted.drain(..old);
        let mut parts = Vec::new();
        sel.iter().for_each(|id| self.scene.parts_under(*id, &mut parts));
        self.set_sel(sel);
        self.touch();
        self.relist(now);
        let parts: Vec<(Id, Part)> = parts.iter().filter_map(|id| self.scene.part(*id).map(|p| (*id, p.clone()))).collect();
        self.fx.popped(&parts, now);
        self.sound(Sfx::Swap, 1.0);
    }

    /// How the selection was put in the place of something, if that is what it is.
    fn fits(&self) -> Option<Vec<Fitted>> {
        let ids = self.scene.top_level(&self.sel);
        let found: Vec<Fitted> = ids
            .iter()
            .filter_map(|id| {
                let mut f = self.fitted.iter().find(|f| f.id == *id)?.clone();
                // Moved or resized since: the new place is what counts.
                let now = spot_of(&self.scene, *id)?;
                let turn = Quat::from_rotation_y(f.turn as f32 * std::f32::consts::FRAC_PI_2);
                let odd = f.turn % 2 == 1;
                let now = Spot { rot: (now.rot * turn.inverse()).normalize(), size: if odd { Vec3::new(now.size.z, now.size.y, now.size.x) } else { now.size }, ..now };
                if !close(&now, &f.made) {
                    (f.spot, f.made) = (now, now);
                }
                Some(f)
            })
            .collect();
        (!found.is_empty() && found.len() == ids.len()).then_some(found)
    }

    /// Turns whatever is selected into plain blocks of the same size.
    pub fn back_to_block(&mut self, now: f64) {
        let ids: Vec<Id> = self.scene.top_level(&self.sel).into_iter().filter(|id| *id != ROOT).collect();
        let fits = self.fits().unwrap_or_default();
        let spots: Vec<(Id, Spot)> = ids.iter().filter_map(|id| Some((*id, fits.iter().find(|f| f.id == *id).map(|f| f.spot).or_else(|| spot_of(&self.scene, *id))?))).collect();
        if spots.is_empty() {
            return;
        }
        self.push_undo();
        let mut sel = Vec::new();
        for (id, s) in spots {
            let mut p = Part::block(s.pos, s.size.max(Vec3::splat(MIN_SIZE)), DEFAULT_COLOR);
            p.rot = s.rot;
            let mut under = Vec::new();
            self.scene.parts_under(id, &mut under);
            let model = under.iter().filter_map(|i| self.scene.part(*i)).any(|q| q.shape.mesh().skin.is_some());
            if let Some(q) = under.iter().filter_map(|i| self.scene.part(*i)).find(|q| !q.negative).filter(|_| !model) {
                p.paint_like(q);
            }
            let (parent, index) = (self.scene.node(id).parent, self.scene.index_in_parent(id));
            if parent != ROOT {
                self.scene.node_mut(parent).recipe = None;
            }
            self.scene.remove(id);
            sel.push(self.scene.insert_tree(parent, Some(index), &Tree::part(tr!("Block", "Bloco"), p)));
        }
        let parts: Vec<(Id, Part)> = sel.iter().filter_map(|id| self.scene.part(*id).map(|p| (*id, p.clone()))).collect();
        self.set_sel(sel);
        self.touch();
        self.relist(now);
        self.fx.popped(&parts, now);
        self.sound(Sfx::Swap, 0.9);
    }

    /// Asks for the model that goes in the place of the selection.
    pub fn ask_replacement(&mut self, ctx: &egui::Context, now: f64) {
        let ids = self.scene.top_level(&self.sel);
        if ids.is_empty() {
            self.say(tr!("Select what the model will replace.", "Selecione o que o modelo vai substituir."), true, now);
            return;
        }
        self.ask(ctx, Ask::Model(Goal::Replace(ids)));
    }

    /// Where a model lands: under the mouse, or in the middle of the view.
    pub fn landing(&self, ctx: &egui::Context, mouse: bool) -> Vec3 {
        let screen = ctx.screen_rect();
        let at = if mouse && screen.contains(self.mouse) { self.mouse } else { screen.center() };
        let v = crate::viewport::Vp { rect: screen, aspect: screen.aspect_ratio(), m: self.cam.view_proj(screen.aspect_ratio()) };
        let (o, d) = self.cam.ray(v.ndc(at), v.aspect);
        let p = match self.pick(o, d, false) {
            Some(h) if h.normal.y > 0.5 => h.point,
            _ if d.y < -0.02 && -o.y / d.y > 0.0 && -o.y / d.y < 400.0 => o + d * (-o.y / d.y),
            _ => {
                let p = o + d * 30.0;
                Vec3::new(p.x, 0.0, p.z)
            }
        };
        Vec3::new(self.snap(p.x), p.y, self.snap(p.z))
    }

    /// MODEL, in the properties: replacing by a model and how it fits.
    pub fn model_section(&mut self, ui: &mut egui::Ui, t: &Theme) {
        if !self.fold(ui, t, "model", tr!("MODEL", "MODELO"), true) {
            return;
        }
        let now = self.now;
        let key = self.keys.text(Cmd::Replace);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr!("Replace with a model…", "Substituir por modelo…"))
                .on_hover_text(trf!(
                    "Puts a model from Blender or any other program (.glb, .fbx, .obj, .blend, .stl) in the place of the selection, with its size  {key}",
                    "Põe um modelo do Blender ou de outro programa (.glb, .fbx, .obj, .blend, .stl) no lugar da seleção, com o tamanho dela  {key}"
                ))
                .clicked()
            {
                self.ask_replacement(&ui.ctx().clone(), now);
            }
            if !self.models.is_empty() {
                let mut pick = None;
                ui.menu_button(tr!("Used ones", "Já usados"), |ui| {
                    ui.set_min_width(170.0);
                    for m in &self.models {
                        if ui.button(&m.name).clicked() {
                            pick = Some(m.clone());
                            ui.close_menu();
                        }
                    }
                });
                if let Some(m) = pick {
                    self.swaps.push(Swap::To(m, self.sel.clone()));
                }
            }
        });
        let fits = self.fits();
        if let Some(mut f) = fits {
            let mut keep = f.iter().all(|f| f.keep);
            let mut change = false;
            if ui.checkbox(&mut keep, tr!("Keep its proportions", "Manter as proporções")).on_hover_text(tr!("Off: it is stretched to fill the whole box", "Desligado: ele estica para ocupar a caixa toda")).changed() {
                f.iter_mut().for_each(|f| f.keep = keep);
                change = true;
            }
            ui.horizontal(|ui| {
                if ui.button(tr!("Turn 90°", "Girar 90°")).on_hover_text(tr!("Turns the model inside of the same box", "Gira o modelo dentro da mesma caixa")).clicked() {
                    f.iter_mut().for_each(|f| f.turn = (f.turn + 1) % 4);
                    change = true;
                }
                if ui.button(tr!("Back to a block", "Voltar a ser bloco")).clicked() {
                    self.swaps.push(Swap::Block);
                }
            });
            if change {
                self.swaps.push(Swap::Fit(f));
            }
            return;
        }
        // An edited mesh, or a model that came in by itself.
        let meshes = self.scene.top_level(&self.sel).iter().filter_map(|id| self.scene.part(*id)).any(|p| matches!(p.shape, Shape::Mesh(_)) && p.merged.is_none() && p.wall.is_none() && p.open.is_none());
        if meshes && ui.button(tr!("Turn into a block", "Virar bloco")).on_hover_text(tr!("A plain block again, with the size of the mesh", "Um bloco simples de novo, do tamanho da malha")).clicked() {
            self.swaps.push(Swap::Block);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Ready {
        // 4 × 2 × 8, in two halves.
        let cube = |mid: Vec3, size: Vec3, name: &str| Slab { name: name.into(), mesh: Rc::new(PolyMesh::block()), mid, size, color: [9; 3], mat: None };
        Ready { name: "Car".into(), slabs: vec![cube(Vec3::new(0.0, 0.5, 0.0), Vec3::new(4.0, 1.0, 8.0), "low"), cube(Vec3::new(0.0, 1.5, 0.0), Vec3::new(4.0, 1.0, 8.0), "high")], mid: Vec3::new(0.0, 1.0, 0.0), size: Vec3::new(4.0, 2.0, 8.0) }
    }

    #[test]
    fn a_model_takes_the_size_of_what_it_replaces() {
        let m = ready();
        let spot = Spot { pos: Vec3::new(5.0, 3.0, 1.0), rot: Quat::from_rotation_y(0.4), size: Vec3::new(10.0, 6.0, 3.0) };
        for turn in 0..4 {
            let (tree, made) = m.fit(&spot, turn, false);
            let mut s = Scene::new();
            let id = s.insert_tree(ROOT, None, &tree);
            let got = spot_of(&s, id).unwrap();
            assert_eq!(made, spot);
            assert!(got.pos.distance(spot.pos) < 1e-3, "turn {turn}: {got:?}");
            let size = if turn % 2 == 1 { Vec3::new(got.size.z, got.size.y, got.size.x) } else { got.size };
            assert!(size.distance(spot.size) < 1e-3, "turn {turn}: {got:?}");
        }
        // Keeping its proportions it stands on the bottom of the box.
        let (tree, made) = m.fit(&spot, 0, true);
        let mut s = Scene::new();
        let id = s.insert_tree(ROOT, None, &tree);
        let got = spot_of(&s, id).unwrap();
        assert!(got.size.distance(Vec3::new(1.5, 0.75, 3.0)) < 1e-3, "{got:?}");
        assert!((got.pos.y - got.size.y * 0.5).abs() < 1e-3 && close(&got, &made));
    }

    #[test]
    fn normals_survive_the_box() {
        let n = Vec3::new(1.0, 1.0, 0.0).normalize();
        let p = models::Piece { verts: vec![Vec3::ZERO, Vec3::new(8.0, 0.0, 0.0), Vec3::new(0.0, 2.0, 1.0)], faces: vec![vec![0, 1, 2]], nrm: vec![n; 3], ..Default::default() };
        let (m, _, size) = boxed(p);
        let s = m.skin.unwrap().nrm[0];
        // As the 3D view undoes it.
        let back = (Vec3::new(s[0] as f32, s[1] as f32, s[2] as f32) / size).normalize();
        assert!(back.dot(n) > 0.999, "{back}");
    }
}
