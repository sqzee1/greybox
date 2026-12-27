//! One file for each model of the map.

use super::{ExKind, ExNode};
use crate::scene::{Kind, Part, Shape, Tree};
use glam::{Quat, Vec3};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub struct Model<'a> {
    pub tree: &'a Tree,
    /// Name of its file, without the extension.
    pub file: String,
    /// How many more there are just like it.
    pub copies: usize,
}

/// What is inside of the folders: each model, and each part that is by itself.
fn walk<'a>(trees: &'a [Tree], out: &mut Vec<&'a Tree>) {
    for t in trees.iter().filter(|t| t.visible) {
        match t.kind {
            Kind::Folder => walk(&t.children, out),
            _ if parts(t).is_empty() => {}
            _ => out.push(t),
        }
    }
}

/// The parts of a model that go into its file.
fn parts(t: &Tree) -> Vec<&Part> {
    fn of<'a>(t: &'a Tree, out: &mut Vec<&'a Part>) {
        match &t.kind {
            _ if !t.visible => {}
            Kind::Part(p) if p.negative => {}
            Kind::Part(p) => out.push(p),
            _ => t.children.iter().for_each(|c| of(c, out)),
        }
    }
    let mut out = Vec::new();
    of(t, &mut out);
    out
}

/// Are they the same model, somewhere else and maybe turned?
fn same(a: &[&Part], b: &[&Part]) -> bool {
    let near = |a: Vec3, b: Vec3| a.distance(b) < 2e-3 * (1.0 + a.length() * 0.01);
    // Each one as its first part sees it.
    let from = |f: &Part, p: &Part| -> (Vec3, Quat) {
        let inv = f.rot.inverse();
        (inv * (p.pos - f.pos), (inv * p.rot).normalize())
    };
    let shape = |a: &Shape, b: &Shape| match (a, b) {
        (Shape::Block, Shape::Block) | (Shape::Wedge, Shape::Wedge) => true,
        (Shape::Mesh(a), Shape::Mesh(b)) => Rc::ptr_eq(a, b) || a == b,
        _ => false,
    };
    a.len() == b.len()
        && a.iter().zip(b).all(|(p, q)| {
            let ((pa, ra), (pb, rb)) = (from(a[0], p), from(b[0], q));
            near(p.size, q.size) && p.color == q.color && near(pa, pb) && ra.angle_between(rb) < 2e-3 && p.mat == q.mat && p.grad == q.grad && shape(&p.shape, &q.shape)
        })
}

/// "Crate 2" → "Crate".
fn base(name: &str) -> &str {
    let b = name.trim_end_matches(|c: char| c.is_ascii_digit() || " _-.()#".contains(c));
    if b.is_empty() {
        name
    } else {
        b
    }
}

/// A name any system takes for a file.
fn clean(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(80).collect();
    let s = s.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if s.is_empty() {
        "model".into()
    } else {
        s.into()
    }
}

pub fn models(trees: &[Tree]) -> Vec<Model<'_>> {
    let mut all = Vec::new();
    walk(trees, &mut all);
    let mut out: Vec<(Model, Vec<&Part>)> = Vec::new();
    // Only the ones that also share a name are taken for copies.
    let mut by: HashMap<&str, Vec<usize>> = HashMap::new();
    for t in all {
        let p = parts(t);
        let like = by.entry(base(&t.name)).or_default();
        match like.iter().find(|i| same(&out[**i].1, &p)) {
            Some(i) => out[*i].0.copies += 1,
            None => {
                like.push(out.len());
                out.push((Model { tree: t, file: String::new(), copies: 0 }, p));
            }
        }
    }
    let mut taken = HashSet::new();
    out.into_iter()
        .map(|(mut m, _)| {
            let name = clean(if m.copies > 0 { base(&m.tree.name) } else { &m.tree.name });
            // Some systems do not tell capitals apart.
            m.file = std::iter::once(name.clone()).chain((2..).map(|i| format!("{name} ({i})"))).find(|n| taken.insert(n.to_lowercase())).unwrap_or(name);
            m
        })
        .collect()
}

/// Gives the materials of some nodes new numbers, in the order they show up:
/// `used` says which one each of them was.
pub fn renumber(nodes: &mut [ExNode], used: &mut Vec<usize>) {
    for n in nodes {
        match &mut n.kind {
            ExKind::Group(ch) => renumber(ch, used),
            ExKind::Mesh(m) => {
                m.mat = used.iter().position(|u| *u == m.mat).unwrap_or_else(|| {
                    used.push(m.mat);
                    used.len() - 1
                });
            }
        }
    }
}
