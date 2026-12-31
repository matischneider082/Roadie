//! Transport buttons and takes, driven by the events a real engine would send.

mod common;

use common::*;
use rh_model::*;

fn cycle(on: bool, from_bar: Tick, to_bar: Tick) -> Action {
    Action::SetCycle {
        cycle: Cycle {
            on,
            start: from_bar * BAR,
            end: to_bar * BAR,
        },
    }
}

// ---------------------------------------------------------------- transport

#[test]
fn play_stop_returns_to_where_playback_began() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::Seek { tick: 2 * BAR });
    assert_eq!(p.act(Action::PlayStop), [EngineCmd::Play]);
    p.status(TransportState::Playing, 5000.0 + 2.0 * BAR as f64);
    let stop = [EngineCmd::Stop, EngineCmd::Seek { tick: 2 * BAR }];
    assert_eq!(p.act(Action::PlayStop), stop);
    p.status(TransportState::Stopped, 2.0 * BAR as f64);
    // Stopped away from the start, the next press plays from here.
    assert_eq!(p.act(Action::PlayStop), [EngineCmd::Play]);
}

#[test]
fn a_double_tap_is_not_confused_by_a_late_status() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::PlayStop);
    p.status(TransportState::Stopped, 0.0);
    assert_eq!(p.act(Action::PlayStop)[0], EngineCmd::Stop);
    p.status(TransportState::Playing, 40.0);
    assert_eq!(p.act(Action::PlayStop), [EngineCmd::Play]);
    // But the engine has the last word if it does not follow.
    for _ in 0..10 {
        p.status(TransportState::Stopped, 0.0);
    }
    assert_eq!(p.act(Action::PlayStop), [EngineCmd::Play]);
}

#[test]
fn rewind_goes_to_the_cycle_first_and_then_to_the_start() {
    let mut p = Player::new(Template::JustPlay);
    p.act(cycle(true, 2, 4));
    p.act(Action::Seek { tick: 3 * BAR });
    assert_eq!(p.act(Action::Rewind), [EngineCmd::Seek { tick: 2 * BAR }]);
    assert_eq!(p.act(Action::Rewind), [EngineCmd::Seek { tick: 0 }]);
    p.act(cycle(false, 2, 4));
    p.act(Action::Seek { tick: 3 * BAR });
    assert_eq!(p.act(Action::Rewind), [EngineCmd::Seek { tick: 0 }]);
}

#[test]
fn record_from_stop_ends_with_a_stop_at_the_start() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::Seek { tick: BAR });
    assert_eq!(p.act(Action::ToggleRecord), [EngineCmd::Record]);
    p.event(EngineEvent::RecordStarted { tick: BAR });
    p.status(TransportState::Recording, BAR as f64 + 500.0);
    let cmds = p.act(Action::ToggleRecord);
    assert_eq!(cmds, [EngineCmd::Stop, EngineCmd::Seek { tick: BAR }]);
}

#[test]
fn record_while_playing_punches_in_and_out() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::PlayStop);
    p.status(TransportState::Playing, 100.0);
    assert_eq!(p.act(Action::ToggleRecord), [EngineCmd::Record]);
    p.event(EngineEvent::RecordStarted { tick: 200 });
    p.status(TransportState::Recording, 300.0);
    assert_eq!(p.act(Action::ToggleRecord), [EngineCmd::PunchOut]);
    p.event(EngineEvent::RecordStopped { tick: 400 });
    p.status(TransportState::Playing, 500.0);
    // Still the same playback, so stop goes back to where that began.
    assert_eq!(
        p.act(Action::PlayStop),
        [EngineCmd::Stop, EngineCmd::Seek { tick: 0 }]
    );
}

#[test]
fn waiting_for_the_first_note_can_be_called_off() {
    let mut p = Player::new(Template::JustPlay);
    assert_eq!(
        p.act(Action::RecordOnFirstNote),
        [EngineCmd::RecordOnFirstNote]
    );
    p.status(TransportState::Waiting, 0.0);
    assert_eq!(p.act(Action::RecordOnFirstNote)[0], EngineCmd::Stop);
    p.status(TransportState::Stopped, 0.0);
    p.act(Action::RecordOnFirstNote);
    assert_eq!(p.act(Action::ToggleRecord)[0], EngineCmd::Stop);
}

#[test]
fn recording_without_a_track_explains_itself() {
    let mut p = Player::new(Template::Empty);
    assert_eq!(p.act(Action::ToggleRecord), []);
    assert!(p.notice().contains("Add a track"));
}

// ---------------------------------------------------------------- takes

#[test]
fn a_take_becomes_a_region_of_whole_bars() {
    let mut p = Player::new(Template::JustPlay);
    p.start_recording(BAR);
    p.note(BAR + 480, 900, 60);
    p.note(3 * BAR + 10, 500, 64);
    assert_eq!(p.s.view().recording.as_ref().unwrap().notes.len(), 2);
    p.stop_recording(3 * BAR + 2000);
    assert_eq!(p.spans(), [(1, 4, 2)]);
    assert_eq!(p.notes(), [(BAR + 480, 900, 60), (3 * BAR + 10, 500, 64)]);
    assert!(p.s.view().recording.is_none());
    assert_eq!(p.s.view().undo_label, "Record take");
    assert_eq!(played(&p.s, p.armed()).len(), 2);
    p.act(Action::Undo);
    assert_eq!(p.spans(), []);
}

#[test]
fn an_empty_take_leaves_no_trace() {
    let mut p = Player::new(Template::JustPlay);
    let before = p.s.view().clone();
    p.start_recording(0);
    p.stop_recording(9000);
    assert_eq!(p.project(), &before.project);
    assert_eq!(p.s.view().revision, before.revision);
    assert!(!p.s.view().can_undo);
}

#[test]
fn the_preview_grows_with_a_held_note_which_ends_with_the_take() {
    let mut p = Player::new(Template::JustPlay);
    p.start_recording(0);
    p.on(100, true, 60, 90);
    p.status(TransportState::Recording, 1100.0);
    assert_eq!(p.s.view().recording.as_ref().unwrap().notes[0].len, 1000);
    p.stop_recording(2100);
    assert_eq!(p.notes(), [(100, 2000, 60)]);
}

#[test]
fn the_first_note_may_come_before_the_news_that_recording_started() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::RecordOnFirstNote);
    p.status(TransportState::Waiting, 0.0);
    let id = p.on(0, true, 60, 90);
    p.event(EngineEvent::RecordStarted { tick: 0 });
    p.time += 0.5;
    p.off(700, true, id);
    p.stop_recording(3000);
    assert_eq!(p.notes(), [(0, 700, 60)]);
}

#[test]
fn a_chord_played_a_hair_early_is_on_the_first_beat() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::ToggleRecord);
    p.status(TransportState::CountIn, 0.0);
    // Long before the start: only noodling. Just before it: meant for the downbeat.
    let noodle = p.on(0, false, 40, 90);
    p.time += 0.5;
    let early = p.on(0, false, 60, 90);
    p.perform(
        0,
        false,
        PerfEvent::Bend {
            note: early,
            semis: 0.5,
        },
    );
    p.time += 0.05;
    p.event(EngineEvent::RecordStarted { tick: 0 });
    p.time += ticks_to_secs(480.0, 86.0);
    p.off(480, true, early);
    p.off(480, true, noodle);
    p.stop_recording(BAR);
    let notes = p.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!((notes[0].0, notes[0].2), (0, 60));
    assert!((notes[0].1 - 480).abs() <= 2, "{notes:?}");
    assert_eq!(
        p.regions()[0].notes[0].bends[0],
        Point { at: 0, value: 0.5 }
    );
}

#[test]
fn bends_are_stored_small_and_come_back_as_played() {
    let mut p = Player::new(Template::JustPlay);
    p.start_recording(0);
    let id = p.on(0, true, 60, 90);
    let shape = |t: Tick| ((t - 960) as f32 / 480.0).clamp(0.0, 1.0) * 2.0;
    for tick in (0..2880).step_by(5) {
        p.perform(
            tick,
            true,
            PerfEvent::Bend {
                note: id,
                semis: shape(tick),
            },
        );
        let level = 1.0 - tick as f32 / 4000.0;
        p.perform(
            tick,
            true,
            PerfEvent::Expr {
                note: id,
                value: level,
            },
        );
    }
    p.off(2880, true, id);
    p.stop_recording(2880);
    let note = &p.regions()[0].notes[0];
    assert!(note.bends.len() <= 6, "{:?}", note.bends);
    assert!(note.expr.len() <= 6, "{:?}", note.expr);

    let project = loaded(&p.s);
    let events = &project.tracks[0].events;
    check_events(events);
    let (mut bend, mut worst, mut step) = (0.0f32, 0.0f32, 0.0f32);
    for e in events {
        if let PerfEvent::Bend { semis, .. } = e.ev {
            step = step.max((semis - bend).abs());
            bend = semis;
            worst = worst.max((bend - shape(e.tick)).abs());
        }
    }
    assert!(
        worst < 0.035 && step < 0.06,
        "off by {worst}, steps of {step}"
    );
}

#[test]
fn overdubs_join_the_region_they_land_on() {
    let mut p = Player::new(Template::JustPlay);
    p.start_recording(0);
    p.note(0, 400, 60);
    p.note(BAR, 400, 62);
    p.stop_recording(2 * BAR);
    p.start_recording(0);
    p.note(960, 400, 64);
    p.note(2 * BAR + 960, 400, 65);
    p.stop_recording(3 * BAR);
    assert_eq!(p.spans(), [(0, 3, 4)]);
    p.act(Action::Undo);
    assert_eq!(p.spans(), [(0, 2, 2)]);
}

#[test]
fn arming_another_track_mid_take_keeps_both_halves() {
    let mut p = Player::new(Template::SlowSoul);
    let (keys, bass) = (p.project().tracks[0].id, p.project().tracks[1].id);
    let before = p.project().tracks[1].regions[0].notes.len();
    p.start_recording(0);
    p.note(0, 400, 60);
    p.act(Action::ArmTrack { track: bass });
    assert_eq!(p.s.view().recording.as_ref().unwrap().track, bass);
    p.note(BAR, 400, 40);
    p.stop_recording(2 * BAR);
    assert_eq!(p.project().tracks[1].regions[0].notes.len(), before + 1);
    p.act(Action::ArmTrack { track: keys });
    assert_eq!(p.notes(), [(0, 400, 60)]);
}

// ---------------------------------------------------------------- cycle recording

fn two_passes() -> Player {
    let mut p = Player::new(Template::JustPlay);
    p.act(cycle(true, 0, 2));
    p.start_recording(0);
    p.note(0, 400, 60);
    let cmds = p.event(EngineEvent::CycleWrapped);
    assert!(
        matches!(&cmds[..], [EngineCmd::SetEvents { events, .. }] if events.len() == 2),
        "the first pass is heard at once: {cmds:?}"
    );
    p.note(960, 400, 64);
    p.event(EngineEvent::CycleWrapped);
    p
}

#[test]
fn cycle_passes_pile_up_and_undo_takes_the_last_one_off() {
    let mut p = two_passes();
    let keys = |p: &Player| p.notes().iter().map(|n| n.2).collect::<Vec<_>>();
    assert_eq!(keys(&p), [60, 64]);
    p.note(1920, 400, 67);
    // The third pass is not finished, so it stays while the second goes.
    p.act(Action::Undo);
    assert_eq!(keys(&p), [60]);
    assert!(p.s.view().recording.is_some());
    p.act(Action::Redo);
    assert_eq!(keys(&p), [60, 64]);
    p.act(Action::Undo);
    p.event(EngineEvent::CycleWrapped);
    assert_eq!(keys(&p), [60, 67]);
    p.stop_recording(500);
    assert_eq!(keys(&p), [60, 67]);
    p.act(Action::Undo);
    p.act(Action::Undo);
    assert!(keys(&p).is_empty());
    assert_eq!(p.s.view().undo_label, "Turn on cycle");
}

#[test]
fn undo_in_the_first_pass_starts_it_over() {
    let mut p = Player::new(Template::JustPlay);
    p.act(cycle(true, 0, 2));
    p.start_recording(0);
    assert!(!p.s.view().can_undo);
    p.note(0, 400, 60);
    let held = p.on(900, true, 61, 90);
    assert_eq!(p.s.view().undo_label, "Record take");
    p.act(Action::Undo);
    p.off(1000, true, held);
    assert!(p.s.view().recording.as_ref().unwrap().notes.is_empty());
    assert!(p.project().cycle.on, "older steps are safe while recording");
    p.act(Action::Undo);
    assert!(p.project().cycle.on);
    p.note(1500, 400, 62);
    p.event(EngineEvent::CycleWrapped);
    assert_eq!(p.notes(), [(1500, 400, 62)]);
}

#[test]
fn undo_finds_the_pass_under_a_pedal_move() {
    let mut p = two_passes();
    let track = p.armed();
    p.act(Action::SetMacro {
        track,
        index: 1,
        value: 0.9,
    });
    p.act(Action::Undo);
    assert_eq!(p.notes(), [(0, 400, 60)]);
    assert_eq!(p.project().tracks[0].patch.macros[1], 0.9);
    p.act(Action::Undo);
    assert_eq!(p.notes(), []);
    assert_eq!(p.spans(), []);
}

#[test]
fn a_held_note_ends_at_the_loop_point_unless_it_was_an_early_first_beat() {
    let mut p = Player::new(Template::JustPlay);
    p.act(cycle(true, 0, 2));
    p.start_recording(0);
    let long = p.on(2 * BAR - 1000, true, 60, 90);
    let early = p.on(2 * BAR - 30, true, 64, 90);
    p.event(EngineEvent::CycleWrapped);
    assert_eq!(p.notes(), [(2 * BAR - 1000, 1000, 60)]);
    p.off(200, true, long);
    p.off(700, true, early);
    p.event(EngineEvent::CycleWrapped);
    assert_eq!(p.notes(), [(0, 700, 64), (2 * BAR - 1000, 1000, 60)]);
}

/// A take is not in the song before it ends, so nobody has saved it.
#[test]
fn another_song_does_not_open_over_a_take() {
    let mut p = Player::new(Template::SlowSoul);
    p.start_recording(BAR);
    p.note(BAR + 100, 480, 60);
    let (before, revision) = (p.project().clone(), p.s.view().revision);
    let template = Template::Empty;
    let json = rh_session::Session::new().to_json();
    for action in [
        Action::NewProject { template },
        Action::LoadProject { json },
    ] {
        assert!(p.act(action.clone()).is_empty());
        assert!(
            p.notice().starts_with("Finish recording first."),
            "{action:?}"
        );
        assert_eq!(
            p.s.view().revision,
            revision,
            "how a host sees that it did not open"
        );
        assert_eq!(p.project(), &before);
        assert!(p.s.view().recording.is_some());
    }
    p.stop_recording(2 * BAR);
    assert_ne!(p.project(), &before, "the take is in the song now");
    p.act(Action::NewProject {
        template: Template::JustPlay,
    });
    // Late news of the old recording changes nothing in the new song.
    p.event(EngineEvent::RecordStopped { tick: 3 * BAR });
    assert!(p.s.view().recording.is_none());
    assert_eq!(p.spans(), []);
    assert_eq!(p.act(Action::PlayStop), [EngineCmd::Play]);
}

/// Before the first note nothing is lost yet. But what is played next would go into another song than the player had
/// in mind, and the view does not show a take that a host could look at.
#[test]
fn another_song_does_not_open_while_a_take_is_about_to_begin() {
    for record in [Action::ToggleRecord, Action::RecordOnFirstNote] {
        let mut p = Player::new(Template::SlowSoul);
        assert!(!p.act(record.clone()).is_empty());
        let (before, revision) = (p.project().clone(), p.s.view().revision);
        let json = rh_session::Session::new().to_json();
        let template = Template::Empty;
        for action in [
            Action::NewProject { template },
            Action::LoadProject { json },
        ] {
            assert!(p.s.is_recording() && p.s.view().recording.is_none());
            assert!(p.act(action.clone()).is_empty());
            assert!(
                p.notice().starts_with("Finish recording first."),
                "{record:?}, {action:?}"
            );
            assert_eq!(p.s.view().revision, revision);
            assert_eq!(p.project(), &before);
        }
        // Whoever has thought better of it is not kept.
        p.act(record.clone());
        assert!(!p.s.is_recording());
        p.act(Action::NewProject { template });
        assert_ne!(p.s.view().revision, revision, "{record:?}");
    }
}

#[test]
fn deleting_the_track_being_recorded_is_survivable() {
    let mut p = Player::new(Template::JustPlay);
    p.start_recording(0);
    p.note(0, 400, 60);
    let track = p.armed();
    p.act(Action::DeleteTrack { track });
    assert_eq!(p.s.view().armed, None);
    p.on(500, true, 60, 90);
    p.stop_recording(BAR);
    assert!(p.project().tracks.is_empty());
}
