//! Making neighbouring notes belong together.
//!
//! Real instruments have a dull hammer here and a tired string there. On the instrument itself that is
//! charm; in an app, where a melody crosses from one recording to the next, it sounds like a mistake. Each
//! recording is compared with what its neighbours of the same layer suggest, and moved part of the way: how
//! bright it is, and how fast it dies away. Loudness is taken care of later, in [`build`](crate::build).

use crate::{
    audio::Audio,
    gain,
    recipe::Sound,
    shape,
    tone::{self, Band, Kind},
};
use rh_dsp::{bank::key_hz, samples::Zone};

/// A recording of a note, as far as this is about it.
pub struct Note<'a> {
    pub layer: usize,
    pub root: f32,
    pub audio: &'a mut Audio,
}

/// Neighbours count for less the further away they are, in keys.
const REACH: f32 = 6.0;
/// Corrections stay within what the recording can take.
const MOST_TILT_DB: f32 = 10.0;
const MOST_PACE: f32 = 2.2;
/// Where the pace of dying away is measured: after the attack, and before it gets lost in the hiss.
const PACE_FROM: f32 = 0.25;
const PACE_TO: f32 = 4.0;
const HISS_DB: f32 = 15.0;

pub fn even(mut notes: Vec<Note>, sound: &Sound) {
    let amount = |x: f32| x.clamp(0.0, 1.0);
    if sound.even_ring > 0.0 {
        let own: Vec<Option<f32>> = notes.iter().map(|n| pace(n.audio).map(f32::ln)).collect();
        for (i, wanted) in wishes(&notes, &own).into_iter().enumerate() {
            if let (Some(own), Some(wanted)) = (own[i], wanted) {
                let change = (amount(sound.even_ring) * (wanted - own))
                    .clamp(-MOST_PACE.ln(), MOST_PACE.ln());
                stretch(notes[i].audio, own.exp() - (own + change).exp());
            }
        }
    }
    if sound.even_tone > 0.0 {
        let own: Vec<Option<f32>> = notes
            .iter()
            .map(|n| Some(brightness(n.audio, n.root)))
            .collect();
        for (i, wanted) in wishes(&notes, &own).into_iter().enumerate() {
            if let (Some(own), Some(wanted)) = (own[i], wanted) {
                let change = amount(sound.even_tone) * (wanted - own);
                let change = change.clamp(-MOST_TILT_DB, MOST_TILT_DB);
                let root = notes[i].root;
                tilt(notes[i].audio, root, change);
            }
        }
    }
}

/// What the neighbours of each note suggest for it. Those that stick out themselves have less of a say,
/// or the one that is wrong would pull the others along.
fn wishes(notes: &[Note], own: &[Option<f32>]) -> Vec<Option<f32>> {
    let mut trust = vec![1.0f32; notes.len()];
    let mut wishes = vec![];
    for _ in 0..3 {
        let wish = |i: usize| {
            let others = notes.iter().zip(own).enumerate().filter_map(|(j, (n, x))| {
                let near = j != i && n.layer == notes[i].layer;
                near.then_some((n.root - notes[i].root, (*x)?, trust[j]))
            });
            suggestion(others)
        };
        wishes = (0..notes.len()).map(wish).collect();
        let off = |i: usize| Some((own[i]? - wishes[i]?).abs());
        let mut usual: Vec<f32> = (0..notes.len()).filter_map(off).collect();
        usual.sort_by(f32::total_cmp);
        let usual = usual.get(usual.len() / 2).map_or(1.0, |x| x.max(1e-3));
        trust = (0..notes.len())
            .map(|i| off(i).map_or(1.0, |off| 1.0 / (1.0 + (off / usual).powi(2))))
            .collect();
    }
    wishes
}

/// The value at 0 of a straight line through the values nearby, given as distance, value and trust.
/// `None` with fewer than two of them.
fn suggestion(others: impl Iterator<Item = (f32, f32, f32)>) -> Option<f32> {
    let (mut w, mut x, mut y, mut xx, mut xy) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
    let (mut count, mut below, mut above) = (0, false, false);
    for (away, value, trust) in others {
        let weight = (-(away / REACH).powi(2)).exp();
        if weight < 0.02 {
            continue;
        }
        let weight = weight * trust;
        count += 1;
        below |= away < 0.0;
        above |= away > 0.0;
        w += weight;
        x += weight * away;
        y += weight * value;
        xx += weight * away * away;
        xy += weight * away * value;
    }
    if count < 2 {
        return None;
    }
    let spread = w * xx - x * x;
    // At the ends of the keyboard a line would only guess; the average is safer.
    if !(below && above) || spread < 1e-3 {
        return Some(y / w);
    }
    let slope = (w * xy - x * y) / spread;
    Some((y - slope * x) / w)
}

/// Decibels per second a note dies away with. `None` when it is too short to tell.
fn pace(audio: &Audio) -> Option<f32> {
    let levels = shape::levels(audio);
    let top = levels.iter().copied().fold(f32::MIN, f32::max);
    let at = |secs: f32| (secs / shape::STEP_SECS) as usize;
    let gone = levels.iter().rposition(|l| *l > top - 40.0)?;
    let range = at(PACE_FROM)..at(PACE_TO).min(gone);
    if range.len() < at(0.3) {
        return None;
    }
    Some(shape::fall(&levels[range])).filter(|fall| *fall > 0.5)
}

/// Let a note die away more slowly by `db_per_sec`, or faster if negative, for as long as its pace was
/// measured. After that strings ring on at a slower pace of their own; lifting them further would make a
/// note that never ends, and bring up the room.
fn stretch(audio: &mut Audio, db_per_sec: f32) {
    let levels = shape::levels(audio);
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    // What is hardly louder than the hiss must not be lifted.
    let hiss = sorted[sorted.len() / 20] + HISS_DB;
    let last = levels.iter().rposition(|l| *l > hiss).unwrap_or(0) as f32 * shape::STEP_SECS;
    let rate = audio.rate;
    for side in &mut audio.sides {
        for (i, x) in side.iter_mut().enumerate() {
            let secs = (i as f32 / rate).min(PACE_TO);
            let secs = if db_per_sec > 0.0 {
                secs.min(last)
            } else {
                secs
            };
            *x *= gain(db_per_sec * secs);
        }
    }
}

/// How bright a recording is, as the app's voice measures it.
fn brightness(audio: &Audio, root: f32) -> f32 {
    let count = audio.len().min(audio.rate as usize);
    let scale = 32_000.0 / shape::peak(audio).max(1e-6);
    let cut = |side: &Vec<f32>| -> Vec<i16> {
        side[..count].iter().map(|x| (x * scale) as i16).collect()
    };
    let mut zone = Zone {
        root,
        sample_rate: audio.rate,
        channels: audio.sides.len() as u8,
        frames: audio.sides.iter().flat_map(cut).collect(),
        ..Zone::default()
    };
    zone.measure();
    zone.brightness
}

/// Lean the spectrum, much as playing harder or softer does.
fn tilt(audio: &mut Audio, root: f32, by: f32) {
    let pivot = (4.0 * key_hz(root)).clamp(700.0, 3500.0);
    let shelf = |hz: f32, db: f32| Band {
        kind: Kind::High,
        hz,
        db,
        octaves: 2.0,
    };
    tone::apply(
        audio,
        &[shelf(0.7 * pivot, by), shelf(3.0 * pivot, 0.5 * by)],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// A note with overtones that dies away.
    fn note(key: f32, fall: f32, bright: f32) -> Audio {
        let rate = 44_100.0;
        let hz = key_hz(key);
        let side = (0..(7.0 * rate) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let wave: f32 = (1..=8)
                    .map(|h| h as f32)
                    .map(|h| h.powf(-bright) * (TAU * hz * h * t).sin())
                    .sum();
                0.3 * wave * gain(-fall * t)
            })
            .collect();
        Audio {
            rate,
            sides: vec![side],
        }
    }

    #[test]
    fn an_outlier_moves_towards_its_neighbours() {
        let mut takes: Vec<(f32, Audio)> = [(50.0, 6.0, 1.8), (54.0, 7.0, 1.8), (58.0, 14.0, 0.8)]
            .into_iter()
            .chain([(62.0, 9.0, 1.8), (66.0, 10.0, 1.8)])
            .map(|(key, fall, bright)| (key, note(key, fall, bright)))
            .collect();
        let measure = |takes: &mut Vec<(f32, Audio)>| {
            let list = |t: &(f32, Audio)| (pace(&t.1).unwrap(), brightness(&t.1, t.0));
            takes.iter().map(list).collect::<Vec<_>>()
        };
        let before = measure(&mut takes);
        let notes = takes.iter_mut().map(|(root, audio)| Note {
            layer: 0,
            root: *root,
            audio,
        });
        let sound = Sound {
            even_ring: 0.8,
            even_tone: 0.8,
            ..Sound::default()
        };
        even(notes.collect(), &sound);
        let after = measure(&mut takes);
        println!("{before:?}\n{after:?}");
        assert!((before[2].0 - 14.0).abs() < 0.5 && (after[2].0 - 8.8).abs() < 1.0);
        let apart = |all: &[(f32, f32)]| (all[2].1 - 0.5 * (all[1].1 + all[3].1)).abs();
        assert!(apart(&after) < 0.5 * apart(&before));
        // Those that were fine hardly change, though the outlier is one of their neighbours.
        assert!((after[0].0 - 6.0).abs() < 1.5 && (after[4].0 - 10.0).abs() < 1.5);
    }

    #[test]
    fn a_note_is_not_kept_ringing_for_ever() {
        // Falls quickly at first and slowly later, as real strings do.
        let mut lifted = note(58.0, 20.0, 1.8);
        let late = note(58.0, 6.0, 1.8);
        for (x, late) in lifted.sides[0].iter_mut().zip(&late.sides[0]) {
            *x += 0.1 * late;
        }
        let before = shape::levels(&lifted);
        stretch(&mut lifted, 5.0);
        let after = shape::levels(&lifted);
        let lift = |secs: f32| {
            let at = (secs / shape::STEP_SECS) as usize;
            after[at] - before[at]
        };
        assert!((lift(2.0) - 10.0).abs() < 0.3, "{}", lift(2.0));
        assert!((lift(6.5) - 20.0).abs() < 0.3, "{}", lift(6.5));
    }

    #[test]
    fn a_lone_note_stays_as_it_is() {
        let mut audio = note(60.0, 9.0, 1.5);
        let before = audio.clone();
        let sound = Sound {
            even_ring: 1.0,
            even_tone: 1.0,
            ..Sound::default()
        };
        let lone = Note {
            layer: 0,
            root: 60.0,
            audio: &mut audio,
        };
        even(vec![lone], &sound);
        assert_eq!(audio, before);
    }
}
