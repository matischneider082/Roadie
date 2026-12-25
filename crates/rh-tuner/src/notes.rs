//! Notes, their names, and the arithmetic between hertz, semitones and cents.
//!
//! Inside this crate a pitch is a number of semitones on the MIDI scale at A = 440 Hz, with
//! fractions: 40.0 is a perfect low E, 39.9 the same string 10 cents flat.

use serde::Serialize;

pub(crate) const A4_KEY: f64 = 69.0;
pub(crate) const A4_HZ: f64 = 440.0;

/// Frequency of a pitch.
pub fn hz_of(pitch: f64) -> f64 {
    A4_HZ * ((pitch - A4_KEY) / 12.0).exp2()
}

/// Pitch of a frequency. Not a number unless `hz` is positive.
pub fn pitch_of(hz: f64) -> f64 {
    A4_KEY + 12.0 * (hz / A4_HZ).log2()
}

/// How a note is written, in parts, so that an interface can draw the letter large.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteName {
    /// `'A'` to `'G'`.
    pub letter: char,
    pub accidental: Accidental,
    /// Scientific octave: the low E of a guitar is E2.
    pub octave: i8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Accidental {
    #[default]
    Natural,
    Sharp,
    Flat,
}

impl Accidental {
    /// The musical sign, or nothing.
    pub fn sign(self) -> &'static str {
        match self {
            Self::Natural => "",
            Self::Sharp => "♯",
            Self::Flat => "♭",
        }
    }
}

impl std::fmt::Display for NoteName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}{}{}",
            self.letter,
            self.accidental.sign(),
            self.octave
        )
    }
}

impl NoteName {
    /// `flats` chooses between the two names of a black key.
    pub fn new(key: u8, flats: bool) -> Self {
        use Accidental::*;
        const SHARPS: [(char, Accidental); 12] = [
            ('C', Natural),
            ('C', Sharp),
            ('D', Natural),
            ('D', Sharp),
            ('E', Natural),
            ('F', Natural),
            ('F', Sharp),
            ('G', Natural),
            ('G', Sharp),
            ('A', Natural),
            ('A', Sharp),
            ('B', Natural),
        ];
        let class = usize::from(key % 12);
        let (letter, accidental) = match SHARPS[class] {
            // The flat name of a black key is that of the white key above it.
            (_, Sharp) if flats => (SHARPS[(class + 1) % 12].0, Flat),
            name => name,
        };
        Self {
            letter,
            accidental,
            octave: (key / 12) as i8 - 1,
        }
    }
}

/// Whether a tuning is usually written with flats. "Half a step down" is E♭ A♭ D♭ G♭ B♭ E♭, but
/// three steps down is C♯ F♯ B E G♯ C♯.
pub fn written_with_flats(tuning: &[u8]) -> bool {
    let has = |class: u8| tuning.iter().any(|key| key % 12 == class);
    let (e_flat, b_flat, e, b) = (has(3), has(10), has(4), has(11));
    (e_flat || b_flat) && !e && !b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tuning: [u8; 6]) -> String {
        let flats = written_with_flats(&tuning);
        let names = tuning.iter().rev().map(|key| {
            let name = NoteName::new(*key, flats);
            format!("{}{}", name.letter, name.accidental.sign())
        });
        names.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn hertz_and_pitches_agree() {
        assert!((hz_of(40.0) - 82.4069).abs() < 1e-4);
        assert!((pitch_of(440.0) - 69.0).abs() < 1e-12);
        for key in 0..=127 {
            let pitch = f64::from(key) + 0.37;
            assert!((pitch_of(hz_of(pitch)) - pitch).abs() < 1e-9);
        }
    }

    #[test]
    fn tunings_are_written_as_guitarists_write_them() {
        assert_eq!(names([64, 59, 55, 50, 45, 40]), "E A D G B E");
        assert_eq!(names([63, 58, 54, 49, 44, 39]), "E♭ A♭ D♭ G♭ B♭ E♭");
        assert_eq!(names([61, 56, 52, 47, 42, 37]), "C♯ F♯ B E G♯ C♯");
        assert_eq!(names([62, 57, 54, 50, 45, 38]), "D A D F♯ A D");
        assert_eq!(names([60, 55, 51, 46, 41, 36]), "C F B♭ E♭ G C");
        assert_eq!(names([63, 59, 54, 47, 42, 35]), "B F♯ B F♯ B D♯");
        assert_eq!(names([64, 60, 55, 48, 43, 36]), "C G C G C E");
    }

    #[test]
    fn octaves_follow_the_usual_count() {
        assert_eq!(NoteName::new(40, false).to_string(), "E2");
        assert_eq!(NoteName::new(60, false).to_string(), "C4");
        assert_eq!(NoteName::new(70, true).to_string(), "B♭4");
        assert_eq!(NoteName::new(0, false).to_string(), "C-1");
    }
}
