//! Synthetic controller gestures, including messages on either side of an attack or release.
mod common;

use common::{recording::Player, Rig};
use rh_guitar::{chord_name, place_on_neck, GuitarInput, InputEvent};
use rh_model::*;

/// Fix the wiring so tests can send controller bytes before the first note.
fn config(mode: ModeSetting) -> InputConfig {
    InputConfig {
        mode,
        string_order: StringOrder::HighFirst,
        ..InputConfig::default()
    }
}

/// The same pitch can ring twice, and two keys can share a channel.
#[test]
fn poly_pressure_addresses_only_the_original_channel_and_key() {
    // Transpose makes a lookup by sounding pitch fail even if the channel is right.
    let mut player = Player::with_config(
        "poly-aftertouch",
        InputConfig {
            transpose: 12,
            ..config(ModeSetting::Single)
        },
    );
    player.play_out();
    // Check every event, including one-step changes, duplicate endpoints and late pressure.
    let first = GuitarInput::FIRST_NOTE_ID;
    let mut gestures = Vec::new();
    for event in player.log {
        match event {
            InputEvent::Play(PerfEvent::Expr { note, value }) => {
                gestures.push((note - first, value))
            }
            InputEvent::Play(PerfEvent::On { .. } | PerfEvent::Off { .. }) => {}
            _ => panic!("unexpected event {event:?}"),
        }
    }
    assert_eq!(
        gestures,
        [
            (0, 64.0 / 127.0),
            (0, 65.0 / 127.0),
            (1, 0.0),
            (2, 32.0 / 127.0),
            (1, 1.0)
        ]
    );
    assert_eq!(player.input.keys(), [0; 4]);
}

/// Thinning compares the two pressure formats against the same last audible level.
#[test]
fn poly_pressure_respects_fractional_envelope_steps() {
    // Half of the pickup peak lies between MIDI pressure 63 and 64.
    let mut rig = Rig::with_config(GuitarMode::Mpe, config(ModeSetting::Mpe));
    rig.send(&[0x93, 57, 60]);
    rig.send(&[0xD3, 100]);
    rig.send(&[0xD3, 50]);
    rig.send(&[0xA3, 57, 64]);
    rig.send(&[0xA3, 57, 65]);
    assert_eq!(rig.exprs(), [0.5, 65.0 / 127.0]);
    rig.finish();
}

/// Disabled pressure must not change meters, and a ghost cannot shape a real note.
#[test]
fn disabled_and_muffled_pressure_are_silent() {
    // Use a harmonic ghost on the same member as a sounding string.
    let mut rig = Rig::with_config(GuitarMode::Mpe, config(ModeSetting::Mpe));
    rig.send(&[0x93, 57, 60]);
    rig.send(&[0x93, 69, 2]);
    rig.log.clear();
    rig.send(&[0xA3, 57, 10]);
    rig.send(&[0xA3, 69, 10]);
    assert!(rig.log.is_empty());
    rig.send(&[0x83, 69, 0]);
    rig.send(&[0xA3, 57, 30]);
    assert_eq!(rig.exprs(), [30.0 / 127.0]);
    rig.configure(InputConfig {
        envelope: false,
        ..config(ModeSetting::Mpe)
    });
    assert_eq!(rig.exprs().last(), Some(&1.0));
    rig.log.clear();
    rig.send(&[0xA3, 57, 0]);
    assert!(rig.log.is_empty());
    assert_eq!(rig.input.strings()[2].level, 30.0 / 127.0);
}

/// Slide must neither steal pressure's attack peak nor send competing gain changes.
#[test]
fn member_timbre_leaves_pressure_in_charge_of_gain() {
    // Include a pre-attack slide and extremes interleaved with a pressure decay.
    let mut rig = Rig::with_config(GuitarMode::Mpe, config(ModeSetting::Mpe));
    rig.log.clear();
    rig.send(&[0xB3, 74, 127]);
    rig.send(&[0x93, 57, 80]);
    for (pressure, slide) in [(80, 0), (60, 127), (40, 0), (0, 127)] {
        rig.send(&[0xD3, pressure]);
        rig.send(&[0xB3, 74, slide]);
    }
    assert_eq!(rig.exprs(), [0.75, 0.5, 0.0]);
    assert_eq!(rig.input.strings()[2].level, 0.0);
    assert_eq!(rig.log.len(), 4);
    rig.finish();
}

/// Check both sides of each routing boundary with the same knob.
#[test]
fn cc74_remains_learnable_outside_expressive_strings() {
    for (mode, channel, envelope, learn) in [
        (ModeSetting::Single, 1, true, true),
        (ModeSetting::Single, 3, true, true),
        (ModeSetting::Auto, 1, true, true),
        (ModeSetting::Mpe, 1, true, true),
        (ModeSetting::Mpe, 2, false, false),
        (ModeSetting::Mpe, 7, true, false),
        (ModeSetting::Mpe, 8, true, true),
        (ModeSetting::Multi, 4, true, true),
        (ModeSetting::Multi, 5, true, false),
        (ModeSetting::Multi, 5, false, true),
    ] {
        // Moving Multi's first channel must move only its own CC74 boundary.
        let mut input = GuitarInput::new();
        input.set_config(
            InputConfig {
                envelope,
                first_channel: 5,
                ..config(mode)
            },
            &mut |_| {},
        );
        // One knob turn yields exactly one learn event or none.
        let mut events = Vec::new();
        input.feed(&[0xB0 | (channel - 1), 74, 85], 0.0, &mut |e| {
            events.push(e)
        });
        // Learn uses public one-based channels and normalized controller values.
        let expected = InputEvent::Control {
            trigger: Trigger::Cc {
                channel,
                number: 74,
            },
            value: 85.0 / 127.0,
        };
        assert_eq!(
            events.as_slice(),
            learn.then_some(expected).as_slice(),
            "{mode:?} {channel}"
        );
    }
}

/// Note-off can arrive on either side of a hammer-on, pull-off or slide.
#[test]
fn legato_runs_speak_on_their_own_attack() {
    // Player records an attack only when On arrives in the very same feed call.
    let mut player = Player::with_config("legato-runs", config(ModeSetting::Mpe));
    player.play_out();
    assert_eq!(player.ghosts(), []);
    assert_eq!(player.heard.len(), 6);
    assert!(player
        .heard
        .iter()
        .all(|n| n.played.is_some_and(|(s, f, _)| s == 3 && f == n.key - 55)));
    assert!(player.keys().is_empty());
}

/// Ending a held note during a retrigger must leave its replacement ringing for cleanup.
#[test]
fn a_soft_hammer_after_a_repick_keeps_the_strings_energy() {
    // No intervening Off, then a very soft four-fret hammer well after the retrigger.
    let mut rig = Rig::with_config(GuitarMode::Multi, config(ModeSetting::Multi));
    rig.send(&[0x92, 57, 60]);
    rig.now += 0.1;
    rig.send(&[0x92, 57, 60]);
    rig.now += 0.1;
    rig.send(&[0x92, 61, 2]);
    assert_eq!(rig.keys(), [57, 57, 61]);
    assert!(rig.ons()[2].1 > 2);
    rig.finish();
}

/// Sixteenths at 200 BPM with a weak stroke after each accent and two false attacks.
#[test]
fn palm_muted_repeats_keep_their_rhythm_without_opening_the_gate_to_ghosts() {
    // The neighboring A and the low string's octave should be the only rejected plucks.
    let mut player = Player::with_config("chug-palm-mute", config(ModeSetting::Mpe));
    player.play_out();
    assert_eq!(player.ghosts(), [(45, 5), (52, 6)]);
    // Compare the original attack times so each weak stroke must sound immediately.
    let strokes: Vec<_> = player
        .heard
        .iter()
        .filter_map(|n| n.played.map(|_| n.at))
        .collect();
    assert_eq!(strokes, [0.0, 0.075, 0.15, 0.225, 0.3, 0.375, 0.45, 0.525]);
    assert!(player.keys().is_empty());
}

/// A distinct gap separates a very fast muted repeat from a double trigger.
#[test]
fn damping_must_separate_fast_repeats() {
    for (release, next, attacks) in [(0.025, 0.059, 2), (0.055, 0.059, 1), (0.01, 0.03, 1)] {
        // Hold pitch and dynamics constant and vary only the timing of the mute.
        let mut rig = Rig::with_config(GuitarMode::Multi, config(ModeSetting::Multi));
        rig.send(&[0x95, 40, 64]);
        rig.now += release;
        rig.send(&[0x85, 40, 0]);
        rig.now += next - release;
        rig.send(&[0x95, 40, 21]);
        assert_eq!(rig.ons().len(), attacks, "release {release}, next {next}");
        rig.finish();
    }
}

/// A second wheel must not turn a smooth climb into apparent string wobble.
#[test]
fn single_channel_chords_have_independent_bend_histories() {
    // Interleave a foreign wheel with a steady rise on the keyboard's own channel.
    let mut rig = Rig::with_config(GuitarMode::Single, config(ModeSetting::Single));
    rig.send(&[0x90, 60, 90]);
    rig.send(&[0x90, 64, 90]);
    for msb in [68, 72, 76, 80] {
        rig.send(&[0xE9, 0, 32]);
        rig.send(&[0xE0, 0, msb]);
        assert_eq!(
            rig.bends().last(),
            Some(&(f32::from(msb - 64) * 128.0 / 8191.0 * 2.0))
        );
    }
    rig.send(&[0xB0, 121, 0]);
    rig.send(&[0xE0, 0, 61]);
    assert!(rig.bends().last().is_some_and(|v| *v < 0.0));
    rig.finish();
}

/// A fresh movement after crossing center rules out a pre-release reset.
#[test]
fn quick_vibrato_does_not_rewind_on_release() {
    // About two cents either side of center, then a release within the reset window.
    let mut rig = Rig::with_config(GuitarMode::Multi, config(ModeSetting::Multi));
    rig.send(&[0x92, 57, 60]);
    rig.send(&[0xE2, 80, 64]);
    rig.now += 0.05;
    rig.send(&[0xE2, 0, 64]);
    rig.now += 0.001;
    rig.send(&[0xE2, 48, 63]);
    rig.now += 0.001;
    rig.send(&[0x82, 57, 0]);
    assert_eq!(rig.bends(), [160.0 / 8191.0, 0.0, -160.0 / 8192.0]);
    rig.finish();
}

/// Open strings, chord shapes and both ends of the neck must follow the configured pitches.
#[test]
fn alternate_tunings_agree_on_frets_and_chord_names() {
    for (tuning, frets, name) in [
        ([64, 59, 55, 50, 45, 38], [2, 3, 2, 0, 0, 0], "D"),
        ([62, 57, 55, 50, 45, 38], [0; 6], "Dsus4"),
        ([62, 59, 55, 50, 43, 38], [0; 6], "G/D"),
        ([63, 58, 54, 49, 44, 39], [0, 0, 1, 2, 2, 0], "Eb"),
    ] {
        for (i, &key) in tuning.iter().enumerate() {
            assert_eq!(place_on_neck(key, &tuning, 0), Some((i as u8 + 1, 0)));
        }
        assert_eq!(place_on_neck(tuning[5] - 1, &tuning, 0), None);
        assert_eq!(place_on_neck(tuning[0] + 24, &tuning, 0), Some((1, 24)));
        assert_eq!(place_on_neck(tuning[0] + 25, &tuning, 0), None);
        for mode in [ModeSetting::Single, ModeSetting::Mpe] {
            // Compare inferred fingering with explicit member channels for the same voicing.
            let mut rig = Rig::with_config(
                GuitarMode::Single,
                InputConfig {
                    tuning,
                    ..config(mode)
                },
            );
            for i in (0..6).rev() {
                // Play bass first so the lowest pitch also checks inversion naming.
                let channel = if mode == ModeSetting::Single {
                    0
                } else {
                    i as u8 + 1
                };
                rig.send(&[0x90 | channel, tuning[i] + frets[i], 80]);
            }
            assert_eq!(
                rig.input.strings().map(|s| s.on.then_some(s.fret)),
                frets.map(Some),
                "{name}"
            );
            assert_eq!(chord_name(&rig.keys()).as_deref(), Some(name));
            rig.finish();
        }
    }
}
