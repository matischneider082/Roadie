//! Strings for notes that arrive without one: single-channel mode and keyboards.
//!
//! All sounding notes are fingered together as one shape for the display, so an arpeggio settles
//! into the right chord as it grows. A note's `On` event, however, names its string at once and
//! for good, so that choice also avoids every string already named for a note that still sounds.

use crate::held::{Held, HeldNotes};
use crate::neck::{self, Finger, Hand, Place, NOWHERE};
use rh_model::STRINGS;

/// Place every sounding note, and return the string to announce for the newest one: 1..=6, or 0
/// if it is off the neck or has no string left.
pub(crate) fn finger(held: &mut HeldNotes, tuning: &[u8; STRINGS], hand: &mut Hand) -> u8 {
    let Shape { ids, places, count } = shape(held, tuning, *hand);
    for note in held.iter_mut() {
        let place = ids[..count].iter().position(|id| *id == note.id);
        (note.string, note.fret) = place.map_or(NOWHERE, |i| places[i]);
    }

    let fretted = places[..count].iter().map(|(_, fret)| *fret);
    if let Some(lowest) = fretted.filter(|fret| *fret > 0).min() {
        if count > 1 {
            hand.hold(lowest);
        } else {
            hand.reach(lowest);
        }
    }
    held.newest()
        .map_or(0, |newest| string_to_announce(held, newest, tuning, *hand))
}

struct Shape {
    ids: [u32; STRINGS],
    places: [Place; STRINGS],
    count: usize,
}

/// Finger the newest notes that are on the neck at all, six at most.
fn shape(held: &HeldNotes, tuning: &[u8; STRINGS], hand: Hand) -> Shape {
    let mut fingers = [Finger::default(); STRINGS];
    let mut ids = [0; STRINGS];
    let mut count = 0;
    let playable = |note: &&Held| neck::place_on_neck(note.key, tuning, 0).is_some();
    for note in held.iter().rev().filter(playable).take(STRINGS) {
        fingers[count] = Finger {
            key: note.key,
            shown: note.string,
        };
        ids[count] = note.id;
        count += 1;
    }
    let places = if count == 1 {
        let mut places = [NOWHERE; STRINGS];
        places[0] = neck::place_on_neck(fingers[0].key, tuning, hand.near()).unwrap_or(NOWHERE);
        places
    } else {
        neck::finger_chord(&fingers[..count], tuning, hand)
    };
    Shape { ids, places, count }
}

fn string_to_announce(held: &HeldNotes, newest: &Held, tuning: &[u8; STRINGS], hand: Hand) -> u8 {
    let free = |string: u8| {
        held.iter()
            .all(|note| note.id == newest.id || note.told != string)
    };
    if newest.string != 0 && free(newest.string) {
        return newest.string;
    }
    neck::place_on_free_strings(newest.key, tuning, hand.near(), free).map_or(0, |place| place.0)
}
