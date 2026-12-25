//! The two filters every recorded note passes.
//!
//! **Tilt** makes a recording brighter or duller the way playing harder or softer does: the higher,
//! the more. One shelf turns below the [pivot](pivot_hz) and has done its work there; a second one
//! goes on above. Together they lean the spectrum along a nearly straight line.
//!
//! **Dark** is a gentle two-pole low-pass for the lower half of the Tone macro.
//!
//! Both sides of the stereo picture are worked out together, in one loop: that costs no more than
//! one side alone.

use super::{gain, reader::Ramp};
use crate::{
    bank::key_hz,
    samples::{pivot_hz, Zone},
};
use std::f32::consts::{PI, TAU};

/// Where each shelf turns, compared to the pivot, and its share of the decibels.
const SHELVES: [(f32, f32); 2] = [(0.5, 1.0), (3.0, 0.6)];
/// Just below the point where the low-pass would favour its cut-off.
const DAMPING: f32 = 1.55;

/// Left and right.
type Pair = [f32; 2];

#[derive(Clone, Copy)]
struct Shelf {
    /// Coefficient of the filter that tells lows from highs.
    split: f32,
    /// Gain of the highs.
    highs: Ramp,
    low: Pair,
}

#[derive(Clone, Copy, Default)]
struct LowPass {
    a: [f32; 3],
    s1: Pair,
    s2: Pair,
}

pub struct Colour {
    tilt: [Shelf; 2],
    dark: LowPass,
}

impl Default for Colour {
    fn default() -> Self {
        let flat = Shelf {
            split: 0.1,
            highs: Ramp {
                now: 1.0,
                step: 0.0,
            },
            low: [0.0; 2],
        };
        Self {
            tilt: [flat; 2],
            dark: LowPass::default(),
        }
    }
}

impl Colour {
    /// Lean by `db` at the pivot of `key`, in `frames` frames or at once.
    pub fn tilt(&mut self, db: f32, key: f32, sample_rate: f32, frames: usize, at_once: bool) {
        for (shelf, (place, share)) in self.tilt.iter_mut().zip(SHELVES) {
            let hz = (pivot_hz(key) * place).min(0.4 * sample_rate);
            shelf.split = 1.0 - (-TAU * hz / sample_rate).exp();
            let goal = gain(db * share);
            if at_once {
                shelf.highs.now = goal;
            }
            shelf.highs.step = (goal - shelf.highs.now) / frames as f32;
            shelf.low = shelf.low.map(awake);
        }
    }

    pub fn darken(&mut self, cutoff: f32, sample_rate: f32) {
        let dark = &mut self.dark;
        let g = (PI * (cutoff / sample_rate).clamp(0.0005, 0.45)).tan();
        let a1 = 1.0 / (1.0 + g * (g + DAMPING));
        dark.a = [a1, g * a1, g * g * a1];
        (dark.s1, dark.s2) = (dark.s1.map(awake), dark.s2.map(awake));
    }

    /// Filter both sides and return the highest peak. With `stereo` off, `r` is ignored and becomes
    /// a copy of `l`.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], stereo: bool) -> f32 {
        // Copies, so that the compiler can keep them in registers.
        let ([mut below, mut above], mut dark) = (self.tilt, self.dark);
        let [a1, a2, a3] = dark.a;
        let mut most = [0.0f32; 2];
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let mut x = [*l, if stereo { *r } else { *l }];
            for shelf in [&mut below, &mut above] {
                shelf.highs.now += shelf.highs.step;
                for (x, low) in x.iter_mut().zip(&mut shelf.low) {
                    *low += (*x - *low) * shelf.split;
                    *x = *low + (*x - *low) * shelf.highs.now;
                }
            }
            for side in 0..2 {
                let (s1, s2) = (dark.s1[side], dark.s2[side]);
                let v3 = x[side] - s2;
                let v1 = a1 * s1 + a2 * v3;
                let v2 = s2 + a2 * s1 + a3 * v3;
                dark.s1[side] = 2.0 * v1 - s1;
                dark.s2[side] = 2.0 * v2 - s2;
                x[side] = v2;
                let size = v2.abs();
                most[side] = if size > most[side] { size } else { most[side] };
            }
            [*l, *r] = x;
        }
        self.tilt = [below, above];
        self.dark = dark;
        most[0].max(most[1])
    }
}

/// Filters left alone creep into numbers that are slow to compute with.
fn awake(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

/// How much louder a recording gets, in dB, when it leans by `db`. Counts its fundamental, on the
/// slope of the first shelf, and everything above the pivot.
pub fn lift(zone: &Zone, db: f32) -> f32 {
    let power = 10f32.powf(db / 10.0);
    let place = (key_hz(zone.root) / (pivot_hz(zone.root) * SHELVES[0].0)).powi(2);
    let low = (1.0 + power * place) / (1.0 + place);
    let highs = 10f32.powf(zone.brightness / 10.0);
    10.0 * ((low + power * highs) / (1.0 + highs)).max(1e-3).log10()
}
