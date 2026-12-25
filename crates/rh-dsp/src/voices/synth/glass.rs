//! Glass: a bell made with frequency modulation, on top of the oscillators.
//!
//! One sine shakes the phase of another, which has the pitch of the note. That puts pairs of new
//! overtones around it, more of them the harder it shakes. As the shaking fades, a strike of glass
//! turns into a mellow tone, as in digital pianos.

use super::{
    or,
    osc::{Osc, Wander, Waves},
    unit, Rng, Svf, SvfCoef, MAX_STEP,
};
use rh_model::SynthParams;
use std::f32::consts::{PI, TAU};

/// Loudness of the bell next to an oscillator.
const LEVEL: f32 = 0.8;
/// Deepest modulation in radians. More would be noise, and beyond what [`first_harmonic`] can follow.
const MOST: f32 = 4.5;
/// Overtones above this share of the sample rate would come back down where they are heard.
const TOP: f32 = 0.55;
/// Phase steps in one cycle.
const CYCLE: f32 = 4_294_967_296.0;

#[derive(Clone, Copy, Default)]
pub(super) struct Glass {
    /// The sine that shakes, and its pitch relative to the note.
    osc: Osc,
    ratio: f32,
    /// Depth of modulation at the start of the note, were there room for all of it.
    strength: f32,
    /// Depth of modulation in radians, and what it grows with every frame.
    index: (f32, f32),
    /// What modulation leaves of the note's own sine, and what that grows.
    body: (f32, f32),
    /// The two ears hear modulators that sway a little apart, by so many phase steps.
    apart: (i32, i32),
    sway: Wander,
    width: f32,
    ears: [Ear; 2],
    coef: SvfCoef,
    ease: f32,
}

#[derive(Clone, Copy, Default)]
struct Ear {
    /// Modulation at the pitch of the note brings an offset, which this follows and takes away.
    offset: f32,
    filter: Svf,
}

impl Glass {
    /// For a note played as hard as `vel`, 0..=1.
    pub fn new(p: &SynthParams, key: f32, vel: f32, rng: &mut Rng, sr: f32) -> Self {
        let ratio = or(p.glass_ratio, 2.0).clamp(0.5, 9.0);
        // The higher a note and the further away the overtones, the fewer of them make it bright.
        let taper = (-(key - 60.0) / 30.0 - 0.35 * (ratio / 2.0).log2()).exp2();
        Self {
            ratio,
            strength: MOST * unit(p.glass).powf(1.3) * taper.min(1.5) * (0.2 + 0.8 * vel),
            body: (1.0, 0.0),
            sway: Wander::new(rng, 0.4),
            width: 0.08 * unit(p.spread).sqrt(),
            ease: TAU * 12.0 / sr,
            ..Self::default()
        }
    }

    /// Begin a note of `step` cycles per frame.
    pub fn jump(&mut self, step: f32) {
        self.osc.jump(step * self.ratio);
    }

    /// Head for `step` cycles per frame, `depth` of the note's full modulation, and a filter two octaves
    /// above `cutoff`, because glass is what one hears on top of a dark sound.
    pub fn aim(&mut self, step: f32, depth: f32, cutoff: f32, secs: f32, frames: usize) {
        self.osc.aim(step * self.ratio, frames);
        let line = |from: f32, to: f32| (from, (to - from) / frames as f32);
        let index = (self.strength * depth).min(MOST);
        let index = index.min(room(self.ratio, step));
        self.index = line(self.index.0, index);
        self.body = line(self.body.0, first_harmonic(index));
        let apart = (self.width * self.sway.step(secs) * CYCLE) as i32;
        self.apart.1 = apart.wrapping_sub(self.apart.0) / frames as i32;
        self.coef = SvfCoef::from_g((PI * (4.0 * cutoff).min(0.45)).tan(), 1.4);
    }

    /// Add the bell to left and right. `phases` are those of the note's middle oscillator.
    pub fn play_add(&mut self, waves: &Waves, phases: &[u32], l: &mut [f32], r: &mut [f32]) {
        let mut own = [0; MAX_STEP];
        let own = &mut own[..phases.len()];
        self.osc.run(own);
        let (coef, ease, mut ears) = (self.coef, self.ease, self.ears);
        for (((note, shaker), l), r) in phases.iter().zip(own).zip(l).zip(r) {
            let still = self.body.0 * waves.sine(*note);
            let reach = self.index.0 * (0.5 * CYCLE / TAU);
            let sides = [self.apart.0, self.apart.0.wrapping_neg()];
            for ((out, side), ear) in [l, r].into_iter().zip(sides).zip(&mut ears) {
                // Halved to fit, since it goes up to a cycle either way, and doubled again.
                let push = (reach * waves.sine(shaker.wrapping_add_signed(side))) as i32;
                let x = waves.sine(note.wrapping_add_signed(push.wrapping_mul(2))) - still;
                ear.offset += (x - ear.offset) * ease;
                *out += LEVEL * ear.filter.tick(&coef, x - ear.offset).low;
            }
            self.index.0 += self.index.1;
            self.body.0 += self.body.1;
            self.apart.0 = self.apart.0.wrapping_add(self.apart.1);
        }
        self.ears = ears;
    }
}

/// The deepest modulation whose overtones fade into nothing, 65 dB down, before they reach [`TOP`].
/// `step` is the pitch in cycles per frame.
fn room(ratio: f32, step: f32) -> f32 {
    // The pair of overtones number `n` has a strength of about (depth / 2)^n / n!. This is a simple
    // curve just below what that allows.
    let n = (TOP / step.max(1e-6) - 1.0) / ratio;
    let x = (n - 1.3).max(0.0);
    0.083 * x * x / (1.0 + 0.065 * x)
}

/// The Bessel function of order 0: how much modulation of this depth leaves of the note's own sine.
fn first_harmonic(index: f32) -> f32 {
    let x = 0.25 * index * index;
    // 1 / n!^2
    const TERMS: [f32; 8] = [
        1.0,
        1.0 / 4.0,
        1.0 / 36.0,
        1.0 / 576.0,
        1.0 / 14_400.0,
        1.0 / 518_400.0,
        1.0 / 25_401_600.0,
        1.0 / 1_625_702_400.0,
    ];
    1.0 - x * TERMS.iter().rev().fold(0.0, |sum, t| t - x * sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (depth / 2)^n / n!, on a line between whole numbers of n.
    fn strength(depth: f32, n: f32) -> f32 {
        let at = |n: i32| (1..=n).fold(1.0, |m, k| m * 0.5 * depth / k as f32);
        let (lo, part) = (n.floor() as i32, n.fract());
        (at(lo).ln() * (1.0 - part) + at(lo + 1).ln() * part).exp()
    }

    #[test]
    fn deep_modulation_never_reaches_past_the_top() {
        for ratio in [0.5, 1.0, 2.0, 3.5, 7.0, 9.0] {
            for key in 28..=108 {
                let step = crate::bank::key_hz(key as f32) / 48_000.0;
                let n = (TOP / step - 1.0) / ratio;
                let depth = room(ratio, step).min(MOST);
                if n >= 1.0 && depth > 1e-3 {
                    let left = rh_lab::db(strength(depth, n));
                    assert!(left < -60.0, "ratio {ratio} key {key}: {left:.0} dB");
                }
            }
        }
    }

    #[test]
    fn the_first_harmonic_follows_bessel() {
        for (index, want) in [(0.0, 1.0), (1.0, 0.7652), (2.4048, 0.0), (4.0, -0.3971)] {
            let got = first_harmonic(index);
            assert!((got - want).abs() < 1e-3, "{index}: {got}");
        }
    }
}
