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
use crate::fx::parts::{gain_of, sin_turn, smoothstep, OnePole};
use rh_model::{PickupKind, PluckedParams, StringMaterial};
use std::f32::consts::{PI, TAU};

/// Lowest pitch the delay lines can hold: an octave and a third below a bass's low E.
const LOWEST_KEY: f32 = 12.0;
/// Output level at which a string counts as silent, -90 dB.
const SILENCE: f32 = 3e-5;
/// Where the "preamp" starts to round off attack peaks, so a note can be loud without spiking.
const WARMTH: f32 = 0.3;
/// Maximum weighted spatial taps across all explicit pickup topologies (dual-coil / quack).
const MAX_TAPS: usize = 12;

/// Normalize invalid off-thread sample rates to 48 kHz while accepting 8..=192 kHz.
fn sane_sr(sr: f32) -> f32 {
    if sr.is_finite() && (8_000.0..=192_000.0).contains(&sr) {
        sr
    } else {
        48_000.0
    }
}

/// True when an explicit pickup or nonzero palm mute activates the enhanced guitar path.
#[inline]
fn is_enhanced(p: &PluckedParams) -> bool {
    p.pickup != PickupKind::Auto || unit(p.palm_mute) > 0.0
}

/// Spatial tap layout for an explicit pickup along the travelling-wave delay line.
#[derive(Clone, Copy)]
enum PickupLayout {
    /// Single magnetic coil: `D(p, w)`.
    Single { p: f32, w: f32 },
    /// Two magnetic coils summed in phase: `0.5 * (D(p - d/2, w) + D(p + d/2, w))`.
    Dual { p: f32, w: f32, d: f32 },
    /// Two distinct parallel coils mixed with signed weights.
    Quack {
        p1: f32,
        w1: f32,
        m1: f32,
        p2: f32,
        w2: f32,
        m2: f32,
    },
    /// Short bridge stress difference: `Y(0) - rho * Y(p)`.
    Bridge { p: f32 },
}

/// Spatial aperture and loaded RLC electrical response for one explicit pickup.
#[derive(Clone, Copy)]
struct PickupSpec {
    layout: PickupLayout,
    rho: f32,
    fc: f32,
    q: f32,
    hp_hz: f32,
    trim_db: f32,
}

/// Select the pickup model by exhaustive match; `Auto` returns `None` for the legacy material path.
fn pickup_spec(kind: PickupKind) -> Option<PickupSpec> {
    match kind {
        PickupKind::Auto => None,
        PickupKind::SingleCoilNeck => Some(PickupSpec {
            layout: PickupLayout::Single { p: 0.248, w: 0.009 },
            rho: 0.95,
            fc: 3_450.0,
            q: 1.42,
            hp_hz: 38.0,
            trim_db: -0.3,
        }),
        PickupKind::SingleCoilBridge => Some(PickupSpec {
            layout: PickupLayout::Single { p: 0.104, w: 0.008 },
            rho: 0.94,
            fc: 4_660.0,
            q: 1.62,
            hp_hz: 52.0,
            trim_db: 0.3,
        }),
        PickupKind::SingleCoilQuack => Some(PickupSpec {
            layout: PickupLayout::Quack {
                p1: 0.292,
                w1: 0.010,
                m1: 0.68,
                p2: 0.136,
                w2: 0.009,
                m2: -0.32,
            },
            rho: 0.96,
            fc: 4_050.0,
            q: 1.48,
            hp_hz: 55.0,
            trim_db: -0.4,
        }),
        PickupKind::P90 => Some(PickupSpec {
            layout: PickupLayout::Single { p: 0.184, w: 0.036 },
            rho: 0.93,
            fc: 2_920.0,
            q: 1.32,
            hp_hz: 41.0,
            trim_db: 0.7,
        }),
        PickupKind::HumbuckerNeck => Some(PickupSpec {
            layout: PickupLayout::Dual {
                p: 0.238,
                w: 0.018,
                d: 0.041,
            },
            rho: 0.97,
            fc: 2_240.0,
            q: 1.10,
            hp_hz: 34.0,
            trim_db: 0.9,
        }),
        PickupKind::HumbuckerBridge => Some(PickupSpec {
            layout: PickupLayout::Dual {
                p: 0.121,
                w: 0.017,
                d: 0.036,
            },
            rho: 0.96,
            fc: 2_860.0,
            q: 1.22,
            hp_hz: 44.0,
            trim_db: 1.2,
        }),
        PickupKind::Active => Some(PickupSpec {
            layout: PickupLayout::Dual {
                p: 0.109,
                w: 0.012,
                d: 0.026,
            },
            rho: 0.92,
            fc: 5_220.0,
            q: 0.86,
            hp_hz: 71.0,
            trim_db: 1.5,
        }),
        PickupKind::Piezo => Some(PickupSpec {
            layout: PickupLayout::Bridge { p: 0.018 },
            rho: 0.62,
            fc: 10_300.0,
            q: 0.78,
            hp_hz: 82.0,
            trim_db: -0.6,
        }),
    }
}

impl PickupSpec {
    /// Expand the pickup aperture and coil layout into weighted `(period_fraction, gain)` taps.
    fn spatial_taps(&self) -> ([(f32, f32); MAX_TAPS], usize) {
        let mut out = [(0.0f32, 0.0f32); MAX_TAPS];
        let mut n = 0usize;
        let mut push_aperture = |u: f32, w: f32, weight: f32| {
            if w == 0.0 {
                out[n] = (u, weight);
                n += 1;
            } else {
                let half = 0.5 * w;
                out[n] = (u - half, 0.25 * weight);
                out[n + 1] = (u, 0.50 * weight);
                out[n + 2] = (u + half, 0.25 * weight);
                n += 3;
            }
        };
        let rho = self.rho;
        let mut push_coil = |p: f32, w: f32, weight: f32| {
            push_aperture(0.20 - 0.5 * p, w, weight);
            push_aperture(0.20 + 0.5 * p, w, -rho * weight);
        };
        match self.layout {
            PickupLayout::Single { p, w } => push_coil(p, w, 1.0),
            PickupLayout::Dual { p, w, d } => {
                let half = 0.5 * d;
                push_coil(p - half, w, 0.5);
                push_coil(p + half, w, 0.5);
            }
            PickupLayout::Quack {
                p1,
                w1,
                m1,
                p2,
                w2,
                m2,
            } => {
                push_coil(p1, w1, m1);
                push_coil(p2, w2, m2);
            }
            PickupLayout::Bridge { p } => {
                out[0] = (0.0, 1.0);
                out[1] = (p, -rho);
                n = 2;
            }
        }
        (out, n)
    }

    /// Build the loaded second-order coil SVF coefficients, clamping cutoff to `[5, 0.42 * sr]`.
    fn coil_coef(&self, sr: f32) -> SvfCoef {
        SvfCoef::new(self.fc.clamp(5.0, 0.42 * sr), self.q, sr)
    }

    /// Build the one-pole pickup high-pass coefficient for this sample rate.
    fn hp_coef(&self, sr: f32) -> f32 {
        if self.hp_hz > 0.0 {
            OnePole::coef(sr, self.hp_hz)
        } else {
            0.0
        }
    }
}

/// Evaluate the weighted spatial taps for one waveguide plane at the instantaneous period.
#[inline]
fn sense_line(line: &Line, at: usize, period: f32, taps: &[(f32, f32)]) -> f32 {
    let mut sum = 0.0;
    for &(u, weight) in taps {
        sum += weight * line.tap(at, period * u);
    }
    sum
}

/// Complex product of two real-imaginary pairs, avoiding any external complex crate.
#[inline]
fn cmul(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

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
    /// Separate RNG for pick-angle chirp/scrape so Auto/0 stays bit-deterministic.
    contact_rng: Rng,
    tone: [Svf; 2],
    /// Loaded second-order coil SVFs per stereo channel for explicit pickups.
    coil: [Svf; 2],
    /// Fixed per-note coil SVF coefficients prepared on `start`.
    coil_coef: SvfCoef,
    /// Per-channel pickup high-pass filter states for explicit pickups.
    pickup_hp: [OnePole; 2],
    /// Per-note pickup high-pass coefficient prepared on `start`.
    pickup_hp_coef: f32,
    /// Pre-expanded spatial taps `(period_fraction, weight)` for the active explicit pickup.
    taps: [(f32, f32); MAX_TAPS],
    /// Number of valid entries in `taps`.
    tap_count: usize,
    hands: Hands,
    /// Independent pick-angle chirp/scrape and low-string fret-buzz burst.
    contact: Contact,
    vel: f32,
    /// Share of the pluck that sets the second plane moving.
    second_plane: f32,
    key: f32,
    /// How far off this fret plays, in semitones.
    off: f32,
    /// How sharp the stretched string starts, in semitones. Settles within a fifth of a second.
    stretch: f32,
    /// Slight sharp palm-contact transient in semitones, decaying over 22 ms.
    palm_sharp: f32,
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
        let sr = sane_sr(sr);
        let longest = (sr / key_hz(LOWEST_KEY)) as usize + 8;
        Self {
            sr,
            lines: [Line::new(longest), Line::new(longest)],
            at: 0,
            now: Settings::default(),
            pluck: Pluck::default(),
            rng: Rng::new(1),
            contact_rng: Rng::new(1),
            tone: Default::default(),
            coil: Default::default(),
            coil_coef: SvfCoef::default(),
            pickup_hp: Default::default(),
            pickup_hp_coef: 0.0,
            taps: [(0.0, 0.0); MAX_TAPS],
            tap_count: 0,
            hands: Hands::default(),
            contact: Contact::default(),
            vel: 0.0,
            second_plane: 0.35,
            key: 60.0,
            off: 0.0,
            stretch: 0.0,
            palm_sharp: 0.0,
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
        self.contact_rng = Rng::new((seed ^ 0x6d2b_79f5) | 1);
        self.lines.iter_mut().for_each(Line::clear);
        self.tone = Default::default();
        self.coil = Default::default();
        self.pickup_hp = Default::default();
        self.contact = Contact::default();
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

        let enhanced = is_enhanced(p);
        let m = unit(p.palm_mute);
        if enhanced {
            // Make headroom for the enhanced pick chirp/scrape burst without altering Auto/0.
            self.hands.scale_level(0.70);
            self.palm_sharp = 0.035 * m * self.vel;
            self.contact
                .start(p, self.key, self.vel, self.sr, &mut self.contact_rng);
        } else {
            self.palm_sharp = 0.0;
        }
        if let Some(spec) = pickup_spec(p.pickup) {
            let (taps, count) = spec.spatial_taps();
            self.taps = taps;
            self.tap_count = count;
            self.coil_coef = spec.coil_coef(self.sr);
            self.pickup_hp_coef = spec.hp_coef(self.sr);
        } else {
            self.tap_count = 0;
            self.coil_coef = SvfCoef::default();
            self.pickup_hp_coef = 0.0;
        }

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
        let enhanced = is_enhanced(p);
        let mat = material(p);
        let secs = frames as f32 / self.sr;
        let stretch = (4.0 * (unit(m.sustain) - 0.5)).exp2();
        let release_secs = mat.release_secs * stretch;
        self.key = or(m.key_end, self.key);
        let fall = (-secs / 0.06).exp();
        self.stretch *= fall;
        if enhanced {
            self.palm_sharp *= (-secs / 0.022).exp();
        }
        if self.key < mat.wound_below {
            let slide = (self.key - or(m.key, self.key)).abs() / secs;
            self.hands.slide(slide, secs, self.sr);
        }
        if self.released {
            self.damped += (1.0 - self.damped) * (1.0 - (-secs / 0.01).exp());
        }

        let target = if enhanced {
            self.settings_enhanced(p, m, &mat, stretch, release_secs)
        } else {
            self.settings(p, m, &mat, stretch, release_secs)
        };
        if self.fresh {
            self.now = target;
            self.pluck = Pluck::new(
                p,
                &mat,
                unit(m.tone),
                self.vel,
                self.key,
                self.sr,
                (self.lines[0].mask - 2) as f32,
                &mut self.rng,
            );
            self.fresh = false;
        }
        let step = self.now.step_towards(&target, frames);

        let fade = if self.released {
            (-6.91 / (2.0 * release_secs * self.sr)).exp()
        } else {
            1.0
        };

        if !enhanced {
            // Preserve the exact legacy Auto/0 execution path bit-for-bit.
            let tone = SvfCoef::new(
                self.tone_hz(&mat, unit(m.tone)),
                0.6 + 0.35 * mat.pickup.1,
                self.sr,
            );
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
            return self.heard > SILENCE;
        }

        // Enhanced path: explicit pickups and/or palm mute with per-frame finite guards.
        let explicit = p.pickup != PickupKind::Auto;
        let tone = if explicit {
            SvfCoef::new(self.explicit_tone_hz(unit(m.tone)), 0.68, self.sr)
        } else {
            SvfCoef::new(
                self.tone_hz(&mat, unit(m.tone)),
                0.6 + 0.35 * mat.pickup.1,
                self.sr,
            )
        };
        let taps = &self.taps[..self.tap_count];
        let mut peak = 0.0f32;
        let mut nonfinite = false;

        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.now.advance(&step);
            let hit = self.pluck.tick(&mut self.rng);
            let s = &self.now;
            let first = self.lines[0].tick(self.at, hit, s, 0, self.stiff);
            let second = self.lines[1].tick(self.at, hit * self.second_plane, s, 1, self.stiff);
            let contact = self.contact.tick(first, self.sr, &mut self.contact_rng);

            let (left, right) = if explicit {
                let u = sense_line(&self.lines[0], self.at, s.period, taps);
                let v2 = sense_line(&self.lines[1], self.at, s.period, taps);
                let l_in = u + (1.0 + mat.width) * v2 + contact;
                let r_in = u + (1.0 - mat.width) * v2 + contact;
                let l_hp = self.pickup_hp[0].high(l_in, self.pickup_hp_coef);
                let r_hp = self.pickup_hp[1].high(r_in, self.pickup_hp_coef);
                (
                    self.coil[0].tick(&self.coil_coef, l_hp).low,
                    self.coil[1].tick(&self.coil_coef, r_hp).low,
                )
            } else {
                let picked = first - mat.pickup.1 * self.lines[0].tap(self.at, s.tap);
                let string = picked + second;
                (
                    string + mat.width * second + contact,
                    string - mat.width * second + contact,
                )
            };
            self.at = self.at.wrapping_add(1);

            self.fade *= fade;
            let noise = self.hands.tick(&mut self.rng);
            let out_l =
                WARMTH * soft_limit(self.tone[0].tick(&tone, left).low / WARMTH) * self.fade
                    + noise;
            let out_r =
                WARMTH * soft_limit(self.tone[1].tick(&tone, right).low / WARMTH) * self.fade
                    + noise;
            if !out_l.is_finite() || !out_r.is_finite() {
                nonfinite = true;
            }
            *a = out_l;
            *b = out_r;
            peak = peak.max(out_l.abs()).max(out_r.abs());
        }
        // Snap settings to target after the last frame to prevent long-run accumulation drift.
        self.now = target;

        if nonfinite || !peak.is_finite() {
            l.fill(0.0);
            r.fill(0.0);
            self.reset_histories();
            return false;
        }
        self.pluck.rest();
        self.hands.rest();
        self.heard = peak.max(self.heard * (-secs / 0.03).exp());
        self.heard > SILENCE
    }
}

impl PluckedVoice {
    /// Reset every filter and waveguide history in place when a non-finite sample is caught.
    fn reset_histories(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.tone = Default::default();
        self.coil = Default::default();
        self.pickup_hp = Default::default();
        self.hands = Hands::default();
        self.contact = Contact::default();
        self.pluck = Pluck::default();
        self.pluck.done = true;
        self.heard = 0.0;
        self.fade = 0.0;
    }

    /// Loop settings that give this pitch and these ring times on the legacy Auto/0 path.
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
            period,
        }
    }

    /// Loop settings for enhanced pickups and palm mute with exact phase-lag and loss accounting.
    fn settings_enhanced(
        &self,
        p: &PluckedParams,
        mods: &VoiceMods,
        mat: &Material,
        stretch: f32,
        release_secs: f32,
    ) -> Settings {
        let m = unit(p.palm_mute);
        let key = self.key + self.off + self.stretch * (1.0 - 0.55 * m) + self.palm_sharp;
        let lowest_hz = key_hz(LOWEST_KEY);
        let hz = key_hz(key.clamp(LOWEST_KEY, 160.0)).clamp(lowest_hz, self.sr / 7.0);
        let period = self.sr / hz;
        let decay = or(p.decay_secs, 5.0).clamp(0.05, 60.0) * stretch;
        let ring = (decay * (-(self.key - 57.0) / 30.0).exp2()).clamp(1e-4, 60.0);
        let bright = (decay * mat.bright_ring * (2.5 * (unit(mods.tone) - 0.5)).exp2()).max(1e-4);
        let damping = self.damped / (2.0 * release_secs.max(1e-4));

        // Palm contact increases both broad loop decay and high-frequency damping.
        let u = m * m.sqrt();
        let mute_rate = 3.6 * u;
        let hf_rate = 8.0 * m + 17.0 * m * m;
        let loss = loss_for(1.0 / bright + 8.0 * damping + hf_rate, hz, self.sr);

        let w = TAU * hz / self.sr;
        let (sin, cos) = w.sin_cos();
        let half_sin = (0.5 * w).sin();
        let one_minus_loss = 1.0 - loss;
        let lag_loss = (loss * sin).atan2(1.0 - loss * cos) / w;
        let kept = one_minus_loss
            / (one_minus_loss * one_minus_loss + 4.0 * loss * half_sin * half_sin).sqrt();
        let deep = unit(1.25 * mat.deep_hz / hz - 0.25);
        // A bridge piezo strongly boosts upper partials, so stiff low strings track a slightly higher partial.
        let piezo_bias = if p.pickup == PickupKind::Piezo {
            3.0 * (1.0 - m)
        } else {
            0.0
        };
        let partial = 1.0 + (6.0 + piezo_bias) * deep;
        let lag = lag_loss + STIFFENERS as f32 * hold_up(self.stiff, partial * w);
        let gain = |r: f32| {
            ((-6.91 * (1.0 / r + damping + mute_rate) / hz).exp() / kept.max(1e-6)).min(0.9998)
        };

        let max_delay = (self.lines[0].mask - 4) as f32;
        let delay = |cents: f32| (period * (-cents / 1200.0f32).exp2() - lag).clamp(3.0, max_delay);
        Settings {
            delay: [delay(-0.2), delay(0.8)],
            gain: [gain(ring * 0.85), gain(ring * 1.5)],
            loss,
            tap: (period * mat.pickup.0).max(1.0),
            period,
        }
    }

    fn tone_hz(&self, mat: &Material, tone: f32) -> f32 {
        // Follow the pitch a little so high notes are not muffled.
        let track = ((self.key - 52.0) / 36.0).max(0.0).exp2();
        (mat.tone_hz * (3.6 * (tone - 0.5)).exp2() * track).clamp(200.0, 0.42 * self.sr)
    }

    /// Separate gentle Tone cutoff for explicit pickups so the legacy 3.2 kHz LP is not stacked on the coil.
    fn explicit_tone_hz(&self, tone: f32) -> f32 {
        let track = ((self.key - 64.0) / 60.0).max(0.0).exp2();
        (11_500.0 * (3.25 * (tone - 0.5)).exp2() * track).clamp(200.0, 0.42 * self.sr)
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
    /// Instantaneous round-trip period in samples for proportional pickup taps.
    period: f32,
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
            period: d(self.period, to.period),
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
        self.period += s.period;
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
    #[allow(clippy::too_many_arguments)]
    fn new(
        p: &PluckedParams,
        mat: &Material,
        tone: f32,
        vel: f32,
        key: f32,
        sr: f32,
        max_tap: f32,
        rng: &mut Rng,
    ) -> Self {
        let hz = key_hz(key.clamp(LOWEST_KEY, 160.0)).min(sr / 7.0);
        let period = sr / hz;
        let attack = unit(p.attack);
        let m = unit(p.palm_mute);
        // Harder plucks and palm-muted attacks are shorter and brighter at the onset.
        let edge0 = unit(0.68 * attack + 0.5 * vel - 0.08) + 0.35 * (tone - 0.5);
        let edge = if m > 0.0 {
            edge0 + m * (0.10 + 0.07 * vel)
        } else {
            edge0
        };
        let ms = mat.soft_pluck_ms * 0.05f32.powf(edge) * (1.0 + 0.1 * rng.bipolar());
        let width = (ms * sr / 1000.0).min(0.7 * period).max(3.0);
        let place = (0.05 + 0.45 * unit(p.pick_position)) * (1.0 + 0.04 * rng.bipolar());
        let corner = if m > 0.0 {
            hz * mat.edge * (1.4 + 3.2 * unit(edge)) * (1.0 + 0.22 * m)
        } else {
            hz * mat.edge * (1.4 + 3.2 * unit(edge))
        };

        // Work out how loud this pulse makes the first partials, so that every string, position and
        // touch starts at the same level and only velocity decides loudness.
        let width_secs = width / sr;
        // Equal power on high notes sounds louder, so ease them back.
        let balance = (-(key - 52.0) / 120.0).exp2().clamp(0.5, 1.2);
        let loudness = 0.135 * mat.level * balance * (0.03 + 0.97 * vel.powf(1.25));
        let scale = if let Some(spec) = pickup_spec(p.pickup) {
            let (taps, count) = spec.spatial_taps();
            explicit_pickup_scale(
                &spec,
                &taps[..count],
                hz,
                period,
                max_tap,
                width_secs,
                corner,
                place,
                sr,
                loudness,
            )
        } else {
            let pickup = mat.pickup;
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
            loudness / (0.5 * energy).sqrt().max(0.05)
        };
        // A pulse of area A sets every partial to 2A / period; palm mute adds a crisp onset lift once.
        let area = if m > 0.0 {
            scale * period * 0.5 * (1.0 + 0.06 * m)
        } else {
            scale * period * 0.5
        };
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

    /// Scale the initial pick click level on enhanced paths without altering Auto/0.
    fn scale_level(&mut self, factor: f32) {
        self.level *= factor;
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

/// Velocity-sensitive pick-angle chirp/scrape and low-string fret-buzz burst for enhanced starts.
#[derive(Clone, Copy, Default)]
struct Contact {
    /// Remaining samples for the 18 ms pick chirp and scrape burst.
    chirp_left: usize,
    chirp_gain: f32,
    phase: f32,
    f0: f32,
    f1: f32,
    h: f32,
    h_decay: f32,
    rise_rem: f32,
    rise_mul: f32,
    decay_env: f32,
    decay_mul: f32,
    scrape_hp: OnePole,
    scrape_lp: OnePole,
    scrape_hp_coef: f32,
    scrape_lp_coef: f32,
    /// Remaining samples for the 65 ms feed-forward fret-buzz readout.
    buzz_left: usize,
    b0: f32,
    buzz_env: f32,
    buzz_mul: f32,
    buzz_hp: OnePole,
    buzz_lp: OnePole,
    buzz_hp_coef: f32,
    buzz_lp_coef: f32,
}

impl Contact {
    /// Prepare a fresh contact burst on a genuine enhanced note attack.
    fn start(&mut self, p: &PluckedParams, start_key: f32, vel: f32, sr: f32, rng: &mut Rng) {
        *self = Self::default();
        let a = unit(p.attack);
        let v = unit(vel);
        let m = unit(p.palm_mute);

        // Pick angle, chirp pitch glide, envelope multipliers and scrape band filters.
        let theta = unit(0.18 + 0.55 * a + 0.20 * v + 0.07 * rng.bipolar());
        let f0 = (1_600.0 + 3_600.0 * theta + 600.0 * v).min(0.36 * sr);
        self.chirp_left = (0.018 * sr).round() as usize;
        self.chirp_gain = (0.002 + 0.012 * theta) * v * v * (1.0 + 0.18 * m);
        self.phase = 0.0;
        self.f0 = f0;
        self.f1 = 0.42 * f0;
        self.h = 1.0;
        self.h_decay = (-1.0 / (0.0024 * sr)).exp();
        self.rise_rem = 1.0;
        self.rise_mul = (-1.0 / (0.000_22 * sr)).exp();
        self.decay_env = 1.0;
        self.decay_mul = (-1.0 / ((0.001_6 + 0.001_4 * theta) * sr)).exp();
        self.scrape_hp_coef = OnePole::coef(sr, 1_350.0);
        self.scrape_lp_coef = OnePole::coef(sr, 7_200.0f32.min(0.39 * sr));

        // Fret buzz applies only to steel and round-wound bass on hard low-string attacks.
        let buzz_material = matches!(
            p.material,
            StringMaterial::Steel | StringMaterial::BassRound
        );
        let b0 = if buzz_material {
            smoothstep((v - 0.72) / 0.28) * unit((57.0 - start_key) / 17.0) * (1.0 - 0.5 * m)
        } else {
            0.0
        };
        if b0 > 0.0 {
            self.b0 = b0;
            self.buzz_left = (0.065 * sr).round() as usize;
            self.buzz_env = 1.0;
            self.buzz_mul = (-1.0 / (0.021 * sr)).exp();
            self.buzz_hp_coef = OnePole::coef(sr, 850.0);
            self.buzz_lp_coef = OnePole::coef(sr, 5_200.0);
        }
    }

    /// Advance pick chirp and fret buzz by one sample, returning `(chirp, buzz)`.
    #[inline]
    fn tick_parts(&mut self, first: f32, sr: f32, rng: &mut Rng) -> (f32, f32) {
        let chirp = if self.chirp_left > 0 {
            self.chirp_left = self.chirp_left.saturating_sub(1);
            self.phase = (self.phase + (self.f1 + (self.f0 - self.f1) * self.h) / sr).fract();
            self.h = flush(self.h * self.h_decay);
            let env = (1.0 - self.rise_rem) * self.decay_env;
            self.rise_rem = flush(self.rise_rem * self.rise_mul);
            self.decay_env = flush(self.decay_env * self.decay_mul);
            let raw = rng.bipolar();
            let scrape = self.scrape_lp.low(
                self.scrape_hp.high(raw, self.scrape_hp_coef),
                self.scrape_lp_coef,
            );
            let out = self.chirp_gain * env * (0.42 * sin_turn(self.phase) + 0.58 * scrape);
            if self.chirp_left == 0 {
                self.scrape_hp = OnePole::default();
                self.scrape_lp = OnePole::default();
                self.h = 0.0;
                self.rise_rem = 0.0;
                self.decay_env = 0.0;
            }
            out
        } else {
            0.0
        };

        let buzz = if self.buzz_left > 0 {
            self.buzz_left = self.buzz_left.saturating_sub(1);
            let q = (first - (0.12 - 0.045 * self.b0)).max(0.0);
            let z = q * q / (0.06 + q);
            let hp = self.buzz_hp.high(z, self.buzz_hp_coef);
            let lp = self.buzz_lp.low(hp, self.buzz_lp_coef);
            let out = 0.036 * self.b0 * self.buzz_env * lp;
            self.buzz_env = flush(self.buzz_env * self.buzz_mul);
            if self.buzz_left == 0 {
                self.buzz_hp = OnePole::default();
                self.buzz_lp = OnePole::default();
                self.buzz_env = 0.0;
            }
            out
        } else {
            0.0
        };

        (chirp, buzz)
    }

    /// Combined contact sample added ahead of pickup electrical filtering.
    #[inline]
    fn tick(&mut self, first: f32, sr: f32, rng: &mut Rng) -> f32 {
        let (chirp, buzz) = self.tick_parts(first, sr, rng);
        chirp + buzz
    }
}

/// Normalize explicit pickup excitation energy via rotating complex phasors for partials `1..=24`.
#[allow(clippy::too_many_arguments)]
fn explicit_pickup_scale(
    spec: &PickupSpec,
    taps: &[(f32, f32)],
    hz: f32,
    period: f32,
    max_tap: f32,
    width_secs: f32,
    corner: f32,
    place: f32,
    sr: f32,
    loudness: f32,
) -> f32 {
    let w1 = std::f64::consts::TAU * hz as f64 / sr as f64;
    let (s1, c1) = (-w1).sin_cos();
    let step1 = (c1, s1);

    // Precompute per-tap fractional weights and base rotation steps once per note.
    let mut tap_q = [0.0f64; MAX_TAPS];
    let mut step_j = [(1.0f64, 0.0f64); MAX_TAPS];
    let mut rot_j = [(1.0f64, 0.0f64); MAX_TAPS];
    for (k, &(u, _)) in taps.iter().enumerate() {
        let dly = (period * u).clamp(0.0, max_tap);
        let j = dly as usize;
        tap_q[k] = (dly - j as f32) as f64;
        let (sj, cj) = (-w1 * j as f64).sin_cos();
        step_j[k] = (cj, sj);
    }

    let hp_a = spec.hp_coef(sr) as f64;
    let hp_r = 1.0 - hp_a;
    let fc = spec.fc.clamp(5.0, 0.42 * sr) as f64;
    let tan_fc = (std::f64::consts::PI * fc / sr as f64).tan();
    let inv_q = 1.0 / (spec.q.max(0.05) as f64);
    let nyq_limit = 0.45 * sr;

    let mut rot1 = (1.0f64, 0.0f64);
    let mut e_pickup = 0.0f64;
    let mut e_unity = 0.0f64;

    for n in 1..=24usize {
        let f = n as f32 * hz;
        if f >= nyq_limit {
            break;
        }
        rot1 = cmul(rot1, step1);

        // Sum complex tap responses using exact linear-interpolation delay weights.
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (k, &(_, wt)) in taps.iter().enumerate() {
            rot_j[k] = cmul(rot_j[k], step_j[k]);
            let q = tap_q[k];
            let interp = (1.0 - q + q * rot1.0, q * rot1.1);
            let y = cmul(rot_j[k], interp);
            let w = wt as f64;
            re += w * y.0;
            im += w * y.1;
        }
        let h_tap_sq = re * re + im * im;

        // Exact squared magnitude of the one-pole pickup high-pass filter.
        let h_hp_sq = if spec.hp_hz > 0.0 {
            let s = (0.5 * n as f64 * w1).sin();
            let s2 = 4.0 * s * s;
            (hp_r * hp_r * s2) / (hp_a * hp_a + hp_r * s2).max(1e-30)
        } else {
            1.0
        };

        // Exact squared magnitude of the bilinear second-order coil low-pass filter.
        let u = (std::f64::consts::PI * f as f64 / sr as f64).tan() / tan_fc;
        let d1 = 1.0 - u * u;
        let d2 = u * inv_q;
        let h_lp_sq = 1.0 / (d1 * d1 + d2 * d2);

        let slope = 1.0 / (1.0 + (f / corner) * (f / corner)).sqrt();
        let comb = 2.0 * (PI * n as f32 * place).sin();
        let base = (pulse_spectrum(f * width_secs) * slope * comb) as f64;
        let base_sq = base * base;
        e_unity += base_sq;
        e_pickup += base_sq * h_tap_sq * h_hp_sq * h_lp_sq;
    }

    let raw = loudness * gain_of(spec.trim_db) / (0.5 * e_pickup as f32).sqrt().max(0.12);
    let unity = loudness / (0.5 * e_unity as f32).sqrt().max(0.12);
    raw.min(3.5 * unity)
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
    /// Dedicated mono bridge low-shelf attenuation feeding open strings on enhanced paths.
    bridge_pole: OnePole,
    bridge_coef: f32,
    enhanced: bool,
    open: Halo,
    along: f32,
    ringing: bool,
}

/// Seconds an open string rings along under a player's loosely resting hands.
const ALONG_SECS: f32 = 2.0;

impl Wood {
    fn new(p: &PluckedParams, sr: f32) -> Self {
        let sr = sane_sr(sr);
        let amount = unit(p.body);
        let m = unit(p.palm_mute);
        let enhanced = is_enhanced(p);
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
        let ring_secs = if enhanced {
            ALONG_SECS * (1.0 - 0.88 * m)
        } else {
            ALONG_SECS
        };
        for i in 0..strings.len() {
            open.let_ring(i, ring_secs);
        }
        // Players rest their hands on the bass strings they do not play.
        let base = if bass { 0.03 } else { 0.06 + 0.2 * amount };
        let along = if enhanced {
            let couple = match p.pickup {
                PickupKind::Auto => 1.0,
                PickupKind::Piezo => 1.12,
                _ => 0.82,
            };
            let mute_keep = 1.0 - 0.93 * m;
            base * couple * mute_keep * mute_keep
        } else {
            base
        };
        Self {
            body: build(scale),
            dry: dry * scale,
            still: Default::default(),
            still_coef: OnePole::coef(sr, 14.0),
            bridge_pole: OnePole::default(),
            bridge_coef: OnePole::coef(sr, 85.0),
            enhanced,
            open,
            along,
            ringing: false,
        }
    }
}

impl Body for Wood {
    fn strike(&mut self, _key: f32, _vel: f32, _seed: u32) {
        self.ringing = true;
    }

    fn process(&mut self, _tone: f32, _sustain: f32, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if n == 0 {
            return;
        }
        for (a, b) in l[..n].iter_mut().zip(&mut r[..n]) {
            *a = self.still[0].high(*a, self.still_coef);
            *b = self.still[1].high(*b, self.still_coef);
            let bridge = 0.5 * (*a + *b);
            let drive = if self.enhanced {
                bridge - 0.35 * self.bridge_pole.low(bridge, self.bridge_coef)
            } else {
                bridge
            };
            let open = self.open.tick(drive);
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
        self.bridge_pole = OnePole::default();
        self.ringing = false;
    }
}

/// Offline measurement probes exposing internal stages for integration tests without hot-path hooks.
#[doc(hidden)]
pub mod probe {
    use super::*;

    /// Return `(fc, q, hp_hz)` for an explicit pickup, or `None` for `Auto`.
    pub fn pickup_electrical_params(pickup: PickupKind) -> Option<(f32, f32, f32)> {
        pickup_spec(pickup).map(|s| (s.fc, s.q, s.hp_hz))
    }

    /// Return the exact spatial tap list `(period_fraction, weight)` for an explicit pickup.
    pub fn pickup_spatial_taps(pickup: PickupKind) -> Vec<(f32, f32)> {
        match pickup_spec(pickup) {
            Some(spec) => {
                let (taps, count) = spec.spatial_taps();
                taps[..count].to_vec()
            }
            None => Vec::new(),
        }
    }

    /// Drive a unit impulse through the exact production pickup electrical HP + coil SVF chain.
    pub fn electrical_impulse_response(pickup: PickupKind, sr: f32, frames: usize) -> Vec<f32> {
        let sr = sane_sr(sr);
        let Some(spec) = pickup_spec(pickup) else {
            return Vec::new();
        };
        let hp_coef = spec.hp_coef(sr);
        let coil_coef = spec.coil_coef(sr);
        let mut hp = OnePole::default();
        let mut coil = Svf::default();
        let mut out = vec![0.0f32; frames];
        for (i, slot) in out.iter_mut().enumerate() {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let y = hp.high(x, hp_coef);
            *slot = coil.tick(&coil_coef, y).low;
        }
        out
    }

    /// Feed a raw signal directly into a production `Line` and evaluate `sense_line` at `period`.
    pub fn spatial_read_signal(
        pickup: PickupKind,
        sr: f32,
        period: f32,
        signal: &[f32],
    ) -> Vec<f32> {
        let sr = sane_sr(sr);
        let Some(spec) = pickup_spec(pickup) else {
            return Vec::new();
        };
        let (taps, count) = spec.spatial_taps();
        let longest = ((period.max(sr / key_hz(LOWEST_KEY))) as usize) + 8;
        let mut line = Line::new(longest);
        let mut out = vec![0.0f32; signal.len()];
        for (at, (&x, y)) in signal.iter().zip(out.iter_mut()).enumerate() {
            let idx = at & line.mask;
            line.buf[idx] = x;
            if idx < REPEAT {
                line.buf[line.mask + 1 + idx] = x;
            }
            *y = sense_line(&line, at, period, &taps[..count]);
        }
        out
    }

    /// Render the isolated primary waveguide plane before pickup, noise and bridge return, and
    /// return `(samples, 1/ring_0 + mute_rate)` for muted-pitch decay compensation.
    pub fn isolated_primary_plane(
        p: &PluckedParams,
        tone: f32,
        sustain: f32,
        key: f32,
        vel: f32,
        sr: f32,
        secs: f32,
    ) -> (Vec<f32>, f32) {
        let sr = sane_sr(sr);
        let mut voice = PluckedVoice::new(sr);
        voice.start(p, key, vel, 0x9E37_79B9);
        let mat = material(p);
        let enhanced = is_enhanced(p);
        let stretch = (4.0 * (unit(sustain) - 0.5)).exp2();
        let release_secs = mat.release_secs * stretch;
        let m = unit(p.palm_mute);
        let decay = or(p.decay_secs, 5.0).clamp(0.05, 60.0) * stretch;
        let ring = (decay * (-(voice.key - 57.0) / 30.0).exp2()).clamp(1e-4, 60.0);
        let ring0 = ring * 0.85;
        let mute_rate = 3.6 * m * m.sqrt();
        // Keep expression neutral to isolate the primary string.
        let mods = VoiceMods {
            expr: 1.0,
            expr_end: 1.0,
            key: voice.key,
            key_end: voice.key,
            tone,
            sustain,
        };
        let frames = (secs * sr).round() as usize;
        let mut out = vec![0.0f32; frames];
        for chunk in out.chunks_mut(crate::MAX_BLOCK) {
            let n = chunk.len();
            let block_secs = n as f32 / sr;
            voice.stretch *= (-block_secs / 0.06).exp();
            if enhanced {
                voice.palm_sharp *= (-block_secs / 0.022).exp();
            }
            let target = if enhanced {
                voice.settings_enhanced(p, &mods, &mat, stretch, release_secs)
            } else {
                voice.settings(p, &mods, &mat, stretch, release_secs)
            };
            if voice.fresh {
                voice.now = target;
                voice.pluck = Pluck::new(
                    p,
                    &mat,
                    unit(tone),
                    voice.vel,
                    voice.key,
                    sr,
                    (voice.lines[0].mask - 2) as f32,
                    &mut voice.rng,
                );
                voice.fresh = false;
            }
            let step = voice.now.step_towards(&target, n);
            for slot in chunk.iter_mut() {
                voice.now.advance(&step);
                let hit = voice.pluck.tick(&mut voice.rng);
                let s = &voice.now;
                *slot = voice.lines[0].tick(voice.at, hit, s, 0, voice.stiff);
                voice.at = voice.at.wrapping_add(1);
            }
            if enhanced {
                voice.now = target;
            }
            voice.pluck.rest();
        }
        (out, 1.0 / ring0 + mute_rate)
    }

    /// Measure total fret-buzz energy produced over 100 ms by the production `Contact` readout.
    pub fn fret_buzz_energy(
        p: &PluckedParams,
        tone: f32,
        sustain: f32,
        key: f32,
        vel: f32,
        sr: f32,
    ) -> f32 {
        let sr = sane_sr(sr);
        let mut voice = PluckedVoice::new(sr);
        voice.start(p, key, vel, 0x9E37_79B9);
        let mat = material(p);
        let enhanced = is_enhanced(p);
        let stretch = (4.0 * (unit(sustain) - 0.5)).exp2();
        let release_secs = mat.release_secs * stretch;
        // Keep expression neutral so the probe measures only fret buzz.
        let mods = VoiceMods {
            expr: 1.0,
            expr_end: 1.0,
            key: voice.key,
            key_end: voice.key,
            tone,
            sustain,
        };
        let frames = (0.10 * sr).round() as usize;
        let mut energy = 0.0f64;
        let mut done = 0usize;
        while done < frames {
            let n = crate::MAX_BLOCK.min(frames - done);
            let block_secs = n as f32 / sr;
            voice.stretch *= (-block_secs / 0.06).exp();
            if enhanced {
                voice.palm_sharp *= (-block_secs / 0.022).exp();
            }
            let target = if enhanced {
                voice.settings_enhanced(p, &mods, &mat, stretch, release_secs)
            } else {
                voice.settings(p, &mods, &mat, stretch, release_secs)
            };
            if voice.fresh {
                voice.now = target;
                voice.pluck = Pluck::new(
                    p,
                    &mat,
                    unit(tone),
                    voice.vel,
                    voice.key,
                    sr,
                    (voice.lines[0].mask - 2) as f32,
                    &mut voice.rng,
                );
                voice.fresh = false;
            }
            let step = voice.now.step_towards(&target, n);
            for _ in 0..n {
                voice.now.advance(&step);
                let hit = voice.pluck.tick(&mut voice.rng);
                let s = &voice.now;
                let first = voice.lines[0].tick(voice.at, hit, s, 0, voice.stiff);
                let (_, buzz) = voice.contact.tick_parts(first, sr, &mut voice.contact_rng);
                energy += (buzz as f64) * (buzz as f64);
                voice.at = voice.at.wrapping_add(1);
            }
            if enhanced {
                voice.now = target;
            }
            voice.pluck.rest();
            done += n;
        }
        energy as f32
    }
}
