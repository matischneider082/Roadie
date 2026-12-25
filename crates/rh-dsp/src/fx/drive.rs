//! Warm, tube-like saturation behind the Drive macro.
//!
//! The curve is pushed off centre, so it bends one side of the wave earlier and adds the even
//! harmonics that make valve preamps sound round. It runs at twice the sample rate to keep the
//! new harmonics from folding back as harshness. Lows are eased off before the curve and restored
//! after it, so chords stay clear, and the output is matched to the loudness of the input at a
//! typical playing level: turning Drive up adds colour rather than volume.
//!
//! Going through that filter takes a moment, and the clean sound has to wait along with it. A track
//! that falls silent with Drive at zero stops waiting: nobody can hear the change then. When Drive
//! is turned up again while it plays, the clean sound slides back into step.

use super::parts::{smoothstep, soft, OnePole};
use super::smooth::Smooth;
use std::f32::consts::PI;

/// Half-band filter length and the delay, in samples, of going up and down through it.
const TAPS: usize = 23;
const LATENCY: usize = (TAPS - 1) / 2;
/// Every second tap of a half-band filter is zero, apart from the middle one.
const HALF: usize = TAPS.div_ceil(2);
/// How long the clean sound takes to slide back into step with the saturated one.
const REJOIN_SECS: f32 = 0.03;
/// Peak level at which loudness is matched: about what one track plays at.
const NOMINAL: f32 = 0.25;
const MAKEUP_STEPS: usize = 64;
/// Lows below about here are eased off before the curve.
const THIN_HZ: f32 = 220.0;

pub struct Drive {
    amount: Smooth,
    curve: Curve,
    makeup: [f32; MAKEUP_STEPS + 1],
    taps: [f32; HALF / 2],
    left: Channel,
    right: Channel,
    pre: f32,
    dc: f32,
    /// 1 while the clean sound passes at once, 0 while it waits for the saturated one.
    prompt: f32,
    prompt_step: f32,
    sample_rate: f32,
}

impl Drive {
    pub fn new(sample_rate: f32, amount: f32) -> Self {
        let mut makeup = [1.0; MAKEUP_STEPS + 1];
        for (i, m) in makeup.iter_mut().enumerate() {
            *m = Curve::matching_gain(i as f32 / MAKEUP_STEPS as f32);
        }
        let mut drive = Self {
            amount: Smooth::new(sample_rate, 0.03, amount.clamp(0.0, 1.0)),
            curve: Curve::default(),
            makeup,
            taps: half_band(),
            left: Channel::default(),
            right: Channel::default(),
            pre: OnePole::coef(sample_rate, THIN_HZ),
            dc: OnePole::coef(sample_rate, 14.0),
            prompt: (amount <= 0.0) as u8 as f32,
            prompt_step: 1.0 / (REJOIN_SECS * sample_rate),
            sample_rate,
        };
        drive.shape();
        drive
    }

    /// 0 is clean (and nearly free), 1 is thick.
    pub fn set(&mut self, amount: f32) {
        self.amount.set(amount.clamp(0.0, 1.0));
    }

    /// Finish pending changes at once. Only for use in silence.
    pub fn settle(&mut self) {
        self.amount.snap();
        self.shape();
        self.prompt = self.amount.off() as u8 as f32;
    }

    /// Forget past sound.
    pub fn clear(&mut self) {
        self.left = Channel::default();
        self.right = Channel::default();
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.amount.off() {
            // Until the next silence keep the same tiny delay as the saturated path.
            let prompt = self.prompt == 1.0;
            for (side, x) in [(&mut self.left, l), (&mut self.right, r)] {
                for x in x {
                    let waited = side.bypass(*x);
                    *x = if prompt { *x } else { waited };
                }
            }
            return;
        }
        for (a, b) in l.iter_mut().zip(r) {
            if !self.amount.settled() {
                self.amount.tick();
                self.shape();
            }
            self.prompt = (self.prompt - self.prompt_step).max(0.0);
            let step = Step {
                curve: &self.curve,
                taps: &self.taps,
                pre: self.pre,
                dc: self.dc,
                prompt: self.prompt,
            };
            *a = self.left.tick(*a, &step);
            *b = self.right.tick(*b, &step);
        }
    }

    fn shape(&mut self) {
        let d = self.amount.now();
        let at = d * MAKEUP_STEPS as f32;
        let i = (at as usize).min(MAKEUP_STEPS - 1);
        let makeup = self.makeup[i] + (self.makeup[i + 1] - self.makeup[i]) * (at - i as f32);
        self.curve = Curve::new(d, makeup, self.sample_rate);
    }
}

/// Everything about the saturation that depends on the amount.
#[derive(Clone, Copy, Default)]
struct Curve {
    gain: f32,
    bias: f32,
    rest: f32,
    makeup: f32,
    /// Share of the lows held back before the curve, and what it takes to undo that.
    thin: f32,
    lift: f32,
    restore: f32,
    /// Top-end roll-off after it.
    top: f32,
    wet: f32,
}

impl Curve {
    fn new(d: f32, makeup: f32, sample_rate: f32) -> Self {
        let bias = 0.1 + 0.3 * d;
        let thin = 0.55 * smoothstep(d);
        let pre = OnePole::coef(sample_rate, THIN_HZ);
        Self {
            gain: (d * 4.4).exp2() * 1.15,
            bias,
            rest: soft(bias),
            makeup,
            thin,
            lift: thin * (1.0 - pre),
            restore: 1.0 / (1.0 - thin * pre),
            top: OnePole::coef(sample_rate, 19_000.0 - 12_000.0 * d.sqrt()),
            wet: smoothstep(d / 0.08),
        }
    }

    #[inline]
    fn apply(&self, x: f32) -> f32 {
        (soft(x * self.gain + self.bias) - self.rest) * self.makeup
    }

    /// Gain that makes a typical tone as loud after the curve as before it.
    fn matching_gain(d: f32) -> f32 {
        const STEPS: usize = 64;
        let curve = Self::new(d, 1.0, 48_000.0);
        // The thinned lows reach the curve softer and are lifted again after it; meet halfway.
        let eased = 1.0 - 0.4 * curve.thin;
        let level = |f: &dyn Fn(f32) -> f32| {
            let y: [f32; STEPS] =
                std::array::from_fn(|i| f(NOMINAL * (2.0 * PI * i as f32 / STEPS as f32).sin()));
            let mean = y.iter().sum::<f32>() / STEPS as f32;
            (y.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / STEPS as f32).sqrt()
        };
        level(&|x| x) / level(&|x| curve.apply(x * eased) / eased)
    }
}

/// What both channels need to know for one sample.
struct Step<'a> {
    curve: &'a Curve,
    taps: &'a [f32; HALF / 2],
    pre: f32,
    dc: f32,
    prompt: f32,
}

#[derive(Default)]
struct Channel {
    dry: [f32; LATENCY],
    dry_at: usize,
    up: [f32; HALF],
    down: [f32; HALF],
    /// In-between samples waiting for the middle tap.
    odd: [f32; HALF / 2],
    pre: OnePole,
    post: OnePole,
    top: OnePole,
    dc: OnePole,
    running: bool,
}

impl Channel {
    #[inline]
    fn delayed(&mut self, x: f32) -> f32 {
        let y = std::mem::replace(&mut self.dry[self.dry_at], x);
        self.dry_at = (self.dry_at + 1) % LATENCY;
        y
    }

    #[inline]
    fn bypass(&mut self, x: f32) -> f32 {
        self.running = false;
        self.delayed(x)
    }

    #[inline]
    fn tick(&mut self, x: f32, step: &Step) -> f32 {
        let (c, taps, pre, dc) = (step.curve, step.taps, step.pre, step.dc);
        if !self.running {
            self.restart();
        }
        let waited = self.delayed(x);
        let dry = waited + (x - waited) * step.prompt;
        let thinned = x - c.thin * self.pre.low(x, pre);

        shift_in(&mut self.up, thinned);
        let first = c.apply(2.0 * fold(&self.up, taps));
        let second = c.apply(self.up[HALF / 2 - 1]);
        shift_in(&mut self.down, first);
        let squashed = fold(&self.down, taps) + 0.5 * self.odd[HALF / 2 - 1];
        shift_in(&mut self.odd, second);

        // Exact inverse of the thinning above.
        let full = (squashed + c.lift * self.post.z) * c.restore;
        self.post.low(full, pre);
        let wet = self.top.low(self.dc.high(full, dc), c.top);
        dry + (wet - dry) * c.wet
    }

    /// Forget what was playing before the last bypass, but keep the dry path flowing.
    fn restart(&mut self) {
        let (dry, dry_at) = (self.dry, self.dry_at);
        *self = Self {
            dry,
            dry_at,
            running: true,
            ..Self::default()
        };
    }
}

#[inline]
fn shift_in<const N: usize>(history: &mut [f32; N], x: f32) {
    history.copy_within(0..N - 1, 1);
    history[0] = x;
}

/// Symmetric filter: add mirrored samples first, then weight each pair once.
#[inline]
fn fold(x: &[f32; HALF], taps: &[f32; HALF / 2]) -> f32 {
    let y: [f32; HALF / 2] = std::array::from_fn(|i| (x[i] + x[HALF - 1 - i]) * taps[i]);
    // Added as a tree rather than one after the other: the processor can do half of it at once.
    (y[0] + y[1]) + (y[2] + y[3]) + (y[4] + y[5])
}

/// The non-zero outer taps of a windowed half-band low-pass; the middle tap is 0.5.
fn half_band() -> [f32; HALF / 2] {
    let mut taps = [0.0; HALF / 2];
    for (i, t) in taps.iter_mut().enumerate() {
        let from_middle = (2 * i) as f32 - LATENCY as f32;
        let x = PI * from_middle / 2.0;
        // Blackman window: low ripple matters more here than a steep edge.
        let w = PI * from_middle / (LATENCY + 1) as f32;
        let window = 0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos();
        *t = 0.5 * x.sin() / x * window;
    }
    let sum: f32 = taps.iter().sum();
    taps.map(|t| t * 0.25 / sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    fn tone(hz: f32, level: f32, amount: f32) -> Vec<f32> {
        let mut drive = Drive::new(SR, amount);
        let mut l: Vec<f32> = (0..36_000)
            .map(|i| level * (i as f64 * hz as f64 / 48_000.0 * std::f64::consts::TAU).sin() as f32)
            .collect();
        let mut r = l.clone();
        drive.process(&mut l, &mut r);
        assert_eq!(l, r);
        l.split_off(36_000 - 32_768)
    }

    #[test]
    fn off_changes_nothing_and_adds_no_delay_after_a_silence() {
        let x: Vec<f32> = (0..500).map(|i| (i as f32 * 0.37).sin()).collect();
        let play = |drive: &mut Drive| {
            let (mut l, mut r) = (x.clone(), x.clone());
            drive.process(&mut l, &mut r);
            assert_eq!(l, r);
            l
        };
        let mut drive = Drive::new(SR, 0.0);
        assert_eq!(play(&mut drive), x);
        // Turned up and down again while playing: then it stays in step with what sounded.
        drive.set(0.5);
        (0..20).for_each(|_| _ = play(&mut drive));
        drive.set(0.0);
        (0..40).for_each(|_| _ = play(&mut drive));
        assert_eq!(play(&mut drive)[LATENCY..], x[..500 - LATENCY]);
        drive.settle();
        assert_eq!(play(&mut drive), x);
    }

    #[test]
    fn turning_drive_up_from_zero_is_seamless() {
        let mut drive = Drive::new(SR, 0.0);
        let mut out = vec![];
        for block in 0..200 {
            let at = |i: usize| ((block * 48 + i) as f32 * 220.0 / SR * 2.0 * PI).sin() * NOMINAL;
            let mut l: Vec<f32> = (0..48).map(at).collect();
            let mut r = l.clone();
            if block == 100 {
                drive.set(0.3);
            }
            drive.process(&mut l, &mut r);
            out.extend(l);
        }
        // Neither a jump nor a kink: the steps between samples change as smoothly as before.
        let bend = |x: &[f32]| {
            x.windows(3)
                .fold(0.0f32, |m, w| m.max((w[2] - 2.0 * w[1] + w[0]).abs()))
        };
        assert!(bend(&out[4_700..6_300]) < 1.6 * bend(&out[8_600..]));
    }

    #[test]
    fn colour_grows_while_loudness_stays() {
        // Level of the harmonics against the fundamental.
        let colour = |y: &[f32], harmonics: std::ops::Range<u32>| {
            let power = |k: u32| 10f32.powf(lab::level_at(y, SR, 220.0 * k as f32) / 10.0);
            10.0 * (harmonics.map(power).sum::<f32>() / power(1)).log10()
        };
        let clean = lab::rms(&tone(220.0, NOMINAL, 0.0));
        let mut last = -120.0;
        for amount in [0.1, 0.3, 0.6, 1.0] {
            let y = tone(220.0, NOMINAL, amount);
            let change = lab::db(lab::rms(&y) / clean);
            assert!(change.abs() < 1.5, "{amount}: {change} dB");
            let now = colour(&y, 2..9);
            assert!(now > last + 3.0, "{amount}: harmonics at {now} dB");
            assert!(lab::dc(&y).abs() < 0.002);
            last = now;
        }
        assert!(last > -15.0, "full drive is thick: {last}");
        // A touch of drive is mostly the octave, which the ear hears as warmth.
        let gentle = tone(220.0, NOMINAL, 0.12);
        let (even, odd) = (colour(&gentle, 2..3), colour(&gentle, 3..4));
        assert!(
            (-40.0..-28.0).contains(&even) && even > odd + 3.0,
            "{even} {odd}"
        );
    }

    #[test]
    fn harmonics_do_not_fold_back() {
        // 5 kHz: its 6th..9th harmonics would land on 18, 13, 8 and 3 kHz without oversampling.
        let y = tone(5_000.0, NOMINAL, 0.6);
        let fundamental = lab::level_at(&y, SR, 5_000.0);
        assert!(lab::level_at(&y, SR, 3_000.0) - fundamental < -55.0);
        assert!(lab::level_at(&y, SR, 8_000.0) - fundamental < -50.0);
    }
}
