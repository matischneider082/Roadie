//! A guitar played by hand, with everything that makes it hard to follow. The files are made up by
//! `examples/made_playing.rs`, which says in words what is played in each of them. The difficulties are real:
//! they are what a Jamstik Core sends when it is played by hand.
//!
//! Whoever has a recording of their own can try it, see [`somebody_really_playing`].

mod common;
use common::recording::*;
use rh_guitar::{chord_name, GuitarInput, InputEvent};
use rh_model::*;
use std::path::PathBuf;
use GuitarMode::{Mpe, Multi, Single};

const X: Option<u8> = None;

fn chord(player: &Player) -> Option<String> {
    chord_name(&player.keys())
}

// ------------------------------------------------------------------- modes, strings, bend range

/// Position II, no announcement, and the very first thing heard is a chord. Channel 1 is the high e.
#[test]
fn c_seventh_in_the_first_position_with_the_switch_in_two() {
    let mut player = Player::new("chords-ii");
    player.until(0.1);
    assert_eq!(player.input.mode(), Multi);
    assert!(player.input.mode_known() && player.input.high_first());
    assert_eq!(player.input.bend_range(), 2.0);
    assert_eq!(player.keys(), [48, 52, 58, 60]);
    assert_eq!(
        player.frets(),
        [X, Some(3), Some(2), Some(3), Some(1), X],
        "a finger for every string"
    );
    assert_eq!(chord(&player).as_deref(), Some("C7"));
    assert!(player.heard.iter().all(|note| note.played.is_some()));
    player.play_out();
    assert_eq!(player.modes(), [Multi]);
}

/// Position III. The chord starts a moment after the switch arrives there.
#[test]
fn a_major_with_the_switch_in_three() {
    let mut player = Player::new("chords-iii");
    player.until(0.35);
    assert_eq!((player.input.mode(), player.modes()), (Mpe, vec![Mpe]));
    player.until(1.5);
    assert_eq!(player.input.bend_range(), 48.0);
    assert_eq!(player.keys(), [45, 52, 57, 61]);
    assert_eq!(player.frets(), [X, Some(0), Some(2), Some(2), Some(2), X]);
    assert_eq!(chord(&player).as_deref(), Some("A"));
    player.until(4.5);
    assert_eq!(player.keys(), [42, 52, 57, 61]);
    assert_eq!(player.frets(), [Some(2), X, Some(2), Some(2), Some(2), X]);
    assert_eq!(chord(&player).as_deref(), Some("F#m7"));
}

/// The same position with nothing announced: the app was started after the guitar.
#[test]
fn position_three_is_recognised_from_the_chord_alone() {
    let frets = |name: &str| {
        let mut player = Player::new(name);
        player.until(0.06);
        assert_eq!(
            (player.input.mode(), player.input.bend_range()),
            (Mpe, 48.0)
        );
        assert!(player.input.mode_known() && player.input.high_first());
        let shape = (player.frets(), chord(&player));
        player.play_out();
        assert_eq!(player.modes(), [Mpe], "{name}");
        shape
    };
    let f_major_seventh = [X, X, Some(3), Some(2), Some(1), Some(0)];
    assert_eq!(
        frets("seventh-iii"),
        (f_major_seventh, Some("Fmaj7".into()))
    );
    assert_eq!(frets("ninth-iii"), (f_major_seventh, Some("Fmaj7".into())));
}

/// From II to I, back through II into III, and to II again, all within six seconds and with the strings
/// ringing. Every position is right before the next note.
#[test]
fn the_switch_being_flipped() {
    let mut player = Player::new("switch");
    // Before this the guitar was in II, but the app has only just started.
    player.until(0.5);
    assert!(!player.input.mode_known(), "I or II, no telling yet");
    player.until(3.0);
    assert_eq!(player.modes(), [Single]);
    player.until(5.215);
    assert_eq!(player.modes(), [Single, Multi]);
    player.until(5.5);
    assert_eq!(player.modes(), [Single, Multi, Mpe]);
    player.until(5.83);
    assert_eq!(player.modes(), [Single, Multi, Mpe, Multi]);
    assert!(player.keys().is_empty(), "nothing hangs");
    assert_eq!(
        player.input.bend_range(),
        2.0,
        "the 48 of a moment ago is forgotten"
    );
    // The A string rumbles, then a D power chord.
    player.until(6.9);
    assert_eq!(player.frets(), [X, X, Some(0), Some(2), Some(3), X]);
    assert_eq!(chord(&player).as_deref(), Some("D5"));
    player.play_out();
    assert_eq!(player.modes(), [Single, Multi, Mpe, Multi]);
}

/// Start listening in the middle, at any note: how long until the reading is right? Returns how many starts
/// there were.
fn listen_from_any_note(name: &str, messages: &[Message], mode: GuitarMode) -> usize {
    let notes = messages.iter().filter(|m| m.is_note_on()).map(|m| m.at);
    let mut starts = 0;
    for note in notes {
        starts += 1;
        let mut input = GuitarInput::new();
        let mut wildest = 0.0f32;
        let from = messages.iter().filter(|m| m.at >= note - 0.2);
        for message in from.take_while(|m| m.at <= note + 1.0) {
            input.feed(&message.bytes, message.at, &mut |event| {
                if let InputEvent::Play(PerfEvent::Bend { semis, .. }) = event {
                    wildest = wildest.max(semis.abs());
                }
            });
            if message.at > note + 0.25 {
                assert!(
                    input.mode() == mode && input.high_first(),
                    "{name} from {note}, still wrong at {}",
                    message.at
                );
            }
        }
        assert!(
            wildest < 1.6,
            "{name} from {note}: a howl of {wildest} semitones, from a bend read 24 times too far"
        );
    }
    starts
}

#[test]
fn listening_from_any_note_on() {
    let excerpts = [
        ("chords-ii", Multi),
        ("octaves-ii", Multi),
        ("arpeggio-ii", Multi),
        ("soft-iii", Mpe),
        ("hammer-iii", Mpe),
        ("bends-iii", Mpe),
        ("release-iii", Mpe),
        ("seventh-iii", Mpe),
        ("ninth-iii", Mpe),
    ];
    let starts = excerpts.map(|(name, mode)| listen_from_any_note(name, &load(name), mode));
    assert!(starts.iter().sum::<usize>() > 80);
}

// ------------------------------------------------------------------------------- ghosts and notes

/// Bass notes and octaves higher up the neck. Now and then another string shakes along.
#[test]
fn muted_strings_beside_loud_ones_are_silent() {
    let mut player = Player::new("octaves-ii");
    player.play_out();
    // An open A string 4 ms after a loud note next to it, and a finger landing on the D string as that is let
    // go.
    assert_eq!(player.ghosts(), [(45, 5), (60, 7)]);
    assert!(player.heard.len() > 15);
}

/// A line that dies away on one fret, down to velocity 4, and a soft third above it.
#[test]
fn a_deliberate_fade_is_kept_to_the_last_note() {
    let mut player = Player::new("soft-iii");
    player.play_out();
    assert_eq!(player.ghosts(), []);
    let velocities: Vec<u8> = player.heard.iter().map(|note| note.vel).collect();
    assert_eq!(velocities, [22, 36, 29, 20, 13, 8, 5, 4, 25, 9, 6]);
    let loud: Vec<u8> = player.heard.iter().map(|n| n.played.unwrap().2).collect();
    assert!(loud[1..8].is_sorted_by(|a, b| a > b), "{loud:?}");
    assert!(loud[6] < 40, "soft stays soft: {loud:?}");
}

/// The blue third: G hammered up to G sharp, three times, with velocities from 12 down to 6.
#[test]
fn hammer_ons_are_never_ghosts() {
    let mut player = Player::new("hammer-iii");
    player.play_out();
    assert_eq!(player.ghosts(), []);
    let hammered: Vec<_> = player.heard.iter().filter(|n| n.key == 68).collect();
    assert_eq!(hammered.len(), 3);
    for note in hammered {
        let (string, fret, loud) = note.played.unwrap();
        assert_eq!((string, fret), (2, 9));
        assert!(loud >= 25, "the string was ringing already: {note:?}");
    }
}

/// An arpeggio that moves up and down while its strings ring. Strings that are not plucked again slide
/// along, reported with velocities 6 to 15, and must not fall silent.
#[test]
fn ringing_strings_slide_along_with_the_chord() {
    let mut player = Player::new("arpeggio-ii");
    player.until(1.25);
    assert_eq!(player.keys(), [66, 69], "the G string is at the 11th fret");
    player.until(1.45);
    assert_eq!(chord(&player).as_deref(), Some("F#m/C#"));
    player.play_out();
    assert_eq!(player.ghosts(), []);
    let slid = |key, vel| player.heard.iter().any(|n| (n.key, n.vel) == (key, vel));
    assert!(slid(66, 8) && slid(64, 6) && slid(66, 7) && slid(69, 15));
}

/// The G string loses contact for 12 ms as the hand moves up, comes back with velocity 6, and rings for half
/// a second.
#[test]
fn a_string_that_skips_while_sliding_is_not_lost() {
    let mut player = Player::new("shift-ii");
    player.until(1.7);
    assert_eq!(player.keys(), [61, 66], "C sharp and F sharp");
    assert_eq!(player.ghosts(), []);
}

/// Fingers leaving strings, a rumble below the lowest string, and an impossible twenty-second fret between
/// real notes.
#[test]
fn noises_of_hands_moving_are_silent() {
    let mut player = Player::new("release-iii");
    player.play_out();
    assert_eq!(
        player.ghosts(),
        [(39, 2), (40, 1), (40, 3), (50, 2), (77, 2)]
    );
    let softest = player.heard.iter().filter(|n| n.played.is_some());
    assert_eq!(
        softest.map(|n| n.vel).min(),
        Some(7),
        "in a chord, and kept"
    );
}

/// In mode I the guitar loses count of a ringing high B four times in a row.
#[test]
fn a_fluttering_octave_does_not_cut_the_note_short() {
    let mut player = Player::new("melody-i");
    player.until(11.4);
    let played = |player: &Player| player.heard.iter().filter(|n| n.played.is_some()).count();
    let before = played(&player);
    assert_eq!(player.keys(), [71]);
    for at in [11.49, 11.52, 11.57, 11.7] {
        player.until(at);
        assert_eq!(player.keys(), [71], "still ringing at {at}");
    }
    assert_eq!(played(&player), before);
    player.until(11.9);
    assert!(player.keys().is_empty());
    player.until(12.1);
    assert_eq!(player.keys(), [71], "plucked for real, hard");
    player.play_out();
    assert_eq!(player.modes(), [Single]);
}

// ------------------------------------------------------------------------------ pitch and loudness

#[test]
fn chord_names_follow_a_bent_note() {
    let mut player = Player::new("bends-iii");
    player.until(0.1);
    assert_eq!(player.keys(), [63]);
    // The next fret, pushed up by more than a semitone.
    player.until(0.8);
    let string = player.input.strings()[2];
    assert_eq!((string.key, string.fret), (64, 9));
    assert!((1.0..1.5).contains(&string.bend), "{string:?}");
    assert_eq!(player.keys(), [65]);
    // Then the D string, more than half a semitone flat of the key the guitar names.
    player.until(1.65);
    assert_eq!(player.keys(), [59]);
}

/// Mode I sends the bends of all strings on one channel. A chord must not warble between them.
#[test]
fn chords_in_position_one_hold_still() {
    let mut player = Player::new("chords-i");
    player.play_out();
    assert_eq!(player.modes(), [Single]);
    let mut sounding = 0;
    let mut last = 0.0f32;
    for event in &player.log {
        match event {
            InputEvent::Play(PerfEvent::On { .. }) => (sounding, last) = (sounding + 1, 0.0),
            InputEvent::Play(PerfEvent::Off { .. }) => sounding -= 1,
            InputEvent::Play(PerfEvent::Bend { semis, .. }) if sounding > 1 => {
                assert!((semis - last).abs() < 0.16, "from {last} to {semis}");
                last = *semis;
            }
            _ => {}
        }
    }
}

/// After a few chords every string is heard in tune, while the tuner still sees how far off it is.
#[test]
fn the_strings_come_into_tune() {
    let mut player = Player::new("arpeggio-ii");
    player.play_out();
    let mut bend = 0.0f32;
    let mut settled = vec![];
    for event in &player.log {
        match event {
            InputEvent::Play(PerfEvent::Bend { semis, .. }) => bend = *semis,
            // Notes that end nearer to another key were slid there.
            InputEvent::Play(PerfEvent::Off { .. }) if bend.abs() < 0.5 => settled.push(bend.abs()),
            _ => {}
        }
    }
    let average = |notes: &[f32]| notes.iter().sum::<f32>() / notes.len() as f32;
    let (early, late) = (
        average(&settled[..5]),
        average(&settled[settled.len() - 8..]),
    );
    assert!(early > 0.08, "as the guitar is: {settled:?}");
    assert!(late < 0.05, "as it should be: {settled:?}");
    let raw = player
        .input
        .strings()
        .map(|s| if s.on { s.bend } else { 0.0 });
    assert!(raw.iter().any(|bend| *bend > 0.05), "{raw:?}");
}

/// Position III streams string envelopes. They start at full level whatever the velocity.
#[test]
fn envelopes_fade_every_string_by_itself() {
    let mut player = Player::new("seventh-iii");
    player.until(2.5);
    let levels = player.input.strings().map(|s| (s.on, s.level));
    for string in [1, 2, 3, 4] {
        let (on, level) = levels[string - 1];
        assert!(on && level < 0.4, "string {string}: {level}");
    }
    let exprs = player.log.iter().filter_map(|event| match event {
        InputEvent::Play(PerfEvent::Expr { value, .. }) => Some(*value),
        _ => None,
    });
    assert!(exprs.clone().count() > 40);
    assert!(exprs.clone().all(|value| (0.0..=1.0).contains(&value)));
    assert!(
        !player
            .log
            .iter()
            .any(|e| matches!(e, InputEvent::Control { .. })),
        "nothing here is a knob"
    );
}

/// Everything, one file after another: loudness uses the whole range and keeps the player's accents, although
/// half of all notes arrive with velocities under 25 of 127 and hardly any over 60.
#[test]
fn the_players_own_range_fills_the_sound() {
    let mut player = Player::new("chords-ii");
    player.play_out();
    let mut start = 10.0;
    for name in [
        "octaves-ii",
        "chords-iii",
        "arpeggio-ii",
        "hammer-iii",
        "seventh-iii",
        "arpeggio-ii",
        "octaves-ii",
    ] {
        for message in load(name) {
            let at = message.at + start;
            player.feed(Message { at, ..message });
        }
        start += 20.0;
    }
    let mut loud: Vec<u8> = player
        .heard
        .iter()
        .skip(10)
        .filter_map(|note| Some(note.played?.2))
        .collect();
    loud.sort_unstable();
    let at = |share: usize| loud[loud.len() * share / 100];
    assert!((25..=55).contains(&at(5)), "soft {}", at(5));
    assert!((65..=95).contains(&at(50)), "usual {}", at(50));
    assert!((105..=120).contains(&at(95)), "hard {}", at(95));
}

// ------------------------------------------------------------------------------ a person playing

/// The same on recordings of a person, which stay with that person. They are `*.csv` like the files here, in a
/// folder of your own. A name that ends in `-i`, `-ii` or `-iii` says where the guitar's switch was all the
/// time.
///
/// ```text
/// MY_PLAYING=<folder> cargo test -p rh-guitar --test recordings -- --ignored
/// ```
///
/// What should come out can be written down in `expected.txt` next to them, one thing a line: the file, what to
/// look at, after how many seconds (or `end`), and what it is then. Notes, keys and frets are as in the tests
/// above, frets from the low E with `x` for a silent string.
///
/// ```text
/// my-song-ii  keys    1.5  48 52 58 60
/// my-song-ii  frets   1.5  x 3 2 3 1 x
/// my-song-ii  chord   1.5  C7
/// my-song-ii  modes   end  Multi
/// my-song-ii  ghosts  end  45:5 60:7
/// ```
#[test]
#[ignore = "needs a recording of somebody playing, in the folder named by MY_PLAYING"]
fn somebody_really_playing() {
    let folder = std::env::var_os("MY_PLAYING").expect("MY_PLAYING names a folder");
    let folder = PathBuf::from(folder);
    let files = std::fs::read_dir(&folder).expect("a folder that can be read");
    let files = files.map(|file| file.expect("a file").path());
    let mut files: Vec<PathBuf> = files
        .filter(|path| path.extension().is_some_and(|kind| kind == "csv"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no *.csv in {}", folder.display());
    let mut notes = 0;
    for path in &files {
        let name = path.file_stem().unwrap().to_string_lossy();
        let messages = read(path);
        let position = match name.rsplit('-').next() {
            Some("i") => Some(Single),
            Some("ii") => Some(Multi),
            Some("iii") => Some(Mpe),
            _ => None,
        };
        if let Some(mode) = position.filter(|mode| *mode != Single) {
            listen_from_any_note(&name, &messages, mode);
        }
        let mut player = Player::with_messages(messages, InputConfig::default());
        player.play_out();
        if let Some(mode) = position {
            assert_eq!(player.input.mode(), mode, "{name}");
        }
        for (key, vel) in player.ghosts() {
            assert!(vel < 20, "{name}: key {key} at {vel} is no ghost");
        }
        let ghosts = player.ghosts().len();
        assert!(ghosts * 3 <= player.heard.len(), "{name}: {ghosts} ghosts");
        notes += player.heard.len();
        // Whatever sounds ends when the guitar is unplugged, and every note ends once.
        let (input, log) = (&mut player.input, &mut player.log);
        input.release_all(&mut |event| log.push(event));
        let mut sounding = std::collections::HashSet::new();
        for event in &player.log {
            match event {
                InputEvent::Play(PerfEvent::On { note, .. }) => assert!(sounding.insert(*note)),
                InputEvent::Play(PerfEvent::Off { note }) => assert!(sounding.remove(note)),
                _ => {}
            }
        }
        assert!(sounding.is_empty(), "{name}: stuck notes");
    }
    println!("{} files, {notes} notes", files.len());

    let Ok(expected) = std::fs::read_to_string(folder.join("expected.txt")) else {
        return println!("no expected.txt");
    };
    let mut checked = 0;
    for line in expected
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
    {
        let mut words = line.split_whitespace();
        let mut word = || words.next().unwrap_or_else(|| panic!("too short: {line}"));
        let (name, what, at) = (word(), word(), word());
        let wanted: Vec<&str> = words.collect();
        let messages = read(&folder.join(format!("{name}.csv")));
        let mut player = Player::with_messages(messages, InputConfig::default());
        player.until(at.parse().unwrap_or(f64::INFINITY));
        let text = |things: Vec<String>| things;
        let have = match what {
            "keys" => text(player.keys().iter().map(u8::to_string).collect()),
            "frets" => {
                let fret = |fret: Option<u8>| fret.map_or("x".into(), |fret| fret.to_string());
                text(player.frets().map(fret).to_vec())
            }
            "chord" => text(chord(&player).into_iter().collect()),
            "modes" => text(player.modes().iter().map(|m| format!("{m:?}")).collect()),
            "ghosts" => {
                let ghosts = player.ghosts();
                text(ghosts.iter().map(|(k, v)| format!("{k}:{v}")).collect())
            }
            other => panic!("cannot look at {other}: {line}"),
        };
        assert_eq!(have, wanted, "{line}");
        checked += 1;
    }
    println!("{checked} things as expected");
}
