//! Saved songs and settings, healthy and damaged.

mod common;

use common::*;
use rh_model::*;
use rh_session::Session;
use serde_json::{json, Value};

fn load(p: &mut Player, json: &str) -> Vec<EngineCmd> {
    p.act(Action::LoadProject { json: json.into() })
}

#[test]
fn songs_survive_a_round_trip_exactly() {
    let mut p = Player::new(Template::SlowSoul);
    let track = p.armed();
    p.act(Action::SetTempo { bpm: 86.123_45 });
    p.act(Action::SetMacro {
        track,
        index: 2,
        value: 1.0 / 3.0,
    });
    p.start_recording(0);
    let id = p.on(0, true, 60, 90);
    for i in 0..200 {
        let semis = (i as f32 / 17.0).sin();
        p.perform(i * 9, true, PerfEvent::Bend { note: id, semis });
    }
    p.stop_recording(1900);
    let json = p.s.to_json();
    let mut other = Player::new(Template::Empty);
    let cmds = load(&mut other, &json);
    assert!(matches!(cmds[0], EngineCmd::Load { .. }));
    assert_same(other.project(), p.project());
    assert_eq!(other.s.to_json(), json);
    assert_eq!(other.s.view().armed, Some(track));
    assert!(!other.s.view().can_undo && other.notice().is_empty());
}

#[test]
fn damaged_files_leave_the_song_alone() {
    let mut p = Player::new(Template::SlowSoul);
    let good = p.s.to_json();
    let before = p.s.view().clone();
    let cut = &good[..good.len() / 2];
    let deep = "[".repeat(100_000);
    let wrong_type = good.replacen("\"tempo\":86.0", "\"tempo\":\"fast\"", 1);
    assert_ne!(wrong_type, good);
    let samples = [
        "",
        "null",
        "[]",
        "{}",
        "\u{0}",
        "{\"version\":1}",
        "{\"version\":-3}",
        cut,
        &deep,
        &wrong_type,
    ];
    for text in samples {
        assert_eq!(load(&mut p, text), []);
        assert!(p.notice().contains("could not be read"), "{}", p.notice());
    }
    let newer = good.replacen("\"version\":1", "\"version\":2", 1);
    assert_eq!(load(&mut p, &newer), []);
    assert!(p.notice().contains("newer version"));
    assert_eq!(p.s.view().project, before.project);
    assert_eq!(p.s.view().revision, before.revision);
}

#[test]
fn any_byte_may_be_wrong() {
    let good = Player::new(Template::SlowSoul).s.to_json();
    let mut rng = Rng(3);
    let mut opened = 0;
    for _ in 0..400 {
        let mut bytes = good.clone().into_bytes();
        for _ in 0..1 + rng.below(3) {
            let at = rng.below(bytes.len() as u64) as usize;
            bytes[at] = *b"0129-.,:{}[]\"e ".get(rng.below(15) as usize).unwrap();
        }
        let mut s = Session::new();
        let cmds = s.dispatch(Action::LoadProject {
            json: String::from_utf8(bytes).unwrap(),
        });
        check_project(&s.view().project);
        opened += !cmds.is_empty() as usize;
        loaded(&s)
            .tracks
            .iter()
            .for_each(|t| check_events(&t.events));
    }
    assert!(opened > 20, "some of the damage is harmless: {opened}");
}

#[test]
fn broken_promises_are_repaired() {
    let mut p = Player::new(Template::SlowSoul);
    let mut song: Value = serde_json::from_str(&p.s.to_json()).unwrap();
    song["tempo"] = json!(9999);
    song["masterVolume"] = json!(1e300);
    song["nextId"] = json!(3);
    song["timeSig"] = json!({ "num": 0, "den": 7 });
    song["cycle"] = json!({ "on": true, "start": 500, "end": 500 });
    let bass = &mut song["tracks"][1];
    bass["id"] = json!(1);
    bass["name"] = json!("");
    bass["patch"]["gainDb"] = json!(1e300);
    let mut twin = bass["regions"][0].clone();
    twin["start"] = json!(3 * BAR);
    twin["len"] = json!(9 * BAR);
    twin["notes"][0]["start"] = json!(-50);
    twin["notes"][1]["len"] = json!(0);
    twin["notes"][2]["vel"] = json!(0);
    twin["notes"][3]["key"] = json!(200);
    twin["notes"][4]["bends"] =
        json!([{ "at": 90, "value": 99 }, { "at": 5, "value": 1 }, { "at": 5, "value": 2 }]);
    bass["regions"].as_array_mut().unwrap().insert(0, twin);
    let spare = song["tracks"][2].clone();
    for _ in 0..20 {
        song["tracks"].as_array_mut().unwrap().push(spare.clone());
    }
    assert!(!load(&mut p, &song.to_string()).is_empty());
    check_project(p.project());
    assert_eq!(p.project().tempo, 300.0);
    assert_eq!(p.project().tracks.len(), MAX_TRACKS);
    assert!(p.notice().contains("left out"), "{}", p.notice());
    let bass = &p.project().tracks[1];
    assert_eq!(
        bass.patch.gain_db,
        rh_session::catalog()
            .patches
            .iter()
            .find(|q| q.id == bass.patch.id)
            .unwrap()
            .gain_db
    );
    let spans: Vec<_> = bass
        .regions
        .iter()
        .map(|r| (r.start, r.start + r.len))
        .collect();
    assert_eq!(spans, [(0, 3 * BAR), (3 * BAR, 12 * BAR)]);
}

#[test]
fn a_song_from_before_there_were_sections_has_none() {
    let mut p = Player::new(Template::SlowSoul);
    let mut song: Value = serde_json::from_str(&p.s.to_json()).unwrap();
    song.as_object_mut().unwrap().remove("sections").unwrap();
    assert!(!load(&mut p, &song.to_string()).is_empty());
    assert_eq!((p.notice(), sections(&p)), ("", vec![]));
    // The version stays, so an older Roadie opens a song that has some.
    mark(&mut p, &[(BAR, "Verse")]);
    let song: Value = serde_json::from_str(&p.s.to_json()).unwrap();
    assert_eq!(song["version"], json!(1));
    assert_eq!(song["sections"][0]["name"], json!("Verse"));
}

#[test]
fn damaged_sections_are_repaired() {
    let mut p = Player::new(Template::SlowSoul);
    let mut song: Value = serde_json::from_str(&p.s.to_json()).unwrap();
    let track = song["tracks"][0]["id"].clone();
    let far = rh_session::MAX_TICK;
    song["sections"] = json!([
        { "id": 9001, "start": 8 * BAR, "name": "Chorus" },
        { "id": 9002, "start": 0, "name": " Ver\u{202e}se\n" },
        { "id": 9003, "start": -5, "name": "Before" },
        { "id": 9004, "start": far, "name": "After" },
        { "id": track, "start": 100, "name": "x".repeat(200) },
        { "id": 9001, "start": 8 * BAR, "name": "Hook" },
        { "id": 9006, "start": 12 * BAR + 7, "name": "" },
    ]);
    assert!(!load(&mut p, &song.to_string()).is_empty());
    check_project(p.project());
    assert_eq!(p.notice(), "");
    let marks = p.project().sections.iter();
    let marks: Vec<_> = marks.map(|s| (s.start, s.name.clone())).collect();
    assert_eq!(
        marks,
        [
            (0, "Verse".to_owned()),
            (100, "x".repeat(80)),
            (8 * BAR, "Hook".into()),
            (12 * BAR + 7, "".into()),
        ],
        "the later of two at one place counts"
    );
    // Once is enough.
    let once = p.project().clone();
    let json = p.s.to_json();
    load(&mut p, &json);
    assert_same(p.project(), &once);
}

#[test]
fn the_music_opens_whatever_has_happened_to_its_sections() {
    let mut p = Player::new(Template::SlowSoul);
    let music = p.project().tracks.clone();
    let song: Value = serde_json::from_str(&p.s.to_json()).unwrap();
    let with = |sections: Value| {
        let mut song = song.clone();
        song["sections"] = sections;
        song.to_string()
    };
    for odd in [
        json!(null),
        json!("Verse"),
        json!([{ "id": 1 }]),
        json!([{ "id": 1, "start": "soon", "name": 7 }]),
    ] {
        assert!(!load(&mut p, &with(odd)).is_empty());
        assert_eq!(
            p.notice(),
            "The sections of this song could not be read and were left out."
        );
        assert_eq!(p.project().tracks, music);
        assert!(p.project().sections.is_empty());
    }
    let many = (0..200).map(|i| json!({ "id": 9000 + i, "start": i * BAR, "name": "Part" }));
    load(&mut p, &with(many.collect()));
    assert_eq!(
        p.notice(),
        "A song can hold 128 sections. The others were left out."
    );
    assert_eq!(p.project().sections.len(), 128);
    assert_eq!(p.project().sections[127].start, 127 * BAR);
    // What is damaged elsewhere is still not a song.
    let mut song = song.clone();
    song["tracks"] = json!(5);
    load(&mut p, &song.to_string());
    assert!(p.notice().contains("could not be read as a Roadie song"));
}

#[test]
fn hostile_loops_do_not_hang() {
    let mut p = Player::new(Template::SlowSoul);
    let mut song: Value = serde_json::from_str(&p.s.to_json()).unwrap();
    let region = &mut song["tracks"][3]["regions"][0];
    region["contentLen"] = json!(i64::MAX);
    region["len"] = json!(i64::MAX);
    song["tracks"][1]["regions"][0]["contentLen"] = json!(100);
    song["tracks"][1]["regions"][0]["len"] = json!(7_000_000);
    song["nextId"] = json!(u32::MAX);
    let started = std::time::Instant::now();
    assert!(!load(&mut p, &song.to_string()).is_empty());
    loaded(&p.s)
        .tracks
        .iter()
        .for_each(|t| check_events(&t.events));
    assert!(started.elapsed().as_secs() < 5);
}

/// `tracks` tracks, each with `notes` notes in one bar, bent all the way up and down all the time, and
/// that bar looped `repeats` times.
fn overfull(tracks: u32, notes: u32, repeats: Tick) -> String {
    let mut id = 0;
    let mut next = || {
        id += 1;
        id
    };
    let bends = |from: Tick| -> Vec<Point> {
        let point = |i: Tick| Point {
            at: from + i * 900,
            value: if i % 2 == 0 { 40.0 } else { -40.0 },
        };
        (0..4).map(point).collect()
    };
    let tracks = (0..tracks).map(|_| Track {
        id: next(),
        name: "Flood".into(),
        patch: rh_session::catalog().patches[0].clone(),
        mix: Mix::default(),
        regions: vec![Region {
            id: next(),
            start: 0,
            len: repeats * BAR,
            content_len: BAR,
            name: String::new(),
            muted: false,
            quantize: Quantize::default(),
            transpose: 0,
            notes: (0..notes)
                .map(|i| Note {
                    id: next(),
                    start: i as Tick,
                    len: BAR,
                    key: 60,
                    vel: 90,
                    string: 0,
                    bends: bends(i as Tick % 7),
                    expr: vec![],
                })
                .collect(),
        }],
    });
    let tracks: Vec<Track> = tracks.collect();
    let project = Project {
        tracks,
        next_id: 1_000_000,
        ..Session::new().view().project.clone()
    };
    serde_json::to_string(&project).unwrap()
}

fn is_bend(e: &SeqEvent) -> bool {
    matches!(e.ev, PerfEvent::Bend { .. })
}

/// 69 KB that would become two hundred million events.
#[test]
fn a_small_file_cannot_become_an_enormous_song() {
    let json = overfull(1, 400, 1000);
    assert!(json.len() < 80_000, "{}", json.len());
    let mut p = Player::new(Template::JustPlay);
    let started = std::time::Instant::now();
    load(&mut p, &json);
    println!("one track: {:?}", started.elapsed());
    assert_eq!(
        p.notice(),
        "This song is so full that later repeats of its loops stay silent."
    );
    let events = loaded(&p.s).tracks[0].events.clone();
    check_events(&events);
    assert!(
        (200_000..=305_000).contains(&events.len()),
        "{}",
        events.len()
    );
    // What is left of the detail goes to the beginning, and the document is whole.
    assert!(events.iter().any(is_bend));
    assert_eq!(p.project().tracks[0].regions[0].notes.len(), 400);
    assert_eq!(p.project().tracks[0].regions[0].len, 1000 * BAR);
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn far_repeats_lose_their_bends_before_any_note_is_lost() {
    let mut p = Player::new(Template::JustPlay);
    load(&mut p, &overfull(1, 40, 1000));
    assert_eq!(
        p.notice(),
        "This song is so full that later repeats of its loops play simpler bends."
    );
    let events = loaded(&p.s).tracks[0].events.clone();
    let notes = events
        .iter()
        .filter(|e| matches!(e.ev, PerfEvent::On { .. }));
    assert_eq!(notes.count(), 40_000);
    let bends = |bar: Tick| {
        let inside = events.iter().filter(|e| e.tick / BAR == bar);
        inside.filter(|e| is_bend(e)).count()
    };
    let (first, last) = (bends(0), bends(999));
    assert!(first > 40 * 300 && last < 40 * 60, "{first} and {last}");
    // Shorter again, it is played in full and nobody is told anything.
    let region = p.project().tracks[0].regions[0].id;
    p.act(Action::ResizeRegion {
        region,
        len: 2 * BAR,
    });
    assert_eq!(p.notice(), "");
    p.act(Action::EndGesture);
    p.act(Action::ResizeRegion {
        region,
        len: 1000 * BAR,
    });
    assert!(p.notice().contains("simpler bends"));
}

#[test]
fn a_song_full_of_overfull_tracks_is_bounded_as_a_whole() {
    let mut p = Player::new(Template::JustPlay);
    let started = std::time::Instant::now();
    load(&mut p, &overfull(16, 400, 1000));
    let count = |p: &Player| -> Vec<usize> {
        let tracks = loaded(&p.s).tracks;
        tracks.iter().map(|t| t.events.len()).collect()
    };
    let all = count(&p);
    println!("sixteen tracks: {:?}, {all:?}", started.elapsed());
    assert!(all.iter().sum::<usize>() <= 1_050_000);
    // With fewer of them, the others get more room, and the engine hears of it: `act` compares.
    while p.project().tracks.len() > 3 {
        let track = p.project().tracks[0].id;
        p.s.dispatch(Action::DeleteTrack { track });
    }
    p.books = Books::new(&p.s);
    let track = p.project().tracks[0].id;
    p.act(Action::DuplicateTrack { track });
    p.act(Action::Undo);
    p.act(Action::DeleteTrack { track });
    assert!(count(&p)[0] > 250_000);
    // Written out, too, it stays within bounds.
    p.start_recording(0);
    p.note(100, 200, 70);
    p.stop_recording(BAR);
    let notes = p.regions()[0].notes.len();
    assert!((100_000..130_000).contains(&notes), "{notes}");
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

/// Songs made to be expensive: slivers looped for hours, bends all over the place, notes pulled around by
/// a coarse grid. Whatever is asked for, the engine gets a bounded and orderly list.
#[test]
fn expensive_songs_are_bounded_whatever_they_are_made_of() {
    let mut rng = Rng(11);
    let started = std::time::Instant::now();
    let mut most = 0;
    for round in 0..14 {
        let mut song: Project = serde_json::from_str(&overfull(8, 1, 1)).unwrap();
        let mut id = 1000;
        let mut next = || {
            id += 1;
            id
        };
        for track in &mut song.tracks {
            let mut start = 0;
            track.regions.clear();
            for _ in 0..1 + rng.below(3) {
                let content = [1, 7, 480, BAR, 40 * BAR][rng.below(5) as usize];
                let len = content.saturating_mul(1 + rng.below(50_000) as Tick);
                let len = len.min(rng.range(1, 2000 * BAR));
                let many = rng.pick(&[4, 60, 900]).unwrap();
                let points = rng.below(many) as Tick;
                let apart = 1 + rng.below(1000) as Tick;
                let notes = (0..rng.below(300)).map(|_| Note {
                    id: next(),
                    start: rng.range(0, content),
                    len: rng.range(1, 4000 * BAR),
                    key: 60,
                    vel: 90,
                    string: 0,
                    bends: (0..points)
                        .map(|i| Point {
                            at: i * apart,
                            value: rng.range(-48, 49) as f32,
                        })
                        .collect(),
                    expr: vec![],
                });
                let notes = notes.collect();
                track.regions.push(Region {
                    id: next(),
                    start,
                    len,
                    content_len: content,
                    name: String::new(),
                    muted: false,
                    quantize: Quantize {
                        grid: rng.pick(&[0, 240, 3840]).unwrap(),
                        strength: 1.0,
                        swing: 0.0,
                    },
                    transpose: 0,
                    notes,
                });
                start += len;
            }
        }
        song.next_id = 500_000;
        let mut p = Player::new(Template::JustPlay);
        load(&mut p, &serde_json::to_string(&song).unwrap());
        let tracks = loaded(&p.s).tracks;
        let total: usize = tracks.iter().map(|t| t.events.len()).sum();
        tracks.iter().for_each(|t| check_events(&t.events));
        assert!(total < 1_250_000, "{total} events in round {round}");
        most = most.max(total);
        // The engine is told of every change this makes to other tracks; `act` compares.
        for _ in 0..3 {
            let region = rng.pick(&p.project().tracks[0].regions).map_or(0, |r| r.id);
            let len = rng.range(1, 500 * BAR);
            p.act(Action::ResizeRegion { region, len });
            p.act(Action::EndGesture);
        }
        let track = p.project().tracks[1].id;
        p.act(Action::DeleteTrack { track });
    }
    println!("up to {most} events, {:?}", started.elapsed());
    assert!(started.elapsed().as_secs() < 120);
}

#[test]
fn enormous_files_are_refused_unread() {
    let mut p = Player::new(Template::SlowSoul);
    let before = p.s.view().clone();
    let json = " ".repeat(rh_session::MAX_FILE_BYTES + 1);
    let started = std::time::Instant::now();
    let song = Action::LoadProject { json: json.clone() };
    assert_eq!(p.s.dispatch(song), []);
    assert_eq!(
        p.notice(),
        "This file is larger than 50 MB, which is too much to open. Your current song is unchanged."
    );
    assert_eq!(p.s.dispatch(Action::ImportSounds { json }), []);
    assert_eq!(
        p.notice(),
        "This file is larger than 50 MB, which is too much to open. Nothing was added."
    );
    assert!(started.elapsed().as_millis() < 500);
    assert_eq!(p.s.view().project, before.project);
}

#[test]
fn a_track_of_countless_regions_is_cut() {
    let mut p = Player::new(Template::JustPlay);
    let mut song: Project = serde_json::from_str(&overfull(1, 1, 1)).unwrap();
    let region = song.tracks[0].regions[0].clone();
    let shred = |i: Tick| Region {
        id: 10 + i as u32,
        start: i * 60,
        len: 60,
        ..region.clone()
    };
    song.tracks[0].regions = (0..50_000).map(shred).collect();
    load(&mut p, &serde_json::to_string(&song).unwrap());
    assert_eq!(
        p.notice(),
        "A track can hold 4000 blocks. The others were left out."
    );
    assert_eq!(p.project().tracks[0].regions.len(), 4000);
}

#[test]
fn settings_are_kept_per_device() {
    let mut p = Player::new(Template::JustPlay);
    let config = InputConfig {
        mode: ModeSetting::Mpe,
        bend_range: Some(24.0),
        tuning: [62, 59, 55, 50, 45, 38],
        cleanup: Cleanup::Strong,
        fret_remote: true,
        ..InputConfig::default()
    };
    assert_eq!(
        p.act(Action::SetInput { config }),
        [EngineCmd::SetInput { config }]
    );
    assert!(
        !p.s.view().can_undo,
        "input settings are not part of the song"
    );
    p.act(Action::Learn {
        command: Some(RemoteCommand::Capture),
    });
    p.event(EngineEvent::Control {
        trigger: Trigger::Cc {
            channel: 2,
            number: 80,
        },
        value: 1.0,
    });

    let json = p.s.settings_json();
    let mut other = Session::new();
    assert_eq!(other.load_settings(&json), [EngineCmd::SetInput { config }]);
    assert_eq!(other.view().input, config);
    assert_eq!(other.view().mappings, p.s.view().mappings);
    // They survive opening another song.
    other.dispatch(Action::NewProject {
        template: Template::Empty,
    });
    assert_eq!(other.view().input, config);
}

#[test]
fn odd_settings_keep_what_makes_sense() {
    let mut s = Session::new();
    for nothing in ["", "{}", "  "] {
        assert_eq!(s.load_settings(nothing), []);
        assert_eq!(s.view().notice, None);
    }
    let json = json!({
        "version": 9,
        "input": { "mode": "telepathy", "firstChannel": 99, "transpose": -12, "sparkle": true },
        "mappings": [
            { "trigger": { "type": "cc", "channel": 1, "number": 7 }, "command": "makeCoffee" },
            { "trigger": { "type": "cc", "channel": 1, "number": 8 }, "command": "undo" },
            { "trigger": { "type": "cc", "channel": 1, "number": 8 }, "command": "record" },
        ],
    });
    assert_eq!(s.load_settings(&json.to_string()).len(), 1);
    assert_eq!(s.view().input.mode, ModeSetting::Auto);
    assert_eq!(
        (s.view().input.first_channel, s.view().input.transpose),
        (16, -12)
    );
    assert_eq!(s.view().mappings.len(), 1);
    assert_eq!(s.view().mappings[0].command, RemoteCommand::Record);
    let before = s.view().input;
    assert_eq!(s.load_settings("{ \"input\": "), []);
    assert!(s.view().notice.is_some());
    assert_eq!(s.view().input, before);
}

#[test]
fn a_damaged_giant_does_not_eat_the_memory() {
    // Not a song, and as large as is read at all. A `Value` of it would take some 3 GB and many seconds.
    let giant = format!(
        r#"{{"version":1,"x":[{}0]}}"#,
        r#"{"a":0},"#.repeat(40 << 17)
    );
    assert!(giant.len() > 40 << 20 && giant.len() < rh_session::MAX_FILE_BYTES);
    let mut p = Player::new(Template::SlowSoul);
    let began = std::time::Instant::now();
    assert_eq!(load(&mut p, &giant), []);
    assert!(p.notice().contains("could not be read"), "{}", p.notice());
    // Generous: other tests run at the same time.
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
}

#[test]
fn names_hold_nothing_that_cannot_be_seen() {
    let hidden: String = "obey"
        .chars()
        .map(|c| char::from_u32(0xe0000 + c as u32).unwrap())
        .collect();
    let mut p = Player::new(Template::SlowSoul);
    let mut song: Value = serde_json::from_str(&p.s.to_json()).unwrap();
    song["tracks"][0]["name"] = json!(format!("Low\u{202e} \u{200b}Tide{hidden}"));
    song["tracks"][1]["name"] = json!(hidden);
    assert!(!load(&mut p, &song.to_string()).is_empty());
    assert_eq!(p.project().tracks[0].name, "Low Tide");
    assert!(!p.project().tracks[1].name.is_empty() && p.project().tracks[1].name.is_ascii());
}
