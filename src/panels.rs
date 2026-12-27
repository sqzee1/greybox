//! Interface: shared widgets, menus, the explorer, properties and windows.
//! Where the panels go is decided in `shell.rs`.

use crate::app::{Act, App, Confirm, Opt, Tool};
use crate::camera::View;
use crate::editmesh::{Elem, MeshOp};
use crate::export::Format;
use crate::icons::{self, Icon};
use crate::keys::{self, Cmd, Combo, CMDS};
use crate::modal::Op;
use crate::scene::*;
use crate::theme::{self, mix, semibold, Theme};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
use glam::{EulerRot, Quat, Vec3};

pub const ROW_H: f32 = 24.0;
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

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Text in the heavier font, for titles.
pub fn semi(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, semibold()))
}

pub fn item(ui: &mut egui::Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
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
pub fn tool_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, label: Option<&str>, selected: bool, tip: &str) -> bool {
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
pub fn action_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, label: Option<&str>, enabled: bool, tip: &str) -> bool {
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

pub fn sep(ui: &mut egui::Ui, t: &Theme) {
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

/// The shape of the top of a door or window.
fn top_row(ui: &mut egui::Ui, t: &Theme, top: &mut crate::doors::Top) {
    opt_row(ui, t, tr!("Top", "Topo"), |ui| {
        egui::ComboBox::from_id_salt("open_top").width(88.0).selected_text(top.name()).show_ui(ui, |ui| {
            for s in crate::doors::Top::ALL {
                ui.selectable_value(top, s, s.name());
            }
        });
    });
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
pub fn color_field(ui: &mut egui::Ui, salt: &str, current: [u8; 3]) -> Option<[u8; 3]> {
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

/// The quick colors, eight per row, sized to the width available. `more` goes
/// at the end of the first row.
pub fn palette_grid(ui: &mut egui::Ui, t: &Theme, current: Option<[u8; 3]>, more: Option<&mut dyn FnMut(&mut egui::Ui, f32)>) -> Option<[u8; 3]> {
    let gap = 4.0;
    let cols = if more.is_some() { 9.0 } else { 8.0 };
    let size = ((ui.available_width() - gap * (cols - 1.0)) / cols).floor().clamp(14.0, 24.0);
    let mut picked = None;
    let mut more = more;
    for row in PALETTE.chunks(8) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for c in row {
                if swatch(ui, t, *c, Some(*c) == current, size) {
                    picked = Some(*c);
                }
            }
            if let Some(f) = more.take() {
                f(ui, size);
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
/// Height of a number field.
pub const FIELD_H: f32 = 27.0;

/// A row as tall as a number field from the start, so labels and fields share
/// the same center line.
pub fn row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = FIELD_H;
        ui.horizontal(add).inner
    })
    .inner
}

/// Text centered on the line of the fields next to it. `width` is the column
/// it takes, or none for as much as it needs.
pub fn field_label(ui: &mut egui::Ui, text: egui::RichText, width: Option<f32>, color: Color32) {
    let galley = egui::WidgetText::from(text.color(color)).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let (r, _) = ui.allocate_exact_size(vec2(width.unwrap_or(galley.size().x), FIELD_H), Sense::hover());
    ui.painter().galley(pos2(r.left(), r.center().y - galley.size().y * 0.5), galley, color);
}

pub fn xyz_row(ui: &mut egui::Ui, label: &str, v: &mut [f32; 3], range: std::ops::RangeInclusive<f32>, speed: f32, suffix: &str) -> bool {
    xyz_fields(ui, label, 80.0, v, range, speed, suffix, 2)
}

/// Name and three number fields. `left` is the width of the name's column.
#[allow(clippy::too_many_arguments)]
fn xyz_fields(ui: &mut egui::Ui, label: &str, left: f32, v: &mut [f32; 3], range: std::ops::RangeInclusive<f32>, speed: f32, suffix: &str, decimals: usize) -> bool {
    let mut changed = false;
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), FIELD_H), Sense::hover());
    ui.painter().text(pos2(all.left(), all.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.5), ui.visuals().text_color());
    let w = ((all.width() - left - 12.0) / 3.0).max(36.0);
    for (i, c) in [(0, Color32::from_rgb(229, 72, 77)), (1, Color32::from_rgb(70, 167, 88)), (2, Color32::from_rgb(62, 139, 255))] {
        let at = Rect::from_min_size(pos2(all.left() + left + i as f32 * (w + 6.0), all.top()), vec2(w, FIELD_H - 2.0));
        let r = ui.put(at, egui::DragValue::new(&mut v[i]).speed(speed).range(range.clone()).suffix(suffix).max_decimals(decimals));
        ui.painter().line_segment([at.left_bottom() + vec2(4.0, 0.0), at.right_bottom() - vec2(4.0, 0.0)], Stroke::new(1.5_f32, c));
        changed |= r.changed();
    }
    changed
}

pub fn section(ui: &mut egui::Ui, t: &Theme, title: &str) {
    ui.add_space(8.0);
    ui.label(semi(title, 10.5).color(t.text_dim).extra_letter_spacing(0.7));
    ui.add_space(2.0);
}

/// Header of a panel: its title and, on the right, whatever `add` puts there.
pub fn panel_title(ui: &mut egui::Ui, t: &Theme, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(22.0);
        ui.label(semi(title, 13.0).color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

/// Content of a scrolling panel, leaving a strip on the right for the
/// scroll bar so it never covers a control.
pub fn scroll_body(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 7, top: 0, bottom: 0 }).show(ui, add);
}

/// Small square icon button for panel headers.
pub fn mini_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let (bg, fg) = if resp.hovered() { (t.hover, t.text) } else { (Color32::TRANSPARENT, t.text_dim) };
    ui.painter().rect_filled(rect, 6.0, bg);
    icons::paint(ui.painter(), rect.shrink(4.5), icon, fg);
    resp.on_hover_text(tip).clicked()
}

impl App {
    /// Menu item bound to a command: shows the current shortcut and runs it on click.
    fn mi(&mut self, ui: &mut egui::Ui, label: &str, cmd: Cmd, enabled: bool) {
        let key = self.keys.text(cmd);
        if item(ui, label, &key, enabled) {
            self.run_cmd(cmd);
        }
    }

    pub fn menus(&mut self, ui: &mut egui::Ui) {
        let has_sel = !self.sel.is_empty();
        ui.menu_button(tr!("File", "Arquivo"), |ui| {
            ui.set_min_width(240.0);
            self.mi(ui, tr!("New", "Novo"), Cmd::New, true);
            self.mi(ui, tr!("Open…", "Abrir…"), Cmd::Open, true);
            self.mi(ui, tr!("Save", "Salvar"), Cmd::Save, true);
            self.mi(ui, tr!("Save As…", "Salvar como…"), Cmd::SaveAs, true);
            ui.separator();
            self.mi(ui, tr!("Import 3D Model…", "Importar modelo 3D…"), Cmd::Import, true);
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
            self.mi(ui, tr!("Photo Mode", "Modo foto"), Cmd::Photo, true);
            ui.separator();
            for (v, label, key) in views {
                if ui.add(egui::Button::new(label).shortcut_text(key).selected(self.cam.view == v)).clicked() {
                    self.acts.push(Act::View(v));
                    ui.close_menu();
                }
            }
            ui.separator();
            self.mi(ui, tr!("Focus on Selection", "Focar na seleção"), Cmd::Focus, true);
            ui.separator();
            self.mi(ui, tr!("Explorer", "Explorador"), Cmd::Explorer, true);
            self.mi(ui, tr!("Weather and Music…", "Clima e música…"), Cmd::Ambience, true);
            ui.menu_button(tr!("View Mode", "Modo de vista"), |ui| {
                ui.set_min_width(220.0);
                self.shade_items(ui);
            });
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
            if item(ui, tr!("Close This Hole", "Fechar este buraco"), "Del", true) {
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
        self.mi(ui, tr!("Negate (cuts what it is in)", "Negar (recorta onde estiver)"), Cmd::Negate, has_sel);
        ui.separator();
        self.mi(ui, tr!("Edit Mesh", "Editar malha"), Cmd::EditMesh, has_sel);
        self.mi(ui, tr!("Replace with a 3D Model…", "Substituir por modelo 3D…"), Cmd::Replace, has_sel);
        if let Some((id, at)) = self.menu_at.filter(|(id, _)| self.scene.part(*id).map_or(false, |p| crate::walls::wall_line(p).is_some())) {
            if item(ui, tr!("Add a Point to the Wall Here", "Criar um ponto na parede aqui"), tr!("Double-click", "Duplo clique"), true) {
                let now = self.now;
                if self.in_run(id) {
                    let run = self.scene.node(id).parent;
                    self.split_run(run, at, now);
                } else {
                    self.split_wall(id, at, now);
                }
            }
        }
        for (name, cmd) in [
            (tr!("Move", "Mover"), Cmd::Do(Op::Move)),
            (tr!("Rotate", "Girar"), Cmd::Do(Op::Rotate)),
            (tr!("Scale", "Escala"), Cmd::Do(Op::Scale)),
            (tr!("Mirror", "Espelhar"), Cmd::Do(Op::Mirror)),
            (tr!("Rotate 90°", "Girar 90°"), Cmd::RotateY),
            (tr!("Tilt 90°", "Inclinar 90°"), Cmd::Tilt),
        ] {
            self.mi(ui, name, cmd, has_sel);
        }
        ui.separator();
        self.mi(ui, tr!("Hide", "Esconder"), Cmd::Hide, has_sel);
        self.mi(ui, tr!("Hide Everything Else", "Esconder o resto"), Cmd::HideRest, has_sel);
        self.mi(ui, tr!("Show What Is Hidden", "Mostrar o que está escondido"), Cmd::ShowAll, true);
    }

    /// What can be done with the picked elements of a mesh.
    pub fn mesh_items(&mut self, ui: &mut egui::Ui) {
        let some = self.edit.as_ref().map_or(false, |e| e.count() > 0);
        let groups: [&[(&str, Cmd, bool)]; 4] = [
            &[
                (tr!("Extrude", "Extrudar"), Cmd::InMesh(Op::Extrude), some),
                (tr!("Inset", "Inset (face para dentro)"), Cmd::InMesh(Op::Inset), some),
                (tr!("Bevel", "Chanfrar"), Cmd::InMesh(Op::Bevel), some),
                (tr!("Loop Cut", "Corte em anel"), Cmd::InMesh(Op::LoopCut), true),
                (tr!("Knife", "Faca"), Cmd::InMesh(Op::Knife), true),
                (tr!("Slide", "Deslizar"), Cmd::InMesh(Op::Slide), some),
            ],
            &[
                (tr!("Fill", "Preencher"), Cmd::Mesh(MeshOp::Fill), some),
                (tr!("Bridge", "Ponte"), Cmd::Mesh(MeshOp::Bridge), some),
                (tr!("Connect", "Ligar"), Cmd::Mesh(MeshOp::Connect), some),
                (tr!("Subdivide", "Subdividir"), Cmd::Mesh(MeshOp::Subdivide), some),
                (tr!("Merge…", "Fundir…"), Cmd::MergeMenu, some),
                (tr!("Merge Close Vertices", "Fundir vértices próximos"), Cmd::Mesh(MeshOp::Weld), true),
            ],
            &[
                (tr!("Pick the Loop", "Escolher o laço"), Cmd::Mesh(MeshOp::Loop), some),
                (tr!("Pick the Ring", "Escolher o anel"), Cmd::Mesh(MeshOp::Ring), some),
                (tr!("Pick Everything Joined", "Escolher tudo que está ligado"), Cmd::Mesh(MeshOp::Linked), some),
                (tr!("Pick All", "Escolher tudo"), Cmd::SelectAll, true),
                (tr!("Invert", "Inverter"), Cmd::Invert, true),
            ],
            &[
                (tr!("Flip Faces", "Virar faces"), Cmd::Mesh(MeshOp::Flip), some),
                (tr!("Turn Outwards", "Virar para fora"), Cmd::Mesh(MeshOp::Outwards), true),
                (tr!("Dissolve", "Dissolver"), Cmd::Mesh(MeshOp::Dissolve), some),
                (tr!("Delete…", "Excluir…"), Cmd::DeleteMenu, some),
                (tr!("Finish Editing", "Concluir edição"), Cmd::EditMesh, true),
            ],
        ];
        for (i, g) in groups.iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            for (name, cmd, on) in g.iter() {
                self.mi(ui, name, *cmd, *on);
            }
        }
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
        Self::face_of(self.tool)
    }

    pub fn face_of(tool: Tool) -> (Icon, &'static str) {
        match tool {
            Tool::Select => (Icon::Select, tr!("Select", "Selecionar")),
            Tool::Move => (Icon::Move, tr!("Move", "Mover")),
            Tool::Scale => (Icon::Scale, tr!("Scale", "Escala")),
            Tool::Rotate => (Icon::Rotate, tr!("Rotate", "Girar")),
            Tool::Block => (Icon::Block, tr!("Block", "Bloco")),
            Tool::Wall => (Icon::Wall, tr!("Wall / fence", "Muro / cerca")),
            Tool::Room => (Icon::Room, tr!("Room", "Sala")),
            Tool::Floor => (Icon::Floor, tr!("Floor", "Piso")),
            Tool::Stairs => (Icon::Stairs, tr!("Stairs", "Escada")),
            Tool::Ramp => (Icon::Ramp, tr!("Ramp", "Rampa")),
            Tool::Door => (Icon::Door, tr!("Door / window", "Porta / janela")),
            Tool::Hole => (Icon::Hole, tr!("Hole", "Vão")),
            Tool::Stamp => (Icon::Preset, "Preset"),
            Tool::Brush => (Icon::Brush, tr!("Brush", "Pincel")),
            Tool::Ruler => (Icon::Ruler, tr!("Ruler", "Régua")),
        }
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

    /// Opens the folders and models a row is in, and closes the ones that were
    /// only opened for the last one shown.
    fn follow_row(&mut self, id: Id) {
        let mut up = Vec::new();
        let mut p = self.scene.node(id).parent;
        while p != ROOT {
            up.push(p);
            p = self.scene.node(p).parent;
        }
        for old in std::mem::take(&mut self.auto_open) {
            if up.contains(&old) {
                self.auto_open.push(old);
            } else if old != id {
                self.expanded.remove(&old);
            }
        }
        for p in up {
            if self.expanded.insert(p) {
                self.auto_open.push(p);
            }
        }
    }

    pub fn explorer(&mut self, ui: &mut egui::Ui) {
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

        // Whatever was just selected in the scene is shown here, with its folders open.
        let mut goal = None;
        if self.shown_sel != self.sel {
            self.shown_sel = self.sel.clone();
            goal = self.sel.first().copied().filter(|id| self.scene.exists(*id));
            if let Some(id) = goal {
                self.follow_row(id);
            }
        }
        let mut rows = Vec::new();
        let mut needle = self.search.trim().to_lowercase();
        if let Some(id) = goal.filter(|_| !needle.is_empty()) {
            let mut found = Vec::new();
            self.search_rows(ROOT, &needle, &mut found);
            if !found.iter().any(|r| r.0 == id) {
                self.search.clear();
                needle.clear();
            }
        }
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
        self.explorer_rows = rows.len();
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
        // Out of view, the list glides to it.
        let goal = goal.and_then(|id| rows.iter().position(|r| r.0 == id)).filter(|i| {
            let (cur, view) = ui.data(|d| d.get_temp::<(f32, f32)>(egui::Id::new("explorer_scroll"))).unwrap_or((0.0, 0.0));
            let top = *i as f32 * (ROW_H + 1.0);
            top < cur || top + ROW_H > cur + view
        });
        let smooth = self.fx.on;
        let out = area.show_rows(ui, ROW_H, rows.len(), |ui, range| {
            if let Some(i) = goal {
                let top = ui.max_rect().top() + (i as f32 - range.start as f32) * (ROW_H + 1.0);
                let rect = Rect::from_min_size(pos2(ui.max_rect().left(), top), vec2(1.0, ROW_H));
                let how = if smooth { egui::style::ScrollAnimation::duration(0.22) } else { egui::style::ScrollAnimation::none() };
                ui.scroll_to_rect_animation(rect, Some(egui::Align::Center), how);
            }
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
                        tr!("Empty scene. Pick a piece in the bar below and draw in the scene.", "Cena vazia. Escolha uma peça na barra de baixo e desenhe na cena.")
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
        // What was picked in the list itself is already in view.
        self.shown_sel = self.sel.clone();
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
                // Opened or closed by hand: it stays like that.
                self.auto_open.retain(|o| *o != id);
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
        if self.edit.as_ref().map_or(false, |e| ids.len() != e.items.len() || !e.items.iter().all(|i| ids.contains(&i.part))) {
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

    pub fn begin_prop_edit(&mut self) {
        if !self.prop_session {
            self.push_undo();
            self.prop_session = true;
        }
    }

    /// Title of a part of the panel with an arrow that opens and closes it.
    /// How it was left is kept.
    pub fn fold(&mut self, ui: &mut egui::Ui, t: &Theme, key: &str, title: &str, open: bool) -> bool {
        let open = self.cfg.folds.get(key).copied().unwrap_or(open);
        ui.add_space(8.0);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::click());
        let c = if resp.hovered() { t.text } else { t.text_dim };
        let mut job = egui::text::LayoutJob::default();
        job.append(title, 0.0, egui::TextFormat { font_id: FontId::new(10.5, semibold()), color: c, extra_letter_spacing: 0.7, ..Default::default() });
        let g = ui.painter().layout_job(job);
        ui.painter().galley(pos2(r.left(), r.center().y - g.size().y * 0.5), g, c);
        // It turns as it opens.
        let k = ui.ctx().animate_bool_with_time(resp.id.with("fold"), open, 0.12);
        let (s, a) = (3.6, std::f32::consts::FRAC_PI_2 * k);
        let mid = pos2(r.right() - 8.0, r.center().y);
        let at = |x: f32, y: f32| mid + vec2(x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos());
        ui.painter().add(egui::Shape::line(vec![at(-s * 0.5, -s), at(s * 0.5, 0.0), at(-s * 0.5, s)], Stroke::new(1.5_f32, c)));
        if resp.on_hover_text(if open { tr!("Hide", "Esconder") } else { tr!("Show", "Mostrar") }).clicked() {
            self.cfg.folds.insert(key.into(), !open);
            self.cfg.save();
        }
        ui.add_space(2.0);
        open
    }

    pub fn properties(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let sel: Vec<Id> = self.sel.iter().copied().filter(|id| self.scene.exists(*id)).collect();
        if sel.is_empty() {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tr!("Nothing selected.", "Nada selecionado.")).color(t.text_dim));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tr!(
                    "Pick a piece in the bar below and draw it in the scene. Then select it to adjust its name, color, position, size and shape.",
                    "Escolha uma peça na barra de baixo e desenhe na cena. Depois selecione-a para ajustar nome, cor, posição, tamanho e forma.",
                ))
                .color(t.text_dim)
                .size(12.0),
            );
            return;
        }
        let parts = self.selected_parts();
        let single = if sel.len() == 1 { Some(sel[0]) } else { None };

        // The door or window that was clicked comes first, then the points of a wall.
        self.opening_props(ui);
        self.run_props(ui);

        // Name and kind
        if let Some(id) = single {
            let node = self.scene.node(id);
            let kind_label = match &node.kind {
                Kind::Folder => tr!("Folder", "Pasta").to_string(),
                Kind::Model => trf!("Model · {} parts", "Modelo · {} peças", parts.len()),
                Kind::Part(p) => {
                    let base = match &p.merged {
                        Some(m) => trf!("Union of {} items", "União de {} itens", m.sources.len()),
                        // A wall cut at an angle is still a wall.
                        None if p.wall.is_some() => tr!("Wall", "Muro").to_string(),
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
            // Up here because what is below changes with it: it stays under the
            // mouse to be turned back.
            let negative = self.scene.part(id).map(|p| p.negative);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(kind_label).size(12.0).color(t.text_dim));
                let Some(mut negative) = negative else { return };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .checkbox(&mut negative, tr!("Negate", "Negar"))
                        .on_hover_text(tr!("The part becomes a cut in whatever it is in. Click the hole to make it a part again.", "A peça vira um recorte onde estiver encostada. Clique no buraco para ela voltar a ser peça."))
                        .changed()
                    {
                        self.acts.push(Act::Negate);
                    }
                });
            });
        } else {
            ui.label(trf!("{} items selected · {} parts", "{} itens selecionados · {} peças", sel.len(), parts.len()));
        }

        // Color
        if let Some(coat) = parts.first().and_then(|id| self.scene.part(*id)).map(|p| self.coat_of(p)) {
            let open = self.fold(ui, t, "color", tr!("COLOR", "COR"), true);
            let mut pick = None;
            opt_row(ui, t, tr!("Custom", "Personalizada"), |ui| {
                pick = crate::paint::button(ui, t, "sel_color", &coat, vec2(40.0, 22.0), false);
                if coat.bare || coat.grad.is_some() {
                    ui.label(crate::paint::name(&coat).color(t.text));
                } else if let Some(c) = color_field(ui, "sel_color_hex", coat.color) {
                    pick = Some(crate::paint::Pick::Color(c));
                }
            });
            if open {
                pick = crate::paint::quick(ui, t, &coat).or(pick);
            }
            if let Some(p) = pick {
                self.paint_parts(&parts, &p);
            }
        }

        if !parts.is_empty() && self.edit.is_none() {
            self.material_section(ui, t, &parts);
        }

        // Transform
        let step = if self.cfg.move_snap_on { self.cfg.move_snap } else { 0.1 };
        let vec3_row = |ui: &mut egui::Ui, label: &str, v: &mut Vec3, speed: f32, min: f32| -> bool {
            let mut a = v.to_array();
            let changed = xyz_fields(ui, label, 64.0, &mut a, min..=f32::MAX, speed, "", 3);
            if changed {
                *v = Vec3::from_array(a);
            }
            changed
        };

        let single_part = single.filter(|id| self.scene.part(*id).is_some());
        if let Some(id) = single_part {
            let part = self.scene.part(id).unwrap();
            let (mut pos, mut size) = (part.pos, part.size);
            let (ry, rx, rz) = part.rot.to_euler(EulerRot::YXZ);
            // Add 0.0 so "-0" is never shown.
            let mut rot = Vec3::new(rx.to_degrees(), ry.to_degrees(), rz.to_degrees()).map(|a| (a * 1000.0).round() / 1000.0 + 0.0);
            section(ui, t, tr!("TRANSFORM", "TRANSFORMAÇÃO"));
            let pc = vec3_row(ui, tr!("Position", "Posição"), &mut pos, step, f32::MIN);
            let sc = vec3_row(ui, tr!("Size", "Tamanho"), &mut size, step, MIN_SIZE);
            let rc = vec3_row(ui, tr!("Rotation", "Rotação"), &mut rot, 1.0, f32::MIN);
            if pc || sc || rc {
                self.begin_prop_edit();
                if pc && !sc && !rc {
                    let d = pos - self.scene.part(id).map_or(pos, |p| p.pos);
                    self.shift_parts(&[id], d);
                } else if let Some(p) = self.scene.part_mut(id) {
                    p.pos = pos;
                    p.size = size.max(Vec3::splat(MIN_SIZE));
                    if rc {
                        p.rot = Quat::from_euler(EulerRot::YXZ, rot.y.to_radians(), rot.x.to_radians(), rot.z.to_radians());
                    }
                }
                self.touch();
            }
        } else if let Some((lo, hi)) = self.scene.bounds(&parts) {
            let center = (lo + hi) * 0.5;
            let mut pos = center;
            section(ui, t, tr!("TRANSFORM", "TRANSFORMAÇÃO"));
            if vec3_row(ui, tr!("Center", "Centro"), &mut pos, step, f32::MIN) {
                self.begin_prop_edit();
                self.shift_parts(&parts, pos - center);
                self.touch();
            }
            let s = hi - lo;
            ui.label(egui::RichText::new(trf!("Dimensions  {:.2} × {:.2} × {:.2}", "Dimensões  {:.2} × {:.2} × {:.2}", s.x, s.y, s.z)).size(12.0).color(t.text_dim));
        }

        if self.edit.is_none() && !parts.is_empty() && self.selected_opening().is_none() {
            self.model_section(ui, t);
            self.align_section(ui, t);
        }

        // State
        let open = self.fold(ui, t, "state", tr!("STATE", "ESTADO"), true);
        let first = self.scene.node(sel[0]);
        let (mut visible, mut locked) = (first.visible, first.locked);
        if open {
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
        }

        // Quick actions
        if !self.fold(ui, t, "actions", tr!("ACTIONS", "AÇÕES"), true) {
            return;
        }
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

    /// Everything about the selected door or window, a hole or a solid one.
    fn opening_props(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let held = self.held_opening();
        let solid = self.door_selected();
        let Some((id, neg, idx)) = held else {
            // A solid door that is not in any wall.
            if let Some((id, m, d, _)) = solid {
                section(ui, t, if d.door { tr!("DOOR", "PORTA") } else { tr!("WINDOW", "JANELA") });
                let mut new = d;
                opt_num(ui, t, tr!("Width", "Largura"), &mut new.w, 0.5..=500.0, 0.25);
                opt_num(ui, t, tr!("Height", "Altura"), &mut new.h, 0.5..=500.0, 0.25);
                if opt_num(ui, t, tr!("Thickness", "Espessura"), &mut new.d, 0.1..=100.0, 0.05).changed() {
                    new.thick = Some(new.d);
                }
                top_row(ui, t, &mut new.top);
                if new != d {
                    self.begin_prop_edit();
                    let mut at = m.at;
                    at.pos += at.rot * Vec3::Y * ((new.h - d.h) * 0.5);
                    self.change_door(id, at, new);
                }
            }
            return;
        };
        let Some(wall) = self.scene.part(id).map(crate::recipe::uncut) else { return };
        // Measured along the opening itself, so it also works on a wall that was turned or tilted.
        let sill0 = crate::layout::opening_sill(&neg, &wall);
        let on_wall = sill0.is_some();
        let sill0 = sill0.unwrap_or(0.0);
        // A door goes a little below the foot of the wall so no rim is left.
        let door = on_wall && sill0 < -0.05;
        let extra = if door { -sill0 } else { 0.0 };
        let plain = crate::layout::is_opening(&neg);
        let open = neg.open.unwrap_or_default();
        section(ui, t, if !plain { tr!("CUT", "RECORTE") } else if door { tr!("DOOR", "PORTA") } else if on_wall { tr!("WINDOW", "JANELA") } else { tr!("HOLE", "BURACO") });
        let (mut w, mut h, mut sill, mut new) = (neg.size.x, neg.size.y - extra, sill0.max(0.0), open);
        let mut changed = opt_num(ui, t, tr!("Width", "Largura"), &mut w, 0.25..=500.0, 0.25).changed();
        changed |= opt_num(ui, t, tr!("Height", "Altura"), &mut h, 0.25..=500.0, 0.25).changed();
        if on_wall {
            changed |= opt_num(ui, t, tr!("Above the floor", "Acima do chão"), &mut sill, 0.0..=500.0, 0.25)
                .on_hover_text(tr!("Height of its bottom above the foot of the wall. At 0 it is a door.", "Altura da base acima do pé da parede. Em 0 ela é uma porta."))
                .changed();
        }
        if plain && on_wall {
            top_row(ui, t, &mut new.top);
        }
        let mut negate = idx.is_some();
        let flip = ui
            .checkbox(&mut negate, tr!("Negate", "Negar"))
            .on_hover_text(tr!("On: opens the wall. Off: a solid piece set in it.", "Ligado: abre a parede. Desligado: uma peça sólida encaixada nela."))
            .changed();
        let mut deep = solid.as_ref().filter(|_| idx.is_none()).map(|s| s.2.d);
        if let Some(d) = &mut deep {
            changed |= opt_num(ui, t, tr!("Thickness", "Espessura"), d, 0.1..=100.0, 0.05).changed();
        }
        if plain && idx.is_some() {
            let thick = crate::layout::reach(&wall, neg.axes()[2]) * 2.0;
            let mut through = new.deep.map_or(true, |d| d >= thick - 0.01);
            if ui.checkbox(&mut through, tr!("Goes through the wall", "Atravessa a parede")).changed() {
                new.deep = (!through).then_some((thick * 0.5).max(0.05));
            }
            if let Some(d) = new.deep.as_mut().filter(|_| !through) {
                opt_num(ui, t, tr!("Depth", "Profundidade"), d, 0.05..=thick.max(0.1), 0.05);
            }
        }
        changed |= new != open;
        if flip {
            self.acts.push(Act::Negate);
        } else if changed {
            self.begin_prop_edit();
            let was = solid.as_ref().map(|s| (s.2.d, s.2.thick));
            let thick = deep.and_then(|d| if was.map_or(false, |w| (w.0 - d).abs() < 1e-4) { was.and_then(|w| w.1) } else { Some(d) });
            self.reshape_opening(w, h, on_wall.then_some(sill), new, thick);
        }
        ui.add_space(2.0);
        if idx.is_some() {
            ui.horizontal(|ui| {
                if ui.button(tr!("Remove", "Remover")).on_hover_text("Del").clicked() {
                    self.remove_selected_opening();
                }
            });
        }
        ui.label(
            egui::RichText::new(tr!("Drag it in the scene to move it, even onto another wall. The balls pull its sides and the blue arrow its depth.", "Arraste na cena para mover, até para outra parede. As bolinhas puxam os lados e a seta azul, a profundidade."))
                .size(11.5)
                .color(t.text_dim),
        );
    }

    /// Style, measures and points of the selected wall or fence.
    fn run_props(&mut self, ui: &mut egui::Ui) {
        let Some((id, _, run)) = self.run_selected() else { return };
        let t = self.theme();
        section(ui, t, tr!("WALL", "MURO"));
        let (mut new, mut from) = (run.clone(), run.same());
        opt_row(ui, t, tr!("Style", "Estilo"), |ui| {
            egui::ComboBox::from_id_salt("run_style").width(112.0).selected_text(new.style.name()).show_ui(ui, |ui| {
                for s in crate::walls::WallStyle::ALL {
                    ui.selectable_value(&mut new.style, s, s.name());
                }
            });
        });
        if new.style != run.style {
            new = run.restyled(new.style);
        }
        opt_num(ui, t, tr!("Height", "Altura"), &mut new.h, 0.2..=500.0, 0.25);
        opt_num(ui, t, tr!("Thickness", "Espessura"), &mut new.t, 0.1..=50.0, 0.1);
        if new.style == crate::walls::WallStyle::Fence {
            opt_num(ui, t, tr!("Posts every", "Postes a cada"), &mut new.posts, 1.0..=100.0, 0.25);
        }
        let mut closed = run.closed;
        if run.pts.len() > 2 && ui.checkbox(&mut closed, tr!("Closed all around", "Fechado em volta")).changed() {
            (new, from) = new.with_closed(closed);
        }
        if new != run {
            self.begin_prop_edit();
            if self.laying.is_some_and(|l| l.id == Some(id)) {
                self.next_like(&new);
            }
            self.change_run(id, new, from);
        }
        let n = run.pts.len();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(trf!("{n} points", "{n} pontos")).size(12.0).color(t.text_dim));
            let picked = self.picked_point().is_some() && n > 2;
            if ui
                .add_enabled(picked, egui::Button::new(tr!("Remove point", "Remover ponto")))
                .on_hover_text("Del")
                .on_disabled_hover_text(tr!("Click a white ball first", "Clique antes numa bolinha branca"))
                .clicked()
            {
                self.remove_run_point();
            }
        });
        ui.label(
            egui::RichText::new(tr!(
                "White balls move its points; blue diamonds, or a double click on the wall, make new ones.",
                "As bolinhas brancas movem os pontos; os losangos azuis, ou um duplo clique no muro, criam novos."
            ))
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
                        ui.checkbox(&mut self.cfg.rbx_materials, tr!("Use Roblox materials", "Usar os materiais do Roblox"))
                            .on_hover_text(tr!("Off: everything in greybox. On: each part gets the Roblox material closest to its own.", "Desligado: tudo em greybox. Ligado: cada peça recebe o material do Roblox mais parecido com o dela."));
                        ui.horizontal(|ui| {
                            ui.label(tr!("Another texture (id)", "Outra textura (id)"));
                            ui.add(egui::TextEdit::singleline(&mut self.cfg.rbx_texture).desired_width(120.0).hint_text(tr!("Roblox grid", "grade do Roblox"))).on_hover_text(tr!(
                                "The parts already come with the grid of the Roblox Baseplate. To use an image of yours, upload it in Studio and type its asset id here.",
                                "As peças já saem com a grade do Baseplate do Roblox. Para usar uma imagem sua, envie ela no Studio e digite aqui o id do asset.",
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
                        ui.checkbox(&mut self.cfg.export_each, tr!("One file per model", "Um arquivo por modelo")).on_hover_text(tr!(
                            "Makes a folder with a file for each model and each loose part. The ones that are the same go only once, and each file keeps its place on the map.",
                            "Cria uma pasta com um arquivo para cada modelo e cada peça solta. Os iguais saem uma vez só, e cada arquivo guarda o lugar dele no mapa.",
                        ));
                    }
                    ui.checkbox(&mut dlg.only_selection, tr!("Selection only", "Somente a seleção"));
                    ui.add_space(4.0);
                    let note = match dlg.format {
                        Format::Rbxm => tr!(
                            "The map as a greybox, 1 to 1 in studs: simple parts with a grid, doors and windows open, and a single box in the place of each complex model. Export the real models as GLB or FBX, one file per model, to put them there.",
                            "O mapa em greybox, 1 para 1 em studs: peças simples com grade, portas e janelas abertas e uma caixa só no lugar de cada modelo complexo. Exporte os modelos de verdade em GLB ou FBX, um arquivo por modelo, para pôr no lugar.",
                        ),
                        _ if self.cfg.export_each => tr!(
                            "In Roblox Studio, open all the files in Import 3D and turn on Insert Using Scene Position: each model lands where it is on the map.",
                            "No Roblox Studio, abra todos os arquivos no Import 3D e ligue Insert Using Scene Position: cada modelo cai no lugar dele no mapa.",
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
            enum Answer {
                Save,
                Discard,
                Cancel,
            }
            let mut answer = None;
            egui::Window::new(tr!("Unsaved changes", "Alterações não salvas"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    let file = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string());
                    ui.label(match &file {
                        Some(f) => trf!("{f} has changes that have not been saved yet.", "{f} tem alterações que ainda não foram salvas."),
                        None => tr!("This project has not been saved to a file yet.", "Este projeto ainda não foi salvo em um arquivo.").to_string(),
                    });
                    ui.add_space(8.0);
                    let quit = c == Confirm::Quit;
                    ui.horizontal(|ui| {
                        let (save, tip) = (
                            if quit { tr!("Save and close", "Salvar e fechar") } else { tr!("Save and continue", "Salvar e continuar") },
                            if file.is_some() { tr!("Saves over the same file", "Salva no mesmo arquivo") } else { tr!("You choose the name and the folder", "Você escolhe o nome e a pasta") },
                        );
                        if accent_btn(ui, t, None, save).on_hover_text(tip).clicked() {
                            answer = Some(Answer::Save);
                        }
                        if ui.button(if quit { tr!("Close without saving", "Fechar sem salvar") } else { tr!("Discard and continue", "Descartar e continuar") }).clicked() {
                            answer = Some(Answer::Discard);
                        }
                        if ui.button(tr!("Cancel", "Cancelar")).clicked() {
                            answer = Some(Answer::Cancel);
                        }
                    });
                });
            if let Some(a) = answer {
                self.confirm = None;
                match a {
                    Answer::Save => {
                        let now = ctx.input(|i| i.time);
                        self.save_then(c, ctx, now);
                    }
                    Answer::Discard => self.confirmed(c, ctx),
                    Answer::Cancel => {}
                }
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
                let mesh = |op: MeshOp| k(Cmd::Mesh(op));
                let own = |op: Op| k(Cmd::InMesh(op));
                let modes = [Elem::Vertex, Elem::Edge, Elem::Face].map(|m| k(Cmd::MeshMode(m))).join(" / ");
                let rows: Vec<(&str, Vec<(String, &str)>)> = vec![
                    (
                        tr!("CAMERA", "CÂMERA"),
                        vec![
                            (tr!("Right button + drag", "Botão direito + arrastar").into(), tr!("Look around", "Olhar em volta")),
                            (format!("{} {} {} {}", k(Cmd::CamForward), k(Cmd::CamLeft), k(Cmd::CamBack), k(Cmd::CamRight)), tr!("Walk", "Andar")),
                            (format!("{} / {}", k(Cmd::CamDown), k(Cmd::CamUp)), tr!("Down / up", "Descer / subir")),
                            ("Shift".into(), tr!("Walk slowly", "Andar devagar")),
                            (tr!("Mouse wheel", "Roda do mouse").into(), tr!("Zoom in / out", "Aproximar / afastar")),
                            (tr!("Right button + wheel", "Botão direito + roda").into(), tr!("Camera speed", "Velocidade da câmera")),
                            (tr!("Middle button + drag", "Botão do meio + arrastar").into(), tr!("Pan the view", "Deslocar a vista")),
                            (k(Cmd::Focus), tr!("Focus on selection", "Focar na seleção")),
                            (k(Cmd::ToggleView), tr!("Toggle 3D / floor plan", "Alternar 3D / planta")),
                        ],
                    ),
                    (
                        tr!("MOVE, ROTATE AND SCALE, AS IN BLENDER", "MOVER, GIRAR E ESCALAR, COMO NO BLENDER"),
                        vec![
                            (format!("{} / {} / {}", k(Cmd::Do(Op::Move)), k(Cmd::Do(Op::Rotate)), k(Cmd::Do(Op::Scale))), tr!("Move, rotate or scale with the mouse; click confirms, right-click cancels", "Mover, girar ou escalar com o mouse; clique confirma, botão direito cancela")),
                            (tr!("X, Y, Z during it", "X, Y, Z durante o gesto").into(), tr!("Lock to an axis; Shift + axis locks the other two", "Travar num eixo; Shift + eixo trava os outros dois")),
                            (tr!("Numbers during it", "Números durante o gesto").into(), tr!("Exact distance, angle or factor", "Distância, ângulo ou fator exato")),
                            (tr!("Ctrl during it", "Ctrl durante o gesto").into(), tr!("Inverts the grid", "Inverte a grade")),
                            (k(Cmd::CopyMove), tr!("Duplicate and move the copy", "Duplicar e mover a cópia")),
                            (k(Cmd::Repeat), tr!("Repeat the last one", "Repetir o último")),
                            (k(Cmd::Do(Op::Mirror)), tr!("Mirror, then X, Y or Z", "Espelhar, depois X, Y ou Z")),
                            (format!("{} / {}", k(Cmd::RotateY), k(Cmd::Tilt)), tr!("Rotate / tilt 90°", "Girar / inclinar 90°")),
                            (tr!("Arrows, PageUp / PageDown", "Setas, PageUp / PageDown").into(), tr!("Nudge one step of the grid", "Empurrar um passo da grade")),
                            (tr!("Balls on the faces", "Bolinhas nas faces").into(), tr!("Pull a face; Shift before: a new block comes out of it", "Puxam uma face; Shift antes: sai um bloco novo dela")),
                        ],
                    ),
                    (
                        tr!("BUILDING", "CONSTRUÇÃO"),
                        vec![
                            (trf!("Hold {}", "Segurar {}", k(Cmd::BuildWheel)), tr!("Build wheel: point at a piece and let go. Right-click keeps it in the favorites", "Roda de construir: aponte para a peça e solte. Botão direito põe nos favoritos")),
                            (trf!("Tap {}", "Tocar {}", k(Cmd::BuildWheel)), tr!("Pick the last piece again", "Pegar de novo a última peça")),
                            (tr!("1 to 0", "1 a 0").into(), tr!("Block, wall or fence, presets, room, floor, stairs, ramp, door or window, preset brush, hole", "Bloco, muro ou cerca, presets, sala, piso, escada, rampa, porta ou janela, pincel de presets, vão")),
                            (tr!("Drag, let go, click", "Arrastar, soltar, clicar").into(), tr!("Base of the block, room, stairs or ramp, height with the mouse, done", "Base do bloco, sala, escada ou rampa, altura pelo mouse, pronto")),
                            (tr!("Stairs over a platform", "Escada sobre uma plataforma").into(), tr!("They stop at its side, as tall as it", "Param no lado dela, na mesma altura")),
                            (tr!("Wheel, drawing stairs", "Roda, ao desenhar a escada").into(), tr!("One step more or less", "Um degrau a mais ou a menos")),
                            (k(Cmd::DropDown), tr!("Rest the selection on what is below", "Apoiar a seleção no que está embaixo")),
                            (tr!("Yellow lines", "Linhas amarelas").into(), tr!("Lined up with another part; Alt ignores them", "Alinhado com outra peça; Alt ignora")),
                            (trf!("Hold {lift} while drawing", "Segurar {lift} ao desenhar"), tr!("Height right away; letting go of the key builds the piece", "Altura na hora; soltar a tecla já constrói a peça")),
                            (trf!("Hold {}", "Segurar {}", k(Cmd::Align)), tr!("What you draw or drag takes the rotation of the part under the mouse", "O que você desenha ou arrasta pega a rotação da peça sob o mouse")),
                            (trf!("{} again", "{} de novo", k(Cmd::ToolWall)), tr!("Next style: stone wall, fence, plain wall, low wall, battlements", "Próximo estilo: muro, cerca, parede lisa, mureta, muralha")),
                            (tr!("White balls of a wall or fence", "Bolinhas brancas do muro ou cerca").into(), tr!("Pull its points; Del takes out the one picked", "Puxam os pontos; Del tira o escolhido")),
                            (tr!("Blue diamonds, or double-click", "Losangos azuis, ou duplo clique").into(), tr!("New point, to bend the wall there", "Ponto novo, para dobrar o muro ali")),
                            (tr!("Doors and windows", "Portas e janelas").into(), tr!("On the floor of the wall it is a door, higher up a window", "No chão da parede é porta, mais alto é janela")),
                            (k(Cmd::ToolRuler), tr!("Ruler: click two points, or drag. Shift keeps it straight, Backspace takes out the last one", "Régua: clique em dois pontos, ou arraste. Shift deixa reta, Backspace tira a última")),
                            (k(Cmd::ToolBrush), tr!("Preset brush: hold and sweep; Ctrl erases, Shift + wheel changes the size", "Pincel de presets: segure e passe; Ctrl apaga, Shift + roda muda o tamanho")),
                        ],
                    ),
                    (
                        tr!("MATERIALS, MODELS AND PHOTOS", "MATERIAIS, MODELOS E FOTOS"),
                        vec![
                            (k(Cmd::Materials), tr!("Materials: wood, brick, studs… and your own, made from images", "Materiais: madeira, tijolo, studs… e os seus, feitos com imagens")),
                            (tr!("Click the color", "Clicar na cor").into(), tr!("One color, a gradient with marks to drag, or none: the material as it is", "Uma cor, um degradê com setinhas para arrastar, ou nenhuma: o material como ele é")),
                            (tr!("Drop a file on the window", "Soltar um arquivo na janela").into(), tr!("Models (.glb, .gltf, .fbx, .obj, .blend, .stl) come into the scene; images become a material", "Modelos (.glb, .gltf, .fbx, .obj, .blend, .stl) entram na cena; imagens viram um material")),
                            (k(Cmd::Import), tr!("Import a 3D model", "Importar um modelo 3D")),
                            (k(Cmd::Replace), tr!("Replace what is selected with a model, in the same size", "Substituir o que está selecionado por um modelo, no mesmo tamanho")),
                            (k(Cmd::Photo), tr!("Photo mode: hides everything; Space takes a picture in up to 8K", "Modo foto: esconde tudo; Espaço tira uma foto em até 8K")),
                        ],
                    ),
                    (
                        tr!("CUTTING", "RECORTAR"),
                        vec![
                            (k(Cmd::CutMode), tr!("Subtract mode: the blocks and ramps you draw cut", "Modo Subtrair: os blocos e rampas que você desenha recortam")),
                            (k(Cmd::Negate), tr!("The selected part becomes a cut, or the cut becomes a part again", "A peça selecionada vira recorte, ou o recorte volta a ser peça")),
                            (k(Cmd::Subtract), tr!("The selected part cuts what it goes through and goes away", "A peça selecionada corta o que atravessa e some")),
                            (tr!("Drag a hole", "Arrastar um buraco").into(), tr!("Moves it, even onto another wall; the balls change its size", "Move, até para outra parede; as bolinhas mudam o tamanho")),
                            (tr!("Click a hole, then Del", "Clicar num buraco e Del").into(), tr!("Closes it", "Fecha o buraco")),
                            (format!("{} / {}", k(Cmd::Union), k(Cmd::Separate)), tr!("Join the selected parts / take them apart", "Unir as peças selecionadas / separar")),
                        ],
                    ),
                    (
                        tr!("MESH EDITING", "EDIÇÃO DE MALHA"),
                        vec![
                            (k(Cmd::EditMesh), tr!("In and out", "Entrar e sair")),
                            (modes, tr!("Vertices / edges / faces", "Vértices / arestas / faces")),
                            (tr!("Click, Shift + click, Alt + click", "Clique, Shift + clique, Alt + clique").into(), tr!("Pick, add, pick the whole loop", "Escolher, somar, escolher o laço inteiro")),
                            (format!("{} / {}", own(Op::Extrude), own(Op::Inset)), tr!("Extrude / inset", "Extrudar / inset")),
                            (format!("{} / {}", own(Op::Bevel), own(Op::Chamfer)), tr!("Bevel edges / vertices", "Chanfrar arestas / vértices")),
                            (format!("{} / {}", own(Op::LoopCut), own(Op::Knife)), tr!("Loop cut / knife", "Corte em anel / faca")),
                            (format!("{} {}", k(Cmd::Do(Op::Move)), k(Cmd::Do(Op::Move))), tr!("Slide along the edges", "Deslizar pelas arestas")),
                            (format!("{} / {} / {}", mesh(MeshOp::Fill), mesh(MeshOp::Bridge), mesh(MeshOp::Connect)), tr!("Fill / bridge / connect", "Preencher / ponte / ligar")),
                            (format!("{} / {}", k(Cmd::MergeMenu), k(Cmd::DeleteMenu)), tr!("Merge menu / delete menu", "Menu de fundir / menu de excluir")),
                            (mesh(MeshOp::Subdivide), tr!("Subdivide", "Subdividir")),
                            (mesh(MeshOp::Linked), tr!("Pick everything joined", "Escolher tudo que está ligado")),
                        ],
                    ),
                    (
                        tr!("SELECTION", "SELEÇÃO"),
                        vec![
                            (tr!("Click", "Clique").into(), tr!("Select (Shift or Ctrl adds); again at the same place: what is behind", "Selecionar (Shift ou Ctrl soma); de novo no mesmo lugar: o que está atrás")),
                            (tr!("Alt + click", "Alt + clique").into(), tr!("Select the part inside the model", "Selecionar a peça dentro do modelo")),
                            (tr!("Double-click", "Duplo clique").into(), tr!("Enter the model, or open a union to change its parts", "Entrar no modelo, ou abrir uma união para mexer nas peças")),
                            (tr!("Shift + drag", "Shift + arrastar").into(), tr!("Leaves a copy behind", "Deixa uma cópia no lugar")),
                            (format!("{} / {} / {}", k(Cmd::SelectAll), k(Cmd::SelectNone), k(Cmd::Invert)), tr!("Everything / nothing / the opposite", "Tudo / nada / o contrário")),
                            (format!("{} / {} / {}", k(Cmd::Hide), k(Cmd::HideRest), k(Cmd::ShowAll)), tr!("Hide / hide the rest / show again", "Esconder / esconder o resto / mostrar de novo")),
                            (format!("{} / {}", k(Cmd::GroupModel), k(Cmd::Ungroup)), tr!("Group into model / ungroup", "Agrupar em modelo / desagrupar")),
                            (k(Cmd::SavePreset), tr!("Save selection as preset", "Salvar seleção como preset")),
                            (k(Cmd::Rename), tr!("Rename", "Renomear")),
                        ],
                    ),
                    (
                        tr!("VIEW", "VISTA"),
                        vec![
                            (k(Cmd::Search), tr!("Search for any command by name", "Buscar qualquer comando pelo nome")),
                            (k(Cmd::Wireframe), tr!("Wireframe; hold for the view wheel", "Wireframe; segure para a roda de vista")),
                            (k(Cmd::XRay), tr!("X-ray", "Raio-X")),
                            (k(Cmd::Ambience), tr!("Weather and music", "Clima e música")),
                            (format!("{} / {}", k(Cmd::GridDown), k(Cmd::GridUp)), tr!("Smaller / larger grid", "Grade menor / maior")),
                            (format!("{} / {}", k(Cmd::SnapToggle), k(Cmd::SnapMenu)), tr!("Snap on and off / what to snap to", "Ligar e desligar o encaixe / no que encaixar")),
                            (k(Cmd::FullScreen), tr!("Full screen", "Tela cheia")),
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

        self.toast_ui(ctx, self.shell.stack_top);
    }

    /// The message of the moment, resting on `bottom`.
    pub fn toast_ui(&mut self, ctx: &egui::Context, bottom: f32) {
        let t = self.theme();
        if let Some((msg, at, error)) = self.toast.clone() {
            let now = ctx.input(|i| i.time);
            let life = if error { 6.0 } else { 4.0 };
            if now - at > life {
                self.toast = None;
            } else {
                egui::Area::new(egui::Id::new("toast")).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, [0.0, bottom - ctx.screen_rect().bottom() - 10.0]).interactable(false).show(ctx, |ui| {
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
            .id(egui::Id::new("settings"))
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.screen_rect().center() - vec2(270.0, 290.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.horizontal(|ui| {
                    for (i, label) in [tr!("Shortcuts", "Atalhos"), tr!("General", "Geral"), tr!("Editing", "Edição"), tr!("View and effects", "Vista e efeitos")].into_iter().enumerate() {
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
                    for o in [Opt::Hints, Opt::Stats] {
                        cfg_changed |= ui.checkbox(self.opt_mut(o), o.name()).changed();
                    }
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

                    section(ui, t, tr!("CAMERA", "CÂMERA"));
                    ui.horizontal(|ui| {
                        ui.label(tr!("Speed", "Velocidade"));
                        cfg_changed |= ui.add(egui::DragValue::new(&mut self.cfg.cam_speed).range(crate::viewport::CAM_SPEED_MIN..=crate::viewport::CAM_SPEED_MAX).speed(1.0)).changed();
                    });

                    section(ui, t, tr!("SOUND", "SOM"));
                    if ui.checkbox(&mut self.cfg.sfx_on, tr!("Interface sounds", "Sons da interface")).changed() {
                        self.audio.set_sfx(self.cfg.sfx_on, self.cfg.sfx_volume);
                        cfg_changed = true;
                    }
                    if ui.button(tr!("Music and volumes…", "Música e volumes…")).clicked() {
                        self.acts.push(Act::Ambience(1));
                    }
                    ui.add_space(6.0);
                    return;
                }
                if dlg.tab == 2 {
                    section(ui, t, tr!("SNAPPING", "ENCAIXE"));
                    ui.horizontal(|ui| {
                        cfg_changed |= ui.checkbox(&mut self.cfg.move_snap_on, Opt::Grid.name()).changed();
                        cfg_changed |= ui.add(egui::DragValue::new(&mut self.cfg.move_snap).range(0.05..=64.0).speed(0.05).max_decimals(2)).changed();
                    });
                    ui.horizontal(|ui| {
                        cfg_changed |= ui.checkbox(&mut self.cfg.rot_snap_on, tr!("Snap rotations", "Encaixar rotações")).changed();
                        cfg_changed |= ui.add(egui::DragValue::new(&mut self.cfg.rot_snap).range(1.0..=90.0).speed(0.5).suffix("°")).changed();
                    });
                    for (o, tip) in [
                        (Opt::Guides, tr!("Sides and middles catch the ones of the parts around, with a yellow line. Alt ignores them for a moment.", "Lados e meios grudam nos das peças em volta, com uma linha amarela. Alt ignora por um momento.")),
                        (Opt::Vertex, tr!("Editing a mesh, the vertex jumps to the corner under the mouse. Turned parts catch corners and edges too.", "Na edição de malha, o vértice pula para o canto sob o mouse. Peças giradas também grudam em cantos e arestas.")),
                        (Opt::Collide, tr!("The dragged part stops flush against walls and sides instead of passing through them", "A peça arrastada para rente a paredes e laterais em vez de atravessá-las")),
                        (Opt::Merge, tr!("Vertices dropped on top of each other become one", "Vértices largados um em cima do outro viram um só")),
                    ] {
                        cfg_changed |= ui.checkbox(self.opt_mut(o), o.name()).on_hover_text(tip).changed();
                        if o == Opt::Guides {
                            cfg_changed |= ui
                                .add_enabled(self.cfg.guides, egui::Checkbox::new(&mut self.cfg.distances, tr!("Show distances", "Mostrar distâncias")))
                                .on_hover_text(tr!("How far what you move or draw is from the parts around. Equal distances turn yellow and hold it there.", "A distância do que você move ou desenha até as peças em volta. Distâncias iguais ficam amarelas e seguram a peça ali."))
                                .changed();
                        }
                    }

                    section(ui, t, tr!("DRAWING", "DESENHO"));
                    for (o, tip) in [
                        (Opt::Surface, tr!("The same as holding the align key all the time", "O mesmo que segurar a tecla de alinhar o tempo todo")),
                        (Opt::Cut, tr!("Blocks and ramps you draw open a hole in whatever they go through", "Blocos e rampas que você desenha abrem um buraco no que atravessam")),
                    ] {
                        cfg_changed |= ui.checkbox(self.opt_mut(o), o.name()).on_hover_text(tip).changed();
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr!("Key to set the height while drawing (letting go builds)", "Tecla para a altura ao desenhar (soltar constrói)"));
                        for key in ["Ctrl", "Shift", "Alt"] {
                            if ui.radio(self.cfg.lift_key == key, key).clicked() {
                                self.cfg.lift_key = key.to_string();
                                cfg_changed = true;
                            }
                        }
                    });

                    section(ui, t, tr!("SELECTING AND MOVING", "SELECIONAR E MOVER"));
                    cfg_changed |= ui
                        .checkbox(&mut self.cfg.pick_parts, tr!("Model parts: a click selects the part, not the model", "Peças do modelo: o clique seleciona a peça, não o modelo"))
                        .on_hover_text(tr!(
                            "With this on, clicking a model selects the part under the mouse. Alt + click does the opposite.",
                            "Ligado, clicar num modelo seleciona a peça sob o mouse. Alt + clique faz o contrário."
                        ))
                        .changed();
                    cfg_changed |= ui
                        .checkbox(&mut self.cfg.axis_local, Opt::Local.name())
                        .on_hover_text(tr!("For the arrows, the rings and the X, Y and Z keys. Scale always follows the part.", "Para as setas, os anéis e as teclas X, Y e Z. A escala sempre segue a peça."))
                        .changed();
                    ui.horizontal(|ui| {
                        ui.label(tr!("How far to pull before a click becomes a drag", "Quanto puxar até o clique virar arrasto"));
                        cfg_changed |= ui
                            .add(egui::DragValue::new(&mut self.cfg.drag_px).range(2.0..=60.0).speed(0.5).max_decimals(0).suffix(" px"))
                            .on_hover_text(tr!("Higher: a small slip of the mouse while clicking does not move the part.", "Maior: um pequeno escorregão do mouse ao clicar não move a peça."))
                            .changed();
                    });
                    ui.add_space(6.0);
                    return;
                }
                if dlg.tab == 3 {
                    section(ui, t, tr!("SHADING", "SOMBREAMENTO"));
                    let modes: Vec<(crate::weather::Shade, &str)> = crate::weather::Shade::ALL.iter().map(|s| (*s, s.name())).collect();
                    if let Some(s) = segmented(ui, t, "settings_shade", &modes, self.shade, true, t.field) {
                        self.acts.push(Act::Shade(s));
                    }
                    ui.label(egui::RichText::new(self.shade.tip()).size(12.0).color(t.text_dim));
                    ui.add_space(4.0);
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

                    section(ui, t, tr!("EFFECTS", "EFEITOS"));
                    cfg_changed |= self.effect_options(ui);
                    ui.add_space(4.0);
                    if ui.button(tr!("Weather…", "Clima…")).clicked() {
                        self.acts.push(Act::Ambience(0));
                    }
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
                            (tr!("Move a door, a window or a hole", "Mover uma porta, janela ou vão"), tr!("Drag it", "Arrastar")),
                            (tr!("Leave a copy behind", "Deixar uma cópia"), tr!("Shift + drag", "Shift + arrastar")),
                            (tr!("Select what is behind", "Selecionar o que está atrás"), tr!("Click again", "Clicar de novo")),
                            (tr!("Step back while drawing", "Voltar um passo ao desenhar"), tr!("Right-click", "Botão direito")),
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
