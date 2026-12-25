//! Stereo width: from everything in the middle to wider than recorded.
//!
//! Narrowing turns the difference between the sides down. Widening turns it up and, because many
//! instruments have hardly any difference to begin with, also makes some from a blurred copy of the
//! middle. That copy is added to one side and taken from the other, so it vanishes in mono and
//! never thins out the sound on a phone. The bass stays in the middle.

use super::parts::{flush, OnePole};
use super::smooth::Smooth;

const BLURS: usize = 6;

pub struct Width {
    width: f32,
    side: Smooth,
    /// How much of the blurred middle is added to the difference.
    extra: Smooth,
    blur: [AllPass; BLURS],
    low: [OnePole; 2],
    low_coef: f32,
}

impl Width {
    /// `width` is 0..=1; 0.5 leaves the sound as it is, and there is nothing to build.
    pub fn new(sample_rate: f32, width: f32) -> Option<Self> {
        let width = width.clamp(0.0, 1.0);
        if width == 0.5 {
            return None;
        }
        let mut wide = Self {
            width,
            side: Smooth::new(sample_rate, 0.012, 1.0),
            extra: Smooth::new(sample_rate, 0.012, 0.0),
            // Delays without a common measure, 1 to 7 ms in all.
            blur: [0.41, 0.93, 1.71, 2.83, 0.67, 3.79]
                .map(|ms| AllPass::new((ms * 0.001 * sample_rate) as usize)),
            low: Default::default(),
            low_coef: OnePole::coef(sample_rate, 260.0),
        };
        wide.set(width);
        wide.settle();
        Some(wide)
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn set(&mut self, width: f32) {
        let width = width.clamp(0.0, 1.0);
        self.width = width;
        let wider = (2.0 * width - 1.0).max(0.0);
        self.side.set(if width < 0.5 {
            2.0 * width
        } else {
            1.0 + 0.8 * wider
        });
        self.extra.set(0.5 * wider);
    }

    /// Come in while something sounds: begin with the sound as it is.
    pub fn enter(&mut self) {
        self.side.start_at(1.0);
        self.extra.start_at(0.0);
    }

    /// Finish pending changes at once. Only for use in silence.
    pub fn settle(&mut self) {
        self.side.snap();
        self.extra.snap();
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.extra.off() && self.side.settled() && self.side.now() == 1.0 {
            return;
        }
        for (a, b) in l.iter_mut().zip(r) {
            let (mid, mut side) = (0.5 * (*a + *b), 0.5 * (*a - *b) * self.side.tick());
            let extra = self.extra.tick();
            if extra > 0.0 {
                let high = self.low[0].high(mid, self.low_coef);
                let high = self.low[1].high(high, self.low_coef);
                side += extra * self.blur.iter_mut().fold(high, |x, b| b.tick(x));
            }
            *a = mid + side;
            *b = mid - side;
        }
    }

    pub fn clear(&mut self) {
        self.low = Default::default();
        self.blur.iter_mut().for_each(|b| b.memory.fill(0.0));
    }
}

/// Shifts phases about and leaves the tone alone.
struct AllPass {
    memory: Box<[f32]>,
    at: usize,
}

impl AllPass {
    fn new(delay: usize) -> Self {
        Self {
            memory: vec![0.0; delay.max(1)].into_boxed_slice(),
            at: 0,
        }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let old = self.memory[self.at];
        let new = flush(x - 0.6 * old);
        self.memory[self.at] = new;
        self.at += 1;
        if self.at == self.memory.len() {
            self.at = 0;
        }
        old + 0.6 * new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    fn play(width: f32, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (l.to_vec(), r.to_vec());
        Width::new(SR, width).unwrap().process(&mut l, &mut r);
        (l, r)
    }
    fn side(l: &[f32], r: &[f32]) -> f32 {
        lab::rms(
            &l.iter()
                .zip(r)
                .map(|(a, b)| 0.5 * (a - b))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn narrow_is_mono_and_wide_vanishes_in_mono() {
        let mut dice = 1u32;
        let mut noise = || {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            dice as i32 as f32 / 2_147_483_648.0
        };
        let l: Vec<f32> = (0..48_000).map(|_| 0.3 * noise()).collect();
        let r: Vec<f32> = l.iter().map(|x| 0.8 * x + 0.05 * noise()).collect();
        let (a, b) = play(0.0, &l, &r);
        assert_eq!(a, b);
        let before = side(&l, &r);
        assert!(side(&play(0.25, &l, &r).0, &play(0.25, &l, &r).1) < 0.51 * before);
        // A single microphone becomes wide, and folding it back to mono gives the original.
        let (a, b) = play(1.0, &l, &l);
        let share = lab::db(side(&a, &b) / lab::rms(&l));
        assert!((-9.0..-4.0).contains(&share), "side at {share:.1} dB");
        assert!(a
            .iter()
            .zip(&b)
            .zip(&l)
            .all(|((a, b), x)| (0.5 * (a + b) - x).abs() < 1e-6));
        assert!(Width::new(SR, 0.5).is_none());
    }

    #[test]
    fn the_bass_stays_in_the_middle() {
        let low: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.0072).sin()).collect();
        let (a, b) = play(1.0, &low, &low);
        assert!(lab::db(side(&a, &b) / lab::rms(&low)) < -22.0);
    }
}
