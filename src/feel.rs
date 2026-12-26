//! What the app answers to each thing the user does: which sound to play and
//! which small animation to run. Most of it comes from comparing one frame
//! with the one before, so the editing code does not have to know about it.

use crate::app::{Act, App, Tool};
use crate::audio::{place_pitch, Sfx};
use crate::scene::*;
use crate::viewport::Handling;
use glam::Vec3;

#[derive(Default)]
pub struct Feel {
    sel: Vec<Id>,
    tool: Option<Tool>,
    handling: Handling,
    /// Where what is being handled was, and its size.
    mark: Option<(Vec3, Vec3)>,
    windows: usize,
    /// Color of the first selected part.
    color: Option<(Id, [u8; 3])>,
    /// Something already sounded this frame.
    said: bool,
    /// Take the next frame as it comes, without answering to it.
    skip: bool,
}

impl Feel {
    pub fn settle(&mut self) {
        self.skip = true;
    }
}

impl App {
    pub fn sound(&mut self, s: Sfx, pitch: f32) {
        self.feel.said = true;
        self.audio.play_at(s, pitch);
    }

    fn parts_of(scene: &Scene, ids: &[Id]) -> Vec<(Id, Part)> {
        ids.iter().filter_map(|id| scene.part(*id).map(|p| (*id, p.clone()))).collect()
    }

    /// Largest side of these parts together.
    fn largest(parts: &[(Id, Part)]) -> f32 {
        parts.iter().map(|(_, p)| p.aabb()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).map_or(4.0, |(lo, hi)| (hi - lo).max_element())
    }

    /// A piece was drawn or stamped into the scene.
    pub fn piece_placed(&mut self, id: Id, up: Vec3, now: f64) {
        let mut ids = Vec::new();
        self.scene.parts_under(id, &mut ids);
        self.pieces_placed(&ids, up, now);
    }

    pub fn pieces_placed(&mut self, ids: &[Id], up: Vec3, now: f64) {
        let parts = Self::parts_of(&self.scene, ids);
        self.fx.placed(&parts, up, now);
        self.sound(Sfx::Place, place_pitch(Self::largest(&parts)));
    }

    /// Parts that were made again where they are.
    pub fn settle_parts(&mut self, ids: &[Id], now: f64) {
        let parts = Self::parts_of(&self.scene, &ids[..ids.len().min(400)]);
        self.fx.settled(&parts, now);
    }

    /// A door or window was cut into a part.
    pub fn opening_cut(&mut self, id: Id, neg: &Part, now: f64) {
        self.fx.cut(neg, now);
        let wall = Self::parts_of(&self.scene, &[id]);
        self.fx.settled(&wall, now);
        self.sound(Sfx::Cut, 1.0);
    }

    /// Answers to an action from what it changed in the scene.
    pub fn answer(&mut self, a: Act, before: &Scene, now: f64) {
        if self.toast.as_ref().map_or(false, |(_, at, error)| *error && *at == now) {
            self.sound(Sfx::Error, 1.0);
            return;
        }
        match a {
            Act::EditMesh => return self.sound(Sfx::Extrude, 1.0),
            Act::Theme(_) | Act::Shade(_) | Act::Weather(_) | Act::Save => return self.sound(Sfx::Confirm, 1.0),
            Act::New | Act::Open | Act::Demo | Act::Flip(_) => return,
            // Those say and show what they did themselves.
            Act::Do(_) => return,
            _ if self.scene.same_as(before) => return,
            _ => {}
        }
        let (came, went, mut changed) = self.scene.diff(before);
        let gone: Vec<Part> = went.iter().filter_map(|id| before.part(*id).cloned()).collect();
        // With this many at once there is nothing to follow, only a delay.
        changed.truncate(400);
        let came = Self::parts_of(&self.scene, &came);
        let changed = Self::parts_of(&self.scene, &changed);
        match a {
            Act::Undo | Act::Redo => {
                self.fx.removed(gone, now);
                self.fx.popped(&came, now);
                // What only moved goes back the way it came; the rest settles.
                let ids: Vec<Id> = changed.iter().map(|c| c.0).collect();
                self.glide_from(before, &ids);
                let still: Vec<(Id, Part)> = changed.into_iter().filter(|(id, p)| before.part(*id).map_or(true, |b| (b.pos, b.rot, b.size) == (p.pos, p.rot, p.size))).collect();
                self.fx.settled(&still, now);
                self.sound(if a == Act::Undo { Sfx::Undo } else { Sfx::Redo }, 1.0);
            }
            Act::Delete | Act::Cut => {
                self.fx.removed(gone, now);
                self.fx.settled(&changed, now);
                self.sound(Sfx::Remove, 1.0);
            }
            Act::Paste | Act::Duplicate => {
                self.fx.popped(&came, now);
                self.sound(Sfx::Place, place_pitch(Self::largest(&came)));
            }
            Act::Union => {
                self.fx.settled(&came, now);
                self.sound(Sfx::Fuse, 1.0);
            }
            // The cuts themselves already showed what they did.
            Act::Subtract | Act::Negate => {}
            Act::Separate | Act::EnterModel(_) => {
                self.fx.settled(&came, now);
                self.sound(Sfx::Swap, 1.0);
            }
            Act::GroupModel | Act::GroupFolder | Act::Ungroup => {
                self.fx.settled(&changed, now);
                self.sound(Sfx::Group, 1.0);
            }
            Act::RotateY | Act::Tilt => self.sound(Sfx::Turn, 1.0),
            _ => {}
        }
    }

    /// Where the thing under the mouse is, and how large.
    fn mark(&self, h: Handling) -> Option<(Vec3, Vec3)> {
        if !self.preview.is_empty() {
            let (lo, hi) = self.preview.iter().map(Part::aabb).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
            return Some(((lo + hi) * 0.5, hi - lo));
        }
        let part = match &self.edit {
            Some(e) => self.scene.part(e.items.first()?.part)?,
            None => {
                let mut ids = Vec::new();
                self.scene.parts_under(*self.sel.first()?, &mut ids);
                self.scene.part(*ids.first()?)?
            }
        };
        Some((part.pos, if h == Handling::Turn { part.rot * Vec3::new(1.0, 2.0, 3.0) } else { part.size }))
    }

    /// Once per frame: selecting, picking tools, grabbing, dragging, letting go.
    pub fn feedback(&mut self, mouse_down: bool) {
        let said = std::mem::take(&mut self.feel.said);
        let skip = std::mem::take(&mut self.feel.skip);
        let windows = [self.settings.is_some(), self.show_help, self.export_dlg.is_some(), self.ambience.is_some(), self.library, self.confirm.is_some()];
        let windows = windows.into_iter().filter(|o| *o).count();
        let h = self.handling();
        let mark = if h == Handling::None { None } else { self.mark(h) };
        let was = std::mem::replace(&mut self.feel.handling, h);
        let old = std::mem::replace(&mut self.feel.mark, mark);
        let sel_changed = self.feel.sel != self.sel;
        let tool_changed = self.feel.tool.replace(self.tool).map_or(false, |t| t != self.tool);
        let opened = windows.cmp(&std::mem::replace(&mut self.feel.windows, windows));
        if sel_changed {
            self.feel.sel = self.sel.clone();
        }

        // Waits for the mouse, so dragging in the color picker sounds once.
        let mut painted = false;
        if !mouse_down {
            let color = self.sel.first().and_then(|id| self.scene.part(*id).map(|p| (*id, p.color)));
            let old = std::mem::replace(&mut self.feel.color, color);
            painted = matches!((old, color), (Some(a), Some(b)) if a.0 == b.0 && a.1 != b.1);
        }

        if was == Handling::Stretch && h != Handling::Stretch {
            self.audio.stretch_end();
        }
        if skip {
            return;
        }
        if h != Handling::None {
            let moved = match (&old, &mark) {
                (Some(a), Some(b)) => (a.0 - b.0).abs().max_element() > 1e-3 || (a.1 - b.1).abs().max_element() > 1e-3,
                (None, Some(_)) => h == Handling::Stretch,
                _ => false,
            };
            if was == Handling::None && h != Handling::Stretch {
                self.audio.play(Sfx::Grab);
            } else if moved {
                match h {
                    Handling::Stretch => {
                        self.audio.stretch(mark.map_or(0.0, |m| m.1.max_element()));
                        if self.cfg.move_snap_on {
                            self.audio.play(Sfx::Snap);
                        }
                    }
                    Handling::Move if self.cfg.move_snap_on => self.audio.play(Sfx::Snap),
                    Handling::Turn if self.cfg.rot_snap_on => self.audio.play(Sfx::Turn),
                    _ => {}
                }
            }
            return;
        }
        if said {
            return;
        }
        if was != Handling::None && !self.sel.is_empty() && !self.tool.is_layout() {
            self.audio.play(Sfx::Drop);
        } else if painted {
            self.audio.play(Sfx::Paint);
        } else if opened.is_gt() {
            self.audio.play(Sfx::MenuOpen);
        } else if opened.is_lt() {
            self.audio.play(Sfx::MenuClose);
        } else if tool_changed {
            self.audio.play(Sfx::Tool);
        } else if sel_changed {
            self.audio.play(if self.sel.is_empty() { Sfx::Deselect } else { Sfx::Select });
        }
    }
}
