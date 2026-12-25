//! Effects.
//!
//! * Per track, inside [`TrackSound`](crate::TrackSound), in this order: [`squash`] (the leveler),
//!   [`dirt`], the [`amp`] or [`tape`] of the sound or plain [`drive`], tone bands ([`eq`]),
//!   [`width`], [`motion`], [`echo`] and [`room`]. [`swap`] holds the footswitches and lets one part
//!   take the place of another.
//! * Shared by the whole mix: [`Reverb`] (fed by the Space macro), [`Limiter`] and [`Click`].
//!
//! Every effect allocates in `new` only. Knobs go through [`smooth::Smooth`], feedback loops go
//! through [`parts::flush`], and an effect that has nothing to do costs next to nothing.

pub mod amp;
mod click;
pub mod dirt;
pub mod drive;
pub mod echo;
pub mod eq;
mod limiter;
pub mod motion;
pub mod parts;
mod reverb;
pub mod room;
pub mod smooth;
pub mod squash;
pub mod swap;
pub mod tape;
pub mod width;

pub use click::Click;
pub use limiter::Limiter;
pub use reverb::Reverb;

/// How loudness and cleanliness are judged in the tests of amplifiers and pedals.
#[cfg(test)]
pub(crate) mod level {
    use super::eq::{Curve, Eq};
    use crate::{TrackSound, MAX_BLOCK};
    use rh_lab as lab;
    use rh_model::{Patch, PluckedParams, StringMaterial, VoiceParams};
    use std::sync::OnceLock;
    const SR: f32 = 48_000.0;

    pub fn sine(hz: f32, level: f32, frames: usize) -> Vec<f32> {
        let step = hz as f64 / SR as f64 * std::f64::consts::TAU;
        (0..frames)
            .map(|i| level * (i as f64 * step).sin() as f32)
            .collect()
    }

    pub fn noise(frames: usize) -> Vec<f32> {
        let mut x = 0x2545_f491u32;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as i32 as f32 / 2_147_483_648.0
        };
        (0..frames).map(|_| next()).collect()
    }

    /// Loudest 5 ms above 9 kHz, where clicks and zipper noise show, in dB.
    pub fn fizz(x: &[f32]) -> f32 {
        let mut y = x.to_vec();
        let mut same = y.clone();
        let cut = Eq::LowCut(9_000.0, 0.7);
        Curve::new(SR, &[cut, cut, cut]).process(&mut y, &mut same);
        lab::db(y[480..].chunks(240).map(lab::rms).fold(0.0, f32::max))
    }

    /// An electric guitar without any pedals: strummed, damped riffs, a lead and soft picking.
    fn guitar() -> &'static [Vec<f32>; 4] {
        static TAKES: OnceLock<[Vec<f32>; 4]> = OnceLock::new();
        TAKES.get_or_init(|| {
            let strum = [40, 47, 52, 55, 59, 64];
            let riff = [40, 40, 43, 40, 45, 40, 46, 45];
            let melody = [69, 72, 76, 74, 72, 69, 67, 64];
            let picked = [45, 52, 57, 60, 64, 60, 57, 52];
            // Start and end in seconds, key and strength.
            let of = |f: &dyn Fn(usize) -> (f32, f32, u8, u8), n: usize| -> Vec<f32> {
                take(&(0..n).map(f).collect::<Vec<_>>())
            };
            [
                of(
                    &|i| {
                        let start = (i / 6) as f32 * 1.6 + (i % 6) as f32 * 0.012;
                        (start, start + 1.5, strum[i % 6] + 5 * (i / 6) as u8, 80)
                    },
                    12,
                ),
                of(
                    &|i| {
                        let start = (i / 2) as f32 * 0.17;
                        let fifth = 7 * (i % 2) as u8;
                        (start, start + 0.07, riff[i / 2 % 8] + fifth, 92)
                    },
                    36,
                ),
                of(
                    &|i| {
                        let start = i as f32 * 0.4;
                        (start, start + 0.39, melody[i % 8], 88)
                    },
                    8,
                ),
                of(
                    &|i| {
                        let start = i as f32 * 0.4;
                        (start, start + 0.39, picked[i % 8], 45)
                    },
                    8,
                ),
            ]
        })
    }

    fn take(notes: &[(f32, f32, u8, u8)]) -> Vec<f32> {
        let mut patch: Patch = crate::find_patch("steel-front-porch").unwrap().clone();
        patch.layers[0].voice = VoiceParams::Plucked(PluckedParams {
            material: StringMaterial::Steel,
            pick_position: 0.2,
            body: 0.0,
            decay_secs: 7.0,
            attack: 0.6,
        });
        patch.shape = Default::default();
        patch.macros = [0.6, 0.0, 0.0, 0.0, 0.0, 0.5];
        patch.gain_db = 0.0;
        let mut sound = TrackSound::new(SR, &patch);
        let mut out = Vec::new();
        for block in 0..1_200 {
            let now = |secs: f32| (secs * SR) as usize / MAX_BLOCK == block;
            for (i, (start, end, key, vel)) in notes.iter().enumerate() {
                if now(*end) {
                    sound.note_off(i as u32);
                }
                if now(*start) {
                    sound.note_on(i as u32, *key, *vel);
                }
            }
            let [mut l, mut r, mut a, mut b] = [[0.0; MAX_BLOCK]; 4];
            sound.render(&mut l, &mut r, &mut a, &mut b);
            out.extend(l);
        }
        out
    }

    /// How much louder a guitar is after `process`, in dB: the average of four ways to play it.
    pub fn played(mut process: impl FnMut(&mut [f32], &mut [f32])) -> f32 {
        let change: f32 = guitar()
            .iter()
            .map(|dry| {
                let (mut l, mut r) = (dry.clone(), dry.clone());
                for (l, r) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                    process(l, r);
                }
                lab::loudness(&l, &r, SR) - lab::loudness(dry, dry, SR)
            })
            .sum();
        change / 4.0
    }

    /// The same for a chord on `root_hz` that rings steadily, as loud as one track usually plays.
    pub fn steady(root_hz: f32, mut process: impl FnMut(&mut [f32], &mut [f32])) -> f32 {
        let mut dry = vec![0.0; 24_000];
        for (k, ratio) in [1.0f32, 1.498, 2.0, 2.52, 2.997, 4.0, 5.04]
            .iter()
            .enumerate()
        {
            for (i, x) in dry.iter_mut().enumerate() {
                let turns = i as f32 * root_hz * ratio / SR + 0.37 * k as f32;
                *x += 0.05 * super::parts::sin_turn(turns);
            }
        }
        let (mut l, mut r) = (dry.clone(), dry.clone());
        process(&mut l, &mut r);
        let from = 3_600;
        lab::loudness(&l[from..], &r[from..], SR) - lab::loudness(&dry[from..], &dry[from..], SR)
    }

    /// What `process` adds to a high chord (E5, B5, E6) that belongs to none of its notes nor to any of
    /// their sums and differences, against everything it gives, in dB. `level` is the peak of a note.
    pub fn stray(level: f32, mut process: impl FnMut(&mut [f32], &mut [f32])) -> f32 {
        // All three are multiples of this many steps of the spectrum below.
        const COMMON: usize = 224;
        let hz = SR / 32_768.0 * COMMON as f32;
        let mut l = vec![0.0; 65_536];
        for k in 2..5 {
            for (x, y) in l.iter_mut().zip(sine(k as f32 * hz, level, 65_536)) {
                *x += y;
            }
        }
        let mut r = l.clone();
        process(&mut l, &mut r);
        let (mut own, mut foreign) = (0.0f64, 0.0f64);
        let spectrum = lab::spectrum(&l[32_768..]);
        for (i, m) in spectrum.iter().enumerate().take(11_600).skip(30) {
            let away = (i % COMMON).min(COMMON - i % COMMON);
            let power = (*m as f64).powi(2);
            *if away <= 3 { &mut own } else { &mut foreign } += power;
        }
        10.0 * (foreign / own).log10() as f32
    }
}
