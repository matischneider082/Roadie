//! Filters that stay put: the tone bands of a sound, and the ups and downs of a loudspeaker.
//!
//! A response is written as a list of [`Eq`] moves with frequencies and decibels, the way one would
//! read them off a measured curve, and [`Curve`] plays them one after the other on both channels.

use super::parts::flush;
use super::smooth::Smooth;
use rh_model::Shape;
use std::f32::consts::{FRAC_1_SQRT_2, PI};

/// One move, with frequencies in hertz and levels in decibels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Eq {
    /// Takes away what lies below, 12 dB per octave: `(hz, q)`. A `q` above 0.7 leaves a bump.
    LowCut(f32, f32),
    /// Takes away what lies above, 12 dB per octave: `(hz, q)`.
    HighCut(f32, f32),
    /// `(hz, db)`
    LowShelf(f32, f32),
    /// `(hz, db)`
    HighShelf(f32, f32),
    /// `(hz, q, db)`
    Bell(f32, f32, f32),
}

/// One second-order section in state-variable form, which stays exact at low frequencies.
#[derive(Clone, Copy, Debug)]
struct Section {
    g: f32,
    k: f32,
    a: [f32; 3],
    /// How much of input, band and low make up the output.
    mix: [f32; 3],
    s1: [f32; 2],
    s2: [f32; 2],
}

impl Section {
    fn new(sample_rate: f32, eq: Eq) -> Self {
        let warp = |hz: f32| (PI * (hz / sample_rate).clamp(1e-4, 0.49)).tan();
        let amp = |db: f32| 10f32.powf(db / 40.0);
        let (g, k, mix) = match eq {
            Eq::LowCut(hz, q) => (warp(hz), 1.0 / q, [1.0, -1.0 / q, -1.0]),
            Eq::HighCut(hz, q) => (warp(hz), 1.0 / q, [0.0, 0.0, 1.0]),
            Eq::LowShelf(hz, db) => {
                let (a, k) = (amp(db), 1.0 / FRAC_1_SQRT_2);
                (warp(hz) / a.sqrt(), k, [1.0, k * (a - 1.0), a * a - 1.0])
            }
            Eq::HighShelf(hz, db) => {
                let (a, k) = (amp(db), 1.0 / FRAC_1_SQRT_2);
                (
                    warp(hz) * a.sqrt(),
                    k,
                    [a * a, k * (1.0 - a) * a, 1.0 - a * a],
                )
            }
            Eq::Bell(hz, q, db) => {
                let a = amp(db);
                let k = 1.0 / (q * a);
                (warp(hz), k, [1.0, k * (a * a - 1.0), 0.0])
            }
        };
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self {
            g,
            k,
            a: [a1, g * a1, g * g * a1],
            mix,
            s1: [0.0; 2],
            s2: [0.0; 2],
        }
    }

    #[inline]
    fn tick(&mut self, x: [f32; 2]) -> [f32; 2] {
        let ([a1, a2, a3], [m0, m1, m2]) = (self.a, self.mix);
        std::array::from_fn(|c| {
            let v3 = x[c] - self.s2[c];
            let v1 = a1 * self.s1[c] + a2 * v3;
            let v2 = self.s2[c] + a2 * self.s1[c] + a3 * v3;
            self.s1[c] = 2.0 * v1 - self.s1[c];
            self.s2[c] = 2.0 * v2 - self.s2[c];
            m0 * x[c] + m1 * v1 + m2 * v2
        })
    }

    /// Size of the response at `hz`, linear.
    fn gain(&self, sample_rate: f32, hz: f32) -> f32 {
        // low = 1 / d, band = s / d with d = 1 + k s + s^2, for s on the imaginary axis.
        let w = (PI * (hz / sample_rate).clamp(1e-5, 0.4999)).tan() / self.g;
        let (d_re, d_im) = (1.0 - w * w, self.k * w);
        let [m0, m1, m2] = self.mix;
        let (n_re, n_im) = (m0 * d_re + m2, m0 * d_im + m1 * w);
        ((n_re * n_re + n_im * n_im) / (d_re * d_re + d_im * d_im)).sqrt()
    }
}

/// Sections that work side by side.
const TEAM: usize = 4;
const LANES: usize = 2 * TEAM;

/// Four sections in a row, computed at the same time: while the first filters a sample, the second is
/// at the one before it, and so on. The result is the same as one after the other, but the processor
/// no longer waits for each section to finish. Lanes are left and right of the first section, then of
/// the second, and so on.
struct Team {
    a: [[f32; LANES]; 3],
    mix: [[f32; LANES]; 3],
    s1: [f32; LANES],
    s2: [f32; LANES],
}

impl Team {
    fn play(sections: &mut [Section; TEAM], l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        // On the way in, the later sections still have nothing to do.
        for t in 0..TEAM - 1 {
            for (k, section) in sections.iter_mut().enumerate().take(t + 1) {
                let i = t - k;
                [l[i], r[i]] = section.tick([l[i], r[i]]);
            }
        }
        let mut team = Self {
            a: std::array::from_fn(|j| std::array::from_fn(|i| sections[i / 2].a[j])),
            mix: std::array::from_fn(|j| std::array::from_fn(|i| sections[i / 2].mix[j])),
            s1: std::array::from_fn(|i| sections[i / 2].s1[i % 2]),
            s2: std::array::from_fn(|i| sections[i / 2].s2[i % 2]),
        };
        // What section k left behind for section k + 1.
        let mut done = [0.0; LANES];
        for k in 0..TEAM - 1 {
            let i = TEAM - 2 - k;
            (done[2 * k], done[2 * k + 1]) = (l[i], r[i]);
        }
        for t in TEAM - 1..n {
            let mut x = [0.0; LANES];
            x[2..].copy_from_slice(&done[..LANES - 2]);
            (x[0], x[1]) = (l[t], r[t]);
            done = team.tick(&x);
            let i = t + 1 - TEAM;
            (l[i], r[i]) = (done[LANES - 2], done[LANES - 1]);
        }
        for (i, (s1, s2)) in team.s1.iter().zip(team.s2).enumerate() {
            sections[i / 2].s1[i % 2] = *s1;
            sections[i / 2].s2[i % 2] = s2;
        }
        // On the way out, the first sections are done already.
        for k in 0..TEAM - 1 {
            let i = n - 1 - k;
            (l[i], r[i]) = (done[2 * k], done[2 * k + 1]);
        }
        for t in n..n + TEAM - 1 {
            for (k, section) in sections.iter_mut().enumerate().skip(t + 1 - n) {
                let i = t - k;
                [l[i], r[i]] = section.tick([l[i], r[i]]);
            }
        }
    }

    #[inline]
    fn tick(&mut self, x: &[f32; LANES]) -> [f32; LANES] {
        let mut out = [0.0; LANES];
        let ([a1, a2, a3], [m0, m1, m2]) = (&self.a, &self.mix);
        for i in 0..LANES {
            let v3 = x[i] - self.s2[i];
            let v1 = a1[i] * self.s1[i] + a2[i] * v3;
            let v2 = self.s2[i] + a2[i] * self.s1[i] + a3[i] * v3;
            self.s1[i] = 2.0 * v1 - self.s1[i];
            self.s2[i] = 2.0 * v2 - self.s2[i];
            out[i] = m0[i] * x[i] + m1[i] * v1 + m2[i] * v2;
        }
        out
    }
}

/// A list of [`Eq`] moves, ready to play in stereo.
pub struct Curve {
    sections: Box<[Section]>,
    gain: f32,
    sample_rate: f32,
}

impl Curve {
    /// Moves that do nothing are left out.
    pub fn new(sample_rate: f32, moves: &[Eq]) -> Self {
        let idle = |eq: &Eq| matches!(eq, Eq::LowShelf(_, db) | Eq::HighShelf(_, db) | Eq::Bell(_, _, db) if *db == 0.0);
        Self {
            sections: moves
                .iter()
                .filter(|eq| !idle(eq))
                .map(|eq| Section::new(sample_rate, *eq))
                .collect(),
            gain: 1.0,
            sample_rate,
        }
    }

    /// Scale the whole curve so that music between 90 Hz and 3 kHz comes out as loud as it went in.
    pub fn levelled(mut self) -> Self {
        const STEPS: usize = 40;
        let power: f32 = (0..STEPS)
            .map(|i| {
                let hz = 90.0 * (3000.0f32 / 90.0).powf(i as f32 / (STEPS - 1) as f32);
                self.response(hz).powi(2)
            })
            .sum();
        self.gain = (STEPS as f32 / power.max(1e-6)).sqrt();
        self
    }

    pub fn is_flat(&self) -> bool {
        self.sections.is_empty() && self.gain == 1.0
    }

    /// Size of the response at `hz`, linear.
    pub fn response(&self, hz: f32) -> f32 {
        self.sections
            .iter()
            .fold(self.gain, |g, s| g * s.gain(self.sample_rate, hz))
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.gain != 1.0 {
            l.iter_mut()
                .chain(r.iter_mut())
                .for_each(|x| *x *= self.gain);
        }
        for group in self.sections.chunks_mut(TEAM) {
            match <&mut [Section; TEAM]>::try_from(group) {
                Ok(team) if l.len() >= TEAM => Team::play(team, l, r),
                Err(_) | Ok(_) => {}
            }
        }
        let alone = if l.len() < TEAM {
            0
        } else {
            self.sections.len() / TEAM * TEAM
        };
        for s in &mut self.sections[alone..] {
            for (a, b) in l.iter_mut().zip(r.iter_mut()) {
                [*a, *b] = s.tick([*a, *b]);
            }
        }
        for s in self.sections.iter_mut() {
            // Drop leftovers before they become slow denormal numbers.
            (s.s1, s.s2) = (s.s1.map(flush), s.s2.map(flush));
        }
    }

    pub fn clear(&mut self) {
        for s in self.sections.iter_mut() {
            (s.s1, s.s2) = ([0.0; 2], [0.0; 2]);
        }
    }
}

/// The three tone bands of a sound: a low shelf, a wide bell and a high shelf that can be turned while
/// it plays.
pub struct Bands {
    /// Decibels of low, middle and high, and the place of the middle as octaves above 1 Hz.
    knobs: [Smooth; 4],
    sections: [Section; 3],
    sample_rate: f32,
    flat: bool,
}

impl Bands {
    /// Frames between two looks at the knobs while they turn.
    const STEP: usize = 4;

    pub fn new(sample_rate: f32, shape: &Shape) -> Self {
        let slow_rate = sample_rate / Self::STEP as f32;
        let knobs = Self::wanted(shape).map(|x| Smooth::new(slow_rate, 0.02, x));
        let mut bands = Self {
            knobs,
            sections: [Section::new(sample_rate, Eq::Bell(1_000.0, 0.7, 0.0)); 3],
            sample_rate,
            flat: false,
        };
        bands.set_up();
        bands
    }

    fn wanted(shape: &Shape) -> [f32; 4] {
        let db = |x: f32| {
            if x.is_finite() {
                12.0 * x.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        };
        let hz = if shape.mid_hz.is_finite() {
            shape.mid_hz
        } else {
            900.0
        };
        [
            db(shape.low),
            db(shape.mid),
            db(shape.high),
            hz.clamp(200.0, 5_000.0).log2(),
        ]
    }

    /// Glide to where the knobs of `other` point.
    pub fn follow(&mut self, other: &Self) {
        for (knob, other) in self.knobs.iter_mut().zip(&other.knobs) {
            knob.set(other.target());
        }
    }

    fn set_up(&mut self) {
        let [low, mid, high, octaves] = self.knobs.each_ref().map(Smooth::now);
        for (section, eq) in self.sections.iter_mut().zip([
            Eq::LowShelf(120.0, low),
            Eq::Bell(octaves.exp2(), 0.7, mid),
            Eq::HighShelf(5_000.0, high),
        ]) {
            let (s1, s2) = (section.s1, section.s2);
            *section = Section::new(self.sample_rate, eq);
            (section.s1, section.s2) = (s1, s2);
        }
        let [low, mid, high, _] = &self.knobs;
        self.flat = low.off() && mid.off() && high.off();
    }

    /// Finish pending changes at once. Only for use in silence.
    pub fn settle(&mut self) {
        self.knobs.iter_mut().for_each(Smooth::snap);
        self.set_up();
    }

    pub fn clear(&mut self) {
        for s in &mut self.sections {
            (s.s1, s.s2) = ([0.0; 2], [0.0; 2]);
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let mut at = 0;
        while at < l.len() {
            let mut to = l.len();
            if !self.knobs.iter().all(Smooth::settled) {
                to = to.min(at + Self::STEP);
                self.knobs.iter_mut().for_each(|k| _ = k.tick());
                self.set_up();
            }
            if self.flat {
                // Nothing to play, but remember nothing old either.
                self.clear();
                return;
            }
            for s in &mut self.sections {
                for (a, b) in l[at..to].iter_mut().zip(&mut r[at..to]) {
                    [*a, *b] = s.tick([*a, *b]);
                }
                (s.s1, s.s2) = (s.s1.map(flush), s.s2.map(flush));
            }
            at = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    use std::f32::consts::TAU;
    const SR: f32 = 48_000.0;

    fn db(moves: &[Eq], hz: f32) -> f32 {
        lab::db(Curve::new(SR, moves).response(hz))
    }

    #[test]
    fn moves_do_what_they_say() {
        let shelf = [Eq::LowShelf(120.0, 6.0)];
        assert!((db(&shelf, 20.0) - 6.0).abs() < 0.2 && db(&shelf, 2_000.0).abs() < 0.1);
        assert!(
            (db(&shelf, 120.0) - 3.0).abs() < 0.2,
            "half way at the corner"
        );
        let shelf = [Eq::HighShelf(5_000.0, -12.0)];
        assert!((db(&shelf, 20_000.0) + 12.0).abs() < 0.3 && db(&shelf, 300.0).abs() < 0.1);
        let bell = [Eq::Bell(900.0, 0.8, -7.0)];
        assert!((db(&bell, 900.0) + 7.0).abs() < 0.05 && db(&bell, 40.0).abs() < 0.1);
        assert!((db(&[Eq::LowCut(100.0, FRAC_1_SQRT_2)], 25.0) + 24.0).abs() < 0.5);
        assert!((db(&[Eq::HighCut(1_000.0, FRAC_1_SQRT_2)], 4_000.0) + 24.5).abs() < 1.0);
    }

    #[test]
    fn what_plays_is_what_was_drawn() {
        let moves = [
            Eq::LowCut(75.0, 1.1),
            Eq::Bell(420.0, 1.0, -3.0),
            Eq::HighShelf(2_000.0, 4.0),
            Eq::HighCut(4_800.0, 1.0),
        ];
        for hz in [60.0, 110.0, 440.0, 2_300.0, 7_000.0] {
            let mut x: Vec<f32> = (0..48_000)
                .map(|i| (i as f64 * hz as f64 / 48_000.0 * std::f64::consts::TAU).sin() as f32)
                .collect();
            let mut y = x.clone();
            let mut curve = Curve::new(SR, &moves);
            curve.process(&mut x, &mut y);
            assert_eq!(x, y);
            let heard = lab::db(lab::rms(&x[24_000..]) * 2f32.sqrt());
            assert!(
                (heard - db(&moves, hz)).abs() < 0.1,
                "{hz} Hz: {heard} dB, drawn {}",
                db(&moves, hz)
            );
        }
        assert!((TAU - 2.0 * PI).abs() < 1e-6);
    }

    #[test]
    fn working_side_by_side_gives_the_same_result() {
        let moves: Vec<Eq> = (0..9)
            .map(|i| {
                Eq::Bell(
                    120.0 * (i + 1) as f32,
                    1.5,
                    if i % 2 == 0 { 4.0 } else { -5.0 },
                )
            })
            .collect();
        let x: Vec<f32> = (0..700)
            .map(|i| (i as f32 * i as f32 * 0.01).sin())
            .collect();
        let play = |block: usize, one_by_one: bool| {
            let (mut l, mut r) = (x.clone(), x.iter().map(|x| -0.5 * x).collect::<Vec<_>>());
            let mut curves: Vec<Curve> = if one_by_one {
                moves.iter().map(|m| Curve::new(SR, &[*m])).collect()
            } else {
                vec![Curve::new(SR, &moves)]
            };
            for (l, r) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
                curves.iter_mut().for_each(|c| c.process(l, r));
            }
            (l, r)
        };
        let alone = play(700, true);
        for block in [1, 3, 4, 5, 64, 700] {
            assert_eq!(play(block, false), alone, "blocks of {block}");
        }
    }

    #[test]
    fn bands_turn_smoothly_and_leave_no_trace_when_flat() {
        let shape = |low, mid, high| Shape {
            low,
            mid,
            high,
            ..Shape::default()
        };
        let mut bands = Bands::new(SR, &shape(0.0, 0.0, 0.0));
        let x: Vec<f32> = (0..96_000).map(|i| 0.2 * (i as f32 * 0.02).sin()).collect();
        let (mut l, mut r) = (x.clone(), x.clone());
        for (i, (l, r)) in l.chunks_mut(96).zip(r.chunks_mut(96)).enumerate() {
            match i {
                200 => bands.follow(&Bands::new(SR, &shape(1.0, -1.0, 1.0))),
                500 => bands.follow(&Bands::new(SR, &shape(-1.0, 1.0, 0.0))),
                800 => bands.follow(&Bands::new(SR, &shape(0.0, 0.0, 0.0))),
                _ => {}
            }
            bands.process(l, r);
        }
        assert_eq!(l, r);
        assert_eq!(l[..19_200], x[..19_200]);
        assert_eq!(l[90_000..], x[90_000..]);
        // 153 Hz with up to 12 dB of boost; a click would be far steeper.
        assert!(lab::max_step(&l) < 0.018, "{}", lab::max_step(&l));
        // Once there, it is the same curve as the one that is drawn.
        let still = Curve::new(
            SR,
            &[Eq::LowShelf(120.0, 12.0), Eq::Bell(900.0, 0.7, -12.0)],
        );
        let heard = lab::db(lab::rms(&l[40_000..47_000]) / lab::rms(&x[40_000..47_000]));
        assert!(
            (heard - lab::db(still.response(152.8))).abs() < 0.3,
            "{heard}"
        );
    }

    #[test]
    fn nothing_to_do_is_left_out() {
        assert!(Curve::new(SR, &[Eq::LowShelf(120.0, 0.0), Eq::Bell(900.0, 0.7, 0.0)]).is_flat());
        assert!(!Curve::new(SR, &[Eq::LowShelf(120.0, 1.0)]).is_flat());
    }
}
