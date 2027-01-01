//! The words of a lesson for the ear.

use super::super::radio::lower;
use super::Topic;
use rh_guitar::harmony::Tone;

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

/// What a lesson is called, with the sign of a chord in words.
pub(super) fn title_aloud(topic: &Topic) -> String {
    let notes: Vec<String> = topic.data.title.split('/').map(note_aloud).collect();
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
    use rh_guitar::harmony::{Kind, Selection};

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
            assert_eq!(topic.data.title, name);
            assert_eq!(title_aloud(&topic), aloud);
        }
        let blues = topic(Kind::Scale, 0, 4, 0).data.tones;
        let aloud: Vec<String> = blues.iter().map(tone_aloud).collect();
        assert_eq!(aloud[1], "E flat, flat 3rd");
        assert_eq!(degree("bb7"), "bb7th");
        assert_eq!(degree("1"), "Root");
    }
}
