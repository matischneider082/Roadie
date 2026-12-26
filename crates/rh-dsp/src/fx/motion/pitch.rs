//! Pitch-only vibrato and opposing stereo detunes share a short pair of delay lines.

use super::Modulator;
use crate::fx::{
    grains,
    parts::{sin_turn, Line, Phase},
};

pub struct Pitch {
    lines: [Line; 2],
    phase: Phase,
    rate: f32,
    double: bool,
}

impl Pitch {
    /// Reserve both detune sweeps up front to avoid growing the lines during play.
    pub fn new(rate: f32, double: bool) -> Self {
        Self {
            lines: std::array::from_fn(|_| Line::new((0.035 * rate).ceil() as usize)),
            phase: Phase::default(),
            rate,
            double,
        }
    }

    /// Convert 7–14 cents to a read speed over 24 ms, or sweep vibrato at 3.5–6.5 Hz.
    fn turns(&self, amount: f32) -> f32 {
        if self.double {
            (7.0 + 7.0 * amount) * std::f32::consts::LN_2 / (1200.0 * 0.024 * self.rate)
        } else {
            (3.5 + 3.0 * amount) / self.rate
        }
    }
}

impl Modulator for Pitch {
    /// Move both channels together for true vibrato, or add two independent detuned copies.
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        // Advance one clock so both channels stay locked during automation.
        let phase = self.phase.step(self.turns(amount));
        self.lines[0].push(l);
        self.lines[1].push(r);
        if !self.double {
            // Leave the dry path out to avoid comb filtering.
            let delay = self.rate * (0.002 + 0.001 * amount * sin_turn(phase));
            return (self.lines[0].read(delay), self.lines[1].read(delay));
        }
        // Balance the dry center against the power of the windowed copies.
        let span = 0.024 * self.rate;
        let left = grains(phase, 0.032 * self.rate, -span, |d| self.lines[0].read(d));
        let right = grains(phase, 0.010 * self.rate, span, |d| self.lines[1].read(d));
        let wet = 0.65 * amount;
        let gain = (1.0 + 0.75 * wet * wet).sqrt().recip();
        ((l + wet * left) * gain, (r + wet * right) * gain)
    }

    /// Erase old copies before a silent pedal is re-engaged.
    fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
    }

    /// Keep the pitch sweep running between notes without processing silence.
    fn skip(&mut self, frames: usize, amount: f32) {
        self.phase.step(self.turns(amount) * frames as f32);
    }
}
