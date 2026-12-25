//! The notes a player is holding, so that every one of them ends.

use crate::PlayerId;
use rh_model::{NoteId, PerfEvent, TrackId};

/// More than any pair of hands with a pedal holds.
const MOST: usize = 64;

/// One held note. Who heard it begin also hears the rest of it, in the same way: a note that began
/// one loop later has to end one loop later.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Voice {
    pub note: NoteId,
    pub track: TrackId,
    /// One bit per player.
    pub heard_by: u16,
    pub later_for: u16,
}

#[derive(Debug, Default)]
pub(crate) struct Voices(Vec<Voice>);

impl Voices {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Remember a new note. Returns one that has to end first: the same one struck again, or the
    /// oldest when there are too many.
    pub fn begin(&mut self, voice: Voice) -> Option<Voice> {
        let again = self.0.iter().position(|v| v.note == voice.note);
        let ends = again.or((self.0.len() >= MOST).then_some(0));
        let ended = ends.map(|i| self.0.remove(i));
        self.0.push(voice);
        ended
    }

    /// This listener starts afresh and knows nothing of the notes held now.
    pub fn forget_listener(&mut self, player: PlayerId) {
        for voice in &mut self.0 {
            voice.heard_by &= !(1 << player);
        }
    }

    /// The held note an event is about. An `Off` lets go of it.
    pub fn follow(&mut self, ev: &PerfEvent) -> Option<Voice> {
        let place = self.0.iter().position(|v| v.note == note_of(ev))?;
        Some(match ev {
            PerfEvent::Off { .. } => self.0.remove(place),
            _ => self.0[place],
        })
    }
}

pub(crate) fn note_of(ev: &PerfEvent) -> NoteId {
    match *ev {
        PerfEvent::On { note, .. }
        | PerfEvent::Off { note }
        | PerfEvent::Bend { note, .. }
        | PerfEvent::Expr { note, .. } => note,
    }
}

/// Shapes a note that sounds already. One more or less is hardly noticed.
pub(crate) fn is_shape(ev: &PerfEvent) -> bool {
    matches!(ev, PerfEvent::Bend { .. } | PerfEvent::Expr { .. })
}

/// Bring an event into range. `None` when it is no event at all.
pub(crate) fn tidy(ev: PerfEvent) -> Option<PerfEvent> {
    Some(match ev {
        PerfEvent::On {
            note,
            key,
            vel,
            string,
        } => {
            (key <= 127).then_some(())?;
            PerfEvent::On {
                note,
                key,
                vel: vel.clamp(1, 127),
                string: if string > 6 { 0 } else { string },
            }
        }
        PerfEvent::Off { note } => PerfEvent::Off { note },
        PerfEvent::Bend { note, semis } => PerfEvent::Bend {
            note,
            semis: semis.is_finite().then(|| semis.clamp(-48.0, 48.0))?,
        },
        PerfEvent::Expr { note, value } => PerfEvent::Expr {
            note,
            value: value.is_finite().then(|| value.clamp(0.0, 1.0))?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(note: NoteId) -> Voice {
        Voice {
            note,
            track: 1,
            heard_by: 0,
            later_for: 0,
        }
    }

    #[test]
    fn every_note_that_is_forgotten_is_handed_back_to_be_ended() {
        let mut voices = Voices::default();
        for note in 0..MOST as u32 {
            assert!(voices.begin(voice(note)).is_none());
        }
        assert_eq!(voices.begin(voice(5)).unwrap().note, 5, "struck again");
        assert_eq!(voices.begin(voice(999)).unwrap().note, 0, "the oldest");
        assert_eq!(voices.0.len(), MOST);
    }

    #[test]
    fn only_held_notes_can_be_shaped_or_ended() {
        let mut voices = Voices::default();
        let bend = PerfEvent::Bend {
            note: 7,
            semis: 1.0,
        };
        assert!(voices.follow(&bend).is_none());
        voices.begin(voice(7));
        assert!(voices.follow(&bend).is_some());
        assert!(voices.follow(&PerfEvent::Off { note: 7 }).is_some());
        assert!(voices.follow(&PerfEvent::Off { note: 7 }).is_none());
    }

    #[test]
    fn wild_events_are_tamed_or_dropped() {
        let on = |key, vel, string| PerfEvent::On {
            note: 1,
            key,
            vel,
            string,
        };
        assert_eq!(tidy(on(60, 0, 99)), Some(on(60, 1, 0)));
        assert_eq!(tidy(on(200, 90, 1)), None);
        let bend = |semis| PerfEvent::Bend { note: 1, semis };
        assert_eq!(tidy(bend(1e30)), Some(bend(48.0)));
        assert_eq!(tidy(bend(f32::INFINITY)), None);
        assert_eq!(
            tidy(PerfEvent::Expr {
                note: 1,
                value: f32::NAN
            }),
            None
        );
    }
}
