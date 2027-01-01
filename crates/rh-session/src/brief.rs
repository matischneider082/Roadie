//! What somebody wants to hear, and finding it out from their own words.
//!
//! There is no language model in here. Words are looked up in lists, on this computer, in no time. So it is just
//! as important to say what was understood ([`Understood::heard`]) and what Roadie cannot do
//! ([`Understood::missing`]), instead of quietly making something else.

use crate::compose::{style, Style, STYLES};
use rh_dsp::find_patch;
use rh_model::{Category, Patch, VoiceParams};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::{Range, RangeInclusive};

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

/// A name, what it does in a song, the sound that comes closest, and how it is said back.
type Instrument = (&'static str, Part, &'static str, &'static str);

/// Instruments people name. Longer names first, so that an electric piano is not taken for a piano.
const INSTRUMENTS: &[Instrument] = &[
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
    ("lead guitar", Part::Lead, "rust-and-honey", "Lead guitar"),
    ("upright bass", Part::Bass, "old-oak-bass", "Upright bass"),
    ("double bass", Part::Bass, "old-oak-bass", "Double bass"),
    (
        "bass guitar",
        Part::Bass,
        "studio-finger-bass",
        "Bass guitar",
    ),
    (
        "electric bass",
        Part::Bass,
        "studio-finger-bass",
        "Electric bass",
    ),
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
    ("beats", Part::Drums, "No drums"),
    ("percussion", Part::Drums, "No drums"),
    ("bass", Part::Bass, "No bass"),
    ("bass guitar", Part::Bass, "No bass"),
    ("electric bass", Part::Bass, "No bass"),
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
    let tokens = tokens(text);
    let words = without_pauses(tokens.clone());
    let refused = refused(&tokens);
    // Whoever wants no rap has not asked for a style with that name.
    let line = wanted(&tokens, &refused);
    let says = |word: &str| line.contains(&format!(" {word} "));
    let says_any = |list: &[&str]| list.iter().any(|w| says(w));
    let (mut brief, mut heard) = (Brief::default(), vec![]);

    let key = key(&tokens);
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

    let named = tempo(&tokens);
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

    let (mut rest, mut alone) = (line.clone(), None);
    let (mut players, mut others): (Vec<Instrument>, Vec<Instrument>) = (vec![], vec![]);
    for &(name, part, sound, label) in INSTRUMENTS {
        if !rest.contains(&format!(" {name} ")) {
            continue;
        }
        if alone.is_none() && is_alone(name, &rest) {
            alone = Some(sound);
        }
        // Gone, so that a shorter name does not find it again.
        rest = rest.replace(&format!(" {name} "), " , ");
        match players.iter().find(|player| player.1 == part) {
            None => players.push((name, part, sound, label)),
            // "An electric piano, and the piano …" is one.
            Some(known) if known.3 == label || known.0.ends_with(&format!(" {name}")) => {}
            Some(_) => others.push((name, part, sound, label)),
        }
    }
    // The second one for the chords or the pad plays the tune, if nobody was asked for that.
    let is_free = !players.iter().any(|player| player.1 == Part::Lead);
    let may_lead = |other: &Instrument| matches!(other.1, Part::Chords | Part::Pad);
    if let Some(at) = others.iter().position(may_lead).filter(|_| is_free) {
        let (name, _, sound, label) = others.remove(at);
        players.push((name, Part::Lead, tune_of(name).unwrap_or(sound), label));
    }
    // "Synth pop" is a kind of pop. Nobody who writes that misses an instrument.
    let is_kind = says_any(&["synth pop", "synth wave"]);
    others.retain(|other| other.0 != "synth" || !is_kind);
    for (_, part, sound, label) in players {
        brief.sounds.insert(part, sound.into());
        heard.push(label.into());
    }
    if let Some(sound) = alone {
        let sounds = &mut brief.sounds;
        sounds.entry(Part::Lead).or_insert_with(|| sound.into());
        // Nobody else plays, but for those who were named too: "just a guitar, bass and drums".
        brief
            .parts
            .retain(|part| sounds.contains_key(part) || says_any(&names_of(*part)));
    }
    for name in &refused {
        let label = match name.what {
            What::Part(part, label) if brief.parts.contains(&part) => {
                brief.parts.retain(|p| *p != part);
                label.into()
            }
            What::Instrument((.., label)) => format!("No {}", within(label)),
            _ => continue,
        };
        if !heard.contains(&label) {
            heard.push(label);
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
    let mut pieces = text.split(|c: char| c.is_whitespace() || c == ',');
    if says("waltz") || pieces.any(is_other_metre) {
        missing.push("Roadie writes songs in 4/4 only so far: four beats to the bar.".into());
    }
    let absent = ABSENT.iter().copied();
    missing.extend(without_these(
        &absent.filter(|name| says(name)).collect::<Vec<_>>(),
    ));
    missing.extend(no_room_for(&others));
    let has_beat = says_any(&names_of(Part::Drums));
    let in_style = |style: &Style| {
        let mut brief = Brief {
            style: style.id.clone(),
            minor: minor.unwrap_or(style.minor),
            tempo: tempo_in(style),
            ..brief.clone()
        };
        brief.parts.retain(|p| has_beat || !style.quiet.contains(p));
        for part in &brief.parts {
            if !brief.sounds.contains_key(part) {
                let other = in_place_of_refused(style, *part, &refused);
                brief.sounds.extend(other.map(|sound| (*part, sound)));
            }
        }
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

/// Whether nobody else is wanted beside this instrument: "just a piano", but not "not just a piano".
fn is_alone(name: &str, line: &str) -> bool {
    ["solo", "only", "just"].iter().any(|word| {
        ["", "a ", "an ", "the "].iter().any(|article| {
            let said = format!(" {word} {article}{name} ");
            line.contains(&said) && !line.contains(&format!(" not{said}"))
        })
    })
}

/// The sound for an instrument's tunes, if that is another one.
fn tune_of(name: &str) -> Option<&'static str> {
    let lead = format!("{name} lead");
    let row = INSTRUMENTS.iter().find(|row| row.0 == lead)?;
    Some(row.2)
}

/// What a part of a song is called.
fn names_of(part: Part) -> Vec<&'static str> {
    let rows = PARTS.iter().filter(|(_, one, _)| *one == part);
    rows.map(|(name, ..)| *name).collect()
}

/// The sound that a part takes because somebody would hear what they refused in one of those that are usual in this
/// style. None if they can all stay, or if nothing else is left.
fn in_place_of_refused(style: &Style, part: Part, refused: &[Name]) -> Option<String> {
    let fits = |id: &&str| {
        let is_heard = |sound: &Patch| {
            refused.iter().any(|name| match name.what {
                What::Instrument(instrument) => is_heard_in(instrument, part, sound),
                _ => false,
            })
        };
        find_patch(id).is_some_and(|sound| !is_heard(sound))
    };
    let usual = style.usual(part).iter().map(String::as_str);
    if usual.clone().all(|id| fits(&id)) {
        return None;
    }
    // One of every family, so that there is something for whoever refuses the others.
    let any: &[&str] = match part {
        Part::Drums => &[],
        Part::Bass => &["studio-finger-bass", "old-oak-bass", "deep-sub-bass"],
        Part::Chords => &[
            "soft-electric",
            "candlelight-grand",
            "slow-burn-organ",
            "slow-halo",
        ],
        Part::Pad => &[
            "warm-analog-pad",
            "silver-screen-strings",
            "cathedral-choir",
        ],
        Part::Lead => &["mellow-lead", "candlelit-violin", "after-hours-vibes"],
    };
    usual.chain(any.iter().copied()).find(fits).map(Into::into)
}

/// Whether whoever refuses this instrument would hear it in a sound: by what it is made of, and by what is said about it.
fn is_heard_in(&(name, _, closest, label): &Instrument, part: Part, sound: &Patch) -> bool {
    let voiced = |is: fn(&VoiceParams) -> bool| sound.layers.iter().any(|one| is(&one.voice));
    let recordings = |sound: &Patch| -> Vec<String> {
        let voices = sound.layers.iter().map(|layer| &layer.voice);
        let recorded = voices.filter_map(|voice| match voice {
            VoiceParams::Sampled(sampled) => Some(sampled.instrument.clone()),
            _ => None,
        });
        recorded.collect()
    };
    let has = |what: &[&str]| {
        let all = recordings(sound);
        all.iter().any(|one| what.iter().any(|w| one.contains(w)))
    };
    let is_guitar = sound.category == Category::Guitar;
    // Only the acoustic ones tell about their strings.
    let is_acoustic = is_guitar && sound.blurb.contains("strings");
    let is_electric_piano =
        || voiced(|voice| matches!(voice, VoiceParams::Electric(_))) || has(&["pianet", "stage"]);
    match name {
        "guitar" => is_guitar,
        "guitar solo" | "lead guitar" => is_guitar && part == Part::Lead,
        "acoustic guitar" | "nylon guitar" => is_acoustic,
        "electric guitar" | "distorted guitar" => is_guitar && !is_acoustic,
        "piano" => {
            is_electric_piano()
                || voiced(|voice| matches!(voice, VoiceParams::Grand(_)))
                || has(&["piano", "grand"])
                || sound.blurb.contains("piano")
        }
        "electric piano" | "rhodes" => is_electric_piano(),
        "organ" => voiced(|voice| matches!(voice, VoiceParams::Organ(_))),
        "strings" | "violins" => {
            let text = format!("{} {}", sound.name, sound.blurb).to_lowercase();
            has(&["string", "violin", "cello"])
                || sound.category == Category::Pads && text.contains("string")
        }
        "synth" | "synth lead" | "synth bass" => {
            let only = name.strip_prefix("synth ").map(|only| match only {
                "bass" => Part::Bass,
                _ => Part::Lead,
            });
            let layers = &sound.layers;
            only.is_none_or(|only| only == part)
                && layers
                    .iter()
                    .all(|one| matches!(one.voice, VoiceParams::Synth(_)))
        }
        _ => {
            let closest = find_patch(closest);
            closest.is_some_and(|closest| {
                let theirs = recordings(closest);
                closest.id == sound.id || recordings(sound).iter().any(|one| theirs.contains(one))
            }) || sound.name.contains(label)
        }
    }
}

/// The sentence about instruments whose part is taken.
fn no_room_for(others: &[Instrument]) -> Option<String> {
    let named: Vec<_> = others.iter().map(|other| within(other.3)).collect();
    let (last, before) = named.split_last()?;
    let mut all = before.join(", the ");
    if !before.is_empty() {
        all += " and the ";
    }
    Some(format!(
        "There is one instrument for each part, so Roadie leaves out the {all}{last}."
    ))
}

/// The name of an instrument as it is written in a sentence.
fn within(label: &str) -> String {
    match label.strip_prefix("French") {
        Some(_) => label.into(),
        None => label.to_lowercase(),
    }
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

/// Small letters and digits, with the signs that belong to a key or a number. Brackets stand for themselves, and a comma
/// of its own for every other pause.
fn tokens(text: &str) -> Vec<String> {
    let words = text.split(' ').map(|word| match word {
        "w/o" | "W/O" => "without",
        word => word,
    });
    let text = words.collect::<Vec<_>>().join(" ");
    let text = text.replace('♯', "#").replace('♭', "b");
    let letters: Vec<char> = text.chars().collect();
    let between = |at: usize, two: fn(&char) -> bool| {
        at > 0 && two(&letters[at - 1]) && letters.get(at + 1).is_some_and(two)
    };
    // "4/4,90 bpm" has three numbers in it.
    let after_slash = |at: usize| {
        let before = letters[..at].iter().rfind(|c| !c.is_ascii_digit());
        before == Some(&'/')
    };
    let mut clean = String::with_capacity(text.len());
    for (at, letter) in letters.iter().enumerate() {
        match letter {
            '#' => clean.push('#'),
            letter if letter.is_alphanumeric() => clean.push(*letter),
            // "92.5" and "92,5" are one number.
            '.' | ',' if between(at, char::is_ascii_digit) && !after_slash(at) => clean.push('.'),
            '(' => clean.push_str(" ( "),
            ')' => clean.push_str(" ) "),
            '.' | ',' | ';' | '!' | '?' | '–' | '—' | '\n' => clean.push_str(" , "),
            // "Slow - in A", but not "laid-back".
            '-' if between(at, |c| c.is_whitespace()) => clean.push_str(" , "),
            '&' | '+' => clean.push_str(" and "),
            '/' if between(at, |c| c.is_alphabetic()) => clean.push_str(" or "),
            _ => clean.push(' '),
        }
    }
    // FM is radio, or a way to make sounds. Somebody who means the key writes "Fm".
    let words = clean.split_whitespace().filter(|word| *word != "FM");
    words.take(MAX_WORDS).map(str::to_lowercase).collect()
}

fn is_pause(token: &str) -> bool {
    matches!(token, "," | "(" | ")")
}

fn without_pauses(mut tokens: Vec<String>) -> Vec<String> {
    tokens.retain(|token| !is_pause(token));
    tokens
}

fn words_of(phrase: &str) -> String {
    without_pauses(tokens(phrase)).join(" ")
}

/// Slower and faster than that is no tempo.
const TEMPOS: RangeInclusive<f32> = 40.0..=240.0;

/// "Infinity" can be read as a number too.
fn number(word: &str) -> Option<f32> {
    word.parse().ok().filter(|n: &f32| n.is_finite())
}

/// The tempo that these words begin with, and how many of them it takes: "78 bpm", "78 beats per minute", "bpm 78",
/// "tempo - 78".
fn tempo_first(words: &[String]) -> Option<(f32, usize)> {
    let word = |at: usize| words.get(at).map_or("", String::as_str);
    if matches!(word(0), "bpm" | "tempo") {
        let at = 1 + usize::from(is_pause(word(1)));
        let bpm = number(word(at)).filter(|bpm| TEMPOS.contains(bpm));
        return bpm.map(|bpm| (bpm, at + 1));
    }
    if let Some(bpm) = word(0).strip_suffix("bpm") {
        return Some((number(bpm)?, 1));
    }
    let length = match (word(1), word(2), word(3)) {
        ("bpm", ..) => 2,
        ("beats", "per" | "a", "minute") => 4,
        _ => return None,
    };
    Some((number(word(0))?, length))
}

/// The tempo somewhere in these words, "a tempo of 78" and "at 78" too. A number alone could be a year.
fn tempo(words: &[String]) -> Option<f32> {
    let word = |i: usize| words.get(i).map(String::as_str);
    // "A tempo of about 90". At 7 in the morning or at 1999 is none.
    let after = |lead: &str| {
        (0..words.len()).find_map(|i| {
            let said = word(i)? == lead;
            let filler = |at: &usize| matches!(word(*at), Some("of" | "about" | "around"));
            let at = (i + 1..).find(|at| !filler(at)).filter(|_| said)?;
            number(word(at)?).filter(|bpm| TEMPOS.contains(bpm))
        })
    };
    let said = || (0..words.len()).filter_map(|i| tempo_first(&words[i..]));
    let said = || said().map(|(bpm, _)| bpm);
    // In "4/4 bpm 90" the four belongs to the metre.
    said()
        .find(|bpm| TEMPOS.contains(bpm))
        .or_else(|| said().next())
        .or_else(|| after("tempo"))
        .or_else(|| after("at"))
        .map(|bpm| bpm.clamp(*TEMPOS.start(), *TEMPOS.end()))
}

fn is_minor(mode: &str) -> Option<bool> {
    match mode {
        "minor" | "min" => Some(true),
        "major" | "maj" => Some(false),
        _ => None,
    }
}

/// A key and, if it was said, whether it is minor. "In a cafe" is not in A, so A needs its mode or the end of what
/// was said.
fn key(words: &[String]) -> Option<(u8, Option<bool>)> {
    words.iter().enumerate().find_map(|(i, word)| {
        let (letter, rest) = word.split_at_checked(1)?;
        let natural = match letter {
            "c" => 0,
            "d" => 2,
            "e" => 4,
            "f" => 5,
            "g" => 7,
            "a" => 9,
            "b" => 11,
            _ => return None,
        };
        let (mut shift, rest) = match (rest.strip_prefix('#'), rest.strip_prefix('b')) {
            (Some(rest), _) => (1, rest),
            (_, Some(rest)) => (11, rest),
            _ => (0, rest),
        };
        let mut next = i + 1;
        match words.get(next).map(String::as_str) {
            Some("sharp") => (shift, next) = (1, next + 1),
            Some("flat") => (shift, next) = (11, next + 1),
            _ => {}
        }
        let before = |n: usize| i.checked_sub(n).map(|at| words[at].as_str());
        let is_named = match before(1) {
            Some("in" | "key") => true,
            Some("of") => before(2) == Some("key"),
            _ => false,
        };
        let minor = match rest {
            "" => {
                // "C (minor)", and after "in" or "key" also "C, minor".
                let pause = words.get(next).map_or("", String::as_str);
                let at = next + usize::from(pause == "(" || is_named && pause == ",");
                words.get(at).and_then(|mode| is_minor(mode))
            }
            "m" => Some(true),
            mode => Some(is_minor(mode)?),
        };
        // "In a minor key" is in any of them, and so is "in a (minor) key".
        let mut after = words[i + 1..]
            .iter()
            .filter(|w| !matches!(w.as_str(), "(" | ")"));
        if word == "a" && next == i + 1 && after.nth(1).is_some_and(|w| w == "key") {
            return None;
        }
        let is_all = says_no_more(&words[next..]);
        // "Key - E", and not "in any key. E-piano and drums".
        let is_apart = before(1).is_some_and(is_pause) && before(2) == Some("key") && is_all;
        let is_named = is_named && (word != "a" || is_all) || is_apart;
        // "F#m" is a key wherever it stands. "Am" can be a word, and the morning.
        let has_mode = minor.is_some() && (rest != "m" || shift == 1);
        (has_mode || is_named).then_some(((natural + shift) % 12, minor))
    })
}

/// Whether an A that these words follow can be a key. Before a noun it is an article.
fn says_no_more(rest: &[String]) -> bool {
    match rest.first().map(String::as_str) {
        None => true,
        Some(
            "," | ")" | "and" | "at" | "but" | "for" | "on" | "please" | "using" | "with"
            | "without",
        ) => true,
        // "In A (slow)" and not "in a (slow) groove".
        Some("(") => {
            let end = rest.iter().position(|word| word == ")");
            end.is_none_or(|end| says_no_more(&rest[end + 1..]))
        }
        // "In A no drums" and not "in a no-nonsense way".
        Some("no") => name_at(rest, 1).is_some(),
        // "In A 90 bpm" and not "in a 90 bpm groove" or "in a 12 bar form".
        Some(_) => tempo_first(rest).is_some_and(|(_, length)| says_no_more(&rest[length..])),
    }
}

/// What people ask for by name, or want none of.
#[derive(Clone, Copy)]
enum What {
    /// What a song can go without, and how that is said.
    Part(Part, &'static str),
    Instrument(&'static Instrument),
    /// An instrument that Roadie does not have.
    Absent,
    Singing,
}

/// Such a thing, and the words that name it.
struct Name {
    words: Range<usize>,
    what: What,
}

impl Name {
    fn is_part(&self) -> bool {
        matches!(self.what, What::Part(..))
    }

    fn is_like(&self, other: &Self) -> bool {
        let kind = |name: &Self| (name.is_part(), matches!(name.what, What::Singing));
        kind(self) == kind(other)
    }
}

/// The longest name that begins here: "guitar solo" is more than a guitar.
fn name_at(tokens: &[String], at: usize) -> Option<Name> {
    let named = |(name, what): (&str, What)| {
        let words = at..at + name.split(' ').count();
        let here = tokens.get(words.clone())?.iter().map(String::as_str);
        here.eq(name.split(' ')).then_some(Name { words, what })
    };
    let instruments = INSTRUMENTS.iter();
    let parts = PARTS.iter();
    instruments
        .map(|row| (row.0, What::Instrument(row)))
        .chain(ABSENT.iter().map(|name| (*name, What::Absent)))
        .chain(SINGING.iter().map(|name| (*name, What::Singing)))
        // The last ones count where two are equally long: without a bass guitar there is no bass.
        .chain(parts.map(|(name, part, label)| (*name, What::Part(*part, label))))
        .filter_map(named)
        .max_by_key(|name| name.words.len())
}

/// The names after "no" and "without". "No piano, flute or guitar" is about all three, "no drums, trumpet" and "no
/// drums and a trumpet" only about the drums.
fn refused(tokens: &[String]) -> Vec<Name> {
    let word = |at: usize| tokens.get(at).map_or("", String::as_str);
    let mut out = vec![];
    for no in (0..tokens.len()).filter(|at| matches!(word(*at), "no" | "without")) {
        // Every name in a row, and what joins it to the one before.
        let (mut row, mut at, mut joint) = (vec![], no + 1, "or");
        loop {
            while joint == "or" && matches!(word(at), "a" | "an" | "any" | "the") {
                at += 1;
            }
            let Some(name) = name_at(tokens, at) else {
                break;
            };
            at = name.words.end;
            row.push((name, joint));
            joint = "";
            while is_pause(word(at)) || matches!(word(at), "and" | "or" | "nor") {
                joint = match word(at) {
                    "and" => "and",
                    "or" | "nor" => "or",
                    _ => joint,
                };
                at += 1;
            }
        }
        let last = row.iter().rposition(|(_, joint)| *joint == "or");
        let sure = last.map_or(0, |last| last + 1);
        // The parts of a song are named in a row with nothing between them: "no drums, bass and lead".
        let goes_on = |i: &usize| {
            let (name, joint) = &row[*i];
            name.is_like(&row[*i - 1].0) && (*joint == "and" || name.is_part())
        };
        let end = sure + (sure..row.len()).take_while(goes_on).count();
        out.extend(row.into_iter().take(end).map(|(name, _)| name));
    }
    out
}

/// What somebody wrote, with a space at either end and without what they refused.
fn wanted(tokens: &[String], refused: &[Name]) -> String {
    let is_refused = |at: usize| refused.iter().any(|name| name.words.contains(&at));
    let rest = tokens.iter().enumerate();
    let rest = rest.filter(|(_, token)| !is_pause(token));
    let rest = rest.map(|(at, token)| if is_refused(at) { "," } else { token });
    format!(" {} ", rest.collect::<Vec<_>>().join(" "))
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
