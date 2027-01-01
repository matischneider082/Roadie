//! The tuner as somebody meets it who has no MIDI guitar: a guitar on a cable, a keyboard, or nothing at all.

use super::{pretend, Ears, Pretend};
use crate::{
    files::{Places, Settings},
    studio::{guitar::GuitarInput, GuitarLink},
    ui::tests::Stage,
};
use eframe::egui::{accesskit::Role, pos2, vec2, Key, Modifiers, Rect, Vec2};
use rh_model::{Action, EngineStatus, GuitarMode, InputConfig, ModeSetting};
use rh_tuner::{Choice, Source};

const SMALLEST: Vec2 = vec2(1140.0, 660.0);
const TROUBLE: &str = "Another program is using this input. Close it, then try again.";

/// The pedalboard listens to a guitar on the cable of an audio interface.
fn with_a_cable(name: &str) -> Stage {
    let mut s = Stage::new(name);
    let live = GuitarInput::pretend("listening").unwrap();
    s.studio().pretend_guitar_input(live);
    s.rest(2);
    s
}

fn open(s: &mut Stage, ears: Option<Ears>) {
    let reading = None;
    pretend(&s.ctx, Pretend { ears, reading });
    s.studio().open_tuner();
    s.rest(14);
}

fn settings(s: &mut Stage) -> String {
    let mut all = s.controls.iter();
    let button = all.find(|c| c.1.starts_with("Tuner settings: "));
    button.expect("the button of the settings").1.clone()
}

fn source(s: &mut Stage) -> (Source, Option<String>) {
    let studio = s.studio();
    let input = studio.chosen_microphone().map(Into::into);
    (studio.tuner_source(), input)
}

#[test]
fn a_guitar_on_the_cable_of_the_sound_is_heard_without_being_asked_for() {
    let mut s = with_a_cable("tuner cable");
    open(&mut s, None);
    assert!(!s.has("Plug in your guitar"), "{:?}", s.controls);
    assert_eq!(source(&mut s), (Source::Microphone, Some("box".into())));
    // A pedal closes it, and what the player had chosen is there again.
    s.studio().close_tuner();
    s.rest(4);
    assert_eq!(source(&mut s), (Source::Guitar, None));
    open(&mut s, None);
    assert_eq!(source(&mut s).0, Source::Microphone, "and every time");
    // Without the cable there is nothing to listen to.
    let off = GuitarInput::pretend("off").unwrap();
    s.studio().pretend_guitar_input(off);
    s.rest(14);
    assert_eq!(source(&mut s).0, Source::Guitar);
    assert!(s.has("Plug in your guitar"), "{:?}", s.controls);
}

#[test]
fn what_it_turned_to_by_itself_is_not_remembered() {
    let mut s = with_a_cable("tuner cable at the end");
    open(&mut s, None);
    assert_eq!(source(&mut s).0, Source::Microphone);
    // The window is closed while the tuner listens to the cable.
    s.studio = None;
    let chosen = Settings::load(&Places::under(&s.folder)).tuner;
    assert_eq!((chosen.microphone, chosen.input), (false, None));
}

#[test]
fn any_note_stays_on_until_it_is_switched_off() {
    let mut s = Stage::new("any note stays");
    open(&mut s, None);
    for (choice, later) in [
        (Choice::Chromatic, Choice::Chromatic),
        // A string is held for as long as the tuner is open.
        (Choice::String(5), Choice::Auto),
    ] {
        s.studio().set_tuner_choice(choice);
        s.rest(2);
        s.studio().close_tuner();
        s.rest(4);
        open(&mut s, None);
        assert_eq!(s.studio().tuner_choice(), later);
    }
}

#[test]
fn what_is_chosen_while_it_listens_to_the_cable_stays_chosen() {
    let mut s = with_a_cable("tuner own choice");
    open(&mut s, None);
    let button = settings(&mut s);
    s.tap(Role::Button, &button);
    s.tap(Role::RadioButton, "MIDI guitar");
    s.rest(14);
    assert!(s.has("Plug in your guitar"), "{:?}", s.controls);
    s.key(Modifiers::NONE, Key::Escape);
    s.key(Modifiers::NONE, Key::Escape);
    assert!(!s.studio().tuner_is_open());
    // Somebody tunes another guitar with a microphone while the cable stays plugged in.
    open(&mut s, None);
    s.studio().choose_microphone(Some("mic".into()));
    s.rest(2);
    s.studio().close_tuner();
    s.rest(4);
    let by_microphone = (Source::Microphone, Some("mic".into()));
    assert_eq!(source(&mut s), by_microphone);
    open(&mut s, None);
    assert_eq!(source(&mut s), by_microphone);
}

#[test]
fn a_keyboard_is_not_asked_for_its_strings() {
    let status = |known, mode| EngineStatus {
        mode_known: known,
        mode,
        ..EngineStatus::default()
    };
    let named = |name: &str, is_jamstik| GuitarLink::Connected {
        name: name.into(),
        is_jamstik,
    };
    let keys = named("Stage keys", false);
    let usual = InputConfig::default();
    let over = |link: &GuitarLink, input: &InputConfig, status: &EngineStatus| {
        Ears::over_midi(link, input, status)
    };
    // Before the first notes nobody can know.
    let quiet = status(false, GuitarMode::Single);
    let unsure = Ears::Unsure("Stage keys".into());
    assert_eq!(over(&keys, &usual, &quiet), unsure);
    let one_channel = status(true, GuitarMode::Single);
    let stringless = Ears::Stringless("Stage keys".into());
    assert_eq!(over(&keys, &usual, &one_channel), stringless);
    let set = InputConfig {
        mode: ModeSetting::Single,
        ..usual
    };
    assert_eq!(over(&keys, &set, &quiet), stringless, "what is set counts");
    let each_string = status(true, GuitarMode::Multi);
    assert_eq!(over(&keys, &usual, &each_string), Ears::Guitar);
    for guitar in [named("My Guitar", false), named("Stick", true)] {
        assert_eq!(over(&guitar, &usual, &one_channel), Ears::Guitar);
    }
    assert_eq!(over(&GuitarLink::None, &usual, &quiet), Ears::NoGuitar);
}

#[test]
fn whoever_has_no_strings_on_the_cable_is_offered_another_way_at_once() {
    for (ears, line) in [
        (Ears::Unsure("Stage keys".into()), "Pluck a string"),
        (
            Ears::Stringless("Stage keys".into()),
            "This controller has no strings to tune",
        ),
    ] {
        let mut s = Stage::new("tuner keyboard");
        open(&mut s, Some(ears));
        assert!(s.has(line), "{:?}", s.controls);
        assert!(settings(&mut s).contains("Stage keys"));
        s.find(Role::Button, "Use a microphone or cable");
    }
}

#[test]
fn the_answer_that_helps_most_stands_at_the_right() {
    let mut s = Stage::new("tuner answers");
    let trouble = Ears::Trouble {
        words: TROUBLE.into(),
        permission: false,
        silent: false,
    };
    open(&mut s, Some(trouble));
    let again = s.find(Role::Button, "Try again");
    let other = s.find(Role::Button, "Use a MIDI guitar");
    assert!(other.right() < again.left(), "{other:?} {again:?}");
    assert!(s.has("This input cannot be used"), "{:?}", s.controls);
    assert!(s.has(TROUBLE), "the reason is said as well");
}

#[test]
fn strings_say_nothing_until_something_listens() {
    let written = |s: &mut Stage, words: &str| s.read().iter().filter(|t| t.words == words).count();
    let mut s = Stage::new("tuner bare strings");
    open(&mut s, Some(Ears::NoGuitar));
    assert_eq!(written(&mut s, "Not heard yet"), 0);
    assert_eq!(written(&mut s, "Tap a string to stay with it"), 0);
    assert_eq!(s.described("String 6, E2"), "");
    open(&mut s, Some(Ears::Guitar));
    assert_eq!(written(&mut s, "Not heard yet"), 6);
    assert_eq!(written(&mut s, "Tap a string to stay with it"), 1);
    assert_eq!(s.described("String 6, E2"), "Not heard yet");
}

#[test]
fn whoever_plays_through_roadie_reads_why_they_are_silent_now() {
    const OFF: &str = "Your sound is off while you tune";
    let cable = Ears::Microphone("box".into());
    for ears in [cable, Ears::Guitar, Ears::Unsure("Stage keys".into())] {
        let mut s = with_a_cable("tuner silence");
        s.screen = SMALLEST;
        // It turns to the cable by itself.
        open(&mut s, None);
        open(&mut s, Some(ears.clone()));
        assert!(s.has(OFF), "{ears:?}: {:?}", s.controls);
        // The longest words that stand in the same line.
        s.studio().set_tuner_choice(Choice::String(6));
        s.rest(4);
        let all = s.read();
        let at = |begins: &str| all.iter().find(|t| t.words.starts_with(begins)).unwrap();
        let (held, off) = (at("Staying with this string"), at(OFF));
        assert!(!held.cut && !off.cut && !off.covered, "{held:?} {off:?}");
        assert!(held.place.right() + 20.0 < off.place.left());
    }
    // A guitar in front of a microphone sounds by itself.
    let mut s = Stage::new("tuner beside a microphone");
    open(&mut s, Some(Ears::Microphone("Webcam".into())));
    assert!(s.has("Pluck a string") && !s.has(OFF), "{:?}", s.controls);
}

#[test]
fn a_step_says_where_it_led() {
    let mut s = Stage::new("tuner steps");
    open(&mut s, Some(Ears::Guitar));
    let button = settings(&mut s);
    s.tap(Role::Button, &button);
    assert_eq!(s.described("Tuning, next"), "Now Standard");
    s.tap(Role::Button, "Tuning, next");
    assert!(s.has("Tuning: Drop D"), "{:?}", s.controls);
    s.tap(Role::Button, "Tuning, next");
    assert!(s.has("Tuning: Semitone down"), "{:?}", s.controls);
}

#[test]
fn a_tuning_of_ones_own_is_one_of_the_steps() {
    let mut s = Stage::new("tuner own tuning");
    let own = [64, 59, 55, 50, 43, 36];
    let config = InputConfig {
        tuning: own,
        ..InputConfig::default()
    };
    s.studio().dispatch(Action::SetInput { config });
    open(&mut s, Some(Ears::Guitar));
    let button = settings(&mut s);
    s.tap(Role::Button, &button);
    assert!(s.has("Tuning: Own tuning"), "{:?}", s.controls);
    s.tap(Role::Button, "Tuning, next");
    assert!(s.has("Tuning: Standard"), "{:?}", s.controls);
    s.tap(Role::Button, "Tuning, previous");
    assert_eq!(s.studio().view().input.tuning, own);
}

#[test]
fn one_tap_leads_back_to_the_usual_pitch() {
    let mut s = Stage::new("tuner back to 440");
    open(&mut s, Some(Ears::Guitar));
    let button = settings(&mut s);
    s.tap(Role::Button, &button);
    assert!(!s.has("Back to 440 Hz"));
    (0..3).for_each(|_| s.tap(Role::Button, "Pitch of A, less"));
    assert_eq!(s.studio().tuner_reference(), 437.0);
    s.tap(Role::Button, "Back to 440 Hz");
    assert_eq!(s.studio().tuner_reference(), 440.0);
    assert!(!s.has("Back to 440 Hz"));
}

#[test]
fn all_of_the_panel_can_be_read_in_the_smallest_window() {
    let mut s = Stage::new("tuner panel");
    s.screen = SMALLEST;
    open(&mut s, Some(Ears::Guitar));
    let button = settings(&mut s);
    s.tap(Role::Button, &button);
    s.rest(20);
    let all = s.read();
    for words in ["Tuning", "Also for the neck and lessons", "Any note"] {
        let found = all.iter().find(|t| t.words == words);
        let found = found.unwrap_or_else(|| panic!("{words} is missing"));
        assert!(!found.cut && !found.covered, "{found:?}");
    }
    let guide = s.find(Role::Link, "How to tune, in the guide");
    let window = Rect::from_min_max(pos2(0.0, 0.0), SMALLEST.to_pos2());
    assert!(window.shrink(8.0).contains_rect(guide), "{guide:?}");
}
