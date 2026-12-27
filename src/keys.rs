//! Configurable keyboard shortcuts.

use crate::editmesh::{Elem, MeshOp};
use crate::modal::Op;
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
    SelectNone,
    Invert,
    /// Copies the selection and moves the copy.
    CopyMove,
    Repeat,
    Search,
    Rename,
    Confirm,
    Cancel,
    Hide,
    HideRest,
    ShowAll,
    /// Moves the selection one step: axis and direction.
    Nudge(u8, bool),
    /// The selection goes down to rest on what is below it.
    DropDown,
    /// A gesture that follows the mouse (`modal`).
    Do(Op),
    /// The same gestures, inside a mesh only.
    InMesh(Op),
    Mesh(MeshOp),
    MeshMode(Elem),
    MergeMenu,
    DeleteMenu,
    GroupModel,
    GroupFolder,
    Ungroup,
    Union,
    Subtract,
    Negate,
    /// Everything that is drawn cuts instead of adding.
    CutMode,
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
    ToolBrush,
    ToolRuler,
    ToolHole,
    ToolWheel,
    AddMenu,
    Align,
    /// The align key, always on.
    Surface,
    AxisSpace,
    SnapToggle,
    SnapMenu,
    GridUp,
    GridDown,
    PickParts,
    BuildWheel,
    Library,
    Explorer,
    Ambience,
    /// The window with all the materials.
    Materials,
    /// Only the scene, and pictures of it.
    Photo,
    Focus,
    /// Models from other programs: into the world, or in the place of the selection.
    Import,
    Replace,
    ToggleView,
    View3D,
    ViewTop,
    ViewFront,
    ViewSide,
    Wireframe,
    Shadows,
    XRay,
    FullScreen,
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
    /// Only while editing a mesh; there they come before the others.
    Mesh,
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
            Group::Mesh => tr!("Mesh editing", "Edição de malha"),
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
    c(Cmd::Redo, "redo", "Redo", "Refazer", Group::Edit, &["Ctrl+Shift+Z", "Ctrl+Y"]),
    c(Cmd::Do(Op::Move), "move", "Move", "Mover", Group::Edit, &["G"]),
    c(Cmd::Do(Op::Rotate), "turn", "Rotate", "Girar", Group::Edit, &["R"]),
    c(Cmd::Do(Op::Scale), "resize", "Scale", "Escala", Group::Edit, &["T"]),
    c(Cmd::CopyMove, "copy_move", "Duplicate and move", "Duplicar e mover", Group::Edit, &["Shift+D"]),
    c(Cmd::Duplicate, "duplicate", "Duplicate in place", "Duplicar no lugar", Group::Edit, &["Ctrl+D"]),
    c(Cmd::Repeat, "repeat", "Repeat the last move or turn", "Repetir o último mover ou girar", Group::Edit, &["Shift+R"]),
    c(Cmd::Do(Op::Mirror), "mirror", "Mirror (then X, Y or Z)", "Espelhar (depois X, Y ou Z)", Group::Edit, &["Ctrl+M"]),
    c(Cmd::RotateY, "rotate", "Rotate 90°", "Girar 90°", Group::Edit, &["Ctrl+R"]),
    c(Cmd::Tilt, "tilt", "Tilt 90°", "Inclinar 90°", Group::Edit, &["Ctrl+T"]),
    c(Cmd::Delete, "delete", "Delete", "Excluir", Group::Edit, &["Delete", "X"]),
    c(Cmd::SelectAll, "select_all", "Select all", "Selecionar tudo", Group::Edit, &["Ctrl+A"]),
    c(Cmd::SelectNone, "select_none", "Select nothing", "Limpar a seleção", Group::Edit, &["Alt+A"]),
    c(Cmd::Invert, "invert", "Invert the selection", "Inverter a seleção", Group::Edit, &["Ctrl+I"]),
    c(Cmd::Hide, "hide", "Hide", "Esconder", Group::Edit, &["H"]),
    c(Cmd::HideRest, "hide_rest", "Hide everything else", "Esconder o resto", Group::Edit, &["Ctrl+H"]),
    c(Cmd::ShowAll, "show_all", "Show what is hidden", "Mostrar o que está escondido", Group::Edit, &["Alt+H", "U"]),
    c(Cmd::Rename, "rename", "Rename", "Renomear", Group::Edit, &["F2"]),
    c(Cmd::Search, "search", "Search commands", "Buscar comandos", Group::Edit, &["F3", "Ctrl+K"]),
    c(Cmd::Confirm, "confirm", "Enter model / finish wall", "Entrar no modelo / terminar parede", Group::Edit, &["Enter"]),
    c(Cmd::Cancel, "cancel", "Cancel / leave mode", "Cancelar / sair do modo", Group::Edit, &["Escape"]),
    c(Cmd::Nudge(0, false), "nudge_left", "Nudge left", "Empurrar para a esquerda", Group::Edit, &["Left"]),
    c(Cmd::Nudge(0, true), "nudge_right", "Nudge right", "Empurrar para a direita", Group::Edit, &["Right"]),
    c(Cmd::Nudge(2, false), "nudge_away", "Nudge away", "Empurrar para longe", Group::Edit, &["Up"]),
    c(Cmd::Nudge(2, true), "nudge_closer", "Nudge closer", "Empurrar para perto", Group::Edit, &["Down"]),
    c(Cmd::Nudge(1, true), "nudge_up", "Nudge up", "Empurrar para cima", Group::Edit, &["PageUp"]),
    c(Cmd::Nudge(1, false), "nudge_down", "Nudge down", "Empurrar para baixo", Group::Edit, &["PageDown"]),
    c(Cmd::DropDown, "drop_down", "Rest on what is below", "Apoiar no que está embaixo", Group::Edit, &["End"]),
    c(Cmd::GroupModel, "group_model", "Group as model", "Agrupar como modelo", Group::Parts, &["Ctrl+G"]),
    c(Cmd::GroupFolder, "group_folder", "Group into folder", "Agrupar em pasta", Group::Parts, &["Ctrl+Alt+G"]),
    c(Cmd::Ungroup, "ungroup", "Ungroup", "Desagrupar", Group::Parts, &["Ctrl+U"]),
    c(Cmd::Union, "union", "Union", "Unir", Group::Parts, &["Ctrl+J", "Ctrl+Shift+G"]),
    c(Cmd::Subtract, "subtract", "Subtract (cut with the selected part)", "Recortar (cortar com a peça selecionada)", Group::Parts, &["Ctrl+Shift+X"]),
    c(Cmd::Negate, "negate", "Negate: turn the part into a cut, or a cut back into a part", "Negar: virar recorte, ou um recorte voltar a ser peça", Group::Parts, &["Ctrl+Shift+N"]),
    c(Cmd::CutMode, "cut_mode", "Subtract mode: what is drawn cuts", "Modo Subtrair: o que você desenha recorta", Group::Parts, &["K"]),
    c(Cmd::Separate, "separate", "Separate union", "Separar união", Group::Parts, &["P", "Ctrl+Shift+U"]),
    c(Cmd::EditMesh, "edit_mesh", "Edit mesh (in and out)", "Editar malha (entrar e sair)", Group::Parts, &["Tab"]),
    c(Cmd::Import, "import", "Import a 3D model", "Importar modelo 3D", Group::Parts, &["Ctrl+Shift+I"]),
    c(Cmd::Replace, "replace", "Replace with a 3D model", "Substituir por modelo 3D", Group::Parts, &["Ctrl+Shift+R"]),
    c(Cmd::SavePreset, "save_preset", "Save selection as preset", "Salvar seleção como preset", Group::Parts, &["Ctrl+P"]),
    c(Cmd::ToolBlock, "tool_block", "Block", "Bloco", Group::Tools, &["1", "B"]),
    c(Cmd::ToolWall, "tool_wall", "Wall or fence (again: next style)", "Muro ou cerca (de novo: próximo estilo)", Group::Tools, &["2"]),
    c(Cmd::Library, "library", "Preset library", "Biblioteca de presets", Group::Tools, &["3"]),
    c(Cmd::ToolRoom, "tool_room", "Room", "Sala", Group::Tools, &["4"]),
    c(Cmd::ToolFloor, "tool_floor", "Floor", "Piso", Group::Tools, &["5"]),
    c(Cmd::ToolStairs, "tool_stairs", "Stairs", "Escada", Group::Tools, &["6"]),
    c(Cmd::ToolRamp, "tool_ramp", "Ramp", "Rampa", Group::Tools, &["7"]),
    c(Cmd::ToolDoor, "tool_door", "Door or window", "Porta ou janela", Group::Tools, &["8"]),
    c(Cmd::ToolBrush, "tool_brush", "Preset brush", "Pincel de presets", Group::Tools, &["9"]),
    c(Cmd::ToolRuler, "tool_ruler", "Ruler", "Régua", Group::Tools, &["J"]),
    c(Cmd::ToolHole, "tool_hole", "Hole", "Vão", Group::Tools, &["0"]),
    c(Cmd::ToolSelect, "tool_select", "Select tool", "Ferramenta Selecionar", Group::Tools, &["Ctrl+1"]),
    c(Cmd::ToolMove, "tool_move", "Move tool (arrows)", "Ferramenta Mover (setas)", Group::Tools, &["Ctrl+2"]),
    c(Cmd::ToolScale, "tool_scale", "Scale tool (spheres)", "Ferramenta Escala (esferas)", Group::Tools, &["Ctrl+3"]),
    c(Cmd::ToolRotate, "tool_rotate", "Rotate tool (rings)", "Ferramenta Girar (anéis)", Group::Tools, &["Ctrl+4"]),
    c(Cmd::ToolWheel, "tool_wheel", "Wheel with the select, move, scale and rotate tools", "Roda com selecionar, mover, escala e girar", Group::Tools, &["Shift+Space"]),
    c(Cmd::BuildWheel, "build_wheel", "Build wheel (hold; a tap picks the last piece)", "Roda de construir (segurar; um toque pega a última peça)", Group::Tools, &["Space"]),
    c(Cmd::AddMenu, "add_menu", "Build wheel that stays open", "Roda de construir que fica aberta", Group::Tools, &["Shift+A"]),
    Info {
        cmd: Cmd::Align,
        id: "align",
        label_en: "Follow the part under the mouse (hold)",
        label_pt: "Seguir a peça sob o mouse (segurar)",
        group: Group::Tools,
        keys: &["C"],
        hold: true,
    },
    c(Cmd::Surface, "surface", "Always follow the part under the mouse", "Sempre seguir a peça sob o mouse", Group::Tools, &["N"]),
    c(Cmd::PickParts, "pick_parts", "Model parts: a click selects the part, not the model", "Peças do modelo: o clique seleciona a peça, não o modelo", Group::Tools, &["M"]),
    c(Cmd::AxisSpace, "axis_space", "Axes: world or the part's own", "Eixos: do mundo ou da peça", Group::Tools, &["Shift+T"]),
    c(Cmd::SnapToggle, "snap", "Grid snap on / off", "Ligar / desligar o encaixe na grade", Group::Tools, &["Shift+Tab"]),
    c(Cmd::SnapMenu, "snap_menu", "What to snap to", "No que encaixar", Group::Tools, &["Ctrl+Shift+Tab"]),
    c(Cmd::GridDown, "grid_down", "Smaller grid", "Grade menor", Group::Tools, &["OpenBracket"]),
    c(Cmd::GridUp, "grid_up", "Larger grid", "Grade maior", Group::Tools, &["CloseBracket"]),
    c(Cmd::MeshMode(Elem::Vertex), "mesh_vertex", "Vertices", "Vértices", Group::Mesh, &["1"]),
    c(Cmd::MeshMode(Elem::Edge), "mesh_edge", "Edges", "Arestas", Group::Mesh, &["2"]),
    c(Cmd::MeshMode(Elem::Face), "mesh_face", "Faces", "Faces", Group::Mesh, &["3"]),
    c(Cmd::InMesh(Op::Extrude), "mesh_extrude", "Extrude", "Extrudar", Group::Mesh, &["E"]),
    c(Cmd::InMesh(Op::Inset), "mesh_inset", "Inset", "Inset (face para dentro)", Group::Mesh, &["I"]),
    c(Cmd::InMesh(Op::Bevel), "mesh_bevel", "Bevel edges", "Chanfrar arestas", Group::Mesh, &["Ctrl+B"]),
    c(Cmd::InMesh(Op::Chamfer), "mesh_bevel_vertex", "Bevel vertices", "Chanfrar vértices", Group::Mesh, &["Ctrl+Shift+B"]),
    c(Cmd::InMesh(Op::LoopCut), "mesh_loop_cut", "Loop cut", "Corte em anel", Group::Mesh, &["Ctrl+R"]),
    c(Cmd::InMesh(Op::Slide), "mesh_slide", "Slide along the edges", "Deslizar pelas arestas", Group::Mesh, &["Shift+V"]),
    c(Cmd::InMesh(Op::Knife), "mesh_knife", "Knife", "Faca", Group::Mesh, &["K", "Shift+X"]),
    c(Cmd::Mesh(MeshOp::Fill), "mesh_fill", "Fill: make a face", "Preencher: criar face", Group::Mesh, &["F"]),
    c(Cmd::Mesh(MeshOp::Bridge), "mesh_bridge", "Bridge", "Ponte", Group::Mesh, &["B"]),
    c(Cmd::Mesh(MeshOp::Connect), "mesh_connect", "Connect vertices", "Ligar vértices", Group::Mesh, &["J"]),
    c(Cmd::MergeMenu, "mesh_merge", "Merge…", "Fundir…", Group::Mesh, &["M"]),
    c(Cmd::Mesh(MeshOp::Weld), "mesh_weld", "Merge close vertices", "Fundir vértices próximos", Group::Mesh, &["Ctrl+J"]),
    c(Cmd::DeleteMenu, "mesh_delete_menu", "Delete…", "Excluir…", Group::Mesh, &["X"]),
    c(Cmd::Mesh(MeshOp::Delete), "mesh_delete", "Delete what is picked", "Excluir o que está escolhido", Group::Mesh, &["Delete"]),
    c(Cmd::Mesh(MeshOp::Dissolve), "mesh_dissolve", "Dissolve", "Dissolver", Group::Mesh, &["Ctrl+Delete"]),
    c(Cmd::Mesh(MeshOp::Subdivide), "mesh_subdivide", "Subdivide", "Subdividir", Group::Mesh, &["Ctrl+Shift+D"]),
    c(Cmd::Mesh(MeshOp::Linked), "mesh_linked", "Pick everything joined", "Escolher tudo que está ligado", Group::Mesh, &["L"]),
    c(Cmd::Mesh(MeshOp::Loop), "mesh_loop", "Pick the loop (or Alt + click)", "Escolher o laço (ou Alt + clique)", Group::Mesh, &["Alt+L"]),
    c(Cmd::Mesh(MeshOp::Ring), "mesh_ring", "Pick the ring (or Ctrl + Alt + click)", "Escolher o anel (ou Ctrl + Alt + clique)", Group::Mesh, &["Ctrl+Alt+L"]),
    c(Cmd::Mesh(MeshOp::Flip), "mesh_flip", "Flip faces", "Virar faces", Group::Mesh, &["Shift+N"]),
    c(Cmd::Mesh(MeshOp::Outwards), "mesh_outwards", "Turn faces outwards", "Virar faces para fora", Group::Mesh, &["Ctrl+Shift+N"]),
    c(Cmd::Explorer, "explorer", "Show / hide the explorer", "Mostrar / esconder o explorador", Group::View, &["O"]),
    c(Cmd::Ambience, "ambience", "Weather and music", "Clima e música", Group::View, &["L"]),
    c(Cmd::Materials, "materials", "Materials", "Materiais", Group::View, &["Shift+M"]),
    c(Cmd::Photo, "photo", "Photo mode", "Modo foto", Group::View, &["F12"]),
    c(Cmd::Focus, "focus", "Focus selection", "Focar na seleção", Group::View, &["F"]),
    c(Cmd::ToggleView, "toggle_view", "Toggle 3D / floor plan", "Alternar 3D / planta", Group::View, &["V"]),
    c(Cmd::View3D, "view_3d", "3D view", "Vista 3D", Group::View, &["F5"]),
    c(Cmd::ViewTop, "view_top", "Floor plan", "Planta", Group::View, &["F6"]),
    c(Cmd::ViewFront, "view_front", "Front view", "Vista de frente", Group::View, &["F7"]),
    c(Cmd::ViewSide, "view_side", "Side view", "Vista de lado", Group::View, &["F8"]),
    c(Cmd::Wireframe, "wireframe", "Wireframe (hold: view wheel)", "Wireframe (segurar: roda de vista)", Group::View, &["Z"]),
    c(Cmd::XRay, "xray", "X-ray on / off", "Ligar / desligar o raio-X", Group::View, &["Alt+Z"]),
    c(Cmd::Shadows, "shadows", "Shadows and soft shading", "Sombras e sombreado suave", Group::View, &[]),
    c(Cmd::FullScreen, "full_screen", "Full screen", "Tela cheia", Group::View, &["F11", "Alt+Enter"]),
    c(Cmd::Help, "help", "Help", "Ajuda", Group::View, &["F1"]),
    h(Cmd::CamForward, "cam_forward", "Move forward", "Andar para frente", &["W"]),
    h(Cmd::CamBack, "cam_back", "Move back", "Andar para trás", &["S"]),
    h(Cmd::CamLeft, "cam_left", "Move left", "Andar para a esquerda", &["A"]),
    h(Cmd::CamRight, "cam_right", "Move right", "Andar para a direita", &["D"]),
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
            Key::OpenBracket => "[",
            Key::CloseBracket => "]",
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

    /// Command triggered by this combo (the ones that act while held are
    /// excluded). While a mesh is edited its own commands come first.
    pub fn find(&self, combo: Combo, mesh: bool) -> Option<Cmd> {
        let look = |own: bool| self.binds.iter().enumerate().find(|(i, b)| !CMDS[*i].hold && (CMDS[*i].group == Group::Mesh) == own && b.contains(&combo)).map(|(i, _)| CMDS[i].cmd);
        if mesh { look(true).or_else(|| look(false)) } else { look(false) }
    }

    /// Is the key of a command that acts while held down? `eaten`: keys that
    /// already did something else since they were pressed.
    pub fn held(&self, input: &egui::InputState, cmd: Cmd, eaten: &[Key]) -> bool {
        self.binds[index(cmd)].iter().any(|b| input.key_down(b.key) && !eaten.contains(&b.key))
    }

    /// Does the camera use this key?
    pub fn flies(&self, key: Key) -> bool {
        CMDS.iter().zip(&self.binds).any(|(c, b)| c.group == Group::Camera && b.iter().any(|b| b.key == key))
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
            // The commands of the mesh editor may share keys with the others.
            if j != i && (CMDS[j].group == Group::Mesh) == (CMDS[i].group == Group::Mesh) && b.contains(&combo) {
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
        let mut seen: Vec<(Combo, bool, &str)> = Vec::new();
        let mut ids: Vec<&str> = Vec::new();
        for (i, info) in CMDS.iter().enumerate() {
            assert_eq!(km.at(i).len(), info.keys.len(), "invalid shortcut in {}", info.id);
            assert!(!ids.contains(&info.id), "{} is there twice", info.id);
            ids.push(info.id);
            let mesh = info.group == Group::Mesh;
            for b in km.at(i) {
                assert!(!b.reserved(), "{} uses a reserved shortcut", info.id);
                assert_eq!(Combo::parse(&b.id()), Some(*b));
                if let Some((.., other)) = seen.iter().find(|(c, m, _)| c == b && *m == mesh) {
                    panic!("{} and {} use the same shortcut", info.id, other);
                }
                seen.push((*b, mesh, info.id));
            }
        }
        assert!(km.overrides().is_empty());
    }

    #[test]
    fn rebinding_steals_and_round_trips() {
        let mut km = Keymap::load(&BTreeMap::new());
        let g = Combo::parse("Ctrl+G").unwrap();
        assert_eq!(km.find(g, false), Some(Cmd::GroupModel));
        let stolen = km.set(index(Cmd::Union), 0, g);
        assert_eq!(stolen, Some("Group as model"));
        assert_eq!(km.find(g, false), Some(Cmd::Union));
        assert!(km.at(index(Cmd::GroupModel)).is_empty());
        let km2 = Keymap::load(&km.overrides());
        assert_eq!(km2.find(g, false), Some(Cmd::Union));
        assert_eq!(km2.text(Cmd::Undo), "Ctrl+Z");
    }

    #[test]
    fn a_mesh_being_edited_has_its_own_keys() {
        let mut km = Keymap::load(&BTreeMap::new());
        let one = Combo::parse("1").unwrap();
        assert_eq!(km.find(one, false), Some(Cmd::ToolBlock));
        assert_eq!(km.find(one, true), Some(Cmd::MeshMode(Elem::Vertex)));
        // The rest still works there.
        assert_eq!(km.find(Combo::parse("G").unwrap(), true), Some(Cmd::Do(Op::Move)));
        // Taking the key in one place leaves the other alone.
        assert_eq!(km.set(index(Cmd::Mesh(MeshOp::Fill)), 0, one), Some("Vertices"));
        assert_eq!(km.find(one, false), Some(Cmd::ToolBlock));
    }
}
