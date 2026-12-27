//! The weather and music window, and the state of the music.

use crate::app::{Act, App};
use crate::art;
use crate::audio::{self, Sfx};
use crate::icons::{self, Icon};
use crate::panels::{self, semi};
use crate::theme::{mix, Theme};
use crate::weather::{Shade, WEATHERS};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};

const WIDTH: f32 = 470.0;

fn time(s: f32) -> String {
    format!("{}:{:02}", s as u32 / 60, s as u32 % 60)
}

/// Round button of the player.
fn round_btn(ui: &mut egui::Ui, t: &Theme, icon: Icon, size: f32, main: bool, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let (bg, fg) = if main { (mix(t.accent, Color32::WHITE, 0.12 * hov), t.on_accent) } else { (mix(t.widget, t.hover, hov), t.text) };
    let grow = if resp.is_pointer_button_down_on() { 0.94 } else { 1.0 + 0.05 * hov };
    ui.painter().circle_filled(rect.center(), size * 0.5 * grow, bg);
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), rect.size() * 0.42), icon, fg);
    resp.on_hover_text(tip).clicked()
}

/// An on/off switch. Returns true when it was flipped.
fn switch(ui: &mut egui::Ui, t: &Theme, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.14);
    ui.painter().rect_filled(rect, 10.0, mix(t.widget, t.accent, k));
    ui.painter().circle_filled(pos2(egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, k), rect.center().y), 7.0, mix(t.text_dim, t.on_accent, k));
    resp.clicked()
}

/// A picture that can be picked, with its name below.
fn card(ui: &mut egui::Ui, t: &Theme, size: egui::Vec2, name: &str, on: bool, paint: impl FnOnce(&egui::Painter, Rect)) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size + vec2(0.0, 24.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let pic = Rect::from_min_size(rect.min, size);
    paint(ui.painter(), pic);
    crate::viewport::round_corners(ui.painter(), pic, 9.0, t.window, t.border);
    if on || hov > 0.0 {
        let c = if on { t.accent } else { mix(Color32::TRANSPARENT, t.text, hov * 0.6) };
        ui.painter().rect_stroke(pic, 9.0, Stroke::new(2.0_f32, c), StrokeKind::Inside);
    }
    ui.painter().text(pos2(pic.center().x, rect.bottom() - 10.0), Align2::CENTER_CENTER, name, FontId::proportional(12.5), if on { t.text } else { mix(t.text_dim, t.text, hov) });
    resp.clicked()
}

pub fn open_folder(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Ok(mut child) = std::process::Command::new(program).arg(dir).spawn() {
        // Waited for on the side, so it does not stay behind as a zombie.
        std::thread::spawn(move || child.wait());
    }
}

impl App {
    // ---- music -------------------------------------------------------------

    pub fn start_music(&mut self) {
        self.audio.set_sfx(self.cfg.sfx_on, self.cfg.sfx_volume);
        self.audio.set_music_volume(self.cfg.music_volume);
        if self.cfg.music_on {
            self.play_music(self.cfg.music_track);
        }
    }

    pub fn refresh_music(&mut self) {
        self.albums = audio::albums();
    }

    /// The album in use, or the first one with something in it.
    fn album(&self) -> Option<&audio::Album> {
        self.albums.iter().find(|a| a.id == self.cfg.music_album && !a.tracks.is_empty()).or_else(|| self.albums.iter().find(|a| !a.tracks.is_empty()))
    }

    fn play_music(&mut self, track: usize) {
        let Some(id) = self.album().map(|a| a.id) else { return };
        self.cfg.music_album = id.to_string();
        self.cfg.music_on = true;
        if let Some(a) = self.album() {
            self.audio.playlist(a, track.min(a.tracks.len() - 1));
        }
    }

    fn toggle_music(&mut self) {
        let now = self.audio.now();
        if now.playing {
            self.cfg.music_on = false;
            self.audio.pause(true);
        } else if now.len > 0.0 {
            self.cfg.music_on = true;
            self.audio.pause(false);
        } else {
            self.play_music(self.cfg.music_track);
        }
        self.cfg.save();
    }

    /// Remembers the track, to start from it next time.
    pub fn keep_track(&mut self) {
        let now = self.audio.now();
        if now.len > 0.0 {
            self.cfg.music_track = now.index;
        }
    }

    // ---- window ------------------------------------------------------------

    pub fn ambience_window(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.ambience else { return };
        let t = self.theme();
        let mut open = true;
        let screen = ctx.screen_rect();
        egui::Window::new(tr!("Atmosphere", "Ambiente"))
            .id(egui::Id::new("ambience"))
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen.center() - vec2(0.0, 20.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(WIDTH.min(screen.width() - 60.0));
                let tabs = [(0, tr!("Weather", "Clima")), (1, tr!("Music", "Música"))];
                if let Some(i) = panels::segmented(ui, t, "ambience_tabs", &tabs, tab, true, t.field) {
                    self.ambience = Some(i);
                    self.sound(Sfx::Tool, 1.0);
                }
                ui.add_space(8.0);
                if tab == 0 {
                    self.weather_tab(ui);
                } else {
                    self.music_tab(ui);
                }
            });
        if !open {
            self.ambience = None;
        }
    }

    fn weather_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let mut on = self.cfg.weather_on;
        ui.horizontal(|ui| {
            ui.label(semi(tr!("Weather over the scene", "Clima na cena"), 13.0).color(t.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if switch(ui, t, &mut on) {
                    let w = crate::weather::index_of(&self.cfg.weather);
                    self.acts.push(Act::Weather(on.then_some(w)));
                }
            });
        });
        ui.label(egui::RichText::new(tr!("Sky, light, fog and what is in the air. It is only for the editor: exported files do not change.", "Céu, luz, neblina e o que está no ar. É só no editor: os arquivos exportados não mudam.")).size(12.0).color(t.text_dim));
        ui.add_space(6.0);
        const COLS: usize = 4;
        let w = ((ui.available_width() - 8.0 * (COLS - 1) as f32) / COLS as f32).floor();
        for (row, list) in WEATHERS.chunks(COLS).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (i, weather) in list.iter().enumerate() {
                    let current = self.cfg.weather_on && self.cfg.weather == weather.id;
                    if card(ui, t, vec2(w, (w * 0.62).round()), weather.name(), current, |p, r| art::weather(p, r, weather)) {
                        self.acts.push(Act::Weather(Some(row * COLS + i)));
                    }
                }
            });
        }
        let mut changed = false;
        panels::section(ui, t, tr!("SHADING", "SOMBREAMENTO"));
        let modes: Vec<(Shade, &str)> = Shade::ALL.iter().map(|s| (*s, s.name())).collect();
        if let Some(s) = panels::segmented(ui, t, "shade", &modes, self.shade, true, t.field) {
            self.acts.push(Act::Shade(s));
        }
        ui.label(egui::RichText::new(self.shade.tip()).size(12.0).color(t.text_dim));
        ui.add_space(4.0);
        changed |= ui
            .checkbox(&mut self.cfg.shadows, tr!("Shadows and soft shading", "Sombras e sombreado suave"))
            .on_hover_text(tr!("Sun shadows and soft shade where parts meet. Turn off on slow computers.", "Sombras do sol e sombreado suave onde as peças se encontram. Desligue em computadores lentos."))
            .changed();
        changed |= self.effect_options(ui);
        if changed {
            self.cfg.save();
        }
        ui.add_space(4.0);
    }

    /// Particles and the speed of the animations; also in the settings.
    pub fn effect_options(&mut self, ui: &mut egui::Ui) -> bool {
        let t = self.theme();
        let mut changed = ui.checkbox(&mut self.cfg.particles, tr!("Dust, snow, rain and leaves in the air", "Poeira, neve, chuva e folhas no ar")).changed();
        if ui.checkbox(&mut self.cfg.effects, tr!("Animations when placing, moving and removing", "Animações ao colocar, mover e remover")).changed() {
            self.fx.on = self.cfg.effects;
            changed = true;
        }
        ui.add_enabled_ui(self.cfg.effects, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr!("Speed of the animations", "Velocidade das animações"));
                let speeds = [(0.35, tr!("Very slow", "Bem lenta")), (0.6, tr!("Slow", "Lenta")), (1.0, "Normal"), (1.6, tr!("Fast", "Rápida"))];
                if let Some(s) = panels::segmented(ui, t, "anim_speed", &speeds, self.cfg.anim_speed, false, t.field) {
                    self.cfg.anim_speed = s;
                    changed = true;
                }
            });
        });
        changed
    }

    fn volume_row(ui: &mut egui::Ui, t: &Theme, icon: Icon, label: &str, v: &mut f32) -> egui::Response {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            icons::paint(ui.painter(), r.shrink(2.0), icon, t.text_dim);
            ui.add_sized([54.0, 18.0], egui::Label::new(egui::RichText::new(label).size(12.5).color(t.text_dim)).halign(egui::Align::LEFT));
            ui.spacing_mut().slider_width = (ui.available_width() - 48.0).max(60.0);
            let r = ui.add(egui::Slider::new(v, 0.0..=1.0).show_value(false));
            ui.label(egui::RichText::new(format!("{:.0}%", *v * 100.0)).size(12.0).color(t.text_dim));
            r
        })
        .inner
    }

    fn music_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        let now = self.audio.now();
        let started = now.len > 0.0;
        let track = if started { now.index } else { self.cfg.music_track };
        let playing = now.playing;
        let (album, album_name, title) = match self.album() {
            Some(a) => (a.id, a.name(), a.tracks.get(track).or(a.tracks.first()).map_or("", |t| t.title()).to_string()),
            None => (audio::MINE, tr!("No music", "Sem música"), String::new()),
        };

        // ---- player
        ui.horizontal(|ui| {
            let (pic, _) = ui.allocate_exact_size(vec2(104.0, 104.0), Sense::hover());
            art::cover(ui.painter(), pic, album);
            crate::viewport::round_corners(ui.painter(), pic, 10.0, t.window, t.border);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(egui::RichText::new(album_name).size(12.0).color(t.text_dim));
                ui.label(semi(title, 17.0).color(t.text));
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    // Same height for the three, so they share a center line.
                    ui.allocate_ui_with_layout(vec2(150.0, 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if round_btn(ui, t, Icon::Prev, 32.0, false, tr!("Previous", "Anterior")) {
                            self.audio.skip(-1);
                        }
                        let (icon, tip) = if playing { (Icon::Pause, tr!("Pause", "Pausar")) } else { (Icon::Play, tr!("Play", "Tocar")) };
                        if round_btn(ui, t, icon, 42.0, true, tip) {
                            self.toggle_music();
                        }
                        if round_btn(ui, t, Icon::Next, 32.0, false, tr!("Next", "Próxima")) {
                            self.audio.skip(1);
                        }
                    });
                });
            });
        });
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
        let line = Rect::from_center_size(pos2(bar.center().x, bar.top() + 5.0), vec2(bar.width(), 4.0));
        ui.painter().rect_filled(line, 2.0, t.widget);
        let k = if now.len > 0.0 { (now.pos / now.len).clamp(0.0, 1.0) } else { 0.0 };
        ui.painter().rect_filled(Rect::from_min_size(line.min, vec2(line.width() * k, 4.0)), 2.0, t.accent);
        for (at, align, s) in [(bar.left(), Align2::LEFT_CENTER, now.pos.min(now.len)), (bar.right(), Align2::RIGHT_CENTER, now.len)] {
            ui.painter().text(pos2(at, bar.bottom() - 4.0), align, time(s), FontId::proportional(11.0), t.text_dim);
        }
        ui.add_space(4.0);

        // ---- volumes
        let r = Self::volume_row(ui, t, Icon::Note, tr!("Music", "Música"), &mut self.cfg.music_volume);
        if r.changed() {
            self.audio.set_music_volume(self.cfg.music_volume);
        }
        let mut save = r.drag_stopped() || (r.changed() && !r.dragged());
        let r = Self::volume_row(ui, t, Icon::Speaker, tr!("Sounds", "Sons"), &mut self.cfg.sfx_volume);
        if r.changed() {
            self.cfg.sfx_on = self.cfg.sfx_volume > 0.0;
            self.audio.set_sfx(self.cfg.sfx_on, self.cfg.sfx_volume);
        }
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            // Heard at the new volume.
            self.sound(Sfx::Place, 1.0);
            save = true;
        }
        if save {
            self.cfg.save();
        }

        // ---- albums and their tracks
        panels::section(ui, t, tr!("ALBUMS", "ÁLBUNS"));
        let shown = self.shell.album.unwrap_or(album);
        let mut view = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for a in &self.albums {
                if card(ui, t, vec2(96.0, 96.0), a.name(), a.id == shown, |p, r| art::cover(p, r, a.id)) {
                    view = Some(a.id);
                }
            }
        });
        if view.is_some() {
            self.shell.album = view;
            self.sound(Sfx::Tool, 1.0);
        }
        let tracks: Vec<String> = self.albums.iter().find(|a| a.id == shown).map_or(Vec::new(), |a| a.tracks.iter().map(|t| t.title().to_string()).collect());
        let mut play = None;
        if tracks.is_empty() {
            ui.label(
                egui::RichText::new(tr!("Put .ogg, .mp3 or .wav files in the folder and they show up here.", "Coloque arquivos .ogg, .mp3 ou .wav na pasta e eles aparecem aqui."))
                    .size(12.0)
                    .color(t.text_dim),
            );
        }
        egui::ScrollArea::vertical().id_salt("tracks").max_height(160.0).auto_shrink([false, true]).show(ui, |ui| {
            let w = ((ui.available_width() - 6.0) * 0.5).floor();
            for row in (0..tracks.len()).collect::<Vec<_>>().chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for &i in row {
                        let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
                        let on = shown == album && i == track && started;
                        let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                        let (bg, fg) = if on { (mix(t.window, t.accent, 0.22), t.text) } else { (mix(Color32::TRANSPARENT, t.hover, hov), mix(t.text_dim, t.text, hov)) };
                        ui.painter().rect_filled(rect, 7.0, bg);
                        let mark = Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(10.0, 10.0));
                        if on || resp.hovered() {
                            icons::paint(ui.painter(), mark, if on && playing { Icon::Note } else { Icon::Play }, if on { t.accent } else { fg });
                        } else {
                            ui.painter().text(mark.center(), Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(11.0), t.text_dim);
                        }
                        ui.painter().with_clip_rect(rect.shrink2(vec2(6.0, 0.0))).text(pos2(rect.left() + 28.0, rect.center().y), Align2::LEFT_CENTER, &tracks[i], FontId::proportional(12.5), fg);
                        if resp.clicked() {
                            play = Some(i);
                        }
                    }
                });
            }
        });
        if let Some(i) = play {
            self.cfg.music_album = shown.to_string();
            self.play_music(i);
            self.cfg.music_track = i;
            self.cfg.save();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(tr!("Open my music folder", "Abrir a pasta das minhas músicas")).clicked() {
                if let Some(d) = audio::user_folder() {
                    open_folder(&d);
                }
            }
            if ui.button(tr!("Refresh", "Atualizar")).clicked() {
                self.refresh_music();
            }
        });
        if cfg!(feature = "music") {
            ui.label(egui::RichText::new(tr!("Tracks by Deimox, from Pentagon Builder. Non-commercial use only.", "Faixas de Deimox, do Pentagon Builder. Só para uso não comercial.")).size(11.0).color(t.text_dim));
        }
    }
}
