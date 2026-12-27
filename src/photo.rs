//! Photo mode: everything of the interface goes away and what is left is the
//! scene. The pictures are drawn apart from the screen, much larger and from
//! many exposures (see `render::Shot`), and saved as PNG.

use crate::app::{App, Tool};
use crate::audio::Sfx;
use crate::camera::Camera;
use crate::icons::Icon;
use crate::keys::{Cmd, Combo};
use crate::panels;
use crate::render::{FrameParams, Picture, Shot, SHOTS};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Rect, Stroke};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// How long a picture waits for materials that are still loading.
const MATS_WAIT: Duration = Duration::from_secs(20);

/// Longer side of the pictures, in pixels.
const SIZES: [(u8, &str, i32); 3] = [(0, "Full HD", 1920), (1, "4K", 3840), (2, "8K", 7680)];
/// Width over height; 0 is the one of the window.
const SHAPES: [(&str, f32); 7] = [("", 0.0), ("16:9", 16.0 / 9.0), ("21:9", 21.0 / 9.0), ("4:3", 4.0 / 3.0), ("1:1", 1.0), ("4:5", 0.8), ("9:16", 9.0 / 16.0)];
/// Seconds without touching the mouse until the bar goes away too.
const IDLE: f64 = 2.5;

/// What stays from one time to the next.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoCfg {
    pub size: u8,
    pub shape: String,
    /// Dust, snow, rain… of the weather.
    pub air: bool,
    pub part_grid: bool,
    pub ground_grid: bool,
    pub wireframe: bool,
}

impl Default for PhotoCfg {
    fn default() -> Self {
        PhotoCfg { size: 2, shape: String::new(), air: true, part_grid: false, ground_grid: false, wireframe: false }
    }
}

impl PhotoCfg {
    fn ratio(&self) -> Option<f32> {
        SHAPES.iter().find(|s| s.0 == self.shape && s.1 > 0.0).map(|s| s.1)
    }

    fn long(&self) -> i32 {
        SIZES[(self.size as usize).min(SIZES.len() - 1)].2
    }
}

enum Stage {
    Idle,
    /// The button was pressed: it starts with the next frame.
    Asked,
    /// The graphics card is on it.
    Taking,
    Saving(Receiver<Result<(PathBuf, [u32; 2]), String>>),
}

pub struct Photo {
    /// To put back when leaving.
    fov: f32,
    tool: Tool,
    /// Last time the mouse moved over the bar's life.
    woke: f64,
    /// When the last picture was taken, for the blink.
    blink: f64,
    stage: Stage,
    /// When the button was pressed.
    since: Instant,
    asked: i32,
    saved: Option<PathBuf>,
    /// A menu of the bar is open.
    menu: bool,
}

/// The part of the window that goes in the picture.
fn frame_in(rect: Rect, ratio: Option<f32>) -> Rect {
    let Some(r) = ratio else { return rect };
    let size = if rect.aspect_ratio() > r { vec2(rect.height() * r, rect.height()) } else { vec2(rect.width(), rect.width() / r) };
    Rect::from_center_size(rect.center(), size)
}

/// Pixels of a picture of this shape with this longer side, always even.
fn pixels(aspect: f32, long: i32) -> [i32; 2] {
    let short = |k: f32| ((long as f32 * k / 2.0).round() as i32 * 2).max(2);
    if aspect >= 1.0 { [long, short(1.0 / aspect)] } else { [short(aspect), long] }
}

/// The camera that sees only what is inside the frame.
fn narrowed(cam: &Camera, k: f32) -> Camera {
    let mut c = cam.clone();
    c.fov = 2.0 * ((cam.fov * 0.5).tan() * k).atan();
    c.ortho_h = cam.ortho_h * k;
    c
}

/// Folder where the pictures go.
fn album() -> PathBuf {
    if let Some(d) = std::env::var_os("GREYBOX_CONFIG_DIR").map(PathBuf::from).filter(|p| p.is_absolute()) {
        return d.join("photos");
    }
    let home = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default());
    pictures_dir(&home).unwrap_or_else(|| home.join("Pictures")).join("Greybox")
}

/// The pictures folder has the name of the user's language on Linux.
fn pictures_dir(home: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let conf = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    named_in(&std::fs::read_to_string(conf.join("user-dirs.dirs")).ok()?, home)
}

fn named_in(text: &str, home: &Path) -> Option<PathBuf> {
    let v = text.lines().find_map(|l| l.trim().strip_prefix("XDG_PICTURES_DIR="))?.trim().trim_matches('"');
    let p = match v.strip_prefix("$HOME/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(v),
    };
    p.is_absolute().then_some(p)
}

/// Saves the picture under the first number that is free.
fn save(pic: Picture, dir: &Path, name: &str) -> Result<(PathBuf, [u32; 2]), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::ImageEncoder;
    let [w, h] = pic.size;
    // From the bottom up, and without the transparency.
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    for row in pic.px.chunks_exact(w as usize * 4).rev() {
        rgb.extend(row.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
    }
    drop(pic.px);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_.()".contains(c) { c } else { '_' }).collect();
    for n in 1..100_000 {
        let path = dir.join(format!("{safe} {n:03}.png"));
        // Never over another one.
        if path.exists() {
            continue;
        }
        // It only gets its name when it is whole.
        let part = path.with_extension("part");
        let file = match std::fs::OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        let out = std::io::BufWriter::with_capacity(1 << 20, file);
        let done = PngEncoder::new_with_quality(out, CompressionType::Fast, FilterType::Adaptive).write_image(&rgb, w, h, image::ExtendedColorType::Rgb8);
        return match done.map_err(|e| e.to_string()).and_then(|()| std::fs::rename(&part, &path).map_err(|e| e.to_string())) {
            Ok(()) => Ok((path, pic.size)),
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                Err(e)
            }
        };
    }
    Err(tr!("the folder is full", "a pasta está cheia").into())
}

impl App {
    pub fn toggle_photo(&mut self, now: f64) {
        if self.photo.is_some() {
            return self.leave_photo();
        }
        // Whatever was going on ends here.
        if self.modal.is_some() {
            self.modal_cancel();
        }
        self.exit_edit();
        self.drop_drag();
        self.end_wall();
        self.hover = None;
        self.photo = Some(Photo { fov: self.cam.fov, tool: self.tool, woke: now, blink: f64::NEG_INFINITY, stage: Stage::Idle, since: Instant::now(), asked: 0, saved: None, menu: false });
        self.set_tool(Tool::Select);
        self.toast = None;
        // What only helps to build (cuts, what is dimmed) is not drawn.
        self.dirty = true;
        self.sound(Sfx::MenuOpen, 1.0);
    }

    pub fn leave_photo(&mut self) {
        let Some(p) = self.photo.take() else { return };
        self.cam.fov = p.fov;
        self.tool = p.tool;
        self.dirty = true;
        self.drop_shot();
        self.cfg.save();
        self.sound(Sfx::MenuClose, 1.0);
        // The one being written to the disk goes on by itself.
        if let Stage::Saving(rx) = p.stage {
            self.late_photo = Some(rx);
        }
    }

    /// The app is closing: the pictures being written are finished first.
    pub fn end_photos(&mut self) {
        let now = match self.photo.take().map(|p| p.stage) {
            Some(Stage::Saving(rx)) => Some(rx),
            _ => None,
        };
        for rx in now.into_iter().chain(self.late_photo.take()) {
            let _ = rx.recv_timeout(Duration::from_secs(60));
        }
    }

    fn drop_shot(&mut self) {
        if let Ok(mut r) = self.renderer.lock() {
            r.stop_shot = r.shot.is_some();
            r.picture = None;
        }
    }

    /// A picture is being drawn: the scene has to hold still.
    pub fn posing(&self) -> bool {
        self.photo.as_ref().map_or(false, |p| matches!(p.stage, Stage::Asked | Stage::Taking))
    }

    fn ask_photo(&mut self) {
        if let Some(p) = self.photo.as_mut().filter(|p| matches!(p.stage, Stage::Idle)) {
            p.stage = Stage::Asked;
            p.since = Instant::now();
            p.saved = None;
            self.toast = None;
        }
    }

    /// The keys of the mode. The camera has its own.
    pub fn photo_keys(&mut self, ctx: &egui::Context, now: f64) {
        let keys: Vec<Combo> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } => Some(Combo::from_event(*key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        for k in keys {
            if k.key == Key::Escape {
                if self.posing() {
                    self.drop_shot();
                    if let Some(p) = &mut self.photo {
                        p.stage = Stage::Idle;
                    }
                    self.say(tr!("Picture cancelled", "Foto cancelada"), false, now);
                } else {
                    self.leave_photo();
                }
            } else if k == Combo::plain(Key::Space) || k == Combo::plain(Key::Enter) || self.keys.find(k, false) == Some(Cmd::Photo) {
                self.ask_photo();
            } else if self.keys.find(k, false) == Some(Cmd::FullScreen) {
                self.run_cmd(Cmd::FullScreen);
            }
        }
    }

    /// Hands the picture that was asked for to the renderer. `params` are the
    /// ones of the screen.
    pub fn photo_shot(&mut self, params: &FrameParams, rect: Rect, ppp: f32) {
        let frame = frame_in(rect, self.cfg.photo.ratio());
        let t = self.theme();
        let loading = self.mats.busy();
        let Some(p) = self.photo.as_mut().filter(|p| matches!(p.stage, Stage::Asked)) else { return };
        // Materials still on their way would be missing from the picture.
        if loading && p.since.elapsed() < MATS_WAIT {
            return;
        }
        let size = pixels(frame.aspect_ratio(), self.cfg.photo.long());
        let aspect = size[0] as f32 / size[1] as f32;
        let mut params = *params;
        params.view_proj = narrowed(&self.cam, frame.height() / rect.height()).view_proj(aspect);
        // The piece of the background that is inside the frame.
        let at = |y: f32| {
            let k = (y - rect.top()) / rect.height();
            let c = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) / 255.0;
            [c(t.sky_top.r(), t.sky_bottom.r()), c(t.sky_top.g(), t.sky_bottom.g()), c(t.sky_top.b(), t.sky_bottom.b())]
        };
        let shot = Shot::new(size, params, size[1] as f32 / (frame.height() * ppp), [at(frame.top()), at(frame.bottom())]);
        p.asked = size[0].max(size[1]);
        if let Ok(mut r) = self.renderer.lock() {
            r.picture = None;
            r.stop_shot = false;
            r.shot = Some(shot);
            p.stage = Stage::Taking;
        }
    }

    /// Follows the picture from the graphics card to the disk.
    fn poll_photo(&mut self, ctx: &egui::Context, now: f64) {
        let name = self.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "Greybox".to_string(), |s| s.to_string_lossy().to_string());
        let Some(p) = &mut self.photo else { return };
        match &p.stage {
            Stage::Asked => ctx.request_repaint(),
            Stage::Taking => {
                ctx.request_repaint();
                let got = self.renderer.lock().ok().and_then(|mut r| r.picture.take());
                match got {
                    Some(Ok(pic)) => {
                        let (tx, rx) = channel();
                        let (dir, ctx) = (album(), ctx.clone());
                        std::thread::spawn(move || {
                            let _ = tx.send(save(pic, &dir, &name));
                            ctx.request_repaint();
                        });
                        p.stage = Stage::Saving(rx);
                        p.blink = now;
                        p.woke = now;
                        self.sound(Sfx::Confirm, 1.25);
                    }
                    Some(Err(e)) => {
                        p.stage = Stage::Idle;
                        self.say(trf!("Could not take the picture: {e}", "Não foi possível tirar a foto: {e}"), true, now);
                        self.sound(Sfx::Error, 1.0);
                    }
                    None => {}
                }
            }
            Stage::Saving(rx) => {
                let Ok(done) = rx.try_recv() else { return };
                let asked = p.asked;
                p.stage = Stage::Idle;
                p.woke = now;
                if let Ok((path, _)) = &done {
                    p.saved = Some(path.clone());
                }
                self.tell_photo(done, asked, now);
            }
            _ => {}
        }
    }

    fn tell_photo(&mut self, done: Result<(PathBuf, [u32; 2]), String>, asked: i32, now: f64) {
        match done {
            Ok((path, [w, h])) => {
                let name = path.display();
                let less = if (w.max(h) as i32) < asked { tr!(" · the most this graphics card can take", " · o máximo que esta placa de vídeo aguenta") } else { "" };
                self.say(trf!("Picture saved: {name} · {w} × {h}{less}", "Foto salva: {name} · {w} × {h}{less}"), false, now);
            }
            Err(e) => self.say(trf!("Could not save the picture: {e}", "Não foi possível salvar a foto: {e}"), true, now),
        }
    }

    /// A picture that was still being saved when the mode was left.
    pub fn poll_late_photo(&mut self, now: f64) {
        if let Some(done) = self.late_photo.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.late_photo = None;
            self.tell_photo(done, 0, now);
        }
    }

    /// What there is over the scene: the bands outside the frame and, while
    /// the mouse moves, a bar at the bottom.
    pub fn photo_ui(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.poll_photo(ctx, now);
        let t = self.theme();
        let rect = ctx.screen_rect();
        let frame = frame_in(rect, self.cfg.photo.ratio());
        let over = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("photo_frame")));
        for band in [
            Rect::from_min_max(rect.min, pos2(rect.right(), frame.top())),
            Rect::from_min_max(pos2(rect.left(), frame.bottom()), rect.max),
            Rect::from_min_max(pos2(rect.left(), frame.top()), pos2(frame.left(), frame.bottom())),
            Rect::from_min_max(pos2(frame.right(), frame.top()), pos2(rect.right(), frame.bottom())),
        ] {
            if band.width() > 0.5 && band.height() > 0.5 {
                over.rect_filled(band, 0.0, Color32::from_black_alpha(205));
            }
        }
        let Some(p) = &mut self.photo else { return };
        let since = (now - p.blink) as f32;
        if since < 0.35 {
            over.rect_filled(frame, 0.0, Color32::from_white_alpha((150.0 * (1.0 - since / 0.35).powi(2)) as u8));
            ctx.request_repaint();
        }

        let bar_id = egui::Id::new("photo_bar");
        let bar_at: Rect = ctx.data(|d| d.get_temp(bar_id)).unwrap_or(Rect::NOTHING);
        let (moved, on_bar, flying) = ctx.input(|i| {
            let on = i.pointer.latest_pos().map_or(false, |m| bar_at.expand(6.0).contains(m));
            (i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_click(), on, i.pointer.any_down() && !on)
        });
        let busy = !matches!(p.stage, Stage::Idle);
        if (moved && !flying) || on_bar || p.menu || busy {
            p.woke = now;
        }
        let left = IDLE - (now - p.woke);
        let show = ctx.animate_bool_with_time(bar_id.with("in"), left > 0.0, 0.22);
        if left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        } else {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
        self.overlay_rects.clear();
        let done = match p.stage {
            Stage::Asked => Some(0.0),
            Stage::Taking => Some(self.renderer.lock().ok().and_then(|r| r.shot.as_ref().map(|s| s.done as f32 / SHOTS as f32)).unwrap_or(1.0)),
            Stage::Saving(_) => Some(1.0),
            Stage::Idle => None,
        };
        let waiting = matches!(p.stage, Stage::Asked);
        let saved = p.saved.is_some();
        let (mut take, mut leave, mut folder, mut changed, mut menu) = (false, false, false, false, false);
        let mut lens = self.cam.fov.to_degrees();
        let ortho = self.cam.is_ortho();
        if show > 0.01 {
            let cfg = &mut self.cfg.photo;
            let esc = tr!("Leave (Esc)", "Sair (Esc)");
            let out = egui::Area::new(bar_id)
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, [0.0, -18.0 + 14.0 * (1.0 - show)])
                .interactable(show > 0.5)
                .show(ctx, |ui| {
                    ui.set_opacity(show);
                    egui::Frame::new().fill(t.panel).stroke(Stroke::new(1.0_f32, t.border)).corner_radius(panels::ISLAND_R).inner_margin(egui::Margin::symmetric(8, 5)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(k) = done {
                                let label = if k >= 1.0 {
                                    tr!("Saving…", "Salvando…").to_string()
                                } else if waiting {
                                    tr!("Waiting for the materials…", "Esperando os materiais…").to_string()
                                } else { trf!("Taking the picture… {:.0}%", "Fotografando… {:.0}%", k * 100.0) };
                                ui.add(egui::ProgressBar::new(k).desired_width(320.0).fill(t.accent).text(egui::RichText::new(label).color(t.text)));
                                return;
                            }
                            let sizes = SIZES.map(|(i, name, _)| (i, name));
                            if let Some(s) = panels::segmented(ui, t, "photo_size", &sizes, cfg.size.min(2), false, t.field) {
                                cfg.size = s;
                                changed = true;
                            }
                            let name = |s: &str| if s.is_empty() { tr!("Window", "Janela").to_string() } else { s.to_string() };
                            let m = ui.menu_button(name(&cfg.shape), |ui| {
                                for (s, _) in SHAPES {
                                    if ui.selectable_label(cfg.shape == s, name(s)).clicked() {
                                        cfg.shape = s.to_string();
                                        changed = true;
                                        ui.close_menu();
                                    }
                                }
                            });
                            menu |= m.inner.is_some();
                            m.response.on_hover_text(tr!("Shape of the picture", "Formato da foto"));
                            if !ortho {
                                ui.add(egui::DragValue::new(&mut lens).range(10.0..=110.0).speed(0.25).max_decimals(0).suffix("°")).on_hover_text(tr!("Lens: a small angle brings things closer", "Lente: um ângulo menor aproxima as coisas"));
                            }
                            let m = ui.menu_button(tr!("Show", "Mostrar"), |ui| {
                                ui.set_min_width(190.0);
                                changed |= ui.checkbox(&mut cfg.air, tr!("Particles of the weather", "Partículas do clima")).changed();
                                changed |= ui.checkbox(&mut cfg.part_grid, tr!("Grid on the parts", "Grade nas peças")).changed();
                                changed |= ui.checkbox(&mut cfg.ground_grid, tr!("Ground grid", "Grade do chão")).changed();
                                changed |= ui.checkbox(&mut cfg.wireframe, tr!("Edges (wireframe)", "Arestas (wireframe)")).changed();
                            });
                            menu |= m.inner.is_some();
                            take = panels::accent_btn(ui, t, Some(Icon::Camera), tr!("Take Picture", "Fotografar")).on_hover_text(tr!("Space", "Espaço")).clicked();
                            if saved {
                                folder = panels::mini_btn(ui, t, Icon::Folder, tr!("Open the folder of the pictures", "Abrir a pasta das fotos"));
                            }
                            leave = panels::mini_btn(ui, t, Icon::Close, esc);
                        });
                        if done.is_none() {
                            ui.add_space(1.0);
                            ui.vertical_centered(|ui| {
                                ui.label(egui::RichText::new(tr!("Move with WASD and the right button · Space takes the picture · Esc leaves", "Ande com WASD e o botão direito · Espaço fotografa · Esc sai")).size(11.5).color(t.text_dim));
                            });
                        }
                    });
                })
                .response
                .rect;
            ctx.data_mut(|d| d.insert_temp(bar_id, out));
            self.overlay_rects.push(out);
        }
        self.cam.fov = lens.to_radians();
        if let Some(p) = &mut self.photo {
            p.menu = menu;
        }
        if changed {
            // The edges are built together with the parts.
            self.dirty = true;
            self.cfg.save();
        }
        if take {
            self.ask_photo();
        }
        if folder {
            crate::ambience::open_folder(&album());
        }
        if leave {
            self.leave_photo();
        }
        let above = if show > 0.01 { rect.bottom() - 88.0 } else { rect.bottom() - 24.0 };
        self.toast_ui(ctx, above);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_fits_and_the_lens_follows() {
        let win = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
        assert_eq!(frame_in(win, None), win);
        let tall = frame_in(win, Some(0.5));
        assert_eq!((tall.width(), tall.height(), tall.center()), (450.0, 900.0, win.center()));
        assert_eq!(pixels(16.0 / 9.0, 7680), [7680, 4320]);
        assert_eq!(pixels(9.0 / 16.0, 3840), [2160, 3840]);
        // The edge of the frame on screen is the edge of the picture.
        let cam = Camera::new();
        let wide = frame_in(win, Some(21.0 / 9.0));
        let k = wide.height() / win.height();
        let p = cam.pos + cam.forward() * 10.0 + cam.up() * (cam.fov * 0.5).tan() * 10.0 * k;
        let seen = narrowed(&cam, k).view_proj(wide.aspect_ratio()).project_point3(p);
        assert!((seen.y - 1.0).abs() < 1e-4, "{seen}");
    }

    #[test]
    fn pictures_are_saved_upright_and_never_over_another() {
        let dir = std::env::temp_dir().join(format!("greybox-photo-{}", std::process::id()));
        // Red at the bottom, blue on top, the way the card gives it.
        let pic = || Picture { size: [1, 2], px: vec![255, 0, 0, 255, 0, 0, 255, 255] };
        let (a, _) = save(pic(), &dir, "a/b").unwrap();
        let (b, _) = save(pic(), &dir, "a/b").unwrap();
        assert!(a != b && a.ends_with("a_b 001.png") && b.ends_with("a_b 002.png"));
        let img = image::open(&a).unwrap().to_rgb8();
        assert_eq!((img.get_pixel(0, 0).0, img.get_pixel(0, 1).0), ([0, 0, 255], [255, 0, 0]));
        for p in [&a, &b] {
            std::fs::remove_file(p).unwrap();
        }
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn finds_the_pictures_folder() {
        let home = Path::new("/home/x");
        assert_eq!(named_in("# a\nXDG_PICTURES_DIR=\"$HOME/Imagens\"\n", home), Some(home.join("Imagens")));
        assert_eq!(named_in("XDG_PICTURES_DIR=\"/mnt/fotos\"", home), Some("/mnt/fotos".into()));
        assert_eq!(named_in("XDG_MUSIC_DIR=\"$HOME/M\"", home), None);
    }
}
