//! Count-in, takes, and the order of events the document layer relies on.

mod common;
use common::*;
use rh_model::*;
use TransportState::*;

fn with_count_in(bars: u8) -> Rig {
    let mut p = project(vec![track(1, vec![])]);
    p.metronome.count_in_bars = bars;
    p.metronome.on_while_recording = true;
    Rig::new(p)
}

#[test]
fn count_in_holds_the_position_and_counts_down() {
    let mut rig = with_count_in(1);
    rig.cmd(EngineCmd::Seek { tick: 3840 });
    rig.cmd(EngineCmd::Record);
    for expected in [4, 3, 2, 1] {
        rig.run(100);
        let s = rig.status();
        assert_eq!((s.state, s.count_in, s.tick), (CountIn, expected, 3840.0));
        rig.run(24_000 - 200);
        assert_eq!(rig.status().count_in, expected);
        rig.run(100);
    }
    assert_eq!(rig.events(), []);
    rig.run_in(1, 1);
    let s = rig.status();
    assert_eq!((s.state, s.count_in), (Recording, 0));
    assert!(s.tick - 3840.0 < 0.1);
    assert_eq!(story(&rig.events()), ["start @3840"]);
    // It is always audible, whatever the metronome switch says.
    for beat in 0..4 {
        assert!(
            rh_lab::peak(&rig.heard[24_000 * beat..][..2_000]) > 0.05,
            "beat {beat}"
        );
    }
}

#[test]
fn notes_just_ahead_of_the_downbeat_belong_to_the_take() {
    let mut rig = with_count_in(1);
    rig.cmd(EngineCmd::Record);
    rig.run_secs(1.0);
    rig.touch(1, 50); // far too early: heard, but not recorded
    rig.run_secs(0.9);
    rig.touch(2, 60); // 100 ms early
    rig.run_secs(0.05);
    rig.touch(3, 64);
    rig.cmd(EngineCmd::TouchBend { id: 2, semis: 1.0 });
    rig.lift(2); // 50 ms long, over before the downbeat
    rig.run_secs(0.15);
    rig.lift(1);
    rig.lift(3); // 100 ms after the downbeat, which is 192 ticks
    assert_eq!(
        story(&rig.events()),
        [
            "on 50 @0",
            "start @0",
            "on 60 @0*",
            "on 64 @0*",
            "bend 1 @0*",
            "off @96*",
            "off @192",
            "off @192*",
        ]
    );
    assert_eq!(rig.status().state, Recording);
}

#[test]
fn abandoning_a_count_in_ends_whatever_was_announced() {
    let mut rig = with_count_in(1);
    rig.cmd(EngineCmd::Record);
    rig.run_secs(0.5);
    rig.cmd(EngineCmd::Stop);
    assert_eq!(rig.events(), []);
    rig.cmd(EngineCmd::Record);
    rig.run_secs(1.95);
    rig.touch(1, 60);
    rig.cmd(EngineCmd::Stop);
    assert_eq!(story(&rig.events()), ["start @0", "on 60 @0*", "stop @0"]);
    assert_eq!(rig.status().state, Stopped);
}

#[test]
fn a_take_is_reported_in_order_exactly_once() {
    let mut rig = with_count_in(0);
    rig.cmd(EngineCmd::Record);
    rig.cmd(EngineCmd::Record);
    rig.cmd(EngineCmd::Play);
    rig.run(24_000);
    rig.touch(1, 60);
    rig.run(12_000);
    rig.lift(1);
    rig.run(12_000);
    rig.cmd(EngineCmd::Stop);
    rig.cmd(EngineCmd::Stop);
    rig.touch(1, 62);
    rig.lift(1);
    assert_eq!(
        story(&rig.events()),
        [
            "start @0",
            "on 60 @960*",
            "off @1440*",
            "stop @1920",
            "on 62 @1920",
            "off @1920"
        ]
    );
    rig.run(24_000);
    let s = rig.status();
    assert_eq!(
        (s.state, s.tick),
        (Stopped, 1920.0),
        "stopping holds the position"
    );
}

#[test]
fn punching_in_and_out_keeps_playing() {
    let mut rig = with_count_in(2);
    rig.cmd(EngineCmd::Play);
    rig.run(24_000);
    rig.touch(1, 60); // held across the punch, so not part of the take
    rig.cmd(EngineCmd::Record);
    assert_eq!(rig.status().state, Recording);
    rig.run(12_000);
    rig.lift(1);
    rig.touch(2, 62);
    rig.run(12_000);
    rig.cmd(EngineCmd::PunchOut);
    assert_eq!(rig.status().state, Playing);
    rig.run(24_000);
    rig.lift(2);
    assert_eq!(
        story(&rig.events()),
        [
            "on 60 @960",
            "start @960",
            "off @1440",
            "on 62 @1440*",
            "stop @1920",
            "off @2880"
        ]
    );
}

#[test]
fn cycle_recording_reports_every_pass() {
    let mut rig = with_count_in(0);
    rig.cmd(EngineCmd::SetCycle {
        cycle: Cycle {
            on: true,
            start: 0,
            end: 1920,
        },
    });
    rig.cmd(EngineCmd::Seek { tick: 960 });
    rig.cmd(EngineCmd::Record);
    rig.run(12_000);
    rig.touch(1, 60);
    rig.run(12_000);
    // The playhead sits exactly on the seam: this note is heard on the next downbeat.
    rig.touch(2, 64);
    rig.run(48_000);
    rig.lift(1);
    rig.cmd(EngineCmd::Stop);
    assert_eq!(
        story(&rig.events()),
        [
            "start @960",
            "on 60 @1440*",
            "wrap",
            "on 64 @0*",
            "wrap",
            "off @0*",
            "stop @0"
        ]
    );
}

#[test]
fn playing_a_cycle_without_recording_reports_no_passes() {
    let mut rig = with_count_in(0);
    rig.cmd(EngineCmd::SetCycle {
        cycle: Cycle {
            on: true,
            start: 0,
            end: 960,
        },
    });
    rig.cmd(EngineCmd::Play);
    rig.run(100_000);
    assert_eq!(rig.events(), []);
}

#[test]
fn punching_in_exactly_on_the_seam_does_not_report_a_pass() {
    let mut rig = with_count_in(0);
    let cycle = Cycle {
        on: true,
        start: 0,
        end: 960,
    };
    rig.cmd(EngineCmd::SetCycle { cycle });
    rig.cmd(EngineCmd::Play);
    rig.run(24_000);
    rig.cmd(EngineCmd::Record);
    rig.run(24_000);
    // The same on the way out: the take ends with the lap, not a sample into the next.
    rig.cmd(EngineCmd::PunchOut);
    rig.run(24_000);
    assert_eq!(story(&rig.events()), ["start @0", "stop @960"]);
}

#[test]
fn recording_waits_for_the_first_note() {
    let mut rig = with_count_in(1);
    rig.cmd(EngineCmd::Seek { tick: 1920 });
    rig.cmd(EngineCmd::RecordOnFirstNote);
    rig.run_secs(3.21);
    let s = rig.status();
    assert_eq!((s.state, s.tick, s.count_in), (Waiting, 1920.0, 0));
    rig.touch(1, 60);
    assert_eq!(rig.status().state, Recording);
    rig.run(24_000);
    rig.lift(1);
    rig.touch(2, 62);
    rig.cmd(EngineCmd::Stop);
    assert_eq!(
        story(&rig.events()),
        [
            "start @1920",
            "on 60 @1920*",
            "off @2880*",
            "on 62 @2880*",
            "stop @2880"
        ]
    );
}

#[test]
fn waiting_can_be_called_off() {
    let mut rig = with_count_in(1);
    rig.cmd(EngineCmd::RecordOnFirstNote);
    rig.run(1000);
    rig.cmd(EngineCmd::PunchOut);
    assert_eq!(rig.status().state, Stopped);
    rig.cmd(EngineCmd::RecordOnFirstNote);
    rig.cmd(EngineCmd::Play);
    assert_eq!(rig.status().state, Playing);
    rig.touch(1, 60);
    assert_eq!(story(&rig.events()), ["on 60 @0"]);
}

#[test]
fn a_jump_ends_the_take_where_it_left_off() {
    let mut rig = with_count_in(0);
    rig.cmd(EngineCmd::Record);
    rig.run(24_000);
    rig.cmd(EngineCmd::Seek { tick: 7680 });
    let s = rig.status();
    assert_eq!((s.state, s.tick), (Playing, 7680.0));
    assert_eq!(story(&rig.events()), ["start @0", "stop @960"]);
}

#[test]
fn the_guitar_is_recorded_like_touch_and_ends_when_unplugged() {
    let mut rig = with_count_in(0);
    rig.cmd(EngineCmd::Record);
    // Two picked strings, some time apart, as a single-channel guitar sends them.
    rig.engine.midi(&[0x90, 60, 100]);
    rig.run(4_800);
    rig.engine.midi(&[0x90, 67, 100]);
    rig.run(4_800);
    let s = rig.status();
    assert_eq!(s.voices, 2);
    assert_eq!(s.keys, [0, 1 << 28, 1 << 3, 0]);
    rig.engine.midi_disconnected();
    rig.run_secs(2.0);
    let s = rig.status();
    assert_eq!((s.voices, s.keys), (0, [0; 4]));
    let notes: Vec<_> = story(&rig.events())
        .into_iter()
        .filter(|s| s.starts_with('o'))
        .collect();
    assert_eq!(
        notes,
        ["on 60 @0*", "on 67 @192*", "off @384*", "off @384*"]
    );
}

#[test]
fn a_note_under_the_pedal_is_recorded_for_as_long_as_it_sounds() {
    let mut rig = with_count_in(0);
    rig.cmd(EngineCmd::Record);
    rig.engine.midi(&[0xB0, 64, 127]);
    rig.touch(1, 60);
    rig.run(12_000);
    rig.lift(1);
    rig.touch(2, 64);
    rig.run(12_000);
    assert_eq!(
        rig.status().keys,
        [0, 0, 1, 0],
        "the screen shows what is held"
    );
    assert_eq!(rig.voices(), 2);
    rig.lift(2);
    rig.run(12_000);
    assert_eq!(
        story(&rig.events()),
        ["start @0", "on 60 @0*", "on 64 @480*"]
    );
    rig.engine.midi(&[0xB0, 64, 0]);
    // Without the pedal everything is as before.
    rig.touch(3, 67);
    rig.run(12_000);
    rig.lift(3);
    assert_eq!(
        story(&rig.events()),
        ["off @1440*", "off @1440*", "on 67 @1440*", "off @1920*"]
    );
}

#[test]
fn stopping_under_the_pedal_ends_the_take_first_and_then_the_notes() {
    let mut rig = with_count_in(0);
    rig.cmd(EngineCmd::Record);
    rig.engine.midi(&[0xB0, 64, 127]);
    rig.touch(1, 60);
    rig.run(12_000);
    rig.lift(1);
    rig.run(12_000);
    rig.cmd(EngineCmd::Stop);
    // Whoever keeps the take ends its open notes where it stopped, like any other held note.
    assert_eq!(
        story(&rig.events()),
        ["start @0", "on 60 @0*", "stop @960", "off @960"]
    );
    rig.engine.midi(&[0xB0, 64, 0]);
    assert_eq!(story(&rig.events()), [""; 0], "each note ends once");
}

#[test]
fn a_new_take_does_not_adopt_notes_the_pedal_still_holds() {
    let mut rig = with_count_in(0);
    rig.engine.midi(&[0xB0, 64, 127]);
    rig.cmd(EngineCmd::Play);
    rig.touch(1, 60);
    rig.lift(1);
    rig.run(24_000);
    rig.cmd(EngineCmd::Record);
    rig.run(24_000);
    rig.engine.midi(&[0xB0, 64, 0]);
    assert_eq!(
        story(&rig.events()),
        ["on 60 @0", "start @960", "off @1920"]
    );
}

#[test]
fn the_pedal_lets_every_note_end_when_the_guitar_or_the_song_goes_away() {
    let ends = |finish: &dyn Fn(&mut Rig)| {
        let mut rig = with_count_in(0);
        rig.engine.midi(&[0xB0, 64, 127]);
        for id in 1..=3 {
            rig.touch(id, 60 + id as u8);
            rig.lift(id);
        }
        rig.engine.midi(&[0x90, 50, 100]);
        rig.run(4_800);
        rig.events();
        finish(&mut rig);
        story(&rig.events()).len()
    };
    assert_eq!(ends(&|rig| rig.engine.midi_disconnected()), 4);
    assert_eq!(ends(&|rig| rig.cmd(EngineCmd::Panic)), 4);
    let other = || project(vec![track(9, vec![])]);
    assert_eq!(
        ends(&|rig| rig.cmd(EngineCmd::Load { project: other() })),
        3
    );
    // More notes than there is room for: the oldest are reported early, none are lost.
    let mut rig = with_count_in(0);
    rig.engine.midi(&[0xB0, 64, 127]);
    for i in 0..600 {
        rig.touch(1, (i % 128) as u8);
        rig.lift(1);
    }
    rig.engine.midi(&[0xB0, 64, 0]);
    let story = story(&rig.events());
    assert_eq!(story.iter().filter(|s| s.starts_with("off")).count(), 600);
}
