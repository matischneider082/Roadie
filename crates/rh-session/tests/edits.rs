//! Editing: regions make way for each other, gestures merge, commands stay small.

mod common;

use common::*;
use rh_model::*;
use rh_session::{catalog, Session};

const REPLACED: &str = "This replaced part of another block. Undo brings it back.";

/// Regions of `(bar, bars)` on the first track, one note at the start of each bar.
fn with_regions(spans: &[(Tick, Tick)]) -> (Player, Vec<RegionId>) {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    for &(start, len) in spans {
        p.act(Action::AddRegion {
            track,
            start: start * BAR,
            len: len * BAR,
        });
        let region = p
            .regions()
            .iter()
            .find(|r| r.start == start * BAR)
            .unwrap()
            .id;
        for bar in 0..len {
            let note = new_note(bar * BAR, 480, 60 + bar as u8);
            p.act(Action::AddNote { region, note });
        }
    }
    let ids = p.regions().iter().map(|r| r.id).collect();
    (p, ids)
}

#[test]
fn moving_onto_others_trims_splits_or_removes_them() {
    let (mut p, ids) = with_regions(&[(0, 4), (4, 1), (8, 2)]);
    let to_track = p.armed();
    p.act(Action::MoveRegion {
        region: ids[2],
        to_track,
        start: BAR,
    });
    // The covered notes stay hidden in the left part; the last one went to the right part.
    assert_eq!(p.spans(), [(0, 1, 3), (1, 3, 2), (3, 4, 1), (4, 5, 1)]);
    assert_eq!(played(&p.s, to_track).len(), 5);
    p.act(Action::Undo);
    p.act(Action::MoveRegion {
        region: ids[2],
        to_track,
        start: 3 * BAR,
    });
    assert_eq!(p.spans(), [(0, 3, 4), (3, 5, 2)]);
}

#[test]
fn dragging_across_a_region_does_not_eat_it() {
    let (mut p, ids) = with_regions(&[(0, 1), (3, 2)]);
    let to_track = p.armed();
    let before = p.project().clone();
    for bar in 1..7 {
        p.act(Action::MoveRegion {
            region: ids[0],
            to_track,
            start: bar * BAR,
        });
    }
    assert_eq!(p.spans(), [(3, 5, 2), (6, 7, 1)]);
    p.act(Action::EndGesture);
    assert_eq!(p.s.view().undo_label, "Move block");
    p.act(Action::Undo);
    assert_eq!(p.project(), &before);
}

#[test]
fn a_block_that_lands_on_another_says_so() {
    let (mut p, ids) = with_regions(&[(0, 1), (3, 2), (6, 1)]);
    let to_track = p.armed();
    let before = p.project().clone();
    let on = |bar: Tick| Action::MoveRegion {
        region: ids[0],
        to_track,
        start: bar * BAR,
    };
    p.act(on(1));
    assert_eq!(p.notice(), "", "that place was free");
    p.act(on(4));
    assert_eq!(p.notice(), REPLACED);
    // On its way over them it has taken nothing.
    p.act(on(5));
    assert_eq!(p.notice(), "");
    p.act(on(3));
    assert_eq!(p.notice(), REPLACED);
    p.act(Action::EndGesture);
    assert_eq!(p.spans(), [(3, 4, 1), (4, 5, 1), (6, 7, 1)]);
    p.act(Action::Undo);
    assert_eq!(p.project(), &before, "one step brings all of it back");

    // Two that cover only each other have replaced nothing, and two of which one lands on a third have.
    let both = |bar: Tick| Action::MoveRegions {
        regions: vec![ids[0], ids[1]],
        lead: ids[1],
        to_track,
        start: bar * BAR,
    };
    p.act(both(4));
    assert_eq!(p.spans(), [(1, 2, 1), (4, 6, 2), (6, 7, 1)]);
    assert_eq!(p.notice(), "");
    p.act(both(5));
    assert_eq!(p.spans(), [(2, 3, 1), (5, 7, 2)]);
    assert_eq!(p.notice(), REPLACED);
    p.act(Action::EndGesture);
    p.act(Action::Undo);
    assert_eq!(p.project(), &before);
}

#[test]
fn a_drag_back_to_the_start_leaves_nothing_to_undo() {
    let (mut p, ids) = with_regions(&[(0, 1)]);
    let to_track = p.armed();
    for start in [BAR, 2 * BAR, 0] {
        p.act(Action::MoveRegion {
            region: ids[0],
            to_track,
            start,
        });
    }
    assert_eq!(p.s.view().undo_label, "Add note");
}

#[test]
fn moving_to_another_track_takes_only_two_commands() {
    let (mut p, ids) = with_regions(&[(0, 1), (3, 2)]);
    let preset = catalog().patches[0].id.clone();
    p.act(Action::AddTrack { preset });
    let to_track = p.armed();
    let cmds = p.act(Action::MoveRegion {
        region: ids[0],
        to_track,
        start: BAR,
    });
    assert_eq!(cmds.len(), 2);
    assert!(cmds
        .iter()
        .all(|c| matches!(c, EngineCmd::SetEvents { .. })));
    assert_eq!(p.spans(), [(1, 2, 1)]);
}

#[test]
fn resizing_stops_at_the_neighbour() {
    let (mut p, ids) = with_regions(&[(0, 1), (3, 2)]);
    p.act(Action::ResizeRegion {
        region: ids[0],
        len: 50 * BAR,
    });
    assert_eq!(p.spans(), [(0, 3, 1), (3, 5, 2)]);
    assert_eq!(p.regions()[0].content_len, BAR);
    p.act(Action::ResizeRegion {
        region: ids[0],
        len: -5,
    });
    assert!(p.regions()[0].len > 0);
}

#[test]
fn trimming_the_start_drops_notes_and_never_reveals_any() {
    let (mut p, ids) = with_regions(&[(0, 1), (2, 3)]);
    p.act(Action::TrimRegionStart {
        region: ids[1],
        start: 3 * BAR,
    });
    p.act(Action::EndGesture);
    assert_eq!(p.spans()[1], (3, 5, 2));
    p.act(Action::TrimRegionStart {
        region: ids[1],
        start: 0,
    });
    assert_eq!(p.spans()[1], (1, 5, 2));
    assert_eq!(p.notes()[1..], [(3 * BAR, 480, 61), (4 * BAR, 480, 62)]);
    // Within one drag the edge may be pulled back.
    p.act(Action::EndGesture);
    p.act(Action::TrimRegionStart {
        region: ids[1],
        start: 4 * BAR,
    });
    p.act(Action::TrimRegionStart {
        region: ids[1],
        start: 3 * BAR,
    });
    assert_eq!(p.spans()[1], (3, 5, 2));
}

#[test]
fn split_and_duplicate() {
    let (mut p, ids) = with_regions(&[(0, 4)]);
    p.act(Action::SplitRegion {
        region: ids[0],
        at: 3 * BAR,
    });
    assert_eq!(p.spans(), [(0, 3, 3), (3, 4, 1)]);
    p.act(Action::DuplicateRegion {
        region: p.regions()[1].id,
    });
    assert_eq!(p.spans(), [(0, 3, 3), (3, 4, 1), (4, 5, 1)]);
    let refused = p.act(Action::SplitRegion {
        region: ids[0],
        at: 9 * BAR,
    });
    assert!(refused.is_empty() && p.notice().contains("playhead"));
}

#[test]
fn a_new_region_fills_only_free_space() {
    let (mut p, _) = with_regions(&[(2, 1)]);
    let track = p.armed();
    p.act(Action::AddRegion {
        track,
        start: 0,
        len: 10 * BAR,
    });
    assert_eq!(p.spans(), [(0, 2, 0), (2, 3, 1)]);
    p.act(Action::AddRegion {
        track,
        start: BAR,
        len: BAR,
    });
    assert_eq!(p.regions().len(), 2);
    assert!(p.notice().contains("already a block"));
}

#[test]
fn a_fader_drag_is_one_step_and_one_command_each() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let before = p.project().clone();
    for i in 0..50 {
        let mix = Mix {
            volume: i as f32 / 50.0,
            ..Mix::default()
        };
        assert_eq!(
            p.act(Action::SetMix { track, mix }),
            [EngineCmd::SetMix { id: track, mix }]
        );
    }
    let level = p.project().tracks[0].mix;
    p.act(Action::EndGesture);
    p.act(Action::SetMix {
        track,
        mix: Mix {
            mute: true,
            ..level
        },
    });
    assert_eq!(p.s.view().undo_label, "Mute track");
    p.act(Action::Undo);
    assert_eq!(p.project().tracks[0].mix, level);
    p.act(Action::Undo);
    assert_eq!(p.project(), &before);
    p.act(Action::Redo);
    assert_eq!(p.project().tracks[0].mix, level);
}

#[test]
fn different_targets_and_ended_gestures_make_separate_steps() {
    let mut p = Player::new(Template::SlowSoul);
    let ids: Vec<_> = p.project().tracks.iter().map(|t| t.id).collect();
    let mix = |volume| Mix {
        volume,
        ..Mix::default()
    };
    let volume = |p: &Player, i: usize| p.project().tracks[i].mix.volume;
    let as_built = volume(&p, 1);
    p.act(Action::SetMix {
        track: ids[0],
        mix: mix(0.1),
    });
    p.act(Action::SetMix {
        track: ids[1],
        mix: mix(0.1),
    });
    p.act(Action::EndGesture);
    p.act(Action::SetMix {
        track: ids[1],
        mix: mix(0.2),
    });
    p.act(Action::Undo);
    assert_eq!((volume(&p, 0), volume(&p, 1)), (0.1, 0.1));
    p.act(Action::Undo);
    assert_eq!((volume(&p, 0), volume(&p, 1)), (0.1, as_built));
}

#[test]
fn an_edit_without_effect_does_not_swallow_the_next_one() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let choose = |p: &mut Player, preset: &str| {
        let preset = preset.to_owned();
        p.act(Action::SetPreset { track, preset });
    };
    let first = p.project().clone();
    choose(&mut p, "velvet-room");
    assert!(!p.s.view().can_undo, "it was chosen already");
    choose(&mut p, "open-grand");
    p.act(Action::Undo);
    assert_eq!(p.project(), &first);
    p.act(Action::Redo);

    p.act(Action::SetTempo { bpm: 99.0 });
    let before = p.project().clone();
    choose(&mut p, "open-grand");
    choose(&mut p, "nylon-evening");
    p.act(Action::Undo);
    assert_eq!(p.project(), &before, "the tempo stays");
}

#[test]
fn a_hundred_steps_can_be_undone() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let first = p.project().clone();
    p.act(Action::AddRegion {
        track,
        start: 0,
        len: 4 * BAR,
    });
    let region = p.regions()[0].id;
    for i in 0..150 {
        p.act(Action::AddNote {
            region,
            note: new_note(i * 100, 90, 60),
        });
    }
    for _ in 0..151 {
        assert!(p.s.view().can_undo);
        p.act(Action::Undo);
    }
    assert_eq!(p.project(), &first);
    assert!(!p.s.view().can_undo && p.s.view().undo_label.is_empty());
}

#[test]
fn undo_while_playing_does_not_touch_the_transport() {
    let (mut p, ids) = with_regions(&[(0, 2)]);
    p.act(Action::PlayStop);
    p.act(Action::DeleteRegion { region: ids[0] });
    let cmds = p.act(Action::Undo);
    assert!(
        matches!(&cmds[..], [EngineCmd::SetEvents { .. }]),
        "{cmds:?}"
    );
}

#[test]
fn commands_are_minimal() {
    let mut p = Player::new(Template::SlowSoul);
    let track = p.armed();
    let one = |cmds: Vec<EngineCmd>| {
        assert_eq!(cmds.len(), 1, "{cmds:?}");
        cmds.into_iter().next().unwrap()
    };
    let bpm = 92.0;
    assert_eq!(
        one(p.act(Action::SetTempo { bpm })),
        EngineCmd::SetTempo { bpm }
    );
    let cmd = one(p.act(Action::SetMacro {
        track,
        index: 3,
        value: 0.7,
    }));
    assert_eq!(
        cmd,
        EngineCmd::SetMacro {
            id: track,
            index: 3,
            value: 0.7
        }
    );
    assert!(matches!(
        one(p.act(Action::StepPreset { track, offset: 1 })),
        EngineCmd::SetPatch { .. }
    ));
    assert_eq!(
        p.act(Action::RenameTrack {
            track,
            name: "Me".into()
        }),
        []
    );
    assert_eq!(p.act(Action::MoveTrack { track, to_index: 3 }), []);
    assert_eq!(p.project().tracks[3].id, track);
}

#[test]
fn values_are_clamped_and_nonsense_is_ignored() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    p.act(Action::SetTempo { bpm: 5.0 });
    assert_eq!(p.project().tempo, 30.0);
    p.act(Action::SetTempo { bpm: 5000.0 });
    assert_eq!(p.project().tempo, 300.0);
    p.act(Action::EndGesture);
    let before = p.s.view().clone();
    for action in [
        Action::SetTempo { bpm: f32::NAN },
        Action::SetMaster { volume: f32::NAN },
        Action::SetMacro {
            track,
            index: 0,
            value: f32::NAN,
        },
        Action::SetMacro {
            track,
            index: 77,
            value: 0.5,
        },
        Action::SetMix {
            track,
            mix: Mix {
                volume: f32::NAN,
                ..Mix::default()
            },
        },
        Action::DeleteTrack { track: 999 },
        Action::MoveRegion {
            region: 999,
            to_track: track,
            start: 0,
        },
        Action::MoveRegion {
            region: 999,
            to_track: 999,
            start: 0,
        },
        Action::SplitRegion { region: 999, at: 0 },
        Action::UpdateNotes {
            region: 999,
            notes: vec![],
        },
        Action::ArmTrack { track: 999 },
        Action::StepPreset {
            track: 999,
            offset: 1,
        },
    ] {
        assert_eq!(p.act(action.clone()), [], "{action:?}");
    }
    assert_eq!(p.s.view().project, before.project);
    assert_eq!(p.s.view().revision, before.revision);
    let backwards = Cycle {
        on: false,
        start: 4 * BAR,
        end: BAR,
    };
    p.act(Action::SetCycle { cycle: backwards });
    assert_eq!(
        p.project().cycle,
        Cycle {
            on: false,
            start: BAR,
            end: 4 * BAR
        }
    );
}

#[test]
fn a_full_song_says_so_kindly() {
    let mut p = Player::new(Template::Empty);
    let preset = catalog().patches[0].id.clone();
    for _ in 0..MAX_TRACKS {
        p.act(Action::AddTrack {
            preset: preset.clone(),
        });
    }
    let track = p.armed();
    for action in [
        Action::AddTrack { preset },
        Action::DuplicateTrack { track },
        Action::AddGroove {
            groove: "bossa".into(),
            start: 0,
            bars: 4,
        },
    ] {
        assert_eq!(p.act(action), []);
        assert!(p.notice().contains("16 tracks"), "{}", p.notice());
    }
    p.act(Action::EndGesture);
    assert_eq!(p.notice(), "", "notices are shown once");
}

#[test]
fn track_names_follow_the_sound_until_the_user_names_them() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let patches = catalog().patches;
    p.act(Action::SetPreset {
        track,
        preset: patches[1].id.clone(),
    });
    assert_eq!(p.project().tracks[0].name, patches[1].name);
    p.act(Action::RenameTrack {
        track,
        name: " Lead  ".into(),
    });
    p.act(Action::SetPreset {
        track,
        preset: patches[2].id.clone(),
    });
    assert_eq!(p.project().tracks[0].name, "Lead");
    p.act(Action::DuplicateTrack { track });
    assert_eq!(p.project().tracks[1].name, "Lead 2");
    assert_eq!(p.s.view().armed, Some(p.project().tracks[1].id));
}

#[test]
fn stepping_through_sounds_goes_round_and_leaves_drums_alone() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    // Along the shelves, which stand in this order in both apps.
    let kinds = [
        Category::Keys,
        Category::Organ,
        Category::Guitar,
        Category::Bass,
        Category::Pads,
        Category::Leads,
    ];
    let patches = catalog().patches;
    let of_kind = |kind| patches.iter().filter(move |p| p.category == kind);
    let melodic: Vec<_> = kinds
        .into_iter()
        .flat_map(of_kind)
        .map(|p| p.id.clone())
        .collect();
    for i in 1..=melodic.len() {
        p.act(Action::StepPreset { track, offset: 1 });
        assert_eq!(p.project().tracks[0].patch.id, melodic[i % melodic.len()]);
    }
    p.act(Action::StepPreset { track, offset: -1 });
    assert_eq!(&p.project().tracks[0].patch.id, melodic.last().unwrap());
}

#[test]
fn deleting_the_armed_track_arms_its_neighbour() {
    let mut p = Player::new(Template::SlowSoul);
    let ids: Vec<_> = p.project().tracks.iter().map(|t| t.id).collect();
    p.act(Action::ArmTrack { track: ids[1] });
    let cmds = p.act(Action::DeleteTrack { track: ids[1] });
    let expected = [
        EngineCmd::RemoveTrack { id: ids[1] },
        EngineCmd::SetArmed { id: Some(ids[2]) },
    ];
    assert_eq!(cmds, expected);
    let cmds = p.act(Action::Undo);
    assert!(matches!(&cmds[..], [EngineCmd::PutTrack { track }] if !track.events.is_empty()));
    p.act(Action::ArmNeighbour { offset: 1 });
    assert_eq!(p.s.view().armed, Some(ids[3]));
    p.act(Action::ArmNeighbour { offset: 1 });
    assert_eq!(p.s.view().armed, Some(ids[0]), "round and round");
}

#[test]
fn a_deleted_track_is_named_and_so_is_the_one_played_next() {
    let mut p = Player::new(Template::SlowSoul);
    let tracks: Vec<_> = (p.project().tracks.iter())
        .map(|t| (t.id, t.name.clone()))
        .collect();
    let before = p.project().clone();
    p.act(Action::ArmTrack { track: tracks[1].0 });
    p.act(Action::DeleteTrack { track: tracks[3].0 });
    let gone = format!("{} is deleted. Undo brings it back.", tracks[3].1);
    assert_eq!(p.notice(), gone, "the player keeps the track they are on");

    // First the one that takes its place, and for the last track the one above.
    for (i, next) in [(1, 2), (2, 0)] {
        p.act(Action::DeleteTrack { track: tracks[i].0 });
        assert_eq!(p.s.view().armed, Some(tracks[next].0));
        let (gone, now) = (&tracks[i].1, &tracks[next].1);
        let said = format!("{gone} is deleted. You play {now} now. Undo brings it back.");
        assert_eq!(p.notice(), said);
    }
    p.act(Action::DeleteTrack { track: tracks[0].0 });
    let gone = format!("{} is deleted. Undo brings it back.", tracks[0].1);
    assert_eq!(p.notice(), gone, "there is no track left to play");
    for _ in 0..4 {
        p.act(Action::Undo);
    }
    assert_eq!(p.project().tracks, before.tracks);
}

#[test]
fn notes_can_be_edited() {
    let (mut p, ids) = with_regions(&[(0, 2)]);
    let region = ids[0];
    let mut note = p.regions()[0].notes[0].clone();
    for start in [100, 200, 300] {
        note.start = start;
        p.act(Action::UpdateNotes {
            region,
            notes: vec![note.clone()],
        });
    }
    assert_eq!(p.notes()[0], (300, 480, 60));
    p.act(Action::Undo);
    assert_eq!(p.notes()[0], (0, 480, 60));
    p.act(Action::DeleteNotes {
        region,
        notes: vec![note.id, 12345],
    });
    assert_eq!(p.notes(), [(BAR, 480, 61)]);
    // Tapping on a later repeat of a loop edits the loop.
    p.act(Action::ResizeRegion {
        region,
        len: 4 * BAR,
    });
    p.act(Action::AddNote {
        region,
        note: new_note(2 * BAR + 960, 240, 70),
    });
    assert_eq!(p.notes()[0], (960, 240, 70));
}

#[test]
fn a_groove_brings_its_drummer() {
    let mut p = Player::new(Template::JustPlay);
    let keys = p.armed();
    p.act(Action::AddGroove {
        groove: "slow-soul".into(),
        start: BAR + 5,
        bars: 4,
    });
    assert_eq!(p.project().tracks.len(), 2);
    assert_eq!(p.s.view().armed, Some(keys), "the guitar stays on the keys");
    let drums = &p.project().tracks[1];
    assert_eq!(drums.patch.category, Category::Drums);
    let brushes = |l: &Layer| matches!(&l.voice, VoiceParams::Drums(d) if d.kit == Kit::Brushes);
    assert!(drums.patch.layers.iter().any(brushes));
    let region = &drums.regions[0];
    assert_eq!(
        (region.start, region.len, region.content_len),
        (BAR, 4 * BAR, 4 * BAR)
    );
    assert_eq!(p.notice(), "");
    // The next pattern goes on the same track and replaces what it covers, which it says.
    let before = p.project().clone();
    let next = Action::AddGroove {
        groove: "neo-soul".into(),
        start: 3 * BAR,
        bars: 4,
    };
    p.act(next.clone());
    assert_eq!(p.notice(), REPLACED);
    p.act(Action::Undo);
    assert_eq!(p.project(), &before, "one step brings all of it back");
    p.act(next);
    let drums = &p.project().tracks[1];
    let spans: Vec<_> = drums
        .regions
        .iter()
        .map(|r| (r.start / BAR, r.len / BAR))
        .collect();
    assert_eq!((p.project().tracks.len(), spans), (2, vec![(1, 2), (3, 4)]));
    let region = drums.regions[0].id;
    p.act(Action::TransposeRegion {
        region,
        semitones: 3,
    });
    assert!(p.notice().contains("drum"));
}

#[test]
fn grooves_are_catalogued() {
    let grooves = catalog().grooves;
    assert!(grooves.len() >= 8);
    for id in [
        "slow-soul",
        "slow-soul-68",
        "neo-soul",
        "brushes-ballad",
        "straight-pop",
        "half-time",
        "backbeat-shuffle",
        "four-on-the-floor",
        "bossa",
    ] {
        let groove = grooves
            .iter()
            .find(|g| g.id == id)
            .unwrap_or_else(|| panic!("no {id}"));
        assert!(!groove.blurb.is_empty() && groove.tempo > 40.0);
    }
}

#[test]
fn templates_are_ready_to_play() {
    let s = Session::new();
    assert_eq!(s.view().project.tracks.len(), 1);
    assert_eq!(s.view().project.tracks[0].patch.id, "velvet-room");
    assert!(s.view().armed.is_some());

    let p = Player::new(Template::SlowSoul);
    check_project(p.project());
    assert_eq!(p.project().tempo, 86.0);
    assert_eq!(
        p.project().cycle,
        Cycle {
            on: true,
            start: 0,
            end: 8 * BAR
        }
    );
    assert_eq!(p.regions(), [], "the armed keys are for the player");
    let others = &p.project().tracks[1..];
    assert_eq!(others.len(), 3);
    let categories: Vec<_> = others.iter().map(|t| t.patch.category).collect();
    assert_eq!(
        categories,
        [Category::Bass, Category::Pads, Category::Drums]
    );
    for t in others {
        assert_eq!((t.regions[0].start, t.regions[0].len), (0, 8 * BAR));
        for bar in 0..8 {
            assert!(
                t.regions[0].notes.iter().any(|n| n.start / BAR == bar),
                "{} {bar}",
                t.name
            );
        }
    }
}
