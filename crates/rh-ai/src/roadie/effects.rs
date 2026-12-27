//! "Warm tape echo with a little spring reverb": build an effect from a description, out of the units on the
//! pedalboard. What comes out is an ordinary sound, so every part of it can be changed there afterwards.
//!
//! No language model: [`WORDS`] is all it knows, and it says which words it did not. To teach it an effect, add a
//! line there.

use rh_model::*;

/// What a few words ask for. Amounts are 0..=1, and a "little" or a "lot" before them changes them.
#[derive(Clone, Copy)]
enum Ask {
    Dirt(DirtKind, f32),
    Motion(MotionKind, f32),
    /// Without a kind, the one that is there.
    Echo(Option<EchoKind>, f32),
    Space(Option<SpaceKind>, f32),
    Room(f32),
    Amp(AmpKind, f32),
    Levelled(CompKind, f32),
    Gate(f32),
    Width(f32),
    /// Low, middle and high: -1 cuts, 1 boosts.
    Bands(f32, f32, f32),
    /// The Tone macro: 0 dark, 1 bright. It is a filter in the voice, so it also darkens what has no treble to cut.
    Tone(f32),
}
use Ask::*;

/// The longest words that fit are taken first, so "tape echo" is not a tape machine and an echo.
#[rustfmt::skip]
const WORDS: &[(&[&str], &[Ask])] = &[
    // Dirt
    (&["overdrive", "overdriven", "crunch", "crunchy", "dirty", "gritty"], &[Dirt(DirtKind::Overdrive, 0.5)]),
    (&["distortion", "distorted"], &[Dirt(DirtKind::Distortion, 0.6)]),
    (&["fuzz", "fuzzy"], &[Dirt(DirtKind::Fuzz, 0.6)]),
    (&["octave fuzz"], &[Dirt(DirtKind::OctaveFuzz, 0.6)]),
    (&["boost", "boosted"], &[Dirt(DirtKind::Boost, 0.5)]),
    // Motion
    (&["chorus"], &[Motion(MotionKind::Chorus, 0.45)]),
    (&["tremolo"], &[Motion(MotionKind::Tremolo, 0.5)]),
    (&["autopan", "auto pan", "panning"], &[Motion(MotionKind::AutoPan, 0.5)]),
    (&["phaser", "phasing"], &[Motion(MotionKind::Phaser, 0.5)]),
    (&["flanger", "flanging", "jet"], &[Motion(MotionKind::Flanger, 0.5)]),
    (&["vibrato", "wobble", "wobbly", "warble"], &[Motion(MotionKind::Vibrato, 0.35)]),
    (&["wah", "auto wah", "funky"], &[Motion(MotionKind::Wah, 0.55)]),
    (&["rotary", "rotary speaker", "rotating speaker"], &[Motion(MotionKind::Rotary, 0.6)]),
    // Echo
    (&["echo", "echoes", "delay", "repeats"], &[Echo(None, 0.4)]),
    (&["tape echo", "tape delay"], &[Echo(Some(EchoKind::Tape), 0.4)]),
    (&["analog echo", "analog delay", "analogue echo", "analogue delay"], &[Echo(Some(EchoKind::Analog), 0.4)]),
    (&["digital echo", "digital delay"], &[Echo(Some(EchoKind::Digital), 0.4)]),
    (&["reverse echo", "reverse delay", "backwards echo", "reversed"], &[Echo(Some(EchoKind::Reverse), 0.45)]),
    // Space
    (&["reverb", "space"], &[Space(None, 0.4)]),
    (&["spring", "spring reverb"], &[Space(Some(SpaceKind::Spring), 0.45)]),
    (&["plate", "plate reverb"], &[Space(Some(SpaceKind::Plate), 0.45)]),
    (&["hall", "hall reverb", "church", "cathedral"], &[Space(Some(SpaceKind::Hall), 0.6)]),
    (&["shimmer", "shimmer reverb"], &[Space(Some(SpaceKind::Shimmer), 0.65)]),
    (&["room", "room reverb"], &[Room(0.5)]),
    // Tone and dynamics
    (&["warm"], &[Tone(0.4), Bands(0.2, 0.0, -0.3)]),
    (&["dark", "muffled"], &[Tone(0.25), Bands(0.1, 0.0, -0.6)]),
    (&["bright", "crisp"], &[Tone(0.7), Bands(0.0, 0.0, 0.4)]),
    (&["thin"], &[Bands(-0.6, 0.0, 0.1)]),
    (&["fat", "thick"], &[Bands(0.4, 0.15, 0.0)]),
    (&["compressed", "compression", "compressor", "squashed"], &[Levelled(CompKind::Optical, 0.5)]),
    (&["punchy"], &[Levelled(CompKind::Fet, 0.45)]),
    (&["gate", "gated"], &[Gate(0.35)]),
    (&["wide", "stereo"], &[Width(0.8)]),
    (&["mono", "narrow"], &[Width(0.0)]),
    // Whole characters
    (&["radio", "old radio", "telephone", "phone"], &[Amp(AmpKind::Radio, 0.4), Bands(-0.8, 0.0, 0.0)]),
    (&["tape", "cassette", "old tape"], &[Amp(AmpKind::Tape, 0.4)]),
    (&["lofi", "lo fi"], &[Amp(AmpKind::Tape, 0.45), Motion(MotionKind::Vibrato, 0.25), Tone(0.35), Bands(0.0, 0.0, -0.4)]),
    (&["underwater"], &[Motion(MotionKind::Chorus, 0.6), Space(Some(SpaceKind::Hall), 0.4), Tone(0.1), Bands(0.3, -0.4, -1.0)]),
    (&["dreamy"], &[Motion(MotionKind::Chorus, 0.4), Echo(Some(EchoKind::Tape), 0.3), Space(Some(SpaceKind::Hall), 0.55)]),
    (&["ambient", "spacey"], &[Echo(Some(EchoKind::Digital), 0.35), Space(Some(SpaceKind::Shimmer), 0.6)]),
    (&["stadium", "arena"], &[Echo(Some(EchoKind::Digital), 0.25), Space(Some(SpaceKind::Hall), 0.6)]),
    (&["psychedelic", "trippy"], &[Motion(MotionKind::Phaser, 0.6), Echo(Some(EchoKind::Reverse), 0.35)]),
    (&["surf"], &[Motion(MotionKind::Tremolo, 0.4), Space(Some(SpaceKind::Spring), 0.6)]),
    (&["metal"], &[Dirt(DirtKind::Distortion, 0.8), Gate(0.3)]),
];

const LITTLE: &[&str] = &[
    "little", "bit", "slight", "slightly", "subtle", "light", "soft", "gentle", "touch", "hint",
    "some",
];
const LOT: &[&str] = &[
    "lot", "lots", "heavy", "huge", "big", "very", "much", "strong", "massive", "deep", "loads",
];
const NONE: &[&str] = &["no", "without", "remove"];
/// Say nothing about the sound.
const FILLING: &[&str] = &[
    "a", "an", "the", "of", "with", "and", "in", "it", "is", "this", "that", "my", "me", "like",
    "sound", "sounds", "sounding", "effect", "effects", "plugin", "pedal", "pedals", "make",
    "build", "create", "design", "add", "give", "put", "on", "to", "please", "then", "into",
    "just", "more", "old", "nice", "for", "through", "track",
];

/// Requests that begin like this can only mean an effect.
const BUILD: &[&str] = &[
    "effect",
    "build",
    "design",
    "create an effect",
    "make an effect",
    "make a plugin",
    "create a plugin",
];

/// Positions of the macros in a sound.
const TONE: usize = 0;
const DRIVE: usize = 1;
const MOTION: usize = 2;
const SPACE: usize = 3;
const ECHO: usize = 4;

/// An effect that was built.
pub struct Built {
    pub patch: Patch,
    /// What is new or different, in the order the sound passes through it.
    pub units: Vec<String>,
    /// What was heard before and is gone.
    pub gone: Vec<String>,
    /// Words that said nothing to Roadie.
    pub missed: Vec<String>,
}

/// What came of a request.
pub enum Outcome {
    Built(Box<Built>),
    /// It wants an effect, and not one word of it is known.
    Unknown,
    /// It is about something else.
    NotAnEffect,
}

/// Read a request, and put what it asks for onto `patch`. What it does not mention stays as it is.
pub fn build(request: &str, patch: &Patch) -> Outcome {
    let surely = BUILD.iter().any(|start| {
        let rest = request.strip_prefix(start);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ':']))
    });
    let words: Vec<String> = request
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect();
    let (asked, missed) = read(&words);
    if asked.is_empty() {
        return if surely {
            Outcome::Unknown
        } else {
            Outcome::NotAnEffect
        };
    }
    // Without saying that it wants an effect, it has to be understood as a whole. One word may be a question.
    if !surely && (!missed.is_empty() || words.len() < 2 || request.contains('?')) {
        return Outcome::NotAnEffect;
    }
    let before = units(patch);
    let mut patch = patch.clone();
    for (ask, much) in asked {
        put(&mut patch, ask, much);
    }
    let mut now = units(&patch);
    // The name without its amount.
    let name = |unit: &String| {
        let end = unit.find(|c: char| c.is_ascii_digit() || "+-".contains(c));
        unit[..end.unwrap_or(unit.len())].trim_end().to_owned()
    };
    let is_gone = |old: &&String| !now.iter().any(|new| name(new) == name(old));
    let gone = before.iter().filter(is_gone).map(name).collect();
    now.retain(|unit| !before.contains(unit));
    Outcome::Built(Box::new(Built {
        patch,
        units: now,
        gone,
        missed,
    }))
}

/// Everything that was asked for, with how much of it: 1 is the usual amount and 0 none at all.
fn read(words: &[String]) -> (Vec<(Ask, f32)>, Vec<String>) {
    let (mut asked, mut missed) = (vec![], vec![]);
    let mut much = 1.0;
    let mut i = 0;
    while i < words.len() {
        let word = words[i].as_str();
        if let Some((asks, taken)) = longest(&words[i..]) {
            asked.extend(asks.iter().map(|ask| (*ask, much)));
            much = 1.0;
            i += taken;
            continue;
        }
        match word {
            w if LITTLE.contains(&w) => much = 0.5,
            w if LOT.contains(&w) => much = 1.5,
            w if NONE.contains(&w) => much = 0.0,
            w if FILLING.contains(&w) => {}
            _ => missed.push(word.to_owned()),
        }
        i += 1;
    }
    (asked, missed)
}

/// The entry with the most words that stands at the beginning of these.
fn longest(words: &[String]) -> Option<(&'static [Ask], usize)> {
    let mut best: Option<(&'static [Ask], usize)> = None;
    for (names, asks) in WORDS {
        for name in *names {
            let count = name.split(' ').count();
            let fits = count <= words.len() && name.split(' ').zip(words).all(|(a, b)| a == b);
            if fits && best.is_none_or(|b| count > b.1) {
                best = Some((asks, count));
            }
        }
    }
    best
}

/// Set one unit and switch it on, because whoever asks for it wants to hear it.
fn put(patch: &mut Patch, ask: Ask, much: f32) {
    let share = |amount: f32| (amount * much).clamp(0.0, 1.0);
    let Patch {
        dirt,
        shape,
        motion,
        bypass,
        macros,
        ..
    } = patch;
    match ask {
        Dirt(kind, amount) if much > 0.0 => {
            (dirt.kind, dirt.amount) = (kind, share(amount));
            bypass.dirt = false;
        }
        Dirt(..) => dirt.kind = DirtKind::None,
        Motion(kind, depth) if much > 0.0 => {
            (*motion, macros[MOTION]) = (kind, share(depth));
            bypass.motion = false;
        }
        Motion(..) => *motion = MotionKind::None,
        Echo(kind, amount) => {
            shape.echo_kind = kind.unwrap_or(shape.echo_kind);
            macros[ECHO] = share(amount);
            bypass.echo = false;
        }
        Space(kind, amount) => {
            shape.space_kind = kind.unwrap_or(shape.space_kind);
            macros[SPACE] = share(amount);
            bypass.space = false;
        }
        Room(amount) => {
            shape.room = share(amount);
            bypass.space = false;
        }
        Amp(kind, drive) if much > 0.0 => {
            (shape.amp, macros[DRIVE]) = (kind, share(drive));
            shape.cab = CabKind::Matched;
            bypass.amp = false;
        }
        Amp(..) => shape.amp = AmpKind::None,
        Levelled(kind, amount) => {
            (shape.comp, shape.squash) = (kind, share(amount));
            bypass.leveler = false;
        }
        Gate(amount) => shape.gate = share(amount),
        Width(width) => shape.width = 0.5 + (width - 0.5) * much.min(1.0),
        Tone(tone) => macros[TONE] = 0.5 + (tone - 0.5) * much.min(1.0),
        Bands(low, mid, high) => {
            let set = |band: &mut f32, by: f32| {
                if by != 0.0 {
                    *band = (by * much).clamp(-1.0, 1.0);
                }
            };
            set(&mut shape.low, low);
            set(&mut shape.mid, mid);
            set(&mut shape.high, high);
            bypass.amp = false;
        }
    }
}

/// The units that are heard, by the names they have on the pedalboard.
fn units(patch: &Patch) -> Vec<String> {
    let Patch {
        dirt,
        shape,
        motion,
        bypass,
        macros,
        ..
    } = patch;
    let mut out = vec![];
    let mut unit = |heard: bool, name: String, amount: f32| {
        if heard && amount > 0.005 {
            out.push(format!("{name} {:.0}%", amount * 100.0));
        }
    };
    unit(true, "Gate".into(), shape.gate);
    unit(!bypass.leveler, "Leveler".into(), shape.squash);
    unit(
        !bypass.dirt && dirt.kind != DirtKind::None,
        words(dirt.kind),
        dirt.amount,
    );
    unit(
        !bypass.amp && shape.amp != AmpKind::None,
        format!("{} amp", words(shape.amp)),
        macros[DRIVE],
    );
    unit(
        !bypass.motion && *motion != MotionKind::None,
        words(*motion),
        macros[MOTION],
    );
    unit(
        !bypass.echo,
        format!("{} echo", words(shape.echo_kind)),
        macros[ECHO],
    );
    unit(
        !bypass.space,
        format!("{} space", words(shape.space_kind)),
        macros[SPACE],
    );
    unit(!bypass.space, "Room".into(), shape.room);
    if !bypass.amp && [shape.low, shape.mid, shape.high] != [0.0; 3] {
        let [low, mid, high] = [shape.low, shape.mid, shape.high].map(|band| band * 12.0);
        out.push(format!(
            "Low {low:+.0} dB, mid {mid:+.0} dB, high {high:+.0} dB"
        ));
    }
    out.insert(0, format!("Tone {:.0}%", macros[TONE] * 100.0));
    out
}

/// `OctaveFuzz` as "Octave fuzz".
fn words(kind: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for c in format!("{kind:?}").chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}
