//! Acoustic piano, from open grand to felted upright, built by adding up string partials.
//!
//! Each note is a set of decaying sine oscillators:
//!
//! * **Partials** sit slightly sharp of whole multiples, because real strings are stiff.
//! * Every partial is played by two or three **strings**. One is loud and dies quickly, the others
//!   are quiet, slightly detuned and ring on. Together they give the two-stage decay and the slow
//!   beating that make a piano sound alive.
//! * The **hammer** sets how the partials are balanced: a hard, fast hammer excites high ones, felt
//!   does not. Partials with a node at the striking point are weak.
//! * The **soundboard** is not even. It favours some pitches and swallows others by a few decibels,
//!   the same for every key, which is what makes neighbouring notes sound like one instrument.
//! * The short ends of the treble strings behind the bridge ring along, faint and out of tune.
//!
//! What the notes share is in [`Soundboard`]: the knock of hammers and keys on the wood, and all the
//! other strings, which answer when the pedal lifts their dampers.
//!
//! Oscillators are complex numbers turned by a fixed angle per sample. The decay is part of that
//! turn, so its length is always below one and rounding errors can never build up.
//!
//! The small helpers at the top are shared by the three keyboard voices.

use crate::bank::{key_hz, Body, VoiceCore, VoiceMods};
use crate::body::{quirk, Blow, Halo, Mode, Modes, Tuned};
use rh_model::GrandParams;
use std::f32::consts::{FRAC_PI_4, PI, SQRT_2, TAU};

// ---------------------------------------------------------------------------------------------
// Shared by the keyboard voices
// ---------------------------------------------------------------------------------------------

/// Oscillators are advanced four at a time, which compilers turn into SIMD on every target.
pub(super) const LANES: usize = 4;
pub(super) type Quad = [f32; LANES];

/// A signal quieter than this (-100 dBFS) counts as silence.
pub(super) const SILENCE: f32 = 1e-5;

/// `(cos, sin)` of a few angles between 0 and pi, good to about 1e-7. Much cheaper than the library
/// functions, which matters because a bend recomputes every oscillator many times a second.
#[inline]
pub(super) fn rotation<const N: usize>(angle: &[f32; N]) -> ([f32; N], [f32; N]) {
    let (mut cos, mut sin) = ([0.0; N], [0.0; N]);
    for i in 0..N {
        // Taylor series of the half angle, then the double-angle formulas.
        let h = 0.5 * angle[i];
        let q = h * h;
        let s = h
            * (1.0
                - q / 6.0
                    * (1.0 - q / 20.0 * (1.0 - q / 42.0 * (1.0 - q / 72.0 * (1.0 - q / 110.0)))));
        let c = 1.0
            - q / 2.0
                * (1.0
                    - q / 12.0
                        * (1.0
                            - q / 30.0 * (1.0 - q / 56.0 * (1.0 - q / 90.0 * (1.0 - q / 132.0)))));
        cos[i] = 1.0 - 2.0 * s * s;
        sin[i] = 2.0 * s * c;
    }
    (cos, sin)
}

/// White noise in -1..1, repeatable for a given seed.
#[derive(Clone, Copy)]
pub(super) struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed | 1)
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 * (1.0 / 2_147_483_648.0)
    }
}

/// A gentle two-pole low-pass that stays stable while its cutoff moves.
#[derive(Clone, Copy, Default)]
pub(super) struct LowPass {
    a1: f32,
    a2: f32,
    a3: f32,
    s1: f32,
    s2: f32,
}

impl LowPass {
    /// Just below the point where a bump would appear at the cutoff.
    const DAMPING: f32 = 1.55;

    /// Call once per block.
    pub fn set(&mut self, cutoff: f32, sr: f32) {
        let g = (PI * (cutoff / sr).clamp(0.0005, 0.45)).tan();
        self.a1 = 1.0 / (1.0 + g * (g + Self::DAMPING));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
        (self.s1, self.s2) = (flush(self.s1), flush(self.s2));
    }
    pub fn clear(&mut self) {
        (self.s1, self.s2) = (0.0, 0.0);
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let v3 = x - self.s2;
        let v1 = self.a1 * self.s1 + self.a2 * v3;
        let v2 = self.s2 + self.a2 * self.s1 + self.a3 * v3;
        self.s1 = 2.0 * v1 - self.s1;
        self.s2 = 2.0 * v2 - self.s2;
        v2
    }
}

/// A short puff of filtered noise with rounded edges: hammer felt, dampers, key clicks.
#[derive(Clone, Copy)]
pub(super) struct Puff {
    noise: Noise,
    level: f32,
    rise: f32,
    fall: f32,
    smooth: f32,
    low: f32,
    lower: f32,
    env: f32,
}

impl Puff {
    pub fn new() -> Self {
        Self {
            noise: Noise::new(1),
            level: 0.0,
            rise: 0.0,
            fall: 0.0,
            smooth: 0.0,
            low: 0.0,
            lower: 0.0,
            env: 0.0,
        }
    }
    /// `secs` is the time constant of the fade. `cutoff` sets how dull it is.
    pub fn fire(&mut self, sr: f32, seed: u32, level: f32, cutoff: f32, secs: f32) {
        self.noise = Noise::new(seed);
        self.level = level;
        self.rise = 1.0 - (-1.0 / (0.0012 * sr)).exp();
        self.fall = (-1.0 / (secs.max(0.001) * sr)).exp();
        self.smooth = 1.0 - (-TAU * cutoff.clamp(20.0, 0.4 * sr) / sr).exp();
    }
    pub fn clear(&mut self) {
        (self.level, self.env, self.low, self.lower) = (0.0, 0.0, 0.0, 0.0);
    }
    #[inline]
    pub fn is_silent(&self) -> bool {
        self.level < SILENCE && self.env < SILENCE
    }
    /// Call once per block: drops leftovers before they become slow denormal numbers.
    pub fn settle(&mut self) {
        if self.is_silent() {
            self.clear();
        }
    }
    #[inline]
    pub fn tick(&mut self) -> f32 {
        self.level *= self.fall;
        self.env += (self.level - self.env) * self.rise;
        self.low += (self.noise.next() - self.low) * self.smooth;
        self.lower += (self.low - self.lower) * self.smooth;
        self.lower * self.env
    }
}

/// `x` limited to `lo..=hi`, with `lo` standing in for anything that is not a number.
#[inline]
pub(super) fn sane(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        lo
    }
}

/// Zero for anything far too small to hear. Without this, fading values end up as denormal numbers,
/// which some processors handle very slowly.
#[inline]
pub(super) fn flush(x: f32) -> f32 {
    if x.abs() < 1e-12 {
        0.0
    } else {
        x
    }
}

/// Fundamental frequency at the start and end of a block. Within the 2 or 3 ms of a block a straight
/// line in hertz is as good as one in semitones, and needs far fewer logarithms.
#[inline]
pub(super) fn pitch_range(m: &VoiceMods) -> (f32, f32) {
    let from = key_hz(sane(m.key, 0.0, 175.0));
    (
        from,
        if m.key == m.key_end {
            from
        } else {
            key_hz(sane(m.key_end, 0.0, 175.0))
        },
    )
}

/// Rises from 0 to 1 with no corner at either end.
#[inline]
pub(super) fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How much longer or shorter than normal a note rings at this Sustain setting; 1 at 0.5.
#[inline]
pub(super) fn ring_scale(sustain: f32) -> f32 {
    ((sustain - 0.5) * 3.0).exp2()
}

// ---------------------------------------------------------------------------------------------
// The piano
// ---------------------------------------------------------------------------------------------

const CHUNK: usize = 32;
const QUADS: usize = 20;
const MAX_PARTIALS: usize = 40;
/// Highest partial for which the second and the third string of a note are worth computing.
const SHARED_PARTIALS: [f32; 3] = [f32::MAX, 24.0, 12.0];
/// Partials above this are left out: inaudible at best, aliasing at worst.
const TOP_HZ: f32 = 14_000.0;
/// Partials that would start below this (about -90 dBFS) are not worth computing.
const AUDIBLE: f32 = 3e-5;
/// Peak of the loudest single note.
const LEVEL: f32 = 0.25;
/// Natural logarithm of 1000: turns "seconds to fall 60 dB" into a decay rate.
const LN_60_DB: f32 = 6.908;

/// Description of one oscillator before it is packed into a [`Strings`] quad.
#[derive(Clone, Copy, Default)]
struct Osc {
    /// Frequency is `ratio * fundamental + hz`, so knocks can ignore the key.
    ratio: f32,
    hz: f32,
    amp: f32,
    /// Where in its cycle it starts, in radians.
    phase: f32,
    /// Decay per second that follows the Sustain macro, and decay that does not.
    rate: f32,
    fixed_rate: f32,
    /// Extra decay per second once the damper is down.
    damp: f32,
    pan: f32,
    /// Phase difference between left and right, in radians: the width of a stereo recording.
    spread: f32,
}

/// Four oscillators, stored side by side.
#[derive(Clone, Copy, Default)]
struct Strings {
    re: Quad,
    im: Quad,
    cos: Quad,
    sin: Quad,
    left: Quad,
    right_im: Quad,
    right_re: Quad,
    ratio: Quad,
    hz: Quad,
    rate: Quad,
    fixed_rate: Quad,
    damp: Quad,
    alive: bool,
}

impl Strings {
    fn put(&mut self, lane: usize, o: &Osc) {
        let angle = (o.pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
        let (right, left) = angle.sin_cos();
        let (quad, direct) = o.spread.sin_cos();
        let (im, re) = o.phase.sin_cos();
        self.re[lane] = o.amp * re;
        self.im[lane] = o.amp * im;
        self.left[lane] = left * SQRT_2;
        self.right_im[lane] = right * SQRT_2 * direct;
        self.right_re[lane] = right * SQRT_2 * quad;
        self.ratio[lane] = o.ratio;
        self.hz[lane] = o.hz;
        self.rate[lane] = o.rate;
        self.fixed_rate[lane] = o.fixed_rate;
        self.damp[lane] = o.damp;
        self.alive = true;
    }

    fn tune(&mut self, f0: f32, ring: f32, damper: f32, sr: f32) {
        let mut angle = [0.0; LANES];
        let mut radius = [0.0; LANES];
        for i in 0..LANES {
            let hz = self.ratio[i] * f0 + self.hz[i];
            // A big upward bend can push partials out of range: fade those out quickly.
            let too_high = if hz > 0.42 * sr { 500.0 } else { 0.0 };
            angle[i] = (hz / sr * TAU).min(2.9);
            let x =
                (self.rate[i] * ring + self.fixed_rate[i] + self.damp[i] * damper + too_high) / sr;
            // exp(-x) for small x.
            radius[i] = 1.0 - x + 0.5 * x * x;
        }
        let (cos, sin) = rotation(&angle);
        for i in 0..LANES {
            self.cos[i] = cos[i] * radius[i];
            self.sin[i] = sin[i] * radius[i];
        }
    }

    #[inline]
    fn run(&mut self, left: &mut [Quad], right: &mut [Quad]) {
        let (mut re, mut im) = (self.re, self.im);
        for (l, r) in left.iter_mut().zip(right) {
            for i in 0..LANES {
                let next = re[i] * self.cos[i] - im[i] * self.sin[i];
                im[i] = re[i] * self.sin[i] + im[i] * self.cos[i];
                re[i] = next;
                l[i] += im[i] * self.left[i];
                r[i] += im[i] * self.right_im[i] + next * self.right_re[i];
            }
        }
        (self.re, self.im) = (re, im);
    }

    /// Level of the loudest of the four. Also clears any that have died away.
    fn loudest(&mut self) -> f32 {
        let mut most = 0.0f32;
        for i in 0..LANES {
            let square = self.re[i] * self.re[i] + self.im[i] * self.im[i];
            if square < 1e-18 {
                (self.re[i], self.im[i]) = (0.0, 0.0);
            }
            most = most.max(square);
        }
        most.sqrt()
    }
}

pub struct GrandVoice {
    sr: f32,
    strings: [Strings; QUADS],
    used: usize,
    tone: [LowPass; 2],
    felt: Puff,
    felt_pan: (f32, f32),
    /// Frames since the note began, until the attack is over.
    age: f32,
    attack: f32,
    key: f32,
    /// How far off this key is tuned, as a factor.
    detune: f32,
    /// What the oscillators are currently set up for; anything different means retuning.
    tuned: (f32, f32, f32),
    /// 0 lifted ..= 1 resting on the string.
    damper: f32,
    released: bool,
    seed: u32,
    vel: f32,
}

/// How stiff the strings of this key are: more so towards the treble.
fn inharmonicity(key: f32) -> f32 {
    0.00003 + 0.00017 * ((key - 57.0) / 8.5).exp2()
}

/// What the fixed quirks of a key, or of the soundboard, are about.
mod quirks {
    pub const TUNING: u32 = 21;
    pub const LEVEL: u32 = 22;
    pub const BOARD: u32 = 23;
}

/// How well the soundboard carries a pitch, linear: up to 5 dB more or less in the upper range and
/// about 2 in the lower one, changing every two or three semitones, as measured on real ones.
fn soundboard(hz: f32) -> f32 {
    let at = 5.5 * hz.max(20.0).log2();
    let spot = |i: f32| quirk(i, quirks::BOARD);
    let (a, b) = (spot(at.floor()), spot(at.floor() + 1.0));
    let depth = 2.0 + 3.5 * smoothstep(((hz / 250.0).log2() / 2.0).clamp(0.0, 1.0));
    let db = depth * (a + (b - a) * smoothstep(at.fract()));
    (db * (1.0 / 6.020_6)).exp2()
}

impl GrandVoice {
    fn push(&mut self, slot: &mut usize, osc: Osc) {
        if *slot < QUADS * LANES && osc.amp.abs() > AUDIBLE {
            let quad = &mut self.strings[*slot / LANES];
            if slot.is_multiple_of(LANES) {
                *quad = Strings::default();
            }
            quad.put(*slot % LANES, &osc);
            *slot += 1;
        }
    }

    /// Fill in the oscillators for one strike.
    fn string_up(&mut self, p: &GrandParams, key: f32, vel: f32, seed: u32) {
        let f0 = key_hz(key);
        let felt = sane(p.felt, 0.0, 1.0);
        let hard = 1.0 - felt;
        let width = sane(p.width, 0.0, 1.0);
        let shimmer = sane(p.shimmer, 0.0, 1.0);
        let noise = sane(p.noise, 0.0, 1.0);
        self.detune = (1.4 / 1200.0 * quirk(key, quirks::TUNING)).exp2();
        // The same key always sounds like the same key: its character comes from the key number,
        // and only a small variation from the individual strike.
        let mut character = Noise::new((key.round() as u32 + 1).wrapping_mul(0x9E37_79B1));
        let mut strike = Noise::new(seed);

        let b = inharmonicity(key);
        // The ear follows the first few partials, not only the lowest, so the lowest sits a touch flat
        // (never more than half a cent).
        let ratio = |n: f32| n * ((1.0 + b * n * n) / (1.0 + b + (1.5 * b).min(0.0006))).sqrt();
        let hammer_hz = (330.0 + 2900.0 * hard.powf(1.4))
            * ((vel - 0.7) * (1.0 + 1.3 * hard) + (key - 57.0) / 26.0).exp2();
        let slope = 2.3 + 0.7 * felt;
        let strike_at = 0.13 - 0.03 * ((key - 60.0) / 40.0).clamp(-1.0, 1.0);
        let ring = LN_60_DB / (sane(p.decay_secs, 0.3, 60.0) * ((57.0 - key) / 22.0).exp2());
        let release = 1.0 + 0.6 * ((57.0 - key) / 24.0).clamp(-1.0, 1.0);

        let count = ((TOP_HZ / f0) as usize).clamp(1, MAX_PARTIALS);
        let mut amps = [0.0f32; MAX_PARTIALS];
        // The soundboard scatters the partials' phases. Without this they would all peak together. The
        // fundamental stays put, so layering another voice on top gives the same balance on every key.
        let mut phases = [0.0f32; MAX_PARTIALS];
        let (mut sum, mut squares) = (0.0f32, 0.0f32);
        for (i, (amp, phase)) in amps.iter_mut().zip(&mut phases).enumerate().take(count) {
            let n = (i + 1) as f32;
            let hz = ratio(n) * f0;
            let node = (PI * n * strike_at).sin();
            let comb = node.signum() * (0.12 + 0.88 * node.abs());
            let hammer = (1.0 + (hz / hammer_hz).powi(2)).powf(-0.5 * slope);
            // A soundboard barely moves air below about 70 Hz.
            let board = hz * hz / (hz * hz + 70.0 * 70.0);
            *amp = comb
                * hammer
                * board
                * soundboard(hz)
                * n.powf(-0.7)
                * (1.0 + 0.08 * character.next() + 0.04 * strike.next());
            *phase = if i == 0 { 0.0 } else { 1.5 * character.next() };
            sum += amp.abs();
            squares += *amp * *amp;
        }
        // One decibel less per octave upwards, so that high notes do not jump out of a chord.
        let even = ((62.0 - key) / 72.0 + 0.09 * quirk(key, quirks::LEVEL)).exp2();
        let scale = LEVEL * even * vel.powf(1.2) / (0.4 * sum + 0.8 * squares.sqrt()).max(1e-6);
        let key_pan = ((key - 62.0) / 36.0).clamp(-1.0, 1.0) * 0.4 * width;

        let mut slot = 0;
        // Three passes keep strings that die together in the same quads, which then get skipped.
        for (string, (share, haste, cents)) in
            [(0.56, 2.5, 0.0), (0.28, 1.0, 1.0), (0.2, 0.85, -1.0)]
                .into_iter()
                .enumerate()
        {
            for (i, (amp, phase)) in amps.iter().zip(phases).enumerate().take(count) {
                let n = (i + 1) as f32;
                // Bass notes have fewer strings, and nobody hears a third one on high partials.
                if (string == 2 && key < 45.0) || n > SHARED_PARTIALS[string] {
                    break;
                }
                let hz = ratio(n) * f0;
                let detune = cents * shimmer * (1.6 + 0.8 * character.next());
                let rate = ring * haste * (1.0 + 0.2 * (n - 1.0)) + 0.3 * (hz / 1000.0).powf(1.6);
                self.push(
                    &mut slot,
                    Osc {
                        ratio: ratio(n) * (detune / 1200.0).exp2(),
                        amp: amp * share * scale,
                        phase,
                        rate,
                        damp: 16.0 / release * (1.0 + 0.12 * (n - 1.0)),
                        pan: key_pan + 0.22 * width * character.next(),
                        spread: 0.85 * width * character.next(),
                        ..Osc::default()
                    },
                );
            }
        }
        // The ends behind the bridge. No damper touches them.
        if key > 50.0 {
            for i in 0..3 {
                let hz = 2_300.0 * (0.45 * i as f32 + 0.35 * character.next()).exp2();
                self.push(
                    &mut slot,
                    Osc {
                        ratio: hz / f0,
                        amp: 0.016 * (hz / hammer_hz).recip().min(1.0) * vel.powf(1.2) * LEVEL,
                        rate: LN_60_DB / 1.5,
                        damp: 3.0,
                        pan: 0.7 * width * character.next(),
                        spread: 1.2 * width * character.next(),
                        ..Osc::default()
                    },
                );
            }
        }
        self.used = slot.div_ceil(LANES);

        let puff = LEVEL * noise * vel.powf(1.5) * (0.9 + 1.2 * felt);
        self.felt.fire(
            self.sr,
            seed,
            puff,
            280.0 + 2400.0 * hard * vel,
            0.009 + 0.012 * felt,
        );
        self.felt_pan = (1.0 - key_pan, 1.0 + key_pan);
        let softness = (1.0 + 5.5 * felt) * ((57.0 - key) / 40.0).exp2() * (1.35 - 0.45 * vel);
        self.attack = softness.clamp(0.8, 12.0) * 0.001 * self.sr;
    }

    /// Point every oscillator at the current pitch, ring length and damper position.
    fn retune(&mut self, f0: f32, sustain: f32) {
        if self.tuned != (f0, sustain, self.damper) {
            self.tuned = (f0, sustain, self.damper);
            let ring = 1.0 / ring_scale(sustain);
            // Damping also follows Sustain: short and tight, or a long soft landing.
            let damper = self.damper * (1.7 - 1.4 * sustain);
            for s in self.strings[..self.used].iter_mut().filter(|s| s.alive) {
                s.tune(f0, ring, damper, self.sr);
            }
        }
    }
}

impl VoiceCore for GrandVoice {
    type Params = GrandParams;

    fn body(p: &GrandParams, sr: f32) -> Option<Box<dyn Body>> {
        Some(Box::new(Soundboard::new(p, sr)))
    }

    fn new(sr: f32) -> Self {
        Self {
            sr,
            strings: [Strings::default(); QUADS],
            used: 0,
            tone: [LowPass::default(); 2],
            felt: Puff::new(),
            felt_pan: (1.0, 1.0),
            age: 0.0,
            attack: 1.0,
            key: 60.0,
            detune: 1.0,
            tuned: (f32::NAN, 0.0, 0.0),
            damper: 0.0,
            released: false,
            seed: 1,
            vel: 0.0,
        }
    }

    fn start(&mut self, p: &GrandParams, key: f32, vel: f32, seed: u32) {
        self.key = sane(key, 0.0, 127.0);
        self.vel = sane(vel, 0.0, 1.0);
        self.seed = seed;
        self.age = 0.0;
        self.damper = 0.0;
        self.released = false;
        self.tuned = (f32::NAN, 0.0, 0.0);
        self.tone.iter_mut().for_each(LowPass::clear);
        self.felt.clear();
        self.string_up(p, self.key, self.vel, seed);
    }

    fn release(&mut self, p: &GrandParams, _m: &VoiceMods) {
        self.released = true;
        // The damper felt touching down: barely there, and dull.
        let puff = LEVEL * sane(p.noise, 0.0, 1.0) * (0.05 + 0.1 * self.vel);
        self.felt
            .fire(self.sr, self.seed ^ 0x5bd1_e995, puff, 420.0, 0.02);
    }

    fn render(&mut self, _p: &GrandParams, m: &VoiceMods, l: &mut [f32], r: &mut [f32]) -> bool {
        let frames = l.len().min(r.len());
        if frames == 0 {
            return true;
        }
        let (from, to) = pitch_range(m);
        let (from, to) = (from * self.detune, to * self.detune);
        let sustain = sane(m.sustain, 0.0, 1.0);
        let tone = sane(m.tone, 0.0, 1.0);
        let cutoff = 900.0 * (4.3 * tone + (self.key - 60.0) / 48.0).exp2();
        for t in &mut self.tone {
            t.set(cutoff, self.sr);
        }

        let (mut left, mut right) = ([[0.0; LANES]; CHUNK], [[0.0; LANES]; CHUNK]);
        for start in (0..frames).step_by(CHUNK) {
            let n = CHUNK.min(frames - start);
            if self.released && self.damper < 1.0 {
                self.damper = (self.damper + n as f32 / (0.018 * self.sr)).min(1.0);
            }
            let middle = (start as f32 + 0.5 * n as f32) / frames as f32;
            self.retune(from + (to - from) * middle, sustain);

            let (left, right) = (&mut left[..n], &mut right[..n]);
            left.fill([0.0; LANES]);
            right.fill([0.0; LANES]);
            for s in self.strings[..self.used].iter_mut().filter(|s| s.alive) {
                s.run(left, right);
            }
            for i in 0..n {
                let mut a: f32 = left[i].iter().sum();
                let mut b: f32 = right[i].iter().sum();
                if self.age < self.attack {
                    let swell = smoothstep(self.age / self.attack);
                    self.age += 1.0;
                    a *= swell;
                    b *= swell;
                }
                if !self.felt.is_silent() {
                    let puff = self.felt.tick();
                    a += puff * self.felt_pan.0;
                    b += puff * self.felt_pan.1;
                }
                l[start + i] = self.tone[0].tick(a);
                r[start + i] = self.tone[1].tick(b);
            }
        }

        self.felt.settle();
        let mut ringing = !self.felt.is_silent();
        for s in self.strings[..self.used].iter_mut().filter(|s| s.alive) {
            s.alive = s.loudest() > SILENCE;
            ringing |= s.alive;
        }
        ringing
    }
}

/// Everything in the piano that is not the note itself.
///
/// * The knock of hammers and keys on the wood, and the felt of the pedal.
/// * The strings of the twelve lowest full-length notes. Between them they have a partial for every
///   note of the keyboard. With the pedal down they all ring along; without it only those that
///   share their name with a held key do, a little.
/// * The top strings, which have no dampers and always shimmer along.
struct Soundboard {
    wood: Modes,
    blow: Blow,
    strings: Halo,
    top: Modes,
    /// The pedal moves a long row of felts, which also brushes the strings.
    felts: Puff,
    /// Size of a hard blow.
    knock: f32,
    noise: f32,
    pedal: bool,
    /// Held keys by name, C first.
    held: [u8; 12],
    sr: f32,
    ringing: bool,
}

/// The lowest of the strings that ring along: C2.
const LOWEST_ALONG: usize = 36;
/// How long they ring, in seconds, with the pedal down and with only their own key held.
const OPEN_SECS: f32 = 7.0;
const HELD_SECS: f32 = 1.6;
const DAMPED_SECS: f32 = 0.12;
/// How much of the sum of all notes reaches them, and the top strings.
const ALONG: f32 = 0.16;
const TOP_ALONG: f32 = 0.05;

impl Soundboard {
    fn new(p: &GrandParams, sr: f32) -> Self {
        // Hertz, seconds, level, side.
        const WOOD: [(f32, f32, f32, f32); 8] = [
            (58.0, 0.21, 0.8, 0.1),
            (97.0, 0.2, 1.0, -0.2),
            (151.0, 0.15, 0.75, 0.3),
            (233.0, 0.12, 0.5, -0.4),
            (352.0, 0.09, 0.38, 0.4),
            (541.0, 0.07, 0.28, -0.3),
            (830.0, 0.05, 0.2, 0.35),
            (1_270.0, 0.035, 0.14, -0.4),
        ];
        let felt = sane(p.felt, 0.0, 1.0);
        let noise = sane(p.noise, 0.0, 1.0);
        let width = sane(p.width, 0.0, 1.0);
        let wood = WOOD.map(|(hz, secs, gain, pan)| Mode {
            hz,
            secs,
            gain,
            pan: pan * width,
        });
        let along = (0..12).map(|i| Tuned {
            key: (LOWEST_ALONG + i) as f32,
            pan: width * 0.8 * quirk(i as f32, 31),
        });
        let top = (90..106).map(|key| Mode {
            hz: key_hz(key as f32 + 0.03 * quirk(key as f32, quirks::TUNING)),
            secs: 1.3,
            gain: TOP_ALONG,
            pan: width * quirk(key as f32, 32),
        });
        let mut board = Self {
            wood: Modes::struck(sr, wood),
            blow: Blow::new(sr, 0.0011),
            strings: Halo::new(sr, 9_000.0, along),
            top: Modes::new(sr, top),
            felts: Puff::new(),
            knock: LEVEL * noise * (0.1 + 0.08 * felt),
            noise,
            pedal: false,
            held: [0; 12],
            sr,
            ringing: false,
        };
        board.move_dampers();
        board
    }

    fn move_dampers(&mut self) {
        for (i, held) in self.held.iter().enumerate() {
            let secs = if self.pedal {
                OPEN_SECS
            } else if *held > 0 {
                HELD_SECS
            } else {
                DAMPED_SECS
            };
            self.strings.let_ring(i, secs);
        }
    }

    fn name(key: f32) -> usize {
        (key.round() as i32).rem_euclid(12) as usize
    }
}

impl Body for Soundboard {
    fn strike(&mut self, key: f32, vel: f32, seed: u32) {
        let held = &mut self.held[Self::name(key)];
        *held = held.saturating_add(1);
        let own = 1.0 + 0.25 * Noise::new(seed).next();
        self.blow.land(self.knock * own * vel.powf(1.4));
        self.move_dampers();
        self.ringing = true;
    }

    fn lift(&mut self, key: f32) {
        let held = &mut self.held[Self::name(key)];
        *held = held.saturating_sub(1);
        self.blow.land(-0.12 * self.knock);
        self.move_dampers();
        self.ringing = true;
    }

    fn pedal(&mut self, down: bool) {
        self.pedal = down;
        self.blow.land(if down { 0.25 } else { -0.4 } * self.knock);
        let level = LEVEL * self.noise * if down { 0.12 } else { 0.08 };
        self.felts
            .fire(self.sr, 91 + down as u32, level, 620.0, 0.09);
        if !down {
            // Keys let go while the pedal was down were not reported, so count anew.
            self.held = [0; 12];
        }
        self.move_dampers();
        self.ringing = true;
    }

    fn release_all(&mut self) {
        self.pedal = false;
        self.held = [0; 12];
        self.move_dampers();
    }

    fn process(&mut self, _tone: f32, _sustain: f32, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r) {
            let felt = if self.felts.is_silent() {
                0.0
            } else {
                self.felts.tick()
            };
            let x = 0.5 * (*a + *b);
            let along = self.strings.tick(x + 2.0 * felt);
            let top = self.top.tick(x);
            let wood = self.wood.tick(self.blow.tick());
            *a += wood[0] + felt + ALONG * along[0] + top[0];
            *b += wood[1] + felt + ALONG * along[1] + top[1];
        }
        self.felts.settle();
        let rings = [
            self.wood.rest(),
            self.blow.rest(),
            self.strings.rest(),
            self.top.rest(),
            !self.felts.is_silent(),
        ];
        self.ringing = rings.contains(&true);
    }

    fn silent(&self) -> bool {
        !self.ringing
    }

    fn clear(&mut self) {
        self.wood.clear();
        self.blow.clear();
        self.strings.clear();
        self.top.clear();
        self.felts.clear();
        self.ringing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_matches_the_library() {
        for i in 0..=300 {
            let x = i as f32 * 0.01;
            let (c, s) = rotation(&[x; LANES]);
            assert!(
                (c[0] - x.cos()).abs() < 1e-6 && (s[3] - x.sin()).abs() < 1e-6,
                "{x}"
            );
        }
    }

    #[test]
    fn low_pass_passes_lows_and_stops_highs() {
        let gain = |hz: f32| {
            let mut f = LowPass::default();
            f.set(1000.0, 48000.0);
            let out = (0..9600).map(|i| f.tick((TAU * hz * i as f32 / 48000.0).sin()));
            out.skip(4800).fold(0.0f32, |m, x| m.max(x.abs()))
        };
        assert!((gain(50.0) - 1.0).abs() < 0.01);
        assert!(gain(8000.0) < 0.02);
    }
}
