//! The tuner's switch, notes that are not music, and recorded instruments.

mod common;

use common::*;
use rh_model::*;
use rh_session::PREVIEW_TOUCH;

const OPEN: EngineCmd = EngineCmd::SetTuner { on: true };
const CLOSE: EngineCmd = EngineCmd::SetTuner { on: false };

fn tuning(template: Template) -> Player {
    let mut p = Player::new(template);
    assert_eq!(p.act(Action::SetTuner { open: true }), [OPEN]);
    assert!(p.s.view().tuner);
    p
}

#[test]
fn opens_and_closes_once() {
    let mut p = tuning(Template::JustPlay);
    assert_eq!(p.act(Action::SetTuner { open: true }), []);
    // An engine that starts while it is open must be told.
    assert_eq!(p.s.full_sync()[1..], [OPEN]);
    assert_eq!(p.act(Action::SetTuner { open: false }), [CLOSE]);
    assert_eq!(p.act(Action::SetTuner { open: false }), []);
    assert_eq!(p.s.full_sync().len(), 1);
    assert!(!p.s.view().can_undo);
}

#[test]
fn a_pedal_and_the_fret_remote_reach_it() {
    let mut p = Player::new(Template::JustPlay);
    let tuner = RemoteCommand::Tuner;
    assert_eq!(p.event(EngineEvent::Remote { command: tuner }), [OPEN]);
    assert_eq!(p.act(Action::RunRemote { command: tuner }), [CLOSE]);
    p.act(Action::Learn {
        command: Some(tuner),
    });
    let trigger = Trigger::Cc {
        channel: 1,
        number: 64,
    };
    p.event(EngineEvent::Control {
        trigger,
        value: 0.0,
    });
    assert!(
        p.notice().contains("runs Tuner on or off"),
        "{}",
        p.notice()
    );
    let press = |p: &mut Player, value| p.event(EngineEvent::Control { trigger, value });
    assert_eq!(press(&mut p, 1.0), [OPEN]);
    assert_eq!(press(&mut p, 0.0), []);
    assert_eq!(press(&mut p, 1.0), [CLOSE]);
}

#[test]
fn another_song_closes_it() {
    let mut p = tuning(Template::JustPlay);
    let song = p.s.to_json();
    let new = Action::NewProject {
        template: Template::SlowSoul,
    };
    assert_eq!(p.act(new).last(), Some(&CLOSE));
    assert!(!p.s.view().tuner);
    p.act(Action::SetTuner { open: true });
    assert_eq!(p.act(Action::LoadProject { json: "{".into() }), []);
    assert!(p.s.view().tuner, "nothing was opened");
    assert_eq!(
        p.act(Action::LoadProject { json: song }).last(),
        Some(&CLOSE)
    );
    assert!(!p.s.view().tuner);
}

#[test]
fn recording_closes_it_and_keeps_it_closed() {
    let mut p = tuning(Template::JustPlay);
    assert_eq!(p.act(Action::ToggleRecord), [CLOSE, EngineCmd::Record]);
    assert!(!p.s.view().tuner);
    assert_eq!(p.act(Action::SetTuner { open: true }), []);
    assert!(p.notice().contains("Finish recording"));
    p.act(Action::ToggleRecord);

    p.act(Action::SetTuner { open: true });
    let cmds = p.act(Action::RecordOnFirstNote);
    assert_eq!(cmds, [CLOSE, EngineCmd::RecordOnFirstNote]);
    p.act(Action::RecordOnFirstNote);

    // However recording came about.
    p.act(Action::SetTuner { open: true });
    assert_eq!(p.event(EngineEvent::RecordStarted { tick: 0 }), [CLOSE]);

    // With nothing to record onto, nothing starts.
    let mut empty = tuning(Template::Empty);
    assert_eq!(empty.act(Action::ToggleRecord), []);
    assert!(empty.s.view().tuner);
}

#[test]
fn tuning_is_not_playing() {
    let mut p = Player::new(Template::JustPlay);
    let held = p.on(0, false, 60, 90);
    p.time += 0.5;
    p.act(Action::SetTuner { open: true });
    p.off(0, false, held);
    p.free_note(1.0, 40, 80);
    let last = p.on(0, false, 45, 80);
    p.act(Action::SetTuner { open: false });
    p.time += 0.5;
    p.off(0, false, last);
    p.act(Action::Capture);
    let keys: Vec<_> = p.notes().iter().map(|n| n.2).collect();
    assert_eq!(keys, [60]);

    let mut p = tuning(Template::JustPlay);
    p.free_note(1.0, 40, 80);
    assert!(!p.s.view().can_capture);
}

#[test]
fn notes_heard_in_the_editor_are_not_captured() {
    let mut p = Player::new(Template::JustPlay);
    let tap = |p: &mut Player, note: NoteId, recording| {
        let on = PerfEvent::On {
            note,
            key: 64,
            vel: 90,
            string: 0,
        };
        p.perform(100, recording, on);
        p.perform(100, recording, PerfEvent::Bend { note, semis: 1.0 });
        p.time += 0.2;
        p.perform(200, recording, PerfEvent::Off { note });
    };
    let first_preview = 0x8000_0000 + PREVIEW_TOUCH;
    tap(&mut p, first_preview, false);
    tap(&mut p, 0xBFFF_FFFF, false);
    assert!(!p.s.view().can_capture);
    p.start_recording(0);
    tap(&mut p, first_preview + 1, true);
    assert_eq!(p.s.view().recording.as_ref().unwrap().notes, []);
    p.stop_recording(BAR);
    assert_eq!(p.regions(), []);
    // The first and the last a finger can play before those.
    tap(&mut p, 0x8000_0000, false);
    tap(&mut p, first_preview - 1, false);
    p.act(Action::Capture);
    assert_eq!(p.notes().len(), 2);
}

// ---------------------------------------------------------------- recorded instruments

fn sampled(instrument: &str, second: Option<&str>) -> Patch {
    let layer = |id: &str| Layer {
        voice: VoiceParams::Sampled(SampledParams {
            instrument: id.into(),
            ..SampledParams::default()
        }),
        level: 0.8,
        transpose: 0,
        pan: 0.0,
    };
    let mut patch = rh_session::catalog().patches[0].clone();
    patch.id = String::new();
    patch.layers = [Some(instrument), second]
        .into_iter()
        .flatten()
        .map(layer)
        .collect();
    patch
}

#[test]
fn recordings_are_asked_for_in_order_of_urgency() {
    let mut p = Player::new(Template::SlowSoul);
    assert_eq!(p.s.instruments_needed(), rh_needed(&p));
    let ids: Vec<_> = p.project().tracks.iter().map(|t| t.id).collect();
    let sounds = [
        sampled("grand", None),
        sampled("strings", Some("grand")),
        sampled("choir", Some("")),
        sampled("bass", Some("room")),
    ];
    for (track, patch) in ids.iter().zip(sounds) {
        p.act(Action::SetSound {
            track: *track,
            patch,
        });
    }
    let mix = Mix {
        mute: true,
        ..Mix::default()
    };
    p.act(Action::SetMix { track: ids[1], mix });
    p.act(Action::ArmTrack { track: ids[3] });
    assert_eq!(
        p.s.instruments_needed(),
        ["bass", "room", "grand", "choir", "strings"]
    );
    let rebuilt = |p: &Player, id: &str| -> Vec<TrackId> {
        let cmds = p.s.refresh_instrument(id).into_iter();
        cmds.map(|cmd| match cmd {
            EngineCmd::SetPatch { id, patch } => {
                let track = p.project().tracks.iter().find(|t| t.id == id).unwrap();
                assert_eq!(patch, track.patch);
                id
            }
            other => panic!("{other:?}"),
        })
        .collect()
    };
    assert_eq!(rebuilt(&p, "grand"), ids[..2]);
    assert_eq!(rebuilt(&p, "room"), [ids[3]]);
    assert!(rebuilt(&p, "harp").is_empty());
}

/// What the template's own sounds need, whichever they are.
fn rh_needed(p: &Player) -> Vec<String> {
    let mut ids: Vec<String> = vec![];
    for layer in p.project().tracks.iter().flat_map(|t| &t.patch.layers) {
        if let VoiceParams::Sampled(s) = &layer.voice {
            if !ids.contains(&s.instrument) {
                ids.push(s.instrument.clone());
            }
        }
    }
    ids
}
