//! Capture: playing first and deciding later.

mod common;

use common::*;
use rh_model::*;

/// Ticks per second at the starting tempo of 86.
fn ticks(secs: f64) -> Tick {
    secs_to_ticks(secs, 86.0).round() as Tick
}

#[test]
fn takes_the_last_phrase_to_the_bar_under_the_playhead() {
    let mut p = Player::new(Template::JustPlay);
    assert!(!p.s.view().can_capture);
    p.free_note(0.5, 40, 90);
    p.time += 4.0;
    p.free_note(0.5, 60, 90);
    p.time += 1.0;
    p.free_note(0.5, 64, 80);
    p.act(Action::Seek {
        tick: 2 * BAR + 700,
    });
    assert!(p.s.view().can_capture);
    p.act(Action::Capture);
    let second = 2 * BAR + ticks(1.5);
    assert_eq!(
        p.notes(),
        [(2 * BAR, ticks(0.5), 60), (second, ticks(0.5), 64)]
    );
    assert_eq!(p.spans(), [(2, 3, 2)]);
    assert_eq!(p.s.view().undo_label, "Capture");
    assert!(p.notice().contains("2 notes"));
}

#[test]
fn cannot_be_repeated_for_the_same_notes() {
    let mut p = Player::new(Template::JustPlay);
    p.free_note(0.5, 60, 90);
    let held = p.on(0, false, 64, 90);
    p.time += 0.5;
    p.free_note(0.1, 65, 90);
    p.act(Action::Capture);
    assert_eq!(p.notes().len(), 3, "a note that still rings is part of it");
    assert!(!p.s.view().can_capture);
    p.off(0, false, held);
    let before = p.project().clone();
    assert_eq!(p.act(Action::Capture), []);
    assert_eq!(p.project(), &before);
    assert!(p.notice().contains("Nothing to capture"));
    p.free_note(0.5, 67, 90);
    assert!(p.s.view().can_capture);
}

#[test]
fn a_soft_pickup_leads_into_the_bar_line() {
    let mut p = Player::new(Template::JustPlay);
    p.free_note(0.2, 60, 40);
    p.time += 0.1;
    p.free_note(0.5, 62, 100);
    p.act(Action::Capture);
    let notes = p.notes();
    assert_eq!(notes[1].0, BAR, "the strong note is on the one");
    assert_eq!(notes[0].0, BAR - ticks(0.3));
    assert_eq!(p.spans(), [(0, 2, 2)]);
}

#[test]
fn a_strum_starts_on_the_bar_even_if_its_first_string_is_soft() {
    let mut p = Player::new(Template::JustPlay);
    for (i, vel) in [40, 60, 100, 100].into_iter().enumerate() {
        p.on(0, false, 50 + i as u8 * 5, vel);
        p.time += 0.012;
    }
    p.time += 1.0;
    p.act(Action::Capture);
    assert_eq!(p.notes()[0].0, 0);
    assert_eq!(p.spans(), [(0, 1, 4)]);
}

#[test]
fn played_along_with_the_song_it_stays_where_it_was_played() {
    let mut p = Player::new(Template::JustPlay);
    p.free_note(0.3, 40, 90);
    p.act(Action::PlayStop);
    p.status(TransportState::Playing, 0.0);
    let id = p.on(BAR + 333, false, 60, 90);
    p.time += ticks_to_secs(500.0, 86.0);
    p.off(BAR + 833, false, id);
    // Stopping first makes no difference.
    p.act(Action::PlayStop);
    p.status(TransportState::Stopped, 0.0);
    p.act(Action::Capture);
    assert_eq!(p.notes(), [(BAR + 333, 500, 60)]);
}

#[test]
fn going_round_a_cycle_it_keeps_the_last_time_round() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::SetCycle {
        cycle: Cycle {
            on: true,
            start: 0,
            end: BAR,
        },
    });
    p.act(Action::PlayStop);
    p.status(TransportState::Playing, 0.0);
    // Quarter notes for three rounds, a new key each time.
    for beat in 0..12 {
        let id = p.on(beat % 4 * PPQ, false, 60 + beat as u8, 90);
        p.time += ticks_to_secs(PPQ as f64, 86.0);
        p.off((beat + 1) % 4 * PPQ, false, id);
    }
    p.act(Action::Capture);
    let expected: Vec<_> = (0..4).map(|b| (b * PPQ, PPQ, 68 + b as u8)).collect();
    assert_eq!(p.notes(), expected);
    assert_eq!(p.spans(), [(0, 1, 4)]);
}

#[test]
fn recorded_notes_are_not_offered_again_but_discarded_ones_are() {
    let mut p = Player::new(Template::JustPlay);
    p.start_recording(0);
    p.note(0, 400, 60);
    assert!(!p.s.view().can_capture);
    p.stop_recording(BAR);
    assert!(!p.s.view().can_capture);

    p.start_recording(0);
    p.note(0, 400, 72);
    p.act(Action::Undo);
    assert!(
        p.s.view().can_capture,
        "the thrown away pass can still be saved"
    );
    p.stop_recording(BAR);
    p.act(Action::Capture);
    assert_eq!(p.notes(), [(0, 400, 60), (0, 400, 72)]);
}

#[test]
fn bends_are_captured_too() {
    let mut p = Player::new(Template::JustPlay);
    let id = p.on(0, false, 60, 90);
    for _ in 0..50 {
        p.time += 0.01;
        let semis = (p.time - 10.0) as f32 * 4.0;
        p.perform(0, false, PerfEvent::Bend { note: id, semis });
    }
    p.off(0, false, id);
    p.act(Action::Capture);
    let note = &p.regions()[0].notes[0];
    let last = note.bends.last().unwrap();
    assert!(
        (last.value - 2.0).abs() < 0.01 && (last.at - ticks(0.5)).abs() < 3,
        "{note:?}"
    );
    assert!(note.bends.len() <= 4);
}

#[test]
fn at_least_three_minutes_are_remembered_and_memory_stays_bounded() {
    // Two notes a second, without a pause.
    let captured_after = |notes: u32| {
        let mut p = Player::new(Template::JustPlay);
        for i in 0..notes {
            let at = 10.0 + i as f64 * 0.5;
            let note = 0x4100_0000 + i;
            let on = PerfEvent::On {
                note,
                key: 60,
                vel: 90,
                string: 1,
            };
            for (time, ev) in [(at, on), (at + 0.4, PerfEvent::Off { note })] {
                let recording = false;
                p.s.on_event(EngineEvent::Performed {
                    time,
                    tick: 0.0,
                    recording,
                    ev,
                });
            }
        }
        p.act(Action::Capture);
        p.notes().len()
    };
    assert_eq!(captured_after(400), 400, "200 seconds of playing");
    let kept = captured_after(5000);
    assert!((360..=620).contains(&kept), "{kept} of 2500 seconds");
}

#[test]
fn an_engine_that_starts_over_does_not_mix_up_the_clock() {
    let mut p = Player::new(Template::JustPlay);
    p.time = 500.0;
    p.free_note(0.5, 60, 90);
    p.time = 0.5;
    p.free_note(0.5, 64, 90);
    p.act(Action::Capture);
    assert_eq!(p.notes(), [(0, ticks(0.5), 64)]);
}

#[test]
fn a_last_chord_that_still_rings_lasts_to_the_bar_line() {
    let mut p = Player::new(Template::JustPlay);
    p.free_note(0.5, 60, 90);
    p.time += 0.5;
    p.on(0, false, 64, 90);
    p.act(Action::Capture);
    assert_eq!(p.notes()[1], (ticks(1.0), BAR - ticks(1.0), 64));

    // A push into the next bar rings through that bar.
    let mut p = Player::new(Template::JustPlay);
    p.free_note(0.5, 60, 90);
    p.time += ticks_to_secs(3700.0, 86.0) - 0.5;
    p.on(0, false, 64, 90);
    p.act(Action::Capture);
    assert_eq!(p.notes()[1], (3700, 2 * BAR - 3700, 64));
}

#[test]
fn while_the_song_runs_a_ringing_note_lasts_until_now() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::PlayStop);
    p.status(TransportState::Playing, 0.0);
    p.on(1000, false, 60, 90);
    p.status(TransportState::Playing, 2500.0);
    p.act(Action::Capture);
    assert_eq!(p.notes(), [(1000, 1500, 60)]);

    // Around the loop point it ends with the loop.
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::SetCycle {
        cycle: Cycle {
            on: true,
            start: 0,
            end: BAR,
        },
    });
    p.act(Action::PlayStop);
    p.status(TransportState::Playing, 0.0);
    p.on(3000, false, 60, 90);
    p.status(TransportState::Playing, 200.0);
    p.act(Action::Capture);
    assert_eq!(p.notes(), [(3000, 840, 60)]);
}
