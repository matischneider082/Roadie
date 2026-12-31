//! Transparent master limiter.
//!
//! It looks 1 ms ahead: the gain needed by a peak is known before the peak leaves the delay, so
//! the level can ease down in time instead of being cut off. Below the ceiling the signal passes
//! bit for bit.

use super::parts::ease;

/// -0.3 dBFS.
const CEILING: f32 = 0.966;
/// Aim slightly lower, so rounding never touches the ceiling.
const TARGET: f32 = 0.9655;
/// Every note waits this long, so no longer than it takes to turn down without distortion.
const LOOKAHEAD_SECS: f32 = 0.001;

/// Transparent master limiter: output never exceeds -0.3 dBFS, and it delays by 1 ms.
pub struct Limiter {
    delay: Box<[[f32; 2]]>,
    at: usize,
    floor: SlidingMin,
    /// Recovers quickly after a single peak.
    quick: f32,
    /// Follows the average reduction, so steady loud music is held rather than pumped.
    steady: f32,
    quick_up: f32,
    steady_down: f32,
    steady_up: f32,
    round: [Average; 2],
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        // Two averages of `half` samples reach back `2 * half - 2` samples together.
        let half = ((LOOKAHEAD_SECS * sample_rate) as usize / 2 + 1).max(2);
        let ahead = 2 * half - 2;
        Self {
            delay: vec![[0.0; 2]; ahead].into_boxed_slice(),
            at: 0,
            floor: SlidingMin::new(ahead + 1),
            quick: 1.0,
            steady: 1.0,
            quick_up: ease(sample_rate, 0.07),
            steady_down: ease(sample_rate, 0.08),
            steady_up: ease(sample_rate, 0.25),
            round: [Average::new(half), Average::new(half)],
        }
    }

    /// So many frames later everything comes out.
    pub fn delay(&self) -> usize {
        self.delay.len()
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r) {
            // Anything not a number becomes silence; infinities become very loud but finite.
            let input = [*a, *b].map(|x| if x.is_nan() { 0.0 } else { x.clamp(-1e6, 1e6) });
            let gain = self.gain(input[0].abs().max(input[1].abs()));
            let [x, y] = std::mem::replace(&mut self.delay[self.at], input);
            self.at = (self.at + 1) % self.delay.len();
            *a = (x * gain).clamp(-CEILING, CEILING);
            *b = (y * gain).clamp(-CEILING, CEILING);
        }
    }

    #[inline]
    fn gain(&mut self, peak: f32) -> f32 {
        let needed = if peak > TARGET { TARGET / peak } else { 1.0 };
        let floor = self.floor.push(needed);
        self.quick = rise(self.quick, floor, self.quick_up);
        let k = if self.quick < self.steady {
            self.steady_down
        } else {
            self.steady_up
        };
        self.steady += (self.quick - self.steady) * k;
        if self.steady > 0.9999 {
            self.steady = 1.0;
        }
        let gain = self.quick.min(self.steady);
        let gain = self.round[0].push(gain);
        self.round[1].push(gain)
    }
}

/// Follow `goal` at once when it falls and gradually when it rises.
#[inline]
fn rise(now: f32, goal: f32, k: f32) -> f32 {
    if goal - now < 1e-4 {
        goal
    } else {
        now + (goal - now) * k
    }
}

/// The lowest of the last `window` values, in constant time on average.
struct SlidingMin {
    /// Candidates, oldest first, values rising: `(time, value)`.
    ring: Box<[(u32, f32)]>,
    head: usize,
    len: usize,
    now: u32,
    window: u32,
}

impl SlidingMin {
    fn new(window: usize) -> Self {
        Self {
            ring: vec![(0, 1.0); window + 1].into_boxed_slice(),
            head: 0,
            len: 0,
            now: 0,
            window: window as u32,
        }
    }

    #[inline]
    fn push(&mut self, value: f32) -> f32 {
        let size = self.ring.len();
        self.now = self.now.wrapping_add(1);
        while self.len > 0 && self.ring[(self.head + self.len - 1) % size].1 >= value {
            self.len -= 1;
        }
        self.ring[(self.head + self.len) % size] = (self.now, value);
        self.len += 1;
        if self.now.wrapping_sub(self.ring[self.head].0) >= self.window {
            self.head = (self.head + 1) % size;
            self.len -= 1;
        }
        self.ring[self.head].1
    }
}

/// Mean of the last few values. Starts as if it had always seen 1.
struct Average {
    ring: Box<[f32]>,
    at: usize,
    /// Double precision, so adding and removing the same values cancels out.
    sum: f64,
}

impl Average {
    fn new(len: usize) -> Self {
        Self {
            ring: vec![1.0; len].into_boxed_slice(),
            at: 0,
            sum: len as f64,
        }
    }

    #[inline]
    fn push(&mut self, x: f32) -> f32 {
        let old = std::mem::replace(&mut self.ring[self.at], x);
        self.sum += x as f64 - old as f64;
        self.at = (self.at + 1) % self.ring.len();
        (self.sum / self.ring.len() as f64) as f32
    }
}
