//! Lush stereo chorus: three slowly drifting copies around the untouched sound.

use super::Modulator;
use crate::fx::parts::{sin_turn, Line, OnePole, Phase};

/// Middle delay of each copy in milliseconds. No simple ratios, so their combs never line up.
const BASE_MS: [f32; 3] = [8.3, 12.7, 17.9];

pub struct Chorus {
    left: Line,
    right: Line,
    slow: Phase,
    quick: Phase,
    low: [OnePole; 2],
    top: [OnePole; 2],
    low_cut: f32,
    high_cut: f32,
    per_ms: f32,
    per_hz: f32,
}

impl Chorus {
    pub fn new(sample_rate: f32) -> Self {
        let per_ms = sample_rate / 1000.0;
        let longest = (24.0 * per_ms) as usize;
        Self {
            left: Line::new(longest),
            right: Line::new(longest),
            slow: Phase::default(),
            quick: Phase::default(),
            low: Default::default(),
            top: Default::default(),
            low_cut: OnePole::coef(sample_rate, 170.0),
            high_cut: OnePole::coef(sample_rate, 7_500.0),
            per_ms,
            per_hz: 1.0 / sample_rate,
        }
    }
    fn turns(&self, amount: f32) -> (f32, f32) {
        (
            (0.3 + 0.45 * amount) * self.per_hz,
            (3.1 + 1.6 * amount) * self.per_hz,
        )
    }
}

impl Modulator for Chorus {
    #[inline]
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        let (slow, quick) = self.turns(amount);
        let (slow, quick) = (self.slow.step(slow), self.quick.step(quick));
        // Lows stay out of the copies and therefore solid in the middle.
        let a = self.top[0].low(self.low[0].high(l, self.low_cut), self.high_cut);
        let b = self.top[1].low(self.low[1].high(r, self.low_cut), self.high_cut);
        self.left.push(a);
        self.right.push(b);

        let sway = 0.8 + 2.2 * amount;
        let shimmer = 0.05 + 0.05 * amount;
        let delay = |i: usize| {
            let turn = i as f32 / 3.0;
            (BASE_MS[i] + sway * sin_turn(slow + turn) + shimmer * sin_turn(quick + turn))
                * self.per_ms
        };
        let near = self.left.read(delay(0));
        let far = self.right.read(delay(2));
        let mid = delay(1);
        let mid = 0.5 * (self.left.read(mid) + self.right.read(mid));

        let wet = 0.7 * amount * (2.0 - amount);
        // Three drifting copies add as power, not as amplitude.
        let level = 1.0 / (1.0 + 1.37 * wet * wet).sqrt();
        (
            (l + wet * (near + 0.5 * mid - 0.35 * far)) * level,
            (r + wet * (far + 0.5 * mid - 0.35 * near)) * level,
        )
    }
    fn clear(&mut self) {
        self.left.clear();
        self.right.clear();
        self.low = Default::default();
        self.top = Default::default();
    }
    fn skip(&mut self, frames: usize, amount: f32) {
        let (slow, quick) = self.turns(amount);
        self.slow.step(slow * frames as f32);
        self.quick.step(quick * frames as f32);
    }
}
