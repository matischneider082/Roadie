//! A real guitar, or anything else on an audio input, played through a sound that is made from it
//! ([`VoiceParams::Live`]).
//!
//! The input is open only while the armed track has such a sound *and* the player has switched it on. It is off
//! at every start: a song from somebody else must not make this computer listen. [`Studio::guitar_input`] is
//! what the interface draws; every text in it is ready to show. The sound goes to the engine and nowhere else.
//!
//! ```text
//! InputState::NotNeeded   the armed track has another kind of sound; show nothing
//!            Off          the switch, the choice of input, the warning about loudspeakers
//!            Opening      a moment
//!            Listening    name, level, delay
//!            Failed       a sentence, and one button: settings when `needs_permission`, or try again
//! ```

use super::{AudioState, Studio};
use crate::{
    host::{
        ear::{self, Input, Report, Trouble},
        guitar::{GuitarIn, Socket, Way},
        wake::Waker,
    },
    theme,
};
use rh_model::VoiceParams;
use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

/// Everything about the audio input that the interface shows. Fresh for every frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuitarInput {
    /// The player's switch. Off at every start.
    pub on: bool,
    pub state: InputState,
    /// What a guitar could be plugged into, the system's usual one first.
    pub devices: Vec<Input>,
    /// The [`Input::id`] the player has picked, or `None` for the system's usual one. Remembered.
    pub chosen: Option<String>,
    /// The loudest sample lately, 0..=1, on the same scale as the peaks in `EngineStatus` and to be drawn like those.
    /// Rises at once and falls slowly.
    pub level: f32,
    /// It has just been louder than the input can take, so what is heard is broken. For a second after each time.
    pub too_loud: bool,
    /// Show it next to the switch, whether that is on or off.
    pub warning: Option<&'static str>,
    /// A way to a shorter delay, while there is one.
    pub advice: Option<&'static str>,
}

/// How far the input has got.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum InputState {
    /// The armed track's sound is not made from an input.
    #[default]
    NotNeeded,
    /// It is, but the switch is off, so the track is silent.
    Off,
    Opening,
    Listening {
        /// The name of the input.
        name: String,
        /// From the string to the ear, in milliseconds.
        delay_ms: f32,
        /// It is open but delivers nothing at all; what that probably means.
        silent: Option<&'static str>,
    },
    Failed {
        /// What is wrong and what to do about it.
        message: String,
        /// Offer [`Studio::open_microphone_settings`] rather than [`Studio::retry_guitar_input`].
        needs_permission: bool,
    },
}

/// Names for [`GuitarInput::pretend`].
pub const STATES: [&str; 7] = [
    "off",
    "opening",
    "listening",
    "too-loud",
    "silent",
    "blocked",
    "gone",
];

impl GuitarInput {
    /// One of [`STATES`], to put into [`Studio::pretend_guitar_input`].
    pub fn pretend(state: &str) -> Option<Self> {
        let input = |id: &str, name: &str| Input {
            id: id.into(),
            name: name.into(),
            is_default: id == "mic",
        };
        let name = "Line (audio interface)";
        let listening = |silent| InputState::Listening {
            name: name.into(),
            delay_ms: 38.0,
            silent,
        };
        let failed = |trouble: Trouble| InputState::Failed {
            message: about_an_input(trouble),
            needs_permission: trouble.is_privacy(),
        };
        let (state, level) = match state {
            "off" => (InputState::Off, 0.0),
            "opening" => (InputState::Opening, 0.0),
            "listening" => (listening(None), 0.12),
            "too-loud" => (listening(None), 1.0),
            "silent" => (listening(Some(ear::SILENT)), 0.0),
            "blocked" => (failed(Trouble::Blocked), 0.0),
            "gone" => (failed(Trouble::Gone), 0.0),
            _ => return None,
        };
        Some(Self {
            on: state != InputState::Off,
            devices: vec![input("mic", "Microphone (built in)"), input("box", name)],
            chosen: Some("box".into()),
            level,
            too_loud: level == 1.0,
            warning: Some(INTO_THE_ROOM),
            advice: matches!(state, InputState::Listening { .. }).then_some(FASTER),
            state,
        })
    }

    /// One sentence that says how things are, or `None` when there is nothing to say.
    pub fn sentence(&self) -> Option<String> {
        Some(match &self.state {
            InputState::NotNeeded => return None,
            InputState::Off => OFF.into(),
            InputState::Opening => "Opening the audio input.".into(),
            InputState::Listening {
                silent: Some(why), ..
            } => (*why).into(),
            InputState::Listening { .. } if self.too_loud => TOO_LOUD.into(),
            InputState::Listening { name, delay_ms, .. } => {
                format!("Listening to {name}. You hear yourself after {delay_ms:.0} ms.")
            }
            InputState::Failed { message, .. } => message.clone(),
        })
    }
}

const OFF: &str =
    "This sound is made from your own guitar. Plug it into an audio input, then switch \
    the input on.";
const TOO_LOUD: &str =
    "The input is too loud and breaks up. Turn the gain on your audio interface down.";
const INTO_THE_ROOM: &str =
    "The sound comes out of loudspeakers. If a microphone hears them it starts to howl, \
    so use headphones, or turn the volume down first.";
const PERHAPS_INTO_THE_ROOM: &str =
    "Use headphones. If a microphone hears loudspeakers it starts to howl.";
const FASTER: &str = "Fast response makes the delay shorter.";

/// A delay above this can be felt while playing.
const SLOW_MS: f32 = 18.0;
/// The quietest thing worth showing.
const FLOOR: f32 = 1e-3;
/// How fast the meter falls, a second.
const FALLS_DB: f32 = 40.0;
/// As loud as an input can be, or nearly.
const FULL: f32 = 0.985;
const TOO_LOUD_FOR: Duration = Duration::from_secs(1);

/// State of the audio input. Everything the interface needs is in `shown`.
pub(super) struct GuitarDesk {
    /// `None` without any hardware.
    way: Option<Way>,
    socket: Socket,
    open: Option<GuitarIn>,
    listening: Option<Input>,
    silent: bool,
    trouble: Option<Trouble>,
    /// Somebody is looking which inputs there are.
    looking: Option<Receiver<Vec<Input>>>,
    /// They have been looked for since the input was last needed.
    looked: bool,
    metered: Instant,
    too_loud: Option<Instant>,
    shown: GuitarInput,
    pretending: bool,
}

impl GuitarDesk {
    pub fn new(socket: Socket) -> Self {
        Self {
            way: None,
            socket,
            open: None,
            listening: None,
            silent: false,
            trouble: None,
            looking: None,
            looked: false,
            metered: Instant::now(),
            too_loud: None,
            shown: GuitarInput::default(),
            pretending: false,
        }
    }

    /// From now on there are inputs to open.
    pub fn use_hardware(&mut self, way: Way) {
        self.way = Some(way);
    }

    /// Closing an input takes a moment, so it happens elsewhere. What was heard of it last fades out by itself.
    fn close(&mut self) {
        if let Some(open) = self.open.take() {
            let _ = thread::Builder::new()
                .name("close-guitar-input".into())
                .spawn(move || drop(open));
        }
        (self.listening, self.silent, self.trouble) = (None, false, None);
        self.too_loud = None;
    }

    fn look(&mut self, waker: Waker) {
        let Some(way) = self.way.filter(|_| self.looking.is_none()) else {
            return;
        };
        let (tell, told) = mpsc::channel();
        let started = thread::Builder::new()
            .name("list-inputs".into())
            .spawn(move || {
                if tell.send(way.inputs()).is_ok() {
                    waker.wake();
                }
            });
        self.looking = started.ok().map(|_| told);
    }

    fn hear(&mut self) {
        if let Some(found) = self.looking.as_ref().map(Receiver::try_recv) {
            match found {
                Ok(inputs) => (self.shown.devices, self.looking) = (inputs, None),
                Err(mpsc::TryRecvError::Disconnected) => self.looking = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let Some(open) = &mut self.open else {
            return;
        };
        while let Some(report) = open.next_report() {
            match report {
                Report::Inputs(inputs) => self.shown.devices = inputs,
                Report::Listening(input) => {
                    (self.listening, self.trouble, self.silent) = (Some(input), None, false);
                }
                Report::Silent(silent) => self.silent = silent,
                Report::Failed(trouble) => {
                    (self.listening, self.trouble) = (None, Some(trouble));
                }
            }
        }
    }

    /// Bring the meter up to date. True while it moves.
    fn meter(&mut self) -> bool {
        let now = Instant::now();
        let secs = now.duration_since(self.metered).as_secs_f32();
        self.metered = now;
        let peak = self.open.as_ref().map_or(0.0, GuitarIn::take_peak);
        if peak >= FULL {
            self.too_loud = Some(now);
        }
        self.too_loud
            .take_if(|since| now.duration_since(*since) >= TOO_LOUD_FOR);
        let before = self.shown.level;
        let level = peak.max(before * 10f32.powf(-secs * FALLS_DB / 20.0));
        self.shown.level = if level < FLOOR { 0.0 } else { level };
        self.shown.too_loud = self.too_loud.is_some();
        // What nobody can see is not worth a picture.
        (self.shown.level - before).abs() > 0.01 * before || self.shown.too_loud
    }
}

impl Studio {
    /// The audio input as it is now.
    pub fn guitar_input(&self) -> &GuitarInput {
        &self.guitar.shown
    }

    /// Switch the input on or off. It opens at once when the armed track needs it.
    pub fn switch_guitar_input(&mut self, on: bool) {
        self.guitar.shown.on = on;
        self.look_after_guitar();
        self.ctx.request_repaint();
    }

    /// Listen to this one from now on, an [`Input::id`]; `None` goes back to the system's usual one.
    pub fn choose_guitar_input(&mut self, id: Option<String>) {
        if self.disk.settings.guitar_input != id {
            self.disk.settings.guitar_input = id;
            // The next frame opens the other one.
            self.guitar.close();
            self.ctx.request_repaint();
        }
    }

    /// Look again which inputs there are, for example when the list is opened. That opens none of them.
    pub fn look_for_guitar_inputs(&mut self) {
        self.guitar.look(self._wake.waker());
    }

    /// Try again now, after something was plugged in or allowed. It is tried again now and then anyway.
    pub fn retry_guitar_input(&mut self) {
        match &self.guitar.open {
            Some(open) => open.retry(),
            None => self.look_for_guitar_inputs(),
        }
    }

    /// Show this and leave the hardware alone, for pictures and tests of the interface. The switch and the choice
    /// work on what is shown.
    pub fn pretend_guitar_input(&mut self, shown: GuitarInput) {
        self.guitar.close();
        self.disk.settings.guitar_input.clone_from(&shown.chosen);
        (self.guitar.shown, self.guitar.pretending) = (shown, true);
        self.ctx.request_repaint();
    }

    /// Whether the armed track's sound is made from the input.
    fn plays_the_input(&self) -> bool {
        let view = self.session.view();
        let armed = view
            .project
            .tracks
            .iter()
            .find(|t| Some(t.id) == view.armed);
        let live = |t: &rh_model::Track| {
            let mut layers = t.patch.layers.iter();
            layers.any(|l| matches!(l.voice, VoiceParams::Live(_)))
        };
        armed.is_some_and(live)
    }

    /// Once a frame.
    pub(super) fn look_after_guitar(&mut self) {
        self.guitar
            .shown
            .chosen
            .clone_from(&self.disk.settings.guitar_input);
        if self.guitar.pretending {
            return;
        }
        let needed = self.plays_the_input();
        let waker = self._wake.waker();
        let desk = &mut self.guitar;
        if !needed {
            desk.looked = false;
        } else if !std::mem::replace(&mut desk.looked, true) {
            desk.look(waker.clone());
        }
        let wanted = needed && desk.shown.on;
        if !wanted && desk.open.is_some() {
            desk.close();
        } else if wanted && desk.open.is_none() {
            match desk.way {
                Some(way) => {
                    let input = desk.shown.chosen.clone();
                    desk.open = Some(GuitarIn::open(input, way, desk.socket.clone(), waker));
                }
                None => desk.trouble = Some(Trouble::Nothing),
            }
        } else if !wanted {
            desk.trouble = None;
        }
        desk.hear();
        if desk.meter() {
            theme::keep_moving(&self.ctx);
        }
        let state = if !needed {
            InputState::NotNeeded
        } else {
            self.input_state()
        };
        let speakers = self.stream.as_ref().and_then(|s| s.speakers);
        let warning = match (needed, &self.audio, speakers) {
            (false, ..) | (_, _, Some(false)) => None,
            (_, _, Some(true)) => Some(INTO_THE_ROOM),
            (_, AudioState::Running { .. }, None) => Some(PERHAPS_INTO_THE_ROOM),
            _ => None,
        };
        let slow = matches!(&state, InputState::Listening { delay_ms, .. } if *delay_ms > SLOW_MS);
        let faster = slow && self.fast_response_available() && !self.fast_response();
        let shown = &mut self.guitar.shown;
        (shown.state, shown.warning) = (state, warning);
        shown.advice = faster.then_some(FASTER);
    }

    fn input_state(&self) -> InputState {
        let desk = &self.guitar;
        if !desk.shown.on {
            return InputState::Off;
        }
        if let Some(trouble) = desk.trouble {
            return InputState::Failed {
                message: about_an_input(trouble),
                needs_permission: trouble.is_privacy(),
            };
        }
        let (Some(input), Some(open)) = (&desk.listening, &desk.open) else {
            return InputState::Opening;
        };
        let to_the_ear = match self.audio {
            AudioState::Running { latency_ms, .. } => latency_ms,
            _ => 0.0,
        };
        InputState::Listening {
            name: input.name.clone(),
            // Whole milliseconds, so that the figure stands still.
            delay_ms: (open.delay_ms() + to_the_ear).round(),
            silent: desk.silent.then_some(ear::SILENT),
        }
    }
}

/// The same troubles as with the tuner's microphone, for somebody with a guitar and a cable.
fn about_an_input(trouble: Trouble) -> String {
    match trouble {
        Trouble::Nothing => {
            "No audio input was found. Plug in your audio interface, or a microphone.".into()
        }
        Trouble::Gone => {
            "The chosen input is not connected. Plug it in again, or choose another one.".into()
        }
        Trouble::Busy => {
            "Another program is using this input all by itself. Close it, then try again.".into()
        }
        other => other.explain(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        host::{
            audio::StreamInfo,
            guitar::pretend::{self, OPEN, UNPLUGGED},
        },
        studio::tests::Bench,
    };
    use rh_model::{Action, LiveParams, Patch};
    use std::sync::atomic::Ordering;

    fn live(patch: &Patch) -> Patch {
        let mut patch = patch.clone();
        patch.layers.truncate(1);
        patch.layers[0].voice = VoiceParams::Live(LiveParams::default());
        (patch.id, patch.name) = ("my-guitar".into(), "My guitar".into());
        patch
    }

    fn put_live_sound(studio: &mut Studio) {
        let track = studio.view().armed.unwrap();
        let patch = live(&studio.view().project.tracks[0].patch);
        studio.dispatch(Action::SetSound { track, patch });
    }

    /// The whole way with a pretend input in real time: opened only when it is wanted, heard through the engine,
    /// metered, unplugged, plugged in again, and closed. One test, because there is one pretend input.
    #[test]
    fn a_guitar_on_an_input_is_heard_only_while_it_is_wanted() {
        let mut b = Bench::new("guitar-input");
        b.studio().guitar.use_hardware(pretend::WAY);
        let is_open = || OPEN.load(Ordering::SeqCst) > 0;
        pretend::play(0.25);
        b.run(5);
        assert_eq!(b.studio().guitar_input().state, InputState::NotNeeded);
        b.studio().switch_guitar_input(true);
        b.run(5);
        assert!(!is_open(), "the armed track has another sound");
        b.studio().switch_guitar_input(false);
        put_live_sound(b.studio());
        b.run(5);
        assert_eq!(b.studio().guitar_input().state, InputState::Off);
        assert!(!is_open(), "nothing listens before the player says so");

        b.studio().choose_guitar_input(Some("box".into()));
        b.studio().switch_guitar_input(true);
        let listens = |s: &Studio| matches!(&s.guitar_input().state, InputState::Listening { name, .. } if name.contains("audio interface"));
        b.until("the input", listens);
        assert!(is_open());
        // In step with the clock, as a sound card would. The first moments are for settling down.
        let mut heard = vec![];
        let start = Instant::now();
        let mut blocks = 0u32;
        while start.elapsed() < Duration::from_millis(1500) {
            let due = Duration::from_secs_f64(f64::from(blocks) * 480.0 / 48_000.0);
            thread::sleep(due.saturating_sub(start.elapsed()));
            heard.extend(b.render(480));
            b.studio().tick();
            blocks += 1;
        }
        let end = &heard[heard.len() - 24_000..];
        let peak = end.iter().fold(0.0f32, |p, x| p.max(x.abs()));
        assert!(peak > 0.02, "{peak}");
        // It is the A that is being played.
        let crossings = end.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0);
        let hz = crossings.count() as f32 * 2.0;
        assert!((hz - pretend::HZ).abs() < 12.0, "{hz}");
        let shown = b.studio().guitar_input().clone();
        assert!((0.2..0.26).contains(&shown.level), "{shown:?}");
        assert!(!shown.too_loud && shown.devices.len() == 2);
        assert!(shown.sentence().unwrap().contains("audio interface"));

        pretend::play(1.0);
        b.until("a remark", |s| s.guitar_input().too_loud);
        UNPLUGGED.store(true, Ordering::SeqCst);
        let failed = |s: &Studio| matches!(&s.guitar_input().state, InputState::Failed { message, .. } if message.contains("not connected"));
        b.until("the trouble", failed);
        UNPLUGGED.store(false, Ordering::SeqCst);
        b.studio().retry_guitar_input();
        b.until("the input again", listens);

        let track = b.studio().view().armed.unwrap();
        b.studio().dispatch(Action::StepPreset { track, offset: 1 });
        b.run(2);
        assert_eq!(b.studio().guitar_input().state, InputState::NotNeeded);
        b.until("the input to close", |_| !is_open());
        b.studio().dispatch(Action::Undo);
        b.until("the input", listens);
        // The switch is not remembered, the choice is.
        b.restart();
        b.until("the input to close", |_| !is_open());
        let shown = b.studio().guitar_input();
        assert!(!shown.on);
        b.run(1);
        assert_eq!(b.studio().guitar_input().chosen.as_deref(), Some("box"));
    }

    #[test]
    fn loudspeakers_are_warned_about_before_it_is_switched_on() {
        let mut b = Bench::new("howling");
        let stream = |speakers| StreamInfo {
            device: "Speakers (Realtek)".into(),
            sample_rate: 48_000,
            channels: 2,
            period: 480,
            low_latency: false,
            exclusive: false,
            can_be_exclusive: true,
            speakers,
        };
        b.studio().audio = AudioState::Running {
            device: "Speakers (Realtek)".into(),
            latency_ms: 28.0,
            underruns: 0,
        };
        b.studio().stream = Some(stream(Some(true)));
        b.run(1);
        assert_eq!(b.studio().guitar_input().warning, None, "not needed");
        put_live_sound(b.studio());
        b.run(1);
        assert_eq!(b.studio().guitar_input().warning, Some(INTO_THE_ROOM));
        b.studio().stream = Some(stream(Some(false)));
        b.run(1);
        assert_eq!(b.studio().guitar_input().warning, None, "headphones");
        b.studio().stream = Some(stream(None));
        b.run(1);
        assert_eq!(
            b.studio().guitar_input().warning,
            Some(PERHAPS_INTO_THE_ROOM)
        );
    }

    #[test]
    fn without_hardware_nothing_is_opened_and_pictures_can_pretend() {
        let mut b = Bench::new("no-input");
        put_live_sound(b.studio());
        b.studio().switch_guitar_input(true);
        b.run(2);
        assert!(b.studio().guitar.open.is_none());
        let state = b.studio().guitar_input().state.clone();
        assert!(matches!(state, InputState::Failed { .. }), "{state:?}");
        for state in STATES {
            let shown = GuitarInput::pretend(state).unwrap();
            b.studio().pretend_guitar_input(shown.clone());
            b.run(5);
            assert_eq!(b.studio().guitar_input(), &shown);
            let text = shown.sentence().unwrap();
            assert!(text.ends_with(['.', '"']), "{state}: {text}");
        }
        assert_eq!(GuitarInput::pretend("loud"), None);
        b.studio().choose_guitar_input(None);
        b.studio().switch_guitar_input(false);
        let shown = b.studio().guitar_input();
        assert_eq!((shown.on, shown.chosen.as_ref()), (false, None));
    }
}
