//! Recognising the guitar's three-way switch and the order of its strings, and scaling bends.

mod common;
use common::*;
use rh_model::*;
use GuitarMode::{Mpe, Multi, Single};

const MODES: [GuitarMode; 3] = [Single, Multi, Mpe];

#[test]
fn one_strum_from_cold_is_enough_in_every_mode() {
    for mode in MODES {
        for shape in SHAPES {
            for up in [false, true] {
                let mut rig = Rig::new(mode);
                if up {
                    rig.strum_up(shape, 90);
                } else {
                    rig.strum(shape, 90);
                }
                rig.ring(0.15);
                rig.strum(shape, 90);
                rig.ring(0.1);
                let case = format!("{mode:?} {shape:?} up {up}: {:?}", rig.modes());
                assert_eq!(rig.input.mode(), mode, "{case}");
                assert!(rig.input.mode_known(), "{case}");
                assert_eq!(rig.modes(), [mode], "{case}");
                rig.finish();
            }
        }
    }
}

#[test]
fn open_low_string_proves_mpe_at_once() {
    let mut rig = Rig::new(Mpe);
    rig.pluck(6, 0, 80);
    assert_eq!((rig.input.mode(), rig.input.mode_known()), (Mpe, true));
}

/// The dangerous mistake is a bend scaled 24 times too far. Try every place on the neck, cold.
#[test]
fn the_first_bend_ever_played_is_right_anywhere_on_the_neck() {
    for mode in MODES {
        for string in 1..=6 {
            for fret in 0..=22 {
                let mut rig = Rig::new(mode);
                rig.pluck(string, fret, 85);
                rig.ring(0.1);
                rig.bend(string, 1.0, 0.12);
                rig.ring(0.05);
                let case = format!("{mode:?} string {string} fret {fret}");
                let bends = rig.bends();
                assert!(bends.iter().all(|b| b.abs() < 1.5), "{case}: {bends:?}");
                let last = *bends.last().unwrap_or_else(|| panic!("{case}: no bend"));
                assert!((last - 1.0).abs() < 0.05, "{case}: ended at {last}");
                rig.finish();
            }
        }
    }
}

/// With the envelope switched off on the guitar, the middle of the neck looks the same in II and
/// III. Bends must then err on the small side, and one note at an edge must settle it.
#[test]
fn mpe_without_envelope_stays_safe_and_settles() {
    let mut rig = Rig::new(Mpe);
    rig.envelope = false;
    for fret in [7, 9, 10] {
        rig.pluck(4, fret, 80);
        rig.ring(0.1);
        rig.bend(4, 1.0, 0.1);
        rig.damp(4);
    }
    assert!(rig.bends().iter().all(|b| b.abs() < 1.5));
    rig.pluck(1, 3, 80);
    assert_eq!((rig.input.mode(), rig.input.mode_known()), (Mpe, true));
    rig.bend(1, 2.0, 0.1);
    assert!((rig.bends().last().unwrap() - 2.0).abs() < 0.05);
    rig.finish();
}

#[test]
fn moving_the_switch_is_noticed_within_a_few_notes() {
    for from in MODES {
        for to in MODES {
            for shape in SHAPES {
                if from == to {
                    continue;
                }
                let mut rig = Rig::new(from);
                for _ in 0..4 {
                    rig.strum(E, 90);
                    rig.ring(0.3);
                    rig.strum(D, 90);
                    rig.ring(0.3);
                }
                assert_eq!(rig.modes(), [from]);
                rig.flip(to);
                for _ in 0..2 {
                    rig.strum(shape, 90);
                    rig.ring(0.3);
                }
                let case = format!("{from:?} to {to:?} with {shape:?}: {:?}", rig.modes());
                assert_eq!(rig.input.mode(), to, "{case}");
                assert!(rig.input.mode_known(), "{case}");
                assert_eq!(rig.modes(), [from, to], "{case}");
                rig.damp_all();
                assert!(rig.sounding().is_empty(), "old notes must not hang, {case}");
                rig.finish();
            }
        }
    }
}

/// The real guitar announces every position its switch passes.
#[test]
fn an_announced_flip_is_right_before_the_next_note() {
    let order = [Single, Multi, Mpe, Multi, Single, Multi, Mpe, Multi, Single];
    let mut rig = Rig::new(Single);
    rig.strum(E, 60);
    rig.ring(0.3);
    let mut expected = vec![Single];
    for mode in &order[1..] {
        rig.flip_and_tell(*mode);
        expected.push(*mode);
        assert_eq!(rig.modes(), expected);
        assert!(rig.input.mode_known() && rig.sounding().is_empty());
        let range = if *mode == Mpe { 48.0 } else { 2.0 };
        assert_eq!(rig.input.bend_range(), range);
        rig.now += 0.3;
        rig.pluck(3, 7, 30);
        rig.ring(0.2);
        rig.bend(3, 1.0, 0.1);
        assert!((rig.bend_of(3) - 1.0).abs() < 0.03, "{mode:?}");
        rig.damp_all();
    }
    rig.finish();
}

/// Both of the guitar's ports are open and pass the same announcement on.
#[test]
fn an_announcement_heard_twice_is_one() {
    let mut rig = Rig::new(Single);
    rig.strum(E, 60);
    rig.ring(0.3);
    rig.now += 1.0;
    rig.switch = Multi;
    for _ in 0..2 {
        for (number, value) in [(101, 0), (100, 6), (6, 0)] {
            rig.send(&[0xB0, number, value]);
        }
        rig.now += 0.001;
    }
    assert_eq!(rig.input.mode(), Multi);
}

/// Which position was announced can only be guessed when the one before was unknown. A note settles it.
#[test]
fn an_announcement_out_of_the_blue_waits_for_a_note() {
    for mode in [Single, Multi] {
        let mut rig = Rig::new(mode);
        rig.flip_and_tell(mode);
        assert!(!rig.input.mode_known());
        rig.strum(C, 40);
        assert_eq!((rig.input.mode(), rig.input.mode_known()), (mode, true));
    }
}

#[test]
fn a_melody_after_moving_the_switch_is_enough_too() {
    let melody = [
        (3, 7),
        (3, 9),
        (2, 7),
        (2, 10),
        (1, 7),
        (2, 10),
        (2, 8),
        (3, 9),
    ];
    for (from, to) in [
        (Mpe, Single),
        (Mpe, Multi),
        (Single, Mpe),
        (Multi, Mpe),
        (Multi, Single),
    ] {
        let mut rig = Rig::new(from);
        for _ in 0..3 {
            rig.strum(E, 90);
            rig.ring(0.4);
        }
        rig.damp_all();
        rig.flip(to);
        for (string, fret) in melody {
            rig.damp_all();
            rig.pluck(string, fret, 80);
            rig.ring(0.2);
        }
        assert_eq!(
            rig.input.mode(),
            to,
            "{from:?} to {to:?}: {:?}",
            rig.modes()
        );
        rig.finish();
    }
}

/// Once recognised, the mode must hold through anything a player does, whether or not the guitar
/// was set up to stream envelopes.
#[test]
fn long_playing_never_changes_a_mode_that_did_not_change() {
    for mode in MODES {
        for envelope in [false, true] {
            for seed in 1..=10 {
                let mut rig = Rig::new(mode);
                rig.envelope = envelope;
                rig.strum(E, 90);
                rig.ring(0.1);
                noodle(&mut rig, seed);
                let case = format!("{mode:?} envelope {envelope} seed {seed}");
                assert_eq!(rig.modes(), [mode], "{case}");
                assert!(rig.input.mode_known(), "{case}");
                rig.finish();
            }
        }
    }
}

/// A thousand notes all over the neck with bends, slides, tracking errors and pauses, then a long
/// riff on the low E alone.
fn noodle(rig: &mut Rig, seed: u32) {
    let mut random = Random(seed);
    for _ in 0..1000 {
        let string = random.below(6) as u8 + 1;
        rig.pluck(string, random.below(20) as u8, 25 + random.below(100) as u8);
        rig.ring(0.02 + f64::from(random.below(12)) * 0.01);
        match random.below(14) {
            0 => rig.bend(string, 2.0, 0.05),
            1 => rig.bend(string, -1.0, 0.05),
            2 => rig.damp_all(),
            // The pitch tracker is off by a fourth, softly.
            3 => rig.strike(string, OPEN[usize::from(string) - 1] - 5, 12),
            4 => rig.now += 1.5,
            // In mode III a slide is one long bend.
            5 if rig.switch == Mpe => rig.bend(string, 7.0, 0.2),
            _ => {}
        }
    }
    for i in 0..40 {
        rig.damp_all();
        rig.pluck(6, i % 8, 90);
        rig.ring(0.1);
    }
}

#[test]
fn multi_with_envelopes_switched_on_is_not_taken_for_mpe() {
    let mut rig = Rig::new(Multi);
    rig.envelope = true;
    for _ in 0..5 {
        rig.strum(E, 90);
        rig.ring(0.2);
        rig.strum(D, 90);
        rig.ring(0.2);
    }
    assert_eq!(rig.modes(), [Multi]);
    // Never having played the low E is harder: only the size of a bend can tell.
    let mut rig = Rig::new(Multi);
    rig.envelope = true;
    rig.strum(D, 90);
    rig.ring(0.2);
    rig.bend(2, 2.0, 0.2);
    assert_eq!(rig.input.mode(), Multi);
    assert!((rig.bend_of(2) - 2.0).abs() < 0.05);
    for _ in 0..10 {
        rig.strum(D, 90);
        rig.ring(0.2);
        assert_eq!(rig.input.mode(), Multi, "and the lesson must stick");
    }
}

#[test]
fn mpe_configuration_message_settles_it_before_a_note() {
    let mut rig = Rig::new(Mpe);
    for bytes in [[0xB0, 101, 0], [0xB0, 100, 6], [0xB0, 6, 6]] {
        rig.send(&bytes);
    }
    assert_eq!(rig.modes(), [Mpe]);
    assert!(rig.input.mode_known());
    assert_eq!(
        rig.log.len(),
        1,
        "parameters are not controls: {:?}",
        rig.log
    );
}

#[test]
fn a_known_mode_is_a_setting_away() {
    let settings = [
        (ModeSetting::Single, Single),
        (ModeSetting::Multi, Multi),
        (ModeSetting::Mpe, Mpe),
    ];
    for (mode, expected) in settings {
        let mut rig = Rig::with_config(
            expected,
            InputConfig {
                mode,
                ..InputConfig::default()
            },
        );
        assert_eq!(rig.input.mode(), expected);
        assert_eq!(rig.modes(), [expected]);
        assert!(!rig.input.mode_known(), "nothing has been played");
        rig.pluck(3, 5, 80);
        assert!(rig.input.mode_known());
        rig.bend(3, 2.0, 0.05);
        assert!((rig.bends().last().unwrap() - 2.0).abs() < 0.05);
        assert_eq!(rig.modes(), [expected], "announced once");
        rig.finish();
    }
}

#[test]
fn an_explicit_setting_beats_the_evidence() {
    let config = InputConfig {
        mode: ModeSetting::Multi,
        ..InputConfig::default()
    };
    let mut rig = Rig::with_config(Mpe, config);
    rig.strum(E, 90);
    assert_eq!(rig.modes(), [Multi]);
    rig.configure(InputConfig::default());
    assert_eq!(
        rig.modes(),
        [Multi, Mpe],
        "back to automatic, it already knows better"
    );
}

#[test]
fn first_channel_moves_the_multi_strings() {
    let config = InputConfig {
        mode: ModeSetting::Multi,
        first_channel: 11,
        feel: PickFeel::Natural,
        ..InputConfig::default()
    };
    let mut rig = Rig::with_config(Multi, config);
    rig.send(&[0x9F, 40, 80]);
    rig.send(&[0x9A, 64, 80]);
    assert_eq!(rig.ons(), [(40, 80, 6), (64, 80, 1)]);
    let auto = InputConfig {
        first_channel: 3,
        ..InputConfig::default()
    };
    let open_e = [40, 47, 52, 56, 59, 64];
    for high_first in [true, false] {
        let mut rig = Rig::with_config(Multi, auto);
        for (i, key) in open_e.into_iter().enumerate() {
            let place = if high_first { 5 - i } else { i };
            rig.send(&[0x92 + place as u8, key, 80]);
            rig.now += 0.01;
        }
        assert_eq!((rig.input.mode(), rig.input.mode_known()), (Multi, true));
        assert_eq!(rig.input.high_first(), high_first);
        let frets = rig.input.strings().map(|string| string.fret);
        assert_eq!(frets, [0, 0, 1, 2, 2, 0]);
    }
}

/// The manual says the low E comes first. A guitar that does as its manual says is found out by its
/// first chord, and one that does not is never doubted.
#[test]
fn the_order_of_the_strings_is_right_from_the_first_chord() {
    for mode in [Multi, Mpe] {
        for low_first in [false, true] {
            for shape in SHAPES {
                let mut rig = Rig::new(mode);
                rig.low_first = low_first;
                rig.strum(shape, 40);
                rig.ring(0.1);
                let case = format!("{mode:?} low first {low_first} {shape:?}");
                assert_eq!(rig.input.high_first(), !low_first, "{case}");
                let mut frets = rig
                    .input
                    .strings()
                    .map(|s| if s.on { s.fret as i8 } else { -1 });
                frets.reverse();
                assert_eq!(frets, shape, "{case}");
                assert_eq!(rig.input.mode(), mode, "{case}");
                rig.finish();
            }
        }
    }
}

#[test]
fn a_string_order_that_is_set_is_obeyed() {
    for (order, high_first) in [
        (StringOrder::HighFirst, true),
        (StringOrder::LowFirst, false),
    ] {
        let config = InputConfig {
            string_order: order,
            ..InputConfig::default()
        };
        // The guitar does the opposite.
        let mut rig = Rig::with_config(Mpe, config);
        rig.low_first = high_first;
        for _ in 0..3 {
            rig.strum(E, 60);
            rig.ring(0.3);
        }
        assert_eq!(
            (rig.input.mode(), rig.input.high_first()),
            (Mpe, high_first)
        );
        rig.configure(InputConfig::default());
        assert_eq!(rig.input.high_first(), !high_first, "back to automatic");
    }
}

/// Mode I says nothing about the order of strings, however low the notes on channel 1.
#[test]
fn the_order_survives_a_visit_to_single_mode() {
    let mut rig = Rig::new(Single);
    for _ in 0..3 {
        rig.strum(E, 60);
        rig.ring(0.4);
        rig.damp_all();
        rig.pluck(6, 0, 60);
        rig.ring(0.7);
    }
    assert_eq!(rig.modes(), [Single]);
    rig.flip_and_tell(Multi);
    rig.now += 0.5;
    rig.pluck(4, 5, 30);
    assert!(rig.input.high_first());
    assert_eq!(rig.input.strings()[3].fret, 5);
}

#[test]
fn bend_range_order_is_setting_then_rpn_then_mode() {
    let full_up = [0xE2, 127, 127];
    let mut rig = Rig::new(Mpe);
    rig.strum(E, 90);
    rig.ring(0.02);
    rig.send(&full_up);
    assert_eq!(rig.bends().last(), Some(&48.0));
    // RPN 0 on the A string: 12 semitones and 50 cents, heard at once.
    for (number, value) in [(101, 0), (100, 0), (6, 12)] {
        rig.send(&[0xB2, number, value]);
    }
    assert_eq!(rig.bends().last(), Some(&12.0));
    rig.send(&[0xB2, 38, 50]);
    assert_eq!(rig.bends().last(), Some(&12.5));
    rig.send(&[0xE3, 127, 127]);
    assert_eq!(
        rig.bends().last(),
        Some(&48.0),
        "other strings keep their range"
    );
    rig.configure(InputConfig {
        bend_range: Some(24.0),
        ..InputConfig::default()
    });
    rig.send(&[0xE2, 0, 0]);
    assert_eq!(rig.bends().last(), Some(&-24.0));
    rig.finish();
}

/// A guitar that announced 48 semitones in mode III and says nothing after the switch moves.
#[test]
fn an_old_rpn_range_does_not_outlive_its_mode() {
    let mut rig = Rig::new(Mpe);
    for channel in 1..=6 {
        for (number, value) in [(101, 0), (100, 0), (6, 48)] {
            rig.send(&[0xB0 | channel, number, value]);
        }
    }
    rig.strum(E, 90);
    rig.ring(0.5);
    rig.flip(Multi);
    rig.strum(E, 90);
    rig.ring(0.1);
    rig.bend(2, 1.0, 0.1);
    assert!((rig.bend_of(2) - 1.0).abs() < 0.05, "{}", rig.bend_of(2));
}

/// First note ambiguous, bent, and only then proof arrives: the bend must be put right.
#[test]
fn a_ringing_bend_is_rescaled_when_the_mode_becomes_clear() {
    let mut rig = Rig::new(Mpe);
    rig.send(&[0x94, 59, 80]);
    rig.now += 0.05;
    rig.send(&[0xE4, 85, 66]); // 341 of 8192 at 48 semitones
    assert!(
        *rig.bends().last().unwrap() < 0.2,
        "taken for mode II so far"
    );
    rig.pluck(6, 0, 80);
    let string_4 = rig.input.strings()[3];
    assert!(
        string_4.on && (string_4.bend - 2.0).abs() < 0.05,
        "{string_4:?}"
    );
    assert_eq!((string_4.key, string_4.fret), (59, 9));
    rig.finish();
}

#[test]
fn an_ordinary_keyboard_is_single_on_any_channel() {
    for channel in [0u8, 2, 9] {
        let mut rig = Rig::new(Single);
        for key in [36, 60, 64, 67, 91] {
            rig.send(&[0x90 | channel, key, 70]);
            rig.now += 0.012;
        }
        assert_eq!(
            (rig.input.mode(), rig.input.mode_known()),
            (Single, true),
            "{channel}"
        );
        assert_eq!(rig.keys(), [36, 60, 64, 67, 91]);
        rig.finish();
    }
}

#[test]
fn drum_pads_beside_a_keyboard_change_nothing() {
    for pads_first in [false, true] {
        let mut rig = Rig::new(Single);
        if pads_first {
            rig.send(&[0x99, 36, 100]);
            rig.send(&[0x89, 36, 0]);
        }
        for _ in 0..10 {
            rig.log.clear();
            for bytes in [
                [0x90, 48, 80],
                [0x99, 36, 100],
                [0x90, 52, 80],
                [0x90, 55, 80],
                [0x89, 36, 0],
            ] {
                rig.send(&bytes);
                rig.now += 0.05;
            }
            let chord = rig.input.keys()[1].count_ones();
            assert_eq!((rig.input.mode(), chord), (Single, 3));
            for key in [48, 52, 55] {
                rig.send(&[0x80, key, 0]);
            }
            rig.now += 0.6;
        }
        assert!(rig.input.mode_known());
    }
}

/// Tuned down a whole step, and nobody told the app.
#[test]
fn a_guitar_tuned_down_is_still_recognised() {
    for mode in [Multi, Mpe] {
        let mut rig = Rig::new(mode);
        for (i, key) in [38, 43, 48, 53, 57, 62].into_iter().enumerate() {
            rig.strike(6 - i as u8, key, 90);
            rig.ring(0.01);
        }
        rig.ring(0.1);
        assert_eq!(rig.input.mode(), mode);
        assert_eq!(
            rig.keys(),
            [38, 43, 48, 53, 57, 62],
            "and every note is heard"
        );
        rig.finish();
    }
}

#[test]
fn long_slides_do_not_shake_a_proven_mpe() {
    let mut rig = Rig::new(Mpe);
    rig.strum(E, 90);
    for _ in 0..10 {
        rig.ring(0.1);
        rig.pluck(3, 2, 90);
        rig.bend(3, 17.0, 0.3);
        assert!((rig.bend_of(3) - 17.0).abs() < 0.05);
    }
    assert_eq!(rig.modes(), [Mpe]);
}

#[test]
fn unplugging_keeps_the_mode_but_not_its_stubbornness() {
    let mut rig = Rig::new(Multi);
    rig.strum(E, 90);
    rig.release_all();
    assert_eq!((rig.input.mode(), rig.input.mode_known()), (Multi, true));
    rig.flip(Mpe);
    rig.pluck(6, 0, 80);
    assert_eq!(rig.input.mode(), Mpe);
    rig.finish();
}

/// Middle strings only, so nothing but the envelope says MPE. Sliding down and back goes both flat
/// and sharp, as the pitch tracker's wobble does in the other modes.
#[test]
fn sliding_down_and_back_is_not_mistaken_for_wobble() {
    for down in [-1.0, -2.0] {
        let mut rig = Rig::new(Mpe);
        for n in 0..40u8 {
            let string = 3 + n % 2;
            rig.pluck(string, 5 + n % 5, 90);
            rig.ring(0.05);
            rig.bend(string, down, 0.1);
            rig.bend(string, 0.4, 0.1);
            rig.damp(string);
        }
        assert_eq!(rig.modes(), [Mpe], "{down}");
    }
}

/// How often the mode is right after each of the first notes ever played, one string at a time,
/// anywhere up to fret 14. With the envelope as the guitar ships: on in mode III, off otherwise.
#[test]
fn the_first_few_notes_settle_the_mode() {
    const RUNS: u32 = 500;
    for (mode, at_least) in [
        (Single, [100, 100, 100, 100]),
        (Multi, [75, 93, 97, 99]),
        (Mpe, [100, 100, 100, 100]),
    ] {
        let mut right = [0; 4];
        for seed in 1..=RUNS {
            let mut rig = Rig::new(mode);
            rig.noise = seed.wrapping_mul(2_654_435_761);
            let mut random = Random(seed);
            (0..5).for_each(|_| _ = random.below(2));
            let position = random.below(12) as u8;
            for count in &mut right {
                rig.damp_all();
                let string = random.below(6) as u8 + 1;
                rig.pluck(string, position + random.below(4) as u8, 80);
                rig.ring(0.15);
                *count += u32::from(rig.input.mode() == mode);
            }
        }
        let percent = right.map(|count| count * 100 / RUNS);
        assert!(
            percent.iter().zip(at_least).all(|(p, least)| *p >= least),
            "{mode:?}: {percent:?}"
        );
    }
}
