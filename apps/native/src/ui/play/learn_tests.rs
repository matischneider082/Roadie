//! Learn as somebody meets it with an instrument in both hands: what can be read from a chair, what stays when the fingers
//! lift, what is said aloud, and that looking for a sound or a chord loses nothing.

use crate::ui::{
    frame::by_eye::{self, Text},
    tests::Stage,
};
use eframe::egui::{accesskit::Role, pos2, vec2, Event, Key, Modifiers, Rect, Vec2};
use rh_model::Action;
use std::time::{Duration, Instant};

const SMALLEST: Vec2 = vec2(1140.0, 660.0);
const SIZES: [Vec2; 5] = [
    SMALLEST,
    vec2(1180.0, 720.0),
    vec2(1366.0, 768.0),
    vec2(1536.0, 864.0),
    vec2(1920.0, 1200.0),
];

fn lesson(name: &str, screen: Vec2) -> Stage {
    let mut s = Stage::new(name);
    s.screen = screen;
    s.rest(4);
    s.tap(Role::RadioButton, "Learn");
    s
}

fn written(s: &mut Stage) -> String {
    by_eye::inside(&s.read(), Rect::EVERYTHING)
}

/// Keys go down on an instrument that is connected.
fn hold(s: &mut Stage, keys: &[u8]) {
    for &key in keys {
        s.rig.engine.midi(&[0x90, key, 100]);
    }
    s.rest(4);
}

fn let_go(s: &mut Stage, keys: &[u8]) {
    for &key in keys {
        s.rig.engine.midi(&[0x80, key, 0]);
    }
    s.rest(4);
}

/// Where something is written, and what it looks like.
#[track_caller]
fn text(s: &mut Stage, words: &str) -> Text {
    let all = s.read();
    let found = all.iter().find(|t| t.words == words && !t.covered);
    found
        .unwrap_or_else(|| panic!("nothing says \"{words}\": {all:?}"))
        .clone()
}

/// To the keys, and from there to the lesson. One of the shelves of sounds is called like the keys.
fn lesson_on_keys(name: &str, screen: Vec2) -> Stage {
    let mut s = Stage::new(name);
    s.screen = screen;
    s.rest(4);
    let keys = s
        .controls
        .iter()
        .filter(|c| c.0 == Role::RadioButton && c.1 == "Keys");
    let lowest = keys
        .map(|c| c.2.center())
        .max_by(|a, b| a.y.total_cmp(&b.y));
    s.tap_at(lowest.expect("there are keys"));
    s.tap(Role::RadioButton, "Learn");
    s
}

/// The name of a chord is the largest thing that is written, and there are smaller ones like it.
fn title(s: &mut Stage, words: &str) -> Rect {
    let all = s.read();
    let all = all.iter().filter(|t| t.words == words);
    let largest = all.max_by(|a, b| a.size.total_cmp(&b.size));
    largest.expect("the title is in sight").place
}

fn notes(s: &Stage) -> Vec<(String, Rect)> {
    let is_note = |name: &str| name.starts_with("String ") && name.contains(", fret ");
    let all = s.controls.iter().filter(|c| is_note(&c.1));
    all.map(|c| (c.1.clone(), c.2)).collect()
}

// ------------------------------------------------------------ what was right and what was not

#[test]
fn what_was_wrong_stays_when_the_fingers_lift() {
    let mut s = lesson("verdict", SMALLEST);
    hold(&mut s, &[48, 51, 55]);
    let verdict = "Mute Eb and let the other notes ring.";
    let held = text(&mut s, verdict).ink;
    let_go(&mut s, &[48, 51, 55]);
    s.wait(5.0);
    assert_ne!(text(&mut s, verdict).ink, held, "a little quieter now");
    // One after the other, as fingers come up and strings fade.
    hold(&mut s, &[48, 52, 55]);
    let verdict = "All the notes match, including the bass.";
    for key in [52, 48, 55] {
        let_go(&mut s, &[key]);
        s.wait(2.0);
        text(&mut s, verdict);
    }
    hold(&mut s, &[48]);
    assert!(
        !written(&mut s).contains(verdict),
        "that is the next attempt"
    );
    let_go(&mut s, &[48]);
    s.tap(Role::Button, "Am, Close, but sadder");
    let words = written(&mut s);
    assert!(!words.contains("ring too"), "another lesson: {words}");
}

#[test]
fn the_note_that_was_too_much_may_be_muted_while_the_others_ring() {
    let mut s = lesson("muted", SMALLEST);
    hold(&mut s, &[48, 51, 52, 55]);
    text(&mut s, "Mute Eb and let the other notes ring.");
    let_go(&mut s, &[51]);
    s.wait(1.0);
    text(&mut s, "All the notes match, including the bass.");
}

// ------------------------------------------------------------ what is said aloud

#[test]
fn a_lesson_says_what_it_teaches() {
    let mut s = lesson("aloud", SMALLEST);
    s.find(Role::Heading, "C, major");
    s.find(Role::Label, "Notes: C, root; E, 3rd; G, 5th");
    s.find(
        Role::Label,
        "Frets from low to high: mute, 3, 2, open, 1, open",
    );
    s.find(
        Role::Status,
        "Listen for the bright third between the root and fifth.",
    );
    hold(&mut s, &[48, 51, 55]);
    s.find(Role::Status, "Mute Eb and let the other notes ring.");
    let_go(&mut s, &[48, 51, 55]);
    s.tap(Role::RadioButton, "Scales");
    s.find(Role::Heading, "C major");
    s.find(
        Role::Label,
        "Notes: C, root; D, 2nd; E, 3rd; F, 4th; G, 5th; A, 6th; B, 7th",
    );
    s.tap(Role::RadioButton, "Modes");
    s.tap(Role::Button, "Ionian");
    s.pick("Dorian");
    s.find(Role::Heading, "C Dorian");
    let words = written(&mut s);
    assert!(
        words.contains("C Dorian") && words.contains("b3rd"),
        "{words}"
    );
}

#[test]
fn every_menu_says_what_it_chooses() {
    let mut s = lesson("menus", SMALLEST);
    for (value, what) in [
        ("C", "Root"),
        ("Major", "Chord"),
        ("Root (C)", "Lowest note"),
    ] {
        let menu = s.find(Role::Button, value);
        assert_eq!(s.described(value), what);
        let label = text(&mut s, what).place;
        assert!(
            label.bottom() <= menu.center().y && label.left() >= menu.left(),
            "{what} stands above {value}: {label:?} {menu:?}"
        );
    }
    let step = s.node("Fingering");
    assert_eq!(step.value(), Some("Shape 1 of 5"));
}

// ------------------------------------------------------------ what can be read from a chair

#[test]
fn a_chord_can_be_read_from_a_chair() {
    for screen in SIZES {
        for way in ["Horizontal", "Vertical"] {
            let mut s = lesson("read a chord", screen);
            if !s
                .controls
                .iter()
                .any(|c| c.1 == way && c.0 == Role::RadioButton)
            {
                panic!("{way}: {:?}", s.controls);
            }
            s.tap(Role::RadioButton, way);
            for (name, at) in notes(&s) {
                let least = at.width().min(at.height());
                assert!(least >= 37.0, "{screen:?} {way}: {name} in {at:?}");
            }
            let neck = notes(&s).into_iter().map(|(_, at)| at);
            let neck = neck.reduce(Rect::union).unwrap().expand(60.0);
            for text in s.read() {
                if neck.contains(text.place.center()) {
                    assert!(text.size >= 15.0 && !text.cut, "{screen:?} {way}: {text:?}");
                }
            }
        }
    }
}

#[test]
fn a_neck_that_stands_shows_only_the_frets_of_the_shape() {
    for screen in SIZES {
        let mut s = lesson("frets of a shape", screen);
        s.tap(Role::RadioButton, "Vertical");
        let low = s.find(Role::Button, "String 5, fret 3, C");
        let next = s.find(Role::Button, "String 4, fret 2, E");
        let step = low.center().y - next.center().y;
        assert!(step >= 60.0, "{screen:?}: {step} px from fret to fret");
        // A scale goes up to the octave.
        s.tap(Role::RadioButton, "Scales");
        s.find(Role::Button, "String 6, fret 12, E");
    }
}

#[test]
fn nothing_of_a_lesson_is_cut_or_stands_on_something_else() {
    for screen in SIZES {
        for panel in [false, true] {
            let mut s = lesson("room for a lesson", screen);
            if panel {
                s.tap(Role::Button, "Session");
            }
            for way in ["Horizontal", "Vertical"] {
                s.tap(Role::RadioButton, way);
                for kind in ["Chords", "Scales", "Modes"] {
                    s.tap(Role::RadioButton, kind);
                    let what = format!("{screen:?}, panel {panel}, {way}, {kind}");
                    // Of the view, and not of the panel beside it.
                    let right = s.ui.play.shown().header.unwrap().right() + 28.0;
                    let all = s.read();
                    let top = s.find(Role::RadioButton, kind).top() - 12.0;
                    let inside = |t: &&Text| t.place.top() > top && t.place.center().x < right;
                    let here: Vec<&Text> = all.iter().filter(|t| inside(t) && !t.covered).collect();
                    for (i, a) in here.iter().enumerate() {
                        assert!(!a.cut, "{what}: {a:?}");
                        for b in &here[i + 1..] {
                            let both = a.place.shrink(2.0).intersect(b.place.shrink(2.0));
                            assert!(!both.is_positive(), "{what}: {a:?} and {b:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn what_belongs_together_stands_together() {
    for screen in [SMALLEST, vec2(1536.0, 864.0)] {
        let mut s = lesson("one group", screen);
        let back = s.find(Role::Button, "Back");
        let title = title(&mut s, "C");
        let listen = s.find(Role::Button, "Listen");
        let shape = s.find(Role::SpinButton, "Fingering");
        let frets = text(&mut s, "3").place;
        assert!(
            back.right() <= title.left() + 8.0,
            "the way back stands before the title"
        );
        for (a, b) in [(title, listen), (listen, shape), (shape, frets)] {
            let gap = b.left() - a.right();
            assert!((-4.0..90.0).contains(&gap), "{screen:?}: {a:?} {b:?}");
            assert!((a.center().y - b.center().y).abs() < 8.0);
        }
        // What was looked at before is one tap away, and that takes no room from anything.
        s.tap(Role::Button, "Fingering, more");
        s.tap(Role::Button, "Am, Close, but sadder");
        assert_eq!(s.find(Role::Button, "Back"), back);
        s.tap(Role::Button, "Back");
        assert_eq!(s.find(Role::SpinButton, "Fingering"), shape);
        let step = s.node("Fingering");
        assert_eq!(step.value(), Some("Shape 2 of 5"));
    }
}

#[test]
fn the_ring_is_explained_in_every_lesson() {
    let mut s = lesson("ring", SMALLEST);
    for kind in ["Chords", "Scales", "Modes"] {
        s.tap(Role::RadioButton, kind);
        let words = written(&mut s);
        assert!(words.contains("ring"), "{kind}: {words}");
    }
}

// ------------------------------------------------------------ on the keys

#[test]
fn a_lesson_stands_on_the_keys_when_those_were_in_use() {
    for screen in [SMALLEST, vec2(1536.0, 864.0)] {
        let mut s = lesson_on_keys("lesson on the keys", screen);
        assert!(notes(&s).is_empty(), "no frets");
        for way in ["Horizontal", "Vertical", "Fingering"] {
            assert!(!s.has(way), "{way} is for a neck");
        }
        for key in ["Key C3", "Key E3", "Key G3", "Key C4"] {
            s.find(Role::Button, key);
        }
        assert!(!s.has("Key D3"));
        let words = written(&mut s);
        assert!(
            words.contains("Every marked key belongs to this chord. The ring is the root."),
            "{words}"
        );
        // A finger plays every key, and the lesson listens.
        s.heard();
        let low = s.find(Role::Button, "Key C3").center();
        s.press(1, low);
        s.rest(3);
        text(&mut s, "Let these notes ring too — E, G");
        s.lift(1, low);
        s.rest(3);
        assert_eq!(s.heard(), [48]);
        let next = s.find(Role::Button, "Key E3").center();
        s.tap_at(pos2((low.x + next.x) / 2.0, low.y));
        assert_eq!(s.heard(), [50]);
        text(&mut s, "Mute D and let the other notes ring.");
        s.tap(Role::RadioButton, "Scales");
        s.tap(Role::RadioButton, "Degrees");
        for key in ["Key C3", "Key D3", "Key B3"] {
            s.find(Role::Button, key);
        }
        s.tap(Role::RadioButton, "Neck");
        s.tap(Role::RadioButton, "Learn");
        assert!(!notes(&s).is_empty() && !s.has("Key C3"));
    }
}

#[test]
fn a_key_of_a_lesson_is_heard_without_a_pointer() {
    let mut s = lesson_on_keys("lesson by keyboard", SMALLEST);
    for _ in 0..80 {
        if s.focused() == "Key E3" {
            break;
        }
        s.key(Modifiers::NONE, Key::Tab);
    }
    assert_eq!(s.focused(), "Key E3");
    s.heard();
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.heard(), [52]);
}

// ------------------------------------------------------------ the sound of a lesson

#[test]
fn the_sound_of_a_lesson_is_called_that_and_says_what_it_changes() {
    for screen in [SMALLEST, vec2(1536.0, 864.0)] {
        let mut s = lesson("sound of a lesson", screen);
        let track = s.studio().view().project.tracks[0].clone();
        text(&mut s, &format!("Sound: {}", track.patch.name));
        let warning = format!("This changes the sound of the track {}", track.name);
        let button = format!("Choose sound, now {}", track.patch.name);
        assert_eq!(s.described(&button), warning);
        s.tap(Role::Button, &button);
        s.rest(20);
        let all = s.read();
        let said = all
            .iter()
            .find(|t| t.words.starts_with("This changes") && !t.covered);
        let said = said.expect("the menu says it before anything is chosen");
        assert!(said.words.ends_with(&track.name) && !said.cut, "{said:?}");
        let all: Vec<_> = s
            .controls
            .iter()
            .filter(|c| c.0 == Role::MenuItem)
            .collect();
        assert!(all.len() <= 12, "a handful, not {}", all.len());
        let screen = Rect::from_min_size(Default::default(), screen);
        for item in &all {
            assert!(screen.contains_rect(item.2), "{item:?}");
        }
        // The last one of the last column.
        let last = all.iter().max_by(|a, b| {
            let (a, b) = (a.2.left_top(), b.2.left_top());
            a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
        });
        assert_eq!(last.unwrap().1, "All sounds");
    }
}

#[test]
fn all_sounds_are_looked_through_without_losing_the_lesson() {
    let mut s = lesson("all sounds", SMALLEST);
    s.tap(Role::RadioButton, "Scales");
    let current = s.studio().view().project.tracks[0].patch.name.clone();
    s.tap(Role::Button, &format!("Choose sound, now {current}"));
    s.pick("All sounds");
    assert!(s.ui.play.shown().search);
    for letter in "nylon evening".chars() {
        s.frame(vec![Event::Text(letter.into())]);
    }
    s.rest(4);
    s.tap(Role::RadioButton, "Nylon Evening");
    assert_eq!(s.preset(), "nylon-evening");
    s.key(Modifiers::NONE, Key::Escape);
    assert!(!s.ui.play.shown().search);
    s.find(Role::Heading, "C major");
    s.find(Role::Button, "Choose sound, now Nylon Evening");
}

// ------------------------------------------------------------ the way through the lessons

#[test]
fn each_kind_of_lesson_is_found_again_as_it_was_left() {
    let mut s = lesson("lessons kept", SMALLEST);
    s.tap(Role::Button, "C");
    s.pick("A");
    s.tap(Role::Button, "Major");
    s.pick("Minor 7");
    s.find(Role::Heading, "Am7, minor 7");
    s.tap(Role::RadioButton, "Scales");
    s.find(Role::Heading, "A major");
    s.tap(Role::Button, "Major");
    s.pick("Blues");
    s.tap(Role::RadioButton, "Chords");
    s.find(Role::Heading, "Am7, minor 7");
    s.tap(Role::RadioButton, "Scales");
    s.find(Role::Heading, "A blues");
}

#[test]
fn back_undoes_every_change_of_the_lesson() {
    let mut s = lesson("back", SMALLEST);
    assert!(s.node("Back").is_disabled(), "there is nothing before it");
    s.tap(Role::Button, "C");
    s.pick("G");
    s.tap(Role::Button, "Major");
    s.pick("Dominant 7");
    s.tap(Role::RadioButton, "Modes");
    s.find(Role::Heading, "G Ionian");
    for before in ["G7, dominant 7", "G, major", "C, major"] {
        s.tap(Role::Button, "Back");
        s.find(Role::Heading, before);
    }
    assert!(s.node("Back").is_disabled());
}

#[test]
fn a_chord_to_try_answers_like_a_button_and_explains_itself() {
    let mut s = lesson("links", SMALLEST);
    let link = s.find(Role::Button, "Csus4, Leaves it hanging");
    let (name, why) = (
        text(&mut s, "Csus4").place,
        text(&mut s, "Leaves it hanging").place,
    );
    assert!(
        (name.left() - why.left()).abs() < 2.0,
        "both begin at the left: {name:?} {why:?}"
    );
    let tip = "Listen for the bright third between the root and fifth.";
    text(&mut s, tip);
    s.frame(vec![Event::PointerMoved(link.center())]);
    s.rest(3);
    let words = written(&mut s);
    let about = s.described("Csus4, Leaves it hanging");
    assert!(about.len() > 20 && about.ends_with('.'), "{about}");
    assert!(words.contains(&about) && !words.contains(tip), "{words}");
    // A finger rests on nothing, so the lesson that follows begins with it.
    s.tap(Role::Button, "Csus4, Leaves it hanging");
    s.frame(vec![Event::PointerGone]);
    s.rest(3);
    let words = written(&mut s);
    assert!(words.contains(&about), "{words}");
    assert!(
        s.controls
            .iter()
            .any(|c| c.0 == Role::Link && c.1.ends_with("in the guide")),
        "{:?}",
        s.controls
    );
}

// ------------------------------------------------------------ hearing it

#[test]
fn an_example_can_be_slower() {
    let mut s = lesson("slower", SMALLEST);
    s.tap(Role::RadioButton, "Scales");
    s.tap(Role::Button, "Slower");
    s.heard();
    let begins = Instant::now();
    s.tap(Role::Button, "Listen");
    let mut heard = s.heard();
    while !heard.contains(&50) {
        std::thread::sleep(Duration::from_millis(10));
        s.rest(1);
        heard.extend(s.heard());
        assert!(begins.elapsed() < Duration::from_secs(20), "{heard:?}");
    }
    let step = begins.elapsed().as_secs_f32();
    assert!(step >= 0.6, "the second note after {step} s");
}

#[test]
fn an_example_can_be_repeated_until_it_is_stopped() {
    // Phrases go by the clock on the wall, and a short chord takes less than two seconds.
    let let_it_end = |s: &mut Stage| {
        let begins = Instant::now();
        while begins.elapsed() < Duration::from_millis(2500) {
            std::thread::sleep(Duration::from_millis(10));
            s.rest(1);
        }
    };
    let mut s = lesson("repeat", SMALLEST);
    s.tap(Role::Button, "Long sustain");
    s.tap(Role::Button, "Repeat");
    s.tap(Role::Button, "Listen");
    let_it_end(&mut s);
    assert!(s.studio().demo_is_playing(), "and begins again");
    s.tap(Role::Button, "Stop example");
    s.rest(3);
    assert!(!s.studio().demo_is_playing());
    // Whatever else plays a phrase, or ends this one, ends it for good.
    s.tap(Role::Button, "Listen");
    s.studio().stop_demo();
    s.rest(3);
    assert!(!s.studio().demo_is_playing());
    s.tap(Role::Button, "Repeat");
    s.tap(Role::Button, "Listen");
    let_it_end(&mut s);
    assert!(!s.studio().demo_is_playing());
    s.find(Role::Button, "Listen");
}

#[test]
fn every_fret_can_be_heard() {
    for way in ["Horizontal", "Vertical"] {
        let mut s = lesson("wrong note", SMALLEST);
        s.tap(Role::RadioButton, way);
        let (open, first) = (
            s.find(Role::Button, "String 1, fret 0, E").center(),
            s.find(Role::Button, "String 2, fret 1, C").center(),
        );
        // The first fret of the first string is an F, which is not part of the chord.
        let at = if way == "Vertical" {
            pos2(open.x, first.y)
        } else {
            pos2(first.x, open.y)
        };
        let before = notes(&s).len();
        s.heard();
        s.press(1, at);
        s.rest(1);
        assert_eq!(s.heard(), [65], "{way}");
        assert!(
            s.read()
                .iter()
                .any(|t| t.words == "F" && t.place.expand(8.0).contains(at)),
            "{way}: it says which note that was"
        );
        s.lift(1, at);
        s.rest(3);
        assert_eq!(notes(&s).len(), before, "and is no further stop on the way");
    }
}

#[test]
fn a_sound_that_was_chosen_is_part_of_the_song_and_can_be_undone() {
    let mut s = lesson("undo a sound", SMALLEST);
    let before = s.preset();
    s.tap(Role::Button, "Choose sound, now Velvet Room");
    s.tap(Role::MenuItem, "Velvet Lounge");
    assert_ne!(s.preset(), before);
    s.studio().dispatch(Action::Undo);
    s.rest(3);
    assert_eq!(s.preset(), before);
}
