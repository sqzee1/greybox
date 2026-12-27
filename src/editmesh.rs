//! Editing the mesh of one or more parts: picking vertices, edges and faces
//! (1, 2, 3), the commands that act on what is picked, and how it is shown.
//! The gestures that follow the mouse (move, extrude, bevel…) are in `modal`.

use crate::app::{Act, App, Tool};
use crate::audio::Sfx;
use crate::meshops::{self, key, Edge, Made, MergeAt, Res, M};
use crate::modal::Op;
use crate::scene::*;
use crate::viewport::{arrow, seg_dist, Drag, In, Vp, AXIS_COLORS, HOT};
use crate::weather::Shade;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use glam::Vec3;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Elem {
    Vertex,
    Edge,
    Face,
}

/// One element of a mesh.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum El {
    V(u32),
    E(Edge),
    F(usize),
}

/// A part whose mesh is being edited and what is picked in it, in the order
/// it was picked. Only the list of the current mode counts.
#[derive(Clone)]
pub struct EditItem {
    pub part: Id,
    pub verts: Vec<u32>,
    pub edges: Vec<Edge>,
    pub faces: Vec<usize>,
}

#[derive(Clone)]
pub struct MeshEdit {
    pub mode: Elem,
    pub items: Vec<EditItem>,
}

/// The commands that act at once on what is picked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MeshOp {
    Fill,
    Bridge,
    Connect,
    Subdivide,
    Weld,
    Merge(MergeAt),
    /// Deletes the elements of the current mode.
    Delete,
    DeleteVerts,
    DeleteEdges,
    DeleteFaces,
    Dissolve,
    Flip,
    Outwards,
    Loop,
    Ring,
    Linked,
}

fn uniq<T: Copy + Eq + std::hash::Hash>(it: impl Iterator<Item = T>) -> Vec<T> {
    let mut seen = HashSet::new();
    it.filter(|x| seen.insert(*x)).collect()
}

fn around(f: &[u32]) -> impl Iterator<Item = Edge> + '_ {
    (0..f.len()).map(|i| key(f[i], f[(i + 1) % f.len()]))
}

impl EditItem {
    pub fn new(part: Id) -> EditItem {
        EditItem { part, verts: Vec::new(), edges: Vec::new(), faces: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.verts.clear();
        self.edges.clear();
        self.faces.clear();
    }

    pub fn count(&self, mode: Elem) -> usize {
        match mode {
            Elem::Vertex => self.verts.len(),
            Elem::Edge => self.edges.len(),
            Elem::Face => self.faces.len(),
        }
    }

    /// Vertices of everything that is picked.
    pub fn touched(&self, m: &M, mode: Elem) -> Vec<u32> {
        match mode {
            Elem::Vertex => self.verts.clone(),
            Elem::Edge => uniq(self.edges.iter().flat_map(|e| [e.0, e.1])),
            Elem::Face => uniq(self.faces.iter().filter_map(|f| m.f.get(*f)).flatten().copied()),
        }
    }

    /// Edges picked, or the ones between the vertices or around the faces that are.
    pub fn edges_in(&self, m: &M, mode: Elem) -> Vec<Edge> {
        match mode {
            Elem::Vertex => {
                let on: HashSet<u32> = self.verts.iter().copied().collect();
                m.edges().into_iter().filter(|(a, b)| on.contains(a) && on.contains(b)).collect()
            }
            Elem::Edge => self.edges.clone(),
            Elem::Face => uniq(self.faces.iter().filter_map(|f| m.f.get(*f)).flat_map(|f| around(f))),
        }
    }

    fn faces_in(&self, m: &M, mode: Elem) -> Vec<usize> {
        if mode == Elem::Face {
            return self.faces.clone();
        }
        let on: HashSet<u32> = self.touched(m, mode).into_iter().collect();
        let edges: HashSet<Edge> = self.edges.iter().copied().collect();
        (0..m.f.len()).filter(|i| if mode == Elem::Edge { around(&m.f[*i]).all(|e| edges.contains(&e)) } else { m.f[*i].iter().all(|v| on.contains(v)) }).collect()
    }

    /// The same selection seen as another kind of element.
    fn convert(&mut self, m: &M, from: Elem, to: Elem) {
        let new = match to {
            Elem::Vertex => EditItem { verts: self.touched(m, from), ..EditItem::new(self.part) },
            Elem::Edge => EditItem { edges: self.edges_in(m, from), ..EditItem::new(self.part) },
            Elem::Face => EditItem { faces: self.faces_in(m, from), ..EditItem::new(self.part) },
        };
        *self = new;
    }

    /// Picks what an operation made, in whatever form it came.
    fn take(&mut self, r: &Made, mode: Elem) {
        let made = EditItem { part: self.part, verts: r.verts.clone(), edges: r.edges.clone(), faces: r.faces.clone() };
        let from = [mode, Elem::Face, Elem::Edge, Elem::Vertex].into_iter().find(|k| made.count(*k) > 0);
        *self = made;
        match from {
            Some(from) => self.convert(&r.m, from, mode),
            None => self.clear(),
        }
    }

    pub fn has(&self, el: El) -> bool {
        match el {
            El::V(v) => self.verts.contains(&v),
            El::E(e) => self.edges.contains(&e),
            El::F(f) => self.faces.contains(&f),
        }
    }

    fn put(&mut self, el: El, on: bool) {
        fn set<T: PartialEq>(list: &mut Vec<T>, x: T, on: bool) {
            // Picked again: it becomes the last one.
            list.retain(|y| *y != x);
            if on {
                list.push(x);
            }
        }
        match el {
            El::V(v) => set(&mut self.verts, v, on),
            El::E(e) => set(&mut self.edges, e, on),
            El::F(f) => set(&mut self.faces, f, on),
        }
    }

    /// Forgets what no longer exists in the mesh.
    fn check(&mut self, m: &M) {
        self.verts.retain(|v| (*v as usize) < m.v.len());
        self.faces.retain(|f| *f < m.f.len());
        if !self.edges.is_empty() {
            let all: HashSet<Edge> = m.edges().into_iter().collect();
            self.edges.retain(|e| all.contains(e));
        }
    }
}

impl MeshEdit {
    pub fn count(&self) -> usize {
        self.items.iter().map(|i| i.count(self.mode)).sum()
    }
}

impl App {
    /// Tab: in and out of the mesh of the selected parts. A union opens up instead.
    pub fn toggle_edit_mesh(&mut self, now: f64) {
        if self.edit.is_some() {
            self.exit_edit();
            return;
        }
        if self.sel.is_empty() {
            match self.hover {
                Some(h) => self.set_sel(vec![h]),
                // Nothing to edit: leaves the union or the model that is open.
                None if self.edit_root != ROOT => {
                    self.acts.push(Act::ExitModel);
                    return;
                }
                None => {}
            }
        }
        let parts = self.selected_parts();
        let plain: Vec<Id> = parts.iter().copied().filter(|id| self.scene.part(*id).map_or(false, |p| p.merged.is_none())).collect();
        if plain.is_empty() {
            match parts.first() {
                Some(id) => self.acts.push(Act::EnterModel(*id)),
                None => self.say(tr!("Select a part to edit its mesh.", "Selecione uma peça para editar a malha."), true, now),
            }
            return;
        }
        if plain.iter().filter_map(|id| self.scene.part(*id)).any(|p| p.shape.mesh().faces.len() > 20_000) {
            self.say(tr!("This model has too much detail to be edited here: change it in Blender and replace it.", "Este modelo tem detalhe demais para editar aqui: mude no Blender e substitua."), true, now);
            return;
        }
        if plain.len() > 60 {
            self.say(tr!("Too many parts at once: select up to 60.", "Peças demais de uma vez: selecione até 60."), true, now);
            return;
        }
        self.tool = Tool::Select;
        self.set_sel(plain.clone());
        self.edit = Some(MeshEdit { mode: self.mesh_mode, items: plain.into_iter().map(EditItem::new).collect() });
    }

    pub fn exit_edit(&mut self) {
        self.hover_el = None;
        if self.modal.as_ref().map_or(false, |_| self.edit.is_some()) {
            self.modal_cancel();
        }
        if let Some(e) = self.edit.take() {
            for it in e.items {
                if let Some(p) = self.scene.part_mut(it.part) {
                    p.simplify_shape();
                }
            }
            self.dirty = true;
        }
    }

    /// After undo: parts and elements that are gone leave the selection.
    pub fn check_edit(&mut self) {
        let Some(e) = &mut self.edit else { return };
        let scene = &self.scene;
        e.items.retain(|i| scene.part(i.part).map_or(false, |p| p.merged.is_none()));
        for i in &mut e.items {
            i.check(&scene.part(i.part).unwrap().to_mesh());
        }
        if e.items.is_empty() {
            self.edit = None;
        }
    }

    /// 1, 2, 3: what is picked is kept, seen as the new kind of element.
    pub fn set_mesh_mode(&mut self, mode: Elem) {
        self.mesh_mode = mode;
        self.hover_el = None;
        let Some(e) = &mut self.edit else { return };
        for i in &mut e.items {
            if let Some(p) = self.scene.part(i.part) {
                i.convert(&p.to_mesh(), e.mode, mode);
            }
        }
        e.mode = mode;
    }

    /// Everything, nothing or the opposite of what is picked.
    pub fn mesh_select(&mut self, all: Option<bool>) {
        let Some(e) = &mut self.edit else { return };
        for i in &mut e.items {
            let Some(p) = self.scene.part(i.part) else { continue };
            let m = p.to_mesh();
            let old = i.clone();
            i.clear();
            if all == Some(false) {
                continue;
            }
            let list: Vec<El> = match e.mode {
                Elem::Vertex => (0..m.v.len() as u32).map(El::V).collect(),
                Elem::Edge => m.edges().into_iter().map(El::E).collect(),
                Elem::Face => (0..m.f.len()).map(El::F).collect(),
            };
            for el in list.into_iter().filter(|el| all.is_some() || !old.has(*el)) {
                match el {
                    El::V(v) => i.verts.push(v),
                    El::E(x) => i.edges.push(x),
                    El::F(f) => i.faces.push(f),
                }
            }
        }
    }

    /// Puts the result of an operation in the part and picks what it made.
    pub fn put_made(&mut self, item: usize, r: Made) {
        let Some(e) = &mut self.edit else { return };
        let Some(i) = e.items.get_mut(item) else { return };
        if let Some(p) = self.scene.part_mut(i.part) {
            p.set_mesh(&r.m);
        }
        i.take(&r, e.mode);
        self.dirty_dyn = true;
        self.modified = true;
    }

    /// Joins vertices that ended up on top of each other. `say`: tells how many.
    pub fn weld_edit(&mut self, say: bool, now: f64) {
        let Some(e) = &mut self.edit else { return };
        let mut n = 0;
        for i in &mut e.items {
            let Some(p) = self.scene.part_mut(i.part) else { continue };
            let m = p.to_mesh();
            let at: Vec<Vec3> = i.touched(&m, e.mode).iter().map(|v| m.v[*v as usize]).collect();
            let dist = if say { 0.05 } else { 0.01 };
            let (r, k) = meshops::weld(&m, None, dist);
            if k == 0 {
                continue;
            }
            n += k;
            p.set_mesh(&r.m);
            let verts = (0..r.m.v.len() as u32).filter(|v| at.iter().any(|a| a.distance(r.m.v[*v as usize]) <= dist)).collect();
            *i = EditItem { verts, ..EditItem::new(i.part) };
            i.convert(&r.m, Elem::Vertex, e.mode);
        }
        if n > 0 {
            self.dirty_dyn = true;
            self.modified = true;
        }
        if say {
            let msg = if n == 0 { tr!("No vertices on top of each other.", "Nenhum vértice em cima do outro.").to_string() } else { trf!("{n} vertices merged", "{n} vértices fundidos") };
            self.say(msg, false, now);
        }
    }

    pub fn mesh_op(&mut self, op: MeshOp, now: f64) {
        let Some(e) = &self.edit else { return };
        let mode = e.mode;
        let before = self.scene.clone();
        match op {
            MeshOp::Weld => {
                self.weld_edit(true, now);
                if !self.scene.same_as(&before) {
                    self.scene_changed_from(before);
                    self.sound(Sfx::Fuse, 1.0);
                }
                return;
            }
            MeshOp::Loop | MeshOp::Ring | MeshOp::Linked => return self.mesh_grow(op),
            _ => {}
        }
        let run = |m: &M, i: &EditItem| -> Option<Res> {
            let whole = |f: fn(&M, &[usize]) -> M| {
                // The faces picked, or all of them.
                let faces = i.faces_in(m, mode);
                let list = if faces.is_empty() { (0..m.f.len()).collect() } else { faces.clone() };
                Ok(Made { m: f(m, &list), verts: i.verts.clone(), edges: i.edges.clone(), faces })
            };
            match op {
                MeshOp::Flip => return Some(whole(meshops::flip)),
                MeshOp::Outwards => return Some(whole(|m, _| meshops::face_outwards(m))),
                _ if i.count(mode) == 0 => return None,
                _ => {}
            }
            let (verts, edges) = (i.touched(m, mode), i.edges_in(m, mode));
            Some(match op {
                MeshOp::Fill => meshops::fill(m, &verts),
                MeshOp::Bridge => meshops::bridge(m, if mode == Elem::Face { &i.faces } else { &[] }, &edges, 0),
                MeshOp::Connect => meshops::connect(m, &verts),
                MeshOp::Subdivide => {
                    let faces = i.faces_in(m, mode);
                    if faces.is_empty() {
                        Err(tr!("Pick at least one face.", "Escolha ao menos uma face."))
                    } else {
                        meshops::subdivide(m, &faces)
                    }
                }
                MeshOp::Merge(at) => meshops::merge(m, &verts, at),
                MeshOp::Delete => match mode {
                    Elem::Vertex => meshops::delete(m, &verts, &[], &[]),
                    Elem::Edge => meshops::delete(m, &[], &edges, &[]),
                    Elem::Face => meshops::delete(m, &[], &[], &i.faces),
                },
                MeshOp::DeleteVerts => meshops::delete(m, &verts, &[], &[]),
                MeshOp::DeleteEdges => meshops::delete(m, &[], &edges, &[]),
                MeshOp::DeleteFaces => meshops::delete(m, &[], &[], &i.faces_in(m, mode)),
                MeshOp::Dissolve => match mode {
                    Elem::Vertex => meshops::dissolve_verts(m, &verts),
                    Elem::Edge => meshops::dissolve_edges(m, &edges),
                    Elem::Face => meshops::dissolve_faces(m, &i.faces),
                },
                _ => return None,
            })
        };
        let removes = matches!(op, MeshOp::Delete | MeshOp::DeleteVerts | MeshOp::DeleteEdges | MeshOp::DeleteFaces);
        let mut made = Vec::new();
        let mut gone = Vec::new();
        let mut error = None;
        for (k, i) in e.items.iter().enumerate() {
            let Some(p) = self.scene.part(i.part) else { continue };
            let m = p.to_mesh();
            match run(&m, i) {
                Some(Ok(r)) => made.push((k, r)),
                // The whole mesh was picked: the part goes away.
                Some(Err(_)) if removes && i.touched(&m, mode).len() == m.v.len() => gone.push(i.part),
                Some(Err(err)) => error = Some(err),
                None => {}
            }
        }
        if made.is_empty() && gone.is_empty() {
            self.say(error.unwrap_or(tr!("Pick something in the mesh first.", "Escolha algo na malha primeiro.")), true, now);
            self.sound(Sfx::Error, 1.0);
            return;
        }
        for (k, r) in made {
            self.put_made(k, r);
        }
        if !gone.is_empty() {
            for id in &gone {
                self.scene.remove(*id);
            }
            self.sel.retain(|s| !gone.contains(s));
            self.check_edit();
        }
        self.scene_changed_from(before);
        self.sound(
            match op {
                _ if removes => Sfx::Remove,
                MeshOp::Fill | MeshOp::Bridge => Sfx::Place,
                MeshOp::Merge(_) => Sfx::Fuse,
                MeshOp::Flip | MeshOp::Outwards => Sfx::Swap,
                _ => Sfx::Cut,
            },
            1.0,
        );
    }

    /// Extends what is picked: the loop or the ring of the last edge, or
    /// everything joined to it.
    fn mesh_grow(&mut self, op: MeshOp) {
        let Some(e) = &mut self.edit else { return };
        for i in &mut e.items {
            let Some(p) = self.scene.part(i.part) else { continue };
            let m = p.to_mesh();
            if op == MeshOp::Linked {
                let mut on: HashSet<u32> = i.touched(&m, e.mode).into_iter().collect();
                if on.is_empty() {
                    continue;
                }
                loop {
                    let n = on.len();
                    for f in &m.f {
                        if f.iter().any(|v| on.contains(v)) {
                            on.extend(f.iter().copied());
                        }
                    }
                    if on.len() == n {
                        break;
                    }
                }
                *i = EditItem { verts: (0..m.v.len() as u32).filter(|v| on.contains(v)).collect(), ..EditItem::new(i.part) };
                i.convert(&m, Elem::Vertex, e.mode);
                continue;
            }
            let Some(edge) = i.edges_in(&m, e.mode).last().copied() else { continue };
            Self::pick_run(i, &m, e.mode, edge, op == MeshOp::Ring, true);
        }
        self.sound(Sfx::Select, 1.0);
    }

    /// The loop (or ring) that goes through an edge.
    fn pick_run(i: &mut EditItem, m: &M, mode: Elem, edge: Edge, ring: bool, on: bool) {
        let r = meshops::ring(m, edge);
        // In face mode, the strip of faces the ring runs over.
        let els: Vec<El> = match mode {
            Elem::Face => r.faces.iter().map(|f| El::F(*f)).collect(),
            _ => {
                let edges: Vec<Edge> = if ring { r.edges.iter().map(|(a, b)| key(*a, *b)).collect() } else { meshops::edge_loop(m, edge) };
                if mode == Elem::Edge {
                    edges.into_iter().map(El::E).collect()
                } else {
                    uniq(edges.into_iter().flat_map(|(a, b)| [a, b])).into_iter().map(El::V).collect()
                }
            }
        };
        for el in els {
            i.put(el, on);
        }
    }

    // ---- picking with the mouse --------------------------------------------

    /// The element under the mouse: (index of the part being edited, element).
    /// What is behind the part itself only counts in x-ray.
    pub fn element_at(&self, mode: Elem, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3) -> Option<(usize, El)> {
        let e = self.edit.as_ref()?;
        let parts: Vec<(usize, &Part)> = e.items.iter().enumerate().filter_map(|(k, i)| self.scene.part(i.part).map(|p| (k, p))).collect();
        if mode == Elem::Face {
            return parts.iter().filter_map(|(k, p)| p.ray_face(ro, rd).map(|(t, f)| (t, *k, f))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, k, f)| (k, El::F(f)));
        }
        let mut near: Vec<(f32, Vec3, usize, El)> = Vec::new();
        for (k, p) in &parts {
            let w = p.world_verts();
            let s: Vec<Option<Pos2>> = w.iter().map(|q| v.project(*q)).collect();
            if mode == Elem::Vertex {
                for (n, q) in s.iter().enumerate() {
                    if let Some(d) = q.map(|q| q.distance(mouse)).filter(|d| *d < 13.0) {
                        near.push((d, w[n], *k, El::V(n as u32)));
                    }
                }
            } else {
                for (a, b) in p.shape.mesh().edges() {
                    let (Some(sa), Some(sb)) = (s[a as usize], s[b as usize]) else { continue };
                    let d = seg_dist(mouse, sa, sb);
                    if d < 10.0 {
                        let ab = sb - sa;
                        let t = if ab.length_sq() < 1e-6 { 0.0 } else { ((mouse - sa).dot(ab) / ab.length_sq()).clamp(0.02, 0.98) };
                        near.push((d, w[a as usize].lerp(w[b as usize], t), *k, El::E(key(a, b))));
                    }
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let through = self.shade == Shade::XRay || self.cfg.wireframe && self.shade == Shade::Flat;
        near.into_iter().find(|(_, at, ..)| through || !self.behind(&parts, *at)).map(|n| (n.2, n.3))
    }

    /// Is this point of the mesh covered by one of the parts being edited?
    fn behind(&self, parts: &[(usize, &Part)], at: Vec3) -> bool {
        let (o, d) = if self.cam.is_ortho() {
            let f = self.cam.forward();
            (at - f * 2000.0, f)
        } else {
            (self.cam.pos, (at - self.cam.pos).normalize_or(Vec3::Z))
        };
        let far = at.distance(o);
        parts.iter().any(|(_, p)| p.ray(o, d).map_or(false, |(t, _)| t < far - 0.02 - far * 2e-4))
    }

    /// Where the arrows go: the middle of what is picked.
    fn edit_center(&self) -> Option<Vec3> {
        let e = self.edit.as_ref()?;
        let mut sum = Vec3::ZERO;
        let mut n = 0;
        for i in &e.items {
            let Some(p) = self.scene.part(i.part).filter(|_| i.count(e.mode) > 0) else { continue };
            let m = p.to_mesh();
            for v in i.touched(&m, e.mode) {
                sum += *m.v.get(v as usize)?;
                n += 1;
            }
        }
        (n > 0).then(|| sum / n as f32)
    }

    fn edit_axes(&self) -> [Vec3; 3] {
        match self.edit.as_ref().map(|e| e.items.as_slice()) {
            Some([i]) if self.cfg.axis_local => self.scene.part(i.part).map_or([Vec3::X, Vec3::Y, Vec3::Z], Part::axes),
            _ => [Vec3::X, Vec3::Y, Vec3::Z],
        }
    }

    /// The arrow under the mouse.
    fn edit_arrow(&self, v: &Vp, mouse: Pos2) -> Option<usize> {
        let c = self.edit_center()?;
        let px = self.cam.world_per_px(c, v.rect.height());
        self.edit_axes().iter().enumerate().find_map(|(i, axis)| {
            let (a, b) = (v.project(c)?, v.project(c + *axis * (62.0 * px))?);
            (seg_dist(mouse, a, b) < 9.0 && mouse.distance(a) > 14.0).then_some(i)
        })
    }

    pub fn edit_input(&mut self, inp: &In, over: bool, v: &Vp, mouse: Pos2, ro: Vec3, rd: Vec3, now: f64) {
        self.hover = None;
        self.hover_el = None;
        self.check_items();
        let Some(mode) = self.edit.as_ref().map(|e| e.mode) else { return };
        let (add, cut) = (inp.mods.shift, inp.mods.command && !inp.mods.alt);
        self.drag = match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::None if over => {
                let axis = self.edit_arrow(v, mouse);
                let run = inp.mods.alt;
                // Loops start from the edge under the mouse, whatever the mode.
                let el = if axis.is_some() { None } else { self.element_at(if run { Elem::Edge } else { mode }, v, mouse, ro, rd) };
                self.hover_el = el;
                if !inp.p_pressed {
                    Drag::None
                } else if let Some(i) = axis {
                    let dir = self.edit_axes()[i];
                    self.begin_drag(Op::Move, Some(dir), mouse, now);
                    Drag::None
                } else if run {
                    if let (Some((k, El::E(edge))), Some(e)) = (el, &mut self.edit) {
                        if !add {
                            e.items.iter_mut().for_each(EditItem::clear);
                        }
                        let i = &mut e.items[k];
                        if let Some(p) = self.scene.part(i.part) {
                            Self::pick_run(i, &p.to_mesh(), mode, edge, inp.mods.command, true);
                        }
                        self.sound(Sfx::Select, 1.0);
                    }
                    Drag::None
                } else {
                    let e = self.edit.as_mut().unwrap();
                    let was = el.map_or(false, |(k, x)| e.items[k].has(x));
                    if let Some((k, x)) = el {
                        if !was || add || cut {
                            if !(add || cut) {
                                e.items.iter_mut().for_each(EditItem::clear);
                            }
                            e.items[k].put(x, !cut && !(add && was));
                            self.sound(if cut || add && was { Sfx::Deselect } else { Sfx::Select }, 1.0);
                        }
                    }
                    Drag::EditPress { start: mouse, el, was: was && !(add || cut) }
                }
            }
            Drag::EditPress { start, el, was } => {
                if !inp.p_down {
                    // A click on something already picked leaves only that.
                    if (was || el.is_none()) && !(add || cut) {
                        let e = self.edit.as_mut().unwrap();
                        let some = e.count() > 0;
                        e.items.iter_mut().for_each(EditItem::clear);
                        if let Some((k, x)) = el {
                            e.items[k].put(x, true);
                        } else if some {
                            self.sound(Sfx::Deselect, 1.0);
                        }
                    }
                    Drag::None
                } else if self.dragged(start, mouse) {
                    if was {
                        // Pulling a face moves it in and out; the rest follows the mouse.
                        let out = if mode == Elem::Face { self.pull_direction() } else { None };
                        self.begin_drag(Op::Move, out, start, now);
                        Drag::None
                    } else {
                        Drag::BoxSelect { start }
                    }
                } else {
                    Drag::EditPress { start, el, was }
                }
            }
            Drag::BoxSelect { start } if !inp.p_down => {
                self.mesh_box(v, Rect::from_two_pos(start, mouse), add, cut);
                Drag::None
            }
            other => other,
        };
    }

    /// Average normal of the faces that are picked.
    fn pull_direction(&self) -> Option<Vec3> {
        let e = self.edit.as_ref()?;
        let n: Vec3 = e.items.iter().filter(|i| !i.faces.is_empty()).filter_map(|i| self.scene.part(i.part).map(|p| meshops::mean_normal(&p.to_mesh(), &i.faces))).sum();
        (n.length() > 0.1).then(|| n.normalize())
    }

    /// Parts can go away through the explorer while they are being edited.
    fn check_items(&mut self) {
        let lost = self.edit.as_ref().map_or(false, |e| e.items.iter().any(|i| self.scene.part(i.part).is_none()));
        if lost {
            self.check_edit();
        }
    }

    fn mesh_box(&mut self, v: &Vp, r: Rect, add: bool, cut: bool) {
        let through = self.shade == Shade::XRay;
        let Some(e) = self.edit.clone() else { return };
        let parts: Vec<(usize, &Part)> = e.items.iter().enumerate().filter_map(|(k, i)| self.scene.part(i.part).map(|p| (k, p))).collect();
        let mut found: Vec<(usize, El)> = Vec::new();
        for (k, p) in &parts {
            let m = p.to_mesh();
            // Heavy meshes skip the test of what is hidden.
            let see = |q: Vec3| through || m.v.len() > 1500 || !self.behind(&parts, q);
            let inside = |q: Vec3| v.project(q).map_or(false, |s| r.contains(s));
            match e.mode {
                Elem::Vertex => found.extend((0..m.v.len()).filter(|i| inside(m.v[*i]) && see(m.v[*i])).map(|i| (*k, El::V(i as u32)))),
                Elem::Edge => found.extend(
                    m.edges()
                        .into_iter()
                        .filter(|(a, b)| {
                            let (a, b) = (m.v[*a as usize], m.v[*b as usize]);
                            inside(a) && inside(b) && see((a + b) * 0.5)
                        })
                        .map(|x| (*k, El::E(x))),
                ),
                Elem::Face => found.extend(
                    (0..m.f.len())
                        .filter(|i| {
                            let c = m.center(&m.f[*i]);
                            inside(c) && (through || m.normal(&m.f[*i]).dot(if self.cam.is_ortho() { -self.cam.forward() } else { self.cam.pos - c }) > 0.0)
                        })
                        .map(|i| (*k, El::F(i))),
                ),
            }
        }
        let Some(e) = &mut self.edit else { return };
        if !(add || cut) {
            e.items.iter_mut().for_each(EditItem::clear);
        }
        let n = found.len();
        for (k, el) in found {
            e.items[k].put(el, !cut);
        }
        if n > 0 {
            self.sound(Sfx::Select, 1.0);
        }
    }

    // ---- drawing -----------------------------------------------------------

    pub fn edit_overlay(&self, ui: &egui::Ui, p: &egui::Painter, v: &Vp, mouse: Pos2, over: bool) {
        let Some(e) = &self.edit else { return };
        let t = self.theme();
        let through = self.shade == Shade::XRay;
        let dark = Color32::from_black_alpha(170);
        for (k, i) in e.items.iter().enumerate() {
            let Some(part) = self.scene.part(i.part) else { continue };
            let m = part.to_mesh();
            let s: Vec<Option<Pos2>> = m.v.iter().map(|q| v.project(*q)).collect();
            // Elements that belong to no face turned to the camera are behind.
            let front: Vec<bool> = m
                .f
                .iter()
                .map(|f| m.normal(f).dot(if self.cam.is_ortho() { -self.cam.forward() } else { self.cam.pos - m.v[f[0] as usize] }) > 0.0)
                .collect();
            let mut seen_v = vec![through; m.v.len()];
            let mut seen_e: HashSet<Edge> = HashSet::new();
            for (f, _) in m.f.iter().zip(&front).filter(|x| *x.1) {
                f.iter().for_each(|v| seen_v[*v as usize] = true);
                seen_e.extend(around(f));
            }
            let picked: HashSet<Edge> = i.edges.iter().copied().collect();
            // A gesture changes the mesh under what was pointed at.
            let hot = self.hover_el.filter(|h| h.0 == k && self.modal.is_none()).map(|h| h.1);

            let face = |f: usize, fill: Color32, line: f32| {
                let pts: Vec<Pos2> = m.f[f].iter().filter_map(|v| s[*v as usize]).collect();
                if pts.len() != m.f[f].len() {
                    return;
                }
                let mut mesh = egui::Mesh::default();
                for q in &pts {
                    mesh.colored_vertex(*q, fill);
                }
                let order: std::collections::HashMap<u32, u32> = m.f[f].iter().enumerate().map(|(n, v)| (*v, n as u32)).collect();
                crate::mesh::split_face(&m.f[f], |v| m.v[v as usize], |a, b, c| mesh.add_triangle(order[&a], order[&b], order[&c]));
                p.add(egui::Shape::mesh(mesh));
                if line > 0.0 {
                    p.add(egui::Shape::closed_line(pts, Stroke::new(line, HOT)));
                }
            };
            if e.mode == Elem::Face {
                for f in &i.faces {
                    if *f < m.f.len() {
                        face(*f, HOT.gamma_multiply(if front[*f] { 0.34 } else { 0.1 }), 0.0);
                    }
                }
                if let Some(El::F(f)) = hot.filter(|_| self.modal.is_none()) {
                    if !i.faces.contains(&f) {
                        face(f, Color32::WHITE.gamma_multiply(0.13), 0.0);
                    }
                }
            }
            for x in m.edges() {
                let (Some(a), Some(b)) = (s[x.0 as usize], s[x.1 as usize]) else { continue };
                let near = through || seen_e.contains(&x);
                let on = picked.contains(&x);
                if on {
                    p.line_segment([a, b], Stroke::new(5.0_f32, dark.gamma_multiply(if near { 0.6 } else { 0.2 })));
                    p.line_segment([a, b], Stroke::new(3.0_f32, HOT.gamma_multiply(if near { 1.0 } else { 0.35 })));
                } else {
                    p.line_segment([a, b], Stroke::new(1.3_f32, t.accent.gamma_multiply(if near { 0.9 } else { 0.22 })));
                }
            }
            if e.mode == Elem::Face {
                for f in i.faces.iter().filter(|f| **f < m.f.len()) {
                    face(*f, Color32::TRANSPARENT, if front[*f] { 2.0 } else { 1.0 });
                }
                // A dot in the middle, as in Blender: easier to see which is which.
                if m.f.len() < 600 {
                    for (n, f) in m.f.iter().enumerate().filter(|(n, _)| front[*n]) {
                        if let Some(c) = v.project(m.center(f)) {
                            p.circle_filled(c, 2.2, if i.faces.contains(&n) { HOT } else { t.accent });
                        }
                    }
                }
            }
            if let Some(El::E((a, b))) = hot.filter(|h| !i.has(*h) || e.mode != Elem::Edge) {
                if let (Some(a), Some(b)) = (s[a as usize], s[b as usize]) {
                    p.line_segment([a, b], Stroke::new(3.0_f32, Color32::WHITE.gamma_multiply(0.75)));
                }
            }
            if e.mode == Elem::Vertex {
                let on: HashSet<u32> = i.verts.iter().copied().collect();
                for (n, q) in s.iter().enumerate() {
                    let Some(q) = q else { continue };
                    let sel = on.contains(&(n as u32));
                    let over = hot == Some(El::V(n as u32));
                    if !seen_v[n] && !sel {
                        continue;
                    }
                    let k = ui.ctx().animate_value_with_time(egui::Id::new(("mesh_vertex", i.part, n)), if over { 6.2 } else if sel { 5.0 } else { 3.6 }, 0.08);
                    p.circle_filled(*q, k + 1.2, dark);
                    p.circle_filled(*q, k, if sel { HOT.gamma_multiply(if seen_v[n] { 1.0 } else { 0.4 }) } else if over { Color32::WHITE } else { t.accent });
                }
            }
        }
        // The arrows, unless something is already being moved.
        if self.modal.is_some() || !matches!(self.drag, Drag::None) {
            return;
        }
        if let Some(c) = self.edit_center() {
            let px = self.cam.world_per_px(c, v.rect.height());
            let hot = if over { self.edit_arrow(v, mouse) } else { None };
            for (i, axis) in self.edit_axes().into_iter().enumerate() {
                let k = ui.ctx().animate_value_with_time(egui::Id::new(("mesh_arrow", i)), if hot == Some(i) { 1.2 } else { 1.0 }, 0.08);
                let (Some(o), Some(b)) = (v.project(c), v.project(c + axis * (62.0 * k * px))) else { continue };
                let d = b - o;
                if d.length() > 16.0 {
                    arrow(p, o + d.normalized() * 12.0, b, if hot == Some(i) { HOT } else { AXIS_COLORS[i] });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_survives_a_change_of_mode() {
        let m = Part::block(Vec3::ZERO, Vec3::splat(4.0), [0; 3]).to_mesh();
        let mut i = EditItem::new(1);
        i.put(El::F(0), true);
        i.convert(&m, Elem::Face, Elem::Edge);
        assert_eq!((i.edges.len(), i.faces.len()), (4, 0));
        i.convert(&m, Elem::Edge, Elem::Vertex);
        assert_eq!(i.verts.len(), 4);
        i.convert(&m, Elem::Vertex, Elem::Face);
        assert_eq!(i.faces, vec![0]);
        // Two opposite corners of a face are not an edge.
        let f = m.f[0].clone();
        i.clear();
        i.verts = vec![f[0], f[2]];
        i.convert(&m, Elem::Vertex, Elem::Edge);
        assert!(i.edges.is_empty());
    }

    #[test]
    fn what_an_operation_made_is_picked_in_the_current_mode() {
        let m = Part::block(Vec3::ZERO, Vec3::splat(4.0), [0; 3]).to_mesh();
        let cut = meshops::loop_cut(&m, m.edges()[0], 1, 0.0).unwrap();
        let mut i = EditItem::new(1);
        i.take(&cut, Elem::Edge);
        assert_eq!(i.edges.len(), 4);
        i.take(&cut, Elem::Vertex);
        assert_eq!(i.verts.len(), 4);
        i.take(&Made { m, ..Default::default() }, Elem::Face);
        assert_eq!(i.count(Elem::Face), 0);
    }
}
