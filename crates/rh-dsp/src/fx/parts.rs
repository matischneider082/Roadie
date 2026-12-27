//! Small pieces the effects are built from. Everything here is real-time safe after `new`.

use std::f32::consts::{PI, TAU};

/// Zero for values far below hearing. Keeps decaying feedback loops away from denormal numbers,
/// which are up to a hundred times slower to compute with.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

/// Normalize an invalid or out-of-range sample rate off-thread to 48 kHz.
pub fn valid_rate(sample_rate: f32) -> f32 {
    if sample_rate.is_finite() && (8_000.0..=192_000.0).contains(&sample_rate) {
        sample_rate
    } else {
        48_000.0
    }
}

/// Zero for anything that would poison a feedback loop: NaN, infinity and absurd levels.
#[inline]
pub fn sane(x: f32) -> f32 {
    if x.abs() < 1000.0 {
        x
    } else {
        0.0
    }
}

/// `sin(2 pi phase)`, accurate to about 4e-6 and much faster than `f32::sin`.
#[inline]
pub fn sin_turn(phase: f32) -> f32 {
    let x = phase - (phase + 0.5).floor();
    let x = if x.abs() > 0.25 {
        0.5f32.copysign(x) - x
    } else {
        x
    };
    let z = x * TAU;
    let q = z * z;
    z * (1.0 + q * (-1.0 / 6.0 + q * (1.0 / 120.0 + q * (-1.0 / 5040.0 + q * (1.0 / 362_880.0)))))
}

/// Like `tanh`: unity slope at zero, bends smoothly and reaches exactly +/-1 at +/-3.
#[inline]
pub fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let q = x * x;
    x * (27.0 + q) / (27.0 + 9.0 * q)
}

/// Rises from 0 to 1 over 0..=1 with no corners.
#[inline]
pub fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Step size of a one-pole follower that covers 63 % of the way in `secs`.
pub fn ease(sample_rate: f32, secs: f32) -> f32 {
    1.0 - (-1.0 / (secs * sample_rate).max(1.0)).exp()
}

/// A repeating phase in 0..1.
#[derive(Clone, Copy, Default)]
pub struct Phase(pub f32);

impl Phase {
    /// Move on by `turns` (less than one) and return the new phase.
    #[inline]
    pub fn step(&mut self, turns: f32) -> f32 {
        self.0 += turns;
        if self.0 >= 1.0 {
            self.0 -= self.0.floor();
        }
        self.0
    }
}

/// First-order low-pass. The high-pass is the input minus this.
#[derive(Clone, Copy, Default)]
pub struct OnePole {
    pub z: f32,
}

impl OnePole {
    /// Coefficient for a cutoff in hertz.
    pub fn coef(sample_rate: f32, hz: f32) -> f32 {
        1.0 - (-TAU * hz.min(sample_rate * 0.45) / sample_rate).exp()
    }
    #[inline]
    pub fn low(&mut self, x: f32, a: f32) -> f32 {
        self.z = flush(self.z + (x - self.z) * a);
        self.z
    }
    #[inline]
    pub fn high(&mut self, x: f32, a: f32) -> f32 {
        x - self.low(x, a)
    }
}

/// Second-order state-variable filter giving the low and high bands at once.
#[derive(Clone, Copy)]
pub struct Svf {
    g: f32,
    k: f32,
    a: f32,
    s1: f32,
    s2: f32,
}

impl Svf {
    pub fn new(sample_rate: f32, hz: f32, q: f32) -> Self {
        let g = (PI * hz / sample_rate).tan();
        let k = 1.0 / q;
        Self {
            g,
            k,
            a: 1.0 / (1.0 + g * (g + k)),
            s1: 0.0,
            s2: 0.0,
        }
    }
    /// Returns `(low, high)`.
    #[inline]
    pub fn split(&mut self, x: f32) -> (f32, f32) {
        let high = (x - (self.k + self.g) * self.s1 - self.s2) * self.a;
        let band = self.g * high + self.s1;
        let low = self.g * band + self.s2;
        self.s1 = flush(self.g * high + band);
        self.s2 = flush(self.g * band + low);
        (low, high)
    }
    pub fn reset(&mut self) {
        (self.s1, self.s2) = (0.0, 0.0);
    }
}

/// Like [`soft`] with a shorter bend: exactly +/-1 from +/-1.5 on.
#[inline]
pub fn firm(x: f32) -> f32 {
    let x = x.clamp(-1.5, 1.5);
    x - x * x * x * (4.0 / 27.0)
}

/// Loudest sample of a stretch.
#[inline]
pub fn loudest(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, x| m.max(x.abs()))
}

/// A straight line over a few frames.
#[derive(Clone, Copy)]
pub struct Glide {
    from: f32,
    step: f32,
}

impl Glide {
    #[inline]
    pub fn new(from: f32, to: f32, frames: usize) -> Self {
        Self {
            from,
            step: if frames == 0 {
                0.0
            } else {
                (to - from) / frames as f32
            },
        }
    }
    #[inline]
    pub fn at(&self, i: usize) -> f32 {
        self.from + self.step * (i + 1) as f32
    }
}

/// Value of a row of evenly spaced readings at `share` of its length, 0..=1.
#[inline]
pub fn between_steps(row: &[f32], share: f32) -> f32 {
    let share = if share.is_finite() {
        share.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let at = share * (row.len() - 1) as f32;
    let i = (at as usize).min(row.len() - 2);
    row[i] + (row[i + 1] - row[i]) * (at - i as f32)
}

/// Decibels to a factor.
#[inline]
pub fn gain_of(db: f32) -> f32 {
    (db * (1.0 / 6.020_6)).exp2()
}

/// Four numbers that belong together: left and right of one moment, then left and right of the next.
pub type Four = [f32; 4];
/// Left and right of four moments in a row.
pub type Eight = [f32; 8];

/// Most frames that [`Twice::bend`] and [`Quad::bend`] take at once.
pub const PART: usize = 8;

/// Step sizes of a follower for every number of frames up to [`PART`].
pub type Eases = [f32; PART + 1];

pub fn eases(sample_rate: f32, secs: f32) -> Eases {
    std::array::from_fn(|n| ease(sample_rate / n.max(1) as f32, secs))
}

/// Twice the sample rate and back, in stereo, for curves that make new harmonics: what they add above
/// the range of hearing is filtered out (by about 80 dB) before it can fold back down.
///
/// The filter is a pair of all-pass chains per side, computed side by side. It holds the sound up by
/// two or three samples only.
#[derive(Clone, Copy, Default)]
pub struct Twice {
    up: Chains<3>,
    down: Chains<3>,
}

/// A few first-order all-pass filters in a row, four times over.
#[derive(Clone, Copy)]
struct Chains<const N: usize> {
    x: [Four; N],
    y: [Four; N],
}

impl<const N: usize> Default for Chains<N> {
    fn default() -> Self {
        Self {
            x: [[0.0; 4]; N],
            y: [[0.0; 4]; N],
        }
    }
}

/// From the sample rate to twice that. The first two lanes run one chain, the last two the other.
const STEEP: [Four; 3] = [
    [0.060_297_4, 0.060_297_4, 0.215_971_45, 0.215_971_45],
    [0.412_590_7, 0.412_590_7, 0.604_358_6, 0.604_358_6],
    [0.772_715_6, 0.772_715_6, 0.923_886_1, 0.923_886_1],
];
/// From there to four times the sample rate, where there is more room for the slope.
const GENTLE: [Four; 2] = [
    [0.040_341_223, 0.040_341_223, 0.163_791_93, 0.163_791_93],
    [0.382_821_6, 0.382_821_6, 0.738_750_1, 0.738_750_1],
];

impl<const N: usize> Chains<N> {
    #[inline]
    fn tick(&mut self, coefs: &[Four; N], mut v: Four) -> Four {
        for ((coef, x), y) in coefs.iter().zip(&mut self.x).zip(&mut self.y) {
            let mut out = [0.0; 4];
            for i in 0..4 {
                out[i] = coef[i] * (v[i] - y[i]) + x[i];
            }
            (*x, *y) = (v, out);
            v = out;
        }
        v
    }

    fn rest(&mut self) {
        for x in self.x.iter_mut().chain(&mut self.y).flatten() {
            *x = flush(*x);
        }
    }
}

impl Twice {
    #[inline]
    pub fn up(&mut self, x: [f32; 2]) -> Four {
        self.up.tick(&STEEP, [x[0], x[1], x[0], x[1]])
    }

    #[inline]
    pub fn down(&mut self, x: Four) -> [f32; 2] {
        let y = self.down.tick(&STEEP, [x[2], x[3], x[0], x[1]]);
        [0.5 * (y[0] + y[2]), 0.5 * (y[1] + y[3])]
    }

    /// Bend `l` and `r` at twice the sample rate. `bend` gets two samples per frame.
    #[inline]
    pub fn bend(&mut self, l: &mut [f32], r: &mut [f32], bend: impl FnOnce(&mut [Four])) {
        let n = l.len().min(r.len()).min(PART);
        let mut four = [[0.0; 4]; PART];
        // Working on local copies keeps the filters in registers.
        let (mut up, mut down) = (*self, *self);
        for (four, (l, r)) in four.iter_mut().zip(l.iter().zip(r.iter())).take(n) {
            *four = up.up([*l, *r]);
        }
        bend(&mut four[..n]);
        for (four, (l, r)) in four.iter().zip(l.iter_mut().zip(r)).take(n) {
            [*l, *r] = down.down(*four);
        }
        (self.up, self.down) = (up.up, down.down);
    }

    /// Call once per block: drops leftovers before they become slow denormal numbers.
    pub fn rest(&mut self) {
        self.up.rest();
        self.down.rest();
    }
}

/// Four times the sample rate and back, for curves so steep that twice is not enough.
#[derive(Clone, Copy, Default)]
pub struct Quad {
    twice: Twice,
    up: Chains<2>,
    down: Chains<2>,
}

impl Quad {
    #[inline]
    fn up(&mut self, x: [f32; 2]) -> Eight {
        let [a, b, c, d] = self.twice.up(x);
        let first = self.up.tick(&GENTLE, [a, b, a, b]);
        let second = self.up.tick(&GENTLE, [c, d, c, d]);
        let mut out = [0.0; 8];
        out[..4].copy_from_slice(&first);
        out[4..].copy_from_slice(&second);
        out
    }

    #[inline]
    fn down(&mut self, x: Eight) -> [f32; 2] {
        let a = self.down.tick(&GENTLE, [x[2], x[3], x[0], x[1]]);
        let b = self.down.tick(&GENTLE, [x[6], x[7], x[4], x[5]]);
        self.twice.down([
            0.5 * (a[0] + a[2]),
            0.5 * (a[1] + a[3]),
            0.5 * (b[0] + b[2]),
            0.5 * (b[1] + b[3]),
        ])
    }

    /// Bend `l` and `r` at four times the sample rate. `bend` gets four samples per frame.
    #[inline]
    pub fn bend(&mut self, l: &mut [f32], r: &mut [f32], bend: impl FnOnce(&mut [Eight])) {
        let n = l.len().min(r.len()).min(PART);
        let mut eight = [[0.0; 8]; PART];
        let mut work = *self;
        for (eight, (l, r)) in eight.iter_mut().zip(l.iter().zip(r.iter())).take(n) {
            *eight = work.up([*l, *r]);
        }
        bend(&mut eight[..n]);
        for (eight, (l, r)) in eight.iter().zip(l.iter_mut().zip(r)).take(n) {
            [*l, *r] = work.down(*eight);
        }
        *self = work;
    }

    /// Call once per block: drops leftovers before they become slow denormal numbers.
    pub fn rest(&mut self) {
        self.twice.rest();
        self.up.rest();
        self.down.rest();
    }
}

/// [`firm`] for signals so strong that they shoot through its bend between two samples. Such corners
/// hold harmonics that even [`Quad`] cannot keep from folding back, so this takes the average of the
/// curve over the way from one sample to the next, which blurs exactly those. It costs half a sample
/// of delay.
#[derive(Clone, Copy, Default)]
pub struct Edge {
    last: [f32; 2],
}

impl Edge {
    /// Start where the input idles.
    pub fn at(idle: f32) -> Self {
        Self { last: [idle; 2] }
    }

    /// Anti-aliased `firm` clipping across two interleaved stereo subframes (2x oversampling).
    #[inline]
    pub fn bend_four(&mut self, x: &mut Four) {
        let was = [self.last[0], self.last[1], x[0], x[1]];
        self.last = [x[2], x[3]];
        for (x, was) in x.iter_mut().zip(was) {
            *x = Self::between(was, *x);
        }
    }

    #[inline]
    pub fn bend(&mut self, x: &mut Eight) {
        let mut was = [0.0; 8];
        was[..2].copy_from_slice(&self.last);
        was[2..].copy_from_slice(&x[..6]);
        self.last.copy_from_slice(&x[6..]);
        for (x, was) in x.iter_mut().zip(was) {
            *x = Self::between(was, *x);
        }
    }

    #[inline]
    fn between(a: f32, b: f32) -> f32 {
        let (near, far) = (a.clamp(-1.5, 1.5), b.clamp(-1.5, 1.5));
        // Area under the curve from the middle to its bend; beyond, it grows evenly.
        let area = |x: f32| x * x * (0.5 - x * x * (1.0 / 27.0));
        let beyond = (b.abs() - a.abs()) - (far.abs() - near.abs());
        let way = b - a;
        let middle = 0.5 * (near + far);
        if way.abs() > 0.01 {
            (area(far) - area(near) + beyond) / way
        } else {
            middle - middle * middle * middle * (4.0 / 27.0)
        }
    }
}

/// Closes in the pauses. A lot of gain would otherwise turn the last breath of a note, or a little
/// hiss, into a roar.
#[derive(Clone, Copy)]
pub struct Gate {
    fast: f32,
    /// The loudest moment lately. It stays for a while before it fades.
    slow: f32,
    age: usize,
    hold: usize,
    gain: f32,
    fast_down: Eases,
    slow_down: Eases,
    open: Eases,
    close: Eases,
}

impl Gate {
    /// Shut below the first level, open above the second: about -80 and -64 dB.
    const LEVELS: (f32, f32) = (1e-4, 6e-4);
    /// The same against the loudest moment just before, for the tight kind: -20 and -8 dB.
    const SHARES: (f32, f32) = (0.1, 0.4);

    pub fn new(sample_rate: f32) -> Self {
        Self {
            fast: 0.0,
            slow: 0.0,
            age: 0,
            hold: (0.09 * sample_rate) as usize,
            gain: 0.0,
            fast_down: eases(sample_rate, 0.012),
            slow_down: eases(sample_rate, 0.28),
            open: eases(sample_rate, 0.000_3),
            close: eases(sample_rate, 0.009),
        }
    }

    pub fn clear(&mut self) {
        (self.fast, self.slow, self.age, self.gain) = (0.0, 0.0, 0, 0.0);
    }

    /// Gain for the next `n` frames, whose loudest sample is `peak`. `tight` is 0..=1: how firmly it
    /// also closes on notes that die quickly, such as those damped by the hand. A note that rings
    /// out by itself falls slowly and is left alone.
    #[inline]
    pub fn next(&mut self, peak: f32, tight: f32, n: usize) -> Glide {
        self.fast = flush(peak.max(self.fast * (1.0 - self.fast_down[n])));
        // Saturate age so multi-hour sessions never wrap the hold counter.
        self.age = self.age.saturating_add(n);
        if self.fast >= self.slow {
            (self.slow, self.age) = (self.fast, 0);
        } else if self.age > self.hold {
            self.slow = flush(self.fast.max(self.slow * (1.0 - self.slow_down[n])));
        }
        let over = |x: f32, (shut, open): (f32, f32)| smoothstep((x - shut) / (open - shut));
        let mut wanted = over(self.fast, Self::LEVELS);
        if tight > 0.0 {
            let held = over(self.fast / self.slow.max(1e-9), Self::SHARES);
            wanted *= 1.0 - tight * (1.0 - held);
        }
        let ease = if wanted > self.gain {
            self.open[n]
        } else {
            self.close[n]
        };
        let from = self.gain;
        self.gain = flush(from + (wanted - from) * ease);
        Glide::new(from, self.gain, n)
    }
}

/// Add `gain` times a stretch of `memory`, a ring a power of two long, to `out`. Done in one or two
/// straight pieces, which the compiler turns into vector code.
#[inline]
pub fn add_echo(out: &mut [f32], memory: &[f32], from: usize, gain: f32) {
    let from = from & (memory.len() - 1);
    let (first, rest) = out.split_at_mut((memory.len() - from).min(out.len()));
    for (y, x) in first.iter_mut().zip(&memory[from..]) {
        *y += x * gain;
    }
    for (y, x) in rest.iter_mut().zip(memory) {
        *y += x * gain;
    }
}

/// A delay line read at whole or fractional positions.
pub struct Line {
    buf: Box<[f32]>,
    at: usize,
}

impl Line {
    /// Holds at least `max_delay` samples.
    pub fn new(max_delay: usize) -> Self {
        Self {
            buf: vec![0.0; (max_delay + 4).next_power_of_two()].into_boxed_slice(),
            at: 0,
        }
    }
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.at = (self.at + 1) & (self.buf.len() - 1);
        self.buf[self.at] = x;
    }
    /// The sample pushed `delay` pushes before the newest one.
    #[inline]
    pub fn tap(&self, delay: usize) -> f32 {
        self.buf[self.at.wrapping_sub(delay) & (self.buf.len() - 1)]
    }
    /// Cubic interpolation at `whole + frac` samples; `whole` must be at least 1.
    #[inline]
    pub fn tap_between(&self, whole: usize, frac: f32) -> f32 {
        let (a, b, c, d) = (
            self.tap(whole.wrapping_sub(1)),
            self.tap(whole),
            self.tap(whole + 1),
            self.tap(whole + 2),
        );
        cubic(a, b, c, d, frac)
    }
    #[inline]
    pub fn read(&self, delay: f32) -> f32 {
        let delay = delay.max(1.0);
        let whole = delay as usize;
        self.tap_between(whole, delay - whole as f32)
    }
    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

/// Curve through `b` (at 0) and `c` (at 1), with `a` and `d` as outer neighbours.
#[inline]
pub fn cubic(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let c1 = 0.5 * (c - a);
    let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let c3 = 0.5 * (d - a) + 1.5 * (b - c);
    ((c3 * t + c2) * t + c1) * t + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_curves_match_the_real_ones() {
        for i in -2000..2000 {
            let p = i as f32 / 700.0;
            assert!((sin_turn(p) - (TAU * p).sin()).abs() < 2e-5, "sine at {p}");
        }
        let mut last = soft(-4.0);
        for i in -400..=400 {
            let y = soft(i as f32 / 100.0);
            assert!(y >= last - 1e-6 && y.abs() < 1.000_001);
            last = y;
        }
    }

    #[test]
    fn twice_and_back_changes_nothing_audible() {
        let level = |hz: f32| {
            let mut t = Twice::default();
            (0..9_600)
                .map(|i| {
                    let x = (TAU * hz * i as f32 / 48_000.0).sin();
                    let up = t.up([x, 0.0]);
                    t.down(up)[0]
                })
                .skip(4_800)
                .fold(0.0f32, |m, x| m.max(x.abs()))
        };
        for hz in [50.0, 1_000.0, 9_000.0, 14_000.0] {
            assert!((level(hz) - 1.0).abs() < 0.05, "{hz}: {}", level(hz));
        }
        // How long the trip takes, from the phase of a tone.
        let (mut t, mut along, mut across) = (Twice::default(), 0.0, 0.0);
        for i in 0..9_600 {
            let (sin, cos) = (TAU * i as f32 / 48.0).sin_cos();
            let up = t.up([sin, 0.0]);
            let y = t.down(up)[0];
            along += y * sin;
            across -= y * cos;
        }
        let samples = across.atan2(along) / TAU * 48.0;
        assert!((0.0..3.5).contains(&samples), "{samples} samples");
    }

    #[test]
    fn four_times_and_back_changes_nothing_audible() {
        for hz in [50.0, 1_000.0, 9_000.0, 14_000.0] {
            let mut quad = Quad::default();
            let mut l: Vec<f32> = (0..9_600)
                .map(|i| (TAU * hz * i as f32 / 48_000.0).sin())
                .collect();
            let mut r = l.clone();
            for (l, r) in l.chunks_mut(PART).zip(r.chunks_mut(PART)) {
                quad.bend(l, r, |_| {});
            }
            let level = loudest(&l[4_800..]);
            assert!((level - 1.0).abs() < 0.05, "{hz}: {level}");
            assert_eq!(l, r);
        }
    }

    #[test]
    fn blurred_corners_follow_the_curve() {
        // Slow signals see the plain curve, half a sample late.
        let mut edge = Edge::default();
        for i in 0..2_000 {
            let at = |i: f32| 4.0 * (i * 0.004).sin();
            let mut x: Eight = std::array::from_fn(|k| at((4 * i + k as i32 / 2) as f32));
            edge.bend(&mut x);
            for (k, y) in x.iter().enumerate().filter(|(k, _)| i > 0 || *k > 1) {
                let meant = firm(at((4 * i + k as i32 / 2) as f32 - 0.5));
                assert!((y - meant).abs() < 1e-4, "{y} {meant}");
            }
        }
        // However hard it is hit, it stays within its limits and exact.
        for (a, b, meant) in [
            (900.0, 170.0, 1.0),
            (-3.0, -3.02, -1.0),
            (-400.0, 400.0, 0.0),
        ] {
            assert!((Edge::between(a, b) - meant).abs() < 1e-6);
        }
    }

    #[test]
    fn the_gate_leaves_ringing_notes_alone_and_closes_on_damped_ones() {
        // Gain while a note falls by this many dB per second.
        let after = |fall: f32, secs: f32, tight: f32| {
            let (mut gate, mut last) = (Gate::new(48_000.0), 0.0);
            for part in 0..(secs * 6_000.0) as usize {
                let level = 0.3 * gain_of(-fall * part as f32 / 6_000.0);
                last = gate.next(level, tight, PART).at(PART - 1);
            }
            last
        };
        assert!(after(20.0, 1.5, 1.0) > 0.999, "a note that rings");
        assert!(after(250.0, 0.13, 1.0) < 0.1, "a damped one");
        assert!(after(250.0, 0.13, 0.0) > 0.999, "a relaxed gate");
        assert!(after(100.0, 0.9, 0.0) < 0.01, "silence");
    }

    #[test]
    fn delay_line_reads_between_samples() {
        let mut line = Line::new(100);
        (0..300).for_each(|i| line.push(i as f32));
        assert_eq!(line.tap(0), 299.0);
        assert_eq!(line.tap(100), 199.0);
        assert!((line.read(40.25) - 258.75).abs() < 1e-3);
    }

    #[test]
    fn nothing_poisonous_or_denormal_gets_through() {
        assert_eq!(sane(f32::NAN), 0.0);
        assert_eq!(sane(f32::NEG_INFINITY), 0.0);
        assert_eq!(sane(-0.7), -0.7);
        let mut f = OnePole { z: 1.0 };
        (0..200_000).for_each(|_| {
            f.low(0.0, 0.01);
        });
        assert_eq!(f.z, 0.0);
    }

    // Verify 2x Edge::bend_four matches 4x Edge::bend on the same chronological stereo stream.
    #[test]
    fn edge_bend_four_matches_chronological_eight() {
        let mut four_edge = Edge::at(0.35);
        let mut eight_edge = Edge::at(0.35);
        for i in 0..500 {
            let s = |k: usize| {
                let t = (4 * i + k) as f32;
                [
                    2.5 * (t * 0.017).sin() + 0.35,
                    -1.9 * (t * 0.029).cos() + 0.35,
                ]
            };
            let [p0, p1, p2, p3] = [s(0), s(1), s(2), s(3)];
            let mut a: Four = [p0[0], p0[1], p1[0], p1[1]];
            let mut b: Four = [p2[0], p2[1], p3[0], p3[1]];
            let mut all: Eight = [p0[0], p0[1], p1[0], p1[1], p2[0], p2[1], p3[0], p3[1]];
            four_edge.bend_four(&mut a);
            four_edge.bend_four(&mut b);
            eight_edge.bend(&mut all);
            assert_eq!(a, [all[0], all[1], all[2], all[3]]);
            assert_eq!(b, [all[4], all[5], all[6], all[7]]);
        }
        // Zero input at nonzero idle bias stays exact zero after subtracting firm(idle).
        let mut idle = Edge::at(-0.78);
        let mut x: Four = [-0.78; 4];
        idle.bend_four(&mut x);
        for v in x {
            assert_eq!(v - firm(-0.78), 0.0);
        }
    }

    // Verify Gate::next saturates age without wrapping and Gate::clear resets age.
    #[test]
    fn gate_age_saturates_and_clears() {
        let mut gate = Gate::new(48_000.0);
        // Prime slow peak above zero so subsequent silent frames advance and saturate age.
        let _ = gate.next(0.5, 0.5, PART);
        gate.age = usize::MAX - 2;
        let _ = gate.next(0.0, 0.5, PART);
        assert_eq!(gate.age, usize::MAX);
        gate.clear();
        assert_eq!(gate.age, 0);
    }
}
