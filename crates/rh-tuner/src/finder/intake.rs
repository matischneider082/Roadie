//! From the microphone's samples to what the analysis works on: about 11 000 samples a second,
//! without rumble. That keeps everything up to 4 kHz, more partials than a string needs, and makes
//! the rest of the work four times cheaper.

use std::f64::consts::{PI, SQRT_2};

/// The working rate is this or a little more. Slower inputs are taken as they are.
const WORKING_RATE: f32 = 11_000.0;
/// Filter length per step of the rate reduction.
const TAPS_PER_STEP: usize = 16;

pub struct Intake {
    rate: f32,
    step: usize,
    taps: Box<[f32]>,
    /// The last inputs, stored twice so that a full stretch is always in one piece.
    recent: Box<[f32]>,
    at: usize,
    until_next: usize,
    rumble: HighPass,
}

impl Intake {
    pub fn new(sample_rate: f32) -> Self {
        let step = ((sample_rate / WORKING_RATE) as usize).max(1);
        let taps = low_pass(step);
        Self {
            rate: sample_rate / step as f32,
            step,
            recent: vec![0.0; taps.len() * 2].into(),
            taps,
            at: 0,
            until_next: step,
            rumble: HighPass::default(),
        }
    }

    /// Samples per second coming out.
    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// Take out everything well below the lowest pitch of interest.
    pub fn set_lowest(&mut self, hz: f32) {
        self.rumble.tune(f64::from(hz) * 0.5, f64::from(self.rate));
    }

    /// One sample in, and now and then one out.
    pub fn push(&mut self, sample: f32) -> Option<f32> {
        // A broken driver may deliver anything.
        let sample = if sample.is_finite() {
            sample.clamp(-8.0, 8.0)
        } else {
            0.0
        };
        let len = self.taps.len();
        self.recent[self.at] = sample;
        self.recent[self.at + len] = sample;
        self.at = (self.at + 1) % len;
        self.until_next -= 1;
        if self.until_next > 0 {
            return None;
        }
        self.until_next = self.step;
        let stretch = &self.recent[self.at..self.at + len];
        let sum = stretch.iter().zip(&self.taps).map(|(x, tap)| x * tap).sum();
        Some(self.rumble.run(sum))
    }

    pub fn reset(&mut self) {
        self.recent.fill(0.0);
        self.rumble.clear();
    }
}

/// Windowed-sinc low-pass that makes room for keeping every `step`th sample.
fn low_pass(step: usize) -> Box<[f32]> {
    if step == 1 {
        return Box::new([1.0]);
    }
    let len = TAPS_PER_STEP * step + 1;
    let middle = (len / 2) as f64;
    let cutoff = 0.5 / step as f64;
    let taps: Vec<f64> = (0..len)
        .map(|i| {
            let t = i as f64 - middle;
            let sinc = if t == 0.0 {
                2.0 * cutoff
            } else {
                (2.0 * PI * cutoff * t).sin() / (PI * t)
            };
            let turn = 2.0 * PI * i as f64 / (len - 1) as f64;
            sinc * (0.42 - 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos())
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    taps.iter().map(|tap| (tap / sum) as f32).collect()
}

/// Second-order Butterworth high-pass.
#[derive(Default)]
struct HighPass {
    b0: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl HighPass {
    fn tune(&mut self, hz: f64, rate: f64) {
        let k = (PI * hz / rate).tan();
        let norm = 1.0 / (1.0 + SQRT_2 * k + k * k);
        self.b0 = norm;
        self.a1 = 2.0 * (k * k - 1.0) * norm;
        self.a2 = (1.0 - SQRT_2 * k + k * k) * norm;
    }

    fn run(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let y = self.b0 * x + self.z1;
        self.z1 = -2.0 * self.b0 * x - self.a1 * y + self.z2;
        self.z2 = self.b0 * x - self.a2 * y;
        // Numbers this small only slow the processor down.
        if self.z1.abs() + self.z2.abs() < 1e-20 {
            self.clear();
        }
        y as f32
    }

    fn clear(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Loudness of a sine after the intake, relative to before.
    fn gain(sample_rate: f32, hz: f32) -> f32 {
        let mut intake = Intake::new(sample_rate);
        intake.set_lowest(27.0);
        let n = sample_rate as usize;
        let tone = (0..n).map(|i| (std::f32::consts::TAU * hz * i as f32 / sample_rate).sin());
        let out: Vec<f32> = tone.filter_map(|x| intake.push(x)).collect();
        let settled = &out[out.len() / 2..];
        (2.0 * settled.iter().map(|x| x * x).sum::<f32>() / settled.len() as f32).sqrt()
    }

    #[test]
    fn keeps_strings_and_drops_what_would_fold_back() {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for hz in [82.0, 440.0, 3000.0] {
                let gain = gain(rate, hz);
                assert!((gain - 1.0).abs() < 0.03, "{hz} at {rate}: {gain}");
            }
            assert!(gain(rate, 8500.0) < 0.001);
            assert!(gain(rate, 5.0) < 0.2, "rumble");
        }
    }

    #[test]
    fn works_at_about_the_same_rate_everywhere() {
        for (rate, working) in [
            (44_100.0, 11_025.0),
            (48_000.0, 12_000.0),
            (96_000.0, 12_000.0),
            (16_000.0, 16_000.0),
            (8_000.0, 8_000.0),
        ] {
            assert_eq!(Intake::new(rate).rate(), working);
        }
    }

    #[test]
    fn a_broken_driver_does_no_lasting_harm() {
        let mut intake = Intake::new(48_000.0);
        intake.set_lowest(27.0);
        for x in [f32::NAN, f32::INFINITY, -1e30, f32::MIN_POSITIVE] {
            for _ in 0..500 {
                assert!(intake.push(x).is_none_or(f32::is_finite));
            }
        }
        let last = (0..48_000).filter_map(|_| intake.push(0.0)).last();
        assert_eq!(last, Some(0.0));
    }
}
