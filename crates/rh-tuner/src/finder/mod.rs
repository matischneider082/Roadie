//! Pitch from sound, for any guitar or bass through a microphone or audio input.
//!
//! ```text
//! samples -> intake -> history -> rough period -> octave check -> exact pitch from the partials
//!                  \-> onset: a pluck starts a new, short stretch that grows as the note rings
//! ```
//!
//! Every 20 ms the newest stretch of sound is examined. Nothing is allocated after [`PitchFinder::new`]
//! and no sound is kept beyond the last third of a second.

mod fine;
mod fourier;
mod intake;
mod leftover;
mod onset;
mod rough;

use fine::{Bend, Fine, Octave};
use intake::Intake;
use leftover::Leftover;
use onset::{Onset, SILENCE};
use rough::Rough;

/// Lowest pitch that can be found, a little below the low B of a five-string bass.
pub const LOWEST_HZ: f32 = 27.0;
/// Highest pitch that can be found.
pub const HIGHEST_HZ: f32 = 1500.0;

/// Examinations per second.
const PER_SECOND: f32 = 50.0;
/// The scrape of the pick, which has no pitch, lasts about this long.
const SCRAPE_SECS: f32 = 0.006;
/// Long notes are examined over this many periods, or this long, whichever is longer.
const PERIODS: f32 = 26.0;
const LONG_SECS: f32 = 0.16;
/// How well a sound must match itself to count as a note at all, and to be believed at once.
const CLEAR: f32 = 0.72;
const VERY_CLEAR: f32 = 0.93;
/// A note that is already known may become less clear than that before it is given up.
const STILL_CLEAR: f32 = 0.6;
/// The least share of the sound a note's partials must have.
const CONVINCING: f32 = 0.05;
/// Two examinations agree when they are this close.
const SAME: f64 = 0.012;
/// After this many examinations a note was certainly there.
const ESTABLISHED: u32 = 15;
/// Longest wait before a new note replaces the current one without a pluck.
const DOUBTS: u8 = 3;

/// What [`PitchFinder`] says, 50 times a second, whether or not there is a note.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    /// Loudness, 0..=1 over the 60 dB that matter.
    pub level: f32,
    /// Counts plucks, so that a new one can be told from the same note ringing on.
    pub pluck: u32,
    /// The pitch in hertz, or 0 when there is no clear one.
    pub hz: f32,
    /// How clear the note is, 0..=1.
    pub clarity: f32,
}

/// The note being followed.
#[derive(Clone, Copy)]
struct Note {
    hz: f64,
    bend: Bend,
    /// The octave has been checked over a long enough stretch.
    sure: bool,
    /// Examinations that heard it, and those in a row that heard something else.
    looks: u32,
    doubts: u8,
}

pub struct PitchFinder {
    intake: Intake,
    onset: Onset,
    leftover: Leftover,
    rough: Rough,
    fine: Fine,
    /// The latest sound at the working rate.
    history: History,
    /// How many of the latest samples belong to the current note.
    fresh: usize,
    since_look: usize,
    hop: usize,
    lowest: f32,
    highest: f32,
    note: Option<Note>,
    /// The note that faded away last.
    faded: Option<f64>,
    /// A pitch heard once, waiting to be heard again.
    candidate: Option<f64>,
    plucks: u32,
    /// The current sound began with a pluck.
    plucked: bool,
}

impl PitchFinder {
    /// Any sample rate from 8 to 192 kHz.
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() {
            sample_rate.clamp(8_000.0, 400_000.0)
        } else {
            48_000.0
        };
        let intake = Intake::new(sample_rate);
        let rate = intake.rate();
        let mut finder = Self {
            onset: Onset::new(rate),
            leftover: Leftover::new(),
            rough: Rough::new(),
            fine: Fine::new(rate),
            history: History::new(),
            fresh: 0,
            since_look: 0,
            hop: (rate / PER_SECOND) as usize,
            lowest: LOWEST_HZ,
            highest: HIGHEST_HZ,
            note: None,
            faded: None,
            candidate: None,
            plucks: 0,
            plucked: false,
            intake,
        };
        finder.set_range(LOWEST_HZ, HIGHEST_HZ);
        finder
    }

    /// Only look for pitches between these, for example those a tuning can produce. Rumble below
    /// is filtered out, so a narrower range is a little more robust.
    pub fn set_range(&mut self, lowest: f32, highest: f32) {
        if !(lowest.is_finite() && highest.is_finite()) {
            return;
        }
        self.lowest = lowest.clamp(LOWEST_HZ, 0.5 * HIGHEST_HZ);
        self.highest = highest.clamp(2.0 * self.lowest, HIGHEST_HZ);
        self.intake.set_lowest(self.lowest);
    }

    /// Forget everything, for example when another input is chosen.
    pub fn reset(&mut self) {
        self.intake.reset();
        self.onset.reset();
        self.fresh = 0;
        self.leftover.forget();
        self.lose();
    }

    /// Listen to more sound (one channel, -1..=1). `heard` is called after every 20 ms of it.
    pub fn feed(&mut self, samples: &[f32], mut heard: impl FnMut(Heard)) {
        for sample in samples {
            if let Some(x) = self.intake.push(*sample) {
                if self.take(x) {
                    heard(self.look());
                }
            }
        }
    }

    /// Store one sample at the working rate. True when it is time to look.
    fn take(&mut self, x: f32) -> bool {
        self.history.push(x);
        self.fresh = (self.fresh + 1).min(fine::LONGEST);
        if self.onset.push(x) {
            self.pluck();
        }
        self.since_look += 1;
        if self.since_look < self.hop {
            return false;
        }
        self.since_look = 0;
        true
    }

    fn pluck(&mut self) {
        self.plucks = self.plucks.wrapping_add(1);
        self.plucked = true;
        self.candidate = None;
        self.faded = None;
        if let Some(note) = self.note.take() {
            self.leftover.add(note.hz);
        }
        let scrape = (SCRAPE_SECS * self.intake.rate()) as usize;
        // Counting starts after the scrape, part of which has yet to come.
        self.fresh = self.onset.block().saturating_sub(scrape);
    }

    fn lose(&mut self) {
        if let Some(note) = self.note.take().filter(|note| note.looks > ESTABLISHED) {
            self.faded = Some(note.hz);
        }
        self.candidate = None;
        self.plucked = false;
    }

    fn look(&mut self) -> Heard {
        let power = self.onset.power();
        let mut heard = Heard {
            level: level(power),
            pluck: self.plucks,
            ..Heard::default()
        };
        if power < SILENCE {
            self.leftover.forget();
            self.lose();
            return heard;
        }
        if let Some((hz, clarity)) = self.find() {
            heard.hz = hz as f32;
            heard.clarity = clarity;
        }
        heard
    }

    fn find(&mut self) -> Option<(f64, f32)> {
        let rate = self.intake.rate();
        self.leftover.age();
        let sound = self.leftover.without(self.history.latest(self.fresh), rate);
        if let Some(note) = self.note {
            let near = self.rough.recheck(sound, rate / note.hz as f32);
            let Some(near) = near.filter(|near| near.clarity >= STILL_CLEAR) else {
                self.doubt(note);
                return None;
            };
            let hz = f64::from(rate / near.period);
            return self.follow(Note { hz, ..note }, near.clarity);
        }
        self.rough
            .listen(sound, rate / self.highest, rate / self.lowest);
        let best = self.rough.best().filter(|m| m.clarity >= CLEAR)?;
        self.meet(f64::from(rate / best.period), best.clarity)
    }

    /// The note was not recognised this time. If that lasts, perhaps it only faded, or perhaps
    /// another string was plucked so gently that it went unnoticed and now drowns this one.
    fn doubt(&mut self, note: Note) {
        let doubts = note.doubts + 1;
        self.note = Some(Note { doubts, ..note });
        if doubts >= DOUBTS {
            self.lose();
            self.leftover.add(note.hz);
            self.fresh = self.fresh.min((usize::from(DOUBTS) + 1) * self.hop);
        }
    }

    /// Measure a note exactly, starting from a rough idea.
    fn follow(&mut self, note: Note, clarity: f32) -> Option<(f64, f32)> {
        let mut note = note;
        if !note.sure {
            self.check_octave(&mut note)?;
        }
        let sound = self.history.latest(self.stretch(note.hz));
        let exact = self.fine.measure(sound, note.hz, note.bend, &self.leftover);
        let Some(exact) = exact.filter(|exact| exact.share >= CONVINCING) else {
            // Something repeats, but its partials are not where they should be.
            self.doubt(note);
            return None;
        };
        note.looks += 1;
        note.doubts = 0;
        note.hz = exact.hz;
        note.bend = exact.bend;
        self.note = Some(note);
        Some((exact.hz, clarity))
    }

    /// What is left of a fading note, mixed with hum, may look like one several octaves off.
    fn is_remnant(&self, hz: f64) -> bool {
        self.faded.is_some_and(|faded| {
            let times = (faded / hz).max(hz / faded);
            times > 1.5 && (times / times.round() - 1.0).abs() < 0.01
        })
    }

    /// Correct the octave if need be. `None` while the pitch had better not be shown.
    fn check_octave(&mut self, note: &mut Note) -> Option<()> {
        let (lowest, highest) = (f64::from(self.lowest), f64::from(self.highest));
        // Each round is a factor of two or three.
        for _ in 0..3 {
            // An octave lower takes twice as long to recognise.
            let sound = self.history.latest(self.stretch(0.5 * note.hz));
            match self.fine.octave(sound, note.hz, lowest, &self.leftover)? {
                Octave::Times(factor) if (lowest..=highest).contains(&(note.hz * factor)) => {
                    note.hz *= factor;
                    note.bend = Bend::default();
                }
                Octave::Right | Octave::Times(_) => {
                    note.sure = true;
                    break;
                }
                Octave::Likely => break,
                Octave::Doubtful => return None,
            }
        }
        Some(())
    }

    /// Something new: believe it at once when it is very clear, else when heard twice.
    fn meet(&mut self, hz: f64, clarity: f32) -> Option<(f64, f32)> {
        let again = self.candidate.is_some_and(|c| (c / hz - 1.0).abs() < SAME);
        self.candidate = Some(hz);
        if clarity < VERY_CLEAR && !again {
            return None;
        }
        if !self.plucked && (is_mains(hz) || self.is_remnant(hz)) {
            return None;
        }
        self.candidate = None;
        self.leftover.remove(hz);
        self.follow(
            Note {
                hz,
                bend: Bend::default(),
                sure: false,
                looks: 0,
                doubts: 0,
            },
            clarity,
        )
    }

    /// How many samples of the current note are worth examining: enough periods to be exact, but
    /// no more, so that the reading keeps up with the peg.
    fn stretch(&self, hz: f64) -> usize {
        let rate = self.intake.rate();
        let wanted = (PERIODS * rate / hz as f32).max(LONG_SECS * rate);
        self.fresh.min(wanted as usize)
    }
}

/// The last [`fine::LONGEST`] samples, always in one piece.
struct History {
    /// Twice as long, so that moving everything back to the front is rarely needed.
    samples: Box<[f32]>,
    end: usize,
}

impl History {
    fn new() -> Self {
        Self {
            samples: vec![0.0; 2 * fine::LONGEST].into(),
            end: fine::LONGEST,
        }
    }

    fn push(&mut self, x: f32) {
        if self.end == self.samples.len() {
            self.samples.copy_within(fine::LONGEST.., 0);
            self.end = fine::LONGEST;
        }
        self.samples[self.end] = x;
        self.end += 1;
    }

    /// The newest `count` samples, oldest first.
    fn latest(&self, count: usize) -> &[f32] {
        &self.samples[self.end - count.min(fine::LONGEST)..self.end]
    }
}

/// Hum from the power line, or from a lamp or amplifier fed by it, at 50 or 60 Hz and twice that.
/// Nobody plucked it.
fn is_mains(hz: f64) -> bool {
    [50.0, 60.0, 100.0, 120.0]
        .iter()
        .any(|hum| (hz / hum - 1.0).abs() < 0.006)
}

/// Power to a meter reading: 0 at -66 dB, 1 at -6 dB.
fn level(power: f32) -> f32 {
    ((10.0 * power.max(1e-12).log10() + 66.0) / 60.0).clamp(0.0, 1.0)
}
