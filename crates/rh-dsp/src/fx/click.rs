//! Metronome: a small wooden block, struck higher and harder on the first beat of the bar.

use super::parts::{flush, sin_turn, OnePole, Phase};

/// Partials of the block as `(ratio, level, seconds to fade by 60 dB)`.
const PARTIALS: [(f32, f32, f32); 3] = [(1.0, 0.62, 0.11), (2.42, 0.26, 0.05), (4.1, 0.12, 0.025)];
const HZ: f32 = 760.0;
const ACCENT_HZ: f32 = 1_140.0;

/// Metronome voice: warm woodblock, higher on the bar.
pub struct Click {
    /// Two, so a new hit never cuts the previous one short.
    hits: [Hit; 2],
    next: usize,
    sample_rate: f32,
    gain: Option<f32>,
}

#[derive(Clone, Copy, Default)]
struct Hit {
    phase: [Phase; 3],
    level: [f32; 3],
    fall: [f32; 3],
    turns: f32,
    /// The skin of the block gives way at first: pitch starts high and settles.
    give: f32,
    give_fall: f32,
    /// The tap of the stick.
    knock: f32,
    knock_fall: f32,
    knock_low: f32,
    knock_coef: f32,
    noise: u32,
    rise: f32,
    rise_step: f32,
}

impl Click {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            hits: Default::default(),
            next: 0,
            sample_rate,
            gain: None,
        }
    }

    pub fn trigger(&mut self, accent: bool) {
        let sr = self.sample_rate;
        let fall = |secs: f32| 0.001f32.powf(1.0 / (secs * sr));
        let force = if accent { 0.8 } else { 0.5 };
        self.hits[self.next] = Hit {
            phase: Default::default(),
            level: PARTIALS.map(|p| p.1 * force),
            fall: PARTIALS.map(|p| fall(p.2)),
            turns: if accent { ACCENT_HZ } else { HZ } / sr,
            give: 0.07,
            give_fall: fall(0.02),
            knock: 0.35 * force,
            knock_fall: fall(0.008),
            knock_low: 0.0,
            knock_coef: OnePole::coef(sr, 2_600.0),
            noise: 0x2F6E_2B1D,
            rise: 0.0,
            rise_step: 1.0 / (0.0004 * sr),
        };
        self.next = (self.next + 1) % self.hits.len();
    }

    /// Mix into `l` and `r`. Changes of `gain` are ramped over the block.
    pub fn render_add(&mut self, l: &mut [f32], r: &mut [f32], gain: f32) {
        let gain = if gain.is_finite() { gain } else { 0.0 };
        let from = self.gain.replace(gain).unwrap_or(gain);
        if l.is_empty() || self.hits.iter().all(|h| !h.sounding()) {
            return;
        }
        let step = (gain - from) / l.len() as f32;
        let mut now = from;
        for (a, b) in l.iter_mut().zip(r) {
            now += step;
            let x: f32 = self.hits.iter_mut().map(Hit::tick).sum::<f32>() * now;
            *a += x;
            *b += x;
        }
    }
}

impl Hit {
    #[inline]
    fn sounding(&self) -> bool {
        self.level[0] > 1e-5
    }

    #[inline]
    fn tick(&mut self) -> f32 {
        if !self.sounding() {
            return 0.0;
        }
        self.rise = (self.rise + self.rise_step).min(1.0);
        self.give *= self.give_fall;
        let turns = self.turns * (1.0 + self.give);
        let mut y = 0.0;
        for (i, (ratio, ..)) in PARTIALS.iter().enumerate() {
            y += sin_turn(self.phase[i].step(turns * ratio)) * self.level[i];
            self.level[i] *= self.fall[i];
        }
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        let white = self.noise as i32 as f32 * (1.0 / 2_147_483_648.0);
        self.knock_low += (white - self.knock_low) * self.knock_coef;
        y += self.knock_low * self.knock;
        self.knock = flush(self.knock * self.knock_fall);
        y * self.rise
    }
}
