//! Seven pedals between leveler and amplifier share two oversampled clipping stages.
//!
//! ```text
//! input curve -> (some of it past everything) -> first clipping -> low and high trimmed -> gate
//!             -> second clipping -> tone -> output curve -> make-up
//! ```
//!
//! The original three differ in how they treat the hand. The overdrive lets lows and a good share of the
//! untouched sound pass beside the clipping, so soft picking stays clean and loud picking breaks up,
//! mids first. The distortion cuts lows before it clips twice, hard, so everything comes out tight and
//! equally loud. The fuzz has so much gain that hardly more than the direction of the wave is left;
//! loud notes also push it off centre, which is why it growls and changes colour as a note fades.
//!
//! Clipping runs at four times the sample rate with blurred corners ([`Edge`]), so fast high chords
//! stay clean. The loudness of ordinary playing is the same for every setting; see
//! [`Voicing::level`].

use super::eq::{Curve, Eq};
use super::parts::{
    between_steps, eases, firm, flush, gain_of, loudest, soft, Eases, Edge, Gate, Glide, OnePole,
    Quad, PART,
};
use super::smooth::Smooth;
use super::swap::Part;
use rh_model::DirtKind;

/// Everything that sets one pedal apart from another. Pairs of gains are for Amount 0 and 1, in
/// decibels.
struct Voicing {
    before: &'static [Eq],
    /// Lows below this are not clipped.
    body_hz: f32,
    /// Share of the sound that passes beside the clipping.
    clean: f32,
    first: [f32; 2],
    /// How far off centre it clips, and how much further loud playing pushes it.
    lean: f32,
    drift: f32,
    /// What the first clipping passes on: lows below and fizz above stay behind.
    keeps: (f32, f32),
    second: [f32; 2],
    /// Level at which it clips.
    size: f32,
    /// The Tone knob weighs what lies below the first frequency against what lies above the second.
    /// If the first is lower, a dip remains in between; if it is higher, a hump.
    split: (f32, f32),
    /// How many decibels full Tone takes from the one and gives to the other.
    tilt: (f32, f32),
    after: &'static [Eq],
    /// Decibels that keep the loudness, for evenly spaced settings of Amount at medium Tone, and what
    /// other settings of Tone need on top. Measured; the tests print new rows when something above
    /// has changed.
    level: ([f32; AMOUNTS], [f32; TONES]),
}

const AMOUNTS: usize = 9;
const TONES: usize = 5;

const OVERDRIVE: Voicing = Voicing {
    before: &[Eq::LowCut(45.0, 0.7)],
    body_hz: 520.0,
    clean: 0.3,
    first: [6.0, 38.0],
    lean: 0.14,
    drift: 0.16,
    keeps: (30.0, 7_500.0),
    second: [0.0, 5.0],
    size: 0.17,
    split: (1_500.0, 750.0),
    tilt: (3.0, 9.0),
    after: &[Eq::Bell(850.0, 0.6, 2.0), Eq::HighCut(6_500.0, 0.7)],
    level: (
        [2.4, 0.2, -2.1, -4.3, -6.2, -7.5, -8.5, -9.1, -9.4],
        [0.0, 0.5, 0.0, -2.0, -5.2],
    ),
};

const DISTORTION: Voicing = Voicing {
    before: &[Eq::LowCut(105.0, 0.75), Eq::Bell(1_100.0, 0.6, 5.0)],
    body_hz: 20.0,
    clean: 0.0,
    first: [8.0, 40.0],
    lean: 0.08,
    drift: 0.05,
    keeps: (110.0, 6_000.0),
    second: [0.0, 14.0],
    size: 0.25,
    split: (900.0, 900.0),
    tilt: (5.0, 9.0),
    after: &[
        Eq::LowShelf(180.0, 3.5),
        Eq::Bell(430.0, 0.8, -2.0),
        Eq::HighCut(6_500.0, 0.8),
    ],
    level: (
        [3.3, -0.9, -4.2, -6.3, -7.6, -8.3, -8.7, -8.9, -9.0],
        [-2.0, -0.2, 0.0, -2.1, -5.9],
    ),
};

const FUZZ: Voicing = Voicing {
    before: &[Eq::LowCut(35.0, 0.7), Eq::HighCut(2_600.0, 0.6)],
    body_hz: 20.0,
    clean: 0.0,
    first: [10.0, 50.0],
    lean: 0.3,
    drift: 0.5,
    keeps: (28.0, 4_500.0),
    second: [3.0, 20.0],
    size: 0.25,
    split: (480.0, 1_150.0),
    tilt: (7.0, 9.0),
    after: &[Eq::LowShelf(140.0, 2.0), Eq::HighCut(5_200.0, 0.6)],
    level: (
        [4.6, -0.5, -3.7, -5.3, -6.0, -6.3, -6.5, -6.5, -6.6],
        [-5.1, -1.7, 0.0, -1.7, -5.7],
    ),
};

// A high-headroom input stage preserves the pick attack as gain rounds the peaks.
const BOOST: Voicing = Voicing {
    before: &[Eq::LowCut(35.0, 0.7)],
    body_hz: 70.0,
    clean: 0.55,
    first: [-2.0, 16.0],
    lean: 0.09,
    drift: 0.03,
    keeps: (32.0, 14_000.0),
    second: [-2.0, 1.0],
    size: 0.68,
    split: (950.0, 950.0),
    tilt: (2.0, 5.0),
    after: &[Eq::HighCut(13_000.0, 0.72)],
    level: (
        [0.4, -0.8, -2.2, -3.7, -5.4, -7.0, -8.7, -10.3, -11.8],
        [-0.2, 0.1, 0.0, -0.8, -2.1],
    ),
};

// Leave the low strings clean under a clipped, mid-forward parallel path.
const TRANSPARENT: Voicing = Voicing {
    before: &[Eq::LowCut(35.0, 0.7)],
    body_hz: 390.0,
    clean: 0.78,
    first: [2.0, 32.0],
    lean: 0.08,
    drift: 0.1,
    keeps: (110.0, 9_500.0),
    second: [-2.0, 6.0],
    size: 0.21,
    split: (1300.0, 800.0),
    tilt: (2.0, 6.0),
    after: &[Eq::Bell(1050.0, 0.7, 1.6), Eq::HighCut(9400.0, 0.7)],
    level: (
        [-1.6, -2.5, -3.9, -5.5, -7.2, -8.7, -9.9, -10.7, -11.2],
        [0.4, 0.5, 0.0, -1.2, -3.1],
    ),
};

// A hard second clip feeds a reverse filter, clockwise rolling the top away.
const RODENT: Voicing = Voicing {
    before: &[Eq::LowCut(85.0, 0.7), Eq::Bell(1800.0, 0.65, 6.0)],
    body_hz: 65.0,
    clean: 0.0,
    first: [7.0, 39.0],
    lean: 0.035,
    drift: 0.0,
    keeps: (65.0, 5100.0),
    second: [4.0, 16.0],
    size: 0.23,
    split: (1100.0, 1100.0),
    tilt: (0.0, -9.0),
    after: &[Eq::HighCut(5500.0, 0.65)],
    level: (
        [1.0, -2.5, -5.0, -6.5, -7.5, -8.0, -8.3, -8.4, -8.4],
        [-5.8, -2.4, 0.0, 1.4, 2.1],
    ),
};

// Keep the first stage below hard limiting so rectification retains the octave.
const OCTAVE_FUZZ: Voicing = Voicing {
    before: &[Eq::LowCut(58.0, 0.7), Eq::HighCut(2900.0, 0.7)],
    body_hz: 24.0,
    clean: 0.08,
    first: [3.0, 18.0],
    lean: 0.0,
    drift: 0.0,
    keeps: (52.0, 4600.0),
    second: [5.0, 25.0],
    size: 0.24,
    split: (650.0, 980.0),
    tilt: (4.0, 6.0),
    after: &[Eq::HighCut(5250.0, 0.7)],
    level: (
        [10.7, 6.6, 2.8, -0.6, -3.3, -5.2, -6.4, -7.0, -7.4],
        [-1.5, -0.2, 0.0, -1.2, -3.5],
    ),
};

// Resolve the selected pedal once so rendering uses only precomputed coefficients.
fn voicing(kind: DirtKind) -> Option<&'static Voicing> {
    match kind {
        DirtKind::None => None,
        DirtKind::Overdrive => Some(&OVERDRIVE),
        DirtKind::Distortion => Some(&DISTORTION),
        DirtKind::Fuzz => Some(&FUZZ),
        DirtKind::Boost => Some(&BOOST),
        DirtKind::Transparent => Some(&TRANSPARENT),
        DirtKind::Rodent => Some(&RODENT),
        DirtKind::OctaveFuzz => Some(&OCTAVE_FUZZ),
    }
}

pub struct Dirt {
    kind: DirtKind,
    v: &'static Voicing,
    amount: Smooth,
    tone: Smooth,
    now: Setting,
    before: Curve,
    after: Curve,
    quad: Quad,
    hit: [Edge; 2],
    gate: Gate,
    sides: [Side; 2],
    /// How far loud playing has pushed the clipping off centre.
    pushed: f32,
    push_ease: Eases,
    coefs: Coefs,
}

/// What follows from the two knobs.
#[derive(Clone, Copy, Default)]
struct Setting {
    first: f32,
    second: f32,
    low: f32,
    high: f32,
}

struct Coefs {
    body: f32,
    keeps: (f32, f32),
    split: (f32, f32),
    dc: f32,
}

#[derive(Clone, Copy, Default)]
struct Side {
    body: OnePole,
    thin: OnePole,
    round: OnePole,
    dc: OnePole,
    low: OnePole,
    high: OnePole,
}

impl Dirt {
    /// `None` for no pedal.
    pub fn new(sample_rate: f32, kind: DirtKind, amount: f32, tone: f32) -> Option<Self> {
        let v = voicing(kind)?;
        let fast = 4.0 * sample_rate;
        let mut dirt = Self {
            kind,
            v,
            amount: Smooth::new(sample_rate, 0.03, amount.clamp(0.0, 1.0)),
            tone: Smooth::new(sample_rate, 0.03, tone.clamp(0.0, 1.0)),
            now: Setting::default(),
            before: Curve::new(sample_rate, v.before),
            after: Curve::new(sample_rate, v.after),
            quad: Quad::default(),
            hit: [v.lean, 0.0].map(Edge::at),
            gate: Gate::new(sample_rate),
            sides: Default::default(),
            pushed: 0.0,
            push_ease: eases(sample_rate, 0.035),
            coefs: Coefs {
                body: OnePole::coef(fast, v.body_hz),
                keeps: (
                    OnePole::coef(fast, v.keeps.0),
                    OnePole::coef(fast, v.keeps.1),
                ),
                split: (
                    OnePole::coef(sample_rate, v.split.0),
                    OnePole::coef(sample_rate, v.split.1),
                ),
                dc: OnePole::coef(sample_rate, 14.0),
            },
        };
        dirt.set_up();
        Some(dirt)
    }

    pub fn set(&mut self, amount: f32, tone: f32) {
        self.amount.set(amount.clamp(0.0, 1.0));
        self.tone.set(tone.clamp(0.0, 1.0));
    }

    fn set_up(&mut self) {
        let (v, amount, tone) = (self.v, self.amount.now(), self.tone.now());
        let between = |[a, b]: [f32; 2]| gain_of(a + (b - a) * amount);
        let level = between_steps(&v.level.0, amount) + between_steps(&v.level.1, tone);
        let turn = 2.0 * tone - 1.0;
        self.now = Setting {
            first: between(v.first),
            second: between(v.second),
            low: gain_of(level - turn * v.tilt.0),
            high: gain_of(level + turn * v.tilt.1),
        };
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.before.process(l, r);
        for (l, r) in l.chunks_mut(PART).zip(r.chunks_mut(PART)) {
            let before = self.now;
            if !(self.amount.settled() && self.tone.settled()) {
                for _ in 0..l.len() {
                    self.amount.tick();
                    self.tone.tick();
                }
                self.set_up();
            }
            self.clip(&before, l, r);
            self.colour(&before, l, r);
        }
        self.quad.rest();
        self.after.process(l, r);
    }

    // Run both nonlinear stages at 4x so their harmonics are filtered before decimation.
    #[inline]
    fn clip(&mut self, before: &Setting, l: &mut [f32], r: &mut [f32]) {
        // Use linked peaks to keep the two channels moving together.
        let (v, n) = (self.v, l.len());
        let peak = loudest(l).max(loudest(r));
        let gate = self.gate.next(peak, 0.0, n);
        let first = Glide::new(before.first, self.now.first, n);
        let second = Glide::new(before.second, self.now.second, n);
        let was = v.lean + v.drift * self.pushed;
        let push = soft(peak * self.now.first * 0.25);
        self.pushed = flush(self.pushed + (push - self.pushed) * self.push_ease[n]);
        let lean = Glide::new(was, v.lean + v.drift * self.pushed, n);

        let (c, sides, [one, two]) = (&self.coefs, &mut self.sides, &mut self.hit);
        self.quad.bend(l, r, |eight| {
            for (i, x) in eight.iter_mut().enumerate() {
                let (first, second) = (first.at(i), second.at(i));
                let (gate, lean) = (gate.at(i), lean.at(i));
                let rest = firm(lean);
                let past = x.map(|x| x * v.clean);
                for [a, b] in x.as_chunks_mut::<2>().0 {
                    *a = sides[0].body.high(*a, c.body) * first + lean;
                    *b = sides[1].body.high(*b, c.body) * first + lean;
                }
                one.bend(x);
                for [a, b] in x.as_chunks_mut::<2>().0 {
                    for (side, x) in sides.iter_mut().zip([a, b]) {
                        // Round the full-wave fold near zero and block its DC before clipping again.
                        let signal = if self.kind == DirtKind::OctaveFuzz {
                            *x * *x / (*x * *x + 0.004).sqrt()
                        } else {
                            *x - rest
                        };
                        let thin = side.thin.high(signal, c.keeps.0);
                        *x = side.round.low(thin, c.keeps.1) * gate * second;
                    }
                }
                two.bend(x);
                for (x, past) in x.iter_mut().zip(past) {
                    *x = *x * v.size + past;
                }
            }
        });
    }

    #[inline]
    fn colour(&mut self, before: &Setting, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let low = Glide::new(before.low, self.now.low, n);
        let high = Glide::new(before.high, self.now.high, n);
        for (side, x) in self.sides.iter_mut().zip([l, r]) {
            for (i, x) in x.iter_mut().enumerate() {
                let y = side.dc.high(*x, self.coefs.dc);
                *x = side.low.low(y, self.coefs.split.0) * low.at(i)
                    + side.high.high(y, self.coefs.split.1) * high.at(i);
            }
        }
    }
}

impl Part for Dirt {
    fn play(&mut self, l: &mut [f32], r: &mut [f32], _: &[f32]) {
        self.process(l, r);
    }

    fn follow(&mut self, other: &Self) -> bool {
        if self.kind == other.kind {
            self.set(other.amount.target(), other.tone.target());
        }
        self.kind == other.kind
    }

    fn settle(&mut self) {
        self.amount.snap();
        self.tone.snap();
        self.set_up();
    }

    fn clear(&mut self) {
        self.before.clear();
        self.after.clear();
        self.quad = Quad::default();
        self.hit = [self.v.lean, 0.0].map(Edge::at);
        self.gate.clear();
        self.sides = Default::default();
        self.pushed = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::super::level;
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;
    // Measure every active mode against the same dry guitar.
    const ALL: [DirtKind; 7] = [
        DirtKind::Overdrive,
        DirtKind::Distortion,
        DirtKind::Fuzz,
        DirtKind::Boost,
        DirtKind::Transparent,
        DirtKind::Rodent,
        DirtKind::OctaveFuzz,
    ];

    fn play(kind: DirtKind, amount: f32, tone: f32, x: &[f32]) -> Vec<f32> {
        let mut dirt = Dirt::new(SR, kind, amount, tone).unwrap();
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        for (l, r) in l.chunks_mut(100).zip(r.chunks_mut(100)) {
            dirt.process(l, r);
        }
        assert_eq!(l, r);
        l
    }

    /// Everything above the fundamental against it, in dB.
    fn colour(kind: DirtKind, amount: f32, level: f32) -> f32 {
        let y = play(kind, amount, 0.5, &level::sine(220.0, level, 48_000));
        let y = &y[12_000..12_000 + 32_768];
        let power = |k: u32| 10f32.powf(lab::level_at(y, SR, 220.0 * k as f32) / 10.0);
        10.0 * ((2..30).map(power).sum::<f32>() / power(1)).log10()
    }

    #[test]
    fn rows_of_levels_are_up_to_date() {
        let mut old = Vec::new();
        for kind in ALL {
            let v = voicing(kind).unwrap();
            let needed = |amount: f32, tone: f32| {
                let mut dirt = Dirt::new(SR, kind, amount, tone).unwrap();
                let extra = between_steps(&v.level.0, amount) + between_steps(&v.level.1, tone);
                extra - level::played(|l, r| dirt.process(l, r))
            };
            let amounts: [f32; AMOUNTS] =
                std::array::from_fn(|i| needed(i as f32 / (AMOUNTS - 1) as f32, 0.5));
            let tones: [f32; TONES] = std::array::from_fn(|i| {
                let tone = i as f32 / (TONES - 1) as f32;
                let at = |amount: f32| needed(amount, tone) - needed(amount, 0.5);
                (at(0.2) + at(0.5) + at(0.8)) / 3.0
            });
            let off = |a: &[f32], b: &[f32]| a.iter().zip(b).any(|(a, b)| (a - b).abs() > 0.3);
            if off(&amounts, &v.level.0) || off(&tones, &v.level.1) {
                old.push(format!("{kind:?}: ({amounts:.1?}, {tones:.1?})"));
            }
        }
        assert!(old.is_empty(), "new rows for:\n{}", old.join("\n"));
    }

    #[test]
    fn every_setting_is_as_loud_as_no_pedal() {
        for kind in ALL {
            for amount in [0.0, 0.3, 0.7, 1.0] {
                for tone in [0.0, 0.5, 1.0] {
                    let mut dirt = Dirt::new(SR, kind, amount, tone).unwrap();
                    let change = level::played(|l, r| dirt.process(l, r));
                    assert!(
                        change.abs() < 1.5,
                        "{kind:?} at {amount}, {tone}: {change:+.1} dB"
                    );
                }
            }
        }
    }

    #[test]
    fn each_treats_the_hand_in_its_own_way() {
        use DirtKind::*;
        // Soft and hard picking, 16 dB apart.
        let (soft, hard) = (0.05, 0.32);
        let (clean, broken) = (colour(Overdrive, 0.5, soft), colour(Overdrive, 0.5, hard));
        assert!(
            clean < -28.0 && broken > -16.0,
            "{clean:.0} and {broken:.0} dB"
        );
        let (dist, fuzz) = (colour(Distortion, 0.6, soft), colour(Fuzz, 0.6, soft));
        assert!(
            dist > -16.0 && fuzz > -13.0,
            "always on: {dist:.0} {fuzz:.0} dB"
        );
        let range = |kind| {
            let level =
                |x| lab::rms(&play(kind, 0.6, 0.5, &level::sine(220.0, x, 24_000))[9_600..]);
            lab::db(level(hard) / level(soft))
        };
        let (over, dist, fuzz) = (range(Overdrive), range(Distortion), range(Fuzz));
        assert!(over > 5.0, "the overdrive keeps {over:.1} of 16 dB");
        assert!(dist < 2.5 && fuzz < 2.5, "{dist:.1} {fuzz:.1}");
        for kind in ALL {
            assert!(
                colour(kind, 1.0, 0.15) > colour(kind, 0.0, 0.15) + 5.0,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn a_high_fast_chord_stays_clean() {
        for kind in ALL {
            let mut dirt = Dirt::new(SR, kind, 1.0, 0.8).unwrap();
            let stray = level::stray(0.12, |l, r| dirt.process(l, r));
            assert!(stray < -52.0, "{kind:?}: {stray:.0} dB of foreign notes");
        }
    }

    /// Compare knob automation to steady settings so unintended zipper noise is audible to the test.
    #[test]
    fn turning_the_knobs_is_smooth_and_silence_is_silent() {
        for kind in ALL {
            // Move both knobs on a sustained note so the comparison includes every ramp.
            let mut dirt = Dirt::new(SR, kind, 0.2, 0.2).unwrap();
            let x = level::sine(110.0, 0.2, 96_000);
            let (mut l, mut r) = (x.clone(), x);
            for (i, (l, r)) in l.chunks_mut(96).zip(r.chunks_mut(96)).enumerate() {
                if i % 100 == 50 {
                    let to = 0.2 + 0.6 * ((i / 100) % 2) as f32;
                    dirt.set(to, to);
                }
                dirt.process(l, r);
            }
            // No more top than the brighter of the two settings has by itself.
            let still = [0.2, 0.8].map(|to| play(kind, to, to, &level::sine(110.0, 0.2, 24_000)));
            let most = still.iter().map(|x| level::fizz(x)).fold(-200.0, f32::max);
            let turning = level::fizz(&l);
            assert!(
                // Clean and blended paths can move between two inaudible FFT noise floors.
                turning < most + 1.5
                    || (matches!(kind, DirtKind::Boost | DirtKind::Transparent)
                        && turning < -120.0),
                "{kind:?}: {turning:.0} against {most:.0} dB"
            );
            // A little hiss before the first note is not turned into a roar.
            dirt.set(1.0, 1.0);
            let hiss: Vec<f32> = level::noise(48_000).iter().map(|x| x * 3e-5).collect();
            let (mut l, mut r) = (hiss.clone(), hiss);
            dirt.process(&mut l, &mut r);
            assert!(lab::db(lab::rms(&l[24_000..])) < -80.0);
            dirt.clear();
            let (mut l, mut r) = ([0.0; 256], [0.0; 256]);
            dirt.process(&mut l, &mut r);
            assert_eq!(lab::peak(&l), 0.0);
        }
    }
}
