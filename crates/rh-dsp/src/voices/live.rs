//! A real guitar at the audio input, instead of notes: gain, hum filter and noise gate.
//!
//! The filter does not cut holes at 50 or 60 hertz, because guitars play there too. It imitates the
//! hum instead, a dozen partials of either mains frequency, and takes the imitation away. It learns
//! in the pauses, where there is nothing but hum. The louder somebody plays, the less it learns, so
//! notes never wear a hole of their own. It also finds out how far the mains are off their nominal
//! frequency, so that the imitation stays in step while somebody plays.
//!
//! The gate closes softly, following a dying note down rather than chopping it off, and opens within a
//! millisecond.

use crate::{
    bank::Bank,
    fx::{
        parts::{ease, flush, gain_of, loudest, sane, OnePole},
        smooth::Smooth,
    },
    MAX_BLOCK,
};
use rh_model::{LiveParams, NoteId, Patch, PluckedParams, StringMaterial, VoiceParams};
use std::f32::consts::TAU;

pub struct Input {
    params: LiveParams,
    hum: Hum,
    gain: Smooth,
    gate: Gate,
    /// What is to be heard next.
    ready: [[f32; MAX_BLOCK]; 2],
    frames: usize,
    audible: bool,
}

impl Input {
    pub fn new(sample_rate: f32, params: &LiveParams) -> Self {
        let mut input = Self {
            params: *params,
            hum: Hum::new(sample_rate),
            gain: Smooth::new(sample_rate, 0.02, 1.0),
            gate: Gate::new(sample_rate),
            ready: [[0.0; MAX_BLOCK]; 2],
            frames: 0,
            audible: false,
        };
        input.set(params);
        input.gain.snap();
        input
    }

    pub fn params(&self) -> &LiveParams {
        &self.params
    }

    pub fn set(&mut self, params: &LiveParams) {
        self.params = *params;
        let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
        self.gain
            .set(gain_of(finite(params.gain_db, 0.0).clamp(-24.0, 36.0)));
        self.gate.amount = finite(params.gate, 0.0).clamp(0.0, 1.0);
    }

    /// Take in the next frames, to be fetched with [`add_to`](Self::add_to).
    pub fn hear(&mut self, l: &[f32], r: &[f32]) {
        let n = l.len().min(r.len()).min(MAX_BLOCK);
        self.frames = n;
        let [a, b] = &mut self.ready;
        let (a, b) = (&mut a[..n], &mut b[..n]);
        for ((to, from), (to2, from2)) in a.iter_mut().zip(l).zip(b.iter_mut().zip(r)) {
            (*to, *to2) = (sane(*from), sane(*from2));
        }
        self.hum.process(a, b);
        for (x, y) in a.iter_mut().zip(b.iter_mut()) {
            let gain = self.gain.tick();
            *x *= gain;
            *y *= gain;
        }
        self.gate.process(a, b);
        self.audible = loudest(a).max(loudest(b)) > 1e-6;
    }

    /// Something got through in the frames taken in last.
    pub fn audible(&self) -> bool {
        self.frames > 0 && self.audible
    }

    /// Mix the frames taken in last into `l` and `r`, once.
    pub fn add_to(&mut self, l: &mut [f32], r: &mut [f32], gain_l: f32, gain_r: f32) {
        let n = std::mem::take(&mut self.frames);
        for (to, (x, gain)) in [l, r]
            .into_iter()
            .zip(self.ready.iter().zip([gain_l, gain_r]))
        {
            for (to, x) in to.iter_mut().zip(&x[..n]) {
                *to += x * gain;
            }
        }
    }
}

/// Partials that are imitated: the first dozen of 50 hertz, then those of 60.
const PARTIALS: usize = 24;
const DOZEN: usize = PARTIALS / 2;

fn number(i: usize) -> f32 {
    (i % DOZEN + 1) as f32
}

struct Hum {
    /// Turning pointers, one per partial, and how far they turn per sample.
    cos: [f32; PARTIALS],
    sin: [f32; PARTIALS],
    turn: [[f32; 2]; PARTIALS],
    /// How much of each pointer makes up the hum, left and right.
    along: [[f32; PARTIALS]; 2],
    across: [[f32; PARTIALS]; 2],
    /// How far both fundamentals are off, as turns of a pointer per sample in radians.
    drift: [f32; 2],
    most_drift: f32,
    track: f32,
    /// Loudness now, and of the last pause.
    power: f32,
    floor: f32,
    follow: f32,
    creep: f32,
    learn: f32,
    forget: f32,
}

impl Hum {
    /// Frames between two looks at the loudness.
    const STEP: usize = 32;
    /// A pause is never louder than this (-40 dB): whoever plays on and on is not taken for one.
    const LOUDEST_PAUSE: f32 = 1e-4;

    fn new(sample_rate: f32) -> Self {
        let slow_rate = sample_rate / Self::STEP as f32;
        Self {
            cos: [1.0; PARTIALS],
            sin: [0.0; PARTIALS],
            turn: std::array::from_fn(|i| {
                let base = if i < DOZEN { 50.0 } else { 60.0 };
                let (sin, cos) = (TAU * base * number(i) / sample_rate).sin_cos();
                [cos, sin]
            }),
            along: [[0.0; PARTIALS]; 2],
            across: [[0.0; PARTIALS]; 2],
            drift: [0.0; 2],
            most_drift: TAU * 0.3 / sample_rate,
            track: ease(slow_rate, 0.3),
            power: 0.0,
            floor: Self::LOUDEST_PAUSE,
            follow: ease(slow_rate, 0.03),
            // 1.5 dB per second.
            creep: 10f32.powf(0.15 / slow_rate),
            // It learns within a fifth of a second and then hears no further than a hertz around.
            learn: 1.5 * TAU / sample_rate,
            // Mains frequency wanders, so what was learned is out of date after a while.
            forget: ease(slow_rate, 5.0),
        }
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (l, r) in l.chunks_mut(Self::STEP).zip(r.chunks_mut(Self::STEP)) {
            let power: f32 = l.iter().zip(r.iter()).map(|(a, b)| a * a + b * b).sum();
            let power = 0.5 * power / l.len() as f32;
            self.power = flush(self.power + (power - self.power) * self.follow);
            self.floor = (self.floor * self.creep)
                .min(self.power.max(1e-12))
                .min(Self::LOUDEST_PAUSE);
            // So few frames see only a part of the wave, which can be several times the average.
            let loud = self.power.max(power / 6.0).max(1e-12);
            let calm = (3.0 * self.floor / loud).min(1.0);
            let learn = self.learn * calm * calm;
            let before = (calm == 1.0).then_some((self.along[0], self.across[0]));
            for (a, b) in l.iter_mut().zip(r.iter_mut()) {
                self.tick([a, b], learn);
            }
            if let Some(before) = before {
                self.keep_step(&before, l.len());
            }
            let keep = 1.0 - self.forget * (1.0 - calm);
            for x in self.along.iter_mut().chain(&mut self.across).flatten() {
                *x = flush(*x * keep);
            }
        }
        // Rounding would slowly change the length of the pointers.
        for (c, s) in self.cos.iter_mut().zip(&mut self.sin) {
            let fix = 1.5 - 0.5 * (*c * *c + *s * *s);
            (*c, *s) = (*c * fix, *s * fix);
        }
    }

    /// If the imitation has to turn on and on to stay with the hum, the pointers are too slow or too
    /// fast. Judged by all partials of a fundamental together.
    fn keep_step(&mut self, (along, across): &([f32; PARTIALS], [f32; PARTIALS]), frames: usize) {
        for (set, drift) in self.drift.iter_mut().enumerate() {
            let (mut turned, mut weight) = (0.0f32, 1e-12f32);
            for i in set * DOZEN..(set + 1) * DOZEN {
                let k = number(i);
                turned += k * (across[i] * self.along[0][i] - along[i] * self.across[0][i]);
                weight += k * k * (along[i] * along[i] + across[i] * across[i]);
            }
            let wanted = *drift + turned / weight / frames as f32 * self.track;
            let wanted = wanted.clamp(-self.most_drift, self.most_drift);
            let more = wanted - *drift;
            *drift = wanted;
            let turns = self.turn[set * DOZEN..].iter_mut().take(DOZEN);
            for (i, [c, s]) in turns.enumerate() {
                let angle = more * number(i);
                (*c, *s) = (*c - *s * angle, *s + *c * angle);
            }
        }
        for [c, s] in &mut self.turn {
            let fix = 1.5 - 0.5 * (*c * *c + *s * *s);
            (*c, *s) = (*c * fix, *s * fix);
        }
    }

    #[inline]
    fn tick(&mut self, x: [&mut f32; 2], learn: f32) {
        for i in 0..PARTIALS {
            let ([c, s], [tc, ts]) = ([self.cos[i], self.sin[i]], self.turn[i]);
            self.cos[i] = c * tc - s * ts;
            self.sin[i] = c * ts + s * tc;
        }
        for (x, (along, across)) in x
            .into_iter()
            .zip(self.along.iter_mut().zip(&mut self.across))
        {
            let mut sums = [0.0f32; 4];
            for i in 0..PARTIALS {
                sums[i % 4] += along[i] * self.cos[i] + across[i] * self.sin[i];
            }
            *x -= sums[0] + sums[1] + sums[2] + sums[3];
            let step = *x * learn;
            for i in 0..PARTIALS {
                along[i] += step * self.cos[i];
                across[i] += step * self.sin[i];
            }
        }
    }
}

struct Gate {
    /// 0 lets everything through ..= 1 only loud notes.
    amount: f32,
    level: f32,
    fall: f32,
    /// The bass does not count: a hand on the strings rumbles.
    low: OnePole,
    low_coef: f32,
    open: bool,
    gain: f32,
    rise: f32,
    close: f32,
}

impl Gate {
    fn new(sample_rate: f32) -> Self {
        Self {
            amount: 0.0,
            level: 0.0,
            fall: ease(sample_rate, 0.022),
            low: OnePole::default(),
            low_coef: OnePole::coef(sample_rate, 70.0),
            open: false,
            gain: 1.0,
            rise: ease(sample_rate, 0.000_5),
            close: ease(sample_rate, 0.045),
        }
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.amount == 0.0 && self.gain > 0.999 {
            self.gain = 1.0;
            return;
        }
        // From -72 to -28 dB.
        let threshold = gain_of(-72.0 + 44.0 * self.amount);
        for (a, b) in l.iter_mut().zip(r) {
            let x = self.low.high(0.5 * (*a + *b), self.low_coef).abs();
            self.level = if x > self.level {
                x
            } else {
                flush(self.level + (x - self.level) * self.fall)
            };
            // An open gate stays open for sound that would not have opened it.
            let over = self.level / threshold * if self.open { 1.8 } else { 1.0 };
            self.open = over >= 1.0;
            // Below the threshold every decibel counts three times.
            let wanted = if self.open || self.amount == 0.0 {
                1.0
            } else {
                over * over
            };
            let k = if wanted > self.gain {
                self.rise
            } else {
                self.close
            };
            self.gain = flush(self.gain + (wanted - self.gain) * k);
            *a *= self.gain;
            *b *= self.gain;
        }
    }
}

/// `patch` with a modelled electric guitar wherever the real one is plugged in, for listening to its
/// pedals where there is no audio input. Such a sound answers to notes.
pub fn with_stand_in(patch: &Patch) -> Patch {
    let mut patch = patch.clone();
    for layer in &mut patch.layers {
        if let VoiceParams::Live(_) = layer.voice {
            layer.voice = VoiceParams::Plucked(PluckedParams {
                material: StringMaterial::Steel,
                pick_position: 0.2,
                body: 0.0,
                decay_secs: 7.0,
                attack: 0.6,
                ..PluckedParams::default()
            });
        }
    }
    patch
}

/// Such a track has no notes: this is the instrument in its place. The sound comes from [`Input`].
pub struct Nothing;

impl Bank for Nothing {
    fn note_on(&mut self, _: NoteId, _: f32, _: f32) {}
    fn note_off(&mut self, _: NoteId) {}
    fn bend(&mut self, _: NoteId, _: f32) {}
    fn expression(&mut self, _: NoteId, _: f32) {}
    fn pedal(&mut self, _: bool) {}
    fn set_macros(&mut self, _: f32, _: f32) {}
    fn release_all(&mut self) {}
    fn kill(&mut self) {}
    fn render_add(&mut self, _: &mut [f32], _: &mut [f32], _: f32, _: f32) {}
    fn active_voices(&self) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    fn hear(input: &mut Input, x: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        for x in x.chunks(128) {
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            input.hear(x, x);
            input.add_to(&mut l, &mut r, 1.0, 1.0);
            assert_eq!(l, r);
            out.extend(&l[..x.len()]);
        }
        out
    }

    /// Mains hum with a buzz, slightly off its nominal frequency, at about -42 dB.
    fn hum(hz: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                let t = i as f64 / SR as f64 * hz as f64 * std::f64::consts::TAU;
                [
                    (1.0, 0.006),
                    (2.0, 0.004),
                    (3.0, 0.007),
                    (5.0, 0.003),
                    (7.0, 0.002),
                ]
                .iter()
                .map(|(k, level)| level * (t * k + k).sin() as f32)
                .sum()
            })
            .collect()
    }

    /// Plucks of a low E, an A and a D, 1.2 s each, with a pause of 0.8 s after each.
    fn guitar() -> Vec<f32> {
        [82.41f32, 110.0, 146.83]
            .iter()
            .flat_map(|hz| {
                (0..96_000).map(move |i| {
                    let t = i as f32 / SR;
                    let end = ((1.2 - t) / 0.02).clamp(0.0, 1.0);
                    let tone: f32 = (1..12)
                        .map(|k| (t * hz * k as f32 * TAU).sin() / k as f32 * (-t * k as f32).exp())
                        .sum();
                    0.25 * tone * end * (t / 0.002).min(1.0)
                })
            })
            .collect()
    }

    fn params(gain_db: f32, gate: f32) -> LiveParams {
        LiveParams { gain_db, gate }
    }

    #[test]
    fn hum_goes_and_the_guitar_stays() {
        let dry = guitar();
        for hz in [49.97, 60.03] {
            let mixed: Vec<f32> = dry
                .iter()
                .zip(hum(hz, dry.len()))
                .map(|(a, b)| a + b)
                .collect();
            let y = hear(&mut Input::new(SR, &params(0.0, 0.0)), &mixed);
            // The end of the last two pauses.
            for at in [180_000, 276_000] {
                let left = lab::db(lab::rms(&y[at..at + 9_600]) / lab::rms(&mixed[at..at + 9_600]));
                assert!(left < -20.0, "{hz} Hz at {at}: {left:.0} dB left");
            }
        }
        // Without hum the filter has nothing to do and leaves the notes alone, even those that are
        // close to its own pitches.
        let y = hear(&mut Input::new(SR, &params(0.0, 0.0)), &dry);
        let gap: Vec<f32> = y.iter().zip(&dry).map(|(a, b)| a - b).collect();
        let gap = lab::db(lab::rms(&gap) / lab::rms(&dry));
        assert!(gap < -50.0, "changed by {gap:.0} dB");
    }

    #[test]
    fn a_held_low_note_wears_no_hole() {
        // B1 is 61.7 Hz and G2 98 Hz: near the mains, and held for ten seconds without a pause.
        for hz in [61.74, 98.0, 100.4] {
            let x: Vec<f32> = (0..480_000)
                .map(|i| 0.1 * (i as f64 * hz / SR as f64 * std::f64::consts::TAU).sin() as f32)
                .collect();
            let y = hear(&mut Input::new(SR, &params(0.0, 0.0)), &x);
            let change = lab::db(lab::rms(&y[384_000..]) / lab::rms(&x[384_000..]));
            assert!(change.abs() < 0.5, "{hz} Hz: {change:.2} dB");
        }
    }

    #[test]
    fn the_gate_closes_in_pauses_and_not_on_notes() {
        let dry = guitar();
        let hiss = crate::fx::level::noise(dry.len());
        let mixed: Vec<f32> = dry.iter().zip(&hiss).map(|(a, b)| a + 3e-4 * b).collect();
        let level = |x: &[f32], at: usize| lab::db(lab::rms(&x[at..at + 4_800]));
        let y = hear(&mut Input::new(SR, &params(0.0, 0.4)), &mixed);
        for start in [0, 96_000, 192_000] {
            // The attack, the body and the fading end of each note, and the pause behind it.
            for at in [0, 12_000, 48_000] {
                let change = level(&y, start + at) - level(&mixed, start + at);
                assert!(change.abs() < 0.3, "at {at}: {change:.2} dB");
            }
            assert!(level(&y, start + 84_000) < level(&mixed, start + 84_000) - 25.0);
        }
        // Wide open it changes nothing, tight it lets only loud notes through.
        let mut open = Input::new(SR, &params(0.0, 0.0));
        assert!(level(&hear(&mut open, &mixed), 84_000) > -76.0);
        let soft: Vec<f32> = dry.iter().map(|x| 0.03 * x).collect();
        let y = hear(&mut Input::new(SR, &params(0.0, 1.0)), &soft);
        assert!(level(&y, 4_800) < level(&soft, 4_800) - 12.0);
    }

    #[test]
    fn gain_works_and_damage_does_no_harm() {
        let dry = guitar();
        let y = hear(&mut Input::new(SR, &params(12.0, 0.0)), &dry);
        assert!((lab::db(lab::rms(&y) / lab::rms(&dry)) - 12.0).abs() < 0.1);
        let mut input = Input::new(SR, &params(f32::NAN, f32::NAN));
        hear(&mut input, &[f32::NAN, f32::INFINITY, -1e30, 0.5]);
        assert!(input.frames == 0 && !input.audible());
        let y = hear(&mut input, &dry);
        assert!(lab::finite(&y) && lab::rms(&y) > 0.01);
    }
}
