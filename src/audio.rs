//! Interface sounds and background music.
//!
//! Everything runs on a thread of its own: the interface only sends messages,
//! so opening the sound device or decoding a track never costs a frame. With
//! no sound device the thread just drops what it is asked to play.
//!
//! The sounds, the tracks and the way they are mixed come from Pentagon
//! Builder by Deimox (see `assets/LICENSE-pentagon-builder.txt`). The music
//! and the two rubber band sounds are for non-commercial use only; building
//! without the `music` feature leaves them out.

use rodio::buffer::SamplesBuffer;
use rodio::{ChannelCount, Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Sample, SampleRate, Source};
use std::collections::HashMap;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

macro_rules! sounds {
    ($($id:ident => $file:literal),* $(,)?) => {
        /// A short interface sound.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Sfx { $($id),* }

        impl Sfx {
            #[cfg(test)]
            const ALL: &'static [Sfx] = &[$(Sfx::$id),*];

            fn bytes(self) -> &'static [u8] {
                match self { $(Sfx::$id => include_bytes!(concat!("../assets/sounds/", $file, ".ogg"))),* }
            }
        }
    };
}

sounds! {
    Place => "colocar",
    Remove => "apagar",
    Select => "selecionar",
    Deselect => "desselecionar",
    Snap => "encaixar",
    Step => "passo",
    Swap => "trocar",
    Error => "erro",
    Grab => "pegar",
    Drop => "soltar",
    Confirm => "confirmar",
    Undo => "desfazer",
    Redo => "refazer",
    Extrude => "extrudar",
    Cut => "cortar",
    MenuOpen => "menu_abrir",
    MenuClose => "menu_fechar",
    Tool => "ferramenta",
    Turn => "girar",
    Group => "agrupar",
    Fuse => "fundir",
    Paint => "material",
    WheelOpen => "roda_abrir",
    WheelSlice => "roda_fatia",
    WheelConfirm => "roda_confirmar",
    WheelClose => "roda_fechar",
}

impl Sfx {
    /// Shortest time between two plays of the same sound.
    fn gap(self) -> Duration {
        Duration::from_millis(match self {
            Sfx::Snap | Sfx::WheelSlice => 40,
            Sfx::Step | Sfx::Turn => 60,
            _ => 30,
        })
    }
}

/// Pitch of the "placed" sound: small pieces ring high, large ones low.
/// `size` is the largest side, in studs.
pub fn place_pitch(size: f32) -> f32 {
    let m = (size * METERS).max(0.25);
    (1.5 - 0.22 * (m / 0.5).log2()).clamp(0.7, 1.5)
}

/// Meters in a stud: the sounds and effects were tuned in meters.
pub const METERS: f32 = 0.28;

// ---- music library ---------------------------------------------------------

#[derive(Clone, Debug)]
enum TrackData {
    #[cfg_attr(not(feature = "music"), allow(dead_code))]
    Builtin(&'static [u8]),
    File(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Track {
    title_en: String,
    title_pt: String,
    data: TrackData,
}

impl Track {
    pub fn title(&self) -> &str {
        tr!(self.title_en.as_str(), self.title_pt.as_str())
    }
}

pub struct Album {
    pub id: &'static str,
    pub tracks: Vec<Track>,
}

pub const AUTUMN: &str = "autumn";
pub const MINE: &str = "mine";

impl Album {
    pub fn name(&self) -> &'static str {
        if self.id == AUTUMN {
            tr!("Autumn", "Outono")
        } else {
            tr!("My music", "Minhas músicas")
        }
    }
}

#[cfg(feature = "music")]
fn builtin_tracks() -> Vec<Track> {
    let t = |en: &str, pt: &str, bytes: &'static [u8]| Track { title_en: en.into(), title_pt: pt.into(), data: TrackData::Builtin(bytes) };
    vec![
        t("Candle I", "Vela I", include_bytes!("../assets/music/vela_1.ogg")),
        t("Candle II", "Vela II", include_bytes!("../assets/music/vela_2.ogg")),
        t("Rain I", "Chuva I", include_bytes!("../assets/music/chuva_1.ogg")),
        t("Rain II", "Chuva II", include_bytes!("../assets/music/chuva_2.ogg")),
        t("Lantern I", "Lanterna I", include_bytes!("../assets/music/lanterna_1.ogg")),
        t("Lantern II", "Lanterna II", include_bytes!("../assets/music/lanterna_2.ogg")),
        t("Mist I", "Neblina I", include_bytes!("../assets/music/neblina_1.ogg")),
        t("Mist II", "Neblina II", include_bytes!("../assets/music/neblina_2.ogg")),
        t("Firefly I", "Vagalume I", include_bytes!("../assets/music/vagalume_1.ogg")),
        t("Firefly II", "Vagalume II", include_bytes!("../assets/music/vagalume_2.ogg")),
    ]
}

#[cfg(not(feature = "music"))]
fn builtin_tracks() -> Vec<Track> {
    Vec::new()
}

/// Folder where the user drops their own .ogg, .mp3 and .wav files.
pub fn user_folder() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("music"))
}

fn user_tracks(dir: &Path) -> Vec<Track> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Track> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).map_or(false, |e| ["ogg", "mp3", "wav"].contains(&e.to_ascii_lowercase().as_str())))
        .map(|p| {
            let name = p.file_stem().map_or_else(String::new, |s| s.to_string_lossy().replace('_', " "));
            Track { title_en: name.clone(), title_pt: name, data: TrackData::File(p) }
        })
        .collect();
    out.sort_by_key(|t| t.title_en.to_lowercase());
    out
}

pub fn albums() -> Vec<Album> {
    let mut out = vec![
        Album { id: AUTUMN, tracks: builtin_tracks() },
        Album { id: MINE, tracks: user_folder().map_or_else(Vec::new, |d| user_tracks(&d)) },
    ];
    out.retain(|a| a.id == MINE || !a.tracks.is_empty());
    out
}

// ---- interface side --------------------------------------------------------

enum Msg {
    Play(Sfx, f32),
    SfxVolume(f32),
    Stretch(f32),
    StretchEnd,
    MusicVolume(f32),
    /// Replaces the playlist and starts at this track.
    Playlist(Vec<Track>, usize),
    Pause(bool),
    /// Next (+1) or previous (-1) track.
    Skip(i32),
}

/// What the music is doing, for the player window.
#[derive(Clone, Copy, Default)]
pub struct Now {
    pub index: usize,
    pub playing: bool,
    pub pos: f32,
    pub len: f32,
}

pub struct Audio {
    tx: Option<mpsc::Sender<Msg>>,
    now: Arc<Mutex<Now>>,
    last: HashMap<Sfx, Instant>,
    sfx_on: bool,
    /// A size is being stretched right now (the rubber band is sounding).
    stretching: bool,
    seed: u32,
    /// Sounds asked for since the start, for the tests of the interface.
    pub log: Vec<Sfx>,
}

impl Audio {
    /// `silent` keeps the sound device closed (scripted tests).
    pub fn new(silent: bool) -> Audio {
        let now = Arc::new(Mutex::new(Now::default()));
        let tx = (!silent).then(|| {
            let (tx, rx) = mpsc::channel();
            let shared = now.clone();
            let _ = std::thread::Builder::new().name("audio".into()).spawn(move || Engine::new(shared).run(rx));
            tx
        });
        Audio { tx, now, last: HashMap::new(), sfx_on: true, stretching: false, seed: 0x9E37_79B9, log: Vec::new() }
    }

    fn send(&self, m: Msg) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(m);
        }
    }

    pub fn play(&mut self, s: Sfx) {
        self.play_at(s, 1.0);
    }

    pub fn play_at(&mut self, mut s: Sfx, mut pitch: f32) {
        if !self.sfx_on {
            return;
        }
        // While stretching the rubber band leads: each grid step becomes a small tick.
        if s == Sfx::Snap && self.stretching {
            (s, pitch) = (Sfx::Step, 1.0);
        }
        let now = Instant::now();
        if self.last.get(&s).map_or(false, |t| now - *t < s.gap()) {
            return;
        }
        self.last.insert(s, now);
        if self.tx.is_none() {
            self.log.push(s);
        }
        // A slightly different pitch every time, so repeats do not sound mechanical.
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let jitter = 0.97 + 0.06 * (self.seed >> 8) as f32 / (1u32 << 24) as f32;
        self.send(Msg::Play(s, (pitch * jitter).clamp(0.25, 4.0)));
    }

    /// Something is being stretched to this size, in studs.
    pub fn stretch(&mut self, size: f32) {
        if self.sfx_on {
            self.stretching = true;
            self.send(Msg::Stretch(size * METERS));
        }
    }

    pub fn stretch_end(&mut self) {
        if std::mem::take(&mut self.stretching) {
            self.send(Msg::StretchEnd);
        }
    }

    pub fn set_sfx(&mut self, on: bool, volume: f32) {
        self.sfx_on = on && volume > 0.0;
        self.send(Msg::SfxVolume(volume));
        if !self.sfx_on {
            self.stretch_end();
        }
    }

    pub fn set_music_volume(&self, v: f32) {
        self.send(Msg::MusicVolume(v));
    }

    pub fn playlist(&self, album: &Album, index: usize) {
        self.send(Msg::Playlist(album.tracks.clone(), index));
    }

    pub fn pause(&self, on: bool) {
        self.send(Msg::Pause(on));
    }

    pub fn skip(&self, by: i32) {
        self.send(Msg::Skip(by));
    }

    pub fn now(&self) -> Now {
        self.now.lock().map(|n| *n).unwrap_or_default()
    }
}

// ---- audio thread ----------------------------------------------------------

/// A sound decoded into memory.
#[derive(Clone)]
struct Clip {
    channels: ChannelCount,
    rate: SampleRate,
    data: Arc<[Sample]>,
}

impl Clip {
    fn decode(bytes: &'static [u8]) -> Option<Clip> {
        let d = Decoder::new(Cursor::new(bytes)).ok()?;
        let (channels, rate) = (d.channels(), d.sample_rate());
        Some(Clip { channels, rate, data: d.collect::<Vec<_>>().into() })
    }

    fn source(&self) -> SamplesBuffer {
        SamplesBuffer::new(self.channels, self.rate, self.data.to_vec())
    }
}

/// Opens a track. The length of the data is what lets the decoder find the
/// end of the file, and with it how long the track is.
fn open_track<R: Read + Seek + Send + Sync + 'static>(data: R, len: u64) -> Option<Decoder<R>> {
    Decoder::builder().with_data(data).with_byte_len(len).with_seekable(true).build().ok()
}

/// What to do once the music has faded out.
enum After {
    Nothing,
    Stop,
    Pause,
    Track(usize),
}

const FADE: f32 = 1.2;
const FADE_TRACK: f32 = 0.8;
const FADE_PAUSE: f32 = 0.4;
/// The tracks are quiet and the low-pass takes some more away: +2 dB.
const MUSIC_GAIN: f32 = 1.26;

struct Music {
    list: Vec<Track>,
    index: usize,
    player: Option<Player>,
    len: f32,
    paused: bool,
    volume: f32,
    /// Fade in progress: current level, target and speed (per second).
    level: f32,
    target: f32,
    speed: f32,
    after: After,
    gain: Arc<AtomicU32>,
}

/// The rubber band heard while something is being stretched.
#[derive(Default)]
struct Band {
    player: Option<Player>,
    active: bool,
    ending: bool,
    since: Option<Instant>,
    moved: Option<Instant>,
    value: f32,
    pitch: f32,
    /// Louder the faster it is pulled.
    pull: f32,
    level: f32,
}

struct Engine {
    out: Option<MixerDeviceSink>,
    /// The device went away: open the default one again.
    lost: Arc<AtomicBool>,
    /// When opening the device last failed, so it is not retried all the time.
    failed: Option<Instant>,
    clips: HashMap<Sfx, Option<Clip>>,
    band_clip: Option<Option<Clip>>,
    band_end: Option<Option<Clip>>,
    volume: f32,
    band: Band,
    music: Music,
    now: Arc<Mutex<Now>>,
}

impl Engine {
    fn new(now: Arc<Mutex<Now>>) -> Engine {
        Engine {
            out: None,
            lost: Arc::new(AtomicBool::new(false)),
            failed: None,
            clips: HashMap::new(),
            band_clip: None,
            band_end: None,
            volume: 0.6,
            band: Band::default(),
            music: Music {
                list: Vec::new(),
                index: 0,
                player: None,
                len: 0.0,
                paused: false,
                volume: 0.5,
                level: 0.0,
                target: 0.0,
                speed: 1.0,
                after: After::Nothing,
                gain: Arc::new(AtomicU32::new(0)),
            },
            now,
        }
    }

    fn run(mut self, rx: mpsc::Receiver<Msg>) {
        let mut last = Instant::now();
        loop {
            let m = &self.music;
            // Fades and the rubber band need a fine clock; a playing track only
            // needs a look now and then; with nothing going on the thread sleeps.
            let wait = if self.band.active || m.level != m.target {
                Some(Duration::from_millis(12))
            } else if m.player.is_some() && !m.paused {
                Some(Duration::from_millis(200))
            } else {
                None
            };
            let msg = match wait {
                Some(d) => match rx.recv_timeout(d) {
                    Ok(m) => Some(m),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                },
                None => match rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => return,
                },
            };
            let now = Instant::now();
            // After a sleep nothing was fading, so a long gap is not a long step.
            let dt = (now - last).as_secs_f32().min(0.25);
            last = now;
            self.tick(dt, now);
            if let Some(m) = msg {
                self.handle(m, now);
            }
            // Whatever else is already waiting, in one go.
            while let Ok(m) = rx.try_recv() {
                self.handle(m, now);
            }
            self.publish();
        }
    }

    fn device(&mut self) -> Option<&MixerDeviceSink> {
        if self.lost.swap(false, Relaxed) {
            self.out = None;
            self.band.player = None;
        }
        if self.out.is_none() {
            if self.failed.map_or(false, |t| t.elapsed() < Duration::from_secs(5)) {
                return None;
            }
            let lost = self.lost.clone();
            let opened = DeviceSinkBuilder::from_default_device().and_then(|b| {
                b.with_error_callback(move |e: rodio::CpalError| {
                    use rodio::CpalErrorKind::*;
                    if matches!(e.kind(), DeviceNotAvailable | StreamInvalidated) {
                        lost.store(true, Relaxed);
                    }
                })
                .open_stream()
            });
            match opened {
                Ok(mut o) => {
                    o.log_on_drop(false);
                    self.out = Some(o);
                    self.failed = None;
                }
                Err(e) => {
                    if self.failed.is_none() {
                        eprintln!("greybox: no sound: {e}");
                    }
                    self.failed = Some(Instant::now());
                }
            }
        }
        self.out.as_ref()
    }

    fn play_clip(&mut self, clip: Option<Clip>, pitch: f32, volume: f32) {
        let Some(c) = clip else { return };
        if let Some(out) = self.device() {
            out.mixer().add(c.source().speed(pitch).amplify(volume));
        }
    }

    fn handle(&mut self, m: Msg, now: Instant) {
        match m {
            Msg::Play(s, pitch) => {
                let clip = self.clips.entry(s).or_insert_with(|| Clip::decode(s.bytes())).clone();
                self.play_clip(clip, pitch, self.volume);
            }
            Msg::SfxVolume(v) => self.volume = v.clamp(0.0, 1.0),
            Msg::Stretch(size) => self.stretch(size, now),
            Msg::StretchEnd => self.stretch_end(now),
            Msg::MusicVolume(v) => {
                self.music.volume = v.clamp(0.0, 1.0);
                self.music.apply();
            }
            Msg::Playlist(list, index) => {
                let sounding = self.music.sounding();
                self.music.list = list;
                if self.music.list.is_empty() {
                    self.music.fade(0.0, FADE_TRACK, After::Stop);
                } else {
                    self.go_to(index.min(self.music.list.len() - 1), sounding);
                }
            }
            Msg::Pause(on) => {
                let m = &mut self.music;
                m.paused = on;
                if on {
                    m.fade(0.0, FADE_PAUSE, After::Pause);
                } else if let Some(p) = &m.player {
                    p.play();
                    m.fade(1.0, FADE_PAUSE, After::Nothing);
                } else if !m.list.is_empty() {
                    let i = m.index;
                    self.start(i);
                }
            }
            Msg::Skip(by) => {
                let n = self.music.list.len() as i32;
                if n == 0 {
                    return;
                }
                let sounding = self.music.sounding();
                let pos = self.music.player.as_ref().map_or(0.0, |p| p.get_pos().as_secs_f32());
                // "Previous" a few seconds in goes back to the start of the track.
                let by = if by < 0 && pos > 3.0 { 0 } else { by };
                let i = (self.music.index as i32 + by).rem_euclid(n) as usize;
                self.go_to(i, sounding);
            }
        }
    }

    /// Changes track, fading the current one out first when it can be heard.
    fn go_to(&mut self, i: usize, fade_out: bool) {
        self.music.index = i;
        if fade_out {
            self.music.fade(0.0, FADE_TRACK, After::Track(i));
        } else {
            self.start(i);
        }
    }

    fn start(&mut self, i: usize) {
        let Some(track) = self.music.list.get(i).cloned() else { return };
        self.music.player = None;
        self.music.index = i;
        self.music.paused = false;
        let gain = self.music.gain.clone();
        let Some(out) = self.device() else { return };
        let player = Player::connect_new(out.mixer());
        let len = match &track.data {
            TrackData::Builtin(b) => open_track(Cursor::new(*b), b.len() as u64).map(|d| {
                let len = d.total_duration();
                player.append(Lofi::new(d, gain));
                len
            }),
            TrackData::File(p) => std::fs::File::open(p).ok().and_then(|f| {
                let size = f.metadata().map_or(0, |m| m.len());
                let d = open_track(BufReader::new(f), size)?;
                let len = d.total_duration();
                player.append(Lofi::new(d, gain));
                Some(len)
            }),
        };
        let m = &mut self.music;
        m.len = len.flatten().map_or(0.0, |d| d.as_secs_f32());
        m.level = 0.0;
        m.player = Some(player);
        m.fade(1.0, FADE, After::Nothing);
        m.apply();
    }

    fn tick(&mut self, dt: f32, now: Instant) {
        self.tick_band(dt, now);

        let m = &mut self.music;
        if m.level != m.target {
            let step = m.speed * dt;
            m.level = if m.level < m.target { (m.level + step).min(m.target) } else { (m.level - step).max(m.target) };
            m.apply();
            if m.level == m.target {
                match std::mem::replace(&mut m.after, After::Nothing) {
                    After::Nothing => {}
                    After::Stop => m.player = None,
                    After::Pause => {
                        if let Some(p) = &m.player {
                            p.pause();
                        }
                    }
                    After::Track(i) => self.start(i),
                }
            }
        }
        // The track ended by itself (or the device came back): on to the next one.
        let m = &self.music;
        if !m.paused && !m.list.is_empty() {
            if self.lost.load(Relaxed) && m.player.is_some() {
                self.start(m.index);
            } else if m.player.as_ref().map_or(false, |p| p.empty()) {
                let next = (m.index + 1) % m.list.len();
                self.start(next);
            }
        }
    }

    fn publish(&self) {
        let m = &self.music;
        if let Ok(mut n) = self.now.lock() {
            *n = Now {
                index: m.index,
                playing: m.player.is_some() && !m.paused && !matches!(m.after, After::Stop),
                pos: m.player.as_ref().map_or(0.0, |p| p.get_pos().as_secs_f32()),
                len: m.len,
            };
        }
    }

    // ---- rubber band

    #[cfg(feature = "music")]
    fn band_bytes() -> Option<(&'static [u8], &'static [u8])> {
        Some((include_bytes!("../assets/sounds/elastico.ogg"), include_bytes!("../assets/sounds/elastico_solta.ogg")))
    }

    #[cfg(not(feature = "music"))]
    fn band_bytes() -> Option<(&'static [u8], &'static [u8])> {
        None
    }

    fn stretch(&mut self, size: f32, now: Instant) {
        let pitch = (0.62 + size.max(0.0).sqrt() * 0.35).clamp(0.84, 1.85);
        let b = &mut self.band;
        if !b.active || b.ending {
            *b = Band { active: true, since: Some(now), moved: Some(now), value: size, pitch, ..Band::default() };
            let clip = self.band_clip.get_or_insert_with(|| Self::band_bytes().and_then(|(a, _)| Clip::decode(a))).clone();
            if let (Some(c), Some(out)) = (clip, self.device()) {
                let p = Player::connect_new(out.mixer());
                p.set_volume(0.0);
                p.append(c.source().repeat_infinite());
                self.band.player = Some(p);
            }
            return;
        }
        if size == b.value {
            return;
        }
        let dt = b.moved.map_or(0.001, |t| (now - t).as_secs_f32().max(0.001));
        b.pull = b.pull.max(((size - b.value).abs() / dt / 3.0).clamp(0.0, 1.0));
        (b.value, b.moved) = (size, Some(now));
    }

    fn stretch_end(&mut self, now: Instant) {
        if !self.band.active || self.band.ending {
            return;
        }
        self.band.ending = true;
        if self.band.since.map_or(false, |t| now - t > Duration::from_millis(220)) {
            let clip = self.band_end.get_or_insert_with(|| Self::band_bytes().and_then(|(_, b)| Clip::decode(b))).clone();
            self.play_clip(clip, self.band.pitch.clamp(0.8, 1.8), self.volume);
        }
    }

    fn tick_band(&mut self, dt: f32, now: Instant) {
        let b = &mut self.band;
        if !b.active {
            return;
        }
        let moving = !b.ending && b.moved.map_or(false, |t| now - t < Duration::from_millis(350));
        if moving {
            let target = (0.62 + b.value.max(0.0).sqrt() * 0.35).clamp(0.84, 1.85);
            b.pitch += (target - b.pitch) * (dt * 6.0).min(1.0);
        }
        b.pull = (b.pull - dt * 1.2).max(0.0);
        // 80 ms up and down, so it never clicks.
        let step = dt / 0.08;
        b.level = if moving { (b.level + step).min(1.0) } else { (b.level - step).max(0.0) };
        if let Some(p) = &b.player {
            p.set_speed(b.pitch);
            p.set_volume(self.volume * (0.35 + 0.65 * b.pull) * b.level * b.level * 0.25);
        }
        if b.ending && b.level <= 0.0 {
            *b = Band::default();
        }
    }
}

impl Music {
    fn sounding(&self) -> bool {
        self.player.is_some() && !self.paused && self.level > 0.02
    }

    fn fade(&mut self, to: f32, secs: f32, after: After) {
        self.target = to;
        self.speed = 1.0 / secs;
        self.after = after;
        if self.level == to {
            // Already there: nudged so the next tick still runs what comes after.
            self.level = (to - 0.001).abs();
        }
    }

    fn apply(&self) {
        self.gain.store((self.level * self.volume * MUSIC_GAIN).to_bits(), Relaxed);
    }
}

// ---- the lo-fi sound of the music ------------------------------------------

struct Comb {
    buf: Vec<Sample>,
    at: usize,
    low: Sample,
}

impl Comb {
    fn new(len: usize) -> Comb {
        Comb { buf: vec![0.0; len.max(1)], at: 0, low: 0.0 }
    }

    fn step(&mut self, x: Sample) -> Sample {
        let y = self.buf[self.at];
        self.low = y * 0.6 + self.low * 0.4;
        self.buf[self.at] = x + self.low * 0.80;
        self.at = (self.at + 1) % self.buf.len();
        y
    }
}

/// One channel of the effect: low-pass, then a little room behind it.
struct Voice {
    /// Low-pass state (transposed direct form II).
    z: [Sample; 2],
    delay: Comb,
    combs: [Comb; 4],
}

/// Low-pass at 4 kHz, light room reverb and the fading volume, applied while playing.
struct Lofi<S> {
    src: S,
    gain: Arc<AtomicU32>,
    /// Current gain: follows the wanted one smoothly, sample by sample.
    g: f32,
    b: [Sample; 3],
    a: [Sample; 2],
    voices: Vec<Voice>,
    at: usize,
}

impl<S: Source> Lofi<S> {
    fn new(src: S, gain: Arc<AtomicU32>) -> Lofi<S> {
        let rate = src.sample_rate().get() as f32;
        let n = src.channels().get() as usize;
        let w = std::f32::consts::TAU * (4000.0 / rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * 0.6);
        let a0 = 1.0 + alpha;
        let b1 = (1.0 - cos) / a0;
        let ms = |v: f32| (v * 0.001 * rate) as usize;
        let voices = (0..n)
            .map(|c| {
                // A slightly different room on each side opens the sound up.
                let k = 1.0 + c as f32 * 0.021;
                Voice {
                    z: [0.0; 2],
                    delay: Comb::new(ms(40.0)),
                    combs: [Comb::new(ms(29.7 * k)), Comb::new(ms(37.1 * k)), Comb::new(ms(41.1 * k)), Comb::new(ms(43.7 * k))],
                }
            })
            .collect();
        Lofi { src, gain, g: 0.0, b: [b1 * 0.5, b1, b1 * 0.5], a: [-2.0 * cos / a0, (1.0 - alpha) / a0], voices, at: 0 }
    }
}

impl<S: Source> Iterator for Lofi<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let x = self.src.next()?;
        if self.at == 0 {
            let target = f32::from_bits(self.gain.load(Relaxed));
            self.g += (target - self.g) * 0.0012;
        }
        let n = self.voices.len();
        let v = &mut self.voices[self.at];
        self.at = (self.at + 1) % n;
        let y = self.b[0] * x + v.z[0];
        v.z[0] = self.b[1] * x - self.a[0] * y + v.z[1];
        v.z[1] = self.b[2] * x - self.a[1] * y;
        // Plain delay before the room: the comb's buffer without its feedback.
        let d = &mut v.delay;
        let late = std::mem::replace(&mut d.buf[d.at], y);
        d.at = (d.at + 1) % d.buf.len();
        let wet: Sample = v.combs.iter_mut().map(|c| c.step(late)).sum();
        Some((y + wet * 0.25 * 0.15) * self.g)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.src.size_hint()
    }
}

impl<S: Source> Source for Lofi<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.src.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.src.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.src.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.src.total_duration()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_decodes() {
        for s in Sfx::ALL {
            let c = Clip::decode(s.bytes()).unwrap_or_else(|| panic!("{s:?} does not decode"));
            assert!(c.data.len() > 500 && c.data.iter().any(|x| x.abs() > 0.01), "{s:?} is empty");
        }
    }

    #[test]
    fn placing_pitch_falls_with_size() {
        assert!(place_pitch(1.0) > place_pitch(8.0) && place_pitch(8.0) > place_pitch(40.0));
        assert_eq!(place_pitch(0.01), 1.5);
        assert_eq!(place_pitch(5000.0), 0.7);
    }

    #[cfg(feature = "music")]
    #[test]
    fn every_track_plays_through_the_effect() {
        let gain = Arc::new(AtomicU32::new(1f32.to_bits()));
        let tracks = builtin_tracks();
        assert_eq!(tracks.len(), 10);
        for t in &tracks {
            let TrackData::Builtin(b) = t.data else { unreachable!() };
            let d = open_track(Cursor::new(b), b.len() as u64).expect("decodes");
            let len = d.total_duration().expect("has a length").as_secs_f32();
            assert!(len > 30.0, "{} is {len} s long", t.title_en);
            let rate = d.sample_rate().get() as usize;
            let out: Vec<Sample> = Lofi::new(d, gain.clone()).take(rate * 2 * 6).collect();
            let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(out.iter().all(|x| x.is_finite()) && peak > 0.01 && peak < 1.5, "{} peaks at {peak}", t.title_en);
        }
    }

    #[test]
    fn low_pass_dulls_the_highs_only() {
        let level = |freq: f32| {
            let gain = Arc::new(AtomicU32::new(1f32.to_bits()));
            let s = rodio::source::SineWave::new(freq).take_duration(Duration::from_secs(1));
            let out: Vec<Sample> = Lofi::new(s, gain).collect();
            out[out.len() / 2..].iter().fold(0.0f32, |m, x| m.max(x.abs()))
        };
        assert!(level(300.0) > 0.8, "{}", level(300.0));
        assert!(level(12000.0) < 0.2, "{}", level(12000.0));
    }
}
