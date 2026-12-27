//! Models that remember what they are made from: a run of wall, a door, a
//! brush stroke. Their pieces are plain parts anyone can paint, cut or delete;
//! when the model is stretched, bent or changed in the panel, the pieces are
//! made again at their right sizes instead of being stretched along.
//!
//! Where the model is comes from the pieces themselves, so moving, turning,
//! copying and undoing need nothing special.

use crate::app::App;
use crate::doors::Door;
use crate::joins::Redo;
use crate::layout::Align;
use crate::scene::*;
use crate::walls::{self, Run};
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::rc::Rc;

/// One part of a recipe, in the space of the recipe.
#[derive(Clone)]
pub struct Piece {
    pub name: String,
    pub part: Part,
    /// What it does there; pieces with the same role share their color.
    pub role: u8,
    /// The stretch of wall it belongs to.
    pub seg: Option<usize>,
    /// The point of the wall it stands on.
    pub pt: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Recipe {
    Run(Run),
    Door(Door),
    /// Presets left by one sweep of the brush: nothing to make again.
    Stroke,
}

impl Recipe {
    /// Its pieces, each with the tag it is found by later.
    pub fn pieces(&self) -> Vec<Piece> {
        let mut out = match self {
            Recipe::Run(r) => r.build(),
            Recipe::Door(d) => d.build(),
            Recipe::Stroke => Vec::new(),
        };
        let mut n = [0u32; 256];
        for p in &mut out {
            n[p.role as usize] += 1;
            p.part.tag = (p.role as u32 + 1) << 24 | n[p.role as usize];
        }
        out
    }

    /// The whole thing, ready to go into the scene.
    pub fn tree(&self, name: &str, at: &Align) -> Tree {
        let ch = self.pieces().into_iter().map(|p| Tree::part(&p.name, placed(&p.part, at))).collect();
        let mut t = Tree::group(name, Kind::Model, ch);
        t.recipe = Some(Rc::new(self.clone()));
        t
    }

    pub fn scaled(&self, k: Vec3) -> Recipe {
        match self {
            Recipe::Run(r) => Recipe::Run(r.scaled(k)),
            Recipe::Door(d) => Recipe::Door(d.scaled(k)),
            Recipe::Stroke => Recipe::Stroke,
        }
    }
}

/// A part of the recipe where it goes in the world.
pub fn placed(p: &Part, at: &Align) -> Part {
    Part { pos: at.world(p.pos), rot: (at.rot * p.rot).normalize(), ..p.clone() }
}

/// A part without what was cut into it.
pub fn uncut(p: &Part) -> Part {
    if p.merged.is_none() {
        return p.clone();
    }
    union_sources(p)
        .into_iter()
        .find_map(|t| match t.kind {
            Kind::Part(q) if !q.negative => Some(q),
            _ => None,
        })
        .unwrap_or_else(|| p.clone())
}

/// A model with a recipe, as it is in the scene now.
#[derive(Clone)]
pub struct Made {
    pub recipe: Rc<Recipe>,
    pub at: Align,
    pub pieces: Vec<Piece>,
    /// The part each piece is; none if it was deleted.
    pub ids: Vec<Option<Id>>,
}

/// The turn most of the parts agree on.
fn turn_of(found: &[(&Part, Part)]) -> Option<Quat> {
    let all: Vec<Quat> = found.iter().map(|(p, k)| (k.rot * p.rot.inverse()).normalize()).collect();
    let votes = |q: &Quat| all.iter().filter(|r| r.dot(*q).abs() > 0.99999).count();
    all.iter().take(12).max_by_key(|q| votes(q)).filter(|q| votes(q) * 2 > all.len()).copied()
}

impl App {
    /// The parts of a model that come from its recipe.
    fn parts_made(&self, id: Id) -> Option<(Rc<Recipe>, Vec<Piece>, Vec<Option<Id>>)> {
        let n = self.scene.get(id)?;
        let recipe = n.recipe.clone().filter(|r| **r != Recipe::Stroke)?;
        let pieces = recipe.pieces();
        let mut by: HashMap<u32, Id> = HashMap::new();
        for c in &n.children {
            if let Some(p) = self.scene.part(*c).filter(|p| p.tag != 0) {
                by.entry(p.tag).or_insert(*c);
            }
        }
        let ids = pieces.iter().map(|p| by.get(&p.part.tag).copied()).collect();
        Some((recipe, pieces, ids))
    }

    /// Reads a model with a recipe. None when it has none, or when its parts
    /// were moved around so much that it no longer looks like it.
    pub fn made(&self, id: Id) -> Option<Made> {
        let (recipe, pieces, ids) = self.parts_made(id)?;
        let found: Vec<(&Part, Part)> = pieces.iter().zip(&ids).filter_map(|(p, i)| Some((&p.part, uncut(self.scene.part((*i)?)?)))).collect();
        let rot = turn_of(&found)?;
        // A wall is where its points are, however its ends were cut.
        let walls = found.iter().any(|(p, k)| p.wall.is_some() && k.wall.is_some());
        let spots: Vec<Vec3> = found
            .iter()
            .filter(|(p, k)| !walls || (p.wall.is_some() && k.wall.is_some()))
            .map(|(p, k)| if walls { walls::ends(k).0 - rot * walls::ends(p).0 } else { k.pos - rot * p.pos })
            .collect();
        let votes = |s: &Vec3| spots.iter().filter(|o| o.distance(*s) < 0.02).count();
        let pos = spots.iter().take(12).max_by_key(|s| votes(s)).filter(|s| votes(s) * 2 > spots.len()).copied()?;
        Some(Made { recipe, at: Align { rot, pos }, pieces, ids })
    }

    /// Makes a model again from a changed recipe. `from` says which stretches
    /// of the old run each new one comes from: it keeps their holes and colors,
    /// and stretches that were deleted stay deleted. Returns the new parts.
    /// Walls that touch it, before or after, are closed against it again.
    pub fn remake(&mut self, id: Id, old: &Made, new: Recipe, at: &Align, from: &[Vec<usize>]) -> Vec<Id> {
        match new {
            Recipe::Run(run) => self.remake_runs(vec![Redo { id, made: old.clone(), run, at: *at, from: from.to_vec() }]),
            other => self.remake_alone(id, old, other, at, from),
        }
    }

    pub fn remake_alone(&mut self, id: Id, old: &Made, new: Recipe, at: &Align, from: &[Vec<usize>]) -> Vec<Id> {
        let kid = |k: usize| old.ids[k].and_then(|i| self.scene.part(i)).cloned();
        let gone = |s: &usize| !old.pieces.iter().zip(&old.ids).any(|(p, i)| p.seg == Some(*s) && i.is_some());
        let first = (0..old.pieces.len()).find_map(kid);
        // The old pieces, by what they do: the nth of its role in that stretch.
        let mut nth: HashMap<(u8, Option<usize>), usize> = HashMap::new();
        let mut was: HashMap<(u8, Option<usize>, usize), usize> = HashMap::new();
        for (k, p) in old.pieces.iter().enumerate().filter(|(_, p)| p.pt.is_none()) {
            let n = nth.entry((p.role, p.seg)).or_default();
            was.insert((p.role, p.seg, *n), k);
            *n += 1;
        }
        nth.clear();
        let points = |r: &Recipe| if let Recipe::Run(r) = r { r.pts.len() } else { 0 };
        let same_points = points(&old.recipe) == points(&new);
        let mut taken = vec![false; old.pieces.len()];
        let mut made: Vec<(Option<usize>, String, Part)> = Vec::new();
        for piece in new.pieces() {
            let src: &[usize] = piece.seg.and_then(|s| from.get(s)).map_or(&[], |v| v);
            if !src.is_empty() && src.iter().all(gone) {
                continue;
            }
            let mut part = placed(&piece.part, at);
            let twin = match piece.pt {
                // A pillar is the one of the same point, or that was right there.
                Some(k) => {
                    let at_pt = |o: &usize| old.pieces[*o].pt.is_some() && if same_points { old.pieces[*o].pt == Some(k) } else { old.at.world(old.pieces[*o].part.pos).distance(part.pos) < 0.05 };
                    (0..old.pieces.len()).find(at_pt)
                }
                None => {
                    let key = (piece.role, src.first().copied().or(piece.seg.map(|s| usize::MAX - s)));
                    let n = nth.entry(key).or_default();
                    *n += 1;
                    was.get(&(key.0, key.1, *n - 1)).copied()
                }
            }
            .filter(|k| !taken[*k]);
            if let Some(k) = twin {
                taken[k] = true;
                if piece.pt.is_some() && old.ids[k].is_none() {
                    // The user took this pillar out.
                    continue;
                }
            }
            // The color of the same piece, or else of one that does the same.
            let same = |k: &usize| old.pieces[*k].role == piece.role && old.ids[*k].is_some();
            let of_seg = (0..old.pieces.len()).find(|k| same(k) && !src.is_empty() && old.pieces[*k].seg == Some(src[0]));
            let any = twin.filter(same).or(of_seg).or_else(|| (0..old.pieces.len()).find(same));
            if let Some(p) = any.and_then(kid).or_else(|| first.clone().filter(|_| matches!(new, Recipe::Run(_)))) {
                part.paint_like(&p);
            }
            if part.wall.is_some() {
                let mut cuts = Vec::new();
                for s in src {
                    let k = (0..old.pieces.len()).find(|k| old.pieces[*k].seg == Some(*s) && old.pieces[*k].part.wall.is_some());
                    if let Some(w) = k.and_then(kid) {
                        // The end that did not move is the one the holes stay near.
                        let (a, b) = (walls::ends(&w), walls::ends(&part));
                        let from_b = a.1.distance(b.1) < 0.01 && a.0.distance(b.0) > 0.01;
                        cuts.extend(walls::carried(&w, &part, from_b));
                    }
                }
                part = walls::with_cuts(part, &piece.name, cuts);
            }
            made.push((twin.filter(|k| old.ids[*k].is_some()), piece.name, part));
        }
        let mut left: Vec<Option<Id>> = old.ids.clone();
        let mut added = Vec::new();
        for (twin, name, part) in made {
            match twin.and_then(|k| left[k].take()) {
                Some(k) => {
                    if let Some(p) = self.scene.part_mut(k) {
                        *p = part;
                    }
                }
                None => added.push(self.scene.add(id, None, &name, Kind::Part(part))),
            }
        }
        for k in left.into_iter().flatten() {
            self.scene.remove(k);
        }
        self.scene.node_mut(id).recipe = Some(Rc::new(new));
        self.touch();
        added
    }

    /// The models that these parts are all of.
    pub fn made_among(&self, ids: &[Id]) -> Vec<(Id, Made)> {
        let mut models: Vec<Id> = ids.iter().filter(|i| self.scene.part(**i).map_or(false, |p| p.tag != 0)).map(|i| self.scene.node(*i).parent).collect();
        models.dedup();
        models.into_iter().filter_map(|id| self.made(id).map(|m| (id, m))).filter(|(_, m)| m.ids.iter().flatten().all(|k| ids.contains(k))).collect()
    }

    /// Its parts were just mirrored across a plane: so is what it is made from.
    pub fn mirror_made(&mut self, id: Id, m: &Made, mid: Vec3, axis: usize) {
        let mut s = Vec3::ONE;
        s[axis] = -1.0;
        let flip = Vec3::new(-1.0, 1.0, 1.0);
        let rot = Quat::from_mat3(&(Mat3::from_diagonal(s) * Mat3::from_quat(m.at.rot) * Mat3::from_diagonal(flip))).normalize();
        let at = Align { rot, pos: mid + (m.at.pos - mid) * s };
        let (new, from) = match &*m.recipe {
            Recipe::Run(r) => {
                let (r, from) = r.mirrored();
                (Recipe::Run(r), from)
            }
            other => (other.clone(), Vec::new()),
        };
        self.remake(id, m, new, &at, &from);
    }

    /// Models among what was just let go of that were stretched: their pieces
    /// are made again at the new size.
    pub fn refit(&mut self, ids: &[Id]) {
        let mut models: Vec<Id> = ids.iter().filter(|i| self.scene.part(**i).map_or(false, |p| p.tag != 0)).map(|i| self.scene.node(*i).parent).collect();
        models.dedup();
        for id in models {
            let Some((recipe, pieces, kids)) = self.parts_made(id) else { continue };
            // Only one of its parts was changed: that is up to the user.
            if !kids.iter().flatten().all(|k| ids.contains(k)) {
                continue;
            }
            let found: Vec<(&Part, Part)> = pieces.iter().zip(&kids).filter_map(|(p, i)| Some((&p.part, uncut(self.scene.part((*i)?)?)))).collect();
            if found.iter().all(|(p, k)| (p.size - k.size).abs().max_element() < 2e-3) {
                continue;
            }
            let Some(rot) = turn_of(&found) else { continue };
            // The box of the pieces that are left, as they should be and as they are.
            let grow = |b: (Vec3, Vec3), p: &Part, inv: Quat| {
                let q = Part { pos: inv * p.pos, rot: (inv * p.rot).normalize(), merged: None, shape: Shape::Block, ..p.clone() };
                let (lo, hi) = q.aabb();
                (b.0.min(lo), b.1.max(hi))
            };
            let none = (Vec3::MAX, Vec3::MIN);
            let was = found.iter().fold(none, |b, (p, _)| grow(b, p, Quat::IDENTITY));
            let is = found.iter().fold(none, |b, (_, k)| grow(b, k, rot.inverse()));
            let k = (is.1 - is.0) / (was.1 - was.0).max(Vec3::splat(1e-3));
            if !k.is_finite() || k.min_element() < 1e-3 || (k - Vec3::ONE).abs().max_element() < 1e-3 {
                continue;
            }
            let new = recipe.scaled(k);
            // Its foot stays where it is, and so does the middle.
            let now = new.pieces().iter().fold(none, |b, p| grow(b, &p.part, Quat::IDENTITY));
            let anchor = |b: (Vec3, Vec3)| Vec3::new((b.0.x + b.1.x) * 0.5, b.0.y, (b.0.z + b.1.z) * 0.5);
            let at = Align { rot, pos: rot * (anchor(is) - anchor(now)) };
            let from = match &*recipe {
                Recipe::Run(r) => r.same(),
                _ => Vec::new(),
            };
            let old = Made { recipe, at, pieces, ids: kids };
            self.remake(id, &old, new, &at, &from);
        }
    }
}
