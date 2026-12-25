//! Notes and loops land on exactly the right sample.

mod common;
use common::*;
use rh_model::*;

/// The first frame at or after `tick`, computed independently of the engine.
fn frame_of(tick: Tick, bpm: f32) -> usize {
    (tick as f64 * 60.0 * RATE as f64 / (bpm as f64 * 960.0) - 1e-6).ceil() as usize
}

#[test]
fn notes_begin_on_the_exact_sample_at_odd_tempos() {
    for (bpm, tick) in [
        (61.7f32, 1),
        (86.0, 961),
        (97.31, 1234),
        (133.33, 5),
        (173.9, 2879),
        (59.94, 480),
    ] {
        for block in [1usize, 77, 128, 480, 5000] {
            let mut p = project(vec![track(1, vec![on(tick, 1, 60), off(tick + 960, 1)])]);
            p.tempo = bpm;
            let mut rig = Rig::new(p);
            rig.cmd(EngineCmd::Play);
            let expected = frame_of(tick, bpm);
            rig.run_in(expected, block);
            assert_eq!(rig.voices(), 0, "early at {bpm} bpm, tick {tick}");
            rig.run_in(1, 1);
            assert_eq!(rig.voices(), 1, "late at {bpm} bpm, tick {tick}");
        }
    }
}

#[test]
fn the_sound_itself_moves_by_whole_samples() {
    let onset = |tick: Tick, bpm: f32| {
        let mut p = project(vec![track(1, vec![on(tick, 1, 60), off(tick + 960, 1)])]);
        p.tempo = bpm;
        let mut rig = Rig::new(p);
        rig.cmd(EngineCmd::Play);
        rig.run_secs(3.0);
        rig.heard
            .iter()
            .position(|v| *v != 0.0)
            .expect("something is heard")
    };
    let latency = onset(0, 100.0);
    assert!(
        latency <= (0.003 * RATE) as usize,
        "the limiter looks ahead {latency} frames"
    );
    for (tick, bpm) in [(777, 97.31), (1441, 86.4), (2003, 121.21)] {
        assert_eq!(
            onset(tick, bpm) - latency,
            frame_of(tick, bpm),
            "tick {tick} at {bpm}"
        );
    }
}

#[test]
fn a_cycle_wraps_on_the_exact_sample_for_many_laps() {
    let bpm = 97.31f32;
    let (start, len) = (960, 3000);
    let mut p = project(vec![track(1, vec![on(960, 1, 60), off(1200, 1)])]);
    p.tempo = bpm;
    p.cycle = Cycle {
        on: true,
        start,
        end: start + len,
    };
    let mut rig = Rig::new(p);
    rig.cmd(EngineCmd::Seek { tick: start });
    rig.cmd(EngineCmd::Record);
    assert_eq!(story(&rig.events()), ["start @960"]);
    let frames_per_tick = 60.0 * RATE as f64 / (bpm as f64 * 960.0);
    for lap in 1..=300i64 {
        let seam = frame_of(lap * len, bpm);
        rig.run_in(seam - rig.frames, 1111);
        assert_eq!(rig.events(), [], "lap {lap} ended early");
        rig.run_in(1, 1);
        assert_eq!(
            rig.events(),
            [EngineEvent::CycleWrapped],
            "lap {lap} ended late"
        );
        let expected = start as f64 + rig.frames as f64 / frames_per_tick - (lap * len) as f64;
        let status = rig.status();
        assert!(
            (status.tick - expected).abs() < 1e-5,
            "lap {lap}: {} for {expected}",
            status.tick
        );
        assert!(
            status.voices > 0,
            "the note on the downbeat is played again"
        );
    }
}

#[test]
fn a_loop_repeats_the_same_audio_seamlessly() {
    // Exactly 24000 frames per lap; the pad fills it, so any gap or doubling at the seam shows.
    let mut p = project(vec![track(
        1,
        vec![on(0, 1, 60), off(240, 1), on(480, 2, 67), off(720, 2)],
    )]);
    p.cycle = Cycle {
        on: true,
        start: 0,
        end: 960,
    };
    let mut rig = Rig::new(p);
    rig.cmd(EngineCmd::Play);
    rig.run_in(24_000 * 6, 333);
    let level = |lap: usize, part: usize| {
        let from = 24_000 * lap + 6_000 * part + 1_000;
        rh_lab::rms(&rig.heard[from..from + 4_000])
    };
    for lap in 2..6 {
        for part in 0..4 {
            let (a, b) = (level(1, part), level(lap, part));
            assert!(
                (a - b).abs() < 0.1 * level(1, 0),
                "lap {lap} part {part}: {a} became {b}"
            );
        }
    }
}

#[test]
fn changing_tempo_while_playing_keeps_the_position() {
    let mut rig = Rig::new(project(vec![track(1, vec![on(1920, 1, 60), off(2880, 1)])]));
    rig.cmd(EngineCmd::Play);
    rig.run(24_000); // one beat at 120
    rig.cmd(EngineCmd::SetTempo { bpm: 60.0 });
    assert!((rig.status().tick - 960.0).abs() < 1e-6);
    rig.run(48_000); // one beat at 60
    assert_eq!(rig.voices(), 0);
    rig.run_in(1, 1);
    assert_eq!(rig.voices(), 1);
}

#[test]
fn clicks_mark_the_beats_and_accent_the_bar() {
    let mut p = project(vec![]);
    p.time_sig = TimeSig { num: 3, den: 8 };
    p.metronome.on = true;
    let mut rig = Rig::new(p);
    rig.cmd(EngineCmd::Play);
    rig.run(12_000 * 7);
    let peak = |beat: usize| rh_lab::peak(&rig.heard[12_000 * beat..12_000 * beat + 3_000]);
    let quiet = rh_lab::peak(&rig.heard[10_000..11_900]);
    for beat in 0..7 {
        let accent = beat % 3 == 0;
        assert!(peak(beat) > 20.0 * quiet.max(1e-4), "beat {beat} is silent");
        assert_eq!(
            peak(beat) > 0.5 * (peak(0) + peak(1)),
            accent,
            "beat {beat}"
        );
    }
}

#[test]
fn any_buffer_size_gives_the_same_performance() {
    let events = vec![on(100, 1, 60), off(1300, 1), on(700, 2, 64), off(1900, 2)];
    let render = |block: usize| {
        let mut rig = Rig::new(project(vec![track(1, events.clone())]));
        rig.engine.process(&mut [], &mut []);
        rig.cmd(EngineCmd::Play);
        rig.run_in(60_000, block);
        rig.heard
    };
    let whole = render(60_000);
    for block in [1, 13, 128, 441, 4096] {
        let other = render(block);
        let worst = whole
            .iter()
            .zip(&other)
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(worst < 0.02, "blocks of {block} differ by {worst}");
    }
}

#[test]
fn unequal_buffers_are_silenced_past_the_shorter_one() {
    let mut rig = Rig::new(project(vec![]));
    let (mut l, mut r) = ([9.0; 10], [9.0; 7]);
    rig.engine.process(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|v| *v == 0.0));
}
