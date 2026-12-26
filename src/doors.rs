//! Doors and windows. Both are the same thing: an opening that is a door when
//! it stands on the foot of its wall and a window anywhere else. Negated, it
//! is a hole as deep as it is told to be; otherwise it is a piece made of a
//! frame and a leaf or panes, made again at every size instead of stretched.
//! The idea and the rules come from Pentagon Builder by Deimox.

use crate::layout::{self, OPENING_COLOR};
use crate::mesh::PolyMesh;
use crate::recipe::{Piece, Recipe};
use crate::scene::*;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::rc::Rc;

/// The shape of the top of a door or window.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Top {
    #[default]
    Flat,
    Arch,
    Pointed,
}

impl Top {
    pub const ALL: [Top; 3] = [Top::Flat, Top::Arch, Top::Pointed];

    pub fn name(self) -> &'static str {
        match self {
            Top::Flat => tr!("Flat", "Reto"),
            Top::Arch => tr!("Arch", "Arco"),
            Top::Pointed => tr!("Pointed", "Ogiva"),
        }
    }

    /// The top that fits: without room above its straight part, a lower one.
    pub fn fitting(self, w: f32, h: f32) -> Top {
        match self {
            Top::Pointed if h >= w * 0.8 + 1.0 => Top::Pointed,
            Top::Pointed | Top::Arch if h >= w * 0.5 + 1.0 => Top::Arch,
            _ => Top::Flat,
        }
    }
}

/// What a hole needs besides its box.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Open {
    pub top: Top,
    /// How far it goes into the wall; none: right through.
    #[serde(default)]
    pub deep: Option<f32>,
}

/// How much of the height is above the straight sides.
fn rise(w: f32, top: Top) -> f32 {
    match top {
        Top::Flat => 0.0,
        Top::Arch => w * 0.5,
        // Two arcs 0.8 × the width in radius that meet at the top.
        Top::Pointed => (0.64f32 - 0.09).sqrt() * w,
    }
}

/// The outline of an opening, counterclockwise from its bottom left corner:
/// `w` wide around x = 0 and from y = 0 to `h`.
pub fn outline(w: f32, h: f32, top: Top) -> Vec<Vec2> {
    trace(w, h, top.fitting(w, h))
}

/// The same, with this top even where it leaves little room below it.
fn trace(w: f32, h: f32, top: Top) -> Vec<Vec2> {
    let mut out = vec![Vec2::new(-w * 0.5, 0.0), Vec2::new(w * 0.5, 0.0)];
    let spring = (h - rise(w, top)).max(0.02);
    let steps = |r: f32, ang: f32, lo: f32, hi: f32| (r * ang / 0.7).round().clamp(lo, hi) as usize;
    match top {
        Top::Flat => out.extend([Vec2::new(w * 0.5, h), Vec2::new(-w * 0.5, h)]),
        Top::Arch => {
            let (r, n) = (w * 0.5, steps(w * 0.5, PI, 6.0, 16.0));
            out.extend((0..=n).map(|i| {
                let a = PI * i as f32 / n as f32;
                Vec2::new(r * a.cos(), spring + r * a.sin())
            }));
        }
        Top::Pointed => {
            let r = w * 0.8;
            let last = ((r - w * 0.5) / r).acos();
            let n = steps(r, last, 3.0, 8.0);
            let side: Vec<Vec2> = (0..=n)
                .map(|i| {
                    let a = last * i as f32 / n as f32;
                    Vec2::new(w * 0.5 - r + r * a.cos(), spring + r * a.sin())
                })
                .collect();
            out.extend(&side);
            out.extend(side.iter().rev().skip(1).map(|p| Vec2::new(-p.x, p.y)));
        }
    }
    out
}

/// The outline as boxes one over the other, for the formats that only have
/// blocks.
pub fn bands(p: &Part) -> Vec<Part> {
    // A hole takes the top that fits its size; the leaf in a frame has the frame's.
    let top = p.open.map_or(Top::Flat, |o| if p.negative { o.top.fitting(p.size.x, p.size.y) } else { o.top });
    stripes(p.size.x, p.size.y, top)
        .into_iter()
        .map(|(c, s)| Part {
            pos: p.pos + p.rot * Vec3::new(c.x, c.y - p.size.y * 0.5, 0.0),
            size: Vec3::new(s.x, s.y, p.size.z),
            shape: Shape::Block,
            open: None,
            ..p.clone()
        })
        .collect()
}

fn stripes(w: f32, h: f32, top: Top) -> Vec<(Vec2, Vec2)> {
    let up = rise(w, top);
    let spring = (h - up).max(0.02);
    let mut out = vec![(Vec2::new(0.0, spring * 0.5), Vec2::new(w, spring))];
    let n = if up > 0.0 { (up / 0.4).round().clamp(4.0, 10.0) as usize } else { 0 };
    for i in 0..n {
        let (a, b) = (up * i as f32 / n as f32, up * (i + 1) as f32 / n as f32);
        let y = (a + b) * 0.5;
        let half = match top {
            Top::Pointed => w * 0.5 - w * 0.8 + ((w * 0.8).powi(2) - y * y).max(0.0).sqrt(),
            _ => ((w * 0.5).powi(2) - y * y).max(0.0).sqrt(),
        };
        out.push((Vec2::new(0.0, spring + y), Vec2::new(half.max(0.05) * 2.0, b - a)));
    }
    out
}

/// A slab with the outline of an opening, in a box one unit wide.
fn slab(w: f32, h: f32, top: Top) -> PolyMesh {
    let o = trace(w, h, top);
    let n = o.len() as u32;
    let mut verts = Vec::with_capacity(o.len() * 2);
    for z in [-0.5, 0.5] {
        verts.extend(o.iter().map(|p| Vec3::new(p.x / w, p.y / h - 0.5, z)));
    }
    let mut faces = vec![(0..n).rev().collect::<Vec<u32>>(), (n..n * 2).collect()];
    faces.extend((0..n).map(|i| {
        let j = (i + 1) % n;
        vec![i, j, n + j, n + i]
    }));
    PolyMesh { verts, faces }
}

/// Gives a hole (or the leaf of a door) the outline that goes with its size.
pub fn shape(p: &mut Part) {
    let Some(o) = p.open else { return };
    p.shape = match o.top.fitting(p.size.x, p.size.y) {
        Top::Flat => Shape::Block,
        t => Shape::Mesh(Rc::new(slab(p.size.x, p.size.y, t))),
    };
}

/// A door or window as a piece, centered at the origin.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Door {
    pub w: f32,
    pub h: f32,
    /// Thickness of the frame, which shows on both sides of the wall.
    pub d: f32,
    /// On the floor: a leaf instead of panes, and no sill.
    pub door: bool,
    pub top: Top,
}

pub const FRAME: u8 = 0;
pub const LEAF: u8 = 1;
pub const GLASS: u8 = 2;
pub const METAL: u8 = 3;
const COLORS: [[u8; 3]; 4] = [[92, 66, 54], [150, 110, 82], [138, 190, 216], [58, 58, 66]];

impl Door {
    pub fn name(&self) -> &'static str {
        if self.door {
            tr!("Door", "Porta")
        } else {
            tr!("Window", "Janela")
        }
    }

    pub fn scaled(&self, k: Vec3) -> Door {
        Door { w: self.w * k.x, h: self.h * k.y, d: self.d * k.z, ..*self }
    }

    pub fn build(&self) -> Vec<Piece> {
        let (w, h, d) = (self.w.max(0.3), self.h.max(0.3), self.d.max(0.05));
        let top = self.top.fitting(w, h);
        let f = 0.4f32.min(w * 0.15).min(h * 0.15);
        let spring = h - rise(w, top);
        let mut out = Vec::new();
        let mut add = |name: &str, role: u8, c: Vec2, size: Vec3, turn: f32| {
            let mut p = Part::block(Vec3::new(c.x, c.y - h * 0.5, 0.0), size, COLORS[role as usize]);
            p.rot = Quat::from_rotation_z(turn);
            out.push(Piece { name: name.into(), part: p, role, seg: None });
        };
        let frame = tr!("Frame", "Caixilho");
        for s in [-1.0, 1.0] {
            add(frame, FRAME, Vec2::new(s * (w - f) * 0.5, spring * 0.5), Vec3::new(f, spring, d), 0.0);
        }
        if top == Top::Flat {
            add(frame, FRAME, Vec2::new(0.0, h - f * 0.5), Vec3::new(w - 2.0 * f, f, d), 0.0);
        } else {
            // One block for each stretch of the arch.
            let o = outline(w, h, top);
            for s in o[2..].windows(2) {
                let along = s[1] - s[0];
                let inwards = along.perp().normalize_or_zero();
                add(frame, FRAME, (s[0] + s[1]) * 0.5 + inwards * f * 0.5, Vec3::new(along.length(), f, d), along.y.atan2(along.x));
            }
        }
        let bottom = if self.door { 0.0 } else { f };
        if !self.door {
            add(tr!("Sill", "Peitoril"), FRAME, Vec2::new(0.0, f * 0.5), Vec3::new(w - 2.0 * f, f, d), 0.0);
        }
        // The straight part of the room inside the frame.
        let (iw, low) = (w - 2.0 * f, if top == Top::Flat { h - f } else { spring });
        // Top of the room inside the frame at `x`.
        let up = |x: f32| match top {
            Top::Flat => h - f,
            Top::Arch => spring + ((w * 0.5 - f).powi(2) - x * x).max(0.0).sqrt(),
            Top::Pointed => spring + ((w * 0.8 - f).powi(2) - (x.abs() + w * 0.3).powi(2)).max(0.0).sqrt(),
        };
        let bar = |x: f32| Vec3::new(0.25, up(x) - bottom + f * 0.5, d - 0.1);
        if self.door {
            if iw > 5.2 {
                add(tr!("Middle", "Meio"), FRAME, Vec2::new(0.0, (up(0.0) + f * 0.5) * 0.5), bar(0.0), 0.0);
            }
            for y in [1.2, low - 1.0] {
                if y > 0.8 && y < low - 0.4 {
                    add(tr!("Crossbar", "Travessa"), FRAME, Vec2::new(0.0, y), Vec3::new(iw, 0.45, d - 0.1), 0.0);
                }
            }
            if low > 4.4 {
                let xs = if iw > 5.2 { vec![-0.55, 0.55] } else { vec![iw * 0.5 - 0.55] };
                for x in xs {
                    add(tr!("Handle", "Maçaneta"), METAL, Vec2::new(x, 3.4), Vec3::new(0.3, 0.3, d + 0.15), 0.0);
                }
            }
        } else {
            let cols = (iw / 2.0).round().max(1.0) as usize;
            for k in 1..cols {
                let x = iw * (k as f32 / cols as f32 - 0.5);
                add(tr!("Bar", "Montante"), FRAME, Vec2::new(x, (up(x) + f * 0.5 + bottom) * 0.5), bar(x), 0.0);
            }
            let rows = ((low - bottom) / 3.0).round().max(1.0) as usize;
            for k in 1..rows + (top != Top::Flat) as usize {
                let y = bottom + (low - bottom) * k as f32 / rows as f32;
                add(tr!("Bar", "Montante"), FRAME, Vec2::new(0.0, y), Vec3::new(iw, 0.25, d - 0.1), 0.0);
            }
        }
        // The leaf or the panes fill the frame, a little behind it.
        let role = if self.door { LEAF } else { GLASS };
        let (ph, shut) = (up(0.0) - bottom + f * 0.3, if self.door { tr!("Leaf", "Folha") } else { tr!("Glass", "Vidro") });
        let mut p = Part::block(Vec3::new(0.0, bottom + ph * 0.5 - h * 0.5, 0.0), Vec3::new(iw + f * 0.6, ph, d - 0.2), COLORS[role as usize]);
        if top != Top::Flat {
            // The same top as the frame, whatever would fit this smaller piece.
            p.shape = Shape::Mesh(Rc::new(slab(p.size.x, ph, top)));
            p.open = Some(Open { top, deep: None });
        }
        out.push(Piece { name: shut.into(), part: p, role, seg: None });
        out
    }
}

/// How far the frame shows on each side of the wall.
const PROUD: f32 = 0.2;
/// In walls up to this thick the piece shows on both sides.
const THIN: f32 = 4.0;

/// The solid door or window that goes where this hole is, and its place.
pub fn from_hole(neg: &Part, wall: &Part) -> (Door, layout::Align) {
    let [_, v, n] = neg.axes();
    let door = layout::opening_sill(neg, wall).map_or(false, |s| s < -0.05);
    let (mid, r) = (wall.pos.dot(n), layout::reach(wall, n));
    let mut pos = neg.pos;
    let mut h = neg.size.y;
    if door {
        // The hole goes a little under the floor; the piece stands on it.
        let under = -layout::opening_sill(neg, wall).unwrap_or(0.0);
        h -= under;
        pos += v * (under * 0.5);
    }
    let (d, z) = if r * 2.0 <= THIN { (r * 2.0 + PROUD * 2.0, mid) } else { (1.2, mid + r + PROUD - 0.6) };
    pos += n * (z - pos.dot(n));
    (Door { w: neg.size.x, h, d, door, top: neg.open.map_or(Top::Flat, |o| o.top) }, layout::Align { rot: neg.rot, pos })
}

/// The hole a solid door or window makes in a wall.
pub fn to_hole(d: &Door, at: &layout::Align, wall: &Part, deep: Option<f32>) -> Part {
    let mut p = Part::block(at.pos, Vec3::new(d.w, d.h, d.d), OPENING_COLOR);
    p.rot = at.rot;
    p.negative = true;
    // The wall is behind the face the piece shows on.
    let n = p.axes()[2];
    if (at.pos - wall.pos).dot(n) < -0.05 {
        p.rot = (p.rot * Quat::from_rotation_y(PI)).normalize();
    }
    p.open = Some(Open { top: d.top, deep });
    if layout::opening_sill(&p, wall).map_or(false, |s| s.abs() < 0.05) {
        p.size.y += 0.1;
        p.pos -= p.axes()[1] * 0.05;
    }
    layout::set_depth(&mut p, wall);
    shape(&mut p);
    p
}

/// The solid piece, ready to go into the scene. `like`: it keeps the colors of this one.
pub fn piece(neg: &Part, wall: &Part, like: Option<&Tree>) -> Tree {
    let (d, at) = from_hole(neg, wall);
    let mut t = Recipe::Door(d).tree(d.name(), &at);
    if let Some(old) = like {
        t.each_part_mut(&mut |p| {
            old.each_part(&mut |q| {
                if q.tag >> 24 == p.tag >> 24 && q.tag != 0 {
                    p.color = q.color;
                }
            })
        });
        // A name the user gave stays.
        if ![("Door", "Porta"), ("Window", "Janela")].iter().any(|n| old.name == n.0 || old.name == n.1) {
            t.name = old.name.clone();
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::merge_trees;
    use crate::layout::Sit;

    fn wall(thick: f32) -> Part {
        Part::block(Vec3::new(0.0, 6.0, 0.0), Vec3::new(30.0, 12.0, thick), [90; 3])
    }

    fn volume(p: &Part) -> f32 {
        let m = p.shape.mesh();
        let at = |i: u32| m.verts[i as usize] * p.size;
        let mut v = 0.0;
        for f in &m.faces {
            crate::mesh::split_face(f, at, |a, b, c| v += at(a).dot(at(b).cross(at(c))) / 6.0);
        }
        v
    }

    #[test]
    fn it_is_a_door_near_the_floor_and_a_window_above_it() {
        let w = wall(1.0);
        let at = |y: f32| layout::door_or_window(&w, Vec3::new(3.0, y, 0.5), Vec3::Z, (5.0, 8.0), (6.0, 4.0), Open::default(), 1.0, false, layout::NEAR_FOOT).unwrap();
        let (low, door) = at(1.0);
        assert!(door && (low.aabb().0.y + 0.1).abs() < 1e-4 && (low.aabb().1.y - 8.0).abs() < 1e-4);
        let (high, door) = at(6.0);
        assert!(!door && (high.size.y - 4.0).abs() < 1e-4 && high.aabb().0.y >= 1.0);
        // On a floor there is nothing to stand on.
        let floor = Part::block(Vec3::ZERO, Vec3::new(30.0, 1.0, 30.0), [90; 3]);
        assert!(!layout::door_or_window(&floor, Vec3::new(0.0, 0.5, 0.0), Vec3::Y, (5.0, 8.0), (6.0, 4.0), Open::default(), 1.0, false, layout::NEAR_FOOT).unwrap().1);
    }

    #[test]
    fn a_hole_is_only_as_deep_as_it_is_told() {
        let w = wall(6.0);
        let cut = |deep: Option<f32>, n: Vec3| {
            let p = layout::opening(&w, Vec3::new(0.0, 6.0, 3.0 * n.z), n, (4.0, 4.0), Open { top: Top::Flat, deep }, Sit::Free, 1.0, false).unwrap();
            merge_trees(&[Tree::part("w", w.clone()), Tree::part("h", p)]).unwrap()
        };
        let full = 30.0 * 12.0 * 6.0;
        assert!((volume(&cut(None, Vec3::Z)) - (full - 96.0)).abs() < 0.5);
        for n in [Vec3::Z, Vec3::NEG_Z] {
            let p = cut(Some(2.0), n);
            assert!((volume(&p) - (full - 32.0)).abs() < 0.5, "{}", volume(&p));
            // Open on the side that was clicked, closed on the other one.
            assert!(p.ray(Vec3::new(0.0, 6.0, 20.0) * Vec3::new(1.0, 1.0, n.z), -n).unwrap().0 > 18.9);
            assert!(p.ray(Vec3::new(0.0, 6.0, -20.0) * Vec3::new(1.0, 1.0, n.z), n).unwrap().0 < 17.1);
        }
        // Deeper than the wall is through it.
        assert!((volume(&cut(Some(9.0), Vec3::Z)) - (full - 96.0)).abs() < 0.5);
    }

    #[test]
    fn arches_cut_their_own_outline() {
        let w = wall(1.0);
        for (top, area) in [(Top::Arch, 4.0 * 4.0 + PI * 2.0), (Top::Pointed, 0.0)] {
            let p = layout::opening(&w, Vec3::new(0.0, 6.0, 0.5), Vec3::Z, (4.0, 6.0), Open { top, deep: None }, Sit::Free, 1.0, false).unwrap();
            assert!(matches!(p.shape, Shape::Mesh(_)));
            let left = volume(&merge_trees(&[Tree::part("w", w.clone()), Tree::part("h", p)]).unwrap());
            let gone = 360.0 - left;
            assert!(gone < 24.0 && gone > 18.0 && (area == 0.0 || (gone - area).abs() < 0.8), "{top:?} {gone}");
            // As boxes, about the same.
            let boxes: f32 = stripes(4.0, 6.0, top).iter().map(|b| b.1.x * b.1.y).sum();
            assert!((boxes - gone).abs() < 0.8, "{top:?} {boxes} {gone}");
        }
        // Too low for an arch: straight.
        assert_eq!(Top::Pointed.fitting(6.0, 4.5), Top::Arch);
        assert_eq!(Top::Arch.fitting(6.0, 3.0), Top::Flat);
    }

    #[test]
    fn the_piece_and_the_hole_turn_into_each_other() {
        let w = wall(1.0);
        for (y, door) in [(1.0, true), (7.0, false)] {
            let (hole, is_door) = layout::door_or_window(&w, Vec3::new(3.0, y, 0.5), Vec3::Z, (5.0, 8.0), (6.0, 4.0), Open { top: Top::Arch, deep: Some(0.5) }, 1.0, false, layout::NEAR_FOOT).unwrap();
            assert_eq!(is_door, door);
            let (d, at) = from_hole(&hole, &w);
            assert_eq!((d.door, d.top), (door, Top::Arch));
            let back = to_hole(&d, &at, &w, Some(0.5));
            assert!((back.pos - hole.pos).length() < 1e-3 && (back.size - hole.size).length() < 1e-3, "{} {}", back.pos, hole.pos);
        }
    }

    #[test]
    fn a_door_is_made_again_at_every_size() {
        for top in Top::ALL {
            for door in [true, false] {
                for (w, h) in [(5.0, 8.0), (9.0, 12.0), (2.0, 3.0), (6.0, 4.0)] {
                    let d = Door { w, h, d: 1.4, door, top };
                    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
                    for p in d.build() {
                        assert!(p.part.size.min_element() > 0.0, "{d:?} {} {}", p.name, p.part.size);
                        let b = p.part.aabb();
                        (lo, hi) = (lo.min(b.0), hi.max(b.1));
                    }
                    // Nothing comes out of its box, except the handle.
                    assert!((lo.x + w * 0.5).abs() < 0.12 && (hi.y - h * 0.5).abs() < 0.12 && (lo.y + h * 0.5).abs() < 0.05, "{d:?} {lo} {hi}");
                }
            }
        }
        // Wider: two leaves, so more pieces.
        let n = |w: f32| Door { w, h: 8.0, d: 1.4, door: true, top: Top::Flat }.build().len();
        assert!(n(9.0) > n(5.0));
    }
}
