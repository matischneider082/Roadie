use super::super::{parse, ToolCall};
use super::*;
use rh_session::Session;

/// A song in 4/4 with regions of `(start, len, content notes)` on its first track.
fn song(tempo: f32, regions: &[(Tick, Tick, &[NewNote])]) -> Session {
    let mut s = Session::new();
    s.dispatch(Action::SetTempo { bpm: tempo });
    let track = s.view().armed.unwrap();
    for (start, len, notes) in regions {
        let (start, len) = (*start, *len);
        s.dispatch(Action::AddRegion { track, start, len });
        let all = &s.view().project.tracks[0].regions;
        let region = all.iter().find(|r| r.start == start).unwrap().id;
        for note in *notes {
            s.dispatch(Action::AddNote {
                region,
                note: *note,
            });
        }
    }
    s
}

fn note(start: Tick, len: Tick, key: u8, vel: u8) -> NewNote {
    NewNote {
        start,
        len,
        key,
        vel,
        string: 0,
    }
}

const BAR: Tick = PPQ * 4;

fn read(s: &Session, args: Value) -> Value {
    let ToolCall::ReadNotes { bars, grid, .. } = parse("read_notes", &args).unwrap() else {
        panic!()
    };
    let p = &s.view().project;
    describe_notes(&p.tracks[0], Clock::of(p), bars, grid)
}

/// Carry out `tidy_timing` and say what the model hears about it.
fn tidy(s: &mut Session, args: Value) -> String {
    let ToolCall::TidyTiming { how, .. } = parse("tidy_timing", &args).unwrap() else {
        panic!()
    };
    let p = s.view().project.clone();
    let clock = Clock::of(&p);
    s.dispatch(how.action(p.tracks[0].id, clock));
    how.outcome(&p.tracks[0], &s.view().project.tracks[0], clock)
}

#[test]
fn a_model_reads_what_a_musician_would_say() {
    // At 120 bpm a beat is half a second, so 96 ticks are 50 ms.
    let s = song(
        120.0,
        &[(
            0,
            2 * BAR,
            &[
                // A7m chord strummed 50 ms late, then D9 a little early, and a touch.
                note(96, 1800, 45, 70),
                note(110, 1800, 60, 64),
                note(120, 1800, 64, 66),
                note(130, 1800, 67, 72),
                note(1900, 960, 50, 80),
                note(1902, 960, 60, 80),
                note(1904, 960, 64, 80),
                note(1906, 960, 66, 80),
                note(2500, 40, 88, 9),
                // A melody in bar 2 whose first note comes before the bar line.
                note(BAR - 20, 480, 72, 90),
                note(BAR + 1280, 300, 76, 90),
            ],
        )],
    );
    let told = read(&s, json!({}));
    assert_eq!(told["columns"][2], "ms");
    let bars = told["bars"].as_array().unwrap();
    assert_eq!(bars.len(), 2);
    assert_eq!(bars[0]["chords"], "Am7 on 1, D9 on 3");
    let first = &bars[0]["notes"][0];
    assert_eq!(
        first.as_array().unwrap()[1..],
        [
            json!(1.0),
            json!(50),
            json!("A2"),
            json!(45),
            json!(1.88),
            json!(70)
        ]
    );
    // A chord belongs to one beat, however long it is strummed.
    assert_eq!(bars[0]["notes"][3][1], 1.0);
    assert_eq!(bars[0]["notes"][3][2], 68);
    // An early note belongs to the bar it was meant for.
    assert_eq!(bars[1]["bar"], 2);
    let early = &bars[1]["notes"][0];
    assert_eq!(
        (&early[1], &early[2], &early[3]),
        (&json!(1.0), &json!(-10), &json!("C5"))
    );
    assert_eq!(told["touches"], json!([bars[0]["notes"][8][0]]));
    assert!(told.get("next").is_none());
    assert_eq!(told["lastBar"], 2);
    // On another grid the same note is meant for another place.
    let told = read(&s, json!({"grid": "eighth-triplet", "from": 2}));
    let last = &told["bars"][0]["notes"][1];
    assert_eq!((&last[1], &last[2]), (&json!(2.333), &json!(0)));
}

#[test]
fn long_songs_come_in_portions_and_loops_only_once() {
    let bar: Vec<NewNote> = (0..4).map(|i| note(i * 960, 400, 60, 80)).collect();
    let mut s = song(100.0, &[(0, BAR, &bar), (40 * BAR, BAR, &bar)]);
    let region = s.view().project.tracks[0].regions[0].id;
    let len = 20 * BAR;
    s.dispatch(Action::ResizeRegion { region, len });
    let told = read(&s, json!({}));
    let bars = told["bars"].as_array().unwrap();
    assert_eq!(bars.len(), 8);
    assert_eq!(bars[7], json!({"bar": 8, "sameAs": 1}));
    assert_eq!((&told["next"], &told["lastBar"]), (&json!(9), &json!(41)));
    assert!(told["note"].as_str().unwrap().contains("loop"));
    let told = read(&s, json!({"from": 5, "to": 5000}));
    assert_eq!(told["next"], 37, "32 bars at a time");
    let told = read(&s, json!({"from": 15, "to": 5000}));
    assert!(told.get("next").is_none(), "that was all");
    assert_eq!(told["bars"].as_array().unwrap().last().unwrap()["bar"], 41);

    // However full a bar is, the answer stays readable.
    let many: Vec<NewNote> = (0..3000)
        .map(|i| note(i * 2, 40, (i % 100) as u8, 80))
        .collect();
    let s = song(100.0, &[(0, 2 * BAR, &many)]);
    let told = read(&s, json!({}));
    assert_eq!(told["bars"][0]["notes"].as_array().unwrap().len(), 400);
    assert!(told["bars"][0]["more"].as_u64().unwrap() > 1000);
    assert_eq!(told["next"], 2);
    assert!(told.to_string().len() < 30_000);

    let told = read(&song(100.0, &[]), json!({}));
    assert_eq!(told["bars"], json!([]));
    assert!(told["note"].as_str().unwrap().contains("no notes"));
}

#[test]
fn tidying_is_told_in_milliseconds() {
    let mut s = song(
        120.0,
        &[(
            0,
            2 * BAR,
            &[
                note(96, 900, 60, 80),
                note(960 - 96, 900, 62, 80),
                note(BAR + 48, 900, 64, 80),
            ],
        )],
    );
    let how = json!({"grid": "quarter", "strength": 100, "behind": 20});
    let told = tidy(&mut s, how);
    assert!(told.contains("3 notes are tidied"), "{told}");
    assert!(told.contains("42 ms away"), "{told}");
    assert!(told.contains("now it is 20 on average"), "{told}");
    assert!(told.contains("20 ms behind the beat"), "{told}");
    let after = read(&s, json!({"grid": "quarter"}));
    assert_eq!(
        after["timing"],
        json!({"averageMs": 20, "averageDistanceMs": 20, "furthestMs": 20})
    );
    // Doing it again from there changes nothing.
    let revision = s.view().revision;
    tidy(
        &mut s,
        json!({"grid": "quarter", "strength": 100, "behind": 20}),
    );
    assert_eq!(s.view().revision, revision);
    // Only one bar.
    let mut s = song(
        120.0,
        &[(
            0,
            2 * BAR,
            &[note(96, 900, 60, 80), note(BAR + 96, 900, 64, 80)],
        )],
    );
    let told = tidy(
        &mut s,
        json!({"grid": "eighth", "strength": 100, "from": 2, "to": 2}),
    );
    assert!(told.starts_with("1 note is"), "{told}");
    let notes = &s.view().project.tracks[0].regions[0].notes;
    assert_eq!((notes[0].start, notes[1].start), (96, BAR));
}

#[test]
fn what_was_read_can_be_sent_back() {
    let s = song(
        90.0,
        &[(0, BAR, &[note(700, 500, 58, 66), note(1300, 300, 61, 40)])],
    );
    let told = read(&s, json!({}));
    let rows = told["bars"][0]["notes"].as_array().unwrap();
    let back: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"id": r[0], "bar": 1, "beat": r[1], "ms": r[2], "note": r[3], "length": r[5], "velocity": r[6]})
        })
        .collect();
    let ToolCall::ChangeNotes { changes, .. } =
        parse("change_notes", &json!({"notes": back})).unwrap()
    else {
        panic!()
    };
    let p = &s.view().project;
    let edits = edits(&changes, &p.tracks[0], Clock::of(p)).unwrap();
    for (edit, note) in edits.iter().zip(&p.tracks[0].regions[0].notes) {
        // A millisecond is a tick and a half here, a hundredth of a beat ten.
        assert!((edit.start.unwrap() - note.start).abs() <= 1);
        assert!((edit.len.unwrap() - note.len).abs() <= 5);
        assert_eq!((edit.key, edit.vel), (Some(note.key), Some(note.vel)));
    }
}

#[test]
fn keys_have_names_and_numbers() {
    for (name, key) in [
        ("C4", 60.0),
        ("Bb3", 58.0),
        ("a#3", 58.0),
        ("E2", 40.0),
        ("C-1", 0.0),
        ("G9", 127.0),
        ("Cb4", 59.0),
        ("f\u{266f}5", 78.0),
    ] {
        assert_eq!(key_of(name), Some(key), "{name}");
    }
    for name in ["", "H2", "C", "C#", "Bbb", "C44", "Cx4", "C####4", "4C"] {
        assert_eq!(key_of(name), None, "{name}");
    }
    for key in 0..128 {
        assert_eq!(key_of(&name_of(key)), Some(f64::from(key)));
    }
}

#[test]
fn places_understand_thirds_and_time_signatures() {
    let clock = |num, den| Clock {
        tempo: 60.0,
        sig: TimeSig { num, den },
    };
    let at = |clock: Clock, bar, beat, ms| clock.place(Place { bar, beat, ms });
    let four = clock(4, 4);
    assert_eq!(at(four, 1, 1.0, 0.0), Ok(0));
    assert_eq!(at(four, 3, 2.33, 0.0), Ok(2 * BAR + 1280));
    assert_eq!(at(four, 1, 1.67, 0.0), Ok(640));
    assert_eq!(at(four, 1, 4.75, 0.0), Ok(3600));
    // Meant to be odd.
    assert_eq!(at(four, 1, 1.05, 0.0), Ok(48));
    assert_eq!(at(four, 1, 1.0, 100.0), Ok(96));
    assert_eq!(at(four, 1, 1.0, -100.0), Ok(0), "nothing before the song");
    assert!(at(four, 1, 5.0, 0.0).unwrap_err().contains("4 beats"));
    assert_eq!(at(clock(6, 8), 2, 6.0, 0.0), Ok(6 * 480 + 5 * 480));
    let error = at(four, 5000, 1.0, 0.0).unwrap_err();
    assert_eq!(error, "A song ends at bar 2000.");
}

#[test]
fn slips_are_answered_with_what_to_do() {
    let one = |extra: Value| {
        let mut note = json!({"id": 5});
        for (k, v) in extra.as_object().unwrap() {
            note[k] = v.clone();
        }
        json!({ "notes": [note] })
    };
    let part = |note: Value| json!({"name": "Keys", "notes": [note]});
    for (tool, args, words) in [
        ("tidy_timing", json!({}), ["needs grid", "sixteenth"]),
        (
            "tidy_timing",
            json!({"grid": "tenth"}),
            ["\"tenth\"", "eighth-triplet"],
        ),
        (
            "tidy_timing",
            json!({"grid": "eighth", "strength": 140}),
            ["strength", "0 to 100"],
        ),
        (
            "tidy_timing",
            json!({"grid": "eighth", "behind": 900}),
            ["behind", "-100 to 100"],
        ),
        (
            "tidy_timing",
            json!({"grid": "eighth", "from": 5, "to": 2}),
            ["to must not", "bar 5"],
        ),
        ("read_notes", json!({"from": 0}), ["from", "1 to"]),
        ("change_notes", json!({}), ["needs notes", "change_notes"]),
        ("change_notes", json!({"notes": []}), ["1 to 500", "not 0"]),
        ("change_notes", one(json!({})), ["notes[0]", "what changes"]),
        ("change_notes", one(json!({"beat": 2})), ["bar", "beat"]),
        ("change_notes", one(json!({"note": "H9"})), ["Bb3", "C4"]),
        (
            "change_notes",
            one(json!({"note": 200})),
            ["0 to 127", "200"],
        ),
        (
            "change_notes",
            one(json!({"delete": "maybe"})),
            ["true or false", "maybe"],
        ),
        (
            "change_notes",
            one(json!({"start": 3})),
            ["\"start\"", "bar, beat"],
        ),
        (
            "write_part",
            json!({"notes": [{"bar": 1, "beat": 1, "note": "C4"}]}),
            ["needs name", "write_part"],
        ),
        (
            "write_part",
            part(json!({"bar": 1, "beat": 1})),
            ["notes[0]", "Bb3"],
        ),
        ("write_part", part(json!({"note": "C4"})), ["bar", "beat"]),
        (
            "write_part",
            part(json!({"note": "C4", "bar": 2.5, "beat": 1})),
            ["whole number", "beat"],
        ),
        (
            "write_part",
            part(json!({"note": 60.5, "bar": 2, "beat": 1})),
            ["60.5", "C4"],
        ),
        (
            "write_part",
            json!({"name": "x", "notes": vec![json!({"bar": 1, "beat": 1, "note": "C4"}); 1001]}),
            ["1000", "1001"],
        ),
        (
            "write_part",
            part(json!({"bar": 1, "beat": 1, "note": "C4", "length": 1000})),
            ["length", "64"],
        ),
        (
            "change_track",
            json!({"track": 3}),
            ["at least one", "volume"],
        ),
        (
            "change_track",
            json!({"volume": 300}),
            ["volume", "0 to 100"],
        ),
    ] {
        let error = parse(tool, &args).unwrap_err();
        assert!(words.iter().all(|w| error.contains(w)), "{tool}: {error}");
    }
    let s = song(90.0, &[(0, BAR, &[note(0, 500, 58, 66)])]);
    let p = &s.view().project;
    let id = p.tracks[0].regions[0].notes[0].id;
    for (id, bar, words) in [(id, 3, "bars 1 to 1"), (999, 1, "no note 999")] {
        let args = json!({"notes": [{"id": id, "bar": bar, "beat": 1}]});
        let ToolCall::ChangeNotes { changes, .. } = parse("change_notes", &args).unwrap() else {
            panic!()
        };
        let error = edits(&changes, &p.tracks[0], Clock::of(p)).unwrap_err();
        assert!(error.contains(words), "{error}");
    }
    // Only one of the two would have been carried out.
    let args = json!({"notes": [{"id": id, "velocity": 40}, {"id": id, "note": "C4"}]});
    let ToolCall::ChangeNotes { changes, .. } = parse("change_notes", &args).unwrap() else {
        panic!()
    };
    let error = edits(&changes, &p.tracks[0], Clock::of(p)).unwrap_err();
    assert!(
        error.contains("twice") && error.contains("one entry"),
        "{error}"
    );
}

#[test]
fn a_part_is_written_in_music() {
    let args = json!({
        "name": "Lazy Keys", "mute": 7, "behind": 25, "soundOf": "7",
        "notes": [
            {"bar": 1, "beat": 1, "note": "A2", "length": 2, "velocity": 62},
            {"bar": 2, "beat": 3.5, "ms": -10, "key": 64},
        ],
    });
    let ToolCall::WritePart {
        name,
        notes,
        sound,
        mute,
        behind,
    } = parse("write_part", &args).unwrap()
    else {
        panic!()
    };
    assert_eq!((name.as_str(), mute), ("Lazy Keys", Some(7)));
    assert_eq!(sound, PartSound::Track(7));
    let clock = Clock {
        tempo: 60.0,
        sig: TimeSig::default(),
    };
    let notes = part_notes(&notes, behind, clock).unwrap();
    // At 60 bpm a millisecond is not quite a tick.
    assert_eq!(notes[0], note(24, 1920, 45, 62));
    assert_eq!(notes[1], note(BAR + 2400 + 14, 960, 64, 70));
}

/// Songs nobody would write: whatever is on a track, it can be read, tidied and told.
#[test]
fn odd_songs_are_read_and_tidied_without_a_hitch() {
    let mut seed = 7u64;
    let mut below = |n: i64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) % n as u64) as i64
    };
    for round in 0..150 {
        let notes: Vec<NewNote> = (0..below(60))
            .map(|_| {
                note(
                    below(3 * BAR),
                    1 + below(2000),
                    below(128) as u8,
                    1 + below(127) as u8,
                )
            })
            .collect();
        let start = below(9) * 700;
        let mut s = song(
            30.0 + below(270) as f32,
            &[(start, 1 + below(3 * BAR), &notes)],
        );
        let (num, den) = (1 + below(16) as u8, [2, 4, 8][below(3) as usize]);
        let sig = TimeSig { num, den };
        s.dispatch(Action::SetTimeSig { sig });
        let region = s.view().project.tracks[0].regions[0].id;
        s.dispatch(Action::ResizeRegion {
            region,
            len: below(20 * BAR),
        });
        if round % 3 == 0 {
            let quantize = Quantize {
                grid: [240, 320, 480][below(3) as usize],
                strength: 0.8,
                swing: 0.4,
            };
            s.dispatch(Action::QuantizeRegion { region, quantize });
        }
        let grid = GRIDS[below(5) as usize].0;
        let told = read(
            &s,
            json!({"grid": grid, "from": 1 + below(20), "to": 25 + below(9000)}),
        );
        assert!(told["bars"].is_array() && told.to_string().len() < 60_000);
        let (from, behind) = (1 + below(4), below(200) - 100);
        let how = json!({
            "grid": grid, "strength": below(101), "swing": below(101), "behind": behind,
            "roll": below(101), "from": from, "dropTouches": below(2) == 1,
        });
        let drops = how["dropTouches"] == true;
        let text = tidy(&mut s, how);
        assert!(text.contains("tidied now"), "{text}");
        assert!(drops || !text.contains("removed"), "{text}");
        read(&s, json!({}));
    }
}
