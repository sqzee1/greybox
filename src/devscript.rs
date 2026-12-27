//! Input script for automated tests (GREYBOX_SCRIPT variable).
//!
//! Each line is one step: `move x y`, `down`, `up`, `click x y [right|middle]`,
//! `dclick x y`, `drag x1 y1 x2 y2 [right|middle]`, `key Name [ctrl] [shift] [alt]`,
//! `mods [ctrl] [shift] [alt]`, `scroll dy`, `text abc`, `shot file.ppm`,
//! `wait frames`, `sleep ms`, `copy`, `cut`, `paste`, `quit` and
//! `cam x y z yaw pitch` (degrees), which puts the 3D camera in a known place.
//! `plan cx cz height` shows the floor plan centered on (cx, cz), `height` studs tall.
//! `drop file.greybox` drops a file on the window as if dragged from a file manager.
//! `aim x y z` moves the mouse over a point of the scene and `pull x y z x y z`
//! drags from one point to another, wherever the camera is. `draw x y z x y z
//! [h]` makes a piece: it pulls the base, goes `h` studs up over the end and
//! clicks. `list` prints what is in the scene and what is selected. `clock`
//! starts counting again (see `clock.rs`).
//! `hold Name` and `release Name` keep a key down across the steps in between.

use eframe::egui::{self, pos2, Event, Modifiers, PointerButton, Pos2};
use glam::Vec3;
use std::collections::VecDeque;

enum Step {
    Ev(Event),
    Down(PointerButton),
    Up(PointerButton),
    Key(egui::Key, bool),
    Mods(Modifiers),
    Shot(String),
    Wait(u32),
    Sleep(u64),
    Cam([f32; 5]),
    Plan([f32; 3]),
    Drop(String),
    Aim(Vec3),
    List,
    Clock,
    Quit,
}

pub struct Script {
    steps: VecDeque<Step>,
    pub shots: VecDeque<String>,
    mods: Modifiers,
    pos: Pos2,
    wait: u32,
    pub want_shot: bool,
    /// Camera position and angles asked for by the script.
    pub cam: Option<[f32; 5]>,
    /// Floor plan view asked for by the script: center x, center z, visible height.
    pub plan: Option<[f32; 3]>,
    /// Print the scene after this frame.
    pub list: bool,
    pub quit: bool,
}

fn mods_from(words: &[&str]) -> Modifiers {
    let mut m = Modifiers::NONE;
    for w in words {
        match *w {
            "ctrl" => {
                m.ctrl = true;
                m.command = true;
            }
            "shift" => m.shift = true,
            "alt" => m.alt = true,
            _ => {}
        }
    }
    m
}

fn button(words: &[&str]) -> PointerButton {
    if words.contains(&"right") {
        PointerButton::Secondary
    } else if words.contains(&"middle") {
        PointerButton::Middle
    } else {
        PointerButton::Primary
    }
}

impl Script {
    pub fn load(path: &str) -> Option<Script> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut steps = VecDeque::new();
        let num = |w: &[&str], i: usize| w.get(i).and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
        for line in text.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            let Some(cmd) = w.first() else { continue };
            match *cmd {
                "move" => steps.push_back(Step::Ev(Event::PointerMoved(pos2(num(&w, 1), num(&w, 2))))),
                "down" => steps.push_back(Step::Down(button(&w))),
                "up" => steps.push_back(Step::Up(button(&w))),
                "click" | "dclick" => {
                    let b = button(&w);
                    steps.push_back(Step::Ev(Event::PointerMoved(pos2(num(&w, 1), num(&w, 2)))));
                    for _ in 0..if *cmd == "dclick" { 2 } else { 1 } {
                        steps.push_back(Step::Down(b));
                        steps.push_back(Step::Up(b));
                    }
                }
                "drag" => {
                    let b = button(&w);
                    let (a, z) = (pos2(num(&w, 1), num(&w, 2)), pos2(num(&w, 3), num(&w, 4)));
                    steps.push_back(Step::Ev(Event::PointerMoved(a)));
                    steps.push_back(Step::Down(b));
                    for i in 1..=8 {
                        steps.push_back(Step::Ev(Event::PointerMoved(a + (z - a) * (i as f32 / 8.0))));
                    }
                    steps.push_back(Step::Up(b));
                }
                "key" => {
                    if let Some(k) = w.get(1).and_then(|n| egui::Key::from_name(n)) {
                        steps.push_back(Step::Mods(mods_from(&w[2..])));
                        steps.push_back(Step::Key(k, true));
                        steps.push_back(Step::Key(k, false));
                        steps.push_back(Step::Mods(Modifiers::NONE));
                    } else {
                        eprintln!("script: unknown key in '{line}'");
                    }
                }
                "hold" | "release" => match w.get(1).and_then(|n| egui::Key::from_name(n)) {
                    Some(k) => steps.push_back(Step::Key(k, *cmd == "hold")),
                    None => eprintln!("script: unknown key in '{line}'"),
                },
                "mods" => steps.push_back(Step::Mods(mods_from(&w[1..]))),
                "scroll" => steps.push_back(Step::Ev(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, num(&w, 1)),
                    modifiers: mods_from(&w[2..]),
                })),
                "text" => steps.push_back(Step::Ev(Event::Text(w[1..].join(" ")))),
                "shot" => steps.push_back(Step::Shot(w.get(1).unwrap_or(&"shot.ppm").to_string())),
                "wait" => steps.push_back(Step::Wait(num(&w, 1) as u32)),
                "sleep" => steps.push_back(Step::Sleep(num(&w, 1) as u64)),
                "copy" => steps.push_back(Step::Ev(Event::Copy)),
                "cut" => steps.push_back(Step::Ev(Event::Cut)),
                "paste" => steps.push_back(Step::Ev(Event::Paste(String::new()))),
                "cam" => steps.push_back(Step::Cam([num(&w, 1), num(&w, 2), num(&w, 3), num(&w, 4), num(&w, 5)])),
                "plan" => steps.push_back(Step::Plan([num(&w, 1), num(&w, 2), num(&w, 3)])),
                "drop" => steps.push_back(Step::Drop(w[1..].join(" "))),
                "aim" => steps.push_back(Step::Aim(Vec3::new(num(&w, 1), num(&w, 2), num(&w, 3)))),
                "pull" => {
                    let (a, z) = (Vec3::new(num(&w, 1), num(&w, 2), num(&w, 3)), Vec3::new(num(&w, 4), num(&w, 5), num(&w, 6)));
                    steps.push_back(Step::Aim(a));
                    steps.push_back(Step::Down(button(&w)));
                    steps.extend((1..=8).map(|i| Step::Aim(a.lerp(z, i as f32 / 8.0))));
                    steps.push_back(Step::Up(button(&w)));
                }
                "draw" => {
                    // A whole piece: the base, then as tall as `h` or as the last one.
                    let (a, z) = (Vec3::new(num(&w, 1), num(&w, 2), num(&w, 3)), Vec3::new(num(&w, 4), num(&w, 5), num(&w, 6)));
                    steps.push_back(Step::Aim(a));
                    steps.push_back(Step::Down(PointerButton::Primary));
                    steps.extend((1..=8).map(|i| Step::Aim(a.lerp(z, i as f32 / 8.0))));
                    steps.push_back(Step::Up(PointerButton::Primary));
                    if w.len() > 7 {
                        steps.extend((1..=6).map(|i| Step::Aim(z + Vec3::Y * num(&w, 7) * i as f32 / 6.0)));
                    }
                    steps.push_back(Step::Down(PointerButton::Primary));
                    steps.push_back(Step::Up(PointerButton::Primary));
                }
                "clock" => steps.push_back(Step::Clock),
                "list" => steps.push_back(Step::List),
                "quit" => steps.push_back(Step::Quit),
                _ => {}
            }
        }
        Some(Script { steps, shots: VecDeque::new(), mods: Modifiers::NONE, pos: Pos2::ZERO, wait: 6, want_shot: false, cam: None, plan: None, list: false, quit: false })
    }

    /// Injects the next step into the frame's raw input. `see`: where a point
    /// of the scene is on the screen.
    pub fn feed(&mut self, raw: &mut egui::RawInput, see: impl Fn(Vec3) -> Option<Pos2>) {
        raw.modifiers = self.mods;
        // The real mouse and keyboard stay out of a scripted run.
        raw.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone | Event::MouseWheel { .. } | Event::MouseMoved(_) | Event::Key { .. } | Event::Text(_)));
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        let Some(step) = self.steps.pop_front() else { return };
        match step {
            Step::Ev(e) => {
                if let Event::PointerMoved(p) = &e {
                    self.pos = *p;
                }
                raw.events.push(e);
            }
            Step::Down(b) => raw.events.push(Event::PointerButton { pos: self.pos, button: b, pressed: true, modifiers: self.mods }),
            Step::Up(b) => raw.events.push(Event::PointerButton { pos: self.pos, button: b, pressed: false, modifiers: self.mods }),
            Step::Key(key, pressed) => raw.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: self.mods }),
            Step::Mods(m) => {
                self.mods = m;
                raw.modifiers = m;
            }
            Step::Shot(path) => {
                self.shots.push_back(path);
                self.want_shot = true;
                self.wait = 3;
            }
            Step::Wait(n) => self.wait = n,
            Step::Sleep(ms) => std::thread::sleep(std::time::Duration::from_millis(ms)),
            Step::Cam(c) => self.cam = Some(c),
            Step::Plan(p) => self.plan = Some(p),
            Step::Drop(list) => raw.dropped_files.extend(list.split('|').map(|p| egui::DroppedFile { path: Some(p.trim().into()), ..Default::default() })),
            Step::Aim(p) => match see(p) {
                Some(at) => {
                    self.pos = at;
                    raw.events.push(Event::PointerMoved(at));
                }
                None => eprintln!("script: {p} is not in view"),
            },
            Step::Clock => crate::clock::reset(),
            Step::List => self.list = true,
            Step::Quit => self.quit = true,
        }
    }
}
