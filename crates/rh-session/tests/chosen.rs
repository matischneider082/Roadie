//! Several blocks at once: they keep their shape, land as one step, and can be copied and pasted.

mod common;

use common::*;
use rh_model::*;
use rh_session::{Session, MAX_FILE_BYTES, MAX_TICK};
use std::collections::HashSet;

const REPLACED: &str = "This replaced part of another block. Undo brings it back.";
const TOO_EARLY: &str = "Notes that would come before the first bar were left out.";
const TOO_LARGE: &str = "This would make the song too large to open again, so nothing was changed.";

/// A block of so many bars with one note on every bar line. Its notes have ids after its own.
fn bars(id: RegionId, start: Tick, len: Tick) -> Region {
    let mut r = region(id, start * BAR, len * BAR);
    let on_bar = |bar: Tick| note(id + 1 + bar as u32, bar * BAR, 480, 60 + bar as u8);
    r.notes = (0..len).map(on_bar).collect();
    r
}

fn with(mut region: Region, notes: Vec<Note>) -> Region {
    region.notes = notes;
    region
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
        assert_eq!(notice, TOO_LARGE);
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

/// More blocks than a track can hold would be left out when the song is opened again.
#[test]
fn a_track_does_not_fill_up_by_moving_blocks_onto_it() {
    let short = |first: u32, count: u32, from: Tick| -> Vec<Region> {
        let place = |i: u32| region(first + i, from + i as Tick * 1920, 900);
        (0..count).map(place).collect()
    };
    let many = vec![vec![], short(10_000, 2500, 0), short(20_000, 2500, 960)];
    let full = vec![vec![], short(10_000, 4000, 0), short(20_000, 1, 960)];
    for tracks in [many, full] {
        let before = song(tracks);
        let mut s = open(&before).s;
        let ids: Vec<_> = before.tracks[2].regions.iter().map(|r| r.id).collect();
        let shift = |s: &mut Session, to_track, start| {
            s.dispatch(match ids[..] {
                [region] => Action::MoveRegion {
                    region,
                    to_track,
                    start,
                },
                _ => Action::MoveRegions {
                    regions: ids.clone(),
                    lead: ids[0],
                    to_track,
                    start,
                },
            });
            s.view().notice.clone().unwrap_or_default()
        };
        assert_eq!(shift(&mut s, 2, 960), TOO_LARGE);
        assert_same(&s.view().project, &before);
        assert!(!s.view().can_undo);
        // On its way there and back a drag may go wherever there is room.
        assert_eq!(shift(&mut s, 3, 2880), "");
        assert_eq!(shift(&mut s, 2, 2880), TOO_LARGE);
        assert_eq!(s.view().project.tracks[2].regions[0].start, 2880);
        assert_eq!(shift(&mut s, 3, 960), "");
        assert_same(&s.view().project, &before);
        assert!(!s.view().can_undo);
    }
}

/// Every step of a drag begins again from where it started, so it has to be quick however much is chosen.
#[test]
fn everything_in_a_long_song_can_be_dragged() {
    let mut id = 100;
    let mut next = || {
        id += 1;
        id
    };
    let mut block = |i: Tick| {
        let empty = region(next(), i * 1920, 1900);
        with(empty, vec![note(next(), 0, 60, 60)])
    };
    let tracks = (0..16).map(|_| (0..3000).map(&mut block).collect());
    let mut s = open(&song(tracks.collect())).s;
    let regions = s.view().project.tracks.iter().flat_map(|t| &t.regions);
    let all: Vec<RegionId> = regions.map(|r| r.id).collect();
    let started = std::time::Instant::now();
    for i in 1..=10 {
        s.dispatch(Action::MoveRegions {
            regions: all.clone(),
            lead: all[0],
            to_track: 1,
            start: 40 * i,
        });
    }
    let took = started.elapsed();
    println!("ten steps of a drag: {took:?}");
    let first = |t: &Track| t.regions[0].start;
    assert!(s.view().project.tracks.iter().all(|t| first(t) == 400));
    // Generous: other tests run at the same time.
    assert!(took.as_secs() < 10, "{took:?}");
}

// ---------------------------------------------------------------- around the bar line

/// A small block that is over before the bar line, and what begins there.
#[test]
fn a_pickup_has_no_place_before_the_first_bar() {
    // So long before the line, and so long.
    for (by, len) in [(100, 60), (120, 120), (100, 100), (119, 118)] {
        let pickup = region(10, 8 * BAR - by, len);
        let pickup = with(pickup, vec![note(11, 0, 900, 60)]);
        let mut p = open(&song(vec![vec![], vec![pickup, bars(20, 8, 8)]]));
        p.act(Action::Cut {
            what: blocks(&[10, 20]),
        });
        p.act(Action::Paste { at: 0 });
        assert_eq!((p.notice(), made(&p).len()), (TOO_EARLY, 1));
        assert_eq!(p.s.view().undo_label, "Paste block");
        assert_eq!(spans(&p, 1), [(0, 8)]);
        // Commands on the section act on all of the music.
        mark(&mut p, &[(0, "Verse")]);
        assert_eq!(sections(&p), [("Verse".to_owned(), 0, 8)]);
        p.act(Action::Duplicate {
            what: section(&p, "Verse"),
        });
        assert_eq!(played(&p.s, 2).len(), 16);
        // Anywhere else it comes along.
        p.act(Action::Paste { at: 20 * BAR });
        assert_eq!((p.notice(), made(&p).len()), ("", 2));
        let there = |n: &(Tick, Tick, u8)| n.0 == 20 * BAR - by;
        assert!(played(&p.s, 2).iter().any(there));
    }
}

/// The same with pieces of one block, as Split leaves them: a note is longer than what it is in.
#[test]
fn pieces_of_a_block_are_pasted_at_the_first_bar() {
    let mut whole = bars(10, 0, 8);
    whole.notes.insert(4, note(30, 4 * BAR - 90, 960, 70));
    let mut p = open(&song(vec![vec![], vec![whole]]));
    p.act(Action::SplitRegion {
        region: 10,
        at: 4 * BAR - 100,
    });
    let region = p.project().tracks[1].regions[1].id;
    p.act(Action::SplitRegion {
        region,
        at: 4 * BAR - 40,
    });
    let ids: Vec<_> = p.project().tracks[1].regions.iter().map(|r| r.id).collect();
    p.act(Action::Cut {
        what: blocks(&ids[1..]),
    });
    p.act(Action::Paste { at: 0 });
    assert_eq!(p.notice(), format!("{TOO_EARLY} {REPLACED}"));
    assert_eq!(spans(&p, 1), [(0, 4)]);
    let keys: Vec<u8> = played(&p.s, 2).iter().map(|n| n.2).collect();
    assert_eq!(keys, [64, 65, 66, 67]);
}

/// A loop so short that it goes round more than once before the first bar.
#[test]
fn a_roll_into_the_first_bar_begins_with_it() {
    let mut roll = region(10, 4 * BAR - 100, 200);
    roll.content_len = 40;
    roll.notes = vec![note(11, 10, 20, 38)];
    let mut p = open(&song(vec![vec![roll]]));
    let what = blocks(&[10]);
    p.act(Action::Copy { what });
    p.act(Action::Paste { at: 0 });
    let from_there = |at: Tick| (at.max(0), at + 20, 38);
    // Twice round is over before the song begins, and the third time is under way.
    let expected = [-10, 30, 70].map(from_there);
    assert_eq!(p.notice(), TOO_EARLY);
    assert_eq!(played(&p.s, 1)[..3], expected);
}

#[test]
fn nothing_is_said_about_an_empty_pickup() {
    let pickup = region(10, 4 * BAR - 100, 60);
    let mut p = open(&song(vec![vec![pickup], vec![bars(20, 4, 1)]]));
    p.act(Action::Copy {
        what: blocks(&[10, 20]),
    });
    p.act(Action::Paste { at: 0 });
    assert_eq!((p.notice(), made(&p).len()), ("", 1));
    // Without the other one there is nothing left of the copy.
    p.act(Action::DeleteTrack { track: 2 });
    let before = p.project().clone();
    p.act(Action::Paste { at: 0 });
    assert_eq!(p.notice(), "This would end before the first bar.");
    assert_same(p.project(), &before);
}

/// A copy of a block with an early first beat begins a hair before the original ends, so what is played in that
/// hair goes on in the copy.
#[test]
fn a_block_with_an_early_first_beat_loses_nothing_when_it_is_repeated() {
    let tidy = Quantize {
        grid: 480,
        strength: 1.0,
        swing: 0.0,
    };
    for (quantize, transpose) in [
        (Quantize::default(), 0),
        (Quantize::default(), 30),
        (tidy, -5),
    ] {
        let mut r = region(10, 4 * BAR - 100, 4 * BAR + 100);
        (r.quantize, r.transpose) = (quantize, transpose);
        r.notes = vec![
            note(11, 0, 960, 60),
            note(12, 100 + BAR, 480, 62),
            note(13, 4 * BAR + 20, 60, 110),
        ];
        let mut p = open(&song(vec![vec![], vec![r]]));
        let once = played(&p.s, 2);
        assert_eq!(once[2].0, 8 * BAR - 80);
        let mut block = 10;
        for times in 1..4 {
            p.act(Action::DuplicateRegion { region: block });
            assert_eq!(p.notice(), "");
            let again = |i: Tick| {
                let later = move |n: &(Tick, Tick, u8)| (n.0 + i, n.1 + i, n.2);
                once.iter().map(later)
            };
            let mut expected: Vec<_> = (0..=times).flat_map(|i| again(i * 4 * BAR)).collect();
            expected.sort_unstable();
            assert_eq!(played(&p.s, 2), expected, "{times} copies");
            block = made(&p)[0];
        }
    }
}

/// Only a block from bar line to bar line stays on the beat. Any other follows itself, as it always has.
#[test]
fn a_block_that_ends_in_the_middle_of_a_bar_follows_itself() {
    let r = region(10, 4 * BAR - 100, 4 * BAR + 400);
    let r = with(
        r,
        vec![note(11, 0, 960, 60), note(12, 4 * BAR + 350, 40, 64)],
    );
    let mut p = open(&song(vec![vec![], vec![r]]));
    p.act(Action::DuplicateRegion { region: 10 });
    assert_eq!(p.notice(), "");
    let regions = &p.project().tracks[1].regions;
    assert_eq!(regions[1].start, 8 * BAR + 300);
    assert_eq!(played(&p.s, 2).len(), 4);
}

/// The next block begins with an early first beat, so the one that is put before it ends a hair sooner. Its last note
/// goes on in the next block, whatever that is like.
#[test]
fn a_block_put_before_an_early_first_beat_keeps_its_last_note() {
    let last = (8 * BAR - 80, 8 * BAR - 20, 20);
    let plain = with(
        region(20, 8 * BAR - 100, 2 * BAR + 100),
        vec![note(21, 0, 960, 70)],
    );
    let content_len = BAR;
    let quantize = Quantize {
        grid: 480,
        strength: 0.5,
        swing: 0.0,
    };
    for next in [
        plain.clone(),
        Region {
            content_len,
            ..plain.clone()
        },
        Region {
            quantize,
            ..plain.clone()
        },
        // Its notes are stored so much lower that the new one could not be.
        Region {
            transpose: 48,
            ..plain.clone()
        },
        Region {
            muted: true,
            ..plain
        },
    ] {
        let muted = next.muted;
        let r = region(10, 0, 4 * BAR);
        let r = with(
            r,
            vec![note(11, 0, 960, 60), note(12, 4 * BAR - 80, 60, 20)],
        );
        let mut p = open(&song(vec![vec![], vec![r, next]]));
        let before = p.project().clone();
        let mut expected = played(&p.s, 2);
        expected.retain(|n| n.0 >= 4 * BAR);
        expected.push((4 * BAR, 4 * BAR + 960, 60));
        // Nothing in a muted block is heard.
        expected.extend((!muted).then_some(last));
        expected.sort_unstable();
        let shift = |p: &mut Player, start| {
            p.act(Action::MoveRegion {
                region: 10,
                to_track: 2,
                start,
            })
        };
        shift(&mut p, 4 * BAR);
        assert_eq!(p.notice(), if muted { REPLACED } else { "" });
        assert_eq!(played(&p.s, 2), expected);
        // It was only on its way.
        shift(&mut p, 0);
        assert_same(p.project(), &before);
    }
}

/// Blocks as cuts leave them: they begin and end a little before a bar line, some are tiny, and most notes are
/// close to the line.
fn any_blocks(rng: &mut Rng, id: &mut u32) -> Vec<Region> {
    let mut next = || {
        *id += 1;
        *id
    };
    let mut out: Vec<Region> = vec![];
    let mut at = rng.range(0, 2) * BAR;
    while at < 16 * BAR {
        let hair = |rng: &mut Rng| if rng.chance(3) { rng.range(1, 121) } else { 0 };
        let free = out.last().map_or(0, |r| r.start + r.len);
        let start = (at - hair(rng)).max(free);
        at += rng.range(1, 4) * BAR;
        let end = at - hair(rng);
        let cut = end - rng.range(60, 121);
        let spans = match rng.chance(4) {
            true => vec![(start, cut), (cut, end)],
            false => vec![(start, end)],
        };
        for (start, end) in spans {
            let mut r = region(next(), start, end - start);
            if rng.chance(4) {
                r.content_len = BAR.min(r.len);
            }
            for _ in 0..rng.below(8) {
                let near = match rng.below(3) {
                    0 => r.content_len - rng.range(1, 130),
                    1 => rng.range(0, 130),
                    _ => rng.range(0, r.content_len),
                };
                let len = rng.pick(&[20, 60, 240, 960]).unwrap();
                let key = 30 + rng.below(80) as u8;
                r.notes
                    .push(note(next(), near.max(0) % r.content_len, len, key));
            }
            r.notes.sort_by_key(|n| (n.start, n.key, n.id));
            out.push(r);
        }
        at += rng.range(0, 2) * BAR;
    }
    out
}

/// `(start, key)` of what is heard of a block that is not tidied.
fn heard(r: &Region) -> Vec<(Tick, u8)> {
    let repeats = (0..r.len).step_by(r.content_len as usize);
    let all = repeats.flat_map(|from| r.notes.iter().map(move |n| (from + n.start, n.key)));
    let inside = all.filter(|(at, _)| *at < r.len);
    inside.map(|(at, key)| (r.start + at, key)).collect()
}

/// Blocks replace what they land on and nothing else, and what lands is all there.
#[test]
fn only_what_is_landed_on_goes() {
    let count = std::env::var("CHAOS").ok().and_then(|n| n.parse().ok());
    for seed in 0..count.unwrap_or(1500) {
        let rng = &mut Rng(seed);
        let regions = any_blocks(rng, &mut 100);
        let mut p = open(&song(vec![vec![], regions.clone()]));
        let mut group = regions.clone();
        group.retain(|_| rng.chance(3));
        if group.is_empty() {
            group.push(regions[0].clone());
        }
        let ids: Vec<RegionId> = group.iter().map(|r| r.id).collect();
        let first = group[0].start;
        let last = group.last().map_or(0, |r| r.start + r.len);
        let before = p.project().clone();
        let what = blocks(&ids);
        let (name, lifted) = match rng.below(3) {
            0 => ("move", true),
            1 => ("duplicate", false),
            _ => ("paste", false),
        };
        let by = match name {
            "move" => {
                let by = (rng.range(-4, 5) * BAR).max(-first);
                shift(&mut p, &ids, 2, first + by);
                by
            }
            "duplicate" => {
                p.act(Action::Duplicate { what });
                let copies = made(&p);
                let regions = &p.project().tracks[1].regions;
                regions.iter().find(|r| r.id == copies[0]).unwrap().start - first
            }
            _ => {
                p.act(Action::Copy { what });
                let at = rng.range(0, 6) * BAR;
                p.act(Action::Paste { at });
                let line = (first + BAR - 1) / BAR * BAR;
                let early = line - first <= 120 && line < last;
                at - if early { line } else { first / BAR * BAR }
            }
        };
        let what = format!("seed {seed}: {name} {ids:?} by {by}");
        let told = p.notice().to_owned();
        let after = p.project().tracks[1].regions.iter().flat_map(heard);
        let after: HashSet<(Tick, u8)> = after.collect();

        let moved = |(at, key): (Tick, u8)| ((at + by).max(0), key);
        let new: HashSet<_> = group.iter().flat_map(heard).map(moved).collect();
        for (at, _) in new.difference(&after) {
            assert!(*at == 0 && told.contains(TOO_EARLY), "{what}, new at {at}");
        }
        let mut all = new.clone();
        for r in regions.iter().filter(|r| !(lifted && ids.contains(&r.id))) {
            let old: HashSet<_> = heard(r).into_iter().collect();
            all.extend(&old);
            for (at, _) in old.difference(&after) {
                assert!(lifted || told.contains(REPLACED), "{what}, silent at {at}");
                // Something lies there now, and not only the hair that it begins before the bar line.
                let covers = |new: &Region| {
                    let (start, end) = (new.start + by, new.start + new.len + by);
                    let line = (start + BAR - 1) / BAR * BAR;
                    let early = line - start <= 120 && line < end;
                    let gives_way = early && r.start + r.len <= line;
                    // Less than this is not left over.
                    (start - 60..end + 60).contains(at) && !gives_way
                };
                assert!(group.iter().any(covers), "{what}, old at {at}");
            }
        }
        assert!(after.is_subset(&all), "{what}, too much");
        let now = p.project().clone();
        p.act(Action::Undo);
        assert_same(p.project(), &before);
        p.act(Action::Redo);
        assert_same(p.project(), &now);
    }
}
