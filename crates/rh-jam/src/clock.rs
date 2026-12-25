//! What time is it on the other computer?

use crate::Ms;
use std::collections::VecDeque;

/// Samples kept, about two minutes' worth.
const KEEP: usize = 64;
const MAX_AGE_MS: Ms = 150_000.0;
/// Clocks in computers differ by up to about this much, which is 6 ms a minute.
const USUAL_DRIFT: f64 = 1e-4;
const MAX_DRIFT: f64 = 1e-3;
/// Clock steps in browsers and the time between reading a clock and sending.
const GRAIN_MS: Ms = 0.5;

/// A guest's idea of the host's clock, from pings and pongs.
///
/// The way there and back takes `(t3 - t0) - (t2 - t1)`, and the host's clock is ahead by
/// `((t1 - t0) + (t2 - t3)) / 2` if both ways take equally long. A message that had to queue
/// somewhere makes that wrong by at most half its extra time, so quick exchanges count far more than
/// slow ones. A line through them also takes in that one clock runs a little faster.
#[derive(Clone, Debug, Default)]
pub struct Clock {
    samples: VecDeque<Sample>,
    /// Samples in a row that cannot be true if the line is.
    against: Vec<Sample>,
    line: Option<Line>,
    taken: u32,
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    /// Halfway through, on this computer's clock.
    at: Ms,
    offset: Ms,
    round_trip: Ms,
}

/// The host's clock is ahead by `offset` at the time `at`, and gains `drift` per millisecond.
#[derive(Clone, Copy, Debug)]
struct Line {
    at: Ms,
    offset: Ms,
    drift: f64,
    /// How wrong it can be if the quickest trip took all its time one way.
    doubt: Ms,
}

impl Line {
    fn offset_at(&self, here: Ms) -> Ms {
        self.offset + self.drift * (here - self.at)
    }
}

impl Clock {
    pub fn new() -> Self {
        Self::default()
    }

    /// A pong came back. `t0` and `t3` are this computer's times of sending and receiving, `t1` and
    /// `t2` the host's. False when the numbers make no sense, which changes nothing.
    pub fn sample(&mut self, t0: Ms, t1: Ms, t2: Ms, t3: Ms) -> bool {
        let Some(sample) = Sample::from_times(t0, t1, t2, t3) else {
            return false;
        };
        if self.contradicts(&sample) {
            self.against.push(sample);
            if self.against.len() < 2 {
                return true;
            }
            // One of the clocks was set, or a computer slept. Start over from what is true now.
            self.samples.clear();
            self.samples.extend(self.against.drain(..));
        } else {
            self.against.clear();
            self.samples.push_back(sample);
        }
        self.taken = self.taken.saturating_add(1);
        while self.samples.len() > KEEP || self.samples[0].at < sample.at - MAX_AGE_MS {
            self.samples.pop_front();
        }
        self.line = Some(fit(&self.samples));
        true
    }

    /// The true offset lies within half a round trip of every sample, those behind the line included.
    /// If there is no such place, something has changed.
    fn contradicts(&self, sample: &Sample) -> bool {
        self.line.is_some_and(|line| {
            let distance = (line.offset_at(sample.at) - sample.offset).abs();
            distance > sample.round_trip / 2.0 + line.doubt + 4.0 * GRAIN_MS
        })
    }

    /// The host's time at the moment that this computer calls `here`.
    pub fn to_host(&self, here: Ms) -> Option<Ms> {
        self.line.map(|line| here + line.offset_at(here))
    }

    /// The moment here at which the host's clock shows `there`.
    pub fn to_guest(&self, there: Ms) -> Option<Ms> {
        let line = self.line?;
        Some((there - line.offset + line.drift * line.at) / (1.0 + line.drift))
    }

    /// Typical time a message takes one way, lately.
    pub fn delay_ms(&self) -> Option<Ms> {
        self.round_trips().map(|(middle, _)| middle / 2.0)
    }

    /// How much later than that messages sometimes are.
    pub fn jitter_ms(&self) -> Option<Ms> {
        self.round_trips().map(|(middle, slow)| slow - middle)
    }

    /// The middle one and a slow one of the latest round trips.
    fn round_trips(&self) -> Option<(Ms, Ms)> {
        let latest = self.samples.iter().rev().take(15);
        let mut trips: Vec<Ms> = latest.map(|s| s.round_trip).collect();
        trips.sort_by(Ms::total_cmp);
        let slow = trips.get(trips.len().saturating_sub(1) * 9 / 10)?;
        Some((trips[trips.len() / 2], *slow))
    }

    /// How long to wait until the next ping: often at first, then every two seconds.
    pub fn next_ping_ms(&self) -> Ms {
        match self.taken {
            0..=7 => 120.0,
            8..=15 => 500.0,
            _ => 2000.0,
        }
    }
}

impl Sample {
    fn from_times(t0: Ms, t1: Ms, t2: Ms, t3: Ms) -> Option<Self> {
        let sane = [t0, t1, t2, t3].iter().all(|t| t.abs() < 1e13);
        let round_trip = (t3 - t0) - (t2 - t1);
        let possible = t3 >= t0 && t2 >= t1 && (-2.0 * GRAIN_MS..20_000.0).contains(&round_trip);
        (sane && possible).then(|| Self {
            at: (t0 + t3) / 2.0,
            offset: ((t1 - t0) + (t2 - t3)) / 2.0,
            round_trip: round_trip.max(0.0),
        })
    }
}

/// Weighted least squares, with a gentle pull towards clocks that run alike, so that a few seconds
/// of samples do not invent a drift.
fn fit(samples: &VecDeque<Sample>) -> Line {
    let quickest = samples.iter().map(|s| s.round_trip).fold(Ms::MAX, Ms::min);
    let weight = |s: &Sample| ((s.round_trip - quickest) / 2.0 + GRAIN_MS).powi(-2);
    let total: f64 = samples.iter().map(weight).sum();
    let mean = |of: fn(&Sample) -> f64| -> f64 {
        samples.iter().map(|s| weight(s) * of(s)).sum::<f64>() / total
    };
    let (at, offset) = (mean(|s| s.at), mean(|s| s.offset));
    let (mut spread, mut slope) = (USUAL_DRIFT.powi(-2), 0.0);
    for s in samples {
        spread += weight(s) * (s.at - at).powi(2);
        slope += weight(s) * (s.at - at) * (s.offset - offset);
    }
    let drift = (slope / spread).clamp(-MAX_DRIFT, MAX_DRIFT);
    Line {
        at,
        offset,
        drift,
        doubt: quickest / 2.0,
    }
}

/// Decides between right away and one loop later without flapping between them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pace {
    later: bool,
    measured: bool,
    /// Since when the other way would be better.
    doubt: Option<Ms>,
}

impl Pace {
    /// Up to here, playing together right away works.
    pub const NEAR_MS: Ms = 30.0;
    /// To change over, the delay has to be clearly on the other side for a while.
    const TOO_FAR_MS: Ms = 36.0;
    const CLOSE_AGAIN_MS: Ms = 22.0;
    const LEAVE_AFTER_MS: Ms = 3_000.0;
    const RETURN_AFTER_MS: Ms = 10_000.0;

    /// `delay_ms` is the way from one player to the other. True means one loop later.
    pub fn update(&mut self, now: Ms, delay_ms: Ms) -> bool {
        if !self.measured {
            (self.measured, self.later) = (true, delay_ms > Self::NEAR_MS);
            return self.later;
        }
        let (better_change, patience) = if self.later {
            (delay_ms < Self::CLOSE_AGAIN_MS, Self::RETURN_AFTER_MS)
        } else {
            (delay_ms > Self::TOO_FAR_MS, Self::LEAVE_AFTER_MS)
        };
        if !better_change {
            self.doubt = None;
        } else if now - *self.doubt.get_or_insert(now) >= patience {
            (self.later, self.doubt) = (!self.later, None);
        }
        self.later
    }

    pub fn later(&self) -> bool {
        self.later
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::Dice;

    /// Two computers and the network between them.
    struct Pair {
        dice: Dice,
        ahead: Ms,
        drift: f64,
        /// Least time there and back again, and how much more it may be.
        there: Ms,
        back: Ms,
        jitter: Ms,
    }

    impl Pair {
        fn new(seed: u64) -> Self {
            Self {
                dice: Dice::new(seed),
                ahead: 123_456.0,
                drift: 0.0,
                there: 40.0,
                back: 40.0,
                jitter: 0.0,
            }
        }

        fn host_time(&self, here: Ms) -> Ms {
            here + self.ahead + here * self.drift
        }

        /// Mostly on time, sometimes very late, as on real networks.
        fn late(&mut self) -> Ms {
            self.dice.unit().powi(4) * self.jitter
        }

        fn ping(&mut self, clock: &mut Clock, here: Ms) -> Ms {
            let there = here + self.there + self.late();
            let sent = there + self.dice.unit() * 3.0;
            let home = sent + self.back + self.late();
            assert!(clock.sample(here, self.host_time(there), self.host_time(sent), home));
            home
        }

        fn error(&self, clock: &Clock, here: Ms) -> Ms {
            clock.to_host(here).unwrap() - self.host_time(here)
        }
    }

    #[test]
    fn the_first_answer_is_already_close() {
        let mut pair = Pair::new(1);
        let mut clock = Clock::new();
        assert_eq!(clock.to_host(0.0), None);
        pair.ping(&mut clock, 0.0);
        assert!(pair.error(&clock, 100.0).abs() < 1.0);
        assert!((clock.delay_ms().unwrap() - 40.0).abs() < 0.1);
    }

    #[test]
    fn an_uneven_network_and_a_fast_clock_cost_a_few_milliseconds() {
        for (jitter, usual, worst) in [(30.0, 0.2, 2.0), (120.0, 0.4, 6.0)] {
            let (mut sum, mut count) = (0.0, 0);
            for seed in 0..40 {
                let mut pair = Pair::new(seed);
                (pair.jitter, pair.drift) = (jitter, 8e-5);
                let mut clock = Clock::new();
                let mut here = 0.0;
                while here < 600_000.0 {
                    pair.ping(&mut clock, here);
                    here += clock.next_ping_ms();
                    if here > 20_000.0 {
                        let error = pair.error(&clock, here);
                        assert!(error.abs() < worst, "seed {seed}: off by {error}");
                        (sum, count) = (sum + error.abs(), count + 1);
                    }
                }
            }
            let mean = sum / count as f64;
            assert!(mean < usual, "{mean} on average");
        }
    }

    #[test]
    fn the_clock_never_jumps_noticeably_once_settled() {
        let mut pair = Pair::new(9);
        (pair.jitter, pair.drift) = (80.0, -5e-5);
        let mut clock = Clock::new();
        let mut before = 0.0;
        for i in 0..400 {
            let here = i as f64 * 2000.0;
            pair.ping(&mut clock, here);
            let error = pair.error(&clock, here);
            if i > 20 {
                assert!((error - before).abs() < 1.0, "from {before} to {error}");
            }
            before = error;
        }
    }

    #[test]
    fn there_and_back_agree() {
        let mut pair = Pair::new(2);
        (pair.jitter, pair.drift) = (30.0, 2e-4);
        let mut clock = Clock::new();
        for i in 0..60 {
            pair.ping(&mut clock, i as f64 * 2000.0);
        }
        let here = 130_000.0;
        let back = clock.to_guest(clock.to_host(here).unwrap()).unwrap();
        assert!((back - here).abs() < 1e-6);
    }

    #[test]
    fn after_a_computer_slept_two_answers_are_enough() {
        let mut pair = Pair::new(4);
        let mut clock = Clock::new();
        for i in 0..40 {
            pair.ping(&mut clock, i as f64 * 2000.0);
        }
        pair.ahead += 30_000.0;
        pair.ping(&mut clock, 80_000.0);
        pair.ping(&mut clock, 82_000.0);
        assert!(pair.error(&clock, 82_100.0).abs() < 1.0);
    }

    #[test]
    fn one_impossible_answer_is_not_believed() {
        let mut pair = Pair::new(4);
        let mut clock = Clock::new();
        for i in 0..40 {
            pair.ping(&mut clock, i as f64 * 2000.0);
        }
        assert!(clock.sample(80_000.0, 5.0, 6.0, 80_080.0));
        assert!(pair.error(&clock, 81_000.0).abs() < 1.0);
    }

    #[test]
    fn nonsense_is_turned_down() {
        let mut clock = Clock::new();
        for [t0, t1, t2, t3] in [
            [0.0, f64::NAN, 1.0, 2.0],
            [0.0, f64::INFINITY, f64::INFINITY, 2.0],
            [10.0, 0.0, 1.0, 5.0],
            [0.0, 9.0, 1.0, 5.0],
            [0.0, 0.0, 90.0, 5.0],
            [0.0, 0.0, 1.0, 1e9],
            [0.0, 1e300, 1e300, 1.0],
        ] {
            assert!(!clock.sample(t0, t1, t2, t3));
        }
        assert_eq!(clock.to_host(1.0), None);
        assert_eq!(clock.delay_ms(), None);
        assert_eq!(clock.jitter_ms(), None);
    }

    #[test]
    fn jitter_is_what_comes_on_top() {
        let mut clock = Clock::new();
        for i in 0..15 {
            let here = i as f64 * 1000.0;
            let trip = if i % 5 == 0 { 100.0 } else { 40.0 };
            clock.sample(here, here, here, here + trip);
        }
        assert_eq!(clock.delay_ms(), Some(20.0));
        assert_eq!(clock.jitter_ms(), Some(60.0));
    }

    #[test]
    fn the_pace_changes_only_for_a_reason_that_lasts() {
        let mut pace = Pace::default();
        assert!(!pace.update(0.0, 12.0));
        assert!(!pace.update(1_000.0, 90.0));
        assert!(!pace.update(3_000.0, 12.0), "a short hiccup");
        assert!(!pace.update(4_000.0, 34.0), "between the two borders");
        assert!(!pace.update(5_000.0, 60.0));
        assert!(pace.update(8_000.0, 60.0));
        assert!(pace.update(20_000.0, 28.0));
        assert!(pace.update(21_000.0, 15.0));
        assert!(pace.update(30_000.0, 15.0));
        assert!(!pace.update(31_000.0, 15.0));
        assert!(Pace::default().update(0.0, 80.0), "far away from the start");
    }
}
