//! Keeping the sound going with as little delay as possible.
//!
//! Windows takes one *period* of sound from us at a time and signals after each. More queued sound
//! survives more hiccups but is heard later. [`Cushion`] starts with the least that normally works
//! and adds a period only when the sound really ran out; [`Deadline`] notices when it did.
//!
//! Writing later in each period would shave off a little more. On the Realtek driver this was
//! measured with, writing 3 ms late saved 3 ms, but from 4 ms on Windows sometimes came early and
//! found nothing. That is too close to an audible gap for a difference nobody feels; whoever wants
//! a quick answer switches on fast response, where [`Pace`] says how much to keep queued.

/// Tells a pattern of dropouts from a single accident.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dropouts {
    last: Option<f64>,
}

impl Dropouts {
    /// Closer together than this many seconds is a pattern.
    const PATTERN_SECS: f64 = 10.0;
    /// Closer together than this belongs to the same hiccup, or to a change that has not settled
    /// yet.
    const SAME_HICCUP_SECS: f64 = 0.2;

    /// The sound ran out at `now` (seconds). True if it also did a short while ago.
    pub fn again(&mut self, now: f64) -> bool {
        if !now.is_finite() {
            return false;
        }
        if let Some(last) = self.last {
            let gap = now - last;
            if gap < Self::SAME_HICCUP_SECS {
                return false;
            }
            self.last = Some(now);
            gap < Self::PATTERN_SECS
        } else {
            self.last = Some(now);
            false
        }
    }
}

/// How far ahead of the speakers to write in fast response. Starts short and grows by a third
/// whenever the computer cannot keep up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    millis: f32,
}

impl Default for Pace {
    fn default() -> Self {
        // Four 1 ms wake-ups of headroom. Repeated misses grow this independently
        // of the callback size and the driver's (often much larger) buffer.
        Self { millis: 4.0 }
    }
}

impl Pace {
    /// Beyond this it would soon be no faster than the ordinary way.
    const SLOWEST: f32 = 20.0;

    pub fn millis(self) -> f32 {
        self.millis
    }

    pub fn frames(self, rate: u32) -> u32 {
        (self.millis / 1000.0 * rate as f32) as u32
    }

    /// Never ask for less headroom than the driver's own period allows.
    pub fn at_least(self, millis: f32) -> Self {
        if !millis.is_finite() {
            return self;
        }
        Self {
            millis: millis.clamp(self.millis, Self::SLOWEST),
        }
    }

    /// Allow more time from now on.
    pub fn slow_down(&mut self) {
        self.millis = (self.millis * 4.0 / 3.0).min(Self::SLOWEST);
    }
}

/// How many frames to keep queued.
#[derive(Clone, Copy, Debug)]
pub struct Cushion {
    period: u32,
    frames: u32,
    max: u32,
    rate: f64,
    dropouts: Dropouts,
}

impl Cushion {
    pub fn new(period: u32, buffer: u32, rate: u32) -> Self {
        let period = period.max(1);
        let rate = rate.max(1);
        // Keep a second period only on devices waking more often than every 2 ms.
        // At 128 frames / 48 kHz a spare would add 2.67 ms to every pluck.
        let long = period as f64 / rate as f64 >= 0.002;
        let max = buffer.max(period);
        let frames = if long {
            period
        } else {
            period.saturating_mul(2)
        }
        .min(max);
        Self {
            period,
            frames,
            max,
            rate: rate as f64,
            dropouts: Dropouts::default(),
        }
    }

    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// The sound ran out at `now` (seconds). Grows the cushion if it happened recently before.
    pub fn dropout(&mut self, now: f64) {
        if self.dropouts.again(now) {
            self.frames = (self.frames + self.period).min(self.max);
        }
    }

    pub fn millis(&self) -> f32 {
        (self.frames as f64 / self.rate * 1000.0) as f32
    }
}

/// Works out when the queued sound will have been used up.
#[derive(Clone, Copy, Debug)]
pub struct Deadline {
    period_secs: f64,
    rate: f64,
    /// Our estimate of when Windows last took a period; wake-ups are never early, only late.
    last_take: Option<f64>,
    runs_out: Option<f64>,
}

impl Deadline {
    pub fn new(period: u32, rate: u32) -> Self {
        let period = period.max(1);
        let rate = rate.max(1);
        Self {
            period_secs: period as f64 / rate as f64,
            rate: rate as f64,
            last_take: None,
            runs_out: None,
        }
    }

    /// We were signalled at `now` (seconds).
    pub fn woke(&mut self, now: f64) {
        let Some(last) = self.last_take else {
            self.last_take = Some(now);
            return;
        };
        let elapsed = ((now - last) / self.period_secs).max(0.0);
        // A late wake beyond half a period still belongs to the same period, not an early next
        // one; only a signal close to the next tick (or right after a late start) snaps earlier.
        let periods = if elapsed < 0.5 {
            0.0
        } else if elapsed < 1.0 {
            1.0
        } else {
            (elapsed + 0.05).floor()
        };
        let expected = last + periods * self.period_secs;
        // Trust early signals at once and drift slowly otherwise, as the sound card's clock differs
        // slightly from the computer's.
        self.last_take = Some(if now < expected {
            now
        } else {
            expected + (now - expected) * 0.01
        });
    }

    /// We finished writing at `now`, leaving `queued` frames. Returns true if the sound had already
    /// run out by then.
    pub fn wrote(&mut self, now: f64, queued: u32) -> bool {
        let slack = self.period_secs * 0.25;
        let late = self.runs_out.is_some_and(|t| now > t + slack);
        if late {
            self.last_take = Some(now);
        }
        // Everything queued is taken period by period; the one after that finds nothing.
        self.runs_out = self
            .last_take
            .map(|t| t + queued as f64 / self.rate + self.period_secs);
        late
    }
}

/// Share of the available time spent rendering: rises at once, falls slowly, so peaks stay visible.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoadMeter(f32);

impl LoadMeter {
    pub fn update(&mut self, spent_secs: f64, audio_secs: f64) -> f32 {
        let now = (spent_secs / audio_secs.max(1e-6)) as f32;
        self.0 = if now > self.0 {
            now
        } else {
            self.0 + (now - self.0) * 0.02
        };
        self.0.min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// Run a perfect clock with the given extra delays per period; returns the dropouts found.
    fn simulate(period: u32, queued: u32, delays: &[f64]) -> usize {
        let p = period as f64 / RATE as f64;
        let mut deadline = Deadline::new(period, RATE);
        let (mut done, mut dropouts) = (0.0, 0);
        for (i, delay) in delays.iter().enumerate() {
            let woke = 5.0 + i as f64 * p + delay;
            // Signals during a stall merge into one.
            if woke < done {
                continue;
            }
            deadline.woke(woke);
            done = woke + p * 0.2;
            dropouts += deadline.wrote(done, queued) as usize;
        }
        dropouts
    }

    #[test]
    fn steady_playback_has_no_dropouts() {
        let jitter: Vec<f64> = (0..5000).map(|i| (i * 7 % 11) as f64 * 0.00005).collect();
        assert_eq!(simulate(128, 128, &jitter), 0);
        assert_eq!(simulate(480, 480, &jitter), 0);
    }

    #[test]
    fn a_long_stall_is_one_dropout() {
        let mut delays = vec![0.0; 400];
        delays[200] = 0.05;
        assert_eq!(simulate(480, 480, &delays), 1);
        assert_eq!(simulate(128, 256, &delays), 1);
    }

    #[test]
    fn a_spare_period_hides_a_short_stall() {
        let mut delays = vec![0.0; 400];
        delays[200] = 0.0025;
        assert_eq!(simulate(128, 256, &delays), 0);
    }

    #[test]
    fn the_cushion_grows_only_for_repeated_dropouts() {
        let mut c = Cushion::new(128, 400, RATE);
        assert_eq!(c.frames(), 128);
        c.dropout(1.0);
        assert_eq!(c.frames(), 128, "one accident costs no latency");
        c.dropout(30.0);
        assert_eq!(c.frames(), 128);
        c.dropout(33.0);
        assert_eq!(c.frames(), 256);
        c.dropout(34.0);
        assert_eq!(c.frames(), 384);
        c.dropout(35.0);
        assert_eq!(c.frames(), 400, "never more than the buffer holds");
        assert_eq!(Cushion::new(64, 256, RATE).frames(), 128);
        assert_eq!(
            Cushion::new(480, 1056, RATE).frames(),
            480,
            "a long period needs no spare"
        );
    }

    #[test]
    fn a_fast_stream_slows_down_step_by_step_and_then_stops() {
        let mut pace = Pace::default();
        let mut last = pace.frames(48_000);
        assert_eq!(last, 192);
        for _ in 0..3 {
            pace.slow_down();
            assert!(pace.frames(48_000) > last);
            last = pace.frames(48_000);
        }
        (0..9).for_each(|_| pace.slow_down());
        assert_eq!(pace.frames(48_000), 960);
    }

    #[test]
    fn load_shows_peaks_and_recovers() {
        let mut m = LoadMeter::default();
        assert!((m.update(0.001, 0.01) - 0.1).abs() < 1e-6);
        assert!((m.update(0.008, 0.01) - 0.8).abs() < 1e-6);
        let after = (0..300).map(|_| m.update(0.001, 0.01)).last().unwrap();
        assert!(after < 0.11);
        assert_eq!(m.update(9.0, 0.01), 1.0);
    }

    #[test]
    fn late_wake_jitter_within_a_short_period_is_not_a_dropout() {
        let mut delays = vec![0.0; 400];
        // At 128 frames / 48 kHz (2.67 ms), a 1.5 ms wake delay is past half a period yet finishes
        // well in time; it must not shift the clock phase and turn a later 1.8 ms wake into a gap.
        delays[200] = 0.0015;
        delays[205] = 0.0018;
        assert_eq!(simulate(128, 128, &delays), 0);

        let mut stall = vec![0.0; 400];
        stall[200] = 0.003;
        assert_eq!(simulate(128, 128, &stall), 1);
    }

    #[test]
    fn one_hiccup_burst_does_not_cascade_dropouts() {
        let mut d = Dropouts::default();
        assert!(!d.again(1.0));
        for t in [1.001, 1.002, 1.01, 1.05, 1.15] {
            assert!(!d.again(t), "same hiccup at {t}");
        }
        assert!(d.again(1.25), "sustained underruns grow after settling");
        assert!(!d.again(1.26), "does not cascade on the next tick");
        assert!(d.again(1.5), "still failing grows another step");
        assert!(!d.again(f64::NAN));
    }

    #[test]
    fn pace_respects_driver_floor() {
        let fast = Pace::default();
        assert_eq!(fast.at_least(3.0), fast);
        assert_eq!(fast.at_least(4.0), fast);
        assert_eq!(fast.at_least(6.0).millis(), 6.0);
        assert_eq!(fast.at_least(50.0).millis(), Pace::SLOWEST);
        assert_eq!(fast.at_least(f32::NAN), fast);
    }
}
