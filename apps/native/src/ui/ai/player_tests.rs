//! Roadie and Sound design the way a player meets them: with fingers, mouse and keys, letter by letter.

use super::{
    tests::{sound, stage, until},
    Staged, STATES,
};
use crate::{
    files::{AgentMode, AgentPlacement, Workspace},
    ui::{
        practice::player_tests::{painted, texts, turn, Text},
        tests::Stage,
        AskPage,
    },
};
use eframe::egui::{
    accesskit::Role, vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect, Shape, Vec2,
};
use rh_model::TransportState;

pub(super) const SMALLEST: Vec2 = Vec2::new(1140.0, 660.0);

/// Roadie with the cursor in its field, in the smallest window.
fn roadie(name: &str) -> Stage {
    let mut s = Stage::new(&format!("roadie-{name}"));
    s.screen = SMALLEST;
    s.rest(3);
    s.key(Modifiers::NONE, Key::S);
    s
}

/// Letter by letter, as a keyboard sends it: a key and what it writes.
pub(super) fn write(s: &mut Stage, words: &str) {
    for letter in words.chars() {
        let name = letter.to_uppercase().to_string();
        let key = match letter {
            ' ' => Some(Key::Space),
            _ => Key::from_name(&name),
        };
        let event = |pressed| {
            key.map(|key| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
        };
        let mut events: Vec<Event> = event(true).into_iter().collect();
        events.push(Event::Text(letter.into()));
        s.frame(events);
        s.frame(event(false).into_iter().collect());
    }
    s.rest(2);
}

pub(super) fn send(s: &mut Stage, words: &str) {
    write(s, words);
    s.key(Modifiers::NONE, Key::Enter);
}

/// With the mouse, not with a finger.
pub(super) fn click_at(s: &mut Stage, pos: Pos2) {
    for pressed in [true, false] {
        s.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    s.rest(4);
}

fn click(s: &mut Stage, role: Role, name: &str) {
    let at = s.find(role, name).center();
    click_at(s, at);
}

pub(super) fn is_typing(s: &Stage) -> bool {
    s.ctx.egui_wants_keyboard_input()
}

#[test]
fn the_next_request_can_be_typed_right_away() {
    let mut s = roadie("next");
    let cycle = s.studio().view().project.cycle;
    send(&mut s, "tempo 90");
    assert_eq!(s.studio().view().project.tempo, 90.0);
    send(&mut s, "click on");
    let project = &s.studio().view().project;
    assert!(project.metronome.on, "it was asked for");
    assert_eq!(project.cycle, cycle, "C is only a letter here");
    assert_eq!(s.state(), TransportState::Stopped, "and so is Space");
    write(&mut s, "record a bass");
    assert_eq!(s.state(), TransportState::Stopped, "R records nothing");

    // Escape gives the keys back to the studio, and only the next one closes the panel.
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, Some(AskPage::Roadie));
    s.key(Modifiers::NONE, Key::Space);
    assert_eq!(s.state(), TransportState::Playing);
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, None);
}

#[test]
fn whoever_has_sent_nothing_leaves_with_one_escape() {
    let mut s = roadie("one-escape");
    write(&mut s, "how");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, None);
}

#[test]
fn a_finger_puts_the_keyboard_away_and_the_mouse_does_not() {
    let mut s = roadie("send");
    write(&mut s, "tempo 90");
    click(&mut s, Role::Button, "Send");
    assert!(is_typing(&s), "whoever types and clicks goes on typing");
    write(&mut s, "tempo 95");
    s.tap(Role::Button, "Send");
    assert_eq!(s.studio().view().project.tempo, 95.0);
    assert!(!is_typing(&s), "the answer needs the room of the keyboard");
}

#[test]
fn the_next_wish_can_be_typed_while_the_first_is_on_its_way() {
    let (mut s, service) = stage("next-wish");
    s.key(Modifiers::NONE, Key::S);
    send(&mut s, "darker");
    until(&mut s, "the question", |s| s.has("Cancel"));
    write(&mut s, "more space");
    assert_eq!(s.ui.ask.wish, "more space");
    assert_eq!(s.state(), TransportState::Stopped);
    service.answer.send(vec![sound("Coal", 0.1)]).unwrap();
    until(&mut s, "the idea", |s| s.has("Coal"));
    assert_eq!(s.ui.ask.wish, "more space", "an answer leaves it alone");

    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, Some(AskPage::Ask), "the keys are back");
    s.key(Modifiers::NONE, Key::Space);
    assert_eq!(s.state(), TransportState::Playing);
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, Some(AskPage::Roadie));
}

/// All that is written in the panel in the next picture. Docked, it takes the right end of the window.
pub(super) fn written(s: &mut Stage) -> Vec<Text> {
    let left = s.screen.x - super::width(s.screen.x);
    let mut all = texts(&painted(s));
    all.retain(|text| text.place.left() > left);
    all
}

#[track_caller]
pub(super) fn find<'a>(all: &'a [Text], words: &str) -> &'a Text {
    let found = all.iter().rev().find(|text| text.words == words);
    found.unwrap_or_else(|| {
        let all: Vec<&str> = all.iter().map(|t| t.words.as_str()).collect();
        panic!("no {words} in {all:?}")
    })
}

/// Between the line below the heading and the suggestions at the foot, where Roadie answers.
fn talk(s: &mut Stage) -> Rect {
    let bar = foot(s, "Commands").top();
    let all = written(s);
    let line = all.iter().find(|t| t.words.ends_with("On this device"));
    let left = s.screen.x - super::width(s.screen.x);
    Rect::from_min_max(
        Pos2::new(left, line.unwrap().place.bottom()),
        Pos2::new(s.screen.x, bar),
    )
}

/// The suggestion of this name at the foot. An answer may have a request that is called the same.
#[track_caller]
fn foot(s: &Stage, name: &str) -> Rect {
    let named = s
        .controls
        .iter()
        .filter(|c| c.0 == Role::Button && c.1 == name);
    let places = named.map(|c| c.2);
    places
        .max_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap_or_else(|| panic!("no {name} in {:?}", s.controls))
}

/// Until whatever moves has come to rest.
pub(super) fn settle(s: &mut Stage) {
    s.wait(1.0);
    s.rest(3);
}

/// The button of this name in the panel. Behind it may be another one that is called the same.
#[track_caller]
pub(super) fn here(s: &Stage, name: &str) -> Rect {
    let left = s.screen.x - super::width(s.screen.x);
    let mut found = s.controls.iter().filter(|c| c.0 == Role::Button);
    found
        .find(|c| c.1 == name && c.2.right() > left)
        .unwrap_or_else(|| panic!("no {name} in {:?}", s.controls))
        .2
}

/// Tap a button of the conversation, after bringing it into sight with the wheel if need be.
#[track_caller]
pub(super) fn reach(s: &mut Stage, name: &str) {
    let over = vec2(s.screen.x - 100.0, s.screen.y / 2.0);
    for _ in 0..40 {
        let top = here(s, "Close").bottom() + 14.0;
        // Above the field is the way back.
        let end = here(s, "Ask").top() - 60.0;
        match here(s, name) {
            at if at.top() < top => turn(s, over, 60.0),
            at if at.bottom() > end => turn(s, over, -60.0),
            at => return s.tap_at(at.center()),
        }
    }
    panic!("{name} never came into sight: {:?}", s.controls);
}

/// What has the keys.
pub(super) fn focused(s: &Stage) -> String {
    let id = s.ctx.memory(|m| m.focused());
    let rect = id.and_then(|id| s.ctx.read_response(id)).map(|r| r.rect);
    let mut here = s.controls.iter().filter(|c| Some(c.2) == rect);
    here.next().map_or(String::new(), |c| c.1.clone())
}

#[track_caller]
pub(super) fn tab_to(s: &mut Stage, name: &str) {
    for _ in 0..90 {
        s.key(Modifiers::NONE, Key::Tab);
        if focused(s) == name {
            return;
        }
    }
    panic!("the keys never come to {name}");
}

#[test]
fn a_request_that_an_answer_names_is_sent_with_a_tap() {
    let mut s = roadie("requests");
    send(&mut s, "Commands");
    settle(&mut s);
    s.tap(Role::Button, "Tempo 100");
    assert_eq!(s.studio().view().project.tempo, 100.0);
    settle(&mut s);
    let all = written(&mut s);
    assert!(
        !all.iter()
            .any(|t| t.words.contains('“') && !t.words.contains('.')),
        "what can be tapped needs no quotation marks"
    );
    assert!(all.iter().all(|t| !t.cut), "and is never cut");
}

#[test]
fn the_guide_opens_place_by_place() {
    let mut s = roadie("guide");
    s.tap(Role::Button, "Guide");
    settle(&mut s);
    let mut chapters: Vec<(String, Rect)> = s
        .controls
        .iter()
        .filter(|c| c.0 == Role::Button && c.1.starts_with("Guide · "))
        .map(|c| (c.1.clone(), c.2))
        .collect();
    assert!(chapters.len() > 5, "{chapters:?}");
    chapters.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    let first = &chapters[0].0;
    s.tap(Role::Button, first);
    settle(&mut s);
    let all = written(&mut s);
    let asked = find(&all, first).place;
    let under = |t: &&Text| t.place.top() > asked.bottom() && t.place.bottom() < talk_end(&all);
    assert!(
        all.iter().filter(under).count() > 0,
        "its words, or where in it"
    );
}

/// Where the suggestions begin, in a picture.
fn talk_end(all: &[Text]) -> f32 {
    find(all, "Commands").place.top() - 20.0
}

#[test]
fn a_wish_for_a_sound_reaches_sound_design_with_its_words() {
    let wish = "warm electric piano in a small club at night";
    let mut s = roadie("wish");
    send(&mut s, wish);
    settle(&mut s);
    s.tap(Role::Button, "Ask Sound design for this");
    assert_eq!(s.ui.ask.wish, wish);
    assert_eq!(
        s.ui.state.ask,
        Some(AskPage::Services),
        "nobody can answer yet"
    );

    let (mut s, service) = stage("wish-handed-over");
    s.ui.state.ask = None;
    s.key(Modifiers::NONE, Key::S);
    send(&mut s, wish);
    settle(&mut s);
    s.tap(Role::Button, "Ask Sound design for this");
    assert_eq!(s.ui.state.ask, Some(AskPage::Ask));
    assert!(is_typing(&s), "the words can still be changed");
    s.key(Modifiers::NONE, Key::Enter);
    let body = service
        .wishes
        .recv_timeout(std::time::Duration::from_secs(20));
    assert!(body.unwrap().contains(wish));
}

#[test]
fn an_answer_is_read_from_its_beginning() {
    let mut s = roadie("beginning");
    for words in ["Commands", "The guide", "Commands"] {
        send(&mut s, words);
        settle(&mut s);
        let talk = talk(&mut s);
        let mut all = written(&mut s);
        all.retain(|t| talk.contains(t.place.center()));
        let asked = find(&all, words).place;
        assert!(
            (talk.top()..talk.top() + 30.0).contains(&asked.top()),
            "{words}: {asked:?} in {talk:?}"
        );
    }
    // A short one stands at the end, with all of its words.
    send(&mut s, "tempo 90");
    settle(&mut s);
    let talk = talk(&mut s);
    let all = written(&mut s);
    assert!(talk.contains_rect(find(&all, "tempo 90").place));
}

#[test]
fn the_song_can_be_stopped_only_while_it_plays() {
    let mut s = roadie("stop");
    assert!(!s.has("Stop the song") && !s.has("Stop"));
    let places = |s: &Stage| ["Commands", "Guide", "Undo"].map(|name| foot(s, name));
    let before = places(&s);
    send(&mut s, "play");
    assert_eq!(s.state(), TransportState::Playing);
    assert_eq!(places(&s), before, "nothing moves away from under a finger");
    s.tap(Role::Button, "Stop the song");
    assert_eq!(s.state(), TransportState::Stopped);
}

#[test]
fn only_whole_suggestions_are_offered() {
    for (height, least) in [(660.0, 3), (720.0, 3), (768.0, 4), (864.0, 5)] {
        let mut s = roadie(&format!("whole-{height}"));
        s.screen = vec2(1140.0, height);
        s.rest(4);
        let bar = foot(&s, "Commands").top();
        let names = super::roadie::STARTERS.map(|(name, _)| name);
        let offered = s.controls.iter().filter(|c| names.contains(&c.1.as_str()));
        let ends: Vec<f32> = offered.map(|c| c.2.bottom()).collect();
        assert!(ends.len() >= least, "{height}: {}", ends.len());
        assert!(
            ends.iter().all(|end| *end <= bar),
            "{height}: {ends:?} and {bar}"
        );
    }
}

/// Let the panel float, this wide.
pub(super) fn float(s: &mut Stage, wide: i32) {
    let mut workspace: Workspace = s.studio().workspace();
    workspace.agent = AgentPlacement {
        mode: AgentMode::Floating,
        pos: Some([100, 20]),
        size: Some([wide, 620]),
    };
    s.studio().place_workspace(workspace);
    s.rest(3);
}

#[test]
fn no_title_is_cut() {
    for (screen, wide) in [
        (SMALLEST, None),
        (vec2(1536.0, 864.0), None),
        (SMALLEST, Some(360)),
        (SMALLEST, Some(420)),
        (vec2(1536.0, 864.0), Some(360)),
    ] {
        let mut s = Stage::new(&format!("titles-{}-{wide:?}", screen.x));
        s.screen = screen;
        s.rest(2);
        if let Some(wide) = wide {
            float(&mut s, wide);
        }
        for (state, page) in STATES {
            s.ui.pretend.ai = Some(Box::new(Staged::named(state).unwrap().0));
            s.ui.state.ask = None;
            s.rest(2);
            s.ui.state.show_ask(page);
            s.rest(4);
            let close = s.find(Role::Button, "Close");
            let left = close.right() + 20.0 - wide.map_or(super::width(screen.x), |w| w as f32);
            let head = Rect::from_x_y_ranges(left..=close.right(), close.y_range());
            let mut all = texts(&painted(&mut s));
            all.retain(|t| head.contains(t.place.center()));
            assert!(!all.is_empty(), "{state}: no title");
            for text in all {
                assert!(!text.cut, "{state} at {wide:?}: {}", text.words);
            }
        }
    }
}

#[test]
fn a_word_says_that_the_panel_can_float() {
    let mut s = roadie("float-word");
    let all = written(&mut s);
    find(&all, "Float");
}

#[test]
fn a_panel_that_floats_or_docks_is_never_drawn_twice() {
    let mut s = roadie("float");
    let panels = |s: &Stage| s.controls.iter().filter(|c| c.1 == "Close").count();
    let mode = |s: &mut Stage| s.studio().workspace().agent.mode;
    let tap = |s: &mut Stage, name: &str| {
        let at = s.find(Role::Button, name).center();
        s.press(1, at);
        assert_eq!(panels(s), 1);
        s.lift(1, at);
        for _ in 0..4 {
            assert!(panels(s) <= 1);
            s.frame(vec![]);
        }
        assert_eq!(panels(s), 1);
    };
    tap(&mut s, "Float Roadie panel");
    assert_eq!(mode(&mut s), AgentMode::Floating);
    let floats = s.find(Role::Button, "Close");
    assert!(floats.right() < s.screen.x - 20.0, "{floats:?}");
    tap(&mut s, "Dock");
    assert_eq!(mode(&mut s), AgentMode::Docked);
}

#[test]
fn what_is_typed_stands_in_the_middle_of_its_field() {
    let mut s = roadie("middle");
    let send = s.find(Role::Button, "Send").center().y;
    let all = written(&mut s);
    let hint = find(&all, "Ask or give a command").place.center().y;
    assert!((hint - send).abs() < 1.5, "{hint} beside {send}");
    write(&mut s, "Loud");
    let all = written(&mut s);
    let typed = find(&all, "Loud").place.center().y;
    assert!((typed - send).abs() < 1.5, "{typed} beside {send}");
}

/// All corners of the lines that are drawn here.
fn corners(shapes: &[Shape], here: Rect) -> Vec<Pos2> {
    let mut all = vec![];
    for shape in shapes {
        match shape {
            Shape::Path(path) => all.extend(&path.points),
            Shape::LineSegment { points, .. } => all.extend(points),
            _ => {}
        }
    }
    all.retain(|p| here.contains(*p));
    all
}

#[test]
fn a_word_that_leads_to_another_page_has_an_arrow_to_the_right() {
    let mut s = roadie("arrow");
    let button = s.find(Role::Button, "Sound design");
    let shapes = painted(&mut s);
    let word = find(&texts(&shapes), "Sound design").place;
    let sign = corners(&shapes, button.with_min_x(word.right() + 1.0));
    let tip = sign.iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let ends = sign.iter().map(|p| p.y);
    let top = ends.clone().fold(f32::MAX, f32::min);
    let bottom = ends.fold(0.0, f32::max);
    assert!(bottom - top > 5.0, "it is no arrow: {sign:?}");
    assert!(
        (tip.y - (top + bottom) / 2.0).abs() < 1.0,
        "it points down: {sign:?}"
    );
}

#[test]
fn the_keys_go_along_to_the_new_answer() {
    let mut s = roadie("keys-along");
    send(&mut s, "Commands");
    s.key(Modifiers::NONE, Key::Escape);
    settle(&mut s);
    tab_to(&mut s, "Tempo 100");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.studio().view().project.tempo, 100.0);
    settle(&mut s);
    assert_eq!(focused(&s), "Tempo 100");
    let id = s.ctx.memory(|m| m.focused()).unwrap();
    let place = s.ctx.read_response(id).unwrap().rect;
    let talk = talk(&mut s);
    assert!(talk.contains_rect(place), "{place:?} in {talk:?}");
    let all = written(&mut s);
    assert_eq!(
        find(&all, "Tempo 100").place.top().round(),
        place.top().round()
    );
}
