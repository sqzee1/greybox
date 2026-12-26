//! Configurable keyboard shortcuts.

use eframe::egui::{self, Key, Modifiers};
use std::collections::BTreeMap;

/// Everything that can be given a shortcut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    New,
    Open,
    Save,
    SaveAs,
    Export,
    Settings,
    Undo,
    Redo,
    Duplicate,
    Delete,
    SelectAll,
    Rename,
    Confirm,
    Cancel,
    GroupModel,
    GroupFolder,
    Ungroup,
    Union,
    Subtract,
    Negate,
    Separate,
    EditMesh,
    RotateY,
    Tilt,
    SavePreset,
    ToolSelect,
    ToolMove,
    ToolScale,
    ToolRotate,
    ToolBlock,
    ToolWall,
    ToolRoom,
    ToolFloor,
    ToolStairs,
    ToolRamp,
    ToolDoor,
    ToolWindow,
    Align,
    PickParts,
    BuildWheel,
    Library,
    Explorer,
    Ambience,
    Focus,
    ToggleView,
    ViewFront,
    ViewSide,
    Wireframe,
    Shadows,
    Help,
    CamForward,
    CamBack,
    CamLeft,
    CamRight,
    CamUp,
    CamDown,
}

pub struct Info {
    pub cmd: Cmd,
    /// Name stored in the config file.
    pub id: &'static str,
    label_en: &'static str,
    label_pt: &'static str,
    group: Group,
    pub keys: &'static [&'static str],
    /// Keys that act while held (camera, align); they do not accept Ctrl/Shift/Alt.
    pub hold: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    File,
    Edit,
    Parts,
    Tools,
    View,
    Camera,
}

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Group::File => tr!("File", "Arquivo"),
            Group::Edit => tr!("Edit", "Editar"),
            Group::Parts => tr!("Parts", "Peças"),
            Group::Tools => tr!("Tools", "Ferramentas"),
            Group::View => tr!("View", "Vista"),
            Group::Camera => tr!("Camera", "Câmera"),
        }
    }
}

impl Info {
    /// Action name in the current language.
    pub fn label(&self) -> &'static str {
        tr!(self.label_en, self.label_pt)
    }

    pub fn group(&self) -> Group {
        self.group
    }
}

const fn c(cmd: Cmd, id: &'static str, en: &'static str, pt: &'static str, group: Group, keys: &'static [&'static str]) -> Info {
    Info { cmd, id, label_en: en, label_pt: pt, group, keys, hold: false }
}

const fn h(cmd: Cmd, id: &'static str, en: &'static str, pt: &'static str, keys: &'static [&'static str]) -> Info {
    Info { cmd, id, label_en: en, label_pt: pt, group: Group::Camera, keys, hold: true }
}

pub const CMDS: &[Info] = &[
    c(Cmd::New, "new", "New project", "Novo projeto", Group::File, &["Ctrl+N"]),
    c(Cmd::Open, "open", "Open", "Abrir", Group::File, &["Ctrl+O"]),
    c(Cmd::Save, "save", "Save", "Salvar", Group::File, &["Ctrl+S"]),
    c(Cmd::SaveAs, "save_as", "Save as", "Salvar como", Group::File, &["Ctrl+Shift+S"]),
    c(Cmd::Export, "export", "Export", "Exportar", Group::File, &["Ctrl+E"]),
    c(Cmd::Settings, "settings", "Settings", "Configurações", Group::File, &["Ctrl+Comma"]),
    c(Cmd::Undo, "undo", "Undo", "Desfazer", Group::Edit, &["Ctrl+Z"]),
    c(Cmd::Redo, "redo", "Redo", "Refazer", Group::Edit, &["Ctrl+Y", "Ctrl+Shift+Z"]),
    c(Cmd::Duplicate, "duplicate", "Duplicate", "Duplicar", Group::Edit, &["Ctrl+D"]),
    c(Cmd::Delete, "delete", "Delete", "Excluir", Group::Edit, &["Delete", "Backspace"]),
    c(Cmd::SelectAll, "select_all", "Select all", "Selecionar tudo", Group::Edit, &["Ctrl+A"]),
    c(Cmd::Rename, "rename", "Rename", "Renomear", Group::Edit, &["F2"]),
    c(Cmd::Confirm, "confirm", "Enter model / finish wall", "Entrar no modelo / terminar parede", Group::Edit, &["Enter"]),
    c(Cmd::Cancel, "cancel", "Cancel / leave mode", "Cancelar / sair do modo", Group::Edit, &["Escape"]),
    c(Cmd::GroupModel, "group_model", "Group as model", "Agrupar como modelo", Group::Parts, &["Ctrl+G"]),
    c(Cmd::GroupFolder, "group_folder", "Group into folder", "Agrupar em pasta", Group::Parts, &[]),
    c(Cmd::Ungroup, "ungroup", "Ungroup", "Desagrupar", Group::Parts, &["Ctrl+U"]),
    c(Cmd::Union, "union", "Union", "Unir", Group::Parts, &["Ctrl+Shift+G"]),
    c(Cmd::Subtract, "subtract", "Subtract (cut with the selected part)", "Recortar (cortar com a peça selecionada)", Group::Parts, &["Ctrl+Shift+X"]),
    c(Cmd::Negate, "negate", "Negate (cutting part)", "Negar (peça de corte)", Group::Parts, &["Ctrl+Shift+N"]),
    c(Cmd::Separate, "separate", "Separate union", "Separar união", Group::Parts, &["Ctrl+Shift+U"]),
    c(Cmd::EditMesh, "edit_mesh", "Edit mesh", "Editar malha", Group::Parts, &["M"]),
    c(Cmd::RotateY, "rotate", "Rotate 90°", "Girar 90°", Group::Parts, &["R", "Ctrl+R"]),
    c(Cmd::Tilt, "tilt", "Tilt 90°", "Inclinar 90°", Group::Parts, &["T", "Ctrl+T"]),
    c(Cmd::SavePreset, "save_preset", "Save selection as preset", "Salvar seleção como preset", Group::Parts, &["Ctrl+P"]),
    c(Cmd::ToolSelect, "tool_select", "Select", "Selecionar", Group::Tools, &["1", "Ctrl+1"]),
    c(Cmd::ToolMove, "tool_move", "Move", "Mover", Group::Tools, &["2", "Ctrl+2"]),
    c(Cmd::ToolScale, "tool_scale", "Scale", "Escala", Group::Tools, &["3", "Ctrl+3"]),
    c(Cmd::ToolRotate, "tool_rotate", "Rotate", "Girar", Group::Tools, &["4", "Ctrl+4"]),
    c(Cmd::ToolBlock, "tool_block", "Block", "Bloco", Group::Tools, &["5"]),
    c(Cmd::ToolWall, "tool_wall", "Wall", "Parede", Group::Tools, &["6"]),
    c(Cmd::ToolRoom, "tool_room", "Room", "Sala", Group::Tools, &["7"]),
    c(Cmd::ToolFloor, "tool_floor", "Floor", "Piso", Group::Tools, &["8"]),
    c(Cmd::ToolStairs, "tool_stairs", "Stairs", "Escada", Group::Tools, &["9"]),
    c(Cmd::ToolRamp, "tool_ramp", "Ramp", "Rampa", Group::Tools, &["0"]),
    c(Cmd::ToolDoor, "tool_door", "Door", "Porta", Group::Tools, &[]),
    c(Cmd::ToolWindow, "tool_window", "Window", "Janela", Group::Tools, &[]),
    Info {
        cmd: Cmd::Align,
        id: "align",
        label_en: "Follow the part under the mouse (hold)",
        label_pt: "Seguir a peça sob o mouse (segurar)",
        group: Group::Tools,
        keys: &["C"],
        hold: true,
    },
    c(Cmd::PickParts, "pick_parts", "Model parts: a click selects the part, not the model", "Peças do modelo: o clique seleciona a peça, não o modelo", Group::Tools, &["G"]),
    c(Cmd::BuildWheel, "build_wheel", "Build wheel (hold; a tap picks the last piece)", "Roda de construir (segurar; um toque pega a última peça)", Group::Tools, &["Space"]),
    c(Cmd::Library, "library", "Preset library", "Biblioteca de presets", Group::Tools, &["B"]),
    c(Cmd::Explorer, "explorer", "Show / hide the explorer", "Mostrar / esconder o explorador", Group::View, &["H"]),
    c(Cmd::Ambience, "ambience", "Weather and music", "Clima e música", Group::View, &["N"]),
    c(Cmd::Focus, "focus", "Focus selection", "Focar na seleção", Group::View, &["F"]),
    c(Cmd::ToggleView, "toggle_view", "Toggle 3D / floor plan", "Alternar 3D / planta", Group::View, &["V"]),
    c(Cmd::ViewFront, "view_front", "Front view", "Vista de frente", Group::View, &[]),
    c(Cmd::ViewSide, "view_side", "Side view", "Vista de lado", Group::View, &[]),
    c(Cmd::Wireframe, "wireframe", "Wireframe (hold: view wheel)", "Wireframe (segurar: roda de vista)", Group::View, &["Z"]),
    c(Cmd::Shadows, "shadows", "Shadows and soft shading", "Sombras e sombreado suave", Group::View, &[]),
    c(Cmd::Help, "help", "Help", "Ajuda", Group::View, &["F1"]),
    h(Cmd::CamForward, "cam_forward", "Move forward", "Andar para frente", &["W", "Up"]),
    h(Cmd::CamBack, "cam_back", "Move back", "Andar para trás", &["S", "Down"]),
    h(Cmd::CamLeft, "cam_left", "Move left", "Andar para a esquerda", &["A", "Left"]),
    h(Cmd::CamRight, "cam_right", "Move right", "Andar para a direita", &["D", "Right"]),
    h(Cmd::CamUp, "cam_up", "Move up", "Subir", &["E"]),
    h(Cmd::CamDown, "cam_down", "Move down", "Descer", &["Q"]),
];

/// How many shortcuts each command can have (primary and alternate).
pub const SLOTS: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

impl Combo {
    pub fn plain(key: Key) -> Combo {
        Combo { ctrl: false, shift: false, alt: false, key }
    }

    pub fn from_event(key: Key, m: Modifiers) -> Combo {
        Combo { ctrl: m.ctrl || m.command, shift: m.shift, alt: m.alt, key }
    }

    pub fn parse(s: &str) -> Option<Combo> {
        let mut out = Combo::plain(Key::A);
        let mut key = None;
        for part in s.split('+') {
            match part.trim() {
                "Ctrl" => out.ctrl = true,
                "Shift" => out.shift = true,
                "Alt" => out.alt = true,
                k => key = Key::from_name(k),
            }
        }
        out.key = key?;
        Some(out)
    }

    /// Form stored in the config (egui key names).
    pub fn id(&self) -> String {
        self.format(self.key.name())
    }

    /// Form shown in the interface.
    pub fn text(&self) -> String {
        let name = match self.key {
            Key::Delete => "Del",
            Key::Escape => "Esc",
            Key::ArrowUp => tr!("Up", "Seta cima"),
            Key::ArrowDown => tr!("Down", "Seta baixo"),
            Key::ArrowLeft => tr!("Left", "Seta esq."),
            Key::ArrowRight => tr!("Right", "Seta dir."),
            Key::Space => tr!("Space", "Espaço"),
            Key::Comma => ",",
            Key::Period => ".",
            Key::Minus => "-",
            Key::Equals => "=",
            Key::Plus => "+",
            k => k.name(),
        };
        self.format(name)
    }

    fn format(&self, key: &str) -> String {
        let mut s = String::new();
        if self.ctrl {
            s += "Ctrl+";
        }
        if self.shift {
            s += "Shift+";
        }
        if self.alt {
            s += "Alt+";
        }
        s + key
    }

    /// Copy, cut and paste come from the system and cannot be rebound.
    pub fn reserved(&self) -> bool {
        self.ctrl && !self.shift && !self.alt && matches!(self.key, Key::C | Key::X | Key::V)
    }
}

pub fn index(cmd: Cmd) -> usize {
    CMDS.iter().position(|i| i.cmd == cmd).unwrap_or(0)
}

fn defaults(i: usize) -> Vec<Combo> {
    CMDS[i].keys.iter().filter_map(|s| Combo::parse(s)).collect()
}

pub struct Keymap {
    binds: Vec<Vec<Combo>>,
}

impl Keymap {
    /// Default shortcuts with the user's changes applied on top.
    pub fn load(over: &BTreeMap<String, Vec<String>>) -> Keymap {
        let binds = (0..CMDS.len())
            .map(|i| match over.get(CMDS[i].id) {
                Some(list) => list.iter().filter_map(|s| Combo::parse(s)).take(SLOTS).collect(),
                None => defaults(i),
            })
            .collect();
        Keymap { binds }
    }

    /// Only what differs from the defaults, to store in the config.
    pub fn overrides(&self) -> BTreeMap<String, Vec<String>> {
        let mut out = BTreeMap::new();
        for (i, b) in self.binds.iter().enumerate() {
            if *b != defaults(i) {
                out.insert(CMDS[i].id.to_string(), b.iter().map(Combo::id).collect());
            }
        }
        out
    }

    pub fn at(&self, i: usize) -> &[Combo] {
        &self.binds[i]
    }

    /// Text of the command's primary shortcut ("" if it has none).
    pub fn text(&self, cmd: Cmd) -> String {
        self.binds[index(cmd)].first().map(Combo::text).unwrap_or_default()
    }

    /// Command triggered by this combo (camera commands are excluded).
    pub fn find(&self, combo: Combo) -> Option<Cmd> {
        self.binds.iter().enumerate().find(|(i, b)| !CMDS[*i].hold && b.contains(&combo)).map(|(i, _)| CMDS[i].cmd)
    }

    pub fn held(&self, input: &egui::InputState, cmd: Cmd) -> bool {
        self.binds[index(cmd)].iter().any(|b| input.key_down(b.key))
    }

    pub fn is_default(&self, i: usize) -> bool {
        self.binds[i] == defaults(i)
    }

    pub fn reset(&mut self, i: usize) {
        self.binds[i] = defaults(i);
    }

    pub fn reset_all(&mut self) {
        for i in 0..CMDS.len() {
            self.reset(i);
        }
    }

    pub fn clear(&mut self, i: usize, slot: usize) {
        if slot < self.binds[i].len() {
            self.binds[i].remove(slot);
        }
    }

    /// Assigns the combo to the command. If it belonged to another command, it
    /// is removed from there; returns that other command's name.
    pub fn set(&mut self, i: usize, slot: usize, mut combo: Combo) -> Option<&'static str> {
        if CMDS[i].hold {
            combo = Combo::plain(combo.key);
        }
        let mut stolen = None;
        for (j, b) in self.binds.iter_mut().enumerate() {
            if j != i && b.contains(&combo) {
                b.retain(|x| *x != combo);
                stolen = Some(CMDS[j].label());
            }
        }
        let b = &mut self.binds[i];
        b.retain(|x| *x != combo);
        if slot < b.len() {
            b[slot] = combo;
        } else {
            b.push(combo);
        }
        stolen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_parse_and_are_unique() {
        let km = Keymap::load(&BTreeMap::new());
        let mut seen: Vec<(Combo, &str)> = Vec::new();
        for (i, info) in CMDS.iter().enumerate() {
            assert_eq!(km.at(i).len(), info.keys.len(), "invalid shortcut in {}", info.id);
            for b in km.at(i) {
                assert!(!b.reserved(), "{} uses a reserved shortcut", info.id);
                assert_eq!(Combo::parse(&b.id()), Some(*b));
                if let Some((_, other)) = seen.iter().find(|(c, _)| c == b) {
                    panic!("{} and {} use the same shortcut", info.id, other);
                }
                seen.push((*b, info.id));
            }
        }
        assert!(km.overrides().is_empty());
    }

    #[test]
    fn rebinding_steals_and_round_trips() {
        let mut km = Keymap::load(&BTreeMap::new());
        let g = Combo::parse("Ctrl+G").unwrap();
        assert_eq!(km.find(g), Some(Cmd::GroupModel));
        let stolen = km.set(index(Cmd::Union), 0, g);
        assert_eq!(stolen, Some("Group as model"));
        assert_eq!(km.find(g), Some(Cmd::Union));
        assert!(km.at(index(Cmd::GroupModel)).is_empty());
        let km2 = Keymap::load(&km.overrides());
        assert_eq!(km2.find(g), Some(Cmd::Union));
        assert_eq!(km2.text(Cmd::Undo), "Ctrl+Z");
    }
}
