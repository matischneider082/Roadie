//! Playing in tune on a guitar that is a few cents off.
//!
//! The guitar sends the true pitch of every string, so a string tuned a little flat sounds flat, and
//! a chord on six such strings sounds sour on a piano. This learns the offset each string shows note
//! after note and takes it away.
//!
//! What the player does with a note must come through untouched, so:
//!
//! * the correction of a note is fixed when it starts and never changes while it sounds. Bends,
//!   slow ones too, and vibrato reach the sound exactly as large as they were played;
//! * only notes that hold still teach anything, and only once they are over;
//! * it never takes away more than [`LIMIT`]. Beyond that the guitar needs tuning, not hiding.

use rh_model::STRINGS;

/// Semitones.
const LIMIT: f32 = 0.35;
/// A note further off than this was bent, not out of tune.
const PLAUSIBLE: f32 = 0.45;
/// A note that moved more than this was played with, not just played.
const STILL: f32 = 0.12;
/// The pluck itself pulls the string sharp for a moment.
const ATTACK_SECS: f64 = 0.05;
/// Values needed before a note counts. The guitar sends about 40 a second.
const VALUES: u32 = 4;
/// Every note gets at least this share of a say, so that the correction follows a retuned guitar.
const SLOWEST: f32 = 0.05;
/// From here on a single note moves the correction by [`STEP`] at most.
const SETTLED_NOTES: u16 = 6;
const STEP: f32 = 0.01;

#[derive(Clone, Copy)]
struct Offset {
    semis: f32,
    notes: u16,
}

/// Offsets of strings 1..=6, and at index 0 of whatever comes without a string.
#[derive(Clone, Copy)]
pub(crate) struct Intonation([Offset; STRINGS + 1]);

impl Intonation {
    pub const NEW: Self = Self(
        [Offset {
            semis: 0.0,
            notes: 0,
        }; STRINGS + 1],
    );

    /// Semitones to take away from a string's pitch.
    pub fn offset(&self, string: u8) -> f32 {
        self.0
            .get(usize::from(string))
            .map_or(0.0, |offset| offset.semis)
    }

    /// A note on this string is over.
    pub fn learn(&mut self, string: u8, note: &Steadiness) {
        let (Some(offset), Some(semis)) = (self.0.get_mut(usize::from(string)), note.pitch())
        else {
            return;
        };
        let share = (1.0 / (f32::from(offset.notes) + 1.5)).max(SLOWEST);
        let mut step = (semis - offset.semis) * share;
        if offset.notes >= SETTLED_NOTES {
            step = step.clamp(-STEP, STEP);
        }
        offset.semis = (offset.semis + step).clamp(-LIMIT, LIMIT);
        offset.notes = offset.notes.saturating_add(1);
    }

    /// The guitar has probably been retuned: keep the corrections, but learn quickly again.
    pub fn doubt(&mut self) {
        self.0.iter_mut().for_each(|offset| offset.notes = 0);
    }
}

/// Watches one note to see whether it holds still, and where.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Steadiness {
    low: f32,
    high: f32,
    sum: f32,
    values: u32,
    /// The latest value counts only once another follows: the guitar's last word before a note ends
    /// is a reset to zero.
    pending: Option<f32>,
}

impl Steadiness {
    pub const NEW: Self = Self {
        low: f32::INFINITY,
        high: f32::NEG_INFINITY,
        sum: 0.0,
        values: 0,
        pending: None,
    };

    /// Skip the attack and stop accumulating if a stuck note exhausts the sample counter.
    pub fn hear(&mut self, semis: f32, age: f64) {
        if age < ATTACK_SECS || self.values == u32::MAX {
            return;
        }
        if let Some(before) = self.pending.replace(semis) {
            self.low = self.low.min(before);
            self.high = self.high.max(before);
            self.sum += before;
            self.values += 1;
        }
    }

    /// The note's pitch if it held still.
    fn pitch(&self) -> Option<f32> {
        let mean = self.sum / self.values.max(1) as f32;
        (self.values >= VALUES && self.high - self.low <= STILL && mean.abs() <= PLAUSIBLE)
            .then_some(mean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(pitches: impl IntoIterator<Item = f32>) -> Steadiness {
        let mut note = Steadiness::NEW;
        for (i, semis) in pitches.into_iter().enumerate() {
            note.hear(semis, i as f64 * 0.025);
        }
        note
    }

    #[test]
    fn a_steady_offset_is_learned_in_a_few_notes_and_then_followed_slowly() {
        let mut strings = Intonation::NEW;
        for _ in 0..8 {
            strings.learn(6, &note([-0.18; 20]));
        }
        assert!((strings.offset(6) + 0.18).abs() < 0.03);
        assert_eq!(strings.offset(5), 0.0, "each string has its own");
        (0..10).for_each(|_| strings.learn(6, &note([0.1; 20])));
        assert!(strings.offset(6) < 0.0, "ten notes do not undo it");
        (0..60).for_each(|_| strings.learn(6, &note([0.1; 20])));
        assert!((strings.offset(6) - 0.1).abs() < 0.03, "sixty do");
    }

    #[test]
    fn whatever_was_played_with_teaches_nothing() {
        let mut strings = Intonation::NEW;
        let slow_bend = note((0..100).map(|i| i as f32 * 0.01));
        let vibrato = note((0..100).map(|i| 0.2 * (i as f32 * 0.8).sin()));
        let held_bend = note([1.0; 100]);
        let too_short = note([0.2; 5]);
        for taught in [slow_bend, vibrato, held_bend, too_short] {
            strings.learn(1, &taught);
            assert_eq!(strings.offset(1), 0.0, "{taught:?}");
        }
    }

    /// An endless pitch stream must never wrap the counter or panic on the audio thread.
    #[test]
    fn a_stuck_note_cannot_overflow_the_pitch_counter() {
        // Start one sample short of saturation to exercise both sides of the limit.
        let mut held = Steadiness {
            values: u32::MAX - 1,
            pending: Some(0.1),
            ..Steadiness::NEW
        };
        held.hear(0.2, 1.0);
        held.hear(0.3, 1.1);
        assert_eq!((held.values, held.sum), (u32::MAX, 0.1));
    }

    #[test]
    fn the_reset_at_the_end_of_a_note_is_not_part_of_it() {
        let mut strings = Intonation::NEW;
        strings.learn(3, &note([0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.0]));
        assert!(strings.offset(3) > 0.1);
    }

    #[test]
    fn a_guitar_badly_out_of_tune_stays_so() {
        let mut strings = Intonation::NEW;
        (0..200).for_each(|_| strings.learn(2, &note([0.44; 20])));
        assert_eq!(strings.offset(2), LIMIT);
    }
}
