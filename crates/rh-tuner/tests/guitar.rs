//! Tuning with a guitar that measures its own strings: an evening's playing in every message, and players who
//! do all the things players do. Nobody really played `data/made-tuning.csv`, see
//! `crates/rh-guitar/examples/made_playing.rs`. The tolerances here were found with a real guitar and a person
//! playing it, and are as strict as they were for that.

use rh_model::{EngineStatus, GuitarMode, StringLive, STRINGS};
use rh_tuner::*;

const FRAME: f64 = 1.0 / 60.0;
const STANDARD: [u8; STRINGS] = [64, 59, 55, 50, 45, 40];

// ---------------------------------------------------------------- message by message

/// Decodes the guitar's messages the way the engine does, only much simpler.
struct Recording {
    messages: std::vec::IntoIter<(f64, [u8; 3])>,
    next: Option<(f64, [u8; 3])>,
    status: EngineStatus,
    /// Bend in semitones by channel.
    bends: [f32; 16],
}

impl Recording {
    fn open() -> Self {
        Self::of(include_str!("data/made-tuning.csv"))
    }

    /// Lines of a time in milliseconds and three bytes, below a header. There may be a port in front.
    fn of(text: &str) -> Self {
        let messages: Vec<_> = text
            .lines()
            .skip(1)
            .map(|line| {
                let numbers: Vec<u32> = line.split(',').map(|n| n.parse().unwrap()).collect();
                let mut numbers = numbers[numbers.len() - 4..].iter().copied();
                let mut next = || numbers.next().unwrap();
                let time = f64::from(next()) / 1000.0;
                (time, [next() as u8, next() as u8, next() as u8])
            })
            .collect();
        let mut messages = messages.into_iter();
        Self {
            next: messages.next(),
            messages,
            status: EngineStatus {
                mode: GuitarMode::Multi,
                ..EngineStatus::default()
            },
            bends: [0.0; 16],
        }
    }

    fn end(&self) -> f64 {
        self.messages.as_slice().last().map_or(0.0, |m| m.0)
    }

    /// Take in everything up to `now`.
    fn play_to(&mut self, now: f64) -> &EngineStatus {
        while let Some((_, bytes)) = self.next.filter(|(time, _)| *time <= now) {
            self.message(bytes);
            self.next = self.messages.next();
        }
        &self.status
    }

    fn message(&mut self, [status, a, b]: [u8; 3]) {
        let channel = usize::from(status & 15);
        let mpe = self.status.mode == GuitarMode::Mpe;
        if status == 0xB0 && a == 6 && b != 2 {
            self.status.mode = if b == 6 {
                GuitarMode::Mpe
            } else {
                GuitarMode::Multi
            };
            self.status.strings = Default::default();
        }
        let string = channel.checked_sub(usize::from(mpe));
        let string = string.and_then(|index| self.status.strings.get_mut(index));
        match (status >> 4, string) {
            (14, string) => {
                let raw = f32::from(i16::from(a) + (i16::from(b) << 7) - 8192);
                self.bends[channel] = raw / 8192.0 * if mpe { 48.0 } else { 2.0 };
                if let Some(string) = string {
                    string.bend = self.bends[channel];
                }
            }
            (9, Some(string)) if b > 0 => {
                *string = StringLive {
                    on: true,
                    key: a,
                    fret: 0,
                    vel: b,
                    bend: self.bends[channel],
                    level: if mpe { string.level.min(0.99) } else { 1.0 },
                }
            }
            (8 | 9, Some(string)) if string.key == a => string.on = false,
            (11, Some(string)) if a == 11 && mpe => string.level = f32::from(b) / 127.0,
            _ => {}
        }
    }
}

/// Every note is somebody's open string, somewhere.
fn tuned_to(changes: &[(usize, u8)]) -> TunerConfig {
    let mut tuning = STANDARD;
    for (string, key) in changes {
        tuning[string - 1] = *key;
    }
    TunerConfig {
        tuning,
        ..TunerConfig::default()
    }
}

/// Run the tuner over a stretch of the playing; `each` sees every frame.
fn run(
    config: TunerConfig,
    from: f64,
    to: f64,
    mut each: impl FnMut(f64, &Reading, &EngineStatus),
) {
    let mut recording = Recording::open();
    let mut tuner = Tuner::new(config);
    let mut now = 0.0;
    while now < to {
        let status = *recording.play_to(now);
        if now >= from {
            tuner.hear_guitar(&status, now);
            each(now, &tuner.reading(now), &status);
        }
        now += FRAME;
    }
}

#[test]
fn a_strum_shows_all_strings_and_points_at_the_worst() {
    // Four strings at 5.2 s. How far out of tune they are is written down where they are made up.
    let config = tuned_to(&[(2, 68), (3, 64), (5, 56), (6, 49)]);
    let truth = [(2, 5.0), (3, -4.0), (5, 3.0), (6, -17.0)];
    let mut last = None;
    run(config, 4.0, 9.0, |now, reading, _| {
        if (6.4..7.2).contains(&now) {
            for (string, cents) in truth {
                let state = reading.strings[string - 1];
                assert!(state.known && state.live, "string {string} at {now}");
                assert!(
                    (state.cents - cents).abs() < 3.5,
                    "string {string}: {}",
                    state.cents
                );
            }
            assert_eq!((reading.string, reading.turn), (6, Turn::Tighten));
        }
        if now > 8.1 {
            assert!(reading.age > 0.2, "the strings have stopped");
            assert!((reading.cents + 17.0).abs() < 3.0, "{}", reading.cents);
        }
        last = Some(*reading);
    });
    let last = last.unwrap();
    assert!(!last.strings[0].known && !last.all_in_tune);
}

#[test]
fn notes_read_right_from_start_to_finish() {
    needle_follows_every_note(Recording::open());
}

/// The same with a recording of a person, which stays with that person: a file named by this variable, with
/// lines of a time in milliseconds and the three bytes of a message, below a header line.
///
/// ```text
/// MY_TUNING=<file> cargo test -p rh-tuner --test guitar -- --ignored
/// ```
#[test]
#[ignore = "needs a recording of somebody playing, in the file named by MY_TUNING"]
fn real_notes_read_right_from_start_to_finish() {
    let file = std::env::var_os("MY_TUNING").expect("MY_TUNING names a file");
    let text = std::fs::read_to_string(file).expect("a file that can be read");
    needle_follows_every_note(Recording::of(&text));
}

fn needle_follows_every_note(mut recording: Recording) {
    // For every note longer than 0.7 s: after 0.4 s the needle stays within a few cents of the
    // middle of what the guitar said lately, right through the nonsense at the note's end.
    let end = recording.end();
    let mut tuner = Tuner::new(TunerConfig {
        choice: Choice::Chromatic,
        ..TunerConfig::default()
    });
    let mut history: Vec<(f64, f64)> = vec![];
    let (mut now, mut since, mut sounding, mut notes, mut checks) = (0.0, 0.0, None, 0, 0);
    let mut worst: f64 = 0.0;
    while now < end {
        let status = *recording.play_to(now);
        let on: Vec<usize> = (0..STRINGS).filter(|i| status.strings[*i].on).collect();
        // Only one string at a time can be compared with the needle.
        let alone = match on[..] {
            [one] => Some((one, status.strings[one].key, status.strings[one].vel)),
            _ => None,
        };
        if alone != sounding {
            sounding = alone;
            since = now;
            history.clear();
            notes += usize::from(alone.is_some());
        }
        tuner.hear_guitar(&status, now);
        let reading = tuner.reading(now);
        if let Some((index, key, _)) = alone {
            let bend = f64::from(status.strings[index].bend);
            // Exactly zero is what the guitar says when it has lost the string. When it finds it
            // again there is nothing to compare with for a while.
            if bend != 0.0 {
                history.push((now, f64::from(key) + bend));
            } else {
                since = now;
                history.clear();
            }
            if now - since > 0.4 && history.last().is_some_and(|(t, _)| *t == now) {
                let mut lately: Vec<f64> = history
                    .iter()
                    .filter(|(t, _)| now - t < 0.35)
                    .map(|(_, p)| *p)
                    .collect();
                lately.sort_by(f64::total_cmp);
                let middle = lately[lately.len() / 2];
                let spread = (lately[lately.len() * 3 / 4] - lately[lately.len() / 4]) * 100.0;
                // Skip deliberate bends and vibrato.
                if spread < 4.0 {
                    let off = 1200.0 * (f64::from(reading.hz) / hz_of(middle)).log2();
                    worst = worst.max(off.abs());
                    checks += 1;
                }
            }
        }
        now += FRAME;
    }
    println!("{notes} notes, {checks} frames compared, worst {worst:.1} cents");
    assert!(notes > 30 && checks > 800);
    assert!(worst < 6.0, "{worst}");
}

#[test]
fn a_string_in_tune_gets_its_green_light_and_keeps_it() {
    // A single string that rings for 4.8 s and settles 7 cents sharp. Asked for exactly that, it is
    // in tune once the glide is over.
    let (start, end) = (43.7, 50.5);
    let mut config = tuned_to(&[(4, 59)]);
    config.offsets[3] = 7.2;
    let (mut plucked, mut tuned, mut lost) = (None, None, 0);
    run(config, start, end, |now, reading, status| {
        if status.strings[3].on && status.strings[3].key == 59 && plucked.is_none() {
            plucked = Some(now);
        }
        match (tuned, reading.state) {
            (None, State::InTune) => tuned = Some(now),
            (Some(_), State::InTune) | (None, _) => {}
            (Some(_), _) => lost += 1,
        }
    });
    let plucked = plucked.expect("the note is in this stretch");
    let tuned = tuned.expect("it settles in tune") - plucked;
    assert!((0.5..2.0).contains(&tuned), "{tuned}");
    assert_eq!(lost, 0, "the light flickered");
}

// ---------------------------------------------------------------- made-up players

/// A guitar whose strings do what a test says, with the glide and the unrest of a real one.
struct Player {
    tuner: Tuner,
    now: f64,
    mode: GuitarMode,
    strings: [Option<Ringing>; STRINGS],
    /// Pitch Bend Send is switched off.
    bendless: bool,
    /// Left behind on each channel by the last note.
    bends: [f32; STRINGS],
    last: Reading,
}

#[derive(Clone, Copy)]
struct Ringing {
    pitch: f64,
    vel: u8,
    since: f64,
    /// The note number the guitar has settled on.
    key: u8,
}

impl Player {
    fn new(config: TunerConfig) -> Self {
        let mut tuner = Tuner::new(config);
        Self {
            last: tuner.reading(0.0),
            tuner,
            now: 0.0,
            mode: GuitarMode::Mpe,
            bendless: false,
            strings: [None; STRINGS],
            bends: [0.0; STRINGS],
        }
    }

    fn standard() -> Self {
        Self::new(TunerConfig::default())
    }

    fn pluck_with(&mut self, string: usize, pitch: f64, vel: u8) -> &mut Self {
        self.strings[string - 1] = Some(Ringing {
            pitch,
            vel,
            since: self.now,
            key: pitch.round() as u8,
        });
        self
    }

    fn pluck(&mut self, string: usize, pitch: f64) -> &mut Self {
        self.pluck_with(string, pitch, 25)
    }

    fn damp(&mut self) -> &mut Self {
        self.strings = [None; STRINGS];
        self
    }

    /// Turn the peg of a sounding string.
    fn turn(&mut self, string: usize, semitones: f64) {
        if let Some(ringing) = &mut self.strings[string - 1] {
            ringing.pitch += semitones;
            if (ringing.pitch - f64::from(ringing.key)).abs() > 0.6 {
                ringing.key = ringing.pitch.round() as u8;
            }
        }
    }

    fn status(&mut self) -> EngineStatus {
        let mut status = EngineStatus {
            mode: self.mode,
            mode_known: true,
            ..EngineStatus::default()
        };
        for (index, ringing) in self.strings.iter().enumerate() {
            let Some(note) = ringing else { continue };
            let age = self.now - note.since;
            if age > 0.03 {
                let glide = 0.09 * (-age / 0.4).exp();
                let unrest = 0.004 * (self.now * 61.0).sin();
                let wild = if ((self.now * 60.0) as u32).is_multiple_of(41) {
                    0.12
                } else {
                    0.0
                };
                self.bends[index] =
                    (note.pitch + glide + unrest + wild - f64::from(note.key)) as f32;
            }
            if self.bendless {
                self.bends[index] = 0.0;
            }
            status.keys[usize::from(note.key / 32)] |= 1 << (note.key % 32);
            status.strings[index] = StringLive {
                on: true,
                key: note.key,
                fret: 0,
                vel: note.vel,
                bend: self.bends[index],
                level: (f32::from(note.vel) / 127.0) * (-age as f32 / 0.8).exp(),
            };
        }
        status
    }

    fn wait(&mut self, secs: f64) -> Reading {
        for _ in 0..(secs / FRAME).round() as usize {
            self.now += FRAME;
            let status = self.status();
            self.tuner.hear_guitar(&status, self.now);
            self.last = self.tuner.reading(self.now);
        }
        self.last
    }
}

/// The open strings of a tuning, string 1 first, as pitches `cents` away from their targets.
fn open(tuning: [u8; STRINGS], cents: f64) -> [f64; STRINGS] {
    tuning.map(|key| f64::from(key) + cents / 100.0)
}

const TUNINGS: [(&str, [u8; STRINGS]); 14] = [
    ("standard", STANDARD),
    ("half a step down", [63, 58, 54, 49, 44, 39]),
    ("a step down", [62, 57, 53, 48, 43, 38]),
    ("two steps down", [60, 55, 51, 46, 41, 36]),
    ("drop D", [64, 59, 55, 50, 45, 38]),
    ("drop C", [62, 57, 53, 48, 43, 36]),
    ("DADGAD", [62, 57, 55, 50, 45, 38]),
    ("open D", [62, 57, 54, 50, 45, 38]),
    ("open E", [64, 59, 56, 52, 47, 40]),
    ("open G", [62, 59, 55, 50, 43, 38]),
    ("open A", [64, 61, 57, 52, 45, 40]),
    ("open C", [64, 60, 55, 48, 43, 36]),
    ("all fourths", [65, 60, 55, 50, 45, 40]),
    ("baritone", [59, 54, 50, 45, 40, 35]),
];

#[test]
fn every_string_of_every_tuning_is_named_and_judged() {
    for (name, tuning) in TUNINGS {
        let config = TunerConfig {
            tuning,
            ..TunerConfig::default()
        };
        for cents in [-30.0, 0.0, 30.0] {
            let mut player = Player::new(config);
            for string in 1..=STRINGS {
                let pitch = open(tuning, cents)[string - 1];
                let reading = player.damp().pluck(string, pitch).wait(2.5);
                let what = format!("{name}, string {string}, {cents} cents");
                assert_eq!(usize::from(reading.string), string, "{what}");
                assert!(
                    (f64::from(reading.cents) - cents).abs() < 1.5,
                    "{what}: {}",
                    reading.cents
                );
                assert!(
                    (f64::from(reading.hz) / hz_of(pitch) - 1.0).abs() < 0.001,
                    "{what}"
                );
                let turn = [Turn::Tighten, Turn::None, Turn::Loosen][(cents / 30.0) as usize + 1];
                let turn = if cents < 0.0 { Turn::Tighten } else { turn };
                assert_eq!(reading.turn, turn, "{what}");
                assert_eq!(reading.state == State::InTune, cents == 0.0, "{what}");
                assert_eq!(reading.hint, Hint::None, "{what}");
            }
            assert_eq!(player.last.all_in_tune, cents == 0.0, "{name}");
        }
    }
}

#[test]
fn a_string_far_off_is_brought_home_turn_by_turn() {
    // A new low E string, nearly four semitones flat, wound up while it rings.
    let mut player = Player::standard();
    let reading = player.pluck(6, 36.3).wait(1.0);
    assert_eq!((reading.string, reading.turn), (6, Turn::Tighten));
    assert_eq!(reading.note.to_string(), "E2");
    assert!((reading.cents + 370.0).abs() < 3.0, "{}", reading.cents);
    let mut before = reading.cents;
    for _ in 0..180 {
        player.turn(6, 3.7 / 180.0);
        let reading = player.wait(FRAME);
        assert_eq!(reading.string, 6);
        assert!(
            reading.cents > before - 1.0,
            "from {before} back to {}",
            reading.cents
        );
        before = reading.cents;
    }
    let reading = player.wait(1.2);
    assert_eq!(reading.state, State::InTune);
}

#[test]
fn the_green_light_waits_for_the_glide_to_end() {
    // Settles 6 cents flat, so on its way down from 3 cents sharp it passes through the right pitch.
    let mut player = Player::standard();
    player.pluck(5, 44.94);
    for _ in 0..150 {
        let reading = player.wait(FRAME);
        assert_ne!(reading.state, State::InTune);
    }
    assert_eq!(player.last.turn, Turn::Tighten);
}

#[test]
fn strings_ringing_along_do_not_take_over() {
    let mut player = Player::standard();
    player.pluck_with(6, 39.9, 40).wait(0.02);
    // The neighbour is stirred up, softly and briefly, an octave and a fifth higher.
    player.pluck_with(5, 47.0, 8);
    for _ in 0..12 {
        assert_eq!(player.wait(FRAME).string % 6, 0);
    }
    player.strings[4] = None;
    let reading = player.wait(1.0);
    assert_eq!(reading.string, 6);
    assert!(
        !reading.strings[4].known,
        "a ghost is not worth remembering"
    );
    // Another string played on purpose does take over, while the first still rings.
    let reading = player.pluck_with(5, 45.1, 24).wait(0.2);
    assert_eq!(reading.string, 5);
    // And a very soft one does if it stays.
    let reading = player.pluck_with(4, 50.1, 6).wait(0.6);
    assert_eq!(reading.string, 4);
}

#[test]
fn a_fretted_note_is_called_out_only_when_it_surely_is_one() {
    // An otherwise tuned guitar: fret 5 on the low E.
    let mut player = Player::standard();
    for (string, pitch) in [(5, 45.0), (4, 50.1), (3, 54.9), (2, 59.0), (1, 64.0)] {
        player.damp().pluck(string, pitch).wait(1.0);
    }
    let reading = player.damp().pluck(6, 45.05).wait(1.0);
    assert_eq!((reading.string, reading.hint), (6, Hint::Fretted(5)));
    assert_eq!(
        reading.turn,
        Turn::None,
        "never loosen a string because of a finger"
    );
    assert!(!reading.strings[5].known);
    // Then the open string.
    let reading = player.damp().pluck(6, 39.8).wait(1.0);
    assert_eq!((reading.hint, reading.turn), (Hint::None, Turn::Tighten));
    // It is known now, so frets are recognised however the others are tuned.
    let reading = player.damp().pluck(6, 43.0).wait(1.0);
    assert_eq!(reading.hint, Hint::Fretted(3));
    assert!(
        (reading.strings[5].cents + 20.0).abs() < 1.5,
        "the open string is remembered"
    );

    // Two frets up may be a dropped tuning on the way, so it is only a sharp string.
    let reading = player.damp().pluck(6, 42.0).wait(1.0);
    assert_eq!((reading.hint, reading.turn), (Hint::None, Turn::Loosen));

    // One string on its own says nothing about frets.
    let reading = Player::standard().pluck(6, 45.0).wait(1.0);
    assert_eq!((reading.hint, reading.turn), (Hint::None, Turn::Loosen));
}

#[test]
fn retuning_to_a_lower_tuning_is_not_fretting() {
    let mut player = Player::standard();
    for string in 1..=STRINGS {
        player
            .damp()
            .pluck(string, f64::from(STANDARD[string - 1]))
            .wait(2.5);
    }
    assert!(player.last.all_in_tune);
    let config = TunerConfig {
        tuning: [64, 60, 55, 48, 43, 36],
        ..TunerConfig::default()
    };
    player.tuner.configure(config);
    let reading = player.damp().wait(FRAME);
    let cents = reading.strings.map(|s| s.cents.round());
    assert_eq!(cents, [0.0, -100.0, 0.0, 200.0, 200.0, 400.0]);
    assert_eq!(
        reading.strings.map(|s| s.in_tune),
        [true, false, true, false, false, false]
    );
    let reading = player.pluck(6, 40.0).wait(1.0);
    assert_eq!((reading.hint, reading.turn), (Hint::None, Turn::Loosen));

    // The same with a guitar that was never heard in standard, all other strings done first.
    let mut player = Player::new(config);
    for string in 1..=5 {
        let pitch = f64::from(config.tuning[string - 1]);
        player.damp().pluck(string, pitch).wait(1.0);
    }
    let first = player.damp().pluck(6, 40.0).wait(1.0);
    assert_eq!(first.hint, Hint::Fretted(4), "a fair guess");
    let second = player.damp().pluck(6, 40.0).wait(1.0);
    assert_eq!(
        (second.hint, second.turn),
        (Hint::None, Turn::Loosen),
        "the player insists"
    );
}

#[test]
fn a_strum_ends_on_the_string_that_needs_it_most() {
    let mut player = Player::standard();
    let cents = [2.0, -4.0, 3.0, 14.0, -5.0, 1.0];
    for string in (1..=STRINGS).rev() {
        player
            .pluck(string, open(STANDARD, cents[string - 1])[string - 1])
            .wait(FRAME);
    }
    let reading = player.wait(1.6);
    assert_eq!((reading.string, reading.turn), (4, Turn::Loosen));
    for (state, cents) in reading.strings.iter().zip(cents) {
        assert!(state.known && state.live && (f64::from(state.cents) - cents).abs() < 2.0);
    }
    assert_eq!(player.wait(1.0).string, 4, "it stays there");
    // The next single pluck is followed as usual.
    let reading = player.pluck_with(2, 58.96, 30).wait(0.3);
    assert_eq!(reading.string, 2);
}

#[test]
fn a_chosen_string_is_the_only_one_that_counts() {
    let mut player = Player::new(TunerConfig {
        choice: Choice::String(4),
        ..TunerConfig::default()
    });
    let reading = player.wait(0.1);
    assert_eq!((reading.string, reading.state), (4, State::Waiting));
    assert_eq!(reading.note.to_string(), "D3");
    // However long the player takes.
    player.wait(7.0);
    let reading = player.pluck(5, 45.0).wait(0.5);
    assert_eq!((reading.string, reading.hint), (4, Hint::OtherString(5)));
    assert_eq!((reading.state, reading.turn), (State::Waiting, Turn::None));
    let reading = player.damp().pluck(4, 49.0).wait(0.5);
    assert_eq!((reading.hint, reading.turn), (Hint::None, Turn::Tighten));
}

#[test]
fn chromatic_names_any_note_without_flickering_between_two() {
    let mut player = Player::new(TunerConfig {
        choice: Choice::Chromatic,
        ..TunerConfig::default()
    });
    let reading = player.pluck(3, 57.9).wait(1.5);
    assert_eq!(
        (reading.string, reading.note.to_string().as_str()),
        (0, "A♯3")
    );
    assert!((reading.cents + 10.0).abs() < 1.5);
    // Half way between two notes it stays with the one it had.
    player.turn(3, -0.4);
    player.wait(0.5);
    for _ in 0..60 {
        player.turn(3, 0.02);
        assert_eq!(player.wait(FRAME).note.letter, 'A');
        player.turn(3, -0.02);
        assert_eq!(player.wait(FRAME).note.letter, 'A');
    }
}

#[test]
fn reference_pitch_and_sweetening_move_the_targets() {
    let mut player = Player::new(TunerConfig {
        reference: 442.0,
        offsets: SWEETENED,
        ..TunerConfig::default()
    });
    let reading = player.pluck(5, 45.0).wait(2.0);
    let sharp = 1200.0 * (442.0f32 / 440.0).log2() + SWEETENED[4];
    assert!((reading.cents + sharp).abs() < 1.0, "{}", reading.cents);
    let target = 110.5 * (SWEETENED[4] / 1200.0).exp2();
    assert!(
        (reading.target_hz - target).abs() < 0.01,
        "{}",
        reading.target_hz
    );
}

#[test]
fn with_the_switch_on_one_it_does_its_best_and_says_what_is_better() {
    let mut player = Player::standard();
    player.mode = GuitarMode::Single;
    // The guitar's own idea of the string is wrong here.
    let reading = player.pluck(4, 44.9).wait(1.5);
    assert_eq!((reading.string, reading.hint), (5, Hint::UseSwitchTwo));
    assert!((reading.cents + 10.0).abs() < 1.5, "{}", reading.cents);
    player.mode = GuitarMode::Multi;
    let reading = player.damp().pluck(4, 49.9).wait(1.5);
    assert_eq!((reading.string, reading.hint), (4, Hint::None));
}

#[test]
fn a_reading_lingers_and_then_makes_way() {
    let mut player = Player::standard();
    let reading = player.pluck(3, 55.0).wait(2.0);
    assert_eq!(reading.state, State::InTune);
    let reading = player.damp().wait(2.0);
    assert_eq!((reading.state, reading.string), (State::InTune, 3));
    assert!((reading.age - 2.0).abs() < 0.05 && !reading.strings[2].live);
    let reading = player.wait(3.0);
    assert_eq!((reading.state, reading.string), (State::Waiting, 0));
    assert!(reading.strings[2].in_tune, "the overview stays");
    player.tuner.forget();
    assert!(!player.wait(FRAME).strings[2].known);
}

#[test]
fn a_guitar_that_sends_no_bends_is_never_in_tune() {
    let mut player = Player::standard();
    player.bendless = true;
    let reading = player.pluck(5, 45.0).wait(0.4);
    assert_eq!((reading.state, reading.hint), (State::Waiting, Hint::None));
    let reading = player.wait(2.0);
    assert_eq!((reading.string, reading.state), (5, State::Waiting));
    assert_eq!(reading.hint, Hint::NoPitch);
    assert!(!reading.strings[4].known);
    // Any guitar may be one. The word that one make has for it comes second.
    assert_eq!(
        reading.hint.text(),
        "The guitar does not send exact notes. Turn on pitch bends in its settings (Pitch Bend Send on a Jamstik), or use the microphone."
    );
}

#[test]
fn a_silent_guitar_gets_an_explanation() {
    let mut player = Player::standard();
    assert_eq!(player.wait(7.0).hint, Hint::None);
    assert_eq!(player.wait(2.0).hint, Hint::Unheard);
    // Closing the tuner and opening it again starts afresh.
    player.now += 60.0;
    assert_eq!(player.wait(7.0).hint, Hint::None);
    assert_eq!(player.wait(2.0).hint, Hint::Unheard);
    let reading = player.pluck(6, 39.8).wait(0.5);
    assert_eq!(reading.hint, Hint::None);
    for (index, key) in STANDARD.iter().enumerate() {
        player.damp().wait(FRAME);
        player.pluck(index + 1, f64::from(*key)).wait(1.0);
    }
    assert_eq!(
        player.damp().wait(20.0).hint,
        Hint::None,
        "it heard all there is"
    );
}

#[test]
fn another_tuning_is_recognised_as_one() {
    let mut player = Player::standard();
    for (index, key) in STANDARD.iter().enumerate() {
        assert_eq!(player.last.hint, Hint::None);
        player.damp().wait(FRAME);
        player.pluck(index + 1, f64::from(*key) - 0.95).wait(1.0);
    }
    assert_eq!(player.last.hint, Hint::AllShifted(-1));
    assert_eq!(
        player.last.hint.text(),
        "All strings are 1 semitone too low. If you want it that way, choose that tuning instead."
    );
    player.tuner.configure(TunerConfig {
        tuning: STANDARD.map(|key| key - 1),
        ..TunerConfig::default()
    });
    assert_eq!(player.wait(FRAME).hint, Hint::None);
}

#[test]
fn nonsense_from_the_guitar_does_no_harm() {
    let mut player = Player::standard();
    player.pluck(6, 40.0).wait(0.5);
    let mut status = player.status();
    for (key, bend, level) in [
        (127, f32::NAN, f32::NAN),
        (0, -48.0, -1.0),
        (255, 48.0, f32::INFINITY),
    ] {
        status.strings[5].key = key;
        status.strings[5].bend = bend;
        status.strings[5].level = level;
        for i in 0..30 {
            let now = player.now + f64::from(i) * FRAME;
            player.tuner.hear_guitar(&status, now);
            let reading = player.tuner.reading(now);
            assert!(
                reading.cents.is_finite() && reading.hz.is_finite(),
                "{reading:?}"
            );
        }
    }
}
