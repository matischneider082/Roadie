//! What to tune to.

use crate::notes::{NoteName, A4_HZ};
use rh_model::{InputConfig, STRINGS};
use serde::{Deserialize, Serialize};

/// Lowest and highest reference pitch on offer, in hertz.
pub const REFERENCE_RANGE: std::ops::RangeInclusive<f32> = 430.0..=450.0;

/// Cents added to each string's target, string 1 first. Strictly in tune to the piano, the open
/// chords everyone starts with have a sour third, most often on the B and G strings. Letting those
/// strings down a touch smooths the chords and hardly hurts anything else.
pub const SWEETENED: [f32; STRINGS] = [-1.0, -3.0, -3.0, -1.0, -1.0, -2.0];

/// Which string to listen for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Choice {
    /// Work out which string is being tuned.
    #[default]
    Auto,
    /// Only this string, 1..=6. Finds the way even when it is far off, as with new strings.
    String(u8),
    /// No strings, only the nearest note. For any instrument.
    Chromatic,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TunerConfig {
    /// Open notes for strings 1..=6 (index 0 is the high e), as in [`InputConfig::tuning`].
    pub tuning: [u8; STRINGS],
    /// What A4 should be, in hertz. Brought into [`REFERENCE_RANGE`].
    pub reference: f32,
    /// Cents added to each string's target; all 0 unless asked for. See [`SWEETENED`].
    pub offsets: [f32; STRINGS],
    pub choice: Choice,
}

impl Default for TunerConfig {
    fn default() -> Self {
        Self {
            tuning: InputConfig::default().tuning,
            reference: A4_HZ as f32,
            offsets: [0.0; STRINGS],
            choice: Choice::Auto,
        }
    }
}

impl TunerConfig {
    /// Everything within its range, whatever a file or a slider said.
    pub(crate) fn sane(mut self) -> Self {
        if !self.reference.is_finite() {
            self.reference = A4_HZ as f32;
        }
        let (low, high) = REFERENCE_RANGE.into_inner();
        self.reference = self.reference.clamp(low, high);
        for offset in &mut self.offsets {
            *offset = if offset.is_finite() {
                offset.clamp(-50.0, 50.0)
            } else {
                0.0
            };
        }
        for key in &mut self.tuning {
            *key = (*key).min(127);
        }
        if let Choice::String(string) = self.choice {
            self.choice = Choice::String(string.clamp(1, STRINGS as u8));
        }
        self
    }

    /// Semitones to add to every target for a reference other than 440 Hz.
    pub(crate) fn shift(&self) -> f64 {
        12.0 * (f64::from(self.reference) / A4_HZ).log2()
    }

    /// The pitch string `index` (0 is the high e) should have.
    pub(crate) fn target(&self, index: usize) -> f64 {
        f64::from(self.tuning[index]) + f64::from(self.offsets[index]) / 100.0 + self.shift()
    }

    /// How the open note of a string (1..=6) is written in this tuning.
    pub fn name_of(&self, string: u8) -> NoteName {
        let index = usize::from(string.clamp(1, STRINGS as u8)) - 1;
        let flats = crate::notes::written_with_flats(&self.tuning);
        NoteName::new(self.tuning[index], flats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonsense_is_brought_into_range() {
        let config = TunerConfig {
            reference: f32::NAN,
            offsets: [f32::INFINITY, 900.0, 0.0, 0.0, 0.0, -2.0],
            tuning: [200; 6],
            choice: Choice::String(9),
        }
        .sane();
        assert_eq!(config.reference, 440.0);
        assert_eq!(config.offsets, [0.0, 50.0, 0.0, 0.0, 0.0, -2.0]);
        assert_eq!(config.tuning, [127; 6]);
        assert_eq!(config.choice, Choice::String(6));
    }

    #[test]
    fn the_reference_moves_every_target() {
        let config = TunerConfig {
            reference: 432.0,
            ..TunerConfig::default()
        };
        assert!((config.target(5) - 40.0 + 0.31767).abs() < 1e-4);
    }
}
