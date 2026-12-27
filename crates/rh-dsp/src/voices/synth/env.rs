//! Envelopes in the curves of a charging and discharging capacitor.

use super::{or, unit};
use rh_model::SynthParams;

/// Level treated as silence, -90 dB.
const SILENCE: f32 = 3e-5;

#[derive(Clone, Copy, Default, PartialEq)]
enum Stage {
    #[default]
    Attack,
    Hold,
    Release,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Adsr {
    stage: Stage,
    /// Kept in f64 so long decays at high sample rates never stall above sustain.
    level: f64,
    sustain: f32,
    /// How gently a slow attack sets in, see [`Adsr::heard`].
    ease: f32,
}

/// What a note brings to its envelopes.
#[derive(Clone, Copy, Default)]
pub(super) struct Touch {
    /// Factors on the attack and decay times.
    pub attack: f32,
    pub decay: f32,
}

/// How far a level moves with every tick.
#[derive(Clone, Copy, Default)]
pub(super) struct Times {
    attack: f64,
    decay: f64,
    release: f64,
    ease: f32,
}

impl Times {
    /// `rate` is ticks per second. The Sustain macro stretches decay and release up to four times
    /// either way.
    pub fn new(p: &SynthParams, touch: Touch, sustain_macro: f32, rate: f32) -> Self {
        let stretch = (4.0 * (unit(sustain_macro) - 0.5)).exp2();
        let ease = |ms: f32, lowest: f32, scale: f32, highest: f32, constants: f64| {
            let secs = (or(ms, lowest).clamp(lowest, 60_000.0) * scale / 1000.0).min(highest);
            -(-constants / (secs.max(lowest / 1000.0) as f64 * rate as f64)).exp_m1()
        };
        Self {
            // Reaches full level (80 % of the way to `ATTACK_AIM`) after `attack_ms`.
            attack: ease(p.attack_ms, 0.8, touch.attack, 20.0, 1.61),
            decay: ease(p.decay_ms, 5.0, stretch * touch.decay, 60.0, 3.0),
            // Falls 60 dB in `release_ms`.
            release: ease(p.release_ms, 10.0, stretch, 20.0, 6.91),
            ease: 0.7 * ((or(p.attack_ms, 0.0) - 20.0) / 230.0).clamp(0.0, 1.0),
        }
    }
}

impl Adsr {
    /// Aiming past full level gives the attack a natural, slightly rounded rise.
    const ATTACK_AIM: f64 = 1.25;

    #[inline]
    pub fn tick(&mut self, t: &Times, sustain: f32) -> f32 {
        self.sustain = sustain;
        match self.stage {
            Stage::Attack => {
                self.level += (Self::ATTACK_AIM - self.level) * t.attack;
                self.ease = t.ease;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Hold;
                }
                self.heard()
            }
            Stage::Hold => {
                self.level += (sustain as f64 - self.level) * t.decay;
                self.level as f32
            }
            Stage::Release => {
                self.level -= self.level * t.release;
                self.level as f32
            }
        }
    }

    /// A capacitor charges fastest at first. That is a snappy start for a pluck but an abrupt one for a
    /// pad, so slow attacks bend into an S.
    #[inline]
    fn heard(&self) -> f32 {
        let level = self.level as f32;
        level * (1.0 - self.ease * (1.0 - level))
    }

    pub fn release(&mut self) {
        if self.stage == Stage::Attack {
            self.level = self.heard() as f64;
        }
        self.stage = Stage::Release;
    }

    /// Silent for good: released, or a percussive sound that has decayed to nothing.
    pub fn finished(&self) -> bool {
        self.level < SILENCE as f64
            && match self.stage {
                Stage::Attack => false,
                Stage::Hold => self.sustain < SILENCE,
                Stage::Release => true,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// Level after each millisecond, let go after `held` of them.
    fn run(p: &SynthParams, held: usize, ms: usize) -> Vec<f32> {
        let touch = Touch {
            attack: 1.0,
            decay: 1.0,
        };
        let times = Times::new(p, touch, 0.5, RATE);
        let mut env = Adsr::default();
        let mut out = vec![];
        for at in 0..ms {
            if at == held {
                env.release();
            }
            out.push((0..48).map(|_| env.tick(&times, p.sustain)).last().unwrap());
        }
        out
    }

    #[test]
    fn times_are_what_they_say() {
        let p = SynthParams {
            attack_ms: 100.0,
            decay_ms: 300.0,
            sustain: 0.5,
            release_ms: 200.0,
            ..Default::default()
        };
        let x = run(&p, 600, 1_000);
        let top = (0..x.len()).max_by(|a, b| x[*a].total_cmp(&x[*b]));
        assert!((98..=101).contains(&top.unwrap()), "{top:?}");
        assert!((x[399] - 0.525).abs() < 0.01, "95 % of the way: {}", x[399]);
        assert!((x[799] / x[599] / 1e-3).log2().abs() < 0.2, "60 dB down");
    }

    #[test]
    fn slow_attacks_start_gently_and_quick_ones_snap() {
        let half_way = |attack_ms: f32| {
            let p = SynthParams {
                attack_ms,
                ..Default::default()
            };
            run(&p, 9_999, attack_ms as usize)[attack_ms as usize / 4]
        };
        assert!(half_way(16.0) > 0.4, "{}", half_way(16.0));
        assert!(half_way(600.0) < 0.3, "{}", half_way(600.0));
    }

    #[test]
    fn letting_go_during_the_attack_does_not_jump() {
        let p = SynthParams {
            attack_ms: 800.0,
            release_ms: 400.0,
            ..Default::default()
        };
        let x = run(&p, 300, 500);
        let step = x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(step < 0.01, "{step}");
    }

    #[test]
    fn long_decay_reaches_sustain_at_high_sample_rates() {
        let p = SynthParams {
            attack_ms: 0.8,
            decay_ms: 60_000.0,
            sustain: 0.5,
            release_ms: 200.0,
            ..Default::default()
        };
        let touch = Touch {
            attack: 1.0,
            decay: 1.0,
        };
        for rate in [192_000.0f32, 384_000.0f32] {
            let times = Times::new(&p, touch, 1.0, rate);
            let mut env = Adsr {
                stage: Stage::Hold,
                level: 1.0,
                sustain: p.sustain,
                ease: 0.0,
            };
            // After 60 s (3 time constants), level should be within 5% of sustain (~0.525).
            let frames = (60.0 * rate) as usize;
            let mut level = 1.0;
            for _ in 0..frames {
                level = env.tick(&times, p.sustain);
            }
            assert!(
                (level - 0.525).abs() < 0.01,
                "rate {rate}: stalled at {level}"
            );
        }
    }
}
