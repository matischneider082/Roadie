//! What an instrument has besides its notes: wood that answers every string, strings that ring along,
//! and the knocks of the mechanism. Building blocks for the [`Body`](crate::bank::Body) of each
//! instrument, all real-time safe after `new`.

use crate::fx::parts::{flush, OnePole};
use std::f32::consts::{FRAC_PI_4, SQRT_2, TAU};

/// Resonances are advanced side by side, which the compiler turns into vector instructions.
const LANES: usize = 8;
type Lanes = [f32; LANES];

/// Below this (about -110 dB) nothing rings any more.
const SILENCE: f32 = 3e-6;

/// One resonance of a piece of wood or metal.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mode {
    pub hz: f32,
    /// Seconds to fall by 60 dB.
    pub secs: f32,
    /// Level of its peak, linear. A minus sign turns it round, which moves the dips between modes.
    pub gain: f32,
    /// -1 left ..= 1 right.
    pub pan: f32,
}

impl Mode {
    /// `q` as measured, instead of a time.
    pub fn with_q(hz: f32, q: f32, gain: f32, pan: f32) -> Self {
        Self {
            hz,
            secs: 6.91 * q / (std::f32::consts::PI * hz),
            gain,
            pan,
        }
    }
}

/// A set of resonances that all hear the same thing.
pub(crate) struct Modes {
    groups: Box<[Group]>,
    sample_rate: f32,
}

#[derive(Clone, Copy, Default)]
struct Group {
    re: Lanes,
    im: Lanes,
    cos: Lanes,
    sin: Lanes,
    take: Lanes,
    left: Lanes,
    right: Lanes,
}

impl Modes {
    /// For a sound going through: `gain` is what a steady tone on the resonance comes out with.
    pub fn new(sample_rate: f32, modes: impl IntoIterator<Item = Mode>) -> Self {
        // Twice, because a real tone puts only half its strength into each direction of turning.
        Self::build(sample_rate, modes, |radius| 2.0 * (1.0 - radius))
    }

    /// For knocks: `gain` is the level at which the mode rings after a blow of size 1.
    pub fn struck(sample_rate: f32, modes: impl IntoIterator<Item = Mode>) -> Self {
        Self::build(sample_rate, modes, |_| 1.0)
    }

    fn build(
        sample_rate: f32,
        modes: impl IntoIterator<Item = Mode>,
        take: impl Fn(f32) -> f32,
    ) -> Self {
        let mut groups = vec![];
        let fits = modes.into_iter().filter(|m| m.hz < 0.42 * sample_rate);
        for (i, m) in fits.enumerate() {
            if i % LANES == 0 {
                groups.push(Group::default());
            }
            let (Some(g), lane) = (groups.last_mut(), i % LANES) else {
                break;
            };
            let radius = (-6.91 / (m.secs.max(0.001) * sample_rate)).exp();
            let (sin, cos) = (TAU * m.hz / sample_rate).sin_cos();
            (g.cos[lane], g.sin[lane]) = (cos * radius, sin * radius);
            g.take[lane] = take(radius);
            let (right, left) = ((m.pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4).sin_cos();
            g.left[lane] = m.gain * left * SQRT_2;
            g.right[lane] = m.gain * right * SQRT_2;
        }
        Self {
            groups: groups.into_boxed_slice(),
            sample_rate,
        }
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> [f32; 2] {
        let (mut l, mut r) = ([0.0; LANES], [0.0; LANES]);
        for g in self.groups.iter_mut() {
            for i in 0..LANES {
                let re = g.re[i] * g.cos[i] - g.im[i] * g.sin[i] + x * g.take[i];
                g.im[i] = g.re[i] * g.sin[i] + g.im[i] * g.cos[i];
                g.re[i] = re;
                l[i] += re * g.left[i];
                r[i] += re * g.right[i];
            }
        }
        [l.iter().sum(), r.iter().sum()]
    }

    /// Real and imaginary part of the left response at `hz`.
    pub fn response(&self, hz: f32) -> (f32, f32) {
        let (s, c) = (TAU * hz / self.sample_rate).sin_cos();
        let mut sum = (0.0, 0.0);
        for g in self.groups.iter() {
            for i in 0..LANES {
                // take * (1 - a z) / (1 - 2 a z + (a^2 + b^2) z^2) with z = e^-jw.
                let (a, square) = (g.cos[i], g.cos[i] * g.cos[i] + g.sin[i] * g.sin[i]);
                let (n_re, n_im) = (1.0 - a * c, a * s);
                let (c2, s2) = (c * c - s * s, 2.0 * s * c);
                let (d_re, d_im) = (1.0 - 2.0 * a * c + square * c2, 2.0 * a * s - square * s2);
                let d = (d_re * d_re + d_im * d_im).max(1e-20);
                let k = g.take[i] * g.left[i] / d;
                sum.0 += k * (n_re * d_re + n_im * d_im);
                sum.1 += k * (n_im * d_re - n_re * d_im);
            }
        }
        sum
    }

    /// Call once per block. Drops leftovers, and tells whether anything still rings.
    pub fn rest(&mut self) -> bool {
        let mut loudest = 0.0f32;
        for g in self.groups.iter_mut() {
            for i in 0..LANES {
                let level = g.re[i].abs() + g.im[i].abs();
                if level < 1e-12 {
                    (g.re[i], g.im[i]) = (0.0, 0.0);
                }
                loudest = loudest.max(level * (g.left[i].abs() + g.right[i].abs()));
            }
        }
        loudest > SILENCE
    }

    pub fn clear(&mut self) {
        for g in self.groups.iter_mut() {
            (g.re, g.im) = ([0.0; LANES], [0.0; LANES]);
        }
    }
}

/// A blow with rounded edges: however many land at once, the force never jumps.
#[derive(Clone, Copy)]
pub(crate) struct Blow {
    hand: f32,
    force: f32,
    ease: f32,
}

impl Blow {
    /// `secs` until the force peaks.
    pub fn new(sample_rate: f32, secs: f32) -> Self {
        Self {
            hand: 0.0,
            force: 0.0,
            ease: 1.0 - (-1.0 / (secs * sample_rate).max(1.0)).exp(),
        }
    }
    /// A blow of size 1 pushes as much in total as one sample of level 1.
    pub fn land(&mut self, size: f32) {
        self.hand += size * self.ease;
    }
    #[inline]
    pub fn tick(&mut self) -> f32 {
        self.force += (self.hand - self.force) * self.ease;
        self.hand -= self.hand * self.ease;
        self.force
    }
    pub fn rest(&mut self) -> bool {
        self.hand = flush(self.hand);
        self.force = flush(self.force);
        self.hand + self.force.abs() > SILENCE * 0.01
    }
    pub fn clear(&mut self) {
        (self.hand, self.force) = (0.0, 0.0);
    }
}

/// How a string that rings along is set up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tuned {
    pub key: f32,
    pub pan: f32,
}

/// Strings that nobody plays: they pick up whatever sounds on their own partials and hand it back,
/// slowly. How freely each may ring can change while it plays.
pub(crate) struct Halo {
    strings: Box<[Along]>,
    /// Strings held still take nothing in, so with every damper down they are silent, not an echo.
    quiet: bool,
    /// A loop also holds on to anything that hardly moves, which no string does. Keep it out.
    floor: [OnePole; 2],
    floor_coef: f32,
    /// Frames until the dampers are looked at again.
    left: usize,
    slow_rate: f32,
}

struct Along {
    line: Box<[f32]>,
    at: usize,
    /// Tunes the string between two whole lengths.
    frac: f32,
    old: f32,
    dull: f32,
    dull_coef: f32,
    hz: f32,
    pan: [f32; 2],
    /// Loop gain and how much is taken in, now and per frame.
    gain: f32,
    slide: f32,
    take: f32,
    /// Share of the input that reaches the string: 1, unless a damper keeps it out.
    feed: f32,
    /// Seconds to fall by 60 dB, wanted.
    secs: f32,
}

/// Frames between two looks at the dampers.
const DAMPER_STEP: usize = 64;

impl Halo {
    /// Allocate the tuned delay lines up front so playing needs no heap traffic.
    pub fn new(sample_rate: f32, dull_hz: f32, strings: impl IntoIterator<Item = Tuned>) -> Self {
        let dull_coef = 1.0 - (-TAU * dull_hz / sample_rate).exp();
        let strings = strings
            .into_iter()
            .map(|t| {
                let hz = crate::bank::key_hz(t.key);
                // The dulling filter holds the sound up by this much at low frequencies.
                let lag = (1.0 - dull_coef) / dull_coef;
                let length = (sample_rate / hz - lag).max(2.0);
                let (right, left) = ((t.pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4).sin_cos();
                Along {
                    line: vec![0.0; length as usize].into_boxed_slice(),
                    at: 0,
                    frac: length.fract(),
                    old: 0.0,
                    dull: 0.0,
                    dull_coef,
                    hz,
                    pan: [left * SQRT_2, right * SQRT_2],
                    gain: 0.0,
                    slide: 0.0,
                    take: 0.0,
                    feed: 1.0,
                    secs: 0.0,
                }
            })
            .collect();
        Self {
            strings,
            quiet: false,
            floor: Default::default(),
            floor_coef: OnePole::coef(sample_rate, 45.0),
            left: 0,
            slow_rate: sample_rate / DAMPER_STEP as f32,
        }
    }

    /// Start with damped strings closed so they cannot colour the first attack as they settle.
    pub fn quiet_when_damped(mut self) -> Self {
        self.quiet = true;
        for s in self.strings.iter_mut() {
            if s.secs <= 0.0 {
                s.feed = 0.0;
            }
        }
        self
    }

    /// Let string `i` ring for `secs`; 0 holds it still.
    pub fn let_ring(&mut self, i: usize, secs: f32) {
        if let Some(s) = self.strings.get_mut(i) {
            s.secs = secs;
        }
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> [f32; 2] {
        if self.left == 0 {
            self.left = DAMPER_STEP;
            self.move_dampers();
        }
        self.left -= 1;
        let x = self.floor[0].high(x, self.floor_coef);
        let x = self.floor[1].high(x, self.floor_coef);
        let mut out = [0.0; 2];
        for s in self.strings.iter_mut() {
            s.gain += s.slide;
            let y = s.line[s.at];
            let between = y + (s.old - y) * s.frac;
            s.old = y;
            s.dull += (between - s.dull) * s.dull_coef;
            s.line[s.at] = flush(x * s.take + s.dull * s.gain);
            s.at += 1;
            if s.at == s.line.len() {
                s.at = 0;
            }
            out[0] += s.dull * s.pan[0];
            out[1] += s.dull * s.pan[1];
        }
        out
    }

    /// Dampers are felt: they take a few hundredths of a second to land or to lift.
    fn move_dampers(&mut self) {
        // Let input and feedback follow the same felt motion without changing the modelled grand.
        let quiet = self.quiet;
        let ease = 1.0 - (-1.0 / (0.03 * self.slow_rate)).exp();
        for s in self.strings.iter_mut() {
            let wanted = if s.secs > 0.0 {
                (-6.91 / (s.secs * s.hz)).exp()
            } else {
                0.0
            };
            // Flush damper gain before easing so closed strings never stick at subnormals.
            s.gain = flush(s.gain);
            let next = flush(s.gain + (wanted - s.gain) * ease);
            s.slide = if next == 0.0 && s.gain == 0.0 {
                0.0
            } else {
                (next - s.gain) / DAMPER_STEP as f32
            };
            // Fade the drive separately so a closed string can reject even its own pitch.
            let open = if quiet && s.secs <= 0.0 { 0.0 } else { 1.0 };
            s.feed = flush(s.feed + (open - s.feed) * ease);
            s.take = (1.0 - next) * s.feed;
        }
    }

    pub fn rest(&mut self) -> bool {
        self.strings.iter_mut().fold(false, |rings, s| {
            // Flush closed damper gain here as well so silent halos drop to exact zero.
            s.gain = flush(s.gain);
            s.dull = flush(s.dull);
            // Reading one sample per block would miss what is on its way round the string.
            let loudest = s.line.iter().step_by(9).fold(0.0f32, |m, x| m.max(x.abs()));
            rings | (loudest > SILENCE)
        })
    }

    pub fn clear(&mut self) {
        for s in self.strings.iter_mut() {
            s.line.fill(0.0);
            (s.old, s.dull) = (0.0, 0.0);
        }
        self.floor = Default::default();
    }
}

/// A fixed quirk of one key or string, -1..=1: the same key always answers the same, as on a real
/// instrument that is well kept but not perfect. `what` tells independent quirks apart.
pub(crate) fn quirk(key: f32, what: u32) -> f32 {
    let mut x = (key.round() as i32 as u32)
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(what.wrapping_mul(0x85EB_CA6B))
        ^ 0x2545_F491;
    for _ in 0..2 {
        x ^= x >> 15;
        x = x.wrapping_mul(0x2C1B_3C6D);
        x ^= x >> 13;
    }
    x as i32 as f32 * (1.0 / 2_147_483_648.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    #[test]
    fn resonances_answer_as_computed() {
        let mut modes = Modes::new(
            SR,
            [
                Mode::with_q(200.0, 20.0, 0.8, 0.0),
                Mode::with_q(430.0, 25.0, -0.5, 0.4),
            ],
        );
        for hz in [120.0, 200.0, 300.0, 430.0, 2_000.0] {
            let (re, im) = modes.response(hz);
            modes.clear();
            let y: Vec<f32> = (0..48_000)
                .map(|i| modes.tick((i as f32 / SR * hz * TAU).sin())[0])
                .collect();
            let heard = lab::rms(&y[24_000..]) * SQRT_2;
            let drawn = (re * re + im * im).sqrt();
            assert!((heard / drawn - 1.0).abs() < 0.02, "{hz}: {heard} {drawn}");
        }
        let (re, im) = modes.response(200.0);
        assert!(((re * re + im * im).sqrt() - 0.8).abs() < 0.06);
    }

    #[test]
    fn a_knock_rings_and_ends() {
        let mut modes = Modes::struck(
            SR,
            [Mode {
                hz: 150.0,
                secs: 0.2,
                gain: 0.1,
                pan: 0.0,
            }],
        );
        let mut blow = Blow::new(SR, 0.001);
        blow.land(1.0);
        let y: Vec<f32> = (0..24_000).map(|_| modes.tick(blow.tick())[0]).collect();
        assert!((0.04..0.1).contains(&lab::peak(&y)), "{}", lab::peak(&y));
        assert!(y[0].abs() < 0.01 && lab::max_step(&y) < 0.01);
        assert!((lab::t60(&y, SR, 0.02, 0.15) - 0.2).abs() < 0.03);
        assert!(!modes.rest() && !blow.rest());
    }

    #[test]
    fn strings_ring_along_with_their_own_notes_only() {
        let answer = |hz: f32, secs: f32| {
            let mut halo = Halo::new(
                SR,
                4_000.0,
                [Tuned {
                    key: 45.0,
                    pan: 0.0,
                }],
            );
            halo.let_ring(0, secs);
            let y: Vec<f32> = (0..96_000)
                .map(|i| {
                    let x = if i < 48_000 {
                        (i as f32 / SR * hz * TAU).sin()
                    } else {
                        0.0
                    };
                    halo.tick(x)[0]
                })
                .collect();
            (
                lab::db(lab::rms(&y[36_000..48_000])),
                lab::db(lab::rms(&y[60_000..72_000])),
                halo.rest(),
            )
        };
        // Key 45 is A2, 110 Hz.
        let (own, own_after, _) = answer(220.0, 4.0);
        let (other, _, _) = answer(233.0, 4.0);
        assert!(own > other + 12.0, "{own:.0} against {other:.0} dB");
        assert!(own_after > own - 20.0, "rings on: {own:.0} {own_after:.0}");
        let (_, damped, rings) = answer(220.0, 0.05);
        assert!(damped < -90.0 && !rings, "{damped:.0} dB");
    }

    /// Drive A2 at its octave to check both absolute silence and recovery after lifting the damper.
    #[test]
    fn damped_strings_can_keep_out_of_the_way() {
        // A single centred string makes any damped echo easy to detect.
        let mut halo = Halo::new(
            SR,
            4_000.0,
            [Tuned {
                key: 45.0,
                pan: 0.0,
            }],
        )
        .quiet_when_damped();
        // Repeat the same second of input on either side of the damper change.
        let drive = |halo: &mut Halo| -> Vec<f32> {
            (0..48_000)
                .map(|i| halo.tick((i as f32 / SR * 220.0 * TAU).sin())[0])
                .collect()
        };
        assert_eq!(lab::peak(&drive(&mut halo)), 0.0);
        halo.let_ring(0, 4.0);
        // Measure after the string has had time to build up a steady response.
        let open = lab::db(lab::rms(&drive(&mut halo)[36_000..]));
        assert!(open > -12.0, "{open:.1} dB");
    }

    #[test]
    fn quirks_are_fixed_and_spread_out() {
        let all: Vec<f32> = (0..128).map(|k| quirk(k as f32, 1)).collect();
        let mean = all.iter().sum::<f32>() / 128.0;
        assert!(mean.abs() < 0.15, "{mean}");
        assert!(all.iter().filter(|x| x.abs() > 0.5).count() > 40);
        assert_eq!(quirk(60.0, 1), quirk(60.2, 1));
        assert!((quirk(60.0, 1) - quirk(60.0, 2)).abs() > 1e-3);
    }
}
