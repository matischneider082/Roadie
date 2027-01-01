//! Automated checks for people and scripts without ears.
//!
//! * `--offline-check` plays a chord through the session, the rings and the engine without opening
//!   any device, and verifies the sound.
//! * `--smoke <seconds>` does the same in the real window with the real sound device, quietly.
//! * `--shot <file.png>` with `--smoke` also saves a picture of the window.
//!
//! Add words to `--smoke 1 --shot <file.png>` to picture one part of the interface instead. That needs
//! no sound device and never makes a sound:
//!
//! ```text
//! roadie --smoke 1 --shot mix.png view=mix size=1180x720 template=busy show=play,notes
//! ```
//!
//! | word | values |
//! |---|---|
//! | `view` | `play`, `arrange`, `mix`; the sheets `guitar`, `files`, `credits`; and those of [`Stage`]: `tuner`, `ask`, `ask-setup`, `ai-apps`, `mysounds`, `learn`, `playalong`, `practice`, `board`, `songs`, `song-pinned`, `session`, `session-live`, `knock` |
//! | `state` | what the view shows, for `tuner`, `board`, `songs`, the panels and `knock`; wrong names are answered with the right ones |
//! | `beside` | `play`, `arrange`, `mix`, `tuner`, `files` or `guitar`: what is shown with the panel "Session" or under a knock |
//! | `size` | logical pixels, default `1536x864` |
//! | `scale` | physical pixels per logical one, default that of the screen |
//! | `template` | `justPlay`, `slowSoul`, `empty`, `busy` (16 tracks, long names, long song), `sections` (a whole song as Create makes it), `design` (the song in the pictures of the design) |
//! | `tracks` | how many of them `design` has, if not its four |
//! | `region` | which one is meant by `region` and `editor`, counted from 0 |
//! | `open` | what lies on top of Arrange, where most of it is drawn only with `window=visible`: `track`, `added`, `drummer`, `menu`, `rename`, `tidy`, `transpose`, `more`, `grid`, `slot`; `select` and `several` turn `Select` on, `loop` and `far` show a region that goes on and a place without the playhead. For a song with sections: `section`, `copied`, `naming`, `renaming` |
//! | `show` | any of [`Moment`], separated by commas |
//! | `window` | `hidden` (default) or `visible`: next to the desktop or on it |
//! | `hold` | seconds to keep the window after the picture, to look into it with other tools |
//!
//! All checks print one line of JSON and never touch the user's songs or settings.

mod design;

use crate::{
    app::{self, App, Companion},
    files::{Places, Recovery},
    host::bridge::{AudioEnd, EngineId, Rig},
    studio::{guitar::GuitarInput, AudioState, Studio},
    ui::{
        ai::{Staged, STATES},
        arrange,
        guitar::Tab,
        jam,
        play::Shelf,
        tuner::{self, Ears},
        AskPage, OpenSheet, Popup, Selection, Ui, View,
    },
};
use eframe::{
    egui::{self, ScreenshotCallback, ViewportCommand},
    Frame,
};
use rh_model::*;
use rh_tuner::{Choice, Hint, Reading, State, Tuner, TunerConfig};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// E minor 9, spread as a guitarist would: string, key.
const CHORD: [(u8, u8); 5] = [(6, 40), (4, 54), (3, 55), (2, 62), (1, 67)];
/// The same as in the pictures of the design, and a G on all six strings.
const DM9: [(u8, u8); 5] = [(5, 50), (4, 53), (3, 60), (2, 64), (1, 69)];
const SIX: [(u8, u8); 6] = [(6, 43), (5, 47), (4, 50), (3, 55), (2, 59), (1, 67)];
const VELOCITY: u8 = 84;
/// Quiet: there may be people in the room.
const MASTER: f32 = 0.3;

/// A folder for one check, removed afterwards.
struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("roadie-check-{}", std::process::id())))
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn peak(l: &[f32], r: &[f32]) -> f32 {
    l.iter().chain(r).fold(0.0, |p, x| p.max(x.abs()))
}

// ---------------------------------------------------------------- without hardware

/// Render like an audio device would, in small blocks, and keep the result.
struct Offline {
    studio: Studio,
    end: AudioEnd,
    rig: Rig,
    slowest: Duration,
    spent: Duration,
    rendered: f32,
    finite: bool,
}

impl Offline {
    const BLOCK: usize = 128;

    fn new(places: Places, sample_rate: f32) -> Self {
        let (mut studio, end) = Studio::detached(egui::Context::default(), places);
        let id = EngineId {
            epoch: 1,
            sample_rate,
        };
        studio.attach(id);
        Self {
            studio,
            end,
            rig: Rig::new(id),
            slowest: Duration::ZERO,
            spent: Duration::ZERO,
            rendered: 0.0,
            finite: true,
        }
    }

    /// Returns the loudest sample of these seconds.
    fn play(&mut self, seconds: f32) -> f32 {
        let (mut l, mut r) = ([0.0; Self::BLOCK], [0.0; Self::BLOCK]);
        let blocks = (seconds * self.rig.id.sample_rate / Self::BLOCK as f32) as usize;
        let mut loudest = 0.0f32;
        for _ in 0..blocks {
            self.studio.tick();
            let start = Instant::now();
            self.end.render(&mut self.rig, &mut l, &mut r);
            let took = start.elapsed();
            self.spent += took;
            self.slowest = self.slowest.max(took);
            self.finite &= l.iter().chain(&r).all(|x| x.is_finite());
            loudest = loudest.max(peak(&l, &r));
        }
        self.rendered += blocks as f32 * Self::BLOCK as f32 / self.rig.id.sample_rate;
        loudest
    }
}

/// Exercise the engine at one sample rate and report what was heard.
fn offline(places: Places, sample_rate: f32) -> Value {
    let mut o = Offline::new(places, sample_rate);
    let silent_before = o.play(0.2);

    for (i, (string, key)) in CHORD.into_iter().enumerate() {
        o.studio.touch_on(i as u32 + 1, key, VELOCITY, string);
    }
    let chord = o.play(1.0);
    let voices = o.studio.status().voices;
    for i in 0..CHORD.len() {
        o.studio.touch_off(i as u32 + 1);
    }
    o.play(8.0);
    let after_chord = o.play(0.5);

    // The same path the guitar takes.
    o.rig.engine.midi(&[0x90, 64, 100]);
    let midi = o.play(0.5);
    let heard_midi = o.studio.status().keys != [0; 4];
    o.rig.engine.midi_disconnected();
    o.play(8.0);
    let after_midi = o.play(0.5);

    let block = Offline::BLOCK as f32 / sample_rate;
    let ok = o.finite
        && silent_before < 1e-4
        && (0.01..=1.0).contains(&chord)
        && voices as usize >= CHORD.len()
        && (0.01..=1.0).contains(&midi)
        && heard_midi
        && after_chord < 2e-3
        && after_midi < 2e-3;
    json!({
        "sampleRate": sample_rate,
        "ok": ok,
        "finite": o.finite,
        "peakBefore": silent_before,
        "peakChord": chord,
        "voices": voices,
        "peakAfterChord": after_chord,
        "peakMidiNote": midi,
        "peakAfterMidi": after_midi,
        "timesRealTime": o.rendered / o.spent.as_secs_f32().max(1e-6),
        "slowestBlockShare": o.slowest.as_secs_f32() / block,
    })
}

/// Run the offline check. Returns the report and whether all is well.
pub fn offline_check() -> (Value, bool) {
    let sandbox = Sandbox::new();
    let runs: Vec<Value> = [44_100.0, 48_000.0, 96_000.0]
        .into_iter()
        .map(|rate| offline(Places::under(&sandbox.0.join(format!("{rate}"))), rate))
        .collect();
    let ok = runs.iter().all(|r| r["ok"] == true);
    (json!({ "check": "offline", "ok": ok, "runs": runs }), ok)
}

// ---------------------------------------------------------------- with the real window

type Report = Arc<Mutex<Option<(Value, bool)>>>;

/// Plays a chord once there is sound, listens, reports, and closes the window.
struct Smoke {
    seconds: f32,
    opened: Instant,
    /// Since when there is sound. For a second nothing happens, to see whether the window rests.
    resting_since: Option<Instant>,
    resting_frames: u32,
    playing_since: Option<Instant>,
    released: bool,
    shot: Option<PathBuf>,
    peak: f32,
    load: f32,
    frames: u32,
    /// Seconds spent computing frames, without waiting for the screen.
    frame_cpu: f32,
    renderer: Option<String>,
    report: Report,
}

impl Companion for Smoke {
    fn frame(&mut self, ctx: &egui::Context, frame: &Frame, studio: &mut Studio, _: &mut Ui) {
        self.renderer.get_or_insert_with(|| renderer(frame));
        let status = studio.status();
        self.peak = self
            .peak
            .max(status.master_peak[0])
            .max(status.master_peak[1]);
        self.load = self.load.max(status.load);
        let Some(since) = self.playing_since else {
            return match studio.audio() {
                AudioState::Running { .. } => self.rest(ctx, studio),
                AudioState::Failed { message } => self.finish(ctx, studio, Some(message.clone())),
                AudioState::Starting if self.opened.elapsed() > Duration::from_secs(10) => self
                    .finish(
                        ctx,
                        studio,
                        Some("The sound did not start within 10 seconds.".into()),
                    ),
                AudioState::Starting => ctx.request_repaint(),
            };
        };
        ctx.request_repaint();
        self.frames += 1;
        self.frame_cpu += frame.info().cpu_usage.unwrap_or(0.0);
        let played = since.elapsed().as_secs_f32();
        if played > self.seconds * 0.5 {
            if let Some(path) = self.shot.take() {
                take_picture(ctx, path);
            }
        }
        if played > self.seconds * 0.7 && !self.released {
            self.released = true;
            (0..CHORD.len()).for_each(|i| studio.touch_off(SMOKE_FINGER + i as u32));
        }
        if played > self.seconds {
            self.finish(ctx, studio, None);
        }
    }
}

/// Far away from the numbers of real fingers.
const SMOKE_FINGER: u32 = u32::MAX - 16;

impl Smoke {
    const REST: Duration = Duration::from_millis(1000);

    fn rest(&mut self, ctx: &egui::Context, studio: &mut Studio) {
        let rested = self
            .resting_since
            .get_or_insert_with(Instant::now)
            .elapsed();
        if rested >= Self::REST {
            self.start(studio);
        }
        self.resting_frames += 1;
        ctx.request_repaint_after(Self::REST.saturating_sub(rested));
    }

    fn start(&mut self, studio: &mut Studio) {
        studio.dispatch(Action::SetMaster { volume: MASTER });
        for (i, (string, key)) in CHORD.into_iter().enumerate() {
            studio.touch_on(SMOKE_FINGER + i as u32, key, VELOCITY, string);
        }
        self.playing_since = Some(Instant::now());
    }

    fn finish(&mut self, ctx: &egui::Context, studio: &Studio, error: Option<String>) {
        let mut report = self.report.lock().unwrap();
        if report.is_some() {
            return;
        }
        let (latency, underruns) = match studio.audio() {
            AudioState::Running {
                latency_ms,
                underruns,
                ..
            } => (Some(*latency_ms), Some(*underruns)),
            _ => (None, None),
        };
        let ok = error.is_none() && self.peak > 0.005;
        let stream = studio.stream();
        let details = json!({
            "check": "smoke",
            "ok": ok,
            "error": error,
            "device": stream.map(|s| s.device.clone()),
            "sampleRate": stream.map(|s| s.sample_rate),
            "channels": stream.map(|s| s.channels),
            "periodFrames": stream.map(|s| s.period),
            "lowLatency": stream.map(|s| s.low_latency),
            "latencyMs": latency,
            "underruns": underruns,
            "peak": self.peak,
            "load": self.load,
            "guitar": format!("{:?}", studio.link()),
            "ports": studio.ports(),
            "renderer": self.renderer,
            "frameCpuMs": self.frame_cpu * 1000.0 / self.frames.max(1) as f32,
            "scale": ctx.pixels_per_point(),
            "windowPoints": [ctx.content_rect().width(), ctx.content_rect().height()],
            "secondsToSound": self.resting_since.map(|t| (t - self.opened).as_secs_f32()),
            "framesWhileResting": self.resting_frames,
            "framesPerSecond": self.playing_since.map(|t| self.frames as f32 / t.elapsed().as_secs_f32()),
        });
        *report = Some((details, ok));
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}

/// The graphics chip that draws the window.
fn renderer(frame: &Frame) -> String {
    use eframe::glow::{HasContext, RENDERER};
    // SAFETY: eframe keeps its OpenGL context current while it calls the app.
    let name = frame
        .gl()
        .map(|gl| unsafe { gl.get_parameter_string(RENDERER) });
    name.unwrap_or_default()
}

fn take_picture(ctx: &egui::Context, path: PathBuf) {
    let done = ScreenshotCallback::new(move |image| {
        let [w, h] = image.resolution();
        let rgb: Vec<u8> = image
            .pixels()
            .iter()
            .flat_map(|p| [p.r(), p.g(), p.b()])
            .collect();
        if let Err(e) = save_picture(&path, w, h, &rgb) {
            eprintln!("could not write {}: {e}", path.display());
        }
    });
    ctx.send_viewport_cmd(ViewportCommand::Screenshot(done));
}

fn save_picture(path: &Path, w: usize, h: usize, rgb: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    rh_lab::write_png(path, w, h, rgb)
}

/// Run the smoke test in a real window. Returns the report and whether all is well. With words on the
/// command line, see the top of this file, it takes that picture instead.
pub fn smoke(seconds: f32, shot: Option<PathBuf>) -> (Value, bool) {
    if let Some(shot) = &shot {
        match Scene::parse(std::env::args().skip(1)) {
            Ok(None) => {}
            Ok(Some(scene)) => return picture(scene, shot.clone()),
            Err(problem) => {
                return (
                    json!({ "check": "shot", "ok": false, "error": problem }),
                    false,
                )
            }
        }
    }
    let sandbox = Sandbox::new();
    let places = Places::under(&sandbox.0);
    let report: Report = Arc::default();
    let companion = Smoke {
        seconds: seconds.clamp(0.5, 60.0),
        opened: Instant::now(),
        resting_since: None,
        resting_frames: 0,
        playing_since: None,
        released: false,
        shot,
        peak: 0.0,
        load: 0.0,
        frames: 0,
        frame_cpu: 0.0,
        renderer: None,
        report: report.clone(),
    };
    let result = eframe::run_native(
        app::TITLE,
        app::options(None, true),
        Box::new(move |cc| {
            let studio = Studio::with_places(cc.egui_ctx.clone(), places);
            Ok(Box::new(App::new(cc, studio, Some(Box::new(companion)))))
        }),
    );
    if let Err(e) = result {
        return (
            json!({ "check": "smoke", "ok": false, "error": format!("No window: {e}") }),
            false,
        );
    }
    // The window is gone, so the studio has said goodbye and left its recovery file.
    let saved = Recovery::load(&Places::under(&sandbox.0)).is_ok_and(|r| r.is_some());
    let mut report = report.lock().unwrap().take();
    if let Some((details, ok)) = &mut report {
        details["savedOnExit"] = saved.into();
        *ok &= saved;
        details["ok"] = (*ok).into();
    }
    report.unwrap_or_else(|| {
        (
            json!({ "check": "smoke", "ok": false, "error": "The window was closed early." }),
            false,
        )
    })
}

// ---------------------------------------------------------------- pictures

/// A passing state of the interface, for `show=`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// The song runs.
    Play,
    /// A guitar plays a chord with one string bent.
    Notes,
    /// It plays the chord of the design, without a bend.
    Chord,
    /// It plays all six strings, as hard as it gets.
    Six,
    CountIn,
    Waiting,
    /// A take in progress, with notes.
    Record,
    /// The first region is selected.
    Region,
    /// The first region is open in the editor.
    Editor,
    Toast,
    Tempo,
    RecordMenu,
    ClickMenu,
    TrackMenu,
    /// A new song would replace unsaved work.
    Confirm,
    Keys,
    Learn,
    /// A sound from a category with few sounds.
    Few,
    /// Pretend that a Jamstik is plugged in.
    Guitar,
    /// Pretend that another program holds the guitar.
    Busy,
    /// Pretend that the sound device failed.
    NoSound,
    /// Some songs were saved, and the current one exported.
    Saved,
    /// The other parts of the guitar sheet.
    Tuning,
    HandsFree,
    Output,
    /// An AI app tries to connect while that is switched off.
    Knock,
    /// The cursor is in the field for a wish.
    Cursor,
    /// Every footswitch has switched its part of the sound off.
    Off,
    /// The last song was not opened again.
    HeldBack,
}

impl Moment {
    const ALL: [(&'static str, Self); 29] = [
        ("play", Self::Play),
        ("notes", Self::Notes),
        ("chord", Self::Chord),
        ("six", Self::Six),
        ("countIn", Self::CountIn),
        ("waiting", Self::Waiting),
        ("record", Self::Record),
        ("region", Self::Region),
        ("editor", Self::Editor),
        ("toast", Self::Toast),
        ("tempo", Self::Tempo),
        ("recordMenu", Self::RecordMenu),
        ("clickMenu", Self::ClickMenu),
        ("trackMenu", Self::TrackMenu),
        ("confirm", Self::Confirm),
        ("keys", Self::Keys),
        ("learn", Self::Learn),
        ("few", Self::Few),
        ("guitar", Self::Guitar),
        ("busy", Self::Busy),
        ("noSound", Self::NoSound),
        ("saved", Self::Saved),
        ("tuning", Self::Tuning),
        ("handsFree", Self::HandsFree),
        ("output", Self::Output),
        ("knock", Self::Knock),
        ("cursor", Self::Cursor),
        ("off", Self::Off),
        ("heldBack", Self::HeldBack),
    ];
}

/// Something that takes the place of a view, or stands beside the Play view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Tuner,
    Ask,
    AskSetup,
    AiApps,
    MySounds,
    Learn,
    PlayAlong,
    Practice,
    /// The pedalboard in Play.
    Board,
    /// "Which song?".
    Songs,
    SongPinned,
    /// The panel "Session" before there is one.
    Session,
    SessionLive,
    /// Somebody wants to join.
    Knock,
}

impl Stage {
    const ALL: [(&'static str, Self); 14] = [
        ("tuner", Self::Tuner),
        ("ask", Self::Ask),
        ("ask-setup", Self::AskSetup),
        ("ai-apps", Self::AiApps),
        ("mysounds", Self::MySounds),
        ("learn", Self::Learn),
        ("playalong", Self::PlayAlong),
        ("practice", Self::Practice),
        ("board", Self::Board),
        ("songs", Self::Songs),
        ("song-pinned", Self::SongPinned),
        ("session", Self::Session),
        ("session-live", Self::SessionLive),
        ("knock", Self::Knock),
    ];
}

/// What is typed into "Which song?".
const SEARCHES: [(&str, &str); 4] = [
    ("some", "feel"),
    ("empty", ""),
    ("many", "the"),
    ("none", "smoke on the water"),
];

/// Who stands at the door. With `full`, seven guests are in already.
const KNOCKING: [&str; 4] = ["one", "long", "several", "full"];

/// The pedalboard: as it is, a menu of its, or a sound made of the player's own guitar with the input in each of
/// its states.
const BOARDS: [&str; 13] = [
    "usual",
    "hot",
    "two",
    "voices",
    "kits",
    "amps",
    "live-off",
    "live-opening",
    "live-listening",
    "live-too-loud",
    "live-silent",
    "live-blocked",
    "live-panel",
];

/// What the tuner hears while it is pictured.
const TUNING: [&str; 17] = [
    "waiting",
    "flat",
    "sharp",
    "low",
    "inTune",
    "strum",
    "allInTune",
    "far",
    "fretted",
    "held",
    "anyNote",
    "switchOne",
    "noGuitar",
    "busy",
    "opening",
    "microphone",
    "noMicrophone",
];

fn ears(state: &str) -> Ears {
    match state {
        "noGuitar" => Ears::NoGuitar,
        "busy" => Ears::Busy(
            "Another program is using your Jamstik. Close Jamstik Creator, LOON or the other Roadie app."
                .into(),
        ),
        "opening" => Ears::Opening,
        "microphone" => Ears::Microphone("Microphone (built in)".into()),
        "noMicrophone" => Ears::Trouble {
            words: "Windows does not let this app use the microphone. Allow it under Privacy & security."
                .into(),
            permission: true,
            silent: false,
        },
        _ => Ears::Guitar,
    }
}

/// What the tuner reads when the D string is held down at the fifth fret.
fn fretted() -> Reading {
    let reading = Tuner::new(TunerConfig::default()).reading(0.0);
    Reading {
        state: State::Off,
        string: 4,
        note: reading.strings[3].note,
        hz: 196.2,
        cents: 501.0,
        hint: Hint::Fretted(5),
        ..reading
    }
}

impl Stage {
    /// Names for `state=`, the usual one first.
    fn states(self) -> Vec<&'static str> {
        let sessions = |live: bool| {
            let mine = jam::STATES.iter().filter(|s| s.1 == live);
            mine.map(|s| s.0).collect()
        };
        let of = |pages: &[AskPage]| {
            let mine = STATES.iter().filter(|s| pages.contains(&s.1));
            mine.map(|s| s.0).collect()
        };
        match self {
            Self::Tuner => TUNING.to_vec(),
            Self::Ask => of(&[AskPage::Ask, AskPage::Roadie]),
            Self::AskSetup => of(&[AskPage::Services, AskPage::Service, AskPage::Models]),
            Self::AiApps => of(&[AskPage::Apps]),
            Self::Session => sessions(false),
            Self::SessionLive => sessions(true),
            Self::Knock => KNOCKING.to_vec(),
            Self::Board => BOARDS.to_vec(),
            Self::Practice => vec!["chooser", "setup", "playing", "results"],
            Self::Songs => SEARCHES.map(|(state, _)| state).to_vec(),
            Self::SongPinned => vec!["sounds", "board", "drummer"],
            Self::Learn => vec![
                "horizontal",
                "vertical",
                "scale",
                "mode",
                "short",
                "long",
                "sounds",
            ],
            Self::MySounds => vec!["some", "none"],
            _ => vec![],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Scene {
    view: View,
    stage: Option<Stage>,
    /// One of [`Stage::states`]; empty for the usual one.
    state: String,
    sheet: Option<OpenSheet>,
    /// The tuner is open beside the panel "Session".
    tuner: bool,
    size: egui::Vec2,
    scale: Option<f32>,
    /// `None` is the busy song.
    template: Option<Template>,
    /// The song of the design instead, and with how many tracks when that is not 0.
    design: bool,
    /// A whole song with verses and choruses.
    sections: bool,
    tracks: usize,
    /// Which region is meant, counted from 0.
    region: Option<usize>,
    /// What is open on top of Arrange.
    open: Option<String>,
    show: Vec<Moment>,
    /// On the desktop instead of next to it.
    visible: bool,
    /// Seconds the window stays after the picture.
    hold: f32,
}

impl Scene {
    /// Both `view=mix` and `--view mix` are understood. `None` when no word is about a picture.
    fn parse(args: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let mut scene = Self {
            view: View::Play,
            stage: None,
            state: String::new(),
            sheet: None,
            tuner: false,
            size: egui::vec2(1536.0, 864.0),
            scale: None,
            template: Some(Template::JustPlay),
            design: false,
            sections: false,
            tracks: 0,
            region: None,
            open: None,
            show: vec![],
            visible: false,
            hold: 0.0,
        };
        let mut any = false;
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            let word = arg.trim_start_matches("--");
            let (key, value) = match word.split_once('=') {
                Some((key, value)) => (key, value.to_string()),
                None if word != arg => match args.next_if(|a| !a.starts_with("--")) {
                    Some(value) => (word, value),
                    None => continue,
                },
                None => continue,
            };
            let known = scene.set(key, &value);
            any |= known.ok_or_else(|| format!("{key}={value} is not known"))?;
        }
        let states = scene.stage.map(Stage::states).unwrap_or_default();
        let mut states = states;
        if scene.stage == Some(Stage::Practice) {
            states.extend(crate::ui::Ui::PRACTICE_STATES);
        }
        if scene.state.is_empty() {
            scene.state = states.first().copied().unwrap_or_default().into();
        } else if !states.contains(&scene.state.as_str()) {
            return Err(format!(
                "state={} is not known here. There are: {}",
                scene.state,
                states.join(", ")
            ));
        }
        Ok(any.then_some(scene))
    }

    /// `Some(false)` when the word is none of ours, `None` when its value makes no sense.
    fn set(&mut self, key: &str, value: &str) -> Option<bool> {
        match key {
            "view" => {
                self.sheet = match value {
                    "guitar" => Some(OpenSheet::Guitar),
                    "files" => Some(OpenSheet::Songs),
                    "credits" => Some(OpenSheet::Credits),
                    _ => None,
                };
                let stage = Stage::ALL.iter().find(|(name, _)| *name == value);
                self.stage = stage.map(|(_, stage)| *stage);
                if self.stage.is_none() && self.sheet.is_none() {
                    self.view = plain_view(value)?;
                }
            }
            "beside" if value == "tuner" => self.tuner = true,
            "beside" if value == "files" => self.sheet = Some(OpenSheet::Songs),
            "beside" if value == "guitar" => self.sheet = Some(OpenSheet::Guitar),
            "beside" => self.view = plain_view(value)?,
            "state" => self.state = value.into(),
            "size" => {
                let (w, h) = value.split_once('x')?;
                self.size = egui::vec2(w.parse().ok()?, h.parse().ok()?);
            }
            "hold" => {
                let sensible = |s: &f32| (0.0..=120.0).contains(s);
                self.hold = value.parse().ok().filter(sensible)?;
            }
            "scale" => {
                let sensible = |s: &f32| (0.5..=4.0).contains(s);
                self.scale = Some(value.parse().ok().filter(sensible)?);
            }
            "region" => self.region = Some(value.parse().ok()?),
            "open" => {
                let known = arrange::PRETENDED.contains(&value);
                self.open = known.then(|| Some(value.into()))?;
            }
            "tracks" => {
                let sensible = |n: &usize| (1..=MAX_TRACKS).contains(n);
                self.tracks = value.parse().ok().filter(sensible)?;
            }
            "template" => {
                self.design = value == "design";
                self.sections = value == "sections";
                self.template = match value {
                    "design" => Some(Template::SlowSoul),
                    "justPlay" => Some(Template::JustPlay),
                    "slowSoul" => Some(Template::SlowSoul),
                    "empty" | "sections" => Some(Template::Empty),
                    "busy" => None,
                    _ => return None,
                }
            }
            "window" => {
                self.visible = match value {
                    "visible" => true,
                    "hidden" => false,
                    _ => return None,
                }
            }
            "show" => {
                for name in value.split(',') {
                    let moment = Moment::ALL.iter().find(|(n, _)| *n == name)?;
                    self.show.push(moment.1);
                }
            }
            _ => return Some(false),
        }
        Some(true)
    }

    fn has(&self, moment: Moment) -> bool {
        self.show.contains(&moment)
    }
}

fn plain_view(name: &str) -> Option<View> {
    Some(match name {
        "play" => View::Play,
        "arrange" => View::Arrange,
        "mix" => View::Mix,
        _ => return None,
    })
}

/// Sets a scene, lets it run for a moment without any sound device, and takes the picture.
struct Photographer {
    scene: Scene,
    shot: Option<PathBuf>,
    end: AudioEnd,
    rig: Rig,
    frames: u32,
    /// Frames since the window has the size that was asked for.
    settled: u32,
    taken_at: Option<u32>,
    /// Seconds spent computing the frames before the picture, how many they were, and when the first of them was.
    frame_cpu: f32,
    measured: u32,
    settled_at: Option<Instant>,
    speed: Value,
    report: Report,
}

impl Photographer {
    /// The size arrives, then the scene plays, then the picture is taken.
    const WARM_UP: u32 = 25;

    /// Frames until the picture is taken. The tuner's light needs a moment of steady pitch.
    fn exposure(&self) -> u32 {
        match self.scene.stage {
            Some(Stage::Tuner) => 230,
            // What opens fades in first.
            _ if self.scene.open.is_some() => 260,
            _ => 70,
        }
    }

    /// Mode III, as the guitar sends it: strum a chord, then bend the G string by a semitone.
    fn strum(&mut self) {
        // Channels count from 0 here: the high e is on 1 and the low E on 6.
        for (string, key) in CHORD {
            self.bend(string, 0.0);
            self.rig.engine.midi(&[0x90 | string, key, VELOCITY]);
        }
        self.bend(3, 1.0);
    }

    /// The same without the bend, at this loudness.
    fn pluck(&mut self, notes: &[(u8, u8)], velocity: u8) {
        for (string, key) in notes {
            self.bend(*string, 0.0);
            self.rig.engine.midi(&[0x90 | string, *key, velocity]);
        }
    }

    /// Bend a string by so many semitones.
    fn bend(&mut self, string: u8, semis: f32) {
        let bend = (8192.0 + semis * 8192.0 / 48.0).round() as u16;
        let bytes = [0xE0 | string, (bend & 127) as u8, (bend >> 7) as u8];
        self.rig.engine.midi(&bytes);
    }

    /// Open strings at the pitch the picture is about, wavering a little as real ones do.
    fn tune(&mut self) {
        /// How far off each string is in cents, the high e first.
        const OFF: [f32; 6] = [3.0, -14.0, 0.6, 9.0, -0.8, -31.0];
        const OPEN: [u8; 6] = [64, 59, 55, 50, 45, 40];
        let waver = (self.settled as f32 * 0.7).sin() * 0.25;
        let played: &[(u8, f32)] = match self.scene.state.as_str() {
            "flat" => &[(5, -22.0)],
            "sharp" => &[(2, 13.0)],
            "low" | "held" => &[(5, -8.0)],
            "inTune" => &[(5, 0.7)],
            "far" => &[(6, -160.0)],
            "anyNote" => &[(3, 6.0)],
            "allInTune" => &[(6, 0.6), (5, -0.9), (4, 0.2), (3, 1.1), (2, -0.4), (1, 0.8)],
            "strum" => &[
                (6, OFF[5]),
                (5, OFF[4]),
                (4, OFF[3]),
                (3, OFF[2]),
                (2, OFF[1]),
                (1, OFF[0]),
            ],
            "switchOne" if self.settled == 20 => {
                return self.rig.engine.midi(&[0x90, 45, 40]);
            }
            _ => return,
        };
        for (string, cents) in played {
            if self.settled == 20 {
                let key = OPEN[*string as usize - 1];
                self.rig.engine.midi(&[0x90 | string, key, 40]);
            }
            self.bend(*string, (cents + waver) / 100.0);
        }
    }

    fn prepare(&mut self, studio: &mut Studio, ui: &mut Ui) {
        let scene = &self.scene;
        if scene.has(Moment::Saved) {
            for name in [
                "Rainy Sunday",
                "Idea in E minor, take the bridge slower next time",
            ] {
                studio.new_song(Template::JustPlay);
                let name = name.into();
                studio.dispatch(Action::RenameProject { name });
                studio.save();
            }
        }
        match scene.template {
            _ if scene.design => design::song(studio, scene.tracks),
            _ if scene.sections => song_with_sections(studio),
            Some(template) => studio.dispatch(Action::NewProject { template }),
            None => busy_song(studio),
        }
        studio.dispatch(Action::SetMaster { volume: 0.7 });
        ui.state.view = scene.view;
        ui.state.sheet = scene.sheet;
        ui.pretend.guitar = scene.has(Moment::Guitar);
        ui.pretend.busy = scene.has(Moment::Busy);
        ui.pretend.no_sound = scene.has(Moment::NoSound);
        ui.pretend.sound = scene.has(Moment::Output);
        ui.pretend.knock = scene.has(Moment::Knock) || scene.state == "appsKnock";
        let asks = matches!(
            scene.stage,
            Some(Stage::Ask | Stage::AskSetup | Stage::AiApps)
        );
        if let Some((staged, page)) = Staged::named(&scene.state).filter(|_| asks) {
            ui.pretend.ai = Some(Box::new(staged));
            ui.state.ask = Some(page);
        }
        if scene.sheet == Some(OpenSheet::Credits) {
            ui.pretend.instruments = Some(library());
        }
        match scene.stage {
            Some(Stage::MySounds) if scene.state == "none" => {}
            Some(Stage::MySounds) => keep_some_sounds(studio),
            Some(Stage::PlayAlong) => {
                ui.play.shelf = Some(Shelf::Radio);
                ui.play.pretend.stations = stations(studio.catalog());
            }
            Some(Stage::Board) => {
                ui.state.board = true;
                board(studio, ui, &scene.state);
            }
            Some(Stage::Practice) => ui.picture_practice(studio, &scene.state),
            Some(Stage::Songs) => {
                ui.play.pretend.songs = songs(studio.catalog());
                let typed = SEARCHES.iter().find(|(state, _)| *state == scene.state);
                ui.play.search.typed = typed.map_or("", |(_, typed)| typed).into();
                ui.play.search.open();
            }
            Some(Stage::SongPinned) => {
                ui.play.pretend.songs = songs(studio.catalog());
                let title = longest_title(&ui.play.pretend.songs);
                ui.play.pin(studio, &title);
                ui.state.board = scene.state == "board";
                if scene.state == "drummer" {
                    let groove = studio.catalog().grooves[0].id.clone();
                    studio.dispatch(Action::AddGroove {
                        groove,
                        start: 0,
                        bars: 8,
                    });
                    let drums = studio.view().project.tracks.last().map(|t| t.id);
                    let track = drums.unwrap_or_default();
                    studio.dispatch(Action::ArmTrack { track });
                }
            }
            Some(Stage::Session | Stage::SessionLive) => {
                ui.state.session = true;
                let links = &mut ui.pretend.links;
                jam::pretend(studio, &mut ui.session, links, &scene.state);
            }
            Some(Stage::Knock) => jam::pretend_knock(studio, &scene.state),
            _ => {}
        }
        if scene.has(Moment::Off) {
            use RemoteCommand::*;
            for command in [Stomp1, Stomp2, Stomp3, Stomp4, Stomp5, Stomp6] {
                studio.dispatch(Action::RunRemote { command });
            }
        }
        if scene.has(Moment::HeldBack) {
            studio.pretend_held_back("Slow soul");
        }
        ui.play.show_keys = scene.has(Moment::Keys);
        ui.play.learning = scene.has(Moment::Learn);
        if scene.stage == Some(Stage::Learn) {
            ui.play.picture_lesson(&scene.state);
            if matches!(scene.state.as_str(), "short" | "long") {
                if let Some(track) = studio.view().armed {
                    studio.dispatch(Action::SetPreset {
                        track,
                        preset: "slow-burn-organ".into(),
                    });
                }
            }
        }
        if scene.has(Moment::Few) {
            let track = studio.view().armed.unwrap_or_default();
            let preset = "steel-front-porch".into();
            studio.dispatch(Action::SetPreset { track, preset });
        }
        for (moment, tab) in [
            (Moment::Tuning, Tab::Playing),
            (Moment::HandsFree, Tab::HandsFree),
            (Moment::Output, Tab::Sound),
        ] {
            if scene.has(moment) {
                ui.guitar.tab = tab;
            }
        }
        let mut regions = studio.view().project.tracks.iter().flat_map(|t| &t.regions);
        // The design shows the second one.
        let index = scene.region.unwrap_or(scene.design as usize);
        let first = regions.nth(index).map(|r| r.id);
        if scene.design && scene.has(Moment::Editor) && index == 1 {
            let notes = studio.view().project.tracks[0].regions.get(1);
            let highest = notes.and_then(|r| r.notes.iter().find(|n| n.string == 1));
            ui.state.selected_notes = highest.map(|n| n.id).into_iter().collect();
        }
        if scene.has(Moment::Region) || scene.has(Moment::Editor) {
            ui.state.selected = first.map(Selection::of).unwrap_or_default();
        }
        if scene.has(Moment::Editor) {
            ui.state.open_region = first;
        }
        for (moment, popup) in [
            (Moment::Tempo, Popup::Tempo),
            (Moment::RecordMenu, Popup::Record),
            (Moment::ClickMenu, Popup::Click),
            (Moment::TrackMenu, Popup::Tracks),
        ] {
            if scene.has(moment) {
                ui.popup = Some(popup);
            }
        }
        if scene.has(Moment::Confirm) {
            studio.dispatch(Action::SetTempo { bpm: 90.0 });
            ui.songs.ask_for(Template::SlowSoul);
        }
    }

    /// Things that need the engine to run for a few frames first.
    fn act(&mut self, ctx: &egui::Context, studio: &mut Studio, ui: &mut Ui) {
        let shelf = match self.scene.stage {
            Some(Stage::MySounds) => Some(Shelf::Mine),
            Some(Stage::PlayAlong | Stage::SongPinned) => Some(Shelf::Radio),
            Some(Stage::Tuner) => {
                let ears = Some(ears(&self.scene.state));
                tuner::pretend(
                    ctx,
                    tuner::Pretend {
                        ears,
                        reading: (self.scene.state == "fretted").then(fretted),
                    },
                );
                None
            }
            _ => None,
        };
        if let Some(what) = self.scene.open.as_deref().filter(|_| self.settled == 12) {
            arrange::pretend(ctx, what);
        }
        if self.settled == 4 && shelf.is_some() {
            ui.play.shelf = shelf;
            ui.play.pretend.stations = stations(studio.catalog());
        }
        let has = |moment| self.scene.has(moment);
        match self.settled {
            2 if self.scene.design => {
                let tick = 4 * TimeSig::default().bar_ticks() + PPQ * 3 / 2;
                studio.dispatch(Action::Seek { tick });
            }
            4 if has(Moment::Play) => studio.dispatch(Action::PlayStop),
            4 if has(Moment::CountIn) => studio.dispatch(Action::ToggleRecord),
            4 if has(Moment::Record) => {
                let metronome = Metronome {
                    count_in_bars: 0,
                    ..Metronome::default()
                };
                studio.dispatch(Action::SetMetronome { metronome });
                studio.dispatch(Action::ToggleRecord);
            }
            4 if has(Moment::Waiting) => studio.dispatch(Action::RecordOnFirstNote),
            4 if has(Moment::Saved) => {
                studio.save();
                studio.export_midi();
            }
            // Not in the first frame, as a new song closes the tuner.
            4 if self.scene.stage == Some(Stage::Tuner) || self.scene.tuner => studio.open_tuner(),
            20 if has(Moment::Notes) || has(Moment::Record) => self.strum(),
            // As a guitar in position III, so that the strings are those of the design.
            10 if has(Moment::Chord) || has(Moment::Six) => {
                let config = InputConfig {
                    mode: ModeSetting::Mpe,
                    ..studio.view().input
                };
                studio.dispatch(Action::SetInput { config });
            }
            20 if has(Moment::Chord) => self.pluck(&DM9, 100),
            20 if has(Moment::Six) => self.pluck(&SIX, 127),
            30 if self.scene.stage == Some(Stage::Learn) && self.scene.state == "sounds" => {
                ui.play.picture_sounds();
            }
            30 if has(Moment::Toast) => studio.dispatch(Action::Capture),
            30 if has(Moment::Cursor) => ui.state.type_wish = true,
            _ => {}
        }
        if self.scene.stage == Some(Stage::Tuner) && self.settled == 6 {
            let config = InputConfig {
                mode: ModeSetting::Mpe,
                ..studio.view().input
            };
            if self.scene.state != "switchOne" {
                studio.dispatch(Action::SetInput { config });
            }
            match self.scene.state.as_str() {
                "held" => studio.set_tuner_choice(Choice::String(5)),
                "anyNote" => studio.set_tuner_choice(Choice::Chromatic),
                _ => {}
            }
        }
        if self.scene.stage == Some(Stage::Tuner) && self.settled >= 20 {
            self.tune();
        }
    }
}

impl Companion for Photographer {
    fn frame(&mut self, ctx: &egui::Context, frame: &Frame, studio: &mut Studio, ui: &mut Ui) {
        ctx.request_repaint();
        self.frames += 1;
        if self.frames == 1 {
            if let Some(scale) = self.scene.scale {
                ctx.set_pixels_per_point(scale);
            }
            return self.prepare(studio, ui);
        }
        if self.frames == 3 {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.scene.size));
        }
        // About as much as a sound card would have asked for since the last frame.
        for _ in 0..6 {
            self.end
                .render(&mut self.rig, &mut [0.0; 128], &mut [0.0; 128]);
        }
        let size = ctx.content_rect().size();
        let fits = (size - self.scene.size).abs().max_elem() < 1.5;
        if !fits && self.frames < 90 {
            return;
        }
        self.settled += 1;
        self.act(ctx, studio, ui);
        let exposure = self.exposure();
        // The tuner listens in real time, however fast the pictures come.
        let listened = self.settled_at.map_or(0.0, |t| t.elapsed().as_secs_f32());
        if self.scene.stage == Some(Stage::Tuner) && listened < 2.0 {
            self.settled = self.settled.min(exposure - 1);
        }
        // The first frames also load fonts and textures.
        if (Self::WARM_UP..exposure).contains(&self.settled) {
            self.frame_cpu += frame.info().cpu_usage.unwrap_or(0.0);
            self.measured += 1;
            self.settled_at.get_or_insert_with(Instant::now);
        }
        if self.settled == exposure {
            let frames = self.measured.max(1) as f32;
            let seconds = self.settled_at.map_or(1.0, |t| t.elapsed().as_secs_f32());
            self.speed = json!({
                "frameCpuMs": self.frame_cpu * 1000.0 / frames,
                "framesPerSecond": frames / seconds,
            });
            if let Some(path) = self.shot.take() {
                take_picture(ctx, path);
            }
            self.taken_at = Some(self.frames);
        }
        let held = self
            .settled_at
            .is_some_and(|t| t.elapsed().as_secs_f32() > self.scene.hold);
        if held && self.taken_at.is_some_and(|t| self.frames > t + 8) {
            let details = json!({
                "check": "shot",
                "ok": fits,
                "windowPoints": [size.x, size.y],
                "scale": ctx.pixels_per_point(),
                "speed": self.speed,
            });
            *self.report.lock().unwrap() = Some((details, fits));
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

/// Bring the pedalboard into one of [`BOARDS`].
fn board(studio: &mut Studio, ui: &mut Ui, state: &str) {
    let track = studio.view().armed.unwrap_or_default();
    match state {
        "voices" | "amps" => ui.play.board.pretend_menu(state == "voices"),
        "kits" => {
            let mut patches = studio.catalog().patches.iter();
            let kit = patches.find(|p| p.category == Category::Drums);
            let preset = kit.map(|p| p.id.clone()).unwrap_or_default();
            studio.dispatch(Action::SetPreset { track, preset });
            ui.play.board.pretend_menu(true);
        }
        "usual" => {}
        // Every place taken, the amplifier as hot as it gets, and one unit switched off.
        "hot" | "two" => {
            let tracks = &studio.view().project.tracks;
            let Some(mut patch) = tracks.first().map(|t| t.patch.clone()) else {
                return;
            };
            patch.macros[1] = if state == "hot" { 1.0 } else { 0.3 };
            patch.dirt.kind = DirtKind::Overdrive;
            patch.bypass.echo = state == "hot";
            if state == "two" {
                let mut second = patch.layers[0].clone();
                second.voice = VoiceParams::Organ(OrganParams::default());
                patch.layers.truncate(1);
                patch.layers.push(second);
            }
            studio.dispatch(Action::SetSound { track, patch });
        }
        live => {
            let tracks = &studio.view().project.tracks;
            let Some(mut patch) = tracks.first().map(|t| t.patch.clone()) else {
                return;
            };
            patch.layers.truncate(1);
            patch.layers[0].voice = VoiceParams::Live(LiveParams::default());
            patch.name = "Porch amp".into();
            patch.blurb = "Your own guitar through a small amp.".into();
            studio.dispatch(Action::SetSound { track, patch });
            let name = live.trim_start_matches("live-");
            let input = GuitarInput::pretend(if name == "panel" { "listening" } else { name });
            studio.pretend_guitar_input(input.unwrap_or_default());
            if name == "panel" {
                ui.play.board.pretend_input_panel(studio);
            }
        }
    }
    studio.dispatch(Action::EndGesture);
}

/// The stations of the catalogue. While their sounds are still being made, others stand in for them.
fn stations(catalog: &Catalog) -> Vec<Station> {
    let there = |id: &str| catalog.patches.iter().any(|p| p.id == id);
    let mut stations = catalog.stations.clone();
    let sounds = stations.iter_mut().flat_map(|s| &mut s.sounds);
    for (i, sound) in sounds.enumerate() {
        if !there(&sound.preset) {
            sound.preset = catalog.patches[(i * 5) % catalog.patches.len()].id.clone();
        }
    }
    stations
}

/// The songs of the catalogue, with the same stand-ins.
fn songs(catalog: &Catalog) -> Vec<SongTone> {
    let there = |id: &str| catalog.patches.iter().any(|p| p.id == id);
    let mut songs = catalog.songs.clone();
    let parts = songs.iter_mut().flat_map(|s| &mut s.parts);
    for (i, part) in parts.enumerate() {
        if !there(&part.preset) {
            part.preset = catalog.patches[(i * 5) % catalog.patches.len()].id.clone();
        }
    }
    songs
}

/// Of a song with several parts: the hardest one to find room for.
fn longest_title(songs: &[SongTone]) -> String {
    let full = songs.iter().filter(|s| s.parts.len() > 2);
    let longest = full.max_by_key(|s| s.title.chars().count());
    longest.map(|s| s.title.clone()).unwrap_or_default()
}

/// Some recorded instruments with credits as long as real ones.
fn library() -> Vec<InstrumentInfo> {
    let info = |name: &str, credit: &str| InstrumentInfo {
        id: name.to_lowercase().replace(' ', "-"),
        name: name.into(),
        category: Category::Keys,
        blurb: String::new(),
        low_key: 21,
        high_key: 108,
        size_mb: 24.0,
        credit: credit.into(),
    };
    let orchestra =
        "Recorded by two people of a studio that gives its chamber orchestra away (CC0 1.0), \
                     https://example.com/chamber-orchestra-community-edition.html";
    vec![
        info(
            "Studio grand",
            "Recorded by an engineer in a concert hall (CC BY 4.0), https://example.com/pianos. Shortened and \
             levelled.",
        ),
        info("String section", orchestra),
        info("Solo cello", orchestra),
        info("Flute", orchestra),
        info("Stage piano", "Recorded by a musician (public domain), https://example.com"),
    ]
}

/// Sounds of the player's own, one of them with a long name.
fn keep_some_sounds(studio: &mut Studio) {
    let patches = studio.catalog().patches.clone();
    for (i, name) in [
        (0, "Smoky Cellar"),
        (3, "Rainy Window"),
        (6, "Bridge of the slow one, second try"),
        (9, "Low Lamp"),
        (12, "Brass for the end"),
    ] {
        let mut patch = patches[i % patches.len()].clone();
        (patch.id, patch.name) = (String::new(), name.into());
        studio.dispatch(Action::SaveSound { patch });
    }
    while studio.take_notice().is_some() {}
}

/// Sixteen tracks, long names and a long song: everything that makes a layout break.
fn song_with_sections(studio: &mut Studio) {
    let brief = rh_session::Brief {
        name: "Late evening".into(),
        length: rh_session::Length::Full,
        ..Default::default()
    };
    let json = serde_json::to_string(&rh_session::compose(&brief)).unwrap_or_default();
    studio.dispatch(Action::LoadProject { json });
}

fn busy_song(studio: &mut Studio) {
    let template = Template::SlowSoul;
    studio.dispatch(Action::NewProject { template });
    let name = "Late night in the back room, second attempt".into();
    studio.dispatch(Action::RenameProject { name });
    studio.dispatch(Action::SetTempo { bpm: 128.5 });
    let patches = &studio.catalog().patches;
    let sounds: Vec<String> = patches.iter().map(|p| p.id.clone()).collect();
    for n in studio.view().project.tracks.len()..MAX_TRACKS {
        let preset = sounds[(n * 5 + 1) % sounds.len()].clone();
        studio.dispatch(Action::AddTrack { preset });
        busy_track(studio, n);
    }
    let tracks: Vec<TrackId> = studio.view().project.tracks.iter().map(|t| t.id).collect();
    for (n, name) in [
        (0, "Rhythm keys with the very long name"),
        (5, "Second guitar, fingerpicked quietly"),
    ] {
        let (track, name) = (tracks[n], name.into());
        studio.dispatch(Action::RenameTrack { track, name });
    }
    let mix = Mix {
        volume: 0.62,
        pan: -0.4,
        mute: true,
        solo: false,
    };
    let track = tracks[2];
    studio.dispatch(Action::SetMix { track, mix });
    studio.dispatch(Action::ArmTrack { track: tracks[0] });
    studio.dispatch(Action::EndGesture);
}

fn busy_track(studio: &mut Studio, n: usize) {
    let bar = TimeSig::default().bar_ticks();
    let Some(track) = studio.view().project.tracks.get(n).map(|t| t.id) else {
        return;
    };
    for i in 0..3 {
        let (start, len) = ((n as Tick % 4 + i * 6) * bar, 4 * bar);
        studio.dispatch(Action::AddRegion { track, start, len });
    }
    let regions = &studio.view().project.tracks[n].regions;
    let regions: Vec<RegionId> = regions.iter().map(|r| r.id).collect();
    for region in regions {
        for step in 0..24u8 {
            let note = NewNote {
                start: step as Tick * bar / 6,
                len: bar / 7,
                key: 45 + (step * 7 + n as u8 * 3) % 30,
                vel: 50 + step * 3,
                string: 1 + step % 6,
            };
            studio.dispatch(Action::AddNote { region, note });
        }
    }
}

fn picture(scene: Scene, shot: PathBuf) -> (Value, bool) {
    let sandbox = Sandbox::new();
    let places = Places::under(&sandbox.0);
    let report: Report = Arc::default();
    let out = report.clone();
    // Exactly the size that was asked for, without taking the keyboard or the screen from anyone:
    // Windows draws a window outside the desktop just the same.
    let mut options = app::options(None, false);
    options.centered = false;
    options.viewport = options
        .viewport
        .with_decorations(false)
        .with_active(false)
        .with_taskbar(false)
        .with_clamp_size_to_monitor_size(false)
        .with_min_inner_size([200.0, 200.0])
        .with_position([if scene.visible { 0.0 } else { -6000.0 }, 0.0])
        .with_inner_size(scene.size);
    let result = eframe::run_native(
        "Roadie picture",
        options,
        Box::new(move |cc| {
            let (mut studio, end) = Studio::detached(cc.egui_ctx.clone(), places);
            let id = EngineId {
                epoch: 1,
                sample_rate: 48_000.0,
            };
            studio.attach(id);
            let photographer = Photographer {
                scene,
                shot: Some(shot),
                end,
                rig: Rig::new(id),
                frames: 0,
                settled: 0,
                taken_at: None,
                frame_cpu: 0.0,
                measured: 0,
                settled_at: None,
                speed: Value::Null,
                report: out,
            };
            Ok(Box::new(App::new(cc, studio, Some(Box::new(photographer)))))
        }),
    );
    let failed = |error: String| {
        let details = json!({ "check": "shot", "ok": false, "error": error });
        (details, false)
    };
    if let Err(e) = result {
        return failed(format!("No window: {e}"));
    }
    let report = report.lock().unwrap().take();
    report.unwrap_or_else(|| failed("The window was closed early.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_sounds_and_ends_without_any_hardware() {
        let sandbox = Sandbox(
            std::env::temp_dir().join(format!("roadie-offline-test-{}", std::process::id())),
        );
        let run = offline(Places::under(&sandbox.0), 48_000.0);
        assert_eq!(run["ok"], true, "{run}");
    }

    #[test]
    fn scenes_are_understood_in_both_spellings() {
        let parse = |line: &str| Scene::parse(line.split_whitespace().map(String::from));
        assert_eq!(parse("--smoke 1 --shot a.png"), Ok(None));
        let words =
            parse("--smoke 1 --shot a.png view=mix size=1180x720 template=busy show=play,notes");
        let flags =
            parse("--shot a.png --view mix --size 1180x720 --template busy --show play,notes");
        assert_eq!(words, flags);
        let scene = words.unwrap().unwrap();
        assert_eq!((scene.view, scene.sheet), (View::Mix, None));
        assert_eq!(scene.size, egui::vec2(1180.0, 720.0));
        assert_eq!(scene.template, None);
        assert_eq!(scene.show, [Moment::Play, Moment::Notes]);
        let beside = parse("view=session-live state=people beside=arrange");
        assert_eq!(beside.unwrap().unwrap().view, View::Arrange);
        let guitar = parse("view=guitar").unwrap().unwrap();
        assert_eq!(guitar.sheet, Some(OpenSheet::Guitar));
        let beside = parse("view=knock beside=files").unwrap().unwrap();
        assert_eq!(beside.sheet, Some(OpenSheet::Songs));
        for (name, moment) in Moment::ALL {
            let scene = parse(&format!("view=play show={name}")).unwrap();
            assert_eq!(scene.unwrap().show, [moment], "{name}");
        }
        for wrong in [
            "view=nowhere",
            "size=big",
            "show=magic",
            "view=ask state=flat",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn every_page_of_the_panel_can_be_pictured() {
        let parse = |line: &str| Scene::parse(line.split_whitespace().map(String::from));
        for (view, state) in [
            ("tuner", "waiting"),
            ("ask", "new"),
            ("ask-setup", "services"),
            ("ai-apps", "appsOff"),
            ("mysounds", "some"),
            ("board", "usual"),
            ("songs", "some"),
            ("song-pinned", "sounds"),
            ("session", "new"),
            ("session-live", "wifi"),
            ("knock", "one"),
        ] {
            let scene = parse(&format!("view={view}")).unwrap().unwrap();
            assert_eq!(scene.state, state, "{view}");
        }
        let scene = parse("--view ask-setup --state keyWrong").unwrap().unwrap();
        assert_eq!(scene.state, "keyWrong");
    }
}
