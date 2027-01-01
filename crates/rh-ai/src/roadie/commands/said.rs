//! What a request says once everything is gone that changes nothing about it: politeness, articles, and verbs that
//! only carry another word, like "turn" in "turn the click on".
//!
//! Nothing is guessed. A word that is not known makes [`read`] give up, because half of a request can be the
//! opposite of the whole: "don’t mute the drums".

use crate::roadie::{effects, guide};
use rh_model::{Category, Project, Track};
use Word::*;

/// A request as words, without politeness around it.
pub struct Request {
    pub words: Vec<String>,
    /// It wants to know something, so nothing may be done.
    pub is_question: bool,
    /// It ends with a question mark, like "Can you mute the drums?" too.
    pub asks: bool,
}

impl Request {
    pub fn new(input: &str) -> Self {
        let text = input.to_lowercase().replace(['’', '‘'], "'");
        let text = text.replace(['−', '–', '—'], "-").replace('=', " ");
        let asks = text.trim_end().ends_with('?');
        let mut words = split(&text);
        let mut is_polite = false;
        while let Some(taken) = opening(&words) {
            is_polite |= matches!(words[0].as_str(), "can" | "could" | "would" | "will");
            words.drain(..taken);
        }
        while let Some(left) = closing(&words) {
            words.truncate(left);
        }
        // "The click track" is no track.
        let is_click = |w: &str| word(w) == Some(Click);
        while let Some(at) = words
            .windows(2)
            .position(|w| is_click(&w[0]) && w[1] == "track")
        {
            words.remove(at + 1);
        }
        Self {
            is_question: asks && !is_polite || begins_a_question(&words),
            asks,
            words,
        }
    }
}

/// Words, and numbers apart from what they count: "1-4" is "1 to 4", and "100bpm" is "100 bpm". A comma is an "and".
fn split(text: &str) -> Vec<String> {
    let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).count();
    let mut out: Vec<String> = vec![];
    let mut is_minus = false;
    let mut is_listed = false;
    for word in text.split_whitespace() {
        if std::mem::replace(&mut is_listed, word.ends_with([',', ';'])) {
            out.push("and".into());
        }
        let word = word
            .trim_matches(|c: char| "\"“”'(),;:!?…=#".contains(c))
            .trim_end_matches('.');
        let sign = usize::from(word.starts_with(['+', '-']));
        let whole = digits(&word[sign..]);
        if whole == 0 {
            is_minus = word == "-";
            let is_after_a_number = out.last().is_some_and(|w| number(w).is_some());
            match word {
                "" => {}
                "-" if is_after_a_number => out.push("to".into()),
                "-" => {}
                "&" | "+" => out.push("and".into()),
                "u" => out.push("you".into()),
                _ => out.push(word.into()),
            }
            continue;
        }
        let is_far = std::mem::take(&mut is_minus) && out.last().is_none_or(|w| w != "to");
        let mut end = sign + whole;
        let mut said = format!("{}{}", if is_far { "-" } else { "" }, &word[..end]);
        if word[end..].starts_with(['.', ',']) {
            let decimals = digits(&word[end + 1..]);
            if decimals > 0 {
                said += &format!(".{}", &word[end + 1..end + 1 + decimals]);
                end += 1 + decimals;
            }
        }
        match &word[end..] {
            "" => out.push(said),
            unit @ ("%" | "bpm" | "db") => out.extend([said, unit.into()]),
            range if range.starts_with('-') && digits(&range[1..]) == range.len() - 1 => {
                out.extend([said, "to".into(), range[1..].into()]);
            }
            // "80s", "4x12".
            _ => out.push(word.into()),
        }
    }
    out
}

fn first(words: &[String], count: usize) -> Vec<&str> {
    words.iter().take(count).map(String::as_str).collect()
}

/// How many words at the beginning are only there to be polite.
fn opening(words: &[String]) -> Option<usize> {
    Some(match first(words, 5).as_slice() {
        ["please" | "hey" | "ok" | "okay" | "roadie" | "now" | "so" | "then" | "just" | "and", _, ..]
        | ["let's" | "lets", _, ..] => 1,
        ["can" | "could" | "would" | "will", "you" | "we", _, ..] => 2,
        ["can" | "could", "i", "have" | "get", _, ..] => 3,
        ["let", "us" | "me", _, ..] => 2,
        ["tell" | "show", "me", "how" | "what" | "where" | "which" | "why" | "when", ..] => 2,
        ["i", "would", "like", "you", "to"] => 5,
        ["i", "would", "like", "to", _] => 4,
        ["i", "want" | "need", "you", "to", _] | ["i'd", "like", "you", "to", _] => 4,
        ["i", "would", "like", _, ..] => 3,
        ["i", "want" | "need", "to", _, ..] | ["i'd", "like", "to", _, ..] => 3,
        ["i", "want" | "need", _, ..] | ["i'd", "like", _, ..] => 2,
        _ => return None,
    })
}

/// How many words are left without thanks at the end.
fn closing(words: &[String]) -> Option<usize> {
    match first(words, usize::MAX).as_slice() {
        [_, .., "please" | "now" | "thanks" | "roadie" | "again" | "and"] => Some(words.len() - 1),
        [_, .., "thank", "you"] | [_, .., "for", "me"] => Some(words.len() - 2),
        _ => None,
    }
}

fn begins_a_question(words: &[String]) -> bool {
    match first(words, 2).as_slice() {
        ["do", "not"] => false,
        [first, ..] => matches!(
            *first,
            "how"
                | "what"
                | "what's"
                | "whats"
                | "why"
                | "where"
                | "where's"
                | "when"
                | "which"
                | "who"
                | "is"
                | "are"
                | "am"
                | "does"
                | "do"
                | "did"
                | "can"
                | "could"
                | "should"
                | "will"
                | "would"
                | "has"
                | "have"
                | "was"
                | "were"
                | "isn't"
                | "aren't"
                | "doesn't"
        ),
        [] => false,
    }
}

/// Everything a request can be about, and everything it can want of that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Word {
    // Things
    Tempo,
    Click,
    Cycle,
    Main,
    Volume,
    /// One of the six sliders.
    Control(u8),
    Pan,
    // Deeds
    Up,
    Down,
    More,
    Less,
    Louder,
    Quieter,
    Faster,
    Slower,
    Warmer,
    Brighter,
    On,
    Off,
    Left,
    Right,
    Centre,
    Mute,
    Unmute,
    Solo,
    Unsolo,
    Play,
    Stop,
}

/// Places of the sliders that have a second name.
pub const SPACE: u8 = 3;
pub const ECHO: u8 = 4;

#[rustfmt::skip]
const WORDS: &[(Word, &[&str])] = &[
    (Tempo, &["tempo", "bpm", "speed"]),
    (Click, &["click", "metronome"]),
    (Cycle, &["cycle", "loop", "looping"]),
    (Main, &["main", "master"]),
    (Volume, &["volume", "level", "fader"]),
    (Control(0), &["tone"]),
    (Control(1), &["drive"]),
    (Control(2), &["motion"]),
    (Control(SPACE), &["space", "reverb"]),
    (Control(ECHO), &["echo", "delay"]),
    (Control(5), &["sustain"]),
    (Pan, &["pan"]),
    (Up, &["up", "raise", "increase"]),
    (Down, &["down", "lower", "reduce", "decrease"]),
    (More, &["more"]),
    (Less, &["less"]),
    (Louder, &["louder"]),
    (Quieter, &["quieter", "softer"]),
    (Faster, &["faster", "quicker"]),
    (Slower, &["slower"]),
    (Warmer, &["warmer", "darker"]),
    (Brighter, &["brighter"]),
    (On, &["on"]),
    (Off, &["off"]),
    (Left, &["left"]),
    (Right, &["right"]),
    (Centre, &["centre", "center", "middle"]),
    (Mute, &["mute", "silence"]),
    (Unmute, &["unmute"]),
    (Solo, &["solo"]),
    (Unsolo, &["unsolo"]),
    (Play, &["play", "start", "resume"]),
    (Stop, &["stop", "pause"]),
];

pub fn word(w: &str) -> Option<Word> {
    let names = WORDS.iter().find(|(_, names)| names.contains(&w));
    names.map(|(word, _)| *word)
}

impl Word {
    pub fn is_thing(self) -> bool {
        matches!(
            self,
            Tempo | Click | Cycle | Main | Volume | Control(_) | Pan
        )
    }
}

/// Verbs that say nothing without another word.
const CARRIERS: &[&str] = &[
    "turn", "make", "set", "put", "switch", "change", "bring", "get", "give", "take", "adjust",
    "have", "go",
];
/// Say nothing by themselves.
const FILLERS: &[&str] = &[
    "the", "a", "an", "my", "our", "me", "us", "it", "its", "this", "that", "some", "back", "just",
];
/// What stands before the place of something: "reverb on the drums".
const PLACES: &[&str] = &["on", "to", "of", "for", "in"];
const TRACK: &[&str] = &["track", "tracks", "channel"];
const SONG: &[&str] = &["song", "everything", "all", "music", "playback", "playing"];
#[rustfmt::skip]
const KINDS: &[(Category, &[&str])] = &[
    (Category::Drums, &["drums", "drum", "drummer", "backing", "kit", "percussion", "drum kit"]),
    (Category::Bass, &["bass", "bass guitar"]),
    (Category::Keys, &["keys", "keyboard", "piano", "electric piano"]),
    (Category::Organ, &["organ"]),
    (Category::Guitar, &["guitar", "guitars", "electric guitar", "acoustic guitar"]),
    (Category::Pads, &["pad", "pads"]),
    (Category::Leads, &["lead", "leads"]),
];
/// Instruments that no kind of track is named after.
#[rustfmt::skip]
const INSTRUMENTS: &[&str] = &[
    "strings", "brass", "choir", "sax", "saxophone", "trumpet", "flute", "violin", "cello", "harp", "accordion",
    "marimba", "synth", "horn", "horns", "bells", "clarinet", "harmonica",
];

pub fn kind(words: &[&str]) -> Option<Category> {
    let said = words.join(" ");
    let names = KINDS
        .iter()
        .find(|(_, names)| names.contains(&said.as_str()));
    names.map(|(kind, _)| *kind)
}

pub fn is_instrument(w: &str) -> bool {
    kind(&[w]).is_some() || INSTRUMENTS.contains(&w)
}

/// A word that means something without any track, so that it cannot be short for the name of one.
fn is_taken(w: &str) -> bool {
    let lists = [CARRIERS, FILLERS, PLACES, TRACK, SONG];
    word(w).is_some()
        || number(w).is_some()
        || lists.iter().any(|all| all.contains(&w))
        || effects::knows(w)
}

/// A word that asks for something to be done.
pub fn is_command(w: &str) -> bool {
    word(w).is_some_and(|word| !word.is_thing()) || CARRIERS.contains(&w)
}

/// A word that says nothing by itself.
pub fn is_small(w: &str) -> bool {
    FILLERS.contains(&w) || PLACES.contains(&w)
}

/// The words between a command and what it is about.
const LINKS: &[&str] = &[
    "at", "by", "%", "percent", "db", "bar", "bars", "from", "first", "little", "bit",
];

/// Every word that says something in this song, for one that was mistyped.
fn known(p: &Project) -> Vec<String> {
    let lists = [CARRIERS, FILLERS, PLACES, TRACK, SONG, INSTRUMENTS, LINKS];
    let words = WORDS.iter().map(|(_, names)| *names);
    let kinds = KINDS.iter().map(|(_, names)| *names);
    let all = lists.into_iter().chain(words).chain(kinds).flatten();
    let mut known: Vec<String> = all.map(|w| (*w).to_owned()).collect();
    for track in &p.tracks {
        known.extend(track.name.to_lowercase().split(' ').map(str::to_owned));
    }
    known
}

/// The words without mistakes, and without those that say nothing in Roadie. `None` when there is nothing to mend.
pub fn mended(p: &Project, words: &[&str]) -> Option<Vec<String>> {
    let known = known(p);
    let mut out: Vec<String> = vec![];
    for w in words {
        if number(w).is_some() || effects::knows(w) || known.iter().any(|k| k == w) {
            out.push((*w).into());
        } else if let Some(near) = known.iter().find(|k| is_near(w, k)) {
            out.push(near.clone());
        } else if NEVER.contains(w) || guide::knows(w) {
            return None;
        } else if out.last().is_some_and(|w| w == "a" || w == "an") {
            // "A tad quieter".
            out.pop();
        }
    }
    (out != words).then_some(out)
}

/// They turn a request around, so they are never left out.
const NEVER: &[&str] = &["not", "don't", "dont", "never", "no", "nothing", "stop"];

/// One slip, or two in a long word: a letter wrong, missing, too many, or in its neighbour's place.
fn is_near(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let slips = match a.len().min(b.len()) {
        0..=2 => return false,
        3..=7 => 1,
        _ => 2,
    };
    if a.len().abs_diff(b.len()) > slips {
        return false;
    }
    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let same = usize::from(a[i - 1] != b[j - 1]);
            let mut cost = (rows[i - 1][j - 1] + same).min(rows[i - 1][j].min(row[j - 1]) + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cost = cost.min(rows[i - 2][j - 2] + 1);
            }
            row.push(cost);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()] <= slips
}

/// Which track somebody means.
#[derive(Clone, Debug, PartialEq)]
pub enum Whose<'p> {
    Nobody,
    /// The one that is played.
    This,
    Track(&'p Track),
    /// More than one goes by that name.
    Several(Vec<&'p Track>),
    /// It names one that is not there.
    Missing,
    /// All of them.
    Song,
}

/// A track, and the words it was called by.
#[derive(Clone, Debug, PartialEq)]
pub struct Named<'p> {
    pub whose: Whose<'p>,
    pub words: String,
}

impl Named<'_> {
    const NOBODY: Self = Self {
        whose: Whose::Nobody,
        words: String::new(),
    };

    pub fn is_one_track(&self) -> bool {
        !matches!(self.whose, Whose::Nobody | Whose::Song)
    }
}

/// A track by what somebody calls it: its number, its name or a part of that, or what it plays.
fn called<'p>(p: &'p Project, words: &[&str]) -> Option<Named<'p>> {
    let named = |whose| {
        let words = words.join(" ");
        Some(Named { whose, words })
    };
    let bare = match words {
        ["the" | "my", rest @ ..] => rest,
        _ => words,
    };
    match bare {
        [] => return None,
        // "Play a song" is not about this one.
        ["a" | "another", "song"] => return named(Whose::Missing),
        ["this" | "selected" | "current", "track"] | ["track"] => return named(Whose::This),
        ["track", n] | ["track", "number", n] => {
            let index = number(n).filter(|n| n.fract() == 0.0 && *n >= 1.0)?;
            let track = p.tracks.get(index as usize - 1);
            return named(track.map_or(Whose::Missing, Whose::Track));
        }
        ["whole" | "entire", "song"] => return named(Whose::Song),
        [one] if SONG.contains(one) => return named(Whose::Song),
        // "More echo" is not about a track that is called Echo.
        [one] if word(one).is_some() || number(one).is_some() => return None,
        _ => {}
    }
    let bare = match bare {
        [rest @ .., last] if TRACK.contains(last) && !rest.is_empty() => rest,
        _ => bare,
    };
    let (full, kind) = (bare.join(" "), kind(bare));
    let is_full = |t: &&Track| t.name.to_lowercase() == full;
    let mut found: Vec<&Track> = p.tracks.iter().filter(is_full).collect();
    if found.is_empty() && (kind.is_some() || !bare.iter().any(|w| is_taken(w))) {
        let fits = |t: &&Track| {
            let name = t.name.to_lowercase();
            let has = |w: &&str| name.split(' ').any(|part| part == *w);
            bare.iter().all(has) || kind == Some(t.patch.category)
        };
        found = p.tracks.iter().filter(fits).collect();
    }
    match found.as_slice() {
        [] => {
            let is_there = kind.is_some() || matches!(bare, [one] if is_instrument(one));
            named(Whose::Missing).filter(|_| is_there)
        }
        [track] => named(Whose::Track(track)),
        _ => named(Whose::Several(found)),
    }
}

/// The first track that is mentioned, wherever that is, and from which word to which.
pub fn mentioned<'p>(p: &'p Project, words: &[&str]) -> Option<(Named<'p>, usize, usize)> {
    const LONGEST: usize = 6;
    (0..words.len()).find_map(|start| {
        let ends = start + 1..=words.len().min(start + LONGEST);
        ends.rev()
            .find_map(|end| called(p, &words[start..end]).map(|named| (named, start, end)))
    })
}

/// A track that nothing else can be meant by, because it was called by its number, its whole name or what it plays.
pub fn surely<'p>(p: &'p Project, words: &[&str]) -> Option<Named<'p>> {
    let mut rest = words;
    while let Some((named, _, end)) = mentioned(p, rest) {
        let is_whole = |t: &Track| named.words.contains(&t.name.to_lowercase());
        let is_kind = named
            .words
            .split(' ')
            .any(|w| w == "track" || is_instrument(w));
        let is_there = named.is_one_track() && named.whose != Whose::Missing;
        if is_there && (is_kind || p.tracks.iter().any(is_whole)) {
            return Some(named);
        }
        rest = &rest[end..];
    }
    None
}

/// The track that a request about a sound is for: "…on the drums", and "make the drums …". The other words come back
/// with it. Anywhere else, an instrument is part of a description: "a warm bass".
pub fn without_track<'p, 'w>(p: &'p Project, words: &[&'w str]) -> (Vec<&'w str>, Named<'p>) {
    const VERBS: &[&str] = &[
        "make",
        "give",
        "fix",
        "tighten",
        "correct",
        "clean",
        "tidy",
        "straighten",
        "repair",
        "quantize",
        "quantise",
    ];
    for at in (1..words.len()).rev() {
        if PLACES.contains(&words[at]) {
            if let Some(named) = called(p, &words[at + 1..]) {
                return (words[..at].to_vec(), named);
            }
        }
    }
    if let [verb, rest @ ..] = words {
        if let Some((named, 0, end)) = mentioned(p, rest).filter(|_| VERBS.contains(verb)) {
            return ([&[*verb], &rest[end..]].concat(), named);
        }
    }
    (words.to_vec(), Named::NOBODY)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    Bare,
    Percent,
    Db,
    Bpm,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    pub value: f32,
    pub unit: Unit,
    /// "to 40": where a value ends up.
    is_goal: bool,
    /// "by 40": how far it goes.
    is_step: bool,
}

pub fn number(w: &str) -> Option<f32> {
    const NAMES: [&str; 17] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen",
    ];
    if let Some(n) = NAMES.iter().position(|name| *name == w) {
        return Some(n as f32);
    }
    // Not "inf" and "nan", which are numbers to Rust.
    let is_plain = w.ends_with(|c: char| c.is_ascii_digit());
    is_plain.then(|| w.parse().ok()).flatten()
}

/// How big a step is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Much {
    Little,
    Usual,
    Lot,
}

/// Where a value goes, or how far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    To(f32, Unit),
    By(f32, Unit),
    /// Up is 1 and down is -1.
    Step(f32, Much),
}

/// A request of which every word was understood.
#[derive(Clone, Debug, PartialEq)]
pub struct Said<'p> {
    pub thing: Option<Word>,
    pub deed: Option<Word>,
    pub number: Option<Number>,
    pub much: Much,
    pub track: Named<'p>,
    /// The verb that only carried the rest, or nothing.
    pub carrier: &'static str,
}

impl Said<'_> {
    /// `None` when it can be read in two ways, like "turn the bass down 40".
    pub fn way(&self) -> Option<Way> {
        let (sign, is_compared) = match self.deed {
            None => (0.0, false),
            Some(Up) => (1.0, false),
            Some(Down) => (-1.0, false),
            Some(More | Louder | Faster) => (1.0, true),
            Some(Less | Quieter | Slower) => (-1.0, true),
            _ => return None,
        };
        let Some(Number {
            value,
            unit,
            is_goal,
            is_step,
        }) = self.number
        else {
            return (sign != 0.0).then_some(Way::Step(sign, self.much));
        };
        // No tempo is that slow, and "20% louder" compares.
        let is_small = value < 30.0 && (is_compared || self.thing == Some(Tempo));
        if self.much != Much::Usual {
            None
        } else if is_goal || sign == 0.0 && !is_step {
            Some(Way::To(value, unit))
        } else if sign != 0.0 && value >= 0.0 && (is_step || unit == Unit::Db || is_small) {
            Some(Way::By(sign * value, unit))
        } else {
            None
        }
    }

    /// The number can only be how loud something is: "bass at 50".
    pub fn is_level(&self) -> bool {
        self.number.is_some_and(|n| match n.unit {
            Unit::Percent => true,
            Unit::Bare | Unit::Db => n.is_goal,
            Unit::Bpm => false,
        })
    }

    /// There is no amount in it.
    pub fn is_plain(&self) -> bool {
        self.number.is_none() && self.much == Much::Usual
    }
}

/// `None` when there is a word in it that is not known, or two that do not go together.
pub fn read<'p>(p: &'p Project, words: &[&str]) -> Option<Said<'p>> {
    let mut words = words.to_vec();
    let track = take_track(p, &mut words);
    let much = take_much(&mut words);
    let number = take_number(&mut words)?;
    words.retain(|w| !FILLERS.contains(w));
    let mut rest = words.as_slice();
    let mut carrier = "";
    match rest {
        // "Add reverb" is an effect, and "add more reverb" a step.
        ["add", "more", ..]
        | ["play", "louder" | "quieter" | "softer" | "faster" | "slower", ..] => rest = &rest[1..],
        [verb, after @ ..] => {
            if let Some(verb) = CARRIERS.iter().find(|c| *c == verb) {
                (carrier, rest) = (verb, after);
            }
        }
        [] => {}
    }
    let mut said = Said {
        thing: None,
        deed: None,
        number,
        much,
        track,
        carrier,
    };
    while let [first, after @ ..] = rest {
        let (word, after) = match (*first, after) {
            ("slow", ["down", after @ ..]) => (Slower, after),
            ("to", [side @ ("left" | "right" | "centre" | "center" | "middle"), after @ ..]) => {
                (word(side)?, after)
            }
            (w, after) => (word(w)?, after),
        };
        rest = after;
        let place = match word.is_thing() {
            true => &mut said.thing,
            false => &mut said.deed,
        };
        *place = Some(match (*place, word) {
            (None, word) => word,
            // The main volume is one thing.
            (Some(Main), Volume) | (Some(Volume), Main) => Main,
            (Some(Solo), Off | Stop) | (Some(Off | Stop), Solo) => Unsolo,
            (Some(Mute), Off) | (Some(Off), Mute) => Unmute,
            (Some(deed @ (Solo | Mute)), On) | (Some(On), deed @ (Solo | Mute)) => deed,
            _ => return None,
        });
    }
    Some(said)
}

/// Take the words for a track out, with the "on" before them.
fn take_track<'p>(p: &'p Project, words: &mut Vec<&str>) -> Named<'p> {
    let Some((named, start, end)) = mentioned(p, words) else {
        return Named::NOBODY;
    };
    // "Turn on the drums" switches them on. "Turn the reverb up on the drums" says where.
    let is_place = match &words[..start] {
        [.., verb, "on"] if CARRIERS.contains(verb) => false,
        [.., place] => PLACES.contains(place),
        [] => false,
    };
    words.drain(start - usize::from(is_place)..end);
    named
}

fn take_much(words: &mut Vec<&str>) -> Much {
    const SAID: &[(&[&str], Much)] = &[
        (&["a", "little", "bit"], Much::Little),
        (&["a", "bit"], Much::Little),
        (&["a", "little"], Much::Little),
        (&["a", "touch"], Much::Little),
        (&["slightly"], Much::Little),
        (&["little"], Much::Little),
        (&["a", "lot"], Much::Lot),
        (&["much"], Much::Lot),
        (&["way"], Much::Lot),
    ];
    for (said, much) in SAID {
        if let Some(at) = words.windows(said.len()).position(|w| w == *said) {
            words.drain(at..at + said.len());
            return *much;
        }
    }
    Much::Usual
}

/// `None` when there are two of them.
fn take_number(words: &mut Vec<&str>) -> Option<Option<Number>> {
    // "Hard left" is all the way.
    if let Some(at) = words.iter().position(|w| *w == "hard") {
        if matches!(words.get(at + 1), Some(&("left" | "right"))) {
            words[at] = "100";
        }
    }
    let Some(at) = words.iter().position(|w| number(w).is_some()) else {
        return Some(None);
    };
    let value = number(words[at])?;
    let (unit, end) = match words.get(at + 1) {
        Some(&("%" | "percent")) => (Unit::Percent, at + 2),
        Some(&("db" | "decibels" | "decibel")) => (Unit::Db, at + 2),
        Some(&"bpm") => (Unit::Bpm, at + 2),
        _ => (Unit::Bare, at + 1),
    };
    let before = at.checked_sub(1).map(|i| words[i]);
    let (is_goal, is_step) = (matches!(before, Some("to" | "at")), before == Some("by"));
    words.drain(at - usize::from(is_goal || is_step)..end);
    if words.iter().any(|w| number(w).is_some()) {
        return None;
    }
    Some(Some(Number {
        value,
        unit,
        is_goal,
        is_step,
    }))
}

/// "Loop bars 1 to 4", "loop bar 3" and "loop the first four bars", as the first and the last of them.
pub fn bars(words: &[&str]) -> Option<(f32, f32)> {
    let said: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !FILLERS.contains(w) && !matches!(*w, "from" | "set" | "between"))
        .map(|w| match w {
            "bars" | "measure" | "measures" => "bar",
            "until" | "till" | "through" => "to",
            "cycle" | "repeat" => "loop",
            _ => w,
        })
        .collect();
    match said.as_slice() {
        ["loop", "bar", a, "to", b]
        | ["loop", "bar", a, "to", "bar", b]
        | ["loop", "to", "bar", a, "to", b]
        | ["loop", a, "to", b] => Some((number(a)?, number(b)?)),
        ["loop", "bar", a] => Some((number(a)?, number(a)?)),
        ["loop", "first", n, "bar"] => Some((1.0, number(n)?)),
        ["loop", "first", "bar"] => Some((1.0, 1.0)),
        _ => None,
    }
}

/// "Undo that" and "undo the last change", but not "undo the mute".
pub fn is_the_last(words: &[&str]) -> bool {
    const LAST: &[&str] = &[
        "it", "that", "this", "the", "my", "last", "change", "step", "edit", "one", "thing",
    ];
    words.iter().all(|w| LAST.contains(w))
}
