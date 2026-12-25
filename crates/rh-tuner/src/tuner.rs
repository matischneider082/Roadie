//! [`Tuner`]: decides which string is meant, how far off it is, and what to say about it.

use crate::config::{Choice, TunerConfig};
use crate::finder::{Heard, HIGHEST_HZ, LOWEST_HZ};
use crate::needle::{Needle, CLOSE, WANDER};
use crate::notes::{hz_of, pitch_of, NoteName};
use crate::reading::{Hint, Reading, Source, State, StringState, Turn};
use crate::track::{Track, Trail};
use rh_model::{EngineStatus, GuitarMode, StringLive, STRINGS};

/// Seconds the last reading stays after the string has died away.
const LINGER: f64 = 4.0;
/// Seconds without a pitch before a string heard through a microphone counts as silent, and without
/// a word from the guitar before it counts as a new start.
const GAP: f64 = 0.25;
/// Seconds after a pluck before a string's pitch is worth remembering.
const WORTH_KEEPING: f64 = 0.35;
/// Strings plucked within this time of each other were strummed.
const TOGETHER: f64 = 0.15;
/// Seconds after a strum before the strings are compared.
const COMPARE: f64 = 0.9;
/// A soft note next to a firmly plucked string is only its neighbour ringing along, unless it lasts.
const GHOST: f32 = 0.35;
const GHOST_SECS: f64 = 0.4;
/// Semitones of sudden change that mean another note.
const JUMP: f64 = 0.8;
/// Semitones either side of a target that still belong to it.
const NEARLY: f64 = 0.5;
/// Fewer frets than this may well be a tuning that was changed.
const FRETS: f64 = 3.0;
/// Seconds a note may go without a pitch before the guitar is to blame.
const NO_PITCH: f64 = 0.5;
/// Seconds of silence before the player may wonder why nothing happens.
const PUZZLING: f64 = 8.0;
/// The nearest note only changes when the pitch is clearly past the middle.
const NOTE_EDGE: f64 = 0.6;

/// See the [crate docs](crate) for an example. Nothing here allocates.
#[derive(Clone, Debug)]
pub struct Tuner {
    config: TunerConfig,
    source: Source,
    /// The guitar says which string is which. If not, `single` holds the only pitch there is.
    named: bool,
    tracks: [Track; STRINGS],
    single: Single,
    memory: [Memory; STRINGS],
    focus: Option<Focus>,
    /// The string that was plucked last.
    leader: usize,
    strum: Strum,
    /// About the current note.
    hint: Hint,
    /// The last snapshot of the guitar, and since when nothing has sounded in them.
    guitar_at: f64,
    quiet_since: f64,
    level: f32,
    needle: Needle,
    drawn_at: f64,
    /// When the string in focus last sounded, and when any string did.
    alive_at: f64,
    stirred_at: f64,
}

/// What the needle is about.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    /// Index of a string.
    String(usize),
    /// A note of the chromatic scale.
    Note(u8),
}

/// After a strum the needle goes to the string that needs it most.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Strum {
    #[default]
    No,
    /// Waiting for the strings to settle until this time.
    Compare(f64),
    Compared,
}

/// What is known about a string, for as long as the tuner is used.
#[derive(Clone, Copy, Debug, Default)]
struct Memory {
    pitch: Option<f64>,
    in_tune: bool,
    /// The pitch and pluck that were called fretted. Hearing the same from another pluck means that
    /// it is the open string after all.
    disputed: Option<(f64, f64)>,
}

/// A pitch that came without a string.
#[derive(Clone, Copy, Debug, Default)]
struct Single {
    trail: Trail,
    since: f64,
    heard_at: f64,
    live: bool,
    pluck: u32,
}

impl Default for Tuner {
    fn default() -> Self {
        Self::new(TunerConfig::default())
    }
}

impl Tuner {
    pub fn new(config: TunerConfig) -> Self {
        let config = config.sane();
        Self {
            config,
            source: Source::Guitar,
            named: true,
            tracks: Default::default(),
            single: Single::default(),
            memory: Default::default(),
            focus: chosen(&config),
            leader: 0,
            strum: Strum::No,
            hint: Hint::None,
            guitar_at: f64::NEG_INFINITY,
            quiet_since: 0.0,
            level: 0.0,
            needle: Needle::default(),
            drawn_at: 0.0,
            alive_at: 0.0,
            stirred_at: 0.0,
        }
    }

    pub fn config(&self) -> &TunerConfig {
        &self.config
    }

    /// Change what to tune to, at any time. What is known about the strings is kept and compared
    /// with the new targets.
    pub fn configure(&mut self, config: TunerConfig) {
        let config = config.sane();
        if config == self.config {
            return;
        }
        if config.choice != self.config.choice {
            self.focus = chosen(&config);
            self.strum = Strum::No;
        }
        self.config = config;
        self.hint = Hint::None;
        for index in 0..STRINGS {
            self.judge(index);
        }
        self.place_needle();
    }

    /// Forget all strings, for example when another guitar is picked up.
    pub fn forget(&mut self) {
        *self = Self {
            drawn_at: self.drawn_at,
            ..Self::new(self.config)
        };
    }

    /// The lowest and highest frequency worth listening for with these targets, for
    /// [`PitchFinder::set_range`](crate::PitchFinder::set_range).
    pub fn range(&self) -> (f32, f32) {
        if self.config.choice == Choice::Chromatic {
            return (LOWEST_HZ, HIGHEST_HZ);
        }
        let targets = (0..STRINGS).map(|index| self.target(index));
        let (low, high) = targets.fold((127.0f64, 0.0f64), |(l, h), t| (l.min(t), h.max(t)));
        (hz_of(low - 9.0) as f32, hz_of(high + 12.0) as f32)
    }

    // ------------------------------------------------------------------------ listening

    /// Take in a snapshot of the strings as often as there is one. `now` is in seconds on any
    /// steady clock, the same one as for [`Tuner::reading`].
    pub fn hear_guitar(&mut self, status: &EngineStatus, now: f64) {
        self.listen_to(Source::Guitar, status.mode != GuitarMode::Single);
        let mut plucked = false;
        for (track, string) in self.tracks.iter_mut().zip(&status.strings) {
            plucked |= track.hear(string, now);
        }
        // The tuner was closed for a while, or has just been opened.
        let resumed = now - self.guitar_at > GAP;
        self.guitar_at = now;
        if resumed || status.keys != [0; 4] {
            self.quiet_since = now;
        }
        if !self.named {
            self.hear_unnamed(status, plucked, now);
            return;
        }
        if plucked {
            self.hint = Hint::None;
            self.quiet_since = now;
        }
        for index in 0..STRINGS {
            self.remember_track(index, now);
        }
        self.choose_track(plucked, now);
        let shown = self.focused_string().unwrap_or(self.leader);
        self.level = loudness(&status.strings[shown], &self.tracks[shown], now);
    }

    /// Take in what a [`PitchFinder`](crate::PitchFinder) heard.
    pub fn hear_sound(&mut self, heard: &Heard, now: f64) {
        self.listen_to(Source::Microphone, false);
        self.level = heard.level;
        let plucked = heard.pluck != self.single.pluck;
        self.single.pluck = heard.pluck;
        let pitch = (heard.hz > 0.0).then(|| pitch_of(f64::from(heard.hz)));
        self.hear_single(pitch, plucked, now);
    }

    fn listen_to(&mut self, source: Source, named: bool) {
        if (source, named) == (self.source, self.named) {
            return;
        }
        *self = Self {
            source,
            named,
            memory: self.memory,
            drawn_at: self.drawn_at,
            ..Self::new(self.config)
        };
    }

    /// With the switch on I the guitar does not say which string it is, only which note. That is
    /// enough as long as one string sounds at a time.
    fn hear_unnamed(&mut self, status: &EngineStatus, plucked: bool, now: f64) {
        let sounding = (0..STRINGS).filter(|index| self.tracks[*index].live);
        let newest = sounding.max_by(|a, b| {
            let since = |index: usize| self.tracks[index].since;
            since(*a).total_cmp(&since(*b))
        });
        let pitch = newest.and_then(|index| self.tracks[index].trail.last());
        self.level = newest.map_or(0.0, |index| {
            loudness(&status.strings[index], &self.tracks[index], now)
        });
        self.hear_single(pitch, plucked, now);
        if status.mode_known && status.keys != [0; 4] {
            self.hint = Hint::UseSwitchTwo;
        }
    }

    // ------------------------------------------------- a guitar that names its strings

    fn choose_track(&mut self, plucked: bool, now: f64) {
        let Some((leader, count)) = self.newest_pluck() else {
            return;
        };
        let meant = self.is_meant(leader, now);
        if plucked && count >= 3 {
            self.strum = Strum::Compare(now + COMPARE);
        } else if plucked && meant {
            self.strum = Strum::No;
        }
        if meant {
            self.leader = leader;
        }
        let track = &self.tracks[self.leader];
        let speechless = track.trail.last().is_none() && now - track.since > NO_PITCH;
        if speechless {
            self.hint = Hint::NoPitch;
        } else if self.hint == Hint::NoPitch {
            self.hint = Hint::None;
        }
        match self.config.choice {
            Choice::String(string) => {
                let chosen = usize::from(string) - 1;
                if plucked && leader != chosen && !self.tracks[chosen].live {
                    self.hint = Hint::OtherString(leader as u8 + 1);
                }
            }
            Choice::Chromatic => {
                if let Some(pitch) = self.tracks[self.leader].trail.pitch() {
                    self.set_note(pitch);
                }
            }
            Choice::Auto => match self.strum {
                Strum::No if speechless || self.tracks[self.leader].trail.last().is_some() => {
                    self.set_focus(Focus::String(self.leader));
                }
                Strum::Compare(until) if now >= until => {
                    self.strum = Strum::Compared;
                    self.set_focus(Focus::String(self.furthest_off()));
                }
                _ => {}
            },
        }
    }

    /// The firmest of the strings plucked last, and how many were plucked with it.
    fn newest_pluck(&self) -> Option<(usize, usize)> {
        let live = || (0..STRINGS).filter(|index| self.tracks[*index].live);
        let latest = live()
            .map(|i| self.tracks[i].since)
            .max_by(f64::total_cmp)?;
        let group = || live().filter(move |i| latest - self.tracks[*i].since <= TOGETHER);
        let firmest = group().max_by_key(|index| self.tracks[*index].vel)?;
        Some((firmest, group().count()))
    }

    /// Whether a note was played, rather than stirred up by the string that was.
    fn is_meant(&self, index: usize, now: f64) -> bool {
        let (new, old) = (&self.tracks[index], &self.tracks[self.leader]);
        index == self.leader
            || !old.live
            || f32::from(new.vel) >= GHOST * f32::from(old.vel)
            || now - new.since >= GHOST_SECS
    }

    /// The sounding string that needs tuning most.
    fn furthest_off(&self) -> usize {
        let off = |index: usize| {
            let known = self.memory[index].pitch;
            known.map_or(-1.0, |pitch| (pitch - self.target(index)).abs())
        };
        let live = (0..STRINGS).filter(|index| self.tracks[*index].live);
        live.max_by(|a, b| off(*a).total_cmp(&off(*b)))
            .unwrap_or(self.leader)
    }

    fn remember_track(&mut self, index: usize, now: f64) {
        let track = &self.tracks[index];
        if !track.live || now - track.since < WORTH_KEEPING {
            return;
        }
        if let Some(pitch) = track.trail.settled_pitch() {
            let since = track.since;
            self.remember(index, pitch, since);
        }
    }

    // --------------------------------------------------- one pitch, string unknown

    fn hear_single(&mut self, pitch: Option<f64>, plucked: bool, now: f64) {
        if plucked {
            self.single.live = false;
            self.hint = Hint::None;
        }
        let Some(pitch) = pitch else {
            if now - self.single.heard_at > GAP {
                self.single.live = false;
            }
            return;
        };
        let last = self.single.trail.last();
        let another = !self.single.live || last.is_none_or(|last| (pitch - last).abs() > JUMP);
        if another {
            self.single.trail.clear();
            self.single.since = now;
        }
        self.single.trail.push(now, pitch);
        self.single.live = true;
        self.single.heard_at = now;
        if another {
            self.place_single(pitch);
        } else if self.config.choice == Choice::Chromatic {
            self.set_note(pitch);
        }
        let elsewhere = matches!(self.hint, Hint::OtherString(_));
        if now - self.single.since < WORTH_KEEPING || elsewhere {
            return;
        }
        let settled = self.single.trail.settled_pitch();
        if let (Some(index), Some(pitch)) = (self.focused_string(), settled) {
            self.remember(index, pitch, self.single.since);
        }
    }

    /// Decide what a new pitch is about.
    fn place_single(&mut self, pitch: f64) {
        match self.config.choice {
            Choice::Chromatic => self.set_note(pitch),
            Choice::Auto => self.set_focus(Focus::String(self.likely_string(pitch))),
            Choice::String(string) => {
                let chosen = usize::from(string) - 1;
                let is = |index: usize| (pitch - self.target(index)).abs() < NEARLY;
                if let Some(other) = (0..STRINGS).find(|index| is(*index) && !is(chosen)) {
                    self.hint = Hint::OtherString(other as u8 + 1);
                }
            }
        }
        self.place_needle();
    }

    /// The string a pitch most likely comes from: the one whose target is nearest. But a string
    /// heard before is still where it was then, so a pitch far from there is another string on its
    /// way.
    fn likely_string(&self, pitch: f64) -> usize {
        let unlikely = |index: usize| {
            let off = (pitch - self.target(index)).abs();
            let known = self.memory[index].pitch;
            let moved = known.map_or(0.0, |known| (pitch - known).abs());
            off + if moved > JUMP { moved } else { 0.0 }
        };
        (0..STRINGS)
            .min_by(|a, b| unlikely(*a).total_cmp(&unlikely(*b)))
            .unwrap_or(0)
    }

    // ----------------------------------------------------------------------- memory

    /// Keep the pitch of a string that was plucked at `since`.
    fn remember(&mut self, index: usize, pitch: f64, since: f64) {
        if let Some(fret) = self.fret_held(index, pitch, since) {
            self.memory[index].disputed = Some((pitch, since));
            if self.focus == Some(Focus::String(index)) && self.hint == Hint::None {
                self.hint = Hint::Fretted(fret);
            }
            return;
        }
        self.memory[index].pitch = Some(pitch);
        self.judge(index);
    }

    /// Whether a string is in tune, with some slack once it was.
    fn judge(&mut self, index: usize) {
        let target = self.target(index);
        let memory = &mut self.memory[index];
        let slack = if memory.in_tune { WANDER } else { CLOSE };
        let near = |pitch: f64| (pitch - target).abs() * 100.0 <= slack;
        memory.in_tune = memory.pitch.is_some_and(near);
    }

    /// The fret a string seems to be held down at. Only when there is good reason to think so: it
    /// was near its note before, or nearly all the others are near theirs.
    fn fret_held(&self, index: usize, pitch: f64, since: f64) -> Option<u8> {
        let above = pitch - self.target(index);
        let fret = above.round();
        if fret < FRETS || (above - fret).abs() > 0.35 {
            return None;
        }
        let near = |index: usize, pitch: f64| (pitch - self.target(index)).abs() < NEARLY;
        let good_reason = match self.memory[index].pitch {
            // If not near, it was up here before, so this is what the open string sounds like.
            Some(known) => near(index, known),
            None if self.memory[index]
                .disputed
                .is_some_and(|(at, pluck)| pluck != since && (pitch - at).abs() < NEARLY) =>
            {
                false
            }
            None => {
                let others = (0..STRINGS).filter(|other| *other != index);
                let tuned = others.filter(|o| self.memory[*o].pitch.is_some_and(|p| near(*o, p)));
                tuned.count() >= 4
            }
        };
        good_reason.then_some(fret as u8)
    }

    // ------------------------------------------------------------------------ focus

    fn target(&self, index: usize) -> f64 {
        self.config.target(index)
    }

    fn focused_string(&self) -> Option<usize> {
        match self.focus {
            Some(Focus::String(index)) => Some(index),
            _ => None,
        }
    }

    fn focus_target(&self) -> Option<f64> {
        Some(match self.focus? {
            Focus::String(index) => self.target(index),
            Focus::Note(key) => f64::from(key) + self.config.shift(),
        })
    }

    /// The pitches in focus, and whether the string still sounds.
    fn current(&self) -> (&Trail, bool) {
        if !self.named {
            return (&self.single.trail, self.single.live);
        }
        let track = &self.tracks[self.focused_string().unwrap_or(self.leader)];
        (&track.trail, track.live)
    }

    fn set_note(&mut self, pitch: f64) {
        let note = pitch - self.config.shift();
        let stays = |key: u8| (note - f64::from(key)).abs() < NOTE_EDGE;
        if !matches!(self.focus, Some(Focus::Note(key)) if stays(key)) {
            self.set_focus(Focus::Note(note.round().clamp(0.0, 127.0) as u8));
        }
    }

    fn set_focus(&mut self, focus: Focus) {
        if self.focus != Some(focus) {
            self.focus = Some(focus);
            self.place_needle();
        }
    }

    /// Put the needle where the string in focus is, without sweeping there.
    fn place_needle(&mut self) {
        let pitch = self.current().0.pitch();
        let target = self.focus_target();
        let cents = pitch
            .zip(target)
            .map(|(pitch, target)| (pitch - target) * 100.0);
        self.needle.place(cents.unwrap_or(0.0));
    }

    // ------------------------------------------------------------------------ drawing

    /// What to show at this moment. Call it once per frame: it moves the needle and the strobe.
    pub fn reading(&mut self, now: f64) -> Reading {
        let secs = now - self.drawn_at;
        self.drawn_at = now;
        let (trail, live) = self.current();
        let (pitch, steady) = (trail.pitch(), trail.steady());
        if live {
            self.alive_at = now;
        }
        if live || self.tracks.iter().any(|track| track.live) {
            self.stirred_at = now;
        }
        if now - self.stirred_at > LINGER {
            self.rest();
        }
        let age = now - self.alive_at;
        let mut reading = self.blank();
        if reading.hint == Hint::None {
            reading.hint = self.general_hint();
        }
        if let (Some(pitch), Some(target), true) = (pitch, self.focus_target(), age <= LINGER) {
            if live {
                self.needle.follow((pitch - target) * 100.0, steady, secs);
            }
            self.show_needle(&mut reading, target);
            reading.age = age as f32;
        }
        reading
    }

    /// All has been silent for a while.
    fn rest(&mut self) {
        self.hint = Hint::None;
        self.level = 0.0;
        self.focus = chosen(&self.config);
    }

    /// A hint that is not about a single note.
    fn general_hint(&self) -> Hint {
        let known = self.memory.iter().filter_map(|memory| memory.pitch).count();
        let by_guitar = self.source == Source::Guitar;
        if by_guitar && known < STRINGS && self.guitar_at - self.quiet_since > PUZZLING {
            return Hint::Unheard;
        }
        self.shift_of_all().map_or(Hint::None, Hint::AllShifted)
    }

    /// The number of semitones by which all strings are off, if it is the same for all.
    fn shift_of_all(&self) -> Option<i8> {
        let off = |index: usize| Some(self.memory[index].pitch? - self.target(index));
        let shift = off(0)?.round();
        let shifted = |index| off(index).is_some_and(|off| (off - shift).abs() < 0.35);
        (shift != 0.0 && (0..STRINGS).all(shifted)).then_some(shift.clamp(-99.0, 99.0) as i8)
    }

    /// Everything but the needle.
    fn blank(&self) -> Reading {
        let mut reading = Reading {
            source: self.source,
            state: State::Waiting,
            string: 0,
            note: NoteName::default(),
            hz: 0.0,
            target_hz: 0.0,
            cents: 0.0,
            strobe: self.needle.strobe as f32,
            turn: Turn::None,
            hold: 0.0,
            level: self.level,
            age: 0.0,
            hint: self.hint,
            strings: std::array::from_fn(|index| self.string_state(index)),
            all_in_tune: self.memory.iter().all(|memory| memory.in_tune),
        };
        match self.focus {
            Some(Focus::String(index)) => {
                reading.string = index as u8 + 1;
                reading.note = self.config.name_of(reading.string);
            }
            Some(Focus::Note(key)) => reading.note = NoteName::new(key, false),
            None => {}
        }
        if let Some(target) = self.focus_target() {
            reading.target_hz = hz_of(target) as f32;
        }
        reading
    }

    fn show_needle(&self, reading: &mut Reading, target: f64) {
        let cents = self.needle.cents;
        reading.hz = hz_of(target + cents / 100.0) as f32;
        reading.cents = cents as f32;
        reading.strobe = self.needle.strobe as f32;
        reading.hold = self.needle.hold() as f32;
        reading.state = if self.needle.tuned {
            State::InTune
        } else if self.needle.close() {
            State::Close
        } else {
            State::Off
        };
        let misunderstood = matches!(self.hint, Hint::Fretted(_) | Hint::OtherString(_));
        if !self.needle.tuned && !misunderstood {
            reading.turn = match cents {
                c if c < -CLOSE => Turn::Tighten,
                c if c > CLOSE => Turn::Loosen,
                _ => Turn::None,
            };
        }
    }

    fn string_state(&self, index: usize) -> StringState {
        let memory = &self.memory[index];
        let live = if self.named {
            self.tracks[index].live
        } else {
            self.single.live && self.focused_string() == Some(index)
        };
        let off = memory.pitch.map(|pitch| pitch - self.target(index));
        StringState {
            note: self.config.name_of(index as u8 + 1),
            known: memory.pitch.is_some(),
            live,
            in_tune: memory.in_tune,
            cents: off.map_or(0.0, |off| (off * 100.0) as f32),
        }
    }
}

/// The string the player chose, if any.
fn chosen(config: &TunerConfig) -> Option<Focus> {
    match config.choice {
        Choice::String(string) => Some(Focus::String(usize::from(string) - 1)),
        _ => None,
    }
}

/// Loudness of a string for a meter. Only in position III does the guitar send how it dies away;
/// otherwise that is imagined.
fn loudness(string: &StringLive, track: &Track, now: f64) -> f32 {
    if !string.on {
        return 0.0;
    }
    if string.level < 1.0 {
        // Even a firm pluck is far from the top of the scale.
        return string.level.max(0.0).sqrt();
    }
    let faded = (-(now - track.since) / 1.5).exp() as f32;
    (f32::from(string.vel) / 127.0).sqrt() * faded
}
