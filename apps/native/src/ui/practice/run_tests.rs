//! A run as somebody meets it who plays: what stands in the window, what is said, and what a pause does.

use super::{player_tests::*, run::Fate, *};
use crate::ui::tests::Stage;
use eframe::egui::{Modifiers, Shape, Stroke};
use rh_practice::Cue;

/// The tip above the line at which a note is due.
#[track_caller]
fn tip(shapes: &[Shape]) -> Pos2 {
    let tip = |shape: &Shape| match shape {
        Shape::Path(path) if path.points.len() == 3 && path.fill == theme::IVORY => {
            Some(path.points[2])
        }
        _ => None,
    };
    shapes.iter().find_map(tip).expect("the run is drawn")
}

fn run(stage: &mut Stage) -> &mut Run {
    practice(stage).run.as_mut().expect("the run goes on")
}

/// Let it sound until this is so.
#[track_caller]
fn until(stage: &mut Stage, is_so: impl Fn(&mut Run) -> bool) {
    for _ in 0..4000 {
        if is_so(run(stage)) {
            return stage.rest(1);
        }
        let (mut left, mut right) = ([0.0; 1024], [0.0; 1024]);
        stage.end.render(&mut stage.rig, &mut left, &mut right);
    }
    panic!("it never came to that");
}

/// Four beats to a bar and nothing to hit but the beat, at the speed of the song.
fn in_rhythm(name: &str) -> Stage {
    let mut stage = at(name, "setup");
    let page = practice(&mut stage);
    (page.settings.level, page.settings.speed) = (0, 100);
    stage
}

fn is_paused(stage: &mut Stage) -> bool {
    run(stage).is_paused()
}

#[test]
fn a_pause_is_counted_in_again_and_keeps_the_streak() {
    let mut stage = in_rhythm("count-in");
    start(&mut stage);
    until(&mut stage, |run| run.count() == 0);
    stage.key(Modifiers::NONE, Key::Space);
    assert_eq!(run(&mut stage).progress().streak, 1);
    let place = run(&mut stage).place(8);
    stage.key(Modifiers::NONE, Key::P);
    // However long it is, nothing goes on behind it.
    play_on(&mut stage, 3.0);
    stage.key(Modifiers::NONE, Key::P);
    assert_eq!(run(&mut stage).count(), 4);
    assert!(stage.has("Count-in 4"), "{:?}", stage.controls);
    assert!(stage.has("Get ready"));
    assert_eq!(run(&mut stage).progress().streak, 1);
    until(&mut stage, |run| run.count() == 0);
    let now = run(&mut stage).place(8);
    assert_eq!(
        (now.0, now.1),
        (place.0, place.1),
        "it goes on where it was"
    );
}

#[test]
fn a_passage_that_repeats_says_how_each_round_went() {
    let mut stage = in_rhythm("rounds");
    practice(&mut stage).settings.last = 1;
    practice(&mut stage).repeat = true;
    start(&mut stage);
    let round = |run: &mut Run| run.rounds.as_ref().map_or(0, |rounds| rounds.count);
    until(&mut stage, |run| run.count() == 0);
    stage.key(Modifiers::NONE, Key::Space);
    play_on(&mut stage, 3.0);
    assert_eq!(round(run(&mut stage)), 1);
    stage.find(Role::Status, "Round 1 done, 25%, best 25%");
    // One in which nobody plays says nothing about how it goes.
    until(&mut stage, |run| run.count() == 0);
    play_on(&mut stage, 3.0);
    assert!(run(&mut stage).count() > 0);
    assert_eq!(round(run(&mut stage)), 1);
    stage.key(Modifiers::NONE, Key::P);
    stage.tap(Role::Button, "Finish this run");
    assert!(says(&stage, "25%"), "{:?}", stage.controls);
    let words = "One round, best 25%";
    assert!(stage.controls.iter().any(|c| c.1.contains(words)));
}

/// The first bars of a part of one's own: a key on each of these beats.
fn with_notes(name: &str, notes: &[(f64, u8)]) -> Stage {
    let mut stage = at(name, "setup");
    let page = practice(&mut stage);
    let song = page.song.as_mut().unwrap();
    let beat = 60.0 / f64::from(song.bpm);
    let note = |&(at, key): &(f64, u8)| Cue {
        time: song.offset + at * beat,
        duration: beat / 4.0,
        keys: vec![key],
    };
    song.parts[0].notes = notes.iter().map(note).collect();
    (page.settings.part, page.settings.level) = (0, 3);
    start(&mut stage);
    stage.tap(Role::Button, "Keys");
    stage
}

/// The names of notes that stand between the strip and the words, from left to right.
fn names(stage: &mut Stage) -> (Pos2, Vec<Text>) {
    let shapes = painted(stage);
    let tip = tip(&shapes);
    let strip = stage.find(Role::Button, "Neck").top();
    let mut names = texts(&shapes);
    names.retain(|text| {
        let at = text.place.center();
        let is_name = text.words.starts_with(|c: char| ('A'..='G').contains(&c));
        is_name && at.x > 90.0 && (tip.y..strip).contains(&at.y)
    });
    names.sort_by(|a, b| a.place.left().total_cmp(&b.place.left()));
    (tip, names)
}

#[test]
fn what_was_hit_keeps_its_colour_and_what_was_missed_is_empty() {
    let mut stage = with_notes("marks", &[(0.0, 60), (0.5, 64), (6.0, 67)]);
    until(&mut stage, |run| run.time() >= run.judge.chart.cues[0].time);
    let time = run(&mut stage).time();
    run(&mut stage).strike(time, 60);
    // Where movement is switched off in the system, the picture goes on from beat to beat.
    until(&mut stage, |run| {
        run.time() >= run.judge.chart.cues[1].time + run.beat()
    });
    let fates = [(0, 60), (1, 64), (2, 67)].map(|(cue, key)| run(&mut stage).fate(cue, key));
    assert!(matches!(fates[0], Fate::Struck(_)));
    assert_eq!(fates[1..], [Fate::Missed, Fate::Coming]);
    let (tip, names) = names(&mut stage);
    let seen: Vec<_> = names.iter().map(|name| name.words.as_str()).collect();
    assert_eq!(seen[..2], ["C4", "E4"], "{seen:?}");
    assert!(names[1].place.right() < tip.x, "both are over");
    // Dark letters on the full colour, and light ones where there is nothing behind them.
    assert_eq!(names[0].ink, theme::LOW);
    assert_ne!(names[1].ink, theme::LOW);
}

#[test]
fn a_hit_lights_up_and_a_wrong_note_does_not() {
    let rings = |stage: &mut Stage| {
        let ring = Stroke::new(2.5, theme::IVORY);
        let shapes = painted(stage);
        let is_ring = |shape: &&Shape| matches!(shape, Shape::Rect(it) if it.stroke == ring);
        shapes.iter().filter(is_ring).count()
    };
    let space = |stage: &mut Stage| {
        stage.frame(vec![Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    };
    let mut stage = in_rhythm("rings");
    start(&mut stage);
    until(&mut stage, |run| run.count() == 0);
    space(&mut stage);
    assert_eq!(rings(&mut stage), 1);
    // Between this beat and the next one nothing is asked for.
    play_on(&mut stage, 0.33);
    assert_eq!(rings(&mut stage), 0, "it is over");
    space(&mut stage);
    assert_eq!(rings(&mut stage), 0);
    assert_eq!(run(&mut stage).progress().hits, 1);
}

#[test]
fn how_a_note_went_stands_right_above_the_play_line() {
    for state in ["counting", "playing", "keys"] {
        let mut stage = at(&format!("verdict-{state}"), state);
        let tip = tip(&painted(&mut stage));
        let known = [
            "Get ready",
            "Play along",
            "In time",
            "Early",
            "Late",
            "Missed",
        ];
        let is_verdict = |c: &&(Role, String, Rect)| known.contains(&c.1.as_str());
        let verdict = stage.controls.iter().find(is_verdict).expect(state).2;
        assert!((verdict.center().x - tip.x).abs() < 1.0, "{verdict:?}");
        assert!((0.0..40.0).contains(&(tip.y - verdict.bottom())), "{tip:?}");
        // For somebody who stands there with a guitar.
        assert!(verdict.height() >= 40.0, "{verdict:?}");
    }
}

#[test]
fn every_note_lies_within_reach_of_what_is_played() {
    for part in 0..3 {
        let mut stage = at(&format!("reach-{part}"), "setup");
        let settings = &mut practice(&mut stage).settings;
        (settings.part, settings.level) = (part, 3);
        start(&mut stage);
        for control in ["Neck", "Keys", "Higher octave", "Neck", "Keys"] {
            stage.tap(Role::Button, control);
            let run = run(&mut stage);
            let lanes = run.lanes();
            assert!(!lanes.notes.is_empty());
            for note in &lanes.notes {
                if control == "Neck" {
                    assert!(note.place.is_some(), "{control} {}", note.key);
                } else {
                    let keys = run.low()..=run.low() + 24;
                    assert!(keys.contains(&note.key), "{control} {}", note.key);
                }
            }
        }
    }
}

#[test]
fn a_higher_note_stands_higher() {
    let mut stage = with_notes("heights", &[(0.0, 60), (1.0, 61), (2.0, 72)]);
    let (_, names) = names(&mut stage);
    let heights: Vec<f32> = names.iter().map(|name| name.place.center().y).collect();
    assert_eq!(heights.len(), 3, "each of them is seen");
    assert!(heights[0] > heights[1] + 1.0, "{heights:?}");
    assert!(heights[1] > heights[2] + 20.0, "{heights:?}");
}

#[test]
fn the_key_with_the_name_of_the_next_note_plays_it() {
    let mut stage = at("due", "setup");
    let settings = &mut practice(&mut stage).settings;
    (settings.part, settings.level) = (1, 1);
    start(&mut stage);
    stage.tap(Role::Button, "Keys");
    until(&mut stage, |run| {
        run.time() + 0.05 >= run.judge.chart.cues[0].time
    });
    let key = run(&mut stage).due()[0].0;
    let name = crate::ui::frame::note_name(key);
    let strip = stage.find(Role::Button, "Neck").bottom();
    let texts = texts(&painted(&mut stage));
    let on_key =
        |text: &&Text| text.words == name && text.ink == theme::LOW && text.place.top() > strip;
    let at = texts.iter().find(on_key).expect("it stands on its key");
    stage.tap_at(at.place.center());
    assert_eq!(run(&mut stage).progress().hits, 1);
    assert_eq!(run(&mut stage).progress().streak, 1);
}

#[test]
fn a_microphone_that_fails_stops_the_run_and_says_why() {
    let mut stage = at("no-microphone", "setup");
    practice(&mut stage).input.way = Way::Mic;
    stage.rest(1);
    // The system says in its own time which inputs there are, and then one it does not know is given up.
    let begun = Instant::now();
    while practice(&mut stage).input.is_looking() {
        assert!(begun.elapsed() < Duration::from_secs(30), "it still looks");
        std::thread::sleep(Duration::from_millis(5));
        stage.rest(1);
    }
    // Whatever there is on this computer, this one is not, and none is opened in its place.
    practice(&mut stage).input.microphone = Some("no such input".into());
    start(&mut stage);
    let begun = Instant::now();
    while !is_paused(&mut stage) {
        assert!(begun.elapsed() < Duration::from_secs(30), "it goes on");
        std::thread::sleep(Duration::from_millis(5));
        stage.rest(1);
    }
    stage.rest(2);
    let why = run(&mut stage).trouble.clone();
    assert!(why.contains("microphone"), "{why}");
    stage.find(Role::Alert, &why);
    for name in [
        "Resume",
        "Change settings and start over",
        "Finish this run",
    ] {
        assert!(stage.has(name), "{name}");
    }
    let before = run(&mut stage).progress();
    play_on(&mut stage, 5.0);
    assert_eq!(run(&mut stage).progress().accuracy, before.accuracy);
}

#[test]
fn each_interruption_has_its_own_sentence_and_the_run_waits() {
    let mut stage = in_rhythm("interrupted");
    start(&mut stage);
    until(&mut stage, |run| run.count() == 0);
    stage.key(Modifiers::NONE, Key::Space);
    let mut happens = |action: &dyn Fn(&mut Studio), why: &str| {
        action(stage.studio());
        stage.rest(6);
        assert!(is_paused(&mut stage), "{why}");
        stage.find(Role::Alert, why);
        stage.tap(Role::Button, "Resume");
        assert!(!is_paused(&mut stage), "{}", run(&mut stage).trouble);
        assert_eq!(run(&mut stage).progress().hits, 1, "nothing is lost");
        assert_eq!(stage.state(), TransportState::Stopped);
        assert!(!stage.studio().tuner_is_open());
    };
    happens(
        &|studio| studio.open_tuner(),
        "The tuner was opened, so the song is paused.",
    );
    happens(
        &|studio| studio.dispatch(Action::PlayStop),
        "The song in Arrange started to play, so this one is paused.",
    );
}

#[test]
fn a_recording_is_never_stopped_for_a_song() {
    let mut stage = in_rhythm("recording");
    start(&mut stage);
    stage.studio().dispatch(Action::ToggleRecord);
    stage.rest(6);
    let recording = stage.state();
    assert_ne!(recording, TransportState::Stopped);
    assert!(is_paused(&mut stage));
    assert!(says(&stage, "Something in Roadie started to record"));
    stage.tap(Role::Button, "Resume");
    assert!(is_paused(&mut stage));
    assert!(says(&stage, "You are recording."), "{:?}", stage.controls);
    assert_ne!(stage.state(), TransportState::Stopped);
    // The same before a run.
    stage.tap(Role::Button, "Change settings and start over");
    stage.tap(Role::Button, "Start playing");
    assert!(practice(&mut stage).run.is_none());
    assert!(says(&stage, "You are recording."));
    assert_ne!(stage.state(), TransportState::Stopped);
}

#[test]
fn the_lamp_is_lit_only_when_a_note_has_arrived() {
    let lamps = |stage: &mut Stage| {
        let shapes = painted(stage);
        let is_lit = |shape: &&Shape| matches!(shape, Shape::Circle(it) if it.fill == theme::LAMP);
        shapes.iter().filter(is_lit).count()
    };
    let mut stage = in_rhythm("lamp");
    start(&mut stage);
    assert_eq!(lamps(&mut stage), 0);
    stage.key(Modifiers::NONE, Key::Space);
    assert_eq!(lamps(&mut stage), 1);
    std::thread::sleep(Duration::from_millis(420));
    assert_eq!(lamps(&mut stage), 0);
}

#[test]
fn a_run_can_be_followed_without_seeing_it() {
    let mut stage = in_rhythm("aloud");
    start(&mut stage);
    stage.find(Role::Heading, "Slow soul");
    stage.find(Role::Label, "Rhythm · 100%");
    assert!(says(&stage, "Count-in "));
    until(&mut stage, |run| run.count() == 0);
    stage.key(Modifiers::NONE, Key::Space);
    stage.find(Role::Label, "Bar 1, beat 1");
    // Once in a bar it says how it goes, as a voice for every note would be in the way of the music.
    until(&mut stage, |run| run.place(8).0 == 2);
    until(&mut stage, |run| run.place(8).1 == 2);
    stage.find(Role::Status, "Bar 1, 1 of 4");
    stage.tap(Role::Button, "Pause");
    stage.tap(Role::Button, "Finish this run");
    let result = stage.controls.iter().find(|c| c.0 == Role::Status);
    let words = &result.expect("the result is said").1;
    assert!(words.contains("%") && words.contains("Stopped at bar 2"));
}

#[test]
fn with_a_microphone_nothing_on_the_screen_looks_playable() {
    let mut stage = at("listening", "listening");
    // Without a microphone, as on most computers that run this test, the run waits by itself.
    let words = match is_paused(&mut stage) {
        true => "The microphone is off during a pause",
        false => "Listening to the microphone",
    };
    stage.find(Role::Label, words);
    stage.tap(Role::Button, "Keys");
    let letters = |stage: &mut Stage| {
        let texts = texts(&painted(stage));
        let strip = stage.find(Role::Button, "Neck").bottom();
        let is_letter = |text: &&Text| text.place.top() > strip && text.words == "W";
        texts.iter().filter(is_letter).count()
    };
    assert_eq!(letters(&mut stage), 0);
    let mut stage = at("letters", "keys");
    assert_eq!(letters(&mut stage), 1);
    assert!(!stage.has("Listening to the microphone"));
}
