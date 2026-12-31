//! A small song for tests, and ways to change it at random.

use crate::dice::Dice;
use rh_model::*;

pub fn patch(id: &str) -> Patch {
    let text = format!(
        r#"{{ "id": "{id}", "name": "Test sound", "category": "keys", "blurb": "", "layers": [],
             "motion": "none", "macros": [0.5, 0, 0.3, 0.25, 0, 0.5], "play": {{}}, "gainDb": 0 }}"#
    );
    serde_json::from_str(&text).expect("a sound")
}

pub fn note(id: NoteId, start: Tick) -> Note {
    Note {
        id,
        start,
        len: 240,
        key: 40 + (id % 40) as u8,
        vel: 90,
        string: 0,
        bends: vec![],
        expr: vec![],
    }
}

pub fn region(id: RegionId, start: Tick, notes: Vec<Note>) -> Region {
    Region {
        id,
        start,
        len: PPQ * 4,
        content_len: PPQ * 4,
        name: "Riff".into(),
        muted: false,
        quantize: Quantize::default(),
        transpose: 0,
        notes,
    }
}

pub fn track(id: TrackId, regions: Vec<Region>) -> Track {
    Track {
        id,
        name: format!("Track {id}"),
        patch: patch("test"),
        mix: Mix::default(),
        regions,
    }
}

/// Tracks 1, 2 and 3. Track 1 has regions 11 and 12, track 2 region 21, track 3 nothing.
pub fn project() -> Project {
    let riff = |from: u32| (from..from + 8).map(move |id| note(id, (id - from) as Tick * 480));
    Project {
        version: PROJECT_VERSION,
        name: "Test song".into(),
        tempo: 120.0,
        time_sig: TimeSig::default(),
        cycle: Cycle::default(),
        metronome: Metronome::default(),
        master_volume: 0.8,
        tracks: vec![
            track(
                1,
                vec![
                    region(11, 0, riff(100).collect()),
                    region(12, PPQ * 4, riff(110).collect()),
                ],
            ),
            track(2, vec![region(21, 0, riff(120).collect())]),
            track(3, vec![]),
        ],
        sections: vec![],
        next_id: 1000,
    }
}

pub fn view() -> SessionView {
    SessionView {
        project: project(),
        revision: 1,
        armed: Some(1),
        can_undo: false,
        can_redo: false,
        undo_label: String::new(),
        recording: None,
        can_capture: false,
        input: InputConfig::default(),
        mappings: vec![],
        learning: None,
        tuner: false,
        my_sounds: vec![],
        sections: vec![],
        clip: None,
        made: None,
        notice: None,
    }
}

/// One of the things people do to songs, somewhere.
pub fn scramble(dice: &mut Dice, p: &mut Project) {
    p.next_id += 1;
    let id = p.next_id;
    let at = dice.below(p.tracks.len() as u64) as usize;
    match dice.below(13) {
        10 => p.sections.push(Section {
            id,
            start: id as Tick * PPQ,
            name: ["Verse", "Chorus", ""][dice.below(3) as usize].into(),
        }),
        11 => p.sections.truncate(dice.below(3) as usize),
        12 => p.sections.iter_mut().for_each(|s| s.name.push('!')),
        0 => p.tempo = 60.0 + dice.below(100) as f32,
        1 if p.tracks.len() < MAX_TRACKS => p.tracks.push(track(id, vec![])),
        2 if p.tracks.len() > 2 => drop(p.tracks.remove(at)),
        3 => dice.shuffle(&mut p.tracks),
        4 => p.tracks[at].patch.macros[dice.below(6) as usize] = dice.unit() as f32,
        5 => p.tracks[at]
            .regions
            .push(region(id, 0, vec![note(id + 1, 0)])),
        6 => p.tracks[at].regions.truncate(1),
        _ => {
            let Some(region) = p.tracks[at].regions.first_mut() else {
                return;
            };
            match dice.below(3) {
                0 => region.notes.insert(0, note(id, 0)),
                1 => region.notes.truncate(3),
                _ => region.notes.iter_mut().for_each(|n| n.key ^= 1),
            }
        }
    }
    p.next_id += 1;
}
