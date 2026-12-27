//! Tonewheel organ with nine drawbars.
//!
//! Each drawbar adds one sine tone at a fixed interval above the key. As on the real instrument the
//! intervals come from the equal-tempered wheels (so the fifths are a hair narrow), and tones that
//! would fall off either end of the row of wheels fold back by an octave.
//!
//! A key closes nine contacts, never quite at the same moment. That stagger, plus a puff of noise,
//! is the key click. The rotating speaker is a separate effect.
//!
//! The instrument is a big machine and sounds like one. Every wheel has its own level, the high
//! drawbars fade towards the top of the keyboard, neighbouring wheels leak into each other, and the
//! more keys are held, the less each of them gets ([`Generator`]).

use super::grand::{pitch_range, rotation, sane, LowPass, Noise, Puff, Quad, LANES, SILENCE};
use crate::bank::{key_hz, Body, VoiceCore, VoiceMods};
use crate::body::quirk;
use crate::fx::parts::ease;
use rh_model::OrganParams;
use std::f32::consts::{PI, TAU};

const CHUNK: usize = 16;
const QUADS: usize = 4;
const TONES: usize = QUADS * LANES;
const DRAWBARS: usize = 9;
/// Slots after the drawbars: two percussion tones, then leakage from neighbouring wheels.
const PERCUSSION: usize = DRAWBARS;
const LEAKS: usize = PERCUSSION + 2;
/// Semitones above the key for 16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1'.
const INTERVALS: [f32; DRAWBARS] = [-12.0, 7.0, 0.0, 12.0, 19.0, 24.0, 28.0, 31.0, 36.0];
/// The neighbours that bleed through, in semitones, chosen to stay clear of audible beating.
const LEAK_INTERVALS: [f32; TONES - LEAKS] = [-24.0, 5.0, 14.0, 26.0, 33.0];
const LOWEST_WHEEL: f32 = 34.0;
const HIGHEST_WHEEL: f32 = 5920.0;
/// Peak of the loudest single note.
const LEVEL: f32 = 0.18;
/// The swell pedal rolls off the upper drawbars first as it closes.
const SWELL_OCTAVES: f32 = 1.2;

pub struct OrganVoice {
    sr: f32,
    sin: [Quad; QUADS],
    cos: [Quad; QUADS],
    turn_cos: [Quad; QUADS],
    turn_sin: [Quad; QUADS],
    ratio: [Quad; QUADS],
    /// Loudness each tone is heading for, and has now.
    level: [Quad; QUADS],
    /// Zero for tones above Nyquist so they mute cleanly without forgetting their drawbar level.
    live: [Quad; QUADS],
    now: [Quad; QUADS],
    /// Frames until each contact closes.
    wait: [Quad; QUADS],
    /// How quickly a contact comes up, per second.
    rise: f32,
    tuned: f32,
    tone: LowPass,
    click: Puff,
    seed: u32,
    released: bool,
}

/// How strong a wheel is that plays `hz`, linear: up to 1.5 dB more or less, the same whichever key
/// and drawbar ask for it, and a little less the smaller the wheel.
fn wheel(hz: f32) -> f32 {
    const WHEEL: u32 = 51;
    let key = 69.0 + 12.0 * (hz / 440.0).log2();
    let own = (0.25 * quirk(key, WHEEL)).exp2();
    own / (1.0 + (hz / 4500.0).powi(2))
}

/// The resistors in the keyboard even out the drawbars: mutations and high octaves are taken back
/// on high keys, where they would scream, and the lowest tone on low keys, where it would rumble.
fn taper(drawbar: usize, key: f32) -> f32 {
    let up = ((key - 60.0) / 36.0).clamp(-1.0, 1.0);
    let db = match drawbar {
        0 | 1 => 2.5 * up.min(0.0),
        2 | 3 => 0.0,
        _ => -3.5 * up.max(0.0) - 1.0 * up.min(0.0),
    };
    10f32.powf(db / 20.0)
}

/// Move a tone by octaves until some wheel can play it.
fn fold(mut hz: f32) -> f32 {
    // The bounds are far more than an octave apart, so this ends after a few steps.
    while hz < LOWEST_WHEEL {
        hz *= 2.0;
    }
    while hz > HIGHEST_WHEEL {
        hz *= 0.5;
    }
    hz
}

/// Drawbar marks are 3 dB apart; 0 is off.
fn drawbar_gain(mark: u8) -> f32 {
    match mark.min(8) {
        0 => 0.0,
        m => 10f32.powf((m as f32 - 8.0) * 3.0 / 20.0),
    }
}

/// How far levels move in one chunk.
struct Pace {
    /// Share of the remaining way up that a closed contact covers.
    rise: f32,
    /// What is left of a released tone, and of the percussion.
    fall: f32,
    ping: f32,
}

impl OrganVoice {
    fn pace(&self, frames: usize, release: f32) -> Pace {
        let secs = frames as f32 / self.sr;
        Pace {
            rise: 1.0 - (-secs * self.rise).exp(),
            fall: (-secs * release).exp(),
            ping: (-secs * 9.0).exp(),
        }
    }

    fn retune(&mut self, f0: f32) {
        if self.tuned != f0 {
            self.tuned = f0;
            let turn = TAU * f0 / self.sr;
            for q in 0..QUADS {
                let mut angle = [0.0; LANES];
                for (i, (a, ratio)) in angle.iter_mut().zip(self.ratio[q]).enumerate() {
                    let w = turn * ratio;
                    // Mute tones near/above Nyquist instead of parking them at the top frequency.
                    self.live[q][i] = if w > 2.8 { 0.0 } else { 1.0 };
                    *a = w.min(2.8);
                }
                (self.turn_cos[q], self.turn_sin[q]) = rotation(&angle);
            }
        }
    }

    fn set_tone(&mut self, index: usize, ratio: f32, level: f32, wait_ms: f32) {
        let (q, i) = (index / LANES, index % LANES);
        self.ratio[q][i] = ratio;
        self.level[q][i] = level;
        self.wait[q][i] = wait_ms * 0.001 * self.sr;
    }

    /// Move every contact on by `n` frames and return the levels to glide to.
    fn contacts(&mut self, n: usize, pace: &Pace) -> [Quad; QUADS] {
        let Pace { rise, fall, ping } = *pace;
        let mut target = self.now;
        for (q, quad) in target.iter_mut().enumerate() {
            for (i, now) in quad.iter_mut().enumerate() {
                if self.released {
                    *now *= fall;
                } else if self.wait[q][i] > 0.0 {
                    self.wait[q][i] -= n as f32;
                } else {
                    *now += (self.level[q][i] * self.live[q][i] - *now) * rise;
                }
                let index = q * LANES + i;
                if (PERCUSSION..LEAKS).contains(&index) {
                    self.level[q][i] *= ping;
                }
                if now.abs() < SILENCE * 0.01 {
                    *now = 0.0;
                }
            }
        }
        target
    }

    #[inline]
    fn spin(&mut self, target: &[Quad; QUADS], out: &mut [f32]) {
        let mut sums = [[0.0; LANES]; CHUNK];
        let per_step = 1.0 / out.len() as f32;
        for q in 0..QUADS {
            let (mut s, mut c, mut amp) = (self.sin[q], self.cos[q], self.now[q]);
            let mut step = [0.0; LANES];
            for i in 0..LANES {
                step[i] = (target[q][i] - amp[i]) * per_step;
            }
            for sum in &mut sums[..out.len()] {
                for i in 0..LANES {
                    let next = s[i] * self.turn_cos[q][i] + c[i] * self.turn_sin[q][i];
                    c[i] = c[i] * self.turn_cos[q][i] - s[i] * self.turn_sin[q][i];
                    s[i] = next;
                    amp[i] += step[i];
                    sum[i] += next * amp[i];
                }
            }
            // Pull the oscillators back to unit length so they never drift.
            for i in 0..LANES {
                let fix = 1.5 - 0.5 * (s[i] * s[i] + c[i] * c[i]);
                self.sin[q][i] = s[i] * fix;
                self.cos[q][i] = c[i] * fix;
            }
        }
        for (y, sum) in out.iter_mut().zip(&sums) {
            *y = sum.iter().sum();
        }
        self.now = *target;
    }
}

impl VoiceCore for OrganVoice {
    type Params = OrganParams;

    fn body(_p: &OrganParams, sr: f32) -> Option<Box<dyn Body>> {
        Some(Box::new(Generator {
            held: 0,
            level: 1.0,
            ease: ease(sr, 0.025),
        }))
    }

    fn new(sr: f32) -> Self {
        Self {
            sr,
            sin: [[0.0; LANES]; QUADS],
            cos: [[1.0; LANES]; QUADS],
            turn_cos: [[1.0; LANES]; QUADS],
            turn_sin: [[0.0; LANES]; QUADS],
            ratio: [[1.0; LANES]; QUADS],
            level: [[0.0; LANES]; QUADS],
            live: [[1.0; LANES]; QUADS],
            now: [[0.0; LANES]; QUADS],
            wait: [[0.0; LANES]; QUADS],
            rise: 100.0,
            tuned: f32::NAN,
            tone: LowPass::default(),
            click: Puff::new(),
            seed: 1,
            released: false,
        }
    }

    fn start(&mut self, p: &OrganParams, key: f32, vel: f32, seed: u32) {
        let key = sane(key, 0.0, 127.0);
        let vel = sane(vel, 0.0, 1.0);
        self.seed = seed;
        let click = sane(p.click, 0.0, 1.0);
        let percussion = sane(p.percussion, 0.0, 1.0);
        let attack_ms = sane(p.attack_ms, 0.5, 4000.0);
        let mut vary = Noise::new(seed);
        let f0 = key_hz(key);
        let ratio = |semis: f32| fold(f0 * (semis / 12.0).exp2()) / f0;

        let gains = p.drawbars.map(drawbar_gain);
        let (sum, power) = gains
            .iter()
            .fold((0.0, 0.0), |(s, p), g| (s + g, p + g * g));
        // More drawbars sound fuller and a little louder, but never run away.
        let full = (0.45 * sum + 0.55 * f32::sqrt(power)).max(1.0).powf(0.85);
        // An organ has no touch response. A little is kept so soft picking stays soft.
        let loud = LEVEL * (0.45 + 0.55 * vel) / full;

        // Contacts close a few milliseconds apart; the further apart, the more of a click it makes.
        let stagger = (0.4 + 2.6 * click).min(attack_ms);
        for (i, (semis, gain)) in INTERVALS.into_iter().zip(gains).enumerate() {
            let r = ratio(semis);
            self.set_tone(
                i,
                r,
                gain * loud * wheel(r * f0) * taper(i, key),
                stagger * (0.5 + 0.5 * vary.next()),
            );
        }
        let ping = 0.8 * percussion * LEVEL * (0.6 + 0.4 * vel);
        self.set_tone(PERCUSSION, ratio(12.0), 0.35 * ping, 0.0);
        self.set_tone(PERCUSSION + 1, ratio(19.0), ping, 0.0);
        for (i, semis) in LEAK_INTERVALS.into_iter().enumerate() {
            // Some wheels leak four times as much as others.
            let leak = 0.0032 * quirk(key + semis, 52).exp2();
            self.set_tone(LEAKS + i, ratio(semis), leak * loud, 0.0);
        }

        self.rise = 2500.0 / attack_ms;
        // The wheels are already spinning, so tones start anywhere in their cycle. Tones that share
        // a wheel share its position, or they could cancel out.
        for index in 0..TONES {
            let ratio = self.ratio[index / LANES][index % LANES];
            let shared = (0..index).find(|i| self.ratio[i / LANES][i % LANES] == ratio);
            let (sin, cos) = match shared {
                Some(i) => (
                    self.sin[i / LANES][i % LANES],
                    self.cos[i / LANES][i % LANES],
                ),
                None => (PI * vary.next()).sin_cos(),
            };
            self.sin[index / LANES][index % LANES] = sin;
            self.cos[index / LANES][index % LANES] = cos;
        }
        self.now = [[0.0; LANES]; QUADS];
        self.tone.clear();
        self.click.clear();
        let soften = (8.0 / attack_ms).min(1.0);
        self.click
            .fire(self.sr, seed, 0.9 * LEVEL * click * soften, 2600.0, 0.0035);
        self.tuned = f32::NAN;
        self.released = false;
    }

    fn release(&mut self, p: &OrganParams, _m: &VoiceMods) {
        self.released = true;
        self.click.fire(
            self.sr,
            self.seed ^ 0x5bd1_e995,
            0.12 * LEVEL * sane(p.click, 0.0, 1.0),
            1800.0,
            0.003,
        );
    }

    /// Play the wheels through a tone filter that follows the swell pedal as the note sounds.
    fn render(&mut self, _p: &OrganParams, m: &VoiceMods, l: &mut [f32], r: &mut [f32]) -> bool {
        let frames = l.len().min(r.len());
        if frames == 0 {
            return true;
        }
        let (from, to) = pitch_range(m);
        // 12 ms when tight, 60 ms in the middle, a third of a second at full Sustain.
        let release = 3.5 / (0.012 * (4.7 * sane(m.sustain, 0.0, 1.0)).exp2());
        // Precompute tone cutoff so each chunk only applies the interpolated swell pedal curve.
        let base_cutoff = 1400.0 * (3.6 * sane(m.tone, 0.0, 1.0)).exp2();

        let mut raw = [0.0; CHUNK];
        let mut pace = self.pace(CHUNK, release);
        for start in (0..frames).step_by(CHUNK) {
            let n = CHUNK.min(frames - start);
            let middle = (start as f32 + 0.5 * n as f32) / frames as f32;
            self.retune(from + (to - from) * middle);
            // Update swell cutoff per chunk so block size does not coarsen expression sweeps.
            let swell = (SWELL_OCTAVES * (m.expr_at(middle) - 1.0)).exp2();
            self.tone.set(base_cutoff * swell, self.sr);
            if n < CHUNK {
                pace = self.pace(n, release);
            }
            let target = self.contacts(n, &pace);
            self.spin(&target, &mut raw[..n]);
            for (i, x) in raw[..n].iter().enumerate() {
                let click = if self.click.is_silent() {
                    0.0
                } else {
                    self.click.tick()
                };
                let y = self.tone.tick(x + click);
                l[start + i] = y;
                r[start + i] = y;
            }
        }
        self.click.settle();
        let sounding = self.now.iter().flatten().any(|a| *a > SILENCE);
        !self.released || sounding || !self.click.is_silent()
    }
}

/// All wheels feed the same thin wires, so every key that joins takes a little from the others.
/// Full chords grow fuller, not louder and louder.
struct Generator {
    held: u8,
    level: f32,
    ease: f32,
}

impl Body for Generator {
    fn strike(&mut self, _key: f32, _vel: f32, _seed: u32) {
        self.held = self.held.saturating_add(1);
    }

    fn lift(&mut self, _key: f32) {
        self.held = self.held.saturating_sub(1);
    }

    fn pedal(&mut self, down: bool) {
        // Keys let go while it was down were not reported, so count anew.
        if !down {
            self.held = 0;
        }
    }

    fn release_all(&mut self) {
        self.held = 0;
    }

    fn process(&mut self, _tone: f32, _sustain: f32, l: &mut [f32], r: &mut [f32]) {
        let others = self.held.saturating_sub(1) as f32;
        let wanted = 1.0 / (1.0 + 0.09 * others).sqrt();
        for (a, b) in l.iter_mut().zip(r) {
            self.level += (wanted - self.level) * self.ease;
            *a *= self.level;
            *b *= self.level;
        }
    }

    fn silent(&self) -> bool {
        true
    }

    fn clear(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_outside_the_wheels_fold_by_octaves() {
        assert_eq!(fold(440.0), 440.0);
        assert_eq!(fold(20.0), 40.0);
        assert_eq!(fold(9000.0), 4500.0);
        assert!((LOWEST_WHEEL..=HIGHEST_WHEEL).contains(&fold(30_000.0)));
    }

    #[test]
    fn drawbar_marks_are_three_decibels_apart() {
        assert_eq!(drawbar_gain(0), 0.0);
        assert_eq!(drawbar_gain(8), 1.0);
        assert!((drawbar_gain(6) - 0.501).abs() < 0.001);
    }

    #[test]
    fn tones_above_nyquist_are_silenced_instead_of_clamped() {
        let mut voice = OrganVoice::new(16_000.0);
        let p = OrganParams {
            drawbars: [0, 0, 8, 0, 0, 0, 0, 0, 0],
            click: 0.0,
            percussion: 0.0,
            ..OrganParams::default()
        };
        voice.start(&p, 108.0, 1.0, 1);
        voice.retune(key_hz(120.0));
        // Fundamental is ~8372 Hz at 16 kHz sr (turn > 2.8), so it must be silenced.
        assert_eq!(voice.live[2 / LANES][2 % LANES], 0.0);
        // Lowering pitch back below Nyquist re-enables the tone.
        voice.retune(key_hz(60.0));
        assert_eq!(voice.live[2 / LANES][2 % LANES], 1.0);
    }
}
