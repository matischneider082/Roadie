//! The tuner: strings are shown, and that is all that happens.

mod common;
use common::*;
use rh_model::*;

fn silence(rig: &mut Rig, secs: f64) -> f32 {
    let from = rig.heard.len();
    rig.run_secs(secs);
    rh_lab::peak(&rig.heard[from..])
}

/// A low E of the guitar in position II, a little flat, as it is sent: pitch first, then the note.
fn pluck_low_e(rig: &mut Rig) {
    rig.engine.midi(&[0xE5, 0, 58]);
    rig.engine.midi(&[0x95, 40, 25]);
}

fn multi() -> EngineProject {
    let mut p = project(vec![track(1, vec![])]);
    p.input.mode = ModeSetting::Multi;
    p
}

#[test]
fn strings_are_seen_and_not_heard() {
    let mut rig = Rig::new(multi());
    rig.cmd(EngineCmd::SetTuner { on: true });
    rig.events();
    pluck_low_e(&mut rig);
    rig.touch(1, 64);
    assert_eq!(silence(&mut rig, 0.5), 0.0);
    let s = rig.status();
    assert!(s.strings[5].on && s.strings[5].key == 40);
    assert!((s.strings[5].bend + 0.1875).abs() < 1e-3, "true pitch");
    assert_ne!(s.keys, [0; 4]);
    assert_eq!(s.voices, 0);
    assert_eq!(story(&rig.events()), [""; 0], "nothing to capture");
    // A string that still rings when the tuner closes stays quiet to its end.
    rig.cmd(EngineCmd::SetTuner { on: false });
    rig.engine.midi(&[0xE5, 0, 64]);
    rig.engine.midi(&[0x85, 40, 0]);
    rig.lift(1);
    assert_eq!(silence(&mut rig, 0.1), 0.0);
    assert_eq!(story(&rig.events()), [""; 0]);
    pluck_low_e(&mut rig);
    assert!(silence(&mut rig, 0.5) > 0.01, "and it plays again");
    assert_eq!(story(&rig.events())[0], "on 40 @0");
}

#[test]
fn what_sounds_fades_when_it_opens_and_the_song_plays_on() {
    let song = vec![on(0, 1, 72), off(96_000, 1)];
    let mut p = multi();
    p.tracks.push(track(2, song));
    let mut rig = Rig::new(p);
    rig.cmd(EngineCmd::Play);
    rig.engine.midi(&[0xB0, 64, 127]);
    pluck_low_e(&mut rig);
    rig.touch(1, 64);
    rig.touch(2, 67);
    rig.lift(2);
    rig.run_secs(0.5);
    assert_eq!(rig.voices(), 4);
    let calm = rh_lab::max_step(&rig.heard[12_000..]);
    let from = rig.heard.len();
    rig.cmd(EngineCmd::SetTuner { on: true });
    rig.run_secs(2.0);
    assert_eq!(rig.voices(), 1, "only the song");
    assert!(
        rh_lab::max_step(&rig.heard[from..]) < 1.5 * calm,
        "no click"
    );
    let events = rig.events();
    let story = story(&events);
    let count = |what: &str| story.iter().filter(|s| s.starts_with(what)).count();
    assert_eq!((count("on"), count("off")), (3, 3), "{story:?}");
    assert!(rig.status().strings[5].on, "still shown");
    rig.cmd(EngineCmd::SetTuner { on: true });
    assert_eq!(rig.voices(), 1);
}

#[test]
fn recording_on_the_first_note_is_not_set_off_by_tuning() {
    let mut rig = Rig::new(multi());
    rig.cmd(EngineCmd::RecordOnFirstNote);
    rig.cmd(EngineCmd::SetTuner { on: true });
    pluck_low_e(&mut rig);
    rig.run_secs(0.2);
    assert_eq!(rig.status().state, TransportState::Waiting);
    rig.engine.midi(&[0x85, 40, 0]);
    rig.cmd(EngineCmd::SetTuner { on: false });
    pluck_low_e(&mut rig);
    assert_eq!(rig.status().state, TransportState::Recording);
}

/// A pedal has to be able to close the tuner, so controllers still get through.
#[test]
fn controllers_and_pedals_still_arrive() {
    let mut rig = Rig::new(multi());
    rig.cmd(EngineCmd::SetTuner { on: true });
    rig.events();
    for number in [64, 80] {
        rig.engine.midi(&[0xB0, number, 127]);
        let trigger = Trigger::Cc { channel: 1, number };
        let expected = EngineEvent::Control {
            trigger,
            value: 1.0,
        };
        assert_eq!(rig.events(), [expected]);
    }
    rig.cmd(EngineCmd::SetTuner { on: false });
    rig.touch(1, 60);
    rig.run_secs(0.2);
    rig.lift(1);
    rig.run_secs(2.0);
    assert_eq!(rig.voices(), 0, "the pedal pressed meanwhile holds nothing");
}

#[test]
fn the_status_tells_how_the_guitar_is_read() {
    let mut rig = Rig::new(project(vec![track(1, vec![])]));
    // The guitar's switch arrives in position III.
    for (number, value) in [(101, 0), (100, 6), (6, 6)] {
        rig.engine.midi(&[0xB0, number, value]);
    }
    let s = rig.status();
    assert_eq!((s.mode, s.mode_known), (GuitarMode::Mpe, true));
    assert_eq!((s.bend_range, s.high_first), (48.0, true));
    rig.cmd(EngineCmd::SetInput {
        config: InputConfig {
            string_order: StringOrder::LowFirst,
            bend_range: Some(12.0),
            ..InputConfig::default()
        },
    });
    let s = rig.status();
    assert_eq!((s.bend_range, s.high_first), (12.0, false));
}
