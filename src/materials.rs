//! The library of materials: the ones that come with the app, the ones the
//! user makes out of images and the ones that came inside a project. Images
//! are read and the preview balls drawn on other threads.

use crate::matgen::{Maps, Stock, STOCK};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};

/// What a part is made of: a material and how it is laid on that part.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Surface {
    pub id: String,
    /// 2 = the pattern twice as big.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
    /// Turn of the pattern, in degrees.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f32,
    /// The color of the part goes over the material.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tint: bool,
}

fn one() -> f32 {
    1.0
}
fn is_one(v: &f32) -> bool {
    *v == 1.0
}
fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// The images a material can have.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    Color,
    Normal,
    Rough,
    Metal,
    Occlusion,
    Height,
    Glow,
}

impl Slot {
    pub const ALL: [Slot; 7] = [Slot::Color, Slot::Normal, Slot::Rough, Slot::Metal, Slot::Occlusion, Slot::Height, Slot::Glow];

    pub fn label(self) -> &'static str {
        match self {
            Slot::Color => tr!("Color", "Cor"),
            Slot::Normal => tr!("Normal", "Normal"),
            Slot::Rough => tr!("Roughness", "Rugosidade"),
            Slot::Metal => tr!("Metallic", "Metálico"),
            Slot::Occlusion => tr!("Occlusion", "Oclusão"),
            Slot::Height => tr!("Height", "Altura"),
            Slot::Glow => tr!("Emission", "Emissão"),
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Slot::Color => tr!("The colors of the surface (albedo, base color, diffuse)", "As cores da superfície (albedo, base color, diffuse)"),
            Slot::Normal => tr!("The relief, as a normal map", "O relevo, em um mapa de normais"),
            Slot::Rough => tr!("Black shines, white is dull", "Preto brilha, branco é fosco"),
            Slot::Metal => tr!("White is metal, black is not", "Branco é metal, preto não é"),
            Slot::Occlusion => tr!("Shade inside the grooves", "A sombra dentro dos vãos"),
            Slot::Height => tr!("Makes the relief when there is no normal map", "Cria o relevo quando não há mapa de normais"),
            Slot::Glow => tr!("What lights up by itself", "O que acende sozinho"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Slot::Color => "color",
            Slot::Normal => "normal",
            Slot::Rough => "roughness",
            Slot::Metal => "metallic",
            Slot::Occlusion => "ao",
            Slot::Height => "height",
            Slot::Glow => "emission",
        }
    }
}

/// What an image is, going by its name.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Guess {
    One(Slot),
    /// Smoothness: roughness the other way round.
    Gloss,
    /// A normal map made for DirectX (green points down).
    NormalDx,
    /// Three maps in one image: occlusion, roughness and metal, whichever
    /// channel each one is in.
    Packed([Slot; 3]),
}

/// Works out what an image is from the words in its file name, and what is
/// left of the name without them.
pub fn guess(stem: &str) -> (Option<Guess>, String) {
    // Splits "Bricks076_2K-PNG_NormalGL" or "woodBaseColor" into words.
    let mut words: Vec<String> = Vec::new();
    let mut last = ' ';
    for c in stem.chars() {
        if !c.is_alphanumeric() {
            words.push(String::new());
        } else if words.is_empty() || (c.is_uppercase() && last.is_lowercase()) {
            words.push(c.to_lowercase().collect());
        } else if let Some(w) = words.last_mut() {
            w.extend(c.to_lowercase());
        }
        last = c;
    }
    words.retain(|w| !w.is_empty());
    let what = |w: &str| {
        Some(match w {
            "albedo" | "basecolor" | "basecolour" | "diffuse" | "diff" | "color" | "colour" | "col" | "alb" | "bc" | "basemap" | "difuse" => Guess::One(Slot::Color),
            "normal" | "normals" | "nor" | "nrm" | "norm" | "nrml" | "normalgl" | "normalmap" | "nmap" => Guess::One(Slot::Normal),
            "normaldx" => Guess::NormalDx,
            "roughness" | "rough" | "rgh" | "roughnessmap" => Guess::One(Slot::Rough),
            "gloss" | "glossiness" | "smoothness" | "smooth" => Guess::Gloss,
            "metallic" | "metalness" | "metal" | "mtl" | "met" | "metallness" => Guess::One(Slot::Metal),
            "ao" | "ambientocclusion" | "occlusion" | "occ" => Guess::One(Slot::Occlusion),
            "height" | "displacement" | "disp" | "bump" | "heightmap" => Guess::One(Slot::Height),
            "emissive" | "emission" | "emit" | "glow" | "emissivecolor" => Guess::One(Slot::Glow),
            "orm" | "arm" | "occlusionroughnessmetallic" => Guess::Packed([Slot::Occlusion, Slot::Rough, Slot::Metal]),
            "rma" => Guess::Packed([Slot::Rough, Slot::Metal, Slot::Occlusion]),
            "mra" => Guess::Packed([Slot::Metal, Slot::Rough, Slot::Occlusion]),
            _ => return None,
        })
    };
    let mut found = None;
    let mut dx = false;
    // The kind comes last in the name, so "metal_plate_diff" is a color.
    for i in (0..words.len()).rev() {
        let pair = i.checked_sub(1).map(|j| format!("{}{}", words[j], words[i]));
        dx |= words[i] == "dx" || words[i] == "directx";
        if let Some(g) = pair.as_deref().and_then(what) {
            found = Some((g, i - 1, i + 1));
            break;
        }
        if let Some(g) = what(&words[i]) {
            found = Some((g, i, i + 1));
            break;
        }
    }
    let noise = |w: &&String| {
        let w = w.as_str();
        !(matches!(w, "gl" | "dx" | "opengl" | "directx" | "png" | "jpg" | "jpeg" | "tga" | "map" | "tex" | "texture") || (w.ends_with('k') && w.len() <= 3 && w[..w.len() - 1].chars().all(|c| c.is_ascii_digit())) || matches!(w, "512" | "1024" | "2048" | "4096" | "8192"))
    };
    match found {
        Some((g, a, b)) => {
            let rest: Vec<String> = words[..a].iter().chain(&words[b..]).filter(noise).cloned().collect();
            let g = if dx && g == Guess::One(Slot::Normal) { Guess::NormalDx } else { g };
            (Some(g), rest.join(" "))
        }
        None => (None, words.iter().filter(noise).cloned().collect::<Vec<_>>().join(" ")),
    }
}

/// A material made of images and numbers. Where there is an image the number
/// multiplies it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Mat {
    pub id: String,
    pub name: String,
    /// Studs one tile covers.
    pub tile: f32,
    pub color: [u8; 3],
    pub rough: f32,
    pub metal: f32,
    /// Strength of the relief.
    pub relief: f32,
    pub glow: f32,
    pub alpha: f32,
    /// The green of the normal map points down (DirectX).
    pub flip: bool,
    /// The roughness image is a gloss one.
    pub gloss: bool,
    /// Closest material of Roblox (`Enum.Material`).
    pub rbx: u32,
    /// File names, inside the folder of the material.
    pub maps: BTreeMap<Slot, String>,
}

impl Default for Mat {
    fn default() -> Mat {
        Mat {
            id: String::new(),
            name: String::new(),
            tile: 8.0,
            color: [255; 3],
            rough: 1.0,
            metal: 1.0,
            relief: 1.0,
            glow: 1.0,
            alpha: 1.0,
            flip: false,
            gloss: false,
            rbx: 256,
            maps: BTreeMap::new(),
        }
    }
}

/// What the graphics card needs to know besides the images.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub rough: f32,
    pub metal: f32,
    pub relief: f32,
    pub glow: f32,
    pub alpha: f32,
    pub color: [f32; 3],
    pub avg: [f32; 3],
}

#[derive(Clone, PartialEq, Debug)]
pub enum Src {
    File(PathBuf),
    Data(Arc<Vec<u8>>),
}

impl Src {
    pub fn read(&self) -> std::io::Result<Arc<Vec<u8>>> {
        match self {
            Src::File(p) => std::fs::read(p).map(Arc::new),
            Src::Data(d) => Ok(d.clone()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Origin {
    Stock(usize),
    /// A folder of the library.
    Saved,
    /// It came inside a project or a model and lives there.
    Project,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Idle,
    Working,
    Ready,
    Failed,
}

pub struct Entry {
    pub mat: Mat,
    pub origin: Origin,
    pub src: BTreeMap<Slot, Src>,
    state: State,
    avg: [f32; 3],
    /// Counts the changes, so what was drawn before one is not kept; and the
    /// ones of its images alone.
    pub rev: u32,
    img: u32,
    pub gone: bool,
}

impl Entry {
    pub fn label(&self) -> &str {
        match self.origin {
            Origin::Stock(i) => STOCK[i].label(),
            _ => &self.mat.name,
        }
    }

    pub fn stock(&self) -> Option<&'static Stock> {
        match self.origin {
            Origin::Stock(i) => Some(&STOCK[i]),
            _ => None,
        }
    }

    /// It has colors of its own; the others take the one of the part.
    pub fn own_color(&self) -> bool {
        self.stock().map_or(true, |s| s.own)
    }

    pub fn failed(&self) -> bool {
        self.state == State::Failed
    }

    pub fn look(&self) -> Look {
        let m = &self.mat;
        let has = |s: Slot| self.src.contains_key(&s) || self.stock().is_some();
        Look {
            rough: m.rough,
            metal: if has(Slot::Metal) { m.metal } else { m.metal.min(1.0) },
            relief: m.relief,
            glow: m.glow,
            alpha: m.alpha,
            color: m.color.map(|c| c as f32 / 255.0),
            avg: self.avg,
        }
    }
}

pub struct RawMat {
    pub id: String,
    pub look: Look,
    recipe: Recipe,
}

impl RawMat {
    /// Average color, from a small version of the images.
    pub fn avg(&self) -> Option<[f32; 3]> {
        make_maps(&self.recipe, SMALL).ok().map(|m| m.avg)
    }

    pub fn maps(&self) -> Option<Maps> {
        make_maps(&self.recipe, SIDE).ok()
    }
}

/// A material inside a project file, images and all.
#[derive(Clone, Serialize, Deserialize)]
pub struct Packed {
    pub mat: Mat,
    /// The images, in base64.
    pub files: BTreeMap<Slot, String>,
}

enum Job {
    /// The full images, for the 3D view.
    Maps { slot: u32, rev: u32, from: Recipe },
    /// The preview ball.
    Ball { key: BallKey, from: Recipe, color: [u8; 3], look: Look, tint: bool, px: u32 },
    Thumb { key: (u32, u32, Slot), src: Src },
    /// A preset with its materials.
    Shot { key: u64, shot: crate::art::Shot, from: Vec<Recipe>, looks: Vec<Look> },
}

enum Done {
    Maps { slot: u32, rev: u32, maps: Result<Maps, String> },
    Ball { key: BallKey, px: u32, image: Vec<[u8; 4]> },
    Thumb { key: (u32, u32, Slot), image: Option<(u32, u32, Vec<[u8; 4]>)> },
    Shot { key: u64, image: Vec<[u8; 4]> },
}

/// All a thread needs to work out the images.
#[derive(Clone)]
struct Recipe {
    slot: u32,
    /// Changes of the images.
    rev: u32,
    stock: Option<usize>,
    mat: Mat,
    src: BTreeMap<Slot, Src>,
}

/// Material, change, color over it and size.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BallKey {
    pub slot: u32,
    pub rev: u32,
    pub color: Option<[u8; 3]>,
    pub px: u32,
}

/// Small versions of the images, shared by the threads that draw the balls.
type Small = Arc<Mutex<HashMap<(u32, u32), Arc<Maps>>>>;

pub struct Library {
    pub list: Vec<Entry>,
    by_id: HashMap<String, u32>,
    jobs: Option<[mpsc::Sender<Job>; 2]>,
    done: mpsc::Receiver<Done>,
    done_tx: mpsc::Sender<Done>,
    ctx: Option<egui::Context>,
    balls: HashMap<BallKey, Option<egui::TextureHandle>>,
    thumbs: HashMap<(u32, u32, Slot), Option<egui::TextureHandle>>,
    /// Pictures of the presets that have materials.
    shots: HashMap<u64, egui::TextureHandle>,
    /// Ready for the graphics card.
    pub fresh: Vec<(u32, Maps)>,
    /// Numbers that changed since they were last sent.
    pub looks_new: bool,
    pub dir: Option<PathBuf>,
}

use eframe::egui;

/// Side of the images in the 3D view. Bigger ones are halved.
pub const SIDE: u32 = 2048;
const STOCK_SIDE: u32 = 1024;
const SMALL: u32 = 256;
/// Side of the picture of a preset.
const SHOT: u32 = 128;

impl Library {
    pub fn new(dir: Option<PathBuf>) -> Library {
        let (done_tx, done) = mpsc::channel();
        let mut lib = Library {
            list: Vec::new(),
            by_id: HashMap::new(),
            jobs: None,
            done,
            done_tx,
            ctx: None,
            balls: HashMap::new(),
            thumbs: HashMap::new(),
            shots: HashMap::new(),
            fresh: Vec::new(),
            looks_new: true,
            dir,
        };
        for (i, s) in STOCK.iter().enumerate() {
            let mat = Mat { id: s.id.into(), name: s.en.into(), tile: s.tile, alpha: s.alpha, glow: s.glow, rbx: s.rbx, ..Mat::default() };
            lib.push(mat, Origin::Stock(i), BTreeMap::new());
        }
        lib.scan();
        lib
    }

    fn push(&mut self, mat: Mat, origin: Origin, src: BTreeMap<Slot, Src>) -> u32 {
        let slot = self.list.len() as u32;
        self.by_id.insert(mat.id.clone(), slot);
        self.list.push(Entry { mat, origin, src, state: State::Idle, avg: [0.8; 3], rev: 0, img: 0, gone: false });
        slot
    }

    /// Reads the folders of the library.
    fn scan(&mut self) {
        let Some(dir) = &self.dir else { return };
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for d in dirs {
            let Some(mat) = std::fs::read(d.join("material.json")).ok().and_then(|b| serde_json::from_slice::<Mat>(&b).ok()) else { continue };
            if mat.id.is_empty() || self.by_id.contains_key(&mat.id) {
                continue;
            }
            let src = mat.maps.iter().filter(|(_, f)| plain_name(f)).map(|(s, f)| (*s, Src::File(d.join(f)))).collect();
            self.push(mat, Origin::Saved, src);
        }
    }

    pub fn slot(&self, id: &str) -> Option<u32> {
        self.by_id.get(id).copied().filter(|s| !self.list[*s as usize].gone)
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.slot(id).map(|s| &self.list[s as usize])
    }

    pub fn entry(&self, slot: u32) -> Option<&Entry> {
        self.list.get(slot as usize).filter(|e| !e.gone)
    }

    /// What can be picked, in the order it is shown: the user's own first.
    pub fn shown(&self) -> Vec<u32> {
        let all = |f: &dyn Fn(&Entry) -> bool| (0..self.list.len() as u32).filter(|s| !self.list[*s as usize].gone && f(&self.list[*s as usize])).collect::<Vec<u32>>();
        let mut out = all(&|e| e.origin == Origin::Project);
        out.extend(all(&|e| e.origin == Origin::Saved));
        out.extend(all(&|e| matches!(e.origin, Origin::Stock(_))));
        out
    }

    fn recipe(&self, slot: u32) -> Recipe {
        let e = &self.list[slot as usize];
        Recipe { slot, rev: e.img, stock: if let Origin::Stock(i) = e.origin { Some(i) } else { None }, mat: e.mat.clone(), src: e.src.clone() }
    }

    fn send(&mut self, lane: usize, job: Job) {
        if self.jobs.is_none() {
            let small: Small = Default::default();
            // A map can come with a dozen materials. No more than a few at a
            // time, though: large images take a lot of memory.
            let many = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 3));
            self.jobs = Some(std::array::from_fn(|lane| {
                let (tx, rx) = mpsc::channel::<Job>();
                let rx = Arc::new(Mutex::new(rx));
                for _ in 0..[many, 2][lane] {
                    let (rx, tx, ctx, small) = (rx.clone(), self.done_tx.clone(), self.ctx.clone(), small.clone());
                    let _ = std::thread::Builder::new().name("materials".into()).spawn(move || loop {
                        let job = match rx.lock() {
                            Ok(r) => r.recv(),
                            Err(_) => return,
                        };
                        let Ok(job) = job else { return };
                        let out = work(job, &small);
                        if tx.send(out).is_err() {
                            return;
                        }
                        if let Some(c) = &ctx {
                            c.request_repaint();
                        }
                    });
                }
                tx
            }));
        }
        if let Some(j) = &self.jobs {
            let _ = j[lane].send(job);
        }
    }

    /// Slot of a material that is going to be drawn; asks for its images the
    /// first time. `None` until they are there.
    pub fn need(&mut self, id: &str) -> Option<u32> {
        let slot = self.slot(id)?;
        match self.list[slot as usize].state {
            State::Ready => return Some(slot),
            State::Working | State::Failed => return None,
            State::Idle => {}
        }
        self.list[slot as usize].state = State::Working;
        let from = self.recipe(slot);
        self.send(0, Job::Maps { slot, rev: from.rev, from });
        None
    }

    /// Images of materials in use are still being made or read.
    pub fn busy(&self) -> bool {
        self.list.iter().any(|e| e.state == State::Working)
    }

    /// Takes what the threads finished. `true` when the 3D view has to be redone.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        self.ctx.get_or_insert_with(|| ctx.clone());
        let mut news = false;
        while let Ok(d) = self.done.try_recv() {
            match d {
                Done::Maps { slot, rev, maps } => {
                    let e = &mut self.list[slot as usize];
                    if e.img != rev {
                        // It changed meanwhile: `need` asks again.
                        e.state = State::Idle;
                        news = true;
                        continue;
                    }
                    match maps {
                        Ok(m) => {
                            e.avg = m.avg;
                            e.state = State::Ready;
                            self.fresh.retain(|(s, _)| *s != slot);
                            self.fresh.push((slot, m));
                        }
                        Err(err) => {
                            eprintln!("greybox: material {}: {err}", e.mat.id);
                            e.state = State::Failed;
                        }
                    }
                    self.looks_new = true;
                    news = true;
                }
                Done::Ball { key, px, image } => {
                    self.balls.insert(key, Some(ctx.load_texture("ball", picture(px, px, &image), egui::TextureOptions::LINEAR)));
                    self.sweep();
                }
                Done::Shot { key, image } => {
                    self.shots.insert(key, ctx.load_texture("preset", picture(SHOT, SHOT, &image), egui::TextureOptions::LINEAR));
                }
                Done::Thumb { key, image } => {
                    let tex = image.map(|(w, h, px)| ctx.load_texture("map", picture(w, h, &px), egui::TextureOptions::LINEAR));
                    self.thumbs.insert(key, tex);
                }
            }
        }
        news
    }

    /// The preview ball of a material, with the color of a part over it or
    /// not. While it is being drawn an older one is returned, if there is any.
    pub fn ball(&mut self, slot: u32, color: Option<[u8; 3]>, px: u32) -> Option<egui::TextureHandle> {
        let e = self.list.get(slot as usize)?;
        let key = BallKey { slot, rev: e.rev, color, px };
        if let Some(b) = self.balls.get(&key) {
            if b.is_some() {
                return b.clone();
            }
        } else if !self.balls.iter().any(|(k, b)| b.is_none() && k.slot == slot && k.px == px && k.color.is_some() == color.is_some()) {
            // One at a time: while a number is dragged the ones in between are skipped.
            let (look, own) = (e.look(), e.own_color());
            let from = self.recipe(slot);
            self.balls.insert(key, None);
            self.send(1, Job::Ball { key, from, color: color.unwrap_or([176, 180, 188]), look, tint: color.is_some() || !own, px });
        }
        // Drops what no longer serves, keeping one to show meanwhile.
        let old: Vec<BallKey> = self.balls.keys().filter(|k| k.slot == slot && k.px == px && **k != key && k.color.is_some() == color.is_some()).copied().collect();
        old.iter().filter_map(|k| self.balls.get(k).cloned().flatten()).next()
    }

    /// Has a preset drawn with its materials.
    pub fn shoot(&mut self, key: u64, shot: crate::art::Shot) {
        let from = shot.mats.iter().map(|s| self.recipe(*s)).collect();
        let looks = shot.mats.iter().map(|s| self.list[*s as usize].look()).collect();
        self.send(1, Job::Shot { key, shot, from, looks });
    }

    pub fn shot(&self, key: u64) -> Option<egui::TextureId> {
        self.shots.get(&key).map(|t| t.id())
    }

    /// A small picture of one of the images of a material.
    pub fn thumb(&mut self, slot: u32, what: Slot) -> Option<egui::TextureHandle> {
        let e = self.list.get(slot as usize)?;
        let key = (slot, e.img, what);
        if let Some(t) = self.thumbs.get(&key) {
            return t.clone();
        }
        let src = e.src.get(&what)?.clone();
        self.thumbs.retain(|k, _| k.0 != slot || k.1 == key.1);
        self.thumbs.insert(key, None);
        self.send(1, Job::Thumb { key, src });
        None
    }

    /// Forgets the balls that no longer serve.
    fn sweep(&mut self) {
        if self.balls.len() > 400 {
            self.balls.retain(|k, b| b.is_none() || k.color.is_none());
        }
        let revs: Vec<u32> = self.list.iter().map(|e| e.rev).collect();
        let fresh: std::collections::HashSet<(u32, u32, bool)> = self.balls.iter().filter(|(k, b)| b.is_some() && revs.get(k.slot as usize) == Some(&k.rev)).map(|(k, _)| (k.slot, k.px, k.color.is_some())).collect();
        self.balls.retain(|k, _| revs.get(k.slot as usize) == Some(&k.rev) || !fresh.contains(&(k.slot, k.px, k.color.is_some())));
    }

    /// Something of the material changed. `images`: its images have to be read again.
    pub fn changed(&mut self, slot: u32, images: bool) {
        let e = &mut self.list[slot as usize];
        e.rev += 1;
        if images {
            e.img += 1;
            if e.state != State::Working {
                e.state = State::Idle;
            }
        }
        self.looks_new = true;
    }

    // ---- making and keeping ------------------------------------------------

    fn fresh_id(&self, name: &str) -> String {
        let mut slug: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        while slug.contains("--") {
            slug = slug.replace("--", "-");
        }
        let slug: String = slug.trim_matches('-').chars().take(32).collect();
        let slug = if slug.is_empty() { "material".to_string() } else { slug };
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        (0..).map(|i| format!("{slug}-{:x}", (t + i) & 0xFFFF_FFFF)).find(|id| !self.by_id.contains_key(id)).unwrap_or_default()
    }

    pub fn fresh_name(&self, base: &str) -> String {
        let taken = |n: &str| self.list.iter().any(|e| !e.gone && e.label().eq_ignore_ascii_case(n));
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap_or_default()
    }

    /// A new material out of images, sorted by their names. Goes to the
    /// library, or stays with the project when there is none.
    pub fn make(&mut self, name: &str, images: Vec<(Guess, Src, String)>) -> Result<u32, String> {
        let name = self.fresh_name(name.trim());
        let mat = Mat { id: self.fresh_id(&name), name, ..Mat::default() };
        self.adopt(mat, images, true)
    }

    /// Adds a material with the images given. `keep`: in the library.
    pub fn adopt(&mut self, mut mat: Mat, images: Vec<(Guess, Src, String)>, keep: bool) -> Result<u32, String> {
        if mat.id.is_empty() {
            mat.id = self.fresh_id(&mat.name);
        }
        if let Some(s) = self.slot(&mat.id) {
            return Ok(s);
        }
        mat.maps.clear();
        let slot = self.push(mat, Origin::Project, BTreeMap::new());
        for (g, src, ext) in images {
            if let Err(e) = self.put(slot, g, src, &ext) {
                self.list[slot as usize].gone = true;
                return Err(e);
            }
        }
        self.settle_defaults(slot);
        if keep {
            self.keep(slot)?;
        }
        Ok(slot)
    }

    /// Without an image the number alone has to make sense: something dull
    /// that is not metal.
    fn settle_defaults(&mut self, slot: u32) {
        let e = &mut self.list[slot as usize];
        if !e.src.contains_key(&Slot::Rough) && e.mat.rough == 1.0 {
            e.mat.rough = 0.75;
        }
        if !e.src.contains_key(&Slot::Metal) && e.mat.metal == 1.0 {
            e.mat.metal = 0.0;
        }
    }

    /// Puts an image in its place in the material.
    pub fn put(&mut self, slot: u32, what: Guess, src: Src, ext: &str) -> Result<(), String> {
        match what {
            Guess::Packed(order) => {
                // Three in one: split up, so each can be changed by itself.
                for (ch, s) in channels(&src)?.into_iter().zip(order) {
                    self.put(slot, Guess::One(s), ch, "png")?;
                }
                return Ok(());
            }
            Guess::NormalDx => self.list[slot as usize].mat.flip = true,
            Guess::Gloss => self.list[slot as usize].mat.gloss = true,
            Guess::One(Slot::Normal) => self.list[slot as usize].mat.flip = false,
            Guess::One(Slot::Rough) => self.list[slot as usize].mat.gloss = false,
            _ => {}
        }
        let s = match what {
            Guess::One(s) => s,
            Guess::NormalDx => Slot::Normal,
            _ => Slot::Rough,
        };
        let e = &mut self.list[slot as usize];
        if !e.src.contains_key(&s) {
            // The number now multiplies the image.
            match s {
                Slot::Rough => e.mat.rough = 1.0,
                Slot::Metal => e.mat.metal = 1.0,
                _ => {}
            }
        }
        let file = format!("{}.{}", s.key(), ext.to_lowercase());
        let src = match (e.origin, self.dir.clone()) {
            (Origin::Saved, Some(dir)) => {
                let to = dir.join(&e.mat.id).join(&file);
                // Read whole before writing: it may be the very same file.
                let data = src.read().map_err(|e| e.to_string())?;
                std::fs::write(&to, data.as_slice()).map_err(|e| e.to_string())?;
                Src::File(to)
            }
            // In a project the image is kept in memory: its file may go away.
            _ => Src::Data(src.read().map_err(|e| e.to_string())?),
        };
        e.mat.maps.insert(s, file);
        e.src.insert(s, src);
        self.changed(slot, true);
        Ok(())
    }

    pub fn drop_map(&mut self, slot: u32, s: Slot) {
        let e = &mut self.list[slot as usize];
        e.src.remove(&s);
        e.mat.maps.remove(&s);
        self.settle_defaults(slot);
        self.changed(slot, true);
    }

    /// Writes a material into the library (its images too, when it was only
    /// in a project).
    pub fn keep(&mut self, slot: u32) -> Result<(), String> {
        let Some(dir) = self.dir.clone() else { return Ok(()) };
        let e = &mut self.list[slot as usize];
        if matches!(e.origin, Origin::Stock(_)) || !plain_name(&e.mat.id) {
            return Ok(());
        }
        let d = dir.join(&e.mat.id);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        if e.origin == Origin::Project {
            for (s, src) in &mut e.src {
                let Some(file) = e.mat.maps.get(s).filter(|f| plain_name(f)) else { continue };
                let data = src.read().map_err(|e| e.to_string())?;
                std::fs::write(d.join(file), data.as_slice()).map_err(|e| e.to_string())?;
                *src = Src::File(d.join(file));
            }
            e.origin = Origin::Saved;
        }
        let json = serde_json::to_vec_pretty(&e.mat).map_err(|e| e.to_string())?;
        std::fs::write(d.join("material.json"), json).map_err(|e| e.to_string())
    }

    /// A copy that can be changed. One of the app becomes plain images.
    pub fn copy(&mut self, slot: u32) -> Result<u32, String> {
        let e = &self.list[slot as usize];
        let name = self.fresh_name(&trf!("{} (copy)", "{} (cópia)", e.label()));
        let mut mat = e.mat.clone();
        mat.id = self.fresh_id(&name);
        mat.name = name;
        let images = match e.stock() {
            Some(s) => {
                let m = s.draw(STOCK_SIDE);
                mat.rough = 1.0;
                mat.metal = 1.0;
                stock_images(s, &m).into_iter().map(|(slot, png)| (Guess::One(slot), Src::Data(Arc::new(png)), "png".to_string())).collect()
            }
            None => e.src.iter().map(|(s, src)| (Guess::One(*s), src.clone(), e.mat.maps.get(s).and_then(|f| f.rsplit('.').next()).unwrap_or("png").to_string())).collect(),
        };
        let (flip, gloss) = (mat.flip, mat.gloss);
        let new = self.adopt(mat, images, false)?;
        let m = &mut self.list[new as usize].mat;
        (m.flip, m.gloss) = (flip, gloss);
        self.keep(new)?;
        Ok(new)
    }

    /// Takes a material out of the list. Its folder goes to the bin of the
    /// library, not away for good.
    pub fn remove(&mut self, slot: u32) -> Result<(), String> {
        let e = &mut self.list[slot as usize];
        if let (Origin::Saved, Some(dir)) = (e.origin, &self.dir) {
            let bin = dir.join(".removed");
            std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
            let from = dir.join(&e.mat.id);
            let to = (0..).map(|i| bin.join(if i == 0 { e.mat.id.clone() } else { format!("{}-{i}", e.mat.id) })).find(|p| !p.exists()).unwrap_or_default();
            std::fs::rename(from, to).map_err(|e| e.to_string())?;
        }
        e.gone = true;
        self.by_id.remove(&e.mat.id);
        Ok(())
    }

    // ---- inside projects ---------------------------------------------------

    /// The materials with these ids, images and all, to go in a project file.
    /// The ones of the app are not needed there.
    pub fn pack(&self, ids: &std::collections::BTreeSet<String>) -> Vec<Packed> {
        ids.iter()
            .filter_map(|id| self.get(id))
            .filter(|e| !matches!(e.origin, Origin::Stock(_)))
            .map(|e| Packed { mat: e.mat.clone(), files: e.src.iter().filter_map(|(s, src)| Some((*s, to_base64(&src.read().ok()?)))).collect() })
            .collect()
    }

    /// Takes in the materials of a project that are not known here.
    pub fn unpack(&mut self, list: Vec<Packed>) {
        for p in list {
            if p.mat.id.is_empty() || self.slot(&p.mat.id).is_some() {
                continue;
            }
            let src = p.files.iter().filter_map(|(s, d)| Some((*s, Src::Data(Arc::new(from_base64(d)?))))).collect();
            self.push(p.mat, Origin::Project, src);
        }
    }

    /// A material on its own, to work on from another thread.
    pub fn raw(&self, slot: u32) -> Option<RawMat> {
        let e = self.entry(slot)?;
        Some(RawMat { id: e.mat.id.clone(), look: e.look(), recipe: self.recipe(slot) })
    }
}

/// A file name with no folders in it: a project may come from anywhere.
fn plain_name(f: &str) -> bool {
    !f.is_empty() && !f.starts_with('.') && !f.contains(['/', '\\', ':', '\0'])
}

pub fn png(w: u32, h: u32, rgba: &[[u8; 4]], alpha: bool) -> Vec<u8> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new_with_quality(&mut out, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Adaptive);
    let _ = if alpha {
        enc.write_image(&rgba.concat(), w, h, image::ExtendedColorType::Rgba8)
    } else {
        let rgb: Vec<u8> = rgba.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
        enc.write_image(&rgb, w, h, image::ExtendedColorType::Rgb8)
    };
    out
}

pub fn jpeg(w: u32, h: u32, rgba: &[[u8; 4]]) -> Vec<u8> {
    let rgb: Vec<u8> = rgba.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    let mut out = Vec::new();
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 93).encode(&rgb, w, h, image::ExtendedColorType::Rgb8);
    out
}

/// Turns rows upside down: images start at the top, tiles at the bottom.
pub fn flipped(w: u32, px: &[[u8; 4]]) -> Vec<[u8; 4]> {
    px.chunks(w.max(1) as usize).rev().flatten().copied().collect()
}

/// The three dimensional normal out of its two stored channels.
pub fn normal_rgb(d: [u8; 4]) -> [u8; 4] {
    let (x, y) = (d[0] as f32 / 127.5 - 1.0, d[1] as f32 / 127.5 - 1.0);
    let z = (1.0 - x * x - y * y).max(0.0).sqrt();
    [d[0], d[1], ((z * 0.5 + 0.5) * 255.0) as u8, 255]
}

fn stock_images(s: &Stock, m: &Maps) -> Vec<(Slot, Vec<u8>)> {
    let img = |f: &dyn Fn(usize) -> [u8; 4]| png(m.w, m.h, &flipped(m.w, &(0..m.color.len()).map(f).collect::<Vec<_>>()), false);
    let gray = |v: u8| [v, v, v, 255];
    let mut out = vec![(Slot::Color, img(&|i| m.color[i])), (Slot::Normal, img(&|i| normal_rgb(m.detail[i]))), (Slot::Rough, img(&|i| gray(m.detail[i][2])))];
    if m.detail.iter().any(|d| d[3] > 0) {
        out.push((Slot::Metal, img(&|i| gray(m.detail[i][3]))));
    }
    if m.color.iter().any(|c| c[3] < 250) {
        out.push((Slot::Occlusion, img(&|i| gray(m.color[i][3]))));
    }
    if let Some(g) = m.glow.as_ref().filter(|_| s.glow > 0.0) {
        out.push((Slot::Glow, img(&|i| g[i])));
    }
    out
}

/// The three channels of an image, each as an image of its own.
pub fn channels(src: &Src) -> Result<[Src; 3], String> {
    let img = decode(src)?.to_rgb8();
    let mut out = [0, 1, 2].map(|k| {
        let ch = image::GrayImage::from_fn(img.width(), img.height(), |x, y| image::Luma([img.get_pixel(x, y)[k]]));
        let mut png = Vec::new();
        image::DynamicImage::ImageLuma8(ch).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map(|_| Src::Data(Arc::new(png)))
    });
    for o in &mut out {
        if let Err(e) = o {
            return Err(e.to_string());
        }
    }
    Ok(out.map(|o| o.unwrap_or(Src::Data(Arc::new(Vec::new())))))
}

pub fn decode(src: &Src) -> Result<image::DynamicImage, String> {
    let data = src.read().map_err(|e| e.to_string())?;
    let mut r = image::ImageReader::new(std::io::Cursor::new(data.as_slice())).with_guessed_format().map_err(|e| e.to_string())?;
    if r.format().is_none() {
        // TGA has nothing at its start that tells what it is.
        r.set_format(image::ImageFormat::Tga);
    }
    r.decode().map_err(|e| e.to_string())
}

pub const IMAGES: [&str; 6] = ["png", "jpg", "jpeg", "tga", "bmp", "webp"];

pub fn is_image(p: &Path) -> bool {
    p.extension().is_some_and(|e| IMAGES.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Works out the images the 3D view and the ball use.
fn make_maps(r: &Recipe, side: u32) -> Result<Maps, String> {
    if let Some(i) = r.stock {
        return Ok(STOCK[i].draw(side.min(STOCK_SIDE)));
    }
    let mut img: BTreeMap<Slot, image::DynamicImage> = BTreeMap::new();
    for (s, src) in &r.src {
        img.insert(*s, decode(src).map_err(|e| format!("{}: {e}", s.key()))?);
    }
    // All of them at the size of the biggest one.
    let (w, h) = img.values().fold((1, 1), |a, i| (a.0.max(i.width()), a.1.max(i.height())));
    let k = (side as f32 / w.max(h) as f32).min(1.0);
    let (w, h) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let mut read = |s: Slot| -> Option<Vec<[u8; 4]>> {
        let i = img.remove(&s)?;
        let i = if (i.width(), i.height()) == (w, h) { i } else { i.resize_exact(w, h, image::imageops::FilterType::Triangle) };
        let px: Vec<[u8; 4]> = i.to_rgba8().pixels().map(|p| p.0).collect();
        Some(flipped(w, &px))
    };
    let n = (w * h) as usize;
    let color = read(Slot::Color);
    let occl = read(Slot::Occlusion);
    let rough = read(Slot::Rough);
    let metal = read(Slot::Metal);
    let glow = read(Slot::Glow);
    let normal = read(Slot::Normal);
    let height = if normal.is_none() { read(Slot::Height) } else { None };
    let mut m = Maps { w, h, glow, ..Default::default() };
    m.color = (0..n)
        .map(|i| {
            let c = color.as_ref().map_or([255; 4], |c| c[i]);
            [c[0], c[1], c[2], occl.as_ref().map_or(255, |o| o[i][0])]
        })
        .collect();
    m.detail = (0..n)
        .map(|i| {
            let (nx, ny) = if let Some(nm) = &normal {
                (nm[i][0], if r.mat.flip { 255 - nm[i][1] } else { nm[i][1] })
            } else if let Some(hm) = &height {
                let (x, y) = (i as u32 % w, i as u32 / w);
                let at = |x: u32, y: u32| hm[((y % h) * w + x % w) as usize][0] as f32 / 255.0;
                let k = w as f32 * 0.012;
                let (dx, dy) = ((at(x + 1, y) - at(x + w - 1, y)) * k, (at(x, y + 1) - at(x, y + h - 1)) * k);
                let l = (dx * dx + dy * dy + 1.0).sqrt();
                (((0.5 - dx / l * 0.5) * 255.0) as u8, ((0.5 - dy / l * 0.5) * 255.0) as u8)
            } else {
                (128, 128)
            };
            let ro = rough.as_ref().map_or(255, |v| if r.mat.gloss { 255 - v[i][0] } else { v[i][0] });
            [nx, ny, ro, metal.as_ref().map_or(255, |v| v[i][0])]
        })
        .collect();
    m.average();
    Ok(m)
}

fn picture(w: u32, h: u32, px: &[[u8; 4]]) -> egui::ColorImage {
    egui::ColorImage { size: [w as usize, h as usize], pixels: px.iter().map(|c| egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])).collect() }
}

/// Small versions of the images of a material, kept for the next time.
fn small_maps(from: &Recipe, small: &Small) -> Arc<Maps> {
    let k = (from.slot, from.rev);
    if let Some(m) = small.lock().ok().and_then(|s| s.get(&k).cloned()) {
        return m;
    }
    let m = if from.stock.is_some() { make_maps(from, SMALL) } else { make_maps(from, SIDE).map(|m| m.shrunk(SMALL * 2)) };
    // Images that cannot be read: a plain ball.
    let m = Arc::new(m.unwrap_or_else(|_| Maps { w: 1, h: 1, color: vec![[255; 4]], detail: vec![[128, 128, 255, 255]], glow: None, avg: [1.0; 3] }));
    if let Ok(mut s) = small.lock() {
        s.retain(|(slot, _), _| *slot != k.0);
        if s.len() > 48 {
            s.clear();
        }
        s.insert(k, m.clone());
    }
    m
}

fn work(job: Job, small: &Small) -> Done {
    match job {
        Job::Thumb { key, src } => {
            let image = decode(&src).ok().map(|i| {
                let i = i.resize_to_fill(72, 72, image::imageops::FilterType::Triangle).to_rgba8();
                (i.width(), i.height(), i.pixels().map(|p| p.0).collect())
            });
            Done::Thumb { key, image }
        }
        Job::Maps { slot, rev, from } => Done::Maps { slot, rev, maps: make_maps(&from, SIDE) },
        Job::Ball { key, from, color, look, tint, px } => {
            let maps = small_maps(&from, small);
            let look = Look { avg: maps.avg, ..look };
            Done::Ball { key, px, image: ball(&maps, &look, if tint { Some(color) } else { None }, px) }
        }
        Job::Shot { key, shot, from, looks } => {
            let maps: Vec<Arc<Maps>> = from.iter().map(|f| small_maps(f, small)).collect();
            Done::Shot { key, image: shot.draw(SHOT, &maps, &looks) }
        }
    }
}

// ---- the preview ball -----------------------------------------------------

/// Where the smaller ball comes out of the big one.
fn hub() -> Vec3 {
    Vec3::new(-0.20, 0.23, 0.95).normalize()
}

/// Distance to the preview shape: a ball with a round hollow in it and a
/// smaller ball coming out of the hollow.
fn shape(p: Vec3) -> f32 {
    let smax = |a: f32, b: f32, k: f32| {
        let h = (0.5 - 0.5 * (b - a) / k).clamp(0.0, 1.0);
        b + (a - b) * h + k * h * (1.0 - h)
    };
    let d = hub();
    let body = p.length() - 1.0;
    let hollow = (p - d * 1.02).length() - 0.60;
    let core = (p - d * 0.66).length() - 0.40;
    smax(body, -hollow, 0.05).min(core)
}

fn shape_normal(p: Vec3) -> Vec3 {
    const E: f32 = 0.0016;
    let k = [Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)];
    k.iter().map(|k| *k * shape(p + *k * E)).sum::<Vec3>().normalize_or_zero()
}

/// The studio around the ball: a big soft lamp above, one behind and a wall.
fn studio(d: Vec3, rough: f32) -> Vec3 {
    let soft = 0.10 + rough * 1.1;
    let lamp = |to: Vec3, size: f32| {
        let c = d.dot(to.normalize());
        let edge = 1.0 - size;
        ((c - (edge - soft * 0.5)) / soft).clamp(0.0, 1.0).powi(2) / (1.0 + rough * 1.6)
    };
    let up = d.y * 0.5 + 0.5;
    let room = Vec3::new(0.16, 0.17, 0.19).lerp(Vec3::new(0.52, 0.56, 0.62), up * up);
    room + Vec3::new(1.55, 1.48, 1.36) * lamp(Vec3::new(-0.55, 0.75, 0.60), 0.10) + Vec3::new(0.55, 0.66, 0.85) * lamp(Vec3::new(0.95, 0.25, -0.35), 0.14)
}

fn luma(c: [f32; 3]) -> f32 {
    c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114
}

/// How light a point of an image is next to the rest of it: what is left of
/// its color with another one over it.
pub fn shade(c: [f32; 3], avg: [f32; 3]) -> f32 {
    luma(c) / luma(avg).max(0.05)
}

/// Draws the ball by following one ray per pixel (four, really).
pub fn ball(maps: &Maps, k: &Look, tint: Option<[u8; 3]>, side: u32) -> Vec<[u8; 4]> {
    let (w, h) = (maps.w as f32, maps.h as f32);
    let fetch = |img: &[[u8; 4]], u: f32, v: f32| -> [f32; 4] {
        let (x, y) = (u.rem_euclid(1.0) * w - 0.5, v.rem_euclid(1.0) * h - 0.5);
        let (ix, iy) = (x.floor(), y.floor());
        let (fx, fy) = (x - ix, y - iy);
        let at = |dx: i32, dy: i32| img[((iy as i32 + dy).rem_euclid(maps.h as i32) * maps.w as i32 + (ix as i32 + dx).rem_euclid(maps.w as i32)) as usize];
        let q = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
        std::array::from_fn(|i| {
            let a = q[0][i] as f32 * (1.0 - fx) + q[1][i] as f32 * fx;
            let b = q[2][i] as f32 * (1.0 - fx) + q[3][i] as f32 * fx;
            (a * (1.0 - fy) + b * fy) / 255.0
        })
    };
    let sun = Vec3::new(-0.45, 0.72, 0.62).normalize();
    let lit_at = |p: Vec3, dir: Vec3| -> Vec3 {
        let n = shape_normal(p);
        // The tile laid along the three axes and blended.
        let a = n.abs().powf(6.0);
        let a = a / (a.x + a.y + a.z).max(1e-5);
        let (mut col, mut det, mut glow, mut bump) = ([0.0; 4], [0.0; 4], [0.0; 4], Vec3::ZERO);
        const T: f32 = 0.42;
        for (wt, t, b, m) in [(a.x, Vec3::NEG_Z, Vec3::Y, 11.3), (a.y, Vec3::X, Vec3::NEG_Z, 5.7), (a.z, Vec3::X, Vec3::Y, 0.0)] {
            if wt < 0.02 {
                continue;
            }
            let (u, v) = (p.dot(t) * T + m, p.dot(b) * T + m);
            let (c, d) = (fetch(&maps.color, u, v), fetch(&maps.detail, u, v));
            let g = maps.glow.as_ref().map_or([0.0; 4], |g| fetch(g, u, v));
            for i in 0..4 {
                col[i] += c[i] * wt;
                det[i] += d[i] * wt;
                glow[i] += g[i] * wt;
            }
            bump += (t * (d[0] * 2.0 - 1.0) + b * (d[1] * 2.0 - 1.0)) * wt;
        }
        let bump = bump * k.relief * 1.4;
        let n = (n + bump - n * n.dot(bump)).normalize_or(n);
        let base = Vec3::new(col[0], col[1], col[2]);
        let base = match tint {
            Some(c) => shade(base.to_array(), k.avg) * Vec3::from_array(c.map(|v| v as f32 / 255.0)),
            None => base * Vec3::from_array(k.color),
        }
        .min(Vec3::ONE);
        // Light adds up in linear space.
        let base = base.powf(2.2);
        let (rough, metal, ao) = ((det[2] * k.rough).clamp(0.03, 1.0), (det[3] * k.metal).clamp(0.0, 1.0), col[3]);
        // The hollow is darker: how much room there is in front of the surface.
        let mut occ = 0.0;
        for i in 1..=4 {
            let r = i as f32 * 0.09;
            occ += (r - shape(p + n * r)).max(0.0) / (1 << i) as f32;
        }
        let ao = ao * (1.0 - occ * 4.2).clamp(0.15, 1.0);
        let mut lit = 1.0f32;
        let mut t = 0.05;
        for _ in 0..12 {
            let d = shape(p + n * 0.02 + sun * t);
            lit = lit.min((d * 9.0 / t).clamp(0.0, 1.0));
            t += d.clamp(0.03, 0.2);
        }
        let ndl = n.dot(sun).max(0.0) * lit;
        let amb = Vec3::new(0.20, 0.21, 0.24).lerp(Vec3::new(0.50, 0.53, 0.58), n.y * 0.5 + 0.5);
        let rim = n.dot(Vec3::new(0.8, 0.2, -0.45).normalize()).max(0.0);
        let light = amb * ao + Vec3::new(1.55, 1.46, 1.34) * ndl + Vec3::new(0.30, 0.38, 0.52) * rim;
        let nv = (-dir).dot(n).max(0.0);
        let f0 = Vec3::splat(0.04).lerp(base, metal);
        let f = f0 + (Vec3::splat(1.0 - rough * 0.8).max(f0) - f0) * (1.0 - nv).powi(5);
        let r = (dir - n * 2.0 * dir.dot(n)).normalize_or_zero();
        let up = if shape(p + n * 0.02 + r * 0.18) < 0.08 { 0.45 } else { 1.0 };
        let spec = studio(r, rough) * f * up * ao.sqrt();
        let mut c = base * (1.0 - metal) * light * 0.82 + spec;
        let own = Vec3::new(glow[0], glow[1], glow[2]);
        let own = if tint.is_some() { Vec3::splat(own.max_element()) * base.powf(1.0 / 2.2) } else { own };
        c += own.powf(2.2) * k.glow * 1.8;
        // Roll off the highlights.
        let c = c * (1.0 + c / 9.0) / (Vec3::ONE + c * 0.62);
        c.powf(1.0 / 2.2)
    };
    const AA: u32 = 2;
    let cam = Vec3::new(0.0, 0.0, 6.0);
    let mut out = Vec::with_capacity((side * side) as usize);
    for y in 0..side {
        for x in 0..side {
            let (mut c, mut a) = (Vec3::ZERO, 0.0);
            for s in 0..AA * AA {
                let fx = (x as f32 + (s % AA) as f32 / AA as f32 + 0.25) / side as f32 * 2.0 - 1.0;
                let fy = 1.0 - (y as f32 + (s / AA) as f32 / AA as f32 + 0.25) / side as f32 * 2.0;
                let dir = (Vec3::new(fx * 1.06, fy * 1.06, 0.0) - cam).normalize();
                // Nothing outside the big ball.
                let b = cam.dot(dir);
                if b * b - (cam.length_squared() - 1.02) < 0.0 {
                    continue;
                }
                let mut t = 4.9;
                for _ in 0..48 {
                    let d = shape(cam + dir * t);
                    t += d * 0.92;
                    if d < 0.0008 || t > 7.6 {
                        break;
                    }
                }
                if t > 7.6 {
                    continue;
                }
                c += lit_at(cam + dir * t, dir);
                a += 1.0;
            }
            if a == 0.0 {
                out.push([0; 4]);
                continue;
            }
            let c = c / a;
            // Clear materials let a checkered wall through.
            let c = if k.alpha < 0.99 {
                let wall = if ((x * 6 / side) + (y * 6 / side)) % 2 == 0 { 0.42 } else { 0.62 };
                let edge = 1.0 - (Vec3::new(x as f32, y as f32, 0.0) / side as f32 * 2.0 - Vec3::new(1.0, 1.0, 0.0)).length().min(1.0);
                c.lerp(Vec3::splat(wall), (1.0 - k.alpha) * (0.35 + 0.65 * edge.min(0.5) * 2.0))
            } else {
                c
            };
            let c = (c.clamp(Vec3::ZERO, Vec3::ONE) * 255.0 + 0.5).to_array();
            out.push([c[0] as u8, c[1] as u8, c[2] as u8, (a / (AA * AA) as f32 * 255.0) as u8]);
        }
    }
    out
}

// ---- base64 ---------------------------------------------------------------

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn to_base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { B64[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_the_map() {
        let g = |s: &str| guess(s);
        assert_eq!(g("Bricks076_2K-PNG_NormalGL"), (Some(Guess::One(Slot::Normal)), "bricks076".into()));
        assert_eq!(g("Bricks076_2K-PNG_NormalDX").0, Some(Guess::NormalDx));
        assert_eq!(g("Bricks076_2K-PNG_Color"), (Some(Guess::One(Slot::Color)), "bricks076".into()));
        assert_eq!(g("metal_plate_diff_1k"), (Some(Guess::One(Slot::Color)), "metal plate".into()));
        assert_eq!(g("rusty_metal_nor_gl_4k").0, Some(Guess::One(Slot::Normal)));
        assert_eq!(g("rusty_metal_nor_dx_4k").0, Some(Guess::NormalDx));
        assert_eq!(g("woodBaseColor").0, Some(Guess::One(Slot::Color)));
        assert_eq!(g("wood_base_color").0, Some(Guess::One(Slot::Color)));
        assert_eq!(g("Stone_Ambient_Occlusion").0, Some(Guess::One(Slot::Occlusion)));
        assert_eq!(g("Stone_ORM").0, Some(Guess::Packed([Slot::Occlusion, Slot::Rough, Slot::Metal])));
        assert_eq!(g("floor-glossiness").0, Some(Guess::Gloss));
        assert_eq!(g("photo of a wall").0, None);
    }

    #[test]
    fn base64_goes_and_comes_back() {
        for n in 0..70usize {
            let data: Vec<u8> = (0..n).map(|i| (i * 37 + n) as u8).collect();
            assert_eq!(from_base64(&to_base64(&data)).as_deref(), Some(data.as_slice()));
        }
        assert_eq!(to_base64(b"hello"), "aGVsbG8=");
    }

    /// A folder for one test, away from the real library.
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("greybox-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn picture(f: impl Fn(u32, u32) -> [u8; 4]) -> Src {
        let px: Vec<[u8; 4]> = (0..64).map(|i| f(i % 8, i / 8)).collect();
        Src::Data(Arc::new(png(8, 8, &px, false)))
    }

    #[test]
    fn makes_keeps_and_travels() {
        let dir = folder("lib");
        let mut lib = Library::new(Some(dir.clone()));
        let color = picture(|x, _| if x < 4 { [200, 40, 40, 255] } else { [40, 40, 200, 255] });
        let orm = picture(|_, y| [255, if y < 4 { 10 } else { 240 }, 0, 255]);
        let s = lib.make("My wall", vec![(Guess::One(Slot::Color), color, "png".into()), (guess("wall_orm").0.unwrap(), orm, "png".into())]).unwrap();
        let id = lib.list[s as usize].mat.id.clone();
        assert_eq!(lib.list[s as usize].origin, Origin::Saved);
        assert!(lib.list[s as usize].src.contains_key(&Slot::Metal));
        // The top of the image is the top of the tile.
        let m = lib.raw(s).unwrap().maps().unwrap();
        assert_eq!((m.detail[0][2], m.detail[63][2]), (240, 10));
        // Another run finds it in the folder.
        let again = Library::new(Some(dir.clone()));
        assert_eq!(again.get(&id).unwrap().mat, lib.list[s as usize].mat);
        // And another computer gets it with the project.
        let packed = lib.pack(&[id.clone(), "wood".to_string()].into());
        assert_eq!(packed.len(), 1);
        let text = serde_json::to_string(&packed).unwrap();
        let mut other = Library::new(None);
        other.unpack(serde_json::from_str(&text).unwrap());
        let there = other.slot(&id).unwrap();
        assert_eq!(other.list[there as usize].origin, Origin::Project);
        assert_eq!(other.raw(there).unwrap().maps().unwrap().color, m.color);
        // A copy of one of the app can be changed.
        let wood = lib.slot("wood").unwrap();
        let c = lib.copy(wood).unwrap();
        assert!(lib.list[c as usize].src.contains_key(&Slot::Normal));
        lib.remove(c).unwrap();
        assert!(lib.slot("wood").is_some());
        assert_eq!(Library::new(Some(dir.clone())).list.len(), STOCK.len() + 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
