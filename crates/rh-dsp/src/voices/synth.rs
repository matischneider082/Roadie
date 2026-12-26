//! Synthesiser for basses, leads, pads, strings and digital keys.
//!
//! ```text
//! unison oscillators + sub + noise -> low-pass -> overload -> resonant low-pass --+--> amp envelope
//!          ^ pitch drop                   ^ envelope, key, Tone macro ^           |
//! glass: frequency modulation ------------------> gentle low-pass ----------------+
//! ```
//!
//! The parts are in `synth/`. The controls are looked at every half millisecond, on a clock that
//! starts with the note, and everything moves in straight lines in between. So a note sounds the same
//! whatever the size of the blocks it is rendered in.
//!
//! [`Svf`], [`Rng`] and the small helpers are shared with the plucked and drum voices.

mod env;
mod filter;
mod glass;
mod osc;

use crate::bank::{key_hz, VoiceCore, VoiceMods};
use env::{Adsr, Times, Touch};
use filter::Filter;
use glass::Glass;
use osc::{sway, Blend, Stack, Wander, Waves};
use rh_model::SynthParams;
use std::f32::consts::{PI, TAU};

/// Looks at the controls per second, nearly.
const LOOKS: f32 = 2_000.0;
/// Most frames between two looks, reached at high sample rates.
const MAX_STEP: usize = 32;
/// Knobs below this are off.
const QUIET: f32 = 0.001;

pub struct SynthVoice {
    sr: f32,
    waves: &'static Waves,
    /// Frames from one look at the controls to the next, and how many of them are still to come.
    step: usize,
    left: usize,
    /// Looks since the note began.
    looks: u32,
    stack: Stack,
    glass: Glass,
    /// For the noise, once the note has begun.
    rng: Rng,
    noise_low: [f32; 2],
    noise: f32,
    filter: Filter,
    amp_env: Adsr,
    filter_env: Adsr,
    touch: Touch,
    /// The Sustain macro that `amp_times` and `filter_times` were worked out for.
    sustain: f32,
    amp_times: Times,
    filter_times: Times,
    key: f32,
    vel: f32,
    vibrato_hz: f32,
    /// No two filters are alike: this one is so many octaves off, and never quite still.
    filter_off: f32,
    filter_wander: Wander,
}

/// Where the pitch stands at one moment of a note.
struct Pitch {
    /// Cycles per frame.
    step: f32,
    /// Octaves of that which are left of the drop.
    drop: f32,
    /// Depth of the vibrato in semitones, and where it is in turns.
    vibrato: (f32, f32),
}

impl VoiceCore for SynthVoice {
    type Params = SynthParams;

    fn new(sr: f32) -> Self {
        Self {
            sr,
            waves: Waves::shared(),
            step: ((sr / LOOKS).round() as usize).clamp(8, MAX_STEP),
            left: 0,
            looks: 0,
            stack: Stack::default(),
            glass: Glass::default(),
            rng: Rng::new(1),
            noise_low: [0.0; 2],
            noise: 0.0,
            filter: Filter::default(),
            amp_env: Adsr::default(),
            filter_env: Adsr::default(),
            touch: Touch::default(),
            sustain: f32::NAN,
            amp_times: Times::default(),
            filter_times: Times::default(),
            key: 60.0,
            vel: 0.0,
            vibrato_hz: 5.0,
            filter_off: 0.0,
            filter_wander: Wander::default(),
        }
    }

    fn start(&mut self, p: &SynthParams, key: f32, vel: f32, seed: u32) {
        let mut rng = Rng::new(seed);
        self.key = or(key, 60.0);
        self.vel = unit(vel);
        self.left = 0;
        self.looks = 0;

        let spread = unit(p.spread);
        self.stack = Stack::new(spread, self.key, &Blend::of_shape(p.shape), &mut rng);
        self.glass = Glass::new(p, self.key, self.vel, &mut rng, self.sr);

        // A firm hand is quicker, and what rings by itself rings shorter the higher it is.
        let alone = 1.0 - unit(p.sustain);
        self.touch = Touch {
            attack: 1.24 - 0.4 * self.vel,
            decay: (-alone * (self.key - 60.0) / 36.0).exp2().clamp(0.5, 1.8),
        };
        self.amp_env = Adsr::default();
        self.filter_env = Adsr::default();
        self.sustain = f32::NAN;

        self.filter = Filter::default();
        self.filter_off = 0.05 * rng.bipolar();
        self.filter_wander = Wander::new(&mut rng, 0.35);
        self.vibrato_hz = 5.1 + 0.3 * rng.bipolar();
        self.noise = 0.0;
        self.noise_low = [0.0; 2];
        self.rng = rng;
    }

    fn release(&mut self, _p: &SynthParams, _m: &VoiceMods) {
        self.amp_env.release();
        self.filter_env.release();
    }

    fn render(&mut self, p: &SynthParams, m: &VoiceMods, l: &mut [f32], r: &mut [f32]) -> bool {
        let frames = l.len().min(r.len());
        if frames == 0 {
            return true;
        }
        if m.sustain != self.sustain {
            self.sustain = m.sustain;
            let looks = self.sr / self.step as f32;
            self.amp_times = Times::new(p, self.touch, m.sustain, self.sr);
            self.filter_times = Times::new(p, self.touch, m.sustain, looks);
        }
        let mut at = 0;
        while at < frames {
            if self.left == 0 {
                self.look(p, m, at as f32 / frames as f32);
                self.left = self.step;
            }
            let end = (at + self.left).min(frames);
            self.play(p, &mut l[at..end], &mut r[at..end]);
            self.left -= end - at;
            at = end;
        }
        if !(l[frames - 1].is_finite() && r[frames - 1].is_finite()) {
            l.fill(0.0);
            r.fill(0.0);
            return false;
        }
        !self.amp_env.finished()
    }
}

impl SynthVoice {
    /// Sample the controls together so pitch and filter targets follow the same moment in the block.
    fn look(&mut self, p: &SynthParams, m: &VoiceMods, along: f32) {
        let secs = self.step as f32 / self.sr;
        let age = self.looks as f32 * secs;
        self.key = or(m.key + (m.key_end - m.key) * along, self.key);
        // Use the same pressure for the initial cutoff and the first filter ramp.
        let expr = m.expr_at(along);
        if self.looks == 0 {
            // Nothing to move on from.
            let pitch = self.pitch(p, 0.0);
            self.stack.jump(pitch.step, pitch.vibrato);
            self.glass.jump(pitch.step);
            self.filter.jump(self.cutoff(p, m, &pitch, 0.0, expr));
        }
        self.looks = self.looks.saturating_add(1);

        let pitch = self.pitch(p, age + secs);
        self.stack.aim(pitch.step, pitch.vibrato, secs, self.step);
        let sustain = unit(p.sustain) * unit(p.sustain);
        let env = self.filter_env.tick(&self.filter_times, sustain);
        let restless = 1.0 + 0.02 * self.filter_wander.step(secs);
        // Keep the filter and glass partials on the same expressive cutoff.
        let cutoff = self.cutoff(p, m, &pitch, 6.0 * unit(p.env_amount) * env, expr) * restless;
        self.filter
            .aim(cutoff, unit(p.resonance), self.sr, self.step);
        if unit(p.glass) > QUIET {
            let depth = env * env * (1.8 * (unit(m.tone) - 0.5)).exp2();
            self.glass.aim(pitch.step, depth, cutoff, secs, self.step);
        }
        let noise = unit(p.noise);
        if noise > QUIET {
            // Breath is strongest when a note is attacked.
            self.noise = 0.55 * noise * noise.sqrt() * (1.0 + 0.7 * (-age / 0.04).exp());
        }
    }

    /// The pitch `age` seconds into the note.
    fn pitch(&self, p: &SynthParams, age: f32) -> Pitch {
        let onset = ((age - 0.3) / 0.7).clamp(0.0, 1.0);
        let drop = drop_at(p, age);
        Pitch {
            step: key_hz(self.key + drop) / self.sr,
            drop: drop / 12.0,
            vibrato: (
                0.4 * unit(p.vibrato) * onset * onset * (3.0 - 2.0 * onset),
                self.vibrato_hz * age,
            ),
        }
    }

    /// Combine envelope and expression in octaves so they scale the cutoff at every pitch.
    fn cutoff(&self, p: &SynthParams, m: &VoiceMods, pitch: &Pitch, sweep: f32, expr: f32) -> f32 {
        // Let light pressure close the filter while full pressure keeps the patch's original tone.
        const EXPRESSION_OCTAVES: f32 = 2.5;
        // Sum the pitch and control offsets before limiting the filter to its safe range.
        let octaves = (16000.0f32 / 60.0).log2() * unit(p.cutoff)
            + 5.0 * (unit(m.tone) - 0.5)
            + 0.5 * (self.key - 60.0) / 12.0
            + 0.9 * (self.vel - 0.6)
            + sweep * (0.35 + 0.65 * self.vel)
            // The thump of a dropping pitch must not get lost in the filter on its way down.
            + pitch.drop
            // Voices open and close with their vibrato.
            + 0.4 * pitch.vibrato.0 * sway(pitch.vibrato.1)
            + self.filter_off
            + EXPRESSION_OCTAVES * (expr - 1.0);
        (60.0 * octaves.exp2()).clamp(25.0, 0.44 * self.sr) / self.sr
    }

    /// Render frames that lie between two looks.
    fn play(&mut self, p: &SynthParams, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let (mut phases, mut mid, mut side) = ([0; MAX_STEP], [0.0; MAX_STEP], [0.0; MAX_STEP]);
        let (phases, mid, side) = (&mut phases[..n], &mut mid[..n], &mut side[..n]);
        let per_frame = 1.0 / self.step as f32;
        let mix = ((self.step - self.left) as f32 * per_frame, per_frame);
        self.stack.play(self.waves, mix, phases, mid, side);
        if unit(p.sub) > QUIET {
            self.stack
                .play_sub(self.waves, 0.9 * unit(p.sub), phases, mid);
        }
        for (((l, r), mid), side) in l.iter_mut().zip(&mut *r).zip(mid).zip(side) {
            (*l, *r) = (*mid + *side, *mid - *side);
        }
        if unit(p.noise) > QUIET {
            self.add_noise(l, r);
        }
        self.filter.run(l, r);
        if unit(p.glass) > QUIET {
            self.glass.play_add(self.waves, phases, l, r);
        }

        let sustain = unit(p.sustain);
        let gain = 0.17 * (0.12 + 0.88 * self.vel);
        for (l, r) in l.iter_mut().zip(r) {
            let g = gain * self.amp_env.tick(&self.amp_times, sustain);
            (*l, *r) = (soft_limit(*l * g), soft_limit(*r * g));
        }
    }

    fn add_noise(&mut self, l: &mut [f32], r: &mut [f32]) {
        // Keep noise above the note, so it reads as breath, not wind.
        let floor = (1.5 * key_hz(self.key)).clamp(350.0, 2500.0);
        let ease = 1.0 - (-TAU * floor / self.sr).exp();
        for (l, r) in l.iter_mut().zip(r) {
            for (x, low) in [l, r].into_iter().zip(&mut self.noise_low) {
                let white = self.rng.bipolar();
                *low += (white - *low) * ease;
                *x += (white - *low) * self.noise;
            }
        }
    }
}

/// How far above the note the pitch still is after `secs`, in semitones. It falls fast, lands softly
/// and is exactly on the note from then on.
fn drop_at(p: &SynthParams, secs: f32) -> f32 {
    let still = 1.0 - secs * 1000.0 / or(p.drop_ms, 60.0).clamp(5.0, 400.0);
    if p.drop > 0.0 && still > 0.0 {
        24.0 * unit(p.drop) * still * still * (2.5 * (still - 1.0)).exp()
    } else {
        0.0
    }
}

// ---------------------------------------------------------------- shared helpers

/// Trapezoidal state-variable filter (zero-delay feedback): stable while its cutoff moves.
#[derive(Clone, Copy, Default)]
pub(crate) struct Svf {
    s1: f32,
    s2: f32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct SvfCoef {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

pub(crate) struct SvfOut {
    pub low: f32,
    /// Unity gain at the centre frequency.
    pub band: f32,
    pub high: f32,
}

impl SvfCoef {
    pub fn new(hz: f32, q: f32, sr: f32) -> Self {
        Self::from_g(
            (PI * hz.clamp(5.0, 0.45 * sr) / sr).tan(),
            1.0 / q.max(0.05),
        )
    }

    /// `g` is `tan(pi * hz / sr)`, `k` is `1 / Q`.
    #[inline]
    pub fn from_g(g: f32, k: f32) -> Self {
        Self::with_a1(g, k, 1.0 / (1.0 + g * (g + k)))
    }

    /// The same for whoever has worked out `1 / (1 + g * (g + k))` already.
    #[inline]
    fn with_a1(g: f32, k: f32, a1: f32) -> Self {
        let a2 = g * a1;
        Self {
            k,
            a1,
            a2,
            a3: g * a2,
        }
    }
}

impl Svf {
    #[inline]
    pub fn tick(&mut self, c: &SvfCoef, x: f32) -> SvfOut {
        let v3 = x - self.s2;
        let v1 = c.a1 * self.s1 + c.a2 * v3;
        let v2 = self.s2 + c.a2 * self.s1 + c.a3 * v3;
        self.s1 = flush(2.0 * v1 - self.s1);
        self.s2 = flush(2.0 * v2 - self.s2);
        SvfOut {
            low: v2,
            band: c.k * v1,
            high: x - c.k * v1 - v2,
        }
    }
}

/// Small fast noise source (xorshift).
#[derive(Clone, Copy)]
pub(crate) struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        // Neighbouring seeds would otherwise begin alike.
        let mut rng = Self(seed.wrapping_mul(0x9E37_79B1) | 1);
        rng.next();
        rng.next();
        rng
    }
    #[inline]
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    /// -1..1
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        self.next() as i32 as f32 / 2147483648.0
    }
    /// 0..1
    #[inline]
    pub fn unipolar(&mut self) -> f32 {
        0.5 + 0.5 * self.bipolar()
    }
}

/// Clamp to 0..=1, treating a broken number as 0.
#[inline]
pub(crate) fn unit(x: f32) -> f32 {
    or(x, 0.0).clamp(0.0, 1.0)
}

/// `x`, or `fallback` when `x` is not a finite number.
#[inline]
pub(crate) fn or(x: f32, fallback: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        fallback
    }
}

/// Zero out values so small that they would slow the CPU down (denormals).
#[inline]
pub(crate) fn flush(x: f32) -> f32 {
    if x.abs() < 1e-18 {
        0.0
    } else {
        x
    }
}

/// Transparent below about 0.6, then bends smoothly to a ceiling of 1.
#[inline]
pub(crate) fn soft_limit(x: f32) -> f32 {
    // t - t^5 / 5 is flat where it stops, at t = 1.
    let t = (x * 0.8).clamp(-1.0, 1.0);
    let t2 = t * t;
    1.25 * t * (1.0 - 0.2 * t2 * t2)
}
