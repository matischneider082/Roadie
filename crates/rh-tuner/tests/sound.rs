//! How exact [`PitchFinder`] is, and what cannot fool it. Run with `--nocapture` for the tables.

mod common;

use common::*;
use rh_tuner::{hz_of, Heard, PitchFinder};

const RATES: [f64; 2] = [44_100.0, 48_000.0];
/// When the string is plucked.
const START: f64 = 0.3;

struct Result {
    /// Seconds after the pluck of the first pitch.
    first: f64,
    /// Seconds after the pluck from which on every pitch is within a cent.
    settled: f64,
    /// Largest error later than 0.3 s after the pluck, in cents.
    worst: f64,
    average: f64,
}

/// Compare with the truth. A pitch describes the middle of the sound it was taken from.
fn judge(heard: &[(f64, Heard)], pluck: &Pluck) -> Result {
    let window = (26.0 / pluck.hz).clamp(0.16, 0.34);
    let mut result = Result {
        first: f64::NAN,
        settled: 0.0,
        worst: 0.0,
        average: 0.0,
    };
    let mut count = 0.0;
    for (time, heard) in heard.iter().filter(|(t, h)| *t > START && h.hz > 0.0) {
        let since = time - START;
        let middle = since - 0.5 * window.min(since);
        let error = cents(f64::from(heard.hz), pluck.hz) - pluck.sharp(middle);
        if result.first.is_nan() {
            result.first = since;
        }
        if error.abs() > 1.0 {
            result.settled = since;
        }
        if since > 0.3 {
            result.worst = result.worst.max(error.abs());
            result.average += error;
            count += 1.0;
        }
    }
    result.average /= f64::max(count, 1.0);
    assert!(count > 0.0, "nothing heard at {} Hz", pluck.hz);
    result
}

fn try_pluck(pluck: &Pluck, room: Room, rate: f64, secs: f64) -> Result {
    let mut sound = silence(rate, START + secs);
    pluck.play(&mut sound, rate, START);
    room.play(&mut sound, rate);
    judge(
        &listen(&mut PitchFinder::new(rate as f32), &sound, rate),
        pluck,
    )
}

fn print_header(title: &str) {
    println!("\n{title}");
    println!("  sound                       rate  first ms  within 1 c ms  worst c  mean c");
}

fn print_row(name: &str, rate: f64, r: &Result) {
    println!(
        "  {name:<26} {rate:>6}  {:>8.0}  {:>13.0}  {:>7.2}  {:>6.2}",
        r.first * 1e3,
        r.settled * 1e3,
        r.worst,
        r.average
    );
}

#[test]
fn steady_tones_are_exact_from_27_to_1500_hz() {
    print_header("Steady tones, three partials");
    for rate in RATES {
        for hz in [
            27.5, 30.87, 41.2, 55.0, 61.0, 82.41, 97.3, 110.0, 146.83, 196.0, 246.94, 329.63,
            440.0, 660.0, 987.77, 1318.5, 1490.0,
        ] {
            let mut sound = silence(rate, START + 1.5);
            for (i, out) in sound[(START * rate) as usize..].iter_mut().enumerate() {
                let turn = std::f64::consts::TAU * hz * i as f64 / rate;
                *out = 0.1 * (turn.sin() + 0.5 * (2.0 * turn).sin() + 0.3 * (3.0 * turn).sin());
            }
            let pluck = Pluck::at(hz);
            let heard = listen(&mut PitchFinder::new(rate as f32), &sound, rate);
            let result = judge(&heard, &pluck);
            print_row(&format!("{hz} Hz"), rate, &result);
            assert!(result.worst < 0.3, "{hz} Hz at {rate}: {}", result.worst);
        }
    }
}

/// Open strings with the stiffness of common sets. The wound ones are stiffer than they look.
fn strings() -> Vec<(&'static str, Pluck)> {
    let string = |name, key: f64, stiffness, ring| {
        let pluck = Pluck {
            hz: hz_of(key),
            stiffness,
            ring,
            ..Pluck::default()
        };
        (name, pluck)
    };
    vec![
        string("bass B0", 23.0, 2.5e-4, 5.0),
        string("bass E1", 28.0, 1.6e-4, 5.0),
        string("bass G2", 43.0, 6e-5, 3.0),
        string("drop C2", 36.0, 2.2e-4, 3.0),
        string("low E2", 40.0, 1.5e-4, 3.0),
        string("A2", 45.0, 1e-4, 2.5),
        string("D3", 50.0, 7e-5, 2.0),
        string("G3 wound", 55.0, 5e-5, 1.8),
        string("G3 plain", 55.0, 2.5e-4, 1.8),
        string("B3", 59.0, 1.2e-4, 1.5),
        string("high E4", 64.0, 4e-5, 1.2),
        string("nylon E4", 64.0, 1e-5, 0.6),
        string("E5 fretted", 76.0, 1.5e-4, 0.6),
    ]
}

#[test]
fn dying_strings_are_within_a_cent() {
    print_header("Plucked strings, detuned by 23 cents, in a quiet room");
    let room = Room {
        hiss: 0.0006,
        ..Room::default()
    };
    for rate in RATES {
        for (name, pluck) in strings() {
            let pluck = Pluck {
                hz: pluck.hz * (23.0f64 / 1200.0).exp2(),
                ..pluck
            };
            let result = try_pluck(&pluck, room, rate, 2.0);
            print_row(name, rate, &result);
            assert!(result.worst < 1.0, "{name} at {rate}: {}", result.worst);
            assert!(result.settled < 0.3, "{name} at {rate}: {}", result.settled);
            let soon = 0.085 + 2.0 / pluck.hz;
            assert!(result.first < soon, "{name} at {rate}: {}", result.first);
        }
    }
}

#[test]
fn a_gliding_pitch_is_followed() {
    print_header("Plucked strings that start 18 cents sharp");
    for rate in RATES {
        for (name, pluck) in strings() {
            let pluck = Pluck {
                glide: (18.0, 0.5),
                ..pluck
            };
            let result = try_pluck(&pluck, Room::default(), rate, 2.0);
            print_row(name, rate, &result);
            assert!(result.worst < 1.5, "{name} at {rate}: {}", result.worst);
        }
    }
}

#[test]
fn hum_and_noise_hardly_matter() {
    print_header("Plucked strings in a noisy room (hum 26 dB, noise 25 dB below)");
    for (rate, mains) in [(44_100.0, 50.0), (48_000.0, 60.0)] {
        let room = Room {
            hiss: 0.006,
            hum: 0.007,
            mains,
        };
        for (name, pluck) in strings() {
            let result = try_pluck(&pluck, room, rate, 1.0);
            print_row(name, rate, &result);
            assert!(result.worst < 1.5, "{name} at {rate}: {}", result.worst);
        }
    }
}

#[test]
fn the_octave_is_never_wrong() {
    print_header("Traps for the octave");
    let traps: [(&str, f64, &[f64]); 7] = [
        ("no fundamental", 82.41, &[0.0]),
        ("faint fundamental", 82.41, &[0.03]),
        ("small microphone, bass", 41.2, &[0.0, 0.05, 0.4]),
        (
            "second partial rules",
            82.41,
            &[0.12, 3.0, 0.15, 1.5, 0.15, 1.0, 0.15],
        ),
        (
            "second partial rules, D",
            146.83,
            &[0.12, 3.0, 0.15, 1.5, 0.15, 1.0, 0.15],
        ),
        (
            "third partial rules",
            110.0,
            &[0.2, 0.2, 4.0, 0.2, 0.2, 1.5, 0.2, 0.2],
        ),
        (
            "odd partials only",
            98.0,
            &[1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0],
        ),
    ];
    for rate in RATES {
        for (name, hz, shape) in traps {
            let pluck = Pluck {
                hz,
                shape: shape.to_vec(),
                ..Pluck::default()
            };
            let result = try_pluck(&pluck, Room::default(), rate, 1.0);
            print_row(name, rate, &result);
            assert!(result.worst < 1.0, "{name} at {rate}: {}", result.worst);
        }
    }
}

#[test]
fn hammered_notes_are_noticed_without_a_pluck() {
    // The pitch jumps while the string rings on: up a semitone, two, three, and back.
    let rate = 48_000.0;
    for base in [45.0, 64.0, 80.0] {
        let steps = [0.0, 1.0, -1.0, 2.0, 0.0, 3.0, 1.0, -2.0];
        let mut sound = silence(rate, 0.3 + 0.4 * steps.len() as f64);
        let mut turn = 0.0;
        for (i, out) in sound.iter_mut().enumerate().skip((0.3 * rate) as usize) {
            let step = ((i as f64 / rate - 0.3) / 0.4) as usize;
            turn += hz_of(base + steps[step.min(7)]) / rate;
            let angle = std::f64::consts::TAU * turn;
            *out = 0.1 * (angle.sin() + 0.4 * (2.0 * angle).sin() + 0.2 * (3.0 * angle).sin());
        }
        for (time, h) in listen(&mut PitchFinder::new(rate as f32), &sound, rate) {
            let step = ((time - 0.3) / 0.4).floor();
            let since = time - 0.3 - 0.4 * step;
            if (0.0..8.0).contains(&step) && since > 0.3 && since < 0.39 {
                let error = cents(f64::from(h.hz), hz_of(base + steps[step as usize]));
                assert!(
                    error.abs() < 2.0,
                    "base {base}, step {step} at {since}: {error}"
                );
            }
        }
    }
}

#[test]
fn an_empty_room_has_no_pitch() {
    let rate = 48_000.0;
    let rooms = [
        ("nothing", Room::default()),
        (
            "noise",
            Room {
                hiss: 0.02,
                ..Room::default()
            },
        ),
        (
            "hum",
            Room {
                hum: 0.01,
                mains: 50.0,
                ..Room::default()
            },
        ),
        (
            "hum",
            Room {
                hum: 0.01,
                mains: 60.0,
                ..Room::default()
            },
        ),
        (
            "both",
            Room {
                hiss: 0.004,
                hum: 0.01,
                mains: 60.0,
            },
        ),
    ];
    for (name, room) in rooms {
        let mut sound = silence(rate, 5.0);
        room.play(&mut sound, rate);
        let heard = listen(&mut PitchFinder::new(rate as f32), &sound, rate);
        let pitches = heard.iter().filter(|(_, h)| h.hz > 0.0).count();
        assert!(
            pitches * 100 <= heard.len(),
            "{name}: {pitches} of {}",
            heard.len()
        );
    }
}

#[test]
fn the_string_plucked_last_is_heard_over_the_others() {
    print_header("One open string after the other, none of them damped");
    for rate in RATES {
        for order in [[40, 45, 50, 55, 59, 64], [64, 59, 55, 50, 45, 40]] {
            let step = 1.2;
            let mut sound = silence(rate, START + step * 6.0);
            let strings = order.map(|key| Pluck {
                hz: hz_of(f64::from(key)) * 1.003,
                ring: 3.0,
                ..Pluck::default()
            });
            for (i, pluck) in strings.iter().enumerate() {
                pluck.play(&mut sound, rate, START + step * i as f64);
            }
            let heard = listen(&mut PitchFinder::new(rate as f32), &sound, rate);
            for (i, pluck) in strings.iter().enumerate() {
                let start = START + step * i as f64;
                let part = heard
                    .iter()
                    .filter(|(t, _)| (start..start + step - 0.02).contains(t));
                let errors: Vec<(f64, f64)> = part
                    .filter(|(_, h)| h.hz > 0.0)
                    .map(|(t, h)| (t - start, cents(f64::from(h.hz), pluck.hz)))
                    .collect();
                let right = errors.iter().find(|(t, e)| *t > 0.012 && e.abs() < 5.0);
                let settled = errors
                    .iter()
                    .filter(|(_, e)| e.abs() > 3.0)
                    .map(|(t, _)| *t);
                let result = Result {
                    first: right.map_or(f64::NAN, |(t, _)| *t),
                    settled: settled.fold(0.0, f64::max),
                    worst: errors
                        .iter()
                        .filter(|(t, _)| *t > 0.3)
                        .fold(0.0, |w, (_, e)| w.max(e.abs())),
                    average: 0.0,
                };
                print_row(
                    &format!(
                        "{} after {}",
                        order[i],
                        if i > 0 { order[i - 1] } else { 0 }
                    ),
                    rate,
                    &result,
                );
                assert!(
                    result.first < 0.2,
                    "{} at {rate}: {}",
                    order[i],
                    result.first
                );
                assert!(
                    result.worst < 3.0,
                    "{} at {rate}: {}",
                    order[i],
                    result.worst
                );
            }
        }
    }
}

#[test]
fn the_same_string_can_be_plucked_again_and_again() {
    let rate = 48_000.0;
    let pluck = Pluck {
        hz: 82.0,
        ring: 3.0,
        ..Pluck::default()
    };
    let mut sound = silence(rate, 4.0);
    for i in 0..5 {
        pluck.play(&mut sound, rate, 0.3 + 0.7 * i as f64);
    }
    let heard = listen(&mut PitchFinder::new(rate as f32), &sound, rate);
    let mut good = 0;
    for (time, h) in heard.iter().filter(|(t, h)| *t > 0.3 && h.hz > 0.0) {
        let error = cents(f64::from(h.hz), pluck.hz);
        assert!(error.abs() < 60.0, "{error} at {time}");
        good += usize::from(error.abs() < 2.0);
    }
    let all = heard.iter().filter(|(t, _)| *t > 0.3).count();
    assert!(good * 10 >= all * 8, "{good} of {all}");
}
