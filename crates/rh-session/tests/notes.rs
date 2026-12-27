//! Whole tracks in one step: notes put on time, single notes changed, parts written. What somebody who only
//! knows the song by ear asks for is what is heard afterwards.

mod common;

use common::*;
use rh_model::*;
use rh_session::{heard, HeardNote};

/// Six chords, two in a bar, each about on beats 1 and 3: `(ticks off the beat, ticks between the strings)`.
const SLOPPY: [(Tick, Tick); 6] = [(40, 8), (-70, 15), (95, 5), (-35, 20), (110, 12), (60, 10)];
const CHORDS: [[u8; 4]; 6] = [
    [45, 60, 64, 67],
    [50, 60, 66, 69],
    [43, 59, 62, 66],
    [48, 59, 64, 67],
    [42, 57, 60, 64],
    [47, 57, 63, 66],
];

/// Recorded with the guitar, half a bar in front so that the first chord can come early too.
fn sloppy() -> (Player, TrackId) {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::SetTempo { bpm: 90.0 });
    p.start_recording(0);
    for (i, ((off, strum), keys)) in SLOPPY.iter().zip(CHORDS).enumerate() {
        let at = BAR + i as Tick * BAR / 2 + off;
        let ids: Vec<NoteId> = (0..4)
            .map(|n| p.on(at + n as Tick * strum, true, keys[n], 70 + 5 * n as u8))
            .collect();
        for id in ids {
            p.off(at + 1500, true, id);
        }
    }
    p.stop_recording(4 * BAR);
    let track = p.armed();
    assert_eq!(p.notes().len(), 24);
    (p, track)
}

fn all(p: &Player, track: TrackId) -> Vec<HeardNote> {
    let track = p.project().tracks.iter().find(|t| t.id == track).unwrap();
    heard(track, p.tempo(), 0, 100 * BAR)
}

fn right(grid: Tick) -> Tidy {
    Tidy {
        quantize: Quantize {
            grid,
            strength: 1.0,
            swing: 0.0,
        },
        roll: 0,
        behind: 0,
        drop_touches: false,
    }
}

fn tidy(p: &mut Player, track: TrackId, bars: std::ops::Range<Tick>, tidy: Tidy) -> usize {
    let (from, to, copy) = (bars.start * BAR, bars.end * BAR, false);
    p.act(Action::TidyTrack {
        track,
        from,
        to,
        tidy,
        copy,
    })
    .len()
}

/// What the engine plays is what [`heard`] tells.
fn check_heard(p: &Player, track: TrackId) {
    let mut told: Vec<_> = all(p, track)
        .iter()
        .map(|n| (n.start, n.end, n.key))
        .collect();
    told.sort_unstable();
    assert_eq!(told, played(&p.s, track));
}

#[test]
fn a_sloppy_take_comes_on_time_and_back_again() {
    let (mut p, track) = sloppy();
    let before = p.project().clone();
    let chords: Vec<Tick> = all(&p, track).iter().map(|n| n.chord).collect();
    for (i, chord) in chords.chunks(4).enumerate() {
        let at = BAR + i as Tick * BAR / 2 + SLOPPY[i].0;
        assert_eq!(chord, [at; 4], "chord {i}");
    }
    check_heard(&p, track);

    tidy(&mut p, track, 0..9, right(480));
    assert_eq!(p.s.view().undo_label, "Tidy timing");
    let notes = all(&p, track);
    for (i, chord) in notes.chunks(4).enumerate() {
        assert!(chord.iter().all(|n| n.start == BAR + i as Tick * BAR / 2));
        let mut keys: Vec<u8> = chord.iter().map(|n| n.key).collect();
        keys.sort_unstable();
        assert_eq!(keys, CHORDS[i]);
    }
    p.act(Action::Undo);
    assert_eq!(p.project(), &before);
}

#[test]
fn a_laid_back_player_is_late_by_as_much_as_was_asked_and_keeps_a_small_roll() {
    let (mut p, track) = sloppy();
    let how = Tidy {
        roll: 30,
        behind: 40,
        ..right(480)
    };
    tidy(&mut p, track, 0..9, how);
    for (i, chord) in all(&p, track).chunks(4).enumerate() {
        let off = |n: &HeardNote| n.start - BAR - i as Tick * BAR / 2;
        let roll = (SLOPPY[i].1 * 3).min(30);
        assert_eq!(off(&chord[0]), 40);
        assert_eq!(off(&chord[3]), 40 + roll, "chord {i}");
    }
    // Half the way: what is left is half as far off.
    p.act(Action::Undo);
    let mut half = right(480);
    half.quantize.strength = 0.5;
    tidy(&mut p, track, 0..9, half);
    for (i, chord) in all(&p, track).chunks(4).enumerate() {
        let off = chord[0].start - BAR - i as Tick * BAR / 2;
        assert!((off - SLOPPY[i].0 / 2).abs() <= 1, "chord {i}: {off}");
    }
    // No grid: everything only comes later.
    p.act(Action::Undo);
    let before = all(&p, track);
    let later = Tidy {
        behind: 25,
        ..right(0)
    };
    tidy(&mut p, track, 0..9, later);
    for (a, b) in before.iter().zip(all(&p, track)) {
        assert_eq!((a.start + 25, a.key), (b.start, b.key));
    }
}

#[test]
fn only_the_bars_that_were_asked_for_change_and_an_early_chord_belongs_to_its_beat() {
    let (mut p, track) = sloppy();
    // The region had been tidied as a whole before, which is heard and has to stay where it is not touched.
    let region = p.regions()[0].id;
    let quantize = Quantize {
        grid: 240,
        strength: 0.5,
        swing: 0.3,
    };
    p.act(Action::QuantizeRegion { region, quantize });
    p.act(Action::EndGesture);
    let before = all(&p, track);
    // Bar 2 of 1, 2, 3 in the take: chords 2 and 3. Make chord 2 early first.
    let early = before[8..12].iter().map(|n| NoteEdit {
        id: n.id,
        start: Some(n.start - 150),
        ..NoteEdit::default()
    });
    p.act(Action::EditNotes {
        track,
        edits: early.collect(),
    });
    assert_eq!(p.regions()[0].quantize.grid, 0, "written out");
    let moved = all(&p, track);
    assert_eq!(moved[..8], before[..8]);
    assert_eq!(moved[12..], before[12..]);
    assert!(moved[8].start < 2 * BAR);

    tidy(&mut p, track, 2..3, right(480));
    let after = all(&p, track);
    assert_eq!(after[..8], before[..8]);
    assert_eq!(after[16..], before[16..]);
    assert!(after[8..12].iter().all(|n| n.start == 2 * BAR));
    assert!(after[12..16].iter().all(|n| n.start == 2 * BAR + BAR / 2));
    check_heard(&p, track);

    // Nothing there: it says so, and there is no step to undo.
    let label = p.s.view().undo_label.clone();
    let revision = p.s.view().revision;
    assert_eq!(tidy(&mut p, track, 20..30, right(480)), 0);
    assert_eq!(p.notice(), "There are no notes to tidy there.");
    assert_eq!(
        (&p.s.view().undo_label, p.s.view().revision),
        (&label, revision)
    );
}

#[test]
fn swing_delays_every_second_line_and_the_last_chord_never_falls_off_the_edge() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    p.act(Action::AddRegion {
        track,
        start: 0,
        len: BAR,
    });
    let region = p.regions()[0].id;
    for (i, start) in [10, 470, 950, 1450, BAR - 20].into_iter().enumerate() {
        let note = new_note(start, 300, 60 + i as u8);
        p.act(Action::AddNote { region, note });
    }
    let mut how = right(480);
    how.quantize.swing = 1.0;
    tidy(&mut p, track, 0..1, how);
    let starts: Vec<Tick> = all(&p, track).iter().map(|n| n.start).collect();
    // The next line for the last one is outside of the region.
    assert_eq!(starts, [0, 640, 960, 1600, BAR - 20]);
}

#[test]
fn a_loop_is_tidied_in_every_repeat() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    p.act(Action::AddRegion {
        track,
        start: 2 * BAR,
        len: BAR,
    });
    let region = p.regions()[0].id;
    for (start, key) in [(30, 60), (990, 62)] {
        let note = new_note(start, 300, key);
        p.act(Action::AddNote { region, note });
    }
    let len = 4 * BAR;
    p.act(Action::ResizeRegion { region, len });
    p.act(Action::TransposeRegion {
        region,
        semitones: 5,
    });
    // Only the third repeat was named, and only its first beat.
    p.act(Action::TidyTrack {
        track,
        from: 4 * BAR,
        to: 4 * BAR + 480,
        tidy: right(240),
        copy: false,
    });
    let notes = all(&p, track);
    let places: Vec<(Tick, u8)> = notes.iter().map(|n| (n.start % BAR, n.key)).collect();
    assert_eq!(places, [(0, 65), (990, 67)].repeat(4));
    check_heard(&p, track);
    // A place in any repeat is a place in the loop, and a key is the one that is heard.
    p.act(Action::EditNotes {
        track,
        edits: vec![NoteEdit {
            id: notes[1].id,
            start: Some(5 * BAR + 480),
            key: Some(70),
            ..NoteEdit::default()
        }],
    });
    let notes = all(&p, track);
    let places: Vec<(Tick, u8)> = notes.iter().map(|n| (n.start % BAR, n.key)).collect();
    assert_eq!(places, [(0, 65), (480, 70)].repeat(4));
    // From the middle on, without looking at what comes before.
    let song = &p.project().tracks[0];
    assert_eq!(heard(song, p.tempo(), 4 * BAR, 5 * BAR), notes[4..6]);
}

#[test]
fn touches_are_dropped_only_when_asked_and_a_hammer_on_survives() {
    let (mut p, track) = sloppy();
    let region = p.regions()[0].id;
    let at = p.regions()[0].notes[0].start;
    let touch = NewNote {
        vel: 12,
        ..new_note(at + 700, 50, 76)
    };
    // Soft but long, and short but loud: both are music.
    let soft = NewNote {
        vel: 12,
        ..new_note(at + 900, 900, 77)
    };
    let short = new_note(at + 1100, 50, 79);
    // A slide on the string of the first note, half a sixteenth later.
    let slide = NewNote {
        string: 6,
        ..new_note(at + 40, 900, 47)
    };
    for note in [touch, soft, short, slide] {
        p.act(Action::AddNote { region, note });
    }
    let mut first = p.regions()[0].notes[0].clone();
    (first.string, first.len) = (6, 40);
    p.act(Action::UpdateNotes {
        region,
        notes: vec![first],
    });
    let keys = |p: &Player| -> Vec<u8> { all(p, track).iter().map(|n| n.key).collect() };
    let marked: Vec<u8> = all(&p, track)
        .iter()
        .filter(|n| n.touch)
        .map(|n| n.key)
        .collect();
    assert_eq!(marked, [76]);

    tidy(&mut p, track, 0..9, right(240));
    assert!(keys(&p).contains(&76));
    let place = |p: &Player, key| all(p, track).iter().find(|n| n.key == key).unwrap().start;
    assert_eq!((place(&p, 45), place(&p, 47)), (BAR, BAR + 40));
    let how = Tidy {
        drop_touches: true,
        ..right(240)
    };
    tidy(&mut p, track, 0..9, how);
    let left = keys(&p);
    assert!(!left.contains(&76) && left.contains(&77) && left.contains(&79));
}

#[test]
fn a_tidied_copy_leaves_the_original_alone() {
    let (mut p, track) = sloppy();
    p.act(Action::AddGroove {
        groove: rh_session::catalog().grooves[0].id.clone(),
        start: 0,
        bars: 2,
    });
    let before = p.project().clone();
    p.act(Action::TidyTrack {
        track,
        from: 0,
        to: 9 * BAR,
        tidy: right(480),
        copy: true,
    });
    let tracks = &p.project().tracks;
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[0].regions, before.tracks[0].regions);
    assert!(tracks[0].mix.mute && !tracks[1].mix.mute);
    // The guitar goes along, or the player would no longer hear themselves.
    let copy = tracks[1].id;
    assert_eq!(p.armed(), copy);
    assert!(all(&p, copy).iter().all(|n| n.start % 480 == 0));
    p.act(Action::Undo);
    assert_eq!(p.project(), &before);
    assert_eq!(p.armed(), track, "and comes back, not to the drums");
}

#[test]
fn a_part_takes_the_place_of_the_original() {
    let (mut p, track) = sloppy();
    let mix = Mix {
        volume: 0.6,
        ..Mix::default()
    };
    p.act(Action::SetMix { track, mix });
    let before = p.project().clone();
    let patch = Box::new(before.tracks[0].patch.clone());
    // Played behind the beat, so the last chord rings a little over the bar line.
    let notes: Vec<NewNote> = (0..4)
        .map(|i| new_note(4 * BAR + i * 960 + 40, 960, 60 + i as u8))
        .collect();
    let part = |mute| Action::AddPart {
        name: "Lazy Keys".into(),
        patch: patch.clone(),
        notes: notes.clone(),
        mute,
    };
    p.act(part(Some(track)));
    assert_eq!(p.s.view().undo_label, "Add part");
    let tracks = &p.project().tracks;
    assert_eq!((tracks.len(), tracks[1].name.as_str()), (2, "Lazy Keys"));
    assert!(tracks[0].mix.mute && !tracks[1].mix.mute && tracks[1].mix.volume == 0.6);
    let region = &tracks[1].regions[0];
    assert_eq!((region.start, region.len), (4 * BAR, BAR));
    let new = tracks[1].id;
    assert_eq!(p.armed(), new);
    let starts: Vec<Tick> = all(&p, new).iter().map(|n| n.start - 4 * BAR).collect();
    assert_eq!(starts, [40, 1000, 1960, 2920]);
    p.act(Action::Undo);
    assert_eq!((p.project(), p.armed()), (&before, track));

    // On its own it leaves the guitar where it is.
    p.act(part(None));
    assert_eq!(p.armed(), track);
    assert!(!p.project().tracks[0].mix.mute);
    p.act(part(None));
    assert_eq!(p.project().tracks[2].name, "Lazy Keys 2");
    while p.project().tracks.len() < MAX_TRACKS {
        p.act(part(None));
    }
    let revision = p.s.view().revision;
    p.act(part(Some(track)));
    assert_eq!(p.s.view().revision, revision);
    assert!(p.notice().contains("16 tracks"), "{}", p.notice());
}

#[test]
fn one_wrong_edit_changes_nothing() {
    let (mut p, track) = sloppy();
    let before = p.project().clone();
    let ids: Vec<NoteId> = all(&p, track).iter().map(|n| n.id).collect();
    let edits = vec![
        NoteEdit {
            id: ids[0],
            delete: true,
            ..NoteEdit::default()
        },
        NoteEdit {
            id: ids[1],
            start: Some(50 * BAR),
            ..NoteEdit::default()
        },
    ];
    p.act(Action::EditNotes { track, edits });
    assert_eq!(p.project(), &before);
    assert!(p.notice().contains("out of its region"), "{}", p.notice());
    let edits = vec![NoteEdit {
        id: ids[1],
        vel: Some(99),
        len: Some(480),
        ..NoteEdit::default()
    }];
    p.act(Action::EditNotes { track, edits });
    let note = all(&p, track)[1];
    assert_eq!((note.vel, note.end - note.start), (99, 480));
    assert_eq!(p.s.view().undo_label, "Edit notes");
}

#[test]
fn name_and_mix_of_a_track_change_in_one_step() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let (name, mix) = (p.project().tracks[0].name.clone(), Mix::default());
    let mute = Mix { mute: true, ..mix };
    for (name, mix, label) in [
        (name.as_str(), mute, "Mute track"),
        ("Original", mute, "Rename track"),
        ("First take", mix, "Change track"),
    ] {
        let name = name.to_owned();
        p.act(Action::SetTrack { track, name, mix });
        assert_eq!(p.s.view().undo_label, label);
    }
    p.act(Action::Undo);
    let track = &p.project().tracks[0];
    assert_eq!((track.name.as_str(), track.mix.mute), ("Original", true));
}

/// One region from the start of the song with these notes: `(start, length, key)`.
fn region_of(p: &mut Player, len: Tick, notes: &[(Tick, Tick, u8)]) -> RegionId {
    let (track, start) = (p.armed(), 0);
    p.act(Action::AddRegion { track, start, len });
    let region = p.regions()[0].id;
    for (start, len, key) in notes {
        let note = new_note(*start, *len, *key);
        p.act(Action::AddNote { region, note });
    }
    region
}

#[test]
fn a_coarse_grid_does_not_throw_notes_together() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    // Eighths by somebody who is not steady, all different keys, and a straggler after the third beat.
    let starts = [30, 500, 990, 1400, 1900, 1980, 2420, 2850, 3390];
    let notes: Vec<_> = starts.iter().zip(60..).map(|(s, k)| (*s, 200, k)).collect();
    region_of(&mut p, BAR, &notes);
    tidy(&mut p, track, 0..1, right(960));
    let after: Vec<Tick> = all(&p, track).iter().map(|n| n.start).collect();
    // On the beats, the straggler with them, and the eighths between them where they were: 500 is 47 parts of 96 on
    // the way from 30 to 990. The last one would belong to the bar line after the region.
    assert_eq!(after, [0, 470, 960, 1393, 1920, 1920, 2445, 2880, 3390]);
    check_heard(&p, track);
}

#[test]
fn a_key_that_is_struck_again_neither_overlaps_nor_becomes_one_note() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    // Early and held until the next one, which comes late. Then the same key twice within 50 ms.
    let notes = [
        (440, 1000, 60),
        (1445, 400, 60),
        (2380, 40, 62),
        (2430, 700, 62),
    ];
    region_of(&mut p, BAR, &notes);
    tidy(&mut p, track, 0..1, right(480));
    let after: Vec<_> = all(&p, track)
        .iter()
        .map(|n| (n.start, n.end - n.start, n.key))
        .collect();
    assert_eq!(after[..2], [(480, 960, 60), (1440, 400, 60)]);
    assert_eq!(after[2..], [(2400, 40, 62), (2450, 700, 62)]);
}

#[test]
fn without_its_first_note_a_tidied_chord_stays_where_it_is_heard() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    // The first note is nearer to beat 1, the others to the eighth after it, and all are heard on beat 1.
    let notes = [(230, 500, 60), (250, 500, 64), (260, 500, 67)];
    let region = region_of(&mut p, BAR, &notes);
    let quantize = right(480).quantize;
    p.act(Action::QuantizeRegion { region, quantize });
    let before = all(&p, track);
    assert!(before.iter().all(|n| n.start == 0));
    let edits = vec![NoteEdit {
        id: before[0].id,
        delete: true,
        ..NoteEdit::default()
    }];
    p.act(Action::EditNotes { track, edits });
    let places =
        |notes: &[HeardNote]| -> Vec<_> { notes.iter().map(|n| (n.id, n.start)).collect() };
    assert_eq!(places(&all(&p, track)), places(&before[1..]));
}

#[test]
fn a_written_part_has_one_finger_for_each_key() {
    let mut p = Player::new(Template::JustPlay);
    let patch = Box::new(p.project().tracks[0].patch.clone());
    // Held over the next one, which is there twice.
    let notes = vec![
        new_note(0, 3000, 60),
        new_note(960, 480, 60),
        new_note(960, 960, 60),
        new_note(960, 960, 64),
    ];
    p.act(Action::AddPart {
        name: "Bass".into(),
        patch,
        notes,
        mute: None,
    });
    let written: Vec<_> = p.project().tracks[1].regions[0]
        .notes
        .iter()
        .map(|n| (n.start, n.len, n.key))
        .collect();
    assert_eq!(written, [(0, 960, 60), (960, 960, 60), (960, 960, 64)]);
}

#[test]
fn selected_region_preview_then_apply_is_one_undo_step_without_double_quantizing() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let raw_notes = [(60, 360, 60), (540, 360, 64), (1020, 360, 67)];
    let region = region_of(&mut p, BAR, &raw_notes);
    p.act(Action::EndGesture);
    let before = p.project().clone();
    let before_starts: Vec<Tick> = p.regions()[0].notes.iter().map(|n| n.start).collect();

    // Live non-destructive preview updates audible playback without mutating raw note starts.
    let preview = Quantize {
        grid: 480,
        strength: 0.5,
        swing: 0.5,
    };
    p.act(Action::QuantizeRegion {
        region,
        quantize: Quantize {
            grid: 480,
            strength: 0.85,
            swing: 0.0,
        },
    });
    p.act(Action::QuantizeRegion {
        region,
        quantize: preview,
    });
    let during_preview: Vec<Tick> = p.regions()[0].notes.iter().map(|n| n.start).collect();
    assert_eq!(
        during_preview, before_starts,
        "preview stays non-destructive"
    );
    check_heard(&p, track);

    // Explicit apply rebases onto pre-preview notes so strength=0.5 is applied once and merges into one undo step.
    let applied = Tidy {
        quantize: preview,
        roll: 30,
        behind: 0,
        drop_touches: false,
    };
    p.act(Action::TidyTrack {
        track,
        from: 0,
        to: BAR,
        tidy: applied,
        copy: false,
    });
    p.act(Action::EndGesture);
    assert_eq!(
        p.regions()[0].quantize.grid,
        0,
        "settled into raw MIDI notes"
    );
    // Expected single-pass 50% pull with 50% 1/8-note swing (lines at 0, 560, 960):
    // 60 -> 30, 540 -> 550, 1020 -> 990.
    let settled: Vec<Tick> = p.regions()[0].notes.iter().map(|n| n.start).collect();
    assert_eq!(settled, [30, 550, 990]);
    check_heard(&p, track);

    // Persistence round-trip keeps the committed MIDI rhythm and audible engine output intact.
    let saved_json = p.s.to_json();
    let mut reloaded = Player::new(Template::Empty);
    reloaded.act(Action::LoadProject { json: saved_json });
    let reloaded_starts: Vec<Tick> = reloaded.project().tracks[0].regions[0]
        .notes
        .iter()
        .map(|n| n.start)
        .collect();
    assert_eq!(reloaded_starts, [30, 550, 990]);
    check_heard(&reloaded, reloaded.project().tracks[0].id);

    // Single Undo returns directly to the exact pre-preview project; single Redo restores the fix.
    let after_apply = p.project().clone();
    p.act(Action::Undo);
    assert_eq!(p.project(), &before);
    check_heard(&p, track);
    p.act(Action::Redo);
    assert_eq!(p.project(), &after_apply);
    check_heard(&p, track);
}

#[test]
fn cancelling_preview_restores_region_and_leaves_no_undo_step() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let region = region_of(&mut p, BAR, &[(50, 300, 60), (530, 300, 64)]);
    let initial = p.regions()[0].quantize;
    p.act(Action::EndGesture);
    let before = p.project().clone();
    let before_label = p.s.view().undo_label.clone();

    // Preview several values, then cancel by restoring the initial quantize within the same gesture.
    p.act(Action::QuantizeRegion {
        region,
        quantize: Quantize {
            grid: 480,
            strength: 1.0,
            swing: 0.25,
        },
    });
    p.act(Action::QuantizeRegion {
        region,
        quantize: initial,
    });
    p.act(Action::EndGesture);
    assert_eq!(p.project(), &before);
    assert_eq!(p.s.view().undo_label, before_label);
    check_heard(&p, track);
}

#[test]
fn selected_region_midi_rhythm_fix_leaves_outside_regions_and_other_tracks_unchanged() {
    let mut p = Player::new(Template::JustPlay);
    let track1 = p.armed();
    let preset = p.project().tracks[0].patch.id.clone();
    p.act(Action::AddTrack { preset });
    let track2 = p.project().tracks[1].id;

    // Place two adjacent regions on an off-grid boundary (BAR + 10) plus a third region on track 2.
    let boundary = BAR + 10;
    p.act(Action::AddRegion {
        track: track1,
        start: 0,
        len: boundary,
    });
    p.act(Action::AddRegion {
        track: track1,
        start: boundary,
        len: BAR,
    });
    p.act(Action::AddRegion {
        track: track2,
        start: 0,
        len: BAR,
    });
    let r_selected = p.project().tracks[0].regions[0].id;
    let r_neighbour = p.project().tracks[0].regions[1].id;
    let r_other_track = p.project().tracks[1].regions[0].id;

    for (start, key) in [(45, 60), (525, 64)] {
        p.act(Action::AddNote {
            region: r_selected,
            note: new_note(start, 300, key),
        });
    }
    // Boundary note at local tick 0 (song tick BAR + 10) snaps backward to BAR (< boundary) if isolation fails.
    for (start, key) in [(0, 67), (515, 72)] {
        p.act(Action::AddNote {
            region: r_neighbour,
            note: new_note(start, 300, key),
        });
    }
    p.act(Action::AddNote {
        region: r_other_track,
        note: new_note(55, 300, 48),
    });
    p.act(Action::EndGesture);

    let neighbour_before = p.project().tracks[0].regions[1].clone();
    let other_track_before = p.project().tracks[1].clone();

    p.act(Action::TidyTrack {
        track: track1,
        from: 0,
        to: boundary,
        tidy: right(480),
        copy: false,
    });

    // Selected region snapped cleanly to 1/8 notes, while adjacent and other-track regions stayed identical.
    let fixed: Vec<Tick> = p.project().tracks[0].regions[0]
        .notes
        .iter()
        .map(|n| n.start)
        .collect();
    assert_eq!(fixed, [0, 480]);
    assert_eq!(p.project().tracks[0].regions[1], neighbour_before);
    assert_eq!(p.project().tracks[1], other_track_before);
}

#[test]
fn empty_muted_and_out_of_range_midi_rhythm_requests_fail_safely() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    p.act(Action::AddRegion {
        track,
        start: 0,
        len: BAR,
    });
    let empty_region = p.project().tracks[0].regions[0].id;
    p.act(Action::EndGesture);
    let rev = p.s.view().revision;

    // Empty region refuses cleanly without mutating revision.
    p.act(Action::TidyTrack {
        track,
        from: 0,
        to: BAR,
        tidy: right(480),
        copy: false,
    });
    assert_eq!(p.notice(), "There are no notes to tidy there.");
    assert_eq!(p.s.view().revision, rev);

    // Muted region with notes also refuses cleanly without mutating notes.
    p.act(Action::AddNote {
        region: empty_region,
        note: new_note(70, 300, 60),
    });
    p.act(Action::MuteRegion {
        region: empty_region,
        muted: true,
    });
    p.act(Action::EndGesture);
    let muted_snapshot = p.project().clone();
    p.act(Action::TidyTrack {
        track,
        from: 0,
        to: BAR,
        tidy: right(480),
        copy: false,
    });
    assert_eq!(p.notice(), "There are no notes to tidy there.");
    assert_eq!(p.project(), &muted_snapshot);

    // Unmuted region with out-of-range strength/swing/grid clamps safely instead of panicking or producing NaN.
    p.act(Action::MuteRegion {
        region: empty_region,
        muted: false,
    });
    p.act(Action::TidyTrack {
        track,
        from: 0,
        to: BAR,
        tidy: Tidy {
            quantize: Quantize {
                grid: 480,
                strength: f32::NAN,
                swing: 5.0,
            },
            roll: 99_999,
            behind: -99_999,
            drop_touches: false,
        },
        copy: false,
    });
    assert!(p.project().tracks[0].regions[0].notes[0].start >= 0);
}

#[test]
fn transport_auditioning_during_quantize_preview_preserves_cancel_and_single_undo() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let region = region_of(&mut p, BAR, &[(60, 360, 60), (540, 360, 64)]);
    // Reload so the undo stack starts empty before previewing.
    let clean_json = p.s.to_json();
    p.act(Action::LoadProject { json: clean_json });
    let before = p.project().clone();
    let initial = p.regions()[0].quantize;
    assert!(!p.s.view().can_undo);

    // Auditioning with PlayStop, Seek, Rewind, and Panic must not split the open quantize preview gesture.
    let preview = Quantize {
        grid: 480,
        strength: 0.5,
        swing: 0.5,
    };
    p.act(Action::QuantizeRegion {
        region,
        quantize: preview,
    });
    p.act(Action::PlayStop);
    p.act(Action::Seek { tick: 480 });
    p.act(Action::PlayStop);
    p.act(Action::Rewind);
    p.act(Action::Panic);
    p.act(Action::QuantizeRegion {
        region,
        quantize: initial,
    });
    p.act(Action::EndGesture);
    assert_eq!(p.project(), &before);
    assert!(!p.s.view().can_undo);

    // Previewing, auditioning playback, tweaking, and applying still collapses into exactly one undo step.
    p.act(Action::QuantizeRegion {
        region,
        quantize: Quantize {
            grid: 480,
            strength: 0.85,
            swing: 0.0,
        },
    });
    p.act(Action::PlayStop);
    p.act(Action::Seek { tick: 240 });
    p.act(Action::PlayStop);
    p.act(Action::QuantizeRegion {
        region,
        quantize: preview,
    });
    p.act(Action::TidyTrack {
        track,
        from: 0,
        to: BAR,
        tidy: Tidy {
            quantize: preview,
            roll: 30,
            behind: 0,
            drop_touches: false,
        },
        copy: false,
    });
    p.act(Action::EndGesture);
    assert_eq!(p.regions()[0].quantize.grid, 0);
    let settled: Vec<Tick> = p.regions()[0].notes.iter().map(|n| n.start).collect();
    assert_eq!(settled, [30, 550]);

    p.act(Action::Undo);
    assert_eq!(p.project(), &before);
    assert!(!p.s.view().can_undo);

    p.act(Action::Redo);
    let redone: Vec<Tick> = p.regions()[0].notes.iter().map(|n| n.start).collect();
    assert_eq!(redone, [30, 550]);

    // Non-quantize gestures continue ending across transport actions as before.
    p.act(Action::Undo);
    p.act(Action::TransposeRegion {
        region,
        semitones: 2,
    });
    p.act(Action::PlayStop);
    p.act(Action::PlayStop);
    p.act(Action::TransposeRegion {
        region,
        semitones: 0,
    });
    assert!(p.s.view().can_undo);
    assert_eq!(p.s.view().undo_label, "Transpose region");
}
