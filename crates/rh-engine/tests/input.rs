//! A guitar plugged into an audio input, played through the armed track.

mod common;
use common::*;
use rh_engine::Engine;
use rh_model::*;

const BLOCK: usize = 480;

fn plugged_in() -> Patch {
    let mut patch = organ();
    patch.layers[0].voice = VoiceParams::Live(LiveParams {
        gain_db: 0.0,
        gate: 0.0,
    });
    patch
}

/// A string at half volume.
fn string(from: usize) -> Vec<f32> {
    let turn = |i: usize| (from + i) as f32 * 220.0 / RATE;
    (0..BLOCK)
        .map(|i| 0.3 * (turn(i) * std::f32::consts::TAU).sin())
        .collect()
}

/// Play for so many blocks and say how loud it got in the second half.
fn play(engine: &mut Engine, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    let mut loudest = 0.0f32;
    for block in 0..blocks {
        let input = string(block * BLOCK);
        engine.process_with_input([&input, &input], &mut l, &mut r);
        while engine.take_garbage().is_some() {}
        if block >= blocks / 2 {
            loudest = l.iter().chain(&r).fold(loudest, |p, v| p.max(v.abs()));
        }
    }
    loudest
}

fn studio() -> Rig {
    let live = |id| EngineTrack {
        patch: plugged_in(),
        ..track(id, vec![])
    };
    Rig::new(project(vec![live(1), live(2), track(3, vec![])]))
}

#[test]
fn the_armed_track_hears_the_input() {
    let mut rig = studio();
    assert!(play(&mut rig.engine, 40) > 0.05);
    let peaks = rig.status().tracks.map(|t| t.peak);
    assert!(peaks[0] > 0.05 && peaks[1] == 0.0, "{peaks:?}");
    // Another track takes over; one that is played with notes hears nothing.
    rig.cmd(EngineCmd::SetArmed { id: Some(2) });
    assert!(play(&mut rig.engine, 40) > 0.05);
    rig.cmd(EngineCmd::SetArmed { id: Some(3) });
    play(&mut rig.engine, 60);
    assert!(play(&mut rig.engine, 40) < 1e-3);
    rig.cmd(EngineCmd::SetArmed { id: Some(1) });
    rig.cmd(EngineCmd::SetTuner { on: true });
    play(&mut rig.engine, 60);
    assert!(
        play(&mut rig.engine, 40) < 1e-3,
        "nobody wants to hear tuning"
    );
    rig.cmd(EngineCmd::SetTuner { on: false });
    assert!(play(&mut rig.engine, 40) > 0.05);
}

#[test]
fn it_works_again_after_a_pause_and_after_panic() {
    let mut rig = studio();
    play(&mut rig.engine, 10);
    rig.run_secs(8.0);
    assert_eq!(rig.voices(), 0);
    assert!(play(&mut rig.engine, 40) > 0.05, "after sleeping");
    rig.cmd(EngineCmd::Panic);
    assert!(play(&mut rig.engine, 100) > 0.05, "after panic");
}

#[test]
fn damaged_and_short_input_does_no_harm() {
    let mut rig = studio();
    let (mut l, mut r) = ([9.0; BLOCK], [9.0; BLOCK]);
    let bad = [f32::NAN; BLOCK];
    let huge = [f32::INFINITY; BLOCK];
    let inputs: [[&[f32]; 2]; 4] = [
        [&bad, &bad],
        [&huge, &[]],
        [&[0.1; 7], &[0.1; 9]],
        [&[], &[]],
    ];
    for input in inputs {
        rig.engine.process_with_input(input, &mut l, &mut r);
        assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() <= 1.0));
    }
    assert!(play(&mut rig.engine, 40) > 0.05);
}

#[test]
fn midi_at_preserves_bend_reset_window_across_blocks() {
    let mut rig = Rig::new(project(vec![track(1, vec![])]));
    let config = InputConfig {
        mode: ModeSetting::Multi,
        bend_range: Some(12.0),
        first_channel: 1,
        ..InputConfig::default()
    };
    rig.cmd(EngineCmd::SetInput { config });
    // Advance past t = 0 so ago_secs stays strictly within the engine's elapsed time.
    rig.run(BLOCK);
    // NoteOn ch1 E4 vel100, then bend up +2 semitones.
    rig.engine.midi_at(&[0x90, 64, 100], 0.005);
    rig.engine.midi_at(&[0xE0, 0x00, 0x4A], 0.002);
    rig.events();
    // Bend reset to 0 arrives 0.5 ms before block boundary, NoteOff 0.5 ms after (1 ms apart).
    rig.engine.midi_at(&[0xE0, 0x00, 0x40], 0.0005);
    rig.run(BLOCK);
    rig.engine.midi_at(&[0x80, 64, 0], 0.0095);
    let events = rig.events();
    let bends: Vec<f32> = events
        .into_iter()
        .filter_map(|e| match e {
            EngineEvent::Performed {
                ev: PerfEvent::Bend { semis, .. },
                ..
            } => Some(semis),
            _ => None,
        })
        .collect();
    assert!(
        bends.last().is_some_and(|&s| s > 1.5),
        "expected bend restoration before NoteOff, got {bends:?}"
    );
}

#[test]
fn preview_groove_decays_instead_of_cutting_off() {
    let mut rig = Rig::new(project(vec![track(1, vec![])]));
    let preview = EngineTrack {
        id: 99,
        patch: organ(),
        mix: Mix::default(),
        events: vec![SeqEvent {
            tick: 0,
            ev: PerfEvent::On {
                note: 1,
                key: 60,
                vel: 100,
                string: 0,
            },
        }],
    };
    rig.cmd(EngineCmd::PreviewGroove {
        track: preview,
        bpm: 120.0,
        ticks: 480,
    });
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    rig.engine.process(&mut l, &mut r);
    assert!(l.iter().any(|v| v.abs() > 0.01), "preview should sound");
    rig.cmd(EngineCmd::Play);
    assert!(
        rig.engine.take_garbage().is_none(),
        "ringing preview must not be reclaimed before it rests"
    );
    rig.engine.process(&mut l, &mut r);
    assert!(
        l.iter().any(|v| v.abs() > 1e-4),
        "preview should keep rendering while releasing instead of cutting off"
    );
    // Let the organ release and mixer quiet timer expire.
    for _ in 0..500 {
        rig.engine.process(&mut l, &mut r);
    }
    assert!(
        rig.engine.take_garbage().is_some(),
        "stopped preview must be reclaimed once resting"
    );
}
