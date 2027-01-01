//! Footswitches, knobs and the fret remote.

mod common;

use common::*;
use rh_model::*;

const PEDAL: Trigger = Trigger::Cc {
    channel: 1,
    number: 64,
};
const KNOB: Trigger = Trigger::Cc {
    channel: 1,
    number: 21,
};

fn learned(command: RemoteCommand, trigger: Trigger) -> Player {
    let mut p = Player::new(Template::SlowSoul);
    learn(&mut p, command, trigger);
    p
}

fn learn(p: &mut Player, command: RemoteCommand, trigger: Trigger) {
    p.act(Action::Learn {
        command: Some(command),
    });
    assert_eq!(p.s.view().learning, Some(command));
    let control = EngineEvent::Control {
        trigger,
        value: 1.0,
    };
    // Nothing happens yet, but a sustain pedal that has learned a command stops holding notes.
    let cmds = p.event(control);
    assert!(
        cmds.iter()
            .all(|c| matches!(c, EngineCmd::SetInput { config } if !config.sustain_pedal)),
        "{cmds:?}"
    );
    assert_eq!(p.s.view().learning, None);
}

/// What the engine is told about the sustain pedal, if anything.
fn sustain(cmds: &[EngineCmd]) -> Option<bool> {
    match cmds {
        [] => None,
        [EngineCmd::SetInput { config }] => Some(config.sustain_pedal),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_pedal_that_has_learned_a_command_no_longer_sustains() {
    let mut p = Player::new(Template::JustPlay);
    let learn_from = |p: &mut Player, trigger| {
        p.act(Action::Learn {
            command: Some(RemoteCommand::Record),
        });
        sustain(&turn(p, trigger, 1.0))
    };
    let engine_sustains = |p: &Player| loaded(&p.s).input.sustain_pedal;
    assert!(engine_sustains(&p));
    assert_eq!(learn_from(&mut p, KNOB), None, "another controller");
    assert_eq!(learn_from(&mut p, PEDAL), Some(false));
    assert!(p.s.view().input.sustain_pedal, "the player's own setting");
    assert!(!engine_sustains(&p), "a new engine is told too");
    // A second pedal, on another channel, changes nothing more.
    let second = Trigger::Cc {
        channel: 2,
        number: 64,
    };
    assert_eq!(learn_from(&mut p, second), None);

    // Other settings get through without waking the pedal.
    let config = InputConfig {
        transpose: 12,
        ..p.s.view().input
    };
    assert_eq!(sustain(&p.act(Action::SetInput { config })), Some(false));
    assert!(p.s.view().input.sustain_pedal);

    // It sustains again when the last mapping is gone.
    assert_eq!(p.act(Action::RemoveMapping { trigger: PEDAL }), []);
    let cmds = p.act(Action::RemoveMapping { trigger: second });
    assert_eq!(sustain(&cmds), Some(true));
}

#[test]
fn a_control_that_is_taught_something_else_says_what_it_no_longer_does() {
    let mut p = learned(RemoteCommand::Capture, KNOB);
    assert_eq!(p.notice(), "Learned: control 21 on channel 1 runs Capture.");
    learn(&mut p, RemoteCommand::Record, KNOB);
    assert_eq!(
        p.notice(),
        "Learned: control 21 on channel 1 runs Record. It no longer runs Capture."
    );
    learn(&mut p, RemoteCommand::Record, KNOB);
    assert_eq!(
        p.notice(),
        "Learned: control 21 on channel 1 runs Record.",
        "the same again"
    );
}

#[test]
fn a_sustain_pedal_goes_by_its_name_and_says_that_it_no_longer_holds_notes() {
    let mut p = learned(RemoteCommand::Capture, PEDAL);
    assert_eq!(
        p.notice(),
        "Learned: sustain pedal on channel 1 runs Capture. It no longer holds notes."
    );
    learn(&mut p, RemoteCommand::Record, PEDAL);
    assert_eq!(
        p.notice(),
        "Learned: sustain pedal on channel 1 runs Record. It no longer runs Capture."
    );
    // Whoever had switched its usual work off has lost nothing.
    let mut p = Player::new(Template::JustPlay);
    let off = InputConfig {
        sustain_pedal: false,
        ..InputConfig::default()
    };
    p.act(Action::SetInput { config: off });
    learn(&mut p, RemoteCommand::Record, PEDAL);
    assert_eq!(
        p.notice(),
        "Learned: sustain pedal on channel 1 runs Record."
    );
}

#[test]
fn footswitches_press_the_pedals_of_the_armed_track() {
    use RemoteCommand::*;
    let mut p = learned(Stomp2, KNOB);
    assert!(
        p.notice().ends_with("runs Dirt on or off."),
        "{}",
        p.notice()
    );
    let track = p.armed();
    let bypass = |p: &Player| {
        let tracks = &p.project().tracks;
        tracks.iter().find(|t| t.id == track).unwrap().patch.bypass
    };
    turn(&mut p, KNOB, 0.0);
    let cmds = turn(&mut p, KNOB, 1.0);
    assert!(
        matches!(&cmds[..], [EngineCmd::SetPatch { id, patch }] if *id == track && patch.bypass.dirt)
    );
    assert_eq!(p.s.view().undo_label, "Turn off dirt");
    for command in [Stomp1, Stomp3, Stomp4, Stomp5, Stomp6] {
        p.act(Action::RunRemote { command });
    }
    let all = Bypass {
        leveler: true,
        dirt: true,
        amp: true,
        motion: true,
        echo: true,
        space: true,
    };
    assert_eq!(bypass(&p), all);
    turn(&mut p, KNOB, 0.0);
    turn(&mut p, KNOB, 1.0);
    assert_eq!(bypass(&p), Bypass { dirt: false, ..all });
    assert_eq!(p.s.view().undo_label, "Turn on dirt");
    // Every press on its own.
    p.act(Action::Undo);
    p.act(Action::Undo);
    let space = false;
    assert_eq!(bypass(&p), Bypass { space, ..all });
    let mut p = Player::new(Template::Empty);
    assert_eq!(p.act(Action::RunRemote { command: Stomp1 }), []);
    assert!(p.notice().contains("Add a track"));
}

#[test]
fn a_player_who_wants_no_sustain_keeps_it_that_way() {
    let mut p = Player::new(Template::JustPlay);
    let off = InputConfig {
        sustain_pedal: false,
        ..InputConfig::default()
    };
    assert_eq!(
        sustain(&p.act(Action::SetInput { config: off })),
        Some(false)
    );
    p.act(Action::Learn {
        command: Some(RemoteCommand::Record),
    });
    assert_eq!(turn(&mut p, PEDAL, 1.0), []);
    assert_eq!(p.act(Action::RemoveMapping { trigger: PEDAL }), []);
    assert!(!p.s.view().input.sustain_pedal);
    // Switched on while the pedal is taken: remembered, and heard of once it is free.
    p.act(Action::Learn {
        command: Some(RemoteCommand::Record),
    });
    turn(&mut p, PEDAL, 1.0);
    let on = InputConfig::default();
    assert_eq!(p.act(Action::SetInput { config: on }), []);
    assert!(p.s.view().input.sustain_pedal);
    let cmds = p.act(Action::RemoveMapping { trigger: PEDAL });
    assert_eq!(sustain(&cmds), Some(true));
}

#[test]
fn settings_bring_a_learned_pedal_back() {
    let mut p = learned(RemoteCommand::PlayStop, PEDAL);
    let saved = p.s.settings_json();
    p = Player::new(Template::JustPlay);
    let cmds = p.s.load_settings(&saved);
    assert_eq!(sustain(&cmds), Some(false));
    assert!(p.s.view().input.sustain_pedal);
    assert_eq!(p.s.settings_json(), saved);
    assert_eq!(p.s.load_settings(&saved), [], "nothing new");
}

fn turn(p: &mut Player, trigger: Trigger, value: f32) -> Vec<EngineCmd> {
    p.event(EngineEvent::Control { trigger, value })
}

#[test]
fn a_learned_button_acts_when_pressed_only() {
    let mut p = learned(RemoteCommand::PlayStop, PEDAL);
    assert!(p.notice().contains("Play and stop"));
    assert_eq!(turn(&mut p, PEDAL, 0.4), []);
    assert_eq!(turn(&mut p, PEDAL, 1.0), [EngineCmd::Play]);
    assert_eq!(turn(&mut p, PEDAL, 0.9), []);
    assert_eq!(turn(&mut p, PEDAL, 0.0), []);
    assert_eq!(turn(&mut p, PEDAL, 1.0)[0], EngineCmd::Stop);
    assert_eq!(turn(&mut p, KNOB, 1.0), [], "nobody taught us this one");
}

#[test]
fn program_changes_have_no_release() {
    let trigger = Trigger::Program {
        channel: 1,
        number: 3,
    };
    let mut p = learned(RemoteCommand::ToggleClick, trigger);
    let on = p.project().metronome.on;
    turn(&mut p, trigger, 1.0);
    assert_eq!(p.project().metronome.on, !on);
    turn(&mut p, trigger, 1.0);
    assert_eq!(
        p.project().metronome.on,
        on,
        "the same value again counts too"
    );
}

#[test]
fn one_trigger_runs_one_command() {
    let mut p = learned(RemoteCommand::PlayStop, PEDAL);
    learn(&mut p, RemoteCommand::Record, PEDAL);
    let mapping = Mapping {
        trigger: PEDAL,
        command: RemoteCommand::Record,
    };
    assert_eq!(p.s.view().mappings, [mapping]);
    p.act(Action::RemoveMapping { trigger: PEDAL });
    assert!(p.s.view().mappings.is_empty());
    assert_eq!(turn(&mut p, PEDAL, 1.0), []);
}

#[test]
fn learning_can_be_cancelled() {
    let mut p = Player::new(Template::JustPlay);
    p.act(Action::Learn {
        command: Some(RemoteCommand::Undo),
    });
    p.act(Action::Learn { command: None });
    turn(&mut p, PEDAL, 1.0);
    assert!(p.s.view().mappings.is_empty());
}

#[test]
fn knobs_move_macros_and_volume_in_one_undo_step() {
    let mut p = learned(RemoteCommand::Macro4, KNOB);
    let id = p.armed();
    let before = p.project().clone();
    for i in 0..=10 {
        let value = i as f32 / 10.0;
        let cmds = turn(&mut p, KNOB, value);
        assert_eq!(
            cmds,
            [EngineCmd::SetMacro {
                id,
                index: 3,
                value
            }]
        );
    }
    p.act(Action::Undo);
    assert_eq!(p.project(), &before);
    learn(&mut p, RemoteCommand::TrackVolume, KNOB);
    turn(&mut p, KNOB, 0.25);
    assert_eq!(p.project().tracks[0].mix.volume, 0.25);
}

#[test]
fn every_command_does_its_thing() {
    let mut p = Player::new(Template::SlowSoul);
    let run = |p: &mut Player, command| p.event(EngineEvent::Remote { command });
    let ids: Vec<_> = p.project().tracks.iter().map(|t| t.id).collect();
    run(&mut p, RemoteCommand::NextTrack);
    assert_eq!(p.s.view().armed, Some(ids[1]));
    run(&mut p, RemoteCommand::PrevTrack);
    assert_eq!(p.s.view().armed, Some(ids[0]));
    let sound = p.project().tracks[0].patch.id.clone();
    run(&mut p, RemoteCommand::NextSound);
    assert_ne!(p.project().tracks[0].patch.id, sound);
    run(&mut p, RemoteCommand::PrevSound);
    assert_eq!(p.project().tracks[0].patch.id, sound);
    run(&mut p, RemoteCommand::ToggleCycle);
    assert!(!p.project().cycle.on);
    run(&mut p, RemoteCommand::Undo);
    assert!(p.project().cycle.on);
    p.act(Action::Seek { tick: 5000 });
    assert_eq!(
        run(&mut p, RemoteCommand::Rewind),
        [EngineCmd::Seek { tick: 0 }]
    );
    assert_eq!(run(&mut p, RemoteCommand::Record), [EngineCmd::Record]);
    // From the screen the same commands run without a guitar, and knobs explain themselves.
    p.act(Action::RunRemote {
        command: RemoteCommand::Record,
    });
    assert_eq!(
        p.act(Action::RunRemote {
            command: RemoteCommand::PlayStop
        }),
        [EngineCmd::Play]
    );
    assert_eq!(
        p.act(Action::RunRemote {
            command: RemoteCommand::Macro1
        }),
        []
    );
    assert!(p.notice().contains("Tone"));
}

#[test]
fn the_plucks_that_stop_a_take_are_not_in_it() {
    let mut p = Player::new(Template::JustPlay);
    p.start_recording(0);
    p.note(0, 400, 60);
    let pluck = |p: &mut Player, tick, note| {
        p.perform(
            tick,
            true,
            PerfEvent::On {
                note,
                key: 60,
                vel: 90,
                string: 6,
            },
        );
        p.time += 0.1;
        p.perform(tick + 100, true, PerfEvent::Off { note });
    };
    pluck(&mut p, 2000, 7001);
    p.time += 0.1;
    pluck(&mut p, 2300, 7002);
    let cmds = p.event(EngineEvent::Remote {
        command: RemoteCommand::Record,
    });
    assert_eq!(cmds[0], EngineCmd::Stop);
    p.event(EngineEvent::RecordStopped { tick: 2500 });
    assert_eq!(p.notes(), [(0, 400, 60)]);
    assert!(!p.s.view().can_capture);
}

#[test]
fn next_sound_goes_round_the_parts_of_the_pinned_song() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    let sound = |p: &Player| p.s.view().project.tracks[0].patch.id.clone();
    let press = |p: &mut Player, command| p.act(Action::RunRemote { command });
    let row = [
        "arena-crunch",
        "no-such-sound",
        "highway-organ",
        "round-bass",
    ];
    p.act(Action::SetSoundRow {
        presets: row.map(String::from).to_vec(),
    });

    // From any other sound to the first part, then round and round.
    let mut seen = vec![];
    for _ in 0..4 {
        press(&mut p, RemoteCommand::NextSound);
        seen.push(sound(&p));
    }
    let round = [
        "arena-crunch",
        "highway-organ",
        "round-bass",
        "arena-crunch",
    ];
    assert_eq!(seen, round);
    press(&mut p, RemoteCommand::PrevSound);
    assert_eq!(sound(&p), "round-bass");

    // Another sound in between: back to the part that was on.
    p.act(Action::SetPreset {
        track,
        preset: "velvet-room".into(),
    });
    press(&mut p, RemoteCommand::NextSound);
    assert_eq!(sound(&p), "round-bass");

    // A drummer stays a drummer.
    p.act(Action::SetPreset {
        track,
        preset: "vinyl-kit".into(),
    });
    press(&mut p, RemoteCommand::NextSound);
    let kit = p.s.view().project.tracks[0].patch.category;
    assert_eq!(kit, Category::Drums);

    // Let go of the song: every sound again, one after the other.
    p.act(Action::SetSoundRow { presets: vec![] });
    p.act(Action::SetPreset {
        track,
        preset: "round-bass".into(),
    });
    press(&mut p, RemoteCommand::NextSound);
    assert!(!row.contains(&sound(&p).as_str()));
}

#[test]
fn two_knobs_turned_at_once_are_one_step_to_undo() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    p.act(Action::RenameTrack {
        track,
        name: "Mine".into(),
    });
    let before = p.s.view().project.tracks[0].patch.clone();
    for i in 0..200 {
        let turned = i as f32 / 200.0;
        p.act(Action::SetMacro {
            track,
            index: 1,
            value: turned,
        });
        let mut patch = p.s.view().project.tracks[0].patch.clone();
        patch.shape.low = turned;
        p.act(Action::SetSound { track, patch });
    }
    p.act(Action::EndGesture);
    p.act(Action::Undo);
    assert_eq!(p.s.view().project.tracks[0].patch, before);
    p.act(Action::Undo);
    assert_ne!(p.s.view().project.tracks[0].name, "Mine");
}
