//! Where a recording starts and ends, and how loud it is over time.

use crate::{
    audio::Audio,
    db, gain,
    tone::{self, Band, Kind},
};
use std::f32::consts::PI;

/// How much may be left before the attack.
const LEAD_SECS: f32 = 0.0015;
const FADE_IN_SECS: f32 = 0.0008;
/// Steps of the level curve.
pub const STEP_SECS: f32 = 0.02;
/// A tail this far below the peak is not worth its space.
const FLOOR_DB: f32 = -66.0;

/// Level in dB, one value every [`STEP_SECS`], over all sides.
pub fn levels(audio: &Audio) -> Vec<f32> {
    let step = (STEP_SECS * audio.rate) as usize;
    (0..audio.len().div_ceil(step.max(1)))
        .map(|i| {
            let range = i * step..((i + 1) * step).min(audio.len());
            let power = |side: &Vec<f32>| rh_lab::rms(&side[range.clone()]).powi(2);
            let all: f32 = audio.sides.iter().map(power).sum();
            db((all / audio.sides.len() as f32).sqrt())
        })
        .collect()
}

pub fn peak(audio: &Audio) -> f32 {
    let sides = audio.sides.iter().map(|s| rh_lab::peak(s));
    sides.fold(0.0, f32::max)
}

/// How far below its peak a note is usually taken to begin.
pub const ATTACK_DB: f32 = 42.0;

/// Cut the silence before the attack and round the edge.
pub fn trim_start(audio: &mut Audio, attack_db: f32) {
    let start = onset(audio, attack_db).saturating_sub((LEAD_SECS * audio.rate) as usize);
    let fade = ((FADE_IN_SECS * audio.rate) as usize).max(1);
    for side in &mut audio.sides {
        // Recorders and preamplifiers leave an offset, which would click.
        let offset = rh_lab::dc(side);
        side.drain(..start);
        for (i, x) in side.iter_mut().enumerate() {
            let edge = (i as f32 / fade as f32).min(1.0);
            *x = (*x - offset) * (0.5 - 0.5 * (PI * edge).cos());
        }
    }
}

/// The frame where the note begins: where it first comes within `attack_db` of its peak.
pub fn onset(audio: &Audio, attack_db: f32) -> usize {
    let loudest = |i: usize| audio.sides.iter().fold(0.0f32, |m, s| m.max(s[i].abs()));
    let early = (3.0 * audio.rate) as usize;
    let top = (0..audio.len().min(early)).map(loudest).fold(0.0, f32::max);
    // The hiss before the note, if there is a before: the quietest 5 ms of the first half second.
    let short = (0.005 * audio.rate) as usize;
    let quiet = (0..(0.5 * audio.rate) as usize / short.max(1))
        .map(|i| i * short..(i + 1) * short)
        .take_while(|r| r.end <= audio.len())
        .map(|r| r.map(loudest).fold(0.0, f32::max))
        .fold(f32::MAX, f32::min);
    let quiet = if quiet == f32::MAX { 0.0 } else { quiet };
    // Clearly above the hiss, yet early enough to have the whole transient.
    let limit = (top * gain(-attack_db))
        .max(2.5 * quiet)
        .min(top * gain(-attack_db.min(20.0)));
    let is_note = |i: &usize| {
        // A lone crackle is not a note: something has to follow within the next 10 ms.
        let after = i + short..(i + 3 * short).min(audio.len());
        loudest(*i) > limit && after.step_by(7).any(|j| loudest(j) > limit)
    };
    (0..audio.len()).find(is_note).unwrap_or(0)
}

/// The frame after which there is nothing left but hiss.
pub fn end(audio: &Audio) -> usize {
    let levels = levels(audio);
    let top = levels.iter().copied().fold(f32::MIN, f32::max);
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    // The softest tenth is the room, unless the note was cut off while still ringing.
    let room = sorted[sorted.len() / 10];
    let floor = if room < top - 35.0 {
        room + 5.0
    } else {
        f32::MIN
    };
    let floor = floor.max(top + FLOOR_DB);
    let last = levels
        .iter()
        .rposition(|l| *l > floor)
        .map_or(levels.len(), |i| i + 1);
    ((last as f32 * STEP_SECS * audio.rate) as usize).min(audio.len())
}

/// True when the recording stops while the note is still well audible.
pub fn cut_off(audio: &Audio) -> bool {
    let levels = levels(audio);
    let top = levels.iter().copied().fold(f32::MIN, f32::max);
    // The very last step may be a fraction of one.
    let last = levels.iter().rev().skip(1).take(2);
    last.copied().fold(f32::MIN, f32::max) > top - 40.0
}

/// Shorten to `frames` and fade out at the end, longer for longer notes.
pub fn trim_end(audio: &mut Audio, frames: usize) {
    let frames = frames.min(audio.len());
    let cut = frames < audio.len();
    let share = if cut { 0.25 } else { 0.08 };
    let longest = (1.5 * audio.rate) as usize;
    let fade = ((frames as f32 * share) as usize).clamp(1, longest.max(1));
    for side in &mut audio.sides {
        side.truncate(frames);
        for (i, x) in side.iter_mut().rev().take(fade).enumerate() {
            *x *= 0.5 - 0.5 * (PI * i as f32 / fade as f32).cos();
        }
    }
}

/// The factor that brings a recording with this peak to 16-bit steps just fine enough for it: rounding
/// adds a noise that is half as loud as the hiss already there.
pub fn fine_enough(audio: &Audio, peak: f32) -> f32 {
    /// Never fewer steps than this up to the peak.
    const FEWEST: f32 = 1_000.0;
    let hiss = Band {
        kind: Kind::LowCut,
        hz: 3_000.0,
        db: 0.0,
        octaves: 2.0,
    };
    let mut highs = audio.clone();
    tone::apply(&mut highs, &[hiss, hiss]);
    // What is silent was faded out.
    let quietest = levels(&highs)
        .into_iter()
        .filter(|l| *l > -120.0)
        .fold(0.0, f32::min);
    let step = 0.5 * gain(quietest) * 12f32.sqrt();
    (1.0 / step).max(FEWEST / peak) / 32_768.0
}

/// How fast a stretch of a note dies away, in dB per second. Never negative.
pub fn fall(levels: &[f32]) -> f32 {
    let n = levels.len() as f32;
    if n < 3.0 {
        return 0.0;
    }
    let (mean_x, mean_y) = ((n - 1.0) / 2.0, levels.iter().sum::<f32>() / n);
    let (mut both, mut spread) = (0.0, 0.0);
    for (i, y) in levels.iter().enumerate() {
        let x = i as f32 - mean_x;
        both += x * (y - mean_y);
        spread += x * x;
    }
    (-both / spread / STEP_SECS).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hiss, then a note that starts at `start` seconds and dies away.
    fn note(start: f32, secs: f32, t60: f32, hiss: f32) -> Audio {
        let rate = 44_100.0;
        let mut seed = 7u32;
        let side = (0..(secs * rate) as usize)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = hiss * ((seed >> 8) as f32 / 8_388_608.0 - 1.0);
                let t = i as f32 / rate - start;
                let wave = if t < 0.0 {
                    0.0
                } else {
                    (2_000.0 * t).sin() * gain(-60.0 * t / t60)
                };
                0.7 * wave + noise + 0.01
            })
            .collect();
        Audio {
            rate,
            sides: vec![side],
        }
    }

    #[test]
    fn starts_right_before_the_note() {
        for (start, hiss) in [(0.0, 0.0), (0.123, 0.0), (0.4, 0.001), (0.02, 0.004)] {
            let mut audio = note(start, 2.0, 1.5, hiss);
            let full = audio.len();
            trim_start(&mut audio, ATTACK_DB);
            let cut = (full - audio.len()) as f32 / 44_100.0;
            assert!(
                cut <= start + 1e-4 && cut > start - 0.002,
                "{start}: cut {cut}"
            );
            assert!(audio.sides[0][0].abs() < 1e-6, "from silence");
            let first = rh_lab::peak(&audio.sides[0][..200]);
            assert!(first > 0.6, "the transient is whole: {first}");
        }
    }

    #[test]
    fn a_crackle_is_not_the_note() {
        let mut audio = note(0.5, 2.0, 1.5, 0.0005);
        audio.sides[0][5_000] += 0.3;
        let at = onset(&audio, ATTACK_DB) as f32 / 44_100.0;
        assert!((at - 0.5).abs() < 0.002, "{at}");
    }

    #[test]
    fn ends_when_only_hiss_is_left() {
        let mut audio = note(0.0, 6.0, 2.0, 0.0);
        audio.sides[0].iter_mut().for_each(|x| *x -= 0.01);
        let at = end(&audio) as f32 / 44_100.0;
        assert!((at - 2.2).abs() < 0.15, "66 dB down: {at}");
        trim_end(&mut audio, (1.0 * 44_100.0) as usize);
        assert_eq!(audio.len(), 44_100);
        assert!(audio.sides[0][44_099].abs() < 1e-4);
        assert!(rh_lab::max_step(&audio.sides[0][30_000..]) < 0.05);
    }

    #[test]
    fn measures_how_fast_a_note_dies() {
        let mut audio = note(0.0, 2.0, 3.0, 0.0);
        audio.sides[0].iter_mut().for_each(|x| *x -= 0.01);
        assert!((fall(&levels(&audio)[5..80]) - 20.0).abs() < 0.3);
        assert_eq!(fall(&[1.0, 2.0, 3.0]), 0.0);
    }
}
