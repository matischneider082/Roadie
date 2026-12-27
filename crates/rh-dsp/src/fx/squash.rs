//! Levelling in the manner of an optical studio compressor: it evens out loud and soft notes, lets
//! them ring longer, and stays out of the way of the attack.
//!
//! A lamp and a light-sensitive resistor set the gain in the original. The resistor lets go in two
//! stages, half of it within a tenth of a second and the rest over a second or more. That memory is
//! why it sounds smooth. The bass counts for less, so a low note does not push the melody down, and
//! the make-up gain is chosen such that ordinary playing stays as loud as it was.

use super::parts::{ease, flush, gain_of, OnePole};
use super::smooth::Smooth;
use rh_model::CompKind;

/// Frames between two looks at the level; the gain glides in between.
const STEP: usize = 16;
/// Level of ordinary playing, in dB. Here squash leaves the loudness alone.
const NOMINAL_DB: f32 = -21.0;
/// Width of the bend between "untouched" and "held", in dB.
const KNEE_DB: f32 = 14.0;

pub struct Squash {
    kind: CompKind,
    step: usize,
    dc: [OnePole; 2],
    dc_coef: f32,
    amount: Smooth,
    /// It has done nothing lately and does not know how loud the sound is.
    lost: bool,
    /// Decibels above which it begins to hold, and the share of every decibel that is taken away.
    threshold: f32,
    slope: f32,
    makeup: f32,
    bass: [OnePole; 2],
    bass_coef: f32,
    power: f32,
    rise: f32,
    fall: f32,
    /// Two parts of the resistor: how many decibels too loud they take the sound to be, and how fast
    /// they follow and let go.
    cells: [Cell; 2],
    gain: f32,
    slide: f32,
    left: usize,
}

struct Cell {
    share: f32,
    held: f32,
    grab: f32,
    let_go: f32,
}

impl Cell {
    #[inline]
    fn follow(&mut self, wanted: f32) -> f32 {
        let k = if wanted > self.held {
            self.grab
        } else {
            self.let_go
        };
        self.held = flush(self.held + (wanted - self.held) * k);
        self.held * self.share
    }
}

impl Squash {
    /// `amount` is 0..=1. At 0 the sound passes untouched, for free.
    pub fn new(sample_rate: f32, amount: f32) -> Self {
        Self::with_kind(sample_rate, amount, CompKind::Optical)
    }

    /// Build the detector off-thread, sampling gain more frequently for fast FET attacks.
    pub fn with_kind(sample_rate: f32, amount: f32, kind: CompKind) -> Self {
        // Separate attack and release constants model each gain element's memory.
        let (step, rise, fall) = match kind {
            CompKind::Optical => (STEP, 0.004, 0.045),
            CompKind::Fet => (4, 0.00015, 0.026),
            CompKind::Stomp => (8, 0.0015, 0.065),
        };
        let slow_rate = sample_rate / step as f32;
        // Configure each part of the envelope at the control rate.

        let cell = |share, grab, let_go| Cell {
            share,
            held: 0.0,
            grab: ease(slow_rate, grab),
            let_go: ease(slow_rate, let_go),
        };
        // Start from silence, with no detector history from the previous circuit.
        let mut squash = Self {
            kind,
            step,
            dc: Default::default(),
            dc_coef: OnePole::coef(sample_rate, 18.0),
            amount: Smooth::new(slow_rate, 0.012, amount.clamp(0.0, 1.0)),
            lost: false,
            threshold: 0.0,
            slope: 0.0,
            makeup: 0.0,
            bass: Default::default(),
            bass_coef: OnePole::coef(sample_rate, 140.0),
            power: 0.0,
            rise: ease(sample_rate, rise),
            fall: ease(sample_rate, fall),
            cells: match kind {
                CompKind::Optical => [cell(0.55, 0.009, 0.09), cell(0.45, 0.07, 1.1)],
                CompKind::Fet => [cell(0.8, 0.00015, 0.055), cell(0.2, 0.0005, 0.15)],
                CompKind::Stomp => [cell(0.85, 0.002, 0.12), cell(0.15, 0.009, 0.28)],
            },
            gain: 1.0,
            slide: 0.0,
            left: 0,
        };
        squash.set_up();
        squash.gain = gain_of(squash.makeup);
        squash
    }

    pub fn set(&mut self, amount: f32) {
        self.lost |= self.idle();
        self.amount.set(amount.clamp(0.0, 1.0));
    }

    pub fn amount(&self) -> f32 {
        self.amount.target()
    }

    /// Nothing to do, now and in the next moment.
    pub fn idle(&self) -> bool {
        self.amount.off() && self.gain == 1.0 && self.left == 0
    }

    /// Finish pending changes at once. Only for use in silence.
    pub fn settle(&mut self) {
        self.amount.snap();
        self.set_up();
        self.lost = false;
        if self.amount.off() {
            self.clear();
        }
    }

    /// It is about to be heard again in the middle of a sound that it has not followed.
    pub fn wake(&mut self) {
        self.lost = true;
    }

    /// Balance the ratio against nominal playing so turning up sustain adds no level jump.
    fn set_up(&mut self) {
        // Stomp approaches limiting to hold a plucked string longer.
        let amount = self.amount.now();
        self.threshold = NOMINAL_DB - 15.0 * amount;
        // From 1.2 : 1 for a touch to 4 : 1.
        self.slope = 0.75 * amount * 1.3 / (amount + 0.3);
        if self.kind == CompKind::Stomp {
            self.slope *= 1.2;
        }
        self.makeup = self.slope * self.too_loud(NOMINAL_DB);
    }

    /// How far a steady sound at `level` dB is above what is left alone.
    fn too_loud(&self, level: f32) -> f32 {
        let over = level - self.threshold + 0.5 * KNEE_DB;
        if over <= 0.0 {
            0.0
        } else if over < KNEE_DB {
            over * over / (2.0 * KNEE_DB)
        } else {
            over - 0.5 * KNEE_DB
        }
    }

    /// Judge from one block what it would know if it had been listening.
    fn catch_up(&mut self, l: &[f32], r: &[f32]) {
        self.clear();
        let power: f32 = l.iter().zip(r).map(|(a, b)| a * a + b * b).sum();
        self.power = 0.5 * power / l.len().max(1) as f32;
        let held = self.too_loud(self.level());
        self.cells.iter_mut().for_each(|c| c.held = held);
        self.gain = gain_of(self.makeup - self.slope * held);
        self.lost = false;
    }

    /// Keep the stereo detector linked so compression never pulls the image sideways.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.idle() {
            return;
        }
        if self.lost {
            self.catch_up(l, r);
        }
        for (a, b) in l.iter_mut().zip(r) {
            // Three quarters of the bass is hidden from the lamp.
            let heard = [*a - 0.75 * self.bass[0].low(*a, self.bass_coef), {
                *b - 0.75 * self.bass[1].low(*b, self.bass_coef)
            }];
            let power = 0.5 * (heard[0] * heard[0] + heard[1] * heard[1]);
            let k = if power > self.power {
                self.rise
            } else {
                self.fall
            };
            self.power = flush(self.power + (power - self.power) * k);
            if self.left == 0 {
                self.left = self.step;
                self.look();
            }
            self.left -= 1;
            self.gain += self.slide;
            *a *= self.gain;
            *b *= self.gain;
            if self.kind == CompKind::Fet {
                // AC-couple only the added even harmonic so bypass stays exactly dry.
                for (x, dc) in [a, b].into_iter().zip(&mut self.dc) {
                    let grit = *x * super::parts::soft(2.0 * *x);
                    *x += 0.055 * self.amount.now() * dc.high(grit, self.dc_coef);
                }
            }
        }
    }

    /// Decide where the gain should be after the next few frames.
    fn look(&mut self) {
        if !self.amount.settled() {
            self.amount.tick();
            self.set_up();
        }
        let wanted = self.too_loud(self.level());
        let held: f32 = self.cells.iter_mut().map(|c| c.follow(wanted)).sum();
        self.slide = (gain_of(self.makeup - self.slope * held) - self.gain) / self.step as f32;
        if self.amount.off() && self.slide.abs() < 1e-7 {
            (self.gain, self.slide, self.left) = (1.0, 0.0, 1);
        }
    }

    /// Compensate peak detector bias so the same nominal sine holds unity gain.
    fn level(&self) -> f32 {
        // It rises faster than it falls, so it stays about 2 dB above the average.
        10.0 * self.power.max(1e-9).log10()
            - match self.kind {
                CompKind::Optical => 2.0,
                CompKind::Fet => 2.3,
                CompKind::Stomp => 2.0,
            }
    }

    /// Clear detector and grit history so a stopped note cannot affect the next attack.
    pub fn clear(&mut self) {
        self.dc = Default::default();
        self.bass = Default::default();
        self.power = 0.0;
        self.cells.iter_mut().for_each(|c| c.held = 0.0);
        self.gain = gain_of(self.makeup);
        (self.slide, self.left) = (0.0, 0);
    }
}

impl super::swap::Part for Squash {
    /// Process the linked pair during a compressor swap.
    fn play(&mut self, l: &mut [f32], r: &mut [f32], _: &[f32]) {
        self.process(l, r);
    }
    /// Preserve detector history when only the knob changes.
    fn follow(&mut self, other: &Self) -> bool {
        if self.kind != other.kind {
            return false;
        }
        self.set(other.amount());
        true
    }
    /// Finish a silent change before resuming playback.
    fn settle(&mut self) {
        self.settle();
    }
    /// Drop envelope history after a kill.
    fn clear(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    fn tone(level_db: f32, secs: f32) -> Vec<f32> {
        let peak = 10f32.powf(level_db / 20.0) * 2f32.sqrt();
        (0..(secs * SR) as usize)
            .map(|i| peak * (i as f32 * 440.0 / SR * std::f32::consts::TAU).sin())
            .collect()
    }

    fn change(amount: f32, level_db: f32) -> f32 {
        let mut x = tone(level_db, 4.0);
        let before = lab::rms(&x[144_000..]);
        let mut y = x.clone();
        Squash::new(SR, amount).process(&mut x, &mut y);
        assert_eq!(x, y);
        lab::db(lab::rms(&x[144_000..]) / before)
    }

    #[test]
    fn soft_notes_come_up_and_loud_ones_down() {
        for amount in [0.2, 0.5, 1.0] {
            let [soft, usual, loud] = [-36.0, NOMINAL_DB, -9.0].map(|db| change(amount, db));
            assert!(
                usual.abs() < 0.8,
                "{amount}: ordinary playing moves by {usual:.2} dB"
            );
            assert!(
                soft > 1.0 && loud < -1.5,
                "{amount}: {soft:.1} and {loud:.1} dB"
            );
        }
        assert!(change(1.0, -36.0) > change(0.3, -36.0) + 3.0);
    }

    #[test]
    fn it_comes_and_goes_without_a_jump() {
        // Turned from nothing to full and back in the middle of a loud note.
        let x = tone(-12.0, 3.0);
        let (mut l, mut r) = (x.clone(), x.clone());
        let mut squash = Squash::new(SR, 0.0);
        for (i, (l, r)) in l.chunks_mut(96).zip(r.chunks_mut(96)).enumerate() {
            match i {
                300 => squash.set(1.0),
                800 => squash.set(0.0),
                _ => {}
            }
            squash.process(l, r);
        }
        assert_eq!(l[..300 * 96], x[..300 * 96], "nothing to do at first");
        assert_eq!(l[1_200 * 96..], x[1_200 * 96..], "nor at the end");
        assert!(squash.idle());
        let level = |i: usize| lab::db(lab::rms(&l[i * 96..(i + 5) * 96]));
        // It knows at once how loud the note is, instead of starting with a burst.
        let held = level(700) - level(200);
        assert!(held < -2.0);
        for i in 300..340 {
            let now = level(i) - level(200);
            assert!(
                (held - 1.5..0.6).contains(&now),
                "block {i}: {now:.1} of {held:.1} dB"
            );
        }
        assert!(lab::max_step(&l) < 1.3 * lab::max_step(&x));
    }

    #[test]
    fn the_attack_gets_through_and_letting_go_takes_two_stages() {
        // Loud for a second, then 20 dB softer: the gain comes back quickly at first, then slowly.
        let mut x = tone(-8.0, 1.0);
        x.extend(tone(-28.0, 3.0));
        let dry = x.clone();
        let mut y = x.clone();
        Squash::new(SR, 0.7).process(&mut x, &mut y);
        let gain = |at: f32| {
            let i = (at * SR) as usize;
            lab::db(lab::rms(&x[i..i + 480]) / lab::rms(&dry[i..i + 480]))
        };
        assert!(
            gain(0.0) > gain(0.3) + 3.0,
            "the first 10 ms are not held back"
        );
        let (start, soon, late) = (gain(1.0), gain(1.35), gain(3.5));
        assert!(soon - start > 2.5, "{start:.1} to {soon:.1}");
        assert!(late - soon > 1.0, "{soon:.1} to {late:.1}");
    }

    #[test]
    fn a_steady_bass_is_not_distorted() {
        let mut x: Vec<f32> = (0..96_000)
            .map(|i| 0.4 * (i as f32 * 41.2 / SR * std::f32::consts::TAU).sin())
            .collect();
        let mut y = x.clone();
        Squash::new(SR, 0.8).process(&mut x, &mut y);
        let part = &x[48_000..48_000 + 32_768];
        let third = lab::level_at(part, SR, 123.6) - lab::level_at(part, SR, 41.2);
        assert!(third < -40.0, "third harmonic at {third:.0} dB");
    }
}
