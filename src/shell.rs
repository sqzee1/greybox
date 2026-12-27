//! The layout: the 3D view fills the window and everything else floats over
//! it. Menu and bars at the top, the explorer on the left, properties on the
//! right, the dock with the pieces at the bottom. The arrangement comes from
//! Pentagon Builder by Deimox.

use crate::app::{Act, App, Opt, Tool};
use crate::audio::Sfx;
use crate::camera::View;
use crate::icons::{self, Icon};
use crate::keys::Cmd;
use crate::scene::{Kind, Shape, MIN_SIZE};
use crate::viewport::AXIS_COLORS;
use crate::panels::{self, accent_btn, action_btn, mini_btn, rgb, section, semi, sep, toggle_btn, tool_btn, xyz_row, ISLAND_R};
use crate::presets::{self, Rand};
use crate::theme::{mix, Theme};
use crate::weather::{Shade, WEATHERS};
use glam::Vec3;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind};

/// Distance from the islands to the edge of the window, and between them.
const EDGE: f32 = 12.0;
const GAP: f32 = 8.0;
const BAR_H: f32 = 38.0;
pub const PROPS_W: f32 = 276.0;
const DOCK_BTN: f32 = 38.0;

/// Sizes measured in the last frame, which place the islands in this one.
pub struct Shell {
    left_w: f32,
    bar_w: f32,
    right_w: f32,
    /// The middle bar went down to a second row.
    second_row: bool,
    /// Where the side panels start.
    pub top: f32,
    /// The panel on the right is showing.
    pub right_open: bool,
    dock: Rect,
    options: Rect,
    /// Top of whatever is stacked over the dock.
    pub stack_top: f32,
    hint_h: f32,
    search: String,
    /// Time between frames, smoothed, for the statistics.
    frame_t: f32,
    pub album: Option<&'static str>,
}

impl Default for Shell {
    fn default() -> Shell {
        Shell {
            left_w: 210.0,
            bar_w: 500.0,
            right_w: 460.0,
            second_row: false,
            top: 58.0,
            right_open: false,
            dock: Rect::NOTHING,
            options: Rect::NOTHING,
            stack_top: 0.0,
            hint_h: 0.0,
            search: String::new(),
            frame_t: 1.0 / 60.0,
            album: None,
        }
    }
}

fn frame(t: &Theme) -> egui::Frame {
    egui::Frame::new()
        .fill(t.panel)
        .stroke(Stroke::new(1.0_f32, t.border))
        .corner_radius(ISLAND_R)
        .shadow(egui::Shadow { offset: [0, 3], blur: 14, spread: 0, color: Color32::from_black_alpha(if t.dark { 70 } else { 34 }) })
}

/// A floating island. Returns where it ended up and what `add` returned.
fn float<R>(ctx: &egui::Context, t: &Theme, id: &str, at: Pos2, pivot: Align2, margin: i8, add: impl FnOnce(&mut egui::Ui) -> R) -> (Rect, R) {
    let out = egui::Area::new(egui::Id::new(id))
        .pivot(pivot)
        .fixed_pos(at)
        .constrain(false)
        .show(ctx, |ui| frame(t).inner_margin(egui::Margin::same(margin)).show(ui, add).inner);
    (out.response.rect, out.inner)
}

fn bar<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        add(ui)
    })
    .inner
}

/// Name and number of an option, side by side.
fn opt(ui: &mut egui::Ui, t: &Theme, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f32) -> egui::Response {
    panels::field_label(ui, egui::RichText::new(label).size(12.0), None, t.text_dim);
    let r = ui.add_sized([50.0, panels::FIELD_H], egui::DragValue::new(v).range(range).speed(speed).max_decimals(2));
    ui.add_space(4.0);
    r
}

/// How deep a hole goes: right through, or this much.
fn depth_opt(ui: &mut egui::Ui, t: &Theme, p: &mut crate::layout::Params) {
    ui.checkbox(&mut p.through, tr!("Goes through", "Atravessa")).on_hover_text(tr!("Off: the hole is only as deep as you say", "Desligado: o buraco vai só até a profundidade que você disser"));
    if !p.through {
        opt(ui, t, tr!("Depth", "Profundidade"), &mut p.deep, 0.05..=500.0, 0.05);
    }
}

impl App {
    /// Works out where things go, before the 3D view is drawn.
    pub fn shell_metrics(&mut self, ctx: &egui::Context) {
        let w = ctx.screen_rect().width();
        let right_open = self.preset_open().is_some() || self.tool == Tool::Brush || !self.sel.is_empty();
        let s = &mut self.shell;
        s.second_row = s.left_w + s.bar_w + s.right_w + 2.0 * EDGE + 2.0 * GAP > w;
        s.top = EDGE + BAR_H + GAP + if s.second_row { BAR_H + GAP } else { 0.0 };
        s.right_open = right_open;
    }

    /// Preset whose settings show on the right.
    fn preset_open(&self) -> Option<usize> {
        let i = self.preset_sel.filter(|i| *i < self.presets.len())?;
        (matches!(self.tool, Tool::Stamp | Tool::Brush) || (self.library && self.sel.is_empty())).then_some(i)
    }

    pub fn shell(&mut self, ctx: &egui::Context) {
        self.top_left(ctx);
        self.top_bar(ctx);
        self.top_right(ctx);
        self.dock(ctx);
        self.options_bar(ctx);
        self.library(ctx);
        if self.cfg.show_explorer {
            self.explorer_panel(ctx);
        }
        self.props_panel(ctx);
        self.corners(ctx);
    }

    // ---- top ---------------------------------------------------------------

    /// Menu, the explorer switch and the open file.
    fn top_left(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let (rect, _) = float(ctx, t, "island_file", pos2(EDGE, EDGE), Align2::LEFT_TOP, 3, |ui| {
            bar(ui, |ui| {
                let out = egui::menu::menu_custom_button(ui, egui::Button::new("").min_size(vec2(30.0, 30.0)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE), |ui| {
                    ui.set_min_width(150.0);
                    self.menus(ui);
                });
                let r = out.response;
                icons::paint(ui.painter(), Rect::from_center_size(r.rect.center(), vec2(15.0, 15.0)), Icon::Menu, t.text);
                r.on_hover_text("Menu");
                let tip = self.tip(tr!("Explorer: everything in the scene", "Explorador: tudo que está na cena"), Cmd::Explorer);
                let mut on = self.cfg.show_explorer;
                if toggle_btn(ui, t, Icon::List, None, &mut on, &tip) {
                    self.run_cmd(Cmd::Explorer);
                }
                sep(ui, t);
                let name = self.path.as_ref().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string())).unwrap_or_else(|| tr!("Untitled", "Sem título").to_string());
                let mut job = egui::text::LayoutJob::simple_singleline(name, FontId::new(13.0, crate::theme::semibold()), t.text);
                job.wrap = egui::text::TextWrapping::truncate_at_width(170.0);
                let galley = ui.painter().layout_job(job);
                let (r, resp) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, 30.0), Sense::hover());
                ui.painter().galley(pos2(r.left() + 4.0, r.center().y - galley.size().y * 0.5), galley, t.text);
                if self.modified {
                    ui.painter().circle_filled(pos2(r.right() - 10.0, r.center().y), 3.5, t.accent);
                    resp.on_hover_text(tr!("Unsaved changes", "Alterações não salvas"));
                }
            });
        });
        self.shell.left_w = rect.width();
    }

    /// What can be done with the selection, snapping and the view mode.
    fn top_bar(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let at = if self.shell.second_row { pos2(EDGE, EDGE + BAR_H + GAP) } else { pos2(EDGE + self.shell.left_w + GAP, EDGE) };
        // What the selection allows, so each action can say what it needs.
        let parts = self.selected_parts();
        let unions = parts.iter().any(|id| self.scene.part(*id).map_or(false, |p| p.merged.is_some()));
        let groups = self.sel.iter().any(|id| self.scene.get(*id).map_or(false, |n| n.is_container()));
        let has_sel = !self.sel.is_empty();
        let actions: [(Icon, &str, &str, Cmd, bool); 6] = [
            (
                Icon::Union,
                tr!("Union: joins the selected parts into a single part", "Unir: junta as peças selecionadas numa peça só"),
                tr!("Select two or more parts to join", "Selecione duas ou mais peças para unir"),
                Cmd::Union,
                parts.len() >= 2,
            ),
            (
                Icon::Subtract,
                tr!(
                    "Subtract: the selected part cuts its shape out of every part it runs into, and goes away.\nWith several selected, the last one picked cuts the others.",
                    "Recortar: a peça selecionada abre um buraco com o formato dela em tudo que atravessa, e some.\nCom várias selecionadas, a última escolhida recorta as outras."
                ),
                tr!("Put a part across the one you want to cut and select it", "Coloque uma peça atravessando a que quer recortar e selecione-a"),
                Cmd::Subtract,
                !parts.is_empty(),
            ),
            (
                Icon::Separate,
                tr!(
                    "Separate: takes a union or a cut apart, bringing back the original parts.\nTo only change it, double-click the part instead.",
                    "Separar: desmonta uma união ou um recorte, devolvendo as peças originais.\nPara só alterar, dê duplo clique na peça."
                ),
                tr!("Select a part made with Union or Subtract", "Selecione uma peça feita com Unir ou Recortar"),
                Cmd::Separate,
                unions,
            ),
            (Icon::Model, tr!("Groups the selection into a model", "Agrupa a seleção num modelo"), tr!("Select what should go into the model", "Selecione o que vai entrar no modelo"), Cmd::GroupModel, has_sel),
            (Icon::Folder, tr!("Groups the selection into a folder", "Agrupa a seleção numa pasta"), tr!("Select what should go into the folder", "Selecione o que vai entrar na pasta"), Cmd::GroupFolder, has_sel),
            (Icon::Ungroup, tr!("Ungroup: undoes the model or folder", "Desagrupar: desfaz o modelo ou a pasta"), tr!("Select a model or a folder", "Selecione um modelo ou uma pasta"), Cmd::Ungroup, groups),
        ];
        let (rect, _) = float(ctx, t, "island_bar", at, Align2::LEFT_TOP, 3, |ui| {
            bar(ui, |ui| {
                for (i, (icon, tip, needs, cmd, enabled)) in actions.iter().enumerate() {
                    if i == 3 {
                        sep(ui, t);
                    }
                    let tip = if *enabled { self.tip(tip, *cmd) } else { format!("{}\n\n{}", self.tip(tip, *cmd), needs) };
                    if action_btn(ui, t, *icon, None, *enabled, &tip) {
                        self.run_cmd(*cmd);
                    }
                }
                sep(ui, t);
                let tip = self.tip(tr!("Edit mesh: vertices, edges and faces, as in Blender (1, 2, 3)", "Editar malha: vértices, arestas e faces, como no Blender (1, 2, 3)"), Cmd::EditMesh);
                if tool_btn(ui, t, Icon::Mesh, None, self.edit.is_some(), &tip) {
                    self.acts.push(Act::EditMesh);
                }
                sep(ui, t);

                let mut changed = toggle_btn(ui, t, Icon::Grid, None, &mut self.cfg.move_snap_on, tr!("Snap movement to the grid", "Encaixar movimentos na grade"));
                changed |= ui
                    .add_sized([46.0, 24.0], egui::DragValue::new(&mut self.cfg.move_snap).range(0.05..=64.0).speed(0.05).max_decimals(2))
                    .on_hover_text(tr!("Grid size, in studs", "Tamanho da grade, em studs"))
                    .changed();
                changed |= toggle_btn(ui, t, Icon::Angle, None, &mut self.cfg.rot_snap_on, tr!("Snap rotations", "Encaixar rotações"));
                changed |= ui
                    .add_sized([46.0, 24.0], egui::DragValue::new(&mut self.cfg.rot_snap).range(1.0..=90.0).speed(0.5).suffix("°"))
                    .on_hover_text(tr!("Rotation step", "Passo das rotações"))
                    .changed();
                changed |= toggle_btn(
                    ui,
                    t,
                    Icon::Collide,
                    None,
                    &mut self.cfg.collide,
                    tr!(
                        "Collide: while dragging, the part stops flush against its neighbours (walls, sides, ground) instead of passing through them",
                        "Encostar: ao arrastar, a peça para rente às vizinhas (paredes, laterais, chão) em vez de atravessá-las"
                    ),
                );
                if changed {
                    self.cfg.save();
                }
                sep(ui, t);
                self.shade_menu(ui);
            });
        });
        self.shell.bar_w = rect.width();
    }

    fn shade_icon(s: Shade) -> Icon {
        match s {
            Shade::Normal => Icon::Shade,
            Shade::Cel => Icon::Cel,
            Shade::Flat => Icon::Flat,
            Shade::XRay => Icon::XRay,
        }
    }

    /// Button with the current view mode; its menu has the others.
    fn shade_menu(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let out = egui::menu::menu_custom_button(ui, egui::Button::new("").min_size(vec2(42.0, 30.0)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE), |ui| {
            ui.set_min_width(220.0);
            self.shade_items(ui);
        });
        let r = out.response.rect;
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 15.0, r.center().y), vec2(16.0, 16.0)), Self::shade_icon(self.shade), t.text);
        let c = pos2(r.right() - 10.0, r.center().y + 0.5);
        ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-3.5, -2.0), c + vec2(3.5, -2.0), c + vec2(0.0, 2.5)], t.text_dim, Stroke::NONE));
        out.response.on_hover_text(trf!("View mode: {}. Hold {} for the view wheel.", "Modo de vista: {}. Segure {} para a roda de vista.", self.shade.name(), self.keys.text(Cmd::Wireframe)));
    }

    /// Items of the view mode menu, also used in the main menu.
    pub fn shade_items(&mut self, ui: &mut egui::Ui) {
        for s in Shade::ALL {
            if ui.radio(self.shade == s, s.name()).on_hover_text(s.tip()).clicked() {
                self.acts.push(Act::Shade(s));
                ui.close_menu();
            }
        }
        ui.separator();
        let wire = self.tip("Wireframe", Cmd::Wireframe);
        let shadows = self.tip(tr!("Shadows and soft shading", "Sombras e sombreado suave"), Cmd::Shadows);
        let mut changed = false;
        if ui.checkbox(&mut self.cfg.wireframe, wire).on_hover_text(tr!("Shows the edges of every polygon over the parts", "Mostra as arestas de todos os polígonos sobre as peças")).changed() {
            // The edges are built together with the parts.
            self.dirty = true;
            changed = true;
        }
        changed |= ui
            .checkbox(&mut self.cfg.shadows, shadows)
            .on_hover_text(tr!("Sun shadows and soft shade where parts meet. Turn off on slow computers.", "Sombras do sol e sombreado suave onde as peças se encontram. Desligue em computadores lentos."))
            .changed();
        changed |= ui.checkbox(&mut self.cfg.show_grid, tr!("Ground grid", "Grade do chão")).changed();
        changed |= ui.checkbox(&mut self.cfg.tex_grid, tr!("Grid texture on parts", "Textura de grade nas peças")).changed();
        if changed {
            self.cfg.save();
        }
    }

    /// Views, what a click picks, weather and music, and the export button.
    fn top_right(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let at = pos2(ctx.screen_rect().right() - EDGE, EDGE);
        let (rect, _) = float(ctx, t, "island_view", at, Align2::RIGHT_TOP, 3, |ui| {
            bar(ui, |ui| {
                let views = [(View::Persp, "3D"), (View::Top, tr!("Plan", "Planta")), (View::Front, tr!("Front", "Frente")), (View::Side, tr!("Side", "Lado"))];
                if let Some(view) = panels::segmented(ui, t, "views", &views, self.cam.view, false, Color32::TRANSPARENT) {
                    self.acts.push(Act::View(view));
                }
                sep(ui, t);
                let tip = self.tip(tr!("Wireframe: show the edges of every polygon", "Wireframe: mostrar as arestas de todos os polígonos"), Cmd::Wireframe);
                let mut on = self.cfg.wireframe;
                if toggle_btn(ui, t, Icon::Wire, None, &mut on, &tip) {
                    self.run_cmd(Cmd::Wireframe);
                }
                let tip = self.tip(
                    tr!(
                        "Model parts: a click selects the part inside a model instead of the whole model. Alt + click does the opposite.",
                        "Peças do modelo: o clique seleciona a peça dentro do modelo, e não o modelo inteiro. Alt + clique faz o contrário."
                    ),
                    Cmd::PickParts,
                );
                let mut on = self.cfg.pick_parts;
                if toggle_btn(ui, t, Icon::PickPart, None, &mut on, &tip) {
                    self.run_cmd(Cmd::PickParts);
                }
                sep(ui, t);
                let icon = if self.cfg.weather_on { WEATHERS[crate::weather::index_of(&self.cfg.weather)].icon() } else { Icon::Off };
                let tip = self.tip(tr!("Weather: day, dusk, night, snow, rain, autumn…", "Clima: dia, entardecer, noite, neve, chuva, outono…"), Cmd::Ambience);
                if tool_btn(ui, t, icon, None, self.ambience == Some(0), &tip) {
                    self.acts.push(Act::Ambience(0));
                }
                let tip = self.tip(tr!("Materials: wood, brick, metal… and your own", "Materiais: madeira, tijolo, metal… e os seus"), Cmd::Materials);
                if tool_btn(ui, t, Icon::Material, None, self.mat_dlg.is_some(), &tip) {
                    self.run_cmd(Cmd::Materials);
                }
                if tool_btn(ui, t, Icon::Note, None, self.ambience == Some(1), tr!("Music and sounds", "Músicas e sons")) {
                    self.acts.push(Act::Ambience(1));
                }
                let tip = self.tip(tr!("Photo mode: hides everything and takes pictures in up to 8K", "Modo foto: esconde tudo e tira fotos em até 8K"), Cmd::Photo);
                if tool_btn(ui, t, Icon::Camera, None, false, &tip) {
                    self.run_cmd(Cmd::Photo);
                }
                ui.add_space(4.0);
                let tip = self.tip(tr!("Export the scene to FBX, glTF, OBJ or Roblox (.rbxm)", "Exportar a cena para FBX, glTF, OBJ ou Roblox (.rbxm)"), Cmd::Export);
                if accent_btn(ui, t, Some(Icon::Export), tr!("Export", "Exportar")).on_hover_text(tip).clicked() {
                    self.run_cmd(Cmd::Export);
                }
            });
        });
        self.shell.right_w = rect.width();
    }

    // ---- bottom ------------------------------------------------------------

    fn dock(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let screen = ctx.screen_rect();
        let tools: [(Tool, &str, Cmd); 12] = [
            (Tool::Select, tr!("Select and drag parts", "Selecionar e arrastar peças"), Cmd::ToolSelect),
            (Tool::Move, tr!("Move along the axes with the arrows", "Mover nos eixos com as setas"), Cmd::ToolMove),
            (Tool::Scale, tr!("Scale: resize", "Escala: redimensionar"), Cmd::ToolScale),
            (Tool::Rotate, tr!("Rotate", "Girar"), Cmd::ToolRotate),
            (Tool::Block, tr!("Block: on the ground, on top of a part or on a wall", "Bloco: no chão, sobre uma peça ou numa parede"), Cmd::ToolBlock),
            (Tool::Ramp, tr!("Ramp", "Rampa"), Cmd::ToolRamp),
            (Tool::Wall, tr!("Wall or fence, point by point", "Muro ou cerca, ponto a ponto"), Cmd::ToolWall),
            (Tool::Room, tr!("Room with four walls", "Sala com quatro paredes"), Cmd::ToolRoom),
            (Tool::Floor, tr!("Floor", "Piso"), Cmd::ToolFloor),
            (Tool::Stairs, tr!("Stairs", "Escada"), Cmd::ToolStairs),
            (
                Tool::Door,
                tr!(
                    "Door or window: on the floor of a wall it is a door, higher up a window. Drag an existing one to move it.",
                    "Porta ou janela: no chão da parede é porta, mais alto é janela. Arraste uma existente para movê-la."
                ),
                Cmd::ToolDoor,
            ),
            (Tool::Hole, tr!("Hole: drag a rectangle on any face and it is cut, through or as deep as you want. Drag an existing one to move it.", "Vão: arraste um retângulo em qualquer face e ele é furado, até o outro lado ou na profundidade que quiser. Arraste um existente para movê-lo."), Cmd::ToolHole),
        ];
        let editing = self.edit.is_some();
        let mut wheel = None;
        let (rect, _) = float(ctx, t, "dock", pos2(screen.center().x, screen.bottom() - 30.0), Align2::CENTER_BOTTOM, 4, |ui| {
            bar(ui, |ui| {
                // The highlight goes under the icons and slides to the tool in use.
                let under = ui.painter().add(egui::Shape::Noop);
                let left = ui.cursor().left();
                let mut active: Option<Rect> = None;
                let btn = |ui: &mut egui::Ui, icon: Icon, on: bool, tip: &str| {
                    let (r, resp) = ui.allocate_exact_size(vec2(DOCK_BTN, DOCK_BTN), Sense::click());
                    let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                    let sel = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.14);
                    if !on {
                        ui.painter().rect_filled(r, 8.0, mix(Color32::TRANSPARENT, t.hover, hov));
                    }
                    let side = 19.0 + 1.5 * hov - if resp.is_pointer_button_down_on() { 2.0 } else { 0.0 };
                    icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(side, side)), icon, mix(mix(t.text_dim, t.text, 0.55 + 0.45 * hov), t.on_accent, sel));
                    (r, resp.on_hover_text(tip))
                };
                for (i, (tool, tip, cmd)) in tools.iter().enumerate() {
                    if i == 4 || i == 10 {
                        sep(ui, t);
                    }
                    let on = self.tool == *tool && !editing;
                    let (r, resp) = btn(ui, Self::face_of(*tool).0, on, &self.tip(tip, *cmd));
                    if on {
                        active = Some(r);
                    }
                    if resp.clicked() {
                        self.exit_edit();
                        // Clicking the tool in use puts it away.
                        self.acts.push(Act::Tool(if on { Tool::Select } else { *tool }));
                        if let Some((_, id)) = Tool::PIECES.iter().find(|(p, _)| p == tool) {
                            self.cfg.last_piece = id.to_string();
                        }
                    }
                }
                sep(ui, t);
                let on = self.tool == Tool::Stamp;
                let tip = self.tip(tr!("Presets: ready structures and the ones you save", "Presets: estruturas prontas e as que você salvar"), Cmd::Library);
                let (r, resp) = btn(ui, Icon::Library, on, &tip);
                if on {
                    active = Some(r);
                } else if self.library {
                    ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0_f32, t.accent), StrokeKind::Inside);
                }
                if resp.clicked() {
                    self.acts.push(Act::Library);
                }
                let on = self.tool == Tool::Brush;
                let tip = self.tip(tr!("Brush: sweep to scatter presets over the scene", "Pincel: passe para espalhar presets pela cena"), Cmd::ToolBrush);
                let (r, resp) = btn(ui, Icon::Brush, on, &tip);
                if on {
                    active = Some(r);
                }
                if resp.clicked() {
                    self.exit_edit();
                    self.acts.push(Act::Tool(if on { Tool::Select } else { Tool::Brush }));
                }
                let on = self.tool == Tool::Ruler;
                let tip = self.tip(tr!("Ruler: measure between two points", "Régua: medir entre dois pontos"), Cmd::ToolRuler);
                let (r, resp) = btn(ui, Icon::Ruler, on, &tip);
                if on {
                    active = Some(r);
                }
                if resp.clicked() {
                    self.exit_edit();
                    self.acts.push(Act::Tool(if on { Tool::Select } else { Tool::Ruler }));
                }
                let (r, resp) = btn(ui, Icon::Wheel, false, &self.wheel_tip());
                if resp.clicked() {
                    wheel = Some(r.center());
                }

                let id = ui.id().with("slide");
                let shown = ui.ctx().animate_bool_with_time(id.with("a"), active.is_some(), 0.12);
                let to = active.map_or_else(|| ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0), |r| r.left() - left);
                ui.data_mut(|d| d.insert_temp(id, to));
                let x = left + ui.ctx().animate_value_with_time(id.with("x"), to, 0.16);
                if shown > 0.0 {
                    let r = Rect::from_min_size(pos2(x, ui.min_rect().top()), vec2(DOCK_BTN, DOCK_BTN));
                    ui.painter().set(under, egui::Shape::rect_filled(r, 8.0, t.accent.gamma_multiply(shown)));
                }
            });
        });
        self.shell.dock = rect;
        self.shell.stack_top = rect.top();
        if let Some(at) = wheel {
            let now = ctx.input(|i| i.time);
            self.open_wheel(crate::wheel::Menu::Build, at - vec2(0.0, 222.0), None, screen, now);
        }
    }

    /// Options of the piece being drawn, over the dock.
    fn options_bar(&mut self, ctx: &egui::Context) {
        let tool = self.tool;
        if !tool.is_layout() {
            self.selection_bar(ctx);
            return;
        }
        let t = self.theme();
        let at = pos2(self.shell.dock.center().x, self.shell.dock.top() - GAP);
        if tool == Tool::Ruler {
            let (rect, _) = float(ctx, t, "island_options", at, Align2::CENTER_BOTTOM, 5, |ui| {
                panels::row(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    bar_title(ui, t, Icon::Ruler, tr!("Ruler", "Régua").into());
                    self.ruler_bar(ui, t);
                });
            });
            self.shell.stack_top = rect.top();
            self.shell.options = rect;
            return;
        }
        let (icon, name) = self.tool_face();
        // A wall says which one it is.
        let (icon, name) = if tool == Tool::Wall { (self.params.wall_style.icon(), self.params.wall_style.name()) } else { (icon, name) };
        let name = if tool == Tool::Stamp { self.preset_sel.and_then(|i| self.presets.get(i)).map_or(String::new(), |p| p.name.clone()) } else { name.to_string() };
        let rotate = self.tip(tr!("Rotate 90°", "Girar 90°"), Cmd::RotateY);
        let (mut turn, mut reroll) = (false, false);
        let (mut cutting, mut flip_cut) = (self.cfg.cut_mode, false);
        let cut_tip = self.tip(tr!("Subtract: what you draw cuts everything it goes through", "Subtrair: o que você desenha recorta tudo que atravessa"), Cmd::CutMode);
        let mut brush = self.cfg.brush.clone();
        let coat = self.coat_next();
        let (mut pick, mut dress, mut window) = (None, None, None);
        if tool == Tool::Door {
            self.sync_door_options();
        }
        let was = self.params.clone();
        let p = &mut self.params;
        let (rect, _) = float(ctx, t, "island_options", at, Align2::CENTER_BOTTOM, 5, |ui| {
            panels::row(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                bar_title(ui, t, icon, name);
                if tool == Tool::Block {
                    opt(ui, t, tr!("Height", "Altura"), &mut p.block_h, 0.1..=500.0, 0.25);
                }
                if matches!(tool, Tool::Room | Tool::Stairs | Tool::Ramp) {
                    opt(ui, t, tr!("Height", "Altura"), &mut p.height, 0.1..=500.0, 0.25);
                }
                if tool == Tool::Room {
                    opt(ui, t, tr!("Thickness", "Espessura"), &mut p.thickness, 0.1..=50.0, 0.1);
                }
                match tool {
                    Tool::Wall => {
                        if let Some(s) = style_btns(ui, t, p.wall_style) {
                            p.wall_style = s;
                        }
                        sep(ui, t);
                        let size = &mut p.walls[p.wall_style.index()];
                        opt(ui, t, tr!("Height", "Altura"), &mut size[0], 0.2..=500.0, 0.25);
                        opt(ui, t, tr!("Thickness", "Espessura"), &mut size[1], 0.1..=50.0, 0.1);
                        if p.wall_style == crate::walls::WallStyle::Fence {
                            opt(ui, t, tr!("Posts every", "Postes a cada"), &mut p.posts, 1.0..=100.0, 0.25);
                        }
                    }
                    Tool::Room => {
                        ui.checkbox(&mut p.room_floor, tr!("Floor", "Piso"));
                        ui.checkbox(&mut p.room_ceiling, tr!("Ceiling", "Teto"));
                    }
                    Tool::Stairs => {
                        let mut n = crate::layout::step_count(p.height, p.step);
                        panels::field_label(ui, egui::RichText::new(tr!("Steps", "Degraus")).size(12.0), None, t.text_dim);
                        if ui
                            .add_sized([42.0, panels::FIELD_H], egui::DragValue::new(&mut n).range(1..=400).speed(0.1))
                            .on_hover_text(tr!("While drawing, the mouse wheel changes it one by one (or Shift + wheel before drawing)", "Ao desenhar, a roda do mouse muda de um em um (ou Shift + roda antes de desenhar)"))
                            .changed()
                        {
                            p.step = p.height / n as f32;
                        }
                        opt(ui, t, tr!("Step", "Degrau"), &mut p.step, 0.05..=20.0, 0.05);
                    }
                    Tool::Door => {
                        for (name, w, h) in [(tr!("Door", "Porta"), &mut p.door_w, &mut p.door_h), (tr!("Window", "Janela"), &mut p.win_w, &mut p.win_h)] {
                            panels::field_label(ui, egui::RichText::new(name).size(12.0), None, t.text_dim);
                            for (v, tip) in [(w, tr!("Width", "Largura")), (h, tr!("Height", "Altura"))] {
                                ui.add_sized([42.0, panels::FIELD_H], egui::DragValue::new(v).range(0.5..=100.0).speed(0.25).max_decimals(2)).on_hover_text(tip);
                            }
                            ui.add_space(4.0);
                        }
                        egui::ComboBox::from_id_salt("door_top").width(72.0).selected_text(p.top.name()).show_ui(ui, |ui| {
                            for s in crate::doors::Top::ALL {
                                ui.selectable_value(&mut p.top, s, s.name());
                            }
                        });
                        sep(ui, t);
                        ui.checkbox(&mut p.negate, tr!("Negate", "Negar")).on_hover_text(tr!(
                            "On: opens the wall. Off: a solid door or window, set in the wall.",
                            "Ligado: abre a parede. Desligado: uma porta ou janela sólida, encaixada na parede."
                        ));
                        // It stays there turned off, so the bar does not move under the mouse.
                        ui.add_enabled_ui(p.negate, |ui| depth_opt(ui, t, p));
                    }
                    Tool::Hole => depth_opt(ui, t, p),
                    Tool::Brush => {
                        opt(ui, t, tr!("Size", "Tamanho"), &mut brush.radius, 0.5..=200.0, 0.1);
                        opt(ui, t, tr!("Density", "Densidade"), &mut brush.density, 0.05..=60.0, 0.05);
                        opt(ui, t, tr!("Gap", "Espaço"), &mut brush.gap, -20.0..=100.0, 0.05);
                        ui.checkbox(&mut brush.erase, tr!("Eraser", "Borracha")).on_hover_text(tr!("Takes out only what the brush painted · or hold Ctrl", "Tira só o que o pincel pintou · ou segure Ctrl"));
                    }
                    Tool::Stamp => {
                        turn = ui.button(tr!("Rotate 90°", "Girar 90°")).on_hover_text(&rotate).clicked();
                        reroll = ui
                            .button(tr!("Reroll", "Sortear de novo"))
                            .on_hover_text(tr!("Rolls another combination of rotation, size and color", "Sorteia outra combinação de rotação, tamanho e cor"))
                            .clicked();
                    }
                    _ => {}
                }
                if matches!(tool, Tool::Floor) || (tool == Tool::Room && (p.room_floor || p.room_ceiling)) {
                    opt(ui, t, tr!("Floor thickness", "Espessura do piso"), &mut p.floor, 0.1..=50.0, 0.1);
                }
                if matches!(tool, Tool::Door | Tool::Hole) {
                    return;
                }
                if cutting && tool == Tool::Block {
                    depth_opt(ui, t, p);
                }
                opt(ui, t, tr!("Level Y", "Nível Y"), &mut p.base_y, -1000.0..=1000.0, 0.5).on_hover_text(tr!(
                    "Height at which the floor plan is drawn. In the 3D view, drawing on top of a part uses its height.",
                    "Altura em que a planta é desenhada. Na vista 3D, desenhar sobre o topo de uma peça usa a altura dela."
                ));
                if !matches!(tool, Tool::Stamp | Tool::Brush) {
                    sep(ui, t);
                    pick = piece_color(ui, t, &coat);
                    (dress, window) = crate::matui::piece_material(ui, t, &mut self.mats, p.mat.as_ref().map(|m| m.id.as_str()), &coat);
                }
                if matches!(tool, Tool::Block | Tool::Ramp) {
                    sep(ui, t);
                    flip_cut = toggle_btn(ui, t, Icon::Subtract, Some(tr!("Subtract", "Subtrair")), &mut cutting, &cut_tip);
                }
            });
        });
        self.shell.stack_top = rect.top();
        self.shell.options = rect;
        self.bar_picks(pick, dress, window);
        if brush != self.cfg.brush {
            self.cfg.brush = brush;
            self.cfg.save();
        }
        if tool == Tool::Wall {
            // The run being drawn follows what is chosen here.
            self.restyle_laid();
        }
        if tool == Tool::Door {
            // What is selected follows them too.
            self.apply_door_options(&was);
        }
        if flip_cut {
            self.acts.push(Act::Flip(Opt::Cut));
        }
        if turn {
            self.stamp_yaw = (self.stamp_yaw + 1) % 4;
            self.sound(Sfx::Turn, 1.0);
        }
        if reroll {
            self.reroll_stamp();
            self.sound(Sfx::Swap, 1.0);
        }
    }

    /// What was picked in the bar: for the selection and for what comes next.
    fn bar_picks(&mut self, pick: Option<crate::paint::Pick>, dress: Option<Option<String>>, window: Option<Option<u32>>) {
        if let Some(p) = pick {
            self.paint_both(&p);
        }
        if let Some(id) = dress {
            self.dress_both(id);
        }
        if let Some(sel) = window {
            self.mat_dlg = Some(crate::matui::MatDlg::at(sel));
        }
    }

    /// The same bar for what is selected: its measures, color and material
    /// or, for a wall, its style.
    fn selection_bar(&mut self, ctx: &egui::Context) {
        let parts = self.selected_parts();
        let first = parts.iter().filter_map(|id| self.scene.part(*id)).find(|p| !p.negative).cloned();
        let (Some(first), true) = (first, self.edit.is_none()) else {
            self.shell.options = Rect::NOTHING;
            return;
        };
        let t = self.theme();
        let run = self.run_selected();
        let one = match self.sel[..] {
            [id] => self.scene.part(id).filter(|p| !p.negative).map(|p| (id, p.size, p.merged.is_some() || !matches!(p.shape, Shape::Block | Shape::Wedge))),
            _ => None,
        };
        let coat = self.coat_of(&first);
        let mat = first.mat.as_ref().map(|m| m.id.clone());
        let (icon, name) = match (&run, &one, &self.sel[..]) {
            (Some((_, _, r)), ..) => (r.style.icon(), r.style.name().to_string()),
            (_, _, [id]) => {
                let n = self.scene.node(*id);
                let icon = match &n.kind {
                    Kind::Part(p) if p.merged.is_some() => Icon::Union,
                    Kind::Part(p) if matches!(p.shape, Shape::Wedge) => Icon::Ramp,
                    Kind::Part(_) => Icon::Block,
                    Kind::Folder => Icon::Folder,
                    Kind::Model => Icon::Model,
                };
                (icon, n.name.chars().take(18).collect())
            }
            _ => (Icon::Select, trf!("{} parts", "{} peças", parts.len())),
        };
        let step = if self.cfg.move_snap_on { self.cfg.move_snap } else { 0.1 };
        let mut size = one.map_or(Vec3::ONE, |o| o.1);
        let mut new = run.as_ref().map(|r| r.2.clone());
        let (mut pick, mut dress, mut window) = (None, None, None);
        let at = pos2(self.shell.dock.center().x, self.shell.dock.top() - GAP);
        let (rect, _) = float(ctx, t, "island_options", at, Align2::CENTER_BOTTOM, 5, |ui| {
            panels::row(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                bar_title(ui, t, icon, name);
                if let Some(r) = &mut new {
                    if let Some(s) = style_btns(ui, t, r.style) {
                        *r = r.restyled(s);
                    }
                    sep(ui, t);
                    opt(ui, t, tr!("Height", "Altura"), &mut r.h, 0.2..=500.0, 0.25);
                    opt(ui, t, tr!("Thickness", "Espessura"), &mut r.t, 0.1..=50.0, 0.1);
                    if r.style == crate::walls::WallStyle::Fence {
                        opt(ui, t, tr!("Posts every", "Postes a cada"), &mut r.posts, 1.0..=100.0, 0.25);
                    }
                    sep(ui, t);
                } else if one.is_some() {
                    for (i, c) in AXIS_COLORS.iter().enumerate() {
                        panels::field_label(ui, semi(["X", "Y", "Z"][i], 12.0), None, *c);
                        ui.add_sized([50.0, panels::FIELD_H], egui::DragValue::new(&mut size[i]).range(MIN_SIZE..=f32::MAX).speed(step).max_decimals(2))
                            .on_hover_text([tr!("Width", "Largura"), tr!("Height", "Altura"), tr!("Depth", "Fundo")][i]);
                    }
                    sep(ui, t);
                }
                pick = piece_color(ui, t, &coat);
                (dress, window) = crate::matui::piece_material(ui, t, &mut self.mats, mat.as_deref(), &coat);
            });
        });
        self.shell.stack_top = rect.top();
        self.shell.options = rect;
        self.bar_picks(pick, dress, window);
        if let (Some((id, _, old)), Some(new)) = (run, new) {
            if new != old {
                self.begin_prop_edit();
                self.next_like(&new);
                let from = old.same();
                self.change_run(id, new, from);
            }
        }
        if let Some((id, was, _)) = one.filter(|o| o.1 != size) {
            self.begin_prop_edit();
            if let Some(p) = self.scene.part_mut(id) {
                // It grows from its foot.
                p.size = size.max(Vec3::splat(MIN_SIZE));
                p.pos += p.rot * Vec3::Y * ((p.size.y - was.y) * 0.5);
            }
            self.touch();
        }
    }

    /// Every preset, over the dock.
    fn library(&mut self, ctx: &egui::Context) {
        if !self.library {
            return;
        }
        let t = self.theme();
        let screen = ctx.screen_rect();
        let now = ctx.input(|i| i.time);
        let needle = self.shell.search.trim().to_lowercase();
        let list: Vec<usize> = (0..self.presets.len()).filter(|i| needle.is_empty() || self.presets[*i].name.to_lowercase().contains(&needle)).collect();
        let width = 640.0f32.min(screen.width() - 2.0 * EDGE - 24.0);
        // Six in a row; as tall as what there is to show, up to the room above the dock.
        let gap = 8.0;
        let cols = (((width - 8.0 + gap) / (96.0 + gap)).floor() as usize).max(1);
        let rows = list.len().div_ceil(cols).max(1) as f32;
        let size = vec2(width, (34.0 + rows * 93.0).min(330.0).min((self.shell.stack_top - self.shell.top - 40.0).max(127.0)));
        let has_sel = !self.sel.is_empty();
        let (mut delete, mut update, mut dup, mut close) = (None, None, None, false);
        let at = pos2(self.shell.dock.center().x, self.shell.stack_top - GAP);
        let (rect, _) = float(ctx, t, "island_library", at, Align2::CENTER_BOTTOM, 10, |ui| {
            ui.set_width(size.x);
            ui.set_height(size.y);
            ui.horizontal(|ui| {
                ui.label(semi(tr!("Presets", "Presets"), 14.0).color(t.text));
                ui.add_space(6.0);
                ui.add(egui::TextEdit::singleline(&mut self.shell.search).hint_text(tr!("Search…", "Buscar…")).desired_width(150.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = mini_btn(ui, t, Icon::Close, tr!("Close", "Fechar"));
                    let tip = self.tip(
                        tr!("Saves the selected parts or model so they can be placed again with one click", "Guarda as peças ou o modelo selecionado para colocar de novo com um clique"),
                        Cmd::SavePreset,
                    );
                    if ui
                        .add_enabled(has_sel, egui::Button::new(tr!("+ Save selection", "+ Salvar seleção")))
                        .on_hover_text(tip)
                        .on_disabled_hover_text(tr!("Select parts or a model in the scene first", "Selecione peças ou um modelo na cena primeiro"))
                        .clicked()
                    {
                        self.acts.push(Act::SavePreset);
                    }
                });
            });
            ui.add_space(2.0);
            egui::ScrollArea::vertical().id_salt("library").auto_shrink([false, false]).show(ui, |ui| {
                let w = ((ui.available_width() - 8.0 - gap * (cols - 1) as f32) / cols as f32).floor();
                for row in list.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &i in row {
                            let resp = self.preset_tile(ui, i, vec2(w, 88.0));
                            if resp.clicked() {
                                if self.tool == Tool::Brush {
                                    self.toggle_brush_preset(i);
                                } else {
                                    self.acts.push(Act::Stamp(i));
                                    // Picked: out of the way of the scene.
                                    close = true;
                                }
                            }
                            let id = format!("preset:{}", self.presets[i].name);
                            resp.context_menu(|ui| {
                                ui.set_min_width(200.0);
                                let fav = if self.is_favorite(&id) { tr!("Remove from Favorites", "Tirar dos favoritos") } else { tr!("Add to Favorites", "Pôr nos favoritos") };
                                if panels::item(ui, tr!("Place in Scene", "Colocar na cena"), "", true) {
                                    self.acts.push(Act::Stamp(i));
                                }
                                if panels::item(ui, fav, "", true) {
                                    self.toggle_favorite(&id);
                                }
                                if panels::item(ui, tr!("Update with Selection", "Atualizar com a seleção"), "", has_sel) {
                                    update = Some(i);
                                }
                                if panels::item(ui, tr!("Duplicate", "Duplicar"), "", true) {
                                    dup = Some(i);
                                }
                                if panels::item(ui, tr!("Delete", "Excluir"), "", true) {
                                    delete = Some(i);
                                }
                            });
                        }
                    });
                    ui.add_space(2.0);
                }
                if list.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(if needle.is_empty() {
                            tr!(
                                "No presets yet. Select a part or a model in the scene and click \"Save selection\".",
                                "Nenhum preset ainda. Selecione uma peça ou um modelo na cena e clique em \"Salvar seleção\"."
                            )
                        } else {
                            tr!("Nothing found.", "Nada encontrado.")
                        })
                        .color(t.text_dim),
                    );
                }
            });
        });
        self.shell.stack_top = rect.top();
        if close {
            self.library = false;
        }
        if let Some(i) = update {
            self.update_preset(i, now);
        }
        if let Some(i) = dup {
            let mut copy = self.presets[i].clone();
            copy.name += tr!(" (copy)", " (cópia)");
            self.presets.insert(i + 1, copy);
            self.preset_sel = Some(i + 1);
            presets::save(&self.presets);
        }
        if let Some(i) = delete {
            self.delete_preset(i);
            self.sound(Sfx::Remove, 1.0);
        }
    }

    fn preset_tile(&self, ui: &mut egui::Ui, i: usize, size: egui::Vec2) -> egui::Response {
        let t = self.theme();
        let preset = &self.presets[i];
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        let chosen = self.preset_sel == Some(i);
        let brushing = self.tool == Tool::Brush;
        let active = if brushing { self.cfg.brush.palette.iter().any(|b| b.0 == preset.name) } else { chosen && self.tool == Tool::Stamp };
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        p.rect_filled(rect, 9.0, if active { mix(t.card(), t.accent, 0.3) } else { mix(t.card(), t.hover, hov) });
        if active || chosen || hov > 0.0 {
            let c = if active { t.accent } else { mix(Color32::TRANSPARENT, t.accent, if chosen { 0.7 } else { hov * 0.6 }) };
            p.rect_stroke(rect, 9.0, Stroke::new(if active { 1.5 } else { 1.0_f32 }, c), StrokeKind::Inside);
        }
        let side = 52.0 + 4.0 * hov;
        if let Some(th) = self.thumb(i) {
            th.paint(&p, Rect::from_center_size(pos2(rect.center().x, rect.top() + 35.0), vec2(side, side)), 1.0, self.mats.shot(th.key));
        }
        if self.is_favorite(&format!("preset:{}", preset.name)) {
            icons::paint(&p, Rect::from_center_size(rect.right_top() + vec2(-12.0, 12.0), vec2(11.0, 11.0)), Icon::Star, Color32::from_rgb(255, 217, 138));
        }
        let mut job = egui::text::LayoutJob::simple_singleline(preset.name.clone(), FontId::proportional(12.0), if active { t.text } else { mix(t.text_dim, t.text, 0.5 + 0.5 * hov) });
        job.wrap = egui::text::TextWrapping::truncate_at_width(size.x - 12.0);
        let galley = p.layout_job(job);
        p.galley(pos2(rect.center().x - galley.size().x * 0.5, rect.bottom() - 9.0 - galley.size().y), galley, t.text);
        let (s, n) = (preset.size(), preset.count());
        let mut info = trf!("{} part{} · {:.0}×{:.0}×{:.0}", "{} peça{} · {:.0}×{:.0}×{:.0}", n, if n == 1 { "" } else { "s" }, s.x, s.y, s.z);
        if preset.rand != Rand::default() {
            info += tr!(" · varies", " · varia");
        }
        resp.on_hover_text(format!("{}\n{info}\n\n{}", preset.name, if brushing {
            tr!("Click to put it in the brush or take it out", "Clique para pôr no pincel ou tirar")
        } else {
            tr!("Click to pick it, then click in the scene to place it", "Clique para escolher e depois clique na cena para colocar")
        }))
    }

    // ---- sides -------------------------------------------------------------

    /// How tall a side panel between these edges can be before it reaches what
    /// is at the bottom of the window.
    fn side_room(&self, left: f32, right: f32, bottom: f32) -> f32 {
        let end = [self.shell.dock, self.shell.options].iter().filter(|r| r.left() < right + GAP && r.right() > left - GAP).fold(bottom, |b, r| b.min(r.top() - GAP));
        end - self.shell.top
    }

    fn explorer_panel(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let screen = ctx.screen_rect();
        let w = self.cfg.explorer_w.clamp(200.0, (screen.width() * 0.4).max(200.0));
        let most = self.side_room(EDGE, EDGE + w, screen.bottom() - 44.0).max(140.0);
        // As tall as its list, up to the room there is.
        let h = (self.explorer_rows as f32 * (panels::ROW_H + 1.0) + 88.0).clamp(150.0f32.min(most), most);
        float(ctx, t, "island_explorer", pos2(EDGE, self.shell.top), Align2::LEFT_TOP, 9, |ui| {
            ui.set_width(w - 18.0);
            ui.set_height(h - 18.0);
            self.explorer(ui);
            // The right edge resizes it.
            let edge = ui.max_rect().expand2(vec2(9.0, 9.0));
            let grip = Rect::from_min_max(pos2(edge.right() - 5.0, edge.top() + 10.0), pos2(edge.right() + 3.0, edge.bottom() - 10.0));
            let r = ui.interact(grip, ui.id().with("grip"), Sense::drag());
            if r.hovered() || r.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                ui.painter().line_segment([edge.right_top() + vec2(-1.0, 12.0), edge.right_bottom() + vec2(-1.0, -12.0)], Stroke::new(2.0_f32, t.accent));
            }
            if r.dragged() {
                self.cfg.explorer_w = (w + r.drag_delta().x).clamp(200.0, 460.0);
            }
            if r.drag_stopped() {
                self.cfg.save();
            }
        });
    }

    /// Properties of the selection, or the settings of the preset in use.
    fn props_panel(&mut self, ctx: &egui::Context) {
        if !self.shell.right_open {
            return;
        }
        let t = self.theme();
        let screen = ctx.screen_rect();
        let hint = if self.shell.hint_h > 0.0 { self.shell.hint_h + EDGE + GAP } else { EDGE };
        let most = self.side_room(screen.right() - EDGE - PROPS_W, screen.right(), screen.bottom() - hint).max(160.0);
        let at = pos2(screen.right() - EDGE - PROPS_W, self.shell.top);
        let preset = self.preset_open();
        let brush = self.tool == Tool::Brush;
        let id = if brush { "island_brush" } else if preset.is_some() { "island_preset" } else { "island_props" };
        float(ctx, t, id, at, Align2::LEFT_TOP, 9, |ui| {
            ui.set_width(PROPS_W - 18.0);
            // Without this the area keeps the height it had with another selection.
            ui.set_max_height(most);
            let title = if brush { tr!("Brush", "Pincel") } else if preset.is_some() { tr!("Preset", "Preset") } else { tr!("Properties", "Propriedades") };
            panels::panel_title(ui, t, title, |_| {});
            egui::ScrollArea::vertical().id_salt(id).max_height(most - 50.0).auto_shrink([false, true]).show(ui, |ui| {
                panels::scroll_body(ui, |ui| match preset {
                    _ if brush => self.brush_props(ui),
                    Some(i) => {
                        self.preset_props(ui, i);
                        self.brush_props(ui);
                    }
                    None => self.properties(ui),
                })
            });
        });
    }

    /// Name and random variations of a preset.
    fn preset_props(&mut self, ui: &mut egui::Ui, i: usize) {
        let t = self.theme();
        let (mut changed, mut place, mut reroll) = (false, false, false);
        let p = &mut self.presets[i];
        let left = |ui: &mut egui::Ui, s: &str| {
            panels::field_label(ui, egui::RichText::new(s).size(12.5), Some(74.0), t.text);
        };
        section(ui, t, tr!("NAME", "NOME"));
        panels::row(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(16.0, 22.0), Sense::hover());
            ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(14.0, 14.0)), 4.0, rgb(p.color()));
            changed |= ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(f32::INFINITY)).changed();
        });

        let r = &mut p.rand;
        section(ui, t, tr!("RANDOM ROTATION", "ROTAÇÃO SORTEADA"));
        changed |= xyz_row(ui, tr!("Up to ±", "Até ±"), &mut r.rot, 0.0..=180.0, 1.0, "°");
        panels::row(ui, |ui| {
            left(ui, tr!("Step", "Passo"));
            changed |= ui
                .add(egui::DragValue::new(&mut r.rot_step).range(0.0..=180.0).speed(1.0).suffix("°"))
                .on_hover_text(tr!(
                    "0 = any angle. 90 = only 90° turns, 45 = only 45° turns, and so on.",
                    "0 = qualquer ângulo. 90 = só giros de 90°, 45 = só de 45°, e assim por diante."
                ))
                .changed();
        });

        section(ui, t, tr!("RANDOM SIZE (×)", "TAMANHO SORTEADO (×)"));
        changed |= ui.checkbox(&mut r.uniform, tr!("Same ratio on all three axes", "Mesma proporção nos três eixos")).changed();
        if r.uniform {
            panels::row(ui, |ui| {
                left(ui, tr!("From / to", "De / até"));
                changed |= ui.add(egui::DragValue::new(&mut r.size_min[0]).range(0.05..=20.0).speed(0.01).max_decimals(2)).changed();
                changed |= ui.add(egui::DragValue::new(&mut r.size_max[0]).range(0.05..=20.0).speed(0.01).max_decimals(2)).changed();
            });
        } else {
            changed |= xyz_row(ui, tr!("Minimum", "Mínimo"), &mut r.size_min, 0.05..=20.0, 0.01, "");
            changed |= xyz_row(ui, tr!("Maximum", "Máximo"), &mut r.size_max, 0.05..=20.0, 0.01, "");
        }

        section(ui, t, tr!("RANDOM COLOR", "COR SORTEADA"));
        for (label, v, max, speed, suffix, tip) in [
            (
                tr!("Hue ±", "Matiz ±"),
                &mut r.hue,
                180.0,
                1.0,
                "°",
                tr!("How far the color can turn around the color wheel (180° = any color)", "Quanto a cor pode girar no círculo de cores (180° = qualquer cor)"),
            ),
            (
                tr!("Saturation ±", "Saturação ±"),
                &mut r.sat,
                1.0,
                0.005,
                "",
                tr!("From 0 to 1: how much more vivid or duller the color can get", "De 0 a 1: quanto a cor pode ficar mais viva ou mais apagada"),
            ),
            (
                tr!("Brightness ±", "Brilho ±"),
                &mut r.light,
                1.0,
                0.005,
                "",
                tr!("From 0 to 1: how much lighter or darker the color can get", "De 0 a 1: quanto a cor pode clarear ou escurecer"),
            ),
        ] {
            panels::row(ui, |ui| {
                left(ui, label);
                changed |= ui.add(egui::DragValue::new(v).range(0.0..=max).speed(speed).suffix(suffix).max_decimals(2)).on_hover_text(tip).changed();
            });
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if self.tool != Tool::Stamp && accent_btn(ui, t, None, tr!("Place in scene", "Colocar na cena")).clicked() {
                place = true;
            }
            if ui.button(tr!("Reroll", "Sortear de novo")).clicked() {
                reroll = true;
            }
            if ui.add_enabled(*r != Rand::default(), egui::Button::new(tr!("Reset variations", "Zerar variações"))).clicked() {
                *r = Rand::default();
                changed = true;
            }
        });
        if changed {
            presets::save(&self.presets);
        }
        if reroll {
            self.reroll_stamp();
        }
        if place {
            self.acts.push(Act::Stamp(i));
        }
    }

    // ---- corners -----------------------------------------------------------

    /// What the mouse does right now, one line per thing.
    fn hint(&self) -> String {
        if let Some(h) = self.modal_hint() {
            return h;
        }
        let key = |c: Cmd| {
            let k = self.keys.text(c);
            if k.is_empty() { tr!("no key", "sem tecla").to_string() } else { k }
        };
        let carrying = matches!(self.tool, Tool::Select | Tool::Door | Tool::Hole) && (self.hover_open.is_some() || self.selected_opening().is_some());
        if self.edit.is_some() {
            use crate::editmesh::{Elem::*, MeshOp};
            use crate::modal::Op;
            let modes = [Vertex, Edge, Face].map(|m| key(Cmd::MeshMode(m))).join(", ");
            let (g, r, s) = (key(Cmd::Do(Op::Move)), key(Cmd::Do(Op::Rotate)), key(Cmd::Do(Op::Scale)));
            let (ext, ins, bev, cut, knife, fill, menu, tab) = (
                key(Cmd::InMesh(Op::Extrude)),
                key(Cmd::InMesh(Op::Inset)),
                key(Cmd::InMesh(Op::Bevel)),
                key(Cmd::InMesh(Op::LoopCut)),
                key(Cmd::InMesh(Op::Knife)),
                key(Cmd::Mesh(MeshOp::Fill)),
                key(Cmd::DeleteMenu),
                key(Cmd::EditMesh),
            );
            trf!(
                "{modes}: vertices, edges, faces · click picks, Shift adds, Alt + click picks the loop · drag moves · {g}, {r}, {s}: move, rotate, scale · {ext} extrude · {ins} inset · {bev} bevel · {cut} loop cut · {knife} knife · {fill} fill · {menu} delete · {tab} finishes",
                "{modes}: vértices, arestas, faces · clique escolhe, Shift soma, Alt + clique pega o laço · arrastar move · {g}, {r}, {s}: mover, girar, escalar · {ext} extrudar · {ins} inset · {bev} chanfro · {cut} corte em anel · {knife} faca · {fill} preencher · {menu} excluir · {tab} conclui"
            )
        } else if carrying {
            tr!(
                "Drag the hole to move it along the wall or onto another wall · the balls change its size · click selects it · Del closes it · Alt ignores it",
                "Arraste o buraco para movê-lo pela parede ou para outra parede · as bolinhas mudam o tamanho · clique seleciona · Del fecha · Alt ignora"
            )
            .to_string()
        } else if self.rising() {
            trf!(
                "Move the mouse to pull the height · click leaves it there · or hold {} and let go of it · Esc or right-click cancels",
                "Mova o mouse para puxar a altura · clique deixa a peça aí · ou segure {} e solte · Esc ou botão direito cancela",
                self.cfg.lift_key
            )
        } else {
            use crate::modal::Op;
            let mut s = self.tool.hint().replace("{key}", &self.cfg.lift_key).replace("{align}", &key(Cmd::Align));
            for (name, c) in [("{move}", Cmd::Do(Op::Move)), ("{turn}", Cmd::Do(Op::Rotate)), ("{scale}", Cmd::Do(Op::Scale)), ("{mesh}", Cmd::EditMesh), ("{wall}", Cmd::ToolWall), ("{less}", Cmd::GridDown), ("{more}", Cmd::GridUp)] {
                s = s.replace(name, &key(c));
            }
            let wheel = self.keys.text(Cmd::BuildWheel);
            if self.tool == Tool::Select && !wheel.is_empty() {
                s = trf!("hold {wheel} for the build wheel · {s}", "segure {wheel} para a roda de construir · {s}");
            }
            s
        }
    }

    /// Counts, frame rate and what is on, over the bottom left corner.
    fn stats(&mut self, ctx: &egui::Context, bottom: f32) {
        let t = self.theme();
        let dt = ctx.input(|i| i.stable_dt).max(1e-4);
        self.shell.frame_t += (dt - self.shell.frame_t) * 0.08;
        let on = |b: bool, s: String| if b { s } else { tr!("off", "desligada").to_string() };
        let n = |v: usize| if v >= 10_000 { format!("{:.1} k", v as f32 / 1000.0) } else { v.to_string() };
        let rows = [
            (Icon::Block, tr!("Parts", "Peças"), n(self.flat.len())),
            (Icon::Face, tr!("Triangles", "Triângulos"), n(self.tris.iter().sum())),
            (Icon::Play, "FPS", format!("{:.0}", 1.0 / self.shell.frame_t)),
            (Icon::Grid, tr!("Grid", "Grade"), on(self.cfg.move_snap_on, format!("{}", self.cfg.move_snap))),
            (Icon::Angle, tr!("Rotation", "Rotação"), on(self.cfg.rot_snap_on, format!("{}°", self.cfg.rot_snap))),
        ];
        float(ctx, t, "island_stats", pos2(EDGE, bottom - GAP), Align2::LEFT_BOTTOM, 8, |ui| {
            for (icon, name, value) in rows {
                let (r, _) = ui.allocate_exact_size(vec2(150.0, 17.0), Sense::hover());
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 7.0, r.center().y), vec2(12.0, 12.0)), icon, t.text_dim);
                ui.painter().text(pos2(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(12.0), t.text_dim);
                ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, value, FontId::proportional(12.0), t.text);
            }
        });
        // The frame rate only means something while frames are being drawn.
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }

    /// Counts at the bottom left and hints at the bottom right.
    fn corners(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let screen = ctx.screen_rect();
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("corners")));
        let pill = |r: Rect| {
            p.rect_filled(r, 8.0, t.panel.gamma_multiply(0.78));
        };
        let total = self.flat.len();
        let sel = self.flat.iter().filter(|f| f.selected).count();
        let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let mut text = plural(total, tr!("part", "peça"), tr!("parts", "peças"));
        if sel > 0 {
            text += &format!(" · {}", plural(sel, tr!("selected", "selecionada"), tr!("selected", "selecionadas")));
        }
        let galley = p.layout_no_wrap(text, FontId::proportional(12.0), t.text_dim);
        let r = Rect::from_min_size(pos2(EDGE, screen.bottom() - EDGE - galley.size().y - 8.0), galley.size() + vec2(16.0, 8.0));
        if r.right() < self.shell.dock.left() || self.shell.dock.bottom() < r.top() {
            pill(r);
            p.galley(r.min + vec2(8.0, 4.0), galley, t.text_dim);
        }
        if self.cfg.show_stats {
            self.stats(ctx, r.top());
        }

        self.shell.hint_h = 0.0;
        // A gesture always says which keys it takes.
        // They would be over the window that is open.
        let window = self.settings.is_some() || self.show_help || self.ambience.is_some() || self.mat_dlg.is_some() || self.export_dlg.is_some();
        if window || (!self.cfg.show_hints && self.modal.is_none()) {
            return;
        }
        let taken = if self.shell.options.is_positive() { self.shell.options.right().max(self.shell.dock.right()) } else { self.shell.dock.right() };
        let room = screen.right() - taken - EDGE - GAP - 16.0;
        if room < 170.0 {
            return;
        }
        // One thing per line reads faster than a paragraph.
        let lines: Vec<String> = self
            .hint()
            .split(" · ")
            .map(|l| {
                let mut c = l.chars();
                c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
            })
            .collect();
        let mut job = egui::text::LayoutJob::simple(lines.join("\n"), FontId::proportional(11.5), t.text_dim, room.min(400.0));
        job.halign = egui::Align::RIGHT;
        let galley = p.layout_job(job);
        let size = galley.size() + vec2(16.0, 8.0);
        let r = Rect::from_min_size(pos2(screen.right() - EDGE - size.x, screen.bottom() - EDGE - size.y), size);
        pill(r);
        // Right-aligned text is laid out to the left of its anchor.
        p.galley(pos2(r.right() - 8.0, r.top() + 4.0), galley, t.text_dim);
        self.shell.hint_h = size.y;
    }
}

/// Picture and name at the start of the bar.
fn bar_title(ui: &mut egui::Ui, t: &Theme, icon: Icon, name: String) {
    let (r, _) = ui.allocate_exact_size(vec2(22.0, 24.0), Sense::hover());
    icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(15.0, 15.0)), icon, t.accent);
    panels::field_label(ui, semi(name, 13.0), None, t.text);
    sep(ui, t);
}

/// One button for each style of wall: a click and it is that one.
fn style_btns(ui: &mut egui::Ui, t: &Theme, now: crate::walls::WallStyle) -> Option<crate::walls::WallStyle> {
    let mut out = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for s in crate::walls::WallStyle::ALL {
            let (r, resp) = ui.allocate_exact_size(vec2(28.0, panels::FIELD_H), Sense::click());
            let on = s == now;
            let bg = if on { t.accent } else if resp.hovered() { t.hover } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(r, 7.0, bg);
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(16.0, 16.0)), s.icon(), if on { t.on_accent } else { t.text });
            if resp.on_hover_text(s.name()).clicked() {
                out = Some(s);
            }
        }
    });
    out
}

/// Color of the piece: a sample that opens the colors and the gradient.
fn piece_color(ui: &mut egui::Ui, t: &Theme, coat: &crate::paint::Coat) -> Option<crate::paint::Pick> {
    panels::field_label(ui, egui::RichText::new(tr!("Color", "Cor")).size(12.0), None, t.text_dim);
    crate::paint::button(ui, t, "piece_color", coat, vec2(34.0, 22.0), true)
}
