//! Interface panels: menus, toolbar, explorer,
//! properties, status bar and windows.

use crate::app::{Act, App, Elem, LeftTab, Tool};
use crate::keys::{self, Cmd, Combo, CMDS};
use crate::presets::{self, Rand};
use crate::camera::View;
use crate::export::Format;
use crate::icons::{self, Icon};
use crate::scene::*;
use crate::theme::{self, Theme};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
use glam::{EulerRot, Quat, Vec3};

const ROW_H: f32 = 22.0;

pub const PALETTE: [[u8; 3]; 16] = [
    [163, 162, 165],
    [202, 203, 209],
    [245, 245, 245],
    [99, 95, 98],
    [44, 44, 48],
    [108, 142, 191],
    [86, 170, 170],
    [122, 176, 122],
    [228, 200, 90],
    [224, 152, 72],
    [196, 84, 84],
    [220, 140, 170],
    [150, 120, 190],
    [140, 105, 80],
    [70, 110, 160],
    [60, 120, 80],
];

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn item(ui: &mut egui::Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
    let clicked = ui.add_enabled(enabled, egui::Button::new(label).shortcut_text(shortcut)).clicked();
    if clicked {
        ui.close_menu();
    }
    clicked
}

/// Toolbar button with a vector icon and a label.
fn tool_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, label: &str, selected: bool, tip: &str) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(12.5), Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 35.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let (bg, fg) = if selected {
        (t.accent, t.on_accent)
    } else if resp.hovered() {
        (t.hover, t.text)
    } else {
        (Color32::TRANSPARENT, t.text)
    };
    let p = ui.painter();
    p.rect_filled(rect, 6.0, bg);
    icons::paint(p, Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - 7.5), vec2(15.0, 15.0)), icon, fg);
    p.galley(pos2(rect.left() + 28.0, rect.center().y - galley.size().y * 0.5), galley, fg);
    resp.on_hover_text(tip).clicked()
}

fn sep(ui: &mut egui::Ui, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 28.0), Sense::hover());
    ui.painter().line_segment([pos2(rect.center().x, rect.top() + 5.0), pos2(rect.center().x, rect.bottom() - 5.0)], Stroke::new(1.0_f32, t.border));
}

fn num(ui: &mut egui::Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f32, suffix: &str) -> egui::Response {
    ui.label(label);
    ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(suffix).max_decimals(2))
}

fn swatch(ui: &mut egui::Ui, t: &Theme, c: [u8; 3], current: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    ui.painter().rect_filled(rect, 4.0, rgb(c));
    if current || resp.hovered() {
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(2.0_f32, if current { t.accent } else { t.text }), StrokeKind::Outside);
    } else {
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0_f32, t.border), StrokeKind::Inside);
    }
    resp.clicked()
}

/// Row with three numbers (X, Y, Z) underlined in the axis colors.
fn xyz_row(ui: &mut egui::Ui, label: &str, v: &mut [f32; 3], range: std::ops::RangeInclusive<f32>, speed: f32, suffix: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([74.0, 20.0], egui::Label::new(egui::RichText::new(label).size(12.5)).halign(egui::Align::LEFT));
        let w = ((ui.available_width() - 12.0) / 3.0).max(36.0);
        for (i, c) in [(0, Color32::from_rgb(229, 72, 77)), (1, Color32::from_rgb(70, 167, 88)), (2, Color32::from_rgb(62, 139, 255))] {
            let r = ui.add_sized([w, 20.0], egui::DragValue::new(&mut v[i]).speed(speed).range(range.clone()).suffix(suffix).max_decimals(2));
            ui.painter().line_segment([r.rect.left_bottom() + vec2(3.0, 0.0), r.rect.right_bottom() - vec2(3.0, 0.0)], Stroke::new(1.5_f32, c));
            changed |= r.changed();
        }
    });
    changed
}

fn section(ui: &mut egui::Ui, t: &Theme, title: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(title).size(11.0).color(t.text_dim).strong());
    ui.add_space(1.0);
}

impl App {
    // ---- top ---------------------------------------------------------------

    pub fn top_panel(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::new().fill(t.panel).inner_margin(egui::Margin::symmetric(8, 5)))
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| self.menus(ui));
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                    self.toolbar(ui);
                });
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| self.options_bar(ui));
                ui.add_space(1.0);
            });
    }

    /// Menu item bound to a command: shows the current shortcut and runs it on click.
    fn mi(&mut self, ui: &mut egui::Ui, label: &str, cmd: Cmd, enabled: bool) {
        let key = self.keys.text(cmd);
        if item(ui, label, &key, enabled) {
            self.run_cmd(cmd);
        }
    }

    fn menus(&mut self, ui: &mut egui::Ui) {
        let has_sel = !self.sel.is_empty();
        ui.menu_button(tr!("File", "Arquivo"), |ui| {
            ui.set_min_width(240.0);
            self.mi(ui, tr!("New", "Novo"), Cmd::New, true);
            self.mi(ui, tr!("Open…", "Abrir…"), Cmd::Open, true);
            self.mi(ui, tr!("Save", "Salvar"), Cmd::Save, true);
            self.mi(ui, tr!("Save As…", "Salvar como…"), Cmd::SaveAs, true);
            ui.separator();
            self.mi(ui, tr!("Export…", "Exportar…"), Cmd::Export, true);
            ui.separator();
            self.mi(ui, tr!("Settings and Shortcuts…", "Configurações e atalhos…"), Cmd::Settings, true);
            ui.separator();
            if item(ui, tr!("Sample Scene", "Cena de exemplo"), "", true) {
                self.acts.push(Act::Demo);
            }
            if item(ui, tr!("Quit", "Sair"), "", true) {
                self.acts.push(Act::Quit);
            }
        });
        ui.menu_button(tr!("Edit", "Editar"), |ui| {
            ui.set_min_width(240.0);
            let (undo, redo) = (self.can_undo(), self.can_redo());
            self.mi(ui, tr!("Undo", "Desfazer"), Cmd::Undo, undo);
            self.mi(ui, tr!("Redo", "Refazer"), Cmd::Redo, redo);
            ui.separator();
            if item(ui, tr!("Cut", "Recortar"), "Ctrl+X", has_sel) {
                self.acts.push(Act::Cut);
            }
            if item(ui, tr!("Copy", "Copiar"), "Ctrl+C", has_sel) {
                self.acts.push(Act::Copy);
            }
            if item(ui, tr!("Paste", "Colar"), "Ctrl+V", !self.clipboard.is_empty()) {
                self.acts.push(Act::Paste);
            }
            self.mi(ui, tr!("Duplicate", "Duplicar"), Cmd::Duplicate, has_sel);
            self.mi(ui, tr!("Delete", "Excluir"), Cmd::Delete, has_sel);
            self.mi(ui, tr!("Select All", "Selecionar tudo"), Cmd::SelectAll, true);
            ui.separator();
            self.selection_items(ui);
        });
        ui.menu_button(tr!("View", "Exibir"), |ui| {
            ui.set_min_width(220.0);
            let toggle = self.keys.text(Cmd::ToggleView);
            let views = [
                (View::Persp, tr!("3D View", "Vista 3D"), toggle.clone()),
                (View::Top, tr!("Plan (top-down)", "Planta (de cima)"), toggle),
                (View::Front, tr!("Front", "Frente"), self.keys.text(Cmd::ViewFront)),
                (View::Side, tr!("Side", "Lado"), self.keys.text(Cmd::ViewSide)),
            ];
            for (v, label, key) in views {
                if ui.add(egui::Button::new(label).shortcut_text(key).selected(self.cam.view == v)).clicked() {
                    self.acts.push(Act::View(v));
                    ui.close_menu();
                }
            }
            ui.separator();
            self.mi(ui, tr!("Focus on Selection", "Focar na seleção"), Cmd::Focus, true);
            let mut changed = ui.checkbox(&mut self.cfg.show_grid, tr!("Ground grid", "Grade do chão")).changed();
            changed |= ui.checkbox(&mut self.cfg.tex_grid, tr!("Grid texture on parts", "Textura de grade nas peças")).changed();
            if changed {
                self.cfg.save();
            }
        });
        ui.menu_button(tr!("Theme", "Tema"), |ui| {
            for (i, th) in theme::THEMES.iter().enumerate() {
                if ui.radio(self.theme == i, th.display_name()).clicked() {
                    self.acts.push(Act::Theme(i));
                    ui.close_menu();
                }
            }
        });
        ui.menu_button(tr!("Help", "Ajuda"), |ui| {
            ui.set_min_width(220.0);
            self.mi(ui, tr!("Controls and Shortcuts", "Controles e atalhos"), Cmd::Help, true);
            self.mi(ui, tr!("Edit Shortcuts…", "Editar atalhos…"), Cmd::Settings, true);
        });
    }

    /// Menu items that act on the selection (Edit menu and context menus).
    pub fn selection_items(&mut self, ui: &mut egui::Ui) {
        let has_sel = !self.sel.is_empty();
        let single = if self.sel.len() == 1 { self.scene.get(self.sel[0]).map(|n| (self.sel[0], n)) } else { None };
        let is_model = single.as_ref().map_or(false, |(_, n)| matches!(n.kind, Kind::Model));
        let single_id = single.as_ref().map(|(id, _)| *id);
        if let Some(id) = single_id {
            if item(ui, tr!("Rename", "Renomear"), &self.keys.text(Cmd::Rename), true) {
                self.acts.push(Act::Rename(id));
            }
            if is_model && item(ui, tr!("Edit Inside Model", "Editar dentro do modelo"), &self.keys.text(Cmd::Confirm), true) {
                self.acts.push(Act::EnterModel(id));
            }
        }
        if self.edit_root != ROOT && item(ui, tr!("Exit Model", "Sair do modelo"), &self.keys.text(Cmd::Cancel), true) {
            self.acts.push(Act::ExitModel);
        }
        self.mi(ui, tr!("Group as Model", "Agrupar como modelo"), Cmd::GroupModel, has_sel);
        self.mi(ui, tr!("Group into Folder", "Agrupar em pasta"), Cmd::GroupFolder, has_sel);
        self.mi(ui, tr!("Ungroup", "Desagrupar"), Cmd::Ungroup, has_sel);
        self.mi(ui, tr!("Save as Preset", "Salvar como preset"), Cmd::SavePreset, has_sel);
        ui.separator();
        self.mi(ui, tr!("Union", "Unir"), Cmd::Union, has_sel);
        self.mi(ui, tr!("Negate (cutting part)", "Negar (peça de corte)"), Cmd::Negate, has_sel);
        self.mi(ui, tr!("Separate Union", "Separar união"), Cmd::Separate, has_sel);
        ui.separator();
        self.mi(ui, tr!("Edit Mesh", "Editar malha"), Cmd::EditMesh, has_sel);
        self.mi(ui, tr!("Rotate 90°", "Girar 90°"), Cmd::RotateY, has_sel);
        self.mi(ui, tr!("Tilt 90°", "Inclinar 90°"), Cmd::Tilt, has_sel);
    }

    /// Tooltip with the current shortcut in parentheses.
    fn tip(&self, text: &str, cmd: Cmd) -> String {
        let k = self.keys.text(cmd);
        if k.is_empty() {
            text.to_string()
        } else {
            format!("{text} ({k})")
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let tools: [(Tool, Icon, &str, &str, Cmd); 4] = [
            (Tool::Select, Icon::Select, tr!("Select", "Selecionar"), tr!("Select and drag parts", "Selecionar e arrastar peças"), Cmd::ToolSelect),
            (Tool::Move, Icon::Move, tr!("Move", "Mover"), tr!("Move along the axes", "Mover nos eixos"), Cmd::ToolMove),
            (Tool::Scale, Icon::Scale, tr!("Scale", "Escala"), tr!("Resize", "Redimensionar"), Cmd::ToolScale),
            (Tool::Rotate, Icon::Rotate, tr!("Rotate", "Girar"), tr!("Rotate", "Girar"), Cmd::ToolRotate),
        ];
        let editing = self.edit.is_some();
        for (tool, icon, label, tip, cmd) in tools {
            if tool_btn(ui, t, icon, label, self.tool == tool && !editing, &self.tip(tip, cmd)) {
                self.exit_edit();
                self.acts.push(Act::Tool(tool));
            }
        }
        sep(ui, t);
        let layout: [(Tool, Icon, &str, &str, Cmd); 9] = [
            (Tool::Block, Icon::Block, tr!("Block", "Bloco"), tr!("Draw a block on the ground, on top of a part or on a wall", "Desenhar um bloco no chão, sobre uma peça ou numa parede"), Cmd::ToolBlock),
            (Tool::Wall, Icon::Wall, tr!("Wall", "Parede"), tr!("Draw walls point by point", "Desenhar paredes ponto a ponto"), Cmd::ToolWall),
            (Tool::Room, Icon::Room, tr!("Room", "Sala"), tr!("Draw a room with four walls", "Desenhar uma sala com quatro paredes"), Cmd::ToolRoom),
            (Tool::Floor, Icon::Floor, tr!("Floor", "Piso"), tr!("Draw a floor", "Desenhar um piso"), Cmd::ToolFloor),
            (Tool::Stairs, Icon::Stairs, tr!("Stairs", "Escada"), tr!("Draw stairs", "Desenhar uma escada"), Cmd::ToolStairs),
            (Tool::Ramp, Icon::Ramp, tr!("Ramp", "Rampa"), tr!("Draw a ramp", "Desenhar uma rampa"), Cmd::ToolRamp),
            (Tool::Pillar, Icon::Pillar, tr!("Pillar", "Pilar"), tr!("Place pillars", "Colocar pilares"), Cmd::ToolPillar),
            (Tool::Door, Icon::Door, tr!("Door", "Porta"), tr!("Cut a door in a wall", "Abrir uma porta numa parede"), Cmd::ToolDoor),
            (Tool::Window, Icon::Window, tr!("Window", "Janela"), tr!("Cut a window anywhere on a wall, floor or ceiling", "Abrir uma janela em qualquer ponto de uma parede, piso ou teto"), Cmd::ToolWindow),
        ];
        for (tool, icon, label, tip, cmd) in layout {
            if tool_btn(ui, t, icon, label, self.tool == tool, &self.tip(tip, cmd)) {
                self.acts.push(Act::Tool(tool));
            }
        }
        sep(ui, t);
        let actions: [(Icon, &str, &str, Cmd); 6] = [
            (Icon::Union, tr!("Union", "Unir"), tr!("Merges the selected parts into one; negative parts are subtracted", "Mescla as peças selecionadas numa só; peças negativas são subtraídas"), Cmd::Union),
            (Icon::Negate, tr!("Negate", "Negar"), tr!("Turns the part into a negative (cutting) part to use with Union", "Transforma a peça em peça de corte para usar com Unir"), Cmd::Negate),
            (Icon::Separate, tr!("Separate", "Separar"), tr!("Undoes a union, bringing back the original parts", "Desfaz uma união, devolvendo as peças originais"), Cmd::Separate),
            (Icon::Model, tr!("Model", "Modelo"), tr!("Groups the selection into a model", "Agrupa a seleção num modelo"), Cmd::GroupModel),
            (Icon::Folder, tr!("Folder", "Pasta"), tr!("Groups the selection into a folder", "Agrupa a seleção numa pasta"), Cmd::GroupFolder),
            (Icon::Ungroup, tr!("Ungroup", "Desagrupar"), tr!("Undoes the model or folder", "Desfaz o modelo ou a pasta"), Cmd::Ungroup),
        ];
        for (k, (icon, label, tip, cmd)) in actions.into_iter().enumerate() {
            if k == 3 {
                sep(ui, t);
            }
            if tool_btn(ui, t, icon, label, false, &self.tip(tip, cmd)) {
                self.run_cmd(cmd);
            }
        }
        sep(ui, t);
        if tool_btn(
            ui,
            t,
            Icon::Mesh,
            tr!("Edit Mesh", "Editar malha"),
            editing,
            &self.tip(tr!("Move the part's vertices, edges and faces", "Mover vértices, arestas e faces da peça"), Cmd::EditMesh),
        ) {
            self.acts.push(Act::EditMesh);
        }
        sep(ui, t);
        let stamping = self.tool == Tool::Stamp;
        if tool_btn(
            ui,
            t,
            Icon::Preset,
            "Presets",
            stamping,
            tr!(
                "Saved structures to place with one click; opens the Presets tab",
                "Estruturas salvas para colocar com um clique; abre a aba Presets"
            ),
        ) {
            self.left_tab = LeftTab::Presets;
        }
    }

    fn options_bar(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let mut cfg_changed = false;
        if let Some(edit) = &mut self.edit {
            ui.label(egui::RichText::new(tr!("Edit Mesh", "Editar malha")).color(t.accent).strong());
            for (m, label) in [(Elem::Vertex, tr!("Vertices", "Vértices")), (Elem::Edge, tr!("Edges", "Arestas")), (Elem::Face, tr!("Faces", "Faces"))] {
                if ui.selectable_label(edit.mode == m, label).clicked() && edit.mode != m {
                    edit.mode = m;
                    edit.elems.clear();
                }
            }
            if ui.button(tr!("Done", "Concluir")).clicked() {
                self.acts.push(Act::EditMesh);
            }
            ui.separator();
        } else if self.tool.is_layout() {
            let p = &mut self.params;
            let tool = self.tool;
            if matches!(tool, Tool::Block | Tool::Wall | Tool::Room | Tool::Stairs | Tool::Ramp | Tool::Pillar) {
                num(ui, tr!("Height", "Altura"), &mut p.height, 0.1..=500.0, 0.25, "");
            }
            if matches!(tool, Tool::Wall | Tool::Room) {
                num(ui, tr!("Thickness", "Espessura"), &mut p.thickness, 0.1..=50.0, 0.1, "");
            }
            if matches!(tool, Tool::Floor) || (tool == Tool::Room && (p.room_floor || p.room_ceiling)) {
                num(ui, tr!("Floor thickness", "Espessura do piso"), &mut p.floor, 0.1..=50.0, 0.1, "");
            }
            match tool {
                Tool::Wall => {
                    ui.checkbox(&mut p.extend, tr!("Close corners", "Fechar cantos"));
                }
                Tool::Room => {
                    ui.checkbox(&mut p.room_floor, tr!("Floor", "Piso"));
                    ui.checkbox(&mut p.room_ceiling, tr!("Ceiling", "Teto"));
                }
                Tool::Stairs => {
                    num(ui, tr!("Step", "Degrau"), &mut p.step, 0.1..=20.0, 0.05, "");
                }
                Tool::Pillar => {
                    num(ui, tr!("Side", "Lado"), &mut p.pillar, 0.1..=100.0, 0.1, "");
                }
                Tool::Door => {
                    num(ui, tr!("Width", "Largura"), &mut p.door_w, 0.5..=100.0, 0.25, "");
                    num(ui, tr!("Height", "Altura"), &mut p.door_h, 0.5..=100.0, 0.25, "");
                }
                Tool::Window => {
                    num(ui, tr!("Width", "Largura"), &mut p.win_w, 0.5..=100.0, 0.25, "");
                    num(ui, tr!("Height", "Altura"), &mut p.win_h, 0.5..=100.0, 0.25, "");
                    ui.checkbox(&mut p.win_fixed, tr!("Fixed sill", "Peitoril fixo"))
                        .on_hover_text(tr!(
                            "Off: the window goes where you click. On: always at the sill height.",
                            "Desligado: a janela fica onde você clicar. Ligado: sempre na altura do peitoril."
                        ));
                    if p.win_fixed {
                        num(ui, tr!("Sill", "Peitoril"), &mut p.win_sill, 0.0..=100.0, 0.25, "");
                    }
                }
                Tool::Stamp => {
                    let name = self.preset_sel.and_then(|i| self.presets.get(i)).map_or(String::new(), |p| p.name.clone());
                    ui.label(egui::RichText::new(format!("Preset: {name}")).color(t.accent).strong());
                    if ui.button(tr!("Rotate 90°", "Girar 90°")).on_hover_text(self.keys.text(Cmd::RotateY)).clicked() {
                        self.stamp_yaw = (self.stamp_yaw + 1) % 4;
                    }
                    if ui
                        .button(tr!("Reroll", "Sortear de novo"))
                        .on_hover_text(tr!("Rolls another combination of rotation, size and color", "Sorteia outra combinação de rotação, tamanho e cor"))
                        .clicked()
                    {
                        self.stamp_seed = presets::next_seed(self.stamp_seed);
                    }
                }
                _ => {}
            }
            let p = &mut self.params;
            if !matches!(tool, Tool::Door | Tool::Window) {
                num(ui, tr!("Level Y", "Nível Y"), &mut p.base_y, -1000.0..=1000.0, 0.5, "")
                    .on_hover_text(tr!(
                        "Height at which the floor plan is drawn. In the 3D view, drawing on top of a part uses its height.",
                        "Altura em que a planta é desenhada. Na vista 3D, desenhar sobre o topo de uma peça usa a altura dela."
                    ));
                if tool != Tool::Stamp {
                    ui.label(tr!("Color", "Cor"));
                    ui.color_edit_button_srgb(&mut p.color);
                }
            }
            ui.separator();
        }
        cfg_changed |= ui
            .checkbox(&mut self.cfg.move_snap_on, tr!("Grid", "Grade"))
            .on_hover_text(tr!("Snap movement to the grid", "Encaixar movimentos na grade")).changed();
        cfg_changed |= ui
            .add(egui::DragValue::new(&mut self.cfg.move_snap).range(0.05..=64.0).speed(0.05).suffix(" studs").max_decimals(2))
            .changed();
        cfg_changed |= ui
            .checkbox(&mut self.cfg.rot_snap_on, tr!("Angle", "Ângulo"))
            .on_hover_text(tr!("Snap rotations", "Encaixar rotações")).changed();
        cfg_changed |= ui.add(egui::DragValue::new(&mut self.cfg.rot_snap).range(1.0..=90.0).speed(0.5).suffix("°")).changed();
        cfg_changed |= ui
            .checkbox(&mut self.cfg.collide, tr!("Collide", "Encostar"))
            .on_hover_text(tr!(
                "While dragging, the part stops flush against its neighbours (walls, sides, ground) instead of passing through them",
                "Ao arrastar, a peça para rente às vizinhas (paredes, laterais, chão) em vez de atravessá-las"
            ))
            .changed();
        if cfg_changed {
            self.cfg.save();
        }
    }

    // ---- status bar --------------------------------------------------------

    pub fn status_bar(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::new().fill(t.panel).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let total = self.flat.len();
                        let sel = self.flat.iter().filter(|f| f.selected).count();
                        let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
                        let text = format!(
                            "{} · {}",
                            plural(total, tr!("part", "peça"), tr!("parts", "peças")),
                            plural(sel, tr!("selected", "selecionada"), tr!("selected", "selecionadas"))
                        );
                        ui.label(egui::RichText::new(text).size(12.0).color(t.text_dim));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let hint = if self.edit.is_some() {
                                tr!(
                                    "Click vertices, edges or faces and drag the arrows to shape the part · Shift adds · Esc finishes",
                                    "Clique em vértices, arestas ou faces e arraste as setas para moldar a peça · Shift soma · Esc conclui"
                                )
                                .to_string()
                            } else {
                                self.tool.hint().replace("{key}", &self.cfg.lift_key)
                            };
                            ui.add(egui::Label::new(egui::RichText::new(hint).size(12.0).color(t.text_dim)).truncate());
                        });
                    });
                });
            });
    }

    // ---- explorer ----------------------------------------------------------

    fn collect_rows(&self, id: Id, depth: usize, out: &mut Vec<(Id, usize)>) {
        for c in &self.scene.node(id).children {
            out.push((*c, depth));
            if self.expanded.contains(c) {
                self.collect_rows(*c, depth + 1, out);
            }
        }
    }

    fn search_rows(&self, id: Id, needle: &str, out: &mut Vec<(Id, usize)>) {
        for c in &self.scene.node(id).children {
            if self.scene.node(*c).name.to_lowercase().contains(needle) {
                out.push((*c, 0));
            }
            self.search_rows(*c, needle, out);
        }
    }

    pub fn explorer_panel(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        egui::SidePanel::left("explorer")
            .resizable(true)
            .default_width(230.0)
            .width_range(170.0..=460.0)
            .frame(egui::Frame::new().fill(t.panel).inner_margin(egui::Margin::same(8)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (tab, label) in [(LeftTab::Explorer, tr!("Explorer", "Explorador")), (LeftTab::Presets, "Presets")] {
                        if ui.selectable_label(self.left_tab == tab, label).clicked() {
                            self.left_tab = tab;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.left_tab == LeftTab::Explorer && ui.small_button(tr!("+ Folder", "+ Pasta")).on_hover_text(tr!("New empty folder", "Nova pasta vazia")).clicked() {
                            self.push_undo();
                            let parent = self.insert_parent();
                            let id = self.scene.add(parent, None, tr!("Folder", "Pasta"), Kind::Folder);
                            self.set_sel(vec![id]);
                            self.touch();
                            self.acts.push(Act::Rename(id));
                        }
                    });
                });
                if self.left_tab == LeftTab::Presets {
                    self.presets_tab(ui);
                    return;
                }
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(tr!("Search…", "Buscar…")).desired_width(f32::INFINITY));
                ui.add_space(2.0);

                let mut rows = Vec::new();
                let needle = self.search.trim().to_lowercase();
                if needle.is_empty() {
                    self.collect_rows(ROOT, 0, &mut rows);
                } else {
                    self.search_rows(ROOT, &needle, &mut rows);
                }
                ui.spacing_mut().item_spacing.y = 1.0;
                let out = egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW_H, rows.len(), |ui, range| {
                    for i in range {
                        let (id, depth) = rows[i];
                        if self.scene.exists(id) {
                            self.explorer_row(ui, id, depth, &rows);
                        }
                    }
                    if rows.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(if needle.is_empty() {
                                tr!("Empty scene. Pick a layout tool and draw in the viewport.", "Cena vazia. Escolha uma ferramenta de layout e desenhe na viewport.")
                            } else {
                                tr!("Nothing found.", "Nada encontrado.")
                            })
                            .color(t.text_dim),
                        );
                    }
                });
                // Dropping on empty space moves the item back to the root.
                let below = Rect::from_min_max(pos2(out.inner_rect.left(), out.inner_rect.top() + out.content_size.y), out.inner_rect.max);
                if below.height() > 4.0 {
                    let resp = ui.interact(below, ui.id().with("explorer_bg"), Sense::click());
                    if resp.clicked() {
                        self.set_sel(Vec::new());
                    }
                    if let Some(p) = resp.dnd_release_payload::<Id>() {
                        self.drop_nodes(*p, ROOT);
                    }
                }
            });
    }

    // ---- presets -----------------------------------------------------------

    fn presets_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let now = ui.input(|i| i.time);
        let has_sel = !self.sel.is_empty();
        if ui
            .add_enabled(has_sel, egui::Button::new(tr!("+ Save selection as preset", "+ Salvar seleção como preset")).min_size(vec2(ui.available_width(), 26.0)))
            .on_hover_text(self.tip(
                tr!(
                    "Saves the selected parts or model so they can be placed again with one click",
                    "Guarda as peças ou o modelo selecionado para colocar de novo com um clique"
                ),
                Cmd::SavePreset,
            ))
            .on_disabled_hover_text(tr!("Select parts or a model in the scene first", "Selecione peças ou um modelo na cena primeiro"))
            .clicked()
        {
            self.acts.push(Act::SavePreset);
        }
        ui.add_space(3.0);

        let (mut delete, mut update, mut dup) = (None, None, None);
        let list_h = if self.preset_sel.is_some() { (ui.available_height() * 0.42).max(96.0) } else { ui.available_height() };
        egui::ScrollArea::vertical().id_salt("preset_list").max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for i in 0..self.presets.len() {
                let p = &self.presets[i];
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                let chosen = self.preset_sel == Some(i);
                let active = chosen && self.tool == Tool::Stamp;
                let pt = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                let (bg, fg, dim) = if active {
                    (t.accent, t.on_accent, t.on_accent.gamma_multiply(0.8))
                } else if resp.hovered() || chosen {
                    (t.hover, t.text, t.text_dim)
                } else {
                    (t.widget, t.text, t.text_dim)
                };
                pt.rect_filled(rect, 6.0, bg);
                if chosen && !active {
                    pt.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, t.accent), StrokeKind::Inside);
                }
                let chip = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - 9.0), vec2(18.0, 18.0));
                pt.rect_filled(chip, 4.0, rgb(p.color()));
                pt.rect_stroke(chip, 4.0, Stroke::new(1.0_f32, Color32::from_black_alpha(90)), StrokeKind::Inside);
                let size = p.size();
                let n = p.count();
                let mut info = trf!(
                    "{} part{} · {:.0}×{:.0}×{:.0}",
                    "{} peça{} · {:.0}×{:.0}×{:.0}",
                    n,
                    if n == 1 { "" } else { "s" },
                    size.x,
                    size.y,
                    size.z
                );
                if p.rand != Rand::default() {
                    info += tr!(" · varies", " · varia");
                }
                pt.text(pos2(rect.left() + 34.0, rect.top() + 11.0), Align2::LEFT_CENTER, &p.name, FontId::proportional(13.0), fg);
                pt.text(pos2(rect.left() + 34.0, rect.top() + 26.0), Align2::LEFT_CENTER, info, FontId::proportional(11.0), dim);
                if resp.clicked() {
                    self.acts.push(Act::Stamp(i));
                }
                resp.on_hover_text(tr!("Click to pick it, then click in the scene to place it", "Clique para escolher e depois clique na cena para colocar")).context_menu(|ui| {
                    ui.set_min_width(200.0);
                    if item(ui, tr!("Place in Scene", "Colocar na cena"), "", true) {
                        self.acts.push(Act::Stamp(i));
                    }
                    if item(ui, tr!("Update with Selection", "Atualizar com a seleção"), "", has_sel) {
                        update = Some(i);
                    }
                    if item(ui, tr!("Duplicate", "Duplicar"), "", true) {
                        dup = Some(i);
                    }
                    if item(ui, tr!("Delete", "Excluir"), "", true) {
                        delete = Some(i);
                    }
                });
            }
            if self.presets.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(tr!(
                        "No presets yet. Select a part or a model in the scene and click \"Save selection as preset\".",
                        "Nenhum preset ainda. Selecione uma peça ou um modelo na cena e clique em \"Salvar seleção como preset\"."
                    ))
                        .color(t.text_dim),
                );
            }
        });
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
        }

        let Some(i) = self.preset_sel.filter(|i| *i < self.presets.len()) else { return };
        ui.separator();
        let mut changed = false;
        let mut place = false;
        let mut reroll = false;
        egui::ScrollArea::vertical().id_salt("preset_props").auto_shrink([false, false]).show(ui, |ui| {
            let p = &mut self.presets[i];
            section(ui, t, tr!("NAME", "NOME"));
            changed |= ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(f32::INFINITY)).changed();

            let r = &mut p.rand;
            section(ui, t, tr!("RANDOM ROTATION", "ROTAÇÃO SORTEADA"));
            changed |= xyz_row(ui, tr!("Up to ±", "Até ±"), &mut r.rot, 0.0..=180.0, 1.0, "°");
            ui.horizontal(|ui| {
                ui.add_sized([74.0, 20.0], egui::Label::new(egui::RichText::new(tr!("Step", "Passo")).size(12.5)).halign(egui::Align::LEFT));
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
                ui.horizontal(|ui| {
                    ui.add_sized([74.0, 20.0], egui::Label::new(egui::RichText::new(tr!("From / to", "De / até")).size(12.5)).halign(egui::Align::LEFT));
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
                    tr!(
                        "How far the color can turn around the color wheel (180° = any color)",
                        "Quanto a cor pode girar no círculo de cores (180° = qualquer cor)"
                    ),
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
                ui.horizontal(|ui| {
                    ui.add_sized([74.0, 20.0], egui::Label::new(egui::RichText::new(label).size(12.5)).halign(egui::Align::LEFT));
                    changed |= ui.add(egui::DragValue::new(v).range(0.0..=max).speed(speed).suffix(suffix).max_decimals(2)).on_hover_text(tip).changed();
                });
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::Button::new(egui::RichText::new(tr!("Place in scene", "Colocar na cena")).color(t.on_accent)).fill(t.accent).stroke(Stroke::NONE)).clicked() {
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

    fn explorer_row(&mut self, ui: &mut egui::Ui, id: Id, depth: usize, rows: &[(Id, usize)]) {
        let t = self.theme();
        let node = self.scene.node(id);
        let name = node.name.clone();
        let has_children = !node.children.is_empty();
        let (visible, locked) = (node.visible, node.locked);
        let kind = node.kind.clone();
        let selected = self.sel.contains(&id);
        let in_edit = self.edit_root == id && id != ROOT;

        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click_and_drag());
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if selected {
            p.rect_filled(rect, 4.0, t.accent);
        } else if resp.hovered() {
            p.rect_filled(rect, 4.0, t.hover);
        }
        if resp.dnd_hover_payload::<Id>().is_some() && resp.contains_pointer() {
            p.rect_stroke(rect, 4.0, Stroke::new(1.5_f32, t.accent), StrokeKind::Inside);
        }
        let fg = if selected {
            t.on_accent
        } else if !visible {
            t.text_dim
        } else {
            t.text
        };

        let mut x = rect.left() + 4.0 + depth as f32 * 14.0;
        let cy = rect.center().y;
        let arrow = Rect::from_min_size(pos2(x, rect.top()), vec2(15.0, ROW_H));
        if has_children {
            let c = arrow.center();
            let pts = if self.expanded.contains(&id) {
                vec![pos2(c.x - 4.0, c.y - 2.0), pos2(c.x + 4.0, c.y - 2.0), pos2(c.x, c.y + 3.5)]
            } else {
                vec![pos2(c.x - 2.0, c.y - 4.0), pos2(c.x + 3.5, c.y), pos2(c.x - 2.0, c.y + 4.0)]
            };
            p.add(egui::Shape::convex_polygon(pts, fg.gamma_multiply(0.8), Stroke::NONE));
        }
        x += 17.0;
        let ir = Rect::from_center_size(pos2(x + 7.0, cy), vec2(13.0, 13.0));
        match &kind {
            Kind::Folder => icons::paint(&p, ir, Icon::Folder, if selected { fg } else { Color32::from_rgb(226, 178, 84) }),
            Kind::Model => icons::paint(&p, ir, Icon::Model, if selected { fg } else { t.accent }),
            Kind::Part(part) => {
                let c = rgb(part.color);
                if part.negative {
                    p.rect_stroke(ir.shrink(1.0), 2.0, Stroke::new(1.5_f32, Color32::from_rgb(235, 90, 90)), StrokeKind::Inside);
                } else if let Shape::Wedge = part.shape {
                    p.add(egui::Shape::convex_polygon(vec![ir.left_bottom(), ir.right_bottom(), ir.right_top()], c, Stroke::NONE));
                } else {
                    p.rect_filled(ir.shrink(0.5), 3.0, c);
                    if selected {
                        p.rect_stroke(ir.shrink(0.5), 3.0, Stroke::new(1.0_f32, t.on_accent), StrokeKind::Inside);
                    }
                    if part.merged.is_some() {
                        p.circle_filled(ir.center(), 2.5, t.panel);
                    }
                }
            }
        }
        x += 20.0;

        let eye = Rect::from_center_size(pos2(rect.right() - 12.0, cy), vec2(18.0, 18.0));
        let mut rename = self.renaming.take();
        if let Some(r) = rename.as_mut().filter(|r| r.id == id) {
            let field = Rect::from_min_max(pos2(x - 3.0, rect.top() + 1.0), pos2(rect.right() - 4.0, rect.bottom() - 1.0));
            let te = ui.put(field, egui::TextEdit::singleline(&mut r.text).font(FontId::proportional(13.0)));
            if r.focus {
                te.request_focus();
                r.focus = false;
                // start with the whole name selected: typing replaces it
                let mut st = egui::TextEdit::load_state(ui.ctx(), te.id).unwrap_or_default();
                let end = egui::text::CCursor::new(r.text.chars().count());
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
                st.store(ui.ctx(), te.id);
            } else if te.lost_focus() {
                let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                let text = r.text.trim().to_string();
                if !cancel && !text.is_empty() && text != name {
                    self.push_undo();
                    self.scene.node_mut(id).name = text;
                    self.modified = true;
                }
                rename = None;
            }
        } else {
            let label = if in_edit { trf!("{name}  (editing)", "{name}  (editando)") } else { name };
            p.text(pos2(x, cy), Align2::LEFT_CENTER, label, FontId::proportional(13.0), fg);
            if !visible || resp.hovered() {
                if visible {
                    p.circle_filled(eye.center(), 3.5, fg.gamma_multiply(0.75));
                } else {
                    p.circle_stroke(eye.center(), 3.5, Stroke::new(1.3_f32, fg));
                }
            }
            if locked {
                let c = pos2(rect.right() - 30.0, cy);
                p.rect_filled(Rect::from_center_size(pos2(c.x, c.y + 2.0), vec2(8.0, 6.0)), 1.0, fg.gamma_multiply(0.8));
                p.circle_stroke(pos2(c.x, c.y - 1.5), 2.6, Stroke::new(1.2_f32, fg.gamma_multiply(0.8)));
            }
        }
        self.renaming = rename;

        let click_pos = resp.interact_pointer_pos();
        if resp.clicked() {
            let pos = click_pos.unwrap_or(rect.center());
            if has_children && arrow.contains(pos) {
                if !self.expanded.remove(&id) {
                    self.expanded.insert(id);
                }
            } else if eye.contains(pos) {
                self.push_undo();
                let n = self.scene.node_mut(id);
                n.visible = !n.visible;
                self.touch();
            } else {
                self.explorer_select(ui, id, rows);
            }
        }
        let dpos = click_pos.unwrap_or(rect.center());
        // only rename if the row was already selected (avoids renaming when quickly clicking different rows)
        if resp.double_clicked() && selected && !arrow.contains(dpos) && !eye.contains(dpos) {
            self.acts.push(Act::Rename(id));
        }
        if resp.secondary_clicked() && !selected {
            self.explorer_pick(vec![id]);
        }
        resp.context_menu(|ui| {
            ui.set_min_width(220.0);
            self.selection_items(ui);
            ui.separator();
            if item(ui, tr!("Duplicate", "Duplicar"), "Ctrl+D", true) {
                self.acts.push(Act::Duplicate);
            }
            if item(ui, if visible { tr!("Hide", "Ocultar") } else { tr!("Show", "Mostrar") }, "", true) {
                self.set_flag(|n| n.visible = !visible);
            }
            if item(ui, if locked { tr!("Unlock", "Destravar") } else { tr!("Lock", "Travar") }, "", true) {
                self.set_flag(|n| n.locked = !locked);
            }
            if item(ui, tr!("Delete", "Excluir"), "Del", true) {
                self.acts.push(Act::Delete);
            }
        });
        resp.dnd_set_drag_payload(id);
        if let Some(payload) = resp.dnd_release_payload::<Id>() {
            self.drop_nodes(*payload, id);
        }
    }

    /// Applies a visibility/lock change to all selected nodes.
    fn set_flag(&mut self, f: impl Fn(&mut Node)) {
        self.push_undo();
        for id in self.sel.clone() {
            if self.scene.exists(id) {
                f(self.scene.node_mut(id));
            }
        }
        self.touch();
    }

    /// Sets the selection from the explorer, leaving editing modes that no longer apply.
    fn explorer_pick(&mut self, ids: Vec<Id>) {
        if self.edit_root != ROOT && ids.iter().any(|id| !self.scene.is_ancestor(self.edit_root, *id) || *id == self.edit_root) {
            self.edit_root = ROOT;
        }
        if self.edit.as_ref().map_or(false, |e| ids != [e.part]) {
            self.exit_edit();
        }
        self.set_sel(ids);
    }

    fn explorer_select(&mut self, ui: &egui::Ui, id: Id, rows: &[(Id, usize)]) {
        let mods = ui.input(|i| i.modifiers);
        let mut sel = self.sel.clone();
        let pos = |x: Id| rows.iter().position(|r| r.0 == x);
        if let (true, Some(a), Some(b)) = (mods.shift, self.last_row.and_then(pos), pos(id)) {
            if !mods.command {
                sel.clear();
            }
            for r in &rows[a.min(b)..=a.max(b)] {
                if !sel.contains(&r.0) {
                    sel.push(r.0);
                }
            }
        } else if mods.command {
            if sel.contains(&id) {
                sel.retain(|s| *s != id);
            } else {
                sel.push(id);
            }
            self.last_row = Some(id);
        } else {
            sel = vec![id];
            self.last_row = Some(id);
        }
        self.explorer_pick(sel);
    }

    /// Drag and drop in the explorer: into folders/models or right after a part.
    fn drop_nodes(&mut self, dragged: Id, target: Id) {
        let moving = if self.sel.contains(&dragged) { self.scene.top_level(&self.sel) } else { vec![dragged] };
        let moving: Vec<Id> = moving
            .into_iter()
            .filter(|m| self.scene.exists(*m) && *m != target && !self.scene.is_ancestor(*m, target))
            .collect();
        if moving.is_empty() || !self.scene.exists(target) {
            return;
        }
        self.push_undo();
        let into = self.scene.node(target).is_container();
        for m in moving.into_iter().rev() {
            if into {
                self.scene.reparent(m, target, None);
            } else {
                let parent = self.scene.node(target).parent;
                self.scene.reparent(m, parent, None);
                let ti = self.scene.index_in_parent(target);
                self.scene.reparent(m, parent, Some(ti + 1));
            }
        }
        if into && target != ROOT {
            self.expanded.insert(target);
        }
        self.touch();
    }

    // ---- properties --------------------------------------------------------

    fn begin_prop_edit(&mut self) {
        if !self.prop_session {
            self.push_undo();
            self.prop_session = true;
        }
    }

    pub fn properties_panel(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        egui::SidePanel::right("props")
            .resizable(true)
            .default_width(248.0)
            .width_range(210.0..=420.0)
            .frame(egui::Frame::new().fill(t.panel).inner_margin(egui::Margin::same(8)))
            .show(ctx, |ui| {
                ui.label(egui::RichText::new(tr!("Properties", "Propriedades")).color(ui.visuals().text_color()).strong());
                ui.add_space(2.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.properties(ui));
            });
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let sel: Vec<Id> = self.sel.iter().copied().filter(|id| self.scene.exists(*id)).collect();
        if sel.is_empty() {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tr!("Nothing selected.", "Nada selecionado.")).color(t.text_dim));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tr!(
                    "Use the layout tools to draw blocks, walls and rooms. Then select a part to adjust its name, color, position and size.",
                    "Use as ferramentas de layout para desenhar blocos, paredes e salas. Depois selecione uma peça para ajustar nome, cor, posição e tamanho.",
                ))
                .color(t.text_dim)
                .size(12.0),
            );
            return;
        }
        let parts = self.selected_parts();
        let single = if sel.len() == 1 { Some(sel[0]) } else { None };

        // Name and kind
        if let Some(id) = single {
            let node = self.scene.node(id);
            let kind_label = match &node.kind {
                Kind::Folder => tr!("Folder", "Pasta").to_string(),
                Kind::Model => trf!("Model · {} parts", "Modelo · {} peças", parts.len()),
                Kind::Part(p) => {
                    let base = match (&p.shape, &p.merged) {
                        (_, Some(m)) => trf!("Union of {} items", "União de {} itens", m.sources.len()),
                        (Shape::Block, _) => tr!("Block", "Bloco").to_string(),
                        (Shape::Wedge, _) => tr!("Ramp", "Rampa").to_string(),
                        (Shape::Mesh(_), _) => tr!("Edited mesh", "Malha editada").to_string(),
                    };
                    if p.negative {
                        trf!("{base} · negative", "{base} · negativa")
                    } else {
                        base
                    }
                }
            };
            let mut name = node.name.clone();
            section(ui, t, tr!("NAME", "NOME"));
            if ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY)).changed() && !name.trim().is_empty() {
                self.begin_prop_edit();
                self.scene.node_mut(id).name = name;
                self.modified = true;
            }
            ui.label(egui::RichText::new(kind_label).size(12.0).color(t.text_dim));
        } else {
            ui.label(trf!("{} items selected · {} parts", "{} itens selecionados · {} peças", sel.len(), parts.len()));
        }

        // Color
        if !parts.is_empty() {
            section(ui, t, tr!("COLOR", "COR"));
            let current = self.scene.part(parts[0]).map(|p| p.color).unwrap_or(DEFAULT_COLOR);
            let mut new_color = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                let mut c = current;
                if ui.color_edit_button_srgb(&mut c).changed() {
                    new_color = Some(c);
                }
                for c in PALETTE {
                    if swatch(ui, t, c, c == current) {
                        new_color = Some(c);
                    }
                }
            });
            if let Some(c) = new_color {
                self.begin_prop_edit();
                for id in &parts {
                    if let Some(p) = self.scene.part_mut(*id) {
                        p.color = c;
                    }
                }
                self.touch();
            }
        }

        // Transform
        let step = if self.cfg.move_snap_on { self.cfg.move_snap } else { 0.1 };
        let vec3_row = |ui: &mut egui::Ui, label: &str, v: &mut Vec3, speed: f32, min: f32| -> bool {
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 20.0], egui::Label::new(egui::RichText::new(label).size(12.5)).halign(egui::Align::LEFT));
                let w = ((ui.available_width() - 12.0) / 3.0).max(40.0);
                for (i, c) in [(0, Color32::from_rgb(229, 72, 77)), (1, Color32::from_rgb(70, 167, 88)), (2, Color32::from_rgb(62, 139, 255))] {
                    let mut x = v[i];
                    let r = ui.add_sized([w, 20.0], egui::DragValue::new(&mut x).speed(speed).range(min..=f32::MAX).max_decimals(3));
                    ui.painter().line_segment([r.rect.left_bottom() + vec2(3.0, 0.0), r.rect.right_bottom() - vec2(3.0, 0.0)], Stroke::new(1.5_f32, c));
                    if r.changed() {
                        v[i] = x;
                        changed = true;
                    }
                }
            });
            changed
        };

        let single_part = single.filter(|id| self.scene.part(*id).is_some());
        if let Some(id) = single_part {
            let part = self.scene.part(id).unwrap();
            let (mut pos, mut size) = (part.pos, part.size);
            let (ry, rx, rz) = part.rot.to_euler(EulerRot::YXZ);
            // Add 0.0 so "-0" is never shown.
            let mut rot = Vec3::new(rx.to_degrees(), ry.to_degrees(), rz.to_degrees()).map(|a| (a * 1000.0).round() / 1000.0 + 0.0);
            let mut negative = part.negative;
            section(ui, t, tr!("TRANSFORM", "TRANSFORMAÇÃO"));
            let pc = vec3_row(ui, tr!("Position", "Posição"), &mut pos, step, f32::MIN);
            let sc = vec3_row(ui, tr!("Size", "Tamanho"), &mut size, step, MIN_SIZE);
            let rc = vec3_row(ui, tr!("Rotation", "Rotação"), &mut rot, 1.0, f32::MIN);
            let nc = ui.checkbox(&mut negative, tr!("Negative part (cuts on union)", "Peça negativa (corta ao unir)")).changed();
            if pc || sc || rc || nc {
                self.begin_prop_edit();
                if let Some(p) = self.scene.part_mut(id) {
                    p.pos = pos;
                    p.size = size.max(Vec3::splat(MIN_SIZE));
                    if rc {
                        p.rot = Quat::from_euler(EulerRot::YXZ, rot.y.to_radians(), rot.x.to_radians(), rot.z.to_radians());
                    }
                    p.negative = negative;
                }
                self.touch();
            }
        } else if let Some((lo, hi)) = self.scene.bounds(&parts) {
            let center = (lo + hi) * 0.5;
            let mut pos = center;
            section(ui, t, tr!("TRANSFORM", "TRANSFORMAÇÃO"));
            if vec3_row(ui, tr!("Center", "Centro"), &mut pos, step, f32::MIN) {
                self.begin_prop_edit();
                let d = pos - center;
                for id in &parts {
                    if let Some(p) = self.scene.part_mut(*id) {
                        p.pos += d;
                    }
                }
                self.touch();
            }
            let s = hi - lo;
            ui.label(egui::RichText::new(trf!("Dimensions  {:.2} × {:.2} × {:.2}", "Dimensões  {:.2} × {:.2} × {:.2}", s.x, s.y, s.z)).size(12.0).color(t.text_dim));
        }

        // State
        section(ui, t, tr!("STATE", "ESTADO"));
        let first = self.scene.node(sel[0]);
        let (mut visible, mut locked) = (first.visible, first.locked);
        ui.horizontal(|ui| {
            if ui.checkbox(&mut visible, tr!("Visible", "Visível")).changed() {
                self.set_flag(|n| n.visible = visible);
            }
            if ui
                .checkbox(&mut locked, tr!("Locked", "Travada"))
                .on_hover_text(tr!("Locked parts cannot be selected in the viewport", "Peças travadas não podem ser selecionadas na viewport")).changed() {
                self.set_flag(|n| n.locked = locked);
            }
        });

        // Quick actions
        section(ui, t, tr!("ACTIONS", "AÇÕES"));
        ui.horizontal_wrapped(|ui| {
            if let Some(id) = single {
                if matches!(self.scene.node(id).kind, Kind::Model) && ui.button(tr!("Edit inside model", "Editar dentro do modelo")).clicked() {
                    self.acts.push(Act::EnterModel(id));
                }
            }
            if let Some(id) = single_part {
                if self.scene.part(id).map_or(false, |p| p.merged.is_some()) {
                    if ui.button(tr!("Separate union", "Separar união")).clicked() {
                        self.acts.push(Act::Separate);
                    }
                } else if ui.button(if self.edit.is_some() { tr!("Finish editing", "Concluir edição") } else { tr!("Edit mesh", "Editar malha") }).clicked() {
                    self.acts.push(Act::EditMesh);
                }
            }
            if ui.button(tr!("Duplicate", "Duplicar")).clicked() {
                self.acts.push(Act::Duplicate);
            }
            if ui.button(tr!("Focus", "Focar")).clicked() {
                self.acts.push(Act::Focus);
            }
        });
    }

    // ---- windows -----------------------------------------------------------

    pub fn windows(&mut self, ctx: &egui::Context) {
        let t = self.theme();

        if let Some(mut dlg) = self.export_dlg.take() {
            let mut open = true;
            let mut go = false;
            egui::Window::new(tr!("Export", "Exportar"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.set_min_width(330.0);
                    section(ui, t, tr!("FORMAT", "FORMATO"));
                    for f in Format::ALL {
                        ui.radio_value(&mut dlg.format, f, f.label());
                    }
                    section(ui, t, tr!("OPTIONS", "OPÇÕES"));
                    if dlg.format == Format::Rbxm {
                        ui.label(tr!("Scale: always 1 to 1 (1 unit = 1 stud)", "Escala: sempre 1 para 1 (1 unidade = 1 stud)"));
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(tr!("Scale", "Escala"));
                            ui.add(egui::DragValue::new(&mut dlg.scale).range(0.001..=1000.0).speed(0.01).max_decimals(3));
                            if ui.small_button("1").on_hover_text(tr!("1 stud = 1 unit", "1 stud = 1 unidade")).clicked() {
                                dlg.scale = 1.0;
                            }
                            if ui.small_button(tr!("0.28", "0,28")).on_hover_text(tr!("Roblox stud in meters", "Stud do Roblox em metros")).clicked() {
                                dlg.scale = 0.28;
                            }
                        });
                    }
                    ui.checkbox(&mut dlg.only_selection, tr!("Selection only", "Somente a seleção"));
                    ui.add_space(4.0);
                    let note = match dlg.format {
                        Format::Rbxm => tr!(
                            "The map goes into Roblox with the same measurements, in studs. Blocks and ramps become Part and WedgePart; unions come out as a Model with their source parts.",
                            "O mapa entra no Roblox com as mesmas medidas, em studs. Blocos e rampas viram Part e WedgePart; uniões saem como Model com as peças de origem.",
                        ),
                        Format::Fbx => tr!(
                            "Binary FBX 7.4 in meters (1 stud × scale = 1 m), with hierarchy, UVs and one material per color.",
                            "FBX binário 7.4 em metros (1 stud × escala = 1 m), com hierarquia, UVs e um material por cor.",
                        ),
                        Format::Obj => tr!("Also writes a .mtl file with one material per color.", "Grava também um arquivo .mtl com um material por cor."),
                        _ => tr!(
                            "glTF 2.0 in meters (1 stud × scale = 1 m), with hierarchy, UVs and one material per color.",
                            "glTF 2.0 em metros (1 stud × escala = 1 m), com hierarquia, UVs e um material por cor.",
                        ),
                    };
                    ui.label(egui::RichText::new(note).size(12.0).color(t.text_dim));
                    ui.add_space(8.0);
                    let row = vec2(ui.available_width(), 26.0);
                    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let enabled = !dlg.only_selection || !self.sel.is_empty();
                        let label = egui::RichText::new(tr!("Export…", "Exportar…")).color(t.on_accent);
                        if ui.add_enabled(enabled, egui::Button::new(label).fill(t.accent).stroke(Stroke::NONE)).clicked() {
                            go = true;
                        }
                    });
                });
            if go {
                self.start_export(ctx, &dlg);
            }
            if open {
                self.export_dlg = Some(dlg);
            }
        }

        if let Some(c) = self.confirm {
            let mut answer = None;
            egui::Window::new(tr!("Unsaved changes", "Alterações não salvas"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(tr!("The project has changes that have not been saved yet.", "O projeto tem alterações que ainda não foram salvas."));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(tr!("Discard and continue", "Descartar e continuar")).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(tr!("Cancel", "Cancelar")).clicked() {
                            answer = Some(false);
                        }
                    });
                });
            match answer {
                Some(true) => {
                    self.confirm = None;
                    self.confirmed(c, ctx);
                }
                Some(false) => self.confirm = None,
                None => {}
            }
        }

        if self.show_help {
            let mut open = true;
            let mut edit = false;
            egui::Window::new(tr!("Controls and Shortcuts", "Controles e atalhos")).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
                let k = |c: Cmd| {
                    let key = self.keys.text(c);
                    if key.is_empty() {
                        tr!("no shortcut", "sem atalho").to_string()
                    } else {
                        key
                    }
                };
                let lift = self.cfg.lift_key.clone();
                let rows: Vec<(&str, Vec<(String, &str)>)> = vec![
                    (
                        tr!("CAMERA", "CÂMERA"),
                        vec![
                            (tr!("Right button + drag", "Botão direito + arrastar").into(), tr!("Look around", "Olhar em volta")),
                            (format!("{} {} {} {}", k(Cmd::CamForward), k(Cmd::CamLeft), k(Cmd::CamBack), k(Cmd::CamRight)), tr!("Walk", "Andar")),
                            (format!("{} / {}", k(Cmd::CamDown), k(Cmd::CamUp)), tr!("Down / up", "Descer / subir")),
                            (tr!("Shift", "Shift").into(), tr!("Walk slowly", "Andar devagar")),
                            (tr!("Mouse wheel", "Roda do mouse").into(), tr!("Zoom in / out", "Aproximar / afastar")),
                            (tr!("Right button + wheel", "Botão direito + roda").into(), tr!("Camera speed", "Velocidade da câmera")),
                            (tr!("Middle button + drag", "Botão do meio + arrastar").into(), tr!("Pan the view", "Deslocar a vista")),
                            (k(Cmd::Focus), tr!("Focus on selection", "Focar na seleção")),
                            (k(Cmd::ToggleView), tr!("Toggle 3D / floor plan", "Alternar 3D / planta")),
                        ],
                    ),
                    (
                        tr!("DRAWING", "DESENHO"),
                        vec![
                            (tr!("Drag", "Arrastar").into(), tr!("Block, room, floor, stairs and ramp", "Bloco, sala, piso, escada e rampa")),
                            (trf!("Hold {lift} while drawing", "Segurar {lift} ao desenhar"), tr!("Pull the height with the mouse", "Puxar a altura com o mouse")),
                            (tr!("Block on a wall", "Bloco sobre uma parede").into(), tr!("The block grows out of it", "O bloco nasce saindo dela")),
                            (tr!("Click with Door / Window", "Clique com Porta / Janela").into(), tr!("Cuts the opening at the clicked point", "Abre o vão no ponto clicado")),
                            (tr!("Click with a preset", "Clique com um preset").into(), tr!("Places the preset there", "Coloca o preset ali")),
                        ],
                    ),
                    (
                        tr!("SELECTION AND PARTS", "SELEÇÃO E PEÇAS"),
                        vec![
                            (tr!("Click", "Clique").into(), tr!("Select (Shift or Ctrl adds)", "Selecionar (Shift ou Ctrl soma)")),
                            (tr!("Alt + click", "Alt + clique").into(), tr!("Select the part inside the model", "Selecionar a peça dentro do modelo")),
                            (tr!("Double-click", "Duplo clique").into(), tr!("Enter the model", "Entrar no modelo")),
                            (tr!("Drag part", "Arrastar peça").into(), tr!("Move; collides with the ground, walls and sides", "Mover; encosta no chão, nas paredes e nas laterais")),
                            (format!("{} / {}", k(Cmd::RotateY), k(Cmd::Tilt)), tr!("Rotate / tilt 90°", "Girar / inclinar 90°")),
                            (k(Cmd::Duplicate), tr!("Duplicate", "Duplicar")),
                            (format!("{} / {}", k(Cmd::GroupModel), k(Cmd::Ungroup)), tr!("Group into model / ungroup", "Agrupar em modelo / desagrupar")),
                            (format!("{} / {} / {}", k(Cmd::Union), k(Cmd::Negate), k(Cmd::Separate)), tr!("Union / negate / separate", "Unir / negar / separar")),
                            (k(Cmd::EditMesh), tr!("Edit mesh", "Editar malha")),
                            (k(Cmd::SavePreset), tr!("Save selection as preset", "Salvar seleção como preset")),
                            (k(Cmd::Rename), tr!("Rename", "Renomear")),
                            (k(Cmd::Cancel), tr!("Cancel / leave the mode", "Cancelar / sair do modo")),
                        ],
                    ),
                ];
                let max_h = (ui.ctx().screen_rect().height() - 170.0).max(200.0);
                egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                    for (title, list) in &rows {
                        section(ui, t, title);
                        egui::Grid::new(*title).num_columns(2).spacing([18.0, 4.0]).min_col_width(210.0).show(ui, |ui| {
                            for (k, v) in list {
                                ui.label(egui::RichText::new(k).color(ui.visuals().text_color()).strong());
                                ui.label(*v);
                                ui.end_row();
                            }
                        });
                    }
                });
                ui.add_space(8.0);
                if ui.button(tr!("Edit shortcuts…", "Editar atalhos…")).clicked() {
                    edit = true;
                }
            });
            self.show_help = open && !edit;
            if edit && self.settings.is_none() {
                self.acts.push(Act::Settings);
            }
        }

        self.settings_window(ctx);

        if let Some((msg, at, error)) = self.toast.clone() {
            let now = ctx.input(|i| i.time);
            let life = if error { 6.0 } else { 4.0 };
            if now - at > life {
                self.toast = None;
            } else {
                egui::Area::new(egui::Id::new("toast")).anchor(Align2::CENTER_BOTTOM, [0.0, -40.0]).interactable(false).show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(t.window)
                        .stroke(Stroke::new(1.0_f32, if error { Color32::from_rgb(220, 90, 90) } else { t.border }))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.set_max_width(640.0);
                            ui.label(msg);
                        });
                });
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((life - (now - at)).max(0.05)));
            }
        }
    }
    /// Settings window: shortcut editor and general preferences.
    fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.settings.take() else { return };
        let t = self.theme();
        let warn = Color32::from_rgb(226, 160, 60);

        // Recording a shortcut: the next key pressed becomes the new combination.
        if let Some((idx, slot)) = dlg.capture {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            let pressed = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => Some(Combo::from_event(*key, *modifiers)),
                    _ => None,
                })
            });
            if let Some(combo) = pressed {
                dlg.capture = None;
                if combo == Combo::plain(egui::Key::Escape) && CMDS[idx].cmd != Cmd::Cancel {
                    dlg.note.clear();
                } else if combo.reserved() {
                    dlg.note = tr!("Ctrl+C, Ctrl+X and Ctrl+V are fixed: copy, cut and paste.", "Ctrl+C, Ctrl+X e Ctrl+V são fixos: copiar, recortar e colar.").into();
                } else {
                    dlg.note = match self.keys.set(idx, slot, combo) {
                        Some(other) => trf!(
                            "{} was assigned to \"{}\" and now belongs to \"{}\".",
                            "{} era de \"{}\" e passou para \"{}\".",
                            combo.text(),
                            other,
                            CMDS[idx].label()
                        ),
                        None => String::new(),
                    };
                    self.save_keys();
                }
            }
        }

        let mut open = true;
        let mut cfg_changed = false;
        egui::Window::new(tr!("Settings", "Configurações"))
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.screen_rect().center() - vec2(270.0, 290.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.horizontal(|ui| {
                    for (i, label) in [tr!("Shortcuts", "Atalhos"), tr!("General", "Geral")].into_iter().enumerate() {
                        if ui.selectable_label(dlg.tab == i, label).clicked() {
                            dlg.tab = i;
                            dlg.capture = None;
                        }
                    }
                });
                ui.separator();
                if dlg.tab == 1 {
                    section(ui, t, tr!("LANGUAGE", "IDIOMA"));
                    ui.horizontal(|ui| {
                        for l in crate::i18n::Lang::ALL {
                            if ui.radio(crate::i18n::get() == l, l.native_name()).clicked() && crate::i18n::get() != l {
                                crate::i18n::set(l);
                                self.cfg.language = l.code().to_string();
                                cfg_changed = true;
                            }
                        }
                    });
                    section(ui, t, tr!("APPEARANCE", "APARÊNCIA"));
                    ui.horizontal(|ui| {
                        ui.label(tr!("Theme", "Tema"));
                        egui::ComboBox::from_id_salt("theme").selected_text(self.theme().display_name()).show_ui(ui, |ui| {
                            for (i, th) in theme::THEMES.iter().enumerate() {
                                if ui.selectable_label(self.theme == i, th.display_name()).clicked() {
                                    self.acts.push(Act::Theme(i));
                                }
                            }
                        });
                    });
                    cfg_changed |= ui.checkbox(&mut self.cfg.show_grid, tr!("Ground grid", "Grade do chão")).changed();
                    cfg_changed |= ui.checkbox(&mut self.cfg.tex_grid, tr!("Grid texture on parts", "Textura de grade nas peças")).changed();
                    ui.horizontal(|ui| {
                        ui.label(tr!("Smoothing (anti-aliasing)", "Suavização (anti-aliasing)"));
                        for (n, label) in [(0u8, tr!("Off", "Desligada")), (2, "2x"), (4, "4x"), (8, "8x")] {
                            cfg_changed |= ui.radio_value(&mut self.cfg.msaa, n, label).changed();
                        }
                    });
                    ui.label(egui::RichText::new(tr!(
                        "Smoothing takes effect the next time the app starts. Off is the lightest option.",
                        "A suavização vale a partir da próxima abertura. Desligada é a opção mais leve."
                    )).size(12.0).color(t.text_dim));

                    section(ui, t, tr!("CAMERA AND EDITING", "CÂMERA E EDIÇÃO"));
                    ui.horizontal(|ui| {
                        ui.label(tr!("Camera speed", "Velocidade da câmera"));
                        cfg_changed |= ui.add(egui::DragValue::new(&mut self.cfg.cam_speed).range(crate::viewport::CAM_SPEED_MIN..=crate::viewport::CAM_SPEED_MAX).speed(1.0)).changed();
                    });
                    cfg_changed |= ui
                        .checkbox(&mut self.cfg.collide, tr!("Collide with neighbouring parts while dragging", "Encostar nas peças vizinhas ao arrastar"))
                        .on_hover_text(tr!(
                            "The dragged part stops flush against walls and sides instead of passing through them",
                            "A peça arrastada para rente a paredes e laterais em vez de atravessá-las"
                        ))
                        .changed();
                    ui.horizontal(|ui| {
                        ui.label(tr!("Key to pull the height while drawing", "Tecla para puxar a altura ao desenhar"));
                        for key in ["Ctrl", "Shift", "Alt"] {
                            if ui.radio(self.cfg.lift_key == key, key).clicked() {
                                self.cfg.lift_key = key.to_string();
                                cfg_changed = true;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    return;
                }

                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut dlg.filter).hint_text(tr!("Search action…", "Buscar ação…")).desired_width(220.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr!("Restore all", "Restaurar todos")).on_hover_text(tr!("Resets every shortcut to its default", "Volta todos os atalhos ao padrão")).clicked() {
                            self.keys.reset_all();
                            self.save_keys();
                            dlg.capture = None;
                            dlg.note.clear();
                        }
                    });
                });
                let hint = if dlg.capture.is_some() {
                    egui::RichText::new(tr!("Press the new key or combination · Esc cancels", "Pressione a nova tecla ou combinação · Esc cancela")).color(t.accent)
                } else if !dlg.note.is_empty() {
                    egui::RichText::new(dlg.note.clone()).color(warn)
                } else {
                    egui::RichText::new(tr!(
                        "Click a shortcut to change it · right-click removes it · each action accepts two shortcuts",
                        "Clique num atalho para trocar · botão direito remove · cada ação aceita dois atalhos"
                    )).color(t.text_dim)
                };
                ui.label(hint.size(12.0));
                ui.add_space(2.0);

                let needle = dlg.filter.trim().to_lowercase();
                egui::ScrollArea::vertical().max_height(430.0).min_scrolled_height(430.0).auto_shrink([false, false]).show(ui, |ui| {
                    let mut group = None;
                    for (i, info) in CMDS.iter().enumerate() {
                        if !needle.is_empty() && !info.label().to_lowercase().contains(&needle) && !info.group().name().to_lowercase().contains(&needle) {
                            continue;
                        }
                        if group != Some(info.group()) {
                            group = Some(info.group());
                            section(ui, t, &info.group().name().to_uppercase());
                        }
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(vec2(230.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_min_width(230.0);
                                ui.label(info.label());
                            });
                            let n = self.keys.at(i).len();
                            for slot in 0..keys::SLOTS.min(n + 1) {
                                let capturing = dlg.capture == Some((i, slot));
                                let text = if capturing {
                                    tr!("Press…", "Pressione…").to_string()
                                } else {
                                    self.keys.at(i).get(slot).map_or("+".to_string(), Combo::text)
                                };
                                let mut b = egui::Button::new(text).min_size(vec2(if slot < n || capturing { 104.0 } else { 28.0 }, 22.0));
                                if capturing {
                                    b = b.stroke(Stroke::new(1.5_f32, t.accent));
                                }
                                let resp = ui.add(b).on_hover_text(if slot < n {
                                    tr!("Click to change · right-click removes", "Clique para trocar · botão direito remove")
                                } else {
                                    tr!("Add a shortcut", "Adicionar um atalho")
                                });
                                if resp.clicked() {
                                    dlg.capture = if capturing { None } else { Some((i, slot)) };
                                    dlg.note.clear();
                                }
                                if resp.secondary_clicked() && slot < n {
                                    self.keys.clear(i, slot);
                                    self.save_keys();
                                    dlg.capture = None;
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if !self.keys.is_default(i) && ui.small_button(tr!("Default", "Padrão")).on_hover_text(tr!("Restore the original shortcut", "Voltar ao atalho original")).clicked() {
                                    self.keys.reset(i);
                                    self.save_keys();
                                    dlg.capture = None;
                                }
                            });
                        });
                    }
                    if needle.is_empty() {
                        section(ui, t, tr!("FIXED", "FIXOS"));
                        for (label, key) in [
                            (tr!("Copy / cut / paste", "Copiar / recortar / colar"), "Ctrl+C / Ctrl+X / Ctrl+V"),
                            (tr!("Look around", "Olhar em volta"), tr!("Right button + drag", "Botão direito + arrastar")),
                            (tr!("Pan the view", "Deslocar a vista"), tr!("Middle button + drag", "Botão do meio + arrastar")),
                            (tr!("Zoom in / out", "Aproximar / afastar"), tr!("Mouse wheel", "Roda do mouse")),
                            (tr!("Camera speed", "Velocidade da câmera"), tr!("Right button + wheel", "Botão direito + roda")),
                            (tr!("Walk slowly", "Andar devagar"), "Shift"),
                        ] {
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(vec2(230.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.set_min_width(230.0);
                                    ui.label(egui::RichText::new(label).color(t.text_dim));
                                });
                                ui.label(egui::RichText::new(key).color(t.text_dim));
                            });
                        }
                    }
                });
                ui.add_space(4.0);
            });
        if cfg_changed {
            self.cfg.save();
        }
        if open {
            self.settings = Some(dlg);
        }
    }

}
