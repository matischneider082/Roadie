//! Six-stage phaser: three soft notches drifting up and down, slightly apart left and right.

use super::Modulator;
use crate::fx::parts::{flush, sin_turn, soft, Phase};
use std::f32::consts::PI;

const STAGES: usize = 6;
/// How far the right side trails the left, in turns.
const SPREAD: f32 = 0.18;

pub struct Phaser {
    phase: Phase,
    sides: [Side; 2],
    per_hz: f32,
}

#[derive(Clone, Copy, Default)]
struct Side {
    z: [f32; STAGES],
    last: f32,
}

impl Side {
    /// `a` places the notches; `echo` feeds the result back for a little more voice.
    #[inline]
    fn tick(&mut self, x: f32, a: f32, echo: f32) -> f32 {
        let mut y = x + soft(self.last) * echo;
        for z in &mut self.z {
            let out = a * y + *z;
            *z = flush(y - a * out);
            y = out;
        }
        self.last = y;
        y
    }
}

impl Phaser {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            phase: Phase::default(),
            sides: Default::default(),
            per_hz: 1.0 / sample_rate,
        }
    }
    fn turns(&self, amount: f32) -> f32 {
        (0.16 + 0.24 * amount + 0.6 * amount * amount) * self.per_hz
    }
}

impl Modulator for Phaser {
    #[inline]
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        let phase = self.phase.step(self.turns(amount));
        let octaves = 0.9 + 0.7 * amount;
        // Low amounts blend less of the shifted copy, which makes the notches shallower.
        let wet = amount * (2.0 - amount);
        let level = 1.0 / (1.0 + 0.45 * wet);
        let side = |s: &mut Side, x: f32, phase: f32| {
            let hz = 620.0 * (octaves * sin_turn(phase)).exp2();
            let t = hz * PI * self.per_hz;
            let t = t * (1.0 + t * t * (1.0 / 3.0));
            let shifted = s.tick(x, (t - 1.0) / (t + 1.0), 0.3 * amount);
            (x + wet * shifted) * level
        };
        let [a, b] = &mut self.sides;
        (side(a, l, phase), side(b, r, phase + SPREAD))
    }
    fn clear(&mut self) {
        self.sides = Default::default();
    }
    fn skip(&mut self, frames: usize, amount: f32) {
        self.phase.step(self.turns(amount) * frames as f32);
    }
}
