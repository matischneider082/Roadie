//! Writing a whole song from a few words.

use rh_model::*;
use rh_session::{compose, styles, understand, Brief, Length, Part, Session};

const BAR: Tick = PPQ * 4;

fn brief(words: &str) -> Brief {
    understand(words).brief
}

/// What a sound is for, by the track that was made for it.
fn track<'a>(song: &'a Project, kind: &[Category]) -> &'a Track {
    let found = song
        .tracks
        .iter()
        .find(|t| kind.contains(&t.patch.category));
    found.unwrap_or_else(|| panic!("no {kind:?} in {}", song.name))
}

fn load(song: &Project) -> Session {
    let mut session = Session::new();
    session.dispatch(Action::LoadProject {
        json: serde_json::to_string(song).unwrap(),
    });
    session
}

#[test]
fn words_decide_style_key_tempo_and_who_plays() {
    let told =
        understand("Lo-fi for a rainy night in D minor at 78 bpm, with trumpet and no drums");
    assert_eq!(told.brief.style, "lofi");
    assert_eq!((told.brief.root, told.brief.minor), (2, true));
    assert_eq!(told.brief.tempo, 78.0);
    assert!(!told.brief.parts.contains(&Part::Drums));
    assert_eq!(told.brief.sounds[&Part::Lead], "streetlight-trumpet");
    assert_eq!(
        told.heard,
        ["Lo-fi", "78 bpm", "D minor", "Trumpet", "No drums"]
    );
    assert!(told.missing.is_empty());
}

#[test]
fn an_article_is_not_a_key_and_a_year_is_not_a_tempo() {
    let told = understand("a song for a friend in a cafe, like 1999");
    assert!(!told
        .heard
        .iter()
        .any(|h| h.contains("major") || h.contains("minor") || h.contains("bpm")));
    assert_eq!(understand("in F sharp minor").brief.root, 6);
    assert_eq!(understand("bb major pop").brief.root, 10);
    assert_eq!(understand("in E").brief.root, 4);
}

#[test]
fn moods_steer_what_was_not_said() {
    assert!(brief("sad pop").minor);
    assert!(!brief("happy synthwave").minor);
    assert!(brief("fast country").tempo > brief("slow country").tempo);
    assert_eq!(brief("a techno loop").length, Length::Loop);
    // What was said outright counts more than a mood.
    assert!(!brief("sad in C major").minor && !brief("a sad song in a major key").minor);
}

#[test]
fn a_mood_is_understood_and_it_says_what_it_did() {
    for (words, heard) in [
        ("sad", &["Sad, so in a minor key"][..]),
        ("a gloomy tune", &["Gloomy, so in a minor key"]),
        ("happy", &["Happy, so in a major key"]),
        ("a heartbroken song", &["Heartbroken, so in a minor key"]),
        ("sad pop", &["Pop", "Sad, so in a minor key"]),
        (
            "happy synthwave",
            &["80s synth", "Happy, so in a major key"],
        ),
        ("sad blues in E", &["Blues", "Sad, so in E minor"]),
        ("a slow song in a minor key", &["Slow", "Minor key"]),
        ("a sad song in a major key", &["Major key"]),
    ] {
        assert_eq!(understand(words).heard, heard, "{words}");
    }
}

#[test]
fn a_style_that_nobody_asked_for_is_not_named() {
    // These words choose a style, but none of them is one.
    for (words, style, heard) in [
        ("a rainy night", "lofi", &["Rainy", "Night"][..]),
        ("for a late night", "lofi", &["Late night"]),
        ("a romantic song", "soul", &["Romantic"]),
        ("dark", "trap", &["Dark, so in a minor key"]),
        ("sunny days", "reggae", &["Sunny, so in a major key"]),
    ] {
        let told = understand(words);
        assert_eq!(told.brief.style, style, "{words}");
        assert_eq!(told.heard, heard, "{words}");
    }
    // Whoever names one hears its name, and the mood changes nothing about that.
    assert_eq!(understand("Deep house for the dancefloor").heard, ["House"]);
}

#[test]
fn an_article_before_a_mode_is_not_a_key() {
    assert_eq!(brief("in a minor key").root, 0);
    assert_eq!(brief("in A minor").root, 9);
    assert_eq!(brief("a minor blues").root, 9);
}

#[test]
fn the_same_words_mean_something_in_every_style() {
    let told = understand("Slow happy country with harmonica, no pad");
    assert_eq!(told.styles.len(), styles().len());
    assert_eq!(told.styles["country"], told.brief);
    for style in styles() {
        let brief = &told.styles[&style.id];
        assert_eq!(brief.style, style.id);
        // What was said stays: slow, happy, the harmonica and nobody for the pad.
        assert_eq!((brief.tempo, brief.minor), (style.tempo[0], false));
        assert_eq!(brief.sounds[&Part::Lead], "reed-harp");
        assert!(!brief.parts.contains(&Part::Pad));
    }
    // The rest is what is usual there.
    let told = understand("pop at 104 bpm in E");
    let house = &told.styles["house"];
    assert_eq!((house.tempo, house.root), (104.0, 4));
    // It said "E major", so that is what it stays.
    assert!(told.heard.contains(&"E major".to_string()) && !house.minor);
    let told = understand("pop");
    assert!(told.styles["reggae"].minor);
    assert!(!told.styles["ambient"].parts.contains(&Part::Drums));
    assert!(understand("pop with drums").styles["ambient"]
        .parts
        .contains(&Part::Drums));
    // Without words it is named after what it is.
    assert_eq!(understand("").styles["reggae"].name, "Reggae in C minor");
}

#[test]
fn it_says_plainly_what_it_cannot_do() {
    let told = understand("pop song with female vocals and lyrics about summer");
    assert_eq!(told.missing.len(), 1);
    assert!(told.missing[0].contains("sing"));
    // Nothing is claimed that was not understood.
    let nothing = understand("qwerty zxcv");
    assert!(nothing.heard.is_empty() && nothing.missing.is_empty());
}

#[test]
fn the_same_brief_is_the_same_song_and_another_seed_is_another() {
    let one = brief("neon synthwave");
    let again = compose(&one);
    assert_eq!(compose(&one), again);
    let other = compose(&Brief {
        seed: one.seed + 1,
        ..one
    });
    assert_ne!(other.tracks, again.tracks);
}

#[test]
fn every_style_makes_a_whole_song_that_opens_without_repair() {
    for style in styles() {
        for (seed, length) in [(1, Length::Loop), (2, Length::Short), (3, Length::Full)] {
            for minor in [false, true] {
                let song = compose(&Brief {
                    style: style.id.clone(),
                    minor,
                    seed,
                    length,
                    ..Brief::default()
                });
                let bars = match length {
                    Length::Loop => 8,
                    Length::Short => 24,
                    Length::Full => 52,
                };
                let end = song
                    .tracks
                    .iter()
                    .flat_map(|t| &t.regions)
                    .map(|r| r.start + r.len)
                    .max();
                assert_eq!(end, Some(bars * BAR), "{}", style.id);
                assert!(song.tracks.len() >= 3, "{}", style.id);
                for region in song.tracks.iter().flat_map(|t| &t.regions) {
                    assert!(!region.notes.is_empty() && !region.name.is_empty());
                    assert!(region
                        .notes
                        .iter()
                        .all(|n| n.start >= 0 && n.len > 0 && n.start < region.len));
                }
                let opened = load(&song);
                assert_eq!(opened.view().project, song, "{} was repaired", style.id);
                assert_eq!(opened.view().notice, None);
            }
        }
    }
}

#[test]
fn everybody_plays_in_the_key() {
    let scale = |root: u8, minor: bool| -> Vec<u8> {
        let steps = if minor {
            [0, 2, 3, 5, 7, 8, 10]
        } else {
            [0, 2, 4, 5, 7, 9, 11]
        };
        steps.iter().map(|s| (s + root) % 12).collect()
    };
    for root in 0..12 {
        let song = compose(&Brief {
            root,
            ..brief("pop in c major")
        });
        let lead = track(&song, &[Category::Leads, Category::Keys]);
        let known = scale(root, false);
        let notes = lead.regions.iter().flat_map(|r| &r.notes);
        assert!(
            notes.clone().all(|n| known.contains(&(n.key % 12))),
            "root {root}"
        );
    }
}

#[test]
fn the_bass_stays_low_and_the_tune_stays_where_it_can_be_sung() {
    for style in styles() {
        let song = compose(&Brief {
            style: style.id.clone(),
            length: Length::Full,
            root: 11,
            ..Brief::default()
        });
        let keys = |t: &Track| -> Vec<u8> {
            t.regions
                .iter()
                .flat_map(|r| r.notes.iter().map(|n| n.key))
                .collect()
        };
        let bass = keys(track(&song, &[Category::Bass]));
        assert!(
            bass.iter().all(|k| (28..=55).contains(k)),
            "{}: {bass:?}",
            style.id
        );
        // One note at a time.
        let bass = track(&song, &[Category::Bass]);
        for region in &bass.regions {
            assert!(
                region
                    .notes
                    .windows(2)
                    .all(|w| w[0].start + w[0].len <= w[1].start),
                "{}",
                style.id
            );
        }
    }
}

#[test]
fn a_song_has_a_shape_and_its_blocks_say_so() {
    let song = compose(&Brief {
        length: Length::Full,
        ..brief("house")
    });
    let chords = &song
        .tracks
        .iter()
        .max_by_key(|t| t.regions.len())
        .unwrap()
        .regions;
    let names: Vec<_> = chords.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        ["Intro", "Verse", "Chorus", "Verse", "Chorus", "Break", "Chorus", "Ending"]
    );
    // The sections of the song are the same ones, from the first bar to the last.
    let session = load(&song);
    let marked = session.view().sections.iter();
    let marked: Vec<_> = marked.map(|s| (s.name.as_str(), s.start, s.end)).collect();
    let chords = chords
        .iter()
        .map(|r| (r.name.as_str(), r.start, r.start + r.len));
    assert_eq!(marked, chords.collect::<Vec<_>>());
    // It grows: more is going on in a chorus than in the intro.
    let playing = |bar: Tick| {
        song.tracks
            .iter()
            .filter(|t| {
                t.regions
                    .iter()
                    .any(|r| r.start <= bar * BAR && r.start + r.len > bar * BAR)
            })
            .count()
    };
    assert!(playing(0) < playing(4) && playing(4) < playing(12));
    assert!(!song.cycle.on);
    let one_loop = compose(&Brief {
        length: Length::Loop,
        ..brief("house")
    });
    assert!(one_loop.cycle.on);
    assert!(one_loop.sections.is_empty(), "a loop has no form");
    let short = compose(&Brief {
        length: Length::Short,
        ..brief("house")
    });
    assert_eq!(short.sections.len(), 4);
}

#[test]
fn only_the_parts_that_are_wanted_are_written() {
    let song = compose(&Brief {
        parts: vec![Part::Lead],
        ..brief("jazz")
    });
    assert_eq!(song.tracks.len(), 1);
    // Nobody at all is not a song, so then everybody plays.
    assert!(
        compose(&Brief {
            parts: vec![],
            ..brief("jazz")
        })
        .tracks
        .len()
            > 3
    );
}

#[test]
fn a_brief_from_outside_is_put_right() {
    let wild = Brief {
        style: "no such style".into(),
        root: 255,
        tempo: f32::NAN,
        name: "x".repeat(5000),
        sounds: [(Part::Bass, "no-such-sound".to_string())].into(),
        parts: vec![Part::Bass; 500],
        ..Brief::default()
    };
    let song = compose(&wild);
    assert!(song.tempo.is_finite() && (40.0..=240.0).contains(&song.tempo));
    assert_eq!(song.tracks.len(), 1);
    assert_eq!(load(&song).view().project, song);
}

#[test]
fn songs_are_named_after_what_was_asked_for() {
    assert_eq!(
        brief("  lo-fi for a rainy night  ").name,
        "Lo-fi for a rainy night"
    );
    let long =
        brief("a very long wish that goes on and on and on about everything in the world").name;
    assert!(
        long.chars().count() <= 48 && !long.ends_with(' ') && long.starts_with("A very long wish")
    );
    // Cut where something has been said: "… electric piano and" would promise more.
    for (words, name) in [
        (
            "Lo-fi for a rainy night with electric piano and trumpet",
            "Lo-fi for a rainy night with electric piano",
        ),
        (
            "Something warm and quiet for the first day of the holidays",
            "Something warm and quiet for the first day",
        ),
        (
            "Neon synthwave with a slow, dark, heavy, endless, steady beat",
            "Neon synthwave with a slow, dark, heavy",
        ),
        // Whoever ends like that has said so.
        ("The one I long for", "The one I long for"),
    ] {
        assert_eq!(brief(words).name, name);
    }
    assert_eq!(brief("").name, "Pop in C major");
    // Without a name it is called what it is, whatever became of the first guess.
    let nameless = compose(&Brief {
        name: "  ".into(),
        style: "reggae".into(),
        root: 3,
        minor: true,
        ..Brief::default()
    });
    assert_eq!(nameless.name, "Reggae in Eb minor");
}

#[test]
fn every_style_is_as_loud_as_the_others_and_never_too_loud() {
    const RATE: f32 = 24_000.0;
    // Rendering takes a while, so every style has a thread of its own.
    std::thread::scope(|threads| {
        for style in styles() {
            threads.spawn(move || {
                let session = load(&compose(&Brief {
                    style: style.id.clone(),
                    length: Length::Loop,
                    minor: style.minor,
                    ..Brief::default()
                }));
                let Some(EngineCmd::Load { project }) = session.full_sync().into_iter().next()
                else {
                    panic!("no song");
                };
                let sound = rh_engine::render_project(&project, RATE);
                let side =
                    |i: usize| -> Vec<f32> { sound.iter().skip(i).step_by(2).copied().collect() };
                let loudness = rh_lab::loudness(&side(0), &side(1), RATE);
                let peak = rh_lab::db(rh_lab::peak(&sound));
                println!("{:<11} {loudness:>6.1} LUFS, peak {peak:>5.1} dB", style.id);
                assert!(rh_lab::finite(&sound) && peak < 0.0, "{}", style.id);
                assert!(
                    (-26.0..=-12.0).contains(&loudness),
                    "{}: {loudness}",
                    style.id
                );
            });
        }
    });
}
