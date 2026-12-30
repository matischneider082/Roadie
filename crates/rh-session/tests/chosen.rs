//! Several blocks at once: they keep their shape, land as one step, and can be copied and pasted.

mod common;

use common::*;
use rh_model::*;
use rh_session::{Session, MAX_FILE_BYTES, MAX_TICK};

const REPLACED: &str = "This replaced part of another block. Undo brings it back.";

/// A block of so many bars with one note on every bar line. Its notes have ids after its own.
fn bars(id: RegionId, start: Tick, len: Tick) -> Region {
    let mut r = region(id, start * BAR, len * BAR);
    let on_bar = |bar: Tick| note(id + 1 + bar as u32, bar * BAR, 480, 60 + bar as u8);
    r.notes = (0..len).map(on_bar).collect();
    r
}

/// `(first bar, bar after the last)` of every block on a track.
fn spans(p: &Player, track: usize) -> Vec<(Tick, Tick)> {
    let regions = p.project().tracks[track].regions.iter();
    regions
        .map(|r| (r.start / BAR, (r.start + r.len) / BAR))
        .collect()
}

fn blocks(ids: &[RegionId]) -> Chosen {
    Chosen::Regions { ids: ids.to_vec() }
}

fn made(p: &Player) -> Vec<RegionId> {
    match &p.s.view().made {
        Some(Chosen::Regions { ids }) => ids.clone(),
        other => panic!("no blocks were made: {other:?}"),
    }
}

fn shift(p: &mut Player, ids: &[RegionId], to_track: TrackId, start: Tick) -> Vec<EngineCmd> {
    p.act(Action::MoveRegions {
        regions: ids.to_vec(),
        lead: ids[0],
        to_track,
        start,
    })
}

#[test]
fn a_group_moves_as_one_and_eats_nothing_on_its_way() {
    let tracks = vec![vec![bars(10, 0, 2)], vec![bars(20, 1, 1), bars(30, 6, 2)]];
    let before = song(tracks);
    let mut p = open(&before);
    for bar in 1..9 {
        shift(&mut p, &[10, 20], 1, bar * BAR);
    }
    assert_eq!(spans(&p, 0), [(8, 10)]);
    assert_eq!(spans(&p, 1), [(6, 8), (9, 10)]);
    assert_eq!(p.s.view().undo_label, "Move blocks");
    // Listed the other way round it is still the same drag.
    p.act(Action::MoveRegions {
        regions: vec![20, 10, 10],
        lead: 20,
        to_track: 1,
        start: 5 * BAR,
    });
    p.act(Action::EndGesture);
    assert_eq!(spans(&p, 1), [(5, 6), (6, 8)]);
    p.act(Action::Undo);
    assert_same(p.project(), &before);
    assert!(!p.s.view().can_undo);
}

#[test]
fn a_group_dragged_back_leaves_nothing_to_undo() {
    let before = song(vec![vec![bars(10, 0, 1), bars(20, 3, 1), bars(30, 5, 2)]]);
    let mut p = open(&before);
    for bar in [4, 2, 0] {
        shift(&mut p, &[10, 20], 1, bar * BAR);
    }
    assert_same(p.project(), &before);
    assert!(!p.s.view().can_undo);
}

#[test]
fn what_lies_in_the_gap_of_a_group_stays() {
    let mut p = open(&song(vec![vec![
        bars(10, 0, 1),
        bars(30, 3, 1),
        bars(20, 6, 1),
    ]]));
    // The two at the sides move over it, and only the ground under each is cleared.
    shift(&mut p, &[10, 20], 1, 2 * BAR);
    assert_eq!(spans(&p, 0), [(2, 3), (3, 4), (8, 9)]);
}

#[test]
fn a_group_can_land_on_its_own_old_place() {
    let mut p = open(&song(vec![vec![bars(10, 0, 2), bars(20, 2, 2)]]));
    shift(&mut p, &[10, 20], 1, BAR);
    assert_eq!(spans(&p, 0), [(1, 3), (3, 5)]);
    let notes = |p: &Player| {
        played(&p.s, 1)
            .iter()
            .map(|n| n.0 / BAR)
            .collect::<Vec<_>>()
    };
    assert_eq!(notes(&p), [1, 2, 3, 4]);
}

#[test]
fn a_group_stops_as_a_whole_at_both_ends_of_time() {
    let mut p = open(&song(vec![vec![bars(10, 2, 1)], vec![bars(20, 5, 2)]]));
    shift(&mut p, &[20, 10], 1, 0);
    assert_eq!((spans(&p, 0), spans(&p, 1)), (vec![(0, 1)], vec![(3, 5)]));
    p.act(Action::EndGesture);
    shift(&mut p, &[10, 20], 1, Tick::MAX);
    let last = MAX_TICK / BAR;
    assert_eq!(spans(&p, 0), [(last - 5, last - 4)]);
    assert_eq!(spans(&p, 1), [(last - 2, last)]);
    shift(&mut p, &[10, 20], 1, Tick::MIN);
    assert_eq!((spans(&p, 0), spans(&p, 1)), (vec![(0, 1)], vec![(3, 5)]));
}

#[test]
fn only_a_group_from_one_track_changes_track() {
    let tracks = vec![vec![bars(10, 0, 1)], vec![bars(20, 0, 1), bars(30, 2, 1)]];
    let mut p = open(&song(tracks));
    shift(&mut p, &[10, 20], 2, BAR);
    assert_eq!(
        (spans(&p, 0), spans(&p, 1)),
        (vec![(1, 2)], vec![(1, 2), (2, 3)])
    );
    p.act(Action::Undo);
    let cmds = shift(&mut p, &[20, 30], 1, 4 * BAR);
    assert_eq!(
        (spans(&p, 0), spans(&p, 1)),
        (vec![(0, 1), (4, 5), (6, 7)], vec![])
    );
    assert_eq!(cmds.len(), 2, "one for each track");
    let refused = shift(&mut p, &[20, 30], 99, BAR);
    assert!(refused.is_empty(), "there is no such track");
    assert_eq!(spans(&p, 0).len(), 3);
}

#[test]
fn arrow_keys_add_up_and_are_one_step() {
    let before = song(vec![vec![bars(10, 0, 1), bars(20, 2, 1)]]);
    let mut p = open(&before);
    for _ in 0..2 {
        let regions = &p.project().tracks[0].regions;
        let start = regions.iter().find(|r| r.id == 10).unwrap().start + BAR;
        shift(&mut p, &[10, 20], 1, start);
    }
    assert_eq!(spans(&p, 0), [(2, 3), (4, 5)]);
    p.act(Action::Undo);
    assert_same(p.project(), &before);
}

#[test]
fn nothing_happens_when_everything_is_gone() {
    let mut p = open(&song(vec![vec![bars(10, 0, 1)]]));
    p.act(Action::Copy {
        what: blocks(&[10]),
    });
    let clip = p.s.view().clip.clone();
    let before = p.s.view().clone();
    let gone = [blocks(&[]), blocks(&[7, 7, 8]), Chosen::Section { id: 7 }];
    for what in gone {
        for action in [
            Action::Copy { what: what.clone() },
            Action::Cut { what: what.clone() },
            Action::Duplicate { what: what.clone() },
            Action::Delete { what },
        ] {
            assert!(p.act(action).is_empty());
            assert_eq!(p.s.view(), &before);
        }
    }
    for action in [
        Action::MuteRegions {
            regions: vec![7],
            muted: true,
        },
        Action::MoveRegions {
            regions: vec![10],
            lead: 7,
            to_track: 1,
            start: BAR,
        },
        Action::RenameSection {
            section: 7,
            name: "Verse".into(),
        },
        Action::MoveSection {
            section: 7,
            start: BAR,
        },
        Action::RemoveSection { section: 7 },
    ] {
        assert!(p.act(action).is_empty());
        assert_eq!(p.s.view(), &before);
    }
    assert_eq!(p.s.view().clip, clip);
    let mut p = open(&song(vec![vec![]]));
    p.act(Action::Paste { at: 0 });
    assert!(!p.s.view().can_undo, "nothing was copied");
}

#[test]
fn one_block_follows_itself_and_several_stay_on_the_bar() {
    let mut off = bars(10, 1, 1);
    off.start += 960;
    let mut p = open(&song(vec![vec![off], vec![bars(20, 2, 1)]]));
    p.act(Action::Duplicate {
        what: blocks(&[10]),
    });
    let starts = |p: &Player, i: usize| -> Vec<Tick> {
        p.project().tracks[i]
            .regions
            .iter()
            .map(|r| r.start)
            .collect()
    };
    assert_eq!(starts(&p, 0), [BAR + 960, 2 * BAR + 960]);
    assert_eq!(p.s.view().undo_label, "Duplicate block");
    p.act(Action::Undo);

    // From bar 2 to the end of bar 3 it is two bars.
    p.act(Action::Duplicate {
        what: blocks(&[20, 10, 20]),
    });
    assert_eq!(starts(&p, 0), [BAR + 960, 3 * BAR + 960]);
    assert_eq!(starts(&p, 1), [2 * BAR, 4 * BAR]);
    assert_eq!(p.s.view().undo_label, "Duplicate blocks");
    assert_eq!(p.notice(), "");
    // Again, and it goes on from the copy.
    let copies = made(&p);
    assert_eq!(copies.len(), 2);
    p.act(Action::Duplicate {
        what: blocks(&copies),
    });
    assert_eq!(starts(&p, 1), [2 * BAR, 4 * BAR, 6 * BAR]);
}

#[test]
fn the_player_is_told_when_something_was_replaced() {
    let mut p = open(&song(vec![vec![bars(10, 0, 1), bars(20, 1, 2)]]));
    let before = p.project().clone();
    p.act(Action::Duplicate {
        what: blocks(&[10]),
    });
    assert_eq!(p.notice(), REPLACED);
    assert_eq!(spans(&p, 0), [(0, 1), (1, 2), (2, 3)]);
    p.act(Action::Undo);
    assert_same(p.project(), &before);
    // The same goes for the action that knows only one block.
    p.act(Action::DuplicateRegion { region: 10 });
    assert_eq!(p.notice(), REPLACED);
    assert_eq!(made(&p).len(), 1);
    p.act(Action::Copy {
        what: blocks(&[10]),
    });
    p.act(Action::Paste { at: 2 * BAR + 5 });
    assert_eq!(p.notice(), REPLACED);
    p.act(Action::Paste { at: 5 * BAR });
    assert_eq!(p.notice(), "");
}

#[test]
fn a_copy_is_no_step_and_keeps_what_was_there() {
    let mut p = open(&song(vec![vec![bars(10, 1, 2)], vec![bars(20, 2, 1)]]));
    let revision = p.s.view().revision;
    p.act(Action::Copy {
        what: blocks(&[20, 10]),
    });
    let info = ClipInfo {
        name: String::new(),
        section: false,
        regions: 2,
        len: 2 * BAR,
    };
    assert_eq!(p.s.view().clip.as_ref(), Some(&info));
    assert!(!p.s.view().can_undo);
    assert_eq!(p.s.view().revision, revision);
    // Whatever happens to the original afterwards.
    p.act(Action::Delete {
        what: blocks(&[10, 20]),
    });
    assert_eq!(p.s.view().undo_label, "Delete blocks");
    p.act(Action::Paste { at: 6 * BAR + 700 });
    assert_eq!((spans(&p, 0), spans(&p, 1)), (vec![(6, 8)], vec![(7, 8)]));
    assert_eq!(p.s.view().undo_label, "Paste blocks");
    let ids = made(&p);
    assert!(ids.iter().all(|id| ![10, 20].contains(id)));
    p.act(Action::Undo);
    p.act(Action::Undo);
    assert_eq!(
        p.s.view().clip.as_ref(),
        Some(&info),
        "Undo does not touch it"
    );
}

#[test]
fn a_block_is_pasted_with_everything_it_has() {
    let mut r = region(10, BAR + 1920, 3 * BAR);
    r.content_len = BAR;
    r.name = "Riff".into();
    r.muted = true;
    r.transpose = -5;
    r.quantize = Quantize {
        grid: 240,
        strength: 0.7,
        swing: 0.4,
    };
    let mut bent = note(11, 30, 700, 60);
    bent.bends = vec![Point { at: 0, value: 0.0 }, Point { at: 90, value: 2.0 }];
    bent.expr = vec![Point { at: 0, value: 0.5 }];
    r.notes = vec![bent];
    let mut hiding = region(20, 0, BAR);
    hiding.content_len = 4 * BAR;
    hiding.notes = vec![note(21, 0, 100, 60), note(22, 2 * BAR, 100, 61)];
    let mut p = open(&song(vec![vec![], vec![r.clone()], vec![hiding.clone()]]));
    p.act(Action::Copy {
        what: blocks(&[10]),
    });
    let clip = p.s.view().clip.clone().unwrap();
    assert_eq!(
        (clip.name.as_str(), clip.len),
        ("Riff", 4 * BAR),
        "to the bar lines around it"
    );
    p.act(Action::Paste { at: 10 * BAR });
    p.act(Action::Copy {
        what: blocks(&[20]),
    });
    p.act(Action::Paste { at: 10 * BAR });
    let same = |was: &Region, is: &Region, start: Tick| {
        let unnumbered = |r: &Region| {
            let mut r = r.clone();
            (r.id, r.start) = (0, 0);
            r.notes.iter_mut().for_each(|n| n.id = 0);
            r
        };
        assert_eq!(is.start, start);
        assert_eq!(unnumbered(was), unnumbered(is));
    };
    same(&r, &p.project().tracks[1].regions[1], 10 * BAR + 1920);
    same(&hiding, &p.project().tracks[2].regions[1], 10 * BAR);
}

#[test]
fn pasted_blocks_find_their_track_or_stay_away() {
    let mut p = open(&song(vec![
        vec![bars(10, 0, 1)],
        vec![bars(20, 0, 1)],
        vec![bars(30, 0, 1)],
    ]));
    let what = blocks(&[10, 20, 30]);
    p.act(Action::Copy { what });
    // A new name or a new sound is still the same track.
    let name = "Low end".to_owned();
    p.act(Action::RenameTrack { track: 2, name });
    p.act(Action::Paste { at: 2 * BAR });
    assert_eq!(made(&p).len(), 3);
    p.act(Action::DeleteTrack { track: 3 });
    p.act(Action::Paste { at: 4 * BAR });
    assert_eq!(made(&p).len(), 2);
    assert_eq!(
        p.notice(),
        "1 block was left out, because its track is gone."
    );
    // Both together make it another one.
    let preset = "nylon-evening".to_owned();
    p.act(Action::SetPreset { track: 2, preset });
    p.act(Action::Paste { at: 4 * BAR });
    assert_eq!(
        p.notice(),
        format!("2 blocks were left out, because their track is gone. {REPLACED}")
    );
    p.act(Action::DeleteTrack { track: 1 });
    let before = p.s.view().clone();
    let cmds = p.act(Action::Paste { at: 8 * BAR });
    assert_eq!(
        (cmds, p.notice()),
        (vec![], "The tracks of this copy are gone.")
    );
    assert_same(p.project(), &before.project);
    assert_eq!(p.s.view().undo_label, "Delete track");
}

/// Undo takes a new track away and its id is free again.
#[test]
fn an_id_that_is_given_away_again_is_another_track() {
    let mut p = open(&song(vec![vec![], vec![]]));
    let preset = |id: &str| Action::AddTrack { preset: id.into() };
    let drums = p.project().tracks[0].patch.id.clone();
    for (first, second) in [("nylon-evening", drums.as_str()), (&drums, "nylon-evening")] {
        p.act(preset(first));
        let track = p.armed();
        p.act(Action::AddRegion {
            track,
            start: 0,
            len: BAR,
        });
        let region = p.regions()[0].id;
        p.act(Action::Copy {
            what: blocks(&[region]),
        });
        p.act(Action::Undo);
        p.act(Action::Undo);
        p.act(preset(second));
        assert_eq!(p.armed(), track, "the same id");
        // Even with the name of the one before.
        let name = p.project().tracks[2].name.clone();
        assert_ne!(name, first);
        p.act(Action::Paste { at: 0 });
        assert_eq!(p.notice(), "The tracks of this copy are gone.");
        assert!(p.regions().is_empty());
        p.act(Action::Undo);
    }
}

#[test]
fn cut_and_undo_leave_something_to_paste() {
    let before = song(vec![vec![bars(10, 0, 2), bars(20, 4, 1)]]);
    let mut p = open(&before);
    p.act(Action::Cut {
        what: blocks(&[10, 20]),
    });
    assert_eq!(p.s.view().undo_label, "Cut blocks");
    assert!(p.regions().is_empty());
    p.act(Action::Undo);
    assert_same(p.project(), &before);
    p.act(Action::Paste { at: 8 * BAR });
    assert_eq!(p.regions().len(), 4);
}

#[test]
fn a_group_is_muted_together() {
    let mut p = open(&song(vec![vec![bars(10, 0, 1)], vec![bars(20, 0, 1)]]));
    let mute = |p: &mut Player, muted| {
        p.act(Action::MuteRegions {
            regions: vec![10, 20, 99],
            muted,
        })
    };
    p.act(Action::MuteRegion {
        region: 20,
        muted: true,
    });
    assert_eq!(p.s.view().undo_label, "Mute block");
    mute(&mut p, true);
    assert_eq!(p.s.view().undo_label, "Mute blocks");
    assert!(p.project().tracks.iter().all(|t| t.regions[0].muted));
    assert!(mute(&mut p, true).is_empty());
    mute(&mut p, false);
    assert_eq!(p.s.view().undo_label, "Unmute blocks");
    assert!(p.project().tracks.iter().all(|t| !t.regions[0].muted));
}

#[test]
fn a_refusal_changes_nothing_at_all() {
    let last = MAX_TICK / BAR - 2;
    let mut p = open(&song(vec![
        vec![bars(10, 0, 1), bars(20, last, 2)],
        vec![bars(30, 0, 9)],
    ]));
    let before = p.s.view().clone();
    let mut refused = |action: Action| {
        assert!(p.act(action).is_empty());
        assert_eq!(p.notice(), "The song cannot get any longer.");
        assert_same(p.project(), &before.project);
        assert_eq!(p.s.view().revision, before.revision);
    };
    refused(Action::Duplicate {
        what: blocks(&[20]),
    });
    refused(Action::Duplicate {
        what: blocks(&[10, 20, 30]),
    });
    refused(Action::DuplicateRegion { region: 20 });
    p.act(Action::Copy {
        what: blocks(&[30]),
    });
    let mut refused = |action: Action| {
        assert!(p.act(action).is_empty());
        assert_eq!(p.notice(), "The song cannot get any longer.");
        assert_same(p.project(), &before.project);
    };
    refused(Action::Paste { at: last * BAR });
    refused(Action::Paste { at: Tick::MAX });
}

#[test]
fn the_new_blocks_are_remembered_until_the_song_changes() {
    let mut p = open(&song(vec![vec![bars(10, 0, 1)]]));
    p.act(Action::Copy {
        what: blocks(&[10]),
    });
    p.act(Action::Paste { at: 2 * BAR });
    let copies = made(&p);
    // None of this changes the song.
    p.act(Action::EndGesture);
    p.act(Action::Copy {
        what: blocks(&[10]),
    });
    p.act(Action::Seek { tick: BAR });
    p.act(Action::DeleteRegion { region: 99 });
    p.act(Action::MuteRegion {
        region: 10,
        muted: false,
    });
    p.act(Action::DuplicateRegion { region: 99 });
    assert_eq!(made(&p), copies);
    p.act(Action::MuteRegion {
        region: 10,
        muted: true,
    });
    assert_eq!(p.s.view().made, None);
    p.act(Action::Duplicate {
        what: blocks(&[10]),
    });
    assert!(p.s.view().made.is_some());
    p.act(Action::Undo);
    assert_eq!(p.s.view().made, None);
    // What a guest makes is not for the player at this computer to go on with.
    p.s.dispatch_as("Ana", Action::DuplicateRegion { region: 10 });
    assert_eq!(p.s.view().made, None);
    assert_eq!(p.s.view().undo_label, "Ana: duplicate block");
    p.s.dispatch(Action::Duplicate {
        what: blocks(&[10]),
    });
    p.s.dispatch_as("Ana", Action::DeleteRegion { region: 10 });
    assert_eq!(p.s.view().made, None);
}

#[test]
fn another_song_has_nothing_to_paste() {
    let mut p = open(&song(vec![vec![bars(10, 0, 1)]]));
    p.act(Action::Copy {
        what: blocks(&[10]),
    });
    p.act(Action::Paste { at: BAR });
    p.act(Action::LoadProject {
        json: "not a song".into(),
    });
    assert!(p.s.view().clip.is_some() && p.s.view().made.is_some());
    p.act(Action::LoadProject {
        json: p.s.to_json(),
    });
    assert_eq!((&p.s.view().clip, &p.s.view().made), (&None, &None));
    p.act(Action::Paste { at: 4 * BAR });
    assert_eq!(p.regions().len(), 2);
}

/// Everything chosen and duplicated, again and again. Whatever comes of it can be opened.
#[test]
fn a_song_does_not_grow_past_what_can_be_opened() {
    let line = |i: Tick| Point {
        at: i * 7,
        value: (i % 19) as f32 / 3.0,
    };
    let mut full = bars(100, 0, 4);
    for n in &mut full.notes {
        n.bends = (0..10_000).map(line).collect();
    }
    let short = |i: u32| region(1000 + i, i as Tick * 240, 240);
    let many = (0..600).map(short).collect();
    for tracks in [vec![vec![full]], vec![many]] {
        let mut p = open(&song(tracks));
        let mut steps = 0;
        let (before, notice) = loop {
            let before = p.project().clone();
            let all = before.tracks.iter().flat_map(|t| &t.regions);
            let what = Chosen::Regions {
                ids: all.map(|r| r.id).collect(),
            };
            // Without the engine's books, which take their time with songs like this.
            if p.s.dispatch(Action::Duplicate { what }).is_empty() && !p.notice().is_empty() {
                break (before, p.notice().to_owned());
            }
            steps += 1;
            assert!(steps < 9, "it goes on and on");
        };
        assert!(steps > 1);
        assert_eq!(
            notice,
            "This would make the song too large to open again, so nothing was changed."
        );
        assert_same(p.project(), &before);
        let json = p.s.to_json();
        assert!(json.len() < MAX_FILE_BYTES);
        let mut other = Session::new();
        other.dispatch(Action::LoadProject { json });
        assert_eq!(
            other
                .view()
                .notice
                .as_deref()
                .unwrap_or("")
                .find("left out"),
            None
        );
        assert_same(&other.view().project, &before);
    }
}
