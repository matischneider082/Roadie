//! Correcting the tone of whole recordings: a microphone too close to the strings, an equaliser
//! turned too far at the time, rumble from the street.

use crate::audio::Audio;
use serde::Deserialize;
use std::f64::consts::{PI, SQRT_2};

/// One turn of an equaliser's knob.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Band {
    pub kind: Kind,
    pub hz: f32,
    /// How much to add or take away. The cuts have no use for it.
    #[serde(default)]
    pub db: f32,
    /// Width of a bell.
    #[serde(default = "two")]
    pub octaves: f32,
}

fn two() -> f32 {
    2.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Around `hz`.
    Bell,
    /// Everything below `hz`.
    Low,
    /// Everything above `hz`.
    High,
    /// Remove what lies below `hz`, 12 dB per octave.
    LowCut,
    /// Remove what lies above `hz`, 12 dB per octave.
    HighCut,
}

/// Pass all sides through all bands.
pub fn apply(audio: &mut Audio, bands: &[Band]) {
    if bands.is_empty() {
        return;
    }
    let rate = audio.rate as f64;
    for side in &mut audio.sides {
        // A constant offset would make the filters start with a thump.
        let offset = rh_lab::dc(side);
        side.iter_mut().for_each(|x| *x -= offset);
        for band in bands {
            band.filter(rate).run(side);
        }
    }
}

/// Second-order filter: how much of the input and of the output it remembers.
struct Filter {
    b: [f64; 3],
    a: [f64; 2],
}

impl Band {
    /// The usual audio equaliser filters (Bristow-Johnson).
    fn filter(&self, rate: f64) -> Filter {
        let w = 2.0 * PI * (self.hz as f64).clamp(5.0, 0.45 * rate) / rate;
        let (sin, cos) = w.sin_cos();
        let amp = 10f64.powf(self.db as f64 / 40.0);
        let gentle = sin / SQRT_2;
        let (b, a) = match self.kind {
            Kind::Bell => {
                let width = (self.octaves as f64).clamp(0.05, 8.0);
                let alpha = sin * (0.5 * 2f64.ln() * width * w / sin).sinh();
                (
                    [1.0 + alpha * amp, -2.0 * cos, 1.0 - alpha * amp],
                    [1.0 + alpha / amp, -2.0 * cos, 1.0 - alpha / amp],
                )
            }
            Kind::Low | Kind::High => {
                // The high shelf is the low one seen in a mirror.
                let turn = if self.kind == Kind::Low { 1.0 } else { -1.0 };
                let (up, down) = (amp + 1.0, amp - 1.0);
                let (c, k) = (turn * cos, 2.0 * amp.sqrt() * gentle);
                (
                    [
                        amp * (up - down * c + k),
                        turn * 2.0 * amp * (down - up * c),
                        amp * (up - down * c - k),
                    ],
                    [
                        up + down * c + k,
                        turn * -2.0 * (down + up * c),
                        up + down * c - k,
                    ],
                )
            }
            Kind::LowCut | Kind::HighCut => {
                let turn = if self.kind == Kind::LowCut { 1.0 } else { -1.0 };
                let half = 0.5 * (1.0 + turn * cos);
                (
                    [half, -2.0 * turn * half, half],
                    [1.0 + gentle, -2.0 * cos, 1.0 - gentle],
                )
            }
        };
        Filter {
            b: b.map(|x| x / a[0]),
            a: [a[1] / a[0], a[2] / a[0]],
        }
    }
}

impl Filter {
    fn run(&self, side: &mut [f32]) {
        let (mut s1, mut s2) = (0.0, 0.0);
        for v in side {
            let x = *v as f64;
            let y = self.b[0] * x + s1;
            s1 = self.b[1] * x - self.a[0] * y + s2;
            s2 = self.b[2] * x - self.a[1] * y;
            *v = y as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the bands do to a steady tone, in dB.
    fn change(bands: &[Band], hz: f64) -> f32 {
        let rate = 44_100.0;
        let side: Vec<f32> = (0..44_100)
            .map(|i| (0.1 * (2.0 * PI * hz * i as f64 / rate).sin() + 0.05) as f32)
            .collect();
        let before = rh_lab::rms(&side[20_000..].iter().map(|x| x - 0.05).collect::<Vec<_>>());
        let mut audio = Audio {
            rate: rate as f32,
            sides: vec![side],
        };
        apply(&mut audio, bands);
        crate::db(rh_lab::rms(&audio.sides[0][20_000..]) / before)
    }

    #[test]
    fn every_kind_does_what_it_says() {
        let band = |kind, hz, db| {
            [Band {
                kind,
                hz,
                db,
                octaves: 1.5,
            }]
        };
        for (kind, db, low, middle, high) in [
            (Kind::Bell, 4.0, 0.0, 4.0, 0.0),
            (Kind::Bell, -6.0, 0.0, -6.0, 0.0),
            (Kind::Low, 5.0, 5.0, 2.5, 0.0),
            (Kind::High, -5.0, 0.0, -2.5, -5.0),
            (Kind::High, 3.0, 0.0, 1.5, 3.0),
            (Kind::LowCut, 0.0, -48.0, -3.0, 0.0),
            (Kind::HighCut, 0.0, 0.0, -3.0, -48.0),
        ] {
            let bands = band(kind, 800.0, db);
            for (hz, wanted) in [(50.0, low), (800.0, middle), (12_800.0, high)] {
                let heard = change(&bands, hz);
                // Near the top of the band the cuts are steeper than on paper.
                let off = heard - wanted;
                assert!(
                    off.abs() < 0.35 || (wanted < -40.0 && off.abs() < 8.0),
                    "{kind:?} {db} dB at {hz} Hz: {heard}"
                );
            }
        }
    }

    #[test]
    fn no_bands_change_nothing() {
        let mut audio = Audio {
            rate: 44_100.0,
            sides: vec![vec![0.3, -0.2, 0.1]],
        };
        let before = audio.clone();
        apply(&mut audio, &[]);
        assert_eq!(audio, before);
    }
}
