//! The song in the pictures of the design, so that the app can be laid beside them: eight bars with chords and a bass
//! in the colours of their strings, a pad and brushes.

use crate::studio::Studio;
use rh_model::*;

const BAR: Tick = PPQ * 4;
/// The open strings, low E first.
const OPEN: [u8; 6] = [40, 45, 50, 55, 59, 64];

/// Notes while they are written down: beats from the start of the song, length in beats, key, string from the low E,
/// loudness.
struct Hit(f32, f32, u8, Option<usize>, f32);

fn chords() -> Vec<Hit> {
    /// For every bar: string and fret.
    const SHAPES: [[(usize, u8); 4]; 8] = [
        [(1, 5), (2, 3), (3, 5), (4, 5)],
        [(0, 3), (2, 3), (3, 4), (4, 5)],
        [(1, 3), (2, 2), (3, 4), (4, 3)],
        [(0, 5), (2, 5), (3, 5), (4, 5)],
        [(1, 5), (2, 3), (3, 5), (4, 5)],
        [(0, 3), (2, 3), (3, 4), (4, 5)],
        [(1, 7), (2, 5), (3, 7), (4, 8)],
        [(0, 5), (2, 5), (3, 6), (4, 5)],
    ];
    /// On the high e: fret, beat, length.
    const TOP: [(u8, f32, f32); 8] = [
        (5, 2.0, 0.45),
        (7, 2.5, 0.9),
        (3, 2.0, 0.45),
        (5, 2.9, 0.45),
        (8, 2.0, 0.8),
        (7, 2.0, 1.4),
        (7, 2.0, 0.45),
        (5, 2.5, 0.95),
    ];
    let mut hits = vec![];
    for (bar, (shape, top)) in SHAPES.iter().zip(TOP).enumerate() {
        let start = bar as f32 * 4.0;
        for (n, (at, len)) in [(0.0, 1.4), (2.0, 0.4), (2.5, 1.3)].into_iter().enumerate() {
            for (i, (string, fret)) in shape.iter().enumerate() {
                if n == 1 && i == 0 {
                    continue;
                }
                let loud = 0.55 + 0.35 * ((bar * 7 + n * 3 + i * 5) % 11) as f32 / 10.0;
                let len = len - (i % 2) as f32 * 0.06;
                let key = OPEN[*string] + fret;
                let at = start + at + i as f32 * 0.02;
                hits.push(Hit(at, len, key, Some(*string), loud));
            }
        }
        let (fret, at, len) = top;
        hits.push(Hit(start + at + 0.5, len, OPEN[5] + fret, Some(5), 0.9));
    }
    hits
}

fn bass() -> Vec<Hit> {
    let roots = [
        (1, 5),
        (0, 3),
        (1, 3),
        (0, 5),
        (1, 5),
        (0, 3),
        (0, 0),
        (0, 5),
    ];
    let mut hits = vec![];
    for (bar, (string, fret)) in roots.into_iter().enumerate() {
        let (start, odd) = (bar as f32 * 4.0, bar % 2 == 1);
        let key = OPEN[string] + fret;
        let (s, up) = (Some(string), Some(string + 1));
        let last = if odd { key - 2 } else { key + 2 };
        hits.extend([
            Hit(start, 1.4, key, s, 0.85),
            Hit(start + 1.5, 0.45, key, s, 0.6),
            Hit(start + 2.5, 0.45, key + 7, up, 0.7),
            Hit(start + 3.0, 0.6, key + if odd { 5 } else { 10 }, up, 0.8),
            Hit(start + 3.6, 0.35, last, s, 0.6),
        ]);
    }
    // The design writes the bass where the strings are; it sounds an octave lower.
    hits.iter_mut().for_each(|hit| hit.2 -= 12);
    hits
}

fn pad() -> Vec<Hit> {
    let chords = [
        [62, 65, 69, 72],
        [62, 65, 67, 71],
        [60, 64, 67, 71],
        [60, 64, 67, 69],
        [62, 65, 69, 72],
        [62, 65, 67, 71],
        [59, 64, 67, 71],
        [61, 64, 67, 69],
    ];
    let bars = chords.into_iter().enumerate();
    bars.flat_map(|(bar, keys)| keys.map(|key| Hit(bar as f32 * 4.0, 3.9, key, None, 0.6)))
        .collect()
}

fn brushes() -> Vec<Hit> {
    let mut hits = vec![];
    for beat in 0..32 {
        let start = beat as f32;
        for quarter in 0..4 {
            if quarter % 2 == 0 || beat % 8 == 7 {
                let loud = if quarter == 0 { 0.55 } else { 0.35 };
                hits.push(Hit(start + quarter as f32 / 4.0, 0.14, 42, None, loud));
            }
        }
        if beat % 2 == 1 {
            hits.push(Hit(start, 0.2, 38, None, 0.8));
        }
        if beat % 4 == 0 {
            hits.push(Hit(start, 0.2, 36, None, 0.95));
        }
        if beat % 4 == 2 {
            hits.push(Hit(start + 0.5, 0.2, 36, None, 0.8));
        }
    }
    hits
}

/// One region of this song: bars `from` to `to` of `hits`.
fn region(id: u32, name: &str, hits: &[Hit], from: Tick, to: Tick) -> Region {
    let ticks = |beats: f32| (beats * PPQ as f32).round() as Tick;
    let bars = from * BAR..to * BAR;
    let inside = hits.iter().filter(|h| bars.contains(&ticks(h.0)));
    let note = |(i, h): (usize, &Hit)| Note {
        id: id * 1000 + i as u32,
        start: ticks(h.0) - bars.start,
        len: ticks(h.1),
        key: h.2,
        vel: (h.4 * 127.0) as u8,
        string: h.3.map_or(0, |s| 6 - s as u8),
        // The highest note of the sixth bar is pulled up by a tone and stays there.
        bends: if h.3 == Some(5) && ticks(h.0) / BAR == 5 {
            let up = |at: f32, value: f32| Point {
                at: ticks(at),
                value,
            };
            vec![up(0.2, 0.0), up(0.45, 0.5), up(0.6, 1.6), up(0.8, 2.0)]
        } else {
            vec![]
        },
        expr: vec![],
    };
    let mut notes: Vec<Note> = inside.enumerate().map(note).collect();
    notes.sort_by_key(|n| (n.start, n.key));
    let len = bars.end - bars.start;
    Region {
        id,
        start: bars.start,
        len,
        content_len: len,
        name: name.into(),
        muted: false,
        quantize: Quantize::default(),
        transpose: 0,
        notes,
    }
}

/// Load it, with this many tracks instead of its four when that is not 0. The first one is for the guitar.
pub fn song(studio: &mut Studio, tracks: usize) {
    let template = Template::SlowSoul;
    studio.dispatch(Action::NewProject { template });
    let mut project = studio.view().project.clone();
    let parts = [
        vec![
            region(101, "Chords", &chords(), 0, 4),
            region(102, "Chords", &chords(), 4, 8),
        ],
        vec![region(103, "Bass", &bass(), 0, 8)],
        vec![region(104, "Pad", &pad(), 0, 8)],
        vec![region(105, "Slow soul", &brushes(), 0, 8)],
    ];
    for (track, regions) in project.tracks.iter_mut().zip(parts) {
        track.regions = regions;
    }
    project.next_id = 200_000;
    let armed = project.tracks[0].id;
    let json = serde_json::to_string(&project).unwrap_or_default();
    studio.dispatch(Action::LoadProject { json });
    while studio.view().project.tracks.len() < tracks {
        let all = &studio.view().project.tracks;
        let track = all[all.len() % 4].id;
        studio.dispatch(Action::DuplicateTrack { track });
    }
    while tracks > 0 && studio.view().project.tracks.len() > tracks {
        let Some(last) = studio.view().project.tracks.last().map(|t| t.id) else {
            break;
        };
        studio.dispatch(Action::DeleteTrack { track: last });
    }
    studio.dispatch(Action::ArmTrack { track: armed });
    studio.dispatch(Action::EndGesture);
}
