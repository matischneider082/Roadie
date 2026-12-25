//! Sound from an audio input on its way to the engine.
//!
//! An input and the speakers are often two devices with two clocks, and neither ever runs at exactly the rate it
//! says. One delivers a little more than the other takes, in portions of its own, at moments of its own. So what
//! arrives goes through a ring into a [`Feed`], and the audio thread takes from there what it needs:
//!
//! ```text
//! listening thread --> Tap --ring--> Feed --> Engine::process_with_input
//! ```
//!
//! The feed keeps just enough in reserve to survive the uneven arrival, reads a trace faster or slower to stay
//! there, and converts between different rates on the way, all with the same interpolation. When nothing arrives
//! in time it fades out before the last sample and in again afterwards, so whatever happens there is no click.
//! With both ends on one device, as with most audio interfaces, it only passes the sound on.

use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};

/// Samples on either side of the wanted place that have a say, at 48 kHz.
const REACH: usize = 8;
/// Places between two samples that are worked out beforehand; in between a straight line will do.
const PLACES: usize = 128;
/// What the ring holds. Only the audio thread standing still for that long loses anything.
const RING_SECS: f32 = 0.5;
/// What the feed can look at. Never as much as this is waiting unless something stood still.
const WINDOW: usize = 32_768;
/// The most frames to ask for at once.
pub const MOST_FRAMES: usize = 4096;
/// For fading in and out.
const FADE_SECS: f32 = 0.002;
/// For moving on to a later place in the sound.
const HOP_SECS: f32 = 0.006;
/// Nobody's portions are longer than this. More at once is what has piled up.
const LONGEST_PORTION_SECS: f32 = 0.025;
/// Reserve to begin with, more after every time it was not enough, and the most there will ever be.
const RESERVE_SECS: f32 = 0.003;
const MORE_SECS: f32 = 0.0025;
const MOST_SECS: f32 = 0.040;
/// The reserve is measured at its lowest within this time, because it goes up and down with every portion.
const LOOK_SECS: f32 = 0.3;
/// Too much waiting: skip it at once. A smaller excess goes in a pause, or little by little.
const TOO_MUCH_SECS: f32 = 0.030;
const IN_A_PAUSE_SECS: f32 = 0.002;
/// Quieter than this is a pause.
const QUIET: f32 = 1e-3;
/// How much faster or slower than the input to read at most. Nobody hears three cents.
const MOST_LEAN: f64 = 0.0018;
/// Close a gap within about this time.
const CLOSE_SECS: f64 = 3.0;

/// What the feed tells others.
#[derive(Default)]
pub struct Gauge {
    /// Milliseconds a sample waits here, as a float.
    wait_ms: AtomicU32,
    /// Times nothing arrived in time.
    gaps: AtomicU32,
}

impl Gauge {
    pub fn wait_ms(&self) -> f32 {
        f32::from_bits(self.wait_ms.load(Ordering::Relaxed))
    }

    pub fn gaps(&self) -> u32 {
        self.gaps.load(Ordering::Relaxed)
    }
}

/// The end the sound goes in at. Dropping it lets the feed fade out and end.
pub struct Tap(Producer<f32>);

impl Tap {
    /// What there is no room for is lost.
    pub fn push(&mut self, samples: &[f32]) {
        let _ = self.0.push_partial_slice(samples);
    }
}

/// The end the audio thread holds. Nothing here allocates or waits once it is made.
pub struct Feed {
    ring: Consumer<f32>,
    gauge: Arc<Gauge>,
    /// Samples a second, as the input says.
    rate: f32,
    /// Rows of weights, one for each of [`PLACES`] and one more.
    kernel: Vec<f32>,
    reach: usize,
    window: Vec<f32>,
    /// Filled part of the window, and the place in it that is heard next.
    filled: usize,
    at: f64,
    /// The place that is being left while moving on, and how many frames that has taken.
    leaving: Option<(f64, usize)>,
    /// Waiting for a reserve to build up, in silence.
    waiting: bool,
    /// On the way down. It goes all the way, because turning round halfway would be heard.
    fading: bool,
    gain: f32,
    lean: f64,
    /// Wanted and lowest reserve, in samples of the input.
    reserve: f32,
    lowest: f32,
    /// The most that has arrived at once, lately and since it was last looked at.
    portion: usize,
    largest: usize,
    looked: f32,
    loudest: f32,
}

/// Both ends of a way for sound that arrives at this rate. Not real-time safe.
pub fn pair(rate: f32) -> (Tap, Feed) {
    let rate = if (4_000.0..=768_000.0).contains(&rate) {
        rate
    } else {
        48_000.0
    };
    let (tap, ring) = RingBuffer::new((rate * RING_SECS) as usize);
    // From a fast input only what the engine can use may get through, or it would come out as other notes.
    let slower = (rate / 48_000.0).max(1.0);
    let reach = (REACH as f32 * slower).ceil().min(32.0) as usize;
    let feed = Feed {
        ring,
        gauge: Arc::default(),
        rate,
        kernel: kernel(reach, f64::from(1.0 / slower)),
        reach,
        window: vec![0.0; WINDOW],
        // Silence before the beginning.
        filled: reach,
        at: reach as f64,
        leaving: None,
        waiting: true,
        fading: false,
        gain: 0.0,
        lean: 0.0,
        reserve: rate * RESERVE_SECS,
        lowest: f32::MAX,
        portion: 0,
        largest: 0,
        looked: 0.0,
        loudest: 0.0,
    };
    (Tap(tap), feed)
}

/// From one to the other without a corner at either end.
fn eased(share: f32) -> f32 {
    share * share * (3.0 - 2.0 * share)
}

/// A windowed sinc for every place between two samples. `cutoff` is a share of half the input's rate.
fn kernel(reach: usize, cutoff: f64) -> Vec<f32> {
    use std::f64::consts::PI;
    /// The zeroth Bessel function, for Kaiser's window.
    fn bessel(x: f64) -> f64 {
        let (mut sum, mut term) = (1.0, 1.0);
        for k in 1..30 {
            term *= (x / 2.0 / k as f64).powi(2);
            sum += term;
        }
        sum
    }
    const STEEP: f64 = 7.0;
    let mut rows = Vec::with_capacity((PLACES + 1) * reach * 2);
    for place in 0..=PLACES {
        let between = place as f64 / PLACES as f64;
        let row: Vec<f64> = (0..reach * 2)
            .map(|i| {
                let x = i as f64 - (reach as f64 - 1.0) - between;
                let sinc = match PI * x * cutoff {
                    0.0 => 1.0,
                    y => y.sin() / y,
                };
                let edge = (x / reach as f64).clamp(-1.0, 1.0);
                sinc * bessel(STEEP * (1.0 - edge * edge).sqrt())
            })
            .collect();
        let sum: f64 = row.iter().sum();
        rows.extend(row.iter().map(|w| (w / sum) as f32));
    }
    rows
}

impl Feed {
    pub fn gauge(&self) -> Arc<Gauge> {
        self.gauge.clone()
    }

    /// Nothing more will come out of it.
    pub fn is_over(&self) -> bool {
        self.ring.is_abandoned() && self.ring.is_empty() && self.gain == 0.0
    }

    /// Add the next stretch of sound to `out`, at most [`MOST_FRAMES`] at this many a second. Real-time safe.
    pub fn add_to(&mut self, out: &mut [f32], rate: f32) {
        self.take_in();
        let straight = f64::from(self.rate / rate);
        let step = straight * (1.0 + self.lean);
        let frames = out.len();
        let needed = frames as f64 * step;
        let there = self.ahead();
        if self.waiting {
            // Something has just arrived, and has to last until the next portion does.
            let most = (LONGEST_PORTION_SECS * self.rate) as usize;
            let portion = self.portion.max(self.largest).min(most);
            let wanted = needed + f64::from(self.reserve) + portion as f64;
            if there < wanted || self.ring.is_abandoned() {
                return;
            }
            self.at += there - wanted;
            (self.waiting, self.leaving) = (false, None);
            (self.lowest, self.looked, self.largest) = (f32::MAX, 0.0, 0);
        }
        let there = self.ahead();
        let fade = 1.0 / (FADE_SECS * rate).max(1.0);
        // The last frame there is sound for. From there back, what is left of the volume has to go.
        let last = (there / step).max(0.0) as usize;
        let enough = last >= frames + (FADE_SECS * rate) as usize;
        let turn = if enough {
            frames
        } else {
            last.saturating_sub((self.gain / fade).ceil() as usize)
        };
        let hop = (HOP_SECS * rate).max(1.0);
        for (i, out) in out.iter_mut().enumerate() {
            if i == turn && !self.fading {
                self.fading = true;
                self.runs_short();
            }
            if self.fading {
                self.gain = (self.gain - fade).max(0.0);
                if self.gain == 0.0 {
                    // Even if something has come meanwhile, there is less than there should be.
                    (self.fading, self.waiting) = (false, true);
                    return;
                }
            } else {
                self.gain = (self.gain + fade).min(1.0);
            }
            let mut sample = self.read(self.at);
            if let Some((from, done)) = self.leaving {
                let share = eased(done as f32 / hop);
                sample = self.read(from) * (1.0 - share) + sample * share;
                self.leaving = (done as f32 + 1.0 < hop).then_some((from + step, done + 1));
            }
            self.at += step;
            self.loudest = self.loudest.max(sample.abs());
            *out += sample * eased(self.gain);
        }
        self.settle(there, needed, frames as f32 / rate);
    }

    /// Nothing has arrived in time, so more has to be kept in reserve from now on.
    fn runs_short(&mut self) {
        if !self.ring.is_abandoned() {
            self.gauge.gaps.fetch_add(1, Ordering::Relaxed);
            let more = self.reserve + MORE_SECS * self.rate;
            self.reserve = more.min(MOST_SECS * self.rate);
        }
    }

    /// Compare the reserve with what it should be, and do something about the difference.
    fn settle(&mut self, there: f64, needed: f64, secs: f32) {
        self.lowest = self.lowest.min((there - needed) as f32);
        self.looked += secs;
        let waited = (there - needed / 2.0) as f32 / self.rate * 1000.0;
        let before = self.gauge.wait_ms();
        let smooth = if before == 0.0 {
            waited
        } else {
            before + (waited - before) * 0.05
        };
        self.gauge
            .wait_ms
            .store(smooth.to_bits(), Ordering::Relaxed);
        if self.looked < LOOK_SECS {
            return;
        }
        let excess = self.lowest - self.reserve;
        let quiet = self.loudest < QUIET;
        let skip =
            excess > TOO_MUCH_SECS * self.rate || (quiet && excess > IN_A_PAUSE_SECS * self.rate);
        if skip && self.leaving.is_none() {
            self.leaving = Some((self.at, 0));
            self.at += f64::from(excess);
            self.lean = 0.0;
        } else {
            let goal = f64::from(excess / self.rate) / CLOSE_SECS;
            let goal = goal.clamp(-MOST_LEAN, MOST_LEAN);
            self.lean += (goal - self.lean) * 0.3;
        }
        self.portion = std::mem::take(&mut self.largest);
        (self.lowest, self.looked, self.loudest) = (f32::MAX, 0.0, 0.0);
    }

    /// Samples from the place that is heard next up to the last one that can be.
    fn ahead(&self) -> f64 {
        (self.filled - self.reach) as f64 - self.at
    }

    /// Everything that has arrived, as long as there is room.
    fn take_in(&mut self) {
        let arrived = self.ring.slots();
        let first = self.leaving.map_or(self.at, |(from, _)| from.min(self.at));
        let done = (first as usize).saturating_sub(self.reach);
        if self.filled + arrived > WINDOW && done > 0 {
            self.window.copy_within(done..self.filled, 0);
            self.filled -= done;
            self.at -= done as f64;
            if let Some((from, _)) = &mut self.leaving {
                *from -= done as f64;
            }
        }
        let (new, _) = self.ring.pop_partial_slice(&mut self.window[self.filled..]);
        for sample in new.iter_mut().filter(|x| !x.is_finite()) {
            *sample = 0.0;
        }
        self.filled += new.len();
        self.largest = self.largest.max(new.len());
    }

    fn read(&self, at: f64) -> f32 {
        let whole = at as usize;
        let place = (at - whole as f64) * PLACES as f64;
        let row = place as usize;
        let between = (place - row as f64) as f32;
        let width = self.reach * 2;
        let from = (whole + 1).saturating_sub(self.reach);
        let Some(near) = self.window.get(from..from + width) else {
            return 0.0;
        };
        let rows = &self.kernel[row * width..][..width * 2];
        let (a, b) = rows.split_at(width);
        let mut sums = [0.0f32; 2];
        for ((x, a), b) in near.iter().zip(a).zip(b) {
            sums[0] += x * a;
            sums[1] += x * b;
        }
        sums[0] + (sums[1] - sums[0]) * between
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// A small, repeatable source of trouble.
    struct Dice(u64);
    impl Dice {
        fn unit(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Two devices with a clock each.
    struct Rig {
        /// Rate and portion of the input and the output, and how far the input's clock is off, in millionths.
        input: (f64, usize),
        output: (f64, usize),
        ppm: f64,
        /// Seconds a portion may be late, at random.
        jitter: f64,
        /// Between these two moments nothing arrives.
        stall: Option<(f64, f64)>,
        /// Between these two moments nobody takes anything.
        away: Option<(f64, f64)>,
    }

    impl Default for Rig {
        fn default() -> Self {
            Self {
                input: (48_000.0, 480),
                output: (48_000.0, 480),
                ppm: 0.0,
                jitter: 0.001,
                stall: None,
                away: None,
            }
        }
    }

    impl Rig {
        /// Send a tone through for this long. Returns what came out and the feed.
        fn run(&self, secs: f64, wave: impl Fn(f64) -> f32) -> (Vec<f32>, Feed) {
            let (mut tap, mut feed) = pair(self.input.0 as f32);
            let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
            let truly = self.input.0 * (1.0 + self.ppm / 1e6);
            let period_in = self.input.1 as f64 / truly;
            let period_out = self.output.1 as f64 / self.output.0;
            let mut heard = vec![];
            let (mut sent, mut next_in) = (0usize, period_in);
            let mut last_in = 0.0f64;
            let mut now = 0.0031;
            while now < secs {
                while next_in <= now {
                    let samples: Vec<f32> = (sent..sent + self.input.1)
                        .map(|i| wave(i as f64 / truly))
                        .collect();
                    let gone = self
                        .stall
                        .is_some_and(|(from, to)| (from..to).contains(&next_in));
                    if !gone {
                        tap.push(&samples);
                    }
                    sent += self.input.1;
                    let due = (sent + self.input.1) as f64 / truly;
                    last_in = last_in.max(due + dice.unit() * self.jitter);
                    next_in = last_in;
                }
                let away = self
                    .away
                    .is_some_and(|(from, to)| (from..to).contains(&now));
                if !away {
                    let mut out = vec![0.0; self.output.1];
                    feed.add_to(&mut out, self.output.0 as f32);
                    heard.extend(out);
                }
                now += period_out;
            }
            (heard, feed)
        }
    }

    fn tone(hz: f64) -> impl Fn(f64) -> f32 {
        move |t| (t * hz * TAU).sin() as f32 * 0.5
    }

    /// The loudest thing in it that a tone of this pitch does not have: whatever is left when each sample is
    /// compared with its neighbours the way such a tone moves on.
    fn roughness(heard: &[f32], hz: f64, rate: f64) -> f32 {
        let turn = 2.0 * (hz / rate * TAU).cos();
        let mut worst = 0.0f32;
        for w in heard.windows(3) {
            let off = w[0] as f64 - turn * w[1] as f64 + w[2] as f64;
            worst = worst.max(off.abs() as f32);
        }
        worst
    }

    #[test]
    fn a_tone_comes_out_clean_from_the_same_device() {
        let rig = Rig::default();
        let (heard, feed) = rig.run(10.0, tone(440.0));
        assert_eq!(feed.gauge.gaps(), 0);
        let rough = roughness(&heard, 440.0, 48_000.0);
        assert!(rough < 1e-3, "{rough}");
        let peak = heard[48_000..].iter().fold(0.0f32, |p, x| p.max(x.abs()));
        assert!((peak - 0.5).abs() < 2e-3, "{peak}");
        assert!(feed.gauge.wait_ms() < 15.0, "{} ms", feed.gauge.wait_ms());
    }

    /// The hard cases one after another: other rates, other portions, clocks that drift apart.
    #[test]
    fn two_devices_that_disagree_never_click() {
        for (input, output, ppm, jitter) in [
            ((48_000.0, 144), (48_000.0, 144), 0.0, 0.0005),
            ((48_000.0, 480), (48_000.0, 144), 300.0, 0.001),
            ((48_000.0, 480), (48_000.0, 48), -300.0, 0.002),
            ((48_000.0, 128), (48_000.0, 480), 100.0, 0.001),
            ((44_100.0, 441), (48_000.0, 480), -100.0, 0.002),
            ((48_000.0, 480), (44_100.0, 448), 50.0, 0.002),
            ((96_000.0, 960), (48_000.0, 480), 80.0, 0.001),
            ((192_000.0, 1920), (44_100.0, 441), 80.0, 0.001),
            ((16_000.0, 160), (48_000.0, 256), 40.0, 0.001),
        ] {
            let rig = Rig {
                input,
                output,
                ppm,
                jitter,
                ..Rig::default()
            };
            let (heard, feed) = rig.run(40.0, tone(440.0));
            let gaps = feed.gauge.gaps();
            assert!(gaps <= 2, "{gaps} gaps with {input:?} and {output:?}");
            // Reading faster changes the pitch by a trace, which this test sees as well.
            let rough = roughness(&heard, 440.0, output.0);
            assert!(rough < 2e-3, "{rough} with {input:?} and {output:?}");
            let settled = &heard[heard.len() - output.0 as usize..];
            let peak = settled.iter().fold(0.0f32, |p, x| p.max(x.abs()));
            assert!((peak - 0.5).abs() < 0.01, "{peak} with {input:?}");
            let wait = feed.gauge.wait_ms();
            println!("{input:?} to {output:?}: {wait:.1} ms, {gaps} gaps, roughness {rough:.6}");
            assert!(wait < 22.0, "{wait} ms with {input:?} and {output:?}");
        }
    }

    #[test]
    fn a_gap_fades_out_and_in_again_and_is_made_up_for() {
        let rig = Rig {
            stall: Some((3.0, 3.4)),
            ..Rig::default()
        };
        let (heard, feed) = rig.run(8.0, tone(440.0));
        assert_eq!(feed.gauge.gaps(), 1);
        let silent = heard[3 * 48_000..4 * 48_000].iter().filter(|x| **x == 0.0);
        assert!(silent.count() > 15_000);
        // A cut tone would leave 0.03 here or more.
        let rough = roughness(&heard, 440.0, 48_000.0);
        assert!(rough < 1e-3, "{rough}");
        assert!(feed.gauge.wait_ms() < 20.0, "{} ms", feed.gauge.wait_ms());
    }

    #[test]
    fn what_piles_up_while_nobody_listens_is_skipped() {
        let rig = Rig {
            away: Some((2.0, 2.3)),
            ..Rig::default()
        };
        let (heard, feed) = rig.run(6.0, tone(440.0));
        assert!(feed.gauge.wait_ms() < 20.0, "{} ms", feed.gauge.wait_ms());
        let rough = roughness(&heard, 440.0, 48_000.0);
        assert!(rough < 1e-3, "{rough}");
    }

    #[test]
    fn unplugging_ends_it_without_an_edge() {
        let (mut tap, mut feed) = pair(48_000.0);
        let wave = tone(440.0);
        let samples: Vec<f32> = (0..4800).map(|i| wave(i as f64 / 48_000.0)).collect();
        tap.push(&samples);
        let mut heard = vec![];
        let mut listen = |feed: &mut Feed, times| {
            for _ in 0..times {
                let mut out = vec![0.0; 480];
                feed.add_to(&mut out, 48_000.0);
                heard.extend(out);
            }
        };
        listen(&mut feed, 1);
        tap.push(&samples);
        listen(&mut feed, 3);
        drop(tap);
        assert!(!feed.is_over(), "there is still something in it");
        listen(&mut feed, 40);
        assert!(feed.is_over());
        let rough = roughness(&heard, 440.0, 48_000.0);
        assert!(rough < 1e-3, "{rough}");
        assert_eq!(heard.last(), Some(&0.0));
    }

    /// High notes from a fast input must not come out as low ones.
    #[test]
    fn nothing_folds_down_from_a_fast_input() {
        let rig = Rig {
            input: (96_000.0, 960),
            ..Rig::default()
        };
        let (heard, _) = rig.run(2.0, tone(36_000.0));
        let peak = heard[48_000..].iter().fold(0.0f32, |p, x| p.max(x.abs()));
        assert!(peak < 0.5 * 0.01, "{peak}");
        let (heard, _) = rig.run(2.0, tone(8_000.0));
        let power: f32 = heard[48_000..].iter().map(|x| x * x).sum();
        let peak = (2.0 * power / (heard.len() - 48_000) as f32).sqrt();
        assert!((0.49..0.51).contains(&peak), "{peak}");
    }

    #[test]
    fn nonsense_from_a_driver_does_no_harm() {
        let (mut tap, mut feed) = pair(f32::NAN);
        tap.push(&[f32::NAN; 2000]);
        tap.push(&[f32::INFINITY; 2000]);
        for _ in 0..20 {
            let mut out = [0.0; 480];
            feed.add_to(&mut out, 48_000.0);
            assert!(out.iter().all(|x| x.is_finite()));
        }
    }
}
