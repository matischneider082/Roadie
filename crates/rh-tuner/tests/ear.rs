//! From the sound of a guitar in a room to what the tuner shows.

mod common;

use common::*;
use rh_tuner::*;

const RATE: f64 = 48_000.0;
const STANDARD: [u8; 6] = [64, 59, 55, 50, 45, 40];
const ROOM: Room = Room {
    hiss: 0.002,
    hum: 0.002,
    mains: 50.0,
};

/// Plays a sound to a finder and a tuner, and calls `each` 60 times a second.
fn play(tuner: &mut Tuner, mut sound: Vec<f64>, mut each: impl FnMut(f64, &Reading)) {
    ROOM.play(&mut sound, RATE);
    let mut finder = PitchFinder::new(RATE as f32);
    let (low, high) = tuner.range();
    finder.set_range(low, high);
    let samples: Vec<f32> = sound.iter().map(|x| *x as f32).collect();
    for (i, block) in samples.chunks(800).enumerate() {
        let now = (i + 1) as f64 * 800.0 / RATE;
        finder.feed(block, |heard| tuner.hear_sound(&heard, now));
        each(now, &tuner.reading(now));
    }
}

fn string(key: f64) -> Pluck {
    Pluck {
        ring: 2.5 - (key - 40.0) * 0.05,
        stiffness: 1.2e-4,
        glide: (9.0, 0.4),
        ..Pluck::at(hz_of(key))
    }
}

#[test]
fn a_whole_guitar_is_tuned_by_ear() {
    let cents = [-22.0, 8.0, 0.5, -6.0, 31.0, -14.0];
    let mut sound = silence(RATE, 13.0);
    for i in 0..6 {
        // From the low E up, letting everything ring.
        let index = 5 - i;
        let key = f64::from(STANDARD[index]) + cents[index] / 100.0;
        string(key).play(&mut sound, RATE, 0.5 + 2.0 * i as f64);
    }
    let mut tuner = Tuner::default();
    let mut last = None;
    play(&mut tuner, sound, |now, reading| {
        let since = (now - 0.5) % 2.0;
        let plucked = ((now - 0.5) / 2.0).floor();
        if (0.0..6.0).contains(&plucked) && since > 0.25 {
            let index = 5 - plucked as usize;
            assert_eq!(usize::from(reading.string), index + 1, "at {now}");
            if since > 1.6 {
                let off = f64::from(reading.cents) - cents[index];
                assert!(off.abs() < 1.0, "string {} at {now}: {off}", index + 1);
            }
        }
        last = Some(*reading);
    });
    let last = last.unwrap();
    assert_eq!(last.source, Source::Microphone);
    for (state, cents) in last.strings.iter().zip(cents) {
        assert!(state.known);
        assert!(
            (f64::from(state.cents) - cents).abs() < 1.5,
            "{}: {}",
            state.note,
            state.cents
        );
        assert_eq!(state.in_tune, cents.abs() < 2.0);
    }
}

#[test]
fn a_string_wound_up_from_far_below_keeps_its_name() {
    // The A string, three semitones flat, is nearer to the low E. That one was just tuned, though.
    let mut sound = silence(RATE, 9.0);
    string(40.0).play(&mut sound, RATE, 0.3);
    for (i, key) in [42.0, 43.1, 44.2, 45.0].iter().enumerate() {
        string(*key).play(&mut sound, RATE, 2.8 + 1.5 * i as f64);
    }
    let mut tuner = Tuner::default();
    play(&mut tuner, sound, |now, reading| {
        if (0.6..2.7).contains(&now) {
            assert_eq!(reading.string, 6, "at {now}");
        }
        if (3.2..8.5).contains(&now) && (now - 2.8) % 1.5 > 0.3 {
            assert_eq!(reading.string, 5, "at {now}: {reading:?}");
            let last = now > 7.3;
            assert_eq!(
                reading.turn == Turn::Tighten,
                !last,
                "at {now}: {}",
                reading.cents
            );
        }
    });
}

#[test]
fn a_chosen_string_is_found_however_far_it_is() {
    let config = TunerConfig {
        choice: Choice::String(5),
        ..TunerConfig::default()
    };
    let mut sound = silence(RATE, 4.0);
    string(39.7).play(&mut sound, RATE, 0.3);
    string(50.0).play(&mut sound, RATE, 2.3);
    let mut tuner = Tuner::new(config);
    play(&mut tuner, sound, |now, reading| {
        assert_eq!(reading.string, 5);
        if (0.7..2.2).contains(&now) {
            // Close to the low E, but that is not what was chosen: it says so, and still shows it.
            assert_eq!(reading.hint, Hint::OtherString(6), "at {now}");
            assert!((reading.cents + 525.0).abs() < 8.0, "{}", reading.cents);
        }
        if (2.8..3.8).contains(&now) {
            assert_eq!(reading.hint, Hint::OtherString(4), "at {now}");
        }
    });
}

#[test]
fn a_bass_and_a_ukulele_work_too() {
    // Any tuning will do; unused strings simply stay unknown.
    for (tuning, plucks) in [
        (
            [43, 38, 33, 28, 28, 28],
            vec![(28.0, 4), (33.1, 3), (37.9, 2), (43.0, 1)],
        ),
        (
            [69, 64, 60, 67, 67, 67],
            vec![(67.0, 4), (60.1, 3), (63.9, 2), (69.0, 1)],
        ),
    ] {
        for (key, expected) in plucks {
            let mut sound = silence(RATE, 1.8);
            string(key).play(&mut sound, RATE, 0.3);
            let mut tuner = Tuner::new(TunerConfig {
                tuning,
                ..TunerConfig::default()
            });
            play(&mut tuner, sound, |now, reading| {
                if now > 0.6 {
                    assert_eq!(reading.string, expected, "{key} at {now}");
                }
            });
        }
    }
}

#[test]
fn chromatic_follows_any_melody() {
    let config = TunerConfig {
        choice: Choice::Chromatic,
        ..TunerConfig::default()
    };
    let melody = [57.0, 60.0, 64.0, 69.0, 52.0, 45.0, 76.0, 31.0];
    let names = ["A3", "C4", "E4", "A4", "E3", "A2", "E5", "G1"];
    let mut sound = silence(RATE, 0.3 + 0.8 * melody.len() as f64);
    for (i, key) in melody.iter().enumerate() {
        let pluck = Pluck {
            ring: 0.25,
            ..string(*key)
        };
        pluck.play(&mut sound, RATE, 0.3 + 0.8 * i as f64);
    }
    let mut right = 0;
    play(&mut Tuner::new(config), sound, |now, reading| {
        let (index, since) = (((now - 0.3) / 0.8).floor(), (now - 0.3) % 0.8);
        if index >= 0.0 && (0.2..0.6).contains(&since) {
            assert_eq!(reading.note.to_string(), names[index as usize], "at {now}");
            right += 1;
        }
    });
    assert!(right > 150);
}
