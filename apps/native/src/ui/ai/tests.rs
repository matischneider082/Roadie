//! Fingers and keys on the panel, with a pretend service on this computer that answers with real sounds.

use super::{parts::field_id, player_tests::reach, service_tests::tap, Staged, STATES};
use crate::ui::{
    practice::player_tests::turn,
    tests::Stage,
    typing::pretend as desk,
    {AskPage, OpenSheet, View},
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Event, ImeEvent, Key, Modifiers, RawInput, Rect, TextEdit, Vec2,
};
use rh_ai::provider::Provider;
use rh_model::*;
use serde_json::json;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// Speaks the OpenAI chat format, has two models, and answers each wish when told to.
pub(super) struct Pretender {
    address: String,
    /// Let one wish be answered with these sounds.
    pub(super) answer: mpsc::Sender<Vec<Patch>>,
    /// The body of every wish.
    pub(super) wishes: mpsc::Receiver<String>,
}

fn service() -> Pretender {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let (answer, answers) = mpsc::channel::<Vec<Patch>>();
    let (heard, wishes) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let Some((asks, body)) = read(&stream) else {
                continue;
            };
            let reply = if asks {
                let _ = heard.send(body);
                let Ok(sounds) = answers.recv() else {
                    return;
                };
                let sounds: Vec<_> = sounds.iter().map(rh_ai::reply::write_sound).collect();
                let text = json!({"say": "Closed down, as if behind a door.", "sounds": sounds});
                json!({"choices": [{
                    "finish_reason": "stop",
                    "message": {"role": "assistant", "content": text.to_string()},
                }]})
            } else {
                json!({"object": "list", "data": [{"id": "small-one"}, {"id": "large-one"}]})
            };
            respond(stream, &reply.to_string());
        }
    });
    Pretender {
        address,
        answer,
        wishes,
    }
}

/// Whether it is a wish, and its body.
pub(super) fn read(stream: &TcpStream) -> Option<(bool, String)> {
    let mut from = BufReader::new(stream);
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if from.read_line(&mut head).ok()? == 0 {
            return None;
        }
    }
    let lower = head.to_lowercase();
    let length = lower
        .lines()
        .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok());
    let mut body = vec![0; length.unwrap_or(0)];
    from.read_exact(&mut body).ok()?;
    Some((
        head.starts_with("POST"),
        String::from_utf8_lossy(&body).into(),
    ))
}

fn respond(mut stream: TcpStream, body: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// A panel that asks the pretend service.
pub(super) fn stage(name: &str) -> (Stage, Pretender) {
    let service = service();
    let mut s = Stage::new(&format!("ask-{name}"));
    s.studio().ai_choose(Provider::Custom);
    s.studio().ai_set_address(&service.address);
    s.studio().ai_set_model("small-one");
    s.ui.state.show_ask(AskPage::Ask);
    s.rest(3);
    (s, service)
}

#[track_caller]
pub(super) fn until(s: &mut Stage, what: &str, mut done: impl FnMut(&mut Stage) -> bool) {
    let start = Instant::now();
    while !done(s) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "waiting for {what}"
        );
        thread::sleep(Duration::from_millis(5));
        s.rest(1);
    }
    s.rest(3);
}

pub(super) fn sound(name: &str, tone: f32) -> Patch {
    // A named modelled voice makes the pretend answers independent of release packs.
    let mut patch = rh_dsp::find_patch("soft-electric").unwrap().clone();
    patch.name = name.into();
    patch.macros[0] = tone;
    patch
}

pub(super) fn playing(s: &mut Stage) -> String {
    s.studio().view().project.tracks[0].patch.name.clone()
}

pub(super) fn type_in(s: &mut Stage, text: &str) {
    s.frame(vec![Event::Text(text.into())]);
    s.rest(2);
}

#[test]
fn a_wish_becomes_ideas_that_can_be_tried_kept_and_taken_back() {
    let (mut s, service) = stage("wish");
    let first = playing(&mut s);
    s.key(Modifiers::NONE, Key::S);
    type_in(&mut s, "darker, like a cellar");
    s.key(Modifiers::NONE, Key::Enter);
    let body = service
        .wishes
        .recv_timeout(Duration::from_secs(20))
        .unwrap();
    assert!(body.contains("darker, like a cellar"));
    s.rest(3);
    assert_eq!(s.ui.ask.wish, "", "the field is free for the next wish");
    assert!(s.has("Cancel"));
    assert_eq!(playing(&mut s), first, "nothing changes while waiting");
    // Whoever types goes on typing. Escape gives the keyboard back to the studio.
    s.key(Modifiers::NONE, Key::Escape);
    s.key(Modifiers::NONE, Key::Space);
    assert_eq!(s.state(), TransportState::Playing);
    s.key(Modifiers::NONE, Key::Space);

    let ideas = vec![sound("Low Lamp", 0.1), sound("Wet Brick", 0.9)];
    service.answer.send(ideas).unwrap();
    until(&mut s, "the ideas", |s| s.has("Wet Brick"));
    assert_eq!(playing(&mut s), "Low Lamp", "the first one plays at once");
    s.tap(Role::RadioButton, "Wet Brick");
    assert_eq!(playing(&mut s), "Wet Brick");
    s.tap(Role::Button, "Keep Wet Brick in My sounds");
    let mine = s.studio().view().my_sounds.clone();
    assert_eq!((mine.len(), mine[0].name.as_str()), (1, "Wet Brick"));
    assert!(s.has("Wet Brick is in My sounds"));
    s.tap(Role::Button, &format!("Back to {first}"));
    assert_eq!(playing(&mut s), first);

    s.tap(Role::Button, "Play a phrase with Low Lamp");
    assert_eq!(
        playing(&mut s),
        "Low Lamp",
        "hearing it puts it on the track"
    );
    assert!(s.studio().demo_is_playing());
    s.tap(Role::Button, "Stop the phrase");
    assert!(!s.studio().demo_is_playing());
    reach(&mut s, "Start over");
    assert!(!s.has("Wet Brick") && s.has("Bring it back"));
    assert_eq!(playing(&mut s), "Low Lamp", "sounds stay as they are");
}

#[test]
fn a_song_that_is_not_in_the_list_gives_its_name_to_what_is_kept() {
    let (mut s, service) = stage("song");
    s.ui.state.ask = None;
    let about = crate::ui::SongWish {
        wish: "The sound of Low Tide by The Lamps".into(),
        name: "Low Tide".into(),
    };
    crate::ui::keys::ask_for(s.studio.as_mut().unwrap(), &mut s.ui.state, about);
    s.rest(3);
    assert_eq!(s.ui.ask.wish, "The sound of Low Tide by The Lamps");
    s.key(Modifiers::NONE, Key::Enter);
    let body = service
        .wishes
        .recv_timeout(Duration::from_secs(20))
        .unwrap();
    assert!(body.contains("Low Tide by The Lamps"));
    let ideas = vec![sound("Wet Brick", 0.1), sound("Slow Foam", 0.9)];
    service.answer.send(ideas).unwrap();
    until(&mut s, "the ideas", |s| s.has("Slow Foam"));
    s.tap(Role::Button, "Keep Wet Brick in My sounds");
    assert_eq!(playing(&mut s), "Low Tide");
    assert!(s.has("Low Tide is in My sounds"), "{:?}", s.controls);
    // Two sounds cannot have one name.
    s.tap(Role::Button, "Keep Slow Foam in My sounds");
    let mine = s.studio().view().my_sounds.clone();
    let names: Vec<&str> = mine.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names[0], "Low Tide");
    assert!(
        names[1].starts_with("Low Tide ") && names.len() == 2,
        "{names:?}"
    );

    // The next wish is about something else.
    reach(&mut s, "Start over");
    reach(&mut s, "Darker");
    service.answer.send(vec![sound("Coal", 0.0)]).unwrap();
    until(&mut s, "the idea", |s| s.has("Coal"));
    s.tap(Role::Button, "Keep Coal in My sounds");
    assert_eq!(playing(&mut s), "Coal");
}

#[test]
fn words_for_a_song_wait_until_somebody_can_answer() {
    let mut s = Stage::new("ask-song-first");
    let about = crate::ui::SongWish {
        wish: "The sound of Low Tide".into(),
        name: "Low Tide".into(),
    };
    crate::ui::keys::ask_for(s.studio.as_mut().unwrap(), &mut s.ui.state, about);
    s.rest(3);
    assert_eq!(s.ui.state.ask, Some(AskPage::Services));
    assert_eq!(s.ui.ask.wish, "The sound of Low Tide");
}

#[test]
fn a_wish_without_a_track_is_not_lost() {
    let (mut s, _service) = stage("no-track");
    let template = Template::Empty;
    s.studio().dispatch(Action::NewProject { template });
    s.key(Modifiers::NONE, Key::S);
    type_in(&mut s, "darker");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.ui.ask.wish, "darker");
    assert!(!s.has("Cancel"));
}

#[test]
fn a_resting_panel_does_not_repaint() {
    let (mut s, _service) = stage("resting");
    s.rest(200);
    s.time += 60.0;
    let mut wait = Duration::ZERO;
    for _ in 0..5 {
        s.time += 1.0;
        let input = RawInput {
            time: Some(s.time),
            screen_rect: Some(Rect::from_min_size(Default::default(), s.screen)),
            ..RawInput::default()
        };
        let (ctx, ui) = (s.ctx.clone(), &mut s.ui);
        let studio = s.studio.as_mut().unwrap();
        let mut output = ctx.run_ui(input, |root| ui.show(root, studio));
        output.textures_delta.clear();
        wait = output
            .viewport_output
            .values()
            .next()
            .unwrap()
            .repaint_delay;
    }
    assert!(wait > Duration::from_millis(900), "{wait:?}");
}

#[test]
fn closing_the_panel_or_cancelling_stops_the_wish() {
    let (mut s, service) = stage("cancel");
    let first = playing(&mut s);
    s.tap(Role::Button, "Darker");
    service
        .wishes
        .recv_timeout(Duration::from_secs(20))
        .unwrap();
    assert!(s.has("Cancel"));
    s.tap(Role::Button, "Cancel");
    assert!(!s.has("Cancel"));
    let _ = service.answer.send(vec![sound("Too Late", 0.1)]);
    thread::sleep(Duration::from_millis(100));
    s.rest(5);
    assert_eq!(playing(&mut s), first);

    s.tap(Role::Button, "More space");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(
        s.ui.state.ask,
        Some(AskPage::Roadie),
        "Escape leaves Sound design"
    );
    let waiting = matches!(
        s.studio().ai().state(),
        crate::studio::ai::Designing::Thinking { .. }
    );
    assert!(!waiting, "and nobody waits any more");
}

#[test]
fn keys_open_the_panel_and_the_tuner_but_not_while_typing() {
    let mut s = Stage::new("ask-keys");
    s.key(Modifiers::NONE, Key::Num3);
    s.key(Modifiers::NONE, Key::S);
    assert_eq!(s.ui.state.view, View::Mix);
    assert_eq!(s.ui.state.ask, Some(AskPage::Roadie));
    s.tap(Role::Button, "Sound design");
    assert_eq!(s.ui.state.ask, Some(AskPage::Services));
    assert!(s.has("Google Gemini"));
    s.key(Modifiers::NONE, Key::T);
    assert!(s.studio().tuner_is_open());
    assert!(s.has("Google Gemini"), "the panel stays beside the tuner");
    s.key(Modifiers::NONE, Key::Escape);
    assert!(!s.studio().tuner_is_open());
    assert!(s.has("Google Gemini"), "and the panel is still there");
    s.tap(Role::Button, "Tuner");
    assert!(s.studio().tuner_is_open());
    s.tap(Role::RadioButton, "Mix");
    assert!(!s.studio().tuner_is_open(), "a view puts the tuner away");
    assert_eq!(s.ui.state.view, View::Mix);

    let (mut s, _service) = stage("typing-keys");
    s.key(Modifiers::NONE, Key::S);
    for key in [Key::T, Key::S, Key::R, Key::Num2] {
        s.key(Modifiers::NONE, key);
    }
    assert!(!s.studio().tuner_is_open());
    assert_eq!(s.ui.state.view, View::Play);
    assert_eq!(s.state(), TransportState::Stopped);
}

#[test]
fn looking_at_another_service_keeps_the_one_that_works() {
    let (mut s, _service) = stage("look");
    let provider = |s: &mut Stage| s.studio().ai_service().provider;
    s.tap(Role::Button, "Your own service answers. Change that");
    s.tap(Role::Button, "Back");
    s.tap(Role::Button, "OpenAI");
    assert_eq!(provider(&mut s), Provider::OpenAi);
    assert!(s.has("Create a key at OpenAI"));
    // Escape goes back page by page.
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, Some(AskPage::Services));
    assert_eq!(provider(&mut s), Provider::Custom, "it was only looked at");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, Some(AskPage::Ask));
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, Some(AskPage::Roadie));
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.ask, None);
}

#[test]
fn a_key_goes_to_windows_and_leaves_no_trace() {
    // An address of our own, so that the test after saving goes nowhere else.
    let (mut s, _service) = stage("key");
    s.ui.state.show_ask(AskPage::Service);
    s.rest(3);
    desk::put("two words");
    s.tap(Role::Button, "Paste");
    assert!(!s.studio().ai_has_key(Provider::Custom));
    assert!(s.ui.ask.forms_say("does not look like a key"));
    desk::put("  not-a-real-key \n");
    s.tap(Role::Button, "Paste");
    assert!(s.studio().ai_has_key(Provider::Custom));
    assert!(s.has("Forget"), "it says so");
    assert!(!s.ui.ask.holds_a_key());
    assert!(
        TextEdit::load_state(&s.ctx, field_id("key")).is_none_or(|state| !format!(
            "{:?}",
            state.undoer()
        )
        .contains("not-a-real")),
        "not even for undo"
    );
    until(&mut s, "the test", |s| {
        matches!(
            s.studio().ai().test(),
            crate::studio::ai::Lookup::Done(_) | crate::studio::ai::Lookup::Failed(_)
        )
    });

    // Typed instead of pasted, then left half way.
    s.tap(Role::Button, "Change");
    type_in(&mut s, "half-typed");
    assert!(s.ui.ask.holds_a_key());
    s.key(Modifiers::NONE, Key::Num2);
    s.key(Modifiers::NONE, Key::Escape);
    s.key(Modifiers::NONE, Key::Num2);
    s.rest(2);
    assert!(!s.ui.ask.holds_a_key(), "leaving the page wipes it");
    s.studio().ai_forget_key(Provider::Custom);
}

/// Restore the saved count before drawing so a tap on the old default still changes it.
#[test]
fn the_service_page_reads_and_remembers_the_number_of_sounds() {
    // Give the service page room to show the choices below the key and model.
    let (mut s, service) = stage("sound-count");
    s.screen = vec2(1536.0, 1200.0);
    s.studio().set_ai_ideas(1);
    s.ui.state.show_ask(AskPage::Service);
    s.rest(3);
    s.tap(Role::RadioButton, "Three");
    assert_eq!(s.studio().ai_ideas(), 3);
    s.tap(Role::RadioButton, "Two");
    assert_eq!(s.studio().ai_ideas(), 2);

    // Check the outgoing wish as well as the choice shown in settings.
    s.tap(Role::Button, "Sound design");
    s.tap(Role::Button, "Darker");
    let body = service
        .wishes
        .recv_timeout(Duration::from_secs(20))
        .unwrap();
    assert!(body.contains("Sounds to return: 2"));
}

#[test]
fn a_local_service_gets_its_first_model_by_itself() {
    let (mut s, _service) = stage("model");
    s.studio().ai_set_model("");
    s.ui.state.show_ask(AskPage::Service);
    s.rest(3);
    s.tap(Role::Button, "Test");
    until(&mut s, "a model", |s| {
        !s.studio().ai_service().model.is_empty()
    });
    assert_eq!(s.studio().ai_service().model, "small-one");
    s.tap(Role::Button, "Choose a model");
    until(&mut s, "the models", |s| s.has("large-one"));
    s.tap(Role::RadioButton, "large-one");
    assert_eq!(s.studio().ai_service().model, "large-one");
    assert_eq!(s.ui.state.ask, Some(AskPage::Service));
}

#[test]
fn pasting_and_input_methods_reach_the_field() {
    let (mut s, _service) = stage("paste");
    s.key(Modifiers::NONE, Key::S);
    desk::put("like rain");
    // Windows' Ctrl+V: without a clipboard of its own, egui only hears the key come up.
    s.frame(vec![Event::Key {
        key: Key::V,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    s.rest(1);
    assert_eq!(s.ui.ask.wish, "like rain");
    // A V that was simply typed is no paste.
    s.key(Modifiers::NONE, Key::V);
    assert_eq!(s.ui.ask.wish, "like rain");
    let compose = |text: &str| {
        Event::Ime(ImeEvent::Preedit {
            text: text.into(),
            active_range_chars: None,
        })
    };
    s.frame(vec![compose("yo")]);
    s.frame(vec![compose("")]);
    s.frame(vec![Event::Ime(ImeEvent::Commit("夜".into()))]);
    s.rest(2);
    assert_eq!(s.ui.ask.wish, "like rain夜");
    // Copying from the field reaches Windows as well.
    s.key(Modifiers::COMMAND, Key::A);
    s.frame(vec![Event::Copy]);
    assert_eq!(desk::copied(), "like rain夜");
}

#[test]
fn an_ai_app_is_let_in_with_a_switch_and_set_up_with_copy() {
    let mut s = Stage::new("ask-apps");
    s.ui.pretend.knock = true;
    s.rest(2);
    s.tap(Role::Button, "Look");
    s.ui.pretend.knock = false;
    s.rest(3);
    assert_eq!(s.ui.state.ask, Some(AskPage::Apps));
    assert!(!s.studio().agents_allowed(), "looking allows nothing");
    let set_ups = s.studio().agent_set_ups();
    tap(&mut s, "Copy");
    assert_eq!(desk::copied(), set_ups[0].copy);
    assert!(s.has("Copied"));
    tap(&mut s, "Claude Code");
    tap(&mut s, "Copy");
    let claude = set_ups.iter().find(|s| s.app == "Claude Code").unwrap();
    assert_eq!(desk::copied(), claude.copy);
    let over = vec2(s.screen.x - 100.0, 400.0);
    turn(&mut s, over, 2000.0);
    s.tap(Role::Switch, crate::host::agent::SWITCH);
    assert!(s.studio().agents_allowed());
    s.tap(Role::Switch, crate::host::agent::SWITCH);
    assert!(!s.studio().agents_allowed());
}

#[test]
fn the_page_about_the_sounds_leads_back_to_the_songs() {
    let mut s = Stage::new("ask-credits");
    s.ui.state.sheet = Some(OpenSheet::Credits);
    s.rest(3);
    s.tap(Role::Button, "Back to your songs");
    assert_eq!(s.ui.state.sheet, Some(OpenSheet::Songs));
}

#[test]
fn links_open_the_page_of_the_service() {
    let mut s = Stage::new("ask-links");
    s.studio().ai_choose(Provider::Gemini);
    s.ui.state.show_ask(AskPage::Service);
    s.rest(3);
    s.tap(Role::Link, "Create a key at Google Gemini");
    assert_eq!(desk::pages(), ["https://aistudio.google.com/apikey"]);
}

/// Every state on every screen: large enough for a finger, and nothing sticks out of the panel.
#[test]
fn every_state_fits_its_panel_and_the_finger() {
    for screen in [
        vec2(1536.0, 864.0),
        vec2(1180.0, 720.0),
        vec2(1140.0, 660.0),
    ] {
        let mut s = Stage::new(&format!("ask-fits-{}", screen.x));
        s.screen = screen;
        for (name, page) in STATES {
            s.ui.pretend.ai = Some(Box::new(Staged::named(name).unwrap().0));
            s.ui.state.ask = None;
            s.rest(2);
            s.ui.state.show_ask(page);
            s.rest(4);
            check(&s, screen, name);
        }
    }
}

#[track_caller]
fn check(s: &Stage, screen: Vec2, state: &str) {
    let left = screen.x - super::width(screen.x);
    let panel = Rect::from_min_max(pos2(left, 140.0), screen.to_pos2());
    let mut found = 0;
    for (role, name, rect) in &s.controls {
        let touchable = matches!(
            role,
            Role::Button | Role::RadioButton | Role::Switch | Role::Link
        );
        if !touchable || rect.center().x < left {
            continue;
        }
        found += 1;
        let (w, h) = (rect.width(), rect.height());
        assert!(w >= 47.9 && h >= 47.9, "{state}: {name} is {w} x {h}");
        if rect.top() > 140.0 {
            assert!(
                rect.left() >= panel.left() - 0.5 && rect.right() <= panel.right() + 0.5,
                "{state}: {name} sticks out, {rect:?}"
            );
        }
    }
    assert!(found > 1, "{state}: nothing to touch");
}

#[test]
fn roadie_operates_the_studio_without_a_service_and_stays_beside_the_view() {
    let mut s = Stage::new("local-roadie");
    s.screen = vec2(1180.0, 720.0);
    s.rest(3);
    s.tap(Role::RadioButton, "Mix");
    s.tap(Role::Button, "Roadie");
    assert_eq!(
        (s.ui.state.view, s.ui.state.ask),
        (View::Mix, Some(AskPage::Roadie))
    );
    assert!(!s.has("Google Gemini"));
    type_in(&mut s, "Play blues backing at 96 bpm");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.studio().view().project.tempo, 96.0);
    assert_eq!(s.studio().view().project.tracks.len(), 2);
    assert_eq!(s.state(), TransportState::Playing);
    s.tap(Role::Button, "Roadie");
    assert!(s.ui.state.ask.is_none());
    s.tap(Role::RadioButton, "Arrange");
    s.key(Modifiers::NONE, Key::S);
    assert_eq!(s.ui.state.view, View::Arrange);
    type_in(&mut s, "Stop");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.state(), TransportState::Stopped);
    s.key(Modifiers::NONE, Key::S);
    type_in(&mut s, "volume 64");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.studio().view().project.tracks[0].mix.volume, 0.64);
    assert!(s.studio().ai().turns().is_empty());
}

#[test]
fn floating_agent_placement_clamps_snaps_and_skips_default_json() {
    use crate::files::{AgentMode, AgentPlacement, Workspace};
    let ws = Workspace::default();
    let json = serde_json::to_value(ws).unwrap();
    assert!(
        json.get("agent").is_none(),
        "default agent placement stays omitted"
    );

    let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
    let clamped = super::clamp_agent_rect(
        Rect::from_min_size(pos2(-120.0, 900.0), vec2(900.0, 1200.0)),
        window,
    );
    assert_eq!(clamped.width(), 640.0);
    assert_eq!(clamped.height(), 784.0);
    assert_eq!(clamped.left(), 8.0);
    assert_eq!(clamped.top(), 8.0);

    assert_eq!(
        super::detect_dock_snap(
            Rect::from_min_size(pos2(10.0, 80.0), vec2(400.0, 500.0)),
            window
        ),
        Some(true)
    );
    assert_eq!(
        super::detect_dock_snap(
            Rect::from_min_size(pos2(870.0, 80.0), vec2(400.0, 500.0)),
            window
        ),
        Some(false)
    );
    assert_eq!(
        super::detect_dock_snap(
            Rect::from_min_size(pos2(300.0, 80.0), vec2(400.0, 500.0)),
            window
        ),
        None
    );

    let moved = Workspace {
        agent: AgentPlacement {
            mode: AgentMode::Window,
            pos: Some([120, 90]),
            size: Some([440, 660]),
        },
        ..Workspace::default()
    };
    let round_trip: Workspace =
        serde_json::from_str(&serde_json::to_string(&moved).unwrap()).unwrap();
    assert_eq!(round_trip.agent, moved.agent);
}
