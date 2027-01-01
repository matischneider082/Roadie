//! The two lines at the top in every window they have to fit into, read with the eyes of a player.

use super::{
    by_eye::{inside, Text},
    Popup,
};
use crate::{
    files::Workspace,
    host::{
        instruments::{self, InstrumentState},
        system::SOUND_SETTINGS,
    },
    theme,
    ui::{
        guitar, jam::pretend_knock, layout, songs, state::AskPage, tests::Stage,
        widgets::by_keyboard::walk, OpenSheet, View,
    },
};
use eframe::egui::{
    accesskit::{Live, Role, Toggled},
    vec2, Event, FullOutput, Key, Modifiers, Pos2, Rangef, Rect, Shape, Vec2,
};
use rh_dsp::samples::needed_by;
use rh_model::{Action, Patch, RegionId, Template, TimeSig, TransportState};
use std::time::{Duration, Instant};

const SMALLEST: Vec2 = vec2(1140.0, 660.0);
/// From the smallest window to the one of the design.
const SCREENS: [Vec2; 5] = [
    SMALLEST,
    vec2(1180.0, 720.0),
    vec2(1280.0, 720.0),
    vec2(1399.0, 800.0),
    vec2(1536.0, 864.0),
];

/// Where it says who is at the door, with the answers.
#[track_caller]
fn door(s: &Stage, name: &str) -> Rect {
    let mut said = s.controls.iter().filter(|c| c.0 == Role::Status);
    let door = said.find(|c| c.1.starts_with(name));
    door.unwrap_or_else(|| panic!("nobody called {name}")).2
}

/// Whoever says yes has to know to whom, and to what.
#[test]
fn a_name_can_be_read_before_somebody_is_let_in() {
    for screen in SCREENS {
        for (who, name, wish) in [
            ("one", "Ana", "wants to join"),
            ("long", "Maximiliana from upstairs", "wants to join"),
            ("controller", "Stage iPad", "wants to"),
            ("several", "Ana", "wants to join"),
            ("full", "Somebody else", "No place left"),
        ] {
            let mut s = Stage::new(&format!("door-{who}-{}", screen.x));
            s.screen = screen;
            pretend_knock(s.studio.as_mut().unwrap(), who);
            for view in [View::Play, View::Arrange, View::Mix] {
                s.ui.state.view = view;
                s.rest(3);
                let all = s.read();
                let place = door(&s, name);
                let words = inside(&all, place);
                let told = format!("{screen:?}, {who}, {view:?}: {words}");
                let reason = who == "full" && words.contains("All places are taken");
                assert!(words.contains(name), "{told}");
                assert!(words.contains(wish) || reason, "{told}");
                let here = |t: &&Text| place.contains(t.place.center());
                let whole = all.iter().filter(here).all(|t| !t.cut && t.size >= 15.0);
                assert!(whole, "{told}");
                for name in ["Layout", "Sounds", "Pedalboard", PLACE, "Tuner"] {
                    let mut others = s.controls.iter().filter(|c| c.1.starts_with(name));
                    assert!(others.all(|c| !c.2.intersects(place)), "{told}, on {name}");
                }
            }
        }
    }
}

/// Beside a sheet there is even less room, and a stranger is still not let in unseen.
#[test]
fn a_name_can_be_read_beside_a_sheet_as_well() {
    for screen in SCREENS {
        for sheet in [OpenSheet::Songs, OpenSheet::Guitar, OpenSheet::Credits] {
            for (who, name) in [
                ("long", "Maximiliana from upstairs"),
                ("controller", "Stage iPad"),
                ("full", "Somebody else"),
            ] {
                let mut s = Stage::new(&format!("door-sheet-{who}-{}", screen.x));
                s.screen = screen;
                pretend_knock(s.studio.as_mut().unwrap(), who);
                s.ui.state.sheet = Some(sheet);
                s.rest(3);
                let all = s.read();
                let place = door(&s, name);
                let words = inside(&all, place);
                let told = format!("{screen:?}, {sheet:?}: {words}");
                assert!(words.contains(name), "{told}");
                let here = |t: &&Text| place.contains(t.place.center());
                assert!(all.iter().filter(here).all(|t| !t.cut), "{told}");
                let window = Rect::from_min_size(Pos2::ZERO, screen);
                assert!(window.contains_rect(place), "{told}");
            }
        }
    }
}

/// While somebody waits, Sounds and Pedalboard may be away. A finger that taps "Let in" twice does not press them.
#[test]
fn the_two_words_come_back_when_the_door_is_answered() {
    let mut s = Stage::new("door-answered");
    s.screen = SMALLEST;
    pretend_knock(s.studio.as_mut().unwrap(), "long");
    s.rest(3);
    assert!(!s.has("Pedalboard"));
    s.wait(1.0);
    let yes = s.find(Role::Button, "Let Maximiliana from upstairs in");
    let place = yes.center();
    s.press(1, place);
    s.lift(1, place);
    s.rest(1);
    let word = s.find(Role::RadioButton, "Pedalboard");
    assert!(word.contains(place), "or this test proves nothing");
    s.press(1, place);
    s.lift(1, place);
    s.rest(2);
    assert!(!s.ui.state.board, "the second tap was for the door");
    s.wait(1.0);
    s.tap_at(place);
    assert!(s.ui.state.board);
}

#[test]
fn an_ai_app_says_who_it_is_in_every_window() {
    for screen in SCREENS {
        let mut s = Stage::new(&format!("app-{}", screen.x));
        s.screen = screen;
        s.ui.pretend.knock = true;
        for view in [View::Play, View::Arrange, View::Mix] {
            s.ui.state.view = view;
            s.rest(3);
            let all = s.read();
            let mut said = all.iter().filter(|t| t.words.starts_with("Claude wants"));
            let whole = said.next().is_some_and(|t| !t.cut);
            assert!(whole, "{screen:?}, {view:?}");
        }
    }
}

/// The most important thing this app can say.
#[test]
fn no_sound_is_said_whole_or_leads_to_the_rest() {
    for screen in SCREENS {
        for people in [false, true] {
            let mut s = Stage::new(&format!("no-sound-{}", screen.x));
            s.screen = screen;
            if people {
                pretend_knock(s.studio.as_mut().unwrap(), "nobody");
            }
            s.ui.pretend.no_sound = true;
            for view in [View::Play, View::Arrange, View::Mix] {
                s.ui.state.view = view;
                s.rest(3);
                let all = s.read();
                let look = theme::measures_at(screen.x);
                let text = all.iter().find(|t| t.words.starts_with("No sound"));
                let text = text.unwrap();
                let told = format!("{screen:?}, {view:?}: {text:?}");
                // Below the buttons of the first line and above the view.
                assert!(text.place.top() > look.first_line + 32.0, "{told}");
                assert!(text.place.bottom() < look.content, "{told}");
                assert!(text.size >= 15.0 && !text.covered, "{told}");
                assert!(text.lines <= 2, "{told}");
                let near = |c: &&(Role, String, Rect)| {
                    let line = c.2.center().y - look.second_line;
                    line.abs() < 1.0 && c.0 == Role::Button
                };
                let mut buttons = s.controls.iter().filter(near);
                let leads = buttons.find(|c| c.1.starts_with("No sound")).cloned();
                let Some((_, _, place)) = leads else {
                    let again = s.find(Role::Button, "Try again");
                    assert!(again.width() >= 47.9 && again.height() >= 47.9);
                    assert!(!again.intersects(text.place) && !text.cut, "{told}");
                    continue;
                };
                assert!(place.width() >= 47.9 && place.height() >= 47.9);
                s.tap_at(place.center());
                assert_eq!(s.ui.state.sheet, Some(OpenSheet::Guitar), "{told}");
                s.wait(1.0);
                let all = s.read();
                // Its last words are where this system keeps the setting.
                let end = format!("{SOUND_SETTINGS}.");
                let whole = all.iter().any(|t| {
                    t.words.starts_with("No sound. No speakers") && t.words.ends_with(&end)
                });
                assert!(whole && s.has("Try again"), "{told}");
                s.key(Modifiers::NONE, Key::Escape);
            }
        }
    }
}

// ---------------------------------------------------------------- guitar and sound

/// What the way to its sheet is called.
const PLACE: &str = "Guitar and sound";
const VIEWS: [View; 3] = [View::Play, View::Arrange, View::Mix];

/// The one way to the sheet, and what can be read on it.
#[track_caller]
fn way_to_the_guitar(s: &mut Stage, told: &str) -> (Rect, Vec<Text>) {
    let all = s.read();
    let named = |c: &&(Role, String, Rect)| c.0 == Role::Button && c.1.starts_with(PLACE);
    let found: Vec<_> = s.controls.iter().filter(named).collect();
    assert_eq!(found.len(), 1, "{told}: {found:?}");
    let place = found[0].2;
    let here = |t: &Text| place.intersect(t.seen).is_positive() && !t.covered;
    (place, all.into_iter().filter(here).collect())
}

/// Whoever hears nothing, wants to teach a pedal or owns another guitar looks for a word, not for a sentence about MIDI.
#[test]
fn guitar_and_sound_can_be_found_by_its_name_in_every_view() {
    for screen in SCREENS {
        for people in [false, true] {
            let mut s = Stage::new(&format!("way-{}-{people}", screen.x));
            s.screen = screen;
            if people {
                pretend_knock(s.studio.as_mut().unwrap(), "nobody");
            }
            for view in VIEWS {
                s.ui.state.view = view;
                s.rest(3);
                let told = format!("{screen:?}, {view:?}, {people}");
                let (place, words) = way_to_the_guitar(&mut s, &told);
                let name = words.iter().find(|t| t.words == PLACE);
                let name = name.unwrap_or_else(|| panic!("{told}: {words:?}"));
                assert!(!name.cut && name.size >= 18.0, "{told}: {name:?}");
                assert_eq!(name.ink, theme::IVORY, "{told}");
                assert!(words.iter().all(|t| !t.cut), "{told}: {words:?}");
                assert!(place.width() >= 47.9 && place.height() >= 47.9, "{told}");
                s.tap_at(name.place.center());
                assert_eq!(s.ui.state.sheet, Some(OpenSheet::Guitar), "{told}");
                s.key(Modifiers::NONE, Key::Escape);
            }
        }
    }
}

/// A tuner that does not move is where somebody notices that nothing arrives.
#[test]
fn guitar_and_sound_can_be_found_beside_the_tuner() {
    for screen in SCREENS {
        for view in VIEWS {
            let mut s = Stage::new(&format!("way-tuner-{}-{view:?}", screen.x));
            s.screen = screen;
            s.ui.state.view = view;
            s.studio.as_mut().unwrap().open_tuner();
            s.rest(3);
            let (place, words) = way_to_the_guitar(&mut s, "tuner");
            assert!(words.iter().any(|t| t.words == PLACE && !t.cut));
            s.tap_at(place.center());
            assert_eq!(s.ui.state.sheet, Some(OpenSheet::Guitar), "{screen:?}");
        }
    }
}

/// Once something is connected, that stands there instead, with the lamp; the way is still called the same.
#[test]
fn what_is_connected_stands_where_the_way_to_it_is() {
    for screen in SCREENS {
        let mut s = Stage::new(&format!("way-connected-{}", screen.x));
        s.screen = screen;
        for (plugged, shown) in [
            (None, "Jamstik"),
            (Some("Stage keyboard 61"), "Stage keyboard 61"),
        ] {
            s.ui.pretend.guitar = plugged.is_none();
            s.ui.pretend.plugged = plugged;
            for view in VIEWS {
                s.ui.state.view = view;
                s.rest(3);
                let told = format!("{screen:?}, {view:?}");
                let (place, words) = way_to_the_guitar(&mut s, &told);
                assert_eq!(words.len(), 1, "{told}: {words:?}");
                assert_eq!((&*words[0].words, words[0].cut), (shown, false), "{told}");
                s.tap_at(place.center());
                assert_eq!(s.ui.state.sheet, Some(OpenSheet::Guitar), "{told}");
                s.key(Modifiers::NONE, Key::Escape);
            }
        }
    }
}

/// It says what is missing and what to do, as long as nothing plays.
#[test]
fn whoever_has_nothing_connected_reads_what_to_do() {
    for screen in SCREENS {
        let mut s = Stage::new(&format!("way-help-{}", screen.x));
        s.screen = screen;
        s.rest(3);
        let (_, words) = way_to_the_guitar(&mut s, "play");
        let help = "No guitar or keyboard yet. Connect one, or tap the neck to play.";
        let said = words.iter().find(|t| t.words == help);
        let said = said.unwrap_or_else(|| panic!("{screen:?}: {words:?}"));
        assert!(said.size >= 15.0 && said.lines == 1, "{said:?}");
        let told = format!("{PLACE}: {help}");
        assert!(s.has(&told), "{screen:?}");
    }
}

// ---------------------------------------------------------------- the second line

/// The keys go through a line as the eye reads it.
#[test]
fn the_second_line_is_walked_from_left_to_right() {
    for screen in [SMALLEST, vec2(1536.0, 864.0)] {
        for people in [false, true] {
            for view in VIEWS {
                let mut s = Stage::new(&format!("walk-{}-{people}-{view:?}", screen.x));
                s.screen = screen;
                if people {
                    pretend_knock(s.studio.as_mut().unwrap(), "one");
                }
                s.ui.state.view = view;
                s.rest(3);
                let y = theme::measures_at(screen.x).second_line;
                let mut stops = walk(&mut s);
                stops.retain(|stop| (stop.rect.center().y - y).abs() < 1.0);
                let names: Vec<_> = stops.iter().map(|stop| stop.name.as_str()).collect();
                assert!(names.contains(&"Roadie") && names.contains(&"Layout"));
                // The tabs are one stop, and may be reached at any of them.
                let left = stops.windows(2).filter(|two| {
                    let (a, b) = (two[0].rect, two[1].rect);
                    b.center().x < a.center().x
                });
                assert_eq!(left.count(), 0, "{screen:?}, {view:?}: {names:?}");
            }
        }
    }
}

/// Somebody has asked Roadie for a sound and wants to see its pedalboard.
#[test]
fn the_pedalboard_is_a_tap_away_from_an_open_panel() {
    for (panel, screen) in [
        ("session", SMALLEST),
        ("roadie", SMALLEST),
        ("roadie", vec2(1399.0, 800.0)),
    ] {
        let mut s = Stage::new(&format!("panel-{panel}-{}", screen.x));
        s.screen = screen;
        match panel {
            "session" => s.ui.state.session = true,
            _ => s.ui.state.ask = Some(AskPage::Roadie),
        }
        s.rest(3);
        // As long as the sounds are what is there, the line is under them.
        let update = s.drawn(true, vec![]).platform_output.accesskit_update;
        let on = |name: &str| {
            let mut nodes = update.as_ref().unwrap().nodes.iter();
            let node = nodes.find(|(_, node)| node.label() == Some(name));
            node.unwrap_or_else(|| panic!("no {name}")).1.toggled() == Some(Toggled::True)
        };
        assert!(on("Sounds") && !on("Pedalboard"));
        s.tap(Role::RadioButton, "Pedalboard");
        s.rest(2);
        assert!(s.ui.state.board_in_sight, "{panel}, {screen:?}");
        assert!(!s.ui.state.session && s.ui.state.ask.is_none());
    }
}

/// An outline is for an answer. Roadie is a word like the others, with its pick.
#[test]
fn only_an_answer_has_an_outline() {
    for bottom in [false, true] {
        let mut s = Stage::new(&format!("outline-{bottom}"));
        s.screen = SMALLEST;
        s.studio.as_mut().unwrap().place_workspace(Workspace {
            views_bottom: bottom,
            ..Workspace::default()
        });
        s.rest(3);
        let place = s.find(Role::Button, "Roadie");
        let output = s.drawn(true, vec![]);
        let mut outlined = output.shapes.iter().filter(|shape| match &shape.shape {
            Shape::Rect(it) => it.stroke.width > 0.0 && it.rect.intersects(place),
            _ => false,
        });
        assert!(outlined.next().is_none(), "at the foot: {bottom}");
        // Its pick stands before the word.
        let picks = output.shapes.iter().filter(|shape| match &shape.shape {
            Shape::Path(it) => {
                it.fill == theme::PICK && place.contains_rect(shape.shape.visual_bounding_rect())
            }
            _ => false,
        });
        assert_eq!(picks.count(), 1);
    }
}

/// Wherever the line has been moved to, it keeps the air of the first line between itself and the edge of the window.
#[test]
fn the_second_line_keeps_clear_of_the_edge() {
    for screen in SCREENS {
        let look = theme::measures_at(screen.x);
        let air = look.first_line - theme::size::TRANSPORT / 2.0;
        for (transport_bottom, views_bottom) in [(true, false), (false, true), (true, true)] {
            let mut s = Stage::new(&format!("edge-{transport_bottom}-{views_bottom}"));
            s.screen = screen;
            pretend_knock(s.studio.as_mut().unwrap(), "one");
            s.studio.as_mut().unwrap().place_workspace(Workspace {
                transport_bottom,
                views_bottom,
                ..Workspace::default()
            });
            s.rest(3);
            for name in ["Layout", "Let Ana in", "Tuner", "Roadie"] {
                let place = s.find(Role::Button, name);
                let below = screen.y - place.bottom();
                let told = format!("{screen:?}, {name}: {place:?}");
                assert!(place.top() >= air - 0.1 && below >= air - 0.1, "{told}");
            }
        }
    }
}

// ---------------------------------------------------------------- the first line

const FIRST_SAVED: [&str; 3] = ["Not saved yet", "Unsaved changes", "Saved"];

/// Small arrows that point down, as after everything that opens something.
fn arrows(output: &FullOutput, inside: Rect) -> Vec<Rect> {
    let mut found = vec![];
    for shape in &output.shapes {
        let Shape::Path(it) = &shape.shape else {
            continue;
        };
        let [left, tip, right] = it.points[..] else {
            continue;
        };
        let down = tip.y > left.y && (left.y - right.y).abs() < 0.1 && left.x < right.x;
        if down && !it.closed && inside.contains(tip) {
            found.push(shape.shape.visual_bounding_rect());
        }
    }
    found
}

/// The place of a button of which only the beginning of the name is known.
#[track_caller]
fn begins(s: &Stage, role: Role, name: &str) -> Rect {
    let mut here = s.controls.iter().filter(|c| c.0 == role);
    let found = here.find(|c| c.1.starts_with(name));
    found.unwrap_or_else(|| panic!("no {role:?} {name}…")).2
}

/// Saving, exporting and opening stand behind the name of the song, and everything about the beat behind the tempo.
#[test]
fn what_opens_from_the_first_line_ends_with_an_arrow() {
    for screen in SCREENS {
        let mut s = Stage::new(&format!("arrows-{}", screen.x));
        s.screen = screen;
        s.studio().dispatch(Action::SetTempo { bpm: 128.5 });
        let sig = TimeSig { num: 12, den: 8 };
        s.studio().dispatch(Action::SetTimeSig { sig });
        for name in ["Untitled", "A song with a name that has no end at all"] {
            let name = name.to_string();
            s.studio().dispatch(Action::RenameProject { name });
            s.rest(3);
            let (all, output) = (s.read(), s.drawn(true, vec![]));
            for button in ["Song: ", "Tempo "] {
                let place = begins(&s, Role::Button, button);
                let found = arrows(&output, place);
                assert_eq!(found.len(), 1, "{screen:?}, {button}");
                let here = |t: &&Text| place.contains(t.place.center());
                for text in all.iter().filter(here) {
                    let apart = !text.place.shrink(1.0).intersects(found[0]);
                    assert!(apart, "{screen:?}: {text:?} under {found:?}");
                }
            }
        }
    }
}

#[test]
fn the_name_of_the_song_is_whole_beside_its_arrow() {
    for screen in SCREENS {
        let mut s = Stage::new(&format!("names-{}", screen.x));
        s.screen = screen;
        for name in ["Untitled", "My song", "Late train", "First idea"] {
            let name = name.to_string();
            let action = Action::RenameProject { name: name.clone() };
            s.studio().dispatch(action);
            s.rest(3);
            let place = begins(&s, Role::Button, "Song: ");
            let all = s.read();
            let mut here = all.iter().filter(|t| place.contains(t.place.center()));
            let whole = |t: &&Text| !t.cut && t.words == name && t.size >= 16.0;
            assert!(
                here.clone().any(|t| whole(&t)),
                "{screen:?}, {name}: {here:?}"
            );
            let state = here.find(|t| FIRST_SAVED.contains(&t.words.as_str()));
            assert!(state.is_some_and(|t| !t.cut), "{screen:?}: {all:?}");
        }
    }
}

/// What stands above the line of the main volume.
fn at_the_volume(s: &mut Stage) -> Vec<Text> {
    let place = s.find(Role::Slider, "Main volume");
    let above = place.with_min_y(place.top() - 24.0);
    let mut all = s.read();
    all.retain(|t| above.contains(t.place.center()));
    all
}

/// "Turn up Main at the top right", says the guide.
#[test]
fn the_main_volume_says_its_name_and_while_it_moves_its_level() {
    for screen in SCREENS {
        let mut s = Stage::new(&format!("main-{}", screen.x));
        s.screen = screen;
        s.rest(3);
        let place = s.find(Role::Slider, "Main volume");
        let words = |s: &mut Stage| -> Vec<(String, bool)> {
            let all = at_the_volume(s);
            all.into_iter().map(|t| (t.words, t.cut)).collect()
        };
        assert_eq!(words(&mut s), [("Main".to_string(), false)], "{screen:?}");
        let from = place.center();
        s.press(1, from);
        for i in 1..=12 {
            s.drag(1, from + vec2(4.0 * i as f32, 0.0));
        }
        let held = words(&mut s);
        assert!(held.len() == 1 && held[0].0.starts_with('+'), "{held:?}");
        assert!(held[0].0.ends_with(" dB") && !held[0].1, "{held:?}");
        s.lift(1, from + vec2(48.0, 0.0));
        assert_eq!(words(&mut s), held, "to be read once the finger is away");
        s.wait(3.0);
        assert_eq!(words(&mut s), [("Main".to_string(), false)]);
        // Whatever moves it: a knob of the guitar, or the keys.
        s.studio().dispatch(Action::SetMaster { volume: 0.3 });
        s.rest(2);
        let quiet = words(&mut s);
        assert!(quiet.len() == 1 && quiet[0].0.starts_with('−'), "{quiet:?}");
        // The two thin lines that say how loud it is begin after the widest number.
        let text = at_the_volume(&mut s).remove(0).place;
        let output = s.drawn(true, vec![]);
        let under = output.shapes.iter().filter(|shape| match &shape.shape {
            Shape::Rect(it) => it.rect.height() < 4.0 && it.rect.intersects(text),
            Shape::Mesh(it) => {
                let place = it.calc_bounds();
                place.height() < 4.0 && place.intersects(text)
            }
            _ => false,
        });
        assert_eq!(under.count(), 0, "{screen:?}");
    }
}

/// Whoever listens to the screen can ask where the song stands.
#[test]
fn bar_and_beat_can_be_asked_for() {
    let mut s = Stage::new("bar and beat");
    let sig = s.studio().view().project.time_sig;
    let tick = 4 * sig.bar_ticks() + 2 * sig.beat_ticks();
    s.studio().dispatch(Action::Seek { tick });
    s.rest(6);
    let node = s.node("Bar and beat");
    assert_eq!(node.role(), Role::Timer);
    assert_eq!(node.value(), Some("Bar 5, beat 3"));
    assert_eq!(node.live(), None, "it would talk over the music");
}

// ---------------------------------------------------------------- what is about to happen

/// It is said when it comes: at once, or when the screen reader has finished.
#[test]
fn what_is_about_to_happen_is_said_aloud() {
    for view in VIEWS {
        let mut s = Stage::new(&format!("aloud-{view:?}"));
        s.ui.state.view = view;
        s.rest(3);
        s.studio().dispatch(Action::RecordOnFirstNote);
        s.rest(3);
        let node = s.said("Waiting for your first note");
        assert_eq!(node.role(), Role::Status, "{view:?}");
        assert_eq!(node.live(), Some(Live::Polite), "{view:?}");
        s.tap(Role::Button, "Stop");
        s.tap(Role::Button, "Record");
        assert_eq!(s.state(), TransportState::CountIn);
        let number = s.studio().status().count_in.max(1).to_string();
        let node = s.node(&number);
        assert_eq!(node.role(), Role::Timer);
        assert_eq!(node.live(), Some(Live::Assertive));
        assert!(s.has("Recording starts after the count"));
    }
}

#[test]
fn whoever_knocks_and_what_is_wrong_is_said_aloud() {
    let mut s = Stage::new("aloud-door");
    pretend_knock(s.studio(), "one");
    s.rest(3);
    assert_eq!(s.said("Ana").live(), Some(Live::Polite));
    let mut s = Stage::new("aloud-app");
    s.ui.pretend.knock = true;
    s.rest(3);
    assert_eq!(s.said("Claude wants").live(), Some(Live::Polite));
    for screen in [SMALLEST, vec2(1536.0, 864.0)] {
        let mut s = Stage::new(&format!("aloud-sound-{}", screen.x));
        s.screen = screen;
        s.ui.pretend.no_sound = true;
        s.rest(3);
        assert_eq!(s.said("No sound").live(), Some(Live::Assertive));
    }
}

/// Of some notes on the armed track.
fn a_region(s: &mut Stage) -> RegionId {
    s.studio().dispatch(Action::NewProject {
        template: Template::SlowSoul,
    });
    s.rest(2);
    let mut tracks = s.studio().view().project.tracks.iter();
    tracks.find_map(|t| t.regions.first()).unwrap().id
}

/// In every view it stands there how to get out of it.
#[test]
fn waiting_for_the_first_note_says_how_to_stop() {
    // With the notes of a region open, the way to the guitar stands in the free part of the line.
    let places = VIEWS.map(|view| (view, false));
    let places = places.into_iter().chain([(View::Arrange, true)]);
    for screen in SCREENS {
        for (view, open) in places.clone() {
            let mut s = Stage::new(&format!("waits-{}-{view:?}-{open}", screen.x));
            s.screen = screen;
            s.ui.state.view = view;
            if open {
                s.ui.state.open_region = Some(a_region(&mut s));
            }
            s.studio().dispatch(Action::RecordOnFirstNote);
            s.rest(3);
            assert_eq!(s.ui.state.open_region.is_some(), open);
            let all = s.read();
            let told = |t: &&Text| t.words.contains("Tap Stop to cancel.");
            let how = all.iter().find(told);
            let how = how.unwrap_or_else(|| panic!("{screen:?}, {view:?}"));
            assert!(!how.cut && !how.covered && how.size >= 15.0, "{how:?}");
            let what = all
                .iter()
                .find(|t| t.words == "Waiting for your first note");
            assert!(what.is_some_and(|t| !t.cut), "{screen:?}, {view:?}");
        }
    }
}

// ---------------------------------------------------------------- back and forth

/// The change may lie in another view or far down on a track.
#[test]
fn undo_and_redo_say_what_they_did() {
    let mut s = Stage::new("steps");
    s.studio().dispatch(Action::SetTempo { bpm: 100.0 });
    s.studio().dispatch(Action::EndGesture);
    s.studio().dispatch(Action::AddTrack {
        preset: "round-bass".into(),
    });
    s.rest(3);
    let last = s.studio().view().undo_label.clone();
    assert!(!last.is_empty() && last != "Change tempo");
    assert_eq!(s.described("Undo"), last);
    s.tap(Role::Button, "Undo");
    assert!(s.has(&format!("Undone: {last}")), "{:?}", s.controls);
    s.tap(Role::Button, "Undo");
    assert!(s.has("Undone: Change tempo"), "at once: {:?}", s.controls);
    assert!(!s.has(&format!("Undone: {last}")));
    s.tap(Role::Button, "Redo");
    assert!(s.has("Redone: Change tempo") && !s.has("Undone: Change tempo"));
    let all = Modifiers::COMMAND | Modifiers::SHIFT;
    s.key(all, Key::Z);
    assert!(s.has(&format!("Redone: {last}")), "{:?}", s.controls);
    s.key(Modifiers::COMMAND, Key::Z);
    assert!(s.has(&format!("Undone: {last}")), "{:?}", s.controls);
    s.key(Modifiers::COMMAND, Key::Y);
    assert!(s.has(&format!("Redone: {last}")), "{:?}", s.controls);
    // Nothing is left to bring back, so nothing is said.
    s.wait(20.0);
    s.key(Modifiers::COMMAND, Key::Y);
    let steps = |s: &Stage| s.controls.iter().any(|c| c.1.contains("done:"));
    assert!(!steps(&s), "{:?}", s.controls);
}

// ---------------------------------------------------------------- small panels

const POPUPS: [(Popup, &str); 3] = [
    (Popup::Tempo, "Tempo"),
    (Popup::Record, "Record"),
    (Popup::Click, "Click"),
];

/// The body of the small panel that is open.
#[track_caller]
fn body(output: &FullOutput) -> Rect {
    let mut bodies = output.shapes.iter().filter_map(|shape| match &shape.shape {
        Shape::Rect(it) if it.fill == theme::TOUCH && it.rect.height() > 100.0 => Some(it.rect),
        _ => None,
    });
    bodies.next_back().expect("no panel is open")
}

/// Nothing around a small panel is dimmed, so half a word beside it looks like a mistake.
#[test]
fn a_small_panel_covers_no_word_of_the_two_lines() {
    for screen in SCREENS {
        for (transport_bottom, views_bottom) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            for (popup, name) in POPUPS {
                let mut s = Stage::new(&format!("covers-{name}-{}", screen.x));
                s.screen = screen;
                let bars = Workspace {
                    transport_bottom,
                    views_bottom,
                    ..Workspace::default()
                };
                s.studio().place_workspace(bars);
                s.rest(3);
                s.ui.popup = Some(popup);
                s.rest(30);
                let (all, output) = (s.read(), s.drawn(true, vec![]));
                let told = format!("{screen:?}, {name}, {transport_bottom} {views_bottom}");
                let window = Rect::from_min_size(Pos2::ZERO, screen);
                let view = layout::content(window, theme::measures_at(screen.x), bars);
                let body = body(&output);
                assert!(view.contains_rect(body), "{told}: {body:?} in {view:?}");
                let own = all
                    .iter()
                    .filter(|t| !t.covered && body.contains(t.place.center()));
                let cut: Vec<_> = own.filter(|t| t.cut).collect();
                assert!(cut.is_empty(), "{told}: {cut:?}");
            }
        }
    }
}

/// The key everybody taps on.
#[test]
fn the_beat_can_be_tapped_on_the_keyboard() {
    let mut s = Stage::new("tap keys");
    s.tap(Role::Button, "Tempo 86, 4/4");
    for _ in 0..9 {
        if s.focused() == "Tap the beat" {
            break;
        }
        s.key(Modifiers::NONE, Key::Tab);
    }
    assert_eq!(s.focused(), "Tap the beat");
    let press = |s: &mut Stage, pressed: bool, repeat: bool| {
        s.frame(vec![Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed,
            repeat,
            modifiers: Modifiers::NONE,
        }]);
    };
    for _ in 0..5 {
        press(&mut s, true, false);
        // A key that is held down is one beat.
        press(&mut s, true, true);
        press(&mut s, false, false);
        s.rest(27); // 30 frames in all, half a second.
    }
    assert_eq!(s.studio().view().project.tempo, 120.0);
    assert_eq!(s.state(), TransportState::Stopped, "the pad has the key");
    assert_eq!(s.focused(), "Tap the beat");
}

#[test]
fn a_tempo_that_does_not_exist_is_not_changed_in_silence() {
    for screen in [SMALLEST, vec2(1536.0, 864.0)] {
        let mut s = Stage::new(&format!("typed-{}", screen.x));
        s.screen = screen;
        s.rest(3);
        s.tap(Role::Button, "Tempo 86, 4/4");
        s.wait(1.0);
        let written = |s: &mut Stage, words: &str| {
            let all = s.read();
            let text = all.iter().find(|t| t.words == words);
            let text = text.unwrap_or_else(|| panic!("no {words}: {all:?}"));
            assert!(!text.cut && !text.covered && text.size >= 15.0);
        };
        written(&mut s, "30 to 300");
        let field = s.find(Role::Button, "Faster").left_center() - vec2(150.0, 0.0);
        for (typed, tempo, told) in [
            (
                "9999",
                300.0,
                "9999 is too fast. The tempo goes from 30 to 300.",
            ),
            ("12", 30.0, "12 is too slow. The tempo goes from 30 to 300."),
            ("0", 30.0, "Type a number from 30 to 300."),
            ("92,5", 92.5, "30 to 300"),
        ] {
            s.tap_at(field);
            s.frame(vec![Event::Text(typed.into())]);
            s.key(Modifiers::NONE, Key::Enter);
            assert_eq!(s.studio().view().project.tempo, tempo, "{typed}");
            written(&mut s, told);
            let field = s.the_one(|node| node.role() == Role::TextInput).unwrap();
            assert_eq!(field.description(), Some(told), "beside the field");
        }
    }
}

/// How loud the click is, and whether it sounds while recording: found without holding a word down, and with the keys.
#[test]
fn the_click_can_be_set_where_the_tempo_is() {
    let mut s = Stage::new("click");
    s.screen = SMALLEST;
    s.rest(3);
    s.tap(Role::Button, "Tempo 86, 4/4");
    s.wait(1.0);
    let window = Rect::from_min_size(Pos2::ZERO, SMALLEST);
    for (role, name) in [
        (Role::Switch, "Click while recording"),
        (Role::Slider, "Click volume"),
    ] {
        let place = s.find(role, name);
        assert!(window.contains_rect(place), "{name}: {place:?}");
    }
    let recording = |s: &mut Stage| s.studio().view().project.metronome.on_while_recording;
    let before = recording(&mut s);
    s.tap(Role::Switch, "Click while recording");
    assert_eq!(recording(&mut s), !before);
    let names: Vec<_> = walk(&mut s).into_iter().map(|stop| stop.name).collect();
    assert!(names.contains(&"Click volume".into()), "{names:?}");
    let all = s.read();
    for words in ["Time signature", "Click volume"] {
        assert!(all.iter().any(|t| t.words == words && !t.cut), "{words}");
    }
}

/// Who picks "None" wants no count, and the name of the choice says so.
#[test]
fn the_ways_to_record_are_called_what_they_do() {
    let mut s = Stage::new("ways to record");
    s.screen = SMALLEST;
    s.rest(3);
    let bars = |s: &mut Stage| s.studio().view().project.metronome.count_in_bars;
    s.tap(Role::Button, "How recording starts");
    s.rest(30);
    assert!(bars(&mut s) > 0 && s.has("Count me in"));
    // One is chosen, and what marks it is the line that marks every choice. A lamp is for what is on.
    let output = s.drawn(true, vec![]);
    let panel = body(&output);
    let own = output.shapes.iter().map(|shape| &shape.shape);
    let own = own.skip_while(|shape| !matches!(shape, Shape::Rect(it) if it.rect == panel));
    let lamps = own.filter(|shape| matches!(shape, Shape::Circle(it) if panel.contains(it.center)));
    assert_eq!(lamps.count(), 0);
    s.tap(Role::RadioButton, "None");
    assert_eq!(bars(&mut s), 0);
    assert!(s.has("Start at once") && !s.has("Count me in"));
    s.tap(Role::RadioButton, "Start at once");
    assert!(!s.studio().record_on_first_note());
    s.tap(Role::Button, "How recording starts");
    s.tap(Role::RadioButton, "2 bars");
    assert!(s.has("Count me in") && !s.has("Start at once"));
}

// ---------------------------------------------------------------- messages

/// Something went wrong, or something was kept in a place that nobody would guess.
const TROUBLE: [&str; 12] = [
    "Could not save \"Late train\". The disk may be full.",
    "Could not prepare the recovery file for saving.",
    "The sound engine hit a problem and was restarted.",
    "Your settings could not be read, so changes to settings will not be saved during this session.",
    "The last song could not be brought back. What is left of it is here: C:\\Users\\Ana\\AppData\\Roadie\\damaged song.roadie.json",
    "The song is kept here: C:\\Users\\Ana\\AppData\\Roadie\\song left behind.roadie.json",
    "The file is here: C:\\Users\\Ana\\Music\\Roadie\\Late train.wav",
    "\"holiday pictures\" is not a Roadie song.",
    "This file could not be read as a Roadie song. Your current song is unchanged.",
    "This song was saved by a newer version of Roadie. Update the app to open it.",
    "There is no sound in this file that can be read. Nothing was added.",
    "Not everything came over from Rhoadie: Late train. It is still in the old place, and Roadie tries again next time.",
];
/// It is good to know, and to be forgotten.
const NEWS: [&str; 6] = [
    "Saved \"Late train\".",
    "Exported \"Late train\" to your Roadie folder.",
    "Captured 5 notes at bar 1.",
    "Finish recording before moving the playhead.",
    "The new notes replaced a muted region.",
    "This song is almost more than the computer can play: if the sound breaks up, switch off some pedals.",
];

/// Where this message can be read as a whole.
fn message(s: &mut Stage, text: &str) -> Option<Text> {
    let mut all = s.read();
    all.retain(|t| t.words == text && !t.cut && !t.covered);
    all.pop()
}

/// Whoever plays looks at the hands, and does not see what passes at the top of the window.
#[test]
fn what_went_wrong_stays_until_it_is_tapped_away() {
    let mut s = Stage::new("trouble");
    for text in TROUBLE {
        s.studio().notify(text);
        s.rest(20);
        assert!(message(&mut s, text).is_some(), "{text}");
        for _ in 0..60 {
            s.wait(5.0);
        }
        assert!(s.has(text), "{text}");
        for _ in 0..2 {
            // Once to open it again, if it has made room, and once to send it away.
            if s.has(text) {
                let place = s.find(Role::Status, text);
                s.tap_at(place.center());
                s.rest(20);
            }
        }
        assert!(!s.has(text), "{text}");
        s.wait(30.0);
        assert!(!s.has(text), "it does not come back: {text}");
    }
    for text in NEWS {
        s.studio().notify(text);
        s.rest(20);
        assert!(message(&mut s, text).is_some(), "{text}");
        s.wait(15.0);
        assert!(!s.has(text), "{text}");
    }
}

/// Several things can happen at once, and what comes later pushes nothing out unread.
#[test]
fn every_message_can_be_read() {
    let mut s = Stage::new("many messages");
    let all = [NEWS[0], TROUBLE[0], NEWS[2], NEWS[3], NEWS[1]];
    for text in all {
        s.studio().notify(text);
    }
    let mut seen = [0.0; 5];
    for _ in 0..240 {
        s.wait(0.2);
        for (text, seen) in all.iter().zip(&mut seen) {
            if message(&mut s, text).is_some() {
                *seen += 0.25;
            }
        }
    }
    for (text, seen) in all.iter().zip(seen) {
        // So many words can be read in a second at least, once somebody has looked up.
        let least = 1.2 + text.split(' ').count() as f64 / 4.0;
        assert!(seen >= least, "{text}: {seen} s, {least} needed");
    }
    assert!(s.has(TROUBLE[0]), "it is still there");
}

/// Somebody who reads slowly rests the pointer on it.
#[test]
fn a_message_waits_for_whoever_points_at_it() {
    let mut s = Stage::new("pointed");
    s.studio().notify(NEWS[0]);
    s.rest(5);
    let place = message(&mut s, NEWS[0]).unwrap().place;
    s.frame(vec![Event::PointerMoved(place.center())]);
    for _ in 0..30 {
        s.wait(1.0);
        assert!(s.has(NEWS[0]));
    }
    s.frame(vec![Event::PointerMoved(Pos2::new(700.0, 500.0))]);
    s.wait(1.5);
    s.wait(1.5);
    assert!(!s.has(NEWS[0]));
}

/// In every window it is whole, stands on two lines at most where the line is, and leaves alone what can be tapped.
#[test]
fn a_message_is_whole_and_covers_no_control() {
    for screen in SCREENS {
        for view in VIEWS {
            for panel in [false, true] {
                let mut s = Stage::new(&format!("message-{}-{view:?}-{panel}", screen.x));
                s.screen = screen;
                (s.ui.state.view, s.ui.state.session) = (view, panel);
                for text in [NEWS[0], NEWS[5], TROUBLE[0], TROUBLE[4], TROUBLE[11]] {
                    s.studio().notify(text);
                    s.rest(20);
                    let told = format!("{screen:?}, {view:?}, panel {panel}: {text}");
                    let Some(found) = message(&mut s, text) else {
                        panic!("{told}: {:?}", s.read());
                    };
                    let place = s.find(Role::Status, text);
                    let look = theme::measures_at(screen.x);
                    let in_line = place.center().y < look.content;
                    assert!(
                        found.size >= 16.0 && (found.lines <= 2 || !in_line),
                        "{told}: {found:?} in {place:?}"
                    );
                    for name in [
                        "Layout",
                        "Tuner",
                        "Session",
                        "Roadie",
                        "Sounds",
                        "Pedalboard",
                        PLACE,
                        "Neck",
                        "Keys",
                        "Learn",
                        "Clip",
                        "Add a track",
                        "Undo",
                    ] {
                        let mut others = s.controls.iter().filter(|c| c.1.starts_with(name));
                        let hit = others.find(|c| c.0 != Role::Status && c.2.intersects(place));
                        assert!(hit.is_none(), "{told}: {place:?} on {hit:?}");
                    }
                    s.tap_at(place.center());
                    s.rest(20);
                    assert!(!s.has(text), "{told}");
                }
            }
        }
    }
}

/// It was there long enough to be read. After that it takes no more room than a word, and can be opened again.
#[test]
fn a_long_message_that_was_read_makes_room() {
    let mut s = Stage::new("folds");
    s.screen = SMALLEST;
    let text = TROUBLE[4];
    s.studio().notify(text);
    s.rest(20);
    let look = theme::measures_at(SMALLEST.x);
    let whole = message(&mut s, text).unwrap();
    assert!(
        whole.place.top() > look.content,
        "above the neck: {whole:?}"
    );
    s.wait(30.0);
    s.rest(20);
    assert_eq!(message(&mut s, text), None);
    let place = s.find(Role::Status, text);
    assert!(
        (place.center().y - look.second_line).abs() < 1.0,
        "{place:?}"
    );
    let output = s.drawn(true, vec![]);
    assert_eq!(arrows(&output, place).len(), 1);
    s.tap_at(place.center());
    s.rest(20);
    let again = message(&mut s, text).unwrap();
    s.tap_at(again.place.center());
    s.rest(20);
    assert!(!s.has(text));
}

/// A sheet is where the player reads and taps. What there is to say stands beside it.
#[test]
fn a_message_covers_nothing_of_an_open_sheet() {
    for screen in SCREENS {
        for (sheet, covers) in [
            (OpenSheet::Songs, Rangef::new(0.0, songs::WIDTH)),
            (OpenSheet::Credits, Rangef::new(0.0, songs::WIDTH)),
            (
                OpenSheet::Guitar,
                Rangef::new(screen.x - guitar::WIDTH, screen.x),
            ),
        ] {
            for waits in [false, true] {
                let mut s = Stage::new(&format!("beside-{sheet:?}-{}-{waits}", screen.x));
                s.screen = screen;
                if waits {
                    pretend_knock(s.studio(), "one");
                }
                s.ui.state.sheet = Some(sheet);
                for text in [NEWS[0], TROUBLE[5]] {
                    s.studio().notify(text);
                    s.rest(20);
                    let told = format!("{screen:?}, {sheet:?}, {waits}: {text}");
                    let found = message(&mut s, text);
                    let found = found.unwrap_or_else(|| panic!("{told}: {:?}", s.controls));
                    let place = s.find(Role::Status, text);
                    assert!(!place.x_range().intersects(covers), "{told}: {place:?}");
                    let window = Rect::from_min_size(Pos2::ZERO, screen);
                    assert!(window.contains_rect(place), "{told}");
                    assert!(place.expand(1.0).contains_rect(found.place), "{told}");
                    if waits {
                        assert!(!door(&s, "Ana").intersects(place), "{told}");
                    }
                    s.tap_at(place.center());
                    s.rest(20);
                    assert!(!s.has(text) && s.ui.state.sheet == Some(sheet), "{told}");
                }
            }
        }
    }
}

/// What failed does not wait until everything has been said, and is not forgotten over something else.
#[test]
fn a_step_back_is_told_at_once_and_what_failed_comes_back() {
    let mut s = Stage::new("step over trouble");
    s.studio().dispatch(Action::SetTempo { bpm: 100.0 });
    s.studio().dispatch(Action::EndGesture);
    s.studio().notify(TROUBLE[0]);
    s.rest(20);
    assert_eq!(s.said(TROUBLE[0]).live(), Some(Live::Assertive));
    s.tap(Role::Button, "Undo");
    assert!(s.has("Undone: Change tempo"), "{:?}", s.controls);
    assert_eq!(s.said("Undone").live(), Some(Live::Polite));
    s.wait(20.0);
    s.rest(5);
    assert!(s.has(TROUBLE[0]) && !s.has("Undone: Change tempo"));
    assert_eq!(s.said(TROUBLE[0]).live(), None, "it was said before");
}

/// Otherwise the grand piano is judged by its stand-in, and nobody ever learns that the real one is broken.
#[test]
fn a_recording_that_cannot_be_loaded_is_told_once() {
    let folder = std::env::temp_dir().join(format!("roadie-broken-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    instruments::pretend::FOLDER.set(Some(folder.clone()));
    let mut s = Stage::new("broken-recording");
    s.rest(3);
    // Two that nobody has asked for yet, each with a recording of its own.
    let mut recorded: Vec<Patch> = rh_dsp::factory_patches().to_vec();
    recorded.retain(|patch| {
        let mut ids = needed_by(patch);
        let first = ids.next();
        first.is_some_and(|id| s.studio().instrument_state(id).is_none()) && ids.next().is_none()
    });
    recorded.dedup_by_key(|patch| needed_by(patch).next().map(str::to_owned));
    recorded.truncate(2);
    for id in recorded.iter().flat_map(needed_by) {
        std::fs::write(folder.join(format!("{id}.rhpack")), "rubbish").unwrap();
    }
    let put_on = |s: &mut Stage, patch: &Patch| {
        let track = s.studio().view().armed.unwrap();
        let sound = patch.clone();
        s.studio().dispatch(Action::SetSound {
            track,
            patch: sound,
        });
        let id = needed_by(patch).next().unwrap();
        let start = Instant::now();
        while !matches!(
            s.studio().instrument_state(id),
            Some(InstrumentState::Failed(_))
        ) {
            assert!(start.elapsed() < Duration::from_secs(10), "no verdict");
            std::thread::sleep(Duration::from_millis(5));
            s.rest(1);
        }
        s.rest(3);
        let known = &s.studio().catalog().instruments;
        known.iter().find(|i| i.id == id).unwrap().name.clone()
    };
    let name = put_on(&mut s, &recorded[0]);
    let told = s.said("The recording ");
    let words = told.label().unwrap_or_default().to_owned();
    assert!(words.contains(&name), "{words}");
    assert!(words.contains("a stand-in plays"), "{words}");
    assert!(words.contains("Unpack Roadie again"), "{words}");
    // It stays until somebody has seen it, and is not said again for every sound one steps through.
    s.wait(60.0);
    let place = s.find(Role::Status, &words);
    s.tap_at(place.center());
    s.rest(3);
    put_on(&mut s, &recorded[1]);
    put_on(&mut s, &recorded[0]);
    assert!(!s.controls.iter().any(|c| c.1.contains("stand-in")));
    let _ = std::fs::remove_dir_all(folder);
}
