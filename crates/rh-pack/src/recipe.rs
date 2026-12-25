//! Recipes: `recipes/<id>.json`.
//!
//! ```json
//! {
//!   "id": "studio-grand", "name": "Studio grand", "category": "keys",
//!   "blurb": "Close and clear, for ballads and pop.",
//!   "author": "Jane Doe", "licence": "CC BY 4.0", "home": "https://example.org/piano",
//!   "sources": [
//!     { "github": "jane/piano", "commit": "0123abcd", "files": "Samples/*.flac" },
//!     { "base": "https://example.org/files/", "files": [{ "path": "A4.wav", "size": 1234 }] }
//!   ],
//!   "maps": [
//!     { "files": "(?<note>[A-G]#?\\d)v(?<layer>\\d+)\\.flac$", "layers": ["4", "8", "12", "16"] },
//!     { "files": "rel(?<key>\\d+)\\.flac$", "part": "release" }
//!   ],
//!   "sizeMb": 30
//! }
//! ```
//!
//! A map's `files` is a regular expression, tried on each file's path below the cache folder. Its
//! named groups say which note a file is: `note` (as in `C#4`, `Cs4`, `Db4`) or `key` (a MIDI
//! number) or `drum` (a name listed in `drums`), and optionally `layer` and `round`.

use crate::{held::Held, mix::Mix, tone::Band, Result};
use regex_lite::Regex;
use rh_dsp::samples::Part;
use rh_model::Category;
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub category: Category,
    pub blurb: String,
    pub author: String,
    pub licence: String,
    /// Where the recordings are described, for people.
    pub home: String,
    /// What the app shows, when author, licence and address alone do not say it right.
    #[serde(default)]
    pub credit: Option<String>,
    pub sources: Vec<Source>,
    pub maps: Vec<Map>,
    /// Recordings that went wrong: every file whose path contains one of these is left out.
    #[serde(default)]
    pub leave_out: Vec<String>,
    /// Repairs to single recordings.
    #[serde(default)]
    pub fixes: Vec<Fix>,

    #[serde(default)]
    pub sound: Sound,
    /// Seconds to fall 60 dB after letting go.
    #[serde(default)]
    pub release_secs: Option<f32>,
    /// From this key up there are no dampers.
    #[serde(default)]
    pub undamped_from: Option<u8>,
    #[serde(default)]
    pub chokes: Vec<Vec<u8>>,
    /// The range to offer; by default a little beyond the recorded notes.
    #[serde(default)]
    pub keys: Option<[u8; 2]>,
    /// Shorten notes until the pack is no larger than this.
    #[serde(default = "default_size")]
    pub size_mb: f32,
}

fn default_size() -> f32 {
    40.0
}

/// Where files come from.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Source {
    /// Part of a GitHub repository at one commit. Sizes and checksums come from GitHub.
    Github {
        /// `owner/name`
        github: String,
        /// A commit, not a branch: what it names never changes.
        commit: String,
        /// Paths to take, with `*` for anything.
        files: OneOrMany,
    },
    /// Files out of an archive, wherever in it they are.
    Zip { zip: String, files: Vec<File> },
    /// Files listed one by one.
    List {
        /// Address the paths continue.
        base: String,
        files: Vec<File>,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn all(&self) -> &[String] {
        match self {
            Self::One(one) => std::slice::from_ref(one),
            Self::Many(many) => many,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub path: String,
    /// One of the two is needed, so that a truncated or replaced file is noticed.
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
}

/// Which files are which notes.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Map {
    pub files: String,
    #[serde(default)]
    pub part: Part,
    /// What the `layer` group says, softest first. Files with other layers are left out.
    #[serde(default)]
    pub layers: Vec<String>,
    /// Highest velocity of each layer but the last. By default they share the range equally.
    #[serde(default)]
    pub splits: Vec<u8>,
    /// Octaves to add to note names, for sources that count from another C. Middle C is C4 here.
    #[serde(default)]
    pub octave: i32,
    /// Keys to add to note names and numbers, for files that are simply numbered, for instance.
    #[serde(default)]
    pub shift: i32,
    /// What the `drum` group says, and the key it goes on.
    #[serde(default)]
    pub drums: BTreeMap<String, u8>,
    /// Use only notes in this range.
    #[serde(default)]
    pub keys: Option<[u8; 2]>,
    /// Use only every so many keys, to save space.
    #[serde(default = "one")]
    pub every: u8,
    /// Use at most this many rounds.
    #[serde(default)]
    pub rounds: Option<u8>,
    #[serde(default)]
    pub gain_db: f32,
    /// More microphones, the place on the stage, and other special treatment.
    #[serde(default)]
    pub mix: Mix,
}

fn one() -> u8 {
    1
}

/// What to do about some of the files.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fix {
    /// Every file whose path contains this.
    pub files: String,
    #[serde(default)]
    pub tone: Vec<Band>,
    #[serde(default)]
    pub gain_db: f32,
    /// Leave out this much of the file's beginning, for a noise that passes for the note.
    #[serde(default)]
    pub skip_ms: f32,
    /// Repair peaks that were stored as jumps from one end of the scale to the other.
    #[serde(default)]
    pub mend: bool,
}

/// How to treat the recordings.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Sound {
    pub channels: Channels,
    pub looping: Option<Looping>,
    /// Longest note in seconds. Decaying ones ring on in a loop after that.
    pub longest_secs: f32,
    /// Decibels on top of the loudness of the modelled voice, which single notes are matched to: some
    /// instruments add up to less, or more, in a chord.
    pub gain_db: f32,
    /// Decibels between the softest and the hardest recordings. When left out, as recorded but at
    /// least 8 and at most 22.
    pub range_db: Option<f32>,
    /// 0 leaves differences between neighbouring keys alone ..= 1 evens them out.
    pub even: f32,
    /// How many keys away a neighbour can be and still have a say in that. More, for instance 12, makes
    /// a smooth slope of a keyboard recorded in steps.
    pub even_reach: f32,
    /// Sample rate of the pack. Dark instruments do well with 32000.
    pub rate: Option<f32>,
    /// Trust the note names rather than the measured pitch, for sounds without a clear one.
    pub trust_names: bool,
    /// Corrections applied to every recording, one after the other.
    pub tone: Vec<Band>,
    /// Care for instruments that hold their notes.
    pub held: Held,
    /// 0 ..= 1: how far notes that stick out are moved towards what their neighbours suggest, in
    /// brightness and in how fast they die away.
    pub even_tone: f32,
    pub even_ring: f32,
    /// How far below its peak a note is taken to begin, in decibels. Less, for instance 22, leaves out
    /// the sound of the key going down before a softly played note.
    pub attack_db: f32,
    /// Store quiet recordings with no finer steps than their own hiss deserves. Saves a third or more
    /// of the space, which is better spent on longer notes.
    pub save_bits: bool,
    /// 0 ..= 1: how much of the difference in level between left and right is taken out of each note.
    /// Whenever this is given, sides that cancel each other out are turned the same way round, too.
    pub balance: Option<f32>,
    /// How far apart the sides are, 1 as recorded ..= 0 the same on both. Microphones right above the
    /// strings make a piano as wide as the room, and each note comes from a place of its own.
    pub width: Option<f32>,
    /// Loudness from one end of the keyboard to the other follows a straight line that rises by so many
    /// decibels per octave. When left out, it follows the recordings.
    pub lean: Option<f32>,
    /// Remove what sounds below a note once its attack is over: creaks, rumble, ventilation. For strings
    /// that are plucked or struck.
    pub quiet_below: bool,
    /// The notes were faded out by hand while they still rang. They go on in a loop from there.
    pub faded: bool,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            channels: Channels::Stereo,
            looping: None,
            longest_secs: 20.0,
            gain_db: 0.0,
            range_db: None,
            even: 0.85,
            even_reach: 5.0,
            rate: None,
            trust_names: false,
            tone: vec![],
            held: Held::default(),
            even_tone: 0.0,
            even_ring: 0.0,
            attack_db: 42.0,
            save_bits: false,
            balance: None,
            width: None,
            lean: None,
            quiet_below: false,
            faded: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Channels {
    /// As recorded.
    Stereo,
    /// Both sides added up.
    Mono,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Looping {
    /// Notes end where the recording does.
    None,
    /// Held notes go on for ever: bows, winds, voices, organs.
    Hold,
    /// The end of a decaying note goes on in a loop that keeps fading.
    Tail,
}

impl Recipe {
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let recipe: Self =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if path
            .file_stem()
            .is_some_and(|stem| stem != recipe.id.as_str())
        {
            return Err(format!(
                "{}: the id has to match the file name",
                path.display()
            ));
        }
        Ok(recipe)
    }

    pub fn looping(&self) -> Looping {
        self.sound.looping.unwrap_or(match self.category {
            Category::Pads | Category::Leads | Category::Organ => Looping::Hold,
            Category::Keys | Category::Guitar | Category::Bass => Looping::Tail,
            Category::Drums => Looping::None,
        })
    }

    pub fn credit(&self) -> String {
        self.credit.clone().unwrap_or_else(|| {
            format!(
                "Recorded by {} ({}), {}",
                self.author, self.licence, self.home
            )
        })
    }
}

/// What a file name says.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    /// Which of the recipe's maps it was named by.
    pub map: usize,
    pub file: String,
    pub part: Part,
    /// `None` when the file is good for all keys, as mechanical noises are.
    pub key: Option<u8>,
    pub layer: usize,
    pub layers: usize,
    pub vels: [u8; 2],
    pub round: u8,
    pub gain_db: f32,
    pub mix: Mix,
}

impl Map {
    /// Sort out which of `files` this map is about.
    pub fn name(&self, files: &[String]) -> Result<Vec<Named>> {
        let pattern = Regex::new(&self.files).map_err(|e| format!("{}: {e}", self.files))?;
        let mut found = vec![];
        for file in files {
            let Some(groups) = pattern.captures(file) else {
                continue;
            };
            let group = |name: &str| groups.name(name).map(|m| m.as_str());
            let key = match (group("note"), group("key"), group("drum")) {
                (Some(note), ..) => {
                    let key = parse_note(note).ok_or(format!("{file}: {note} is not a note"))?;
                    Some(key + 12 * self.octave)
                }
                (_, Some(key), _) => Some(
                    key.parse()
                        .map_err(|_| format!("{file}: {key} is not a key"))?,
                ),
                (.., Some(drum)) => match self.drums.get(drum) {
                    Some(key) => Some(*key as i32),
                    None => continue,
                },
                _ => None,
            };
            let key = match key {
                Some(key) => match u8::try_from(key + self.shift).ok().filter(|k| *k < 128) {
                    Some(key) => Some(key),
                    None => return Err(format!("{file}: key {key} does not exist")),
                },
                None => None,
            };
            let layer = match group("layer") {
                Some(name) if !self.layers.is_empty() => {
                    match self.layers.iter().position(|l| l == name) {
                        Some(layer) => layer,
                        None => continue,
                    }
                }
                Some(name) => {
                    return Err(format!(
                        "{file}: list {name} and the other layers in the recipe"
                    ))
                }
                None => 0,
            };
            found.push(Named {
                map: 0,
                file: file.clone(),
                part: self.part,
                key,
                layer,
                layers: self.layers.len().max(1),
                vels: self.vels(layer)?,
                round: group("round").map_or(0, round_number),
                gain_db: self.gain_db,
                mix: self.mix.clone(),
            });
        }
        Ok(self.thin_out(found))
    }

    /// Velocities of a layer.
    fn vels(&self, layer: usize) -> Result<[u8; 2]> {
        let count = self.layers.len().max(1);
        if !self.splits.is_empty() && self.splits.len() + 1 != count {
            return Err(format!("{count} layers need {} splits", count - 1));
        }
        let end = |layer: usize| match self.splits.get(layer) {
            Some(split) => *split as usize,
            None => 128 * (layer + 1) / count - 1,
        };
        let start = if layer == 0 { 0 } else { end(layer - 1) + 1 };
        Ok([start as u8, end(layer) as u8])
    }

    fn thin_out(&self, mut found: Vec<Named>) -> Vec<Named> {
        if let Some([low, high]) = self.keys {
            found.retain(|n| n.key.is_none_or(|k| (low..=high).contains(&k)));
        }
        if self.every > 1 {
            let mut keys: Vec<u8> = found.iter().filter_map(|n| n.key).collect();
            keys.sort_unstable();
            keys.dedup();
            let mut kept: Vec<u8> = vec![];
            for key in keys {
                if kept.last().is_none_or(|last| key >= last + self.every) {
                    kept.push(key);
                }
            }
            found.retain(|n| n.key.is_none_or(|k| kept.contains(&k)));
        }
        if let Some(most) = self.rounds {
            // Rounds are counted from 0 or 1, or named; keep the first so many of each note.
            let mut rounds: BTreeMap<(Option<u8>, usize), Vec<u8>> = BTreeMap::new();
            for n in &found {
                rounds.entry((n.key, n.layer)).or_default().push(n.round);
            }
            rounds.values_mut().for_each(|r| r.sort_unstable());
            found.retain(|n| {
                let place = rounds[&(n.key, n.layer)].iter().position(|r| *r == n.round);
                place.is_some_and(|p| p < most as usize)
            });
        }
        found
    }
}

/// `C4` is 60. Sharps may be written `#`, `s` or `sharp`, flats `b` or `flat`.
pub fn parse_note(name: &str) -> Option<i32> {
    let mut chars = name.chars();
    let step = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str().trim_start_matches(['_', ' ']);
    let digits = rest.find(|c: char| c.is_ascii_digit() || c == '-')?;
    let shift = match rest[..digits].to_ascii_lowercase().as_str() {
        "" => 0,
        "#" | "s" | "sharp" | "\u{266f}" => 1,
        "b" | "flat" | "\u{266d}" => -1,
        _ => return None,
    };
    let octave: i32 = rest[digits..].parse().ok()?;
    Some(12 * (octave + 1) + step + shift)
}

/// `1`, `02` or a letter.
fn round_number(name: &str) -> u8 {
    name.parse()
        .unwrap_or_else(|_| name.bytes().next().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(json: &str) -> Map {
        serde_json::from_str(json).unwrap()
    }
    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn reads_note_names_the_way_people_write_them() {
        for (name, key) in [
            ("C4", 60),
            ("A0", 21),
            ("a#3", 58),
            ("As3", 58),
            ("Bb3", 58),
            ("Csharp5", 73),
            ("c-1", 0),
            ("G_2", 43),
        ] {
            assert_eq!(parse_note(name), Some(key), "{name}");
        }
        for name in ["H2", "C", "", "Cx4", "4"] {
            assert_eq!(parse_note(name), None, "{name}");
        }
    }

    #[test]
    fn layers_share_the_velocities() {
        let m = map(
            r#"{ "files": "(?<note>[A-G]#?\\d)_(?<layer>pp|mf|ff)_(?<round>\\d)", "layers": ["pp", "mf", "ff"] }"#,
        );
        let named = m
            .name(&files(&["x/A3_pp_1.wav", "x/A3_ff_2.wav", "x/readme.txt"]))
            .unwrap();
        assert_eq!(named.len(), 2);
        assert_eq!(
            (named[0].key, named[0].layer, named[0].vels, named[0].round),
            (Some(57), 0, [0, 41], 1)
        );
        assert_eq!(
            (named[1].layer, named[1].vels, named[1].round),
            (2, [85, 127], 2)
        );
        let m = map(
            r#"{ "files": "(?<key>\\d+)-(?<layer>\\w)", "layers": ["a", "b"], "splits": [80] }"#,
        );
        let named = m.name(&files(&["60-a", "60-b", "60-c"])).unwrap();
        assert_eq!(
            named.iter().map(|n| n.vels).collect::<Vec<_>>(),
            [[0, 80], [81, 127]]
        );
    }

    #[test]
    fn thinning_out_keeps_an_even_spread() {
        let all: Vec<String> = (40..60)
            .flat_map(|k| (1..=4).map(move |r| format!("{k}_{r}")))
            .collect();
        let m = map(
            r#"{ "files": "^(?<key>\\d+)_(?<round>\\d)", "every": 3, "rounds": 2, "keys": [43, 99] }"#,
        );
        let named = m.name(&all).unwrap();
        let keys: Vec<u8> = named
            .iter()
            .filter(|n| n.round == 1)
            .filter_map(|n| n.key)
            .collect();
        assert_eq!(keys, [43, 46, 49, 52, 55, 58]);
        assert_eq!(named.len(), 12);
    }

    #[test]
    fn mistakes_are_pointed_out() {
        let m = map(r#"{ "files": "(?<note>\\w+)\\.wav" }"#);
        assert!(m.name(&files(&["zz.wav"])).unwrap_err().contains("zz"));
        let m = map(r#"{ "files": "(?<layer>\\w)\\.wav" }"#);
        assert!(m.name(&files(&["a.wav"])).unwrap_err().contains("layers"));
        let m = map(r#"{ "files": "(?<note>C\\d)", "octave": 9 }"#);
        assert!(m
            .name(&files(&["C4"]))
            .unwrap_err()
            .contains("does not exist"));
        assert!(serde_json::from_str::<Map>(r#"{ "files": "x", "laiers": [] }"#).is_err());
    }
}
