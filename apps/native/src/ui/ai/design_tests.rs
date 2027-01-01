//! Sound design the way a player meets it: what stands where, what a tap does, and what is said when it goes wrong.

use super::{
    player_tests::{
        click_at, find, float, focused, here, is_typing, reach, send, settle, tab_to, write,
        written, SMALLEST,
    },
    tests::{playing, read, sound, stage, until, Pretender},
    words::{EXAMPLES, STARTERS},
    Staged, STATES,
};
use crate::ui::{
    practice::player_tests::{painted, texts, Text},
    tests::Stage,
    typing::pretend as desk,
    widgets::by_keyboard::walk,
    AskPage,
};
use eframe::egui::{
    accesskit::Role, style::ScrollAnimation, vec2, Event, Key, Modifiers, Rect, Vec2,
};
use rh_ai::provider::Provider;
use rh_model::{Action, Template};
use std::{io::Write, net::TcpListener, sync::mpsc, thread, time::Duration};

pub(super) const LARGE: Vec2 = Vec2::new(1536.0, 864.0);

/// The panel in one of its staged states, in a window of this size.
pub(super) fn picture(state: &str, screen: Vec2) -> Stage {
    let mut s = Stage::new(&format!("design-{state}-{}", screen.x));
    s.screen = screen;
    let (staged, page) = Staged::named(state).unwrap();
    s.ui.pretend.ai = Some(Box::new(staged));
    s.ui.state.show_ask(page);
    s.rest(8);
    s
}

/// What can be seen of the conversation in the next picture, above the line over the field.
fn in_sight(s: &mut Stage) -> (Vec<Text>, Rect) {
    let mut all = written(s);
    let field = s.find(Role::Button, "Ask");
    let end = s
        .controls
        .iter()
        .filter(|c| c.1.starts_with("Back to "))
        .map(|c| c.2.top())
        .fold(field.top(), f32::min);
    let head = s.find(Role::Button, "Close").bottom();
    let left = s.screen.x - super::width(s.screen.x);
    let talk = Rect::from_x_y_ranges(left..=s.screen.x, head..=end);
    all.retain(|text| talk.contains_rect(text.place));
    (all, talk)
}

fn has_words(all: &[Text], words: &str) -> bool {
    all.iter().any(|text| text.words == words)
}

#[test]
fn no_names_from_inside_the_program_stand_under_a_sound() {
    for state in ["answer", "untried", "one", "long"] {
        let mut s = picture(state, LARGE);
        for text in written(&mut s) {
            let word = |w: &str| w.chars().skip(1).any(char::is_uppercase);
            let inside = text.words.split_whitespace().any(word) || text.words.contains(" · ");
            assert!(!inside, "{state}: {}", text.words);
        }
    }
}

#[test]
fn the_sounds_of_an_answer_are_in_sight_before_anything_about_them() {
    let mut s = picture("answer", SMALLEST);
    let (all, talk) = in_sight(&mut s);
    for name in ["Smoky Cellar", "Brick and Velvet", "Last Order"] {
        let row = s.find(Role::RadioButton, name);
        assert!(talk.contains_rect(row), "{name}: {row:?} in {talk:?}");
    }
    let last = find(&all, "Slow, round and very dark").place.bottom();
    let about = |t: &&Text| t.words.starts_with("Three darker takes");
    let all = written(&mut s);
    let about = all.iter().find(about).unwrap().place.top();
    assert!(about > last, "{about} after {last}");

    // Also when the wish and the names are long.
    let mut s = picture("long", SMALLEST);
    let (_, talk) = in_sight(&mut s);
    for name in [
        "Tremolo Suitcase After Midnight",
        "Underwater Ballroom Strings",
    ] {
        let row = s.find(Role::RadioButton, name);
        assert!(talk.contains_rect(row), "{name}: {row:?} in {talk:?}");
    }
}

#[test]
fn every_quick_wish_stands_whole_in_the_panel_and_comes_into_sight() {
    for screen in [SMALLEST, LARGE] {
        for state in ["new", "one", "answer"] {
            let mut s = picture(state, screen);
            let jump = ScrollAnimation::none();
            s.ctx.all_styles_mut(|style| style.scroll_animation = jump);
            let left = screen.x - super::width(screen.x);
            for name in STARTERS {
                let at = s.find(Role::Button, name);
                assert!(at.left() > left && at.right() < screen.x, "{name}: {at:?}");
            }
            let stops = walk(&mut s);
            for name in STARTERS {
                let stop = stops.iter().find(|stop| stop.name == name);
                let stop = stop.unwrap_or_else(|| panic!("{state}: no key leads to {name}"));
                assert!(
                    stop.seen.expand(1.0).contains_rect(stop.rect),
                    "{state}: {name} is at {:?}, seen {:?}",
                    stop.rect,
                    stop.seen
                );
            }
        }
    }
}

#[test]
fn who_answers_is_a_row_of_its_own() {
    let mut s = picture("new", SMALLEST);
    let all = written(&mut s);
    find(&all, "Claude answers");
    let gets =
        "It gets your wish and the settings of this sound. Your songs and your playing stay here.";
    find(&all, gets);

    let (mut s, service) = stage("who");
    find(&written(&mut s), "Your own service answers");
    answered(&mut s, &service, "darker", &["Coal"]);
    reach(&mut s, "Your own service answers. Change that");
    assert_eq!(s.ui.state.ask, Some(AskPage::Service));
}

#[test]
fn without_a_track_one_can_be_added_right_here() {
    let (mut s, service) = stage("add-a-track");
    let template = Template::Empty;
    s.studio().dispatch(Action::NewProject { template });
    s.rest(3);
    let all = written(&mut s);
    assert!(!has_words(&all, EXAMPLES[0]), "nothing to tap in vain");
    s.key(Modifiers::NONE, Key::S);
    write(&mut s, "darker");
    let button = here(&s, "Add a track");
    s.tap_at(button.center());
    assert_eq!(s.studio().view().project.tracks.len(), 1);
    assert!(!s.has("Add a track"));
    assert_eq!(s.ui.ask.wish, "darker", "what was typed is still there");
    s.tap(Role::Button, "Ask");
    let body = service.wishes.recv_timeout(Duration::from_secs(20));
    assert!(body.unwrap().contains("darker"));
}

/// An answer with these sounds has come.
fn answered(s: &mut Stage, service: &Pretender, wish: &str, names: &[&str]) {
    if !is_typing(s) {
        s.key(Modifiers::NONE, Key::S);
    }
    send(s, wish);
    let body = service.wishes.recv_timeout(Duration::from_secs(20));
    assert!(body.unwrap().contains(wish));
    // An idea that is the sound on the track is asked for once more.
    let tone = |i: usize| (wish.len() % 7 + i) as f32 / 10.0;
    let sounds = names.iter().enumerate();
    let sounds = sounds.map(|(i, name)| sound(name, tone(i))).collect();
    service.answer.send(sounds).unwrap();
    let last = names[names.len() - 1].to_owned();
    until(s, "the answer", |s| s.has(&last));
}

#[test]
fn starting_over_can_be_taken_back_until_the_next_wish() {
    let (mut s, service) = stage("start-over");
    answered(&mut s, &service, "darker", &["Low Lamp", "Wet Brick"]);
    s.tap(Role::Button, "Keep Wet Brick in My sounds");
    reach(&mut s, "Start over");
    settle(&mut s);
    assert!(!s.has("Wet Brick"), "the conversation is gone");
    find(&written(&mut s), "Conversation cleared.");
    assert_eq!(playing(&mut s), "Low Lamp", "sounds stay as they are");

    s.tap(Role::Button, "Bring it back");
    settle(&mut s);
    assert!(s.has("Low Lamp") && s.has("Wet Brick is in My sounds"));
    assert_eq!(s.studio().ai().turns().len(), 1);

    reach(&mut s, "Start over");
    s.ui.state.ask = None;
    s.rest(3);
    s.ui.state.show_ask(AskPage::Ask);
    s.rest(3);
    assert!(s.has("Bring it back"), "also after the panel was closed");
    answered(&mut s, &service, "brighter", &["Clear Glass"]);
    assert!(!s.has("Low Lamp") && !s.has("Bring it back"));
    let turns = s.studio().ai().turns();
    assert_eq!(turns.len(), 1, "the new wish has nothing to do with it");
}

/// A service that takes a key and has no credit for anybody. Tells every wish.
fn without_credit() -> (Stage, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let (heard, wishes) = mpsc::channel();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let Some((_, body)) = read(&stream) else {
                continue;
            };
            let _ = heard.send(body);
            let said = r#"{"error": {"code": "insufficient_quota", "message": "No money left."}}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 429 Too Many Requests\r\ncontent-type: application/json\r\ncontent-length: \
                 {}\r\nconnection: close\r\n\r\n{said}",
                said.len()
            );
        }
    });
    let mut s = Stage::new("design-no-credit");
    s.studio().ai_choose(Provider::OpenAi);
    s.studio().ai_set_address(&address);
    s.studio()
        .ai_set_key(Provider::OpenAi, "not-a-real-key")
        .unwrap();
    s.ui.state.show_ask(AskPage::Ask);
    s.rest(3);
    (s, wishes)
}

#[test]
fn help_on_another_page_leaves_the_wish_ready_to_send() {
    let (mut s, wishes) = without_credit();
    s.key(Modifiers::NONE, Key::S);
    send(&mut s, "darker");
    until(&mut s, "the message", |s| s.has("Add credit"));
    // The key is not needed for what follows.
    let forget = |s: &mut Stage| s.studio().ai_forget_key(Provider::OpenAi);
    let asked = wishes.recv_timeout(Duration::from_secs(20));
    let has_again = s.has("Try again");
    if !has_again {
        forget(&mut s);
    }
    assert!(asked.unwrap().contains("darker") && has_again);
    s.tap(Role::Button, "Add credit");
    let opened = desk::pages();
    let waits = s.ui.ask.wish.clone();
    s.tap(Role::Button, "Try again");
    let asked = wishes.recv_timeout(Duration::from_secs(20));
    let left = s.ui.ask.wish.clone();
    until(&mut s, "the message", |s| s.has("Add credit"));
    s.tap(Role::Button, "Ask another service");
    let (page, kept) = (s.ui.state.ask, s.ui.ask.wish.clone());
    forget(&mut s);
    assert_eq!(
        opened,
        ["https://platform.openai.com/settings/organization/billing"]
    );
    assert_eq!(waits, "darker", "it is in the field meanwhile");
    assert!(asked.unwrap().contains("darker"));
    assert_eq!(left, "", "and is not sent a second time by mistake");
    assert_eq!((page, kept.as_str()), (Some(AskPage::Services), "darker"));
}

#[test]
fn a_wish_that_is_cancelled_waits_in_the_field() {
    let (mut s, service) = stage("cancelled");
    s.key(Modifiers::NONE, Key::S);
    send(&mut s, "darker");
    service
        .wishes
        .recv_timeout(Duration::from_secs(20))
        .unwrap();
    s.tap(Role::Button, "Cancel");
    assert_eq!(s.ui.ask.wish, "darker");

    // Unless something else has been typed there meanwhile.
    s.key(Modifiers::NONE, Key::S);
    s.key(Modifiers::NONE, Key::Enter);
    write(&mut s, "brighter");
    s.tap(Role::Button, "Cancel");
    assert_eq!(s.ui.ask.wish, "brighter");
}

#[test]
fn the_keys_go_along_from_a_wish_to_its_answer() {
    let (mut s, service) = stage("design-keys");
    let at = s.find(Role::Button, "Close").center();
    click_at(&mut s, at - vec2(120.0, 0.0));
    tab_to(&mut s, "Darker");
    s.key(Modifiers::NONE, Key::Enter);
    s.rest(3);
    assert_eq!(focused(&s), "Darker", "what was asked, not a button");
    assert!(!s
        .controls
        .iter()
        .any(|c| c.0 == Role::Button && c.1 == "Darker"));
    s.key(Modifiers::NONE, Key::Tab);
    assert_eq!(focused(&s), "Cancel");
    service.answer.send(vec![sound("Coal", 0.1)]).unwrap();
    until(&mut s, "the idea", |s| s.has("Coal"));
    settle(&mut s);
    assert_eq!(focused(&s), "Darker", "they came along from Cancel");
    s.key(Modifiers::NONE, Key::Tab);
    assert_eq!(focused(&s), "Coal");
}

/// All that can be tapped has a name and can be seen when the keys come to it.
#[test]
fn the_keys_lead_through_every_page_of_the_panel() {
    for (state, _) in STATES {
        let mut s = picture(state, SMALLEST);
        let jump = ScrollAnimation::none();
        s.ctx.all_styles_mut(|style| style.scroll_animation = jump);
        let left = s.screen.x - super::width(s.screen.x);
        let mut stops = walk(&mut s);
        stops.retain(|stop| stop.rect.left() > left);
        assert!(stops.len() > 1, "{state}");
        for stop in stops {
            assert!(!stop.name.is_empty(), "{state}: silent at {:?}", stop.rect);
            assert!(
                stop.seen.expand(1.0).contains_rect(stop.rect),
                "{state}: {} is at {:?}, seen {:?}",
                stop.name,
                stop.rect,
                stop.seen
            );
        }
    }
}

#[test]
fn every_page_also_fits_the_narrowest_panel_that_floats() {
    let mut s = Stage::new("design-narrow");
    s.screen = SMALLEST;
    s.rest(2);
    float(&mut s, 360);
    let behind = s.controls.clone();
    for (state, page) in STATES {
        s.ui.pretend.ai = Some(Box::new(Staged::named(state).unwrap().0));
        s.ui.state.ask = None;
        s.rest(2);
        s.ui.state.show_ask(page);
        s.rest(4);
        // Where `float` puts it.
        let across = 100.0..=460.0;
        assert!(across.contains(&s.find(Role::Button, "Close").right()));
        for control in s.controls.iter().filter(|c| !behind.contains(c)) {
            let (_, name, at) = control;
            let fits = across.contains(&at.left()) && across.contains(&at.right());
            assert!(fits, "{state}: {name} at {at:?} in {across:?}");
        }
        for text in texts(&painted(&mut s)) {
            let is_mine = across.contains(&text.place.left())
                && !behind.iter().any(|c| c.2.contains_rect(text.place));
            assert!(
                !is_mine || across.contains(&text.place.right()),
                "{state}: {} at {:?} in {across:?}",
                text.words,
                text.place
            );
        }
    }
}

#[test]
fn the_newest_answer_is_read_from_its_beginning() {
    let (mut s, service) = stage("design-beginning");
    s.screen = SMALLEST;
    s.rest(2);
    let names = ["Low Lamp", "Wet Brick", "Coal"];
    for wish in ["darker", "more space", "softer"] {
        answered(&mut s, &service, wish, &names);
        settle(&mut s);
        let (all, talk) = in_sight(&mut s);
        let asked = find(&all, wish).place.top();
        assert!(
            (talk.top()..talk.top() + 30.0).contains(&asked),
            "{wish}: {asked} in {talk:?}"
        );
        s.frame(vec![Event::PointerGone]);
    }
}
