//! Plucked strings: nylon and steel guitar, flat- and round-wound bass.
//!
//! Each note is a digital waveguide (extended Karplus-Strong). A short pulse stands for the finger
//! or pick and circulates in a delay line exactly one period long:
//!
//! ```text
//! pluck -> (+) ---------------------------+--> pickup -> tone -\
//!           ^                             |                    (+)--> Wood -> out
//!           +-- gain <- loss <- stiffness <- fractional delay   |
//! pick, nails, fret noise -------------------------------------/
//! ```
//!
//! The one-pole `loss` filter makes high partials die first; how much is what separates nylon from
//! steel. Steel is also stiff: `stiffness` lets high partials run a little ahead, which gives wound
//! strings their twang. What both filters hold up is subtracted from the delay line, so notes stay
//! in tune. The delay is read with six-point interpolation and ramps every sample, so bends are
//! smooth. A real string moves in two planes that decay differently; two slightly detuned lines give
//! that two-stage fall and a gentle movement in the tail.
//!
//! A hard pluck stretches the string, so it starts a few cents sharp and settles. Fingers make
//! noise: a click of the pick, a whisper when a hand lifts, a squeak when it slides along a wound
//! string. All strings end on the same bridge. There, [`Wood`] adds the body of the guitar and the
//! open strings that nobody plays but that ring along.

use super::synth::{flush, or, soft_limit, unit, Rng, Svf, SvfCoef};
use crate::bank::{key_hz, Body, VoiceCore, VoiceMods};
use crate::body::{quirk, Halo, Mode, Modes, Tuned};
use crate::fx::parts::OnePole;
use rh_model::{PluckedParams, StringMaterial};
use std::f32::consts::{PI, TAU};

/// Lowest pitch the delay lines can hold: an octave and a third below a bass's low E.
const LOWEST_KEY: f32 = 12.0;
/// Output level at which a string counts as silent, -90 dB.
const SILENCE: f32 = 3e-5;
/// Where the "preamp" starts to round off attack peaks, so a note can be loud without spiking.
const WARMTH: f32 = 0.3;

/// What sets one kind of string apart from another.
struct Material {
    /// How long 2 kHz rings, as a share of the fundamental's `decay_secs`.
    bright_ring: f32,
    /// Width of the softest pluck, in milliseconds. Wider is duller.
    soft_pluck_ms: f32,
    /// How readily the string takes up high partials; 1 is nylon.
    edge: f32,
    /// Output low-pass with the Tone macro centred.
    tone_hz: f32,
    /// 60 dB fall after the string is damped, at Sustain 0.5.
    release_secs: f32,
    /// Position of a magnetic pickup along the string and how much of it is heard.
    pickup: (f32, f32),
    /// Stiffness: how far the coefficient of the all-pass filters goes towards -1. 0 is limp.
    stiff: f32,
    /// Pitch, in hertz, at which the ear begins to judge the tuning by the upper partials.
    deep_hz: f32,
    /// Below this key the strings are wound, and squeak under a sliding finger.
    wound_below: f32,
    /// Stereo width of the second plane.
    width: f32,
    level: f32,
}

fn material(p: &PluckedParams) -> Material {
    match p.material {
        StringMaterial::Nylon => Material {
            bright_ring: 0.15,
            soft_pluck_ms: 2.0,
            edge: 1.0,
            tone_hz: 5200.0,
            release_secs: 0.35,
            pickup: (0.2, 0.0),
            stiff: 0.0,
            deep_hz: 100.0,
            wound_below: 54.0,
            width: 0.35,
            level: 1.0,
        },
        // Without a wooden body a steel string is an electric guitar, heard through its pickup.
        StringMaterial::Steel => {
            let electric = 1.0 - unit(p.body / 0.3);
            Material {
                bright_ring: 0.42 - 0.12 * electric,
                soft_pluck_ms: 1.1,
                edge: 1.9 - 0.6 * electric,
                tone_hz: 7500.0 - 4300.0 * electric,
                release_secs: 0.3,
                pickup: (0.24, 0.75 * electric),
                stiff: 0.62,
                deep_hz: 175.0,
                wound_below: 57.0,
                width: 0.4 - 0.3 * electric,
                level: 1.0,
            }
        }
        StringMaterial::BassFlat => Material {
            bright_ring: 0.035,
            soft_pluck_ms: 3.6,
            edge: 0.9,
            tone_hz: 1500.0,
            release_secs: 0.2,
            pickup: (0.23, 0.45),
            stiff: 0.66,
            deep_hz: 45.0,
            wound_below: 0.0,
            width: 0.0,
            level: 1.15,
        },
        StringMaterial::BassRound => Material {
            bright_ring: 0.2,
            soft_pluck_ms: 2.0,
            edge: 1.4,
            tone_hz: 3400.0,
            release_secs: 0.2,
            pickup: (0.16, 0.6),
            stiff: 0.74,
            deep_hz: 66.0,
            wound_below: 72.0,
            width: 0.0,
            level: 1.1,
        },
    }
}

pub struct PluckedVoice {
    sr: f32,
    lines: [Line; 2],
    /// Write position shared by both lines.
    at: usize,
    /// Settings at the end of the last block, and their per-sample step within this one.
    now: Settings,
    pluck: Pluck,
    rng: Rng,
    tone: [Svf; 2],
    hands: Hands,
    vel: f32,
    /// Share of the pluck that sets the second plane moving.
    second_plane: f32,
    key: f32,
    /// How far off this fret plays, in semitones.
    off: f32,
    /// How sharp the stretched string starts, in semitones. Settles within a fifth of a second.
    stretch: f32,
    /// Coefficient of the stiffness filters for this note.
    stiff: f32,
    /// 0 ringing freely ..= 1 damped.
    damped: f32,
    released: bool,
    /// Extra fade while damped.
    fade: f32,
    /// Slowly falling peak level, to notice when the note is over.
    heard: f32,
    /// Set until the first block, when pitch and macros become known.
    fresh: bool,
}

impl VoiceCore for PluckedVoice {
    type Params = PluckedParams;

    fn body(p: &PluckedParams, sr: f32) -> Option<Box<dyn Body>> {
        Some(Box::new(Wood::new(p, sr)))
    }

    fn new(sr: f32) -> Self {
        let longest = (sr / key_hz(LOWEST_KEY)) as usize + 8;
        Self {
            sr,
            lines: [Line::new(longest), Line::new(longest)],
            at: 0,
            now: Settings::default(),
            pluck: Pluck::default(),
            rng: Rng::new(1),
            tone: Default::default(),
            hands: Hands::default(),
            vel: 0.0,
            second_plane: 0.35,
            key: 60.0,
            off: 0.0,
            stretch: 0.0,
            stiff: 0.0,
            damped: 0.0,
            released: false,
            fade: 1.0,
            heard: 0.0,
            fresh: true,
        }
    }

    fn start(&mut self, p: &PluckedParams, key: f32, vel: f32, seed: u32) {
        self.rng = Rng::new(seed);
        self.lines.iter_mut().for_each(Line::clear);
        self.tone = Default::default();
        self.vel = unit(vel);
        self.second_plane = 0.35 + 0.08 * self.rng.bipolar();
        self.key = or(key, 60.0).clamp(0.0, 140.0);
        self.off = 0.012 * quirk(self.key, TUNING);
        let mat = material(p);
        self.stretch = 0.22 * mat.stiff.max(0.3) * self.vel * self.vel * (0.4 + unit(p.attack));
        // Short strings have no room for the filters and hardly need them.
        let period = self.sr / key_hz(self.key.max(LOWEST_KEY));
        self.stiff = -mat.stiff * unit((period - 40.0) / (400.0 * mat.stiff + 1.0));
        self.hands.pick(unit(p.attack), self.vel, self.sr);
        self.damped = 0.0;
        self.released = false;
        self.fade = 1.0;
        self.heard = 1.0;
        self.fresh = true;
    }

    fn release(&mut self, p: &PluckedParams, _m: &VoiceMods) {
        self.released = true;
        let wound = self.key < material(p).wound_below;
        self.hands.lift(wound, self.vel, self.sr);
    }

    fn render(&mut self, p: &PluckedParams, m: &VoiceMods, l: &mut [f32], r: &mut [f32]) -> bool {
        let frames = l.len().min(r.len());
        if frames == 0 {
            return true;
        }
        let mat = material(p);
        let secs = frames as f32 / self.sr;
        let stretch = (4.0 * (unit(m.sustain) - 0.5)).exp2();
        let release_secs = mat.release_secs * stretch;
        self.key = or(m.key_end, self.key);
        let fall = (-secs / 0.06).exp();
        self.stretch *= fall;
        if self.key < mat.wound_below {
            let slide = (self.key - or(m.key, self.key)).abs() / secs;
            self.hands.slide(slide, secs, self.sr);
        }
        if self.released {
            self.damped += (1.0 - self.damped) * (1.0 - (-secs / 0.01).exp());
        }

        let target = self.settings(p, m, &mat, stretch, release_secs);
        if self.fresh {
            self.now = target;
            self.pluck = Pluck::new(
                p,
                &mat,
                unit(m.tone),
                self.vel,
                self.key,
                self.sr,
                &mut self.rng,
            );
            self.fresh = false;
        }
        let step = self.now.step_towards(&target, frames);

        let tone = SvfCoef::new(
            self.tone_hz(&mat, unit(m.tone)),
            0.6 + 0.35 * mat.pickup.1,
            self.sr,
        );
        let fade = if self.released {
            (-6.91 / (2.0 * release_secs * self.sr)).exp()
        } else {
            1.0
        };

        let mut peak = 0.0f32;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.now.advance(&step);
            let hit = self.pluck.tick(&mut self.rng);
            let s = &self.now;
            let first = self.lines[0].tick(self.at, hit, s, 0, self.stiff);
            let second = self.lines[1].tick(self.at, hit * self.second_plane, s, 1, self.stiff);
            let picked = first - mat.pickup.1 * self.lines[0].tap(self.at, s.tap);
            self.at = self.at.wrapping_add(1);

            let string = picked + second;
            let (left, right) = (string + mat.width * second, string - mat.width * second);
            self.fade *= fade;
            let noise = self.hands.tick(&mut self.rng);
            *a = WARMTH * soft_limit(self.tone[0].tick(&tone, left).low / WARMTH) * self.fade
                + noise;
            *b = WARMTH * soft_limit(self.tone[1].tick(&tone, right).low / WARMTH) * self.fade
                + noise;
            peak = peak.max(a.abs()).max(b.abs());
        }

        if !peak.is_finite() || !l[frames - 1].is_finite() || !r[frames - 1].is_finite() {
            l.fill(0.0);
            r.fill(0.0);
            return false;
        }
        self.pluck.rest();
        self.hands.rest();
        self.heard = peak.max(self.heard * (-secs / 0.03).exp());
        self.heard > SILENCE
    }
}

impl PluckedVoice {
    /// Loop settings that give this pitch and these ring times.
    fn settings(
        &self,
        p: &PluckedParams,
        m: &VoiceMods,
        mat: &Material,
        stretch: f32,
        release_secs: f32,
    ) -> Settings {
        let key = self.key + self.off + self.stretch;
        let hz = key_hz(key.max(LOWEST_KEY)).min(self.sr / 7.0);
        let period = self.sr / hz;
        let decay = or(p.decay_secs, 5.0).clamp(0.05, 60.0) * stretch;
        // `decay_secs` is the ring of A3; low strings ring longer, high ones shorter.
        let ring = (decay * (-(self.key - 57.0) / 30.0).exp2()).min(60.0);
        let bright = decay * mat.bright_ring * (2.5 * (unit(m.tone) - 0.5)).exp2();
        let damping = self.damped / (2.0 * release_secs);
        let loss = loss_for(1.0 / bright + 8.0 * damping, hz, self.sr);

        let w = TAU / period;
        let (sin, cos) = w.sin_cos();
        // What the loss filter does at the fundamental: how much it holds back, and how much it eats.
        // The ear follows the lower partials together, so on long strings it is the sixth or so
        // that has to be in tune, not the first.
        let partial = 1.0 + 6.0 * unit(1.25 * mat.deep_hz / hz - 0.25);
        let stiff_lag = STIFFENERS as f32 * hold_up(self.stiff, partial * w);
        let lag = (loss * sin).atan2(1.0 - loss * cos) / w + stiff_lag;
        let kept = (1.0 - loss) / (1.0 + loss * loss - 2.0 * loss * cos).sqrt();
        let gain = |ring: f32| ((-6.91 * (1.0 / ring + damping) / hz).exp() / kept).min(0.9998);

        // One cent apart: enough to breathe, too little to sound out of tune.
        let delay = |cents: f32| (period * (-cents / 1200.0f32).exp2() - lag).max(3.0);
        Settings {
            delay: [delay(-0.2), delay(0.8)],
            gain: [gain(ring * 0.85), gain(ring * 1.5)],
            loss,
            tap: (period * mat.pickup.0).max(1.0),
        }
    }

    fn tone_hz(&self, mat: &Material, tone: f32) -> f32 {
        // Follow the pitch a little so high notes are not muffled.
        let track = ((self.key - 52.0) / 36.0).max(0.0).exp2();
        (mat.tone_hz * (3.6 * (tone - 0.5)).exp2() * track).clamp(200.0, 0.42 * self.sr)
    }
}

/// Quirk number for the tuning of a fret.
const TUNING: u32 = 41;
/// All-pass filters in a row that make up the stiffness of a string.
const STIFFENERS: usize = 2;

/// How many samples a first-order all-pass with coefficient `c` holds up a tone at `w`.
fn hold_up(c: f32, w: f32) -> f32 {
    let (sin, cos) = w.sin_cos();
    if c == 0.0 {
        return 0.0;
    }
    1.0 - 2.0 * (c * sin).atan2(1.0 + c * cos) / w
}

/// One-pole coefficient whose loss at 2 kHz decays 60 dB at `rate` (per second) for a loop at `hz`.
///
/// For low frequencies the filter's loss per pass is `a / (1 - a)^2 * w^2 / 2`, so partials decay
/// with the square of frequency, much as air and internal friction damp a real string.
fn loss_for(rate: f32, hz: f32, sr: f32) -> f32 {
    let w = TAU * 2000.0 / sr;
    let q = 2.0 * 6.91 * rate / (hz * w * w);
    if q < 1e-6 {
        return 0.0;
    }
    ((2.0 * q + 1.0 - (4.0 * q + 1.0).sqrt()) / (2.0 * q)).clamp(0.0, 0.97)
}

/// Everything in the loop that moves during a note.
#[derive(Clone, Copy, Default)]
struct Settings {
    delay: [f32; 2],
    gain: [f32; 2],
    loss: f32,
    tap: f32,
}

impl Settings {
    fn step_towards(&self, to: &Settings, frames: usize) -> Settings {
        let n = 1.0 / frames as f32;
        let d = |a: f32, b: f32| (b - a) * n;
        Settings {
            delay: [d(self.delay[0], to.delay[0]), d(self.delay[1], to.delay[1])],
            gain: [d(self.gain[0], to.gain[0]), d(self.gain[1], to.gain[1])],
            loss: d(self.loss, to.loss),
            tap: d(self.tap, to.tap),
        }
    }

    #[inline]
    fn advance(&mut self, s: &Settings) {
        for i in 0..2 {
            self.delay[i] += s.delay[i];
            self.gain[i] += s.gain[i];
        }
        self.loss += s.loss;
        self.tap += s.tap;
    }
}

/// Extra samples after the end of a line that repeat its beginning, so a read never has to wrap.
const REPEAT: usize = 8;

/// One waveguide loop.
struct Line {
    /// A power of two long, plus `REPEAT`.
    buf: Vec<f32>,
    mask: usize,
    /// State of the loss filter, and of the stiffness filters.
    low: f32,
    stiff: [[f32; 2]; STIFFENERS],
}

impl Line {
    fn new(longest: usize) -> Self {
        let len = longest.next_power_of_two();
        Self {
            buf: vec![0.0; len + REPEAT],
            mask: len - 1,
            low: 0.0,
            stiff: [[0.0; 2]; STIFFENERS],
        }
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.low = 0.0;
        self.stiff = [[0.0; 2]; STIFFENERS];
    }

    /// `N` samples in the order they were written, the first one `delay` frames before `at`.
    #[inline]
    fn past<const N: usize>(&self, at: usize, delay: usize) -> [f32; N] {
        let from = at.wrapping_sub(delay) & self.mask;
        self.buf
            .get(from..from + N)
            .and_then(|s| s.try_into().ok())
            .unwrap_or([0.0; N])
    }

    #[inline]
    fn tick(&mut self, at: usize, input: f32, s: &Settings, line: usize, stiff: f32) -> f32 {
        let mut back = self.read(at, s.delay[line]);
        if stiff != 0.0 {
            for [x, y] in &mut self.stiff {
                let out = stiff * (back - *y) + *x;
                (*x, *y) = (back, flush(out));
                back = out;
            }
        }
        self.low = flush(back + (self.low - back) * s.loss);
        let y = input + self.low * s.gain[line];
        let i = at & self.mask;
        self.buf[i] = y;
        if i < REPEAT {
            self.buf[self.mask + 1 + i] = y;
        }
        y
    }

    /// Fractional delay by fifth-order Lagrange interpolation. Needs `delay >= 3`.
    #[inline]
    fn read(&self, at: usize, delay: f32) -> f32 {
        let delay = delay.clamp(3.0, (self.mask - 4) as f32);
        let i = delay as usize;
        let x = delay - i as f32;
        let (m2, m1, p1, p2, p3) = (x + 2.0, x + 1.0, x - 1.0, x - 2.0, x - 3.0);
        let (lo, hi) = (m2 * m1, p2 * p3);
        let s: [f32; 6] = self.past(at, i + 3);
        s[5] * (-m1 * x * p1 * hi / 120.0)
            + s[4] * (m2 * x * p1 * hi / 24.0)
            + s[3] * (-lo * p1 * hi / 12.0)
            + s[2] * (lo * x * hi / 12.0)
            + s[1] * (-lo * x * p1 * p3 / 24.0)
            + s[0] * (lo * x * p1 * p2 / 120.0)
    }

    /// Cheap linear read for the pickup, which is outside the loop. Call after `tick`.
    #[inline]
    fn tap(&self, at: usize, delay: f32) -> f32 {
        let delay = delay.clamp(0.0, (self.mask - 2) as f32);
        let i = delay as usize;
        let [older, newer] = self.past(at, i + 1);
        newer + (older - newer) * (delay - i as f32)
    }
}

/// The finger or pick: a rounded pulse, its reflection from the bridge, and a little skin noise.
#[derive(Clone, Copy, Default)]
struct Pluck {
    age: f32,
    /// Pulse length in frames.
    width: f32,
    /// When the reflection follows, in frames. Notches out the partials with a node at the pick.
    echo: f32,
    height: f32,
    noise: f32,
    noise_fall: f32,
    /// One-pole that slopes the spectrum like a string pulled aside and let go.
    slope: f32,
    ease: f32,
    /// Tracks and removes any constant offset, which the loop would otherwise hold for ever.
    offset: f32,
    offset_ease: f32,
    smear: [Smear; SMEARS],
    /// The hand has left the string; nothing more to add.
    done: bool,
}

impl Pluck {
    fn new(
        p: &PluckedParams,
        mat: &Material,
        tone: f32,
        vel: f32,
        key: f32,
        sr: f32,
        rng: &mut Rng,
    ) -> Self {
        let hz = key_hz(key.max(LOWEST_KEY)).min(sr / 7.0);
        let period = sr / hz;
        let attack = unit(p.attack);
        // Harder plucks are shorter and therefore brighter.
        let edge = unit(0.68 * attack + 0.5 * vel - 0.08) + 0.35 * (tone - 0.5);
        let ms = mat.soft_pluck_ms * 0.05f32.powf(edge) * (1.0 + 0.1 * rng.bipolar());
        let width = (ms * sr / 1000.0).min(0.7 * period).max(3.0);
        let place = (0.05 + 0.45 * unit(p.pick_position)) * (1.0 + 0.04 * rng.bipolar());
        let corner = hz * mat.edge * (1.4 + 3.2 * unit(edge));

        // Work out how loud this pulse makes the first partials, so that every string, position and
        // touch starts at the same level and only velocity decides loudness.
        let (width_secs, pickup) = (width / sr, mat.pickup);
        let energy: f32 = (1..=24)
            .map(|n| {
                let f = n as f32 * hz;
                let slope = 1.0 / (1.0 + (f / corner) * (f / corner)).sqrt();
                let comb = 2.0 * (PI * n as f32 * place).sin();
                let heard = 1.0 - pickup.1 * (TAU * n as f32 * pickup.0).cos();
                let a = pulse_spectrum(f * width_secs) * slope * comb * heard;
                a * a
            })
            .sum();
        // Equal power on high notes sounds louder, so ease them back.
        let balance = (-(key - 52.0) / 120.0).exp2().clamp(0.5, 1.2);
        let loudness = 0.135 * mat.level * balance * (0.03 + 0.97 * vel.powf(1.25));
        let scale = loudness / (0.5 * energy).sqrt().max(0.05);
        // A pulse of area A sets every partial to 2A / period.
        let area = scale * period * 0.5;
        let fall = (0.0015 + 0.0025 * (1.0 - attack)) * sr;
        Self {
            age: 0.0,
            width,
            echo: place * period,
            height: area * 2.0 / width,
            noise: (0.05 + 0.09 * attack) * area / (0.5 * fall).sqrt(),
            noise_fall: (-1.0 / fall).exp(),
            slope: 0.0,
            ease: 1.0 - (-TAU * corner / sr).exp(),
            offset: 0.0,
            offset_ease: 1.0 - (-TAU * 0.12 * hz / sr).exp(),
            done: false,
            smear: std::array::from_fn(|i| {
                Smear::new(hz * [1.3, 2.4, 4.0, 7.0, 13.0, 24.0][i], sr)
            }),
        }
    }

    /// Called once per block.
    fn rest(&mut self) {
        let settled = self.smear.iter().all(|s| s.y.abs() < 1e-8);
        self.done |= settled && self.noise < 1e-7 && self.age >= self.echo + self.width;
    }

    #[inline]
    fn tick(&mut self, rng: &mut Rng) -> f32 {
        if self.done {
            return 0.0;
        }
        let mut x = 0.0;
        if self.age < self.echo + self.width {
            x = self.height * (self.pulse(self.age) - self.pulse(self.age - self.echo));
            self.age += 1.0;
        }
        self.noise = flush(self.noise * self.noise_fall);
        x += self.noise * rng.bipolar();
        self.slope = flush(self.slope + (x - self.slope) * self.ease);
        self.offset = flush(self.offset + (self.slope - self.offset) * self.offset_ease);
        self.smear
            .iter_mut()
            .fold(self.slope - self.offset, |x, s| s.tick(x))
    }

    #[inline]
    fn pulse(&self, t: f32) -> f32 {
        if t < 0.0 || t >= self.width {
            return 0.0;
        }
        0.5 - 0.5 * (TAU * t / self.width).cos()
    }
}

/// The noises hands make: one burst of filtered noise at a time, straight to the wood.
#[derive(Clone, Copy, Default)]
struct Hands {
    level: f32,
    now: f32,
    fall: f32,
    rise: f32,
    /// A band around this pitch: two one-pole filters, one taken from the other.
    high: f32,
    low: f32,
    top: f32,
    floor: f32,
    /// Distance a finger has slid since it last rested, in semitones.
    slid: f32,
}

impl Hands {
    /// `hz` is the middle of the noise, `secs` its time to fall by 60 dB.
    fn make(&mut self, level: f32, hz: f32, rise_secs: f32, secs: f32, sr: f32) {
        self.level = self.level.max(level);
        self.fall = (-6.91 / (secs * sr)).exp();
        self.rise = 1.0 - (-1.0 / (rise_secs * sr)).exp();
        let ease = |hz: f32| 1.0 - (-TAU * hz.min(0.4 * sr) / sr).exp();
        (self.high, self.low) = (ease(1.6 * hz), ease(0.6 * hz));
    }

    /// The pick clicks as it leaves the string. A bare finger only brushes it.
    fn pick(&mut self, attack: f32, vel: f32, sr: f32) {
        *self = Self::default();
        let level = (0.006 + 0.05 * attack * attack) * vel * vel.sqrt();
        self.make(level, 1_400.0 + 2_600.0 * attack, 0.000_3, 0.012, sr);
    }

    /// The finger that held the note comes off.
    fn lift(&mut self, wound: bool, vel: f32, sr: f32) {
        let level = if wound { 0.008 } else { 0.004 } * (0.3 + 0.7 * vel);
        self.make(
            level,
            if wound { 1_900.0 } else { 1_100.0 },
            0.004,
            0.045,
            sr,
        );
    }

    /// A finger moves along a wound string, at `speed` semitones per second. Bending a string does
    /// not count: nobody bends by more than three semitones.
    fn slide(&mut self, speed: f32, secs: f32, sr: f32) {
        self.slid = if speed < 5.0 {
            0.0
        } else {
            self.slid + speed * secs
        };
        if self.slid > 3.2 {
            let quick = (speed / 60.0).min(1.0);
            let hz = 1_100.0 + 2_300.0 * quick;
            self.make(0.012 * quick.sqrt(), hz, 0.006, 0.06, sr);
        }
    }

    #[inline]
    fn tick(&mut self, rng: &mut Rng) -> f32 {
        if self.level == 0.0 {
            return 0.0;
        }
        self.level *= self.fall;
        self.now += (self.level - self.now) * self.rise;
        let x = rng.bipolar();
        self.top += (x - self.top) * self.high;
        self.floor += (self.top - self.floor) * self.low;
        (self.top - self.floor) * self.now
    }

    /// Called once per block.
    fn rest(&mut self) {
        if self.level < 1e-6 && self.now < 1e-6 {
            (self.level, self.now, self.top, self.floor) = (0.0, 0.0, 0.0, 0.0);
        }
    }
}

const SMEARS: usize = 6;

/// First-order all-pass: shifts phase around one frequency and leaves the tone alone. A few in a row
/// keep the partials from peaking together, so a note sounds as loud with less headroom.
#[derive(Clone, Copy, Default)]
struct Smear {
    c: f32,
    x: f32,
    y: f32,
}

impl Smear {
    fn new(hz: f32, sr: f32) -> Self {
        let t = (PI * hz.min(0.4 * sr) / sr).tan();
        Self {
            c: (t - 1.0) / (t + 1.0),
            x: 0.0,
            y: 0.0,
        }
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        self.y = flush(self.c * (x - self.y) + self.x);
        self.x = x;
        self.y
    }
}

/// Spectrum of a raised-cosine pulse, 1 at zero; `x` is frequency times length.
fn pulse_spectrum(x: f32) -> f32 {
    if (x - 1.0).abs() < 1e-3 {
        return 0.5;
    }
    if x < 1e-4 {
        return 1.0;
    }
    (PI * x).sin() / (PI * x * (1.0 - x * x))
}

// ---------------------------------------------------------------- what the strings share

/// Resonances of a guitar's top, back and air, as measured with a small hammer on the bridge:
/// hertz, sharpness (Q), level in dB. The air in the box comes first, then the top moving as a whole,
/// then ever more and ever smaller patterns.
const GUITAR_BODY: [(f32, f32, f32); 30] = [
    (101.0, 13.0, -1.0),
    (186.0, 17.0, 2.0),
    (232.0, 20.0, -1.5),
    (271.0, 22.0, -4.0),
    (318.0, 24.0, -6.0),
    (376.0, 24.0, -2.0),
    (421.0, 25.0, -4.0),
    (478.0, 26.0, -5.0),
    (543.0, 27.0, -4.0),
    (611.0, 28.0, -6.0),
    (688.0, 28.0, -4.5),
    (752.0, 30.0, -7.0),
    (829.0, 30.0, -5.0),
    (921.0, 30.0, -7.0),
    (1_014.0, 31.0, -5.5),
    (1_131.0, 32.0, -8.0),
    (1_247.0, 32.0, -6.0),
    (1_390.0, 33.0, -7.5),
    (1_542.0, 33.0, -6.5),
    (1_704.0, 34.0, -9.0),
    (1_911.0, 34.0, -7.0),
    (2_130.0, 35.0, -8.0),
    (2_372.0, 35.0, -7.0),
    (2_641.0, 35.0, -10.0),
    (2_933.0, 35.0, -8.5),
    (3_310.0, 35.0, -10.0),
    (3_720.0, 35.0, -10.0),
    (4_190.0, 35.0, -12.0),
    (4_730.0, 35.0, -13.0),
    (5_400.0, 35.0, -15.0),
];
/// The neck and body of a solid bass: far fewer and much more damped.
const BASS_BODY: [(f32, f32, f32); 8] = [
    (68.0, 5.0, 0.0),
    (118.0, 7.0, -2.0),
    (196.0, 9.0, -4.0),
    (287.0, 10.0, -7.0),
    (433.0, 12.0, -8.0),
    (640.0, 14.0, -9.0),
    (920.0, 15.0, -11.0),
    (1_350.0, 15.0, -14.0),
];

/// Everything behind the bridge: the body of the instrument, and its open strings, which pick up
/// what the others play.
struct Wood {
    body: Modes,
    /// Direct sound of the strings.
    dry: f32,
    /// Rounding off the peaks of a hard pluck leaves a slow push to one side, which wood cannot send
    /// out and which would only use up headroom.
    still: [OnePole; 2],
    still_coef: f32,
    open: Halo,
    along: f32,
    ringing: bool,
}

/// Seconds an open string rings along under a player's loosely resting hands.
const ALONG_SECS: f32 = 2.0;

impl Wood {
    fn new(p: &PluckedParams, sr: f32) -> Self {
        let amount = unit(p.body);
        let bass = matches!(
            p.material,
            StringMaterial::BassFlat | StringMaterial::BassRound
        );
        let modes: &[(f32, f32, f32)] = if bass { &BASS_BODY } else { &GUITAR_BODY };
        let spread = if bass { 0.0 } else { 0.55 };
        let level = if bass { 0.9 } else { 1.5 } * amount;
        let build = |scale: f32| {
            Modes::new(
                sr,
                modes.iter().enumerate().map(|(i, (hz, q, db))| {
                    // Neighbouring patterns move against each other about as often as with.
                    let sign = if quirk(i as f32, 42) > 0.0 { 1.0 } else { -1.0 };
                    let gain = 10f32.powf(db / 20.0) * level * scale * sign;
                    let pan = spread * quirk(i as f32, 43) * unit(i as f32 / 4.0);
                    Mode::with_q(*hz, *q, gain, pan)
                }),
            )
        };
        // The more wood, the less of the bare string. Together they stay as loud.
        let dry = 1.0 - 0.72 * amount;
        let body = build(1.0);
        const STEPS: usize = 48;
        let power: f32 = (0..STEPS)
            .map(|i| {
                let hz = 82.0 * (2_600.0f32 / 82.0).powf(i as f32 / (STEPS - 1) as f32);
                let (re, im) = body.response(hz);
                (dry + re).powi(2) + im * im
            })
            .sum();
        let scale = (STEPS as f32 / power.max(1e-6)).sqrt();
        let strings: &[f32] = if bass {
            &[28.0, 33.0, 38.0, 43.0]
        } else {
            &[40.0, 45.0, 50.0, 55.0, 59.0, 64.0]
        };
        let mut open = Halo::new(
            sr,
            if bass { 1_800.0 } else { 5_000.0 },
            strings.iter().enumerate().map(|(i, key)| Tuned {
                key: *key,
                pan: spread * (i as f32 / 2.5 - 1.0),
            }),
        );
        for i in 0..strings.len() {
            open.let_ring(i, ALONG_SECS);
        }
        Self {
            body: build(scale),
            dry: dry * scale,
            still: Default::default(),
            still_coef: OnePole::coef(sr, 14.0),
            open,
            // Players rest their hands on the bass strings they do not play.
            along: if bass { 0.03 } else { 0.06 + 0.2 * amount },
            ringing: false,
        }
    }
}

impl Body for Wood {
    fn strike(&mut self, _key: f32, _vel: f32, _seed: u32) {
        self.ringing = true;
    }

    fn process(&mut self, _tone: f32, _sustain: f32, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r) {
            *a = self.still[0].high(*a, self.still_coef);
            *b = self.still[1].high(*b, self.still_coef);
            let bridge = 0.5 * (*a + *b);
            let open = self.open.tick(bridge);
            let wood = self.body.tick(bridge + self.along * (open[0] + open[1]));
            *a = *a * self.dry + wood[0] + self.along * open[0];
            *b = *b * self.dry + wood[1] + self.along * open[1];
        }
        self.ringing = [self.body.rest(), self.open.rest()].contains(&true);
    }

    fn silent(&self) -> bool {
        !self.ringing
    }

    fn clear(&mut self) {
        self.body.clear();
        self.open.clear();
        self.still = Default::default();
        self.ringing = false;
    }
}
