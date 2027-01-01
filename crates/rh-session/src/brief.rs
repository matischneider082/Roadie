//! What somebody wants to hear, and finding it out from their own words.
//!
//! There is no language model in here. Words are looked up in lists, on this computer, in no time. So it is just
//! as important to say what was understood ([`Understood::heard`]) and what Roadie cannot do
//! ([`Understood::missing`]), instead of quietly making something else.

use crate::compose::{style, Style, STYLES};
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
    /// What the same words mean in every style, by its id, for whoever chooses one by hand.
    pub styles: BTreeMap<String, Brief>,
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
    (
        "upright piano",
        Part::Chords,
        "parlour-upright",
        "Upright piano",
    ),
    (
        "church organ",
        Part::Chords,
        "stone-nave-organ",
        "Pipe organ",
    ),
    ("pipe organ", Part::Chords, "stone-nave-organ", "Pipe organ"),
    ("horn section", Part::Pad, "golden-horn-section", "Brass"),
    ("brass section", Part::Pad, "golden-horn-section", "Brass"),
    ("french horn", Part::Lead, "highland-horn", "French horn"),
    ("mouth harp", Part::Lead, "reed-harp", "Harmonica"),
    ("blues harp", Part::Lead, "reed-harp", "Harmonica"),
    (
        "alto saxophone",
        Part::Lead,
        "velvet-alto-sax",
        "Alto saxophone",
    ),
    ("alto sax", Part::Lead, "velvet-alto-sax", "Alto saxophone"),
    ("piano", Part::Chords, "candlelight-grand", "Piano"),
    ("guitar", Part::Chords, "riverbank-steel", "Guitar"),
    ("organ", Part::Chords, "slow-burn-organ", "Organ"),
    (
        "accordion",
        Part::Chords,
        "cobblestone-accordion",
        "Accordion",
    ),
    (
        "harpsichord",
        Part::Chords,
        "baroque-parlour",
        "Harpsichord",
    ),
    ("harp", Part::Chords, "gilded-harp", "Harp"),
    ("strings", Part::Pad, "silver-screen-strings", "Strings"),
    ("violins", Part::Pad, "concert-strings", "Violins"),
    ("brass", Part::Pad, "golden-horn-section", "Brass"),
    ("horns", Part::Pad, "golden-horn-section", "Brass"),
    ("choir", Part::Pad, "cathedral-choir", "Choir"),
    ("synth", Part::Pad, "warm-analog-pad", "Synth"),
    ("trumpet", Part::Lead, "streetlight-trumpet", "Trumpet"),
    ("sax", Part::Lead, "corner-booth-sax", "Saxophone"),
    ("saxophone", Part::Lead, "corner-booth-sax", "Saxophone"),
    ("flute", Part::Lead, "morning-mist-flute", "Flute"),
    ("cello", Part::Lead, "amber-cello", "Cello"),
    ("violin", Part::Lead, "candlelit-violin", "Violin"),
    ("clarinet", Part::Lead, "midnight-clarinet", "Clarinet"),
    ("oboe", Part::Lead, "chamber-oboe", "Oboe"),
    ("bassoon", Part::Lead, "oak-bassoon", "Bassoon"),
    ("marimba", Part::Lead, "rosewood-marimba", "Marimba"),
    ("celesta", Part::Lead, "music-room-celesta", "Celesta"),
    ("harmonica", Part::Lead, "reed-harp", "Harmonica"),
    ("vibraphone", Part::Lead, "after-hours-vibes", "Vibraphone"),
];

/// Instruments people name that no sound comes close to.
const ABSENT: &[&str] = &[
    "bagpipes",
    "banjo",
    "kalimba",
    "mandolin",
    "sitar",
    "steel drums",
    "theremin",
    "trombone",
    "tuba",
    "ukulele",
    "xylophone",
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
    "voice", "rapper", "rapping", "rap", "acapella",
];
/// Moods that turn a song minor, a word each.
const DARK: &[&str] = &[
    "sad",
    "dark",
    "melancholy",
    "melancholic",
    "moody",
    "lonely",
    "gloomy",
    "tense",
    "angry",
    "heartbroken",
    "sombre",
    "somber",
    "mournful",
    "tragic",
    "haunting",
    "spooky",
    "scary",
    "eerie",
    "mysterious",
    "wistful",
    "depressing",
];
/// And major.
const LIGHT: &[&str] = &[
    "happy",
    "bright",
    "cheerful",
    "cheery",
    "joyful",
    "joyous",
    "sunny",
    "uplifting",
    "hopeful",
    "playful",
    "carefree",
    "triumphant",
    "heroic",
    "festive",
    "funny",
    "sweet",
];
/// Something follows these, so a name that had to be cut does not end with them.
const LEADS_ON: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "with", "without", "no", "for", "in", "on", "at", "of",
    "to", "from", "by", "my", "your",
];
const PAUSES: [char; 5] = ['.', ',', ';', ':', '!'];
const SLOW: &[&str] = &["slow", "slower", "ballad", "laid back", "relaxed"];
const FAST: &[&str] = &["fast", "faster", "uptempo", "quick", "energetic"];

const MINOR_NAMES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B",
];
const MAJOR_NAMES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

fn mode(minor: bool) -> &'static str {
    if minor {
        "minor"
    } else {
        "major"
    }
}

pub fn key_name(root: u8, minor: bool) -> String {
    let names = if minor { MINOR_NAMES } else { MAJOR_NAMES };
    format!("{} {}", names[usize::from(root % 12)], mode(minor))
}

/// Read a description. Never fails: with no word it knows it is a guess, and `heard` is empty.
pub fn understand(text: &str) -> Understood {
    let words = words(text);
    let line = format!(" {} ", words.join(" "));
    let says = |word: &str| line.contains(&format!(" {word} "));
    let says_any = |list: &[&str]| list.iter().any(|w| says(w));
    let (mut brief, mut heard) = (Brief::default(), vec![]);

    let key = key(&words);
    let said = key.and_then(|(_, minor)| minor).or_else(|| {
        let outright = |w: &String| [true, false].into_iter().find(|minor| w == mode(*minor));
        words.iter().find_map(outright)
    });
    // What was said outright counts more than a mood.
    let feels = |list: &[&str]| words.iter().find(|w| list.contains(&w.as_str()));
    let mood = match said {
        Some(_) => None,
        None => feels(DARK)
            .map(|word| (word, true))
            .or_else(|| feels(LIGHT).map(|word| (word, false))),
    };

    let best = STYLES
        .iter()
        .map(|s| {
            let count = |list: &[String]| list.iter().filter(|w| says(&words_of(w))).count();
            // Somebody who names a style means it, whatever mood comes with it.
            (count(&s.words), count(&s.moods), s)
        })
        .rev()
        .max_by_key(|(named, felt, _)| named * 4 + felt)
        .filter(|(named, felt, _)| named + felt > 0);
    match best {
        Some((0, _, style)) => {
            // Only moods led here, so they are what was understood: nobody asked for a style by its name.
            let others = moods_said(style, &line)
                .into_iter()
                .filter(|m| mood.is_none_or(|(word, _)| word != m));
            heard.extend(others.map(|m| capital(&m)));
        }
        Some((_, _, style)) => heard.push(style.name.clone()),
        None => {}
    }
    let guess = best.map_or_else(|| style(&brief.style), |(.., style)| style);

    let named = tempo(&words);
    let (slow, fast) = (says_any(SLOW), says_any(FAST));
    match named {
        Some(bpm) => heard.push(format!("{bpm} bpm")),
        None if slow => heard.push("Slow".into()),
        None if fast => heard.push("Fast".into()),
        None => {}
    }
    let tempo_in = |style: &Style| {
        let [low, high] = style.tempo;
        match named {
            Some(bpm) => bpm,
            None if slow => low,
            None if fast => high,
            None => ((low + high) / 2.0).round(),
        }
    };

    // A key that was named without its mode takes the one of the style, and what was said to be understood holds.
    let minor = said
        .or(mood.map(|(_, minor)| minor))
        .or(key.map(|_| guess.minor));
    if let Some((root, _)) = key {
        brief.root = root;
    }
    if let Some(minor) = minor {
        let name = key.map(|(root, _)| key_name(root, minor));
        heard.push(match (mood, name) {
            (Some((word, _)), Some(name)) => format!("{}, so in {name}", capital(word)),
            (Some((word, _)), None) => format!("{}, so in a {} key", capital(word), mode(minor)),
            (None, Some(name)) => name,
            (None, None) => format!("{} key", capital(mode(minor))),
        });
    }

    let without = left_out(&words);
    let mut rest = line.clone();
    for &(name, part, sound, label) in INSTRUMENTS {
        let name = format!(" {name} ");
        if !asks_for(&rest, &name) {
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

    if says("loop") {
        brief.length = Length::Loop;
        heard.push("A loop".into());
    } else if says("long") || says("full") {
        brief.length = Length::Full;
        heard.push("Full length".into());
    }

    let mut missing = vec![];
    if says_any(SINGING) {
        missing.push(
            "Roadie cannot sing or write lyrics yet. An instrument plays the tune.".to_string(),
        );
    }
    if says("waltz") || text.split_whitespace().any(is_other_metre) {
        missing.push("Roadie writes songs in 4/4 only so far: four beats to the bar.".into());
    }
    let absent = ABSENT.iter().copied();
    missing.extend(without_these(
        &absent
            .filter(|name| asks_for(&line, &format!(" {name} ")))
            .collect::<Vec<_>>(),
    ));
    let has_beat = says_any(&["drums", "beat"]);
    let in_style = |style: &Style| {
        let mut brief = Brief {
            style: style.id.clone(),
            minor: minor.unwrap_or(style.minor),
            tempo: tempo_in(style),
            ..brief.clone()
        };
        brief.parts.retain(|p| has_beat || !style.quiet.contains(p));
        brief.name = name(text, &brief);
        brief
    };
    Understood {
        brief: in_style(guess),
        heard,
        missing,
        styles: STYLES
            .iter()
            .map(|style| (style.id.clone(), in_style(style)))
            .collect(),
    }
}

/// Both with a space at either end. "No banjo" asks for none.
fn asks_for(line: &str, name: &str) -> bool {
    line.contains(name)
        && !line.contains(&format!(" no{name}"))
        && !line.contains(&format!(" without{name}"))
}

/// The sentence about instruments that are not there.
fn without_these(names: &[&str]) -> Option<String> {
    let (last, others) = names.split_last()?;
    Some(if others.is_empty() {
        format!("Roadie has no {last} yet, so another instrument plays.")
    } else {
        let others = others.join(", ");
        format!("Roadie has no {others} or {last} yet, so other instruments play.")
    })
}

/// "6/8" and the like, but not "24/7".
fn is_other_metre(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_digit());
    let Some((beats, note)) = word.split_once('/') else {
        return false;
    };
    match (beats.parse::<u8>(), note.parse::<u8>()) {
        (Ok(beats @ 2..=15), Ok(note @ (2 | 4 | 8 | 16))) => (beats, note) != (4, 4),
        _ => false,
    }
}

/// The moods of this style that stand in the words, in their order. "Late night" is not "night" as well.
fn moods_said(style: &Style, line: &str) -> Vec<String> {
    let apart = |mood: &str| format!(" {mood} ");
    let mut said: Vec<(usize, String)> = style
        .moods
        .iter()
        .map(|mood| words_of(mood))
        .filter_map(|mood| Some((line.find(&apart(&mood))?, mood)))
        .collect();
    said.sort();
    let whole = |mood: &String| {
        !said
            .iter()
            .any(|(_, other)| other != mood && apart(other).contains(&apart(mood)))
    };
    said.iter()
        .map(|(_, mood)| mood)
        .filter(|mood| whole(mood))
        .cloned()
        .collect()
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

/// Slower and faster than that is no tempo.
const TEMPOS: std::ops::RangeInclusive<f32> = 40.0..=240.0;

/// "78 bpm", "78 beats per minute", "tempo 78" or "at 78". A number alone could be a year.
fn tempo(words: &[String]) -> Option<f32> {
    let word = |i: usize| words.get(i).map(String::as_str);
    // "Infinity" can be read as a number too.
    let read = |word: &str| word.parse::<f32>().ok().filter(|n| n.is_finite());
    let number = |i: usize| read(word(i)?);
    let with_unit = |i: usize| match word(i)? {
        "bpm" => number(i.checked_sub(1)?),
        "beats" => {
            let each = matches!(word(i + 1), Some("per" | "a")) && word(i + 2) == Some("minute");
            number(i.checked_sub(1)?).filter(|_| each)
        }
        word => read(word.strip_suffix("bpm")?),
    };
    // "A tempo of about 90". At 7 in the morning or at 1999 is none.
    let after = |lead: &str| {
        (0..words.len()).find_map(|i| {
            let said = word(i)? == lead;
            let filler = |at: &usize| matches!(word(*at), Some("of" | "about" | "around"));
            let at = (i + 1..).find(|at| !filler(at)).filter(|_| said)?;
            number(at).filter(|bpm| TEMPOS.contains(bpm))
        })
    };
    (0..words.len())
        .find_map(with_unit)
        .or_else(|| after("tempo"))
        .or_else(|| after("at"))
        .map(|bpm| bpm.clamp(*TEMPOS.start(), *TEMPOS.end()))
}

/// A key and, if it was said, whether it is minor. "In a cafe" is not in A, so A needs its mode or the end of what
/// was said.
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
        // "In a minor key" is in any of them.
        if word == "a" && next == i + 1 && words.get(i + 2).is_some_and(|w| w == "key") {
            return None;
        }
        let before = |n: usize| i.checked_sub(n).map(|at| words[at].as_str());
        let is_named = match before(1) {
            Some("in" | "key") => true,
            Some("of") => before(2) == Some("key"),
            _ => false,
        };
        let is_named = is_named && (word != "a" || says_no_more(&words[next..]));
        (minor.is_some() || is_named).then_some(((natural + shift) % 12, minor))
    })
}

/// Whether an A that these words follow can be a key. Before a noun it is an article.
fn says_no_more(rest: &[String]) -> bool {
    match rest.first().map(String::as_str) {
        None => true,
        Some(
            "and" | "at" | "but" | "for" | "no" | "on" | "please" | "using" | "with" | "without",
        ) => true,
        // "In A, 90 bpm" and not "in a 12 bar form".
        Some(_) => tempo(&rest[..rest.len().min(2)]).is_some(),
    }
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

/// What a song is called that nobody named: "Pop in C major".
pub(crate) fn plain_name(brief: &Brief) -> String {
    format!(
        "{} in {}",
        style(&brief.style).name,
        key_name(brief.root, brief.minor)
    )
}

/// The beginning of the description, cut between two words. Without one, the style and the key.
fn name(text: &str, brief: &Brief) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.trim_end_matches(PAUSES);
    if text.is_empty() {
        return plain_name(brief);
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
    if short.len() < text.len() {
        // "… electric piano and" would promise more.
        while let Some((said, last)) = short.rsplit_once(' ') {
            if !LEADS_ON.contains(&last.to_lowercase().as_str()) {
                break;
            }
            short.truncate(said.len());
        }
    }
    capital(short.trim_end_matches(PAUSES))
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
