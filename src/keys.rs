//! Atalhos de teclado configuráveis.

use eframe::egui::{self, Key, Modifiers};
use std::collections::BTreeMap;

/// Tudo o que pode receber um atalho.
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
    ToolPillar,
    ToolDoor,
    ToolWindow,
    Focus,
    ToggleView,
    ViewFront,
    ViewSide,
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
    /// Nome gravado no arquivo de configuração.
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub keys: &'static [&'static str],
    /// Teclas que valem enquanto pressionadas (câmera); não aceitam Ctrl/Shift/Alt.
    pub hold: bool,
}

const fn c(cmd: Cmd, id: &'static str, label: &'static str, group: &'static str, keys: &'static [&'static str]) -> Info {
    Info { cmd, id, label, group, keys, hold: false }
}

const fn h(cmd: Cmd, id: &'static str, label: &'static str, keys: &'static [&'static str]) -> Info {
    Info { cmd, id, label, group: "Câmera", keys, hold: true }
}

pub const CMDS: &[Info] = &[
    c(Cmd::New, "new", "Novo projeto", "Arquivo", &["Ctrl+N"]),
    c(Cmd::Open, "open", "Abrir", "Arquivo", &["Ctrl+O"]),
    c(Cmd::Save, "save", "Salvar", "Arquivo", &["Ctrl+S"]),
    c(Cmd::SaveAs, "save_as", "Salvar como", "Arquivo", &["Ctrl+Shift+S"]),
    c(Cmd::Export, "export", "Exportar", "Arquivo", &["Ctrl+E"]),
    c(Cmd::Settings, "settings", "Configurações", "Arquivo", &["Ctrl+Comma"]),
    c(Cmd::Undo, "undo", "Desfazer", "Editar", &["Ctrl+Z"]),
    c(Cmd::Redo, "redo", "Refazer", "Editar", &["Ctrl+Y", "Ctrl+Shift+Z"]),
    c(Cmd::Duplicate, "duplicate", "Duplicar", "Editar", &["Ctrl+D"]),
    c(Cmd::Delete, "delete", "Excluir", "Editar", &["Delete", "Backspace"]),
    c(Cmd::SelectAll, "select_all", "Selecionar tudo", "Editar", &["Ctrl+A"]),
    c(Cmd::Rename, "rename", "Renomear", "Editar", &["F2"]),
    c(Cmd::Confirm, "confirm", "Entrar no modelo / terminar parede", "Editar", &["Enter"]),
    c(Cmd::Cancel, "cancel", "Cancelar / sair do modo", "Editar", &["Escape"]),
    c(Cmd::GroupModel, "group_model", "Agrupar como modelo", "Peças", &["Ctrl+G"]),
    c(Cmd::GroupFolder, "group_folder", "Agrupar em pasta", "Peças", &[]),
    c(Cmd::Ungroup, "ungroup", "Desagrupar", "Peças", &["Ctrl+U"]),
    c(Cmd::Union, "union", "Unir", "Peças", &["Ctrl+Shift+G"]),
    c(Cmd::Negate, "negate", "Negar (peça de corte)", "Peças", &["Ctrl+Shift+N"]),
    c(Cmd::Separate, "separate", "Separar união", "Peças", &["Ctrl+Shift+U"]),
    c(Cmd::EditMesh, "edit_mesh", "Editar malha", "Peças", &["M"]),
    c(Cmd::RotateY, "rotate", "Girar 90°", "Peças", &["R", "Ctrl+R"]),
    c(Cmd::Tilt, "tilt", "Inclinar 90°", "Peças", &["T", "Ctrl+T"]),
    c(Cmd::SavePreset, "save_preset", "Salvar seleção como preset", "Peças", &["Ctrl+P"]),
    c(Cmd::ToolSelect, "tool_select", "Selecionar", "Ferramentas", &["1", "Ctrl+1"]),
    c(Cmd::ToolMove, "tool_move", "Mover", "Ferramentas", &["2", "Ctrl+2"]),
    c(Cmd::ToolScale, "tool_scale", "Escala", "Ferramentas", &["3", "Ctrl+3"]),
    c(Cmd::ToolRotate, "tool_rotate", "Girar", "Ferramentas", &["4", "Ctrl+4"]),
    c(Cmd::ToolBlock, "tool_block", "Bloco", "Ferramentas", &["5"]),
    c(Cmd::ToolWall, "tool_wall", "Parede", "Ferramentas", &["6"]),
    c(Cmd::ToolRoom, "tool_room", "Sala", "Ferramentas", &["7"]),
    c(Cmd::ToolFloor, "tool_floor", "Piso", "Ferramentas", &["8"]),
    c(Cmd::ToolStairs, "tool_stairs", "Escada", "Ferramentas", &["9"]),
    c(Cmd::ToolRamp, "tool_ramp", "Rampa", "Ferramentas", &["0"]),
    c(Cmd::ToolPillar, "tool_pillar", "Pilar", "Ferramentas", &[]),
    c(Cmd::ToolDoor, "tool_door", "Porta", "Ferramentas", &[]),
    c(Cmd::ToolWindow, "tool_window", "Janela", "Ferramentas", &[]),
    c(Cmd::Focus, "focus", "Focar na seleção", "Vista", &["F"]),
    c(Cmd::ToggleView, "toggle_view", "Alternar 3D / planta", "Vista", &["V"]),
    c(Cmd::ViewFront, "view_front", "Vista de frente", "Vista", &[]),
    c(Cmd::ViewSide, "view_side", "Vista de lado", "Vista", &[]),
    c(Cmd::Help, "help", "Ajuda", "Vista", &["F1"]),
    h(Cmd::CamForward, "cam_forward", "Andar para frente", &["W", "Up"]),
    h(Cmd::CamBack, "cam_back", "Andar para trás", &["S", "Down"]),
    h(Cmd::CamLeft, "cam_left", "Andar para a esquerda", &["A", "Left"]),
    h(Cmd::CamRight, "cam_right", "Andar para a direita", &["D", "Right"]),
    h(Cmd::CamUp, "cam_up", "Subir", &["E"]),
    h(Cmd::CamDown, "cam_down", "Descer", &["Q"]),
];

/// Quantos atalhos cada comando pode ter (principal e alternativo).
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

    /// Forma gravada na configuração (nomes de tecla do egui).
    pub fn id(&self) -> String {
        self.format(self.key.name())
    }

    /// Forma mostrada na interface.
    pub fn text(&self) -> String {
        let name = match self.key {
            Key::Delete => "Del",
            Key::Escape => "Esc",
            Key::ArrowUp => "Seta cima",
            Key::ArrowDown => "Seta baixo",
            Key::ArrowLeft => "Seta esq.",
            Key::ArrowRight => "Seta dir.",
            Key::Space => "Espaço",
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

    /// Copiar, recortar e colar chegam pelo sistema e não podem ser reatribuídos.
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
    /// Atalhos padrão com as trocas feitas pelo usuário por cima.
    pub fn load(over: &BTreeMap<String, Vec<String>>) -> Keymap {
        let binds = (0..CMDS.len())
            .map(|i| match over.get(CMDS[i].id) {
                Some(list) => list.iter().filter_map(|s| Combo::parse(s)).take(SLOTS).collect(),
                None => defaults(i),
            })
            .collect();
        Keymap { binds }
    }

    /// Só o que difere do padrão, para gravar na configuração.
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

    /// Texto do atalho principal do comando ("" se não tiver).
    pub fn text(&self, cmd: Cmd) -> String {
        self.binds[index(cmd)].first().map(Combo::text).unwrap_or_default()
    }

    /// Comando disparado por esta combinação (os de câmera ficam de fora).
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

    /// Atribui a combinação ao comando. Se ela pertencia a outro comando, é
    /// retirada de lá; devolve o nome desse outro comando.
    pub fn set(&mut self, i: usize, slot: usize, mut combo: Combo) -> Option<&'static str> {
        if CMDS[i].hold {
            combo = Combo::plain(combo.key);
        }
        let mut stolen = None;
        for (j, b) in self.binds.iter_mut().enumerate() {
            if j != i && b.contains(&combo) {
                b.retain(|x| *x != combo);
                stolen = Some(CMDS[j].label);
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
            assert_eq!(km.at(i).len(), info.keys.len(), "atalho inválido em {}", info.id);
            for b in km.at(i) {
                assert!(!b.reserved(), "{} usa atalho reservado", info.id);
                assert_eq!(Combo::parse(&b.id()), Some(*b));
                if let Some((_, other)) = seen.iter().find(|(c, _)| c == b) {
                    panic!("{} e {} usam o mesmo atalho", info.id, other);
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
        assert_eq!(stolen, Some("Agrupar como modelo"));
        assert_eq!(km.find(g), Some(Cmd::Union));
        assert!(km.at(index(Cmd::GroupModel)).is_empty());
        let km2 = Keymap::load(&km.overrides());
        assert_eq!(km2.find(g), Some(Cmd::Union));
        assert_eq!(km2.text(Cmd::Undo), "Ctrl+Z");
    }
}
