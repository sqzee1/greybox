//! Application state and editing actions.

use crate::camera::{Camera, View};
use crate::config::Config;
use crate::editmesh::{El, Elem, MeshEdit};
use crate::fx::Pose;
use crate::keys::{Cmd, Combo, Keymap};
use crate::materials::{self, Library, Slot};
use crate::presets::{self, Preset};
use crate::render::Renderer;
use crate::scene::*;
use crate::viewport::Drag;
use crate::weather::{Air, Shade, WEATHERS};
use crate::{csg, export, layout, theme};
use eframe::egui;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{mpsc, Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tool {
    #[default]
    Select,
    Move,
    Scale,
    Rotate,
    Block,
    Wall,
    Room,
    Floor,
    Stairs,
    Ramp,
    /// Doors and windows: which one depends on where it goes.
    Door,
    /// A rectangle cut through whatever is behind it.
    Hole,
    /// Places the chosen preset where the user clicks.
    Stamp,
    /// Scatters presets while the button is held.
    Brush,
    /// Measures between two points.
    Ruler,
}

impl Tool {
    pub fn is_layout(self) -> bool {
        !matches!(self, Tool::Select | Tool::Move | Tool::Scale | Tool::Rotate)
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select => tr!(
                "Click selects, again picks what is behind · drag moves it over surfaces, Shift + drag leaves a copy · the balls pull a face; with Shift before, a new block comes out · {move}, {turn} and {scale} move, rotate and scale · {mesh} edits the mesh",
                "Clique seleciona, de novo pega o que está atrás · arrastar move sobre as superfícies, Shift + arrastar deixa uma cópia · as bolinhas puxam uma face; com Shift antes, sai um bloco novo · {move}, {turn} e {scale} movem, giram e escalam · {mesh} edita a malha",
            ),
            Tool::Move => tr!("Drag the arrows to move along an axis · Ctrl inverts the grid · Alt ignores the guides", "Arraste as setas para mover no eixo · Ctrl inverte a grade · Alt ignora as guias"),
            Tool::Scale => tr!(
                "Drag the spheres to resize that axis · Shift resizes from both sides · Alt keeps the proportions · Ctrl inverts the grid",
                "Arraste as esferas para redimensionar só aquele eixo · Shift redimensiona dos dois lados · Alt mantém a proporção · Ctrl inverte a grade"
            ),
            Tool::Rotate => tr!("Drag the rings to rotate around an axis · Ctrl inverts the snap", "Arraste os anéis para girar em torno do eixo · Ctrl inverte o encaixe"),
            Tool::Block => tr!(
                "Drag to draw the base on the ground, on top of a part or on a wall · let go and move to pull the height, click leaves it there · or hold {key} while drawing: letting go of it places the block · hold {align} to follow a turned part · right-click puts it away",
                "Arraste para desenhar a base no chão, em cima de uma peça ou numa parede · solte e mova para puxar a altura, clique deixa pronto · ou segure {key} ao desenhar: soltar a tecla já coloca o bloco · segure {align} para seguir uma peça girada · botão direito guarda a ferramenta",
            ),
            Tool::Wall => tr!(
                "Click at each corner; the first one closes it · {wall} again changes between wall, fence and the other styles · hold {key} and move to change the height, letting go places the stretch · starting at the end of another one continues it · Shift locks to 45° · Backspace removes the last point · Enter or right-click finishes",
                "Clique em cada canto; o primeiro fecha · {wall} de novo troca entre muro, cerca e os outros estilos · segure {key} e mova para mudar a altura, soltar já coloca o trecho · começar na ponta de outro continua ele · Shift trava em 45° · Backspace tira o último ponto · Enter ou botão direito termina",
            ),
            Tool::Room => tr!(
                "Drag a rectangle to create a room with four walls · let go and move to pull the height, click leaves it there · or hold {key} while drawing · the walls can be bent later by the balls at their ends · hold {align} to follow a turned part",
                "Arraste um retângulo para criar uma sala com quatro paredes · solte e mova para puxar a altura, clique deixa pronto · ou segure {key} ao desenhar · as paredes podem ser dobradas depois pelas bolinhas das pontas · segure {align} para seguir uma peça girada",
            ),
            Tool::Floor => tr!(
                "Drag a rectangle to create a floor · hold {key} and move to pull the thickness · hold {align} to follow a turned part",
                "Arraste um retângulo para criar um piso · segure {key} e mova para puxar a espessura · segure {align} para seguir uma peça girada",
            ),
            Tool::Stairs => tr!(
                "Drag in the climbing direction · over a platform they stop at its side, as tall as it · mouse wheel: one step more or less · elsewhere, let go and move to pull the height, then click · or hold {key} while drawing · Alt ignores what is around",
                "Arraste na direção da subida · sobre uma plataforma elas param no lado dela, na mesma altura · roda do mouse: um degrau a mais ou a menos · fora dela, solte e mova para puxar a altura e clique · ou segure {key} ao desenhar · Alt ignora o que está em volta",
            ),
            Tool::Ramp => tr!(
                "Drag in the climbing direction · over a platform it stops at its side, as tall as it · elsewhere, let go and move to pull the height, then click · or hold {key} while drawing · Alt ignores what is around",
                "Arraste na direção da subida · sobre uma plataforma ela para no lado dela, na mesma altura · fora dela, solte e mova para puxar a altura e clique · ou segure {key} ao desenhar · Alt ignora o que está em volta",
            ),
            Tool::Door => tr!(
                "Click a wall: near its foot it is a door, higher up a window · floors and ceilings take one too · with Negate on it opens the wall, as deep as you set; off, it is a solid door or window · hold {align} to follow a turned part",
                "Clique numa parede: perto do chão é porta, mais alto é janela · pisos e tetos também servem · com Negar ligado ela abre a parede, na profundidade que você definir; desligado, é uma porta ou janela sólida · segure {align} para seguir uma peça girada",
            ),
            Tool::Hole => tr!(
                "Drag a rectangle on any face to cut it through · hold {key} and move to set how deep it goes",
                "Arraste um retângulo em qualquer face para furar · segure {key} e mova para definir a profundidade",
            ),
            Tool::Brush => tr!(
                "Hold the button and sweep to scatter the presets · Ctrl erases what was painted · Shift + mouse wheel changes the size · {less} and {more} change the density · click presets in the library to put them in or take them out",
                "Segure o botão e passe para espalhar os presets · Ctrl apaga o que foi pintado · Shift + roda do mouse muda o tamanho · {less} e {more} mudam a densidade · clique em presets na biblioteca para incluir ou tirar",
            ),
            Tool::Ruler => tr!(
                "Click two points, or drag from one to the other, to measure · corners, middles and edges catch the mouse · Shift keeps it straight along one axis · over a part you see its size · Backspace takes the last one out",
                "Clique em dois pontos, ou arraste de um até o outro, para medir · cantos, meios e arestas puxam o mouse · Shift mantém reto num eixo · sobre uma peça você vê o tamanho dela · Backspace tira a última",
            ),
            Tool::Stamp => tr!(
                "Click to place the preset · {turn} rotates it · each click rerolls the variations · hold {align} to follow a turned part",
                "Clique para colocar o preset · {turn} gira · cada clique sorteia de novo as variações · segure {align} para seguir uma peça girada",
            ),
        }
    }
}

pub struct FlatPart {
    pub id: Id,
    pub selected: bool,
    pub dim: bool,
    pub pickable: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    New,
    Open,
    Save,
    SaveAs,
    Export,
    Demo,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    SelectAll,
    GroupModel,
    GroupFolder,
    Ungroup,
    Union,
    Subtract,
    Negate,
    Separate,
    Focus,
    EditMesh,
    EnterModel(Id),
    ExitModel,
    Rename(Id),
    RotateY,
    Tilt,
    Tool(Tool),
    View(View),
    Theme(usize),
    Help,
    Settings,
    SavePreset,
    /// Picks a preset and activates the place-preset tool.
    Stamp(usize),
    Shade(Shade),
    /// Index in the list of weathers, or none to turn it off.
    Weather(Option<usize>),
    /// Weather and music window, at one of its tabs.
    Ambience(usize),
    Library,
    /// Anything else a command does (see `App::do_cmd`).
    Do(Cmd),
    Flip(Opt),
}

/// What can be turned on and off with a key, from the snap wheel or the
/// command search.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Opt {
    Grid,
    Guides,
    Vertex,
    Collide,
    Merge,
    Surface,
    Cut,
    Local,
    Stats,
    Hints,
    Effects,
    Particles,
}

impl Opt {
    pub const ALL: [Opt; 12] = [Opt::Grid, Opt::Guides, Opt::Vertex, Opt::Collide, Opt::Merge, Opt::Surface, Opt::Cut, Opt::Local, Opt::Stats, Opt::Hints, Opt::Effects, Opt::Particles];

    pub fn name(self) -> &'static str {
        match self {
            Opt::Grid => tr!("Snap to the grid", "Encaixar na grade"),
            Opt::Guides => tr!("Guides: line up with the parts around", "Guias: alinhar com as peças em volta"),
            Opt::Vertex => tr!("Vertices catch other corners", "Vértices grudam em outros cantos"),
            Opt::Collide => tr!("Rest against the neighbours", "Encostar nas vizinhas"),
            Opt::Merge => tr!("Merge vertices left together", "Fundir vértices que ficam juntos"),
            Opt::Surface => tr!("Follow the surface under the mouse", "Seguir a superfície sob o mouse"),
            Opt::Cut => tr!("Subtract: what is drawn cuts", "Subtrair: o que é desenhado recorta"),
            Opt::Local => tr!("Axes of the part instead of the world", "Eixos da peça em vez dos do mundo"),
            Opt::Stats => tr!("Statistics", "Estatísticas"),
            Opt::Hints => tr!("What the keys do, in the corner", "O que as teclas fazem, no canto"),
            Opt::Effects => tr!("Animations and effects", "Animações e efeitos"),
            Opt::Particles => tr!("Dust, snow, rain and leaves in the air", "Poeira, neve, chuva e folhas no ar"),
        }
    }
}

/// Settings window (open tab and shortcut being recorded).
pub struct SettingsDlg {
    pub tab: usize,
    /// (command, slot) waiting for the new key.
    pub capture: Option<(usize, usize)>,
    pub note: String,
    pub filter: String,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Confirm {
    New,
    Open,
    Quit,
    Demo,
}

#[derive(Clone)]
pub enum Ask {
    Open,
    Save,
    Export(export::Format),
    /// The folder for one file for each model.
    ExportEach(export::Format),
    /// Images for new materials: some of them, or a whole folder.
    Images,
    ImageFolder,
    /// One image of a material.
    Map(u32, Slot),
    /// Models from other programs, and what to do with them.
    Model(crate::import::Goal),
}

pub struct ExportDlg {
    pub format: export::Format,
    pub scale: f32,
    pub only_selection: bool,
}

pub struct Rename {
    /// Row that shows the text field.
    pub id: Id,
    /// Every node that gets the new name (the whole selection when the row is selected).
    pub ids: Vec<Id>,
    pub text: String,
    pub focus: bool,
}

#[derive(Serialize, Deserialize)]
struct FileDoc {
    greybox: u32,
    root: Vec<Tree>,
    /// The materials made by the user that the parts have, images and all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    materials: Vec<materials::Packed>,
}

impl FileDoc {
    fn read(b: &[u8]) -> serde_json::Result<FileDoc> {
        crate::mesh::shared::file(|| serde_json::from_slice(b))
    }
}

pub struct App {
    pub scene: Scene,
    /// The materials parts can be made of.
    pub mats: Library,
    /// Models being read, the ones already read and where they were fitted.
    pub loading: Vec<crate::import::Loading>,
    pub models: Vec<std::rc::Rc<crate::import::Ready>>,
    pub fitted: Vec<crate::import::Fitted>,
    pub swaps: Vec<crate::import::Swap>,
    pub photo: Option<crate::photo::Photo>,
    showing: Showing,
    /// The mode starts between two frames, not in the middle of one.
    photo_wanted: bool,
    /// The picture that was still being saved when the photo mode was left.
    pub late_photo: Option<std::sync::mpsc::Receiver<Result<(PathBuf, [u32; 2]), String>>>,
    undo: Vec<Scene>,
    redo: Vec<Scene>,
    pub sel: Vec<Id>,
    /// Selected door or window: the part it is cut into and its index among the sources.
    pub open_sel: Option<(Id, usize)>,
    /// Door or window under the mouse (its cutting part, in world space).
    pub hover_open: Option<Part>,
    /// Model being edited from the inside (ROOT = none).
    pub edit_root: Id,
    pub cam: Camera,
    pub tool: Tool,
    pub params: layout::Params,
    params_kept: Option<layout::Params>,
    /// What the wheel turned and is not a whole notch yet.
    pub notch: f32,
    pub cfg: Config,
    pub theme: usize,

    pub renderer: Arc<Mutex<Renderer>>,
    pub dirty: bool,
    pub dirty_dyn: bool,
    pub flat: Vec<FlatPart>,
    pub preview: Vec<Part>,
    pub preview_drawn: bool,
    /// Model that was being edited when the parts were last listed.
    pub walk_root: Id,
    /// The sun's view of the scene, refitted when the parts change.
    pub light: Option<crate::render::Light>,

    pub drag: Drag,
    /// A gesture that has the mouse and the keyboard, and the last one done.
    pub modal: Option<crate::modal::Modal>,
    pub again: Option<crate::modal::Again>,
    pub bevel_segments: u32,
    /// Kind of element the mesh editor starts with: the last one used.
    pub mesh_mode: Elem,
    pub hover_el: Option<(usize, El)>,
    /// What the mouse is lined up with this frame, and what caught it.
    pub guides: Vec<crate::snap::Guide>,
    /// Distances shown around what is being changed, and other parts it is as long as.
    pub gaps: Vec<crate::snap::Gap>,
    /// The ones around what is selected, kept while nothing changes.
    pub rest_gaps: Option<Vec<crate::snap::Gap>>,
    pub ruler: crate::ruler::Ruler,
    pub alike: Vec<crate::snap::Gap>,
    pub mark: Option<crate::snap::Mark>,
    /// The parts around the selection and all of them, to line up with.
    pub near: Option<Rc<crate::snap::Targets>>,
    pub near_all: Option<Rc<crate::snap::Targets>>,
    /// Last place of the mouse over the window.
    pub mouse: egui::Pos2,
    pub last_click: Option<(egui::Pos2, f64)>,
    /// Part and point under the context menu.
    pub menu_at: Option<(Id, Vec3)>,
    /// This right-click already did something: no context menu.
    pub swallow_right: bool,
    pub want_frame: bool,
    pub now: f64,
    /// When the left button last went down.
    pub press_t: f64,
    /// Keys that ran a command since they were pressed: the camera ignores them.
    pub eaten: Vec<egui::Key>,
    /// Presses of Tab, which egui would use to go from button to button.
    tabs: Vec<egui::Modifiers>,
    /// Tab is down. The system repeats a key that is held, and egui only says
    /// which presses are repeated after they were taken from it.
    tab_down: bool,
    /// The parts being cut, as they will be.
    pub live: crate::cuts::Live,
    /// The cut being shown only goes through this part.
    pub live_only: Option<Id>,
    /// Triangles of the parts, in the static batch and in the one that moves.
    pub tris: [usize; 2],
    /// Meshes the graphics card keeps a single copy of.
    pub solids: crate::solids::Solids,
    /// The parts of `flat` that are drawn again every time something moves,
    /// and the box around all the others.
    pub movers: Vec<usize>,
    /// A ball around each part of `flat` (middle and squared radius), to tell
    /// quickly what the mouse is not over.
    pub balls: Vec<(Vec3, f32)>,
    pub still_box: Option<(Vec3, Vec3)>,
    nudged: f64,
    prev_shade: Shade,
    pub palette: Option<crate::palette::Palette>,
    /// Camera look/pan, kept apart from `drag` so the camera can move while a
    /// block is being drawn or a part dragged.
    pub cam_drag: Drag,
    /// The wheel changed the camera speed during the current right-button hold,
    /// so releasing the button is not a right-click.
    pub speed_scrolled: bool,
    /// When the wheel last changed the speed (the smoothed wheel keeps going briefly).
    pub speed_scroll_t: f64,
    pub hover: Option<Id>,
    /// The wall or fence being drawn, and the point picked in one.
    /// The last point the mouse gave to what is being drawn.
    pub draw_last: Option<(Vec3, Vec3)>,
    pub laying: Option<crate::drawing::Laying>,
    /// What meets what among walls: kept while nothing changes, and while a point is pulled.
    pub joins_seen: Option<Rc<crate::joins::Joins>>,
    pub joins_kept: Option<crate::joins::Joins>,
    /// What goes along with the piece being moved.
    pub follow: Option<crate::joins::Follow>,
    pub run_pt: Option<(Id, usize)>,
    /// Where the brush is, which way is up there, and whether it erases.
    pub brush_ring: Option<(Vec3, Vec3, bool)>,
    /// The camera on its way to what it was asked to show.
    pub fly: Option<crate::camera::Fly>,
    /// Width of the view over its height.
    pub aspect: f32,
    pub cursor_pt: Option<Vec3>,
    /// Frame the drawing follows while the align key is held.
    pub cursor_frame: Option<crate::layout::Align>,
    pub measure: Option<String>,
    pub edit: Option<MeshEdit>,
    pub overlay_rects: Vec<egui::Rect>,

    pub expanded: HashSet<Id>,
    pub renaming: Option<Rename>,
    pub search: String,
    pub last_row: Option<Id>,
    /// The selection the explorer last showed, and the rows it opened for it.
    pub shown_sel: Vec<Id>,
    pub auto_open: Vec<Id>,
    pub prop_session: bool,

    pub path: Option<PathBuf>,
    pub modified: bool,
    title: String,
    pub clipboard: Vec<Tree>,
    dialog: Option<mpsc::Receiver<(Ask, Vec<PathBuf>)>>,
    pub mat_dlg: Option<crate::matui::MatDlg>,
    pub export_dlg: Option<ExportDlg>,
    export_trees: Vec<Tree>,
    export_scale: f32,
    pub confirm: Option<Confirm>,
    /// What to go on with once the project is saved.
    after_save: Option<Confirm>,
    allow_close: bool,
    pub show_help: bool,
    pub toast: Option<(String, f64, bool)>,
    pub acts: Vec<Act>,

    pub keys: Keymap,
    pub settings: Option<SettingsDlg>,
    pub presets: Vec<Preset>,
    pub preset_sel: Option<usize>,
    pub stamp_seed: u64,
    pub stamp_yaw: i32,
    /// Height adjustment in progress.
    pub lift: Option<crate::drawing::Lift>,

    pub audio: crate::audio::Audio,
    pub albums: Vec<crate::audio::Album>,
    pub fx: crate::fx::Fx,
    pub air: Air,
    pub shade: Shade,
    /// Distance from the camera to what is in the middle of the view, and
    /// when it was last measured.
    pub look_dist: (f32, f64),
    pub feel: crate::feel::Feel,
    pub wheel: crate::wheel::Wheel,
    /// Preset library open, and the tab of the weather and music window.
    pub library: bool,
    pub ambience: Option<usize>,
    pub shell: crate::shell::Shell,
    /// Rows listed in the explorer, which is as tall as them.
    pub explorer_rows: usize,
    /// Thumbnails of the presets, by what they look like.
    pub thumbs: std::cell::RefCell<std::collections::HashMap<u64, Rc<crate::art::Thumb>>>,

    script: Option<crate::devscript::Script>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: Config, open: Option<String>) -> App {
        crate::i18n::set(crate::i18n::Lang::from_code(&cfg.language));
        let theme = theme::index_of(&cfg.theme);
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, &theme::THEMES[theme]);
        let keys = Keymap::load(&cfg.keys);
        let shade = Shade::from_id(&cfg.shade);
        let air = Air::new(&cfg.weather, cfg.weather_on, shade);
        let fx = crate::fx::Fx::new(cfg.effects);
        // Scripted tests are silent.
        let audio = crate::audio::Audio::new(std::env::var_os("GREYBOX_SCRIPT").is_some());
        let mut app = App {
            scene: Scene::new(),
            mats: Library::new(crate::config::dir().map(|d| d.join("materials"))),
            loading: Vec::new(),
            models: Vec::new(),
            fitted: Vec::new(),
            swaps: Vec::new(),
            photo: None,
            showing: Default::default(),
            photo_wanted: false,
            late_photo: None,
            undo: Vec::new(),
            redo: Vec::new(),
            sel: Vec::new(),
            open_sel: None,
            hover_open: None,
            edit_root: ROOT,
            cam: Camera::new(),
            tool: Tool::Select,
            params: serde_json::from_value(cfg.tools.clone()).unwrap_or_default(),
            params_kept: None,
            notch: 0.0,
            cfg,
            theme,
            renderer: Arc::new(Mutex::new(Renderer::default())),
            dirty: true,
            dirty_dyn: false,
            flat: Vec::new(),
            preview: Vec::new(),
            preview_drawn: false,
            walk_root: ROOT,
            light: None,
            drag: Drag::None,
            modal: None,
            again: None,
            bevel_segments: 1,
            mesh_mode: Elem::Face,
            hover_el: None,
            guides: Vec::new(),
            gaps: Vec::new(),
            rest_gaps: None,
            ruler: Default::default(),
            alike: Vec::new(),
            mark: None,
            near: None,
            near_all: None,
            mouse: egui::Pos2::ZERO,
            last_click: None,
            menu_at: None,
            swallow_right: false,
            want_frame: false,
            now: 0.0,
            press_t: f64::NEG_INFINITY,
            eaten: Vec::new(),
            tabs: Vec::new(),
            tab_down: false,
            live: Default::default(),
            live_only: None,
            tris: [0; 2],
            solids: Default::default(),
            movers: Vec::new(),
            balls: Vec::new(),
            still_box: None,
            nudged: f64::NEG_INFINITY,
            prev_shade: Shade::Normal,
            palette: None,
            cam_drag: Drag::None,
            speed_scrolled: false,
            speed_scroll_t: f64::NEG_INFINITY,
            hover: None,
            draw_last: None,
            laying: None,
            joins_seen: None,
            joins_kept: None,
            follow: None,
            run_pt: None,
            brush_ring: None,
            fly: None,
            aspect: 1.6,
            cursor_pt: None,
            cursor_frame: None,
            measure: None,
            edit: None,
            overlay_rects: Vec::new(),
            expanded: HashSet::new(),
            renaming: None,
            search: String::new(),
            last_row: None,
            shown_sel: Vec::new(),
            auto_open: Vec::new(),
            prop_session: false,
            path: None,
            modified: false,
            title: String::new(),
            clipboard: Vec::new(),
            dialog: None,
            mat_dlg: None,
            export_dlg: None,
            export_trees: Vec::new(),
            export_scale: 1.0,
            confirm: None,
            after_save: None,
            allow_close: false,
            show_help: false,
            toast: None,
            acts: Vec::new(),
            keys,
            settings: None,
            presets: presets::load(),
            preset_sel: None,
            stamp_seed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64),
            stamp_yaw: 0,
            lift: None,
            audio,
            albums: crate::audio::albums(),
            fx,
            air,
            shade,
            look_dist: (40.0, f64::NEG_INFINITY),
            feel: Default::default(),
            wheel: Default::default(),
            library: false,
            ambience: None,
            shell: Default::default(),
            explorer_rows: 0,
            thumbs: Default::default(),
            script: std::env::var("GREYBOX_SCRIPT").ok().and_then(|p| crate::devscript::Script::load(&p)),
        };
        if let Some(p) = open {
            app.load(Path::new(&p), 0.0);
        } else if std::env::var_os("GREYBOX_DEMO").is_some() {
            app.load_demo();
        }
        app.start_music();
        app
    }

    pub fn theme(&self) -> &'static theme::Theme {
        &theme::THEMES[self.theme]
    }

    // ---- basic state -------------------------------------------------------

    pub fn push_undo(&mut self) {
        if self.undo.last().map_or(false, |s| s.same_as(&self.scene)) {
            return;
        }
        self.undo.push(self.scene.clone());
        if self.undo.len() > 120 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Records an already-applied change in the history (given the previous state).
    pub fn scene_changed_from(&mut self, before: Scene) {
        self.undo.push(before);
        self.redo.clear();
        self.touch();
    }

    pub fn touch(&mut self) {
        self.dirty = true;
        self.modified = true;
    }

    pub fn set_sel(&mut self, ids: Vec<Id>) {
        self.sel = ids;
        self.open_sel = None;
        self.dirty = true;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn say(&mut self, msg: impl Into<String>, error: bool, now: f64) {
        self.toast = Some((msg.into(), now, error));
    }

    /// All parts contained in the current selection.
    pub fn selected_parts(&self) -> Vec<Id> {
        let mut out = Vec::new();
        for id in self.scene.top_level(&self.sel) {
            self.scene.parts_under(id, &mut out);
        }
        out
    }

    fn after_restore(&mut self) {
        let scene = &self.scene;
        self.sel.retain(|id| scene.exists(*id));
        if !scene.exists(self.edit_root) || !matches!(scene.node(self.edit_root).kind, Kind::Model) {
            self.edit_root = ROOT;
        }
        self.modal = None;
        self.follow = None;
        self.check_edit();
        self.drag = Drag::None;
        self.cam_drag = Drag::None;
        self.end_wall();
        self.renaming = None;
        self.hover = None;
        self.hover_open = None;
        if self.selected_opening().is_none() {
            self.open_sel = None;
        }
        self.touch();
    }

    pub fn undo(&mut self) {
        while let Some(s) = self.undo.pop() {
            if s.same_as(&self.scene) {
                continue;
            }
            let old = std::mem::replace(&mut self.scene, s);
            self.after_restore();
            self.select_back(&old);
            self.redo.push(old);
            break;
        }
    }

    fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            let old = std::mem::replace(&mut self.scene, s);
            self.after_restore();
            self.select_back(&old);
            self.undo.push(old);
        }
    }

    /// Undoing a deletion or a cut selects what came back.
    fn select_back(&mut self, old: &Scene) {
        let back = self.scene.new_since(old);
        if !back.is_empty() && self.edit.is_none() {
            self.set_sel(back);
        }
    }

    /// Where new parts are created: inside the model being edited, if any.
    pub fn insert_parent(&self) -> Id {
        if self.scene.exists(self.edit_root) {
            self.edit_root
        } else {
            ROOT
        }
    }

    pub fn reveal(&mut self, id: Id) {
        let mut p = self.scene.node(id).parent;
        while p != ROOT {
            self.expanded.insert(p);
            p = self.scene.node(p).parent;
        }
    }

    // ---- editing actions ---------------------------------------------------

    fn group(&mut self, kind: Kind, name: &str) {
        let tops = self.scene.top_level(&self.sel);
        if tops.is_empty() {
            return;
        }
        self.push_undo();
        let parent = self.scene.node(tops[0]).parent;
        let idx = self.scene.index_in_parent(tops[0]);
        let g = self.scene.add(parent, Some(idx), name, kind);
        for t in tops {
            self.scene.reparent(t, g, None);
        }
        self.expanded.insert(g);
        self.set_sel(vec![g]);
        self.touch();
    }

    fn ungroup(&mut self) {
        let groups: Vec<Id> = self
            .scene
            .top_level(&self.sel)
            .into_iter()
            .filter(|id| self.scene.node(*id).is_container())
            .collect();
        if groups.is_empty() {
            return;
        }
        self.push_undo();
        let mut sel = Vec::new();
        for g in groups {
            if self.edit_root == g {
                self.edit_root = ROOT;
            }
            let parent = self.scene.node(g).parent;
            let idx = self.scene.index_in_parent(g);
            let children = self.scene.node(g).children.clone();
            for (k, c) in children.iter().enumerate() {
                self.scene.reparent(*c, parent, Some(idx + k));
            }
            self.scene.remove(g);
            sel.extend(children);
        }
        self.set_sel(sel);
        self.touch();
    }

    fn delete(&mut self) {
        // With a door or window selected, Delete closes that opening and keeps the wall.
        if self.remove_selected_opening() || self.remove_run_point() {
            return;
        }
        let tops = self.scene.top_level(&self.sel);
        if tops.is_empty() {
            return;
        }
        self.push_undo();
        for t in tops {
            self.scene.remove(t);
        }
        self.sel.clear();
        self.after_restore();
        // Walls that ended against it are whole again.
        self.rejoin_runs(&[]);
    }

    fn duplicate(&mut self) {
        if self.sel.is_empty() || self.edit.is_some() {
            return;
        }
        self.push_undo();
        self.copy_in_place();
    }

    /// Copies the selection right where it is and selects the copies. Whoever
    /// calls it keeps the scene from before for the history.
    pub fn copy_in_place(&mut self) -> bool {
        let tops = self.scene.top_level(&self.sel);
        if tops.is_empty() {
            return false;
        }
        let mut sel = Vec::new();
        for t in tops {
            let tree = self.scene.to_tree(t);
            let parent = self.scene.node(t).parent;
            let idx = self.scene.index_in_parent(t);
            sel.push(self.scene.insert_tree(parent, Some(idx + 1), &tree));
        }
        self.set_sel(sel);
        self.touch();
        self.relist(self.now);
        true
    }

    /// These parts were somewhere else in `before`: they are shown on their way.
    pub fn glide_from(&mut self, before: &Scene, ids: &[Id]) {
        for id in ids.iter().take(400) {
            if let (Some(a), Some(b)) = (before.part(*id), self.scene.part(*id)) {
                let (a, b) = (Pose::of(a), Pose::of(b));
                if a != b {
                    self.fx.glide(*id, a, false);
                }
            }
        }
    }

    fn copy(&mut self, ctx: &egui::Context) {
        let tops = self.scene.top_level(&self.sel);
        if tops.is_empty() {
            return;
        }
        self.clipboard = tops.iter().map(|t| self.scene.to_tree(*t)).collect();
        // Makes sure the system generates the paste event later.
        ctx.copy_text(trf!("Greybox: {} item(s)", "Greybox: {} item(ns)", self.clipboard.len()));
    }

    fn paste(&mut self) {
        if self.clipboard.is_empty() {
            return;
        }
        self.push_undo();
        let parent = self.insert_parent();
        let trees = self.clipboard.clone();
        let sel = trees.iter().map(|t| self.scene.insert_tree(parent, None, t)).collect();
        self.set_sel(sel);
        self.touch();
    }

    fn select_all(&mut self) {
        let root = self.insert_parent();
        let ids = self
            .scene
            .node(root)
            .children
            .iter()
            .copied()
            .filter(|c| {
                let n = self.scene.node(*c);
                n.visible && !n.locked
            })
            .collect();
        self.set_sel(ids);
    }

    /// Unions the parts (and subtracts the negative ones), keeping the sources so they can be separated later.
    pub fn merge_nodes(&mut self, tops: &[Id]) -> Result<Id, &'static str> {
        let trees: Vec<Tree> = tops.iter().map(|t| self.scene.to_tree(*t)).collect();
        let mut count = 0;
        for t in &trees {
            t.each_part(&mut |_| count += 1);
        }
        if count < 2 {
            return Err(tr!(
                "Select at least two parts, at least one of them not negative.",
                "Selecione pelo menos duas peças, sendo uma delas não negativa.",
            ));
        }
        let part = merge_trees(&trees)?;
        let first = tops[0];
        let first_node = self.scene.node(first);
        let name = match &first_node.kind {
            Kind::Part(p) if !p.negative => first_node.name.clone(),
            _ => tr!("Union", "União").to_string(),
        };
        let parent = first_node.parent;
        let idx = self.scene.index_in_parent(first);
        let id = self.scene.add(parent, Some(idx), &name, Kind::Part(part));
        for t in tops {
            self.scene.remove(*t);
        }
        Ok(id)
    }

    fn union(&mut self, now: f64) {
        let tops = self.scene.top_level(&self.sel);
        let before = self.scene.clone();
        match self.merge_nodes(&tops) {
            Ok(id) => {
                self.undo.push(before);
                self.redo.clear();
                self.sel = vec![id];
                self.after_restore();
            }
            Err(e) => self.say(e, true, now),
        }
    }

    /// One-click cut: the selected part bites its shape out of every part it
    /// runs into. With several selected, the last one picked cuts the others.
    fn subtract(&mut self, now: f64) {
        let tops = self.scene.top_level(&self.sel);
        let Some((&cutter, rest)) = tops.split_last() else {
            self.say(tr!("Select the part that will do the cutting.", "Selecione a peça que vai cortar."), true, now);
            return;
        };
        let mut ids = Vec::new();
        self.scene.parts_under(cutter, &mut ids);
        let cutters: Vec<(String, Part)> = ids.iter().map(|id| (self.scene.node(*id).name.clone(), Part { negative: true, ..self.scene.part(*id).unwrap().clone() })).collect();
        let hits = |p: &Part| !p.negative && cutters.iter().any(|(_, c)| boxes_overlap(p, c));
        let targets: Vec<Id> = if rest.is_empty() {
            self.flat.iter().filter(|f| f.pickable && !f.selected).map(|f| f.id).filter(|id| self.scene.part(*id).map_or(false, hits)).collect()
        } else {
            let mut t = Vec::new();
            for top in rest {
                self.scene.parts_under(*top, &mut t);
            }
            t.retain(|id| self.scene.part(*id).map_or(false, hits));
            t
        };
        if targets.is_empty() {
            self.say(
                tr!("That part does not run into any other. Move it into the part you want to cut.", "Essa peça não atravessa nenhuma outra. Coloque-a dentro da peça que quer recortar."),
                true,
                now,
            );
            return;
        }
        let before = self.scene.clone();
        let mut cut = Vec::new();
        for id in targets {
            let part = self.scene.part(id).unwrap().clone();
            let mut trees = self.sources_of(id).unwrap_or_default();
            trees.extend(cutters.iter().filter(|(_, c)| boxes_overlap(&part, c)).map(|(name, c)| Tree::part(name, c.clone())));
            // Fails when nothing would be left of the part: that one stays as it was.
            if self.set_union_sources(id, trees).is_ok() {
                cut.push(id);
            }
        }
        if cut.is_empty() {
            self.say(tr!("Nothing would be left of the part.", "Não sobraria nada da peça."), true, now);
            return;
        }
        self.scene.remove(cutter);
        self.undo.push(before);
        self.redo.clear();
        let n = cut.len();
        self.sel = cut;
        self.after_restore();
        self.say(if n == 1 { tr!("Cut 1 part. Drag the hole to move it.", "1 peça recortada. Arraste o buraco para mover.").to_string() } else { trf!("Cut {n} parts. Drag a hole to move it.", "{n} peças recortadas. Arraste um buraco para mover.") }, false, now);
    }

    /// Opens a union up: its parts come back as a model that is edited as
    /// usual, and they are joined again when the user leaves it.
    fn edit_union(&mut self, id: Id) {
        let Some(u) = self.scene.part(id).filter(|p| p.merged.is_some() && !p.negative).cloned() else { return };
        self.push_undo();
        let node = self.scene.node(id);
        let (name, parent, visible, locked) = (node.name.clone(), node.parent, node.visible, node.locked);
        let idx = self.scene.index_in_parent(id);
        let model = self.scene.add(parent, Some(idx), &name, Kind::Model);
        let n = self.scene.node_mut(model);
        (n.fused, n.visible, n.locked) = (true, visible, locked);
        for mut t in union_sources(&u) {
            // The union may have been recolored since it was made.
            t.each_part_mut(&mut |p| {
                if !p.negative {
                    p.paint_like(&u);
                }
            });
            self.scene.insert_tree(model, None, &t);
        }
        self.scene.remove(id);
        self.exit_edit();
        self.edit_root = model;
        self.expanded.insert(model);
        self.reveal(model);
        self.set_sel(Vec::new());
        self.touch();
    }

    /// Joins again the unions that were opened for editing and then left.
    pub fn close_unions(&mut self, models: &[Id], now: f64) {
        for &m in models {
            let Some(node) = self.scene.get(m) else { continue };
            let (name, parent, visible, locked) = (node.name.clone(), node.parent, node.visible, node.locked);
            let idx = self.scene.index_in_parent(m);
            let trees: Vec<Tree> = node.children.iter().map(|c| self.scene.to_tree(*c)).collect();
            let part = match trees.as_slice() {
                [] => None,
                // A single plain part left: no union needed.
                [Tree { kind: Kind::Part(p), .. }] if !p.negative => Some(p.clone()),
                _ => match merge_trees(&trees) {
                    Ok(p) => Some(p),
                    Err(e) => {
                        // Cannot be joined (only cutting parts left, for example): it stays a model.
                        self.scene.node_mut(m).fused = false;
                        self.say(e, true, now);
                        continue;
                    }
                },
            };
            let at = self.sel.iter().position(|s| *s == m);
            self.scene.remove(m);
            if let Some(p) = part {
                let id = self.scene.add(parent, Some(idx), &name, Kind::Part(p));
                let n = self.scene.node_mut(id);
                (n.visible, n.locked) = (visible, locked);
                if let Some(i) = at {
                    self.sel[i] = id;
                }
            }
        }
        let scene = &self.scene;
        self.sel.retain(|id| scene.exists(*id));
        self.dirty = true;
    }

    fn separate(&mut self, now: f64) {
        let merged: Vec<Id> = self
            .scene
            .top_level(&self.sel)
            .into_iter()
            .filter(|id| self.scene.part(*id).map_or(false, |p| p.merged.is_some()))
            .collect();
        if merged.is_empty() {
            self.say(tr!("Select a union to separate.", "Selecione uma união para separar."), true, now);
            return;
        }
        self.push_undo();
        let mut sel = Vec::new();
        for id in merged {
            let u = self.scene.part(id).unwrap().clone();
            let m = u.merged.clone().unwrap();
            let s = u.size / m.size0;
            let parent = self.scene.node(id).parent;
            let idx = self.scene.index_in_parent(id);
            for (k, src) in m.sources.iter().enumerate() {
                let mut t = src.clone();
                t.each_part_mut(&mut |p| place_source(p, &u, s));
                sel.push(self.scene.insert_tree(parent, Some(idx + k), &t));
            }
            self.scene.remove(id);
        }
        self.sel = sel;
        self.after_restore();
    }

    /// Rotates the selection around its center.
    pub fn rotate_sel(&mut self, q: Quat) {
        let parts = self.selected_parts();
        let Some((lo, hi)) = self.scene.bounds(&parts) else { return };
        let c = (lo + hi) * 0.5;
        let before = self.scene.clone();
        self.push_undo();
        for id in &parts {
            if let Some(p) = self.scene.part_mut(*id) {
                p.pos = c + q * (p.pos - c);
                p.rot = (q * p.rot).normalize();
            }
        }
        self.glide_from(&before, &parts);
        self.again = Some(crate::modal::Again::Turn(q, false));
        self.touch();
    }

    /// Brings the selection (or everything) close enough to fill the view.
    fn focus(&mut self) {
        let mut parts = self.selected_parts();
        if parts.is_empty() {
            self.scene.parts_under(ROOT, &mut parts);
        }
        // With a door or window picked, that is what one wants to see.
        let bounds = match self.selected_opening() {
            Some((_, _, neg)) => Some(neg.aabb()),
            None => self.scene.bounds(&parts),
        };
        if let Some((lo, hi)) = bounds {
            let to = self.cam.framed(lo, hi, self.aspect);
            self.fly = None;
            if self.cfg.effects {
                self.fly = Some(crate::camera::Fly::new(&self.cam, to, self.now, self.cfg.anim_len()));
                self.want_frame = true;
            } else {
                self.cam.go(to);
            }
        }
    }

    fn enter_model(&mut self, id: Id) {
        if self.scene.part(id).map_or(false, |p| p.merged.is_some()) {
            self.edit_union(id);
        } else if self.scene.get(id).map_or(false, |n| matches!(n.kind, Kind::Model)) {
            self.exit_edit();
            self.edit_root = id;
            self.expanded.insert(id);
            self.reveal(id);
            self.set_sel(Vec::new());
        }
    }

    fn exit_model(&mut self) {
        if self.edit_root == ROOT {
            return;
        }
        let model = self.edit_root;
        // Go up one level: to the parent model, if any.
        let mut p = self.scene.get(model).map_or(ROOT, |n| n.parent);
        while p != ROOT && !matches!(self.scene.node(p).kind, Kind::Model) {
            p = self.scene.node(p).parent;
        }
        self.edit_root = p;
        self.set_sel(if self.scene.exists(model) { vec![model] } else { Vec::new() });
    }

    /// Esc: cancels whatever is in progress, one level at a time.
    pub fn escape(&mut self) {
        if self.modal.is_some() {
            self.modal_cancel();
        } else if self.palette.is_some() {
            self.palette = None;
        } else if self.settings.is_some() {
            self.settings = None;
        } else if self.ambience.is_some() {
            self.ambience = None;
        } else if self.mat_dlg.is_some() {
            self.mat_dlg = None;
        } else if self.show_help {
            self.show_help = false;
        } else if self.export_dlg.is_some() {
            self.export_dlg = None;
        } else if !matches!(self.drag, Drag::None) {
            self.drop_drag();
        } else if self.laying.is_some() {
            self.end_wall();
        } else if self.tool == Tool::Ruler && self.ruler.cancel() {
            // Only the measure that was being made.
        } else if self.picked_point().is_some() {
            self.run_pt = None;
        } else if self.open_sel.is_some() {
            self.open_sel = None;
        } else if self.edit.as_ref().map_or(false, |e| e.count() > 0) {
            // First what is picked in the mesh, then the mesh itself.
            self.mesh_select(Some(false));
        } else if self.edit.is_some() {
            self.exit_edit();
        } else if self.tool != Tool::Select {
            self.tool = Tool::Select;
        } else if self.library {
            self.library = false;
        } else if !self.sel.is_empty() {
            self.set_sel(Vec::new());
        } else if self.edit_root != ROOT {
            self.exit_model();
        }
    }

    /// Is the (configurable) height adjustment key held down?
    pub fn lift_down(&self, m: egui::Modifiers) -> bool {
        match self.cfg.lift_key.as_str() {
            "Shift" => m.shift,
            "Alt" => m.alt,
            _ => m.ctrl || m.command,
        }
    }

    pub fn save_keys(&mut self) {
        self.cfg.keys = self.keys.overrides();
        self.cfg.save();
    }

    // ---- presets -----------------------------------------------------------

    /// Stores the current selection as a new preset.
    fn save_preset(&mut self, now: f64) {
        let tops = self.scene.top_level(&self.sel);
        if tops.is_empty() {
            self.say(
                tr!("Select the parts or the model you want to save as a preset.", "Selecione as peças ou o modelo que quer guardar como preset."),
                true,
                now,
            );
            return;
        }
        let name = if tops.len() == 1 { self.scene.node(tops[0]).name.clone() } else { trf!("Preset {}", "Preset {}", self.presets.len() + 1) };
        let trees = tops.iter().map(|t| self.scene.to_tree(*t)).collect();
        match Preset::from_trees(&name, trees) {
            Some(p) => {
                self.presets.push(p);
                self.preset_sel = Some(self.presets.len() - 1);
                self.library = true;
                presets::save(&self.presets);
                self.say(
                    trf!(
                        "Preset \"{name}\" saved · pick it in the library and click in the scene to place it",
                        "Preset \"{name}\" salvo · escolha-o na biblioteca e clique na cena para colocar"
                    ),
                    false,
                    now,
                );
            }
            None => self.say(tr!("The selection has no parts to save.", "A seleção não tem peças para guardar."), true, now),
        }
    }

    /// Replaces a preset's contents with the current selection, keeping its name and variations.
    pub fn update_preset(&mut self, i: usize, now: f64) {
        let tops = self.scene.top_level(&self.sel);
        let trees: Vec<Tree> = tops.iter().map(|t| self.scene.to_tree(*t)).collect();
        let Some(old) = self.presets.get(i) else { return };
        match Preset::from_trees(&old.name, trees) {
            Some(mut p) => {
                p.rand = old.rand.clone();
                self.presets[i] = p;
                presets::save(&self.presets);
                self.say(tr!("Preset updated with the selection", "Preset atualizado com a seleção"), false, now);
            }
            None => self.say(
                tr!("Select the parts that will replace the preset's contents.", "Selecione as peças que vão substituir o conteúdo do preset."),
                true,
                now,
            ),
        }
    }

    pub fn delete_preset(&mut self, i: usize) {
        if i >= self.presets.len() {
            return;
        }
        self.presets.remove(i);
        self.preset_sel = match self.preset_sel {
            Some(s) if s == i => None,
            Some(s) if s > i => Some(s - 1),
            other => other,
        };
        let names: Vec<&str> = self.presets.iter().map(|p| p.name.as_str()).collect();
        self.cfg.brush.palette.retain(|p| names.contains(&p.0.as_str()));
        if self.preset_sel.is_none() && self.tool == Tool::Stamp {
            self.tool = Tool::Select;
        }
        presets::save(&self.presets);
    }

    pub fn reroll_stamp(&mut self) {
        self.stamp_seed = presets::next_seed(self.stamp_seed);
    }

    pub fn set_tool(&mut self, t: Tool) {
        if t == Tool::Brush {
            self.library = self.library && self.cfg.brush.palette.is_empty();
        }
        if t.is_layout() {
            self.exit_edit();
        }
        self.end_wall();
        self.drop_drag();
        self.tool = t;
    }

    /// Abandons whatever the mouse was doing: what it was moving goes back to
    /// where it was.
    pub fn drop_drag(&mut self) {
        self.follow = None;
        self.lift = None;
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Draw { rise: Some(r), .. } => *self.height_of(self.tool) = r.was,
            Drag::Opening { before, .. } | Drag::WallEnd { before, pushed: true, .. } => {
                self.scene = before;
                self.dirty = true;
            }
            Drag::OpenSize(d) => self.unsize(*d),
            Drag::RunPoint(d) if d.pushed => {
                self.scene = d.mv.before;
                self.dirty = true;
            }
            Drag::Brush(s) => {
                self.scene = s.before();
                self.dirty = true;
            }
            d @ (Drag::Free { .. } | Drag::Axis(_)) if d.changed() => {
                if let Some(s) = self.undo.pop() {
                    let now = std::mem::replace(&mut self.scene, s);
                    let scene = &self.scene;
                    self.sel.retain(|s| scene.exists(*s));
                    let ids = self.selected_parts();
                    self.fx.let_go();
                    self.glide_from(&now, &ids);
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    // ---- files -------------------------------------------------------------

    fn reset_scene(&mut self, scene: Scene) {
        self.scene = scene;
        self.undo.clear();
        self.redo.clear();
        self.sel.clear();
        self.edit_root = ROOT;
        self.edit = None;
        self.expanded.clear();
        self.after_restore();
        self.modified = false;
        self.fx.clear();
        self.feel.settle();
    }

    fn load_demo(&mut self) {
        let mut scene = Scene::new();
        for t in layout::demo() {
            scene.insert_tree(ROOT, None, &t);
        }
        self.reset_scene(scene);
        self.path = None;
        self.cam = Camera::new();
        self.cam.pos = Vec3::new(40.0, 36.0, 52.0);
        self.cam.yaw = -0.68;
        self.cam.pitch = -0.52;
    }

    fn load(&mut self, path: &Path, now: f64) {
        let res = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| FileDoc::read(&b).map_err(|e| e.to_string()));
        match res {
            Ok(doc) => {
                self.mats.unpack(doc.materials);
                let mut scene = Scene::new();
                for t in &doc.root {
                    scene.insert_tree(ROOT, None, t);
                }
                self.reset_scene(scene);
                self.path = Some(path.to_path_buf());
                self.focus();
            }
            Err(e) => self.say(trf!("Could not open the file: {e}", "Não foi possível abrir o arquivo: {e}"), true, now),
        }
    }

    /// Files dropped on the window: into an empty scene the first one opens as
    /// the project; otherwise each one is added to the scene as a folder.
    fn drop_files(&mut self, ctx: &egui::Context, now: f64) {
        let (dropped, hovering) = ctx.input(|i| (i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>(), !i.raw.hovered_files.is_empty()));
        if hovering {
            let rect = ctx.screen_rect();
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop_overlay")));
            p.rect_filled(rect, 0.0, egui::Color32::from_black_alpha(140));
            p.text(rect.center(), egui::Align2::CENTER_CENTER, tr!("Drop models (.glb, .fbx, .obj, .blend, .stl), images for a material or .greybox files", "Solte modelos (.glb, .fbx, .obj, .blend, .stl), imagens para um material ou arquivos .greybox"), egui::FontId::proportional(22.0), egui::Color32::WHITE);
        }
        if dropped.is_empty() {
            return;
        }
        let (images, dropped): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| materials::is_image(p));
        if !images.is_empty() {
            self.import_images(images, now);
        }
        let (models, dropped): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| crate::models::is_model(p));
        if !models.is_empty() {
            let at = self.landing(ctx, true);
            self.import_models(models, crate::import::Goal::Place(at), ctx, now);
        }
        let (maps, others): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("greybox")));
        if !others.is_empty() {
            self.say(tr!("This kind of file cannot be opened: use .glb, .gltf, .fbx, .obj, .blend, .stl, images or .greybox", "Esse tipo de arquivo não abre aqui: use .glb, .gltf, .fbx, .obj, .blend, .stl, imagens ou .greybox"), true, now);
        }
        let mut maps = maps.into_iter();
        if self.scene.count_parts() == 0 && !self.modified {
            if let Some(first) = maps.next() {
                self.load(&first, now);
            }
        }
        let mut added = Vec::new();
        for path in maps {
            let res = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| FileDoc::read(&b).map_err(|e| e.to_string()));
            match res {
                Ok(doc) => {
                    self.mats.unpack(doc.materials);
                    if added.is_empty() {
                        self.push_undo();
                    }
                    let name = path.file_stem().map_or_else(|| "Map".to_string(), |s| s.to_string_lossy().to_string());
                    let folder = self.scene.add(ROOT, None, &name, Kind::Folder);
                    for t in &doc.root {
                        self.scene.insert_tree(folder, None, t);
                    }
                    added.push(folder);
                }
                Err(e) => self.say(trf!("Could not open the file: {e}", "Não foi possível abrir o arquivo: {e}"), true, now),
            }
        }
        if !added.is_empty() {
            let n = added.len();
            self.set_sel(added);
            self.touch();
            self.focus();
            self.say(trf!("{n} map(s) added to the scene", "{n} mapa(s) montado(s) na cena"), false, now);
        }
        ctx.request_repaint();
    }

    fn save(&mut self, path: &Path, now: f64) {
        let root = self.scene.to_tree(ROOT).children;
        let materials = self.mats.pack(&used_materials(&root));
        let doc = FileDoc { greybox: 1, root, materials };
        let res = crate::mesh::shared::file(|| serde_json::to_vec(&doc)).map_err(|e| e.to_string()).and_then(|b| std::fs::write(path, b).map_err(|e| e.to_string()));
        match res {
            Ok(()) => {
                self.path = Some(path.to_path_buf());
                self.modified = false;
                self.say(tr!("Project saved", "Projeto salvo"), false, now);
            }
            Err(e) => self.say(trf!("Could not save: {e}", "Não foi possível salvar: {e}"), true, now),
        }
    }

    pub fn ask(&mut self, ctx: &egui::Context, what: Ask) {
        if self.dialog.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let dir = self.path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let stem = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| tr!("map", "mapa").to_string());
        let filter = tr!("Greybox project", "Projeto Greybox");
        let (open_title, save_title, export_title) =
            (tr!("Open project", "Abrir projeto"), tr!("Save project", "Salvar projeto"), tr!("Export", "Exportar"));
        let each_title = tr!("Choose where to put the folder with the models", "Escolha onde fica a pasta com os modelos");
        let (model_filter, model_title) = (tr!("3D models", "Modelos 3D"), tr!("Choose the model", "Escolha o modelo"));
        let (image_filter, images_title) = (tr!("Images", "Imagens"), tr!("Images of the material", "Imagens do material"));
        // Images are somewhere else than the project, most of the time.
        let dir = dir.filter(|_| !matches!(what, Ask::Images | Ask::ImageFolder | Ask::Map(..) | Ask::Model(_)));
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new();
            if let Some(dir) = dir {
                d = d.set_directory(dir);
            }
            let res = match what {
                Ask::Open => d.add_filter(filter, &["greybox"]).set_title(open_title).pick_file(),
                Ask::Save => d
                    .add_filter(filter, &["greybox"])
                    .set_file_name(format!("{stem}.greybox"))
                    .set_title(save_title)
                    .save_file(),
                Ask::Export(f) => d
                    .add_filter(f.label(), &[f.ext()])
                    .set_file_name(format!("{stem}.{}", f.ext()))
                    .set_title(export_title)
                    .save_file(),
                Ask::ExportEach(_) => d.set_title(each_title).pick_folder(),
                Ask::Images => {
                    let _ = tx.send((what, d.add_filter(image_filter, &materials::IMAGES).set_title(images_title).pick_files().unwrap_or_default()));
                    ctx.request_repaint();
                    return;
                }
                Ask::Model(crate::import::Goal::Place(_)) => {
                    let _ = tx.send((what, d.add_filter(model_filter, &crate::models::KINDS).set_title(model_title).pick_files().unwrap_or_default()));
                    ctx.request_repaint();
                    return;
                }
                Ask::Model(_) => d.add_filter(model_filter, &crate::models::KINDS).set_title(model_title).pick_file(),
                Ask::ImageFolder => d.set_title(images_title).pick_folder(),
                Ask::Map(..) => d.add_filter(image_filter, &materials::IMAGES).set_title(images_title).pick_file(),
            };
            let _ = tx.send((what, res.into_iter().collect()));
            ctx.request_repaint();
        });
        self.dialog = Some(rx);
    }

    /// Saves the project and goes on with what was waiting for it. A project
    /// that has no file yet asks for its name and place first; giving up on
    /// that, or an error, leaves everything as it is.
    pub fn save_then(&mut self, c: Confirm, ctx: &egui::Context, now: f64) {
        self.after_save = Some(c);
        match self.path.clone() {
            Some(p) => {
                self.save(&p, now);
                self.saved(ctx);
            }
            None => self.ask(ctx, Ask::Save),
        }
    }

    fn saved(&mut self, ctx: &egui::Context) {
        if let Some(c) = self.after_save.take().filter(|_| !self.modified) {
            self.confirmed(c, ctx);
        }
    }

    fn poll_dialog(&mut self, ctx: &egui::Context, now: f64) {
        let Some(rx) = &self.dialog else { return };
        let Ok((what, mut paths)) = rx.try_recv() else { return };
        self.dialog = None;
        if paths.is_empty() {
            self.after_save = None;
            return;
        }
        let mut path = paths[0].clone();
        match what {
            Ask::Images => {
                self.import_images(std::mem::take(&mut paths), now);
            }
            Ask::ImageFolder => {
                let mut files: Vec<PathBuf> = std::fs::read_dir(&path).map(|d| d.flatten().map(|e| e.path()).filter(|p| materials::is_image(p)).collect()).unwrap_or_default();
                files.sort();
                if files.is_empty() {
                    self.say(tr!("There are no images in that folder.", "Não há imagens nessa pasta."), true, now);
                } else {
                    self.import_images(files, now);
                }
            }
            Ask::Map(slot, s) => self.put_map(slot, s, path, now),
            Ask::Model(goal) => self.import_models(std::mem::take(&mut paths), goal, ctx, now),
            Ask::Open => self.load(&path, now),
            Ask::Save => {
                if path.extension().is_none() {
                    path.set_extension("greybox");
                }
                self.save(&path, now);
                self.saved(ctx);
            }
            Ask::Export(fmt) => {
                if path.extension().is_none() {
                    path.set_extension(fmt.ext());
                }
                let trees = std::mem::take(&mut self.export_trees);
                let rbx = export::Rbx { texture: &self.cfg.rbx_texture, materials: self.cfg.rbx_materials };
                let res = export::export(&trees, &path, fmt, self.export_scale, rbx, &self.mats);
                self.exported(&path, res, now);
            }
            Ask::ExportEach(fmt) => {
                // A folder of its own, so the files do not mix with others.
                let stem = self.path.as_ref().and_then(|p| p.file_stem()).map_or(tr!("map", "mapa").to_string(), |s| s.to_string_lossy().to_string());
                let dir = path.join(format!("{stem}-{}", fmt.ext()));
                let trees = std::mem::take(&mut self.export_trees);
                let res = export::export_each(&trees, &dir, fmt, self.export_scale, &self.mats);
                self.exported(&dir, res, now);
            }
        }
    }

    fn exported(&mut self, to: &Path, res: Result<String, String>, now: f64) {
        match res {
            Ok(msg) => self.say(trf!("Exported to {} · {msg}", "Exportado para {} · {msg}", to.display()), false, now),
            Err(e) => self.say(e, true, now),
        }
    }

    pub fn start_export(&mut self, ctx: &egui::Context, dlg: &ExportDlg) {
        self.cfg.save();
        self.export_trees = if dlg.only_selection {
            self.scene.top_level(&self.sel).iter().map(|t| self.scene.to_tree(*t)).collect()
        } else {
            self.scene.to_tree(ROOT).children
        };
        let rbxm = dlg.format == export::Format::Rbxm;
        self.export_scale = if rbxm { 1.0 } else { dlg.scale.max(1e-4) };
        self.ask(ctx, if self.cfg.export_each && !rbxm { Ask::ExportEach(dlg.format) } else { Ask::Export(dlg.format) });
    }

    /// Actions that discard the scene ask for confirmation if there are unsaved changes.
    fn guarded(&mut self, c: Confirm, ctx: &egui::Context) {
        if self.modified && self.scene.count_parts() > 0 {
            self.confirm = Some(c);
        } else {
            self.confirmed(c, ctx);
        }
    }

    pub fn confirmed(&mut self, c: Confirm, ctx: &egui::Context) {
        match c {
            Confirm::New => {
                self.reset_scene(Scene::new());
                self.path = None;
            }
            Confirm::Open => self.ask(ctx, Ask::Open),
            Confirm::Demo => self.load_demo(),
            Confirm::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn act(&mut self, a: Act, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let before = self.scene.clone();
        self.act_now(a, ctx, now);
        self.answer(a, &before, now);
    }

    fn act_now(&mut self, a: Act, ctx: &egui::Context, now: f64) {
        match a {
            Act::New => self.guarded(Confirm::New, ctx),
            Act::Open => self.guarded(Confirm::Open, ctx),
            Act::Demo => self.guarded(Confirm::Demo, ctx),
            Act::Quit => self.guarded(Confirm::Quit, ctx),
            Act::Save => match self.path.clone() {
                Some(p) => self.save(&p, now),
                None => self.ask(ctx, Ask::Save),
            },
            Act::SaveAs => self.ask(ctx, Ask::Save),
            Act::Export => {
                if self.export_dlg.is_none() {
                    self.export_dlg = Some(ExportDlg { format: export::Format::Fbx, scale: 1.0, only_selection: false });
                }
            }
            // What is being drawn is not there yet: it is what goes away.
            Act::Undo if matches!(self.drag, Drag::Draw { .. }) => self.drop_drag(),
            Act::Undo => {
                self.lift = None;
                self.undo()
            }
            Act::Redo => self.redo(),
            Act::Cut => {
                self.copy(ctx);
                self.delete();
            }
            Act::Copy => self.copy(ctx),
            Act::Paste => self.paste(),
            Act::Duplicate => self.duplicate(),
            Act::Delete => self.delete(),
            Act::SelectAll if self.edit.is_some() => self.mesh_select(Some(true)),
            Act::SelectAll => self.select_all(),
            Act::GroupModel => self.group(Kind::Model, tr!("Model", "Modelo")),
            Act::GroupFolder => self.group(Kind::Folder, tr!("Folder", "Pasta")),
            Act::Ungroup => self.ungroup(),
            Act::Union => self.union(now),
            Act::Subtract => self.subtract(now),
            Act::Negate => self.negate(now),
            Act::Separate => self.separate(now),
            Act::Focus => self.focus(),
            // Not in the middle of dragging something.
            Act::EditMesh if !matches!(self.drag, Drag::None) => {}
            Act::EditMesh => self.toggle_edit_mesh(now),
            Act::EnterModel(id) => self.enter_model(id),
            Act::ExitModel => self.exit_model(),
            Act::Rename(id) => {
                if self.scene.exists(id) && id != ROOT {
                    self.reveal(id);
                    let ids = if self.sel.contains(&id) {
                        self.sel.iter().copied().filter(|s| *s != ROOT && self.scene.exists(*s)).collect()
                    } else {
                        vec![id]
                    };
                    self.renaming = Some(Rename { id, ids, text: self.scene.node(id).name.clone(), focus: true });
                }
            }
            Act::RotateY => self.rotate_sel(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            Act::Tilt => self.rotate_sel(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            Act::Tool(Tool::Brush) => self.pick_brush(now),
            Act::Tool(t) => self.set_tool(t),
            Act::View(v) => self.cam.set_view(v),
            Act::Theme(i) => {
                self.theme = i.min(theme::THEMES.len() - 1);
                self.cfg.theme = self.theme().name.to_string();
                theme::apply(ctx, self.theme());
                self.cfg.save();
            }
            Act::Help => self.show_help = !self.show_help,
            Act::Settings => {
                self.settings = match self.settings.take() {
                    Some(_) => None,
                    None => Some(SettingsDlg { tab: 0, capture: None, note: String::new(), filter: String::new() }),
                }
            }
            Act::SavePreset => self.save_preset(now),
            Act::Stamp(i) => {
                if i < self.presets.len() {
                    self.preset_sel = Some(i);
                    self.stamp_yaw = 0;
                    self.reroll_stamp();
                    self.set_tool(Tool::Stamp);
                }
            }
            Act::Shade(s) => {
                if self.shade != Shade::XRay {
                    self.prev_shade = self.shade;
                }
                self.shade = s;
                self.cfg.shade = s.id().into();
                self.cfg.save();
            }
            Act::Weather(w) => {
                self.cfg.weather_on = w.is_some();
                if let Some(w) = w.and_then(|i| WEATHERS.get(i)) {
                    self.cfg.weather = w.id.into();
                }
                self.cfg.save();
            }
            Act::Ambience(tab) => {
                self.ambience = if self.ambience == Some(tab) { None } else { Some(tab) };
                if self.ambience.is_some() {
                    // The folder may have new files in it.
                    self.refresh_music();
                }
            }
            Act::Library => self.library = !self.library,
            Act::Do(c) => self.do_cmd(c, ctx, now),
            Act::Flip(o) => {
                let on = self.opt_mut(o);
                *on = !*on;
                let on = *on;
                self.fx.on = self.cfg.effects;
                self.cfg.save();
                self.say(format!("{} · {}", o.name(), if on { tr!("on", "ligado") } else { tr!("off", "desligado") }), false, now);
                self.sound(crate::audio::Sfx::Swap, if on { 1.1 } else { 0.9 });
            }
        }
    }

    pub fn opt_mut(&mut self, o: Opt) -> &mut bool {
        let c = &mut self.cfg;
        match o {
            Opt::Grid => &mut c.move_snap_on,
            Opt::Guides => &mut c.guides,
            Opt::Vertex => &mut c.snap_vertex,
            Opt::Collide => &mut c.collide,
            Opt::Merge => &mut c.auto_merge,
            Opt::Surface => &mut c.follow_surface,
            Opt::Cut => &mut c.cut_mode,
            Opt::Local => &mut c.axis_local,
            Opt::Stats => &mut c.show_stats,
            Opt::Hints => &mut c.show_hints,
            Opt::Effects => &mut c.effects,
            Opt::Particles => &mut c.particles,
        }
    }

    /// The commands that only exist as commands.
    fn do_cmd(&mut self, c: Cmd, ctx: &egui::Context, now: f64) {
        use crate::audio::Sfx;
        use crate::wheel::Menu;
        let screen = ctx.screen_rect();
        let at = if screen.contains(self.mouse) { self.mouse } else { screen.center() };
        match c {
            Cmd::Do(op) | Cmd::InMesh(op) => {
                self.begin(op, now);
            }
            Cmd::CopyMove => self.duplicate_move(now),
            Cmd::Repeat => self.repeat_last(now),
            Cmd::Mesh(op) => self.mesh_op(op, now),
            Cmd::SelectNone if self.edit.is_some() => self.mesh_select(Some(false)),
            Cmd::SelectNone => self.set_sel(Vec::new()),
            Cmd::Invert if self.edit.is_some() => self.mesh_select(None),
            Cmd::Invert => {
                let old = std::mem::take(&mut self.sel);
                self.select_all();
                self.sel.retain(|s| !old.contains(s));
            }
            Cmd::Hide => {
                let ids = self.selected_parts();
                if ids.is_empty() {
                    return;
                }
                self.exit_edit();
                self.push_undo();
                let gone = ids.iter().filter_map(|id| self.scene.part(*id).cloned()).collect();
                for id in self.sel.clone() {
                    self.scene.node_mut(id).visible = false;
                }
                self.fx.removed(gone, now);
                self.set_sel(Vec::new());
                self.touch();
                self.sound(Sfx::Deselect, 1.0);
            }
            Cmd::HideRest => {
                let keep: HashSet<Id> = self.selected_parts().into_iter().collect();
                if keep.is_empty() {
                    return;
                }
                let gone: Vec<Id> = self.flat.iter().filter(|f| !keep.contains(&f.id)).map(|f| f.id).collect();
                self.push_undo();
                let ghosts = gone.iter().filter_map(|id| self.scene.part(*id).cloned()).collect();
                for id in gone {
                    self.scene.node_mut(id).visible = false;
                }
                self.fx.removed(ghosts, now);
                self.touch();
                self.sound(Sfx::Deselect, 1.0);
            }
            Cmd::ShowAll => {
                let before: HashSet<Id> = self.flat.iter().map(|f| f.id).collect();
                let hidden = self.scene.hidden();
                if hidden.is_empty() {
                    self.say(tr!("Nothing is hidden.", "Nada está escondido."), false, now);
                    return;
                }
                self.push_undo();
                for id in hidden {
                    self.scene.node_mut(id).visible = true;
                }
                self.touch();
                self.relist(now);
                let came: Vec<(Id, Part)> = self.flat.iter().filter(|f| !before.contains(&f.id)).filter_map(|f| self.scene.part(f.id).map(|p| (f.id, p.clone()))).collect();
                self.fx.popped(&came, now);
                self.sound(Sfx::Select, 1.0);
            }
            Cmd::Nudge(axis, plus) => self.nudge(axis, plus, now),
            Cmd::DropDown => self.drop_down(now),
            Cmd::Import => {
                let at = self.landing(ctx, false);
                self.ask(ctx, Ask::Model(crate::import::Goal::Place(at)));
            }
            Cmd::Replace => self.ask_replacement(ctx, now),
            Cmd::GridUp | Cmd::GridDown if self.tool == Tool::Brush => self.brush_density(c == Cmd::GridUp, now),
            Cmd::GridUp | Cmd::GridDown => {
                const STEPS: [f32; 9] = [0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
                let s = self.cfg.move_snap;
                let new = if c == Cmd::GridUp { STEPS.iter().find(|x| **x > s + 1e-3) } else { STEPS.iter().rev().find(|x| **x < s - 1e-3) };
                if let Some(n) = new {
                    self.cfg.move_snap = *n;
                }
                self.cfg.save();
                self.say(trf!("Grid: {} studs", "Grade: {} studs", self.cfg.move_snap), false, now);
                self.sound(Sfx::Step, 1.0);
            }
            Cmd::XRay => self.acts.push(Act::Shade(if self.shade == Shade::XRay { self.prev_shade } else { Shade::XRay })),
            Cmd::FullScreen => {
                let on = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!on));
            }
            Cmd::Search => self.palette = if self.palette.is_some() { None } else { Some(Default::default()) },
            Cmd::ToolWheel => self.open_wheel(Menu::Tools, at, None, screen, now),
            Cmd::AddMenu => self.open_wheel(Menu::Build, at, None, screen, now),
            Cmd::SnapMenu => self.open_wheel(Menu::Snap, at, None, screen, now),
            Cmd::MergeMenu => self.open_wheel(Menu::MeshMerge, at, None, screen, now),
            Cmd::DeleteMenu => self.open_wheel(Menu::MeshDelete, at, None, screen, now),
            _ => {}
        }
    }

    /// One step with the arrow keys, as seen on the screen.
    fn nudge(&mut self, axis: u8, plus: bool, now: f64) {
        let step = if self.cfg.move_snap_on { self.cfg.move_snap } else { 0.1 };
        let along = |d: Vec3, flat: bool| {
            let mut a = d.abs();
            if flat {
                a.y = 0.0;
            }
            let i = (0..3).max_by(|x, y| a[*x].total_cmp(&a[*y])).unwrap();
            let mut out = Vec3::ZERO;
            out[i] = d[i].signum();
            out
        };
        let ortho = self.cam.is_ortho();
        let d = match axis {
            0 => along(self.cam.right(), !ortho),
            1 => Vec3::Y,
            _ if ortho => -along(self.cam.up(), false),
            _ => {
                // Looking straight down there is no "away" but the top of the screen.
                let f = self.cam.forward();
                -along(if f.x.abs().max(f.z.abs()) > 0.05 { f } else { self.cam.up() }, true)
            }
        } * if plus { step } else { -step };
        let before = self.scene.clone();
        if let Some(e) = &self.edit {
            for i in &e.items {
                let Some(p) = self.scene.part_mut(i.part) else { continue };
                let mut m = p.to_mesh();
                for v in i.touched(&m, e.mode) {
                    m.v[v as usize] += d;
                }
                p.set_mesh(&m);
            }
        } else {
            let ids = self.selected_parts();
            self.shift_parts(&ids, d);
            self.glide_from(&before, &ids);
        }
        if self.scene.same_as(&before) {
            return;
        }
        // Holding the key is a single step in the history.
        if now - self.nudged > 0.6 {
            self.undo.push(before);
        }
        self.nudged = now;
        self.redo.clear();
        self.touch();
        self.sound(crate::audio::Sfx::Snap, 1.0);
    }

    /// The options of the tools go to the settings when they change.
    fn keep_tools(&mut self) {
        if self.params_kept.as_ref() == Some(&self.params) {
            return;
        }
        self.params_kept = Some(self.params.clone());
        let v = serde_json::to_value(&self.params).unwrap_or_default();
        if v != self.cfg.tools {
            self.cfg.tools = v;
            self.cfg.save();
        }
    }

    /// Runs a command coming from a shortcut or a menu item.
    pub fn run_cmd(&mut self, c: Cmd) {
        let act = match c {
            Cmd::New => Act::New,
            Cmd::Open => Act::Open,
            Cmd::Save => Act::Save,
            Cmd::SaveAs => Act::SaveAs,
            Cmd::Export => Act::Export,
            Cmd::Settings => Act::Settings,
            Cmd::Undo => Act::Undo,
            Cmd::Redo => Act::Redo,
            Cmd::Duplicate => Act::Duplicate,
            Cmd::Delete => Act::Delete,
            Cmd::SelectAll => Act::SelectAll,
            Cmd::Rename => match self.sel.first() {
                Some(id) => Act::Rename(*id),
                None => return,
            },
            Cmd::Confirm => {
                if self.laying.is_some() {
                    self.end_wall();
                    return;
                }
                match self.sel.as_slice() {
                    [id] => Act::EnterModel(*id),
                    _ => return,
                }
            }
            Cmd::Cancel => {
                self.escape();
                return;
            }
            Cmd::GroupModel => Act::GroupModel,
            Cmd::GroupFolder => Act::GroupFolder,
            Cmd::Ungroup => Act::Ungroup,
            Cmd::Union => Act::Union,
            Cmd::Subtract => Act::Subtract,
            Cmd::Negate => Act::Negate,
            Cmd::Separate => Act::Separate,
            Cmd::EditMesh => Act::EditMesh,
            Cmd::RotateY | Cmd::Do(crate::modal::Op::Rotate) if self.tool == Tool::Stamp => {
                self.stamp_yaw = (self.stamp_yaw + 1) % 4;
                self.sound(crate::audio::Sfx::Turn, 1.0);
                return;
            }
            Cmd::RotateY => Act::RotateY,
            Cmd::Tilt => Act::Tilt,
            Cmd::SavePreset => Act::SavePreset,
            Cmd::ToolSelect => Act::Tool(Tool::Select),
            Cmd::ToolMove => Act::Tool(Tool::Move),
            Cmd::ToolScale => Act::Tool(Tool::Scale),
            Cmd::ToolRotate => Act::Tool(Tool::Rotate),
            Cmd::ToolBlock => Act::Tool(Tool::Block),
            Cmd::ToolWall if self.tool == Tool::Wall => {
                self.next_wall_style(self.now);
                self.sound(crate::audio::Sfx::Swap, 1.0);
                return;
            }
            Cmd::ToolWall => Act::Tool(Tool::Wall),
            Cmd::ToolRoom => Act::Tool(Tool::Room),
            Cmd::ToolFloor => Act::Tool(Tool::Floor),
            Cmd::ToolStairs => Act::Tool(Tool::Stairs),
            Cmd::ToolRamp => Act::Tool(Tool::Ramp),
            Cmd::ToolDoor => Act::Tool(Tool::Door),
            Cmd::ToolBrush => Act::Tool(Tool::Brush),
            Cmd::ToolRuler => Act::Tool(if self.tool == Tool::Ruler { Tool::Select } else { Tool::Ruler }),
            Cmd::ToolHole => Act::Tool(Tool::Hole),
            Cmd::Surface => Act::Flip(Opt::Surface),
            Cmd::AxisSpace => Act::Flip(Opt::Local),
            Cmd::SnapToggle => Act::Flip(Opt::Grid),
            Cmd::CutMode => Act::Flip(Opt::Cut),
            Cmd::View3D => Act::View(View::Persp),
            Cmd::ViewTop => Act::View(View::Top),
            Cmd::MeshMode(m) => {
                self.set_mesh_mode(m);
                self.sound(crate::audio::Sfx::Tool, 1.0);
                return;
            }
            Cmd::Focus => Act::Focus,
            Cmd::ToggleView => Act::View(if self.cam.view == View::Top { View::Persp } else { View::Top }),
            Cmd::ViewFront => Act::View(View::Front),
            Cmd::ViewSide => Act::View(View::Side),
            // The wheels open while the key is held (see wheel.rs).
            Cmd::BuildWheel => return,
            Cmd::Library => Act::Library,
            Cmd::Ambience => Act::Ambience(self.ambience.unwrap_or(0)),
            Cmd::Materials => {
                self.mat_dlg = if self.mat_dlg.is_some() { None } else { Some(Default::default()) };
                return;
            }
            Cmd::Photo => {
                self.photo_wanted = true;
                return;
            }
            Cmd::Explorer => {
                self.cfg.show_explorer = !self.cfg.show_explorer;
                self.cfg.save();
                return;
            }
            Cmd::Wireframe => {
                self.cfg.wireframe = !self.cfg.wireframe;
                self.cfg.save();
                // The edges are built together with the parts.
                self.dirty = true;
                return;
            }
            Cmd::Shadows => {
                self.cfg.shadows = !self.cfg.shadows;
                self.cfg.save();
                return;
            }
            Cmd::PickParts => {
                self.cfg.pick_parts = !self.cfg.pick_parts;
                self.cfg.save();
                return;
            }
            Cmd::Help => Act::Help,
            // Camera keys act while held down (see camera_input).
            Cmd::CamForward | Cmd::CamBack | Cmd::CamLeft | Cmd::CamRight | Cmd::CamUp | Cmd::CamDown | Cmd::Align => return,
            other => Act::Do(other),
        };
        self.acts.push(act);
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let tabs = std::mem::take(&mut self.tabs);
        ctx.input(|i| self.eaten.retain(|k| i.key_down(*k)));
        // Typing in a field or recording a new shortcut: nothing fires.
        let busy = ctx.wants_keyboard_input() || self.settings.as_ref().map_or(false, |s| s.capture.is_some());
        // A gesture has the keyboard until it is over.
        if self.modal.is_some() {
            if !busy {
                self.modal_keys(ctx);
            }
            return;
        }
        // The keys that open a wheel, and every key while one is open, are its own.
        if self.wheel_keys(ctx, busy) || busy || self.palette.is_some() {
            return;
        }
        let mesh = self.edit.is_some();
        let mut cmds = Vec::new();
        let mut acts = Vec::new();
        let mut back = false;
        ctx.input(|i| {
            let tabs = tabs.iter().map(|m| (egui::Key::Tab, *m, false));
            let keys = i.events.iter().filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, repeat, .. } => Some((*key, *modifiers, *repeat)),
                _ => None,
            });
            for (key, mods, repeat) in keys.chain(tabs) {
                if self.keys.flies(key) && !mods.command && !mods.alt {
                    // Already flying: these keys are the camera's.
                    let others = i.keys_down.iter().any(|k| *k != key && self.keys.flies(*k) && !self.eaten.contains(k));
                    if others || i.pointer.secondary_down() {
                        continue;
                    }
                }
                if key == egui::Key::Backspace && (self.laying.is_some() || self.tool == Tool::Ruler) {
                    back = true;
                    continue;
                }
                let Some(c) = self.keys.find(Combo::from_event(key, mods), mesh) else { continue };
                if !self.eaten.contains(&key) {
                    self.eaten.push(key);
                }
                // Only these make sense over and over while the key is down.
                if repeat && !matches!(c, Cmd::Undo | Cmd::Redo | Cmd::Nudge(..) | Cmd::GridUp | Cmd::GridDown) {
                    continue;
                }
                // A tap of this one is only known when the key goes up.
                if c != Cmd::Wireframe || mods.any() {
                    cmds.push(c);
                }
            }
            for e in &i.events {
                match e {
                    egui::Event::Copy if !mesh => acts.push(Act::Copy),
                    // Ctrl+X in a mesh takes elements out and closes the gap, as in Blender.
                    egui::Event::Cut if mesh => acts.push(Act::Do(Cmd::Mesh(crate::editmesh::MeshOp::Dissolve))),
                    egui::Event::Cut => acts.push(Act::Cut),
                    egui::Event::Paste(_) if !mesh => acts.push(Act::Paste),
                    _ => {}
                }
            }
        });
        if back && self.tool == Tool::Ruler {
            self.ruler.back();
        } else if back {
            self.wall_back();
        }
        for c in cmds {
            self.run_cmd(c);
        }
        self.acts.extend(acts);
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| tr!("Untitled", "Sem título").to_string());
        let title = format!("{}{} — Greybox", name, if self.modified { " •" } else { "" });
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// The way in of the panels, and a light bounce of the ones that now show
    /// something else.
    fn pops(&mut self, ctx: &egui::Context) {
        let on = self.cfg.effects;
        let is = Showing {
            sel: self.sel.clone(),
            tool: self.tool,
            preset: self.preset_sel,
            tabs: [self.ambience.map(|t| t as usize), self.settings.as_ref().map(|s| s.tab)],
        };
        let was = std::mem::replace(&mut self.showing, is.clone());
        if on && was != is {
            // While pieces are drawn one after the other the panel stays still.
            let new = [
                (was.sel != is.sel && !is.sel.is_empty() && !self.tool.is_layout(), "island_props"),
                (was.preset != is.preset, "island_preset"),
                (was.tool != is.tool, "island_options"),
                (was.tabs[0] != is.tabs[0], "ambience"),
                (was.tabs[1] != is.tabs[1], "settings"),
            ];
            for (_, id) in new.into_iter().filter(|n| n.0) {
                crate::pop::nudge(ctx, egui::Id::new(id));
            }
        }
        crate::pop::run(ctx, on, self.cfg.anim_len());
    }

    /// The scene and the selection as text, for the test scripts.
    fn print_scene(&self) {
        let r = |v: Vec3| v.to_array().map(|x| (x * 100.0).round() / 100.0 + 0.0);
        println!("-- tool {:?} · {} undo · toast {:?} · measure {:?}", self.tool, self.undo.len(), self.toast.as_ref().map(|t| &t.0), self.measure);
        if let Some(e) = &self.edit {
            for i in &e.items {
                println!("   mesh {} {:?}: {} verts {} edges {} faces picked", i.part, e.mode, i.verts.len(), i.edges.len(), i.faces.len());
            }
        }
        for f in &self.flat {
            let Some(p) = self.scene.part(f.id) else { continue };
            let m = p.to_mesh();
            let cuts = self.openings(f.id).len();
            println!(
                "{} {} {} at {:?} size {:?} rot {:?} · {}v {}f{}{}{} · #{:02x}{:02x}{:02x}{}{}",
                if f.selected { "*" } else { " " },
                f.id,
                self.scene.node(f.id).name,
                r(p.pos),
                r(p.size),
                r(Vec3::from(p.rot.to_euler(glam::EulerRot::YXZ)).map(f32::to_degrees)),
                m.v.len(),
                m.f.len(),
                if p.negative { " negative" } else { "" },
                if p.merged.is_some() { " union" } else { "" },
                if cuts > 0 { format!(" {cuts} cuts") } else { String::new() },
                p.color[0],
                p.color[1],
                p.color[2],
                p.mat.as_ref().map_or(String::new(), |m| format!(" {}{}", m.id, if m.tint { " tinted" } else { "" })),
                p.grad.as_ref().map_or(String::new(), |g| format!(" gradient {} of {}", g.axis, g.stops.len())),
            );
        }
    }

    /// Test script (GREYBOX_SCRIPT): screenshots and shutdown.
    fn script_hook(&mut self, ctx: &egui::Context) {
        let Some(script) = &mut self.script else { return };
        if let Some([x, y, z, yaw, pitch]) = script.cam.take() {
            self.cam.view = View::Persp;
            self.cam.pos = Vec3::new(x, y, z);
            self.cam.yaw = yaw.to_radians();
            self.cam.pitch = pitch.to_radians();
        }
        if let Some([x, z, h]) = script.plan.take() {
            self.cam.view = View::Top;
            self.cam.center = Vec3::new(x, 0.0, z);
            self.cam.ortho_h = h.max(2.0);
        }
        if std::mem::take(&mut script.list) {
            self.print_scene();
            return ctx.request_repaint();
        }
        if std::mem::take(&mut script.want_shot) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let (Some(img), Some(path)) = (image, script.shots.front().cloned()) {
            script.shots.pop_front();
            let mut out = format!("P6\n{} {}\n255\n", img.width(), img.height()).into_bytes();
            for px in &img.pixels {
                out.extend([px.r(), px.g(), px.b()]);
            }
            let _ = std::fs::write(path, out);
        }
        if script.quit && script.shots.is_empty() {
            if !self.allow_close {
                crate::clock::print();
                println!("sounds: {:?}", self.audio.log);
            }
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

/// What the panels were about in the last frame.
#[derive(Clone, PartialEq, Default)]
struct Showing {
    sel: Vec<Id>,
    tool: Tool,
    preset: Option<usize>,
    /// Weather or music, and the page of the settings.
    tabs: [Option<usize>; 2],
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let _t = crate::clock::span("frame");
        let now = ctx.input(|i| i.time);
        self.poll_dialog(ctx, now);
        self.dirty |= self.mats.poll(ctx);
        // Pictures of presets with materials that were asked for in the last frame.
        let shots: Vec<_> = self.thumbs.borrow().values().filter_map(|t| t.shot.take().map(|s| (t.key, s))).collect();
        for (key, shot) in shots {
            self.mats.shoot(key, shot);
        }
        self.poll_models(ctx, now);

        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.modified && self.scene.count_parts() > 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // Already choosing where to save it.
            if self.after_save.is_none() {
                self.leave_photo();
                self.confirm = Some(Confirm::Quit);
            }
        }

        self.poll_late_photo(now);
        if std::mem::take(&mut self.photo_wanted) {
            self.toggle_photo(now);
        }
        if self.photo.is_some() {
            self.tabs.clear();
            self.photo_keys(ctx, now);
        } else {
            self.shortcuts(ctx);
            self.drop_files(ctx, now);
        }
        self.shell_metrics(ctx);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| self.viewport(ui));
        if self.photo.is_some() {
            self.photo_ui(ctx);
        } else {
            let _t = crate::clock::span("panels");
            self.shell(ctx);
            self.windows(ctx);
            self.palette_ui(ctx);
            self.ambience_window(ctx);
            self.materials_window(ctx);
            self.wheel_ui(ctx);
        }

        self.pops(ctx);

        let acts = std::mem::take(&mut self.acts);
        if !acts.is_empty() {
            for a in acts {
                self.act(a, ctx);
            }
            ctx.request_repaint();
        }
        if !ctx.is_using_pointer() && !ctx.wants_keyboard_input() {
            self.prop_session = false;
        }
        let mouse_down = ctx.input(|i| i.pointer.any_down());
        if !mouse_down && !ctx.wants_keyboard_input() && matches!(self.drag, Drag::None) {
            self.keep_tools();
        }
        self.feedback(mouse_down);
        self.update_title(ctx);
        self.script_hook(ctx);
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(s) = &mut self.script {
            let rect = ctx.screen_rect();
            let v = crate::viewport::Vp { rect, aspect: rect.aspect_ratio(), m: self.cam.view_proj(rect.aspect_ratio()) };
            s.feed(raw, |p| v.project(p));
        }
        // Tab is a command here, except while filling in a field.
        let ours = !ctx.wants_keyboard_input() && self.settings.is_none();
        let (tabs, down) = (&mut self.tabs, &mut self.tab_down);
        *down &= raw.focused;
        raw.events.retain(|e| match e {
            egui::Event::Key { key: egui::Key::Tab, pressed, modifiers, .. } => {
                let first = *pressed && !std::mem::replace(down, *pressed);
                if first && ours {
                    tabs.push(*modifiers);
                }
                !ours
            }
            _ => true,
        });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.keep_tools();
        self.keep_track();
        self.end_photos();
        self.cfg.save();
    }
}

/// Unions world-space trees (subtracting the negative parts) into a single
/// part that remembers its sources, so it can be separated or edited later.
/// The ids of the materials these trees have, inside unions too.
pub fn used_materials(trees: &[Tree]) -> std::collections::BTreeSet<String> {
    fn of(t: &Tree, out: &mut std::collections::BTreeSet<String>) {
        t.each_part(&mut |p| {
            if let Some(m) = &p.mat {
                out.insert(m.id.clone());
            }
            if let Some(m) = &p.merged {
                m.sources.iter().for_each(|t| of(t, out));
            }
        });
    }
    let mut out = Default::default();
    trees.iter().for_each(|t| of(t, &mut out));
    out
}

/// Most faces of a part that cuts and unions still work with.
const MAX_CUT_FACES: usize = 8000;

pub fn merge_trees(trees: &[Tree]) -> Result<Part, &'static str> {
    let mut parts: Vec<Part> = Vec::new();
    for t in trees {
        t.each_part(&mut |p| parts.push(p.clone()));
    }
    let Some(first) = parts.iter().find(|p| !p.negative) else {
        return Err(tr!(
            "Select at least two parts, at least one of them not negative.",
            "Selecione pelo menos duas peças, sendo uma delas não negativa.",
        ));
    };
    // The union keeps the orientation of its first part, so a wall drawn at
    // an angle still has a tight box after a door is cut into it.
    if parts.iter().any(|p| p.shape.mesh().faces.len() > MAX_CUT_FACES) {
        return Err(tr!(
            "This model has too much detail to be cut or joined here.",
            "Este modelo tem detalhe demais para ser recortado ou unido aqui.",
        ));
    }
    let (frame, color, mat) = (first.rot, first.color, first.mat.clone());
    let inv = frame.inverse();
    let local = |p: &mut Part| {
        p.pos = inv * p.pos;
        p.rot = (inv * p.rot).normalize();
    };
    parts.iter_mut().for_each(local);
    let mut acc: Option<Vec<csg::Poly>> = None;
    for p in parts.iter().filter(|p| !p.negative) {
        let polys = csg::part_polys(p);
        acc = Some(match acc {
            Some(a) => csg::union(a, polys),
            None => polys,
        });
    }
    let mut acc = acc.unwrap_or_default();
    for p in parts.iter().filter(|p| p.negative) {
        acc = csg::subtract(acc, csg::part_polys(p));
    }
    let (center, size, mesh) = csg::to_mesh(&acc).ok_or(tr!("The union came out empty.", "A união ficou vazia."))?;
    let mut sources = trees.to_vec();
    for s in &mut sources {
        s.each_part_mut(&mut |p| {
            local(p);
            p.pos -= center;
        });
    }
    Ok(Part {
        pos: frame * center,
        rot: frame,
        size,
        color,
        shape: Shape::Mesh(Rc::new(mesh)),
        negative: false,
        merged: Some(Rc::new(Merged { sources, size0: size })),
        // Openings do not change where a wall starts and ends.
        wall: match parts.iter().filter(|p| !p.negative).collect::<Vec<_>>()[..] {
            [p] if (p.size - size).abs().max_element() < 1e-3 => p.wall,
            _ => None,
        },
        open: None,
        tag: match parts.iter().filter(|p| !p.negative).collect::<Vec<_>>()[..] {
            [p] => p.tag,
            _ => 0,
        },
        mat,
        grad: match parts.iter().filter(|p| !p.negative).collect::<Vec<_>>()[..] {
            [p] => p.grad.clone(),
            _ => None,
        },
    })
}

/// Joins the open unions of a file (models marked `fused`), as the app does
/// when it opens one. Files written by scripts use them for doors and windows.
fn bake(trees: Vec<Tree>) -> Vec<Tree> {
    trees
        .into_iter()
        .map(|mut t| {
            t.children = bake(std::mem::take(&mut t.children));
            if !t.fused || !matches!(t.kind, Kind::Model) {
                return t;
            }
            let part = match t.children.as_slice() {
                [Tree { kind: Kind::Part(p), .. }] if !p.negative => Ok(p.clone()),
                _ => merge_trees(&t.children),
            };
            match part {
                Ok(p) => Tree { kind: Kind::Part(p), children: Vec::new(), fused: false, ..t },
                Err(_) => Tree { fused: false, ..t },
            }
        })
        .collect()
}

/// Headless conversion: `greybox --export input.greybox output.fbx [scale]`.
/// With `each`, "output" is a folder with one file for each model.
pub fn export_cli(input: &str, output: &str, scale: f32, rbx: export::Rbx, each: bool) -> Result<String, String> {
    let mut mats = Library::new(crate::config::dir().map(|d| d.join("materials")));
    let trees = if input == "--demo" {
        layout::demo()
    } else {
        let bytes = std::fs::read(input).map_err(|e| format!("{input}: {e}"))?;
        let doc = FileDoc::read(&bytes).map_err(|e| format!("{input}: {e}"))?;
        mats.unpack(doc.materials);
        bake(doc.root)
    };
    let out = Path::new(output);
    let fmt = out
        .extension()
        .and_then(|e| export::Format::from_ext(&e.to_string_lossy()))
        .ok_or(tr!(
            "Unknown output format (use .fbx, .glb, .gltf, .obj or .rbxm)",
            "Formato de saída desconhecido (use .fbx, .glb, .gltf, .obj ou .rbxm)",
        ))?;
    if each && fmt != export::Format::Rbxm {
        return export::export_each(&trees, &out.with_extension(""), fmt, scale, &mats);
    }
    export::export(&trees, out, fmt, scale, rbx, &mats)
}
