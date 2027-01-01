//! Fingers and keys on the panel, the door and the marks of guests. Sessions are pretended: nothing here opens
//! a link, so there is nobody to be heard and nothing to be reached from outside.

use super::{invite::squares, pretend, pretend_knock, seen::Deed, words, Tab, STATES};
use crate::{
    studio::jam::{Knock, LinkKind, LinkQuality, LinkState, QrCode, Rights, Timing},
    ui::{tests::Stage, typing::pretend as desk, AskPage, OpenSheet, Selection, View},
};
use eframe::egui::{accesskit::Role, pos2, vec2, Event, Key, Modifiers, Rect, Vec2};
use rh_model::{Action, Template};

/// The whole interface with the panel open in this state.
fn stage(state: &str) -> Stage {
    let mut s = Stage::new(&format!("jam-{state}"));
    s.ui.state.session = true;
    show(&mut s, state);
    s
}

fn show(s: &mut Stage, state: &str) {
    let studio = s.studio.as_mut().unwrap();
    studio.end_session();
    s.ui.session = Default::default();
    s.ui.pretend.links = None;
    pretend(studio, &mut s.ui.session, &mut s.ui.pretend.links, state);
    s.rest(3);
}

fn deeds(s: &mut Stage) -> Vec<Deed> {
    std::mem::take(&mut s.ui.session.deeds)
}

#[test]
fn the_button_opens_the_panel_beside_every_view() {
    let mut s = Stage::new("jam-views");
    for view in ["Play", "Arrange", "Mix"] {
        s.tap(Role::RadioButton, view);
        s.tap(Role::Button, "Session");
        assert!(s.has("Same Wi-Fi") && s.has("Anywhere"), "{view}");
        s.tap(Role::Button, "Session");
        assert!(!s.has("Same Wi-Fi"), "{view}: a second tap closes it");
    }
    s.key(Modifiers::NONE, Key::T);
    s.tap(Role::Button, "Session");
    assert!(s.studio().tuner_is_open(), "the tuner stays as well");
    s.key(Modifiers::NONE, Key::Escape);
    assert!(!s.studio().tuner_is_open());
    assert!(s.ui.state.session, "one thing at a time");
    s.key(Modifiers::NONE, Key::Escape);
    assert!(!s.ui.state.session);
}

#[test]
fn the_neck_plays_on_beside_the_panel_and_asking_takes_its_place() {
    let mut s = stage("people");
    let at = pos2(200.0, s.screen.y - 100.0);
    s.press(1, at);
    s.rest(1);
    assert_eq!(s.sounding().len(), 1);
    s.lift(1, at);
    s.key(Modifiers::NONE, Key::S);
    assert!(!s.ui.state.session && s.ui.state.ask.is_some());
    s.tap(Role::Button, "Session, 3 people");
    assert!(!s.has("Sound design"), "it is covered");
    s.tap(Role::Button, "Session, 3 people");
    assert_eq!(s.ui.state.ask, Some(AskPage::Roadie));
    assert!(s.has("Sound design"), "and there again");
}

#[test]
fn anywhere_asks_before_anything_is_fetched() {
    let mut s = stage("new");
    s.tap(Role::Button, "Anywhere");
    let link = |s: &mut Stage| s.studio().jam().link(LinkKind::Anywhere).clone();
    assert!(matches!(link(&mut s), LinkState::Asking { .. }));
    assert!(s.has("Go on"));
    s.tap(Role::Button, "Not now");
    assert_eq!(link(&mut s), LinkState::Off);
    assert!(!s.studio().jam().is_live());
    assert!(s.has("Same Wi-Fi"), "back at the choice");
}

#[test]
fn the_host_says_a_name() {
    let mut s = stage("new");
    let field = s.find(Role::TextInput, "Your name");
    s.tap_at(field.center());
    s.frame(vec![Event::Text("Sam".into())]);
    // Letters are for the name now, not for the tuner or the panel beside it.
    s.key(Modifiers::NONE, Key::S);
    assert!(s.ui.state.session);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.studio().host_name(), "Sam");
    s.tap_at(field.center());
    s.key(Modifiers::NONE, Key::Backspace);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.studio().host_name(), "The host", "nobody has to");
}

/// The tap that opens a link also takes the cursor out of the field, both in one frame.
#[test]
fn guests_are_told_the_name_that_was_just_typed() {
    let mut s = stage("new");
    let field = s.find(Role::TextInput, "Your name");
    s.tap_at(field.center());
    s.frame(vec![Event::Text("Sam".into())]);
    s.tap(Role::Button, "Anywhere");
    let done = [Deed::Name("Sam".into()), Deed::Open(LinkKind::Anywhere)];
    assert_eq!(deeds(&mut s), done, "the name first");
    assert_eq!(s.studio().host_name(), "Sam");
}

/// Whoever has learned one place for "yes" must not hit "no" on the next page.
#[test]
fn the_button_that_goes_on_is_always_on_the_right() {
    let mut s = stage("asking");
    let apart = |s: &Stage, no: &str, yes: &str| {
        let (no, yes) = (s.find(Role::Button, no), s.find(Role::Button, yes));
        assert!(no.right() < yes.left(), "{no:?} {yes:?}");
    };
    apart(&s, "Not now", "Go on");
    show(&mut s, "noNetwork");
    apart(&s, "Cancel", "Try again");
    show(&mut s, "ending");
    // The other one of this name is in the panel.
    let all = s.controls.iter().filter(|c| c.1 == "End session");
    let yes = all.map(|c| c.2).min_by(|a, b| a.top().total_cmp(&b.top()));
    let no = s.find(Role::Button, "Keep playing");
    assert!(no.right() < yes.unwrap().left());
}

#[test]
fn a_link_is_copied_whole() {
    let mut s = stage("wifi");
    s.tap(Role::Button, "Copy the link");
    let address = match s.studio().jam().link(LinkKind::SameWifi) {
        LinkState::On(invitation) => invitation.address.clone(),
        other => panic!("{other:?}"),
    };
    assert!(address.contains("#join="));
    assert_eq!(desk::copied(), address);
    assert!(s.has("Copied"));
    s.wait(3.0);
    assert!(s.has("Copy the link"));
}

#[test]
fn the_page_that_matters_is_open() {
    let mut s = stage("new");
    // A session begins.
    let studio = s.studio.as_mut().unwrap();
    pretend_knock(studio, "nobody");
    s.rest(3);
    assert_eq!(s.ui.session.tab, Tab::Link(LinkKind::SameWifi));
    // Somebody is there by the time the panel is opened again.
    s.ui.state.session = false;
    s.rest(2);
    let players = super::staged::guests(s.studio(), 2);
    let studio = s.studio.as_mut().unwrap();
    studio.pretend_session(super::staged::wifi(), vec![], players);
    s.ui.state.session = true;
    s.rest(3);
    assert_eq!(s.ui.session.tab, Tab::People);
    assert!(s.has("Ana, Good") && s.has("Ben, Good"));
}

// ---------------------------------------------------------------- the door

fn waiting(s: &mut Stage) -> Vec<String> {
    let waiting = s.studio().jam().waiting();
    waiting.iter().map(|k| k.name.clone()).collect()
}

#[test]
fn somebody_at_the_door_is_seen_in_every_view_and_covers_nothing() {
    for screen in [vec2(1536.0, 864.0), vec2(1180.0, 720.0)] {
        let mut s = Stage::new(&format!("jam-door-{}", screen.x));
        s.screen = screen;
        pretend_knock(s.studio.as_mut().unwrap(), "long");
        for view in [View::Play, View::Arrange, View::Mix] {
            s.ui.state.view = view;
            s.rest(3);
            for name in ["Let Maximiliana from upstairs in", "Not now"] {
                let at = s.find(Role::Button, name);
                assert!(at.width() >= 47.9 && at.height() >= 47.9, "{name}: {at:?}");
                let look = crate::theme::measures_at(screen.x);
                let line = look.second_line - 24.1..=look.content;
                assert!(
                    line.contains(&at.top()) && line.contains(&at.bottom()),
                    "{name}: {at:?}"
                );
                for control in ["Session, 1 person", "Tuner"] {
                    let other = s.find(Role::Button, control);
                    assert!(!at.intersects(other), "{name} lies on {control}");
                }
            }
        }
        s.studio().open_tuner();
        s.rest(3);
        assert!(s.has("Not now"));
    }
}

/// Messages have another place while somebody is at the door, and none gets lost.
#[test]
fn messages_are_read_while_somebody_is_at_the_door() {
    for screen in [vec2(1536.0, 864.0), vec2(1180.0, 720.0)] {
        let mut s = Stage::new(&format!("jam-message-{}", screen.x));
        s.screen = screen;
        let studio = s.studio.as_mut().unwrap();
        let template = Template::SlowSoul;
        studio.dispatch(Action::NewProject { template });
        let track = studio.view().project.tracks[0].clone();
        (0..4).for_each(|_| studio.dispatch(Action::DuplicateTrack { track: track.id }));
        pretend_knock(studio, "one");
        let first = track.regions.first();
        s.ui.state.selected = first.map(|r| Selection::of(r.id)).unwrap_or_default();
        // For so long nothing could be said before.
        s.rest(2);
        s.wait(20.0);
        for view in [View::Play, View::Arrange, View::Mix] {
            s.ui.state.view = view;
            s.rest(3);
            s.studio().share_sounds(&[]);
            s.rest(3);
            let words = "There is no sound of your own to share yet.";
            let message = s.find(Role::Status, words);
            let door = s.find(Role::Status, "Ana, wants to join");
            assert!(!message.intersects(door));
            assert!(message.top() > screen.y / 2.0, "{view:?}: {message:?}");
            // What is there to be touched stays free.
            for (role, name, rect) in &s.controls {
                // In Play it is between the buttons above the neck, see below.
                let deed = matches!(role, Role::Button | Role::RadioButton) && view != View::Play;
                let both = message.intersect(*rect);
                let free = both.width() < 0.6 || both.height() < 0.6;
                assert!(free || !deed, "{view:?}: {message:?} is on {name} {rect:?}");
            }
            assert!(
                (message.center().x - screen.x / 2.0).abs() < 2.0,
                "{message:?}"
            );
            if view == View::Play {
                let keys = s.find(Role::RadioButton, "Neck");
                assert!(
                    message.bottom() <= keys.bottom() + 2.0,
                    "it lies on the neck"
                );
                assert!(message.left() > keys.right());
            }
            // Read, and gone.
            s.tap_at(message.center());
            assert!(!s.has(words));
            assert!(s.has("Ana, wants to join"));
        }
    }
}

#[test]
fn somebody_at_the_door_is_seen_beside_an_open_sheet_and_let_in() {
    for screen in [vec2(1536.0, 864.0), vec2(1180.0, 720.0)] {
        for sheet in [OpenSheet::Songs, OpenSheet::Guitar, OpenSheet::Credits] {
            let mut s = Stage::new(&format!("jam-sheet-{}-{sheet:?}", screen.x));
            s.screen = screen;
            pretend_knock(s.studio.as_mut().unwrap(), "several");
            s.ui.state.sheet = Some(sheet);
            s.rest(3);
            let close = s.find(Role::Button, "Close");
            let yes = s.find(Role::Button, "Let Ana in");
            let look = crate::theme::measures_at(screen.x);
            let line = look.second_line - 24.1..=look.content;
            assert!(
                line.contains(&yes.top()) && line.contains(&yes.bottom()),
                "{yes:?}"
            );
            assert!(yes.left() >= 0.0 && yes.right() <= screen.x);
            let covered = if sheet == OpenSheet::Guitar {
                yes.right() < screen.x - crate::ui::guitar::WIDTH
            } else {
                s.find(Role::Button, "Not now").left() > crate::ui::songs::WIDTH
            };
            assert!(covered && !yes.intersects(close), "{sheet:?}: {yes:?}");
            s.wait(1.0);
            s.tap_at(yes.center());
            assert_eq!(waiting(&mut s), ["Ben", "Zoë"], "{sheet:?}");
            assert_eq!(s.ui.state.sheet, Some(sheet), "it stays open");
        }
    }
}

/// Where there is little room, the reason is said in fewer words and not cut off.
#[test]
fn the_reason_fits_beside_the_sounds_as_well() {
    let mut s = Stage::new("jam-full-play");
    s.screen = vec2(1180.0, 720.0);
    pretend_knock(s.studio.as_mut().unwrap(), "full");
    s.rest(3);
    assert!(s.has("Somebody else, No place left"), "{:?}", s.controls);
}

/// A grey button with no reason looks like a fault.
#[test]
fn a_full_session_says_why_nobody_can_come_in() {
    for screen in [vec2(1536.0, 864.0), vec2(1180.0, 720.0)] {
        let mut s = Stage::new(&format!("jam-full-{}", screen.x));
        s.screen = screen;
        pretend_knock(s.studio.as_mut().unwrap(), "full");
        s.ui.state.view = View::Arrange;
        s.rest(3);
        let mut said = s.controls.iter().filter(|c| c.0 == Role::Status);
        let why = said.find(|c| c.1.starts_with("Somebody else"));
        let (_, words, place) = why.unwrap();
        assert!(words.ends_with(", All places are taken"), "{words}");
        assert!(place.right() <= screen.x);
    }
}

#[test]
fn a_double_tap_lets_in_only_the_first() {
    let mut s = Stage::new("jam-double");
    pretend_knock(s.studio.as_mut().unwrap(), "several");
    s.rest(2);
    let yes = s.find(Role::Button, "Let Ana in").center();
    s.tap_at(yes);
    assert_eq!(waiting(&mut s).len(), 3, "it has only just appeared");
    s.wait(1.0);
    s.tap_at(yes);
    assert_eq!(waiting(&mut s), ["Ben", "Zoë"]);
    s.tap_at(yes);
    assert_eq!(
        waiting(&mut s),
        ["Ben", "Zoë"],
        "the second tap was for Ana"
    );
    s.wait(1.0);
    s.tap(Role::Button, "Not now");
    assert_eq!(waiting(&mut s), ["Zoë"]);
}

#[test]
fn the_page_with_the_people_answers_the_door_as_well() {
    let mut s = stage("knocks");
    assert!(!s.has("Not now"), "said once is enough");
    s.tap(Role::Button, "Not now, Ben");
    s.tap(Role::Button, "Let Ana in");
    assert_eq!(deeds(&mut s), [Deed::TurnAway(3), Deed::LetIn(1)]);
    assert_eq!(waiting(&mut s), ["Maximiliana from upstairs"]);
    s.tap(Role::RadioButton, "Settings");
    assert!(s.has("Not now"), "on other pages it is above the panel");
}

#[test]
fn a_count_in_leaves_the_panel_as_it_was() {
    let mut s = stage("people");
    s.tap(Role::RadioButton, "Settings");
    s.tap(Role::Button, "Record");
    assert!(!s.has("People who join may") && !s.has("Listen"));
    s.tap(Role::Button, "Stop");
    assert_eq!(s.ui.session.tab, Tab::Settings);
    assert!(s.has("Listen"));
}

#[test]
fn nobody_is_let_into_a_full_session() {
    let mut s = stage("eight");
    let yes = s.find(Role::Button, "Let Somebody else in").center();
    s.tap_at(yes);
    s.ui.state.session = false;
    s.wait(1.0);
    let yes = s.find(Role::Button, "Let Somebody else in").center();
    s.tap_at(yes);
    assert_eq!(waiting(&mut s), ["Somebody else"]);
}

// ---------------------------------------------------------------- people and rules

#[test]
fn a_person_is_given_rights_muted_and_sent_home() {
    let mut s = stage("people");
    assert!(s.has("Ben, Slow") && s.has("Zoë, Away"));
    s.tap(Role::Button, "Ana, Good");
    s.tap(Role::MenuItem, "Play and change the song");
    s.tap(Role::Button, "What Ben may do");
    s.tap(Role::MenuItem, "Mute");
    s.tap(Role::Button, "What Zoë may do");
    s.key(Modifiers::NONE, Key::Escape);
    assert!(s.ui.state.session, "Escape closes the menu first");
    s.tap(Role::Button, "What Zoë may do");
    s.tap(Role::MenuItem, "Remove");
    let done = [
        Deed::May(2, Rights::Change),
        Deed::Mute(3, true),
        Deed::Remove(4),
    ];
    assert_eq!(deeds(&mut s), done);
}

#[test]
fn the_rules_are_set_on_their_own_page() {
    let mut s = stage("settings");
    s.tap(Role::Switch, "Everybody can start and stop");
    s.tap(Role::RadioButton, "Listen");
    let jam = s.studio().jam();
    assert!(jam.everyone_may_start());
    assert_eq!(jam.newcomers_may(), Rights::Listen);
    s.tap(Role::RadioButton, "Right away");
    assert_eq!(s.studio().jam().timing(), Timing::RightAway);
}

#[test]
fn ending_asks_only_when_somebody_is_there() {
    let mut s = stage("people");
    s.tap(Role::Button, "End session");
    s.tap(Role::Button, "Keep playing");
    assert!(s.studio().jam().is_live());
    s.tap(Role::Button, "End session");
    // The one in the question lies on top.
    let all = s.controls.iter().filter(|c| c.1 == "End session");
    let yes = all.map(|c| c.2).min_by(|a, b| a.top().total_cmp(&b.top()));
    s.tap_at(yes.unwrap().center());
    assert!(!s.studio().jam().is_live());
    assert!(s.has("Same Wi-Fi") && s.has("Session"));

    let mut s = stage("alone");
    s.tap(Role::Button, "End session");
    assert!(!s.studio().jam().is_live());
}

#[test]
fn people_are_told_apart_in_words() {
    let mut s = Stage::new("jam-words");
    let mut ana = super::staged::guests(s.studio(), 1).remove(0);
    ana.sound = "Low Lamp".into();
    assert_eq!(words::doing(&ana), "Low Lamp");
    ana.later = true;
    assert_eq!(words::lateness(&ana), "One loop later");
    ana.rights = Rights::Change;
    assert_eq!(words::doing(&ana), "Low Lamp, may change the song");
    ana.quality = LinkQuality::Away;
    assert_eq!(words::lateness(&ana), "");
    assert_eq!(words::quality(ana.quality), "Away");
    ana.quality = LinkQuality::Poor;
    assert_eq!(words::quality(ana.quality), "Slow");
    ana.muted = true;
    assert_eq!(words::doing(&ana), "Muted by you");
}

// ---------------------------------------------------------------- looks

/// Dark squares are where the code has them, whole pixels wide, with four light ones around everything.
#[test]
fn a_code_is_drawn_so_that_a_camera_can_read_it() {
    let LinkState::On(invitation) = LinkState::On(super::staged::anywhere()) else {
        unreachable!()
    };
    let code: &QrCode = &invitation.code;
    for (scale, wide) in [(1.0, 300.0), (2.5, 342.0), (1.5, 420.0)] {
        let room = Rect::from_min_size(pos2(1096.3, 200.7), Vec2::splat(wide));
        let (sheet, runs) = squares(room, code, scale);
        assert!(room.expand(1.0).contains_rect(sheet), "{sheet:?}");
        let unit = sheet.width() / (code.side + 8) as f32;
        let pixels = unit * scale;
        assert!((pixels - pixels.round()).abs() < 1e-2, "{pixels}");
        assert!(
            sheet.width() > wide - code.side as f32 - 8.0,
            "as large as fits"
        );
        for y in 0..code.side {
            for x in 0..code.side {
                let at = sheet.min + vec2(x as f32 + 4.5, y as f32 + 4.5) * unit;
                let dark = runs.iter().filter(|r| r.contains(at)).count();
                assert_eq!(dark, usize::from(code.is_dark(x, y)), "{x}, {y}");
            }
        }
        let inside = sheet.shrink(unit * 4.0 - 0.01);
        assert!(runs.iter().all(|r| inside.contains_rect(*r)));
    }
}

/// Every state on every screen: large enough for a finger, and nothing sticks out of the panel.
#[test]
fn every_state_fits_its_panel_and_the_finger() {
    for screen in [
        vec2(1536.0, 864.0),
        vec2(1180.0, 720.0),
        vec2(1140.0, 660.0),
    ] {
        let mut s = Stage::new(&format!("jam-fits-{}", screen.x));
        s.screen = screen;
        s.ui.state.session = true;
        for (state, _) in STATES {
            show(&mut s, state);
            check(&s, screen, state);
        }
    }
}

#[track_caller]
fn check(s: &Stage, screen: Vec2, state: &str) {
    let left = screen.x - crate::ui::ai::width(screen.x);
    let mut found = 0;
    for (role, name, rect) in &s.controls {
        let touchable = matches!(role, Role::Button | Role::RadioButton | Role::Switch);
        let top = crate::theme::measures_at(screen.x).content;
        if !touchable || rect.top() < top || rect.center().x < left {
            continue;
        }
        found += 1;
        let (w, h) = (rect.width(), rect.height());
        assert!(w >= 47.9 && h >= 47.9, "{state}: {name} is {w} x {h}");
        assert!(
            rect.left() >= left - 0.5 && rect.right() <= screen.x + 0.5,
            "{state}: {name} sticks out, {rect:?}"
        );
    }
    assert!(found > 1, "{state}: nothing to touch");
}

#[test]
fn knocks_are_told_apart_by_more_than_their_names() {
    let mut s = Stage::new("jam-twins");
    let twin = |id| Knock {
        id,
        name: "Ana".into(),
        since: std::time::Instant::now(),
        controller: false,
    };
    let studio = s.studio.as_mut().unwrap();
    studio.pretend_session(super::staged::wifi(), vec![twin(7), twin(8)], vec![]);
    s.rest(2);
    s.wait(1.0);
    s.tap(Role::Button, "Let Ana in");
    assert_eq!(s.studio().jam().waiting()[0].id, 8);
}

#[test]
fn arrange_has_room_for_its_tools_beside_the_panel() {
    use rh_model::{Action, Template};
    for screen in [vec2(1536.0, 864.0), vec2(1180.0, 720.0)] {
        let mut s = Stage::new(&format!("jam-arrange-{}", screen.x));
        s.screen = screen;
        let template = Template::SlowSoul;
        s.studio().dispatch(Action::NewProject { template });
        // A new song begins with nothing selected.
        s.rest(1);
        (s.ui.state.view, s.ui.state.session) = (View::Arrange, true);
        let tracks = &s.studio().view().project.tracks;
        let region = tracks.iter().flat_map(|t| &t.regions).next().unwrap().id;
        s.ui.state.selected = Selection::of(region);
        s.rest(4);
        assert!(s.has("More"));
        apart(&s, screen);
        s.ui.state.open_region = Some(region);
        s.rest(4);
        assert!(s.has("Octave down"));
        apart(&s, screen);
    }
}

/// No button of the view lies on another one or under the panel.
#[track_caller]
fn apart(s: &Stage, screen: Vec2) {
    let end = screen.x - crate::ui::ai::width(screen.x);
    // Those of the tracks go on behind the bar below them, out of sight.
    let of_a_track = |name: &str| ["Mute", "Solo"].contains(&name) || name.starts_with("More for ");
    let buttons = s.controls.iter().filter(|(role, name, rect)| {
        let mine = rect.top() >= 140.0 && rect.left() < end - 1.0;
        *role == Role::Button && mine && !of_a_track(name)
    });
    let buttons: Vec<_> = buttons
        .map(|(_, name, rect)| (name, rect.shrink(0.5)))
        .collect();
    for (i, (name, rect)) in buttons.iter().enumerate() {
        assert!(rect.right() <= end, "{name} lies under the panel: {rect:?}");
        for (other, there) in &buttons[i + 1..] {
            assert!(!rect.intersects(*there), "{name} lies on {other}");
        }
    }
}

#[test]
fn the_touch_keyboard_does_not_hide_the_name_that_is_typed() {
    use eframe::egui::{Id, RawInput, UiBuilder};
    let mut s = Stage::new("jam-keyboard");
    let (ctx, id) = (eframe::egui::Context::default(), Id::unique("host name"));
    crate::theme::install(&ctx);
    let room = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 580.0));
    let mut panel = super::SessionPanel::default();
    for frame in 0..30 {
        let covered = if frame < 5 { 0.0 } else { 330.0 };
        let input = RawInput {
            time: Some(frame as f64 / 60.0),
            screen_rect: Some(room),
            ..RawInput::default()
        };
        let (studio, state) = (s.studio.as_mut().unwrap(), &mut s.ui.state);
        let mut output = ctx.run_ui(input, |ui| {
            let mut part = ui.new_child(UiBuilder::new().max_rect(room));
            panel.show(&mut part, studio, state, None, covered);
        });
        output.textures_delta.clear();
        ctx.memory_mut(|m| m.request_focus(id));
    }
    let field = ctx.read_response(id).unwrap().rect;
    assert!(field.bottom() < 250.0, "behind the keyboard: {field:?}");
    assert!(field.top() > 60.0, "{field:?}");
}

#[test]
fn controller_invite_toggle_appends_mode_controller() {
    let mut s = stage("wifi");
    s.tap(Role::Switch, "Controller");
    s.tap(Role::Button, "Copy the link");
    let copied = desk::copied();
    assert!(copied.contains("#join="), "{copied}");
    assert!(copied.ends_with("&mode=controller"), "{copied}");
}

#[test]
fn controller_knock_and_role_picker_show_controller_words() {
    let mut s = Stage::new("jam-controller-knock");
    let knock = Knock {
        id: 42,
        name: "iPad".into(),
        since: std::time::Instant::now(),
        controller: true,
    };
    s.studio
        .as_mut()
        .unwrap()
        .pretend_session(super::staged::wifi(), vec![knock], vec![]);
    s.rest(3);
    assert!(
        s.has("iPad, wants to connect as a controller"),
        "{:?}",
        s.controls
    );

    // Role picker includes "Control rig" and emits Rights::Control.
    let mut s = stage("people");
    s.tap(Role::Button, "Ana, Good");
    s.tap(Role::MenuItem, "Control rig");
    assert_eq!(deeds(&mut s), [Deed::May(2, Rights::Control)]);

    // Words helper reports controller state without "One loop later".
    let mut ana = super::staged::guests(s.studio(), 1).remove(0);
    ana.rights = Rights::Control;
    ana.track = None;
    ana.later = true;
    assert_eq!(words::doing(&ana), "Controlling your rig");
    assert_eq!(words::lateness(&ana), "");
}
