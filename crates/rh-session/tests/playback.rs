//! What the engine is given to play: loops, quantizing, transposing, muting.

mod common;

use common::*;
use rh_model::*;

/// One region on the first track holding these `(start, len, key)` notes.
fn song(len: Tick, notes: &[(Tick, Tick, u8)]) -> (Player, RegionId) {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    p.act(Action::AddRegion {
        track,
        start: 0,
        len,
    });
    let region = p.regions()[0].id;
    for &(start, len, key) in notes {
        p.act(Action::AddNote {
            region,
            note: new_note(start, len, key),
        });
    }
    (p, region)
}

fn quantized(notes: &[(Tick, Tick, u8)], quantize: Quantize) -> Vec<(Tick, Tick, u8)> {
    let (mut p, region) = song(BAR, notes);
    p.act(Action::QuantizeRegion { region, quantize });
    assert_eq!(p.notes(), notes, "the recording itself is never changed");
    played(&p.s, p.armed())
}

#[test]
fn loops_repeat_and_the_last_repeat_may_be_partial() {
    let (mut p, region) = song(BAR, &[(0, 480, 60), (2880, 480, 64)]);
    p.act(Action::ResizeRegion {
        region,
        len: 2 * BAR + 1000,
    });
    let expected = [
        (0, 480, 60),
        (2880, 3360, 64),
        (BAR, BAR + 480, 60),
        (BAR + 2880, BAR + 3360, 64),
        (2 * BAR, 2 * BAR + 480, 60),
    ];
    assert_eq!(played(&p.s, p.armed()), expected);
}

#[test]
fn notes_stop_at_the_end_of_their_repeat_and_of_the_region() {
    let (mut p, region) = song(BAR, &[(2880, 5000, 60)]);
    assert_eq!(played(&p.s, p.armed()), [(2880, BAR, 60)]);
    p.act(Action::ResizeRegion {
        region,
        len: 2 * BAR - 200,
    });
    let expected = [(2880, BAR, 60), (BAR + 2880, 2 * BAR - 200, 60)];
    assert_eq!(played(&p.s, p.armed()), expected);
}

#[test]
fn shrinking_hides_and_growing_brings_back() {
    let (mut p, region) = song(BAR, &[(0, 480, 60), (2880, 480, 64)]);
    p.act(Action::ResizeRegion { region, len: 1920 });
    p.act(Action::EndGesture);
    assert_eq!(played(&p.s, p.armed()).len(), 1);
    p.act(Action::ResizeRegion { region, len: BAR });
    assert_eq!(played(&p.s, p.armed()).len(), 2);
}

#[test]
fn quantize_moves_by_its_strength_and_keeps_lengths() {
    let notes = [(30, 700, 60), (940, 333, 62), (2000, 50, 64)];
    let full = Quantize {
        grid: 480,
        strength: 1.0,
        swing: 0.0,
    };
    assert_eq!(
        quantized(&notes, full),
        [(0, 700, 60), (960, 1293, 62), (1920, 1970, 64)]
    );
    let half = Quantize {
        strength: 0.5,
        ..full
    };
    assert_eq!(
        quantized(&notes, half),
        [(15, 715, 60), (950, 1283, 62), (1960, 2010, 64)]
    );
    let none = Quantize {
        strength: 0.0,
        ..full
    };
    assert_eq!(
        quantized(&notes, none),
        [(30, 730, 60), (940, 1273, 62), (2000, 2050, 64)]
    );
}

#[test]
fn swing_and_triplets() {
    let sixteenths = [(0, 100, 60), (230, 100, 61), (500, 100, 62), (740, 100, 63)];
    let swung = Quantize {
        grid: 240,
        strength: 1.0,
        swing: 1.0,
    };
    let starts = |notes: Vec<(Tick, Tick, u8)>| notes.iter().map(|n| n.0).collect::<Vec<_>>();
    assert_eq!(starts(quantized(&sixteenths, swung)), [0, 320, 480, 800]);
    let half = Quantize {
        swing: 0.5,
        ..swung
    };
    assert_eq!(starts(quantized(&sixteenths, half)), [0, 280, 480, 760]);
    let triplets = [
        (10, 100, 60),
        (300, 100, 61),
        (660, 100, 62),
        (950, 100, 63),
    ];
    let grid = Quantize {
        grid: 320,
        strength: 1.0,
        swing: 0.0,
    };
    assert_eq!(starts(quantized(&triplets, grid)), [0, 320, 640, 960]);
}

#[test]
fn a_strummed_chord_moves_together() {
    // The strum straddles the middle between two grid lines.
    let strum = [
        (100, 900, 40),
        (115, 900, 47),
        (130, 900, 52),
        (145, 900, 56),
    ];
    let half = Quantize {
        grid: 240,
        strength: 0.5,
        swing: 0.0,
    };
    let starts: Vec<_> = quantized(&strum, half).iter().map(|n| n.0).collect();
    assert!(starts.is_sorted() && starts[3] < 120, "{starts:?}");
    assert!(
        (starts[3] - starts[0] - 22).abs() <= 1,
        "half the strum is left: {starts:?}"
    );
    let full = Quantize {
        strength: 1.0,
        ..half
    };
    assert!(quantized(&strum, full).iter().all(|n| n.0 == 0));
}

#[test]
fn quantizing_never_loses_a_note_at_the_end() {
    let grid = Quantize {
        grid: 960,
        strength: 1.0,
        swing: 0.0,
    };
    let notes = [(BAR - 100, 100, 60)];
    assert_eq!(quantized(&notes, grid), [(BAR - 100, BAR, 60)]);
    // In a loop there is a next downbeat to go to.
    let (mut p, region) = song(BAR, &[(BAR - 100, 400, 60)]);
    p.act(Action::ResizeRegion {
        region,
        len: 2 * BAR,
    });
    p.act(Action::QuantizeRegion {
        region,
        quantize: grid,
    });
    let notes = played(&p.s, p.armed());
    assert_eq!(notes, [(BAR, BAR + 400, 60), (2 * BAR - 100, 2 * BAR, 60)]);
}

#[test]
fn transpose_and_mute() {
    let (mut p, region) = song(BAR, &[(0, 480, 60), (960, 480, 120)]);
    p.act(Action::TransposeRegion {
        region,
        semitones: 12,
    });
    let keys: Vec<_> = played(&p.s, p.armed()).iter().map(|n| n.2).collect();
    assert_eq!(keys, [72, 127]);
    let cmds = p.act(Action::MuteRegion {
        region,
        muted: true,
    });
    assert!(matches!(&cmds[..], [EngineCmd::SetEvents { events, .. }] if events.is_empty()));
}

#[test]
fn splitting_a_loop_changes_nothing_you_can_hear() {
    let notes = [(0, 480, 60), (1000, 700, 62), (2880, 900, 64)];
    for at in [
        500,
        960,
        1920,
        BAR,
        BAR + 800,
        BAR + 1920,
        BAR + 1200,
        3 * BAR + 100,
    ] {
        let (mut p, region) = song(BAR, &notes);
        p.act(Action::ResizeRegion {
            region,
            len: 3 * BAR + 1920,
        });
        let before = played(&p.s, p.armed());
        p.act(Action::SplitRegion { region, at });
        assert_eq!(p.regions().len(), 2);
        let after = played(&p.s, p.armed());
        // A note under the knife stops there.
        let expected: Vec<_> = before
            .iter()
            .map(|&(a, b, k)| {
                if a < at && b > at {
                    (a, at, k)
                } else {
                    (a, b, k)
                }
            })
            .collect();
        assert_eq!(after, expected, "split at {at}");
    }
}

#[test]
fn a_loop_split_between_notes_is_still_a_loop() {
    let (mut p, region) = song(BAR, &[(0, 480, 60), (1920, 480, 64)]);
    p.act(Action::ResizeRegion {
        region,
        len: 4 * BAR,
    });
    p.act(Action::SplitRegion {
        region,
        at: BAR + 1920,
    });
    let right = p.regions()[1].clone();
    assert_eq!(right.content_len, BAR);
    p.act(Action::ResizeRegion {
        region: right.id,
        len: 4 * BAR,
    });
    let notes = played(&p.s, p.armed());
    assert!(
        notes
            .iter()
            .enumerate()
            .all(|(i, n)| n.0 == i as Tick * 1920),
        "{notes:?}"
    );
}

#[test]
fn five_thousand_notes_compile_in_no_time() {
    let mut rng = Rng(5);
    let mut p = Player::new(Template::Empty);
    let mut project = p.project().clone();
    let patch = rh_session::catalog().patches[0].clone();
    let mut id = 0;
    let mut next = || {
        id += 1;
        id
    };
    for t in 0..8 {
        let mut region = Region {
            id: next(),
            start: 0,
            len: 200 * BAR,
            content_len: 200 * BAR,
            name: "long".into(),
            muted: false,
            quantize: Quantize {
                grid: 240,
                strength: 0.8,
                swing: 0.3,
            },
            transpose: 2,
            notes: vec![],
        };
        for i in 0..625 {
            let wobble = |i: Tick| Point {
                at: i * 60,
                value: rng.unit(),
            };
            region.notes.push(Note {
                id: next(),
                start: i * 1200,
                len: 900,
                key: 60,
                vel: 90,
                string: 1,
                bends: if t < 4 {
                    (0..8).map(wobble).collect()
                } else {
                    vec![]
                },
                expr: vec![],
            });
        }
        let regions = vec![region];
        let name = format!("Track {t}");
        project.tracks.push(Track {
            id: next(),
            name,
            patch: patch.clone(),
            mix: Mix::default(),
            regions,
        });
    }
    project.next_id = next();
    p.act(Action::LoadProject {
        json: serde_json::to_string(&project).unwrap(),
    });
    assert_eq!(p.project().tracks.len(), 8);

    let started = std::time::Instant::now();
    let rounds = 20;
    for _ in 0..rounds {
        assert_eq!(p.s.full_sync().len(), 1);
    }
    let all = started.elapsed() / rounds;
    let region = p.regions()[0].id;
    let started = std::time::Instant::now();
    for i in 0..rounds {
        let cmds = p.s.dispatch(Action::TransposeRegion {
            region,
            semitones: i as i8,
        });
        assert_eq!(cmds.len(), 1);
    }
    let edit = started.elapsed() / rounds;
    let events: usize = loaded(&p.s).tracks.iter().map(|t| t.events.len()).sum();
    println!("{events} events: whole song {all:?}, one edit {edit:?}");
    // Generous, so that a busy machine does not fail the test.
    assert!(
        all.as_millis() < 60 && edit.as_millis() < 60,
        "{all:?} {edit:?}"
    );
}

/// What the audio thread needs of its time, 60 times a second, and what is said about it.
#[test]
fn a_song_that_is_too_much_is_mentioned_once() {
    let mut p = Player::new(Template::SlowSoul);
    let hear = |p: &mut Player, load: f32, times: usize| {
        for _ in 0..times {
            p.s.on_status(&EngineStatus {
                load,
                ..Default::default()
            });
        }
        p.notice().to_owned()
    };
    // Busy is fine, and so is a moment of trouble, again and again.
    assert_eq!(hear(&mut p, 0.85, 600), "");
    for _ in 0..20 {
        assert_eq!(hear(&mut p, 1.0, 5), "");
        assert_eq!(hear(&mut p, 0.6, 30), "");
    }
    // Something else is being said, and is not talked over.
    p.act(Action::Capture);
    let other = p.notice().to_owned();
    assert_eq!(hear(&mut p, 1.0, 100), other);
    p.act(Action::EndGesture);
    let said = hear(&mut p, 1.0, 1);
    assert!(said.contains("pedals") && said.ends_with('.'), "{said}");
    p.act(Action::EndGesture);
    assert_eq!(hear(&mut p, 1.0, 1000), "", "once is enough");
    // Another song is another matter. Half of the time is too much as well.
    p.act(Action::NewProject {
        template: Template::SlowSoul,
    });
    let mut said = String::new();
    for _ in 0..30 {
        hear(&mut p, 1.0, 5);
        said = hear(&mut p, 0.7, 5);
    }
    assert!(said.contains("pedals"));
}
