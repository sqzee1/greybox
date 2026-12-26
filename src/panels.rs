//! Interface panels: menus, toolbar, the piece palette, explorer,
//! properties, status bar and windows.

use crate::app::{Act, App, LeftTab, Tool};
use crate::camera::View;
use crate::export::Format;
use crate::icons::{self, Icon};
use crate::keys::{self, Cmd, Combo, CMDS};
use crate::presets::{self, Rand};
use crate::scene::*;
use crate::theme::{self, mix, semibold, Theme};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
use glam::{EulerRot, Quat, Vec3};

const ROW_H: f32 = 24.0;
/// Gap between the islands (panels) and around the window edge.
pub const GAP: i8 = 6;
/// Corner radius of the islands.
pub const ISLAND_R: u8 = 10;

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

/// Text in the heavier font, for titles.
pub fn semi(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, semibold()))
}

/// A panel: a rounded card in the panel color, sitting on the backdrop.
pub fn island(t: &Theme) -> egui::Frame {
    egui::Frame::new().fill(t.panel).corner_radius(ISLAND_R).inner_margin(egui::Margin::same(9))
}

fn item(ui: &mut egui::Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
    let clicked = ui.add_enabled(enabled, egui::Button::new(label).shortcut_text(shortcut)).clicked();
    if clicked {
        ui.close_menu();
    }
    clicked
}

/// Paints an icon button body shared by the toolbar buttons and switches.
fn icon_label(ui: &egui::Ui, rect: Rect, icon: Icon, galley: Option<std::sync::Arc<egui::Galley>>, bg: Color32, fg: Color32) {
    let p = ui.painter();
    p.rect_filled(rect, 7.0, bg);
    icons::paint(p, Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(15.0, 15.0)), icon, fg);
    if let Some(g) = galley {
        p.galley(pos2(rect.left() + 28.0, rect.center().y - g.size().y * 0.5), g, fg);
    }
}

fn label_galley(ui: &egui::Ui, label: Option<&str>) -> Option<std::sync::Arc<egui::Galley>> {
    label.map(|l| ui.painter().layout_no_wrap(l.to_string(), FontId::proportional(12.5), Color32::PLACEHOLDER))
}

/// Toolbar button: an icon, a label when there is room, filled with the accent color when selected.
fn tool_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, label: Option<&str>, selected: bool, tip: &str) -> bool {
    let galley = label_galley(ui, label);
    let w = galley.as_ref().map_or(30.0, |g| g.size().x + 36.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    let (bg, fg) = if selected { (t.accent, t.on_accent) } else { (mix(Color32::TRANSPARENT, t.hover, hov), t.text) };
    icon_label(ui, rect, icon, galley, bg, fg);
    resp.on_hover_text(tip).clicked()
}

/// Toolbar action: greyed out while the selection gives it nothing to do
/// (the tooltip then says what to select).
fn action_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, label: Option<&str>, enabled: bool, tip: &str) -> bool {
    let galley = label_galley(ui, label);
    let w = galley.as_ref().map_or(30.0, |g| g.size().x + 36.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && enabled, 0.1);
    let fg = if enabled { t.text } else { mix(t.text_dim, t.panel, 0.45) };
    icon_label(ui, rect, icon, galley, mix(Color32::TRANSPARENT, t.hover, hov), fg);
    resp.on_hover_text(tip).clicked() && enabled
}

/// Toolbar switch: tinted with the accent color while on. Returns true when it was flipped.
pub fn toggle_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, label: Option<&str>, on: &mut bool, tip: &str) -> bool {
    let galley = label_galley(ui, label);
    let w = galley.as_ref().map_or(30.0, |g| g.size().x + 36.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let (bg, fg) = if *on {
        (mix(t.panel, t.accent, 0.2), if t.dark { mix(t.accent, Color32::WHITE, 0.15) } else { t.accent })
    } else if resp.hovered() {
        (t.hover, t.text)
    } else {
        (Color32::TRANSPARENT, t.text_dim)
    };
    icon_label(ui, rect, icon, galley, bg, fg);
    resp.on_hover_text(tip).clicked()
}

/// Button in the accent color, for the main action of a panel or window.
pub fn accent_btn(ui: &mut egui::Ui, t: &Theme, icon: Option<Icon>, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::new(12.5, semibold()), t.on_accent);
    let pad = if icon.is_some() { 40.0 } else { 22.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + pad, 27.0), Sense::click());
    let bg = if !ui.is_enabled() {
        mix(t.accent, t.panel, 0.6)
    } else if resp.is_pointer_button_down_on() {
        mix(t.accent, Color32::BLACK, 0.14)
    } else if resp.hovered() {
        mix(t.accent, Color32::WHITE, 0.1)
    } else {
        t.accent
    };
    let p = ui.painter();
    p.rect_filled(rect, 7.0, bg);
    let mut x = rect.left() + 11.0;
    if let Some(i) = icon {
        icons::paint(p, Rect::from_center_size(pos2(x + 6.5, rect.center().y), vec2(13.0, 13.0)), i, t.on_accent);
        x += 18.0;
    }
    p.galley(pos2(x, rect.center().y - galley.size().y * 0.5), galley, t.on_accent);
    resp
}

/// One group of toolbar buttons, on its own island.
fn bar_group<R>(ui: &mut egui::Ui, t: &Theme, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(t.panel)
        .corner_radius(ISLAND_R)
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                add(ui)
            })
            .inner
        })
        .inner
}

/// Segmented control: one pill where the current choice is filled with the
/// accent color. `fill` stretches it over the available width.
pub fn segmented<T: Copy + PartialEq>(ui: &mut egui::Ui, t: &Theme, salt: &str, items: &[(T, &str)], current: T, fill: bool, bg: Color32) -> Option<T> {
    let font = FontId::proportional(12.5);
    let widths: Vec<f32> = items.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::PLACEHOLDER).size().x + 22.0).collect();
    let natural = widths.iter().sum::<f32>() + 6.0;
    let w = if fill { ui.available_width().max(natural) } else { natural };
    let extra = (w - natural) / items.len() as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
    ui.painter().rect_filled(rect, 9.0, bg);
    let mut picked = None;
    let mut x = rect.left() + 3.0;
    for (i, (value, label)) in items.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(widths[i] + extra, 24.0));
        x = r.right();
        let resp = ui.interact(r, ui.id().with((salt, i)), Sense::click());
        let on = *value == current;
        let (fill, fg) = if on {
            (t.accent, t.on_accent)
        } else if resp.hovered() {
            (t.hover, t.text)
        } else {
            (Color32::TRANSPARENT, t.text_dim)
        };
        ui.painter().rect_filled(r, 7.0, fill);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, font.clone(), fg);
        if resp.clicked() && !on {
            picked = Some(*value);
        }
    }
    picked
}

fn sep(ui: &mut egui::Ui, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(7.0, 30.0), Sense::hover());
    ui.painter().line_segment([pos2(rect.center().x, rect.top() + 7.0), pos2(rect.center().x, rect.bottom() - 7.0)], Stroke::new(1.0_f32, t.border));
}

/// Option row: the name on the left, the control on the right.
fn opt_row<R>(ui: &mut egui::Ui, t: &Theme, label: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(12.5).color(t.text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add).inner
    })
    .inner
}

fn opt_num(ui: &mut egui::Ui, t: &Theme, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f32) -> egui::Response {
    opt_row(ui, t, label, |ui| ui.add_sized([88.0, 22.0], egui::DragValue::new(v).range(range).speed(speed).max_decimals(2)))
}

/// Reads a pasted color: `#RRGGBB`, `RRGGBB`, `#RGB`, `r, g, b` (0–255) or
/// Roblox's `Color3.fromRGB(r, g, b)` / `Color3.new(r, g, b)` (0–1).
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let s = text.trim();
    let hex = s.trim_start_matches('#').trim_start_matches("0x");
    if hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let v: Vec<u8> = match hex.len() {
            6 => (0..3).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()).collect::<Option<_>>()?,
            3 => hex.chars().map(|c| c.to_digit(16).map(|d| (d * 17) as u8)).collect::<Option<_>>()?,
            _ => return None,
        };
        return Some([v[0], v[1], v[2]]);
    }
    let unit = s.to_ascii_lowercase().starts_with("color3.new");
    let inner = s.rsplit_once('(').map_or(s, |(_, r)| r).trim_end_matches(')');
    let nums: Vec<f32> = inner.split([',', ' ', ';']).filter(|w| !w.is_empty()).map(|w| w.trim().parse::<f32>().ok()).collect::<Option<_>>()?;
    if nums.len() != 3 {
        return None;
    }
    let k = if unit { 255.0 } else { 1.0 };
    Some([0, 1, 2].map(|i| (nums[i] * k).round().clamp(0.0, 255.0) as u8))
}

/// Text box with the color as hex; paste or type a color and press Enter to apply it.
fn color_field(ui: &mut egui::Ui, salt: &str, current: [u8; 3]) -> Option<[u8; 3]> {
    let id = ui.make_persistent_id(salt);
    let shown = format!("#{:02X}{:02X}{:02X}", current[0], current[1], current[2]);
    let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| shown.clone());
    let r = ui.add_sized([84.0, 20.0], egui::TextEdit::singleline(&mut text).font(egui::FontId::monospace(12.0)));
    r.clone().on_hover_text(tr!(
        "Paste a color (#RRGGBB, r, g, b or Color3.fromRGB) and press Enter to replace it",
        "Cole uma cor (#RRGGBB, r, g, b ou Color3.fromRGB) e aperte Enter para substituir"
    ));
    let mut out = None;
    if r.has_focus() {
        // Applies as soon as a whole color is pasted or typed.
        if r.changed() {
            out = parse_color(&text).filter(|c| *c != current);
        }
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        if r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            out = parse_color(&text).filter(|c| *c != current);
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }
    out
}

/// The quick colors, eight per row, sized to the width available.
fn palette_grid(ui: &mut egui::Ui, t: &Theme, current: [u8; 3]) -> Option<[u8; 3]> {
    let gap = 4.0;
    let size = ((ui.available_width() - gap * 7.0) / 8.0).floor().clamp(14.0, 24.0);
    let mut picked = None;
    for row in PALETTE.chunks(8) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for c in row {
                if swatch(ui, t, *c, *c == current, size) {
                    picked = Some(*c);
                }
            }
        });
    }
    picked
}

fn swatch(ui: &mut egui::Ui, t: &Theme, c: [u8; 3], current: bool, size: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    ui.painter().rect_filled(rect, 5.0, rgb(c));
    if current || resp.hovered() {
        ui.painter().rect_stroke(rect, 5.0, Stroke::new(2.0_f32, if current { t.accent } else { t.text }), StrokeKind::Outside);
    } else {
        ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0_f32, t.border), StrokeKind::Inside);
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
    ui.add_space(8.0);
    ui.label(semi(title, 10.5).color(t.text_dim).extra_letter_spacing(0.7));
    ui.add_space(2.0);
}

/// Header of a panel: its title and, on the right, whatever `add` puts there.
fn panel_title(ui: &mut egui::Ui, t: &Theme, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(22.0);
        ui.label(semi(title, 13.0).color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

/// One piece in the palette: icon on top, name below.
struct Tile {
    icon: Icon,
    label: &'static str,
    tip: &'static str,
    tool: Tool,
    cmd: Option<Cmd>,
    active: bool,
}

fn tile(ui: &mut egui::Ui, t: &Theme, tl: &Tile, w: f32, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 62.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let (bg, fg, sub) = if tl.active { (t.accent, t.on_accent, t.on_accent) } else { (mix(t.card(), t.hover, hov), t.text, mix(t.text_dim, t.text, hov)) };
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, 9.0, bg);
    if !tl.active {
        let edge = if t.dark { mix(Color32::TRANSPARENT, t.accent, hov * 0.7) } else { mix(t.border, t.accent, hov) };
        p.rect_stroke(rect, 9.0, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
    }
    icons::paint(&p, Rect::from_center_size(pos2(rect.center().x, rect.top() + 24.0), vec2(24.0, 24.0)), tl.icon, fg);
    p.text(pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, tl.label, FontId::proportional(11.5), sub);
    resp.on_hover_text(tip)
}

/// Content of a scrolling panel, leaving a strip on the right for the
/// scroll bar so it never covers a control.
fn scroll_body(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 7, top: 0, bottom: 0 }).show(ui, add);
}

/// Small square icon button for panel headers.
fn mini_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let (bg, fg) = if resp.hovered() { (t.hover, t.text) } else { (Color32::TRANSPARENT, t.text_dim) };
    ui.painter().rect_filled(rect, 6.0, bg);
    icons::paint(ui.painter(), rect.shrink(4.5), icon, fg);
    resp.on_hover_text(tip).clicked()
}

impl App {
    // ---- top ---------------------------------------------------------------

    pub fn top_panel(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        egui::TopBottomPanel::top("top")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(t.backdrop()).inner_margin(egui::Margin { left: GAP + 2, right: GAP, top: 5, bottom: GAP }))
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| self.menu_row(ui));
                ui.add_space(3.0);
                // A fixed row height keeps the groups on both sides level.
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), egui::Layout::right_to_left(egui::Align::Center), |ui| self.toolbar(ui));
            });
    }

    /// Brand, menus and, on the right, the open file and the export button.
    fn menu_row(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let (mark, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        ui.painter().rect_filled(mark.shrink(1.0), 6.0, t.accent);
        icons::paint(ui.painter(), mark.shrink(5.0), Icon::Block, t.on_accent);
        ui.label(semi("Greybox", 13.5).color(t.text));
        ui.add_space(8.0);
        self.menus(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let tip = self.tip(tr!("Export the scene to FBX, glTF, OBJ or Roblox (.rbxm)", "Exportar a cena para FBX, glTF, OBJ ou Roblox (.rbxm)"), Cmd::Export);
            if accent_btn(ui, t, Some(Icon::Export), tr!("Export", "Exportar")).on_hover_text(tip).clicked() {
                self.run_cmd(Cmd::Export);
            }
            ui.add_space(6.0);
            let name = self
                .path
                .as_ref()
                .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
                .unwrap_or_else(|| tr!("Untitled", "Sem título").to_string());
            if self.modified {
                ui.label(egui::RichText::new("●").size(9.0).color(t.accent)).on_hover_text(tr!("Unsaved changes", "Alterações não salvas"));
            }
            ui.add(egui::Label::new(egui::RichText::new(name).size(12.5).color(t.text_dim)).truncate());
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
            let pick = self.tip(tr!("Model parts", "Peças do modelo"), Cmd::PickParts);
            if ui
                .checkbox(&mut self.cfg.pick_parts, pick)
                .on_hover_text(tr!(
                    "A click selects the part inside a model instead of the whole model. Alt + click does the opposite.",
                    "O clique seleciona a peça dentro do modelo, e não o modelo inteiro. Alt + clique faz o contrário."
                ))
                .changed()
            {
                self.cfg.save();
            }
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
            ui.separator();
            let wire = self.tip(tr!("Wireframe", "Wireframe"), Cmd::Wireframe);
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
            ui.separator();
            ui.menu_button(tr!("Theme", "Tema"), |ui| {
                for (i, th) in theme::THEMES.iter().enumerate() {
                    if ui.radio(self.theme == i, th.display_name()).clicked() {
                        self.acts.push(Act::Theme(i));
                        ui.close_menu();
                    }
                }
            });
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
        if self.selected_opening().is_some() {
            if item(ui, tr!("Remove Door / Window", "Remover porta / janela"), "Del", true) {
                self.remove_selected_opening();
            }
            ui.separator();
        }
        if let Some(&first) = self.sel.first() {
            let label = if self.sel.len() > 1 { trf!("Rename {} Selected", "Renomear {} selecionados", self.sel.len()) } else { tr!("Rename", "Renomear").to_string() };
            if item(ui, &label, &self.keys.text(Cmd::Rename), true) {
                self.acts.push(Act::Rename(first));
            }
        }
        if let Some(id) = single_id {
            if is_model && item(ui, tr!("Edit Inside Model", "Editar dentro do modelo"), &self.keys.text(Cmd::Confirm), true) {
                self.acts.push(Act::EnterModel(id));
            }
        }
        let leave = if self.scene.get(self.edit_root).map_or(false, |n| n.fused) { tr!("Finish Editing the Union", "Concluir edição da união") } else { tr!("Exit Model", "Sair do modelo") };
        if self.edit_root != ROOT && item(ui, leave, &self.keys.text(Cmd::Cancel), true) {
            self.acts.push(Act::ExitModel);
        }
        self.mi(ui, tr!("Group as Model", "Agrupar como modelo"), Cmd::GroupModel, has_sel);
        self.mi(ui, tr!("Group into Folder", "Agrupar em pasta"), Cmd::GroupFolder, has_sel);
        self.mi(ui, tr!("Ungroup", "Desagrupar"), Cmd::Ungroup, has_sel);
        self.mi(ui, tr!("Save as Preset", "Salvar como preset"), Cmd::SavePreset, has_sel);
        ui.separator();
        let is_union = single_id.map_or(false, |id| self.scene.part(id).map_or(false, |p| p.merged.is_some()));
        self.mi(ui, tr!("Union", "Unir"), Cmd::Union, has_sel);
        self.mi(ui, tr!("Subtract (cut with this part)", "Recortar (cortar com esta peça)"), Cmd::Subtract, has_sel);
        if is_union && item(ui, tr!("Edit Union Parts", "Editar partes da união"), &self.keys.text(Cmd::Confirm), true) {
            self.acts.push(Act::EnterModel(single_id.unwrap()));
        }
        self.mi(ui, tr!("Separate Union", "Separar união"), Cmd::Separate, has_sel);
        self.mi(ui, tr!("Negative Part (cuts on Union)", "Peça negativa (corta ao Unir)"), Cmd::Negate, has_sel);
        ui.separator();
        self.mi(ui, tr!("Edit Mesh", "Editar malha"), Cmd::EditMesh, has_sel);
        self.mi(ui, tr!("Rotate 90°", "Girar 90°"), Cmd::RotateY, has_sel);
        self.mi(ui, tr!("Tilt 90°", "Inclinar 90°"), Cmd::Tilt, has_sel);
    }

    /// Tooltip with the current shortcut in parentheses.
    pub fn tip(&self, text: &str, cmd: Cmd) -> String {
        let k = self.keys.text(cmd);
        if k.is_empty() {
            text.to_string()
        } else {
            format!("{text} ({k})")
        }
    }

    /// Icon and name of the current tool.
    pub fn tool_face(&self) -> (Icon, &'static str) {
        match self.tool {
            Tool::Select => (Icon::Select, tr!("Select", "Selecionar")),
            Tool::Move => (Icon::Move, tr!("Move", "Mover")),
            Tool::Scale => (Icon::Scale, tr!("Scale", "Escala")),
            Tool::Rotate => (Icon::Rotate, tr!("Rotate", "Girar")),
            Tool::Block => (Icon::Block, tr!("Block", "Bloco")),
            Tool::Wall => (Icon::Wall, tr!("Wall", "Parede")),
            Tool::Room => (Icon::Room, tr!("Room", "Sala")),
            Tool::Floor => (Icon::Floor, tr!("Floor", "Piso")),
            Tool::Stairs => (Icon::Stairs, tr!("Stairs", "Escada")),
            Tool::Ramp => (Icon::Ramp, tr!("Ramp", "Rampa")),
            Tool::Door => (Icon::Door, tr!("Door", "Porta")),
            Tool::Window => (Icon::Window, tr!("Window", "Janela")),
            Tool::Stamp => (Icon::Preset, "Preset"),
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let editing = self.edit.is_some();
        let tools: [(Tool, Icon, &str, &str, Cmd); 4] = [
            (Tool::Select, Icon::Select, tr!("Select", "Selecionar"), tr!("Select and drag parts", "Selecionar e arrastar peças"), Cmd::ToolSelect),
            (Tool::Move, Icon::Move, tr!("Move", "Mover"), tr!("Move along the axes", "Mover nos eixos"), Cmd::ToolMove),
            (Tool::Scale, Icon::Scale, tr!("Scale", "Escala"), tr!("Resize", "Redimensionar"), Cmd::ToolScale),
            (Tool::Rotate, Icon::Rotate, tr!("Rotate", "Girar"), tr!("Rotate", "Girar"), Cmd::ToolRotate),
        ];
        // What the selection allows, so each action can say what it needs.
        let parts = self.selected_parts();
        let unions = parts.iter().any(|id| self.scene.part(*id).map_or(false, |p| p.merged.is_some()));
        let groups = self.sel.iter().any(|id| self.scene.get(*id).map_or(false, |n| n.is_container()));
        let has_sel = !self.sel.is_empty();
        let actions: [(Icon, &str, &str, &str, Cmd, bool); 6] = [
            (
                Icon::Union,
                tr!("Union", "Unir"),
                tr!("Joins the selected parts into a single part", "Junta as peças selecionadas numa peça só"),
                tr!("Select two or more parts to join", "Selecione duas ou mais peças para unir"),
                Cmd::Union,
                parts.len() >= 2,
            ),
            (
                Icon::Subtract,
                tr!("Subtract", "Recortar"),
                tr!(
                    "The selected part cuts its shape out of every part it runs into, and goes away.\nWith several selected, the last one picked cuts the others.",
                    "A peça selecionada abre um buraco com o formato dela em tudo que atravessa, e some.\nCom várias selecionadas, a última escolhida recorta as outras."
                ),
                tr!("Put a part across the one you want to cut and select it", "Coloque uma peça atravessando a que quer recortar e selecione-a"),
                Cmd::Subtract,
                !parts.is_empty(),
            ),
            (
                Icon::Separate,
                tr!("Separate", "Separar"),
                tr!(
                    "Takes a union or a cut apart, bringing back the original parts.\nTo only change it, double-click the part instead.",
                    "Desmonta uma união ou um recorte, devolvendo as peças originais.\nPara só alterar, dê duplo clique na peça."
                ),
                tr!("Select a part made with Union or Subtract", "Selecione uma peça feita com Unir ou Recortar"),
                Cmd::Separate,
                unions,
            ),
            (Icon::Model, tr!("Model", "Modelo"), tr!("Groups the selection into a model", "Agrupa a seleção num modelo"), tr!("Select what should go into the model", "Selecione o que vai entrar no modelo"), Cmd::GroupModel, has_sel),
            (Icon::Folder, tr!("Folder", "Pasta"), tr!("Groups the selection into a folder", "Agrupa a seleção numa pasta"), tr!("Select what should go into the folder", "Selecione o que vai entrar na pasta"), Cmd::GroupFolder, has_sel),
            (Icon::Ungroup, tr!("Ungroup", "Desagrupar"), tr!("Undoes the model or folder", "Desfaz o modelo ou a pasta"), tr!("Select a model or a folder", "Selecione um modelo ou uma pasta"), Cmd::Ungroup, groups),
        ];
        let mesh_label = tr!("Edit Mesh", "Editar malha");
        let snaps = [tr!("Grid", "Grade"), tr!("Angle", "Ângulo"), tr!("Collide", "Encostar")];

        // Names next to the icons only when the whole bar fits.
        let text_w = |s: &str| ui.painter().layout_no_wrap(s.to_string(), FontId::proportional(12.5), Color32::PLACEHOLDER).size().x + 6.0;
        let labels: f32 = tools.iter().map(|x| text_w(x.2)).chain(actions.iter().map(|x| text_w(x.1))).chain(snaps.iter().map(|s| text_w(s))).sum::<f32>() + text_w(mesh_label);
        let compact = ui.available_width() < 690.0 + labels;
        let name = |s: &'static str| if compact { None } else { Some(s) };

        {
            // Snapping, right-aligned (laid out from the right, so in reverse).
            let mut cfg_changed = false;
            egui::Frame::new().fill(t.panel).corner_radius(ISLAND_R).inner_margin(egui::Margin::same(3)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                cfg_changed |= toggle_btn(
                    ui,
                    t,
                    Icon::Collide,
                    name(snaps[2]),
                    &mut self.cfg.collide,
                    tr!(
                        "While dragging, the part stops flush against its neighbours (walls, sides, ground) instead of passing through them",
                        "Ao arrastar, a peça para rente às vizinhas (paredes, laterais, chão) em vez de atravessá-las"
                    ),
                );
                sep(ui, t);
                cfg_changed |= ui
                    .add_sized([52.0, 24.0], egui::DragValue::new(&mut self.cfg.rot_snap).range(1.0..=90.0).speed(0.5).suffix("°"))
                    .on_hover_text(tr!("Rotation step", "Passo das rotações"))
                    .changed();
                cfg_changed |= toggle_btn(ui, t, Icon::Angle, name(snaps[1]), &mut self.cfg.rot_snap_on, tr!("Snap rotations", "Encaixar rotações"));
                sep(ui, t);
                cfg_changed |= ui
                    .add_sized([52.0, 24.0], egui::DragValue::new(&mut self.cfg.move_snap).range(0.05..=64.0).speed(0.05).max_decimals(2))
                    .on_hover_text(tr!("Grid size, in studs", "Tamanho da grade, em studs"))
                    .changed();
                cfg_changed |= toggle_btn(ui, t, Icon::Grid, name(snaps[0]), &mut self.cfg.move_snap_on, tr!("Snap movement to the grid", "Encaixar movimentos na grade"));
            });
            if cfg_changed {
                self.cfg.save();
            }

            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                bar_group(ui, t, |ui| {
                    for (tool, icon, label, tip, cmd) in tools {
                        if tool_btn(ui, t, icon, name(label), self.tool == tool && !editing, &self.tip(tip, cmd)) {
                            self.exit_edit();
                            self.acts.push(Act::Tool(tool));
                        }
                    }
                });
                for group in actions.chunks(3) {
                    bar_group(ui, t, |ui| {
                        for (icon, label, tip, needs, cmd, enabled) in group {
                            let tip = if *enabled { self.tip(tip, *cmd) } else { format!("{}\n\n{}", self.tip(tip, *cmd), needs) };
                            if action_btn(ui, t, *icon, name(label), *enabled, &tip) {
                                self.run_cmd(*cmd);
                            }
                        }
                    });
                }
                bar_group(ui, t, |ui| {
                    let tip = self.tip(tr!("Move the part's vertices, edges and faces", "Mover vértices, arestas e faces da peça"), Cmd::EditMesh);
                    if tool_btn(ui, t, Icon::Mesh, name(mesh_label), editing, &tip) {
                        self.acts.push(Act::EditMesh);
                    }
                });
            });
        }
    }

    // ---- left: pieces and their options -------------------------------------

    pub fn left_panel(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        egui::SidePanel::left("create")
            .resizable(true)
            .show_separator_line(false)
            .default_width(238.0)
            .width_range(208.0..=400.0)
            .frame(egui::Frame::new().fill(t.backdrop()).inner_margin(egui::Margin { left: GAP, right: GAP, top: 0, bottom: 0 }))
            .show(ctx, |ui| {
                island(t).show(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    let tabs = [(LeftTab::Create, tr!("Create", "Criar")), (LeftTab::Presets, "Presets")];
                    if let Some(tab) = segmented(ui, t, "left_tabs", &tabs, self.left_tab, true, t.field) {
                        self.left_tab = tab;
                    }
                    ui.add_space(2.0);
                    match self.left_tab {
                        LeftTab::Create => {
                            egui::ScrollArea::vertical().id_salt("create").auto_shrink([false, false]).show(ui, |ui| scroll_body(ui, |ui| self.create_tab(ui)));
                        }
                        LeftTab::Presets => self.presets_tab(ui),
                    }
                });
            });
    }

    /// The palette: every piece that can be drawn, grouped, with the options
    /// of the chosen one below.
    fn create_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let tl = |icon, label, tip, tool, cmd| Tile { icon, label, tip, tool, cmd: Some(cmd), active: self.tool == tool };
        let shapes = [
            tl(Icon::Block, tr!("Block", "Bloco"), tr!("Draw a block on the ground, on top of a part or on a wall", "Desenhar um bloco no chão, sobre uma peça ou numa parede"), Tool::Block, Cmd::ToolBlock),
            tl(Icon::Ramp, tr!("Ramp", "Rampa"), tr!("Draw a ramp", "Desenhar uma rampa"), Tool::Ramp, Cmd::ToolRamp),
        ];
        let structure = [
            tl(Icon::Wall, tr!("Wall", "Parede"), tr!("Draw walls point by point", "Desenhar paredes ponto a ponto"), Tool::Wall, Cmd::ToolWall),
            tl(Icon::Room, tr!("Room", "Sala"), tr!("Draw a room with four walls", "Desenhar uma sala com quatro paredes"), Tool::Room, Cmd::ToolRoom),
            tl(Icon::Floor, tr!("Floor", "Piso"), tr!("Draw a floor", "Desenhar um piso"), Tool::Floor, Cmd::ToolFloor),
            tl(Icon::Stairs, tr!("Stairs", "Escada"), tr!("Draw stairs", "Desenhar uma escada"), Tool::Stairs, Cmd::ToolStairs),
        ];
        let openings = [
            tl(
                Icon::Door,
                tr!("Door", "Porta"),
                tr!("Cut a door in a wall. Drag an existing door to move it.", "Abrir uma porta numa parede. Arraste uma porta existente para movê-la."),
                Tool::Door,
                Cmd::ToolDoor,
            ),
            tl(
                Icon::Window,
                tr!("Window", "Janela"),
                tr!(
                    "Cut a window anywhere on a wall, floor or ceiling. Drag an existing window to move it.",
                    "Abrir uma janela em qualquer ponto de uma parede, piso ou teto. Arraste uma janela existente para movê-la."
                ),
                Tool::Window,
                Cmd::ToolWindow,
            ),
        ];
        for (title, tiles) in [(tr!("SHAPES", "FORMAS"), &shapes[..]), (tr!("STRUCTURE", "ESTRUTURA"), &structure[..]), (tr!("OPENINGS", "ABERTURAS"), &openings[..])] {
            section(ui, t, title);
            self.tile_grid(ui, tiles);
        }
        self.tool_options(ui);
        ui.add_space(4.0);
    }

    fn tile_grid(&mut self, ui: &mut egui::Ui, tiles: &[Tile]) {
        let t = self.theme();
        let gap = 6.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / 66.0).floor() as usize).clamp(2, 6);
        let w = ((avail - gap * (cols - 1) as f32) / cols as f32).floor();
        for row in tiles.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for tl in row {
                    let tip = match tl.cmd {
                        Some(cmd) => self.tip(tl.tip, cmd),
                        None => tl.tip.to_string(),
                    };
                    if !tile(ui, t, tl, w, &tip).clicked() {
                        continue;
                    }
                    if tl.active {
                        // Clicking the piece in use puts it away.
                        self.acts.push(Act::Tool(Tool::Select));
                        continue;
                    }
                    self.acts.push(Act::Tool(tl.tool));
                }
            });
            ui.add_space(1.0);
        }
    }

    /// Options of the piece being drawn.
    fn tool_options(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let tool = self.tool;
        section(ui, t, tr!("OPTIONS", "OPÇÕES"));
        if !tool.is_layout() {
            ui.label(
                egui::RichText::new(tr!(
                    "Pick a piece above and drag in the scene to draw it. Its options show up here.",
                    "Escolha uma peça acima e arraste na cena para desenhá-la. As opções dela aparecem aqui."
                ))
                .size(12.0)
                .color(t.text_dim),
            );
            return;
        }
        let (icon, name) = self.tool_face();
        let rotate_key = self.keys.text(Cmd::RotateY);
        let preset = self.preset_sel.and_then(|i| self.presets.get(i)).map_or(String::new(), |p| p.name.clone());
        let (mut turn, mut reroll) = (false, false);
        let p = &mut self.params;
        egui::Frame::new().stroke(Stroke::new(1.0_f32, t.border)).corner_radius(9).inner_margin(egui::Margin::same(9)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                icons::paint(ui.painter(), r.shrink(1.0), icon, t.accent);
                ui.label(semi(if tool == Tool::Stamp { preset.as_str() } else { name }, 13.0).color(t.text));
            });
            if matches!(tool, Tool::Block | Tool::Wall | Tool::Room | Tool::Stairs | Tool::Ramp) {
                opt_num(ui, t, tr!("Height", "Altura"), &mut p.height, 0.1..=500.0, 0.25);
            }
            if matches!(tool, Tool::Wall | Tool::Room) {
                opt_num(ui, t, tr!("Thickness", "Espessura"), &mut p.thickness, 0.1..=50.0, 0.1);
            }
            match tool {
                Tool::Wall => {
                    ui.checkbox(&mut p.extend, tr!("Close corners", "Fechar cantos"));
                }
                Tool::Room => {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut p.room_floor, tr!("Floor", "Piso"));
                        ui.checkbox(&mut p.room_ceiling, tr!("Ceiling", "Teto"));
                    });
                }
                Tool::Stairs => {
                    opt_num(ui, t, tr!("Step", "Degrau"), &mut p.step, 0.1..=20.0, 0.05);
                }
                Tool::Door => {
                    opt_num(ui, t, tr!("Width", "Largura"), &mut p.door_w, 0.5..=100.0, 0.25);
                    opt_num(ui, t, tr!("Height", "Altura"), &mut p.door_h, 0.5..=100.0, 0.25);
                }
                Tool::Window => {
                    opt_num(ui, t, tr!("Width", "Largura"), &mut p.win_w, 0.5..=100.0, 0.25);
                    opt_num(ui, t, tr!("Height", "Altura"), &mut p.win_h, 0.5..=100.0, 0.25);
                    ui.checkbox(&mut p.win_fixed, tr!("Fixed sill", "Peitoril fixo")).on_hover_text(tr!(
                        "Off: the window goes where you click. On: always at the sill height.",
                        "Desligado: a janela fica onde você clicar. Ligado: sempre na altura do peitoril."
                    ));
                    if p.win_fixed {
                        opt_num(ui, t, tr!("Sill", "Peitoril"), &mut p.win_sill, 0.0..=100.0, 0.25);
                    }
                }
                Tool::Stamp => {
                    ui.horizontal_wrapped(|ui| {
                        turn = ui.button(tr!("Rotate 90°", "Girar 90°")).on_hover_text(&rotate_key).clicked();
                        reroll = ui
                            .button(tr!("Reroll", "Sortear de novo"))
                            .on_hover_text(tr!("Rolls another combination of rotation, size and color", "Sorteia outra combinação de rotação, tamanho e cor"))
                            .clicked();
                    });
                }
                _ => {}
            }
            if matches!(tool, Tool::Floor) || (tool == Tool::Room && (p.room_floor || p.room_ceiling)) {
                opt_num(ui, t, tr!("Floor thickness", "Espessura do piso"), &mut p.floor, 0.1..=50.0, 0.1);
            }
            if matches!(tool, Tool::Door | Tool::Window) {
                ui.label(
                    egui::RichText::new(tr!(
                        "Click a wall to cut it. Drag a door or window that already exists to move it, even onto another wall.",
                        "Clique numa parede para abrir. Arraste uma porta ou janela que já existe para movê-la, até para outra parede."
                    ))
                    .size(11.5)
                    .color(t.text_dim),
                );
                return;
            }
            opt_num(ui, t, tr!("Level Y", "Nível Y"), &mut p.base_y, -1000.0..=1000.0, 0.5).on_hover_text(tr!(
                "Height at which the floor plan is drawn. In the 3D view, drawing on top of a part uses its height.",
                "Altura em que a planta é desenhada. Na vista 3D, desenhar sobre o topo de uma peça usa a altura dela."
            ));
            if tool != Tool::Stamp {
                opt_row(ui, t, tr!("Color", "Cor"), |ui| {
                    ui.color_edit_button_srgb(&mut p.color);
                    if let Some(c) = color_field(ui, "tool_color_hex", p.color) {
                        p.color = c;
                    }
                });
                if let Some(c) = palette_grid(ui, t, p.color) {
                    p.color = c;
                }
            }
        });
        if turn {
            self.stamp_yaw = (self.stamp_yaw + 1) % 4;
        }
        if reroll {
            self.stamp_seed = presets::next_seed(self.stamp_seed);
        }
    }

    // ---- status bar --------------------------------------------------------

    pub fn status_bar(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        egui::TopBottomPanel::bottom("status")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(t.backdrop()).inner_margin(egui::Margin { left: GAP + 2, right: GAP + 6, top: 5, bottom: 5 }))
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
                            let (icon, name) = if self.edit.is_some() { (Icon::Mesh, tr!("Edit Mesh", "Editar malha")) } else { self.tool_face() };
                            let galley = ui.painter().layout_no_wrap(name.to_string(), FontId::new(11.5, semibold()), t.text);
                            let (chip, _) = ui.allocate_exact_size(vec2(galley.size().x + 34.0, 21.0), Sense::hover());
                            ui.painter().rect_filled(chip, 6.0, t.panel);
                            icons::paint(ui.painter(), Rect::from_center_size(pos2(chip.left() + 13.0, chip.center().y), vec2(12.0, 12.0)), icon, t.accent);
                            ui.painter().galley(pos2(chip.left() + 25.0, chip.center().y - galley.size().y * 0.5), galley, t.text);
                            let carrying = matches!(self.tool, Tool::Select | Tool::Door | Tool::Window) && (self.hover_open.is_some() || self.selected_opening().is_some());
                            let hint = if self.edit.is_some() {
                                tr!(
                                    "Click vertices, edges or faces and drag the arrows to shape the part · Shift adds · Esc finishes",
                                    "Clique em vértices, arestas ou faces e arraste as setas para moldar a peça · Shift soma · Esc conclui"
                                )
                                .to_string()
                            } else if carrying {
                                tr!(
                                    "Drag the door or window to move it along the wall or onto another wall · click selects it · Del removes it · Alt ignores it",
                                    "Arraste a porta ou janela para movê-la pela parede ou para outra parede · clique seleciona · Del remove · Alt ignora"
                                )
                                .to_string()
                            } else {
                                let align = self.keys.text(Cmd::Align);
                                let align = if align.is_empty() { tr!("the align key", "a tecla de alinhar").to_string() } else { align };
                                self.tool.hint().replace("{key}", &self.cfg.lift_key).replace("{align}", &align)
                            };
                            ui.add(egui::Label::new(egui::RichText::new(hint).size(12.0).color(t.text_dim)).truncate());
                        });
                    });
                });
            });
    }

    // ---- right: explorer and properties --------------------------------------

    pub fn right_panel(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let bg = t.backdrop();
        egui::SidePanel::right("side")
            .resizable(true)
            .show_separator_line(false)
            .default_width(266.0)
            .width_range(224.0..=460.0)
            .frame(egui::Frame::new().fill(bg).inner_margin(egui::Margin { left: GAP, right: GAP, top: 0, bottom: 0 }))
            .show(ctx, |ui| {
                let h = ui.available_height();
                egui::TopBottomPanel::top("explorer")
                    .resizable(true)
                    .show_separator_line(false)
                    .default_height((h * 0.44).round())
                    .height_range(110.0..=(h - 150.0).max(110.0))
                    .frame(egui::Frame::new().fill(bg).inner_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: GAP }))
                    .show_inside(ui, |ui| {
                        island(t).show(ui, |ui| {
                            ui.set_min_height(ui.available_height());
                            self.explorer(ui);
                        });
                    });
                egui::CentralPanel::default().frame(egui::Frame::new().fill(bg)).show_inside(ui, |ui| {
                    island(t).show(ui, |ui| {
                        ui.set_min_height(ui.available_height());
                        panel_title(ui, t, tr!("Properties", "Propriedades"), |_| {});
                        egui::ScrollArea::vertical().id_salt("props").auto_shrink([false, false]).show(ui, |ui| scroll_body(ui, |ui| self.properties(ui)));
                    });
                });
            });
    }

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

    fn explorer(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let mut add_folder = false;
        panel_title(ui, t, tr!("Explorer", "Explorador"), |ui| {
            add_folder = mini_btn(ui, t, Icon::Plus, tr!("New empty folder", "Nova pasta vazia"));
        });
        if add_folder {
            self.push_undo();
            let parent = self.insert_parent();
            let id = self.scene.add(parent, None, tr!("Folder", "Pasta"), Kind::Folder);
            self.set_sel(vec![id]);
            self.touch();
            self.acts.push(Act::Rename(id));
        }
        let left = ui.cursor().left();
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(tr!("Search…", "Buscar…"))
                .desired_width(f32::INFINITY)
                .margin(egui::Margin { left: 26, right: 6, top: 4, bottom: 4 }),
        );
        icons::paint(ui.painter(), Rect::from_center_size(pos2(left + 14.0, field.rect.center().y), vec2(12.0, 12.0)), Icon::Search, t.text_dim);
        ui.add_space(2.0);

        let mut rows = Vec::new();
        let needle = self.search.trim().to_lowercase();
        if needle.is_empty() {
            self.collect_rows(ROOT, 0, &mut rows);
        } else {
            self.search_rows(ROOT, &needle, &mut rows);
        }
        // A rename that just started (F2, menu) must show its row: the list only
        // draws the rows in view, so leave the search and scroll there first.
        let pending = self.renaming.as_ref().filter(|r| r.focus).map(|r| r.id);
        if let Some(rid) = pending {
            if !rows.iter().any(|(id, _)| *id == rid) && !needle.is_empty() {
                self.search.clear();
                rows.clear();
                self.collect_rows(ROOT, 0, &mut rows);
            }
        }
        ui.spacing_mut().item_spacing.y = 1.0;
        let mut area = egui::ScrollArea::vertical().id_salt("tree").auto_shrink([false, false]);
        if let Some(i) = pending.and_then(|rid| rows.iter().position(|(id, _)| *id == rid)) {
            let step = ROW_H + 1.0;
            let (cur, view) = ui.data(|d| d.get_temp::<(f32, f32)>(egui::Id::new("explorer_scroll"))).unwrap_or((0.0, ui.available_height()));
            let view = view.max(step);
            let (top, bottom) = (i as f32 * step, i as f32 * step + ROW_H);
            if top < cur || bottom > cur + view {
                area = area.vertical_scroll_offset((top - view * 0.4).max(0.0));
            }
        }
        let out = area.show_rows(ui, ROW_H, rows.len(), |ui, range| {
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
                        tr!("Empty scene. Pick a piece on the left and draw in the viewport.", "Cena vazia. Escolha uma peça à esquerda e desenhe na viewport.")
                    } else {
                        tr!("Nothing found.", "Nada encontrado.")
                    })
                    .size(12.0)
                    .color(t.text_dim),
                );
            }
        });
        ui.data_mut(|d| d.insert_temp(egui::Id::new("explorer_scroll"), (out.state.offset.y, out.inner_rect.height())));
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
                pt.rect_filled(rect, 8.0, bg);
                if chosen && !active {
                    pt.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, t.accent), StrokeKind::Inside);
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
                if accent_btn(ui, t, None, tr!("Place in scene", "Colocar na cena")).clicked() {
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
            p.rect_filled(rect, 6.0, t.accent);
        } else if resp.hovered() {
            p.rect_filled(rect, 6.0, t.hover);
        }
        if resp.dnd_hover_payload::<Id>().is_some() && resp.contains_pointer() {
            p.rect_stroke(rect, 6.0, Stroke::new(1.5_f32, t.accent), StrokeKind::Inside);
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
                } else {
                    match &part.shape {
                        Shape::Wedge => {
                            p.add(egui::Shape::convex_polygon(vec![ir.left_bottom(), ir.right_bottom(), ir.right_top()], c, Stroke::NONE));
                        }
                        _ => {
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
            }
        }
        x += 20.0;

        let eye = Rect::from_center_size(pos2(rect.right() - 12.0, cy), vec2(18.0, 18.0));
        let lock = Rect::from_center_size(pos2(rect.right() - 31.0, cy), vec2(18.0, 18.0));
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
                let targets: Vec<Id> = r.ids.iter().copied().filter(|i| self.scene.exists(*i) && self.scene.node(*i).name != text).collect();
                if !cancel && !text.is_empty() && !targets.is_empty() {
                    self.push_undo();
                    for i in targets {
                        self.scene.node_mut(i).name = text.clone();
                    }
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
            if locked || resp.hovered() {
                paint_lock(&p, lock.center(), locked, fg.gamma_multiply(if locked { 0.9 } else { 0.6 }));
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
            } else if lock.contains(pos) {
                // Locked parts can't be picked in the viewport, only here in the explorer.
                if selected {
                    self.set_flag(|n| n.locked = !locked);
                } else {
                    self.push_undo();
                    self.scene.node_mut(id).locked = !locked;
                    self.touch();
                }
            } else {
                self.explorer_select(ui, id, rows);
            }
        }
        let dpos = click_pos.unwrap_or(rect.center());
        // only rename if the row was already selected (avoids renaming when quickly clicking different rows)
        if resp.double_clicked() && selected && !arrow.contains(dpos) && !eye.contains(dpos) && !lock.contains(dpos) {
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

    fn properties(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let sel: Vec<Id> = self.sel.iter().copied().filter(|id| self.scene.exists(*id)).collect();
        if sel.is_empty() {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tr!("Nothing selected.", "Nada selecionado.")).color(t.text_dim));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tr!(
                    "Pick a piece on the left and draw it in the scene. Then select it to adjust its name, color, position, size and shape.",
                    "Escolha uma peça à esquerda e desenhe na cena. Depois selecione-a para ajustar nome, cor, posição, tamanho e forma.",
                ))
                .color(t.text_dim)
                .size(12.0),
            );
            return;
        }
        let parts = self.selected_parts();
        let single = if sel.len() == 1 { Some(sel[0]) } else { None };

        // The door or window that was clicked comes first.
        self.opening_props(ui);

        // Name and kind
        if let Some(id) = single {
            let node = self.scene.node(id);
            let kind_label = match &node.kind {
                Kind::Folder => tr!("Folder", "Pasta").to_string(),
                Kind::Model => trf!("Model · {} parts", "Modelo · {} peças", parts.len()),
                Kind::Part(p) => {
                    let base = match &p.merged {
                        Some(m) => trf!("Union of {} items", "União de {} itens", m.sources.len()),
                        None => p.shape.label().to_string(),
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
            let mut c = current;
            opt_row(ui, t, tr!("Custom", "Personalizada"), |ui| {
                if ui.color_edit_button_srgb(&mut c).changed() {
                    new_color = Some(c);
                }
                if let Some(c) = color_field(ui, "sel_color_hex", current) {
                    new_color = Some(c);
                }
            });
            if let Some(c) = palette_grid(ui, t, current) {
                new_color = Some(c);
            }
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
                    if ui
                        .button(tr!("Edit parts", "Editar partes"))
                        .on_hover_text(tr!("Opens the union to move, resize or delete its parts and cuts (double-click)", "Abre a união para mover, redimensionar ou apagar suas peças e recortes (duplo clique)"))
                        .clicked()
                    {
                        self.acts.push(Act::EnterModel(id));
                    }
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

    /// Size and position of the selected door or window.
    fn opening_props(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let Some((id, idx, neg)) = self.selected_opening() else { return };
        let Some(wall) = self.scene.part(id) else { return };
        // Measured along the opening itself, so it also works on a wall that was turned or tilted.
        let up = neg.axes()[1];
        let sill0 = crate::layout::opening_sill(&neg, wall);
        let on_wall = sill0.is_some();
        let sill0 = sill0.unwrap_or(0.0);
        // A door goes a little below the foot of the wall so no rim is left.
        let door = on_wall && sill0 < -0.05;
        let extra = if door { -sill0 } else { 0.0 };
        section(ui, t, if door { tr!("DOOR", "PORTA") } else { tr!("WINDOW", "JANELA") });
        let (mut w, mut h, mut sill) = (neg.size.x, neg.size.y - extra, sill0);
        let mut changed = opt_num(ui, t, tr!("Width", "Largura"), &mut w, 0.25..=500.0, 0.25).changed();
        changed |= opt_num(ui, t, tr!("Height", "Altura"), &mut h, 0.25..=500.0, 0.25).changed();
        if on_wall && !door {
            changed |= opt_num(ui, t, tr!("Sill", "Peitoril"), &mut sill, -500.0..=500.0, 0.25)
                .on_hover_text(tr!("Height of the bottom of the window above the foot of the wall", "Altura da base da janela acima do pé da parede"))
                .changed();
        }
        if changed {
            self.begin_prop_edit();
            let mut n = neg.clone();
            n.size.x = w;
            n.size.y = h + extra;
            // The bottom stays where it is (or follows the sill); the height grows upwards.
            let lift = if on_wall && !door { sill - sill0 } else { 0.0 };
            n.pos += up * ((n.size.y - neg.size.y) * 0.5 + lift);
            self.change_opening(id, idx, n);
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if ui.button(tr!("Remove", "Remover")).on_hover_text("Del").clicked() {
                self.remove_selected_opening();
            }
        });
        ui.label(
            egui::RichText::new(tr!("Drag it in the scene to move it, even onto another wall.", "Arraste na cena para mover, até para outra parede."))
                .size(11.5)
                .color(t.text_dim),
        );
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
                        ui.horizontal(|ui| {
                            ui.label(tr!("Grid texture (asset id)", "Textura de grade (id do asset)"));
                            ui.add(egui::TextEdit::singleline(&mut self.cfg.rbx_texture).desired_width(120.0).hint_text("rbxassetid"))
                                .on_hover_text(tr!(
                                    "Roblox only shows images uploaded to it. Export once without an id: the grid image is saved next to the file. Upload it in Studio (Asset Manager → Images) and type its id here; from then on every export comes textured.",
                                    "O Roblox só mostra imagens enviadas para ele. Exporte uma vez sem id: a imagem da grade é salva ao lado do arquivo. Envie-a no Studio (Asset Manager → Images) e digite o id aqui; daí em diante toda exportação sai com textura.",
                                ));
                        });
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
                            "The map goes into Roblox with the same measurements, in studs. Blocks and ramps become Part and WedgePart. Block cuts (doors, windows, stairwells) come out already cut; other unions come out as a Model with their source parts.",
                            "O mapa entra no Roblox com as mesmas medidas, em studs. Blocos e rampas viram Part e WedgePart. Cortes em bloco (portas, janelas, vãos de escada) já saem cortados; outras uniões saem como Model com as peças de origem.",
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
            let screen = ctx.screen_rect();
            egui::Window::new(tr!("Controls and Shortcuts", "Controles e atalhos")).collapsible(false).resizable(false).pivot(Align2::CENTER_CENTER).default_pos(screen.center()).open(&mut open).show(ctx, |ui| {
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
                            (k(Cmd::Wireframe), tr!("Wireframe: the edges of every polygon", "Wireframe: as arestas de todos os polígonos")),
                        ],
                    ),
                    (
                        tr!("DRAWING", "DESENHO"),
                        vec![
                            (tr!("Drag", "Arrastar").into(), tr!("Block, room, floor, stairs, ramp", "Bloco, sala, piso, escada, rampa")),
                            (trf!("Hold {lift} while drawing", "Segurar {lift} ao desenhar"), tr!("Pull the height with the mouse", "Puxar a altura com o mouse")),
                            (tr!("Block on a wall", "Bloco sobre uma parede").into(), tr!("The block grows out of it", "O bloco nasce saindo dela")),
                            (tr!("Click with Door / Window", "Clique com Porta / Janela").into(), tr!("Cuts the opening at the clicked point", "Abre o vão no ponto clicado")),
                            (tr!("Drag a door / window", "Arrastar uma porta / janela").into(), tr!("Moves it along the wall or onto another wall", "Move pela parede ou para outra parede")),
                            (tr!("Click a door / window, then Del", "Clicar numa porta / janela e Del").into(), tr!("Removes it and closes the wall", "Remove e fecha a parede")),
                            (tr!("Click with a preset", "Clique com um preset").into(), tr!("Places the preset there", "Coloca o preset ali")),
                            (
                                trf!("Hold {} over a part", "Segurar {} sobre uma peça", k(Cmd::Align)),
                                tr!("What you draw, place or drag takes that part's rotation", "O que você desenha, coloca ou arrasta pega a rotação dela"),
                            ),
                        ],
                    ),
                    (
                        tr!("SELECTION AND PARTS", "SELEÇÃO E PEÇAS"),
                        vec![
                            (tr!("Click", "Clique").into(), tr!("Select (Shift or Ctrl adds)", "Selecionar (Shift ou Ctrl soma)")),
                            (tr!("Alt + click", "Alt + clique").into(), tr!("Select the part inside the model", "Selecionar a peça dentro do modelo")),
                            (k(Cmd::PickParts), tr!("Model parts: every click selects the part, not the model (Alt then picks the model)", "Peças do modelo: todo clique seleciona a peça, não o modelo (Alt passa a pegar o modelo)")),
                            (tr!("Double-click", "Duplo clique").into(), tr!("Enter the model, or open a union to change its parts and cuts", "Entrar no modelo, ou abrir uma união para mexer nas peças e recortes")),
                            (tr!("Drag part", "Arrastar peça").into(), tr!("Move; collides with the ground, walls and sides", "Mover; encosta no chão, nas paredes e nas laterais")),
                            (format!("{} / {}", k(Cmd::RotateY), k(Cmd::Tilt)), tr!("Rotate / tilt 90°", "Girar / inclinar 90°")),
                            (k(Cmd::Duplicate), tr!("Duplicate", "Duplicar")),
                            (format!("{} / {}", k(Cmd::GroupModel), k(Cmd::Ungroup)), tr!("Group into model / ungroup", "Agrupar em modelo / desagrupar")),
                            (k(Cmd::Union), tr!("Union: joins the selected parts into one", "Unir: junta as peças selecionadas numa só")),
                            (k(Cmd::Subtract), tr!("Subtract: the selected part cuts everything it runs into", "Recortar: a peça selecionada corta tudo que atravessa")),
                            (k(Cmd::Separate), tr!("Separate: takes a union or a cut apart", "Separar: desmonta uma união ou um recorte")),
                            (k(Cmd::EditMesh), tr!("Edit mesh", "Editar malha")),
                            (k(Cmd::SavePreset), tr!("Save selection as preset", "Salvar seleção como preset")),
                            (k(Cmd::Rename), tr!("Rename", "Renomear")),
                            (k(Cmd::Cancel), tr!("Cancel / leave the mode", "Cancelar / sair do modo")),
                        ],
                    ),
                ];
                let max_h = (screen.height() - 270.0).max(200.0);
                egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                    for (title, list) in &rows {
                        section(ui, t, title);
                        egui::Grid::new(*title).num_columns(2).spacing([18.0, 4.0]).min_col_width(270.0).show(ui, |ui| {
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
                    cfg_changed |= ui
                        .checkbox(&mut self.cfg.shadows, tr!("Shadows and soft shading", "Sombras e sombreado suave"))
                        .on_hover_text(tr!("Sun shadows and soft shade where parts meet. Turn off on slow computers.", "Sombras do sol e sombreado suave onde as peças se encontram. Desligue em computadores lentos."))
                        .changed();
                    if ui.checkbox(&mut self.cfg.wireframe, tr!("Wireframe (polygon edges)", "Wireframe (arestas dos polígonos)")).changed() {
                        self.dirty = true;
                        cfg_changed = true;
                    }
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
                    cfg_changed |= ui
                        .checkbox(&mut self.cfg.pick_parts, tr!("Model parts: a click selects the part, not the model", "Peças do modelo: o clique seleciona a peça, não o modelo"))
                        .on_hover_text(tr!(
                            "With this on, clicking a model selects the part under the mouse. Alt + click does the opposite.",
                            "Ligado, clicar num modelo seleciona a peça sob o mouse. Alt + clique faz o contrário."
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
                            (tr!("Move a door or window", "Mover uma porta ou janela"), tr!("Drag it", "Arrastar")),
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

/// Padlock icon for the explorer rows: closed when locked, open otherwise.
fn paint_lock(p: &egui::Painter, c: egui::Pos2, locked: bool, col: Color32) {
    let body = Rect::from_center_size(pos2(c.x, c.y + 2.5), vec2(9.0, 7.0));
    p.rect_filled(body, 1.5, col);
    let st = Stroke::new(1.4_f32, col);
    let (l, r, top) = (c.x - 2.8, c.x + 2.8, c.y - 4.5);
    let right_end = if locked { body.top() } else { body.top() - 2.5 };
    let mut pts = vec![pos2(l, body.top()), pos2(l, top + 2.0)];
    pts.extend((0..=6).map(|k| {
        let a = std::f32::consts::PI * (1.0 + k as f32 / 6.0);
        pos2(c.x + 2.8 * a.cos(), top + 2.0 + 2.8 * a.sin())
    }));
    pts.push(pos2(r, right_end));
    p.add(egui::Shape::line(pts, st));
}

#[cfg(test)]
mod color_tests {
    use super::parse_color;
    #[test]
    fn pasted_colors() {
        assert_eq!(parse_color("#FF8000"), Some([255, 128, 0]));
        assert_eq!(parse_color("ff8000"), Some([255, 128, 0]));
        assert_eq!(parse_color("#f80"), Some([255, 136, 0]));
        assert_eq!(parse_color("12, 34, 56"), Some([12, 34, 56]));
        assert_eq!(parse_color("Color3.fromRGB(12, 34, 56)"), Some([12, 34, 56]));
        assert_eq!(parse_color("Color3.new(1, 0.5, 0)"), Some([255, 128, 0]));
        assert_eq!(parse_color("rgb(1,2,3)"), Some([1, 2, 3]));
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("blue"), None);
    }
}
