//! Notes, strings, bends, envelopes and controllers once the mode is clear.

mod common;
use common::*;
use rh_guitar::{GuitarInput, InputEvent};
use rh_model::*;
use GuitarMode::{Mpe, Multi, Single};

fn setting(mode: ModeSetting) -> InputConfig {
    InputConfig {
        mode,
        ..InputConfig::default()
    }
}

/// A rig that has nothing left to find out.
fn settled(switch: GuitarMode) -> Rig {
    settled_with(switch, InputConfig::default())
}

fn settled_with(switch: GuitarMode, config: InputConfig) -> Rig {
    let mode = match switch {
        Single => ModeSetting::Single,
        Multi => ModeSetting::Multi,
        Mpe => ModeSetting::Mpe,
    };
    let mut rig = Rig::with_config(switch, InputConfig { mode, ..config });
    rig.log.clear();
    rig
}

fn strings_of(rig: &Rig) -> Vec<u8> {
    rig.ons().into_iter().map(|on| on.2).collect()
}

/// Frets on display from the low E up; `None` for silent strings.
fn display(rig: &Rig) -> [Option<u8>; 6] {
    let mut shape = rig
        .input
        .strings()
        .map(|string| string.on.then_some(string.fret));
    shape.reverse();
    shape
}

// ------------------------------------------------------------------------------- notes and ids

#[test]
fn ids_start_where_promised_and_rise() {
    let mut rig = settled(Multi);
    rig.strum(E, 90);
    let first = rig.perf().find_map(|perf| match perf {
        PerfEvent::On { note, .. } => Some(note),
        _ => None,
    });
    assert_eq!(first, Some(GuitarInput::FIRST_NOTE_ID));
    assert_eq!(rig.sounding().len(), 6);
    rig.finish();
}

#[test]
fn a_string_sounds_one_note_at_a_time() {
    for mode in [Multi, Mpe] {
        let mut rig = settled(mode);
        // A hammer-on: the guitar reports the new note before it ends the old one.
        let channel = if mode == Mpe { 3 } else { 2 };
        rig.send(&[0x90 | channel, 57, 90]);
        rig.now += 0.2;
        rig.send(&[0x90 | channel, 59, 60]);
        assert_eq!(rig.sounding().into_values().collect::<Vec<_>>(), [59]);
        rig.send(&[0x80 | channel, 57, 0]);
        assert_eq!(
            rig.sounding().len(),
            1,
            "the late release belongs to the old note"
        );
        assert_eq!(rig.input.strings()[2].fret, 4);
        rig.send(&[0x90 | channel, 59, 0]);
        assert!(rig.sounding().is_empty(), "velocity 0 is a release");
    }
}

#[test]
fn striking_a_held_key_again_restarts_it() {
    let mut rig = settled(Single);
    rig.send(&[0x90, 60, 90]);
    rig.now += 0.3;
    rig.send(&[0x90, 60, 90]);
    assert_eq!(rig.ons().len(), 2);
    assert_eq!(rig.sounding().len(), 1);
    rig.send(&[0x80, 60, 0]);
    assert!(rig.sounding().is_empty());
    rig.finish();
}

#[test]
fn more_notes_than_slots_ends_the_oldest() {
    let mut rig = settled(Single);
    for key in 30..70 {
        rig.now += 0.2;
        rig.send(&[0x90, key, 90]);
    }
    let sounding = rig.sounding();
    assert_eq!(sounding.len(), 32);
    assert!(sounding.values().all(|key| *key >= 38));
    rig.finish();
}

#[test]
fn transpose_changes_the_sound_and_not_the_display() {
    let config = InputConfig {
        transpose: -12,
        ..InputConfig::default()
    };
    let mut rig = settled_with(Mpe, config);
    rig.pluck(5, 3, 90);
    assert_eq!(rig.keys(), [36]);
    let string = rig.input.strings()[4];
    assert_eq!(
        (string.on, string.key, string.fret, string.vel),
        (true, 48, 3, 90)
    );
    assert_eq!(rig.input.keys(), [0, 1 << (48 - 32), 0, 0]);

    let mut rig = settled_with(
        Single,
        InputConfig {
            transpose: 127,
            ..config
        },
    );
    rig.send(&[0x90, 60, 90]);
    let folded = rig.keys()[0];
    assert!(
        folded > 115 && i16::from(folded) % 12 == (60 + 127) % 12,
        "same note, highest octave"
    );
}

#[test]
fn pick_feel_shapes_velocity() {
    let played = |feel| {
        let mut rig = settled_with(
            Mpe,
            InputConfig {
                feel,
                ..InputConfig::default()
            },
        );
        rig.pluck(3, 0, 40);
        rig.pluck(2, 0, 100);
        let ons = rig.ons();
        assert_eq!(
            rig.input.strings()[1].vel,
            100,
            "the display shows the pick"
        );
        (ons[0].1, ons[1].1)
    };
    assert_eq!(played(PickFeel::Natural), (40, 100));
    let (soft, loud) = played(PickFeel::Even);
    assert_eq!(soft, loud);
    assert!(played(PickFeel::Soft).0 > 55);
    assert!(played(PickFeel::Firm).0 < 25);
}

// ------------------------------------------------------------------------------ bends

#[test]
fn a_bend_sent_just_before_a_note_is_its_starting_pitch() {
    let mut rig = settled(Mpe);
    rig.send(&[0xE3, 0x2A, 0x42]); // 298 of 8192, 1.75 semitones
    rig.send(&[0x93, 57, 90]);
    let on = GuitarInput::FIRST_NOTE_ID;
    let events: Vec<_> = rig.perf().collect();
    assert!(matches!(events[0], PerfEvent::On { note, .. } if note == on));
    let PerfEvent::Bend { note, semis } = events[1] else {
        panic!("{events:?}")
    };
    assert!(note == on && (semis - 1.746).abs() < 0.01, "{semis}");
}

/// The reset for the next note must not be heard on the one still ringing.
#[test]
fn the_reset_before_a_new_note_does_not_yank_the_old_one() {
    let mut rig = settled(Mpe);
    rig.pluck(3, 7, 90);
    rig.bend(3, 2.0, 0.2);
    rig.now += 0.05;
    rig.log.clear();
    rig.send(&[0xE3, 0, 64]);
    rig.send(&[0x93, 60, 90]);
    let events: Vec<_> = rig.perf().collect();
    let off = events
        .iter()
        .position(|e| matches!(e, PerfEvent::Off { .. }))
        .unwrap();
    let PerfEvent::Bend { semis, .. } = events[off - 1] else {
        panic!("{events:?}")
    };
    assert!(
        (semis - 2.0).abs() < 0.03,
        "the old note fades out where it was: {semis}"
    );
    assert!(matches!(events[off + 1], PerfEvent::On { .. }));
    assert_eq!(rig.bend_of(3), 0.0);
}

#[test]
fn inaudible_bends_are_dropped_and_bends_reach_the_ends() {
    let mut rig = settled(Multi);
    rig.off = [0.0; 6];
    rig.pluck(1, 5, 90);
    rig.send(&[0xE0, 0, 64]);
    rig.log.clear();
    for step in 0..100 {
        // Up to 24 of 8192 on a 2 semitone range: half a cent.
        rig.send(&[0xE0, step % 25, 64]);
    }
    assert!(rig.log.is_empty(), "{:?}", rig.log);
    rig.send(&[0xE0, 127, 127]);
    rig.send(&[0xE0, 0, 0]);
    rig.send(&[0xE0, 0, 64]);
    assert_eq!(rig.bends(), [2.0, -2.0, 0.0]);
}

#[test]
fn single_mode_bends_everything_that_sounds() {
    let mut rig = settled(Single);
    rig.send(&[0x90, 48, 90]);
    rig.send(&[0x90, 52, 90]);
    rig.send(&[0xE0, 0, 72]);
    rig.send(&[0xE0, 127, 127]);
    let bends = rig.bends();
    assert_eq!(bends[bends.len() - 2..], [2.0, 2.0]);
}

/// The guitar in mode I: strings take turns sending how far off they are. A wheel does not do that.
#[test]
fn single_mode_chords_ignore_what_strings_do_not_share() {
    let mut rig = settled(Single);
    rig.off = [0.1, -0.1, 0.15, 0.12, -0.12, 0.08];
    rig.strum([5, 7, 7, 5, 5, 5], 30);
    rig.ring(1.0);
    let bends = rig.bends();
    let late = &bends[bends.len() / 2..];
    let steps = late.windows(7).map(|w| (w[6] - w[0]).abs());
    assert!(steps.fold(0.0, f32::max) < 0.06, "{late:?}");
}

#[test]
fn the_mpe_manager_bends_all_strings_on_top_of_their_own() {
    let mut rig = settled(Mpe);
    rig.off = [0.0; 6];
    rig.pluck(6, 0, 90);
    rig.pluck(1, 0, 90);
    rig.bend(1, 1.0, 0.01);
    rig.send(&[0xE0, 127, 127]);
    assert!((rig.bend_of(6) - 2.0).abs() < 0.05);
    assert!((rig.bend_of(1) - 3.0).abs() < 0.05);
}

// ------------------------------------------------------------------------------ envelopes

#[test]
fn every_kind_of_envelope_message_shapes_its_string() {
    for message in [[0xB3, 11], [0xB3, 7], [0xB3, 71], [0xD3, 0]] {
        let mut rig = settled(Mpe);
        rig.pluck(3, 0, 40);
        for (value, wait) in [(20, 0.01), (50, 0.02), (50, 0.3), (25, 0.3), (0, 0.3)] {
            rig.now += wait;
            match message {
                [0xD3, _] => rig.send(&[0xD3, value]),
                [status, number] => rig.send(&[status, number, value]),
            }
        }
        let exprs = rig.exprs();
        assert_eq!(
            exprs,
            [0.5, 0.0],
            "{message:x?}: soft notes start full, repeats are dropped"
        );
        assert_eq!(rig.input.strings()[2].level, 0.0);
        assert!(
            rig.log.iter().all(|e| matches!(e, InputEvent::Play(_))),
            "never a control"
        );
    }
}

#[test]
fn envelopes_can_be_turned_off_even_while_ringing() {
    let mut rig = settled(Mpe);
    rig.pluck(3, 0, 90);
    rig.ring(0.8);
    let faded = *rig.exprs().last().unwrap();
    assert!(faded < 0.9);
    let config = InputConfig {
        envelope: false,
        ..setting(ModeSetting::Mpe)
    };
    rig.configure(config);
    assert_eq!(rig.exprs().last(), Some(&1.0), "back to full");
    rig.log.clear();
    rig.ring(0.5);
    assert!(rig.exprs().is_empty());
    assert!(rig.input.strings()[2].level < 0.8, "the meters still move");
    assert!(!rig
        .log
        .iter()
        .any(|e| matches!(e, InputEvent::Control { .. })));
}

#[test]
fn level_is_full_when_the_guitar_sends_no_envelope() {
    let mut rig = settled(Multi);
    rig.pluck(4, 2, 30);
    rig.ring(0.5);
    assert_eq!(rig.input.strings()[3].level, 1.0);
}

// ------------------------------------------------------------------------------ controllers

#[test]
fn controllers_programs_and_pedal() {
    let mut rig = settled(Single);
    rig.send(&[0xB0, 11, 127]);
    rig.send(&[0xB0, 7, 0]);
    rig.send(&[0xB2, 71, 127]);
    rig.send(&[0xB0, 1, 127]);
    rig.send(&[0xCF, 9]);
    let cc = |channel, number, value| InputEvent::Control {
        trigger: Trigger::Cc { channel, number },
        value,
    };
    let program = Trigger::Program {
        channel: 16,
        number: 9,
    };
    assert_eq!(
        rig.log,
        [
            cc(1, 11, 1.0),
            cc(1, 7, 0.0),
            cc(3, 71, 1.0),
            cc(1, 1, 1.0),
            InputEvent::Control {
                trigger: program,
                value: 1.0
            }
        ]
    );
    rig.log.clear();
    for value in [127, 127, 0] {
        rig.send(&[0xB0, 64, value]);
    }
    assert_eq!(
        rig.log,
        [
            cc(1, 64, 1.0),
            InputEvent::Pedal(true),
            cc(1, 64, 1.0),
            cc(1, 64, 0.0),
            InputEvent::Pedal(false),
        ],
        "a pedal can be learned, so it is a controller too"
    );
    rig.send(&[0xB0, 64, 127]);
    rig.release_all();
    assert_eq!(
        rig.log.last(),
        Some(&InputEvent::Pedal(false)),
        "unplugged with the pedal down"
    );
}

#[test]
fn a_pedal_with_another_job_does_not_sustain() {
    let taken = InputConfig {
        sustain_pedal: false,
        ..InputConfig::default()
    };
    let cc = |value| InputEvent::Control {
        trigger: Trigger::Cc {
            channel: 1,
            number: 64,
        },
        value,
    };
    let mut rig = Rig::with_config(Single, taken);
    rig.send(&[0xB0, 64, 127]);
    rig.send(&[0xB0, 64, 0]);
    assert_eq!(
        rig.log,
        [cc(1.0), cc(0.0)],
        "it still reports as a controller"
    );
    rig.send(&[0xB0, 64, 127]);
    rig.log.clear();
    rig.release_all();
    rig.send(&[0xB0, 121, 0]);
    assert!(rig.log.is_empty(), "there is no pedal to lift");

    // Taken while it is down, as happens when it is learned: what it holds is let go at once.
    let mut rig = Rig::new(Single);
    rig.send(&[0xB0, 64, 127]);
    assert_eq!(rig.log, [cc(1.0), InputEvent::Pedal(true)]);
    rig.log.clear();
    rig.configure(taken);
    assert_eq!(rig.log, [InputEvent::Pedal(false)]);
    rig.configure(taken);
    rig.send(&[0xB0, 64, 0]);
    assert_eq!(rig.log, [InputEvent::Pedal(false), cc(0.0)]);

    // And given back.
    rig.log.clear();
    rig.configure(InputConfig::default());
    rig.send(&[0xB0, 64, 127]);
    assert_eq!(rig.log, [cc(1.0), InputEvent::Pedal(true)]);
}

#[test]
fn a_pedal_board_works_before_anything_is_played() {
    let mut rig = Rig::new(Single);
    rig.send(&[0xB0, 80, 127]);
    rig.send(&[0xB0, 11, 64]);
    assert_eq!(rig.log.len(), 2);
    // On a string's channel an envelope controller is the guitar, even before its first note.
    rig.log.clear();
    rig.send(&[0xB3, 11, 64]);
    assert!(rig.log.is_empty());
}

#[test]
fn all_notes_off_ends_the_channel() {
    let mut rig = settled(Multi);
    rig.strum(E, 90);
    rig.send(&[0xB0, 123, 0]);
    assert_eq!(rig.sounding().len(), 5);
    assert!(!rig.input.strings()[0].on);
    assert!(rig.log.iter().all(|e| matches!(e, InputEvent::Play(_))));
}

// ------------------------------------------------------------------------- strings in mode I

#[test]
fn single_mode_works_out_the_strings_of_a_chord() {
    for shape in [E, C, D, A_MINOR] {
        for up in [false, true] {
            let mut rig = settled(Single);
            if up {
                rig.strum_up(shape, 90);
            } else {
                rig.strum(shape, 90);
            }
            let expected = shape.map(|fret| u8::try_from(fret).ok());
            assert_eq!(display(&rig), expected, "{shape:?} up {up}");
            let mut told = strings_of(&rig);
            told.sort_unstable();
            told.dedup();
            assert_eq!(told.len(), rig.ons().len(), "{shape:?}: one string each");
            assert!(!told.contains(&0));
        }
    }
}

/// From cold, the first notes of a high barre chord look like open strings. The display must come
/// right as the chord fills up, and later strums must be right from their first note.
#[test]
fn single_mode_finds_the_barre_and_remembers_the_position() {
    let barre = [5, 7, 7, 5, 5, 5];
    let mut rig = settled(Single);
    rig.strum(barre, 90);
    assert_eq!(display(&rig), barre.map(|fret| u8::try_from(fret).ok()));
    rig.damp_all();
    rig.log.clear();
    rig.strum(barre, 90);
    assert_eq!(strings_of(&rig), [6, 5, 4, 3, 2, 1]);
}

#[test]
fn single_mode_keeps_a_scale_in_position() {
    let mut rig = settled(Single);
    rig.strum([5, 7, 7, 5, 5, 5], 90);
    rig.log.clear();
    let box_shape = [
        (6, 5),
        (6, 8),
        (5, 5),
        (5, 7),
        (4, 5),
        (4, 7),
        (3, 5),
        (3, 7),
        (2, 5),
        (2, 8),
    ];
    for (string, fret) in box_shape {
        rig.damp_all();
        rig.pluck(string, fret, 80);
        let live = rig.input.strings()[usize::from(string) - 1];
        assert!(
            live.on && live.fret == fret,
            "string {string} fret {fret}: {:?}",
            display(&rig)
        );
        rig.ring(0.1);
    }
    let expected: Vec<u8> = box_shape.iter().map(|place| place.0).collect();
    assert_eq!(strings_of(&rig), expected);
}

#[test]
fn keys_beyond_the_neck_have_no_string() {
    let mut rig = settled(Single);
    rig.send(&[0x90, 30, 90]);
    rig.send(&[0x90, 100, 90]);
    rig.send(&[0x90, 60, 90]);
    assert_eq!(strings_of(&rig), [0, 0, 2]);
}

#[test]
fn a_big_piano_chord_never_doubles_a_string() {
    let mut rig = settled(Single);
    for key in [40, 45, 48, 52, 55, 59, 62, 64, 67, 71] {
        rig.send(&[0x90, key, 90]);
    }
    let mut told: Vec<u8> = strings_of(&rig).into_iter().filter(|s| *s != 0).collect();
    told.sort_unstable();
    assert_eq!(told, [1, 2, 3, 4, 5, 6]);
    assert!(
        rig.input
            .keys()
            .iter()
            .map(|word| word.count_ones())
            .sum::<u32>()
            == 10
    );
    rig.finish();
}

#[test]
fn drop_d_tuning_moves_the_frets() {
    let mut config = setting(ModeSetting::Mpe);
    config.tuning[5] = 38;
    let mut rig = Rig::with_config(Mpe, config);
    rig.send(&[0x96, 38, 90]);
    assert_eq!(
        (rig.input.strings()[5].on, rig.input.strings()[5].fret),
        (true, 0)
    );
    // In mode I the same key now has a home too.
    config.mode = ModeSetting::Single;
    let mut rig = Rig::with_config(Single, config);
    rig.send(&[0x90, 38, 90]);
    assert_eq!(strings_of(&rig), [6]);
}

// ------------------------------------------------------------------- what is learned while playing

/// Everything the correction must leave alone, on a guitar whose strings it has already learned.
#[test]
fn bends_reach_the_sound_exactly_as_large_as_they_were_played() {
    let config = InputConfig {
        feel: PickFeel::Natural,
        ..InputConfig::default()
    };
    // A quarter tone reached over two seconds, a full bend, vibrato, and a held tenth of a tone.
    let gestures: [&dyn Fn(f64) -> f32; 4] = [
        &|t| 0.5 * (t / 2.0).min(1.0) as f32,
        &|t| 2.0 * (t / 0.2).min(1.0) as f32,
        &|t| 0.3 * (t * 34.0).sin() as f32,
        &|_| 0.2,
    ];
    for (g, gesture) in gestures.into_iter().enumerate() {
        let mut rig = settled_with(Mpe, config);
        rig.off = [0.0; 6];
        rig.off[1] = 0.12;
        for _ in 0..20 {
            rig.pluck(2, 5, 40);
            rig.ring(0.4);
            rig.damp(2);
        }
        rig.pluck(2, 5, 40);
        rig.ring(0.1);
        rig.log.clear();
        let mut largest = 0.0f32;
        for step in 1..=400 {
            let semis = 0.12 + gesture(f64::from(step) * 0.01);
            rig.now += 0.01;
            let wide = (semis / 48.0 * 8192.0).round() as i32 + 8192;
            rig.send(&[0xE2, (wide & 127) as u8, (wide >> 7) as u8]);
            let played = rig.bends().last().copied().unwrap_or(0.0);
            // One step of the guitar's own resolution, and one cent of thinning.
            assert!(
                (played - (semis - 0.12)).abs() < 0.03,
                "gesture {g} at step {step}: {played} for {semis}"
            );
            assert!(
                (rig.bend_of(2) - semis).abs() < 0.02,
                "the tuner sees it raw"
            );
            largest = largest.max(played.abs());
        }
        assert!(largest > 0.18, "gesture {g}: {largest}");
    }
}

#[test]
fn a_chord_on_an_untuned_guitar_comes_into_tune() {
    let mut rig = settled(Multi);
    rig.off = [0.1, -0.12, 0.2, 0.15, -0.05, -0.18];
    let spread = |rig: &mut Rig| {
        rig.damp_all();
        rig.log.clear();
        rig.strum([5, 7, 7, 5, 5, 5], 30);
        rig.ring(0.5);
        let mut last = std::collections::HashMap::new();
        for perf in rig.perf() {
            if let PerfEvent::Bend { note, semis } = perf {
                last.insert(note, semis);
            }
        }
        last.into_values().map(f32::abs).fold(0.0, f32::max)
    };
    let first = spread(&mut rig);
    assert!(first > 0.17, "the first chord is as the guitar is: {first}");
    (0..5).for_each(|_| _ = spread(&mut rig));
    let later = spread(&mut rig);
    assert!(later < 0.04, "{later}");
    rig.finish();
}

#[test]
fn a_release_does_not_pull_the_note_off_pitch() {
    let mut rig = settled(Mpe);
    rig.off = [0.2; 6];
    rig.pluck(3, 5, 40);
    rig.ring(0.5);
    let before = *rig.bends().last().unwrap();
    rig.damp(3);
    let after = *rig.bends().last().unwrap();
    assert!((before - after).abs() < 0.015, "{before}, then {after}");
}

/// Nothing is known about the player yet, so the first notes must already be sensible.
#[test]
fn loudness_is_sensible_from_the_first_note_on() {
    let first = |vel| {
        let mut rig = settled(Mpe);
        rig.pluck(3, 5, vel);
        rig.ons()[0].1
    };
    assert!((60..=90).contains(&first(22)), "{}", first(22));
    assert!((20..=60).contains(&first(9)), "{}", first(9));
    assert!((80..=115).contains(&first(50)), "{}", first(50));
    assert!(
        (95..=118).contains(&first(100)),
        "a keyboard: {}",
        first(100)
    );
}

#[test]
fn accents_survive_and_repeated_notes_do_not_pump() {
    let mut rig = settled(Mpe);
    rig.warm_up();
    // Sixteen bars of eighths with an accent on every fourth.
    for i in 0..128 {
        rig.pluck(4, 7, if i % 4 == 0 { 40 } else { 18 });
        rig.ring(0.15);
        rig.damp(4);
        rig.now += 0.03;
    }
    let loud: Vec<i32> = rig.ons().iter().map(|on| i32::from(on.1)).collect();
    for bar in loud.chunks(4) {
        assert!(bar[0] - bar[1] >= 25, "{bar:?}");
        assert!(bar[1..].windows(2).all(|w| (w[0] - w[1]).abs() <= 1));
    }
    let drift = loud[1] - loud[loud.len() - 1];
    assert!(drift.abs() <= 12, "{drift}");
}
