//! Recorded instruments arrive while the song plays. A modelled voice stands in for them until then,
//! and nobody may hear the moment they take over.

mod common;
use common::*;
use rh_dsp::samples::{install, uninstall, SampleSet, Zone};
use rh_model::*;

/// One recording for the whole keyboard: a pure tone of 184 frames a cycle, looped on a zero.
fn tone(id: &str) -> SampleSet {
    const CYCLE: usize = 184;
    let frame = |i: usize| {
        let phase = (i % CYCLE) as f32 / CYCLE as f32 * std::f32::consts::TAU;
        (phase.sin() * 12_000.0) as i16
    };
    let hz = RATE / CYCLE as f32;
    SampleSet {
        info: InstrumentInfo {
            id: id.into(),
            name: "Test tone".into(),
            category: Category::Keys,
            blurb: String::new(),
            low_key: 0,
            high_key: 127,
            size_mb: 0.0,
            credit: String::new(),
        },
        habits: Default::default(),
        zones: vec![Zone {
            root: 69.0 + 12.0 * (hz / 440.0).log2(),
            sample_rate: RATE,
            frames: (0..CYCLE * 200).map(frame).collect(),
            looped: Some([(CYCLE * 20) as u32, (CYCLE * 180) as u32]),
            ..Zone::default()
        }],
    }
}

fn recorded(id: &str) -> Patch {
    let mut patch = organ();
    patch.layers[0].voice = VoiceParams::Sampled(SampledParams {
        instrument: id.into(),
        ..SampledParams::default()
    });
    patch
}

fn rig(id: &str, events: Vec<SeqEvent>) -> Rig {
    let track = EngineTrack {
        patch: recorded(id),
        ..track(1, events)
    };
    Rig::new(project(vec![track]))
}

fn same_sound_again(rig: &mut Rig, id: &str) {
    rig.cmd(EngineCmd::SetPatch {
        id: 1,
        patch: recorded(id),
    });
}

/// Largest difference between two stretches of sound.
fn difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let pairs = a.iter().zip(b);
    pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

#[test]
fn recordings_take_over_under_sounding_notes_unnoticed() {
    let id = "engine-test-takeover";
    // A long note and a short one of the song, and one held on the guitar.
    let song = vec![on(0, 1, 48), off(7680, 1), on(0, 2, 55), off(1440, 2)];
    let play = |swap: bool| {
        let mut rig = rig(id, song.clone());
        rig.cmd(EngineCmd::Play);
        rig.run_secs(0.2);
        rig.touch(1, 64);
        rig.run_secs(0.3);
        if swap {
            install(tone(id));
            same_sound_again(&mut rig, id);
        }
        rig.run_secs(1.5);
        rig
    };
    uninstall(id);
    let untouched = play(false);
    let mut swapped = play(true);
    let level = rh_lab::peak(&untouched.heard[24_000..]);
    assert!(level > 0.01, "a stand-in is never silent");
    let off = difference(&untouched.heard, &swapped.heard);
    assert!(
        off < 0.01 * level,
        "{off} against {level}: no click, no gap"
    );

    // The next note is the recording.
    swapped.lift(1);
    swapped.cmd(EngineCmd::Stop);
    swapped.run_secs(3.0);
    assert_eq!(swapped.voices(), 0, "the stand-in has rung out");
    let from = swapped.heard.len();
    swapped.touch(2, 60);
    swapped.run_secs(1.0);
    let new = &swapped.heard[from + 12_000..];
    assert!(rh_lab::rms(new) > 0.01);
    let steady = |x: &[f32]| rh_lab::rms(&x[..12_000]) / rh_lab::rms(&x[x.len() - 12_000..]);
    assert!(
        (0.8..1.25).contains(&steady(new)),
        "it loops: {}",
        steady(new)
    );
    uninstall(id);
}

#[test]
fn the_same_sound_again_changes_nothing_once_the_recordings_are_there() {
    let id = "engine-test-again";
    install(tone(id));
    let mut rig = rig(id, vec![]);
    rig.touch(1, 60);
    rig.run_secs(0.3);
    let msg = rh_engine::prepare(
        EngineCmd::SetPatch {
            id: 1,
            patch: recorded(id),
        },
        RATE,
    );
    // The new sound comes straight back unused, because the old one is as good.
    assert!(!rig.engine.apply(msg).is_empty());
    rig.run_secs(0.3);
    assert_eq!(rig.voices(), 1);
    // A newer version of the pack is another matter, and so is a pack that went away.
    install(tone(id));
    same_sound_again(&mut rig, id);
    uninstall(id);
    same_sound_again(&mut rig, id);
    rig.run_secs(0.3);
    assert_eq!(rig.voices(), 1, "the held note goes on in the first");
    rig.lift(1);
    rig.run_secs(3.0);
    assert_eq!(rig.voices(), 0);
}

#[test]
fn a_loop_or_a_stop_lets_go_of_notes_left_in_the_stand_in() {
    for stop in [true, false] {
        let id = "engine-test-loop";
        uninstall(id);
        let mut rig = rig(id, vec![on(0, 1, 48), off(1900, 1)]);
        let cycle = Cycle {
            on: true,
            start: 0,
            end: 1920,
        };
        rig.cmd(EngineCmd::SetCycle { cycle });
        rig.cmd(EngineCmd::Play);
        rig.run_secs(0.3);
        install(tone(id));
        same_sound_again(&mut rig, id);
        if stop {
            rig.cmd(EngineCmd::Stop);
            rig.run_secs(3.0);
            assert_eq!(rig.voices(), 0);
        } else {
            rig.run_secs(3.2);
            assert_eq!(rig.voices(), 1, "one voice a lap, all from the recording");
        }
        uninstall(id);
    }
}
