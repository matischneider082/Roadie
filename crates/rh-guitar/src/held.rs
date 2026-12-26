//! The notes sounding right now, in the order they started. Fixed size, no allocation.

use crate::intonation::Steadiness;
use crate::neck;
use rh_model::{NoteId, STRINGS};

/// More than any guitar or pair of hands needs. A 33rd note ends the oldest.
pub(crate) const MAX_HELD: usize = 32;

/// How long after a pluck the envelope may still be rising to its peak.
const ATTACK_SECS: f64 = 0.12;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    pub id: NoteId,
    pub channel: u8,
    /// Key and velocity as played, before transpose and feel.
    pub key: u8,
    pub vel: u8,
    /// Where it is drawn: string 1..=6 and fret, or string 0.
    pub string: u8,
    pub fret: u8,
    /// The string announced in its `On`, which cannot be taken back.
    pub told: u8,
    pub since: f64,
    /// The velocity it was given after pick feel.
    pub loud: u8,
    pub bend: Bend,
    pub steadiness: Steadiness,
    pub env: Envelope,
    /// Last `Expr` value sent; notes start at 1.
    pub expr: f32,
    /// The key it sounds nearest to, bends included.
    pub nearest: u8,
    pub misread: Option<Misread>,
}

/// The guitar thinks a ringing string now sounds another key, an octave or so away. It is wrong.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Misread {
    pub key: u8,
    pub at: f64,
    /// It has ended the note under its real key, so the end of the wrong one ends the string.
    pub renamed: bool,
}

impl Held {
    /// Keep `nearest` up to date. It takes a little more than half a semitone, so that a note held
    /// right between two keys does not flicker.
    pub fn track_pitch(&mut self) {
        let pitch = f32::from(self.key) + self.bend.in_tune();
        if (pitch - f32::from(self.nearest)).abs() > 0.6 {
            self.nearest = pitch.round().clamp(0.0, 127.0) as u8;
        }
    }

    /// Draw the note on the string the guitar says it is on, or on none for 0.
    pub fn put_on(&mut self, string: u8, tuning: &[u8; STRINGS]) {
        self.string = string;
        self.fret = match string {
            0 => 0,
            _ => self.key.saturating_sub(neck::open_key(string, tuning)),
        };
    }
}

/// A note's bend: as the guitar measures it, and as it is played, without what the string is always
/// off by. Remembers enough to take back a sudden jump.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bend {
    /// The string's true pitch relative to the key, in semitones.
    pub semis: f32,
    /// Taken away from it. Fixed for the life of the note.
    offset: f32,
    /// Something other than zero has arrived, so the string has been measured.
    measured: bool,
    /// Last value sent.
    sent: f32,
    jumped_from: f32,
    jumped_at: f64,
}

impl Bend {
    /// Changes below this are inaudible and not worth an event.
    const CENT: f32 = 0.01;
    /// No finger moves a string this far in one message.
    const JUMP: f32 = 0.25;
    /// The next pluck's preparation arrives this close to it.
    const BURST_SECS: f64 = 0.003;

    pub const STRAIGHT: Self = Self::on_a_string_off_by(0.0);

    pub const fn on_a_string_off_by(offset: f32) -> Self {
        Self {
            semis: 0.0,
            offset,
            measured: false,
            sent: 0.0,
            jumped_from: 0.0,
            jumped_at: f64::NEG_INFINITY,
        }
    }

    /// Take a new value. Returns what to send, if that is worth it.
    pub fn follow(&mut self, semis: f32, now: f64) -> Option<f32> {
        self.measured |= semis != 0.0;
        // A return to exactly zero is how the guitar tidies up before it ends a note.
        let tidied = semis == 0.0 && self.semis != 0.0;
        if tidied || (semis - self.semis).abs() > Self::JUMP {
            (self.jumped_from, self.jumped_at) = (self.semis, now);
        } else if semis != self.semis {
            // Continued motion through center was vibrato. A duplicate reset still counts.
            self.jumped_at = f64::NEG_INFINITY;
        }
        self.semis = semis;
        self.send()
    }

    /// The bend as it should sound.
    pub fn in_tune(&self) -> f32 {
        if self.measured {
            self.semis - self.offset
        } else {
            0.0
        }
    }

    fn send(&mut self) -> Option<f32> {
        let semis = self.in_tune();
        let back_to_straight = semis == 0.0 && self.sent != 0.0;
        if (semis - self.sent).abs() < Self::CENT && !back_to_straight {
            return None;
        }
        self.sent = semis;
        Some(semis)
    }

    /// Guitars reset the bend just before a note ends, while it still sounds. If that is what
    /// happened, this is the bend the note should fade out at.
    pub fn before_reset(&mut self, now: f64) -> Option<f32> {
        if now - self.jumped_at > Self::BURST_SECS {
            return None;
        }
        self.semis = self.jumped_from;
        self.send()
    }
}

/// String level relative to the peak right after the pluck. Velocity already says how loud the
/// note was, so a soft pluck must start at 1 like any other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Envelope {
    peak: u8,
    pub level: f32,
}

impl Envelope {
    pub const NEW: Self = Self {
        peak: 0,
        level: 1.0,
    };

    pub fn follow(&mut self, value: u8, age: f64) -> f32 {
        if age <= ATTACK_SECS || self.peak == 0 {
            self.peak = self.peak.max(value);
        }
        self.level = match self.peak {
            0 => 1.0,
            peak => (f32::from(value) / f32::from(peak)).min(1.0),
        };
        self.level
    }
}

pub(crate) struct HeldNotes {
    notes: [Held; MAX_HELD],
    len: usize,
}

impl HeldNotes {
    pub const fn new() -> Self {
        const EMPTY: Held = Held {
            id: 0,
            channel: 0,
            key: 0,
            vel: 0,
            string: 0,
            fret: 0,
            told: 0,
            since: 0.0,
            loud: 0,
            bend: Bend::STRAIGHT,
            steadiness: Steadiness::NEW,
            env: Envelope::NEW,
            expr: 1.0,
            nearest: 0,
            misread: None,
        };
        Self {
            notes: [EMPTY; MAX_HELD],
            len: 0,
        }
    }

    /// Oldest first.
    pub fn iter(&self) -> std::slice::Iter<'_, Held> {
        self.notes[..self.len].iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, Held> {
        self.notes[..self.len].iter_mut()
    }

    pub fn newest(&self) -> Option<&Held> {
        self.iter().last()
    }

    pub fn newest_mut(&mut self) -> Option<&mut Held> {
        self.iter_mut().last()
    }

    pub fn is_full(&self) -> bool {
        self.len == MAX_HELD
    }

    /// Add the newest note. The caller makes room first; a note that does not fit is dropped.
    pub fn push(&mut self, note: Held) {
        if let Some(slot) = self.notes.get_mut(self.len) {
            *slot = note;
            self.len += 1;
        }
    }

    /// Remove and return the oldest note that matches.
    pub fn take(&mut self, wanted: impl Fn(&Held) -> bool) -> Option<Held> {
        let i = self.iter().position(wanted)?;
        let note = self.notes[i];
        self.notes.copy_within(i + 1..self.len, i);
        self.len -= 1;
        Some(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_soft_pluck_starts_at_full_level_and_then_decays() {
        let mut env = Envelope::NEW;
        assert_eq!(env.follow(0, 0.001), 1.0, "nothing measured yet");
        assert_eq!(env.follow(12, 0.01), 1.0);
        assert_eq!(env.follow(20, 0.03), 1.0, "still rising");
        assert_eq!(env.follow(10, 0.5), 0.5);
        assert_eq!(env.follow(0, 1.0), 0.0);
        assert_eq!(env.follow(60, 1.1), 1.0, "never above 1");
    }

    #[test]
    fn bends_are_thinned_but_always_come_home() {
        let mut bend = Bend::STRAIGHT;
        assert_eq!(bend.follow(0.004, 0.0), None);
        assert_eq!(bend.follow(0.012, 0.0), Some(0.012), "small steps add up");
        assert_eq!(bend.follow(0.0099, 0.0), None);
        bend.follow(0.0125, 0.0);
        assert_eq!(bend.follow(0.0, 0.0), Some(0.0));
    }

    #[test]
    fn a_string_that_is_off_sounds_in_tune_and_bends_in_full() {
        let mut bend = Bend::on_a_string_off_by(0.2);
        assert_eq!(bend.follow(0.0, 0.0), None, "nothing measured yet");
        assert_eq!(bend.follow(0.2, 0.0), None, "just as expected");
        assert_eq!(bend.follow(1.2, 0.1), Some(1.0));
        assert_eq!(bend.semis, 1.2, "the tuner sees the truth");
        assert_eq!(bend.follow(0.0, 1.0), Some(-0.2));
        assert_eq!(bend.before_reset(1.001), Some(1.0), "that was the end");
        assert_eq!(bend.before_reset(1.1), None);
    }
}
