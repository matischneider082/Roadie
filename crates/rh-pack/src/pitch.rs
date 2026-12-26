//! How high a note really is.
//!
//! First the period is found by comparing the sound with itself, which gives the octave. Then the
//! partials say exactly where it lies: each one's phase is followed over time, and a straight line
//! through `frequency / number` over `number²` separates the pitch from the stretching that stiff
//! strings add.

use rh_dsp::bank::key_hz;
use std::f64::consts::TAU;

/// Partials looked at.
const PARTIALS: usize = 8;

pub fn hz_key(hz: f64) -> f32 {
    (69.0 + 12.0 * (hz / 440.0).log2()) as f32
}

/// The octave and roughly the note, from the sound alone. `None` for noise.
pub fn guess(x: &[f32], rate: f32) -> Option<f32> {
    let x = body(x, rate, 0.4);
    // A quarter of the rate is plenty for this, and sixteen times less work.
    let step = (rate / 11_000.0).round().max(1.0) as usize;
    let y: Vec<f64> = x
        .chunks_exact(step)
        .map(|c| c.iter().map(|v| *v as f64).sum())
        .collect();
    let rate = rate as f64 / step as f64;
    let (shortest, longest) = ((rate / 4_500.0).max(2.0) as usize, (rate / 24.0) as usize);
    let window = y.len().saturating_sub(longest + 1).min(3_000);
    if window < longest / 2 {
        return None;
    }
    // 1 where the sound repeats itself exactly.
    let alike = |lag: usize| {
        let (mut both, mut power) = (0.0, 1e-12);
        for i in 0..window {
            both += y[i] * y[i + lag];
            power += y[i] * y[i] + y[i + lag] * y[i + lag];
        }
        2.0 * both / power
    };
    let curve: Vec<f64> = (0..=longest).map(alike).collect();
    // Only what comes after the first dip is a repetition.
    let dip = curve
        .iter()
        .position(|v| *v < 0.0)
        .unwrap_or(shortest)
        .max(shortest);
    let peaks: Vec<usize> = (dip.max(1)..longest)
        .filter(|i| curve[*i] > curve[i - 1] && curve[*i] >= curve[i + 1])
        .collect();
    let best = peaks.iter().map(|i| curve[*i]).fold(0.0, f64::max);
    if best < 0.5 {
        return None;
    }
    // The first good one: twice the period is as good a repetition, and an octave too low.
    let lag = *peaks.iter().find(|i| curve[**i] > 0.93 * best)?;
    let (a, b, c) = (curve[lag - 1], curve[lag], curve[lag + 1]);
    let exact = lag as f64 + 0.5 * (a - c) / (a - 2.0 * b + c);
    Some(hz_key(rate / exact))
}

/// The exact pitch of a note known to lie within a semitone or so of `near`.
pub fn exact(x: &[f32], rate: f32, near: f32) -> Option<f32> {
    let x = body(x, rate, 1.5);
    let base = coarse(x, rate, near)?;
    // Two overlapping windows: long enough to tell partials apart, close enough to count cycles.
    let most = x.len() * 2 / 3;
    let window = ((rate as f64 * 8.0 / base) as usize).clamp(most.min(2_048), most);
    let hop = (x.len() - window).min(window / 2).max(1);
    let mut points = vec![];
    for number in 1..=PARTIALS {
        let mut hz = base * number as f64;
        if hz > 0.45 * rate as f64 {
            break;
        }
        let mut level = 0.0;
        // Twice: once more from where the first look says it is.
        for _ in 0..2 {
            let (a, b) = (
                phasor(&x[..window], hz, rate),
                phasor(&x[hop..hop + window], hz, rate),
            );
            level = (a.0 * a.0 + a.1 * a.1)
                .sqrt()
                .min((b.0 * b.0 + b.1 * b.1).sqrt());
            let turned = (b.1 * a.0 - b.0 * a.1).atan2(b.0 * a.0 + b.1 * a.1);
            let expected = TAU * hz * hop as f64 / rate as f64;
            let ahead = (turned - expected).rem_euclid(TAU);
            let ahead = if ahead > TAU / 2.0 {
                ahead - TAU
            } else {
                ahead
            };
            hz += ahead * rate as f64 / hop as f64 / TAU;
        }
        // Far off is another sound, not this partial.
        if (hz / (base * number as f64)).log2().abs() < 0.06 {
            points.push((number as f64, hz / number as f64, level));
        }
    }
    let loudest = points.iter().map(|p| p.2).fold(0.0, f64::max);
    points.retain(|p| p.2 > 0.03 * loudest);
    let (pitch, stretch) = line(&points, base)?;
    // The ear goes by the lower partials.
    Some(hz_key(pitch + 4.0 * stretch))
}

/// The pitch a held note settles on. Players slide into notes, lean on them and add vibrato, so this
/// takes a short look many times a second and averages the middle half of what it hears.
pub fn settled(x: &[f32], rate: f32, near: f32) -> Option<f32> {
    let frames = |secs: f32| (secs * rate) as usize;
    let start = frames(0.3).min(x.len() / 4);
    // The note fades before the recording ends.
    let end = x.len().saturating_sub(frames(0.8)).max(start + 1);
    let looks = (start..end)
        .step_by(frames(0.047))
        .map(|at| &x[at..(at + frames(0.5)).min(x.len())]);
    usual(looks, rate, near).or_else(|| exact(x, rate, near))
}

/// The pitch of a string once the blow is over, which stretches it and has a knock of its own. Looks only
/// where the note is still well above the room around it.
pub fn struck(x: &[f32], rate: f32, near: f32) -> Option<f32> {
    /// How far a note may have died away, in decibels, and how long it is followed.
    const AUDIBLE_DB: f32 = 20.0;
    const LONGEST_SECS: f32 = 2.5;
    let frames = |secs: f32| (secs * rate) as usize;
    let level = |at: usize| rh_lab::rms(&x[at..(at + frames(0.1)).min(x.len())]);
    let last = x.len().saturating_sub(frames(0.5));
    let floor = level(0) * crate::gain(-AUDIBLE_DB);
    let looks = (frames(0.15)..last.min(frames(LONGEST_SECS)))
        .step_by(frames(0.047))
        .take_while(|at| level(*at) > floor)
        .map(|at| &x[at..at + frames(0.5)]);
    usual(looks, rate, near).or_else(|| exact(x, rate, near))
}

/// The average of the middle half of what is heard in several stretches of a note.
fn usual<'a>(looks: impl Iterator<Item = &'a [f32]>, rate: f32, near: f32) -> Option<f32> {
    let mut heard: Vec<f32> = looks
        .filter_map(|look| exact(look, rate, near))
        .filter(|p| (p - near).abs() < 0.9)
        .collect();
    heard.sort_by(f32::total_cmp);
    let middle = &heard[heard.len() / 4..heard.len() - heard.len() / 4];
    let count = middle.len() as f32;
    (count > 0.0).then(|| middle.iter().sum::<f32>() / count)
}

/// Weighted straight line through `hz` over `number²`: where it starts, and its slope.
fn line(points: &[(f64, f64, f64)], base: f64) -> Option<(f64, f64)> {
    let mut sums = [0.0f64; 5];
    for (number, hz, level) in points {
        let (x, w) = (number * number, level.sqrt() / number);
        for (sum, v) in sums
            .iter_mut()
            .zip([w, w * x, w * x * x, w * hz, w * x * hz])
        {
            *sum += v;
        }
    }
    let [w, x, xx, y, xy] = sums;
    if w <= 0.0 {
        return None;
    }
    let spread = w * xx - x * x;
    if points.len() < 3 || spread <= 0.0 {
        return Some((y / w, 0.0));
    }
    // Strings only ever stretch, and by little.
    let slope = ((w * xy - x * y) / spread).clamp(0.0, base * 1e-3);
    Some(((y - slope * x) / w, slope))
}

/// Pitch within a semitone and a half of `near`, good to a few cents.
fn coarse(x: &[f32], rate: f32, near: f32) -> Option<f64> {
    let period = rate as f64 / key_hz(near) as f64;
    let (low, high) = (
        (period / 1.09) as usize,
        (period * 1.09).ceil() as usize + 1,
    );
    // Further away the same error is larger, so look a few periods ahead.
    let times = ((x.len() / 3) as f64 / period).clamp(1.0, 6.0) as usize;
    // Reserve enough tail samples for the maximum lag searched around `high * times`.
    let reach = times + 1;
    let max_lag = high.saturating_mul(times).saturating_add(reach);
    let window = x.len().checked_sub(max_lag)?.min(12_000);
    if window == 0 {
        return None;
    }
    let alike = |lag: usize| -> f64 {
        let (mut both, mut power) = (0.0, 1e-12);
        for i in 0..window {
            let (a, b) = (x[i] as f64, x[i + lag] as f64);
            both += a * b;
            power += a * a + b * b;
        }
        2.0 * both / power
    };
    let single = (low..=high).max_by(|a, b| alike(*a).total_cmp(&alike(*b)))?;
    let around = single * times;
    let best = (around.saturating_sub(reach)..=around + reach)
        .max_by(|a, b| alike(*a).total_cmp(&alike(*b)))?;
    Some(rate as f64 * times as f64 / best as f64)
}

/// Strength and phase of one frequency.
fn phasor(x: &[f32], hz: f64, rate: f32) -> (f64, f64) {
    let turn = TAU * hz / rate as f64;
    let (step_re, step_im) = (turn.cos(), -turn.sin());
    let (mut re, mut im, mut sum_re, mut sum_im) = (1.0, 0.0, 0.0, 0.0);
    let len = x.len() as f64;
    for (i, v) in x.iter().enumerate() {
        let window = 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / len).cos();
        sum_re += *v as f64 * window * re;
        sum_im += *v as f64 * window * im;
        (re, im) = (re * step_re - im * step_im, re * step_im + im * step_re);
    }
    (sum_re, sum_im)
}

/// A stretch after the attack, where the note has settled.
fn body(x: &[f32], rate: f32, secs: f32) -> &[f32] {
    let skip = ((0.06 * rate) as usize).min(x.len() / 4);
    let end = (skip + (secs * rate) as usize).min(x.len());
    &x[skip..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `stretch` is the inharmonicity of a stiff string.
    fn string(key: f32, stretch: f64, first: f64, rate: f32) -> Vec<f32> {
        let base = 440.0 * ((key as f64 - 69.0) / 12.0).exp2();
        (0..(rate * 1.2) as usize)
            .map(|i| {
                let t = i as f64 / rate as f64;
                (1..=10)
                    .map(|n| n as f64)
                    .map(|n| {
                        let hz = base * n * (1.0 + stretch * n * n).sqrt();
                        let level = if n == 1.0 { first } else { 1.0 / n };
                        level * (TAU * hz * t + n * n).sin() * (-t * (0.5 + 0.3 * n)).exp()
                    })
                    .sum::<f64>() as f32
                    * 0.2
            })
            .collect()
    }

    #[test]
    fn hears_a_hundredth_of_a_semitone() {
        for key in [28.0, 40.13, 52.87, 60.31, 69.0, 80.4, 96.21] {
            let x = string(key, 0.0, 1.0, 44_100.0);
            let guess = guess(&x, 44_100.0).unwrap();
            assert!((guess - key).abs() < 0.3, "{key}: guessed {guess}");
            let exact = exact(&x, 44_100.0, key.round()).unwrap();
            assert!((exact - key).abs() < 0.005, "{key}: measured {exact}");
        }
    }

    #[test]
    fn a_weak_fundamental_does_not_fool_it() {
        let x = string(33.2, 0.0, 0.02, 48_000.0);
        assert!((guess(&x, 48_000.0).unwrap() - 33.2).abs() < 0.3);
        assert!((exact(&x, 48_000.0, 33.0).unwrap() - 33.2).abs() < 0.01);
    }

    #[test]
    fn stiff_strings_are_not_called_sharp() {
        for key in [40.0, 60.0, 72.0] {
            let exact = exact(&string(key, 4e-4, 1.0, 44_100.0), 44_100.0, key).unwrap();
            // The partials reach 34 cents higher; the note itself hardly moves.
            assert!((exact - key).abs() < 0.03, "{key}: {exact}");
        }
    }

    #[test]
    fn sliding_into_a_note_does_not_count() {
        let rate = 44_100.0;
        let mut turn = 0.0f64;
        let x: Vec<f32> = (0..(4.0 * rate) as usize)
            .map(|i| {
                let t = i as f64 / rate as f64;
                // Half a semitone flat at first.
                let key = 62.1 - 0.5 * (-t / 0.5).exp();
                turn += 440.0 * ((key - 69.0) / 12.0).exp2() / rate as f64;
                ((TAU * turn).sin() + 0.4 * (TAU * 2.0 * turn).sin()) as f32 * 0.3
            })
            .collect();
        let heard = settled(&x, rate, 62.0).unwrap();
        assert!((heard - 62.1).abs() < 0.03, "{heard}");
        assert!(exact(&x, rate, 62.0).unwrap() < 61.8);
    }

    #[test]
    fn neither_the_blow_nor_the_room_counts() {
        let rate = 44_100.0;
        let mut seed = 9u32;
        // Struck sharp by a third of a semitone, gone after a second and a half, in a noisy room.
        let mut turn = 0.0f64;
        let x: Vec<f32> = (0..(5.0 * rate) as usize)
            .map(|i| {
                let t = i as f64 / rate as f64;
                let key = 84.1 + 0.3 * (-t / 0.04).exp();
                turn += TAU * 440.0 * ((key - 69.0) / 12.0).exp2() / rate as f64;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let room = 0.002 * ((seed >> 8) as f64 / 8_388_608.0 - 1.0);
                (0.4 * turn.sin() * (-5.0 * t).exp() + room) as f32
            })
            .collect();
        let heard = struck(&x, rate, 84.0).unwrap();
        assert!((heard - 84.1).abs() < 0.015, "{heard}");
        // Too short for a second look.
        let short = struck(&x[..15_000], rate, 84.0).unwrap();
        assert!((short - 84.1).abs() < 0.05, "{short}");
    }

    #[test]
    fn noise_has_no_pitch() {
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..40_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / 8_388_608.0 - 1.0
            })
            .collect();
        assert_eq!(guess(&noise, 44_100.0), None);
        assert_eq!(guess(&[0.0; 40_000], 44_100.0), None);
        assert_eq!(guess(&[0.1; 10], 44_100.0), None);
        assert_eq!(exact(&[0.1; 10], 44_100.0, 60.0), None);
    }

    // Verify coarse pitch search never reads past the slice when single lag hits `high`.
    #[test]
    fn coarse_handles_short_low_note_at_32khz_without_panicking() {
        // A slightly flat note near low C1 forces `single == high` with `times > 1`.
        let rate = 32_000.0;
        let flat = string(22.5, 0.0, 1.0, rate);
        for len in [1_500, 3_500, 7_000, 14_080] {
            // Clamp probe window to the generated buffer so each short length exercises coarse.
            let slice = &flat[..len.min(flat.len())];
            let _ = coarse(slice, rate, 24.0);
        }
    }
}
