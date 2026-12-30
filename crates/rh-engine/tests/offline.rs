//! Bouncing to a buffer.

mod common;
use common::*;
use rh_engine::render_project;
use rh_model::*;

fn song() -> EngineProject {
    let drone = vec![on(0, 1, 48), off(1920, 1), on(1000, 2, 55), off(1900, 2)];
    let tune = vec![on(480, 1, 72), off(900, 1), on(1500, 2, 74), off(1920, 2)];
    project(vec![track(1, drone), track(2, tune)])
}

#[test]
fn the_same_song_gives_the_same_samples() {
    let a = render_project(&song(), RATE);
    assert_eq!(a, render_project(&song(), RATE));
    let secs = a.len() as f32 / 2.0 / RATE;
    assert!(
        (1.0..9.1).contains(&secs),
        "two beats and a tail, not {secs} s"
    );
    assert!(rh_lab::peak(&a) > 0.05 && rh_lab::peak(&a) <= 1.0);
    assert!(rh_lab::peak(&a[a.len() - 200..]) < 1e-3, "ends in silence");
}

#[test]
fn it_matches_what_is_heard_live() {
    // A file has no reason to begin with the delay of the limiter.
    const LATE: usize = 48;
    let bounce = render_project(&song(), RATE);
    let mut rig = Rig::new(song());
    rig.cmd(EngineCmd::Play);
    rig.run_in(48_000, 1024);
    let left: Vec<f32> = bounce.iter().step_by(2).copied().collect();
    assert!(rig.heard[..LATE].iter().all(|x| *x == 0.0));
    assert_eq!(rig.heard[LATE..], left[..48_000 - LATE]);
}

#[test]
fn cycle_and_metronome_are_ignored_and_the_mix_is_not() {
    let plain = render_project(&song(), RATE);
    let mut p = song();
    p.cycle = Cycle {
        on: true,
        start: 0,
        end: 960,
    };
    p.metronome = Metronome {
        on: true,
        ..Metronome::default()
    };
    assert_eq!(render_project(&p, RATE), plain);

    let mut muted = song();
    muted.tracks[1].mix.mute = true;
    let mut soloed = song();
    soloed.tracks[0].mix.solo = true;
    let without_tune = render_project(&muted, RATE);
    assert_eq!(without_tune, render_project(&soloed, RATE));
    assert_ne!(without_tune, plain);
}

#[test]
fn nothing_to_play_gives_nothing() {
    assert!(render_project(&project(vec![]), RATE).is_empty());
    assert!(render_project(&project(vec![track(1, vec![])]), RATE).is_empty());
}
