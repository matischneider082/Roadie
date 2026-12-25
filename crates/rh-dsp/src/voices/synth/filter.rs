//! The synthesiser's low-pass filter: 24 dB per octave, in two halves with a gentle overload between
//! them, and a resonance that gives way when it gets loud.

use super::flush;
use std::f32::consts::PI;

/// 1 / Q of the first half of a fourth-order Butterworth filter, and of the second.
const FIRST: f32 = 1.848;
const SECOND: f32 = 0.765;
/// 1 / Q of the second half at full resonance.
const SHARPEST: f32 = 0.14;
/// How much a loud resonance dampens itself. Without this it whistles over the note.
const YIELD: f32 = 0.08;
/// How early the overload sets in: the level at which it is complete is 1.5 divided by this.
const WARMTH: f32 = 0.5;

/// Four filters side by side, which a processor can work out at once: the first half for the left and
/// the right ear, then the second half for both.
type Four = [f32; 4];

/// Both halves are trapezoidal state-variable filters, stable at any setting and while sweeping.
#[derive(Clone, Copy, Default)]
pub(super) struct Filter {
    s1: Four,
    s2: Four,
    /// What the second halves will hear in the next frame. One frame late makes no difference, and lets
    /// all four be worked out together.
    between: [f32; 2],
    /// `tan(pi * cutoff)`, and what it grows with every frame.
    g: (f32, f32),
    /// 1 / Q of the half that resonates.
    k: f32,
    level: f32,
    warmth: f32,
}

impl Filter {
    /// Be at `cutoff`, in cycles per frame, at once.
    pub fn jump(&mut self, cutoff: f32) {
        self.g.0 = (PI * cutoff).tan();
    }

    /// Arrive at `cutoff` in `frames` frames.
    pub fn aim(&mut self, cutoff: f32, resonance: f32, sr: f32, frames: usize) {
        let to = (PI * cutoff).tan();
        self.g.1 = (to - self.g.0) / frames as f32;
        // High up a sharp resonance is only shrill.
        let ease = 1.0 - 0.45 * ((cutoff * sr - 2_500.0) / 7_500.0).clamp(0.0, 1.0);
        self.k = SECOND + (SHARPEST - SECOND) * resonance * ease;
        self.level = 1.0 - 0.45 * resonance;
        // The first half keeps what is far above the cutoff away from the overload. When it no longer
        // does, the overload retires, because it would add harsh tones that are not in the note.
        self.warmth = WARMTH * ((0.3 - cutoff) / 0.2).clamp(0.0, 1.0);
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        // x - bend * x^3 is flat where it stops, at 1.5 / warmth.
        let bend = 4.0 / 27.0 * self.warmth * self.warmth;
        let limit = 1.5 / self.warmth.max(0.01);
        let k = [FIRST, FIRST, self.k, self.k];
        let yielding = [0.0, 0.0, YIELD, YIELD];
        let mut now = *self;
        for (l, r) in l.iter_mut().zip(r) {
            now.g.0 += now.g.1;
            let g = now.g.0;
            let x = [
                *l * now.level,
                *r * now.level,
                now.between[0],
                now.between[1],
            ];
            let mut low = Four::default();
            for i in 0..4 {
                let a1 = 1.0 / (1.0 + g * (g + k[i]));
                let a2 = g * a1;
                let v3 = x[i] - now.s2[i];
                let v1 = a1 * now.s1[i] + a2 * v3;
                low[i] = now.s2[i] + a2 * now.s1[i] + g * a2 * v3;
                // Louder resonance, more damping.
                let keep = 1.0 - (yielding[i] * g * v1 * v1).min(0.5);
                now.s1[i] = flush((2.0 * v1 - now.s1[i]) * keep);
                now.s2[i] = flush(2.0 * low[i] - now.s2[i]);
            }
            for (between, x) in now.between.iter_mut().zip(low) {
                let x = x.max(-limit).min(limit);
                *between = x - bend * x * x * x;
            }
            (*l, *r) = (low[2], low[3]);
        }
        *self = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// Peak level of a sine of `hz` and level `x` after the filter has settled.
    fn through(cutoff: f32, resonance: f32, hz: f32, x: f32) -> f32 {
        let mut f = Filter::default();
        f.jump(cutoff / SR);
        let mut out = vec![];
        for block in 0..1_500 {
            f.aim(cutoff / SR, resonance, SR, 16);
            let mut y: [f32; 16] = std::array::from_fn(|i| {
                x * (TAU * (hz * (block * 16 + i) as f32 / SR).fract()).sin()
            });
            let mut other = [0.0; 16];
            f.run(&mut other, &mut y);
            assert_eq!(other, [0.0; 16], "the ears are apart");
            out.extend(y);
        }
        rh_lab::peak(&out[12_000..])
    }

    #[test]
    fn flat_below_and_steep_above() {
        let gain = |hz: f32| through(1_000.0, 0.0, hz, 0.1) / 0.1;
        let (below, at, above) = (gain(100.0), gain(1_000.0), gain(4_000.0));
        assert!((0.97..1.02).contains(&below), "{below}");
        assert!((0.66..0.74).contains(&at), "{at}");
        assert!(rh_lab::db(above) < -46.0, "{above}");
    }

    #[test]
    fn a_loud_resonance_gives_way() {
        let gain = |x: f32| through(800.0, 1.0, 800.0, x) / x;
        let (soft, loud) = (gain(0.01), gain(1.0));
        assert!(soft > 2.0, "soft {soft}");
        assert!(loud < 0.7 * soft, "soft {soft}, loud {loud}");
    }

    #[test]
    fn nothing_makes_it_run_away() {
        let mut f = Filter::default();
        let mut x = 1u32;
        f.jump(0.0005);
        for round in 0..4_000 {
            f.aim([0.0005, 0.45, 0.02, 0.3][round % 4], 1.0, SR, 16);
            let mut y: [f32; 16] = std::array::from_fn(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x as i32 as f32 / 2e9) * 40.0
            });
            f.run(&mut y, &mut [0.0; 16]);
            assert!(rh_lab::finite(&y) && rh_lab::peak(&y) < 60.0, "{y:?}");
        }
    }
}
