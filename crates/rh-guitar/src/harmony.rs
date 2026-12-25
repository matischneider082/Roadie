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
    pub why: String,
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
        "Lower the major third a half step for a darker sound.",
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
        "Hear how the seventh sits a half step below the octave.",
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
        "Try sliding the root up a half step into a major chord.",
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
        "Listen for the half step between the ninth and minor third across octaves.",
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
        "A minor seventh with an extra whole step above the octave.",
    ),
    pattern(
        "Dominant 7 sus4",
        "7sus4",
        "1 4 5 b7",
        "Move the fourth down a half step to hear the dominant seventh.",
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

fn chord_link(root: u8, chord: &Pattern, why: String, name: &str) -> Link {
    let index = CHORDS
        .iter()
        .position(|p| p.symbol == chord.symbol)
        .unwrap_or_default();
    Link {
        label: format!("{name}{}", chord.symbol),
        why,
        target: Selection {
            root,
            index,
            ..Selection::default()
        },
    }
}

fn substitutes(root: u8, chord: &Pattern) -> Vec<Link> {
    // These are options to audition in context, including a change of bass and a change of colour.
    let ideas: &[(u8, &str, &str)] = match chord.symbol {
        "" => &[
            (9, "m", "Relative minor"),
            (0, "maj7", "Add a leading tone"),
            (0, "sus4", "Suspend the third"),
        ],
        "m" => &[
            (3, "", "Relative major"),
            (0, "m7", "Soften the triad"),
            (0, "madd9", "Add a ninth"),
        ],
        "7" | "9" => &[
            (6, "7", "Tritone substitute"),
            (0, "7sus4", "Delay the third"),
            (
                0,
                if chord.symbol == "7" { "9" } else { "7" },
                "Vary the ninth",
            ),
        ],
        "m7b5" => &[
            (3, "m6", "Same notes, new bass"),
            (0, "dim", "Drop the seventh"),
        ],
        "dim" | "dim7" => &[
            (8, "7", "Dominant below"),
            (3, "dim", "Shift a minor third"),
        ],
        "aug" => &[
            (4, "aug", "Same notes, new bass"),
            (0, "", "Lower the fifth"),
        ],
        "5" | "sus2" | "sus4" => &[(0, "", "Use a major third"), (0, "m", "Use a minor third")],
        "7sus4" => &[
            (0, "7", "Resolve the fourth"),
            (0, "sus4", "Drop the seventh"),
        ],
        "m7" | "m9" | "m6" | "madd9" | "mMaj7" => &[
            (0, "m", "Simpler triad"),
            (3, "6", "Relative major colour"),
            (
                0,
                if chord.symbol == "m7" { "m9" } else { "m7" },
                "Change the extension",
            ),
        ],
        _ => &[
            (0, "", "Simpler triad"),
            (9, "m7", "Relative minor colour"),
            (
                0,
                if chord.symbol == "maj7" {
                    "maj9"
                } else {
                    "maj7"
                },
                "Change the extension",
            ),
        ],
    };
    ideas
        .iter()
        .filter_map(|&(offset, symbol, why)| {
            let bass = (root + offset) % 12;
            let next = CHORDS.iter().find(|p| p.symbol == symbol)?;
            Some(chord_link(bass, next, why.into(), ROOTS[bass as usize]))
        })
        .collect()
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
            Some(chord_link(
                tone.pitch,
                chord,
                format!("Degree {}", tone.degree),
                &tone.name,
            ))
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
    let mut title = format!("{} {}", notes[0].name, pattern.name);
    let mut tip = pattern.tip.to_string();
    let mut inversions = vec![];
    let mut choices = vec![];
    let (preview, links) = if kind == Kind::Chord {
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
        let mut keys = match choices.get(shape).or_else(|| choices.first()) {
            Some(s) => s
                .frets
                .iter()
                .zip(open)
                .filter_map(|(f, key)| f.map(|f| key + f))
                .collect(),
            None => notes
                .iter()
                .map(|n| 48 + bass.pitch + (n.pitch + 12 - bass.pitch) % 12)
                .collect::<Vec<_>>(),
        };
        keys.sort_unstable();
        (keys, substitutes(root, pattern))
    } else {
        if kind == Kind::Mode {
            // The tonic of the parent major scale lies this many scale steps behind the mode.
            let parent = &notes[(7 - index % 7) % 7];
            tip = format!(
                "Notes of {} major, centred on {}. {tip}",
                parent.name, notes[0].name
            );
        }
        let octave = notes
            .iter()
            .map(|n| 48 + root + (n.pitch + 12 - root) % 12)
            .chain([60 + root])
            .collect();
        (octave, chords_in(&notes))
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
        frets,
    }
}
