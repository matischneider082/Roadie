//! Whoever plays every note that is shown reaches 100 %, on every screen and every instrument.
use rh_model::{Action, Template};
use rh_practice::{Chart, Cue, Fit, Judge, Reach, Settings, Song};
use rh_session::Session;

const GUITAR: [u8; 6] = [64, 59, 55, 50, 45, 40];
/// What the browser app draws, from an upright phone to a wide window, and the typed rows.
const SPANS: [u8; 4] = [13, 17, 25, 37];

fn keys(count: u8) -> Reach {
    Reach::Keys {
        count,
        low: None,
        only: true,
    }
}
fn neck(frets: u8) -> Reach {
    Reach::Neck {
        open: GUITAR,
        frets,
    }
}
fn part(keys: &[u8]) -> Vec<Cue> {
    keys.iter()
        .enumerate()
        .map(|(i, &key)| Cue {
            time: i as f64 * 0.5,
            duration: 0.4,
            keys: vec![key],
        })
        .collect()
}
fn chart(notes: &[Cue]) -> Chart {
    Chart {
        cues: notes
            .iter()
            .map(|cue| Cue {
                time: cue.time + 2.0,
                ..cue.clone()
            })
            .collect(),
        count_in: 2.0,
        bar: 2.0,
        duration: 200.0,
        first: 1,
        level: 3,
    }
}
fn slow_soul() -> Song {
    let mut session = Session::new();
    session.dispatch(Action::NewProject {
        template: Template::SlowSoul,
    });
    Song::from_project(&session.view().project).unwrap()
}
fn is_within(key: u8, reach: Reach, low: u8) -> bool {
    match reach {
        Reach::Keys { count, .. } => (low..low + count).contains(&key),
        Reach::Neck { open, frets } => open.iter().any(|&o| (o..=o + frets).contains(&key)),
    }
}

/// The bass of Roadie's own example: A1 to G#2.
const BASS: [u8; 8] = [38, 40, 37, 44, 35, 39, 42, 33];

#[test]
fn the_keys_begin_where_they_hold_the_most_notes_of_the_whole_part() {
    for count in [25, 37] {
        let fit = Fit::new(&part(&BASS), 3, keys(count));
        assert_eq!((fit.low, fit.octaves, fit.folded), (24, 0, false));
        assert!(BASS.iter().all(|&key| fit.key(key) == key));
    }
    // C4 to E4 is in the middle of three octaves from C3, not at the edge of those from C4.
    assert_eq!(Fit::new(&part(&[60, 62, 64]), 3, keys(37)).low, 48);
    // The part decides, not its first note.
    let leap = part(&[72, 48, 50, 52, 53, 55]);
    assert_eq!(Fit::new(&leap, 3, keys(13)).low, 48);
}

#[test]
fn notes_beside_the_keys_come_in_by_octaves() {
    let fit = Fit::new(&part(&BASS), 3, keys(13));
    assert_eq!((fit.low, fit.octaves, fit.folded), (36, 0, true));
    assert_eq!((fit.key(33), fit.key(35), fit.key(44)), (45, 47, 44));
    let high = Fit::new(&part(&[50, 52, 53, 77]), 3, keys(13));
    assert_eq!((high.low, high.key(77)), (48, 53));
}

#[test]
fn a_player_who_moves_the_keys_gets_the_notes_there() {
    let reach = |low| Reach::Keys {
        count: 25,
        low: Some(low),
        only: true,
    };
    let fit = Fit::new(&part(&BASS), 3, reach(60));
    assert_eq!(fit.low, 60);
    assert!(BASS
        .iter()
        .all(|&key| is_within(fit.key(key), reach(60), 60)));
    assert_eq!(Fit::new(&part(&BASS), 3, reach(24)).key(33), 33);
}

#[test]
fn a_keyboard_of_ones_own_gets_the_notes_as_they_are() {
    let fit = Fit::new(
        &part(&BASS),
        3,
        Reach::Keys {
            count: 13,
            low: None,
            only: false,
        },
    );
    assert_eq!((fit.low, fit.folded), (36, false));
    assert!(BASS.iter().all(|&key| fit.key(key) == key));
}

#[test]
fn a_bass_goes_to_a_guitar_as_a_whole() {
    for frets in [5, 12, 19] {
        let fit = Fit::new(&part(&BASS), 3, neck(frets));
        assert_eq!((fit.octaves, fit.folded), (1, false), "{frets} frets");
        assert!(BASS.iter().all(|&key| fit.key(key) == key + 12));
    }
}

#[test]
fn single_notes_beside_the_neck_do_not_move_the_whole_part() {
    let melody = part(&[52, 55, 57, 59, 60, 38, 57, 55]);
    let fit = Fit::new(&melody, 3, neck(19));
    assert_eq!((fit.octaves, fit.folded), (0, true));
    assert_eq!((fit.key(38), fit.key(52), fit.key(60)), (50, 52, 60));
    // With the low string a tone down, it is there.
    let drop = Reach::Neck {
        open: [64, 59, 55, 50, 45, 38],
        frets: 19,
    };
    assert!(!Fit::new(&melody, 3, drop).folded);
}

#[test]
fn a_short_neck_can_have_a_gap_between_two_strings() {
    let open = [64, 59, 55, 50, 45, 38];
    let reach = Reach::Neck { open, frets: 5 };
    let fit = Fit::new(&part(&[38, 40, 43, 44, 45, 47]), 3, reach);
    assert!(is_within(fit.key(44), reach, 0));
    assert_eq!((fit.key(43), fit.key(45)), (43, 45));
}

#[test]
fn only_what_the_level_asks_for_decides() {
    // The main note of each chord is high, and what lies under it wide away.
    let chords: Vec<Cue> = [(36, 72), (38, 74), (40, 76)]
        .iter()
        .map(|&(low, high)| Cue {
            time: 0.0,
            duration: 1.0,
            keys: vec![low, high],
        })
        .collect();
    let fit = Fit::new(&chords, 1, keys(13));
    assert_eq!((fit.low, fit.folded), (72, false));
}

#[test]
fn two_notes_that_meet_are_one() {
    let notes = [Cue {
        time: 0.0,
        duration: 1.0,
        keys: vec![36, 48, 55],
    }];
    let mut judge = Judge::new(chart(&notes));
    let fit = Fit::new(
        &notes,
        3,
        Reach::Keys {
            count: 12,
            low: Some(48),
            only: true,
        },
    );
    judge.fit(&fit);
    assert_eq!(judge.chart.cues[0].keys, [48, 55]);
    judge.hit(2.0, 55);
    judge.hit(2.0, 48);
    let p = judge.advance(2.1);
    assert_eq!((p.hits, p.total, p.streak, p.accuracy), (2, 2, 1, 100));
}

#[test]
fn another_instrument_in_the_middle_of_a_run_changes_only_what_is_still_to_come() {
    let notes = part(&BASS);
    let mut judge = Judge::new(chart(&notes));
    judge.fit(&Fit::new(&notes, 3, keys(37)));
    judge.hit(2.0, 38);
    judge.advance(2.9);
    judge.fit(&Fit::new(&notes, 3, neck(19)));
    assert_eq!(judge.chart.cues[0].keys, [38]);
    assert_eq!(judge.chart.cues[1].keys, [40]);
    assert_eq!(judge.chart.cues[2].keys, [49]);
    // And back again, from the notes as they were written.
    judge.fit(&Fit::new(&notes, 3, keys(37)));
    assert_eq!(judge.chart.cues[2].keys, [37]);
    let p = judge.advance(3.0);
    assert_eq!((p.hits, p.total), (1, 8));
}

#[test]
fn whoever_plays_what_is_shown_reaches_every_note_of_the_example() {
    let song = slow_soul();
    for part in 0..song.parts.len() {
        for level in 0..=3 {
            let chart = song
                .chart(&Settings {
                    part,
                    level,
                    ..Settings::default()
                })
                .unwrap();
            let notes = &song.parts[part].notes;
            let necks = [5, 9, 12, 17, 19].map(neck);
            for reach in SPANS.map(keys).into_iter().chain(necks) {
                let fit = Fit::new(notes, level, reach);
                let mut judge = Judge::new(chart.clone());
                judge.fit(&fit);
                for cue in judge.chart.cues.clone() {
                    if level == 0 {
                        judge.hit(cue.time, 60);
                    }
                    for key in cue.keys {
                        assert!(
                            is_within(key, reach, fit.low),
                            "{key} of part {part} is not on {reach:?} from {}",
                            fit.low
                        );
                        judge.hit(cue.time, key);
                    }
                    judge.advance(cue.time);
                }
                let p = judge.advance(chart.duration);
                assert_eq!((p.accuracy, p.hits), (100, p.total));
            }
        }
    }
}

#[test]
fn every_part_there_can_be_ends_up_within_reach() {
    let mut seed = 7u32;
    let mut random = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % below
    };
    for _ in 0..400 {
        let bottom = random(110);
        let width = 1 + random(127 - bottom);
        let many = 1 + random(40);
        let notes: Vec<u8> = (0..many)
            .map(|_| (bottom + random(width + 1)) as u8)
            .collect();
        for reach in SPANS.map(keys).into_iter().chain([5, 12, 19].map(neck)) {
            let fit = Fit::new(&part(&notes), 3, reach);
            for &key in &notes {
                assert!(is_within(fit.key(key), reach, fit.low), "{key} {reach:?}");
                assert_eq!(fit.key(key) % 12, key % 12, "only by octaves");
            }
        }
    }
}

#[test]
fn nonsense_does_no_harm() {
    for reach in [
        Reach::Keys {
            count: 0,
            low: Some(255),
            only: true,
        },
        Reach::Neck {
            open: [255; 6],
            frets: 255,
        },
        Reach::Neck {
            open: [0; 6],
            frets: 0,
        },
    ] {
        let fit = Fit::new(&part(&[0, 127, 200]), 9, reach);
        assert!(fit.key(127) <= 127 && fit.key(0) <= 127 && fit.key(200) <= 200);
        Fit::new(&[], 0, reach);
    }
}
