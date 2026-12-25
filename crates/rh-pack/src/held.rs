//! Care for instruments that hold their notes: bows, winds, voices.
//!
//! A plucked string is what it is. A held note was made by somebody over several seconds, and three
//! things about it get in the way of playing melodies: some notes swell in slowly and others do not,
//! the player drifts towards one microphone, and the sections of an orchestra were recorded one at a
//! time. A recipe asks for each correction by itself; without that, recordings stay as they are.

use crate::{
    audio::Audio,
    gain, shape,
    tone::{self, Band, Kind},
};
use rh_dsp::{bank::key_hz, samples::Zone};
use serde::Deserialize;
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Held {
    /// Do without the last seconds, where somebody already cross-faded the recording for a loop of
    /// their own. What is left stays at least [`LEAST_SECS`] long.
    pub leave_end_secs: f32,
    /// A note has reached its level after so many seconds. Slower starts are brought forward.
    pub settle_secs: Option<f32>,
    /// Fade in over so many seconds, for recordings that were cut in the middle of the bow stroke.
    pub rise_secs: f32,
    /// How much of slow swells later in the note is evened out, 0..=1.
    pub calm: f32,
    /// Bring both sides to the same level, then scale what sets them apart: 0 is one point in the
    /// middle, 1 as wide as recorded.
    pub width: Option<f32>,
    /// How far neighbouring notes are brought together in colour, partial by partial, 0..=1.
    pub even_partials: f32,
    /// Remove what lies below this share of the note's own frequency: rumble, hum, a tapping foot.
    pub low_cut: f32,
    /// Shortest and longest loop in seconds. Long ones keep the life of a section; short ones suit
    /// short recordings.
    pub loop_secs: [f32; 2],
    /// Longest cross-fade at the seam of a loop.
    pub fade_secs: f32,
    /// The maps are sections that sit next to each other. Where their `keys` overlap both play, and
    /// one gives way to the other.
    pub sections: bool,
}

impl Default for Held {
    fn default() -> Self {
        Self {
            leave_end_secs: 0.0,
            settle_secs: None,
            rise_secs: 0.0,
            calm: 0.0,
            width: None,
            low_cut: 0.0,
            even_partials: 0.0,
            loop_secs: [0.35, 4.0],
            fade_secs: 0.12,
            sections: false,
        }
    }
}

/// Enough for an attack and a loop.
const LEAST_SECS: f32 = 2.0;
/// Most a slow start is lifted.
const MOST_LIFT_DB: f32 = 14.0;
/// A start may stay this far below the level of the note.
const START_BELOW_DB: f32 = 2.5;
/// Slow swells are measured over this long, which leaves vibrato alone.
const SWELL_SECS: f32 = 0.2;
/// The start of a note is looked at more closely.
const START_SECS: f32 = 0.06;
/// Steps of the swell curve.
const STEP_SECS: f32 = 0.02;

impl Held {
    /// Everything that concerns one recording. `key` is its measured pitch, `attack_db` how far below
    /// its peak it begins.
    pub fn prepare(&self, audio: &mut Audio, key: f32, attack_db: f32) {
        if self.leave_end_secs > 0.0 {
            let secs = (audio.secs() - self.leave_end_secs).max(LEAST_SECS);
            let keep = (secs * audio.rate) as usize;
            audio.sides.iter_mut().for_each(|s| s.truncate(keep));
        }
        if self.low_cut > 0.0 {
            let hz = key_hz(key) * self.low_cut;
            // Twice, for 24 dB per octave.
            let cut = Band {
                kind: Kind::LowCut,
                hz,
                db: 0.0,
                octaves: 2.0,
            };
            tone::apply(audio, &[cut, cut]);
            // Without the rumble, the beginning can be told from what comes before it.
            shape::trim_start(audio, attack_db);
        }
        if let Some(width) = self.width {
            self::width(audio, width);
        }
        if self.settle_secs.is_some() || self.calm > 0.0 {
            settle(audio, self.settle_secs, self.calm.clamp(0.0, 1.0));
        }
        let rise = (self.rise_secs * audio.rate) as usize;
        for side in &mut audio.sides {
            for (i, x) in side.iter_mut().take(rise).enumerate() {
                *x *= 0.5 - 0.5 * (PI * i as f32 / rise as f32).cos();
            }
        }
    }
}

/// Where the note is steady: past the attack, before the player stops. In frames.
pub fn steady(audio: &Audio) -> std::ops::Range<usize> {
    let levels = swells(audio, SWELL_SECS);
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let usual = sorted.get(sorted.len() * 2 / 3).copied().unwrap_or(0.0);
    let step = STEP_SECS * audio.rate;
    let last = levels.iter().rposition(|l| *l > usual - 5.0).unwrap_or(0);
    // The curve looks half a window ahead.
    let end = (last as f32 * step - 0.25 * SWELL_SECS * audio.rate).max(0.0) as usize;
    let end = end.min(audio.len());
    ((0.4 * audio.rate) as usize).min(end / 3)..end
}

/// Level in dB over all sides, smoothed over `secs`, one value per [`STEP_SECS`].
fn swells(audio: &Audio, secs: f32) -> Vec<f32> {
    let step = ((STEP_SECS * audio.rate) as usize).max(1);
    let power: Vec<f32> = (0..audio.len().div_ceil(step))
        .map(|i| {
            let range = i * step..((i + 1) * step).min(audio.len());
            let sum = |s: &Vec<f32>| rh_lab::rms(&s[range.clone()]).powi(2);
            audio.sides.iter().map(sum).sum::<f32>() / audio.sides.len() as f32
        })
        .collect();
    let reach = (0.5 * secs / STEP_SECS).round() as i64;
    (0..power.len() as i64)
        .map(|i| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for j in (i - reach).max(0)..=(i + reach).min(power.len() as i64 - 1) {
                let w = 1.0 + (PI * (j - i) as f32 / (reach + 1) as f32).cos();
                sum += w * power[j as usize];
                weight += w;
            }
            10.0 * (sum / weight).max(1e-12).log10()
        })
        .collect()
}

/// Bring slow starts forward and calm later swells.
fn settle(audio: &mut Audio, within: Option<f32>, calm: f32) {
    let steady = steady(audio);
    let levels = swells(audio, SWELL_SECS);
    let step = STEP_SECS * audio.rate;
    let at = |frame: usize| ((frame as f32 / step) as usize).min(levels.len().saturating_sub(1));
    let mut usual: Vec<f32> = levels[at(steady.start)..=at(steady.end)].to_vec();
    usual.sort_by(f32::total_cmp);
    let Some(usual) = usual.get(usual.len() / 2).copied() else {
        return;
    };
    let last = at(steady.end);
    // After the attack, a share of whatever swells there are. The end keeps its fading.
    let settled = |i: usize| ((i as f32 * STEP_SECS - 0.08) / SWELL_SECS).clamp(0.0, 1.0);
    let mut lift: Vec<f32> = (0..levels.len())
        .map(|i| settled(i) * (calm * (usual - levels[i.min(last)])).clamp(-6.0, 6.0))
        .collect();
    if let Some(secs) = within {
        let first = ((secs / STEP_SECS).round() as usize).min(last);
        let start = swells(audio, START_SECS);
        let below = |i: usize| (usual - START_BELOW_DB - start[i]).min(MOST_LIFT_DB);
        // From then on until the note gets there by itself; the attack keeps its shape.
        let mut most = below(first);
        for (i, lift) in lift.iter_mut().enumerate().take(last + 1) {
            most = most.min(below(i.max(first)));
            if most <= 0.0 {
                break;
            }
            *lift = lift.max(most);
        }
    }
    lift.push(lift.last().copied().unwrap_or(0.0));
    for side in &mut audio.sides {
        for (i, x) in side.iter_mut().enumerate() {
            let place = i as f32 / step;
            let (whole, part) = (place as usize, place.fract());
            let next = lift[(whole + 1).min(lift.len() - 1)];
            *x *= gain(lift[whole.min(lift.len() - 1)] * (1.0 - part) + next * part);
        }
    }
}

/// Put the player in the middle, and the room around him `width` times as wide as it was.
fn width(audio: &mut Audio, width: f32) {
    let [left, right] = &mut audio.sides[..] else {
        return;
    };
    let (a, b) = (rh_lab::rms(left), rh_lab::rms(right));
    let level = (0.5 * (a * a + b * b)).sqrt();
    let (a, b) = (level / a.max(1e-9), level / b.max(1e-9));
    for (l, r) in left.iter_mut().zip(right.iter_mut()) {
        let (x, y) = (*l * a, *r * b);
        let (middle, side) = (0.5 * (x + y), 0.5 * (x - y) * width);
        (*l, *r) = (middle + side, middle - side);
    }
}

/// A recording and the pitch it has.
pub struct Voice<'a> {
    pub audio: &'a Audio,
    pub root: f32,
}

/// How much of a section with the range `own` is heard on `key`, next to sections with other ranges.
/// The squares of all shares add up to one.
pub fn share(key: u8, own: [u8; 2], others: &[[u8; 2]]) -> f32 {
    if !(own[0]..=own[1]).contains(&key) {
        return 0.0;
    }
    let mut share = 1.0;
    for other in others {
        // How far through the overlap `key` is, counted from the end where `own` is alone.
        let through = if other[0] > own[0] && other[0] <= own[1] {
            (key as f32 - other[0] as f32 + 1.0) / (own[1] - other[0] + 2) as f32
        } else if other[1] < own[1] && other[1] >= own[0] {
            (other[1] as f32 - key as f32 + 1.0) / (other[1] - own[0] + 2) as f32
        } else {
            continue;
        };
        share *= (through.clamp(0.0, 1.0) * FRAC_PI_2).cos();
    }
    share
}

/// Several sections on one note, each as loud as its share. Their recordings are read at the speed
/// that makes them agree on `key`.
pub fn together(key: f32, voices: &[(Voice, f32)]) -> Audio {
    let mut result = Audio::default();
    for (voice, share) in voices {
        let rate = voice.audio.rate;
        let speed = ((key - voice.root) / 12.0).exp2();
        let mut own = voice.audio.at_rate(rate / speed);
        own.rate = rate;
        let steady = steady(&own);
        let side = |i: usize| &own.sides[i.min(own.sides.len() - 1)][steady.clone()];
        let loud = rh_lab::loudness(side(0), side(1), rate);
        let level = share * gain(-20.0 - loud);
        for x in own.sides.iter_mut().flatten() {
            *x *= level;
        }
        if result.is_empty() {
            result = own;
            continue;
        }
        let len = result.len().min(own.len());
        for (i, side) in result.sides.iter_mut().enumerate() {
            side.truncate(len);
            let other = &own.sides[i.min(own.sides.len() - 1)];
            side.iter_mut().zip(other).for_each(|(x, y)| *x += y);
        }
    }
    result
}

/// How loud a held note is to the ear, in dB: the note as it stands rather than its loudest moment.
pub fn loudness(zone: &Zone) -> f32 {
    let sides: Vec<Vec<f32>> = zone
        .sides()
        .map(|s| {
            let body = s.iter().skip((0.08 * zone.sample_rate) as usize);
            let body = body.take(zone.sample_rate as usize);
            body.map(|x| *x as f32 / 32_768.0).collect()
        })
        .collect();
    let (Some(left), Some(right)) = (sides.first(), sides.last()) else {
        return zone.loudness;
    };
    rh_lab::loudness(left, right, zone.sample_rate) + crate::db(zone.gain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use std::f32::consts::TAU;

    const RATE: f32 = 44_100.0;

    fn tone(key: f32, secs: f32, level: impl Fn(f32) -> f32) -> Vec<f32> {
        (0..(secs * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                level(t) * (TAU * (key_hz(key) as f64 * t as f64).fract() as f32).sin()
            })
            .collect()
    }

    /// Decibels between the loudest and the softest moment of the steady part.
    fn unrest(audio: &Audio) -> f32 {
        let steady = steady(audio);
        let at = |frame: usize| (frame as f32 / STEP_SECS / audio.rate) as usize;
        let part = &swells(audio, SWELL_SECS)[at(steady.start)..at(steady.end)];
        let most = part.iter().copied().fold(f32::MIN, f32::max);
        most - part.iter().copied().fold(f32::MAX, f32::min)
    }

    #[test]
    fn a_slow_start_is_brought_forward_and_the_end_still_fades() {
        // Swells in over a second, then breathes slowly, then stops.
        let level = |t: f32| {
            let start = 0.1 + 0.9 * (t / 1.0).min(1.0);
            let breath = gain(4.0 * (TAU * 0.4 * t).sin());
            0.3 * start * breath * ((5.0 - t) / 0.3).clamp(0.0, 1.0)
        };
        let mut audio = Audio {
            rate: RATE,
            sides: vec![tone(60.0, 5.0, level)],
        };
        let restless = unrest(&audio);
        let held = Held {
            settle_secs: Some(0.15),
            calm: 0.7,
            ..Held::default()
        };
        held.prepare(&mut audio, 60.0, 42.0);
        let at = |t: f32| {
            let from = (t * RATE) as usize;
            db(rh_lab::rms(&audio.sides[0][from..from + 4_000]))
        };
        let usual = at(2.5);
        assert!(at(0.2) > usual - 4.5, "{} of {usual}", at(0.2));
        assert!(unrest(&audio) < 0.6 * restless, "{restless}");
        assert!(at(4.88) < usual - 9.0, "{}", at(4.88));
        assert!(rh_lab::max_step(&audio.sides[0]) < 0.06, "no clicks");
    }

    #[test]
    fn the_player_stands_in_the_middle() {
        let (l, r) = (tone(60.0, 1.0, |_| 0.4), tone(67.0, 1.0, |_| 0.1));
        let both = Audio {
            rate: RATE,
            sides: vec![l, r],
        };
        for wide in [0.0, 0.5, 1.0] {
            let mut audio = both.clone();
            width(&mut audio, wide);
            let (a, b) = (rh_lab::rms(&audio.sides[0]), rh_lab::rms(&audio.sides[1]));
            assert!((db(a) - db(b)).abs() < 0.1);
            let apart: Vec<f32> = audio.sides[0]
                .iter()
                .zip(&audio.sides[1])
                .map(|(a, b)| a - b)
                .collect();
            assert_eq!(rh_lab::rms(&apart) < 1e-6, wide == 0.0);
        }
    }

    #[test]
    fn sections_give_way_to_each_other() {
        let ranges = [[36, 57], [48, 67], [58, 96]];
        let of = |key: u8| -> Vec<f32> {
            (0..3)
                .map(|i| {
                    let mut others = ranges.to_vec();
                    let own = others.remove(i);
                    share(key, own, &others)
                })
                .collect()
        };
        for key in 36..=96 {
            let power: f32 = of(key).iter().map(|s| s * s).sum();
            assert!((power - 1.0).abs() < 0.01, "{key}: {power}");
        }
        assert_eq!(of(40), [1.0, 0.0, 0.0]);
        assert_eq!(of(80), [0.0, 0.0, 1.0]);
        let middle = of(52);
        assert!(middle[0] > 0.6 && middle[1] > 0.6, "{middle:?}");
    }

    #[test]
    fn two_sections_agree_on_a_note() {
        let record = |key: f32, level: f32| Audio {
            rate: RATE,
            sides: vec![tone(key, 3.0, |_| level); 2],
        };
        let (low, high) = (record(58.3, 0.5), record(62.1, 0.01));
        let voices = [
            (
                Voice {
                    audio: &low,
                    root: 58.3,
                },
                0.8,
            ),
            (
                Voice {
                    audio: &high,
                    root: 62.1,
                },
                0.6,
            ),
        ];
        let both = together(60.0, &voices);
        let heard = crate::pitch::exact(&both.sides[0], RATE, 60.0).unwrap();
        assert!((heard - 60.0).abs() < 0.02, "{heard}");
        // The first ends sooner, read slower or not.
        assert!(both.secs() > 2.5 && both.secs() < 3.0);
    }
}
