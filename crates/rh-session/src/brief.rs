//! What somebody wants to hear, and finding it out from their own words.
//!
//! There is no language model in here. Words are looked up in lists, on this computer, in no time. So it is just
//! as important to say what was understood ([`Understood::heard`]) and what Roadie cannot do
//! ([`Understood::missing`]), instead of quietly making something else.

use crate::compose::{style, STYLES};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest name taken from a description.
const NAME_CHARS: usize = 48;
/// Nobody describes a song in more than this. The rest is not read.
const MAX_WORDS: usize = 400;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Drums,
    Bass,
    Chords,
    Pad,
    Lead,
}

pub const ALL_PARTS: [Part; 5] = [Part::Drums, Part::Bass, Part::Chords, Part::Pad, Part::Lead];

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Length {
    /// Eight bars that go round.
    Loop,
    /// Intro, verse, chorus, ending.
    #[default]
    Short,
    /// With a break and three choruses.
    Full,
}

/// Everything [`compose`](crate::compose) needs. The same brief always makes the same song.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Brief {
    pub name: String,
    /// The `id` in `data/styles.json`.
    pub style: String,
    /// Semitones above C.
    pub root: u8,
    pub minor: bool,
    /// Beats per minute; 0 takes what is usual for the style.
    pub tempo: f32,
    pub length: Length,
    pub parts: Vec<Part>,
    /// Sounds that were asked for by name, by id. The style chooses the others.
    pub sounds: BTreeMap<Part, String>,
    /// Another number makes another song from the same wishes.
    pub seed: u32,
}

impl Default for Brief {
    fn default() -> Self {
        Self {
            name: String::new(),
            style: "pop".into(),
            root: 0,
            minor: false,
            tempo: 0.0,
            length: Length::default(),
            parts: ALL_PARTS.to_vec(),
            sounds: BTreeMap::new(),
            seed: 1,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Understood {
    pub brief: Brief,
    /// What was found in the words, to show to whoever wrote them. Empty if it was all a guess.
    pub heard: Vec<String>,
    /// What was asked for and does not exist, in whole sentences.
    pub missing: Vec<String>,
}

/// Instruments people name, what they do in a song, and the sound that comes closest. Longer names first, so that
/// an electric piano is not taken for a piano.
const INSTRUMENTS: &[(&str, Part, &str, &str)] = &[
    (
        "electric piano",
        Part::Chords,
        "suitcase-soul",
        "Electric piano",
    ),
    ("rhodes", Part::Chords, "suitcase-soul", "Electric piano"),
    (
        "acoustic guitar",
        Part::Chords,
        "riverbank-steel",
        "Acoustic guitar",
    ),
    (
        "nylon guitar",
        Part::Chords,
        "terracotta-nylon",
        "Nylon guitar",
    ),
    (
        "electric guitar",
        Part::Chords,
        "soft-electric",
        "Electric guitar",
    ),
    (
        "distorted guitar",
        Part::Chords,
        "arena-crunch",
        "Distorted guitar",
    ),
    ("guitar solo", Part::Lead, "rust-and-honey", "Guitar solo"),
    ("upright bass", Part::Bass, "old-oak-bass", "Upright bass"),
    ("double bass", Part::Bass, "old-oak-bass", "Double bass"),
    ("synth bass", Part::Bass, "night-drive-bass", "Synth bass"),
    ("synth lead", Part::Lead, "mellow-lead", "Synth lead"),
    ("steel guitar", Part::Lead, "lonely-steel", "Steel guitar"),
    ("piano", Part::Chords, "candlelight-grand", "Piano"),
    ("guitar", Part::Chords, "riverbank-steel", "Guitar"),
    ("organ", Part::Chords, "slow-burn-organ", "Organ"),
    ("strings", Part::Pad, "silver-screen-strings", "Strings"),
    ("violins", Part::Pad, "concert-strings", "Violins"),
    ("synth", Part::Pad, "warm-analog-pad", "Synth"),
    ("trumpet", Part::Lead, "streetlight-trumpet", "Trumpet"),
    ("sax", Part::Lead, "corner-booth-sax", "Saxophone"),
    ("saxophone", Part::Lead, "corner-booth-sax", "Saxophone"),
    ("flute", Part::Lead, "morning-mist-flute", "Flute"),
    ("cello", Part::Lead, "amber-cello", "Cello"),
    ("harmonica", Part::Lead, "reed-harp", "Harmonica"),
    ("vibraphone", Part::Lead, "after-hours-vibes", "Vibraphone"),
];

const PARTS: &[(&str, Part, &str)] = &[
    ("drums", Part::Drums, "No drums"),
    ("drum", Part::Drums, "No drums"),
    ("beat", Part::Drums, "No drums"),
    ("percussion", Part::Drums, "No drums"),
    ("bass", Part::Bass, "No bass"),
    ("chords", Part::Chords, "No chords"),
    ("pad", Part::Pad, "No pad"),
    ("pads", Part::Pad, "No pad"),
    ("lead", Part::Lead, "No lead"),
    ("melody", Part::Lead, "No lead"),
];

const SINGING: &[&str] = &[
    "vocals", "vocal", "vocalist", "lyrics", "lyric", "singer", "singing", "sung", "sings", "sing",
    "voice", "rapper", "rapping", "rap", "acapella", "choir",
];
const DARK: &[&str] = &[
    "sad",
    "dark",
    "minor",
    "melancholy",
    "melancholic",
    "moody",
    "lonely",
    "gloomy",
    "tense",
    "angry",
];
const LIGHT: &[&str] = &[
    "happy",
    "bright",
    "major",
    "cheerful",
    "joyful",
    "sunny",
    "uplifting",
    "hopeful",
];
const SLOW: &[&str] = &["slow", "slower", "ballad", "laid back", "relaxed"];
const FAST: &[&str] = &["fast", "faster", "uptempo", "quick", "energetic"];

const MINOR_NAMES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B",
];
const MAJOR_NAMES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

pub fn key_name(root: u8, minor: bool) -> String {
    let (names, mode) = if minor {
        (MINOR_NAMES, "minor")
    } else {
        (MAJOR_NAMES, "major")
    };
    format!("{} {mode}", names[usize::from(root % 12)])
}

/// Read a description. Never fails: with no word it knows it is a guess, and `heard` is empty.
pub fn understand(text: &str) -> Understood {
    let words = words(text);
    let line = format!(" {} ", words.join(" "));
    let says = |word: &str| line.contains(&format!(" {word} "));
    let says_any = |list: &[&str]| list.iter().any(|w| says(w));
    let (mut brief, mut heard) = (Brief::default(), vec![]);

    let best = STYLES
        .iter()
        .map(|s| {
            let count = |list: &[String]| list.iter().filter(|w| says(&words_of(w))).count();
            // Somebody who names a style means it, whatever mood comes with it.
            (count(&s.words) * 4 + count(&s.moods), s)
        })
        .rev()
        .max_by_key(|(score, _)| *score)
        .filter(|(score, _)| *score > 0);
    if let Some((_, style)) = best {
        brief.style.clone_from(&style.id);
        heard.push(style.name.clone());
    }
    let style = style(&brief.style);

    let [low, high] = style.tempo;
    let named = tempo(&words);
    (brief.tempo, _) = match named {
        Some(bpm) => (bpm, heard.push(format!("{bpm} bpm"))),
        None if says_any(SLOW) => (low, heard.push("Slow".into())),
        None if says_any(FAST) => (high, heard.push("Fast".into())),
        None => (((low + high) / 2.0).round(), ()),
    };

    let key = key(&words);
    brief.minor = match key {
        Some((_, Some(minor))) => minor,
        _ if says_any(DARK) => true,
        _ if says_any(LIGHT) => false,
        _ => style.minor,
    };
    if let Some((root, _)) = key {
        brief.root = root;
        heard.push(key_name(root, brief.minor));
    }

    let without = left_out(&words);
    let mut rest = line.clone();
    for &(name, part, sound, label) in INSTRUMENTS {
        let name = format!(" {name} ");
        if !rest.contains(&name)
            || rest.contains(&format!(" no{name}"))
            || rest.contains(&format!(" without{name}"))
        {
            continue;
        }
        let alone = ["solo", "only", "just"]
            .iter()
            .any(|w| rest.contains(&format!(" {w}{name}")));
        // Gone, so that a shorter name does not find it again.
        rest = rest.replace(&name, " , ");
        if brief.sounds.contains_key(&part) {
            continue;
        }
        brief.sounds.insert(part, sound.into());
        heard.push(label.into());
        if alone {
            brief.parts = vec![part, Part::Lead];
            brief.parts.dedup();
            brief
                .sounds
                .entry(Part::Lead)
                .or_insert_with(|| sound.into());
        }
    }
    for (part, label) in without {
        if brief.parts.contains(&part) {
            brief.parts.retain(|p| *p != part);
            heard.push(label.into());
        }
    }
    brief
        .parts
        .retain(|p| !style.quiet.contains(p) || says_any(&["drums", "beat"]));

    if says("loop") {
        brief.length = Length::Loop;
        heard.push("A loop".into());
    } else if says("long") || says("full") {
        brief.length = Length::Full;
        heard.push("Full length".into());
    }

    let missing = says_any(SINGING).then(|| {
        "Roadie cannot sing or write lyrics yet. An instrument plays the tune.".to_string()
    });
    brief.name = name(text, &brief);
    Understood {
        brief,
        heard,
        missing: missing.into_iter().collect(),
    }
}

/// Small letters and digits, and the sharp sign, which belongs to a key.
fn words(text: &str) -> Vec<String> {
    let clean = text
        .to_lowercase()
        .replace(|c: char| !c.is_alphanumeric() && c != '#', " ");
    clean
        .split_whitespace()
        .take(MAX_WORDS)
        .map(Into::into)
        .collect()
}

fn words_of(phrase: &str) -> String {
    words(phrase).join(" ")
}

/// "78 bpm" or "78bpm". A number alone could be a year.
fn tempo(words: &[String]) -> Option<f32> {
    let found = words
        .iter()
        .enumerate()
        .find_map(|(i, word)| match word.strip_suffix("bpm") {
            Some("") => words.get(i.checked_sub(1)?)?.parse::<f32>().ok(),
            Some(number) => number.parse().ok(),
            None => None,
        });
    found
        .filter(|bpm| bpm.is_finite())
        .map(|bpm| bpm.clamp(40.0, 240.0))
}

/// A key and, if it was said, whether it is minor. "In a cafe" is not in A, so A needs its mode.
fn key(words: &[String]) -> Option<(u8, Option<bool>)> {
    words.iter().enumerate().find_map(|(i, word)| {
        let mut letters = word.chars();
        let natural = match letters.next()? {
            'c' => 0,
            'd' => 2,
            'e' => 4,
            'f' => 5,
            'g' => 7,
            'a' => 9,
            'b' => 11,
            _ => return None,
        };
        let mut shift = match letters.as_str() {
            "" => 0,
            "#" => 1,
            "b" => 11,
            _ => return None,
        };
        let mut next = i + 1;
        match words.get(next).map(String::as_str) {
            Some("sharp") => (shift, next) = (1, next + 1),
            Some("flat") => (shift, next) = (11, next + 1),
            _ => {}
        }
        let minor = match words.get(next).map(String::as_str) {
            Some("minor" | "min") => Some(true),
            Some("major" | "maj") => Some(false),
            _ => None,
        };
        let is_named = i > 0 && words[i - 1] == "in" && word != "a";
        (minor.is_some() || is_named).then_some(((natural + shift) % 12, minor))
    })
}

/// What stands after "no" or "without": "no drums or bass".
fn left_out(words: &[String]) -> Vec<(Part, &'static str)> {
    let mut out = vec![];
    for (i, word) in words.iter().enumerate() {
        if word != "no" && word != "without" {
            continue;
        }
        for word in &words[i + 1..] {
            match PARTS.iter().find(|(name, ..)| name == word) {
                Some((_, part, label)) => out.push((*part, *label)),
                None if word == "or" || word == "and" => {}
                None => break,
            }
        }
    }
    out
}

/// The beginning of the description, cut between two words. Without one, the style and the key.
fn name(text: &str, brief: &Brief) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.trim_end_matches(['.', ',', ';', ':', '!']);
    if text.is_empty() {
        return format!(
            "{} in {}",
            style(&brief.style).name,
            key_name(brief.root, brief.minor)
        );
    }
    let mut short = String::new();
    for word in text.split(' ') {
        if short.chars().count() + word.chars().count() + 1 > NAME_CHARS {
            break;
        }
        if !short.is_empty() {
            short.push(' ');
        }
        short.push_str(word);
    }
    if short.is_empty() {
        short = text.chars().take(NAME_CHARS).collect();
    }
    let mut letters = short.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
