//! Flanger: a copy so close behind the sound that both cancel at evenly spaced pitches, a comb that
//! sweeps up and down like a jet passing. Feeding the result back sharpens its teeth.

use super::Modulator;
use crate::fx::parts::{flush, sin_turn, soft, Line, OnePole, Phase};

/// Shortest delay in milliseconds, where the lowest gap is near 2 kHz.
const NEAR_MS: f32 = 0.24;
/// How far the right side trails the left, in turns.
const SPREAD: f32 = 0.2;

pub struct Flanger {
    phase: Phase,
    sides: [Side; 2],
    /// Lows stay out of the comb, which would hollow them out.
    low_cut: f32,
    high_cut: f32,
    per_ms: f32,
    per_hz: f32,
}

struct Side {
    line: Line,
    low: OnePole,
    top: OnePole,
    last: f32,
}

impl Flanger {
    pub fn new(sample_rate: f32) -> Self {
        let per_ms = sample_rate / 1000.0;
        Self {
            phase: Phase::default(),
            sides: [(); 2].map(|_| Side {
                line: Line::new((9.0 * per_ms) as usize),
                low: OnePole::default(),
                top: OnePole::default(),
                last: 0.0,
            }),
            low_cut: OnePole::coef(sample_rate, 130.0),
            high_cut: OnePole::coef(sample_rate, 9_000.0),
            per_ms,
            per_hz: 1.0 / sample_rate,
        }
    }

    fn turns(&self, amount: f32) -> f32 {
        (0.07 + 0.12 * amount + 0.35 * amount * amount) * self.per_hz
    }
}

impl Modulator for Flanger {
    #[inline]
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        let phase = self.phase.step(self.turns(amount));
        // Even steps for the ear: the delay moves by octaves, further the more is asked for.
        let octaves = 1.8 + 2.5 * amount;
        let back = 0.3 + 0.45 * amount;
        let wet = 0.95 * amount * (2.0 - amount);
        // Average power of a comb with feedback.
        let level = 1.0 / (1.0 + wet * wet / (1.0 - back * back)).sqrt();
        let (low_cut, high_cut, per_ms) = (self.low_cut, self.high_cut, self.per_ms);
        let side = |s: &mut Side, x: f32, phase: f32| {
            let ms = NEAR_MS * (octaves * (0.5 - 0.5 * sin_turn(phase + 0.25))).exp2();
            let input = s.low.high(x, low_cut) + back * soft(s.last);
            s.line.push(flush(input));
            s.last = s.top.low(s.line.read(ms * per_ms), high_cut);
            (x + wet * s.last) * level
        };
        let [a, b] = &mut self.sides;
        (side(a, l, phase), side(b, r, phase + SPREAD))
    }

    fn clear(&mut self) {
        for s in &mut self.sides {
            s.line.clear();
            (s.low, s.top, s.last) = (OnePole::default(), OnePole::default(), 0.0);
        }
    }

    fn skip(&mut self, frames: usize, amount: f32) {
        self.phase.step(self.turns(amount) * frames as f32);
    }
}
