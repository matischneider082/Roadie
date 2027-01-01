//! The reference on the Play screen. Compute only on selection changes, never in the audio callback.
mod voicing;
pub use voicing::{shapes, Shape};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Chord,
    Scale,
    Mode,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Selection {
    pub kind: Kind,
    pub root: u8,
    pub index: usize,
    pub inversion: usize,
    pub shape: usize,
}

#[derive(Debug, Serialize)]
pub struct Tone {
    pub pitch: u8,
    pub name: String,
    pub degree: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Link {
    pub label: String,
    /// What this chord does, in a few plain words.
    pub why: String,
    /// The same as a sentence, with the terms that musicians have for it.
    pub about: String,
    pub target: Selection,
}

#[derive(Debug, Serialize)]
pub struct Lesson {
    pub roots: [&'static str; 12],
    pub options: Vec<&'static str>,
    pub title: String,
    pub tip: String,
    pub tones: Vec<Tone>,
    pub links: Vec<Link>,
    pub inversions: Vec<String>,
    pub shapes: Vec<Shape>,
    pub open: [u8; 6],
    pub preview: Vec<u8>,
    /// What one hand plays on the keys, as it sounds, from the lowest note up.
    pub hand: Vec<u8>,
    pub frets: [u8; 13],
}

struct Pattern {
    name: &'static str,
    symbol: &'static str,
    degrees: &'static str,
    tip: &'static str,
}

const fn pattern(
    name: &'static str,
    symbol: &'static str,
    degrees: &'static str,
    tip: &'static str,
) -> Pattern {
    Pattern {
        name,
        symbol,
        degrees,
        tip,
    }
}

const CHORDS: &[Pattern] = &[
    pattern(
        "Major",
        "",
        "1 3 5",
        "Listen for the bright third between the root and fifth.",
    ),
    pattern(
        "Minor",
        "m",
        "1 b3 5",
        "Lower the major third by a semitone for a darker sound.",
    ),
    pattern(
        "Dominant 7",
        "7",
        "1 3 5 b7",
        "Try resolving a fifth down. The third and flat seventh pull toward the next chord.",
    ),
    pattern(
        "Major 7",
        "maj7",
        "1 3 5 7",
        "Hear how the seventh sits a semitone below the octave.",
    ),
    pattern(
        "Minor 7",
        "m7",
        "1 b3 5 b7",
        "A soft minor sound. Try it on the second degree of a major key.",
    ),
    pattern(
        "Power chord",
        "5",
        "1 5",
        "No third. This leaves room for either a major or a minor melody.",
    ),
    pattern(
        "Suspended 2",
        "sus2",
        "1 2 5",
        "Resolve the second up to a third.",
    ),
    pattern(
        "Suspended 4",
        "sus4",
        "1 4 5",
        "Resolve the fourth down to a third.",
    ),
    pattern(
        "Diminished",
        "dim",
        "1 b3 b5",
        "Try sliding the root up a semitone into a major chord.",
    ),
    pattern(
        "Augmented",
        "aug",
        "1 3 #5",
        "Raise the fifth of a major triad to build tension.",
    ),
    pattern("Major 6", "6", "1 3 5 6", "A mellow ending in a major key."),
    pattern(
        "Minor 6",
        "m6",
        "1 b3 5 6",
        "A natural sixth brings out the Dorian colour.",
    ),
    pattern(
        "Half diminished",
        "m7b5",
        "1 b3 b5 b7",
        "Try this before the dominant in a minor key.",
    ),
    pattern(
        "Diminished 7",
        "dim7",
        "1 b3 b5 bb7",
        "Every step is a minor third. Move three frets to find the same notes.",
    ),
    pattern(
        "Add 9",
        "add9",
        "1 3 5 9",
        "A major triad with the second an octave up. No seventh.",
    ),
    pattern(
        "Minor add 9",
        "madd9",
        "1 b3 5 9",
        "Listen for the semitone between the ninth and the minor third across octaves.",
    ),
    pattern(
        "Dominant 9",
        "9",
        "1 3 5 b7 9",
        "Add a ninth above a dominant seventh for a blues turnaround.",
    ),
    pattern(
        "Major 9",
        "maj9",
        "1 3 5 7 9",
        "Keep the ninth ringing over the major seventh.",
    ),
    pattern(
        "Minor 9",
        "m9",
        "1 b3 5 b7 9",
        "A minor seventh with one more note, a tone above the octave.",
    ),
    pattern(
        "Dominant 7 sus4",
        "7sus4",
        "1 4 5 b7",
        "Move the fourth down a semitone to hear the dominant seventh.",
    ),
    pattern(
        "Minor major 7",
        "mMaj7",
        "1 b3 5 7",
        "Hold the minor third while the seventh rises toward the root.",
    ),
];

const MODES: &[Pattern] = &[
    pattern(
        "Ionian",
        "",
        "1 2 3 4 5 6 7",
        "The major scale. Resolve the seventh up to the root.",
    ),
    pattern(
        "Dorian",
        "",
        "1 2 b3 4 5 6 b7",
        "Play the natural sixth over a minor chord.",
    ),
    pattern(
        "Phrygian",
        "",
        "1 b2 b3 4 5 b6 b7",
        "Slide the flat second down to the root.",
    ),
    pattern(
        "Lydian",
        "",
        "1 2 3 #4 5 6 7",
        "Hold the raised fourth over a major chord.",
    ),
    pattern(
        "Mixolydian",
        "",
        "1 2 3 4 5 6 b7",
        "Lean on the flat seventh over a dominant chord.",
    ),
    pattern(
        "Aeolian",
        "",
        "1 2 b3 4 5 b6 b7",
        "Natural minor. Compare the flat sixth with Dorian.",
    ),
    pattern(
        "Locrian",
        "",
        "1 b2 b3 4 b5 b6 b7",
        "Try the flat fifth over a half-diminished chord.",
    ),
];
const SCALES: &[Pattern] = &[
    pattern("Major", "", MODES[0].degrees, MODES[0].tip),
    pattern("Natural minor", "", MODES[5].degrees, MODES[5].tip),
    pattern(
        "Major pentatonic",
        "",
        "1 2 3 5 6",
        "Skip the fourth and seventh of major. Bend the second toward the third.",
    ),
    pattern(
        "Minor pentatonic",
        "",
        "1 b3 4 5 b7",
        "Start on the root and answer with a bend from the fourth to the fifth.",
    ),
    pattern(
        "Blues",
        "",
        "1 b3 4 b5 5 b7",
        "Slide through the flat fifth between the fourth and fifth.",
    ),
    pattern(
        "Harmonic minor",
        "",
        "1 2 b3 4 5 b6 7",
        "Hear the wide step between the flat sixth and the major seventh.",
    ),
    pattern(
        "Melodic minor",
        "",
        "1 2 b3 4 5 6 7",
        "Use the jazz form, with a natural sixth and seventh in both directions.",
    ),
    pattern(
        "Whole tone",
        "",
        "1 2 3 #4 #5 b7",
        "Move two frets at a time over an augmented chord.",
    ),
    pattern(
        "Major blues",
        "",
        "1 2 b3 3 5 6",
        "Slide from the minor third to the major third.",
    ),
];

const ROOTS: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];
const NATURAL: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const LETTERS: &[u8] = b"CDEFGAB";

// Use the degree to spell the note. In F major the fourth is Bb, in F# major the seventh is E#.
fn tones(root: u8, pattern: &Pattern) -> Vec<Tone> {
    let letter = LETTERS
        .iter()
        .position(|&c| c == ROOTS[root as usize].as_bytes()[0])
        .unwrap_or_default();
    pattern
        .degrees
        .split_whitespace()
        .map(|degree| {
            let step = (degree.as_bytes()[degree.len() - 1] - b'1') as usize % 7;
            let shift = match &degree[..degree.len() - 1] {
                "b" => 11,
                "bb" => 10,
                "#" => 1,
                _ => 0,
            };
            let pitch = (root + NATURAL[step] + shift) % 12;
            let i = (letter + step) % 7;
            let accidental = match (pitch + 12 - NATURAL[i]) % 12 {
                0 => "",
                1 => "#",
                2 => "##",
                10 => "bb",
                11 => "b",
                _ => "",
            };
            Tone {
                pitch,
                name: format!("{}{accidental}", LETTERS[i] as char),
                degree,
            }
        })
        .collect()
}

fn chord_link(root: u8, chord: &Pattern, (why, about): (String, String), name: &str) -> Link {
    let index = CHORDS
        .iter()
        .position(|p| p.symbol == chord.symbol)
        .unwrap_or_default();
    Link {
        label: format!("{name}{}", chord.symbol),
        why,
        about,
        target: Selection {
            root,
            index,
            ..Selection::default()
        },
    }
}

/// What a chord to try does: in a few words that need no lessons in harmony, and then in a sentence with the terms.
type Reason = (&'static str, &'static str);

const RELATIVE_MINOR: Reason = (
    "Close, but sadder",
    "The relative minor shares two of the three notes and sounds darker.",
);
const RELATIVE_MAJOR: Reason = (
    "Close, but brighter",
    "The relative major shares two of the three notes and sounds brighter.",
);
const LEADING_TONE: Reason = (
    "Add a dreamy note",
    "A leading tone sits a semitone below the root and pulls towards it.",
);
const FOURTH_FOR_THIRD: Reason = (
    "Leaves it hanging",
    "The third gives way to the fourth, so the chord is neither major nor minor and wants to move on.",
);
const MINOR_SEVENTH: Reason = (
    "Add a soft note",
    "A minor seventh on top makes the plain minor chord softer.",
);
const NINTH: Reason = (
    "Add an airy note",
    "The ninth is the second note of the scale, an octave higher. It adds air without changing the mood.",
);
const TRITONE: Reason = (
    "Pulls the same way",
    "Its root lies six frets away, and the notes that pull towards the next chord are the same.",
);
const WITH_THE_NINTH: Reason = ("One note fuller", "With the ninth the chord sounds fuller.");
const WITHOUT_THE_NINTH: Reason = ("One note leaner", "Without the ninth the chord is leaner.");
const OTHER_BASS: Reason = (
    "New lowest note",
    "The notes stay the same, only another one lies lowest.",
);
const WITHOUT_THE_SEVENTH: Reason = (
    "One note plainer",
    "Without the seventh the chord is plainer and pulls less.",
);
const DOMINANT_BELOW: Reason = (
    "New bass, pulls on",
    "Put the note a major third below under it, and the same notes become a dominant seventh chord.",
);
const DOMINANT_BESIDE: Reason = (
    "One note falls",
    "When one of its notes falls by a semitone, a diminished seventh becomes a dominant seventh chord.",
);
const THREE_FRETS_UP: Reason = (
    "Three frets higher",
    "Three frets up, a diminished chord keeps most of its notes.",
);
const FIFTH_FALLS: Reason = (
    "Comes to rest",
    "The raised fifth falls by a semitone, and the tension is gone.",
);
const MAJOR_THIRD: Reason = (
    "Settles, and bright",
    "A major third settles the open sound into a bright chord.",
);
const MINOR_THIRD: Reason = (
    "Settles, and dark",
    "A minor third settles the open sound into a dark chord.",
);
const FOURTH_FALLS: Reason = (
    "One note falls",
    "The fourth falls a semitone to the third, and the chord pulls on towards the next one.",
);
const PLAIN: Reason = (
    "Plain and simple",
    "Only root, third and fifth are left, which leaves more room for the melody.",
);
const BRIGHT_SIDE: Reason = (
    "Its brighter side",
    "The relative major with its sixth: nearly the same notes, seen from the bright side.",
);
const DARK_SIDE: Reason = (
    "Its darker side",
    "The relative minor with its seventh: nearly the same notes, seen from the dark side.",
);
const OTHER_TOP: Reason = (
    "Another colour",
    "The notes on top change the colour of the chord, not where it leads.",
);

fn substitutes(root: u8, chord: &Pattern) -> Vec<Link> {
    // These are options to audition in context, including a change of bass and a change of colour.
    let ideas: &[(u8, &str, Reason)] = match chord.symbol {
        "" => &[
            (9, "m", RELATIVE_MINOR),
            (0, "maj7", LEADING_TONE),
            (0, "sus4", FOURTH_FOR_THIRD),
        ],
        "m" => &[
            (3, "", RELATIVE_MAJOR),
            (0, "m7", MINOR_SEVENTH),
            (0, "madd9", NINTH),
        ],
        "7" => &[
            (6, "7", TRITONE),
            (0, "7sus4", FOURTH_FOR_THIRD),
            (0, "9", WITH_THE_NINTH),
        ],
        "9" => &[
            (6, "7", TRITONE),
            (0, "7sus4", FOURTH_FOR_THIRD),
            (0, "7", WITHOUT_THE_NINTH),
        ],
        "m7b5" => &[(3, "m6", OTHER_BASS), (0, "dim", WITHOUT_THE_SEVENTH)],
        "dim" => &[(8, "7", DOMINANT_BELOW), (3, "dim", THREE_FRETS_UP)],
        "dim7" => &[(8, "7", DOMINANT_BESIDE), (3, "dim", THREE_FRETS_UP)],
        "aug" => &[(4, "aug", OTHER_BASS), (0, "", FIFTH_FALLS)],
        "5" | "sus2" | "sus4" => &[(0, "", MAJOR_THIRD), (0, "m", MINOR_THIRD)],
        "7sus4" => &[(0, "7", FOURTH_FALLS), (0, "sus4", WITHOUT_THE_SEVENTH)],
        "m7" => &[(0, "m", PLAIN), (3, "6", BRIGHT_SIDE), (0, "m9", OTHER_TOP)],
        "m9" | "m6" | "madd9" | "mMaj7" => {
            &[(0, "m", PLAIN), (3, "6", BRIGHT_SIDE), (0, "m7", OTHER_TOP)]
        }
        "maj7" => &[(0, "", PLAIN), (9, "m7", DARK_SIDE), (0, "maj9", OTHER_TOP)],
        _ => &[(0, "", PLAIN), (9, "m7", DARK_SIDE), (0, "maj7", OTHER_TOP)],
    };
    ideas
        .iter()
        .filter_map(|&(offset, symbol, (why, about))| {
            let bass = (root + offset) % 12;
            let next = CHORDS.iter().find(|p| p.symbol == symbol)?;
            let reason = (why.into(), about.into());
            Some(chord_link(bass, next, reason, ROOTS[bass as usize]))
        })
        .collect()
}

/// A degree as one says it: "b3" is the flat 3rd.
fn degree_aloud(degree: &str) -> String {
    let number = degree.trim_start_matches(['b', '#']);
    let sign = match &degree[..degree.len() - number.len()] {
        "b" => "flat ",
        "bb" => "double flat ",
        "#" => "sharp ",
        _ => "",
    };
    match number {
        "1" => format!("{sign}root"),
        "2" => format!("{sign}2nd"),
        "3" => format!("{sign}3rd"),
        _ => format!("{sign}{number}th"),
    }
}

// Build triads from scale tones. With fewer than seven degrees there need not be one on every note.
fn chords_in(notes: &[Tone]) -> Vec<Link> {
    notes
        .iter()
        .filter_map(|tone| {
            let chord = CHORDS
                .iter()
                .filter(|p| matches!(p.symbol, "" | "m" | "dim" | "aug" | "sus2" | "sus4"))
                .find(|p| {
                    tones(tone.pitch, p)
                        .iter()
                        .all(|n| notes.iter().any(|t| t.pitch == n.pitch))
                })?;
            let why = format!("Degree {}", tone.degree);
            let about = format!(
                "This chord stands on the {} of the scale and uses only its notes.",
                degree_aloud(tone.degree)
            );
            Some(chord_link(tone.pitch, chord, (why, about), &tone.name))
        })
        .collect()
}

fn patterns(kind: Kind) -> &'static [Pattern] {
    match kind {
        Kind::Chord => CHORDS,
        Kind::Scale => SCALES,
        Kind::Mode => MODES,
    }
}

/// Match pitches across octaves, but check the actual bass of an inversion. No shape search here.
pub fn feedback(study: Selection, keys: &[u8], transpose: i8) -> String {
    let Some(&lowest) = keys.iter().min() else {
        return String::new();
    };
    let pitch = |key: u8| key.saturating_add_signed(transpose).min(127) % 12;
    let patterns = patterns(study.kind);
    let notes = tones(
        study.root % 12,
        patterns.get(study.index).unwrap_or(&patterns[0]),
    );
    let played = keys
        .iter()
        .map(|&key| pitch(key))
        .fold(0u16, |mask, p| mask | 1 << p);
    let wanted = notes.iter().fold(0u16, |mask, n| mask | 1 << n.pitch);
    let outside = played & !wanted;
    if outside != 0 {
        let extra = ROOTS[outside.trailing_zeros() as usize];
        return if study.kind == Kind::Chord {
            format!("Mute {extra} and let the other notes ring.")
        } else {
            format!("{extra} is outside this scale. Try a marked note.")
        };
    }
    if study.kind != Kind::Chord {
        return notes
            .iter()
            .filter(|n| played & (1 << n.pitch) != 0)
            .map(|n| format!("{} · degree {}", n.name, n.degree))
            .collect::<Vec<_>>()
            .join("    ");
    }
    if played != wanted {
        let missing = notes
            .iter()
            .filter(|n| played & (1 << n.pitch) == 0)
            .map(|n| n.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return format!("Let these notes ring too — {missing}");
    }
    let bass = notes.get(study.inversion).unwrap_or(&notes[0]);
    if pitch(lowest) != bass.pitch {
        return format!("All the notes are there. Put {} in the bass.", bass.name);
    }
    "All the notes match, including the bass.".into()
}

pub fn lesson(selection: Selection, tuning: [u8; 6], transpose: i8) -> Lesson {
    let Selection {
        kind,
        root,
        index,
        inversion,
        shape,
    } = selection;
    let root = root % 12;
    let patterns = patterns(kind);
    let pattern = patterns.get(index).unwrap_or(&patterns[0]);
    let notes = tones(root, pattern);
    let open = tuning.map(|key| key.saturating_add_signed(transpose).min(127));
    // The names of scales are words. Those of the modes are names.
    let called = match kind {
        Kind::Scale => pattern.name.to_lowercase(),
        _ => pattern.name.into(),
    };
    let mut title = format!("{} {called}", notes[0].name);
    let mut tip = pattern.tip.to_string();
    let mut inversions = vec![];
    let mut choices = vec![];
    let (preview, hand, links) = if kind == Kind::Chord {
        title = format!("{}{}", notes[0].name, pattern.symbol);
        let intervals: Vec<_> = notes
            .iter()
            .map(|tone| (tone.pitch + 12 - root) % 12)
            .collect();
        let bass = notes.get(inversion).unwrap_or(&notes[0]);
        if bass.pitch != root {
            title.push_str(&format!("/{}", bass.name));
        }
        for (note, position) in notes.iter().zip(["Root", "1st", "2nd", "3rd", "4th"]) {
            inversions.push(format!("{position} ({})", note.name));
        }
        choices = shapes(root, &intervals, &open)
            .into_iter()
            .filter(|s| s.bass == bass.pitch)
            .collect();
        let mut hand: Vec<u8> = notes
            .iter()
            .map(|n| 48 + bass.pitch + (n.pitch + 12 - bass.pitch) % 12)
            .collect();
        hand.sort_unstable();
        // Strings that have no shape for it are heard as the hand plays it.
        let keys = match choices.get(shape).or_else(|| choices.first()) {
            Some(s) => {
                let frets = s.frets.iter().zip(open);
                let mut keys: Vec<u8> = frets.filter_map(|(f, key)| f.map(|f| key + f)).collect();
                keys.sort_unstable();
                keys
            }
            None => hand.clone(),
        };
        (keys, hand, substitutes(root, pattern))
    } else {
        if kind == Kind::Mode {
            // The tonic of the parent major scale lies this many scale steps behind the mode.
            let parent = &notes[(7 - index % 7) % 7];
            tip = format!(
                "Notes of {} major, centred on {}. {tip}",
                parent.name, notes[0].name
            );
        }
        let octave: Vec<u8> = notes
            .iter()
            .map(|n| 48 + root + (n.pitch + 12 - root) % 12)
            .chain([60 + root])
            .collect();
        (octave.clone(), octave, chords_in(&notes))
    };
    let end = choices
        .get(shape)
        .or_else(|| choices.first())
        .and_then(|s| s.frets.iter().flatten().max())
        .copied()
        .unwrap_or(12)
        .max(12);
    let frets = std::array::from_fn(|i| if i == 0 { 0 } else { end - 12 + i as u8 });
    Lesson {
        roots: ROOTS,
        options: patterns.iter().map(|p| p.name).collect(),
        title,
        tip,
        tones: notes,
        links,
        inversions,
        shapes: choices,
        open,
        preview,
        hand,
        frets,
    }
}
