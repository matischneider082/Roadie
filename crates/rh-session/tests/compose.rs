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
fn a_tempo_is_understood_however_people_write_it() {
    for words in [
        "pop at 90 bpm",
        "pop, 90 beats per minute",
        "pop with 90 beats a minute",
        "pop, tempo 90",
        "pop, tempo: 90",
        "pop with a tempo of 90",
        "pop with a tempo of about 90",
        "pop at 90",
        "pop at around 90",
        "pop in a tempo of 90",
        "pop at the beach at 90",
        "pop, bpm 90",
        "pop, bpm: 90",
        "pop, tempo - 90",
        "pop, BPM – 90",
        // The metre and the year stand before the word, and the number after it.
        "pop, 4/4, BPM: 90",
        "pop, time 4/4, BPM 90",
        "pop 4/4 bpm 90",
        "pop 4/4,90 bpm",
        "pop 1985, BPM: 90",
    ] {
        let told = understand(words);
        assert_eq!(told.heard, ["Pop", "90 bpm"], "{words}");
        assert_eq!(told.brief.tempo, 90.0, "{words}");
    }
    // The clock, a year and a street are none.
    for words in [
        "pop at 7 in the morning",
        "pop at 1999",
        "pop for 90 people",
        "pop infbpm",
        "pop nan bpm",
    ] {
        assert_eq!(understand(words).heard, ["Pop"], "{words}");
    }
}

#[test]
fn a_tempo_between_two_numbers_is_read_whole() {
    for words in [
        "pop at 92.5 bpm",
        "pop at 92,5 bpm",
        "pop, 92.5bpm",
        "pop, tempo 92.5",
        "pop at 92.5.",
    ] {
        let told = understand(words);
        assert_eq!(told.heard, ["Pop", "92.5 bpm"], "{words}");
        assert_eq!(told.brief.tempo, 92.5, "{words}");
    }
}

#[test]
fn a_key_is_understood_however_people_write_it() {
    for (words, key) in [
        ("pop in the key of E", "E major"),
        ("pop, key: E", "E major"),
        ("pop, key of F sharp", "F# major"),
        ("pop in the key of A", "A major"),
        ("pop in A", "A major"),
        ("pop in A please", "A major"),
        ("pop in the key of A minor", "A minor"),
        ("pop in D♭ major", "Db major"),
        ("pop in E♭", "Eb major"),
        ("pop in F♯ minor", "F# minor"),
        ("pop, key - F#", "F# major"),
        ("pop, Key – C minor", "C minor"),
        ("pop, C (minor)", "C minor"),
        ("pop in C, minor", "C minor"),
        ("pop in A (minor)", "A minor"),
        ("pop in Fm", "F minor"),
        ("pop in Am", "A minor"),
        ("pop, key: Bbm", "Bb minor"),
        ("pop, F#m", "F# minor"),
        ("pop, Cmaj", "C major"),
        ("pop, Bmin", "B minor"),
    ] {
        assert_eq!(understand(words).heard, ["Pop", key], "{words}");
    }
    assert_eq!(
        understand("pop in A with piano").heard,
        ["Pop", "A major", "Piano"]
    );
    assert_eq!(
        understand("pop in A 90 bpm").heard,
        ["Pop", "90 bpm", "A major"]
    );
    assert_eq!(
        understand("pop, key - C, tempo - 90").heard,
        ["Pop", "90 bpm", "C major"]
    );
    for words in [
        "pop in a 90s club",
        "pop in a 12 bar form",
        "pop in a car",
        "pop in a no-nonsense way",
        "pop for 3 am",
        "I am a pop fan",
        "pop for FM radio",
        "pop in FM quality",
    ] {
        assert_eq!(understand(words).heard, ["Pop"], "{words}");
    }
    assert_eq!(
        understand("pop in a (minor) key").heard,
        ["Pop", "Minor key"]
    );
    assert_eq!(understand("pop in a (slow) groove").heard, ["Pop", "Slow"]);
}

#[test]
fn an_article_before_a_tempo_is_not_a_key_and_an_a_before_a_pause_is_one() {
    for words in [
        "pop in a 90 bpm groove",
        "pop in a 90bpm groove for studying",
        "pop in a 90 beats per minute groove",
    ] {
        assert_eq!(understand(words).heard, ["Pop", "90 bpm"], "{words}");
    }
    for words in [
        "pop in A, 90 bpm",
        "pop in A 90 bpm with friends",
        "pop in A, 90 bpm, for studying",
        "pop, 90 bpm, in A.",
    ] {
        let heard = understand(words).heard;
        assert_eq!(heard, ["Pop", "90 bpm", "A major"], "{words}");
    }
    for (words, heard) in [
        ("pop in A, slow and quiet", ["Pop", "Slow", "A major"]),
        ("pop in A (slow)", ["Pop", "Slow", "A major"]),
        ("pop in A\nslow", ["Pop", "Slow", "A major"]),
        ("pop in A - slow", ["Pop", "Slow", "A major"]),
        ("pop in A no drums", ["Pop", "A major", "No drums"]),
    ] {
        assert_eq!(understand(words).heard, heard, "{words}");
    }
}

#[test]
fn every_recorded_instrument_can_be_asked_for() {
    for (words, heard, part, sound) in [
        (
            "accordion",
            "Accordion",
            Part::Chords,
            "cobblestone-accordion",
        ),
        (
            "a church organ",
            "Pipe organ",
            Part::Chords,
            "stone-nave-organ",
        ),
        (
            "harpsichord",
            "Harpsichord",
            Part::Chords,
            "baroque-parlour",
        ),
        ("harp", "Harp", Part::Chords, "gilded-harp"),
        (
            "an upright piano",
            "Upright piano",
            Part::Chords,
            "parlour-upright",
        ),
        (
            "bass guitar",
            "Bass guitar",
            Part::Bass,
            "studio-finger-bass",
        ),
        (
            "an electric bass",
            "Electric bass",
            Part::Bass,
            "studio-finger-bass",
        ),
        ("horns", "Brass", Part::Pad, "golden-horn-section"),
        ("a choir", "Choir", Part::Pad, "cathedral-choir"),
        ("violin", "Violin", Part::Lead, "candlelit-violin"),
        ("clarinet", "Clarinet", Part::Lead, "midnight-clarinet"),
        ("oboe", "Oboe", Part::Lead, "chamber-oboe"),
        ("bassoon", "Bassoon", Part::Lead, "oak-bassoon"),
        ("a french horn", "French horn", Part::Lead, "highland-horn"),
        ("marimba", "Marimba", Part::Lead, "rosewood-marimba"),
        ("celesta", "Celesta", Part::Lead, "music-room-celesta"),
        ("mouth harp", "Harmonica", Part::Lead, "reed-harp"),
        ("blues harp", "Harmonica", Part::Lead, "reed-harp"),
    ] {
        let told = understand(&format!("pop with {words}"));
        assert_eq!(told.heard, ["Pop", heard], "{words}");
        assert_eq!(told.brief.sounds, [(part, sound.to_string())].into());
        assert!(told.missing.is_empty(), "{words}: {:?}", told.missing);
        let song = compose(&told.brief);
        assert!(song.tracks.iter().any(|t| t.patch.id == sound), "{words}");
    }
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
fn it_names_the_instruments_it_does_not_have() {
    let missing = |words| understand(words).missing;
    assert_eq!(
        missing("pop with banjo"),
        ["Roadie has no banjo yet, so another instrument plays."]
    );
    assert_eq!(
        missing("folk with a mandolin, a ukulele and a banjo"),
        ["Roadie has no banjo, mandolin or ukulele yet, so other instruments play."]
    );
    assert!(missing("bluegrass without banjo").is_empty());
}

#[test]
fn whoever_wants_less_does_not_get_more() {
    let heard = |words| understand(words).heard;
    for (words, without) in [
        ("pop without a piano", &["No piano"][..]),
        ("pop w/o piano", &["No piano"]),
        ("pop, no piano or guitar", &["No piano", "No guitar"]),
        ("pop, no piano/guitar", &["No piano", "No guitar"]),
        ("pop, no piano and guitar", &["No piano", "No guitar"]),
        ("pop, no piano & guitar", &["No piano", "No guitar"]),
        (
            "pop, no piano, guitar or French horn",
            &["No piano", "No guitar", "No French horn"],
        ),
        ("pop without any strings", &["No strings"]),
        ("pop, no vocals", &[]),
        ("pop, no rap", &[]),
        ("pop, no banjo or mandolin", &[]),
    ] {
        assert_eq!(heard(words)[0], "Pop", "{words}");
        assert_eq!(heard(words)[1..], *without, "{words}");
        assert_eq!(understand(words).missing, [""; 0], "{words}");
    }
    // Ambient has no drums of its own, so only whoever asks for them gets some.
    let has_drums = |words| brief(words).parts.contains(&Part::Drums);
    for words in [
        "ambient with a beat",
        "ambient with beats",
        "ambient and percussion",
    ] {
        assert!(has_drums(words), "{words}");
    }
    assert!(!has_drums("ambient"));
    for words in [
        "ambient without a beat",
        "ambient, no beats",
        "ambient, no piano or drums",
    ] {
        assert!(!has_drums(words), "{words}");
    }
    // Only what belongs to it is left out.
    assert_eq!(heard("pop, no bass guitar"), ["Pop", "No bass"]);
    for words in ["pop without drums or a bass", "pop, no drums, bass"] {
        assert_eq!(heard(words), ["Pop", "No drums", "No bass"], "{words}");
    }
    for words in [
        "pop, no drums, trumpet",
        "pop, no drums and a trumpet",
        "pop, no drums, with trumpet",
    ] {
        assert_eq!(heard(words), ["Pop", "Trumpet", "No drums"], "{words}");
    }
    assert_eq!(understand("pop with vocals, no banjo").missing.len(), 1);
}

/// Who can be heard in the sounds that the styles use, as somebody would say who listens to them.
const HEARD_IN: &[(&str, &[&str])] = &[
    (
        "guitar",
        &[
            "arena-crunch",
            "bachata-silk",
            "chorus-coast",
            "dust-road-twang",
            "echo-yard",
            "highlife-sparkle",
            "iron-hall",
            "lonely-steel",
            "nylon-evening",
            "porch-light",
            "riverbank-steel",
            "rust-and-honey",
            "soft-electric",
            "steel-front-porch",
            "terracotta-nylon",
        ],
    ),
    (
        "acoustic guitar",
        &[
            "nylon-evening",
            "riverbank-steel",
            "steel-front-porch",
            "terracotta-nylon",
        ],
    ),
    (
        "electric guitar",
        &[
            "arena-crunch",
            "bachata-silk",
            "chorus-coast",
            "dust-road-twang",
            "echo-yard",
            "highlife-sparkle",
            "iron-hall",
            "lonely-steel",
            "porch-light",
            "rust-and-honey",
            "soft-electric",
        ],
    ),
    ("lead guitar", &["lonely-steel", "rust-and-honey"]),
    (
        "piano",
        &[
            "candlelight-grand",
            "closing-credits",
            "first-snow",
            "glass-causeway",
            "haunted-hallway",
            "juke-upright",
            "lazy-river-keys",
            "midnight-tines",
            "montuno-grand",
            "open-grand",
            "piano-at-six",
            "satin-keys",
            "skyline-grand",
            "suitcase-soul",
            "velvet-lounge",
            "velvet-room",
            "winter-garden",
        ],
    ),
    (
        "electric piano",
        &[
            "lazy-river-keys",
            "midnight-tines",
            "satin-keys",
            "skyline-grand",
            "suitcase-soul",
            "velvet-lounge",
            "velvet-room",
        ],
    ),
    (
        "organ",
        &[
            "bubble-organ",
            "highway-organ",
            "hollow-organ-bass",
            "sunday-menace",
            "sunday-organ",
        ],
    ),
    (
        "strings",
        &[
            "amber-cello",
            "closing-credits",
            "concert-strings",
            "silver-screen-strings",
            "velvet-strings",
            "wide-curtain",
        ],
    ),
    (
        "synth",
        &[
            "bedroom-sub",
            "breathy-lead",
            "deep-sub-bass",
            "dembow-low",
            "glass-pad",
            "mellow-lead",
            "neon-lift",
            "night-drive-bass",
            "rubber-pulse",
            "silk-lead",
            "speedboat-lead",
            "trunk-rattler",
            "warehouse-stab",
            "warm-analog-pad",
        ],
    ),
    (
        "synth bass",
        &["bedroom-sub", "deep-sub-bass", "night-drive-bass"],
    ),
    ("upright bass", &["baby-upright", "old-oak-bass"]),
    ("double bass", &["baby-upright", "old-oak-bass"]),
    ("brass", &["sunset-brass"]),
    ("trumpet", &["streetlight-trumpet"]),
    ("sax", &["corner-booth-sax"]),
    ("flute", &["morning-mist-flute"]),
    ("cello", &["amber-cello"]),
    ("harmonica", &["reed-harp"]),
    (
        "vibraphone",
        &[
            "after-hours-vibes",
            "balcony-pluck",
            "slow-halo",
            "slow-jam-bells",
        ],
    ),
];

#[test]
fn what_somebody_refuses_is_in_no_song() {
    for &(name, heard_in) in HEARD_IN {
        let told = understand(&format!("no {name}"));
        for style in styles() {
            let usual = understand("").styles[&style.id].clone();
            for seed in 1..=8 {
                let brief = Brief {
                    seed,
                    ..told.styles[&style.id].clone()
                };
                let song = compose(&brief);
                let sounds = |song: &Project| -> Vec<String> {
                    song.tracks.iter().map(|t| t.patch.id.clone()).collect()
                };
                let found = sounds(&song);
                assert!(
                    !found.iter().any(|id| heard_in.contains(&id.as_str())),
                    "{}, no {name}: {found:?}",
                    style.id
                );
                // Everybody else is there as before.
                assert_eq!(brief.parts, usual.parts, "{}, no {name}", style.id);
                let before = sounds(&compose(&Brief {
                    seed,
                    ..usual.clone()
                }));
                for (now, before) in found.iter().zip(&before) {
                    assert!(
                        now == before || brief.sounds.values().any(|id| id == now),
                        "{}, no {name}: {now} for {before}",
                        style.id
                    );
                }
            }
        }
    }
    // Only where it would have been heard does another sound take its place.
    assert!(brief("pop, no trumpet").sounds.is_empty());
    // Nor does a guitar for the chords go because nobody wants one for the tune.
    assert_eq!(
        understand("rock, no lead guitar").heard,
        ["Rock", "No lead guitar"]
    );
    assert_eq!(
        brief("rock, no lead guitar").sounds,
        [(Part::Lead, "speedboat-lead".to_string())].into()
    );
    assert_eq!(
        brief("rock with lead guitar").sounds,
        [(Part::Lead, "rust-and-honey".to_string())].into()
    );
    assert_eq!(
        brief("country, no electric guitar").sounds,
        [
            (Part::Chords, "riverbank-steel".to_string()),
            (Part::Lead, "reed-harp".to_string())
        ]
        .into()
    );
    // Who was asked for stays.
    let told = understand("folk with piano, no guitar");
    assert_eq!(told.heard, ["Country and folk", "Piano", "No guitar"]);
    assert_eq!(told.brief.sounds[&Part::Chords], "candlelight-grand");
}

#[test]
fn whoever_is_named_alone_plays_with_nobody_but_who_was_named_too() {
    use Part::{Bass, Chords, Drums, Lead, Pad};
    let piano = "candlelight-grand";
    let guitar = "riverbank-steel";
    for (words, parts, sounds) in [
        (
            "pop, solo piano",
            &[Chords, Lead][..],
            &[(Chords, piano), (Lead, piano)][..],
        ),
        (
            "pop, just a piano",
            &[Chords, Lead],
            &[(Chords, piano), (Lead, piano)],
        ),
        (
            "pop with only an acoustic guitar",
            &[Chords, Lead],
            &[(Chords, guitar), (Lead, guitar)],
        ),
        (
            "rock with just a guitar, bass and drums",
            &[Drums, Bass, Chords, Lead],
            &[(Chords, guitar), (Lead, guitar)],
        ),
        (
            "jazz trio, just a piano, a bass and drums",
            &[Drums, Bass, Chords, Lead],
            &[(Chords, piano), (Lead, piano)],
        ),
        (
            "lofi with just a piano and a beat",
            &[Drums, Chords, Lead],
            &[(Chords, piano), (Lead, piano)],
        ),
        (
            "pop, just a piano and a violin",
            &[Chords, Lead],
            &[(Chords, piano), (Lead, "candlelit-violin")],
        ),
        (
            "pop, only a piano and strings",
            &[Chords, Pad, Lead],
            &[
                (Chords, piano),
                (Pad, "silver-screen-strings"),
                (Lead, piano),
            ],
        ),
        (
            "pop, just a flute",
            &[Lead],
            &[(Lead, "morning-mist-flute")],
        ),
        (
            "pop, not just a piano",
            &[Drums, Bass, Chords, Pad, Lead],
            &[(Chords, piano)],
        ),
        (
            "pop with just a beat",
            &[Drums, Bass, Chords, Pad, Lead],
            &[],
        ),
    ] {
        let told = understand(words);
        let sounds = sounds.iter().map(|(part, id)| (*part, id.to_string()));
        assert_eq!(told.brief.parts, parts, "{words}");
        assert_eq!(told.brief.sounds, sounds.collect(), "{words}");
        assert_eq!(told.missing, [""; 0], "{words}");
    }
    assert_eq!(
        understand("pop, just a piano and a violin").heard,
        ["Pop", "Piano", "Violin"]
    );
}

#[test]
fn a_second_instrument_for_one_part_plays_the_tune_or_it_says_that_there_is_no_room() {
    use Part::{Chords, Lead, Pad};
    for (words, heard, sounds) in [
        (
            "pop with piano and guitar",
            &["Pop", "Piano", "Guitar"][..],
            &[(Chords, "candlelight-grand"), (Lead, "riverbank-steel")][..],
        ),
        (
            "pop with an acoustic guitar and an electric guitar",
            &["Pop", "Acoustic guitar", "Electric guitar"],
            &[(Chords, "riverbank-steel"), (Lead, "soft-electric")],
        ),
        // Not a pad that swells for a tune.
        (
            "pop with synth and strings",
            &["Pop", "Strings", "Synth"],
            &[(Pad, "silver-screen-strings"), (Lead, "mellow-lead")],
        ),
        (
            "pop with piano, guitar solo and guitar",
            &["Pop", "Guitar solo", "Piano"],
            &[(Chords, "candlelight-grand"), (Lead, "rust-and-honey")],
        ),
        // The same one again is nobody new.
        (
            "pop with electric piano, and the piano sounds old",
            &["Pop", "Electric piano"],
            &[(Chords, "suitcase-soul")],
        ),
        (
            "pop with brass, and the horns are loud",
            &["Pop", "Brass"],
            &[(Pad, "golden-horn-section")],
        ),
    ] {
        let told = understand(words);
        let sounds = sounds.iter().map(|(part, id)| (*part, id.to_string()));
        assert_eq!(told.heard, heard, "{words}");
        assert_eq!(told.brief.sounds, sounds.collect(), "{words}");
    }
    for (words, sentence) in [
        ("pop with piano and guitar", None),
        (
            "pop with electric piano, and the piano sounds old",
            None,
        ),
        (
            "pop with piano, guitar and trumpet",
            Some("There is one instrument for each part, so Roadie leaves out the guitar."),
        ),
        (
            "pop with trumpet and sax",
            Some("There is one instrument for each part, so Roadie leaves out the saxophone."),
        ),
        (
            "pop with a steel guitar and a French horn",
            Some("There is one instrument for each part, so Roadie leaves out the French horn."),
        ),
        (
            "pop with a double bass and a synth bass",
            Some("There is one instrument for each part, so Roadie leaves out the synth bass."),
        ),
        // A kind of pop, and not an instrument that somebody would miss.
        ("synth-pop with piano, strings and trumpet", None),
        (
            "pop with a synth, piano, strings and trumpet",
            Some("There is one instrument for each part, so Roadie leaves out the synth."),
        ),
        (
            "pop with piano, guitar, trumpet, sax and flute",
            Some("There is one instrument for each part, so Roadie leaves out the guitar, the saxophone and the flute."),
        ),
    ] {
        assert_eq!(
            understand(words).missing,
            sentence.into_iter().collect::<Vec<_>>(),
            "{words}"
        );
    }
}

#[test]
fn it_says_that_every_song_has_four_beats_to_the_bar() {
    let only = "Roadie writes songs in 4/4 only so far: four beats to the bar.";
    for words in [
        "a slow waltz",
        "reggae in 6/8",
        "pop (3/4)",
        "jazz in 5/4, fast",
        "pop in 3/4,90 bpm",
    ] {
        assert_eq!(understand(words).missing, [only], "{words}");
    }
    for words in ["pop in 4/4", "open 24/7", "a song for 9/11"] {
        assert!(understand(words).missing.is_empty(), "{words}");
    }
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
