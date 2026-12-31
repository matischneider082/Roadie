//! The page about AI apps, the way a player meets it: who is here, what they did, and how one is set up.

use super::{
    design_tests::{picture, LARGE},
    player_tests::{find, focused, here, settle, tab_to, written, SMALLEST},
    service_tests::{says, tap},
};
use crate::{
    host::agent::wire::Answer,
    theme,
    ui::{practice::player_tests::painted, tests::Stage, AskPage},
};
use eframe::egui::{accesskit::Role, Key, Modifiers, Rect, Shape};
use rh_model::{Action, Patch};
use serde_json::{json, Value};

/// The page with these AI apps connected.
fn page(name: &str, apps: &[&str]) -> Stage {
    let mut s = Stage::new(&format!("ask-apps-{name}"));
    s.studio().allow_agents(true);
    for app in apps {
        s.studio().somebody_came(app);
    }
    s.ui.state.show_ask(AskPage::Apps);
    settle(&mut s);
    s
}

/// Call a tool as an AI app and wait for what it is told.
fn ask(s: &mut Stage, client: &str, tool: &str, args: Value) -> Answer {
    let answer = s.studio().call_as(client, tool, args);
    while !answer.is_finished() {
        s.rest(1);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    s.rest(2);
    answer.join().unwrap()
}

fn tempo(s: &mut Stage) -> f32 {
    s.studio().view().project.tempo
}

/// What is filled with ivory in the panel: the answer that the page waits for.
fn filled(s: &mut Stage) -> Vec<Rect> {
    let left = s.screen.x - crate::ui::ai::width(s.screen.x);
    let shapes = painted(s);
    let pills = shapes.iter().filter_map(|shape| match shape {
        Shape::Rect(r) if r.fill == theme::IVORY && r.rect.height() > 40.0 => Some(r.rect),
        _ => None,
    });
    pills.filter(|r| r.left() > left).collect()
}

#[test]
fn one_app_is_sent_away_and_the_others_stay() {
    let mut s = page("away", &["Claude", "Codex"]);
    let row = here(&s, "Send Claude away");
    let name = find(&written(&mut s), "Claude").place;
    assert!(row.y_range().contains(name.center().y), "beside its name");
    tap(&mut s, "Send Claude away");
    s.rest(2);
    assert!(ask(&mut s, "Claude", "set_tempo", json!({"bpm": 99})).error);
    assert!(!ask(&mut s, "Codex", "set_tempo", json!({"bpm": 98})).error);
    assert_eq!(tempo(&mut s), 98.0);
    let all = written(&mut s);
    find(&all, "Sent away");
    assert_eq!(here(&s, "Let Claude in again").center().y, row.center().y);
    assert!(s.has("Send Codex away"));
    tap(&mut s, "Let Claude in again");
    s.rest(2);
    assert!(!ask(&mut s, "Claude", "set_tempo", json!({"bpm": 99})).error);
    assert!(s.has("Send Claude away"));
}

#[test]
fn the_keys_stay_with_the_app_that_was_sent_away() {
    let mut s = page("away-keys", &["Claude", "Codex"]);
    tab_to(&mut s, "Send Claude away");
    s.key(Modifiers::NONE, Key::Enter);
    s.rest(2);
    assert_eq!(focused(&s), "Let Claude in again");
    s.key(Modifiers::NONE, Key::Enter);
    s.rest(2);
    assert_eq!(focused(&s), "Send Claude away");
}

#[test]
fn the_last_change_is_taken_back_where_it_is_told() {
    let mut s = page("back", &["Claude"]);
    let before = tempo(&mut s);
    ask(&mut s, "Claude", "set_tempo", json!({"bpm": 97}));
    ask(&mut s, "Claude", "set_tempo", json!({"bpm": 99}));
    let all = written(&mut s);
    let (title, told) = (
        find(&all, "Last change").place,
        find(&all, "Claude set the tempo to 99").place,
    );
    assert!(title.bottom() <= told.top());
    assert!(!says(&all, "Claude set the tempo to 97"), "only the last");
    tap(&mut s, "Take it back: Claude set the tempo to 99");
    s.rest(2);
    assert_eq!(tempo(&mut s), 97.0);
    tap(&mut s, "Take it back: Claude set the tempo to 97");
    s.rest(2);
    assert_eq!(tempo(&mut s), before);
    assert!(!says(&written(&mut s), "Last change"));
    // What came after it has another way back.
    ask(&mut s, "Claude", "set_tempo", json!({"bpm": 99}));
    s.studio().dispatch(Action::SetTempo { bpm: 120.0 });
    s.rest(2);
    find(&written(&mut s), "Claude set the tempo to 99");
    assert!(!s.has("Take it back: Claude set the tempo to 99"));
}

#[test]
fn a_deleted_sound_can_be_brought_back_whatever_came_after() {
    let mut s = page("deleted", &["Claude"]);
    let mut patch: Patch = s.studio().view().project.tracks[0].patch.clone();
    (patch.id, patch.name) = (String::new(), "My cellar".into());
    s.studio().dispatch(Action::SaveSound { patch });
    let mine = s.studio().view().my_sounds.clone();
    ask(&mut s, "Claude", "delete_sound", json!({"id": mine[0].id}));
    ask(&mut s, "Claude", "set_tempo", json!({"bpm": 99}));
    s.studio().dispatch(Action::SetTempo { bpm: 120.0 });
    s.rest(2);
    let all = written(&mut s);
    let y = |words: &str| find(&all, words).place.top();
    let deleted = "Claude deleted My cellar from My sounds";
    assert!(y("Last changes") < y("Claude set the tempo to 99"));
    assert!(y("Claude set the tempo to 99") < y(deleted));
    tap(&mut s, &format!("Take it back: {deleted}"));
    s.rest(2);
    assert_eq!(s.studio().view().my_sounds, mine);
    assert!(!says(&written(&mut s), deleted));
}

#[test]
fn setting_up_begins_with_a_button_and_a_terminal_comes_last() {
    let mut s = picture("appsOff", LARGE);
    let connect = here(&s, "Connect automatically");
    let first = here(&s, "Claude Desktop");
    for later in ["Antigravity", "Cursor", "VS Code"] {
        let place = here(&s, later);
        assert!((first.top(), first.left()) < (place.top(), place.left()));
        for last in ["Claude Code", "Codex (ChatGPT)"] {
            let last = here(&s, last);
            assert!((place.top(), place.left()) < (last.top(), last.left()));
        }
    }
    assert!(first.bottom() < connect.top());
    // It is what the page waits for, and the way by hand comes after it.
    assert_eq!(filled(&mut s), [connect]);
    let all = written(&mut s);
    let y = |words: &str| find(&all, words).place.top();
    assert!(connect.bottom() < y("Or by hand"));
    assert!(!says(&all, "terminal"), "nothing about it here");
    // Where only a command helps, copying it is the answer.
    tap(&mut s, "Claude Code");
    settle(&mut s);
    assert!(!s.has("Connect automatically"));
    let copy = here(&s, "Copy");
    assert_eq!(filled(&mut s), [copy]);
}

#[test]
fn connecting_says_what_is_left_to_do_or_where_to_go_on() {
    let mut s = page("connect", &[]);
    let file = s.ui.ask.guide.set_ups[0].file.clone().unwrap();
    assert!(file.starts_with(&s.folder), "no settings of a real app");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "[]").unwrap();
    tap(&mut s, "Connect automatically");
    settle(&mut s);
    let all = written(&mut s);
    find(
        &all,
        "Roadie could not change the settings of that app. Follow the steps below instead.",
    );
    for strange in ["JSON", "object", "config must"] {
        assert!(!says(&all, strange), "{strange}");
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "[]", "untouched");
    assert!(s.has("Copy"));
    // Then it works.
    std::fs::write(&file, "{}").unwrap();
    tap(&mut s, "Connect automatically");
    settle(&mut s);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("roadie"));
    let last = s.ui.ask.guide.set_ups[0].steps.last().unwrap().clone();
    let all = written(&mut s);
    find(
        &all,
        &format!("Roadie is in the settings of Claude Desktop now. {last}"),
    );
    assert!(!s.has("Copy"), "nothing is left to do by hand");
    assert!(filled(&mut s).is_empty());
}

#[test]
fn the_page_about_ai_apps_stays_short_in_the_smallest_window() {
    let s = picture("appsOff", SMALLEST);
    let connect = here(&s, "Connect automatically");
    assert!(
        connect.bottom() < SMALLEST.y,
        "in sight at once: {connect:?}"
    );
    let role = s.controls.iter().find(|c| c.1 == "Set up your AI app");
    assert_eq!(role.map(|c| c.0), Some(Role::Heading));
}
