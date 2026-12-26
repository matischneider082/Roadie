//! The Motion macro: one modulation effect per sound, chosen by the patch.
//!
//! Each effect has its own file and implements [`Modulator`]. The macro mostly sets depth and, to a
//! lesser degree, speed. At 0 the effect is faded out and then skipped entirely. The wah has no speed
//! of its own; there the macro sets how far and how readily it opens.

mod chorus;
mod flanger;
mod phaser;
mod pitch;
mod rotary;
mod tremolo;
mod wah;

use super::{smooth::Smooth, swap::Part};
use chorus::Chorus;
use flanger::Flanger;
use phaser::Phaser;
use pitch::Pitch;
use rh_model::MotionKind;
use rotary::Rotary;
use tremolo::{AutoPan, Tremolo};
use wah::Wah;

/// One modulation effect. `amount` is the smoothed macro, 0..=1.
trait Modulator: Send {
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32);
    /// Forget past sound; the effect is about to be faded in.
    fn clear(&mut self);
    /// Let `frames` pass in silence, so rotors and phases keep moving.
    fn skip(&mut self, frames: usize, amount: f32);
    /// Hear the instrument as it was before the pedals, for the next `pluck.len()` ticks.
    fn listen(&mut self, _pluck: &[f32]) {}

    /// `engaged` is 0 bypassed, 1 fully in. Fading it hides the switch between the dry and the delayed
    /// path.
    fn run(&mut self, amount: &mut Smooth, engaged: &mut Smooth, l: &mut [f32], r: &mut [f32]) {
        if engaged.off() {
            if amount.off() {
                return self.skip(l.len(), 0.0);
            }
            self.clear();
        }
        for (a, b) in l.iter_mut().zip(r) {
            let depth = amount.tick();
            // Fade out only once the depth itself has reached zero.
            engaged.set((depth > 0.0) as u8 as f32);
            let mix = engaged.tick();
            let (x, y) = self.tick(*a, *b, depth);
            *a += (x - *a) * mix;
            *b += (y - *b) * mix;
        }
    }
}

pub struct Motion {
    kind: MotionKind,
    effect: Box<dyn Modulator>,
    amount: Smooth,
    engaged: Smooth,
}

impl Motion {
    /// `None` for a sound that stands still.
    pub fn new(sample_rate: f32, kind: MotionKind, amount: f32) -> Option<Self> {
        // Allocate the selected voice and any delay lines before the audio thread receives it.
        let amount = amount.clamp(0.0, 1.0);
        let effect: Box<dyn Modulator> = match kind {
            MotionKind::None => return None,
            MotionKind::Tremolo => Box::new(Tremolo::new(sample_rate)),
            MotionKind::AutoPan => Box::new(AutoPan::new(sample_rate)),
            MotionKind::Chorus => Box::new(Chorus::new(sample_rate)),
            MotionKind::Rotary => Box::new(Rotary::new(sample_rate, amount)),
            MotionKind::Phaser => Box::new(Phaser::new(sample_rate)),
            MotionKind::Flanger => Box::new(Flanger::new(sample_rate)),
            MotionKind::Wah => Box::new(Wah::new(sample_rate)),
            MotionKind::Vibrato | MotionKind::MicroPitch => {
                Box::new(Pitch::new(sample_rate, kind == MotionKind::MicroPitch))
            }
        };
        Some(Self {
            kind,
            effect,
            amount: Smooth::new(sample_rate, 0.05, amount),
            engaged: Smooth::new(sample_rate, 0.02, (amount > 0.0) as u8 as f32),
        })
    }

    pub fn set(&mut self, amount: f32) {
        self.amount.set(amount.clamp(0.0, 1.0));
    }

    /// Whether it wants to hear the instrument as it was before the pedals.
    pub fn listens(&self) -> bool {
        self.kind == MotionKind::Wah
    }

    /// `pluck` is the instrument before the pedals, as loud as the finished sound. Only the wah
    /// listens to it.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], pluck: &[f32]) {
        self.effect.listen(pluck);
        self.effect.run(&mut self.amount, &mut self.engaged, l, r);
    }

    /// Stand in for `process` while there is nothing to hear.
    pub fn skip(&mut self, frames: usize) {
        let amount = self.amount.now();
        self.effect.skip(frames, amount);
    }
}

impl Part for Motion {
    fn play(&mut self, l: &mut [f32], r: &mut [f32], pluck: &[f32]) {
        self.process(l, r, pluck);
    }

    fn follow(&mut self, other: &Self) -> bool {
        if self.kind == other.kind {
            self.set(other.amount.target());
        }
        self.kind == other.kind
    }

    fn settle(&mut self) {
        self.amount.snap();
        self.engaged.set((self.amount.target() > 0.0) as u8 as f32);
        self.engaged.snap();
    }

    fn clear(&mut self) {
        self.effect.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::level;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;
    // Exercise every installed modulation effect with the same guitar and automation tests.
    const ALL: [MotionKind; 9] = [
        MotionKind::Tremolo,
        MotionKind::AutoPan,
        MotionKind::Chorus,
        MotionKind::Rotary,
        MotionKind::Phaser,
        MotionKind::Flanger,
        MotionKind::Wah,
        MotionKind::Vibrato,
        MotionKind::MicroPitch,
    ];

    fn tone(hz: f32, secs: f32) -> Vec<f32> {
        (0..(secs * SR) as usize)
            .map(|i| 0.25 * (i as f64 * hz as f64 / SR as f64 * std::f64::consts::TAU).sin() as f32)
            .collect()
    }

    fn play(kind: MotionKind, amount: f32, x: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut motion = Motion::new(SR, kind, amount).unwrap();
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        for ((l, r), x) in l.chunks_mut(128).zip(r.chunks_mut(128)).zip(x.chunks(128)) {
            motion.process(l, r, x);
        }
        (l, r)
    }

    /// Loudest and quietest 10 ms, in dB.
    fn swing(x: &[f32]) -> (f32, f32) {
        let levels = x.chunks(480).map(|c| lab::db(lab::rms(c)));
        levels.fold((-200.0, 200.0), |(hi, lo), v| {
            (f32::max(hi, v), f32::min(lo, v))
        })
    }

    #[test]
    fn zero_changes_nothing() {
        let x = tone(330.0, 0.5);
        for kind in ALL {
            let (l, r) = play(kind, 0.0, &x);
            assert_eq!((&l, &r), (&x, &x), "{kind:?}");
        }
    }

    #[test]
    fn loudness_survives_every_effect() {
        let x: Vec<f32> = [110.0, 277.2, 659.3, 1318.5]
            .iter()
            .map(|hz| tone(*hz, 6.0))
            .reduce(|a, b| a.iter().zip(&b).map(|(a, b)| a + b).collect())
            .unwrap();
        for kind in ALL {
            // What a wah does to a chord that never moves says little; it has a test of its own.
            for amount in [0.1, 0.3, 0.6, 1.0] {
                if kind == MotionKind::Wah {
                    continue;
                }
                let (l, r) = play(kind, amount, &x);
                let change = lab::db((lab::rms(&l) + lab::rms(&r)) / (2.0 * lab::rms(&x)));
                assert!(change.abs() < 1.6, "{kind:?} at {amount}: {change:.2} dB");
            }
        }
    }

    #[test]
    fn autopan_swings_but_never_mutes_a_side() {
        let (l, r) = play(MotionKind::AutoPan, 0.3, &tone(440.0, 3.0));
        let (hi, lo) = swing(&l);
        assert!(
            (3.0..7.0).contains(&(hi - lo)),
            "tasteful default: {} dB",
            hi - lo
        );
        // Opposite sides move opposite ways and total power holds still.
        let (a, b): (Vec<f32>, Vec<f32>) = l
            .chunks(480)
            .zip(r.chunks(480))
            .map(|(l, r)| (lab::rms(l), lab::rms(r)))
            .unzip();
        let power: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a * a + b * b).collect();
        let (max, min) = power
            .iter()
            .fold((0f32, 1f32), |(x, n), p| (x.max(*p), n.min(*p)));
        assert!(max / min < 1.05);
        let (hi, lo) = swing(&play(MotionKind::AutoPan, 1.0, &tone(440.0, 3.0)).0);
        assert!(
            (10.0..18.0).contains(&(hi - lo)),
            "full depth: {} dB",
            hi - lo
        );
    }

    #[test]
    fn tremolo_is_the_same_on_both_sides() {
        let (l, r) = play(MotionKind::Tremolo, 0.6, &tone(440.0, 2.0));
        assert_eq!(l, r);
        let (hi, lo) = swing(&l);
        assert!((5.0..14.0).contains(&(hi - lo)), "{}", hi - lo);
    }

    #[test]
    fn chorus_is_wide_and_shallow() {
        // A held tone never drops into a deep notch, which is what makes a chorus sound hollow.
        for hz in [220.0, 440.0, 880.0, 1760.0] {
            let (l, r) = play(MotionKind::Chorus, 0.3, &tone(hz, 6.0));
            let side: Vec<f32> = l.iter().zip(&r).map(|(l, r)| (l - r) * 0.5).collect();
            assert!(
                lab::db(lab::rms(&side) / lab::rms(&l)) > -15.0,
                "stereo at {hz}"
            );
            let (hi, lo) = swing(&l[4800..]);
            assert!(hi - lo < 14.0, "{hz}: {}", hi - lo);
        }
    }

    #[test]
    fn rotor_takes_time_to_change_speed() {
        let x = tone(2_500.0, 12.0);
        let mut motion = Motion::new(SR, MotionKind::Rotary, 0.3).unwrap();
        let (mut l, mut r) = (x.clone(), x);
        for (i, (l, r)) in l.chunks_mut(128).zip(r.chunks_mut(128)).enumerate() {
            if i == 2 * 375 {
                motion.set(0.8);
            }
            motion.process(l, r, &[]);
        }
        // Turns per second, from how often the level crosses its average going up.
        let turns = |from: usize, to: usize| {
            let e: Vec<f32> = l[from * 48_000..to * 48_000]
                .chunks(480)
                .map(lab::rms)
                .collect();
            let mean = e.iter().sum::<f32>() / e.len() as f32;
            e.windows(2).filter(|w| w[0] < mean && w[1] >= mean).count() as f32 / (to - from) as f32
        };
        let (slow, soon, fast) = (turns(0, 2), turns(2, 3), turns(8, 12));
        assert!(slow <= 1.5, "slow {slow}");
        assert!((5.5..8.0).contains(&fast), "fast {fast}");
        assert!(soon < fast - 1.0, "spins up gradually: {soon} then {fast}");
    }

    #[test]
    fn flanger_sweeps_a_comb_and_never_howls() {
        let noise = level::noise(4 * 48_000);
        let x: Vec<f32> = noise.iter().map(|x| 0.2 * x).collect();
        let (l, _) = play(MotionKind::Flanger, 0.8, &x);
        // Teeth: within a tenth of a second some pitches are far louder than their neighbours.
        let comb = |at: usize| {
            let s = lab::spectrum(&l[at..at + 4_096]);
            let band: Vec<f32> = s[60..700].chunks(8).map(lab::rms).collect();
            let peaks: Vec<bool> = band
                .windows(3)
                .map(|w| w[1] > 1.5 * w[0].min(w[2]))
                .collect();
            (band, peaks.iter().filter(|p| **p).count())
        };
        let (early, teeth) = comb(24_000);
        let (late, _) = comb(48_000);
        assert!(teeth > 5, "{teeth}");
        let moved = early
            .iter()
            .zip(&late)
            .filter(|(a, b)| lab::db(*a / *b).abs() > 6.0);
        assert!(moved.count() > 12, "the teeth move");
        // The loudest it gets on the pitch that suits it best.
        for hz in [220.0, 440.0, 1_000.0, 2_000.0] {
            let (hi, _) = swing(&play(MotionKind::Flanger, 1.0, &tone(hz, 8.0)).0);
            assert!(hi - lab::db(0.25 / 2f32.sqrt()) < 7.0, "{hz}: {hi}");
        }
    }

    #[test]
    fn wah_opens_with_the_hand() {
        // Plucks of a buzzing string at 110 Hz: 0.4 s each.
        let pluck = |level: f32| -> Vec<f32> {
            (0..19_200)
                .map(|i| {
                    let t = i as f32 / SR;
                    let buzz: f32 = (1..40)
                        .map(|k| (t * 110.0 * k as f32 * std::f32::consts::TAU).sin() / k as f32)
                        .sum();
                    level * buzz * (-6.0 * t).exp()
                })
                .collect()
        };
        // How much more it lets through at 1.5 kHz than at 330 Hz, in dB.
        let bright = |amount: f32, level: f32, at: usize| {
            let dry = pluck(level);
            let (wet, _) = play(MotionKind::Wah, amount, &dry);
            let at = at..at + 4_096;
            let gain = |hz: f32| {
                lab::level_at(&wet[at.clone()], SR, hz) - lab::level_at(&dry[at.clone()], SR, hz)
            };
            gain(1_540.0) - gain(330.0)
        };
        let (soft, hard) = (bright(0.6, 0.05, 1_200), bright(0.6, 0.4, 1_200));
        assert!(hard > soft + 12.0, "{soft:.0} and {hard:.0} dB");
        let faded = bright(0.6, 0.4, 15_000);
        assert!(hard > faded + 8.0, "closes from {hard:.0} to {faded:.0} dB");
        let (more, less) = (bright(1.0, 0.1, 1_200), bright(0.3, 0.1, 1_200));
        assert!(more > less + 5.0, "the knob: {less:.0} to {more:.0} dB");
    }

    #[test]
    fn guitars_stay_as_loud_with_all_of_them() {
        for kind in ALL {
            for amount in [0.1, 0.3, 0.6, 1.0] {
                let mut motion = Motion::new(SR, kind, amount).unwrap();
                let change = level::played(|l, r| {
                    let dry = l.to_vec();
                    motion.process(l, r, &dry);
                });
                assert!(change.abs() < 1.5, "{kind:?} at {amount}: {change:+.1} dB");
            }
        }
    }

    #[test]
    fn phaser_carves_moving_notches() {
        let x = tone(800.0, 8.0);
        let (hi, lo) = swing(&play(MotionKind::Phaser, 0.7, &x).0);
        assert!(hi - lo > 8.0, "{}", hi - lo);
    }
}
