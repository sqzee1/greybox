//! Command search (F3 or Ctrl+K): type part of a name, pick with the arrows,
//! Enter runs it. The idea comes from Blender and from Pentagon Builder.

use crate::app::{Act, App, Opt, Tool};
use crate::audio::Sfx;
use crate::keys::{Cmd, Group, CMDS};
use crate::theme::mix;
use crate::weather::{Shade, WEATHERS};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Key, Sense, Stroke};

/// Rows shown at once.
const ROWS: usize = 11;

#[derive(Default)]
pub struct Palette {
    text: String,
    at: usize,
    /// First row shown.
    top: usize,
    opened: bool,
}

#[derive(Clone)]
enum Run {
    Cmd(Cmd),
    Act(Act),
}

struct Entry {
    name: String,
    keys: String,
    run: Run,
}

/// Lower case and without accents: "Edição" and "edicao" are the same search.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// How well a name answers the search, smaller is better, or none if it does not.
fn rank(name: &str, keys: &str, words: &[String]) -> Option<u8> {
    let name = plain(name);
    let all = format!("{name} {}", plain(keys));
    if !words.iter().all(|w| all.contains(w.as_str())) {
        return None;
    }
    let Some(first) = words.first() else { return Some(0) };
    Some(if name.starts_with(first.as_str()) {
        0
    } else if name.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(first.as_str())) {
        1
    } else {
        2
    })
}

impl App {
    /// Everything that makes sense right now.
    fn entries(&self) -> Vec<Entry> {
        let mesh = self.edit.is_some();
        let mut out = Vec::new();
        for info in CMDS {
            if info.hold || matches!(info.cmd, Cmd::Confirm | Cmd::Cancel | Cmd::Search | Cmd::Nudge(..) | Cmd::ToolWheel | Cmd::AddMenu | Cmd::BuildWheel) || (info.group() == Group::Mesh) != mesh && info.group() == Group::Mesh {
                continue;
            }
            let opt = match info.cmd {
                Cmd::Surface | Cmd::AxisSpace | Cmd::SnapToggle | Cmd::CutMode => true,
                _ => false,
            };
            if !opt {
                out.push(Entry { name: info.label().to_string(), keys: self.keys.text(info.cmd), run: Run::Cmd(info.cmd) });
            }
        }
        for o in Opt::ALL {
            let key = match o {
                Opt::Surface => self.keys.text(Cmd::Surface),
                Opt::Local => self.keys.text(Cmd::AxisSpace),
                Opt::Grid => self.keys.text(Cmd::SnapToggle),
                Opt::Cut => self.keys.text(Cmd::CutMode),
                _ => String::new(),
            };
            out.push(Entry { name: o.name().to_string(), keys: key, run: Run::Act(Act::Flip(o)) });
        }
        for s in Shade::ALL {
            out.push(Entry { name: format!("{}: {}", tr!("View mode", "Modo de vista"), s.name()), keys: String::new(), run: Run::Act(Act::Shade(s)) });
        }
        for (i, w) in WEATHERS.iter().enumerate() {
            out.push(Entry { name: format!("{}: {}", tr!("Weather", "Clima"), w.name()), keys: String::new(), run: Run::Act(Act::Weather(Some(i))) });
        }
        out.push(Entry { name: tr!("Weather: off", "Clima: desligado").into(), keys: String::new(), run: Run::Act(Act::Weather(None)) });
        for (i, t) in crate::theme::THEMES.iter().enumerate() {
            out.push(Entry { name: format!("{}: {}", tr!("Theme", "Tema"), t.display_name()), keys: String::new(), run: Run::Act(Act::Theme(i)) });
        }
        for (i, p) in self.presets.iter().enumerate() {
            out.push(Entry { name: format!("Preset: {}", p.name), keys: String::new(), run: Run::Act(Act::Stamp(i)) });
        }
        out
    }

    pub fn palette_ui(&mut self, ctx: &egui::Context) {
        let Some(mut pal) = self.palette.take() else { return };
        let t = self.theme();
        let words: Vec<String> = plain(&pal.text).split_whitespace().map(str::to_string).collect();
        let mut found: Vec<(u8, Entry)> = self.entries().into_iter().filter_map(|e| rank(&e.name, &e.keys, &words).map(|r| (r, e))).collect();
        found.sort_by_key(|f| f.0);
        let n = found.len();

        // The arrows and Enter are taken before the field sees them.
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            let mut take = |k| i.count_and_consume_key(egui::Modifiers::NONE, k);
            (take(Key::ArrowUp), take(Key::ArrowDown), take(Key::Enter) > 0, take(Key::Escape) > 0)
        });
        if n > 0 {
            pal.at = (pal.at.min(n - 1) + down + n - up.min(n)) % n;
        }
        if pal.at < pal.top {
            pal.top = pal.at;
        } else if pal.at >= pal.top + ROWS {
            pal.top = pal.at + 1 - ROWS;
        }
        let mut run = None;
        if enter && pal.opened {
            run = found.get(pal.at).map(|f| f.1.run.clone());
        }

        let screen = ctx.screen_rect();
        let w = 470.0f32.min(screen.width() - 40.0);
        let out = egui::Area::new(egui::Id::new("command_search")).order(egui::Order::Foreground).pivot(Align2::CENTER_TOP).fixed_pos(pos2(screen.center().x, (screen.height() * 0.16).max(20.0))).show(ctx, |ui| {
            egui::Frame::new()
                .fill(t.window)
                .stroke(Stroke::new(1.0_f32, t.border))
                .corner_radius(11)
                .inner_margin(egui::Margin::same(9))
                .shadow(egui::Shadow { offset: [0, 6], blur: 26, spread: 0, color: Color32::from_black_alpha(110) })
                .show(ui, |ui| {
                    ui.set_width(w);
                    let r = ui.add(egui::TextEdit::singleline(&mut pal.text).hint_text(tr!("Search for a command…", "Buscar um comando…")).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(8, 6)));
                    r.request_focus();
                    if r.changed() {
                        (pal.at, pal.top) = (0, 0);
                    }
                    ui.add_space(5.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
                    for (i, (_, e)) in found.iter().enumerate().skip(pal.top).take(ROWS) {
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 27.0), Sense::click());
                        if resp.hovered() && moved {
                            pal.at = i;
                        }
                        let on = pal.at == i;
                        if on {
                            ui.painter().rect_filled(r, 6.0, mix(t.window, t.accent, 0.32));
                        }
                        let key = ui.painter().layout_no_wrap(e.keys.clone(), FontId::proportional(11.5), t.text_dim);
                        let mut job = egui::text::LayoutJob::simple_singleline(e.name.clone(), FontId::proportional(13.0), if on { t.text } else { mix(t.text_dim, t.text, 0.7) });
                        job.wrap = egui::text::TextWrapping::truncate_at_width(w - key.size().x - 30.0);
                        let name = ui.painter().layout_job(job);
                        ui.painter().galley(pos2(r.left() + 9.0, r.center().y - name.size().y * 0.5), name, t.text);
                        ui.painter().galley(pos2(r.right() - 9.0 - key.size().x, r.center().y - key.size().y * 0.5), key, t.text_dim);
                        if resp.clicked() {
                            run = Some(e.run.clone());
                        }
                    }
                    if n == 0 {
                        ui.label(egui::RichText::new(tr!("No command with that name.", "Nenhum comando com esse nome.")).color(t.text_dim));
                    } else if n > ROWS {
                        ui.label(egui::RichText::new(trf!("{} of {n}", "{} de {n}", pal.at + 1)).size(11.0).color(t.text_dim));
                    }
                });
        });
        // The wheel goes through the list.
        let wheel = ctx.input(|i| i.raw_scroll_delta.y);
        if wheel != 0.0 && n > ROWS {
            pal.top = if wheel > 0.0 { pal.top.saturating_sub(2) } else { (pal.top + 2).min(n - ROWS) };
            pal.at = pal.at.clamp(pal.top, pal.top + ROWS - 1);
        }
        let away = pal.opened && ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().map_or(false, |p| !out.response.rect.contains(p)));
        pal.opened = true;
        match run {
            Some(r) => {
                self.sound(Sfx::Confirm, 1.0);
                match r {
                    Run::Cmd(c) => self.run_cmd(c),
                    Run::Act(a) => {
                        if matches!(a, Act::Stamp(_)) && self.edit.is_some() {
                            self.acts.push(Act::Tool(Tool::Select));
                        }
                        self.acts.push(a);
                    }
                }
            }
            None if esc || away => self.sound(Sfx::MenuClose, 1.0),
            None => self.palette = Some(pal),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_accents_and_prefers_the_beginning() {
        let w = |s: &str| plain(s).split_whitespace().map(str::to_string).collect::<Vec<_>>();
        assert_eq!(rank("Editar malha", "Tab", &w("edição")), None);
        assert_eq!(rank("Edição de malha", "Tab", &w("edicao")), Some(0));
        assert_eq!(rank("Sempre seguir a peça", "N", &w("peca seg")), Some(1));
        assert_eq!(rank("Duplicar", "Ctrl+D", &w("ctrl+d")), Some(2));
        assert_eq!(rank("Duplicar", "Ctrl+D", &[]), Some(0));
    }
}
