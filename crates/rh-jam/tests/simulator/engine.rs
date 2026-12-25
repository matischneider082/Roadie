//! Stands for a sound engine: knows which notes are sounding and complains about every event that
//! makes no sense.

use rh_jam::{Ms, PlayerId};
use rh_model::{NoteId, PerfEvent, TrackId};
use std::collections::HashMap;

#[derive(Default)]
pub struct Engine {
    /// Track, whether one loop later, and since when.
    sounding: HashMap<(PlayerId, NoteId), (TrackId, bool, Ms)>,
}

impl Engine {
    pub fn play(&mut self, now: Ms, player: PlayerId, track: TrackId, later: bool, ev: PerfEvent) {
        match ev {
            PerfEvent::On { note, key, vel, .. } => {
                assert!(key <= 127 && (1..=127).contains(&vel));
                let before = self.sounding.insert((player, note), (track, later, now));
                assert_eq!(before, None, "note {note} of {player} never ended");
            }
            PerfEvent::Off { note } => {
                let begun = self.sounding.remove(&(player, note));
                let (began_on, began_later, _) = begun.expect("the end of a note nobody heard");
                assert_eq!((began_on, began_later), (track, later), "ends as it began");
            }
            PerfEvent::Bend { note, semis } => {
                assert!(semis.abs() <= 48.0);
                assert!(self.sounding.contains_key(&(player, note)));
            }
            PerfEvent::Expr { note, value } => {
                assert!((0.0..=1.0).contains(&value));
                assert!(self.sounding.contains_key(&(player, note)));
            }
        }
    }

    pub fn left(&mut self, player: PlayerId) {
        self.sounding.retain(|(p, _), _| *p != player);
    }

    pub fn silent(&self) -> bool {
        self.sounding.is_empty()
    }

    pub fn held(&self) -> usize {
        self.sounding.len()
    }
}
