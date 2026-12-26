//! Effects.
//!
//! * Per track, inside [`TrackSound`](crate::TrackSound), in this order: [`squash`] (the leveler),
//!   [`dirt`], the [`amp`] or [`tape`] of the sound or plain [`drive`], [`cab`] (speaker + mic),
//!   tone bands ([`eq`]), [`width`], [`motion`], [`echo`] and [`room`]. [`swap`] holds the
//!   footswitches and lets one part take the place of another.
//! * Shared by the whole mix: [`Reverb`] (fed by the Space macro), [`Limiter`] and [`Click`].
//!
//! Every effect allocates in `new` only. Knobs go through [`smooth::Smooth`], feedback loops go
//! through [`parts::flush`], and an effect that has nothing to do costs next to nothing.

pub mod amp;
pub mod cab;
mod cab_levels;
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

pub use amp::matched_cab;
pub use click::Click;
pub use limiter::Limiter;
pub use reverb::Reverb;

/// Crossfade half-overlapping Hann windows so a moving read head can reset inaudibly.
#[inline]
fn grains(phase: f32, start: f32, span: f32, read: impl Fn(f32) -> f32) -> f32 {
    // Complementary weights sum to one even for a stationary input.
    let other = if phase < 0.5 {
        phase + 0.5
    } else {
        phase - 0.5
    };
    let mix = 0.5 - 0.5 * parts::sin_turn(phase + 0.25);
    let a = read(start + span * phase);
    let b = read(start + span * other);
    b + mix * (a - b)
}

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
    pub(crate) fn guitar() -> &'static [Vec<f32>; 4] {
        static TAKES: OnceLock<[Vec<f32>; 4]> = OnceLock::new();
        TAKES.get_or_init(|| guitar_at(SR))
    }

    /// Generate the four dry guitar calibration takes at `sr` using the exact block-floor schedule.
    pub(crate) fn guitar_at(sr: f32) -> [Vec<f32>; 4] {
        let strum = [40, 47, 52, 55, 59, 64];
        let riff = [40, 40, 43, 40, 45, 40, 46, 45];
        let melody = [69, 72, 76, 74, 72, 69, 67, 64];
        let picked = [45, 52, 57, 60, 64, 60, 57, 52];
        // Start and end in seconds, key and strength.
        let of = |f: &dyn Fn(usize) -> (f32, f32, u8, u8), n: usize| -> Vec<f32> {
            take_at(sr, &(0..n).map(f).collect::<Vec<_>>())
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
    }

    /// Reference LUFS of the four dry takes at `sr` (cached for 48 kHz).
    pub(crate) fn dry_loudness(sr: f32) -> [f32; 4] {
        if sr == SR {
            static DRY_48: OnceLock<[f32; 4]> = OnceLock::new();
            *DRY_48.get_or_init(|| {
                let takes = guitar();
                std::array::from_fn(|i| lab::loudness(&takes[i], &takes[i], SR))
            })
        } else {
            let takes = guitar_at(sr);
            std::array::from_fn(|i| lab::loudness(&takes[i], &takes[i], sr))
        }
    }

    fn take_at(sr: f32, notes: &[(f32, f32, u8, u8)]) -> Vec<f32> {
        let mut patch: Patch = crate::find_patch("steel-front-porch").unwrap().clone();
        patch.layers[0].voice = VoiceParams::Plucked(PluckedParams {
            material: StringMaterial::Steel,
            pick_position: 0.2,
            body: 0.0,
            decay_secs: 7.0,
            attack: 0.6,
            ..PluckedParams::default()
        });
        patch.shape = Default::default();
        patch.macros = [0.6, 0.0, 0.0, 0.0, 0.0, 0.5];
        patch.gain_db = 0.0;
        let mut sound = TrackSound::new(sr, &patch);
        let total = (3.2 * sr).round() as usize;
        let mut out = Vec::with_capacity(total);
        let blocks = total.div_ceil(MAX_BLOCK);
        for block in 0..blocks {
            let now = |secs: f32| (secs * sr) as usize / MAX_BLOCK == block;
            for (i, (start, end, key, vel)) in notes.iter().enumerate() {
                if now(*end) {
                    sound.note_off(i as u32);
                }
                if now(*start) {
                    sound.note_on(i as u32, *key, *vel);
                }
            }
            let frames = (total - block * MAX_BLOCK).min(MAX_BLOCK);
            let [mut l, mut r, mut a, mut b] = [[0.0; MAX_BLOCK]; 4];
            sound.render(
                &mut l[..frames],
                &mut r[..frames],
                &mut a[..frames],
                &mut b[..frames],
            );
            out.extend_from_slice(&l[..frames]);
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
    pub fn stray(level: f32, process: impl FnMut(&mut [f32], &mut [f32])) -> f32 {
        stray_stereo(level, process).0
    }

    /// Both left and right nonharmonic residue ratios in dB at 48 kHz.
    pub(crate) fn stray_stereo(
        level: f32,
        process: impl FnMut(&mut [f32], &mut [f32]),
    ) -> (f32, f32) {
        stray_stereo_at(SR, level, process)
    }

    /// Both left and right nonharmonic residue ratios in dB at any sample rate `sr`.
    pub(crate) fn stray_stereo_at(
        sr: f32,
        level: f32,
        mut process: impl FnMut(&mut [f32], &mut [f32]),
    ) -> (f32, f32) {
        let common = ((224.0 * 48_000.0 / sr).round() as usize).max(8);
        let upper = ((11_600.0 * 48_000.0 / sr).round() as usize).min(16_384);
        let hz = sr / 32_768.0 * common as f32;
        let mut l = vec![0.0; 65_536];
        for k in 2..5 {
            let step = (k as f64 * hz as f64) / sr as f64 * std::f64::consts::TAU;
            for (i, x) in l.iter_mut().enumerate() {
                *x += level * (i as f64 * step).sin() as f32;
            }
        }
        let mut r = l.clone();
        for (cl, cr) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
            process(cl, cr);
        }
        let ratio = |buf: &[f32]| -> f32 {
            let (mut own, mut foreign) = (0.0f64, 0.0f64);
            let spectrum = lab::spectrum(&buf[32_768..]);
            for (i, m) in spectrum.iter().enumerate().take(upper).skip(30) {
                let away = (i % common).min(common - i % common);
                let power = (*m as f64).powi(2);
                *if away <= 3 { &mut own } else { &mut foreign } += power;
            }
            assert!(own.is_finite() && foreign.is_finite() && own > 1e-12);
            10.0 * (foreign.max(1e-30) / own).log10() as f32
        };
        (ratio(&l), ratio(&r))
    }
}
