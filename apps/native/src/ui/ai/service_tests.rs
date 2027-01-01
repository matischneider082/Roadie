//! Who answers, the way a player meets it: the choice, a key, a test that fails, and the models.

use super::{
    design_tests::{picture, LARGE},
    player_tests::{find, focused, here, settle, tab_to, written, SMALLEST},
    tests::{read, stage, until},
    Staged,
};
use crate::{
    host::system::KEEPS_KEYS,
    studio::ai::{about, Lookup},
    theme,
    ui::{
        practice::player_tests::{painted, texts, turn, Text},
        tests::Stage,
        AskPage,
    },
};
use eframe::egui::{accesskit::Role, vec2, Key, Modifiers, Shape};
use rh_ai::provider::{ModelInfo, Provider, Service};
use std::{
    io::Write,
    net::TcpListener,
    panic::{catch_unwind, resume_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
};

/// Tap a control of the page, after bringing it into sight with the wheel if need be.
#[track_caller]
pub(super) fn tap(s: &mut Stage, name: &str) {
    let over = vec2(s.screen.x - 100.0, s.screen.y / 2.0);
    for _ in 0..40 {
        let top = here(s, "Close").bottom() + 14.0;
        match here(s, name) {
            at if at.top() < top => turn(s, over, 60.0),
            at if at.bottom() > s.screen.y - 96.0 => turn(s, over, -60.0),
            at => return s.tap_at(at.center()),
        }
    }
    panic!("{name} never came into sight: {:?}", s.controls);
}

pub(super) fn says(all: &[Text], words: &str) -> bool {
    all.iter().any(|text| text.words.contains(words))
}

#[test]
fn the_choice_of_a_service_begins_with_the_quickest_way_and_with_what_is_free() {
    let mut s = picture("services", LARGE);
    let all = written(&mut s);
    let y = |words: &str| find(&all, words).place.top();
    let quickest = "Quickest, with Claude, ChatGPT or Antigravity";
    assert!(y("Sign in with your subscription") < y(quickest));
    assert!(y(quickest) < y("With an API key"));
    assert!(y("With an API key") < y("Google Gemini"));
    assert!(y("Google Gemini") < y("Free to start with"));
    assert!(y("Free to start with") < y("Claude"));
    assert!(y("OpenRouter") < y("The other way round"));
    assert!(y("The other way round") < y("Connect an AI app"));
    let last = y("It changes your sounds and notes for you");
    assert!(last < LARGE.y - 20.0, "all of it without scrolling: {last}");
    // What few people need is one tap away.
    for rare in ["Ollama", "LM Studio", "Other service", "server", "format"] {
        assert!(!says(&all, rare), "{rare}");
    }
    s.tap(Role::Button, "More ways");
    settle(&mut s);
    for rare in ["Ollama", "LM Studio", "Other service"] {
        let place = here(&s, rare);
        assert!(place.bottom() < LARGE.y, "{rare}: {place:?}");
    }
    s.tap(Role::Button, "More ways");
    assert!(!s.has("Ollama"));
}

#[test]
fn what_is_in_use_is_never_folded_away() {
    let (mut s, _service) = stage("service-in-use");
    s.screen = vec2(1536.0, 1000.0);
    s.ui.state.show_ask(AskPage::Services);
    s.rest(3);
    let row = here(&s, "Other service");
    let state = find(&written(&mut s), "In use").place;
    assert!(row.contains_rect(state), "{state:?} in {row:?}");
}

#[test]
fn a_wish_waits_where_a_service_is_chosen() {
    let mut s = Stage::new("service-wish");
    let about = crate::ui::SongWish {
        wish: "The sound of Low Tide".into(),
        name: "Low Tide".into(),
    };
    crate::ui::keys::ask_for(s.studio.as_mut().unwrap(), &mut s.ui.state, about);
    s.rest(3);
    let words = "Your wish waits here: “The sound of Low Tide”";
    find(&written(&mut s), words);
}

#[test]
fn no_line_takes_back_what_another_says_about_a_subscription() {
    for state in ["services", "inUse", "noKey", "keySaved", "signIn"] {
        let mut s = picture(state, LARGE);
        let all = written(&mut s);
        assert!(!says(&all, "not enough"), "{state}");
    }
    // Whoever has one finds the way on the page of the company as well.
    let instead = "Sign in with your subscription instead";
    assert!(picture("noKey", SMALLEST).has(instead));
    assert!(!picture("signIn", SMALLEST).has(instead), "it is in use");
    assert!(!picture("ollama", SMALLEST).has(instead), "there is none");
    let mut s = Stage::new("service-instead");
    s.studio().ai_choose(Provider::Gemini);
    s.ui.state.show_ask(AskPage::Service);
    s.rest(3);
    // One frame more, and it would ask the programs of real accounts.
    let at = s.find(Role::Button, instead).center();
    s.press(1, at);
    s.lift(1, at);
    assert_eq!(s.ui.state.ask, Some(AskPage::SignIn));
}

/// A service that refuses everybody until it is told to answer.
fn strict(name: &str) -> (Stage, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let answers = Arc::new(AtomicBool::new(false));
    let is_open = answers.clone();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            if read(&stream).is_none() {
                continue;
            }
            let (status, body) = match is_open.load(Ordering::Relaxed) {
                true => ("200 OK", r#"{"object": "list", "data": [{"id": "one"}]}"#),
                false => ("401 Unauthorized", r#"{"error": {"message": "No."}}"#),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: \
                 {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let mut s = Stage::new(&format!("service-{name}"));
    s.studio().ai_choose(Provider::Custom);
    s.studio().ai_set_address(&address);
    s.ui.state.show_ask(AskPage::Service);
    s.rest(3);
    (s, answers)
}

fn tested(s: &mut Stage) {
    until(s, "the test", |s| {
        matches!(s.studio().ai().test(), Lookup::Done(_) | Lookup::Failed(_))
    });
    settle(s);
}

#[test]
fn a_key_that_was_refused_can_be_tested_again() {
    assert!(picture("keyWrong", SMALLEST).has("Test again"));
    let (mut s, answers) = strict("refused");
    tap(&mut s, "Test");
    tested(&mut s);
    assert!(says(&written(&mut s), "did not accept this key"));
    answers.store(true, Ordering::Relaxed);
    tap(&mut s, "Test again");
    tested(&mut s);
    assert!(!says(&written(&mut s), "did not accept this key"));
    assert!(matches!(s.studio().ai().test(), Lookup::Done(_)));
}

#[test]
fn the_keys_stay_where_they_are_while_a_service_is_tested() {
    let (mut s, answers) = strict("test-keys");
    tab_to(&mut s, "Test");
    s.key(Modifiers::NONE, Key::Enter);
    tested(&mut s);
    assert_eq!(focused(&s), "Test again");
    answers.store(true, Ordering::Relaxed);
    s.key(Modifiers::NONE, Key::Enter);
    tested(&mut s);
    assert_eq!(focused(&s), "Test");
}

#[test]
fn where_a_key_is_kept_can_be_read_to_its_end() {
    for screen in [SMALLEST, LARGE] {
        for state in ["keySaved", "keyWrong", "noKey"] {
            let mut s = picture(state, screen);
            let all = written(&mut s);
            for text in &all {
                assert!(!text.cut, "{state} at {screen}: {}", text.words);
            }
            assert!(says(&all, KEEPS_KEYS), "{state} at {screen}");
        }
    }
    // What stands in the field stands in the middle of it.
    let mut s = picture("noKey", SMALLEST);
    let paste = here(&s, "Paste").center().y;
    let hint = find(&written(&mut s), "Paste it here").place.center().y;
    assert!((hint - paste).abs() < 1.5, "{hint} beside {paste}");
}

/// Run this with a key for one's own service, which is forgotten whatever happens.
fn with_a_key(name: &str, test: impl FnOnce(&mut Stage)) {
    let (mut s, _service) = stage(name);
    let key = "not-a-real-key";
    s.studio().ai_set_key(Provider::Custom, key).unwrap();
    s.ui.state.show_ask(AskPage::Service);
    s.rest(3);
    let done = catch_unwind(AssertUnwindSafe(|| test(&mut s)));
    s.studio().ai_forget_key(Provider::Custom);
    if let Err(why) = done {
        resume_unwind(why);
    }
}

fn has_key(s: &mut Stage) -> bool {
    s.studio().ai_has_key(Provider::Custom)
}

#[test]
fn a_key_is_forgotten_only_after_a_question() {
    with_a_key("forget", |s| {
        s.tap(Role::Button, "Forget");
        assert!(has_key(s), "a slip beside Change deletes nothing");
        assert!(says(&written(s), "many services show a key only once"));
        s.tap(Role::Button, "Keep it");
        assert!(has_key(s) && s.has("Change"));

        s.tap(Role::Button, "Forget");
        s.key(Modifiers::NONE, Key::Escape);
        assert_eq!(s.ui.state.ask, Some(AskPage::Service), "only the question");
        assert!(has_key(s) && s.has("Change"));

        s.tap(Role::Button, "Forget");
        s.tap(Role::Button, "Forget the key");
        assert!(!has_key(s));
    });
}

#[test]
fn the_keys_go_along_to_the_question_and_back() {
    with_a_key("forget-keys", |s| {
        tab_to(s, "Forget");
        s.key(Modifiers::NONE, Key::Enter);
        s.rest(2);
        assert_eq!(focused(s), "Keep it", "Enter twice deletes nothing");
        s.key(Modifiers::NONE, Key::Enter);
        s.rest(2);
        assert_eq!(focused(s), "Forget");
        assert!(has_key(s));
    });
}

/// The models of Claude, with one more that only the service knows.
fn models() -> Stage {
    let mut s = Stage::new("service-models");
    let found = ModelInfo {
        id: "some-other-model".into(),
        name: "Some other model".into(),
    };
    s.ui.pretend.ai = Some(Box::new(Staged {
        ready: true,
        has_key: true,
        service: Some(Service::of(Provider::Claude)),
        models: Lookup::Done(vec![found]),
        ..Staged::default()
    }));
    s.ui.state.show_ask(AskPage::Models);
    s.rest(8);
    s
}

#[test]
fn a_model_is_listed_by_what_it_is_good_for() {
    let mut s = models();
    let all = written(&mut s);
    let row = |name: &str, id: &str| {
        let (name, id) = (find(&all, name).place, find(&all, id).place);
        let below = id.top() - name.top();
        assert!((10.0..32.0).contains(&below), "{name:?} and {id:?}");
        name.top()
    };
    let known = about(Provider::Claude).models;
    let first = row("Best choice", known[0].0);
    let second = row("Faster", known[1].0);
    let other = row("Some other model", "some-other-model");
    let rest = find(&all, "All models").place.top();
    assert!(first < second && second < rest && rest < other);

    // On the page of the service it is called the same.
    let mut s = picture("keySaved", LARGE);
    let all = written(&mut s);
    let model = find(&all, "Best choice").place.top();
    assert!(model < find(&all, known[0].0).place.top());
}

#[test]
fn the_model_in_use_is_marked_like_the_service_in_use() {
    for state in ["models", "modelsLocal", "inUse"] {
        let mut s = picture(state, SMALLEST);
        let left = s.screen.x - super::width(s.screen.x);
        let shapes = painted(&mut s);
        let lamp = |shape: &Shape| match shape {
            Shape::Circle(c) => c.fill == theme::LAMP && c.center.x > left && c.center.y > 180.0,
            _ => false,
        };
        assert!(!shapes.iter().any(lamp), "{state}: nothing is on");
        find(&texts(&shapes), "In use");
    }
    let s = picture("modelsLocal", SMALLEST);
    let roles = s.controls.iter().filter(|c| c.0 == Role::RadioButton);
    assert!(
        roles.filter(|c| c.1.contains(':')).count() == 3,
        "one of several"
    );
}
