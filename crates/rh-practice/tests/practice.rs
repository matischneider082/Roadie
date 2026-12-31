use rh_model::{
    ticks_to_secs, Action, EngineEvent, NoteId, PerfEvent, Quantize, Template, Tick, PPQ,
};
use rh_practice::{Chart, Cue, Judge, Mic, Settings, Song};
use rh_session::Session;

const BAR: Tick = 4 * PPQ;

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.001,
        "expected {expected:.6} s, got {actual:.6} s"
    );
}

fn record(notes: &[(Tick, Tick, u8)]) -> Session {
    let mut session = Session::new();
    session.dispatch(Action::NewProject {
        template: Template::JustPlay,
    });
    session.dispatch(Action::SetTempo { bpm: 120.0 });
    session.dispatch(Action::RecordOnFirstNote);
    session.on_event(EngineEvent::RecordStarted { tick: 0 });
    let mut events = Vec::new();
    let mut end = 0;
    for (i, &(start, length, key)) in notes.iter().enumerate() {
        let note = i as NoteId + 1;
        end = end.max(start + length);
        events.push((
            start,
            PerfEvent::On {
                note,
                key,
                vel: 94,
                string: 0,
            },
        ));
        events.push((start + length, PerfEvent::Off { note }));
    }
    events.sort_by_key(|(tick, _)| *tick);
    for (tick, ev) in events {
        session.on_event(EngineEvent::Performed {
            time: ticks_to_secs(tick as f64, 120.0),
            tick: tick as f64,
            recording: true,
            ev,
        });
    }
    session.on_event(EngineEvent::RecordStopped { tick: end });
    session
}

fn smf(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut out = b"MThd\0\0\0\x06".to_vec();
    out.extend(format.to_be_bytes());
    out.extend((tracks.len() as u16).to_be_bytes());
    out.extend(division.to_be_bytes());
    for track in tracks {
        out.extend(b"MTrk");
        out.extend((track.len() as u32).to_be_bytes());
        out.extend(*track);
    }
    out
}

#[test]
fn reads_exported_smf_and_roadie_file_with_the_same_cues() {
    let session = record(&[(0, PPQ / 2, 60), (PPQ, PPQ / 3, 69)]);
    let midi = Song::open("MIDI export.MIDI", &session.export_midi()).unwrap();
    let project = Song::open("Project.roadie.json", session.to_json().as_bytes()).unwrap();
    assert_eq!(midi.name, "MIDI export");
    assert_eq!(midi.parts[0].notes, project.parts[0].notes);
    assert_eq!(midi.beats, project.beats);
    near(midi.duration, project.duration);
}

#[test]
fn imports_multiple_tracks_running_status_and_tempo_changes() {
    let tempo = [
        0, 0xff, 0x51, 3, 0x07, 0xa1, 0x20, // 500 ms per beat.
        0x83, 0x60, 0xff, 0x51, 3, 0x0f, 0x42, 0x40, // 1000 ms from tick 480.
        0, 0xff, 0x2f, 0,
    ];
    let notes = [
        0, 0x90, 62, 90, 0x81, 0x70, 62, 0, // Velocity zero with running status, at tick 240.
        0x81, 0x70, 64, 85, // Tick 480.
        0x83, 0x60, 64, 0, // Tick 960.
        0, 0xff, 0x2f, 0,
    ];
    let song = Song::open("Tempo map.mid", &smf(1, 480, &[&tempo, &notes])).unwrap();
    assert_eq!(song.parts.len(), 1);
    assert_eq!(song.bpm, 120.0);
    let notes = &song.parts[0].notes;
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].keys, [62]);
    near(notes[0].time, 0.0);
    near(notes[0].duration, 0.25);
    assert_eq!(notes[1].keys, [64]);
    near(notes[1].time, 0.5);
    near(notes[1].duration, 1.0);
}

#[test]
fn rejects_malformed_and_excessive_midi_inputs() {
    for track in [
        &[0, 0x90, 60][..],
        &[0, 0x90, 60, 100, 1, 60, 0], // Missing End of Track.
        &[0xff; 5],
        &[0, 60, 88],
        &[0, 0xff, 0x03, 127],
    ] {
        assert!(Song::open("Broken.mid", &smf(0, 480, &[track])).is_err());
    }
    assert!(Song::open("Too large.mid", &vec![0; (8 << 20) + 1]).is_err());
    let invalid = smf(0, 0xe728, &[&[0, 0xff, 0x2f, 0]]);
    assert!(Song::open("SMPTE.mid", &invalid).is_err());
    let mut overflowing = smf(0, 480, &[&[0, 0xff, 0x2f, 0]]);
    overflowing[18..22].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(Song::open("Truncated.mid", &overflowing).is_err());
    let excessive = [0, 0x90, 60, 90, 1, 60, 0].repeat(60_001);
    let error = Song::open("Too many notes.mid", &smf(0, 480, &[&excessive]))
        .err()
        .unwrap();
    assert!(error.contains("60,000"), "{error}");
}

#[test]
fn reads_the_heard_recording_repeats_and_ignores_muted_regions() {
    let mut session = record(&[(PPQ + 130, 200, 57), (PPQ + 150, 350, 64)]);
    let region = session.view().project.tracks[0].regions[0].id;
    session.dispatch(Action::QuantizeRegion {
        region,
        quantize: Quantize {
            grid: PPQ,
            strength: 1.0,
            swing: 0.0,
        },
    });
    session.dispatch(Action::ResizeRegion {
        region,
        len: 2 * BAR,
    });
    session.dispatch(Action::DuplicateRegion { region });
    let duplicate = session.view().project.tracks[0].regions[1].id;
    session.dispatch(Action::MuteRegion {
        region: duplicate,
        muted: true,
    });
    let before = session.to_json();

    let song = Song::from_project(&session.view().project).unwrap();
    let cues = &song.parts[0].notes;
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0].keys, [57, 64]);
    assert_eq!(cues[1].keys, [57, 64]);
    near(cues[0].time, 0.5);
    near(cues[1].time, 2.5);
    assert_eq!(session.to_json(), before);
}

#[test]
fn reduces_rhythm_density_and_chord_size_by_level() {
    let session = record(&[
        (0, PPQ / 2, 57),
        (0, PPQ / 2, 60),
        (20, PPQ / 2, 64),
        (30, PPQ / 2, 69),
        (PPQ / 2, PPQ / 8, 67),
        (PPQ + PPQ / 2, PPQ, 71),
    ]);
    let song = Song::from_project(&session.view().project).unwrap();
    let chart = |level| {
        song.chart(&Settings {
            level,
            ..Settings::default()
        })
        .unwrap()
    };

    let rhythm = chart(0);
    assert!(rhythm.cues.iter().all(|cue| cue.keys.is_empty()));
    assert!(rhythm
        .cues
        .windows(2)
        .all(|pair| (pair[1].time - pair[0].time - 0.5).abs() < 1e-6));
    let easy = chart(1);
    assert_eq!(easy.cues.len(), 2);
    assert_eq!(easy.cues[0].keys, [69]);
    let medium = chart(2);
    assert_eq!(medium.cues.len(), 3);
    assert_eq!(medium.cues[0].keys, [57, 60, 64]);
    let full = chart(3);
    assert_eq!(full.cues.len(), 3);
    assert_eq!(full.cues[0].keys, [57, 60, 64, 69]);
    near(full.cues[0].time, full.count_in);

    assert!(song
        .chart(&Settings {
            speed: 0,
            ..Settings::default()
        })
        .is_err());
    assert!(song
        .chart(&Settings {
            guide: f32::NAN,
            ..Settings::default()
        })
        .is_err());
    assert!(song
        .chart(&Settings {
            first: 1,
            last: 99,
            ..Settings::default()
        })
        .is_err());
}

#[test]
fn renders_only_the_selected_range_at_the_chart_speed_and_respects_guide() {
    let session = record(&[(PPQ, 600, 60), (BAR + PPQ, 600, 69)]);
    let song = Song::from_project(&session.view().project).unwrap();
    let settings = Settings {
        first: 2,
        last: 2,
        speed: 50,
        level: 3,
        guide: 1.0,
        ..Settings::default()
    };
    let rate = 24_000;
    let chart = song.chart(&settings).unwrap();
    assert_eq!(chart.cues.len(), 1);
    assert_eq!(chart.cues[0].keys, [69]);
    near(chart.count_in, 4.0);
    near(chart.cues[0].time, 5.0);
    let result = song.render(&settings, rate).unwrap();
    let frames = |seconds: f64| (seconds * f64::from(rate)).round() as usize;
    assert_eq!(result.len(), frames(chart.duration));
    assert!(result[..frames(0.055)].iter().any(|x| x.abs() > 0.05));
    assert!(result[frames(4.1)..frames(4.9)]
        .iter()
        .all(|x| x.abs() < 1e-5));
    assert!(result[frames(5.05)..frames(5.3)]
        .iter()
        .any(|x| x.abs() > 0.001));
    assert!(result.iter().all(|x| x.is_finite() && x.abs() <= 0.95));
    let silent = song
        .render(
            &Settings {
                guide: 0.0,
                ..settings
            },
            rate,
        )
        .unwrap();
    assert!(silent[frames(chart.count_in)..].iter().all(|x| *x == 0.0));
    assert!(song.render(&settings, 0).is_err());
}

fn timing_chart(level: u8, events: &[(f64, &[u8])]) -> Chart {
    Chart {
        cues: events
            .iter()
            .map(|&(time, keys)| Cue {
                time,
                keys: keys.to_vec(),
                duration: 0.2,
            })
            .collect(),
        count_in: 2.0,
        bar: 2.0,
        duration: 15.0,
        first: 5,
        level,
    }
}

#[test]
fn the_first_attack_has_an_early_window_but_the_count_in_is_free() {
    let mut judge = Judge::new(timing_chart(1, &[(2.0, &[60])]));
    judge.hit(1.7, 60);
    judge.hit(1.9, 61);
    assert_eq!(judge.advance(1.91).feedback, "");
    judge.hit(1.93, 60);
    let score = judge.advance(2.0);
    assert_eq!((score.accuracy, score.feedback.as_str()), (100, "Early"));
}

#[test]
fn judges_strummed_chords_by_pitch_and_time_with_one_hit_per_key() {
    let mut judge = Judge::new(timing_chart(3, &[(3.0, &[57, 60, 64]), (4.0, &[76])]));
    judge.hit(2.93, 57);
    let p = judge.advance(2.93);
    assert_eq!(
        (p.hits, p.total, p.streak, p.feedback.as_str()),
        (1, 4, 0, "Early")
    );
    judge.hit(3.0, 60);
    judge.hit(3.071, 64);
    let p = judge.advance(3.071);
    assert_eq!(
        (p.hits, p.streak, p.best, p.feedback.as_str()),
        (3, 1, 1, "Late")
    );
    judge.hit(3.074, 64);
    let p = judge.advance(3.074);
    assert_eq!(
        (p.hits, p.streak, p.feedback.as_str()),
        (3, 0, "Extra note")
    );
    judge.hit(4.0, 76);
    let p = judge.advance(4.0);
    assert_eq!(
        (p.hits, p.accuracy, p.feedback.as_str()),
        (4, 80, "In time")
    );
}

#[test]
fn uses_the_nearest_available_cue_and_reports_the_weakest_four_bars() {
    let chart = timing_chart(3, &[(3.0, &[60]), (3.1, &[60]), (10.25, &[64, 67])]);
    let mut judge = Judge::new(chart);
    judge.hit(3.075, 60);
    assert_eq!(judge.advance(3.075).feedback, "In time");
    judge.hit(3.08, 60);
    judge.hit(10.25, 64);
    let p = judge.advance(15.0);
    assert_eq!((p.hits, p.total, p.weak), (3, 4, 9));
}

#[test]
fn rhythm_accepts_any_pitch_but_rejects_invalid_input_and_late_hits() {
    let mut judge = Judge::new(timing_chart(0, &[(3.0, &[]), (4.0, &[])]));
    for (time, key) in [
        (f64::NAN, 60),
        (f64::INFINITY, 60),
        (3.0, 255),
        (1.99, 60),
        (15.0, 60),
    ] {
        judge.hit(time, key);
    }
    assert_eq!(judge.advance(2.9).feedback, "");
    judge.hit(3.0, 0);
    assert_eq!(judge.advance(3.0).hits, 1);
    judge.hit(4.2, 127);
    let p = judge.advance(4.2);
    assert_eq!((p.hits, p.total, p.feedback.as_str()), (1, 2, "Off beat"));
}

#[test]
fn a_run_that_stops_early_counts_only_the_notes_that_were_due() {
    let events: Vec<(f64, &[u8])> = (0..10).map(|i| (3.0 + f64::from(i), &[60][..])).collect();
    let mut judge = Judge::new(timing_chart(1, &events));
    assert_eq!(judge.advance(2.5).accuracy, 0);
    judge.hit(3.0, 60);
    judge.hit(4.0, 60);
    let p = judge.advance(4.9);
    assert_eq!((p.accuracy, p.hits, p.total), (100, 2, 10));
    // One goes by, and the next has not come yet.
    let p = judge.advance(5.9);
    assert_eq!((p.accuracy, p.hits, p.total), (67, 2, 10));
    judge.hit(5.95, 62);
    assert_eq!(judge.advance(5.96).accuracy, 50);
}

#[test]
fn the_weakest_bars_are_known_before_the_end() {
    let mut judge = Judge::new(timing_chart(
        1,
        &[(3.0, &[60]), (10.5, &[62]), (14.0, &[64])],
    ));
    judge.hit(3.0, 60);
    assert_eq!(judge.advance(9.0).weak, 5);
    assert_eq!(judge.advance(11.5).weak, 9);
}

#[test]
fn the_right_note_a_little_beside_its_time_is_no_wrong_note() {
    let mut judge = Judge::new(timing_chart(1, &[(3.0, &[60]), (4.0, &[62]), (6.0, &[64])]));
    judge.hit(3.0, 60);
    judge.hit(3.8, 62);
    let p = judge.advance(3.8);
    assert_eq!(
        (p.streak, p.accuracy, p.feedback.as_str()),
        (1, 100, "Right note, too early")
    );
    // It can still be played in time.
    judge.hit(4.01, 62);
    let p = judge.advance(4.02);
    assert_eq!((p.hits, p.streak, p.feedback.as_str()), (2, 2, "In time"));

    // It is one mistake, not two, and what helps stays to be read.
    judge.hit(5.75, 64);
    assert_eq!(judge.advance(5.8).feedback, "Right note, too early");
    let p = judge.advance(6.32);
    assert_eq!((p.hits, p.streak, p.accuracy), (2, 0, 67));
    assert_eq!(p.feedback, "Right note, too early");
}

#[test]
fn the_right_note_too_late_says_so_once() {
    let mut judge = Judge::new(timing_chart(1, &[(3.0, &[60]), (5.0, &[62])]));
    judge.hit(3.2, 60);
    let p = judge.advance(3.2);
    assert_eq!(
        (p.hits, p.streak, p.accuracy, p.feedback.as_str()),
        (0, 0, 0, "Right note, too late")
    );
    judge.hit(5.0, 62);
    assert_eq!(judge.advance(5.0).accuracy, 50);
    judge.hit(5.2, 62);
    assert_eq!(judge.advance(5.2).accuracy, 33);
}

#[test]
fn hammering_the_next_note_is_not_free() {
    let mut judge = Judge::new(timing_chart(1, &[(3.0, &[60]), (4.0, &[62])]));
    judge.hit(3.0, 60);
    for i in 0..3 {
        judge.hit(3.72 + f64::from(i) * 0.05, 62);
    }
    judge.hit(4.0, 62);
    let p = judge.advance(4.0);
    assert_eq!((p.hits, p.accuracy), (2, 50));
}

#[test]
fn a_wrong_note_names_the_one_that_was_due() {
    let mut judge = Judge::new(timing_chart(3, &[(3.0, &[44]), (6.0, &[60, 64, 67])]));
    judge.hit(3.0, 45);
    assert_eq!(judge.advance(3.0).feedback, "Wrong note, G#2 was due");
    judge.hit(4.5, 45);
    assert_eq!(judge.advance(4.5).feedback, "Extra note");
    // Of a chord, the one next to it that is still missing.
    judge.hit(6.0, 64);
    judge.hit(6.0, 65);
    assert_eq!(judge.advance(6.0).feedback, "Wrong note, G4 was due");
}

#[test]
fn a_pause_costs_no_note() {
    // Beats of half a second from 2.0, and a note on every one from 3.0.
    let events: Vec<(f64, &[u8])> = (0..8)
        .map(|i| (3.0 + f64::from(i) * 0.5, &[60][..]))
        .collect();
    let mut judge = Judge::new(timing_chart(1, &events));
    judge.hit(3.0, 60);
    judge.hit(3.5, 60);
    let paused = judge.advance(3.7);
    assert_eq!((paused.hits, paused.streak), (2, 2));

    // The music goes on from the beat before the pause, after a bar of count-in.
    let from = judge.resume(4);
    near(from, 3.5);
    assert_eq!(judge.advance(from - 2.0).feedback, "");
    // Finding one's place again costs nothing, neither in the count-in nor over what is done.
    judge.hit(2.2, 71);
    judge.hit(3.5, 60);
    let p = judge.advance(3.6);
    assert_eq!((p.hits, p.streak, p.accuracy), (2, 2, 100));
    judge.hit(4.0, 60);
    let p = judge.advance(4.0);
    assert_eq!((p.hits, p.streak, p.accuracy), (3, 3, 100));
    // From where the pause was, wrong notes count again.
    judge.hit(4.2, 71);
    assert_eq!(judge.advance(4.2).streak, 0);
}

#[test]
fn a_run_takes_up_again_before_the_first_note_that_is_still_open() {
    let mut judge = Judge::new(timing_chart(
        1,
        &[(3.0, &[60]), (3.98, &[62]), (6.0, &[64])],
    ));
    judge.hit(3.0, 60);
    // Just past the beat at 4.0, with the note before it still to be played.
    judge.advance(4.02);
    near(judge.resume(4), 3.5);
    judge.hit(3.98, 62);
    assert_eq!(judge.advance(4.0).streak, 2);
    // A second pause in the count-in leads to the same place.
    judge.advance(5.1);
    near(judge.resume(4), 5.0);
    judge.advance(3.4);
    near(judge.resume(4), 5.0);
}

#[test]
fn a_pause_in_the_first_count_in_starts_it_again() {
    let mut judge = Judge::new(timing_chart(1, &[(2.0, &[60])]));
    judge.advance(1.2);
    near(judge.resume(4), 0.0);
    judge.hit(2.0, 60);
    assert_eq!(judge.advance(2.0).accuracy, 100);
    assert!(Judge::new(timing_chart(1, &[(2.0, &[60])]))
        .resume(0)
        .is_finite());
}

#[test]
fn files_that_cannot_be_read_say_what_to_do() {
    let broken = Song::open("Broken.mid", b"MThd, or so it says")
        .err()
        .unwrap();
    assert_eq!(broken, "Roadie cannot read this MIDI file. Export it again as a standard MIDI file, or try another one.");
    let empty = Song::from_project(&Session::new().view().project)
        .err()
        .unwrap();
    assert_eq!(
        empty,
        "This song has no notes yet. Record something first, or choose another song."
    );
}

#[test]
fn microphone_confirms_pitch_without_losing_the_pluck_timestamp() {
    let mut mic = Mic::default();
    assert_eq!(mic.hear(f64::NAN, 1, 440.0, 1.0), None);
    assert_eq!(mic.hear(1.0, 2, f32::NAN, 0.0), None);
    assert_eq!(mic.hear(1.05, 2, 440.0, 0.70), None);
    assert_eq!(mic.hear(1.08, 2, 440.0, 0.95), Some((1.0, 69)));
    assert_eq!(mic.hear(1.20, 2, 440.0, 0.98), None);
    assert_eq!(mic.hear(2.0, 3, 220.0, 0.6), None);
    assert_eq!(mic.hear(2.19, 3, 220.0, 0.95), None);
    assert_eq!(mic.hear(3.0, 4, 220.0, 0.95), Some((3.0, 57)));
}

#[test]
fn turning_off_the_guide_preserves_accompaniment() {
    let mut session = record(&[(PPQ, PPQ / 2, 60)]);
    let lead = session.view().project.tracks[0].id;
    session.dispatch(Action::DuplicateTrack { track: lead });
    let backing = &session.view().project.tracks[1];
    session.dispatch(Action::MoveRegion {
        region: backing.regions[0].id,
        to_track: backing.id,
        start: BAR,
    });
    let song = Song::from_project(&session.view().project).unwrap();
    let settings = Settings {
        guide: 0.0,
        level: 3,
        ..Settings::default()
    };
    let rate = 24_000;
    let samples = song.render(&settings, rate).unwrap();
    let at = |time: f64| (time * f64::from(rate)).round() as usize;
    assert!(samples[at(2.5)..at(2.7)].iter().all(|x| *x == 0.0));
    assert!(samples[at(4.5)..at(4.7)].iter().any(|x| x.abs() > 0.001));
}
