//! Recorded instruments.
//!
//! A note plays one recording, picked by key and velocity and then bent to sound exactly as loud and
//! as bright as this velocity should ([`map`]). It is read at the right speed ([`reader`]) and passes
//! a tilt filter and a gentle low-pass. Around that:
//!
//! * **Letting go** rings out in two stages, a quick damping and a faint rest, and plays the release
//!   recording (dampers, key, room) as loud as the note still was.
//! * **Striking a ringing string again** lets the old note blend into the new one.
//! * **Sympathetic strings** answer held piano keys, ring together under the pedal and stay free on a harp.
//! * **Expression** changes the brightness of a sustained sound along its recorded velocity curve.
//! * **A phrase on a mono sound** goes on with the body of the next recording, cross-faded and lined
//!   up with the wave that is playing, instead of attacking every note. On a bow or a wind, notes picked
//!   one after the other are a phrase too: between two of them a string is silent for a moment, which
//!   is no reason to start the breath anew.
//! * **Drums** play to their end, except for those that cut each other off.
//!
//! Voices know nothing of each other. What has to cross between them (whose turn it is among equal
//! recordings, which string was struck again) is on the [`Bench`], shared by one bank.
//!
//! Levels move in straight lines between ticks, [`TICK`] frames apart and counted from the start of
//! the note, so the size of the blocks makes no difference.

mod colour;
mod map;
mod reader;
mod stand_in;
mod sympathy;
#[cfg(test)]
mod tests;

use super::{grand::SILENCE, make_bank};
use crate::{
    bank::{key_hz, Bank, Body, Poly, VoiceCore, VoiceMods},
    samples::{Part, SampleSet, Zone},
    MAX_BLOCK,
};
use colour::Colour;
use map::{aim, correction, pick, Map};
use reader::{Kernels, Ramp, Reader};
use rh_model::{Category, NoteId, PlayStyle, SampledParams};
pub use stand_in::{stand_in, stand_in_for};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed},
    Arc,
};
use sympathy::{Strings, Sympathy};

/// Leave room for overlapping releases and long runs under the piano pedal.
const POLYPHONY: usize = 48;
const TICK: usize = 32;
/// Notes of one phrase that can overlap while they cross-fade.
const OVERLAP: usize = 3;
/// Cross-fade from one note of a phrase to the next.
const RELAY_SECS: f32 = 0.045;
/// A note struck this soon after the last one ended goes on with the phrase.
const GAP_SECS: f32 = 0.04;
/// How far a note moves the phrase towards its own loudness: slurred, or picked again.
const SLURRED: f32 = 0.5;
const PICKED: f32 = 1.0;
/// Where a held note counts as past its attack.
const BODY_SECS: f64 = 0.18;
/// A choked cymbal is grabbed, not switched off.
const CHOKE_T60: f32 = 0.09;
/// A string struck while it still rings: the old sound gives way at this pace.
const RESTRUCK_T60: f32 = 0.45;
const RESTRUCK_DRUM_T60: f32 = 1.2;
/// Repeats of a recording that has no alternative borrow one from this many keys away at most.
const BORROW_KEYS: i32 = 4;
/// Groups of keys that cut each other off.
const CHOKES: usize = 8;

/// Work out what all voices share. Later voices find it done; call it early where a few milliseconds
/// matter.
pub fn prepare() {
    Kernels::shared();
}

// ----------------------------------------------------------------------------------- the instrument

/// A sampled instrument with everything its voices share.
pub struct Sampler {
    poly: Poly<SampledVoice>,
    map: Arc<Map>,
    /// Modelled drums for those a kit does not have.
    spare: Option<Box<dyn Bank>>,
    bench: Arc<Bench>,
    /// Notes held on a mono sound, latest last.
    phrase: Phrase,
    mono: bool,
    /// A mono sound whose instrument holds its notes, so that a phrase can go on across a gap.
    breathes: bool,
    /// The phrase has ended just now, or perhaps not. Its voice rings out already; [`Poly`] will hear
    /// of it when the gap has become too long.
    gap: Option<Gap>,
    gap_frames: usize,
    pedal: bool,
}

/// The last note of a phrase, let go of a moment ago.
struct Gap {
    note: NoteId,
    /// How it sounded, bend included.
    key: f32,
    /// Frames until it is too late to go on.
    left: usize,
}

impl Sampler {
    /// Prepare the recordings and shared string settings off the audio thread to avoid playback allocations.
    pub fn new(
        sample_rate: f32,
        set: Arc<SampleSet>,
        sound: &SampledParams,
        play: PlayStyle,
    ) -> Self {
        let bench = Arc::new(Bench::new(&set));
        let map = Arc::new(Map::new(&set));
        let drums = set.info.category == Category::Drums;
        let mut notes = set.zones.iter().filter(|z| z.part == Part::Note);
        let breathes = play.mono && notes.all(|z| z.looped.is_some() && z.fall == 0.0);
        let spare = drums.then(|| make_bank(sample_rate, &stand_in_for(&set.info, sound), play));
        // Resolve the instrument's response once so voices need only read it during playback.
        let score = Score {
            map: map.clone(),
            bench: bench.clone(),
            habit: Habit::of(&set),
            sympathy: sympathy::of(&set),
            air: air(set.info.category),
            stereo: set.zones.iter().any(|z| z.channels == 2),
            quiet_noise: set.zones.iter().all(|z| z.part != Part::Noise),
            softness: unit(sound.softness),
            swell: unit(sound.swell),
            noise: unit(sound.noise),
            // A bigger body is a higher recording played lower, and the other way round.
            shift: (0.5 - unit(sound.size)) * 12.0,
            set,
        };
        Self {
            poly: Poly::new(sample_rate, POLYPHONY, score, play),
            map,
            spare,
            bench,
            phrase: Phrase::default(),
            mono: play.mono,
            breathes,
            gap: None,
            gap_frames: (GAP_SECS * sample_rate) as usize,
            pedal: false,
        }
    }

    fn mono_note_on(&mut self, note: NoteId, key: f32, vel: f32) {
        self.phrase.lift(note);
        // The same note once more would be one long note without a new attack.
        let (goes_on, ended) = match self.gap.take() {
            Some(gap) if (gap.key - key).abs() > 0.5 => (Some(gap.note), None),
            gap => (None, gap),
        };
        if let Some(Gap { note, .. }) = ended {
            self.poly.note_off(note);
        }
        if goes_on.is_some() {
            self.bench.relay(key, vel, PICKED);
        } else if self.phrase.len > 0 {
            self.bench.relay(key, vel, SLURRED);
        }
        self.bench.lifted.store(false, Relaxed);
        self.phrase.put(note, key);
        self.poly.note_on(note, key, vel);
        if let Some(before) = goes_on {
            if before != note {
                self.poly.note_off(before);
            }
            // The string had died away, but this is a new pick.
            self.poly.expression(note, 1.0);
        }
    }

    /// False if there is more to do.
    fn mono_note_off(&mut self, note: NoteId) -> bool {
        let Some(key) = self.phrase.lift(note) else {
            return false;
        };
        if let Some(below) = self.phrase.latest() {
            self.bench.relay(below, 0.0, 0.0);
            return false;
        }
        if self.breathes {
            let left = self.gap_frames;
            self.gap = Some(Gap { note, key, left });
            self.bench.lifted.store(!self.pedal, Relaxed);
        }
        self.breathes
    }

    /// Count down, and give up waiting.
    fn wait(&mut self, frames: usize) {
        match &mut self.gap {
            Some(gap) if gap.left > 0 => gap.left = gap.left.saturating_sub(frames),
            Some(gap) => {
                let note = gap.note;
                self.gap = None;
                self.poly.note_off(note);
            }
            None => {}
        }
    }
}

impl Bank for Sampler {
    fn note_on(&mut self, note: NoteId, key: f32, vel: f32) {
        if let Some(spare) = &mut self.spare {
            if self.map.layers(Part::Note, key).is_empty() {
                return spare.note_on(note, key, vel);
            }
        }
        if self.mono {
            return self.mono_note_on(note, key, vel);
        }
        self.poly.note_on(note, key, vel);
    }
    fn note_off(&mut self, note: NoteId) {
        if self.mono && self.mono_note_off(note) {
            return;
        }
        self.poly.note_off(note);
        if let Some(spare) = &mut self.spare {
            spare.note_off(note);
        }
    }
    fn bend(&mut self, note: NoteId, semis: f32) {
        self.phrase.bend(note, semis);
        self.poly.bend(note, semis);
        if let Some(spare) = &mut self.spare {
            spare.bend(note, semis);
        }
    }
    fn expression(&mut self, note: NoteId, value: f32) {
        self.poly.expression(note, value);
        if let Some(spare) = &mut self.spare {
            spare.expression(note, value);
        }
    }
    fn pedal(&mut self, down: bool) {
        self.pedal = down;
        if self.gap.is_some() && !down {
            self.bench.lifted.store(true, Relaxed);
        }
        self.poly.pedal(down);
        if let Some(spare) = &mut self.spare {
            spare.pedal(down);
        }
    }
    fn set_macros(&mut self, tone: f32, sustain: f32) {
        self.poly.set_macros(tone, sustain);
        if let Some(spare) = &mut self.spare {
            spare.set_macros(tone, sustain);
        }
    }
    fn release_all(&mut self) {
        (self.phrase.len, self.gap, self.pedal) = (0, None, false);
        self.poly.release_all();
        if let Some(spare) = &mut self.spare {
            spare.release_all();
        }
    }
    fn kill(&mut self) {
        (self.phrase.len, self.gap, self.pedal) = (0, None, false);
        self.poly.kill();
        if let Some(spare) = &mut self.spare {
            spare.kill();
        }
    }
    fn render_add(&mut self, l: &mut [f32], r: &mut [f32], gain_l: f32, gain_r: f32) {
        self.wait(l.len());
        self.poly.render_add(l, r, gain_l, gain_r);
        if let Some(spare) = &mut self.spare {
            spare.render_add(l, r, gain_l, gain_r);
        }
    }
    fn active_voices(&self) -> usize {
        self.poly.active_voices() + self.spare.as_ref().map_or(0, |s| s.active_voices())
    }
}

/// Fingers down on a mono sound, mirroring what [`Poly`] does with them.
#[derive(Default)]
struct Phrase {
    notes: [Finger; 16],
    len: usize,
}

#[derive(Clone, Copy, Default)]
struct Finger {
    note: NoteId,
    key: f32,
    bend: f32,
}

impl Phrase {
    fn put(&mut self, note: NoteId, key: f32) {
        if self.len == self.notes.len() {
            self.lift(self.notes[0].note);
        }
        let bend = 0.0;
        self.notes[self.len] = Finger { note, key, bend };
        self.len += 1;
    }
    /// How it sounded, bend included, if it was the latest and therefore the one that sounds.
    fn lift(&mut self, note: NoteId) -> Option<f32> {
        let i = self.position(note)?;
        let Finger { key, bend, .. } = self.notes[i];
        self.notes.copy_within(i + 1..self.len, i);
        self.len -= 1;
        (i == self.len).then_some(key + bend)
    }
    fn bend(&mut self, note: NoteId, semis: f32) {
        if let Some(i) = self.position(note) {
            self.notes[i].bend = semis;
        }
    }
    fn position(&self, note: NoteId) -> Option<usize> {
        self.notes[..self.len].iter().position(|f| f.note == note)
    }
    fn latest(&self) -> Option<f32> {
        self.notes[..self.len].last().map(|f| f.key)
    }
}

/// Where the voices of one bank leave messages for each other. Atomics only because the bank may
/// move to another thread; no two threads ever use it at once.
struct Bench {
    /// Goes up each time a key is struck.
    struck: [AtomicU32; 128],
    /// The same for each group of keys that cut each other off.
    choked: [AtomicU32; CHOKES],
    /// The round played last, kept with the first recording of each layer.
    turns: Box<[AtomicU8]>,
    /// The recording played last.
    last: AtomicU32,
    /// Goes up when a phrase moves on; the note it moves to, how hard it was played, and how much
    /// that counts.
    relays: AtomicU32,
    relay_key: AtomicU32,
    relay_vel: AtomicU32,
    relay_share: AtomicU32,
    /// No finger is down on a mono sound, and the voice should ring out.
    lifted: AtomicBool,
}

impl Bench {
    fn new(set: &SampleSet) -> Self {
        let zero = |_| AtomicU32::new(0);
        Self {
            struck: std::array::from_fn(zero),
            choked: std::array::from_fn(zero),
            turns: set.zones.iter().map(|_| AtomicU8::new(0)).collect(),
            last: AtomicU32::new(u32::MAX),
            relays: AtomicU32::new(0),
            relay_key: AtomicU32::new(0),
            relay_vel: AtomicU32::new(0),
            relay_share: AtomicU32::new(0),
            lifted: AtomicBool::new(false),
        }
    }

    fn relay(&self, key: f32, vel: f32, share: f32) {
        self.relay_key.store(key.to_bits(), Relaxed);
        self.relay_vel.store(vel.to_bits(), Relaxed);
        self.relay_share.store(share.to_bits(), Relaxed);
        bump(&self.relays);
    }

    /// Whose turn it is among `rounds`: never the one that just played.
    fn turn(&self, rounds: &[u32], seed: u32) -> Option<u32> {
        let count = rounds.len() as u32;
        if count < 2 {
            return rounds.first().copied();
        }
        let turn = &self.turns[rounds[0] as usize];
        let next = (turn.load(Relaxed) as u32 + 1 + seed % (count - 1)) % count;
        turn.store(next as u8, Relaxed);
        Some(rounds[next as usize])
    }
}

fn bump(counter: &AtomicU32) -> u32 {
    let next = counter.load(Relaxed).wrapping_add(1);
    counter.store(next, Relaxed);
    next
}

/// How notes of an instrument end.
#[derive(Clone, Copy)]
struct Habit {
    drums: bool,
    /// Seconds to fall 60 dB in the quick stage, for the middle of the keyboard, and how much longer
    /// the lowest notes take.
    quick: f32,
    bass_longer: f32,
    /// The faint rest: how much of the level it is, and its own 60 dB time.
    rest: f32,
    slow: f32,
    undamped_from: f32,
    /// A note struck again is the same string, whether or not it was let go first.
    one_string_per_key: bool,
    gain: f32,
}

impl Habit {
    fn of(set: &SampleSet) -> Self {
        let (quick, bass_longer, rest, slow): (f32, f32, f32, f32) = match set.info.category {
            Category::Keys => (0.24, 1.6, 0.05, 1.3),
            Category::Organ => (0.08, 0.3, 0.02, 0.4),
            Category::Guitar => (0.17, 0.8, 0.06, 0.8),
            Category::Bass => (0.14, 0.5, 0.04, 0.5),
            Category::Pads => (0.8, 0.4, 0.12, 2.2),
            Category::Leads => (0.2, 0.4, 0.05, 0.7),
            Category::Drums => (0.3, 0.0, 0.0, 0.3),
        };
        let quick = match set.habits.release_secs {
            Some(secs) if secs.is_finite() => secs.clamp(0.02, 20.0),
            _ => quick,
        };
        let gain_db = set.habits.gain_db;
        Self {
            drums: set.info.category == Category::Drums,
            quick,
            bass_longer,
            rest,
            slow: slow.max(quick * 1.5),
            undamped_from: set.habits.undamped_from.map_or(f32::INFINITY, f32::from),
            one_string_per_key: matches!(set.info.category, Category::Keys | Category::Drums),
            gain: if gain_db.is_finite() {
                gain(gain_db.clamp(-40.0, 40.0))
            } else {
                1.0
            },
        }
    }
}

/// Let expression shape sustained sounds fully, organ and bellows partly, and struck notes only in level.
fn air(category: Category) -> f32 {
    match category {
        Category::Pads | Category::Leads => 1.0,
        Category::Organ => 0.6,
        _ => 0.0,
    }
}

/// Everything about the instrument a voice needs to play a note.
#[derive(Clone)]
pub struct Score {
    set: Arc<SampleSet>,
    map: Arc<Map>,
    bench: Arc<Bench>,
    habit: Habit,
    /// Settings for the shared strings, absent when the recording needs no sympathetic resonance.
    sympathy: Option<Strings>,
    /// Share of the recorded brightness change that follows per-note expression.
    air: f32,
    stereo: bool,
    /// The instrument has no recordings of its noises, so the attack itself is shaped instead.
    quiet_noise: bool,
    softness: f32,
    swell: f32,
    noise: f32,
    /// Look for recordings this many keys higher.
    shift: f32,
}

impl Score {
    fn zone(&self, index: u32) -> &Zone {
        &self.set.zones[index as usize]
    }

    /// Where on the keyboard to look for a recording of `key`. Hammers, dampers and drums do not
    /// change with the size of the body.
    fn lookup(&self, part: Part, key: f32) -> f32 {
        if part == Part::Note && !self.habit.drums {
            key + self.shift
        } else {
            key
        }
    }

    /// Decibels a soft sound takes off the highs, beyond playing gentle recordings.
    fn duller(&self) -> f32 {
        6.0 * self.softness
    }

    /// The recording for a note, and its corrections in decibels. A `struck` note takes care not to
    /// sound exactly like the one before.
    fn find(&self, part: Part, key: f32, vel: f32, seed: u32, struck: bool) -> Option<Choice> {
        let key = self.lookup(part, key);
        let layers = self.map.layers(part, key);
        // Close to a boundary either recording will do; that is one more source of variety.
        let felt = (vel + 0.02 * wander(seed, 1)).max(0.0);
        let layer = pick(layers, felt)?;
        let rounds = self.map.rounds(layer);
        let mut zone = self.bench.turn(rounds, seed >> 8)?;
        if part == Part::Note {
            let again = rounds.len() == 1 && self.bench.last.load(Relaxed) == zone;
            if struck && again && !self.habit.drums {
                zone = self.borrow(key, felt, seed).unwrap_or(zone);
            }
            self.bench.last.store(zone, Relaxed);
        }
        let target = aim(layers, vel);
        let fix = correction(self.zone(zone), layer, target);
        Some(Choice {
            zone,
            level_db: fix.loudness.clamp(-60.0, 20.0),
            tilt_db: fix.brightness,
        })
    }

    /// The group of keys that cut each other off this key belongs to.
    fn choke_of(&self, key: u8) -> Option<usize> {
        let chokes = self.set.habits.chokes.iter().take(CHOKES);
        chokes.into_iter().position(|group| group.contains(&key))
    }

    /// Another recording close by, so that a repeated note does not sound like a machine.
    fn borrow(&self, key: f32, vel: f32, seed: u32) -> Option<u32> {
        let own = self.bench.last.load(Relaxed);
        let up = if seed & 0x40 == 0 { 1 } else { -1 };
        [up, -up].into_iter().find_map(|side| {
            (1..=BORROW_KEYS).find_map(|away| {
                let near = key + (side * away) as f32;
                let layer = pick(self.map.layers(Part::Note, near), vel)?;
                let zone = *self.map.rounds(layer).first()?;
                let close = (self.zone(zone).root - key).abs() <= BORROW_KEYS as f32 + 0.5;
                (zone != own && close).then_some(zone)
            })
        })
    }
}

struct Choice {
    zone: u32,
    level_db: f32,
    tilt_db: f32,
}

// ---------------------------------------------------------------------------------------- one note

/// A recording with a level of its own.
#[derive(Clone, Copy, Default)]
struct Take {
    reader: Reader,
    /// Linear, before everything that moves.
    level: f32,
    /// On its way to where the last tick sent it.
    ramp: Ramp,
    /// Has not sounded yet, so it need not be eased in.
    fresh: bool,
    /// How far its loop has faded, in decibels.
    faded: f32,
    /// Progress of its cross-fade, 0..=1, and where that is heading.
    fade: f32,
    fade_in: bool,
}

/// Which of the shared counters a voice has seen.
#[derive(Clone, Copy, Default)]
struct Seen {
    key: usize,
    struck: u32,
    choke: Option<usize>,
    choked: u32,
    relays: u32,
}

pub struct SampledVoice {
    sr: f32,
    key: f32,
    vel: f32,
    seed: u32,
    /// Frames since the start, and until the next tick.
    age: u64,
    until_tick: usize,
    /// `notes[0]` is the current one, the others are fading out of a phrase.
    notes: [Take; OVERLAP],
    noise: Take,
    release: Take,
    seen: Seen,
    released: bool,
    /// The note is over for good. Until then a phrase can pick it up again.
    over: bool,
    /// The two stages of ringing out, and the pace of being stopped by something else.
    quick: f32,
    rest: f32,
    stopped: f32,
    /// Decibels added or taken by the Sustain macro while the note is held.
    held_db: f32,
    /// How loud it has been, and is.
    loudest: f32,
    loud: f32,
    /// How much brighter than recorded, and where that is heading.
    tilt_db: f32,
    tilt_goal: f32,
    colour: Colour,
    /// Weight of new and old in a cross-fade: 1 for waves that line up, 0.5 for strangers.
    kinship: f32,
}

impl VoiceCore for SampledVoice {
    type Params = Score;

    /// Give the bank one set of sympathetic strings so all its notes can excite each other.
    fn body(score: &Score, sample_rate: f32) -> Option<Box<dyn Body>> {
        Some(Box::new(Sympathy::new(score.sympathy?, sample_rate)))
    }

    fn new(sample_rate: f32) -> Self {
        // Built here, so that the audio thread never has to.
        Kernels::shared();
        Self {
            sr: sample_rate,
            key: 60.0,
            vel: 0.0,
            seed: 1,
            age: 0,
            until_tick: 0,
            notes: Default::default(),
            noise: Take::default(),
            release: Take::default(),
            seen: Seen::default(),
            released: false,
            over: false,
            quick: 0.0,
            rest: 0.0,
            stopped: 1.0,
            held_db: 0.0,
            loudest: 0.0,
            loud: 0.0,
            tilt_db: 0.0,
            tilt_goal: 0.0,
            colour: Colour::default(),
            kinship: 1.0,
        }
    }

    fn start(&mut self, score: &Score, key: f32, vel: f32, seed: u32) {
        *self = Self {
            key,
            vel,
            seed,
            quick: 1.0,
            ..Self::new(self.sr)
        };
        self.seen = Seen::now(score, key);
        // Swelling notes leave the attack out rather than just hiding it.
        let skip = 0.12 * score.swell as f64;
        let felt = self.touch(score);
        if let Some(choice) = score.find(Part::Note, key, felt, seed, true) {
            self.tilt_db = choice.tilt_db - score.duller();
            self.tilt_goal = self.tilt_db;
            let level = self.level_of(score, &choice);
            self.notes[0] = part(score, choice.zone, level, skip, key, self.sr);
        }
        let amount = noise_gain(score.noise) * (1.0 - score.swell);
        if amount > 0.0 {
            if let Some(choice) = score.find(Part::Noise, key, vel, seed, true) {
                let zone = score.zone(choice.zone);
                let level = amount * zone.gain * gain(choice.level_db) * score.habit.gain;
                self.noise = part(score, choice.zone, level, 0.0, zone.root, self.sr);
            }
        }
    }

    fn release(&mut self, score: &Score, mods: &VoiceMods) {
        self.over = true;
        self.let_go(score, mods.sustain);
    }

    /// Read pitch and expression at note-relative ticks so filter updates follow the recording.
    fn render(&mut self, score: &Score, mods: &VoiceMods, l: &mut [f32], r: &mut [f32]) -> bool {
        let n = l.len().min(r.len()).min(MAX_BLOCK);
        l.fill(0.0);
        r.fill(0.0);
        let mut at = 0;
        while at < n {
            if self.until_tick == 0 {
                // Preserve the pitch calculation's rounding when interpolating expression alongside it.
                let key = mods.key + (mods.key_end - mods.key) * at as f32 / n as f32;
                let along = at as f32 / n as f32;
                if !self.tick(score, mods, sane_key(key), mods.expr_at(along)) {
                    return false;
                }
                self.until_tick = TICK;
            }
            let part = self.until_tick.min(n - at);
            self.run(score, &mut l[at..at + part], &mut r[at..at + part]);
            self.until_tick -= part;
            at += part;
        }
        true
    }
}

impl SampledVoice {
    /// Start ringing out.
    fn let_go(&mut self, score: &Score, sustain: f32) {
        if score.habit.drums || self.released {
            return;
        }
        self.released = true;
        // With a lot of Sustain, damping gives way to ringing on.
        let rest = score.habit.rest + (0.5 - score.habit.rest) * (2.0 * sustain - 1.0).max(0.0);
        // Less than 1 if it had only just been picked up again.
        let left = self.quick;
        (self.quick, self.rest) = (left * (1.0 - rest), left * rest);
        let amount = noise_gain(score.noise);
        if amount == 0.0 || self.undamped(score) {
            return;
        }
        let Some(choice) = score.find(Part::Release, self.key, self.vel, self.seed >> 3, true)
        else {
            return;
        };
        // What rings in the release recording is what was still ringing in the string; the
        // mechanics are heard even when nothing is left of the note.
        let left = (self.loud / self.loudest.max(SILENCE)).clamp(0.0, 1.0);
        let zone = score.zone(choice.zone);
        let touch = gain(-14.0 * (1.0 - self.vel));
        let level = amount * zone.gain * touch * (0.15 + 0.85 * left.sqrt()) * score.habit.gain;
        let away = (self.key - zone.root).clamp(-7.0, 7.0);
        self.release = part(score, choice.zone, level, 0.0, zone.root + away, self.sr);
    }

    /// The phrase goes on after all. The level comes back as fast as the next recording fades in.
    fn pick_up(&mut self) {
        self.released = false;
        (self.quick, self.rest) = (self.quick + self.rest, 0.0);
        self.release.fade_in = false;
    }

    /// Velocity as far as the choice of recording is concerned.
    fn touch(&self, score: &Score) -> f32 {
        self.vel * (1.0 - score.softness)
    }

    /// The linear level of a note. A soft sound uses gentle recordings, but playing harder is still
    /// louder.
    fn level_of(&self, score: &Score, choice: &Choice) -> f32 {
        let layers = score
            .map
            .layers(Part::Note, score.lookup(Part::Note, self.key));
        let lift = aim(layers, self.vel).loudness - aim(layers, self.touch(score)).loudness;
        let zone = score.zone(choice.zone);
        let rounder = colour::lift(zone, -score.duller());
        let varied = 0.4 * wander(self.seed, 2);
        let level_db = choice.level_db + 0.9 * lift - rounder + varied;
        zone.gain * score.habit.gain * gain(level_db.min(24.0))
    }

    fn undamped(&self, score: &Score) -> bool {
        self.key >= score.habit.undamped_from
    }

    /// Update levels, filters and readers together every [`TICK`] frames and stop when the note ends.
    fn tick(&mut self, score: &Score, mods: &VoiceMods, key: f32, expr: f32) -> bool {
        let secs = TICK as f32 / self.sr;
        let lifted = score.bench.lifted.load(Relaxed);
        if lifted {
            self.let_go(score, mods.sustain);
        }
        let moves_on = self.seen.follow_phrase(score);
        if moves_on && self.released && !self.over && !lifted {
            self.pick_up();
        }
        if !self.released {
            self.quick = (self.quick + secs / RELAY_SECS).min(1.0);
        }
        if moves_on && !self.released && !self.relay(score) {
            // No room to cross-fade into yet; look again at the next tick.
            self.seen.relays = self.seen.relays.wrapping_sub(1);
        }
        if let Some(t60) = self.seen.stopped_by(score, self.released) {
            self.stopped *= falling(secs, t60);
        }
        if self.released && !self.undamped(score) {
            let longer = ((mods.sustain - 0.5) * 6.0).exp2();
            let deep = 1.0 + score.habit.bass_longer * ((60.0 - key) / 40.0).clamp(0.0, 1.0);
            self.quick *= falling(secs, score.habit.quick * deep * longer);
            self.rest *= falling(secs, score.habit.slow * deep * longer);
        }
        self.hold(score, mods.sustain, secs);

        let ringing = (self.quick + self.rest) * self.stopped * gain(self.held_db);
        if ringing < SILENCE {
            self.notes = Default::default();
        }
        self.shape(score, mods.tone, expr, key, secs);
        let warmth = gain(3.5 * (1.0 - 2.0 * mods.tone));
        let level = ringing * self.swelling(score) * warmth;
        let first = self.age == 0;
        for part in self.notes.iter_mut().filter(|p| p.reader.on) {
            let zone = &score.set.zones[part.reader.zone as usize];
            part.advance(zone, level, self.kinship, secs);
            let fine = 0.006 * wander(self.seed, 3);
            part.reader
                .head_for(Reader::speed(zone, key + fine, self.sr), TICK, first);
        }
        for part in [&mut self.noise, &mut self.release] {
            if part.reader.on {
                let zone = &score.set.zones[part.reader.zone as usize];
                part.advance(zone, self.stopped, 1.0, secs);
            }
        }
        self.loudest = self.loudest.max(self.loud);
        self.loud *= falling(secs, 0.4);
        self.age += TICK as u64;
        let notes = self.notes.iter().any(|p| p.reader.on);
        notes || self.noise.reader.on || self.release.reader.on
    }

    /// The Sustain macro on a note that is still held: below the middle, strings are damped by hand;
    /// above it, they die away more slowly than recorded.
    fn hold(&mut self, score: &Score, sustain: f32, secs: f32) {
        let zone = score.zone(self.notes[0].reader.zone);
        if zone.looped.is_some() && zone.fall == 0.0 {
            return;
        }
        let amount = 2.0 * sustain - 1.0;
        if amount < 0.0 {
            self.held_db -= 34.0 * (-amount).powf(1.5) * secs;
        } else if !self.released && !score.habit.drums {
            let most = 9.0 * amount;
            if self.held_db < most {
                self.held_db = (self.held_db + 3.0 * amount * secs).min(most);
            }
        }
    }

    /// Level of a note that swells in.
    fn swelling(&self, score: &Score) -> f32 {
        if score.swell == 0.0 {
            return 1.0;
        }
        let rise = 0.02 + 1.6 * score.swell * score.swell;
        let x = (self.age as f32 / self.sr / rise).min(1.0);
        x * x * (3.0 - 2.0 * x)
    }

    /// How much darker than at full expression, in dB, following the instrument's measured brightness curve.
    fn opened(&self, score: &Score, expr: f32) -> f32 {
        if score.air == 0.0 || expr >= 1.0 {
            return 0.0;
        }
        // Compare two touches on the same key without switching recordings mid-note.
        let layers = score
            .map
            .layers(Part::Note, score.lookup(Part::Note, self.key));
        let felt = self.touch(score);
        let lost = aim(layers, felt * expr).brightness - aim(layers, felt).brightness;
        score.air * lost.clamp(-24.0, 0.0)
    }

    /// Shape the sustained tone with expression while keeping the first moment open at low Tone.
    fn shape(&mut self, score: &Score, tone: f32, expr: f32, key: f32, secs: f32) {
        let time = self.age as f32 / self.sr;
        let bright = 2.0 * tone - 1.0;
        let mut tilt = self.tilt_db + bright * if bright > 0.0 { 10.0 } else { 6.0 };
        if score.quiet_noise {
            tilt += 10.0 * (score.noise - 0.5) * (-time / 0.02).exp();
        }
        tilt += self.opened(score, expr);
        self.tilt_db += (self.tilt_goal - self.tilt_db) * (1.0 - (-secs / 0.03).exp());
        let first = self.age == 0;
        self.colour
            .tilt(tilt.clamp(-26.0, 18.0), key, self.sr, TICK, first);

        let dark = (-bright).max(0.0) + 0.35 * score.softness;
        let open = 2.2 * dark * (-time / 0.03).exp();
        let cutoff = (20_000.0 * (open - 3.6 * dark).exp2()).max(2.5 * key_hz(key));
        self.colour.darken(cutoff, self.sr);
    }

    /// Go on with the recording of the next note of a phrase. False if there is no room yet.
    fn relay(&mut self, score: &Score) -> bool {
        let Some(slot) = (1..OVERLAP).find(|i| !self.notes[*i].reader.on) else {
            return false;
        };
        let struck = f32::from_bits(score.bench.relay_vel.load(Relaxed));
        let share = f32::from_bits(score.bench.relay_share.load(Relaxed));
        self.key = sane_key(f32::from_bits(score.bench.relay_key.load(Relaxed)));
        self.vel += share * (struck - self.vel);
        self.seed = self.seed.wrapping_mul(0x9E37_79B9) | 1;
        let Some(choice) = score.find(Part::Note, self.key, self.touch(score), self.seed, false)
        else {
            return true;
        };
        let level = self.level_of(score, &choice);
        self.tilt_goal = choice.tilt_db - score.duller();
        let old = self.notes[0];
        if !old.reader.on {
            // The previous take has ended, so start the new note from its beginning.
            self.kinship = 1.0;
            self.notes[0] = part(score, choice.zone, level, 0.0, self.key, self.sr);
            return true;
        }
        if old.reader.zone == choice.zone {
            // The same recording simply changes its pitch.
            self.notes[0].level = level;
            return true;
        }
        let (from, to) = (score.zone(old.reader.zone), score.zone(choice.zone));
        let at = match to.looped {
            // Winds, bows, voices: past the attack.
            Some([start, _]) if to.fall == 0.0 => {
                BODY_SECS.min(start as f64 / to.sample_rate as f64)
            }
            // Strings: as far into the ringing as the note before.
            _ => old.reader.seconds(from).max(0.03),
        };
        let mut new = part(score, choice.zone, level, at, self.key, self.sr);
        self.kinship = new.reader.line_up(to, &old.reader, from);
        new.fade = 0.0;
        new.faded = old.faded;
        self.notes[slot] = Take {
            fade_in: false,
            ..old
        };
        self.notes[0] = new;
        true
    }

    /// Add up the recordings and filter them. Nothing here depends on where blocks begin.
    fn run(&mut self, score: &Score, l: &mut [f32], r: &mut [f32]) {
        let parts = self.notes.iter_mut();
        for part in parts.chain([&mut self.noise, &mut self.release]) {
            if part.reader.on {
                let zone = &score.set.zones[part.reader.zone as usize];
                let right = score.stereo.then_some(&mut *r);
                part.reader.add(zone, part.ramp, l, right);
                part.ramp.now += part.ramp.step * l.len() as f32;
            }
        }
        self.loud = self.loud.max(self.colour.process(l, r, score.stereo));
    }
}

impl Take {
    /// Work out the level for the next tick.
    fn advance(&mut self, zone: &Zone, level: f32, kinship: f32, secs: f32) {
        if zone.fall > 0.0 && self.reader.looping(zone) {
            self.faded += zone.fall * secs;
        }
        let weight = if kinship >= 1.0 {
            self.fade
        } else {
            self.fade.powf(0.5 + 0.5 * kinship)
        };
        let goal = self.level * level * weight * gain(-self.faded);
        if self.fresh {
            self.ramp.now = goal;
            self.fresh = false;
        }
        self.ramp.step = (goal - self.ramp.now) / TICK as f32;
        let ended =
            (!self.fade_in && self.fade <= 0.0 && self.ramp.now < SILENCE) || self.faded > 110.0;
        self.reader.on &= !ended;
        let change = secs / RELAY_SECS;
        self.fade = if self.fade_in {
            (self.fade + change).min(1.0)
        } else {
            (self.fade - change).max(0.0)
        };
    }
}

fn part(score: &Score, zone: u32, level: f32, at: f64, key: f32, sr: f32) -> Take {
    let about = score.zone(zone);
    Take {
        reader: Reader::start(zone, about, at, Reader::speed(about, key, sr)),
        level,
        ramp: Ramp::default(),
        fresh: true,
        faded: 0.0,
        fade: 1.0,
        fade_in: true,
    }
}

impl Seen {
    /// Announce a new note, and remember how things stand.
    fn now(score: &Score, key: f32) -> Self {
        let bench = &score.bench;
        let key = key.round().clamp(0.0, 127.0) as usize;
        let choke = score.choke_of(key as u8);
        Self {
            key,
            struck: bump(&bench.struck[key]),
            choke,
            choked: choke.map_or(0, |group| bump(&bench.choked[group])),
            relays: bench.relays.load(Relaxed),
        }
    }

    /// True once after each step of a phrase.
    fn follow_phrase(&mut self, score: &Score) -> bool {
        let relays = score.bench.relays.load(Relaxed);
        std::mem::replace(&mut self.relays, relays) != relays
    }

    /// How fast a later note takes this one's place, if one does.
    fn stopped_by(&self, score: &Score, released: bool) -> Option<f32> {
        let bench = &score.bench;
        let grabbed = self
            .choke
            .is_some_and(|group| bench.choked[group].load(Relaxed) != self.choked);
        if grabbed {
            return Some(CHOKE_T60);
        }
        let again = bench.struck[self.key].load(Relaxed) != self.struck;
        let same_string = released || score.habit.one_string_per_key;
        (again && same_string).then_some(if score.habit.drums {
            RESTRUCK_DRUM_T60
        } else {
            RESTRUCK_T60
        })
    }
}

// ------------------------------------------------------------------------------------- arithmetic

fn unit(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sane_key(key: f32) -> f32 {
    if key.is_finite() {
        key.clamp(-24.0, 160.0)
    } else {
        60.0
    }
}

/// Decibels to a linear gain.
#[inline]
fn gain(db: f32) -> f32 {
    (db * (std::f32::consts::LN_10 / 20.0)).exp()
}

/// Factor for `secs` of a decay that takes `t60` to fall by 60 dB.
#[inline]
fn falling(secs: f32, t60: f32) -> f32 {
    (-6.907_755 * secs / t60.max(1e-3)).exp()
}

/// How loud the noises are: silent at 0, as recorded at 0.5, 10 dB closer at 1.
fn noise_gain(noise: f32) -> f32 {
    if noise <= 0.5 {
        (2.0 * noise).powf(1.5)
    } else {
        gain(20.0 * (noise - 0.5))
    }
}

/// A number in -1..1 that differs from note to note; `kind` tells apart what it is used for.
fn wander(seed: u32, kind: u32) -> f32 {
    let mut x = seed.wrapping_add(kind.wrapping_mul(0x6C07_8965)) | 1;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x.wrapping_mul(0x9E37_79B9) as i32 as f32 * (1.0 / 2_147_483_648.0)
}
