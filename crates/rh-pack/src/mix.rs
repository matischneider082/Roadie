//! One hit heard by several microphones, and where on the stage it stands.
//!
//! Drums are recorded with a microphone at each drum and a pair above the whole kit. Mixing them here,
//! once, means that a hit is one recording for the app to play. Sound needs time to travel: a close
//! microphone hears a drum a little earlier than one further away, and unless that is made up for, the
//! two cancel some of each other out.
//!
//! The same place in a recipe says what else is special about a map's recordings: a part cut out of
//! something longer, a different pitch, how loud it is among the others.

use crate::{
    audio::Audio,
    gain,
    tone::{self, Band},
    Result,
};
use rh_dsp::samples::Zone;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    f32::consts::{PI, SQRT_2},
    path::Path,
};

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Mix {
    /// Other microphones that heard the same hits.
    pub mics: Vec<Mic>,
    /// Where the map's own files stand: -1 left ..= 1 right, as the player sees it.
    pub pan: f32,
    /// Exchange left and right of the map's own files, for a kit recorded from the front.
    pub mirror: bool,
    /// Equaliser for the result.
    pub tone: Vec<Band>,
    /// Round off peaks that stand further than this above the loudest 50 ms, as tape does. A stick close
    /// to a microphone clicks so hard that it takes all the room and still does not sound loud.
    pub crest_db: Option<f32>,
    /// Use only this part: where it starts and how long it is, in seconds.
    pub cut: Option<[f32; 2]>,
    /// Seconds to swell in and to fade out, for a part cut out of something longer.
    pub rise_secs: f32,
    pub fall_secs: f32,
    /// How far below its peak a hit begins, instead of what the recipe says for all: less leaves out the
    /// foot moving before a pedal closes.
    pub attack_db: Option<f32>,
    /// Semitones higher than recorded.
    pub semitones: f32,
    /// Fade out after this time at the latest.
    pub longest_secs: Option<f32>,
    /// How loud a drum is at velocities 20 and 120, in LUFS. Its layers are brought to the curve through
    /// the two, so that it answers evenly and has its place in the kit. As recorded when left out.
    pub loudness: Option<[f32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Mic {
    /// Its files are called the same but for this: what to replace, and with what.
    pub swap: [String; 2],
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default)]
    pub pan: f32,
    /// Milliseconds to wait, so that it lines up with the map's own files. May be negative.
    #[serde(default)]
    pub later_ms: f32,
    /// Turn the wave upside down, for a microphone on the other side of the skin.
    #[serde(default)]
    pub inverted: bool,
    #[serde(default)]
    pub tone: Vec<Band>,
}

impl Mix {
    /// Read `file` below `folder` with all that belongs to it.
    pub fn read(&self, folder: &Path, file: &str) -> Result<Audio> {
        let mut audio = Audio::read(&folder.join(file))?;
        if self.mirror {
            audio.sides.reverse();
        }
        let spread = self.pan != 0.0 || self.mics.iter().any(|m| m.pan != 0.0);
        if spread {
            place(&mut audio, self.pan);
        }
        for mic in &self.mics {
            let other = file.replace(&mic.swap[0], &mic.swap[1]);
            if other == file {
                return Err(format!("{file}: there is no {} in its name", mic.swap[0]));
            }
            mic.add(&folder.join(other), &mut audio, spread)?;
        }
        tone::apply(&mut audio, &self.tone);
        if let Some(crest) = self.crest_db {
            round_off(&mut audio, crest);
        }
        if let Some([from, secs]) = self.cut {
            self.part(&mut audio, from, secs)
                .map_err(|e| format!("{file}: {e}"))?;
        }
        Ok(audio)
    }

    fn part(&self, audio: &mut Audio, from: f32, secs: f32) -> Result<()> {
        let frames = |secs: f32| (secs.max(0.0) * audio.rate) as usize;
        let (start, count) = (frames(from), frames(secs));
        if start + count > audio.len() || count == 0 {
            return Err(format!("it is only {:.1} s long", audio.secs()));
        }
        let edge = |i: usize, over: usize| {
            0.5 - 0.5 * (PI * (i as f32 / over.max(1) as f32).min(1.0)).cos()
        };
        let (rise, fall) = (frames(self.rise_secs), frames(self.fall_secs));
        for side in &mut audio.sides {
            side.drain(..start);
            side.truncate(count);
            for (i, x) in side.iter_mut().enumerate() {
                let swell = if rise > 0 { edge(i, rise) } else { 1.0 };
                // Quick at first and slow to let go, as things that ring do.
                let fade = if fall > 0 {
                    edge(count - i, fall).powi(2)
                } else {
                    1.0
                };
                *x *= swell * fade;
            }
        }
        Ok(())
    }
}

impl Mic {
    fn add(&self, path: &Path, to: &mut Audio, spread: bool) -> Result<()> {
        let mut own = Audio::read(path)?;
        if own.rate != to.rate {
            return Err(format!(
                "{}: its sample rate differs from the other microphone's",
                path.display()
            ));
        }
        tone::apply(&mut own, &self.tone);
        if spread {
            place(&mut own, self.pan);
        }
        while to.sides.len() < own.sides.len() {
            to.sides.push(to.sides[0].clone());
        }
        let level = gain(self.gain_db) * if self.inverted { -1.0 } else { 1.0 };
        let later = (self.later_ms * to.rate / 1000.0).round() as i64;
        for (i, side) in to.sides.iter_mut().enumerate() {
            let from = &own.sides[i.min(own.sides.len() - 1)];
            for (at, x) in side.iter_mut().enumerate() {
                let there = usize::try_from(at as i64 - later).ok();
                *x += level * there.and_then(|t| from.get(t)).copied().unwrap_or(0.0);
            }
        }
        Ok(())
    }
}

/// Stand somewhere between left and right, equally loud everywhere.
fn place(audio: &mut Audio, pan: f32) {
    if audio.sides.len() == 1 {
        audio.sides.push(audio.sides[0].clone());
    }
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
    for (side, share) in audio.sides.iter_mut().zip([angle.cos(), angle.sin()]) {
        side.iter_mut().for_each(|x| *x *= SQRT_2 * share);
    }
}

/// Bend everything that would go more than `crest` dB over the loudest 50 ms back under that line,
/// beginning softly 6 dB below it.
fn round_off(audio: &mut Audio, crest: f32) {
    let window = ((0.05 * audio.rate) as usize).max(1);
    let loudest = |side: &Vec<f32>| side.chunks(window).map(rh_lab::rms).fold(0.0, f32::max);
    let body = audio.sides.iter().map(loudest).fold(0.0, f32::max);
    let most = (body * gain(crest)).max(1e-9);
    let knee = 0.5 * most;
    for x in audio.sides.iter_mut().flatten() {
        let over = x.abs() - knee;
        if over > 0.0 {
            *x = x.signum() * (knee + (most - knee) * (over / (most - knee)).tanh());
        }
    }
}

/// Loudness of a hit's first 0.4 seconds, as the ear judges it. Unlike [`Zone::measure`] this counts how
/// long it rings and how deep it is, and that is what a drum adds to a groove.
fn loudness(zone: &Zone) -> f32 {
    let count = (0.4 * zone.sample_rate) as usize;
    let mut sides = zone.sides().map(|side| {
        let start = side.iter().take(count);
        let mut side: Vec<f32> = start.map(|x| *x as f32 / 32_768.0 * zone.gain).collect();
        side.resize(count, 0.0);
        side
    });
    let left = sides.next().unwrap_or_default();
    match sides.next() {
        Some(right) => rh_lab::loudness(&left, &right, zone.sample_rate),
        None => rh_lab::loudness(&left, &left, zone.sample_rate),
    }
}

/// The voice tilts a recording towards the brightness of the next layer. Cymbals have so much above the
/// place where the filter turns that they need only part of it, and count louder than it expects.
const TILT_SHARE: f32 = 0.5;
const TILT_LIFT_DB: f32 = 3.0;
/// How much of the difference between rounds stays: alive, but a harder stroke is not a softer one.
const ROUND_SHARE: f32 = 0.5;
/// The velocities `loudness` in a recipe is about.
const SOFT_AND_HARD: [f32; 2] = [20.0, 120.0];

/// Recordings of one drum at one strength, and what its map asks for.
struct Layer {
    wanted: [f32; 2],
    rounds: Vec<usize>,
}

/// Bring drums to the loudness their maps ask for, every layer to that of its velocities. Rounds keep
/// some of what sets them apart.
pub fn balance<'a>(zones: &mut [Zone], mixes: impl Iterator<Item = &'a Mix>) {
    let mut layers: BTreeMap<(u8, [u8; 2]), Layer> = BTreeMap::new();
    let mut bright: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
    for (i, mix) in mixes.enumerate().take(zones.len()) {
        if let Some(wanted) = mix.loudness {
            // The voice moves between layers by this number; it should be the one that is evened out.
            zones[i].loudness = loudness(&zones[i]);
            let layer = layers.entry((zones[i].keys[0], zones[i].vels));
            layer
                .or_insert(Layer {
                    wanted,
                    rounds: vec![],
                })
                .rounds
                .push(i);
            bright.entry(zones[i].keys[0]).or_default().push(i);
        }
    }
    for drum in bright.values() {
        let mean = drum.iter().map(|i| zones[*i].brightness).sum::<f32>() / drum.len() as f32;
        for i in drum {
            let own = zones[*i].brightness;
            zones[*i].brightness = mean + TILT_LIFT_DB + TILT_SHARE * (own - mean);
        }
    }
    for ((_, vels), layer) in layers {
        let (rounds, [soft, hard]) = (layer.rounds, layer.wanted);
        let centre = (vels[0] as f32 + vels[1] as f32).max(2.0) / 2.0;
        // The ear and the hand both count in proportions, not in steps.
        let place = (centre / SOFT_AND_HARD[0]).ln() / (SOFT_AND_HARD[1] / SOFT_AND_HARD[0]).ln();
        let mean = rounds.iter().map(|i| zones[*i].loudness).sum::<f32>() / rounds.len() as f32;
        let wanted = soft + (hard - soft) * place;
        for i in rounds {
            let change = wanted - mean + (ROUND_SHARE - 1.0) * (zones[i].loudness - mean);
            zones[i].gain *= gain(change);
            zones[i].loudness += change;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::write_wav;

    fn click(at: usize, level: f32, sides: usize) -> Audio {
        let mut side = vec![0.0; 1_000];
        side[at] = level;
        Audio {
            rate: 48_000.0,
            sides: vec![side; sides],
        }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let folder =
            std::env::temp_dir().join(format!("rh-pack-mix-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn microphones_line_up() {
        let folder = folder("mics");
        write_wav(&folder.join("over_1.wav"), &click(148, 0.25, 2)).unwrap();
        write_wav(&folder.join("close_1.wav"), &click(100, -0.5, 1)).unwrap();
        let mic = Mic {
            swap: ["over_".into(), "close_".into()],
            gain_db: -6.0206,
            pan: 0.0,
            later_ms: 1.0,
            inverted: true,
            tone: vec![],
        };
        let mix = Mix {
            mics: vec![mic],
            ..Mix::default()
        };
        let audio = mix.read(&folder, "over_1.wav").unwrap();
        assert_eq!(audio.sides.len(), 2);
        for side in &audio.sides {
            assert!((side[148] - 0.5).abs() < 1e-4 && side[100] == 0.0);
        }
        assert!(mix.read(&folder, "close_1.wav").is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn drums_stand_where_they_are_told() {
        let folder = folder("pan");
        write_wav(&folder.join("a.wav"), &click(10, 0.5, 1)).unwrap();
        let level = |pan: f32| {
            let mix = Mix {
                pan,
                ..Mix::default()
            };
            let audio = mix.read(&folder, "a.wav").unwrap();
            audio.sides.iter().map(|s| s[10]).collect::<Vec<_>>()
        };
        assert_eq!(level(0.0).len(), 1, "the middle needs one side only");
        let left = level(-0.5);
        assert!(left[0] > 2.0 * left[1] && left[1] > 0.1);
        let power = left.iter().map(|x| x * x).sum::<f32>();
        assert!((power - 0.5).abs() < 1e-3, "{power}");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_part_swells_and_fades() {
        let mix = Mix {
            rise_secs: 0.005,
            fall_secs: 0.01,
            ..Mix::default()
        };
        let mut audio = Audio {
            rate: 48_000.0,
            sides: vec![vec![1.0; 4_800]],
        };
        mix.part(&mut audio, 0.02, 0.05).unwrap();
        let side = &audio.sides[0];
        assert_eq!(side.len(), 2_400);
        assert!(side[0] < 1e-6 && side[1_000] == 1.0 && side[2_399] < 1e-3);
        assert!(rh_lab::max_step(side) < 0.01);
        assert!(mix.part(&mut audio, 0.02, 0.05).is_err());
    }

    #[test]
    fn only_the_sharpest_peaks_are_rounded_off() {
        let mut audio = Audio {
            rate: 48_000.0,
            sides: vec![(0..24_000).map(|i| 0.1 * (i as f32 * 0.2).sin()).collect()],
        };
        audio.sides[0][30] = 0.9;
        let before = audio.sides[0][5_000..].to_vec();
        round_off(&mut audio, 12.0);
        let most = rh_lab::peak(&audio.sides[0]);
        assert!(most > 0.25 && most < 0.33, "{most}");
        assert_eq!(audio.sides[0][5_000..], before);
    }

    #[test]
    fn layers_come_to_the_wanted_loudness() {
        let zone = |vels: [u8; 2], gain: f32| Zone {
            keys: [42, 42],
            vels,
            gain,
            frames: (0..48_000)
                .map(|i| ((i as f32 * 0.13).sin() * 20_000.0) as i16)
                .collect(),
            ..Zone::default()
        };
        let mut zones = vec![
            zone([0, 39], 0.01),
            zone([40, 119], 0.011),
            zone([120, 120], 0.8),
            zone([120, 120], 0.9),
        ];
        let mix = Mix {
            loudness: Some([-50.0, -26.0]),
            ..Mix::default()
        };
        balance(&mut zones, std::iter::repeat_n(&mix, 4));
        let loud: Vec<f32> = zones.iter().map(loudness).collect();
        assert!((loud[0] + 50.0).abs() < 0.5, "{loud:?}");
        assert!(loud[1] > -34.0 && loud[1] < -31.0, "{loud:?}");
        let (a, b) = (loud[2], loud[3]);
        assert!(
            (a + b + 52.0).abs() < 0.1 && b > a + 0.4 && b < a + 0.7,
            "{loud:?}"
        );
        assert!((zones[1].loudness - loud[1]).abs() < 0.01);
    }
}
