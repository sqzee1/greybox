//! Materials on the screen: the section in the properties and the window
//! where the user makes their own.

use crate::app::{App, Ask};
use crate::audio::Sfx;
use crate::icons::Icon;
use crate::materials::{self, Guess, Library, Origin, Slot, Src, Surface};
use crate::panels::{self, accent_btn, field_label, mini_btn, section, semi};
use crate::scene::*;
use crate::theme::Theme;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

/// The materials window.
#[derive(Default)]
pub struct MatDlg {
    pub sel: Option<u32>,
    search: String,
    /// Changes not written to the library yet.
    dirty: bool,
    /// Delete was clicked once.
    sure: Option<u32>,
}

/// Materials of Roblox a custom one can stand on (`Enum.Material`).
const RBX: [(u32, &str); 42] = [
    (256, "Plastic"),
    (272, "SmoothPlastic"),
    (288, "Neon"),
    (512, "Wood"),
    (528, "WoodPlanks"),
    (784, "Marble"),
    (788, "Basalt"),
    (800, "Slate"),
    (804, "CrackedLava"),
    (816, "Concrete"),
    (820, "Limestone"),
    (832, "Granite"),
    (836, "Pavement"),
    (848, "Brick"),
    (864, "Pebble"),
    (880, "Cobblestone"),
    (896, "Rock"),
    (912, "Sandstone"),
    (1040, "CorrodedMetal"),
    (1056, "DiamondPlate"),
    (1072, "Foil"),
    (1088, "Metal"),
    (1280, "Grass"),
    (1284, "LeafyGrass"),
    (1296, "Sand"),
    (1312, "Fabric"),
    (1328, "Snow"),
    (1344, "Mud"),
    (1360, "Ground"),
    (1376, "Asphalt"),
    (1392, "Salt"),
    (1536, "Ice"),
    (1552, "Glacier"),
    (1568, "Glass"),
    (2304, "Cardboard"),
    (2305, "Carpet"),
    (2306, "CeramicTiles"),
    (2307, "ClayRoofTiles"),
    (2308, "RoofShingles"),
    (2309, "Leather"),
    (2310, "Plaster"),
    (2311, "Rubber"),
];

pub fn rbx_name(id: u32) -> &'static str {
    RBX.iter().find(|r| r.0 == id).map_or("Plastic", |r| r.1)
}

/// Paints the ball of a material (or the plain grid) in a square.
fn paint_ball(ui: &egui::Ui, t: &Theme, lib: &mut Library, slot: Option<u32>, color: Option<[u8; 3]>, r: Rect) {
    let p = ui.painter();
    let Some(slot) = slot else {
        // No material: the grid of the blockout.
        let r = r.shrink(r.width() * 0.10);
        let c = color.map_or(Color32::from_gray(163), panels::rgb);
        p.rect_filled(r, r.width() * 0.16, c);
        let line = Stroke::new(1.0_f32, Color32::from_black_alpha(60));
        for i in 1..4 {
            let k = i as f32 / 4.0;
            p.line_segment([pos2(r.left() + r.width() * k, r.top()), pos2(r.left() + r.width() * k, r.bottom())], line);
            p.line_segment([pos2(r.left(), r.top() + r.height() * k), pos2(r.right(), r.top() + r.height() * k)], line);
        }
        return;
    };
    let px = (r.width() * ui.ctx().pixels_per_point()).round().max(8.0) as u32;
    match lib.ball(slot, color, px) {
        Some(tex) => {
            p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.circle_filled(r.center(), r.width() * 0.46, t.widget);
        }
    }
}

/// One material in a grid.
#[allow(clippy::too_many_arguments)]
fn tile(ui: &mut egui::Ui, t: &Theme, lib: &mut Library, slot: Option<u32>, size: f32, name: Option<&str>, on: bool) -> egui::Response {
    let h = if name.is_some() { size + 20.0 } else { size };
    let (rect, resp) = ui.allocate_exact_size(vec2(size, h), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let bg = if on {
        crate::theme::mix(t.panel, t.accent, 0.22)
    } else if resp.hovered() {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8.0, bg);
    let grow = ui.ctx().animate_bool_with_time(resp.id.with("grow"), resp.hovered(), 0.10);
    let side = size * (0.86 + 0.08 * grow);
    // The images are drawn once, at the size of the ball under the mouse.
    let r = Rect::from_center_size(pos2(rect.center().x, rect.top() + size * 0.5), vec2(side, side));
    let full = size * 0.94;
    if let Some(s) = slot {
        let px = (full * ui.ctx().pixels_per_point()).round() as u32;
        match lib.ball(s, None, px) {
            Some(tex) => {
                ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                ui.painter().circle_filled(r.center(), side * 0.46, t.widget);
            }
        }
    } else {
        paint_ball(ui, t, lib, None, None, r);
    }
    if on {
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.5_f32, t.accent), StrokeKind::Inside);
    }
    if let Some(n) = name {
        let g = ui.painter().layout(n.to_string(), FontId::proportional(11.0), if on { t.text } else { t.text_dim }, f32::INFINITY);
        let g = if g.size().x > size - 6.0 {
            let mut job = egui::text::LayoutJob::simple_singleline(n.to_string(), FontId::proportional(11.0), if on { t.text } else { t.text_dim });
            job.wrap = egui::text::TextWrapping::truncate_at_width(size - 6.0);
            ui.painter().layout_job(job)
        } else {
            g
        };
        ui.painter().galley(pos2(rect.center().x - g.size().x * 0.5, rect.top() + size), g, t.text);
    }
    resp
}

/// Small balls to pick from, with the plain grid first. `Some(None)`: no material.
pub fn pick_grid(ui: &mut egui::Ui, t: &Theme, lib: &mut Library, current: Option<&str>, size: f32, height: f32) -> Option<Option<String>> {
    let mut out = None;
    let list: Vec<Option<u32>> = std::iter::once(None).chain(lib.shown().into_iter().map(Some)).collect();
    egui::ScrollArea::vertical().id_salt("mat_pick").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        let cols = (((ui.available_width() - 10.0 + 3.0) / (size + 3.0)).floor() as usize).max(1);
        for row in list.chunks(cols) {
            ui.horizontal(|ui| {
                for s in row {
                    let id = s.and_then(|s| lib.entry(s)).map(|e| e.mat.id.clone());
                    let name = s.and_then(|s| lib.entry(s)).map_or(tr!("No material (blockout grid)", "Sem material (grade do blockout)").to_string(), |e| e.label().to_string());
                    if tile(ui, t, lib, *s, size, None, id.as_deref() == current).on_hover_text(name).clicked() {
                        out = Some(id);
                    }
                }
            });
        }
    });
    out
}

/// A material as it is, on a part.
fn surface(id: &str) -> Surface {
    Surface { id: id.into(), scale: 1.0, turn: 0.0, tint: false }
}

/// Button of the options bar: the material. Returns the one picked, and
/// `Some(slot)` when the window of materials was asked for.
#[allow(clippy::type_complexity)]
pub fn piece_material(ui: &mut egui::Ui, t: &Theme, lib: &mut Library, current: Option<&str>, coat: &crate::paint::Coat) -> (Option<Option<String>>, Option<Option<u32>>) {
    field_label(ui, egui::RichText::new("Material").size(12.0), None, t.text_dim);
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let slot = current.and_then(|m| lib.slot(m));
    paint_ball(ui, t, lib, slot, (!coat.bare).then_some(coat.color), r);
    if resp.hovered() {
        ui.painter().rect_stroke(r, 6.0, Stroke::new(1.0_f32, t.text_dim), StrokeKind::Outside);
    }
    let id = ui.make_persistent_id("piece_material");
    let resp = resp.on_hover_text(tr!("Material", "Material"));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let (mut picked, mut window) = (None, None);
    egui::popup::popup_above_or_below_widget(ui, id, &resp, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_min_width(300.0);
        picked = pick_grid(ui, t, lib, current, 44.0, 260.0);
        ui.add_space(2.0);
        if ui.button(tr!("Materials…", "Materiais…")).clicked() {
            window = Some(slot);
        }
    });
    if picked.is_some() || window.is_some() {
        ui.memory_mut(|m| m.close_popup());
    }
    (picked, window)
}

impl MatDlg {
    pub fn at(sel: Option<u32>) -> MatDlg {
        MatDlg { sel, ..Default::default() }
    }
}

impl App {
    /// Changes the material of some parts, all in one undo step.
    fn set_material(&mut self, parts: &[Id], f: impl Fn(&Part) -> Option<Rc<Surface>>) {
        for id in parts {
            if let Some(p) = self.scene.part_mut(*id).filter(|p| !p.negative) {
                p.mat = f(p);
            }
        }
        self.touch();
    }

    /// Gives a material to what is selected. Its size and turn stay.
    pub fn apply_material(&mut self, id: Option<String>) {
        let parts = self.selected_parts();
        if parts.is_empty() {
            return;
        }
        self.push_undo();
        let new = id.map(|id| surface(&id));
        // The ones that had a color over the material keep it over the new one.
        let tinted: std::collections::HashSet<Id> = parts.iter().copied().filter(|id| self.scene.part(*id).is_some_and(|p| self.tinted(p.mat.as_deref()))).collect();
        for id in parts {
            let Some(p) = self.scene.part_mut(id).filter(|p| !p.negative) else { continue };
            let old = p.mat.as_deref();
            p.mat = new.clone().map(|new| Rc::new(Surface { scale: old.map_or(1.0, |m| m.scale), turn: old.map_or(0.0, |m| m.turn), tint: tinted.contains(&id), ..new }));
        }
        self.touch();
        self.sound(Sfx::Paint, 1.0);
    }

    /// MATERIAL, in the properties.
    pub fn material_section(&mut self, ui: &mut egui::Ui, t: &Theme, parts: &[Id]) {
        let quick = self.fold(ui, t, "material", "MATERIAL", false);
        let Some(first) = parts.iter().find_map(|id| self.scene.part(*id).filter(|p| !p.negative)).cloned() else {
            ui.label(egui::RichText::new(tr!("A cut has no material.", "Um recorte não tem material.")).size(12.0).color(t.text_dim));
            return;
        };
        let mixed = parts.iter().filter_map(|id| self.scene.part(*id)).filter(|p| !p.negative).any(|p| p.mat.as_ref().map(|m| &m.id) != first.mat.as_ref().map(|m| &m.id));
        let slot = first.mat.as_ref().and_then(|m| self.mats.slot(&m.id));
        let entry = slot.and_then(|s| self.mats.entry(s));
        let lost = first.mat.is_some() && slot.is_none();
        let name = if mixed {
            tr!("Several", "Vários").to_string()
        } else if lost {
            tr!("Material not found", "Material não encontrado").to_string()
        } else {
            entry.map_or(tr!("No material", "Sem material").to_string(), |e| e.label().to_string())
        };
        let failed = entry.is_some_and(|e| e.failed());
        let mut open = false;
        ui.horizontal(|ui| {
            let (r, resp) = ui.allocate_exact_size(vec2(58.0, 58.0), Sense::click());
            let bare = self.coat_of(&first).bare;
            paint_ball(ui, t, &mut self.mats, slot, (!bare).then_some(first.color), r);
            open |= resp.on_hover_text(tr!("Open the materials", "Abrir os materiais")).clicked();
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.add_space(4.0);
                ui.label(semi(name, 13.0).color(t.text));
                if failed {
                    ui.label(egui::RichText::new(tr!("Its images could not be read.", "Não deu para ler as imagens dele.")).size(11.0).color(t.text_dim));
                }
                if ui.button(tr!("Materials…", "Materiais…")).on_hover_text(tr!("See them all, or make your own out of images", "Ver todos, ou criar os seus com imagens")).clicked() {
                    open = true;
                }
            });
        });
        if open {
            self.mat_dlg = Some(MatDlg { sel: slot, ..Default::default() });
        }
        // The balls to pick from quickly are there for who opens them.
        if !quick {
            return;
        }
        ui.add_space(4.0);
        let current = first.mat.as_ref().map(|m| m.id.clone());
        if let Some(id) = pick_grid(ui, t, &mut self.mats, current.as_deref().filter(|_| !mixed), 38.0, 128.0) {
            self.apply_material(id);
            return;
        }
        let Some(m) = first.mat.as_deref() else { return };
        ui.add_space(4.0);
        let mut new = m.clone();
        ui.horizontal(|ui| {
            field_label(ui, egui::RichText::new(tr!("Size", "Tamanho")).size(12.5), None, t.text_dim);
            let r = ui.add_sized([58.0, 22.0], egui::DragValue::new(&mut new.scale).range(0.05..=50.0).speed(0.01).max_decimals(2).suffix("×"));
            r.on_hover_text(tr!("Size of the pattern", "Tamanho do desenho"));
            field_label(ui, egui::RichText::new(tr!("Turn", "Giro")).size(12.5), None, t.text_dim);
            let r = ui.add_sized([58.0, 22.0], egui::DragValue::new(&mut new.turn).range(-360.0..=360.0).speed(1.0).max_decimals(1).suffix("°"));
            r.on_hover_text(tr!("Turns the pattern on the part", "Gira o desenho na peça"));
        });
        if new != *m {
            self.begin_prop_edit();
            let (scale, turn) = (new.scale != m.scale, new.turn != m.turn);
            // Only what changed goes to the other parts.
            self.set_material(parts, |p| {
                let mut s = p.mat.as_deref()?.clone();
                if scale {
                    s.scale = new.scale;
                }
                if turn {
                    s.turn = new.turn;
                }
                Some(Rc::new(s))
            });
        }
    }

    // ---- images from outside ------------------------------------------------

    /// Makes materials out of image files: the ones of the same material are
    /// put together by their names. Returns what was made.
    pub fn import_images(&mut self, files: Vec<PathBuf>, now: f64) -> Vec<u32> {
        let mut groups: BTreeMap<String, Vec<(Option<Guess>, PathBuf)>> = BTreeMap::new();
        for f in files {
            let stem = f.file_stem().map_or(String::new(), |s| s.to_string_lossy().to_string());
            let (g, rest) = materials::guess(&stem);
            groups.entry(rest).or_default().push((g, f));
        }
        let mut made = Vec::new();
        for (rest, list) in groups {
            let folder = || list[0].1.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string());
            let name = if rest.is_empty() { folder().unwrap_or_else(|| "Material".into()) } else { rest.clone() };
            let name: String = name.chars().next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + &name[c.len_utf8()..]);
            let gl = list.iter().any(|(g, _)| *g == Some(Guess::One(Slot::Normal)));
            let has = |s: Slot| list.iter().any(|(g, _)| *g == Some(Guess::One(s)));
            let mut color = has(Slot::Color);
            let mut images = Vec::new();
            for (g, f) in &list {
                let g = match g {
                    // The same map both ways: one is enough.
                    Some(Guess::NormalDx) if gl => continue,
                    Some(g) => *g,
                    // An image with no kind in its name is the color, once.
                    None if !color => {
                        color = true;
                        Guess::One(Slot::Color)
                    }
                    None => continue,
                };
                let ext = f.extension().map_or("png".into(), |e| e.to_string_lossy().to_lowercase());
                images.push((g, Src::File(f.clone()), ext));
            }
            match self.mats.make(&name, images) {
                Ok(s) => made.push(s),
                Err(e) => self.say(trf!("Could not make the material: {e}", "Não deu para criar o material: {e}"), true, now),
            }
        }
        if let Some(s) = made.last() {
            self.mat_dlg = Some(MatDlg { sel: Some(*s), ..Default::default() });
            let n = made.len();
            self.say(
                if n == 1 { trf!("Material created: {}", "Material criado: {}", self.mats.list[*s as usize].label()) } else { trf!("{n} materials created", "{n} materiais criados") },
                false,
                now,
            );
        }
        made
    }

    /// Puts an image chosen by the user in one place of a material.
    pub fn put_map(&mut self, slot: u32, what: Slot, file: PathBuf, now: f64) {
        let stem = file.file_stem().map_or(String::new(), |s| s.to_string_lossy().to_string());
        // The name may tell more: gloss, a DirectX normal or three maps in one.
        let g = match (materials::guess(&stem).0, what) {
            (Some(Guess::Gloss), Slot::Rough) => Guess::Gloss,
            (Some(Guess::NormalDx), Slot::Normal) => Guess::NormalDx,
            (Some(Guess::Packed(o)), Slot::Rough | Slot::Metal | Slot::Occlusion) => Guess::Packed(o),
            _ => Guess::One(what),
        };
        let ext = file.extension().map_or("png".into(), |e| e.to_string_lossy().to_lowercase());
        let r = materials::decode(&Src::File(file.clone())).map(|_| ()).and_then(|_| self.mats.put(slot, g, Src::File(file), &ext));
        match r {
            Ok(()) => self.after_material(slot, true),
            Err(e) => self.say(trf!("Could not read the image: {e}", "Não deu para ler a imagem: {e}"), true, now),
        }
    }

    fn after_material(&mut self, slot: u32, now: bool) {
        self.dirty = true;
        if self.mats.list[slot as usize].origin == Origin::Project {
            self.modified = true;
        } else if let Some(d) = &mut self.mat_dlg {
            d.dirty = true;
        } else if now {
            let _ = self.mats.keep(slot);
        }
    }

    // ---- the window ----------------------------------------------------------

    pub fn materials_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.mat_dlg.take() else { return };
        let t = self.theme();
        let now = self.now;
        let screen = ctx.screen_rect();
        let mut open = true;
        let mut picked = None;
        let has_sel = self.selected_parts().iter().any(|id| self.scene.part(*id).is_some_and(|p| !p.negative));
        if d.sel.is_some_and(|s| self.mats.entry(s).is_none()) {
            d.sel = None;
        }
        let size = vec2(800.0f32.min(screen.width() - 48.0), 560.0f32.min(screen.height() - 90.0));
        egui::Window::new(tr!("Materials", "Materiais"))
            .id(egui::Id::new("materials"))
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen.center())
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(size.x);
                ui.set_height(size.y);
                const RIGHT: f32 = 290.0;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(size.x - RIGHT - 18.0);
                        ui.set_height(size.y);
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut d.search).hint_text(tr!("Search…", "Buscar…")).desired_width(130.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if accent_btn(ui, t, Some(Icon::Plus), tr!("New from images", "Novo com imagens"))
                                    .on_hover_text(tr!(
                                        "Pick all the images of a material at once: the color, normal, roughness and other maps are told apart by their names. You can also drop the files on the window.",
                                        "Escolha de uma vez todas as imagens de um material: cor, normal, rugosidade e os outros mapas são reconhecidos pelo nome. Também dá para soltar os arquivos na janela.",
                                    ))
                                    .clicked()
                                {
                                    self.ask(ctx, Ask::Images);
                                }
                                if ui.button(tr!("Folder…", "Pasta…")).on_hover_text(tr!("Makes materials out of all the images in a folder", "Cria materiais com todas as imagens de uma pasta")).clicked() {
                                    self.ask(ctx, Ask::ImageFolder);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        let needle = d.search.trim().to_lowercase();
                        let list: Vec<u32> = self.mats.shown().into_iter().filter(|s| self.mats.entry(*s).is_some_and(|e| needle.is_empty() || e.label().to_lowercase().contains(&needle))).collect();
                        egui::ScrollArea::vertical().id_salt("mat_list").auto_shrink([false, false]).show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                            const W: f32 = 88.0;
                            let cols = (((ui.available_width() - 10.0 + 6.0) / (W + 6.0)).floor() as usize).max(1);
                            let groups = [
                                (tr!("In this project", "Deste projeto"), Origin::Project),
                                (tr!("My materials", "Meus materiais"), Origin::Saved),
                                (tr!("From Greybox", "Do Greybox"), Origin::Stock(0)),
                            ];
                            for (title, kind) in groups {
                                let mine: Vec<u32> = list.iter().copied().filter(|s| std::mem::discriminant(&self.mats.list[*s as usize].origin) == std::mem::discriminant(&kind)).collect();
                                if mine.is_empty() {
                                    if kind == Origin::Saved && needle.is_empty() {
                                        section(ui, t, &title.to_uppercase());
                                        ui.label(
                                            egui::RichText::new(tr!("None yet. Drop the images of a texture here to make one.", "Nenhum ainda. Solte aqui as imagens de uma textura para criar um."))
                                                .size(12.0)
                                                .color(t.text_dim),
                                        );
                                    }
                                    continue;
                                }
                                section(ui, t, &title.to_uppercase());
                                for row in mine.chunks(cols) {
                                    ui.horizontal(|ui| {
                                        for &s in row {
                                            let name = self.mats.list[s as usize].label().to_string();
                                            let r = tile(ui, t, &mut self.mats, Some(s), W, Some(&name), d.sel == Some(s)).on_hover_text(name);
                                            if r.clicked() {
                                                picked = Some(s);
                                            }
                                            if r.double_clicked() && has_sel {
                                                let id = self.mats.list[s as usize].mat.id.clone();
                                                self.apply_material(Some(id));
                                            }
                                        }
                                    });
                                }
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.set_width(RIGHT);
                        ui.set_height(size.y);
                        match d.sel {
                            Some(s) => egui::ScrollArea::vertical().id_salt("mat_edit").auto_shrink([false, false]).show(ui, |ui| panels::scroll_body(ui, |ui| self.material_editor(ui, t, s, &mut d, has_sel))).inner,
                            None => {
                                ui.add_space(size.y * 0.4);
                                ui.vertical_centered(|ui| {
                                    ui.label(egui::RichText::new(tr!("Pick a material to see it up close.", "Escolha um material para ver de perto.")).color(t.text_dim));
                                });
                            }
                        }
                    });
                });
            });
        if let Some(s) = picked {
            if d.sel != Some(s) {
                self.keep_material(&mut d, now);
                d.sel = Some(s);
                d.sure = None;
                self.sound(Sfx::Tool, 1.0);
            }
        }
        // Written once the mouse and the keyboard let go of it.
        if !ctx.is_using_pointer() && !ctx.wants_keyboard_input() || !open {
            self.keep_material(&mut d, now);
        }
        if open && self.mat_dlg.is_none() {
            self.mat_dlg = Some(d);
        }
    }

    fn keep_material(&mut self, d: &mut MatDlg, now: f64) {
        if !std::mem::take(&mut d.dirty) {
            return;
        }
        if let Some(Err(e)) = d.sel.filter(|s| self.mats.list[*s as usize].origin == Origin::Saved).map(|s| self.mats.keep(s)) {
            self.say(trf!("Could not save the material: {e}", "Não deu para salvar o material: {e}"), true, now);
        }
    }

    /// The right side of the window: the big ball, the images and the numbers.
    fn material_editor(&mut self, ui: &mut egui::Ui, t: &Theme, slot: u32, d: &mut MatDlg, has_sel: bool) {
        let now = self.now;
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 196.0), Sense::hover());
        ui.painter().rect_filled(r, 10.0, t.field);
        paint_ball(ui, t, &mut self.mats, Some(slot), None, Rect::from_center_size(r.center(), vec2(180.0, 180.0)));
        ui.add_space(6.0);
        let e = &self.mats.list[slot as usize];
        let (origin, id, label) = (e.origin, e.mat.id.clone(), e.label().to_string());
        let stock = e.stock().is_some();
        let failed = e.failed();
        let mut mat = e.mat.clone();
        if stock {
            ui.label(semi(label, 16.0).color(t.text));
        } else {
            ui.add(egui::TextEdit::singleline(&mut mat.name).desired_width(f32::INFINITY).font(FontId::new(14.0, crate::theme::semibold())));
        }
        if failed {
            ui.label(egui::RichText::new(tr!("Its images could not be read.", "Não deu para ler as imagens dele.")).size(12.0).color(t.text_dim));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has_sel, |ui| {
                if accent_btn(ui, t, None, tr!("Use on the selection", "Aplicar à seleção"))
                    .on_hover_text(tr!("Or double-click it in the list", "Ou dois cliques nele na lista"))
                    .on_disabled_hover_text(tr!("Select parts in the scene first", "Selecione peças na cena primeiro"))
                    .clicked()
                {
                    self.apply_material(Some(id.clone()));
                }
            });
            let mut fresh = self.params.mat.as_ref().is_some_and(|m| m.id == id);
            if ui.checkbox(&mut fresh, tr!("New pieces", "Peças novas")).on_hover_text(tr!("What you build from now on is made of it", "O que você construir daqui em diante já sai com ele")).changed() {
                self.params.mat = fresh.then(|| surface(&id));
            }
        });

        if stock {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(tr!(
                    "This one comes with the app. Make a copy to change its images and numbers.",
                    "Este já vem com o app. Faça uma cópia para mexer nas imagens e nos números dele.",
                ))
                .size(12.0)
                .color(t.text_dim),
            );
            ui.add_space(4.0);
            ui.label(egui::RichText::new(trf!("Closest in Roblox: {}", "Mais parecido no Roblox: {}", rbx_name(mat.rbx))).size(12.0).color(t.text_dim));
        } else {
            section(ui, t, tr!("IMAGES", "IMAGENS"));
            for s in Slot::ALL {
                let e = &self.mats.list[slot as usize];
                let has = e.src.contains_key(&s);
                let file = e.mat.maps.get(&s).cloned().unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                    ui.painter().rect_filled(r, 6.0, t.field);
                    if let Some(tex) = if has { self.mats.thumb(slot, s) } else { None } {
                        egui::Image::new((tex.id(), r.size())).corner_radius(6.0).paint_at(ui, r);
                    } else {
                        crate::icons::paint(ui.painter(), r.shrink(11.0), Icon::Plus, t.text_dim);
                    }
                    ui.painter().rect_stroke(r, 6.0, Stroke::new(1.0_f32, if resp.hovered() { t.accent } else { t.border }), StrokeKind::Inside);
                    if resp.on_hover_text(s.tip()).clicked() {
                        self.ask(ui.ctx(), Ask::Map(slot, s));
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add_space(1.0);
                        ui.label(egui::RichText::new(s.label()).size(12.5).color(t.text));
                        let what = if has { file } else { tr!("none", "nenhuma").to_string() };
                        ui.label(egui::RichText::new(what).size(11.0).color(t.text_dim));
                    });
                    if has {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if mini_btn(ui, t, Icon::Close, tr!("Take this image out", "Tirar esta imagem")) {
                                self.mats.drop_map(slot, s);
                                mat = self.mats.list[slot as usize].mat.clone();
                                self.dirty = true;
                                d.dirty = true;
                            }
                        });
                    }
                });
            }
            section(ui, t, tr!("SETTINGS", "AJUSTES"));
            let has = |m: &materials::Library, s: Slot| m.list[slot as usize].src.contains_key(&s);
            ui.spacing_mut().slider_width = (w - 176.0).max(60.0);
            let line = |ui: &mut egui::Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, tip: &str| {
                ui.horizontal(|ui| {
                    field_label(ui, egui::RichText::new(name).size(12.5), Some(92.0), t.text_dim);
                    ui.add(egui::Slider::new(v, range).max_decimals(2)).on_hover_text(tip);
                });
            };
            ui.horizontal(|ui| {
                field_label(ui, egui::RichText::new(tr!("Tile", "Ladrilho")).size(12.5), Some(92.0), t.text_dim);
                ui.add_sized([88.0, 22.0], egui::DragValue::new(&mut mat.tile).range(0.05..=500.0).speed(0.05).max_decimals(2).suffix(" studs"))
                    .on_hover_text(tr!("How many studs the image covers", "Quantos studs a imagem cobre"));
            });
            ui.horizontal(|ui| {
                field_label(ui, egui::RichText::new(tr!("Color", "Cor")).size(12.5), Some(92.0), t.text_dim);
                ui.color_edit_button_srgb(&mut mat.color).on_hover_text(tr!("Multiplies the image. White: as it is.", "Multiplica a imagem. Branco: como ela é."));
            });
            line(ui, tr!("Roughness", "Rugosidade"), &mut mat.rough, 0.0..=if has(&self.mats, Slot::Rough) { 2.0 } else { 1.0 }, tr!("0 is a mirror, 1 is dull", "0 é espelho, 1 é fosco"));
            line(ui, tr!("Metallic", "Metálico"), &mut mat.metal, 0.0..=1.0, tr!("1: it is metal", "1: é metal"));
            if has(&self.mats, Slot::Normal) || has(&self.mats, Slot::Height) {
                line(ui, tr!("Relief", "Relevo"), &mut mat.relief, 0.0..=3.0, tr!("Strength of the normal map", "Força do mapa de normais"));
            }
            if has(&self.mats, Slot::Glow) {
                line(ui, tr!("Emission", "Emissão"), &mut mat.glow, 0.0..=4.0, tr!("How much it lights up", "O quanto ele acende"));
            }
            line(ui, tr!("Opacity", "Opacidade"), &mut mat.alpha, 0.05..=1.0, tr!("Below 1 it can be seen through", "Abaixo de 1 dá para ver através"));
            if has(&self.mats, Slot::Normal) {
                ui.checkbox(&mut mat.flip, tr!("DirectX normal map", "Mapa de normais DirectX")).on_hover_text(tr!("Turn on when the relief looks inside out", "Ligue quando o relevo parecer ao contrário"));
            }
            if has(&self.mats, Slot::Rough) {
                ui.checkbox(&mut mat.gloss, tr!("The roughness image is gloss", "A imagem de rugosidade é de brilho")).on_hover_text(tr!("White shines, instead of black", "Branco brilha, em vez de preto"));
            }
            ui.horizontal(|ui| {
                field_label(ui, egui::RichText::new("Roblox").size(12.5), Some(92.0), t.text_dim);
                egui::ComboBox::from_id_salt("mat_rbx").width(130.0).selected_text(rbx_name(mat.rbx)).show_ui(ui, |ui| {
                    for (id, name) in RBX {
                        ui.selectable_value(&mut mat.rbx, id, name);
                    }
                })
                .response
                .on_hover_text(tr!("Its material in an .rbxm exported with the Roblox materials turned on", "O material dele num .rbxm exportado com os materiais do Roblox ligados"));
            });
            let e = &mut self.mats.list[slot as usize];
            if e.mat != mat {
                let images = e.mat.flip != mat.flip || e.mat.gloss != mat.gloss;
                e.mat = mat;
                self.mats.changed(slot, images);
                self.dirty = true;
                if origin == Origin::Project {
                    self.modified = true;
                }
                d.dirty = true;
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if origin == Origin::Project && ui.button(tr!("Save to my materials", "Salvar nos meus materiais")).on_hover_text(tr!("Then other projects can use it", "Aí outros projetos podem usar")).clicked() {
                match self.mats.keep(slot) {
                    Ok(()) => self.say(tr!("Material saved", "Material salvo"), false, now),
                    Err(e) => self.say(trf!("Could not save the material: {e}", "Não deu para salvar o material: {e}"), true, now),
                }
            }
            if ui.button(if stock { tr!("Make a copy to edit", "Criar cópia para editar") } else { tr!("Copy", "Copiar") }).clicked() {
                match self.mats.copy(slot) {
                    Ok(s) => {
                        self.keep_material(d, now);
                        d.sel = Some(s);
                    }
                    Err(e) => self.say(trf!("Could not copy the material: {e}", "Não deu para copiar o material: {e}"), true, now),
                }
            }
            if !stock {
                let sure = d.sure == Some(slot);
                if ui.button(if sure { tr!("Really delete?", "Excluir mesmo?") } else { tr!("Delete", "Excluir") }).clicked() {
                    if sure {
                        d.dirty = false;
                        match self.mats.remove(slot) {
                            Ok(()) => d.sel = None,
                            Err(e) => self.say(trf!("Could not delete the material: {e}", "Não deu para excluir o material: {e}"), true, now),
                        }
                        self.dirty = true;
                    }
                    d.sure = if sure { None } else { Some(slot) };
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers are the ones of `Enum.Material`.
    #[test]
    fn roblox_ids_exist() {
        let db = rbx_reflection_database::get();
        let items = &db.enums.get("Material").expect("enum").items;
        for (id, name) in RBX {
            assert_eq!(items.get(name).copied(), Some(id), "{name}");
        }
        for s in crate::matgen::STOCK {
            assert!(RBX.iter().any(|r| r.0 == s.rbx), "{} has no Roblox material", s.id);
        }
    }
}
