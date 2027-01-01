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

/// How much of it: so many times the usual amount, so much more than there is, or the usual amount where that is more.
#[derive(Clone, Copy)]
enum Much {
    Times(f32),
    By(f32),
    Add(f32),
}
use Much::*;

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
    (&["treble", "highs"], &[Bands(0.0, 0.0, 0.4)]),
    (&["mids"], &[Bands(0.0, 0.4, 0.0)]),
    (&["lows"], &[Bands(0.4, 0.0, 0.0)]),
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
    "just", "old", "nice", "for", "through", "track",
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

/// What a request wants of the pedalboard.
pub struct Wanted {
    asked: Vec<(Ask, Much)>,
    missed: Vec<String>,
}

/// Whether a word describes an effect or how much of it, alone or in one of the [`WORDS`].
pub fn knows(word: &str) -> bool {
    describes(word) || [LITTLE, LOT, NONE].iter().any(|all| all.contains(&word))
}

/// Whether a word is part of what an effect is called.
pub fn describes(word: &str) -> bool {
    let mut names = WORDS.iter().flat_map(|(names, _)| *names);
    compared(word).is_some() || names.any(|name| name.split(' ').any(|part| part == word))
}

/// "Fatter", "wider" and "dirtier" are more of what they come from.
fn compared(word: &str) -> Option<&'static str> {
    let stem = word.strip_suffix("er")?;
    let mut names = WORDS.iter().flat_map(|(names, _)| names.iter().copied());
    names.find(|name| {
        let letters = name.as_bytes();
        let is_doubled = stem
            .strip_prefix(name)
            .is_some_and(|rest| rest.as_bytes() == [letters[letters.len() - 1]]);
        let is_y = name
            .strip_suffix('y')
            .is_some_and(|rest| stem.strip_suffix('i') == Some(rest));
        *name == stem || is_doubled || is_y || name.strip_suffix('e') == Some(stem)
    })
}

/// Read a request. `None` when it is about something else.
pub fn wanted(request: &str) -> Option<Wanted> {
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
    // Without saying that it wants an effect, it has to be understood as a whole. One word may be a question, but
    // not "fatter".
    let is_clear = words.len() > 1 || words.iter().any(|w| compared(w).is_some());
    let is_whole = !asked.is_empty() && missed.is_empty() && is_clear;
    (surely || is_whole).then_some(Wanted { asked, missed })
}

impl Wanted {
    /// Put it onto a sound. What it does not mention stays as it is. `None` when not one word of it is known.
    pub fn onto(self, patch: &Patch) -> Option<Built> {
        if self.asked.is_empty() {
            return None;
        }
        let before = units(patch);
        let mut patch = patch.clone();
        for (ask, much) in self.asked {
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
        Some(Built {
            patch,
            units: now,
            gone,
            missed: self.missed,
        })
    }
}

/// Everything that was asked for, with how much of it.
fn read(words: &[String]) -> (Vec<(Ask, Much)>, Vec<String>) {
    let (mut asked, mut missed) = (vec![], vec![]);
    // "Remove the echo and the reverb" is about both, and "no echo and reverb" is not.
    let mut usual = Times(1.0);
    let mut much = usual;
    let mut i = 0;
    while i < words.len() {
        let word = words[i].as_str();
        // It is a pedal too.
        if word == "boost" && is_band_next(&words[i + 1..]) {
            much = By(0.1);
            i += 1;
            continue;
        }
        if let Some((asks, taken)) = longest(&words[i..]) {
            asked.extend(asks.iter().map(|ask| (*ask, much)));
            much = usual;
            i += taken;
            continue;
        }
        i += 1;
        let times = match much {
            Times(times) | Add(times) => times,
            By(_) => 0.0,
        };
        if let Some((asks, _)) = compared(word).and_then(|name| longest(&[name.to_owned()])) {
            asked.extend(asks.iter().map(|ask| (*ask, By(0.1 * times))));
            much = usual;
            continue;
        }
        let some = |times| match usual {
            Add(_) => Add(times),
            _ => Times(times),
        };
        much = match word {
            "remove" | "without" => {
                usual = Times(0.0);
                usual
            }
            "add" | "give" | "put" => {
                usual = Add(1.0);
                usual
            }
            "with" | "make" => {
                usual = Times(1.0);
                usual
            }
            "more" if times > 0.0 => By(0.1 * times),
            "less" if times > 0.0 => By(-0.1 * times),
            // "No more echo".
            "no" | "more" => Times(0.0),
            "cut" if is_band_next(&words[i..]) => By(-0.1),
            w if LITTLE.contains(&w) => some(0.5),
            w if LOT.contains(&w) => some(1.5),
            w => {
                if !FILLING.contains(&w) {
                    missed.push(w.to_owned());
                }
                much
            }
        };
    }
    (asked, missed)
}

/// "Boost the treble" is about the treble.
fn is_band_next(words: &[String]) -> bool {
    let next = words.iter().find(|w| !FILLING.contains(&w.as_str()));
    let known = next.and_then(|w| longest(std::slice::from_ref(w)));
    matches!(known, Some(([Bands(..)], _)))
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
fn put(patch: &mut Patch, ask: Ask, much: Much) {
    let Patch {
        dirt,
        shape,
        motion,
        bypass,
        macros,
        ..
    } = patch;
    // From what is heard of it now, which is nothing when another kind is in its place.
    let share = |usual: f32, is_there: bool, now: f32| {
        let amount = match much {
            Times(times) => usual * times,
            // Whoever adds some wants to hear more than before.
            Add(times) if is_there && now >= usual * times => now + 0.1 * times,
            Add(times) => usual * times,
            By(step) if is_there && now > 0.0 => now + step,
            By(step) if step > 0.0 => usual,
            By(_) => 0.0,
        };
        amount.clamp(0.0, 1.0)
    };
    // Less of something else than there is.
    let is_idle = |is_there: bool| matches!(much, By(step) if step < 0.0) && !is_there;
    // A tone cannot be darker than dark.
    let much_of_it = match much {
        Times(times) | Add(times) => Times(times.min(1.0)),
        step => step,
    };
    match ask {
        Dirt(kind, amount) => {
            let is_there = dirt.kind == kind && !bypass.dirt;
            match share(amount, is_there, dirt.amount) {
                _ if is_idle(is_there) => {}
                0.0 => dirt.kind = DirtKind::None,
                amount => {
                    (dirt.kind, dirt.amount) = (kind, amount);
                    bypass.dirt = false;
                }
            }
        }
        Motion(kind, depth) => {
            let is_there = *motion == kind && !bypass.motion;
            match share(depth, is_there, macros[MOTION]) {
                _ if is_idle(is_there) => {}
                0.0 => *motion = MotionKind::None,
                depth => {
                    (*motion, macros[MOTION]) = (kind, depth);
                    bypass.motion = false;
                }
            }
        }
        Echo(kind, amount) => {
            let is_there = kind.is_none_or(|kind| kind == shape.echo_kind) && !bypass.echo;
            if !is_idle(is_there) {
                shape.echo_kind = kind.unwrap_or(shape.echo_kind);
                macros[ECHO] = share(amount, is_there, macros[ECHO]);
                bypass.echo = false;
            }
        }
        Space(kind, amount) => {
            let is_there = kind.is_none_or(|kind| kind == shape.space_kind) && !bypass.space;
            if !is_idle(is_there) {
                shape.space_kind = kind.unwrap_or(shape.space_kind);
                macros[SPACE] = share(amount, is_there, macros[SPACE]);
                bypass.space = false;
            }
        }
        Room(amount) => {
            shape.room = share(amount, !bypass.space, shape.room);
            bypass.space = false;
        }
        Amp(kind, drive) => {
            let is_there = shape.amp == kind && !bypass.amp;
            match share(drive, is_there, macros[DRIVE]) {
                _ if is_idle(is_there) => {}
                0.0 => shape.amp = AmpKind::None,
                drive => {
                    (shape.amp, macros[DRIVE]) = (kind, drive);
                    shape.cab = CabKind::Matched;
                    bypass.amp = false;
                }
            }
        }
        Levelled(kind, amount) => {
            shape.squash = share(amount, !bypass.leveler, shape.squash);
            shape.comp = kind;
            bypass.leveler = false;
        }
        Gate(amount) => shape.gate = share(amount, true, shape.gate),
        Width(width) => shape.width = toward(width, 0.5, shape.width, much_of_it).clamp(0.0, 1.0),
        Tone(tone) => macros[TONE] = toward(tone, 0.5, macros[TONE], much_of_it).clamp(0.0, 1.0),
        Bands(low, mid, high) => {
            let much = match much {
                By(step) => By(2.0 * step),
                much => much,
            };
            let set = |band: &mut f32, by: f32| {
                if by != 0.0 {
                    *band = toward(by, 0.0, *band, much).clamp(-1.0, 1.0);
                }
            };
            set(&mut shape.low, low);
            set(&mut shape.mid, mid);
            set(&mut shape.high, high);
            bypass.amp = false;
        }
    }
}

/// For what has a middle: from there toward `to`, or a step in that direction from where it is.
fn toward(to: f32, middle: f32, now: f32, much: Much) -> f32 {
    match much {
        Times(times) | Add(times) => middle + (to - middle) * times,
        By(step) => now + step * (to - middle).signum(),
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
    unit(!bypass.leveler, "Leveller".into(), shape.squash);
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
