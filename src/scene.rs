//! Scene: a tree of folders, models and parts. Nodes live in `Rc`, so an
//! undo snapshot only costs a copy of pointers.

use crate::doors::Open;
use crate::materials::Surface;
use crate::mesh::{self, PolyMesh, Skin};
use crate::paint::Gradient;
use crate::recipe::Recipe;
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

pub type Id = u32;
pub const ROOT: Id = 0;
pub const DEFAULT_COLOR: [u8; 3] = [163, 162, 165];
pub const MIN_SIZE: f32 = 0.05;

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "SavedShape")]
pub enum Shape {
    Block,
    Wedge,
    Mesh(#[serde(with = "mesh::shared")] Rc<PolyMesh>),
}

/// What a file may hold: the shapes above plus the cylinders, cones and
/// spheres that existed for a while. Those open as plain meshes.
#[derive(Deserialize)]
enum SavedShape {
    Block,
    Wedge,
    Mesh(#[serde(with = "mesh::shared")] Rc<PolyMesh>),
    Prism(u8),
    Cone(u8),
    Sphere,
}

impl From<SavedShape> for Shape {
    fn from(s: SavedShape) -> Shape {
        match s {
            SavedShape::Block => Shape::Block,
            SavedShape::Wedge => Shape::Wedge,
            SavedShape::Mesh(m) => Shape::Mesh(m),
            SavedShape::Prism(4) => Shape::Block,
            SavedShape::Prism(n) => Shape::Mesh(Rc::new(mesh::legacy::prism(n))),
            SavedShape::Cone(n) => Shape::Mesh(Rc::new(mesh::legacy::cone(n))),
            SavedShape::Sphere => Shape::Mesh(Rc::new(mesh::legacy::sphere())),
        }
    }
}

impl Shape {
    pub fn mesh(&self) -> Rc<PolyMesh> {
        match self {
            Shape::Block => mesh::block_mesh(),
            Shape::Wedge => mesh::wedge_mesh(),
            Shape::Mesh(m) => m.clone(),
        }
    }

    /// Name of the shape in the current language.
    pub fn label(&self) -> &'static str {
        match self {
            Shape::Block => tr!("Block", "Bloco"),
            Shape::Wedge => tr!("Ramp", "Rampa"),
            Shape::Mesh(m) if m.skin.is_some() => tr!("Imported model", "Modelo importado"),
            Shape::Mesh(_) => tr!("Edited mesh", "Malha editada"),
        }
    }
}

/// Source parts of a union, stored relative to its center.
#[derive(Clone, Serialize, Deserialize)]
pub struct Merged {
    pub sources: Vec<Tree>,
    pub size0: Vec3,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Part {
    pub pos: Vec3,
    pub rot: Quat,
    pub size: Vec3,
    pub color: [u8; 3],
    pub shape: Shape,
    #[serde(default)]
    pub negative: bool,
    #[serde(default)]
    pub merged: Option<Rc<Merged>>,
    /// A wall (along X): how far it goes past each of the points it was drawn
    /// between. See `walls`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<[f32; 2]>,
    /// A door, a window or the hole of one: its top and how deep it cuts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<Open>,
    /// Which piece of its recipe this is (see `recipe`); 0: none.
    #[serde(default, skip_serializing_if = "zero")]
    pub tag: u32,
    /// What it is made of; nothing: plain, with the grid of the blockout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mat: Option<Rc<Surface>>,
    /// Several colors along one of its sides, instead of `color`, which is
    /// then the one all of them together look like.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grad: Option<Rc<Gradient>>,
}

fn zero(v: &u32) -> bool {
    *v == 0
}

impl Part {
    pub fn block(pos: Vec3, size: Vec3, color: [u8; 3]) -> Part {
        Part { pos, rot: Quat::IDENTITY, size, color, shape: Shape::Block, negative: false, merged: None, wall: None, open: None, tag: 0, mat: None, grad: None }
    }

    /// Takes the color and the material of another.
    pub fn paint_like(&mut self, p: &Part) {
        self.color = p.color;
        self.mat = p.mat.clone();
        self.grad = p.grad.clone();
    }

    pub fn world_verts(&self) -> Vec<Vec3> {
        let m = Mat3::from_quat(self.rot) * Mat3::from_diagonal(self.size);
        self.shape.mesh().verts.iter().map(|v| self.pos + m * *v).collect()
    }

    pub fn axes(&self) -> [Vec3; 3] {
        let m = Mat3::from_quat(self.rot);
        [m.x_axis, m.y_axis, m.z_axis]
    }

    /// Half extent of the world-aligned box.
    pub fn half_extent(&self) -> Vec3 {
        let m = Mat3::from_quat(self.rot);
        let h = self.size * 0.5;
        m.x_axis.abs() * h.x + m.y_axis.abs() * h.y + m.z_axis.abs() * h.z
    }

    pub fn aabb(&self) -> (Vec3, Vec3) {
        let e = self.half_extent();
        (self.pos - e, self.pos + e)
    }

    /// Intersection with a ray in world space: (t, world normal).
    pub fn ray(&self, o: Vec3, d: Vec3) -> Option<(f32, Vec3)> {
        let inv = self.rot.inverse();
        let lo = inv * (o - self.pos);
        let ld = inv * d;
        let h = self.size * 0.5;
        // Slab test against the local box.
        let mut tmin = f32::NEG_INFINITY;
        let mut tmax = f32::INFINITY;
        let mut n = Vec3::ZERO;
        for i in 0..3 {
            if ld[i].abs() < 1e-9 {
                if lo[i].abs() > h[i] {
                    return None;
                }
                continue;
            }
            let inv_d = 1.0 / ld[i];
            let mut t1 = (-h[i] - lo[i]) * inv_d;
            let mut t2 = (h[i] - lo[i]) * inv_d;
            let mut s = -1.0;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
                s = 1.0;
            }
            if t1 > tmin {
                tmin = t1;
                n = Vec3::ZERO;
                n[i] = s;
            }
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
        if tmax < 0.0 {
            return None;
        }
        if let Shape::Block = self.shape {
            if tmin < 1e-5 {
                return None; // camera inside the box
            }
            return Some((tmin, self.rot * n));
        }
        let (t, face) = self.ray_face(o, d)?;
        Some((t, self.rot * self.shape.mesh().face_normal(face, self.size)))
    }

    /// The face of the mesh hit by the ray: (t, index).
    pub fn ray_face(&self, o: Vec3, d: Vec3) -> Option<(f32, usize)> {
        let inv = self.rot.inverse();
        let lo = inv * (o - self.pos);
        let ld = inv * d;
        let m = self.shape.mesh();
        // In the space of the mesh the distances along the ray stay the same.
        let size = self.size.max(Vec3::splat(1e-6));
        if let Some(hit) = m.quick_hit(lo / size, ld / size) {
            return hit;
        }
        let at = |i: u32| m.verts[i as usize] * self.size;
        let mut best: Option<(f32, usize)> = None;
        for (fi, f) in m.faces.iter().enumerate() {
            mesh::split_face(f, at, |a, b, c| {
                if let Some(t) = mesh::ray_tri(lo, ld, at(a), at(b), at(c)) {
                    if best.map_or(true, |(bt, _)| t < bt) {
                        best = Some((t, fi));
                    }
                }
            });
        }
        best
    }

    /// Mirrors the part, sources and all, across the plane through `p`
    /// perpendicular to a world axis.
    pub fn mirror(&mut self, p: Vec3, axis: usize) {
        let mut s = Vec3::ONE;
        s[axis] = -1.0;
        self.pos = p + (self.pos - p) * s;
        // A mirrored rotation is one again once X is flipped as well, which the shape makes up for.
        let m = Mat3::from_diagonal(s) * Mat3::from_quat(self.rot) * Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 1.0));
        self.rot = Quat::from_mat3(&m).normalize();
        self.shape = match &self.shape {
            Shape::Mesh(m) => Shape::Mesh(Rc::new(PolyMesh {
                verts: m.verts.iter().map(|v| Vec3::new(-v.x, v.y, v.z)).collect(),
                faces: m.faces.iter().map(|f| f.iter().rev().copied().collect()).collect(),
                skin: m.skin.as_ref().map(|s| Rc::new(s.mirrored(&m.faces))),
            })),
            // Blocks and ramps are the same from both sides.
            s => s.clone(),
        };
        self.wall = self.wall.map(|[a, b]| [b, a]);
        if let Some(m) = &self.merged {
            let mut m = (**m).clone();
            for t in &mut m.sources {
                t.each_part_mut(&mut |q| q.mirror(Vec3::ZERO, 0));
            }
            self.merged = Some(Rc::new(m));
        }
    }

    /// The mesh in world space, for editing.
    pub fn to_mesh(&self) -> crate::meshops::M {
        crate::meshops::M { v: self.world_verts(), f: self.shape.mesh().faces.clone() }
    }

    /// Takes an edited mesh (in world space) as the new shape, working out
    /// the position and the size again. The rotation stays.
    pub fn set_mesh(&mut self, m: &crate::meshops::M) {
        let inv = self.rot.inverse();
        let local: Vec<Vec3> = m.v.iter().map(|w| inv * *w).collect();
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for v in &local {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
        let c = (lo + hi) * 0.5;
        let s = (hi - lo).max(Vec3::splat(1e-3));
        self.pos = self.rot * c;
        self.size = s;
        // Points that only moved keep the texture where it was; the smooth
        // shading has to be worked out from the new shape.
        let skin = match &self.shape {
            Shape::Mesh(old) if old.faces == m.f => old.skin.as_ref().filter(|s| !s.uv.is_empty()).map(|s| Rc::new(Skin { uv: s.uv.clone(), ..Default::default() })),
            _ => None,
        };
        self.shape = Shape::Mesh(Rc::new(PolyMesh { verts: local.iter().map(|v| (*v - c) / s).collect(), faces: m.f.clone(), skin }));
        // Shaped by hand, it is no longer a wall that knows where it ends.
        self.wall = None;
    }

    /// If the edited mesh is a perfect block or wedge again, switch back to the
    /// primitive shape (it exports better to Roblox).
    pub fn simplify_shape(&mut self) {
        if let Shape::Mesh(m) = &self.shape {
            if self.merged.is_some() {
                return;
            }
            if m.approx_eq(&mesh::block_mesh(), 1e-4) {
                self.shape = Shape::Block;
            } else if m.approx_eq(&mesh::wedge_mesh(), 1e-4) {
                self.shape = Shape::Wedge;
            }
        }
    }
}

/// Converts a source part (stored relative to the union) to world space,
/// following however the union was moved, rotated or resized.
pub fn place_source(sp: &mut Part, union: &Part, s: Vec3) {
    let m = Mat3::from_quat(sp.rot);
    sp.size *= Vec3::new((m.x_axis * s).length(), (m.y_axis * s).length(), (m.z_axis * s).length());
    sp.pos = union.pos + union.rot * (sp.pos * s);
    sp.rot = (union.rot * sp.rot).normalize();
}

/// The sources of a union, back in world space. A union that is itself a
/// source is opened up as well, so every opening cut into a wall shows up in
/// one flat list no matter in which order the cuts were made.
pub fn union_sources(u: &Part) -> Vec<Tree> {
    let Some(m) = &u.merged else { return Vec::new() };
    let s = u.size / m.size0;
    let mut out = Vec::new();
    for src in &m.sources {
        let mut t = src.clone();
        t.each_part_mut(&mut |p| place_source(p, u, s));
        match &t.kind {
            Kind::Part(p) if p.merged.is_some() && !p.negative => out.extend(union_sources(p)),
            _ => out.push(t),
        }
    }
    out
}

/// Do the boxes of two parts run into each other (touching is not enough)?
pub fn boxes_overlap(a: &Part, b: &Part) -> bool {
    let (ax, bx) = (a.axes(), b.axes());
    let (ha, hb) = (a.size * 0.5, b.size * 0.5);
    let d = b.pos - a.pos;
    // Separating axis test: the three axes of each box and their cross products.
    let mut axes: Vec<Vec3> = ax.iter().chain(bx.iter()).copied().collect();
    for i in ax {
        for j in bx {
            let c = i.cross(j);
            if c.length_squared() > 1e-6 {
                axes.push(c.normalize());
            }
        }
    }
    axes.iter().all(|n| {
        let ra: f32 = (0..3).map(|k| ha[k] * ax[k].dot(*n).abs()).sum();
        let rb: f32 = (0..3).map(|k| hb[k] * bx[k].dot(*n).abs()).sum();
        d.dot(*n).abs() < ra + rb - 0.01
    })
}

/// Ray against an oriented box: distances where it enters and leaves.
pub fn ray_box(pos: Vec3, rot: Quat, size: Vec3, o: Vec3, d: Vec3) -> Option<(f32, f32)> {
    let inv = rot.inverse();
    let (lo, ld) = (inv * (o - pos), inv * d);
    let h = size * 0.5;
    let (mut tmin, mut tmax) = (f32::NEG_INFINITY, f32::INFINITY);
    for i in 0..3 {
        if ld[i].abs() < 1e-9 {
            if lo[i].abs() > h[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((-h[i] - lo[i]) / ld[i], (h[i] - lo[i]) / ld[i]);
        tmin = tmin.max(a.min(b));
        tmax = tmax.min(a.max(b));
    }
    (tmin <= tmax && tmax > 0.0).then_some((tmin, tmax))
}

#[derive(Clone, Serialize, Deserialize)]
pub enum Kind {
    Folder,
    Model,
    Part(Part),
}

#[derive(Clone)]
pub struct Node {
    pub name: String,
    pub kind: Kind,
    pub visible: bool,
    pub locked: bool,
    /// A union opened up so its parts can be edited: a model for now, one
    /// part again as soon as the user leaves it.
    pub fused: bool,
    /// What it is made from, to be made again when it is stretched or bent.
    pub recipe: Option<Rc<Recipe>>,
    pub parent: Id,
    pub children: Vec<Id>,
}

impl Node {
    pub fn is_container(&self) -> bool {
        !matches!(self.kind, Kind::Part(_))
    }
}

/// A subtree detached from the scene (saved file, clipboard, union sources).
#[derive(Clone, Serialize, Deserialize)]
pub struct Tree {
    pub name: String,
    pub kind: Kind,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    /// See `Node::fused`.
    #[serde(default, skip_serializing_if = "no")]
    pub fused: bool,
    /// See `Node::recipe`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<Rc<Recipe>>,
    #[serde(default)]
    pub children: Vec<Tree>,
}

fn yes() -> bool {
    true
}

fn no(b: &bool) -> bool {
    !*b
}

impl Tree {
    pub fn part(name: &str, part: Part) -> Tree {
        Tree { name: name.to_string(), kind: Kind::Part(part), visible: true, locked: false, fused: false, recipe: None, children: Vec::new() }
    }

    pub fn group(name: &str, kind: Kind, children: Vec<Tree>) -> Tree {
        Tree { name: name.to_string(), kind, visible: true, locked: false, fused: false, recipe: None, children }
    }

    pub fn each_part(&self, f: &mut dyn FnMut(&Part)) {
        if let Kind::Part(p) = &self.kind {
            f(p);
        }
        for c in &self.children {
            c.each_part(f);
        }
    }

    pub fn each_part_mut(&mut self, f: &mut dyn FnMut(&mut Part)) {
        if let Kind::Part(p) = &mut self.kind {
            f(p);
        }
        for c in &mut self.children {
            c.each_part_mut(f);
        }
    }
}

#[derive(Clone)]
pub struct Scene {
    nodes: Vec<Option<Rc<Node>>>,
}

impl Scene {
    pub fn new() -> Scene {
        let root = Node {
            name: "Workspace".into(),
            kind: Kind::Folder,
            visible: true,
            locked: false,
            fused: false,
            recipe: None,
            parent: ROOT,
            children: Vec::new(),
        };
        Scene { nodes: vec![Some(Rc::new(root))] }
    }

    /// Visible parts that came, went and changed since `old`.
    pub fn diff(&self, old: &Scene) -> (Vec<Id>, Vec<Id>, Vec<Id>) {
        let (mut came, mut went, mut changed) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..self.nodes.len().max(old.nodes.len()) {
            let (a, b) = (old.nodes.get(i).and_then(Option::as_ref), self.nodes.get(i).and_then(Option::as_ref));
            let part = |n: Option<&Rc<Node>>| n.map_or(false, |n| n.visible && matches!(n.kind, Kind::Part(_)));
            match (part(a), part(b)) {
                (false, true) => came.push(i as Id),
                (true, false) => went.push(i as Id),
                (true, true) if !Rc::ptr_eq(a.unwrap(), b.unwrap()) => changed.push(i as Id),
                _ => {}
            }
        }
        (came, went, changed)
    }

    pub fn exists(&self, id: Id) -> bool {
        self.nodes.get(id as usize).map_or(false, |n| n.is_some())
    }

    pub fn get(&self, id: Id) -> Option<&Node> {
        self.nodes.get(id as usize).and_then(|n| n.as_deref())
    }

    pub fn node(&self, id: Id) -> &Node {
        self.nodes[id as usize].as_deref().expect("node does not exist")
    }

    pub fn node_mut(&mut self, id: Id) -> &mut Node {
        Rc::make_mut(self.nodes[id as usize].as_mut().expect("node does not exist"))
    }

    pub fn part(&self, id: Id) -> Option<&Part> {
        match self.get(id).map(|n| &n.kind) {
            Some(Kind::Part(p)) => Some(p),
            _ => None,
        }
    }

    pub fn part_mut(&mut self, id: Id) -> Option<&mut Part> {
        if self.part(id).is_none() {
            return None;
        }
        match &mut self.node_mut(id).kind {
            Kind::Part(p) => Some(p),
            _ => None,
        }
    }

    pub fn add(&mut self, parent: Id, index: Option<usize>, name: &str, kind: Kind) -> Id {
        let id = self.nodes.len() as Id;
        self.nodes.push(Some(Rc::new(Node {
            name: name.to_string(),
            kind,
            visible: true,
            locked: false,
            fused: false,
            recipe: None,
            parent,
            children: Vec::new(),
        })));
        let ch = &mut self.node_mut(parent).children;
        let at = index.unwrap_or(ch.len()).min(ch.len());
        ch.insert(at, id);
        id
    }

    pub fn insert_tree(&mut self, parent: Id, index: Option<usize>, tree: &Tree) -> Id {
        let id = self.add(parent, index, &tree.name, tree.kind.clone());
        {
            let n = self.node_mut(id);
            n.visible = tree.visible;
            n.locked = tree.locked;
            n.fused = tree.fused;
            n.recipe = tree.recipe.clone();
        }
        for c in &tree.children {
            self.insert_tree(id, None, c);
        }
        id
    }

    pub fn to_tree(&self, id: Id) -> Tree {
        let n = self.node(id);
        Tree {
            name: n.name.clone(),
            kind: n.kind.clone(),
            visible: n.visible,
            locked: n.locked,
            fused: n.fused,
            recipe: n.recipe.clone(),
            children: n.children.iter().map(|c| self.to_tree(*c)).collect(),
        }
    }

    fn drop_subtree(&mut self, id: Id) {
        let children = self.node(id).children.clone();
        for c in children {
            self.drop_subtree(c);
        }
        self.nodes[id as usize] = None;
    }

    pub fn remove(&mut self, id: Id) {
        if id == ROOT || !self.exists(id) {
            return;
        }
        let parent = self.node(id).parent;
        self.node_mut(parent).children.retain(|c| *c != id);
        self.drop_subtree(id);
    }

    /// `anc` is `id` itself or one of its ancestors.
    pub fn is_ancestor(&self, anc: Id, mut id: Id) -> bool {
        loop {
            if id == anc {
                return true;
            }
            if id == ROOT {
                return false;
            }
            id = self.node(id).parent;
        }
    }

    pub fn index_in_parent(&self, id: Id) -> usize {
        let p = self.node(id).parent;
        self.node(p).children.iter().position(|c| *c == id).unwrap_or(0)
    }

    pub fn reparent(&mut self, id: Id, new_parent: Id, index: Option<usize>) -> bool {
        if id == ROOT || !self.exists(id) || !self.exists(new_parent) || self.is_ancestor(id, new_parent) {
            return false;
        }
        let old = self.node(id).parent;
        self.node_mut(old).children.retain(|c| *c != id);
        let ch = &mut self.node_mut(new_parent).children;
        let at = index.unwrap_or(ch.len()).min(ch.len());
        ch.insert(at, id);
        self.node_mut(id).parent = new_parent;
        true
    }

    pub fn parts_under(&self, id: Id, out: &mut Vec<Id>) {
        let n = self.node(id);
        if let Kind::Part(_) = n.kind {
            out.push(id);
        }
        for c in &n.children {
            self.parts_under(*c, out);
        }
    }

    /// Everything that is hidden by itself.
    pub fn hidden(&self) -> Vec<Id> {
        self.nodes.iter().enumerate().filter(|(_, n)| n.as_ref().map_or(false, |n| !n.visible)).map(|(i, _)| i as Id).collect()
    }

    /// Removes the models and folders left empty from here up. `id` may be gone already.
    pub fn prune_empty(&mut self, mut id: Id) {
        while id != ROOT && self.get(id).map_or(false, |n| n.is_container() && n.children.is_empty()) {
            let up = self.node(id).parent;
            self.remove(id);
            id = up;
        }
    }

    pub fn count_parts(&self) -> usize {
        self.nodes.iter().flatten().filter(|n| matches!(n.kind, Kind::Part(_))).count()
    }

    /// True if both snapshots share exactly the same nodes.
    /// What is here and was not in `other`, without what is inside of it.
    pub fn new_since(&self, other: &Scene) -> Vec<Id> {
        let has = |s: &Scene, id: Id| s.nodes.get(id as usize).map_or(false, Option::is_some);
        (1..self.nodes.len() as Id)
            .filter(|id| has(self, *id) && !has(other, *id))
            .filter(|id| {
                let p = self.node(*id).parent;
                p == ROOT || has(other, p)
            })
            .collect()
    }

    pub fn same_as(&self, other: &Scene) -> bool {
        self.nodes.len() == other.nodes.len()
            && self.nodes.iter().zip(&other.nodes).all(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            })
    }

    /// Removes from the list the nodes that have an ancestor also in the list.
    pub fn top_level(&self, ids: &[Id]) -> Vec<Id> {
        // Asked many times in a frame, sometimes with everything selected.
        let mut all = vec![false; if ids.len() > 1 { self.nodes.len() } else { 0 }];
        ids.iter().for_each(|id| all.get_mut(*id as usize).into_iter().for_each(|a| *a = true));
        ids.iter()
            .copied()
            .filter(|id| self.exists(*id) && *id != ROOT)
            .filter(|id| {
                let mut up = self.node(*id).parent;
                while up != ROOT {
                    if all.get(up as usize) == Some(&true) {
                        return false;
                    }
                    up = self.node(up).parent;
                }
                true
            })
            .collect()
    }

    /// World-aligned box enclosing all the given parts.
    pub fn bounds(&self, parts: &[Id]) -> Option<(Vec3, Vec3)> {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;
        for id in parts {
            if let Some(p) = self.part(*id) {
                let (a, b) = p.aabb();
                lo = lo.min(a);
                hi = hi.max(b);
                any = true;
            }
        }
        any.then_some((lo, hi))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_came_back_is_found_without_what_is_inside_of_it() {
        let mut s = Scene::new();
        let block = |n: &str| Tree::part(n, Part::block(Vec3::ZERO, Vec3::ONE, DEFAULT_COLOR));
        let a = s.insert_tree(ROOT, None, &block("A"));
        let m = s.insert_tree(ROOT, None, &Tree::group("M", Kind::Model, vec![block("B"), block("C")]));
        let full = s.clone();
        assert!(full.new_since(&s).is_empty());
        s.remove(m);
        assert_eq!(full.new_since(&s), vec![m]);
        assert!(s.new_since(&full).is_empty());
        s.remove(a);
        assert_eq!(full.new_since(&s), vec![a, m]);
    }

    #[test]
    fn boxes_overlap_only_when_they_run_into_each_other() {
        let wall = Part::block(Vec3::new(0.0, 6.0, 0.0), Vec3::new(20.0, 12.0, 1.0), DEFAULT_COLOR);
        let through = Part::block(Vec3::new(3.0, 4.0, 0.0), Vec3::new(4.0, 4.0, 6.0), DEFAULT_COLOR);
        let touching = Part::block(Vec3::new(0.0, 6.0, 1.0), Vec3::new(4.0, 4.0, 1.0), DEFAULT_COLOR);
        let away = Part::block(Vec3::new(0.0, 6.0, 9.0), Vec3::new(4.0, 4.0, 1.0), DEFAULT_COLOR);
        assert!(boxes_overlap(&wall, &through) && boxes_overlap(&through, &wall));
        assert!(!boxes_overlap(&wall, &touching), "resting against a face is not crossing it");
        assert!(!boxes_overlap(&wall, &away));
        // A box turned 45°: its corner pokes through the wall, then it sits past
        // the wall's end, where only its world-aligned bounds still reach it.
        let turned = |x: f32| Part { rot: Quat::from_rotation_y(std::f32::consts::FRAC_PI_4), ..Part::block(Vec3::new(x, 6.0, 2.0), Vec3::splat(4.0), DEFAULT_COLOR) };
        assert!(boxes_overlap(&wall, &turned(8.0)));
        assert!(!boxes_overlap(&wall, &turned(12.0)));
    }

    /// A union left open for editing must survive a save, so it can be joined
    /// again when the file is opened; ordinary nodes stay as compact as before.
    #[test]
    fn open_union_flag_round_trips() {
        let mut model = Tree::group("Wall", Kind::Model, vec![Tree::part("Wall", Part::block(Vec3::ZERO, Vec3::ONE, DEFAULT_COLOR))]);
        assert!(!serde_json::to_string(&model).unwrap().contains("fused"));
        model.fused = true;
        let back: Tree = serde_json::from_str(&serde_json::to_string(&model).unwrap()).unwrap();
        assert!(back.fused && !back.children[0].fused);
        let mut scene = Scene::new();
        let id = scene.insert_tree(ROOT, None, &back);
        assert!(scene.node(id).fused && scene.to_tree(id).fused);
    }
}
