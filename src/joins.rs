//! What walls and fences share. Runs that get to the same point leave a single
//! pillar there and end against it or against each other; an end in the middle
//! of another wall stops at its side. And when a piece of one is moved, the
//! stretches around it, and whatever ends there, go along.

use crate::app::App;
use crate::layout::Align;
use crate::recipe::{Made, Recipe};
use crate::scene::*;
use crate::snap;
use crate::walls::{self, at_pillar, Arm, Cut, Joint, Run, WallLine, WallStyle};
use glam::{Vec2, Vec3};

/// This close, two points are the same one.
const NEAR: f32 = 0.05;

fn flat(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}

fn tall(p: Vec2) -> Vec3 {
    Vec3::new(p.x, 0.0, p.y)
}

/// Does it stand straight up?
fn level(at: &Align) -> bool {
    (at.rot * Vec3::Y).y > 0.9999
}

/// A run and where it is.
#[derive(Clone)]
struct RunAt {
    id: Id,
    at: Align,
    run: Run,
}

impl RunAt {
    fn pt(&self, k: usize) -> Vec3 {
        self.at.world(self.run.at(k))
    }

    /// A direction of its own, seen from the world.
    fn out(&self, u: Vec2) -> Vec2 {
        flat(self.at.rot * tall(u))
    }

    fn near(&self, p: Vec3) -> bool {
        (0..self.run.segs()).any(|s| snap::on_segment(p, self.pt(s), self.pt(s + 1)).distance(p) < NEAR)
    }

    fn touches(&self, o: &RunAt) -> bool {
        (0..o.run.pts.len()).any(|k| self.near(o.pt(k))) || (0..self.run.pts.len()).any(|k| o.near(self.pt(k)))
    }
}

/// Every run and every single wall there is, to see which of them meet.
#[derive(Clone, Default)]
pub struct Joins {
    runs: Vec<RunAt>,
    walls: Vec<(Id, WallLine)>,
}

/// What gets to a point.
#[derive(Default)]
struct Here {
    arms: Vec<Arm>,
    /// Pillars and posts: whose style, how they are turned and how far they reach.
    posts: Vec<(WallStyle, Vec2, f32)>,
}

impl Joins {
    fn put(&mut self, r: RunAt) {
        match self.runs.iter_mut().find(|o| o.id == r.id) {
            Some(o) => *o = r,
            None => self.runs.push(r),
        }
    }

    fn at_point(&self, p: Vec3, skip: Id) -> Here {
        let mut out = Here::default();
        for o in self.runs.iter().filter(|o| o.id != skip) {
            for k in (0..o.run.pts.len()).filter(|k| o.pt(*k).distance(p) < NEAR) {
                if let Some((dir, r)) = o.run.pillar(k) {
                    out.posts.push((o.run.style, o.out(dir), r));
                }
                // A fence is mostly air: walls do not end against its rails.
                if o.run.style != WallStyle::Fence {
                    out.arms.extend(o.run.arms(k).into_iter().flatten().map(|a| Arm { u: o.out(a.u), ..a }));
                }
            }
        }
        for (_, l) in self.walls.iter().filter(|w| w.0 != skip) {
            for (q, u) in [(l.a, l.dir()), (l.b, -l.dir())] {
                if q.distance(p) < NEAR {
                    out.arms.push(Arm { u: flat(u), half: l.t * 0.5, brim: l.t * 0.5, h: l.h });
                }
            }
        }
        out
    }

    /// The side of another wall that something going away from `p` along `u`,
    /// `h` tall, stands against.
    fn host(&self, p: Vec3, u: Vec2, h: f32, skip: Id) -> Option<Cut> {
        let on = |a: Vec3, b: Vec3, half: f32| {
            if (a.y - p.y).abs() > 0.6 {
                return None;
            }
            let q = Vec3::new(p.x, a.y, p.z);
            if snap::on_segment(q, a, b).distance(q) > NEAR {
                return None;
            }
            let side = flat(b - a).normalize_or(Vec2::X).perp();
            let side = if side.dot(u) < 0.0 { -side } else { side };
            // Along the same line there is no side to stop at.
            (side.dot(u) > 0.2).then_some(Cut { n: side, d: half })
        };
        let runs = self.runs.iter().filter(|o| o.id != skip && o.run.style != WallStyle::Fence).flat_map(|o| {
            let (half, brim) = o.run.halves();
            let half = if h > o.run.h * 0.85 { brim } else { half };
            (0..o.run.segs()).filter_map(move |s| on(o.pt(s), o.pt(s + 1), half))
        });
        let walls = self.walls.iter().filter(|w| w.0 != skip).filter_map(|(_, l)| on(l.a, l.b, l.t * 0.5));
        runs.chain(walls).max_by(|a, b| a.d.total_cmp(&b.d))
    }

    /// What a run finds at each of its points.
    pub fn joints(&self, id: Id, at: &Align, run: &Run) -> Vec<Joint> {
        if !level(at) {
            return Vec::new();
        }
        let inv = at.rot.inverse();
        let own = |u: Vec2| flat(inv * tall(u));
        let cut = |c: Cut| Cut { n: own(c.n), d: c.d };
        let mut out = Vec::new();
        for k in 0..run.pts.len() {
            let p = at.world(run.at(k));
            let here = self.at_point(p, id);
            let mine = run.arms(k);
            let mut j = Joint { k, ..Joint::default() };
            let post = |styles: &[WallStyle]| here.posts.iter().find(|p| styles.contains(&p.0)).copied();
            let stopped = |post: (WallStyle, Vec2, f32)| mine.map(|a| a.map_or(Vec::new(), |a| vec![at_pillar(a.u, a.half, own(post.1), post.2)]));
            let taken = match run.style {
                WallStyle::Fence => post(&[WallStyle::Stone]).or_else(|| post(&[WallStyle::Fence])),
                _ => post(&[WallStyle::Stone]),
            };
            let arms = here.arms.iter().map(|a| Arm { u: own(a.u), ..*a });
            if let Some(p) = taken {
                j.stops = stopped(p);
                j.bare = true;
            } else if !here.arms.is_empty() && run.style == WallStyle::Fence {
                // The rails end at the wall, with no post inside it.
                let arms: Vec<Arm> = arms.collect();
                j.bare = true;
                j.stops = mine.map(|a| {
                    a.map_or(Vec::new(), |a| {
                        arms.iter()
                            .map(|w| {
                                let side = w.u.perp();
                                let side = if side.dot(a.u) < 0.0 { -side } else { side };
                                if side.dot(a.u) > 0.5 { Cut { n: side, d: w.half } } else { Cut { n: a.u, d: 0.0 } }
                            })
                            .collect()
                    })
                });
            } else if !here.arms.is_empty() {
                j.arms = arms.collect();
            } else if let (false, true, Some(a)) = (run.closed, mine.iter().flatten().count() == 1, mine.iter().flatten().next()) {
                if let Some(c) = self.host(p, flat(at.rot * tall(a.u)), run.h, id) {
                    j.stops = mine.map(|a| a.map_or(Vec::new(), |_| vec![cut(c)]));
                    j.bare = true;
                }
            }
            if j.bare || !j.arms.is_empty() {
                out.push(j);
            }
        }
        out
    }

    /// The lines that end a single wall at its two points.
    fn wall_cuts(&self, id: Id, l: &WallLine) -> [Vec<Cut>; 2] {
        [(l.a, l.dir()), (l.b, -l.dir())].map(|(p, u)| {
            let u = flat(u);
            let me = Arm { u, half: l.t * 0.5, brim: l.t * 0.5, h: l.h };
            let here = self.at_point(p, id);
            if let Some(post) = here.posts.iter().find(|p| p.0 == WallStyle::Stone) {
                return vec![at_pillar(u, me.half, post.1, post.2)];
            }
            let cuts = walls::meet(&me, &here.arms, false);
            if cuts.is_empty() { self.host(p, u, l.h, id).into_iter().collect() } else { cuts }
        })
    }
}

fn alike(a: &[Joint], b: &[Joint]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.like(b))
}

/// A run about to be made again.
pub struct Redo {
    pub id: Id,
    pub made: Made,
    pub run: Run,
    pub at: Align,
    /// See `App::remake`.
    pub from: Vec<Vec<usize>>,
}

/// Another run with points where the one being moved has them.
struct Link {
    id: Id,
    made: Made,
    run: Run,
    /// Points that are the same: (its, the one of the run being moved).
    same: Vec<(usize, usize)>,
    /// Loose ends that stand against a stretch of it: (its end, that stretch).
    on: Vec<(usize, usize)>,
}

/// Points of a run being moved, and all that goes along with them.
pub struct RunMove {
    pub before: Scene,
    joins: Joins,
    pub id: Id,
    pub made: Made,
    pub run: Run,
    pub from: Vec<Vec<usize>>,
    pub ks: Vec<usize>,
    links: Vec<Link>,
}

/// A single wall being moved, and the ones that end where it does.
pub struct WallMove {
    id: Id,
    part: Part,
    near: Vec<(Id, Part, bool)>,
}

/// What a piece that is being moved takes along.
pub enum Follow {
    /// The run, the pieces, and how far they went if they did.
    Run(Box<RunMove>, Vec<Id>, Option<Vec2>),
    Wall(WallMove),
}

impl RunMove {
    /// The other runs that go along.
    pub fn linked(&self) -> Vec<Id> {
        self.links.iter().map(|l| l.id).collect()
    }
}

/// Points of a run that are too close to each other to be a wall.
fn squeezed(r: &Run) -> bool {
    (0..r.segs()).any(|s| r.at(s).distance(r.at(s + 1)) < 0.2)
}

impl App {
    fn make_joins(&self) -> Joins {
        let mut j = Joins::default();
        for id in self.runs() {
            let Some(m) = self.made(id).filter(|m| level(&m.at)) else { continue };
            if let Recipe::Run(r) = &*m.recipe {
                j.runs.push(RunAt { id, at: m.at, run: r.clone() });
            }
        }
        for f in self.flat.iter().filter(|f| f.pickable) {
            if let Some(l) = self.scene.part(f.id).filter(|p| p.wall.is_some() && !self.in_run(f.id)).and_then(walls::wall_line) {
                j.walls.push((f.id, l));
            }
        }
        j
    }

    /// The same, kept while nothing changes: for what is shown on every frame.
    pub fn joins(&mut self) -> std::rc::Rc<Joins> {
        if self.joins_seen.is_none() {
            self.joins_seen = Some(std::rc::Rc::new(self.make_joins()));
        }
        self.joins_seen.clone().unwrap()
    }

    /// Makes runs again with new points or measures, and closes everything
    /// that touches them. The first ones in the list give up a pillar they
    /// share. Returns the parts that were added.
    pub fn remake_runs(&mut self, list: Vec<Redo>) -> Vec<Id> {
        let mut j = self.joins_kept.take().unwrap_or_else(|| self.make_joins());
        let mut spots: Vec<RunAt> = Vec::new();
        for r in &list {
            spots.extend(j.runs.iter().find(|o| o.id == r.id).cloned());
            let now = RunAt { id: r.id, at: r.at, run: Run { joints: Vec::new(), ..r.run.clone() } };
            if level(&r.at) {
                spots.push(now.clone());
                j.put(now);
            } else {
                j.runs.retain(|o| o.id != r.id);
            }
        }
        let mut added = Vec::new();
        for mut r in list {
            r.run.joints = j.joints(r.id, &r.at, &r.run);
            r.run.tips = [0.0; 2];
            if level(&r.at) {
                j.put(RunAt { id: r.id, at: r.at, run: r.run.clone() });
            }
            added.extend(self.remake_alone(r.id, &r.made, Recipe::Run(r.run), &r.at, &r.from));
        }
        self.close_around(&mut j, &spots);
        added
    }

    /// Runs near these, and the ones that no longer have what they were closed
    /// against, end the way they should now.
    fn close_around(&mut self, j: &mut Joins, spots: &[RunAt]) {
        // Once more for the ones that depend on another that changed.
        for _ in 0..2 {
            let mut some = false;
            for i in 0..j.runs.len() {
                let r = &j.runs[i];
                let joints = j.joints(r.id, &r.at, &r.run);
                if alike(&joints, &r.run.joints) || (r.run.joints.is_empty() && !spots.iter().any(|s| s.touches(r))) {
                    continue;
                }
                let Some(m) = self.made(r.id) else { continue };
                let (id, at, run) = (r.id, r.at, Run { joints, ..r.run.clone() });
                j.runs[i].run = run.clone();
                let from = run.same();
                self.remake_alone(id, &m, Recipe::Run(run), &at, &from);
                some = true;
            }
            if !some {
                break;
            }
        }
        let walls: Vec<Id> = j.walls.iter().filter(|(_, l)| spots.iter().any(|s| s.near(l.a) || s.near(l.b))).map(|w| w.0).collect();
        self.close_walls(j, &walls);
    }

    /// After runs were added, moved as a whole or taken away.
    pub fn rejoin_runs(&mut self, ids: &[Id]) {
        self.relist(self.now);
        let mut j = self.make_joins();
        if j.runs.is_empty() {
            return;
        }
        let spots: Vec<RunAt> = j.runs.iter().filter(|r| ids.contains(&r.id)).cloned().collect();
        // What was already there keeps its pillars.
        j.runs.sort_by_key(|r| !ids.contains(&r.id));
        self.close_around(&mut j, &spots);
    }

    /// The single walls with these ids are cut again where they end.
    fn close_walls(&mut self, j: &Joins, ids: &[Id]) {
        for id in ids {
            let Some(p) = self.scene.part(*id).filter(|p| p.wall.is_some()) else { continue };
            let Some(l) = walls::wall_line(p) else { continue };
            let cuts = j.wall_cuts(*id, &l);
            let past = l.e.map(|e| e.min(l.t * 0.5));
            let plain = walls::stretch(l.a, l.b, l.a.y, l.h, l.t * 0.5, [&cuts[0], &cuts[1]], past, p.color);
            let is = crate::recipe::uncut(p);
            let same = plain.map_or(true, |n| (n.size - is.size).abs().max_element() < 1e-3 && n.pos.distance(is.pos) < 1e-3 && n.shape.mesh().approx_eq(&is.shape.mesh(), 1e-3));
            if same {
                continue;
            }
            if let Some(n) = walls::rebuild_to(p, l.a, l.b, [&cuts[0], &cuts[1]], past, false) {
                if let Some(p) = self.scene.part_mut(*id) {
                    *p = n;
                }
                self.dirty = true;
            }
        }
    }

    /// Closes the corners of these walls, and of the ones they meet.
    pub fn rejoin(&mut self, ids: &[Id]) {
        let mut j = self.make_joins();
        let ends: Vec<Vec3> = j.walls.iter().filter(|w| ids.contains(&w.0)).flat_map(|w| [w.1.a, w.1.b]).collect();
        let all: Vec<Id> = j.walls.iter().filter(|(id, l)| ids.contains(id) || ends.iter().any(|p| p.distance(l.a) < NEAR || p.distance(l.b) < NEAR)).map(|w| w.0).collect();
        self.close_walls(&j, &all);
        if !j.runs.is_empty() {
            j.walls = self.make_joins().walls;
            self.close_around(&mut j, &[]);
        }
        self.dirty = true;
    }

    // ---- moving a piece ----------------------------------------------------------

    /// The run these parts are pieces of, and its points they stand on. None
    /// when they are the whole of it.
    pub fn run_points(&self, ids: &[Id]) -> Option<(Id, Made, Run, Vec<usize>)> {
        let id = self.scene.get(*ids.first()?)?.parent;
        if !self.in_run(ids[0]) || ids.iter().any(|i| self.scene.get(*i).map_or(true, |n| n.parent != id)) {
            return None;
        }
        let made = self.made(id)?;
        let Recipe::Run(run) = &*made.recipe else { return None };
        let run = run.clone();
        if made.ids.iter().flatten().all(|k| ids.contains(k)) {
            return None;
        }
        let mut ks = Vec::new();
        for i in ids {
            let p = &made.pieces[made.ids.iter().position(|k| *k == Some(*i))?];
            match (p.pt, p.seg) {
                (Some(k), _) => ks.push(k),
                (_, Some(s)) => ks.extend([s, (s + 1) % run.pts.len()]),
                _ => return None,
            }
        }
        ks.sort_unstable();
        ks.dedup();
        Some((id, made, run, ks))
    }

    /// Gets ready to move points of a run. `alone`: nothing else goes along.
    pub fn run_move(&self, id: Id, made: Made, run: Run, from: Vec<Vec<usize>>, ks: Vec<usize>, alone: bool) -> RunMove {
        let joins = self.make_joins();
        let me = RunAt { id, at: made.at, run: run.clone() };
        let mut links = Vec::new();
        for o in joins.runs.iter().filter(|o| o.id != id && !alone && level(&made.at)) {
            let n = o.run.pts.len();
            let same: Vec<(usize, usize)> = (0..n).filter_map(|i| ks.iter().find(|k| me.pt(**k).distance(o.pt(i)) < NEAR).map(|k| (i, *k))).collect();
            let loose = |i: usize| !o.run.closed && (i == 0 || i + 1 == n) && !(0..run.pts.len()).any(|k| me.pt(k).distance(o.pt(i)) < NEAR);
            let on: Vec<(usize, usize)> = (0..n)
                .filter(|i| loose(*i))
                .filter_map(|i| {
                    let moved = |s: &usize| ks.contains(s) || ks.contains(&((s + 1) % run.pts.len()));
                    (0..run.segs()).filter(moved).find(|s| snap::on_segment(o.pt(i), me.pt(*s), me.pt(s + 1)).distance(o.pt(i)) < NEAR).map(|s| (i, s))
                })
                .collect();
            if same.is_empty() && on.is_empty() {
                continue;
            }
            if let Some(m) = self.made(o.id) {
                links.push(Link { id: o.id, made: m, run: o.run.clone(), same, on });
            }
        }
        RunMove { before: self.scene.clone(), joins, id, made, run, from, ks, links }
    }

    /// Moves them by this much from where they started, in the run's own
    /// space. False if two points would end up in the same place.
    pub fn run_moved(&mut self, m: &RunMove, by: Vec2) -> bool {
        let mut run = m.run.clone();
        for k in &m.ks {
            run.pts[*k] += by;
        }
        if squeezed(&run) {
            return false;
        }
        self.scene = m.before.clone();
        self.joins_kept = Some(m.joins.clone());
        let at = m.made.at;
        let pt = |r: &Run, k: usize| flat(at.world(r.at(k)));
        let mut list = Vec::new();
        for l in &m.links {
            let mut r = l.run.clone();
            let own = |p: Vec2| flat(l.made.at.local(Vec3::new(p.x, l.made.at.pos.y, p.y)));
            for (i, k) in &l.same {
                r.pts[*i] = own(pt(&run, *k));
            }
            for (i, s) in &l.on {
                // It goes on, or stops short, along its own line.
                let q = if *i == 0 { 1 } else { *i - 1 };
                let world = |k: usize| flat(l.made.at.world(l.run.at(k)));
                let (from, end) = (world(q), world(*i));
                let (a, b) = (pt(&run, *s), pt(&run, s + 1));
                let (a0, b0) = (pt(&m.run, *s), pt(&m.run, s + 1));
                let d = (end - from).normalize_or(Vec2::X);
                let den = d.perp_dot(b - a);
                let along = (a - from).perp_dot(b - a) / if den.abs() > 1e-3 { den } else { f32::NAN };
                let t = (from + d * along - a).dot(b - a) / (b - a).length_squared();
                let there = if along.is_finite() && along > 0.2 && (-1e-3..=1.001).contains(&t) {
                    from + d * along
                } else {
                    let t = (end - a0).dot(b0 - a0) / (b0 - a0).length_squared();
                    a.lerp(b, t.clamp(0.0, 1.0))
                };
                r.pts[*i] = own(there);
            }
            if !squeezed(&r) {
                let from = r.same();
                list.push(Redo { id: l.id, made: l.made.clone(), run: r, at: l.made.at, from });
            }
        }
        // The one that is moved comes last: it keeps the pillar they share.
        list.push(Redo { id: m.id, made: m.made.clone(), run, at, from: m.from.clone() });
        self.remake_runs(list);
        self.modified = true;
        true
    }

    /// Something starts moving these parts: finds out what goes along.
    pub fn begin_follow(&mut self, ids: &[Id]) {
        self.follow = None;
        if ids.is_empty() || ids.len() > 200 {
            return;
        }
        if let Some((id, made, run, ks)) = self.run_points(ids) {
            let from = run.same();
            let m = self.run_move(id, made, run, from, ks, false);
            self.follow = Some(Follow::Run(Box::new(m), ids.to_vec(), None));
            return;
        }
        let [id] = *ids else { return };
        let Some(part) = self.scene.part(id).filter(|p| p.wall.is_some() && !self.in_run(id)).cloned() else { return };
        let Some(l) = walls::wall_line(&part) else { return };
        let j = self.make_joins();
        let mut near = Vec::new();
        for (o, w) in j.walls.iter().filter(|w| w.0 != id) {
            for (q, is_b) in [(w.a, false), (w.b, true)] {
                if q.distance(l.a) < NEAR || q.distance(l.b) < NEAR {
                    near.extend(self.scene.part(*o).map(|p| (*o, p.clone(), is_b)));
                }
            }
        }
        if !near.is_empty() {
            self.follow = Some(Follow::Wall(WallMove { id, part, near }));
        }
    }

    /// They are `by` away from where they started.
    pub fn follow_moved(&mut self, by: Vec3) {
        let Some(mut f) = self.follow.take() else { return };
        match &mut f {
            Follow::Run(m, ids, last) => {
                let by = m.made.at.rot.inverse() * by;
                let to = flat(by);
                // Straight up, only the piece itself goes.
                if last.is_some() || to.length() > 1e-4 {
                    if self.run_moved(m, to) {
                        *last = Some(to);
                    } else {
                        // There is no room for it there.
                        self.run_moved(m, last.unwrap_or(Vec2::ZERO));
                    }
                    let up = m.made.at.rot * Vec3::Y * by.y;
                    for id in ids {
                        if let Some(p) = self.scene.part_mut(*id).filter(|_| by.y != 0.0) {
                            p.pos += up;
                        }
                    }
                }
            }
            Follow::Wall(w) => {
                let mut ids = vec![w.id];
                if let Some(p) = self.scene.part_mut(w.id) {
                    *p = Part { pos: w.part.pos + by, ..w.part.clone() };
                }
                for (id, old, is_b) in &w.near {
                    let Some(l) = walls::wall_line(old) else { continue };
                    // Only along itself, so it does not turn.
                    let d = l.dir() * by.dot(l.dir());
                    let (a, b) = if *is_b { (l.a, l.b + d) } else { (l.a + d, l.b) };
                    let short = (b - a).dot(l.dir()) < l.t;
                    let new = if short { None } else { walls::rebuild(old, a, b, l.e, !*is_b) };
                    if let Some(p) = self.scene.part_mut(*id) {
                        *p = new.unwrap_or_else(|| old.clone());
                    }
                    ids.push(*id);
                }
                self.rejoin(&ids);
            }
        }
        self.follow = Some(f);
    }

    /// Moves parts by this much, with all that goes along with them.
    pub fn shift_parts(&mut self, ids: &[Id], d: Vec3) {
        self.begin_follow(ids);
        for id in ids {
            if let Some(p) = self.scene.part_mut(*id) {
                p.pos += d;
            }
        }
        self.follow_moved(d);
        self.follow = None;
    }

    /// These parts were let go of: runs that were moved as a whole are closed
    /// against what they are next to now, and so is a wall on its own.
    pub fn close_moved(&mut self, ids: &[Id]) {
        let mut runs: Vec<Id> = ids.iter().filter(|i| self.in_run(**i)).map(|i| self.scene.node(*i).parent).collect();
        runs.sort_unstable();
        runs.dedup();
        runs.retain(|r| self.scene.node(*r).children.iter().all(|c| ids.contains(c)));
        if !runs.is_empty() {
            self.rejoin_runs(&runs);
        } else if let [id] = ids {
            if self.scene.part(*id).map_or(false, |p| p.wall.is_some()) && !self.in_run(*id) {
                self.rejoin(ids);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Params;
    use glam::Quat;

    fn at(x: f32, z: f32) -> Align {
        Align { rot: Quat::IDENTITY, pos: Vec3::new(x, 0.0, z) }
    }

    fn run(style: WallStyle, pts: &[(f32, f32)]) -> Run {
        Run::new(pts.iter().map(|p| Vec2::new(p.0, p.1)).collect(), &Params { wall_style: style, ..Params::default() })
    }

    /// Two runs, joined the way the app does it: the second one came later.
    fn joined(a: Run, b: Run) -> (Run, Run) {
        let (pa, pb) = (at(0.0, 0.0), at(0.0, 0.0));
        let mut j = Joins::default();
        j.put(RunAt { id: 1, at: pa, run: a.clone() });
        let b = Run { joints: j.joints(2, &pb, &b), ..b };
        j.put(RunAt { id: 2, at: pb, run: b.clone() });
        let a = Run { joints: j.joints(1, &pa, &a), ..a };
        (a, b)
    }

    fn boxes(r: &Run, name: u8) -> Vec<Part> {
        r.build().into_iter().filter(|p| p.role == name).map(|p| p.part).collect()
    }

    /// Do two straight parts go into each other?
    fn into(a: &Part, b: &Part) -> bool {
        let ((al, ah), (bl, bh)) = (a.aabb(), b.aabb());
        (ah.min(bh) - al.max(bl)).min_element() > 0.01
    }

    #[test]
    fn two_runs_share_one_pillar() {
        for style in [WallStyle::Stone, WallStyle::Fence] {
            let (a, b) = joined(run(style, &[(0.0, 0.0), (12.0, 0.0)]), run(style, &[(12.0, 0.0), (12.0, 12.0)]));
            let at_corner = |r: &Run| boxes(r, 1).iter().filter(|p| (p.pos.x - 12.0).abs() < 0.01 && p.pos.z.abs() < 0.01).count();
            assert_eq!((at_corner(&a), at_corner(&b)), (1, 0), "{style:?}");
            for p in a.build() {
                for q in b.build() {
                    assert!(!into(&p.part, &q.part), "{style:?}: {} and {}", p.name, q.name);
                }
            }
        }
    }

    #[test]
    fn an_end_in_the_middle_of_a_wall_stops_at_its_side() {
        for host in [WallStyle::Stone, WallStyle::Plain, WallStyle::Battlement] {
            for style in WallStyle::ALL {
                let (a, b) = joined(run(host, &[(0.0, 0.0), (30.0, 0.0)]), run(style, &[(14.0, 0.0), (14.0, 12.0)]));
                assert!(a.joints.is_empty());
                let side = a.t * 0.5;
                let near = b.build().iter().map(|p| p.part.aabb().0.z).fold(f32::MAX, f32::min);
                assert!((near - side).abs() < 1e-3, "{style:?} on {host:?}: {near} {side}");
            }
        }
    }

    #[test]
    fn plain_walls_of_two_runs_close_their_corner() {
        let (a, b) = joined(run(WallStyle::Plain, &[(0.0, 0.0), (12.0, 0.0)]), run(WallStyle::Plain, &[(12.0, 0.0), (12.0, 12.0)]));
        let (p, q) = (&boxes(&a, 0)[0], &boxes(&b, 0)[0]);
        assert!(!into(p, q));
        let (lo, hi) = (p.aabb().0.min(q.aabb().0), p.aabb().1.max(q.aabb().1));
        assert!((lo - Vec3::new(0.0, 0.0, -0.5)).length() < 1e-3 && (hi - Vec3::new(12.5, 12.0, 12.0)).length() < 1e-3, "{lo} {hi}");
        // Three at the same point: the third one stops at the side of the other two.
        let mut j = Joins::default();
        j.put(RunAt { id: 1, at: at(0.0, 0.0), run: run(WallStyle::Plain, &[(0.0, 0.0), (12.0, 0.0), (24.0, 0.0)]) });
        let c = run(WallStyle::Plain, &[(12.0, 0.0), (12.0, 9.0)]);
        let c = Run { joints: j.joints(3, &at(0.0, 0.0), &c), ..c };
        assert!((boxes(&c, 0)[0].aabb().0.z - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_fence_ends_at_the_wall_without_a_post_in_it() {
        let (a, b) = joined(run(WallStyle::Plain, &[(0.0, 0.0), (12.0, 0.0)]), run(WallStyle::Fence, &[(12.0, 0.0), (12.0, 12.0)]));
        assert_eq!(b.pillar(0), None);
        assert!(b.pillar(1).is_some());
        assert!(a.build().iter().all(|p| b.build().iter().all(|q| !into(&p.part, &q.part))));
    }
}
