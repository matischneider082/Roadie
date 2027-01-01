//! The words of a lesson, for the eye and for the ear, and what the terms in it mean.

use super::super::radio::lower;
use super::Topic;
use rh_guitar::harmony::{Kind, Tone};

/// What a chord to try is there for, by the short reason the crate gives for it.
const REASONS: [(&str, &str); 21] = [
    (
        "Relative minor",
        "The relative minor shares two of the three notes and sounds darker.",
    ),
    (
        "Relative major",
        "The relative major shares two of the three notes and sounds brighter.",
    ),
    (
        "Add a leading tone",
        "A leading tone sits a semitone below the root and pulls towards it.",
    ),
    (
        "Suspend the third",
        "The third gives way to the fourth, so the chord is neither major nor minor and wants to move on.",
    ),
    (
        "Soften the triad",
        "A minor seventh on top makes the plain minor chord softer.",
    ),
    (
        "Add a ninth",
        "The ninth is the second note of the scale, an octave higher. It adds air without changing the mood.",
    ),
    (
        "Tritone substitute",
        "Its root lies six frets away, and the notes that pull towards the next chord are the same.",
    ),
    (
        "Delay the third",
        "The fourth stands in for the third and keeps the chord waiting until it falls.",
    ),
    (
        "Vary the ninth",
        "With the ninth the chord sounds fuller, without it drier.",
    ),
    (
        "Same notes, new bass",
        "The notes stay the same, only another one lies lowest.",
    ),
    (
        "Drop the seventh",
        "Without the seventh the chord is plainer and pulls less.",
    ),
    (
        "Dominant below",
        "Put the note a major third below under it, and the same notes become a dominant seventh chord.",
    ),
    (
        "Shift a minor third",
        "Three frets up, a diminished chord keeps most of its notes.",
    ),
    (
        "Lower the fifth",
        "The raised fifth falls by a semitone, and the tension is gone.",
    ),
    (
        "Use a major third",
        "A major third settles the open sound into a bright chord.",
    ),
    (
        "Use a minor third",
        "A minor third settles the open sound into a dark chord.",
    ),
    (
        "Resolve the fourth",
        "The fourth falls a semitone to the third, and the chord pulls on towards the next one.",
    ),
    (
        "Simpler triad",
        "Only root, third and fifth are left, which leaves more room for the melody.",
    ),
    (
        "Relative major colour",
        "The relative major with its sixth: nearly the same notes, seen from the bright side.",
    ),
    (
        "Relative minor colour",
        "The relative minor with its seventh: nearly the same notes, seen from the dark side.",
    ),
    (
        "Change the extension",
        "The notes on top change the colour of the chord, not where it leads.",
    ),
];

/// A sentence about a chord to try. A reason without one speaks for itself.
pub(super) fn about(why: &str) -> String {
    if let Some(degree) = why.strip_prefix("Degree ") {
        let degree = degree_aloud(degree);
        return format!("This chord stands on the {degree} of the scale and uses only its notes.");
    }
    let known = REASONS.iter().find(|(reason, _)| *reason == why);
    known.map_or_else(|| format!("{why}."), |(_, about)| (*about).into())
}

/// "b3" is the "b3rd".
pub(super) fn degree(degree: &str) -> String {
    let (sign, number) = parts(degree);
    match number {
        "1" => "Root".into(),
        "2" => format!("{sign}2nd"),
        "3" => format!("{sign}3rd"),
        _ => format!("{sign}{number}th"),
    }
}

/// And the "flat 3rd" to the ear.
fn degree_aloud(words: &str) -> String {
    let (sign, number) = parts(words);
    let number = lower(&degree(number));
    match sign {
        "b" => format!("flat {number}"),
        "bb" => format!("double flat {number}"),
        "#" => format!("sharp {number}"),
        _ => number,
    }
}

fn parts(degree: &str) -> (&str, &str) {
    let number = degree.trim_start_matches(['b', '#']);
    (&degree[..degree.len() - number.len()], number)
}

/// "E flat, flat 3rd".
pub(super) fn tone_aloud(tone: &Tone) -> String {
    let degree = degree_aloud(tone.degree);
    format!("{}, {degree}", note_aloud(&tone.name))
}

/// The name of a note, with whatever comes after it: "Ebm7" begins with an "E flat".
fn note_aloud(name: &str) -> String {
    let mut letters = name.chars();
    let letter = letters.next().unwrap_or_default();
    let after = letters.as_str();
    let rest = after.trim_start_matches(['b', '#']);
    let sign = match &after[..after.len() - rest.len()] {
        "b" => "flat",
        "bb" => "double flat",
        "#" => "sharp",
        "##" => "double sharp",
        _ => return name.into(),
    };
    let words = format!("{letter} {sign} {}", rest.trim_start());
    words.trim_end().into()
}

/// What a lesson is called. Only the names of modes have a capital in the middle of a line.
pub(super) fn title(topic: &Topic) -> String {
    let data = &topic.data;
    if topic.study.kind != Kind::Scale {
        return data.title.clone();
    }
    let root = data.tones.first().map_or("", |tone| &tone.name);
    format!("{root} {}", lower(pattern(topic)))
}

/// The same for the ear, with the sign of a chord in words.
pub(super) fn title_aloud(topic: &Topic) -> String {
    let title = title(topic);
    let notes: Vec<String> = title.split('/').map(note_aloud).collect();
    let words = notes.join(" over ");
    if topic.is_chord() {
        format!("{words}, {}", lower(pattern(topic)))
    } else {
        words
    }
}

fn pattern(topic: &Topic) -> &'static str {
    let all = &topic.data.options;
    all.get(topic.study.index)
        .or(all.first())
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_guitar::harmony::{lesson, Selection};

    const STANDARD: [u8; 6] = [64, 59, 55, 50, 45, 40];

    fn topic(kind: Kind, root: u8, index: usize, inversion: usize) -> Topic {
        let study = Selection {
            kind,
            root,
            index,
            inversion,
            shape: 0,
        };
        Topic::new((study, STANDARD, 0))
    }

    #[test]
    fn every_reason_for_a_chord_is_explained() {
        for kind in [Kind::Chord, Kind::Scale, Kind::Mode] {
            let all = lesson(
                Selection {
                    kind,
                    ..Selection::default()
                },
                STANDARD,
                0,
            );
            for index in 0..all.options.len() {
                for link in topic(kind, 0, index, 0).data.links {
                    let why = &link.why;
                    let known = why.starts_with("Degree ")
                        || REASONS.iter().any(|(reason, _)| reason == why);
                    assert!(known, "nothing explains \"{why}\"");
                    assert!(about(why).ends_with('.'));
                }
            }
        }
    }

    #[test]
    fn a_lesson_has_a_name_for_the_eye_and_one_for_the_ear() {
        for (kind, root, index, inversion, name, aloud) in [
            (Kind::Chord, 0, 0, 0, "C", "C, major"),
            (Kind::Chord, 9, 4, 0, "Am7", "Am7, minor 7"),
            (
                Kind::Chord,
                3,
                4,
                2,
                "Ebm7/Bb",
                "E flat m7 over B flat, minor 7",
            ),
            (
                Kind::Scale,
                6,
                3,
                0,
                "F# minor pentatonic",
                "F sharp minor pentatonic",
            ),
            (Kind::Mode, 10, 1, 0, "Bb Dorian", "B flat Dorian"),
        ] {
            let topic = topic(kind, root, index, inversion);
            assert_eq!(title(&topic), name);
            assert_eq!(title_aloud(&topic), aloud);
        }
        let blues = topic(Kind::Scale, 0, 4, 0).data.tones;
        let aloud: Vec<String> = blues.iter().map(tone_aloud).collect();
        assert_eq!(aloud[1], "E flat, flat 3rd");
        assert_eq!(degree("bb7"), "bb7th");
        assert_eq!(degree("1"), "Root");
    }
}
