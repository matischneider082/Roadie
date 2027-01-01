//! What the tuner says: one short line for the eye that is busy with a peg, and a sentence when there
//! is more to know.

use super::Ears;
use rh_model::STRINGS;
use rh_tuner::{Choice, Hint, NoteName, Reading, State, Turn};

/// A button that helps out of a difficulty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// A microphone, or the cable of an audio interface.
    UseInput,
    UseGuitar,
    /// The page of the Windows settings about microphones.
    Permission,
    TryAgain,
}

impl Offer {
    /// Button caption for a recovery action when the tuner cannot hear a pitch.
    pub fn label(self) -> &'static str {
        match self {
            Self::UseInput => "Use a microphone or cable",
            Self::UseGuitar => "Use a MIDI guitar",
            Self::Permission if cfg!(windows) => "Open Windows settings",
            Self::Permission => "Open System Settings",
            Self::TryAgain => "Try again",
        }
    }
}

/// Primary instruction, optional detail, and recovery actions for the tuner display.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    /// The note is shown, and the line beside it. Otherwise the line stands alone in the middle.
    pub note: bool,
    pub line: String,
    pub detail: String,
    /// As they stand beside each other. The last one is the most likely to help.
    pub offers: Vec<Offer>,
    /// All six are right, and nothing sounds any more.
    pub done: bool,
}

impl Words {
    /// Build a centered message screen without a target note.
    fn page(line: &str, detail: impl Into<String>, offers: &[Offer]) -> Self {
        Self {
            note: false,
            line: line.into(),
            detail: detail.into(),
            offers: offers.to_vec(),
            done: false,
        }
    }

    /// Build a tuning instruction shown beside the active target note.
    fn about_note(line: &str, detail: impl Into<String>) -> Self {
        Self {
            note: true,
            line: line.into(),
            detail: detail.into(),
            offers: vec![],
            done: false,
        }
    }
}

/// While a song plays, the microphone hears that as well.
pub const QUIET_PLEASE: &str = "Stop the song, so that the microphone only hears your guitar.";

/// Choose the tuner headline, detail text, and recovery buttons for the current reading.
pub fn say(reading: &Reading, ears: &Ears, choice: Choice) -> Words {
    if reading.state != State::Waiting {
        return Words::about_note(instruction(reading), detail(reading.hint));
    }
    match ears {
        Ears::NoGuitar => {
            return Words::page(
                "Plug in your guitar",
                "Connect a MIDI guitar over USB, or tune any other guitar with a microphone or a cable.",
                &[Offer::UseInput],
            )
        }
        Ears::Stringless(_) => {
            return Words::page(
                "This controller has no strings to tune",
                "A MIDI guitar can be tuned here if it sends each string on a channel of its own.",
                &[Offer::UseInput],
            )
        }
        Ears::Busy(message) => {
            return Words::page("The guitar is busy", message, &[Offer::UseInput])
        }
        Ears::Opening => {
            return Words::page(
                "Waiting for the microphone",
                if cfg!(windows) {
                    "Windows may ask whether this app can use it."
                } else {
                    "Your computer may ask whether this app can use it."
                },
                &[Offer::UseGuitar],
            )
        }
        Ears::Trouble {
            words,
            permission,
            silent,
        } => {
            let (line, help) = match (*silent, *permission) {
                (true, _) => ("Nothing arrives from this input", Offer::TryAgain),
                (_, true) => ("The microphone cannot be used", Offer::Permission),
                _ => ("This input cannot be used", Offer::TryAgain),
            };
            return Words::page(line, words, &[Offer::UseGuitar, help]);
        }
        Ears::Guitar | Ears::Unsure(_) | Ears::Microphone(_) => {}
    }
    match reading.hint {
        Hint::NoPitch => {
            return Words::page(
                "The guitar does not send its pitch",
                "Turn on pitch bend on your MIDI guitar (Pitch Bend Send in Jamstik Creator), or use a microphone or a cable.",
                &[Offer::UseInput],
            )
        }
        Hint::OtherString(_) => {
            return Words::about_note(instruction(reading), detail(reading.hint))
        }
        _ => {}
    }
    let ringing = reading.strings.iter().filter(|s| s.live).count();
    if let (Ears::Unsure(name), Choice::Auto | Choice::Chromatic, 0, 0) =
        (ears, choice, ringing, reading.string)
    {
        let line = match choice {
            Choice::Chromatic => "Play one note",
            _ => "Pluck a string",
        };
        let detail =
            format!("{name} is connected. If it has no strings, use a microphone or a cable.");
        return Words::page(line, detail, &[Offer::UseInput]);
    }
    match choice {
        Choice::Chromatic => return Words::page("Play one note", "", &[]),
        Choice::String(_) => return Words::about_note("Pluck this string", detail(reading.hint)),
        Choice::Auto if ringing >= 3 => return Words::page("Let them ring", "", &[]),
        // A string was plucked a moment ago, and its pitch is on the way.
        Choice::Auto if reading.string != 0 => return Words::about_note("", ""),
        Choice::Auto => {}
    }
    if reading.all_in_tune {
        let words = Words::page("All six are in tune", "", &[]);
        return Words {
            done: true,
            ..words
        };
    }
    let strum = matches!(ears, Ears::Guitar) && reading.hint == Hint::None;
    match reading.hint {
        Hint::Unheard => Words::page(
            "Nothing heard yet",
            "The guitar may ignore a string that is far too loose. Tighten it a little, or use a microphone or a cable.",
            &[Offer::UseInput],
        ),
        _ if strum => Words::page("Pluck a string", "Or strum all six to see which ones need you.", &[]),
        hint => Words::page("Pluck a string", detail(hint), &[]),
    }
}

/// What to do now, in a word or two.
fn instruction(reading: &Reading) -> &'static str {
    match (reading.state, reading.hint, reading.turn) {
        (State::InTune, ..) if reading.all_in_tune => "All six are in tune",
        (State::InTune, ..) => "In tune",
        (_, Hint::Fretted(_), _) => "Pluck the open string",
        (_, Hint::OtherString(_), _) => "That was another string",
        (_, _, Turn::Tighten) => "Tighten",
        (_, _, Turn::Loosen) => "Loosen",
        (_, _, Turn::None) => "Almost",
    }
}

/// Explain why the heard note did not match the expected open string.
fn detail(hint: Hint) -> String {
    match hint {
        Hint::Fretted(fret) => format!("That sounds like fret {fret}."),
        Hint::OtherString(string) => {
            format!("You plucked string {string}.")
        }
        hint => hint.text(),
    }
}

/// How far off, as a player reads it: "8" and "cents low". Whole cents, and a tenth only where it is honest.
pub fn distance(cents: f32, tenths: bool) -> (String, &'static str) {
    let far = cents.abs();
    let low = cents < 0.0;
    if far >= SEMITONE {
        let semitones = (far / 100.0).round().max(1.0);
        let unit = match (semitones == 1.0, low) {
            (true, true) => "semitone low",
            (true, false) => "semitone high",
            (false, true) => "semitones low",
            (false, false) => "semitones high",
        };
        return (format!("{semitones:.0}"), unit);
    }
    let number = if tenths && far < 9.95 {
        format!("{far:.1}")
    } else {
        format!("{far:.0}")
    };
    let zero = number.chars().all(|c| matches!(c, '0' | '.'));
    let unit = match (number == "1", low) {
        _ if zero => "cents",
        (true, true) => "cent low",
        (true, false) => "cent high",
        (false, true) => "cents low",
        (false, false) => "cents high",
    };
    (number, unit)
}

/// The state of one string, at its end.
pub fn mark(known: bool, in_tune: bool, cents: f32) -> String {
    if !known {
        return "Not heard yet".into();
    }
    if in_tune {
        return "In tune".into();
    }
    if cents.abs() >= SEMITONE {
        let (number, unit) = distance(cents, false);
        return format!("{number} {unit}");
    }
    let side = if cents < 0.0 { "low" } else { "high" };
    format!("{:.0} {side}", cents.abs().max(1.0))
}

/// From this many cents on they would be a riddle.
const SEMITONE: f32 = 95.0;

/// Open strings, the high e first, and what guitarists call them.
pub const TUNINGS: [([u8; STRINGS], &str); 5] = [
    ([64, 59, 55, 50, 45, 40], "Standard"),
    ([64, 59, 55, 50, 45, 38], "Drop D"),
    ([63, 58, 54, 49, 44, 39], "Semitone down"),
    ([62, 57, 55, 50, 45, 38], "DADGAD"),
    ([62, 59, 55, 50, 43, 38], "Open G"),
];

/// What a tuning is called that the player has made string by string.
pub const OWN_TUNING: &str = "Own tuning";

/// Return the preset name for six open-string MIDI pitches, or [`OWN_TUNING`].
pub fn tuning(open: [u8; STRINGS]) -> &'static str {
    let known = TUNINGS.iter().find(|(keys, _)| *keys == open);
    known.map_or(OWN_TUNING, |(_, name)| name)
}

/// "Low E", "A", and so on, for the button of a string.
pub fn string_words(string: u8, notes: &[NoteName; STRINGS]) -> String {
    let note = notes[string as usize - 1];
    let name = format!("{}{}", note.letter, note.accidental.sign());
    format!("String {string}, {name}{}", note.octave)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_tuner::{Tuner, TunerConfig};

    fn silence(choice: Choice) -> Reading {
        let config = TunerConfig {
            choice,
            ..TunerConfig::default()
        };
        Tuner::new(config).reading(0.0)
    }

    #[test]
    fn there_is_always_something_to_do() {
        let ears = [
            Ears::Guitar,
            Ears::Stringless("Stage keys".into()),
            Ears::NoGuitar,
            Ears::Busy("Close the other program.".into()),
            Ears::Opening,
            Ears::Microphone("Desk".into()),
            Ears::Trouble {
                words: "Plug one in.".into(),
                permission: true,
                silent: false,
            },
        ];
        for ears in ears {
            for choice in [Choice::Auto, Choice::Chromatic, Choice::String(3)] {
                let words = say(&silence(choice), &ears, choice);
                assert!(!words.line.is_empty(), "{ears:?} {choice:?}");
                let stuck = !matches!(ears, Ears::Guitar | Ears::Microphone(_));
                assert_eq!(stuck, !words.offers.is_empty(), "{ears:?} {choice:?}");
            }
        }
    }

    #[test]
    fn what_may_have_no_strings_is_named_until_one_of_them_sounds() {
        let ears = Ears::Unsure("Stage keys".into());
        let words = say(&silence(Choice::Auto), &ears, Choice::Auto);
        assert_eq!(words.line, "Pluck a string");
        assert!(
            words.detail.starts_with("Stage keys is connected."),
            "{words:?}"
        );
        assert_eq!(words.offers, [Offer::UseInput]);
        // Once a string is chosen or has sounded, the page is about that.
        let words = say(&silence(Choice::String(3)), &ears, Choice::String(3));
        assert_eq!((words.note, words.offers.len()), (true, 0));
        let mut reading = silence(Choice::Auto);
        reading.strings[2].live = true;
        let words = say(&reading, &ears, Choice::Auto);
        assert!(words.offers.is_empty(), "{words:?}");
    }

    #[test]
    fn distances_read_naturally() {
        assert_eq!(distance(-12.4, false), ("12".into(), "cents low"));
        assert_eq!(distance(3.44, true), ("3.4".into(), "cents high"));
        assert_eq!(distance(-0.3, false), ("0".into(), "cents"));
        assert_eq!(distance(1.2, false), ("1".into(), "cent high"));
        assert_eq!(distance(-0.04, true), ("0.0".into(), "cents"));
        assert_eq!(distance(-201.0, false), ("2".into(), "semitones low"));
        assert_eq!(distance(99.0, false), ("1".into(), "semitone high"));
        assert_eq!(mark(true, false, -7.6), "8 low");
        assert_eq!(mark(true, true, 1.0), "In tune");
        assert_eq!(mark(true, false, -180.0), "2 semitones low");
        assert_eq!(mark(false, false, 0.0), "Not heard yet");
    }
}
