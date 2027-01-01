//! Others in a live session: their notes in the recording, and their names on what they change.

mod common;

use common::*;
use rh_model::*;

/// The host's track, Ana's and Ben's. Two bars go round.
fn band() -> (Player, TrackId, TrackId) {
    let mut p = Player::new(Template::JustPlay);
    let cycle = Cycle {
        on: true,
        start: 0,
        end: 2 * BAR,
    };
    p.act(Action::SetCycle { cycle });
    let mut join = |name: &str| {
        let (id, cmds) = p.s.add_player_track(name, "studio-kit").unwrap();
        p.books.apply(&cmds);
        id
    };
    let (ana, ben) = (join("Ana"), join("Ben"));
    p.books.check(&p.s);
    (p, ana, ben)
}

const ANA: u8 = 2;
const BEN: u8 = 3;

/// The playhead is here now.
fn at(p: &mut Player, tick: Tick) {
    p.status(TransportState::Recording, tick as f64);
}

fn wrap(p: &mut Player) {
    p.event(EngineEvent::CycleWrapped);
}

#[test]
fn a_pass_holds_what_everybody_played_and_undo_takes_it_off_as_one() {
    let (mut p, ana, ben) = band();
    let before = p.project().clone();
    p.start_recording(0);
    p.note(0, 400, 60);
    at(&mut p, 1000);
    // Both number their notes the same, and hear the song a moment late.
    p.guest_on(ANA, ana, 960, 7, 62);
    p.guest_on(BEN, ben, 990, 7, 64);
    at(&mut p, 1500);
    p.guest_off(BEN, ben, 1390, 7);
    at(&mut p, 2000);
    p.guest_off(ANA, ana, 1960, 7);
    let preview = p.s.view().recording.clone().unwrap();
    assert_eq!(preview.notes.len(), 1, "the preview is the host's own");
    at(&mut p, 2 * BAR - 10);
    wrap(&mut p);
    assert_eq!(p.notes(), [(0, 400, 60)]);
    assert_eq!(p.notes_on(ana), [(960, 1000, 62)]);
    assert_eq!(p.notes_on(ben), [(990, 400, 64)]);
    assert_eq!(p.s.view().undo_label, "Record take");
    p.act(Action::Undo);
    let bare = |p: &Project| Project {
        next_id: 0,
        ..p.clone()
    };
    assert_eq!(bare(p.project()), bare(&before));
    p.act(Action::Redo);
    assert_eq!(p.notes_on(ana).len() + p.notes_on(ben).len(), 2);
}

#[test]
fn a_recording_in_which_only_guests_play() {
    let (mut p, ana, _) = band();
    p.start_recording(0);
    at(&mut p, 500);
    p.guest_on(ANA, ana, 400, 1, 62);
    assert!(p.s.view().can_undo && p.s.view().undo_label == "Record take");
    p.act(Action::Undo);
    p.guest_off(ANA, ana, 450, 1);
    p.guest_on(ANA, ana, 480, 2, 65);
    p.guest_off(ANA, ana, 900, 2);
    p.stop_recording(BAR);
    assert_eq!(p.notes_on(ana), [(480, 420, 65)], "the first was undone");
    assert!(p.spans().is_empty());
    assert!(!p.s.view().can_capture, "and capture is the host's own");
}

#[test]
fn notes_that_come_after_the_end_of_their_pass_still_belong_to_it() {
    let (mut p, ana, ben) = band();
    p.start_recording(0);
    p.note(0, 400, 60);
    at(&mut p, 2 * BAR - 20);
    wrap(&mut p);
    // Played before the jump, heard of after it.
    p.guest_on(ANA, ana, 2 * BAR - 300, 1, 62);
    at(&mut p, 40);
    p.guest_off(ANA, ana, 2 * BAR - 180, 1);
    assert_eq!(p.notes_on(ana), [(2 * BAR - 300, 120, 62)]);
    // Something else happens, and then comes another one.
    let track = p.armed();
    p.act(Action::SetMacro {
        track,
        index: 1,
        value: 0.9,
    });
    p.guest_on(BEN, ben, 2 * BAR - 400, 1, 64);
    p.guest_off(BEN, ben, 2 * BAR - 100, 1);
    p.guest_on(BEN, ben, 100, 2, 65);
    p.guest_off(BEN, ben, 200, 2);
    assert_eq!(p.notes_on(ben), [(2 * BAR - 400, 300, 64)]);

    p.stop_recording(BAR);
    assert_eq!(p.notes_on(ben).len(), 2);
    p.act(Action::Undo);
    // The macro is another step. It does not know about late notes, and leaves them alone.
    p.act(Action::Undo);
    assert_ne!(p.project().tracks[0].patch.macros[1], 0.9);
    let first_pass = (
        p.notes().len(),
        p.notes_on(ana).len(),
        p.notes_on(ben).len(),
    );
    assert_eq!(first_pass, (1, 1, 1));
    p.act(Action::Undo);
    assert!(p.project().tracks.iter().all(|t| t.regions.is_empty()));
    (0..3).for_each(|_| drop(p.act(Action::Redo)));
    assert_eq!((p.notes_on(ana).len(), p.notes_on(ben).len()), (1, 2));
    assert_eq!(p.project().tracks[0].patch.macros[1], 0.9);
}

#[test]
fn a_late_note_does_not_bring_back_an_undone_pass() {
    let (mut p, ana, _) = band();
    p.start_recording(0);
    p.note(0, 400, 60);
    at(&mut p, 2 * BAR - 20);
    wrap(&mut p);
    p.act(Action::Undo);
    p.guest_on(ANA, ana, 2 * BAR - 300, 1, 62);
    p.guest_off(ANA, ana, 2 * BAR - 180, 1);
    assert!(p.notes().is_empty() && p.notes_on(ana).is_empty());
    // But one that is the first of its pass makes a step of its own.
    at(&mut p, 2 * BAR - 20);
    wrap(&mut p);
    p.guest_on(ANA, ana, 2 * BAR - 300, 2, 62);
    p.guest_off(ANA, ana, 2 * BAR - 180, 2);
    assert_eq!(p.notes_on(ana), [(2 * BAR - 300, 120, 62)]);
    p.act(Action::Undo);
    assert!(p.notes_on(ana).is_empty());
}

#[test]
fn a_held_note_is_in_the_song_at_once_and_corrected_when_news_arrive() {
    let (mut p, ana, ben) = band();
    p.start_recording(0);
    at(&mut p, BAR + 100);
    p.guest_on(ANA, ana, BAR, 1, 62);
    p.guest_on(BEN, ben, BAR, 1, 64);
    at(&mut p, 2 * BAR - 20);
    wrap(&mut p);
    let to_the_end = [(BAR, BAR, 62)];
    assert_eq!(p.notes_on(ana), to_the_end);
    // Ana had let go just before the jump. Ben holds on.
    at(&mut p, 30);
    let bend = PerfEvent::Bend {
        note: 1,
        semis: 2.0,
    };
    p.guest(ANA, ana, 2 * BAR - 500, bend);
    p.guest_off(ANA, ana, 2 * BAR - 100, 1);
    at(&mut p, BAR + 500);
    p.guest_off(BEN, ben, BAR + 480, 1);
    assert_eq!(p.notes_on(ana), [(BAR, BAR - 100, 62)]);
    assert_eq!(p.notes_on(ben), [(BAR, BAR, 64)]);
    let note = |p: &Player| {
        let track = p.project().tracks.iter().find(|t| t.id == ana).unwrap();
        track.regions[0].notes[0].clone()
    };
    assert_eq!(note(&p).bends.last().unwrap().value, 2.0);
    p.act(Action::Undo);
    assert!(p.notes_on(ana).is_empty());
}

#[test]
fn an_early_first_beat_belongs_to_the_next_pass() {
    let (mut p, ana, ben) = band();
    p.start_recording(0);
    at(&mut p, 2 * BAR - 10);
    p.guest_on(ANA, ana, 2 * BAR - 40, 1, 62);
    p.guest_on(BEN, ben, 2 * BAR - 60, 1, 64);
    wrap(&mut p);
    at(&mut p, 50);
    // Ben's was only a short note.
    p.guest_off(BEN, ben, 2 * BAR - 10, 1);
    at(&mut p, 600);
    p.guest_off(ANA, ana, 500, 1);
    assert_eq!(p.notes_on(ben), [(2 * BAR - 60, 50, 64)]);
    assert!(p.notes_on(ana).is_empty());
    at(&mut p, 2 * BAR - 10);
    wrap(&mut p);
    assert_eq!(p.notes_on(ana), [(0, 500, 62)]);
}

#[test]
fn a_guest_a_little_ahead_is_already_in_the_next_pass() {
    let (mut p, ana, _) = band();
    p.start_recording(0);
    at(&mut p, 2 * BAR - 30);
    p.guest_on(ANA, ana, 15, 1, 62);
    p.guest_off(ANA, ana, 25, 1);
    wrap(&mut p);
    assert!(p.notes_on(ana).is_empty());
    p.stop_recording(BAR);
    assert_eq!(p.notes_on(ana), [(15, 10, 62)]);
}

#[test]
fn what_a_guest_records_is_one_region() {
    let mut p = Player::new(Template::JustPlay);
    let mut join = |name: &str| {
        let (id, cmds) = p.s.add_player_track(name, "no such sound").unwrap();
        p.books.apply(&cmds);
        id
    };
    let (ana, ben) = (join("Ana"), join("Ben"));
    let spans = |p: &Player, track: TrackId| -> Vec<(Tick, Tick, usize)> {
        let track = p.project().tracks.iter().find(|t| t.id == track).unwrap();
        let span = |r: &Region| (r.start / BAR, r.len / BAR, r.notes.len());
        track.regions.iter().map(span).collect()
    };
    p.start_recording(0);
    for bar in 0..3 {
        at(&mut p, bar * BAR + 1000);
        p.guest_on(ANA, ana, bar * BAR + 500, bar as u32, 60);
        p.guest_on(BEN, ben, bar * BAR + 600, bar as u32, 64);
        p.guest_off(ANA, ana, bar * BAR + 900, bar as u32);
        p.guest_off(BEN, ben, bar * BAR + 900, bar as u32);
    }
    // On its way while the host stops, and in a bar where Ana has not played yet.
    p.stop_recording(4 * BAR);
    assert_eq!(
        (spans(&p, ana), spans(&p, ben)),
        (vec![(0, 3, 3)], vec![(0, 3, 3)])
    );
    p.guest_on(ANA, ana, 3 * BAR + 100, 9, 67);
    p.guest_off(ANA, ana, 3 * BAR + 400, 9);
    assert_eq!(spans(&p, ana), [(0, 4, 4)]);
    p.act(Action::Undo);
    assert!(spans(&p, ana).is_empty() && spans(&p, ben).is_empty());
    p.act(Action::Redo);
    assert_eq!(
        (spans(&p, ana), spans(&p, ben)),
        (vec![(0, 4, 4)], vec![(0, 3, 3)])
    );
}

#[test]
fn late_notes_find_a_recording_that_has_ended() {
    let mut p = Player::new(Template::JustPlay);
    let (ana, cmds) = p.s.add_player_track("Ana", "no such sound").unwrap();
    p.books.apply(&cmds);
    p.start_recording(BAR);
    p.note(BAR, 400, 60);
    at(&mut p, 2 * BAR);
    // Before the recording began, and just early enough to be meant for its first beat.
    p.guest_on(ANA, ana, BAR - 500, 1, 50);
    p.guest_on(ANA, ana, BAR - 50, 2, 51);
    p.guest_off(ANA, ana, BAR + 300, 2);
    p.guest_on(ANA, ana, 3 * BAR - 700, 3, 52);
    p.stop_recording(3 * BAR);
    assert_eq!(
        p.notes_on(ana),
        [(BAR, 300, 51), (3 * BAR - 700, 700, 52)],
        "what is held ends with the recording"
    );
    p.guest_off(ANA, ana, 3 * BAR - 200, 3);
    p.guest_on(ANA, ana, 3 * BAR - 100, 4, 53);
    // Its end was after the recording, so the engine no longer counts it in.
    p.event(EngineEvent::Guest {
        player: ANA,
        track: ana,
        tick: BAR as f64,
        recording: false,
        ev: PerfEvent::Off { note: 4 },
    });
    let all = [
        (BAR, 300, 51),
        (3 * BAR - 700, 500, 52),
        (3 * BAR - 100, 100, 53),
    ];
    assert_eq!(p.notes_on(ana), all);
    // Past the end, or not part of a recording.
    p.guest_on(ANA, ana, 3 * BAR + 10, 5, 54);
    p.guest_off(ANA, ana, 3 * BAR + 20, 5);
    for ev in [
        PerfEvent::On {
            note: 6,
            key: 55,
            vel: 90,
            string: 0,
        },
        PerfEvent::Off { note: 6 },
    ] {
        p.event(EngineEvent::Guest {
            player: ANA,
            track: ana,
            tick: 2.0 * BAR as f64,
            recording: false,
            ev,
        });
    }
    assert_eq!(p.notes_on(ana), all);
    p.act(Action::Undo);
    assert!(p.notes_on(ana).is_empty() && p.notes().is_empty());
}

#[test]
fn a_track_deleted_in_the_middle_takes_its_notes_along() {
    let (mut p, ana, ben) = band();
    p.start_recording(0);
    at(&mut p, 1000);
    p.guest_on(ANA, ana, 900, 1, 62);
    p.guest_on(BEN, ben, 900, 1, 64);
    p.act(Action::DeleteTrack { track: ana });
    p.guest_off(ANA, ana, 1200, 1);
    p.guest_off(BEN, ben, 1200, 1);
    wrap(&mut p);
    assert_eq!(p.notes_on(ben), [(900, 300, 64)]);
    // Another song: nothing late may end up in it.
    p.stop_recording(2 * BAR);
    p.act(Action::NewProject {
        template: Template::SlowSoul,
    });
    let before = p.project().clone();
    p.guest_on(BEN, ben, 2 * BAR - 100, 2, 64);
    p.guest_off(BEN, ben, 2 * BAR - 50, 2);
    p.event(EngineEvent::RecordStopped { tick: 100 });
    assert_eq!(p.project(), &before);
}

// ---------------------------------------------------------------- their names

#[test]
fn undo_says_whose_change_it_was_and_never_mixes_two_peoples() {
    let (mut p, ana, _) = band();
    let host = p.armed();
    let turn = |value| Action::SetMacro {
        track: ana,
        index: 0,
        value,
    };
    let original = p.project().tracks[1].patch.macros[0];
    let mut theirs = |name: &str, action| {
        let cmds = p.s.dispatch_as(name, action);
        p.books.apply(&cmds);
        p.books.check(&p.s);
        p.s.view().undo_label.clone()
    };
    assert_eq!(theirs("Ana", turn(0.1)), "Ana: change sound");
    assert_eq!(theirs("Ana", turn(0.2)), "Ana: change sound");
    assert_eq!(theirs("Ben", turn(0.3)), "Ben: change sound");
    assert_eq!(
        theirs(" \n", Action::SetTempo { bpm: 90.0 }),
        "A guest: change tempo"
    );
    p.act(Action::SetTempo { bpm: 95.0 });
    assert_eq!(p.s.view().undo_label, "Change tempo");
    let mut seen = vec![];
    for _ in 0..4 {
        p.act(Action::Undo);
        seen.push(p.project().tracks[1].patch.macros[0]);
    }
    assert_eq!(seen, [0.3, 0.3, 0.2, original]);
    assert_eq!(p.armed(), host);
}

/// Whoever comes in is there from the beginning, as far as Undo is concerned.
#[test]
fn coming_in_does_not_get_in_the_way_of_undo_and_redo() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let turn = |value| Action::SetMacro {
        track,
        index: 0,
        value,
    };
    let bare = |p: &Player, ana: TrackId| -> Vec<Track> {
        let tracks = p.project().tracks.iter();
        tracks.filter(|t| t.id != ana).cloned().collect()
    };
    let tempo = p.project().tempo;
    p.act(Action::SetTempo { bpm: 200.0 });
    let early = p.project().tracks.clone();
    // A track that is undone again. Its number must not be given to the guest.
    let preset = "velvet-room".to_owned();
    p.act(Action::AddTrack { preset });
    let added = p.project().tracks.last().unwrap().id;
    p.act(Action::ArmTrack { track });
    p.act(Action::EndGesture);
    p.act(Action::Undo);
    assert!(p.s.view().can_redo);

    let (ana, cmds) = p.s.add_player_track("Ana", "studio-kit").unwrap();
    p.books.apply(&cmds);
    assert!(ana > added);
    assert_eq!(p.armed(), track);
    p.act(Action::Redo);
    assert_eq!(p.project().tracks.len(), 3);
    p.act(Action::Undo);

    // The host was in the middle of a drag, and goes on with it.
    p.act(turn(0.2));
    let (ben, cmds) = p.s.add_player_track("Ben", "studio-kit").unwrap();
    p.books.apply(&cmds);
    p.act(turn(0.3));
    let cmds = p.s.dispatch_as(
        "Ana",
        Action::RenameTrack {
            track: ana,
            name: "Ana's drums".into(),
        },
    );
    p.books.apply(&cmds);
    let end = p.project().clone();
    let mut labels = vec![];
    while p.s.view().can_undo {
        labels.push(p.s.view().undo_label.clone());
        p.act(Action::Undo);
        let ids: Vec<_> = p.project().tracks.iter().map(|t| t.id).collect();
        assert!(ids.contains(&ana) && ids.contains(&ben), "{labels:?}");
    }
    assert_eq!(
        labels,
        ["Ana: rename track", "Change sound", "Change tempo"]
    );
    assert_eq!(p.project().tempo, tempo);
    let without_ben: Vec<_> = bare(&p, ana).into_iter().filter(|t| t.id != ben).collect();
    assert_eq!(without_ben, early);
    labels.iter().for_each(|_| drop(p.act(Action::Redo)));
    assert_eq!(p.project(), &end);
}

/// There is no way back to a song that had no room for them.
#[test]
fn undo_stops_where_the_song_was_full() {
    let mut p = Player::new(Template::JustPlay);
    let preset = "velvet-room".to_owned();
    p.act(Action::SetTempo { bpm: 90.0 });
    while p.project().tracks.len() < MAX_TRACKS {
        p.act(Action::AddTrack {
            preset: preset.clone(),
        });
    }
    let last = p.armed();
    p.act(Action::DeleteTrack { track: last });
    p.act(Action::SetTempo { bpm: 95.0 });
    let (ana, cmds) = p.s.add_player_track("Ana", &preset).unwrap();
    p.books.apply(&cmds);
    p.act(Action::Undo);
    assert_eq!(p.project().tempo, 90.0);
    assert!(!p.s.view().can_undo);
    assert!(p.project().tracks.iter().any(|t| t.id == ana));
}

#[test]
fn a_guests_new_track_leaves_the_guitar_with_the_host() {
    let (mut p, ana, _) = band();
    let host = p.armed();
    let names: Vec<_> = p.project().tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names[1..], ["Ana", "Ben"]);
    assert_eq!(
        p.s.view().undo_label,
        "Turn on cycle",
        "coming in is no step"
    );
    let preset = "velvet-room".to_owned();
    for action in [
        Action::AddTrack { preset },
        Action::DuplicateTrack { track: ana },
    ] {
        let cmds = p.s.dispatch_as("Ana", action);
        p.books.apply(&cmds);
        assert_eq!(p.armed(), host);
    }
    // A second Ana, until the song is full.
    let mut last = String::new();
    while let Ok((id, cmds)) = p.s.add_player_track("Ana", "velvet-room") {
        p.books.apply(&cmds);
        last = p.project().tracks.last().unwrap().name.clone();
        assert_eq!(p.project().tracks.last().unwrap().id, id);
    }
    assert!(last.starts_with("Ana 1"), "{last}");
    let why = p.s.add_player_track("Ana", "velvet-room").unwrap_err();
    assert!(why.contains("16 tracks"), "{why}");
    p.books.check(&p.s);
}

#[test]
fn a_refused_remote_edit_leaves_the_whole_song_and_history_alone() {
    let mut p = Player::new(Template::JustPlay);
    let before = p.s.to_json();
    let revision = p.s.view().revision;
    let commands = p.s.apply_edits(
        "MCP",
        vec![
            Action::SetTempo { bpm: 73.0 },
            Action::AddTrack {
                preset: "missing-sound".into(),
            },
        ],
    );
    assert!(commands.is_empty());
    assert!(p.s.view().notice.is_some());
    assert_eq!(p.s.to_json(), before);
    assert_eq!(p.s.view().revision, revision);
    assert!(!p.s.view().can_undo);
}
