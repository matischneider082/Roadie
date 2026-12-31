//! What a new song starts with.

use crate::{
    edit::push_track,
    grooves,
    regions::{blank, insert, sort_notes, Ids},
    sounds,
};
use rh_model::*;

const BAR: Tick = PPQ * 4;
const STEP: Tick = PPQ / 4;

pub fn build(template: Template) -> Project {
    let mut p = Project {
        version: PROJECT_VERSION,
        name: "Untitled".into(),
        tempo: 86.0,
        time_sig: TimeSig::default(),
        cycle: Cycle::default(),
        metronome: Metronome::default(),
        master_volume: 0.8,
        tracks: vec![],
        sections: vec![],
        next_id: 1,
    };
    match template {
        Template::Empty => {}
        Template::JustPlay => {
            push_track(&mut p, keys());
        }
        Template::SlowSoul => slow_soul(&mut p),
    }
    p
}

fn keys() -> Patch {
    sounds::pick(Category::Keys, &["velvet-room"])
}

/// `(sixteenth, key, sixteenths long, velocity)`, one list per bar.
type Bar = &'static [(Tick, u8, Tick, u8)];

/// Eight bars in A, two phrases that lean back home at the end of each:
///
/// | Dmaj9 | C#m7 add11 | Bm9        | E13sus E9    |
/// | Amaj9 | F#m11      | Bm9  C#m7  | Dmaj9 E9sus  |
const BASS: [Bar; 8] = [
    &[
        (0, 38, 6, 92),
        (7, 38, 2, 62),
        (10, 45, 3, 74),
        (14, 40, 2, 66),
    ],
    &[
        (0, 37, 7, 90),
        (8, 37, 3, 70),
        (12, 44, 2, 64),
        (14, 37, 2, 58),
    ],
    &[
        (0, 35, 6, 92),
        (7, 35, 2, 60),
        (10, 42, 4, 74),
        (15, 39, 1, 56),
    ],
    &[
        (0, 40, 7, 92),
        (8, 40, 4, 76),
        (12, 35, 2, 64),
        (14, 32, 2, 68),
    ],
    &[
        (0, 33, 7, 94),
        (8, 40, 3, 70),
        (12, 44, 2, 62),
        (14, 40, 2, 58),
    ],
    &[
        (0, 42, 6, 90),
        (7, 42, 2, 60),
        (10, 37, 4, 74),
        (14, 40, 2, 60),
    ],
    &[
        (0, 35, 6, 90),
        (6, 42, 2, 62),
        (8, 37, 6, 84),
        (14, 37, 2, 62),
    ],
    &[
        (0, 38, 7, 92),
        (8, 40, 5, 86),
        (13, 35, 1, 58),
        (14, 37, 2, 70),
    ],
];

/// Close voices that move as little as they can. `(sixteenth, sixteenths long, keys)`.
const PAD: [&[(Tick, Tick, [u8; 4])]; 8] = [
    &[(0, 16, [54, 57, 61, 64])],
    &[(0, 16, [52, 56, 59, 66])],
    &[(0, 16, [54, 57, 61, 62])],
    &[(0, 8, [57, 61, 62, 66]), (8, 8, [56, 59, 62, 66])],
    &[(0, 16, [56, 59, 61, 64])],
    &[(0, 16, [57, 59, 61, 64])],
    &[(0, 8, [57, 61, 62, 66]), (8, 8, [56, 59, 64, 66])],
    &[(0, 8, [57, 61, 64, 66]), (8, 8, [57, 59, 62, 66])],
];

fn slow_soul(p: &mut Project) {
    p.name = "Slow soul".into();
    p.cycle = Cycle {
        on: true,
        start: 0,
        end: 8 * BAR,
    };
    push_track(p, keys());

    let bass = BASS.iter().enumerate().flat_map(|(bar, notes)| {
        notes.iter().map(move |&(at, key, len, vel)| {
            // A finger lifts a little early and lands a little late.
            let start = bar as Tick * BAR + at * STEP + if at == 0 { 4 } else { 12 };
            (start, len * STEP - 30, key, vel)
        })
    });
    let sound = sounds::pick(Category::Bass, &["molasses-bass", "flatwound"]);
    add_part(p, sound, 0.6, "Bass", bass.collect());

    let pad = PAD.iter().enumerate().flat_map(|(bar, chords)| {
        chords.iter().flat_map(move |&(at, len, keys)| {
            let start = bar as Tick * BAR + at * STEP;
            keys.into_iter().enumerate().map(move |(i, key)| {
                let vel = 62 - (i as u8 % 2) * 8;
                (start + i as Tick * 6, len * STEP - 40, key, vel)
            })
        })
    });
    let sound = sounds::pick(Category::Pads, &["silver-screen-strings", "velvet-strings"]);
    add_part(p, sound, 0.56, "Pad", pad.collect());

    if let Some(groove) = grooves::find("slow-soul") {
        let notes = groove.notes(p.time_sig, 8);
        let notes = notes
            .into_iter()
            .map(|n| (n.start, n.len, n.key, n.vel))
            .collect();
        let kit = sounds::pick(Category::Drums, &["soft-shoe-brushes", "slow-soul-kit"]);
        add_part(p, kit, 0.76, &groove.name, notes);
    }
}

/// `(start, len, key, vel)`.
type Written = (Tick, Tick, u8, u8);

fn add_part(p: &mut Project, sound: Patch, volume: f32, name: &str, notes: Vec<Written>) {
    push_track(p, sound);
    let mut ids = Ids(&mut p.next_id);
    let mut region = blank(ids.next(), name, 0, 8 * BAR);
    region.notes = notes
        .into_iter()
        .map(|(start, len, key, vel)| Note {
            id: ids.next(),
            start,
            len,
            key,
            vel,
            string: 0,
            bends: vec![],
            expr: vec![],
        })
        .collect();
    sort_notes(&mut region.notes);
    if let Some(track) = p.tracks.last_mut() {
        track.mix.volume = volume;
        insert(&mut track.regions, region);
    }
}
