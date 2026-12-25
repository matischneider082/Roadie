//! Wah that follows the hand: every pluck opens a vowel-like filter, harder ones wider, and it closes
//! as the note fades.
//!
//! It listens to the instrument as it was before the pedals. Behind a distortion everything is
//! equally loud, and there would be nothing left to follow.

use super::Modulator;
use crate::{
    fx::parts::{ease, flush},
    MAX_BLOCK,
};
use std::f32::consts::PI;

/// Where the vowel begins, in hertz, and how many octaves it can open.
const SHUT_HZ: f32 = 330.0;
const OCTAVES: f32 = 2.9;
/// Gain that keeps the loudness of ordinary playing.
const LEVEL: f32 = 0.92;
/// Frames between two looks at the filter; it glides in between.
const STEP: usize = 8;

pub struct Wah {
    /// Loudness of the instrument: quick, and with some of its past so that it does not flutter.
    level: f32,
    fall: f32,
    /// How far each frame of this block opens the filter before the knob has its say, in decibels.
    heard: [f32; MAX_BLOCK],
    at: usize,
    open: f32,
    rise: f32,
    close: f32,
    /// The filter: its place, where that is heading, and two states per side.
    g: f32,
    slide: f32,
    left: usize,
    sides: [[f32; 2]; 2],
    per_hz: f32,
}

impl Wah {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            level: 0.0,
            fall: ease(sample_rate, 0.05),
            heard: [0.0; MAX_BLOCK],
            at: 0,
            open: 0.0,
            rise: ease(sample_rate / STEP as f32, 0.014),
            close: ease(sample_rate / STEP as f32, 0.11),
            g: (PI * SHUT_HZ / sample_rate).tan(),
            slide: 0.0,
            left: 0,
            sides: [[0.0; 2]; 2],
            per_hz: 1.0 / sample_rate,
        }
    }

    /// Decide where the filter should be after the next few frames.
    fn look(&mut self, amount: f32) {
        let db = 20.0 * self.heard[self.at.min(MAX_BLOCK - 1)].max(1e-5).log10();
        // The knob makes it open for softer notes as well as further.
        let from = -21.0 - 15.0 * amount;
        let wanted = ((db - from) / 20.0).clamp(0.0, 1.0);
        let k = if wanted > self.open {
            self.rise
        } else {
            self.close
        };
        self.open += (wanted - self.open) * k;
        let octaves = OCTAVES * self.open * (0.45 + 0.55 * amount);
        let g = (PI * SHUT_HZ * octaves.exp2() * self.per_hz).tan();
        self.slide = (g - self.g) / STEP as f32;
        self.left = STEP;
    }
}

impl Modulator for Wah {
    fn listen(&mut self, pluck: &[f32]) {
        for (to, x) in self.heard.iter_mut().zip(pluck) {
            let x = x.abs();
            self.level = if x > self.level {
                x
            } else {
                flush(self.level + (x - self.level) * self.fall)
            };
            *to = self.level;
        }
        self.at = 0;
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        if self.left == 0 {
            self.look(amount);
        }
        self.left -= 1;
        self.at += 1;
        self.g += self.slide;
        let g = self.g;
        // A sharper vowel the more is asked for.
        let k = 1.0 / (2.0 + 3.5 * amount);
        let a = 1.0 / (1.0 + g * (g + k));
        let wet = (3.0 * amount).min(1.0);
        // The vowel stands out by the same amount however sharp it is.
        let peak = 2.3 * k;
        let side = |s: &mut [f32; 2], x: f32| {
            let high = (x - (k + g) * s[0] - s[1]) * a;
            let band = g * high + s[0];
            let low = g * band + s[1];
            s[0] = flush(g * high + band);
            s[1] = flush(g * band + low);
            // The vowel itself, some body below it and a breath of the rest.
            let vowel = (peak * band + 0.45 * low + 0.12 * x) * LEVEL;
            x + (vowel - x) * wet
        };
        let [one, two] = &mut self.sides;
        (side(one, l), side(two, r))
    }

    fn clear(&mut self) {
        self.sides = [[0.0; 2]; 2];
    }

    fn skip(&mut self, _: usize, _: f32) {
        self.at = 0;
        self.left = 0;
        self.slide = 0.0;
    }
}
