//! A worn tape machine: rounder peaks, softer top, a little more weight, and a gentle wobble.
//!
//! Treble is lifted on its way onto the tape and lowered again on its way off, as on a real
//! machine, so bright sounds saturate first and the edge comes off hard picking. The playback head
//! adds its bump in the bass and loses the very top. A reel is never quite round and a belt never
//! quite even, which bends the pitch by two or three cents: slowly (wow) and quickly (flutter).
//! There is no hiss. The wobble needs room to move in, a third of a millisecond on average.

use super::eq::{Curve, Eq};
use super::parts::{between_steps, gain_of, sin_turn, soft, Line, OnePole, Phase, Twice, PART};
use super::smooth::Smooth;

/// Treble lift before the tape, in dB. The same is taken away after it.
const LIFT: (f32, f32) = (2_800.0, 7.0);
/// dB: 40 Hz +1, 60 +2.6, 120 -0.5, 1 k 0, 6 k -1.6, 8 k -3.4, 10 k -5.7, 14 k -12.
const PLAYBACK: [Eq; 5] = [
    Eq::LowCut(30.0, 0.8),
    Eq::Bell(62.0, 1.1, 2.8),
    Eq::Bell(128.0, 1.3, -1.5),
    Eq::HighShelf(7_500.0, -3.0),
    Eq::HighCut(11_500.0, 0.6),
];
/// Turns per second and depth in milliseconds: two for wow, two for flutter.
const WOBBLE: [(f32, f32); 4] = [(0.83, 0.17), (0.37, 0.12), (6.9, 0.006), (11.3, 0.002_5)];
/// Shortest delay: what reading between samples needs.
const NEAREST: f32 = 2.0;
/// Frames between two looks at the wobble; the delay glides in between.
const STEP: usize = 16;
/// Input gain at Drive 0 and 1, in decibels.
const GAIN: [f32; 2] = [-3.0, 18.0];
/// Decibels that keep the loudness, for evenly spaced Drive settings. Measured; the tests print a new
/// row when something above has changed.
const LEVEL: [f32; 9] = [3.2, 0.6, -1.9, -4.5, -6.9, -9.3, -11.5, -13.5, -15.2];

pub struct Tape {
    push: Smooth,
    gain: f32,
    level: f32,
    lift: Curve,
    playback: Curve,
    twice: Twice,
    dc: [OnePole; 2],
    dc_coef: f32,
    lines: [Line; 2],
    phases: [Phase; WOBBLE.len()],
    turns: [f32; WOBBLE.len()],
    per_ms: f32,
    delay: f32,
    slide: f32,
    left: usize,
    #[cfg(test)]
    fixed_delay: bool,
}

impl Tape {
    pub fn new(sample_rate: f32, push: f32) -> Self {
        let per_ms = sample_rate / 1000.0;
        let longest = NEAREST + 2.0 * per_ms * WOBBLE.iter().map(|w| w.1).sum::<f32>();
        let mut playback = PLAYBACK.to_vec();
        playback.insert(0, Eq::HighShelf(LIFT.0, -LIFT.1));
        let mut tape = Self {
            push: Smooth::new(sample_rate, 0.03, push.clamp(0.0, 1.0)),
            gain: 1.0,
            level: 1.0,
            lift: Curve::new(sample_rate, &[Eq::HighShelf(LIFT.0, LIFT.1)]),
            playback: Curve::new(sample_rate, &playback),
            twice: Default::default(),
            dc: Default::default(),
            dc_coef: OnePole::coef(sample_rate, 10.0),
            lines: [(); 2].map(|_| Line::new(longest as usize + 4)),
            phases: [0.13, 0.71, 0.42, 0.9].map(Phase),
            turns: WOBBLE.map(|(hz, _)| hz * STEP as f32 / sample_rate),
            per_ms,
            delay: 0.0,
            slide: 0.0,
            left: 0,
            #[cfg(test)]
            fixed_delay: false,
        };
        tape.delay = tape.wobble();
        tape.set_up();
        tape
    }

    pub fn set(&mut self, push: f32) {
        self.push.set(push.clamp(0.0, 1.0));
    }

    /// Finish pending changes at once. Only for use in silence.
    pub fn settle(&mut self) {
        self.push.snap();
        self.set_up();
    }

    /// Forget past sound.
    pub fn clear(&mut self) {
        self.lift.clear();
        self.playback.clear();
        self.twice = Default::default();
        self.dc = Default::default();
        self.lines.iter_mut().for_each(Line::clear);
    }

    fn set_up(&mut self) {
        let p = self.push.now();
        self.gain = gain_of(GAIN[0] + (GAIN[1] - GAIN[0]) * p);
        self.level = gain_of(between_steps(&LEVEL, p));
    }

    /// Where the wobble has got to, as a delay in frames.
    fn wobble(&self) -> f32 {
        let sway: f32 = WOBBLE
            .iter()
            .zip(&self.phases)
            .map(|((_, ms), phase)| ms * (1.0 + sin_turn(phase.0)))
            .sum();
        NEAREST + sway * self.per_ms
    }

    #[cfg(test)]
    /// Freeze wobble phase and delay so aliasing measurements see only static nonlinearities.
    pub(crate) fn freeze_wobble(&mut self) {
        self.fixed_delay = true;
        self.slide = 0.0;
    }

    #[inline]
    fn next_delay(&mut self) -> f32 {
        #[cfg(test)]
        if self.fixed_delay {
            return self.delay;
        }
        if self.left == 0 {
            self.left = STEP;
            for (phase, turns) in self.phases.iter_mut().zip(self.turns) {
                phase.step(turns);
            }
            self.slide = (self.wobble() - self.delay) / STEP as f32;
        }
        self.left -= 1;
        self.delay += self.slide;
        self.delay
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.lift.process(l, r);
        for (l, r) in l.chunks_mut(PART).zip(r.chunks_mut(PART)) {
            let (gain, level) = (self.gain, self.level);
            if !self.push.settled() {
                l.iter().for_each(|_| _ = self.push.tick());
                self.set_up();
            }
            let step = 1.0 / l.len() as f32;
            let (gain_step, level_step) = ((self.gain - gain) * step, (self.level - level) * step);
            self.twice.bend(l, r, |four| {
                for (i, x) in four.iter_mut().enumerate() {
                    let gain = gain + gain_step * (i + 1) as f32;
                    // A trace of bias keeps a little of the octave; tape itself bends both ways alike.
                    x.iter_mut().for_each(|x| *x = soft(*x * gain + 0.05));
                }
            });
            for (i, (a, b)) in l.iter_mut().zip(r).enumerate() {
                let delay = self.next_delay();
                let level = level + level_step * (i + 1) as f32;
                for (c, x) in [a, b].into_iter().enumerate() {
                    self.lines[c].push(self.dc[c].high(*x, self.dc_coef));
                    *x = self.lines[c].read(delay) * level;
                }
            }
        }
        self.twice.rest();
        self.playback.process(l, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    fn play(push: f32, hz: f32, level: f32, secs: f32) -> Vec<f32> {
        let mut l: Vec<f32> = (0..(secs * SR) as usize)
            .map(|i| {
                level * (i as f64 * hz as f64 / SR as f64 * std::f64::consts::TAU).sin() as f32
            })
            .collect();
        let mut r = l.clone();
        let mut tape = Tape::new(SR, push);
        for (l, r) in l.chunks_mut(77).zip(r.chunks_mut(77)) {
            tape.process(l, r);
        }
        assert_eq!(l, r);
        l
    }

    #[test]
    fn the_row_of_levels_is_up_to_date() {
        let needed: [f32; 9] = std::array::from_fn(|i| {
            let push = i as f32 / 8.0;
            let mut tape = Tape::new(SR, push);
            LEVEL[i] - crate::fx::level::steady(110.0, |l, r| tape.process(l, r))
        });
        let off = LEVEL.iter().zip(&needed).any(|(a, b)| (a - b).abs() > 0.3);
        assert!(!off, "a new row: {needed:.1?}");
    }

    #[test]
    fn the_top_softens_and_the_head_bumps() {
        let level = |hz: f32| lab::db(lab::rms(&play(0.0, hz, 0.01, 1.0)[24_000..]));
        let middle = level(1_000.0);
        assert!((1.5..4.0).contains(&(level(62.0) - middle)));
        assert!((-10.0..-3.5).contains(&(level(10_000.0) - middle)));
        assert!(level(15_000.0) - middle < -9.0);
    }

    #[test]
    fn it_wobbles_by_a_few_cents_around_the_right_pitch() {
        let x = play(0.2, 440.0, 0.1, 9.0);
        let cents: Vec<f32> = (0..34)
            .map(|i| {
                let at = 9_600 + i * 12_000;
                lab::cents_off(&x[at..at + 12_000], SR, 440.0)
            })
            .collect();
        let most = cents.iter().fold(0.0f32, |m, c| m.max(c.abs()));
        let mean = cents.iter().sum::<f32>() / cents.len() as f32;
        assert!((0.8..4.0).contains(&most), "strays {most:.1} cents");
        assert!(mean.abs() < 0.6, "{mean:.2} cents off on average");
    }

    #[test]
    fn drive_thickens_without_getting_louder() {
        let clean = play(0.0, 220.0, 0.2, 1.0);
        let full = play(1.0, 220.0, 0.2, 1.0);
        let (a, b) = (&clean[12_000..44_768], &full[12_000..44_768]);
        let third = |x: &[f32]| lab::level_at(x, SR, 660.0) - lab::level_at(x, SR, 220.0);
        assert!(third(b) > third(a) + 15.0, "{} {}", third(a), third(b));
        assert!(lab::db(lab::rms(b) / lab::rms(a)).abs() < 3.0);
        assert!(lab::dc(b).abs() < 0.002);
    }
}
