//! Volume modulation: mono tremolo like an amp, and the stereo pulse of a suitcase electric piano.

use super::Modulator;
use crate::fx::parts::{sin_turn, Phase};

/// Both sides rise and fall together.
pub struct Tremolo {
    phase: Phase,
    per_hz: f32,
}

impl Tremolo {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            phase: Phase::default(),
            per_hz: 1.0 / sample_rate,
        }
    }
    fn turns(&self, amount: f32) -> f32 {
        (3.2 + 3.4 * amount) * self.per_hz
    }
}

impl Modulator for Tremolo {
    #[inline]
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        let turns = self.turns(amount);
        let wave = sin_turn(self.phase.step(turns));
        let depth = amount * (1.3 - 0.45 * amount);
        // The makeup keeps the average loudness, so depth is heard as movement only.
        let gain = (1.0 - depth * (0.5 + 0.5 * wave)) * (1.0 + depth * (0.42 + 0.22 * depth));
        (l * gain, r * gain)
    }
    fn clear(&mut self) {}
    fn skip(&mut self, frames: usize, amount: f32) {
        self.phase.step(self.turns(amount) * frames as f32);
    }
}

/// Sound swings between the sides at constant power.
pub struct AutoPan {
    phase: Phase,
    per_hz: f32,
}

impl AutoPan {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            phase: Phase::default(),
            per_hz: 1.0 / sample_rate,
        }
    }
    fn turns(&self, amount: f32) -> f32 {
        // A slow sway at first; the shimmer of a stage piano only comes further up.
        (1.9 + 4.6 * amount) * self.per_hz
    }
}

impl Modulator for AutoPan {
    #[inline]
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        let turns = self.turns(amount);
        let s = sin_turn(self.phase.step(turns));
        // Lingers at the sides like the lamps in the original circuit.
        let wave = s * (1.5 - 0.5 * s * s);
        let position = wave * amount * (1.25 - 0.45 * amount);
        // An eighth of a turn is centre; 0.8 of the way out still leaves the far side at -13 dB.
        let angle = (1.0 + position) * 0.125;
        let (near, far) = (sin_turn(angle + 0.25), sin_turn(angle));
        (
            l * near * std::f32::consts::SQRT_2,
            r * far * std::f32::consts::SQRT_2,
        )
    }
    fn clear(&mut self) {}
    fn skip(&mut self, frames: usize, amount: f32) {
        self.phase.step(self.turns(amount) * frames as f32);
    }
}
