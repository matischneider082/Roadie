//! The fret remote: commands from the top of the two lowest strings.

mod common;
use common::*;
use rh_model::*;
use GuitarMode::{Mpe, Multi, Single};

fn rig(switch: GuitarMode, mode: ModeSetting) -> Rig {
    let config = InputConfig {
        mode,
        fret_remote: true,
        ..InputConfig::default()
    };
    let mut rig = Rig::with_config(switch, config);
    rig.log.clear();
    rig
}

fn multi() -> Rig {
    rig(Multi, ModeSetting::Multi)
}

fn pluck_after(rig: &mut Rig, secs: f64, fret: u8) {
    pluck_string_after(rig, secs, 6, fret);
}

fn pluck_string_after(rig: &mut Rig, secs: f64, string: u8, fret: u8) {
    rig.damp_all();
    rig.now += secs;
    rig.pluck(string, fret, 90);
}

const COMMANDS: [(u8, u8, RemoteCommand); 12] = [
    (6, 20, RemoteCommand::Record),
    (6, 19, RemoteCommand::PlayStop),
    (6, 18, RemoteCommand::Undo),
    (6, 17, RemoteCommand::NextSound),
    (6, 16, RemoteCommand::PrevSound),
    (6, 15, RemoteCommand::Capture),
    (5, 15, RemoteCommand::Stomp1),
    (5, 16, RemoteCommand::Stomp2),
    (5, 17, RemoteCommand::Stomp3),
    (5, 18, RemoteCommand::Stomp4),
    (5, 19, RemoteCommand::Stomp5),
    (5, 20, RemoteCommand::Stomp6),
];

#[test]
fn each_fret_has_its_command() {
    for (switch, mode) in [(Multi, ModeSetting::Multi), (Mpe, ModeSetting::Mpe)] {
        for (string, fret, command) in COMMANDS {
            assert_eq!(rh_guitar::remote_command(string, fret), Some(command));
            let mut rig = rig(switch, mode);
            pluck_string_after(&mut rig, 0.0, string, fret);
            assert!(rig.remotes().is_empty(), "one pluck is not enough");
            rig.ring(0.1);
            pluck_string_after(&mut rig, 0.2, string, fret);
            assert_eq!(rig.remotes(), [command]);
            rig.ring(0.1);
            rig.damp_all();
            assert_eq!(rig.perf().count(), 0, "nothing may sound: {:?}", rig.log);
            rig.finish();
        }
    }
}

#[test]
fn timing_decides() {
    let fires = |gaps: &[f64]| {
        let mut rig = multi();
        pluck_after(&mut rig, 0.0, 19);
        for gap in gaps {
            pluck_after(&mut rig, *gap, 19);
        }
        rig.remotes().len()
    };
    assert_eq!(fires(&[0.5]), 1, "half a second still counts");
    assert_eq!(fires(&[0.51]), 0);
    assert_eq!(fires(&[0.1]), 1);
    assert_eq!(fires(&[0.51, 0.3]), 1, "a late second pluck starts over");
    assert_eq!(fires(&[0.2, 0.2]), 1, "three plucks are one command");
    assert_eq!(fires(&[0.2, 0.2, 0.2]), 2, "four are two");
    assert_eq!(fires(&[0.02]), 0, "one pluck reported twice");
    assert_eq!(fires(&[0.02, 0.2]), 1);
    assert_eq!(
        fires(&[0.2, 0.02, 0.6]),
        1,
        "nor does the echo start a new pair"
    );
}

#[test]
fn both_plucks_must_be_the_same_fret_with_nothing_between() {
    let mut rig = multi();
    pluck_after(&mut rig, 0.0, 19);
    pluck_after(&mut rig, 0.1, 20);
    assert!(rig.remotes().is_empty());
    pluck_after(&mut rig, 0.1, 20);
    assert_eq!(rig.remotes(), [RemoteCommand::Record]);
    pluck_after(&mut rig, 0.3, 17);
    pluck_after(&mut rig, 0.1, 3);
    pluck_after(&mut rig, 0.1, 17);
    assert_eq!(rig.remotes().len(), 1, "a real note came between");
}

#[test]
fn only_the_two_lowest_strings_and_only_those_frets() {
    let mut rig = multi();
    let elsewhere = [(4, 19), (1, 15), (5, 14), (5, 21), (6, 14), (6, 21)];
    for (string, fret) in elsewhere {
        for _ in 0..2 {
            rig.damp_all();
            rig.pluck(string, fret, 90);
            rig.now += 0.2;
        }
    }
    assert!(rig.remotes().is_empty());
    assert_eq!(rig.ons().len(), 2 * elsewhere.len(), "these are notes");
}

#[test]
fn a_command_ends_the_note_that_was_ringing() {
    let mut rig = multi();
    rig.pluck(6, 0, 90);
    rig.now += 1.0;
    rig.send(&[0x95, 60, 90]); // fret 20, before the guitar released the open string
    assert!(rig.sounding().is_empty());
    rig.send(&[0x85, 40, 0]);
    rig.finish();
}

#[test]
fn off_or_in_single_mode_the_high_frets_are_notes() {
    let mut off = Rig::with_config(
        Multi,
        InputConfig {
            mode: ModeSetting::Multi,
            ..InputConfig::default()
        },
    );
    let mut single = rig(Single, ModeSetting::Single);
    for rig in [&mut off, &mut single] {
        pluck_after(rig, 0.0, 20);
        pluck_after(rig, 0.2, 20);
        assert_eq!((rig.ons().len(), rig.remotes().len()), (2, 0));
    }
}

#[test]
fn works_once_the_mode_has_been_recognised_and_with_other_tunings() {
    let mut rig = rig(Mpe, ModeSetting::Auto);
    rig.strum(E, 90);
    rig.ring(0.2);
    rig.damp_all();
    rig.log.clear();
    pluck_after(&mut rig, 0.5, 20);
    pluck_after(&mut rig, 0.2, 20);
    assert_eq!(rig.remotes(), [RemoteCommand::Record]);
    assert_eq!(rig.perf().count(), 0);

    let mut config = InputConfig {
        mode: ModeSetting::Multi,
        fret_remote: true,
        ..InputConfig::default()
    };
    config.tuning[5] = 38;
    let mut rig = Rig::with_config(Multi, config);
    for _ in 0..2 {
        rig.send(&[0x95, 38 + 18, 90]);
        rig.send(&[0x85, 38 + 18, 0]);
        rig.now += 0.2;
    }
    assert_eq!(rig.remotes(), [RemoteCommand::Undo]);
}

/// Commands need no harder a pluck than notes do, and a finger landing on the fret is not one.
#[test]
fn soft_plucks_count_for_a_player_who_picks_softly() {
    let fires = |vel| {
        let mut rig = multi();
        rig.warm_up();
        for _ in 0..2 {
            rig.damp_all();
            rig.now += 0.2;
            rig.pluck(6, 19, vel);
        }
        rig.remotes().len()
    };
    assert_eq!((fires(8), fires(3)), (1, 0));
}

// ------------------------------------------------------------------- never by itself, while somebody plays

/// Both positions in which the guitar says which string it is.
fn both() -> [Rig; 2] {
    [(Multi, ModeSetting::Multi), (Mpe, ModeSetting::Mpe)].map(|(switch, mode)| rig(switch, mode))
}

/// A shape, so many frets up the neck.
fn moved(shape: [i8; 6], by: i8) -> [i8; 6] {
    shape.map(|fret| if fret < 0 { fret } else { fret + by })
}

#[track_caller]
fn nothing_happened(mut rig: Rig, what: &str) {
    rig.damp_all();
    assert_eq!(rig.remotes(), [], "{what}");
    rig.finish();
}

/// Down and up strokes end and begin on the same string, so the same high fret comes twice in a row.
#[test]
fn strummed_chords_far_up_the_neck_run_nothing() {
    let e_shape = [0, 2, 2, 1, 0, 0];
    let a_shape = [-1, 0, 2, 2, 2, 0];
    let power = [0, 2, -1, -1, -1, -1];
    let power_from_a = [-1, 0, 2, -1, -1, -1];
    let two_strings = [0, 0, -1, -1, -1, -1];
    for shape in [e_shape, a_shape, power, power_from_a, two_strings] {
        for fret in 13..=20 {
            for beat in [0.09, 0.15, 0.25, 0.4] {
                for alternate in [false, true] {
                    for mut rig in both() {
                        for stroke in 0..12 {
                            let chord = moved(shape, fret);
                            if alternate && stroke % 2 == 1 {
                                rig.strum_up(chord, 90);
                            } else {
                                rig.strum(chord, 90);
                            }
                            rig.ring(beat);
                        }
                        nothing_happened(rig, &format!("{shape:?} at {fret}, {beat}, {alternate}"));
                    }
                }
            }
        }
    }
}

/// Octaves, sixths, a melody over a bass note: something else always comes between.
#[test]
fn a_bass_note_with_something_above_it_runs_nothing() {
    for (string, fret) in [(5, 17), (6, 17), (5, 15), (6, 20)] {
        for mut rig in both() {
            for _ in 0..10 {
                rig.pluck(string, fret, 80);
                rig.ring(0.12);
                rig.pluck(string - 2, 19, 70);
                rig.ring(0.12);
            }
            nothing_happened(rig, &format!("string {string}, fret {fret}"));
        }
    }
}

/// Runs and trills change frets, and in a fast run even a repeated note has company.
#[test]
fn runs_through_the_remote_run_nothing() {
    let lines: [&[u8]; 4] = [
        &[10, 12, 14, 15, 17, 19, 20, 19, 17, 15, 14, 12],
        &[17, 19, 17, 19, 17, 19, 17],
        &[15, 16, 15, 17, 15, 18, 15, 19, 15],
        &[12, 14, 14, 15, 15, 14, 12, 14, 15, 15, 14],
    ];
    for line in lines {
        for string in [5, 6] {
            for mut rig in both() {
                for fret in line {
                    rig.pluck(string, *fret, 70);
                    rig.ring(0.1);
                }
                nothing_happened(rig, &format!("{line:?} on {string}"));
            }
        }
    }
}

/// The guitar sometimes hears an octave, or the octave and a fifth, over the string that rings. For the notes that
/// are played most, those lie on the remote.
#[test]
fn an_overtone_of_a_ringing_string_is_not_a_pluck_and_the_string_rings_on() {
    for (string, fret, up) in [
        (5, 3, 12),
        (5, 5, 12),
        (5, 0, 19),
        (6, 3, 12),
        (6, 8, 12),
        (6, 0, 19),
    ] {
        for mut rig in both() {
            let key = common::OPEN[usize::from(string) - 1] + fret;
            for _ in 0..4 {
                rig.pluck(string, fret, 60);
                rig.ring(0.1);
                assert_eq!(rig.sounding().len(), 1);
                let channel = string - 1 + u8::from(rig.switch == Mpe);
                for _ in 0..2 {
                    rig.send(&[0x90 | channel, key + up, 22]);
                    rig.ring(0.09);
                    rig.send(&[0x80 | channel, key + up, 0]);
                    rig.ring(0.09);
                }
                let sounding = rig.sounding();
                assert!(
                    sounding.values().eq([&key]),
                    "string {string}: {sounding:?}"
                );
                rig.damp_all();
                rig.now += 0.1;
            }
            assert_eq!(rig.ons().len(), 4, "string {string}, fret {fret}");
            nothing_happened(rig, &format!("string {string}, fret {fret} and {up} above"));
        }
    }
}

/// One pluck that is reported again while it fades, and a pair that is really played.
#[test]
fn a_pluck_that_is_told_again_as_it_fades_is_one_pluck() {
    let fires = |again: u8| {
        let mut rig = multi();
        rig.pluck(5, 17, 60);
        rig.ring(0.2);
        rig.pluck(5, 17, again);
        rig.remotes().len()
    };
    assert_eq!((fires(18), fires(30), fires(100)), (0, 1, 1));
    // The echo does not take the place of the first one.
    let mut rig = multi();
    for vel in [60, 15, 55] {
        rig.pluck(5, 17, vel);
        rig.ring(0.15);
    }
    assert_eq!(rig.remotes(), [RemoteCommand::Stomp3]);
}

/// The hand comes from a riff, presses a footswitch and goes on.
#[test]
fn a_footswitch_can_be_pressed_in_the_middle_of_a_song() {
    for mut rig in both() {
        let riff = |rig: &mut Rig| {
            for fret in [0, 3, 5, 3] {
                rig.pluck(6, fret, 70);
                rig.ring(0.2);
            }
        };
        riff(&mut rig);
        for _ in 0..2 {
            rig.pluck(5, 16, 70);
            // The string beside it shakes a little, which is nobody playing.
            rig.pluck(4, 0, 4);
            rig.ring(0.2);
        }
        riff(&mut rig);
        rig.damp_all();
        assert_eq!(rig.remotes(), [RemoteCommand::Stomp2]);
        assert_eq!(
            rig.ons().len(),
            8,
            "the riff and nothing else: {:?}",
            rig.ons()
        );
        rig.finish();
    }
}

/// Hours of rhythm guitar all over the neck: the same shapes as in the other tests, up to where the neck ends.
#[test]
fn a_long_evening_of_playing_runs_nothing() {
    for mut rig in both() {
        let mut random = Random(7);
        for bar in 0..600 {
            let shape = SHAPES[random.below(6) as usize];
            let highest = shape.into_iter().max().unwrap_or(0);
            let chord = moved(shape, random.below((22 - highest) as u32) as i8);
            let beat = 0.08 + f64::from(random.below(40)) * 0.01;
            for stroke in 0..8 {
                let vel = 20 + random.below(80) as u8;
                match random.below(4) {
                    0 => rig.strum_up(chord, vel),
                    // Picked one after the other.
                    1 => {
                        for (i, fret) in
                            chord.into_iter().enumerate().filter(|(_, fret)| *fret >= 0)
                        {
                            rig.pluck(6 - i as u8, fret as u8, vel);
                            rig.ring(beat / 6.0);
                        }
                    }
                    _ => rig.strum(chord, vel),
                }
                rig.ring(beat);
                assert_eq!(rig.remotes(), [], "bar {bar}, stroke {stroke}: {chord:?}");
            }
            rig.damp_all();
            rig.log.clear();
        }
    }
}

/// Tuning by overtones: the seventh fret, touched lightly, sounds like the nineteenth.
#[test]
fn the_tuner_hears_every_string_whatever_the_remote_is_for() {
    for string in [5, 6] {
        let mut rig = rig(Mpe, ModeSetting::Mpe);
        rig.input.set_tuner(true);
        for _ in 0..3 {
            pluck_string_after(&mut rig, 0.3, string, 19);
        }
        assert_eq!((rig.ons().len(), rig.remotes().len()), (3, 0));
        rig.damp_all();
        rig.input.set_tuner(false);
        rig.now += 1.0;
        pluck_string_after(&mut rig, 0.3, string, 19);
        pluck_string_after(&mut rig, 0.3, string, 19);
        assert_eq!(rig.remotes().len(), 1);
    }
}
