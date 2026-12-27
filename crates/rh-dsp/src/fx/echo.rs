//! Tempo-synced ping-pong echo behind the Echo macro.
//!
//! The left side answers after a dotted eighth, the right after a quarter, and each feeds the
//! other, so repeats bounce across and always land on a sixteenth. Every pass through the loop is
//! darker and slightly saturated, like tape. The macro raises level and number of repeats together.

use super::parts::{flush, sin_turn, soft, Line, OnePole, Phase};
use super::smooth::Smooth;
use rh_model::EchoKind;

/// Slowest tempo with full-length echoes. Below it they come twice as often, still in time.
const SLOWEST_BPM: f32 = 40.0;
/// A tempo change bends the pitch of ringing echoes by at most this ratio.
const MAX_BEND: f64 = 0.18;
/// Quieter than this (about -120 dB) counts as silence.
const SILENCE: f32 = 1e-6;

pub struct Echo {
    kind: EchoKind,
    phase: Phase,
    amount: Smooth,
    left: Side,
    right: Side,
    /// Samples written since the last clear. Older memory is never read, so clearing is instant.
    valid: usize,
    /// Fades new input in after a clear, so echoes never start with a step.
    intake: f32,
    /// The footswitch: switched off, nothing new comes in, and what is in there rings out.
    fed: bool,
    feed: f32,
    feed_step: f32,
    /// Samples to ignore after a kill, while chorus and the like upstream drain.
    deaf: usize,
    /// Counts down while `kill` fades the tail.
    fade: f32,
    dying: bool,
    /// Consecutive silent samples written.
    quiet: usize,
    low_cut: f32,
    high_cut: f32,
    glide: f64,
    ramp: f32,
    sample_rate: f32,
}

struct Side {
    line: Line,
    beats: f32,
    delay: f64,
    target: f64,
    dark: OnePole,
    lean: OnePole,
}

impl Side {
    fn new(sample_rate: f32, beats: f32) -> Self {
        let longest = beats * 60.0 / SLOWEST_BPM * sample_rate;
        Self {
            line: Line::new(longest as usize + 4),
            beats,
            delay: 1.0,
            target: 1.0,
            dark: OnePole::default(),
            lean: OnePole::default(),
        }
    }

    /// The next repeat, already toned for both the output and the loop.
    #[inline]
    fn read(&mut self, echo: &Loop) -> f32 {
        if self.delay != self.target {
            let gap = self.target - self.delay;
            if gap.abs() < 1e-3 {
                self.delay = self.target;
            } else {
                self.delay += (gap * echo.glide).clamp(-MAX_BEND, MAX_BEND);
            }
        }
        // Read each reversed head only inside fresh history, including cubic neighbours.
        if echo.kind == EchoKind::Reverse {
            return super::grains(echo.phase, self.delay as f32 - echo.span, echo.span, |d| {
                if d as usize + 3 > echo.valid {
                    0.0
                } else {
                    self.line.read(d)
                }
            });
        }
        // Clock drift only shortens a bucket brigade, even at the slowest tempo.
        let delay = self.delay - echo.drift as f64;
        let whole = delay as usize;
        if whole + 3 > echo.valid {
            return 0.0;
        }
        let x = self.line.tap_between(whole, (delay - whole as f64) as f32);
        if echo.kind == EchoKind::Digital {
            return x;
        }
        self.lean
            .high(self.dark.low(x, echo.high_cut), echo.low_cut)
    }
}

/// What both sides need to know for one sample.
struct Loop {
    kind: EchoKind,
    phase: f32,
    span: f32,
    drift: f32,
    glide: f64,
    valid: usize,
    high_cut: f32,
    low_cut: f32,
}

impl Echo {
    /// Keep the original tape repeats for patches without a delay type.
    pub fn new(sample_rate: f32, amount: f32, bpm: f32) -> Self {
        Self::with_kind(sample_rate, amount, bpm, EchoKind::Tape)
    }

    /// Reserve both lines once, including the entire reverse grain history.
    pub fn with_kind(sample_rate: f32, amount: f32, bpm: f32, kind: EchoKind) -> Self {
        // A shared clock keeps the stereo pair in time through tempo changes.
        let mut echo = Self {
            kind,
            phase: Phase::default(),
            amount: Smooth::new(sample_rate, 0.04, amount.clamp(0.0, 1.0)),
            left: Side::new(sample_rate, 0.75),
            right: Side::new(sample_rate, 1.0),
            valid: 0,
            intake: 0.0,
            fed: true,
            feed: 1.0,
            feed_step: 1.0 / (0.008 * sample_rate),
            deaf: 0,
            fade: 1.0,
            dying: false,
            quiet: 0,
            low_cut: OnePole::coef(sample_rate, 160.0),
            high_cut: OnePole::coef(
                sample_rate,
                if kind == EchoKind::Analog {
                    1_650.0
                } else {
                    3_400.0
                },
            ),
            glide: 1.0 / (0.09 * sample_rate as f64),
            ramp: 1.0 / (0.005 * sample_rate),
            sample_rate,
        };
        echo.set_tempo(bpm);
        echo
    }

    pub fn set(&mut self, amount: f32) {
        self.amount.set(amount.clamp(0.0, 1.0));
    }

    /// Switched off, it answers nothing new, but lets what it has heard ring out.
    pub fn switch(&mut self, on: bool) {
        self.fed = on;
    }

    /// Quarter notes per minute. Ringing echoes glide to the new time like a tape machine.
    pub fn set_tempo(&mut self, bpm: f32) {
        if !(bpm.is_finite() && bpm > 0.0) {
            return;
        }
        let mut bpm = bpm.min(1000.0);
        while bpm < SLOWEST_BPM {
            bpm *= 2.0;
        }
        for side in [&mut self.left, &mut self.right] {
            side.target = (side.beats * 60.0 / bpm * self.sample_rate).round() as f64;
            if self.valid == 0 {
                side.delay = side.target;
            }
        }
    }

    /// Fade the tail out within a few milliseconds and forget it.
    pub fn kill(&mut self) {
        self.dying = self.valid > 0;
        self.deaf = (0.03 * self.sample_rate) as usize;
    }

    /// Nothing is ringing and nothing will.
    pub fn silent(&self) -> bool {
        self.valid == 0
    }

    /// Finish pending changes at once. Only for use in silence.
    pub fn settle(&mut self) {
        self.amount.snap();
        self.feed = self.fed as u8 as f32;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.amount.off() {
            return self.forget();
        }
        if !self.fed && self.feed == 0.0 && self.silent() {
            return;
        }
        for (a, b) in l.iter_mut().zip(r) {
            let amount = self.amount.tick();
            let (x, y) = self.tick(*a, *b, amount);
            *a += x;
            *b += y;
        }
    }

    /// Advance the loop once, keeping the feedback below unity for every clock mode.
    #[inline]
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        self.deaf = self.deaf.saturating_sub(1);
        let step = if self.fed {
            self.feed_step
        } else {
            -self.feed_step
        };
        self.feed = (self.feed + step).clamp(0.0, 1.0);
        // Preserve independent digital inputs, including out-of-phase stereo ambience.
        let (left, right) = if self.deaf > 0 {
            (0.0, 0.0)
        } else if self.kind == EchoKind::Digital {
            (l * self.feed, r * self.feed)
        } else {
            let mono = 0.5 * (l + r) * self.feed;
            (mono, mono)
        };
        if self.valid == 0 {
            if left.abs().max(right.abs()) < SILENCE {
                return (0.0, 0.0);
            }
            self.left.delay = self.left.target;
            self.right.delay = self.right.target;
        }
        // A delay slope of two reads backwards at real time, even at 1000 BPM.
        let span = 0.04 * self.sample_rate;
        let (phase, drift) = match self.kind {
            EchoKind::Reverse => (self.phase.step(2.0 / span), 0.0),
            EchoKind::Analog => (
                0.0,
                0.0011
                    * self.sample_rate
                    * (1.0 + sin_turn(self.phase.step(0.71 / self.sample_rate))),
            ),
            _ => (0.0, 0.0),
        };
        let now = Loop {
            kind: self.kind,
            phase,
            span,
            drift,
            glide: self.glide,
            valid: self.valid,
            high_cut: self.high_cut,
            low_cut: self.low_cut,
        };
        let (x, y) = (self.left.read(&now), self.right.read(&now));

        let feedback = 0.2 + 0.52 * amount;
        self.intake = (self.intake + self.ramp).min(1.0);
        // Keep the original tape bounce softer on the right while digital retains stereo balance.
        let left = left * self.intake;
        let mut right = right * self.intake;
        if self.kind != EchoKind::Digital {
            right *= 0.7;
        }
        // Bound the linear clocks without adding saturation at normal levels.
        let record = |x: f32| {
            flush(match self.kind {
                EchoKind::Digital | EchoKind::Reverse => x.clamp(-2.0, 2.0),
                _ => warm(x),
            })
        };
        let to_left = record(left + feedback * y);
        let to_right = record(right + feedback * x);
        self.left.line.push(to_left);
        self.right.line.push(to_right);
        self.valid = (self.valid + 1).min(usize::MAX / 2);

        let level = 0.85 * amount * self.fade;
        self.watch(to_left, to_right);
        (x * level, y * level)
    }

    /// Finish a kill, and go to sleep once every repeat has died away.
    #[inline]
    fn watch(&mut self, a: f32, b: f32) {
        if self.dying {
            self.fade -= self.ramp;
            if self.fade <= 0.0 {
                self.forget();
            }
            return;
        }
        self.quiet = if a.abs().max(b.abs()) < SILENCE {
            self.quiet + 1
        } else {
            0
        };
        if self.quiet as f64 > self.left.delay.max(self.right.delay) + 8.0 {
            self.forget();
        }
    }

    /// Invalidate old taps in constant time after a kill or a silent tail.
    fn forget(&mut self) {
        self.phase = Phase::default();
        self.valid = 0;
        self.intake = 0.0;
        self.quiet = 0;
        self.fade = 1.0;
        self.dying = false;
        for side in [&mut self.left, &mut self.right] {
            side.dark = OnePole::default();
            side.lean = OnePole::default();
        }
    }
}

impl super::swap::Part for Echo {
    /// Render a prepared delay while routing or clock mode fades.
    fn play(&mut self, l: &mut [f32], r: &mut [f32], _: &[f32]) {
        self.process(l, r);
    }
    /// Preserve repeats across ordinary knob and tempo changes.
    fn follow(&mut self, other: &Self) -> bool {
        self.kind == other.kind
    }
    /// Finish a silent macro change before listening again.
    fn settle(&mut self) {
        self.settle();
    }
    /// Invalidate ringing audio when the track stops.
    fn clear(&mut self) {
        self.forget();
    }
}

/// Transparent at normal levels, holds back a loop that builds up.
#[inline]
fn warm(x: f32) -> f32 {
    soft(x * 0.9) * (1.0 / 0.9)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    /// Feed a 5 ms burst and return it with everything that comes back.
    fn answer(echo: &mut Echo, secs: f32) -> (Vec<f32>, Vec<f32>) {
        let n = (secs * SR) as usize;
        // A decaying buzz, so there is treble to lose.
        let mut l: Vec<f32> = (0..n)
            .map(|i| {
                if i < 240 {
                    0.6 - (i % 24) as f32 * 0.05
                } else {
                    0.0
                }
            })
            .collect();
        let mut r = l.clone();
        l.chunks_mut(100)
            .zip(r.chunks_mut(100))
            .for_each(|(l, r)| echo.process(l, r));
        (l, r)
    }

    fn level(x: &[f32], at: f32) -> f32 {
        let i = (at * SR) as usize;
        lab::db(lab::rms(&x[i..i + 480]))
    }

    #[test]
    fn repeats_land_on_the_dotted_eighth_and_the_quarter() {
        let bpm = 90.0;
        let beat = 60.0 / bpm;
        let (l, r) = answer(&mut Echo::new(SR, 0.6, bpm), 4.0);
        assert!(level(&l, 0.75 * beat) > -40.0 && level(&r, 0.75 * beat) < -90.0);
        assert!(level(&r, beat) > -40.0 && level(&l, beat) < -70.0);
        // Second generation: softer and darker.
        let (first, second) = (0.75 * beat, 1.75 * beat);
        assert!(level(&r, second) < level(&l, first) - 3.0);
        let part = |x: &[f32], at: f32| x[(at * SR) as usize..][..1024].to_vec();
        assert!(lab::centroid(&part(&r, second), SR) < lab::centroid(&part(&l, first), SR) * 0.97);
    }

    #[test]
    fn slow_tempos_fold_to_half_time() {
        let mut echo = Echo::new(SR, 0.6, 30.0);
        assert_eq!(echo.right.target, 48_000.0);
        echo.set_tempo(f32::NAN);
        echo.set_tempo(0.0);
        assert_eq!(echo.right.target, 48_000.0);
    }

    #[test]
    fn full_feedback_dies_away_and_sleeps() {
        let mut echo = Echo::new(SR, 1.0, 120.0);
        let (l, _) = answer(&mut echo, 30.0);
        assert!(lab::peak(&l) <= 1.0);
        assert!(echo.silent(), "tail must end");
    }

    #[test]
    fn kill_silences_within_ten_milliseconds() {
        let mut echo = Echo::new(SR, 0.9, 200.0);
        let x: Vec<f32> = (0..24_000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
        let (mut l, mut r) = (x.clone(), x);
        echo.process(&mut l, &mut r);
        echo.kill();
        let (mut l, mut r) = (vec![0.0; 24_000], vec![0.0; 24_000]);
        echo.process(&mut l, &mut r);
        assert!(lab::peak(&l[..200]) > 0.01, "was ringing");
        assert_eq!(lab::peak(&l[480..]).max(lab::peak(&r[480..])), 0.0);
        assert!(lab::max_step(&l) < 0.05 && lab::max_step(&r) < 0.05);
    }

    #[test]
    fn switched_off_it_rings_out_and_then_rests() {
        let mut echo = Echo::new(SR, 0.35, 120.0);
        let hum = |i: usize| 0.3 * (i as f32 * 0.05).sin();
        let mut out = Vec::new();
        for block in 0..9_000 {
            let mut l: [f32; 64] = std::array::from_fn(|i| hum(block * 64 + i));
            let mut r = l;
            if block == 400 {
                echo.switch(false);
            }
            echo.process(&mut l, &mut r);
            out.extend(l.iter().enumerate().map(|(i, x)| x - hum(block * 64 + i)));
        }
        let off = 400 * 64;
        assert!(
            level(&out, off as f32 / SR + 0.3) > -40.0,
            "still answering"
        );
        assert!(lab::max_step(&out[off..]) < 0.03, "without a click");
        assert!(
            echo.silent() && lab::peak(&out[570_000..]) < 1e-6,
            "then done"
        );
    }

    #[test]
    fn tempo_changes_glide() {
        let mut echo = Echo::new(SR, 0.8, 100.0);
        let mut worst = 0.0f32;
        let mut t = 0usize;
        let mut last = [0.0f32; 2];
        for block in 0..1500 {
            if block > 400 && block % 60 == 0 {
                echo.set_tempo(80.0 + (block % 7) as f32 * 9.0);
            }
            let x: Vec<f32> = (t..t + 64).map(|i| 0.2 * (i as f32 * 0.04).sin()).collect();
            t += 64;
            let (mut l, mut r) = (x.clone(), x.clone());
            echo.process(&mut l, &mut r);
            for i in 0..64 {
                let wet = [l[i] - x[i], r[i] - x[i]];
                worst = worst
                    .max((wet[0] - last[0]).abs())
                    .max((wet[1] - last[1]).abs());
                last = wet;
            }
        }
        echo.process(&mut [0.0; 96_000], &mut [0.0; 96_000]);
        // A 305 Hz wave of this size moves about 0.02 per sample; a jump would show as much more.
        assert!(worst < 0.035, "{worst}");
        assert_eq!(echo.right.delay, echo.right.target);
    }
}
