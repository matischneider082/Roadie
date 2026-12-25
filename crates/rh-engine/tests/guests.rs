//! Other people playing along: right away or one cycle later, and never a note left hanging.

mod common;
use common::*;
use rh_model::*;

/// 120 bpm.
const FRAMES_PER_TICK: usize = 25;
const BAR: Tick = 3840;

fn cycle(on: bool, start: Tick, end: Tick) -> EngineCmd {
    EngineCmd::SetCycle {
        cycle: Cycle { on, start, end },
    }
}

/// Two silent tracks; the first is the host's. The song goes round its first bar.
fn jam() -> Rig {
    let mut rig = Rig::new(project(vec![track(1, vec![]), track(2, vec![])]));
    rig.cmd(cycle(true, 0, BAR));
    rig.cmd(EngineCmd::Play);
    rig
}

fn run_ticks(rig: &mut Rig, ticks: Tick) {
    rig.run(ticks as usize * FRAMES_PER_TICK);
}

/// The first frame from `from` on that can be heard.
fn onset(rig: &Rig, from: usize) -> Option<usize> {
    let heard = rig.heard[from..].iter().position(|v| v.abs() > 1e-5);
    heard.map(|i| from + i)
}

/// Everything has died away and nothing begins any more.
fn assert_silent(rig: &mut Rig) {
    rig.run_secs(1.0);
    let from = rig.heard.len();
    rig.run_secs(4.5);
    assert_eq!(rig.voices(), 0, "a note is hanging");
    assert_eq!(onset(rig, from), None, "something is still heard");
}

#[test]
fn a_note_sounds_right_away_and_is_reported_where_its_player_heard_it() {
    let mut rig = jam();
    run_ticks(&mut rig, 1000);
    rig.guest(2, 2, 987.5, false, strike(7, 60));
    let before = rig.heard.len();
    rig.run(4800);
    assert!(onset(&rig, before).unwrap() < before + 100);
    let bend = PerfEvent::Bend {
        note: 7,
        semis: 0.5,
    };
    rig.guest(2, 2, 1100.0, false, bend);
    rig.guest(2, 2, 1200.0, false, PerfEvent::Off { note: 7 });
    let story = story(&rig.events());
    let expected = [
        "2/2 on 60 @988",
        "2/2 Bend { note: 7, semis: 0.5 } @1100",
        "2/2 off #7 @1200",
    ];
    assert_eq!(story, expected);
    assert_silent(&mut rig);
}

/// The same note, once from a guest and once written into the song, begins on the same frame.
#[test]
fn a_cycle_later_means_exactly_there() {
    for bpm in [97.3, 120.0, 151.0] {
        for (tick, arrives) in [
            (400, 480),
            (3700, 3790),
            (3700, 3900),
            (0, 30),
            (3839, 3841),
        ] {
            let mut written = jam();
            let mut played = jam();
            for rig in [&mut written, &mut played] {
                rig.cmd(EngineCmd::SetTempo { bpm });
            }
            let frames =
                |ticks: Tick| (ticks as f64 * 60.0 * 48_000.0 / (bpm as f64 * 960.0)) as usize;
            for rig in [&mut written, &mut played] {
                rig.run_in(frames(arrives), 113);
            }
            played.guest(3, 2, tick as f64, true, strike(1, 60));
            let end = (tick + 600) % BAR;
            played.guest(3, 2, end as f64, true, PerfEvent::Off { note: 1 });
            // The written one arrives when it is not under way, or it would be picked up.
            for rig in [&mut written, &mut played] {
                rig.run_in(frames(700), 113);
            }
            let events = vec![on(tick, 1, 60), off(tick + 600, 1)];
            written.cmd(EngineCmd::SetEvents { id: 2, events });
            // One bar after it was played, frame by frame.
            let due = frames(tick + BAR);
            let begins = |rig: &mut Rig| {
                rig.run_in(due - 10 - rig.frames, 113);
                assert_eq!(rig.voices(), 0);
                (0..20).position(|_| {
                    rig.run_in(1, 1);
                    rig.voices() > 0
                })
            };
            let place = (begins(&mut written), begins(&mut played));
            assert!(matches!(place, (Some(10 | 11), _)), "{place:?}");
            assert_eq!(place.0, place.1, "{tick} arriving at {arrives}, {bpm} bpm");
            // Only once.
            played.run_in(frames(600), 113);
            assert_silent(&mut played);
        }
    }
}

#[test]
fn a_place_just_ahead_of_the_playhead_is_not_from_the_last_round() {
    let mut rig = jam();
    run_ticks(&mut rig, 1000);
    // The other computer believes the song is a little further on.
    rig.guest(2, 2, 1100.0, true, strike(1, 60));
    rig.guest(2, 2, 1200.0, true, PerfEvent::Off { note: 1 });
    run_ticks(&mut rig, 2000);
    assert_eq!(onset(&rig, 0), None);
    run_ticks(&mut rig, BAR);
    let at = onset(&rig, 0).unwrap() / FRAMES_PER_TICK;
    assert!(
        (BAR as usize + 1100..=BAR as usize + 1102).contains(&at),
        "{at}"
    );
    assert_silent(&mut rig);
}

#[test]
fn a_change_of_tempo_does_not_move_a_waiting_note() {
    let mut rig = jam();
    run_ticks(&mut rig, 600);
    rig.guest(2, 2, 480.0, true, strike(1, 60));
    rig.guest(2, 2, 580.0, true, PerfEvent::Off { note: 1 });
    run_ticks(&mut rig, 400);
    rig.cmd(EngineCmd::SetTempo { bpm: 60.0 });
    let mut tick = 0.0;
    for _ in 0..4000 {
        let before = rig.heard.len();
        rig.run_in(48, 48);
        if onset(&rig, before).is_some() {
            tick = rig.status().tick;
            break;
        }
    }
    assert!((480.0..484.0).contains(&tick), "{tick}");
}

#[test]
fn whatever_order_things_arrive_in_a_note_begins_and_ends() {
    let mut rig = jam();
    run_ticks(&mut rig, 1000);
    // The beginning took so long that it looks as if it were ahead; its end did not.
    rig.guest(2, 2, 1200.0, true, strike(1, 60));
    rig.guest(2, 2, 900.0, true, PerfEvent::Off { note: 1 });
    // An end without a beginning, the same note twice, and one that is never let go of.
    rig.guest(2, 2, 900.0, true, PerfEvent::Off { note: 5 });
    rig.guest(2, 2, 910.0, true, strike(6, 64));
    rig.guest(2, 2, 920.0, true, strike(6, 65));
    run_ticks(&mut rig, BAR);
    assert!(rig.voices() > 0);
    rig.cmd(EngineCmd::GuestLeft { player: 2 });
    run_ticks(&mut rig, 100);
    assert_silent(&mut rig);
}

#[test]
fn notes_end_when_the_song_stops_going_round() {
    let ways: [&[EngineCmd]; 6] = [
        &[EngineCmd::Stop],
        &[EngineCmd::Seek { tick: 100 }],
        &[cycle(false, 0, BAR)],
        // The playhead is past the end of this one and plays on.
        &[cycle(true, 0, 960)],
        &[EngineCmd::Panic],
        &[EngineCmd::Load {
            project: project(vec![track(2, vec![])]),
        }],
    ];
    for way in ways {
        let mut rig = jam();
        run_ticks(&mut rig, 1500);
        // One that will be sounding, and one that will still be waiting.
        rig.guest(2, 2, 1400.0, true, strike(1, 60));
        rig.guest(3, 1, 1450.0, true, strike(1, 64));
        rig.guest(3, 1, 1490.0, true, PerfEvent::Off { note: 1 });
        run_ticks(&mut rig, BAR - 70);
        assert_eq!(rig.voices(), 1);
        way.iter().for_each(|cmd| rig.cmd(cmd.clone()));
        assert_silent(&mut rig);
        // What still comes about them does no harm, and the next note is heard.
        rig.guest(2, 2, 1500.0, true, PerfEvent::Off { note: 1 });
        rig.guest(2, 2, 1500.0, false, strike(2, 60));
        run_ticks(&mut rig, 100);
        assert_eq!(rig.voices(), 1, "{way:?}");
        rig.guest(2, 2, 1100.0, false, PerfEvent::Off { note: 2 });
        assert_silent(&mut rig);
    }
}

#[test]
fn a_cycle_moved_away_from_a_waiting_note_takes_it_along() {
    let mut rig = jam();
    run_ticks(&mut rig, 3000);
    rig.guest(2, 2, 2900.0, true, strike(1, 60));
    rig.guest(2, 2, 100.0, true, strike(2, 64));
    rig.cmd(cycle(true, 960, BAR));
    run_ticks(&mut rig, 850);
    // Place 100 will not come by again. 2900 does.
    let from = rig.heard.len();
    run_ticks(&mut rig, 1900);
    assert_eq!(onset(&rig, from), None);
    run_ticks(&mut rig, 100);
    assert_eq!(rig.voices(), 1);
    // Its end, too, may lie outside. It ends at the next jump at the latest.
    rig.cmd(cycle(true, 960, 1920 + 960));
    rig.guest(2, 2, 2000.0, true, PerfEvent::Off { note: 1 });
    assert_silent(&mut rig);
}

#[test]
fn without_a_round_later_is_now() {
    let mut rig = jam();
    rig.cmd(cycle(false, 0, BAR));
    run_ticks(&mut rig, 100);
    rig.guest(2, 2, 90.0, true, strike(1, 60));
    run_ticks(&mut rig, 50);
    assert_eq!(rig.voices(), 1);
    // It ends the way it began, even if the song goes round by now.
    rig.cmd(cycle(true, 0, BAR));
    rig.guest(2, 2, 140.0, true, PerfEvent::Off { note: 1 });
    run_ticks(&mut rig, 400);
    assert_eq!(rig.voices(), 0);
}

#[test]
fn everybody_numbers_their_own_notes() {
    let mut rig = jam();
    rig.touch(1, 50);
    for player in 1..=15 {
        rig.guest(player, 2, 0.0, false, strike(1, 40 + player));
    }
    run_ticks(&mut rig, 200);
    assert!(rig.voices() >= 12, "{}", rig.voices());
    rig.events();
    for player in 1..=14 {
        rig.cmd(EngineCmd::GuestLeft { player });
    }
    run_ticks(&mut rig, 400);
    assert_eq!(story(&rig.events())[0], "1/2 off #1 @200");
    rig.lift(1);
    run_ticks(&mut rig, 400);
    assert_eq!(rig.voices(), 1, "the last player still holds theirs");
    rig.cmd(EngineCmd::GuestLeft { player: 15 });
    assert_silent(&mut rig);
}

#[test]
fn strangers_and_tracks_that_are_gone_are_ignored() {
    let mut rig = jam();
    rig.guest(0, 2, 0.0, false, strike(1, 60));
    rig.guest(16, 2, 0.0, false, strike(1, 60));
    rig.guest(2, 99, 0.0, false, strike(1, 60));
    rig.guest(2, 2, f64::NAN, false, strike(1, 60));
    rig.guest(2, 99, 0.0, false, PerfEvent::Off { note: 1 });
    run_ticks(&mut rig, 100);
    assert_eq!((rig.voices(), rig.events().len()), (0, 0));
    rig.guest(2, 2, 100.0, false, strike(1, 60));
    rig.guest(2, 2, 100.0, true, strike(2, 64));
    rig.cmd(EngineCmd::RemoveTrack { id: 2 });
    rig.guest(2, 2, 120.0, false, PerfEvent::Off { note: 1 });
    rig.events();
    assert_silent(&mut rig);
    assert_eq!(rig.events(), []);
}

#[test]
fn a_new_sound_leaves_a_held_note_alone() {
    let mut other = organ();
    other.layers[0].transpose = 12;
    for later in [false, true] {
        let mut rig = jam();
        run_ticks(&mut rig, 100);
        rig.guest(2, 2, 90.0, later, strike(1, 60));
        run_ticks(&mut rig, BAR);
        assert_eq!(rig.voices(), 1);
        let patch = other.clone();
        rig.cmd(EngineCmd::SetPatch { id: 2, patch });
        run_ticks(&mut rig, 2000);
        assert_eq!(rig.voices(), 1, "it goes on in the old sound");
        rig.guest(2, 2, 2100.0, later, strike(2, 64));
        let left = PerfEvent::Off { note: 1 };
        rig.guest(2, 2, 2110.0, later, left);
        rig.guest(2, 2, 2120.0, later, PerfEvent::Off { note: 2 });
        run_ticks(&mut rig, BAR + 100);
        assert_silent(&mut rig);
    }
}

#[test]
fn the_tuner_and_the_faders_belong_to_the_host() {
    let mut rig = jam();
    rig.cmd(EngineCmd::SetTuner { on: true });
    let from = rig.heard.len();
    rig.guest(2, 2, 0.0, false, strike(1, 60));
    run_ticks(&mut rig, 200);
    assert!(
        onset(&rig, from).is_some(),
        "guests play on while the host tunes"
    );
    let mix = |mute, solo| Mix {
        mute,
        solo,
        ..Mix::default()
    };
    let level = |rig: &mut Rig| {
        run_ticks(rig, 200);
        let from = rig.heard.len();
        run_ticks(rig, 200);
        rig.heard[from..].iter().fold(0.0f32, |p, v| p.max(v.abs()))
    };
    for (id, mute, solo, heard) in [
        (2, true, false, false),
        (2, false, false, true),
        (1, false, true, false),
        (1, false, false, true),
    ] {
        let mix = mix(mute, solo);
        rig.cmd(EngineCmd::SetMix { id, mix });
        assert_eq!(level(&mut rig) > 0.001, heard, "{id} {mute} {solo}");
    }
}

#[test]
fn what_guests_play_is_marked_for_the_recording_it_belongs_to() {
    let mut rig = jam();
    run_ticks(&mut rig, 960);
    rig.guest(2, 2, 900.0, false, strike(1, 60));
    rig.cmd(EngineCmd::Record);
    run_ticks(&mut rig, 960);
    rig.guest(2, 2, 1900.0, false, strike(2, 62));
    rig.guest(2, 2, 1910.0, false, PerfEvent::Off { note: 2 });
    run_ticks(&mut rig, 480);
    rig.cmd(EngineCmd::PunchOut);
    run_ticks(&mut rig, 240);
    // Still on their way when it ended, and played after it.
    rig.guest(2, 2, 2300.0, false, strike(3, 64));
    rig.guest(2, 2, 2600.0, false, strike(4, 65));
    rig.cmd(EngineCmd::Stop);
    rig.cmd(EngineCmd::Seek { tick: 960 });
    run_ticks(&mut rig, 240);
    rig.guest_hearing(Hearing::Before, 2, 2, 2350.0, false, strike(5, 67));
    rig.guest_hearing(Hearing::Before, 2, 2, 2500.0, false, strike(8, 72));
    rig.guest_hearing(Hearing::Apart, 2, 2, 960.0, false, strike(6, 69));
    rig.run_secs(6.0);
    rig.guest_hearing(Hearing::Before, 2, 2, 2350.0, false, strike(7, 71));
    let expected = [
        "2/2 on 60 @900",
        "start @960",
        "2/2 on 62 @1900*",
        "2/2 off #2 @1910*",
        "stop @2400",
        "2/2 on 64 @2300*",
        "2/2 on 65 @2600",
        "2/2 on 67 @2350*",
        "2/2 on 72 @2500",
        "2/2 on 69 @960",
        "2/2 on 71 @2350",
    ];
    assert_eq!(story(&rig.events()), expected);
}

/// Record the first two beats of a silent song, stop, and be back at the start.
fn a_short_take() -> Rig {
    let mut rig = Rig::new(project(vec![track(1, vec![]), track(2, vec![])]));
    rig.cmd(EngineCmd::Record);
    run_ticks(&mut rig, 1920);
    rig.cmd(EngineCmd::Stop);
    rig.cmd(EngineCmd::Seek { tick: 0 });
    assert_eq!(story(&rig.events()), ["start @0", "stop @1920"]);
    rig
}

/// What is heard of one more note after a take, and whether it was recorded.
fn one_more(rig: &mut Rig, hearing: Hearing, tick: f64) -> Vec<String> {
    let before = rig.heard.len();
    rig.guest_hearing(hearing, 2, 2, tick, false, strike(1, 60));
    run_ticks(rig, 100);
    assert!(onset(rig, before).is_some(), "everything is heard");
    rig.guest_hearing(
        hearing,
        2,
        2,
        tick + 100.0,
        false,
        PerfEvent::Off { note: 1 },
    );
    run_ticks(rig, 100);
    story(&rig.events())
}

#[test]
fn after_a_stop_only_what_was_on_its_way_is_recorded() {
    use Hearing::*;
    // The host has not heard of the stop yet, or has.
    for hearing in [Now, Before] {
        let mut rig = a_short_take();
        let story = one_more(&mut rig, hearing, 1700.0);
        assert_eq!(story, ["2/2 on 60 @1700*", "2/2 off #1 @1800*"]);
        // Played along for a moment after the stop, before the news of it came. That is heard, and no more.
        for tick in [1920.0, 1921.0, 1950.0, 2400.0] {
            let story = one_more(&mut rig, hearing, tick);
            assert!(story.iter().all(|s| !s.ends_with('*')), "{story:?}");
        }
        // A note that was let go of after the stop ends there: the document layer knows where that is.
        let story = one_more(&mut rig, hearing, 1860.0);
        assert_eq!(story, ["2/2 on 60 @1860*", "2/2 off #1 @1960"]);
        // The last moment is not rounded to the end.
        let story = one_more(&mut rig, hearing, 1919.8);
        assert_eq!(story, ["2/2 on 60 @1919*", "2/2 off #1 @2020"]);
    }
    // The playhead is back where the take began, but nobody is playing along.
    let mut rig = a_short_take();
    for tick in [0.0, 1.0, 300.0] {
        let story = one_more(&mut rig, Apart, tick);
        assert!(story.iter().all(|s| !s.ends_with('*')), "{story:?}");
    }
}

#[test]
fn a_new_start_is_not_a_part_of_the_last_take() {
    let mut rig = a_short_take();
    rig.cmd(EngineCmd::Play);
    run_ticks(&mut rig, 300);
    assert_eq!(
        one_more(&mut rig, Hearing::Now, 290.0),
        ["2/2 on 60 @290", "2/2 off #1 @390"]
    );
    // This one comes from before the stop, although the song is already running again.
    assert_eq!(
        one_more(&mut rig, Hearing::Before, 1600.0),
        ["2/2 on 60 @1600*", "2/2 off #1 @1700*"]
    );
    rig.cmd(EngineCmd::Record);
    // Now there is another recording, which it does not belong to either.
    let story = one_more(&mut rig, Hearing::Before, 1600.0);
    assert_eq!(story[1..], ["2/2 on 60 @1600", "2/2 off #1 @1700"]);
    rig.cmd(EngineCmd::PunchOut);
    rig.cmd(EngineCmd::Stop);
    rig.cmd(EngineCmd::Play);
    run_ticks(&mut rig, 100);
    rig.cmd(EngineCmd::Stop);
    rig.events();
    // The run that ended last had no recording in it.
    assert_eq!(
        one_more(&mut rig, Hearing::Before, 900.0),
        ["2/2 on 60 @900", "2/2 off #1 @1000"]
    );
}

#[test]
fn late_notes_find_their_pass_of_the_cycle() {
    let mut rig = jam();
    rig.cmd(EngineCmd::Record);
    run_ticks(&mut rig, BAR + 1000);
    rig.cmd(EngineCmd::Stop);
    rig.cmd(EngineCmd::Seek { tick: 0 });
    rig.events();
    // In the last pass, before the jump, and a moment after the stop, which is not nearly a round ago.
    for (tick, mark) in [(900.0, "*"), (3800.0, "*"), (1040.0, "")] {
        rig.guest_hearing(Hearing::Before, 2, 2, tick, false, strike(1, 60));
        let expected = format!("2/2 on 60 @{tick}{mark}");
        assert_eq!(story(&rig.events()), [expected]);
        rig.guest_hearing(
            Hearing::Before,
            2,
            2,
            tick,
            false,
            PerfEvent::Off { note: 1 },
        );
        rig.events();
    }
}

/// Host and guests hear the song at the same time, later than it is made. What a guest plays after the
/// host has pressed Stop is not recorded, even if the engine had got that far already.
#[test]
fn a_take_ends_for_everybody_where_the_host_heard_it() {
    let mut rig = Rig::new(project(vec![track(1, vec![]), track(2, vec![])]));
    rig.cmd(EngineCmd::SetMetronome {
        metronome: Metronome {
            count_in_bars: 0,
            ..Metronome::default()
        },
    });
    rig.engine.set_hearing_delay(0.1);
    rig.cmd(EngineCmd::Record);
    // 100 ms are 192 ticks.
    run_ticks(&mut rig, 1920 + 192);
    rig.cmd(EngineCmd::Stop);
    rig.cmd(EngineCmd::Seek { tick: 0 });
    assert_eq!(story(&rig.events()), ["start @0", "stop @1920"]);
    for (tick, mark) in [(1900.0, "*"), (1930.0, ""), (2100.0, "")] {
        rig.guest_hearing(Hearing::Before, 2, 2, tick, false, strike(1, 60));
        let expected = format!("2/2 on 60 @{tick}{mark}");
        assert_eq!(story(&rig.events()), [expected]);
    }
}

#[test]
fn a_guest_in_the_room_can_play_the_first_beat() {
    let mut rig = Rig::new(project(vec![track(1, vec![]), track(2, vec![])]));
    let metronome = Metronome {
        count_in_bars: 1,
        ..Metronome::default()
    };
    rig.cmd(EngineCmd::SetMetronome { metronome });
    rig.cmd(EngineCmd::Record);
    run_ticks(&mut rig, BAR - 100);
    // Somebody who hears nothing of the song does not start a recording.
    rig.guest_hearing(Hearing::Apart, 3, 2, 0.0, false, strike(1, 50));
    rig.guest(2, 2, 0.0, false, strike(1, 60));
    run_ticks(&mut rig, 200);
    rig.guest(2, 2, 0.0, false, strike(2, 64));
    let expected = ["3/2 on 50 @0", "start @0", "2/2 on 60 @0*", "2/2 on 64 @0*"];
    assert_eq!(story(&rig.events()), expected);
}

#[test]
fn guests_do_not_start_a_recording_that_waits_for_the_host() {
    let mut rig = Rig::new(project(vec![track(1, vec![]), track(2, vec![])]));
    rig.cmd(EngineCmd::RecordOnFirstNote);
    rig.guest(2, 2, 0.0, false, strike(1, 60));
    rig.run_secs(0.5);
    assert_eq!(rig.status().state, TransportState::Waiting);
    rig.touch(1, 50);
    assert_eq!(rig.status().state, TransportState::Recording);
}

/// In a round being recorded, the song has learned the note by the time the queue comes to it.
#[test]
fn a_recorded_note_is_not_heard_twice() {
    for (tick, news) in [(2000, 30), (10, 40)] {
        let mut rig = jam();
        run_ticks(&mut rig, tick + 700);
        rig.guest(2, 2, tick as f64, true, strike(1, 60));
        let end = PerfEvent::Off { note: 1 };
        rig.guest(2, 2, tick as f64 + 600.0, true, end);
        run_ticks(&mut rig, BAR - tick - 700 + news);
        let events = vec![on(tick, 77, 60), off(tick + 600, 77)];
        rig.cmd(EngineCmd::SetEvents { id: 2, events });
        let mut most = 0;
        for _ in 0..BAR / 40 {
            run_ticks(&mut rig, 40);
            most = most.max(rig.voices());
        }
        assert_eq!(most, 1, "at {tick}");
    }
}

/// Anything in any order. In the end everybody lets go or leaves, and it is quiet.
#[test]
fn no_note_ever_hangs() {
    let mut seed = 7u64;
    let mut below = |n: u64| {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (seed ^ (seed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        ((z ^ (z >> 27)) >> 7) % n
    };
    let mut patches = [organ(), organ(), organ()];
    patches[1].layers[0].transpose = 7;
    patches[2].bypass.dirt = true;
    for round in 0..60 {
        let mut rig = jam();
        for _ in 0..150 {
            let player = 1 + below(4) as u8;
            let (id, later) = (1 + below(3) as TrackId, below(2) == 0);
            let here = rig.status().tick;
            let tick = match below(5) {
                0 => below(2 * BAR as u64) as f64,
                _ => (here - below(300) as f64).rem_euclid(BAR as f64),
            };
            let note = below(6) as NoteId;
            match below(24) {
                0..=7 => rig.guest(player, id, tick, later, strike(note, 40 + below(30) as u8)),
                8..=13 => rig.guest(player, id, tick, later, PerfEvent::Off { note }),
                14 | 15 => {
                    let semis = below(5) as f32 - 2.0;
                    rig.guest(player, id, tick, later, PerfEvent::Bend { note, semis });
                }
                16 => rig.cmd([EngineCmd::Stop, EngineCmd::Play][below(2) as usize].clone()),
                17 => {
                    let (start, len) = (below(3) as Tick * 960, 960 + below(2880) as Tick);
                    rig.cmd(cycle(below(4) > 0, start, start + len));
                }
                18 => rig.cmd(EngineCmd::Seek {
                    tick: below(BAR as u64) as Tick,
                }),
                19 => {
                    let patch = patches[below(3) as usize].clone();
                    rig.cmd(EngineCmd::SetPatch { id, patch });
                }
                20 if below(2) == 0 => rig.cmd(EngineCmd::RemoveTrack { id }),
                20 | 21 => {
                    let events = vec![on(500, 1, 45), off(900, 1)];
                    let track = track(id, events);
                    rig.cmd(EngineCmd::PutTrack { track });
                }
                22 => rig.cmd(EngineCmd::GuestLeft { player }),
                _ => rig.cmd(
                    [EngineCmd::Record, EngineCmd::PunchOut, EngineCmd::Play][below(3) as usize]
                        .clone(),
                ),
            }
            rig.run_in(below(9000) as usize, 480);
        }
        rig.cmd(EngineCmd::Stop);
        if round % 2 == 0 {
            (1..=4).for_each(|player| rig.cmd(EngineCmd::GuestLeft { player }));
        } else {
            for (player, note) in (1..=4).flat_map(|p| (0..6).map(move |n| (p, n))) {
                rig.guest(player, 1, 0.0, true, PerfEvent::Off { note });
            }
        }
        rig.run_secs(3.0);
        assert_eq!(rig.voices(), 0, "round {round}");
    }
}
