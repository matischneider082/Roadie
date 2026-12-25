//! Strings that never existed, whose pitch is therefore known exactly.
#![allow(dead_code)]

use rh_tuner::{Heard, PitchFinder};
use std::f64::consts::{PI, TAU};

/// The same noise every time.
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2_654_435_761) | 1)
    }
    /// Evenly spread over -1..1.
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX) * 2.0 - 1.0
    }
}

/// A plucked string: stiff, dying away, and swinging in two directions at once.
#[derive(Clone)]
pub struct Pluck {
    /// Frequency of the first partial once it has settled.
    pub hz: f64,
    /// Inharmonicity coefficient `B`.
    pub stiffness: f64,
    /// Loudness factor of single partials, first partial first; 1 for the rest.
    pub shape: Vec<f64>,
    /// Where it is plucked, as a share of its length.
    pub place: f64,
    /// Seconds until the first partial has fallen to 37 %.
    pub ring: f64,
    /// Cents sharp at the pluck, and the seconds that takes to wear off.
    pub glide: (f64, f64),
    pub loudness: f64,
}

impl Default for Pluck {
    fn default() -> Self {
        Self {
            hz: 110.0,
            stiffness: 8e-5,
            shape: vec![],
            place: 0.17,
            ring: 2.5,
            glide: (0.0, 1.0),
            loudness: 0.2,
        }
    }
}

impl Pluck {
    pub fn at(hz: f64) -> Self {
        Self {
            hz,
            ..Self::default()
        }
    }

    /// Cents above `hz` at `secs` after the pluck.
    pub fn sharp(&self, secs: f64) -> f64 {
        self.glide.0 * (-secs / self.glide.1).exp()
    }

    /// Add it to `sound`, plucked at `start` seconds.
    pub fn play(&self, sound: &mut [f64], rate: f64, start: f64) {
        let from = (start * rate) as usize;
        let stiff = |k: f64| k * ((1.0 + self.stiffness * k * k) / (1.0 + self.stiffness)).sqrt();
        let sizes: Vec<f64> = (1..=24)
            .map(|k| {
                let k = f64::from(k);
                (PI * k * self.place).sin().abs() / k.powf(1.2)
            })
            .collect();
        let whole = sizes.iter().map(|s| s * s).sum::<f64>().sqrt();
        for (i, size) in sizes.iter().enumerate() {
            let k = (i + 1) as f64;
            let hz = self.hz * stiff(k);
            if hz > 0.45 * rate {
                break;
            }
            let size = size / whole * self.loudness * self.shape.get(i).copied().unwrap_or(1.0);
            let ring = self.ring / (1.0 + 0.3 * (k - 1.0));
            let mut turns = 0.13 * k * k;
            let (mut fade, mut sharp) = (1.0, 1.0);
            for (j, out) in sound[from..].iter_mut().enumerate() {
                let t = j as f64 / rate;
                // Working these out now and then is enough, and much faster.
                if j % 32 == 0 {
                    fade = (-t / ring).exp();
                    sharp = (self.sharp(t) / 1200.0).exp2();
                    if fade < 1e-5 {
                        break;
                    }
                }
                // The other direction of swing dies more slowly and is a hair flat.
                let other = 0.15 * fade.sqrt() * (TAU * (turns - 0.0001 * hz * t + 0.2)).sin();
                let attack = (t / 0.002).min(1.0);
                *out += attack * size * (fade * (TAU * turns).sin() + other);
                turns += hz * sharp / rate;
            }
        }
        // The scrape of the pick.
        let mut noise = Noise::new(7);
        for (j, out) in sound[from..]
            .iter_mut()
            .take((0.02 * rate) as usize)
            .enumerate()
        {
            let t = j as f64 / rate;
            *out += 0.5 * self.loudness * noise.next() * (-t / 0.003).exp();
        }
    }
}

/// What is in the air besides the guitar. Levels are amplitudes.
#[derive(Clone, Copy, Default)]
pub struct Room {
    pub hiss: f64,
    pub hum: f64,
    /// 50 or 60.
    pub mains: f64,
}

impl Room {
    pub fn play(&self, sound: &mut [f64], rate: f64) {
        let mut noise = Noise::new(99);
        let mut low = 0.0;
        for (i, out) in sound.iter_mut().enumerate() {
            let t = i as f64 / rate;
            let white = noise.next();
            low += 0.05 * (white - low);
            // Rooms rumble more than they hiss.
            *out += self.hiss * (0.5 * white + 3.0 * low);
            for (k, size) in [(1.0, 1.0), (2.0, 0.6), (3.0, 0.5), (5.0, 0.3)] {
                *out += self.hum * size * (TAU * self.mains * k * t).sin();
            }
        }
    }
}

pub fn silence(rate: f64, secs: f64) -> Vec<f64> {
    vec![0.0; (rate * secs) as usize]
}

/// Run a sound through a finder in blocks as a sound card would deliver them.
pub fn listen(finder: &mut PitchFinder, sound: &[f64], rate: f64) -> Vec<(f64, Heard)> {
    let samples: Vec<f32> = sound.iter().map(|x| *x as f32).collect();
    let mut heard = vec![];
    let mut end = 0;
    for block in samples.chunks(480) {
        end += block.len();
        finder.feed(block, |h| heard.push((end as f64 / rate, h)));
    }
    heard
}

pub fn cents(hz: f64, reference: f64) -> f64 {
    1200.0 * (hz / reference).log2()
}
