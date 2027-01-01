//! What a host can read and reach on the panel, the way it is painted: whoever invites friends has them waiting at the
//! other end, and finds out by reading, not by trying. Sessions are pretended, as in `tests.rs`.

use super::{invite, missing, pretend, pretend_knock, seen::Deed, staged, Tab};
use crate::{
    studio::jam::{LinkKind, LinkQuality, Rights},
    ui::{
        frame::by_eye::{inside, Text},
        tests::Stage,
        typing::pretend as desk,
    },
};
use eframe::egui::{accesskit::Role, pos2, vec2, Key, Modifiers, Rect, Vec2};

const SMALLEST: Vec2 = vec2(1140.0, 660.0);
const DESIGN: Vec2 = vec2(1536.0, 864.0);
const SCREENS: [Vec2; 3] = [SMALLEST, vec2(1180.0, 720.0), DESIGN];

/// The whole interface with the panel open in this state.
fn stage(state: &str, screen: Vec2) -> Stage {
    let mut s = Stage::new(&format!("in-sight-{state}-{}", screen.x));
    s.screen = screen;
    s.ui.state.session = true;
    let studio = s.studio.as_mut().unwrap();
    pretend(studio, &mut s.ui.session, &mut s.ui.pretend.links, state);
    s.rest(3);
    s
}

fn deeds(s: &mut Stage) -> Vec<Deed> {
    std::mem::take(&mut s.ui.session.deeds)
}

/// The part of the window that the panel takes, without the end of the session at its foot.
fn page(s: &Stage) -> Rect {
    let left = s.screen.x - crate::ui::ai::width(s.screen.x);
    let top = crate::theme::measures_at(s.screen.x).content;
    let end = s.controls.iter().filter(|c| c.1 == "End session");
    let foot = end.map(|c| c.2.top() - 8.0).fold(s.screen.y, f32::min);
    Rect::from_min_max(pos2(left, top), pos2(s.screen.x, foot))
}

/// Everything on the panel's page that can be read without scrolling.
fn read(s: &mut Stage) -> (Vec<Text>, String) {
    let all = s.read();
    let page = page(s);
    let words = inside(&all, page);
    let here = |t: &Text| !t.covered && page.contains(t.place.center());
    (all.into_iter().filter(here).collect(), words)
}

#[track_caller]
fn line<'a>(all: &'a [Text], begins: &str) -> &'a Text {
    let mut lines = all.iter();
    let line = lines.find(|t| t.words.starts_with(begins));
    line.unwrap_or_else(|| panic!("nowhere it says {begins:?}: {all:#?}"))
}

// ---------------------------------------------------------------- before a session

/// Somebody who missed the field invites people as "The host" until the session ends.
#[test]
fn the_name_is_passed_on_the_way_to_the_links() {
    for screen in SCREENS {
        let mut s = stage("new", screen);
        let field = s.find(Role::TextInput, "Your name");
        let ways = ["Same Wi-Fi", "Anywhere"].map(|way| s.find(Role::Button, way));
        assert!(field.bottom() < ways[0].top(), "{screen:?}");
        assert!(ways[0].bottom() <= ways[1].top());
        // Nobody has to scroll to find out that there are two.
        assert!(ways[1].bottom() <= screen.y, "{screen:?}: {ways:?}");
        let (all, _) = read(&mut s);
        assert!(all.iter().all(|t| !t.cut), "{screen:?}: {all:#?}");
    }
}

/// Which of the two is the right one is decided by what the guests bring along.
#[test]
fn both_ways_say_what_can_be_played_and_heard() {
    let mut s = stage("new", DESIGN);
    let all = s.read();
    let about = |s: &Stage, way: &str| inside(&all, s.find(Role::Button, way));
    let near = about(&s, "Same Wi-Fi");
    let far = about(&s, "Anywhere");
    assert!(near.contains("on their screens"), "{near}");
    assert!(near.contains("not encrypted"), "{near}");
    assert!(far.contains("MIDI guitar or keyboard"), "{far}");
    assert!(
        far.contains("Voices and real guitars are not sent"),
        "{far}"
    );
    for (state, said) in [("wifi", "need Anywhere"), ("anywhere", "are not sent")] {
        let mut s = stage(state, DESIGN);
        let (_, words) = read(&mut s);
        assert!(words.contains(said), "{state}: {words}");
    }
}

/// It matters for whoever asks a band to come tonight, so it is not left to the guide.
#[test]
fn whoever_invites_a_band_reads_that_none_has_tried_it_yet() {
    for screen in SCREENS {
        let mut s = stage("new", screen);
        let (all, _) = read(&mut s);
        let said = line(&all, "New, and not yet tried by a whole band.");
        assert!(
            said.words.ends_with("Test it with one friend first.") && !said.cut,
            "{screen:?}: {said:#?}"
        );
        // In the smallest window the way to the page is a little further down.
        let middle = page(&s).center();
        s.roll(middle, -200.0);
        s.tap(Role::Link, "What has not been tried, in the guide");
        let page = "https://getroadie.cloud/guide/live-sessions/#what-has-not-been-tried";
        assert_eq!(
            desk::pages().last().map(String::as_str),
            Some(page),
            "{screen:?}"
        );
    }
}

#[test]
fn the_question_about_cloudflare_is_a_few_short_lines() {
    // On Windows Roadie fetches the program itself.
    let program = if cfg!(windows) {
        "fetches it from GitHub"
    } else {
        "has to be on this computer"
    };
    for screen in SCREENS {
        let mut s = stage("asking", screen);
        let (all, words) = read(&mut s);
        assert!(all.iter().all(|t| t.lines <= 3 && !t.cut), "{all:#?}");
        for said in ["Cloudflare", "could", program] {
            assert!(words.contains(said), "{said}: {words}");
        }
        assert!(!words.contains("cloudflared"), "{words}");
        // Whoever wants to know more finds the whole of it.
        s.tap(Role::Button, "More about this");
        let whole = s.read();
        let whole = line(&whole, "People elsewhere reach you").words.clone();
        assert!(whole.contains("the address ends with the session"));
        s.tap(Role::Button, "Not now");
        assert!(s.has("Same Wi-Fi"));
    }
}

// ---------------------------------------------------------------- Cloudflare's program

/// "Install it with Homebrew" is no help for somebody who has never opened a terminal.
#[test]
fn whoever_has_no_command_line_is_led_to_the_program() {
    for screen in SCREENS {
        let mut s = stage("notInstalled", screen);
        let (all, words) = read(&mut s);
        for said in ["brew", "the way your system installs programs"] {
            assert!(!words.contains(said), "{words}");
        }
        let steps = ["1", "2", "3"].map(|n| line(&all, n).place.center().y);
        assert!(steps.is_sorted() && steps[0] < steps[1] && steps[1] < steps[2]);
        // There is a way without it.
        assert!(
            words.contains("Same Wi-Fi link works without it"),
            "{words}"
        );
        let get = s.find(Role::Button, "Download the program");
        let again = s.find(Role::Button, "Try again");
        assert!(
            (get.center().y - steps[0]).abs() < 12.0,
            "{get:?} {steps:?}"
        );
        assert!(again.top() > steps[2]);
        for control in [get, again] {
            assert!(page(&s).contains_rect(control), "{screen:?}: {control:?}");
        }
        assert!(all.iter().all(|t| !t.words.ends_with('…')), "{all:#?}");

        let before = desk::pages().len();
        s.tap(Role::Button, "Download the program");
        let pages = desk::pages();
        assert_eq!(pages.len(), before + 1);
        let page = pages.last().unwrap();
        assert!(page.starts_with("https://github.com/cloudflare/cloudflared/"));
        s.tap(Role::Button, "Try again");
        assert_eq!(deeds(&mut s), [Deed::Help(LinkKind::Anywhere)]);
    }
}

/// The one filled button is what comes next: first the file, then another try.
#[test]
fn the_step_that_comes_next_is_the_filled_one() {
    let mut s = stage("notInstalled", DESIGN);
    let filled = |s: &mut Stage| {
        let all = s.read();
        let dark = |t: &&Text| t.ink == crate::theme::LOW;
        let words = all.iter().filter(dark).map(|t| t.words.clone());
        words.collect::<Vec<_>>()
    };
    assert_eq!(filled(&mut s), ["Download the program"]);
    s.tap(Role::Button, "Download the program");
    assert_eq!(filled(&mut s), ["Try again"]);
}

/// The host's own word for it is what the page is recognised by.
#[test]
fn the_missing_program_is_called_the_same_on_both_sides() {
    let host = include_str!("../../host/jam/mod.rs");
    assert!(host.contains(&format!("{:?}", missing::TEXT)));
}

#[test]
fn every_system_is_led_to_a_file_that_opens_with_a_tap() {
    for way in &missing::WAYS {
        let at = "https://github.com/cloudflare/cloudflared/releases/latest/download/";
        assert!(way.file.starts_with(at), "{}", way.file);
        assert!(way.file.ends_with(".deb") || way.file.ends_with(".pkg"));
    }
}

// ---------------------------------------------------------------- a link

/// Typed in it leads to a page that asks for the whole link, and the long one does not even fit.
#[test]
fn no_address_stands_there_to_be_typed() {
    for state in ["wifi", "anywhere", "changed", "second"] {
        for screen in SCREENS {
            let mut s = stage(state, screen);
            let all = s.read();
            let typed = |t: &Text| t.words.contains("192.168") || t.words.contains("trycloudflare");
            assert!(!all.iter().any(typed), "{state}, {screen:?}");
        }
    }
}

/// Whoever pairs a phone and then sends the link to the band must not invite the band as controllers.
#[test]
fn a_link_for_a_controller_says_so_and_does_not_stay() {
    let mut s = stage("wifi", DESIGN);
    let below_the_code = |s: &mut Stage| {
        let all = s.read();
        let copy = s
            .controls
            .iter()
            .find(|c| c.1 == "Copy the link")
            .unwrap()
            .2;
        let part = Rect::from_min_max(pos2(copy.left(), copy.top() - 40.0), copy.right_top());
        inside(&all, part)
    };
    let player = below_the_code(&mut s);
    assert!(player.contains("plays along"), "{player}");
    s.tap(Role::Switch, "Controller");
    let controller = below_the_code(&mut s);
    assert!(controller.contains("as a pedalboard"), "{controller}");
    s.tap(Role::Button, "Copy the link");
    assert!(desk::copied().ends_with("&mode=controller"));
    assert!(s.has("Copied, for a controller"), "{:?}", s.controls);

    // On another page and back.
    s.tap(Role::RadioButton, "People");
    s.tap(Role::RadioButton, "Same Wi-Fi");
    s.tap(Role::Button, "Copy the link");
    assert!(!desk::copied().contains("mode=controller"));
    // Closed and opened again.
    s.wait(3.0);
    s.tap(Role::Switch, "Controller");
    s.tap(Role::Button, "Session, 1 person");
    s.tap(Role::Button, "Session, 1 person");
    s.tap(Role::Button, "Copy the link");
    assert!(!desk::copied().contains("mode=controller"));
    // It has come in.
    s.wait(3.0);
    s.tap(Role::Switch, "Controller");
    let mut pad = staged::guests(s.studio(), 1).remove(0);
    pad.rights = Rights::Control;
    s.studio()
        .pretend_session(staged::wifi(), vec![], vec![pad]);
    s.rest(3);
    s.tap(Role::Button, "Copy the link");
    assert!(!desk::copied().contains("mode=controller"));
}

/// The code and the button filled the page, so that it looked complete.
#[test]
fn a_small_window_shows_that_there_is_more_than_a_code() {
    for state in ["wifi", "anywhere"] {
        let mut s = stage(state, SMALLEST);
        let page = page(&s);
        let switch = s.find(Role::Switch, "Controller");
        let copy = s.find(Role::Button, "Copy the link");
        assert!(page.contains_rect(switch), "{switch:?} in {page:?}");
        assert!(page.contains_rect(copy), "{copy:?} in {page:?}");
        let codes = s.controls.iter().filter(|c| c.0 == Role::Image);
        let mut codes = codes.filter(|c| c.1.starts_with("Code"));
        assert!(codes.any(|c| page.contains_rect(c.2) && c.2.height() >= 160.0));
        // The first line of what comes after can be read.
        let all = s.read();
        let mine = |t: &&Text| t.place.left() >= page.left() && t.place.top() >= copy.bottom();
        let below = all.iter().filter(mine);
        let note = below.min_by(|a, b| a.place.top().total_cmp(&b.place.top()));
        let note = note.expect("a note below the button");
        let first = note.place.top() + 18.0;
        assert!(first <= page.bottom(), "{first} in {page:?}: {note:?}");
        if state == "wifi" {
            assert!(note.words.starts_with("This link is not encrypted"));
        }
    }
}

#[test]
fn after_a_minute_alone_the_panel_says_what_may_be_wrong() {
    const ASKS: &str = "Does the page not open for them?";
    let mut s = stage("wifi", DESIGN);
    assert!(!read(&mut s).1.contains(ASKS));
    s.wait(65.0);
    let (_, words) = read(&mut s);
    assert!(words.contains(ASKS) && words.contains("guest network"));
    assert!(words.contains("firewall") && words.contains("Or use Anywhere"));
    s.tap(Role::RadioButton, "People");
    assert!(read(&mut s).1.contains(ASKS));
    // It has opened for one of them, so it is not that.
    pretend_knock(s.studio.as_mut().unwrap(), "one");
    s.rest(3);
    assert!(!read(&mut s).1.contains(ASKS));
    pretend_knock(s.studio.as_mut().unwrap(), "nobody");
    s.wait(100.0);
    assert!(!read(&mut s).1.contains(ASKS));

    let mut s = stage("anywhere", DESIGN);
    s.wait(65.0);
    let (_, words) = read(&mut s);
    assert!(words.contains(ASKS) && !words.contains("guest network"));
}

// ---------------------------------------------------------------- giving up

/// It is the same deed one second later, so it stays under the finger.
#[test]
fn cancel_stays_where_it_was() {
    for screen in SCREENS {
        let at = ["starting", "waiting", "noNetwork"].map(|state| {
            let s = stage(state, screen);
            s.find(Role::Button, "Cancel")
        });
        assert_eq!(at[0], at[1], "{screen:?}");
        assert_eq!(at[0], at[2], "{screen:?}");
    }
}

/// People who have dropped out have ten minutes to come back. "Cancel" does not sound as if it ended that.
#[test]
fn only_what_says_so_ends_the_session_of_others() {
    let mut s = stage("lost", DESIGN);
    assert!(!s.has("Cancel"), "it would send three people home");
    s.tap(Role::Button, "Try again");
    assert_eq!(deeds(&mut s), [Deed::Help(LinkKind::SameWifi)]);
    s.tap(Role::Button, "End session");
    assert!(s.has("Keep playing"), "this one asks");
}

#[test]
fn closing_a_link_asks_while_somebody_is_there() {
    let mut s = stage("eight", DESIGN);
    s.tap(Role::RadioButton, "Same Wi-Fi");
    // It is below the code, and the keys lead there.
    let close = |s: &mut Stage| {
        for _ in 0..40 {
            if s.focused() == "Close this link" {
                return s.key(Modifiers::NONE, Key::Enter);
            }
            s.key(Modifiers::NONE, Key::Tab);
        }
        panic!("the keys do not get there");
    };
    close(&mut s);
    assert_eq!(deeds(&mut s), [], "seven people are here");
    s.tap(Role::Button, "Keep it open");
    close(&mut s);
    s.tap(Role::Button, "Close the link");
    assert_eq!(deeds(&mut s), [Deed::Stop(LinkKind::SameWifi)]);
}

#[test]
fn nothing_at_the_foot_reads_like_a_fault() {
    for state in ["wifi", "secondFailed"] {
        let mut s = stage(state, SMALLEST);
        let all = s.read();
        let end = s.find(Role::Button, "End session");
        // What still belongs to the page begins above it, and is cut off there.
        let foot = Rect::everything_below(end.top() - 4.0).with_min_x(s.screen.x - 400.0);
        let there = all.iter().filter(|t| foot.contains(t.place.left_top()));
        let words: Vec<_> = there.map(|t| t.words.as_str()).collect();
        assert_eq!(words, ["End session"], "{state}");
    }
}

// ---------------------------------------------------------------- people

/// Dots at the end hide what the sentence was there for.
#[test]
fn every_sentence_on_the_panel_is_whole() {
    for screen in SCREENS {
        for (state, _) in staged::STATES {
            let mut s = stage(state, screen);
            let (all, _) = read(&mut s);
            for text in all {
                assert!(!text.words.ends_with('…'), "{state}, {screen:?}: {text:?}");
            }
        }
    }
}

#[test]
fn a_slow_connection_says_what_it_does_to_the_music() {
    let mut s = stage("people", SMALLEST);
    let (_, words) = read(&mut s);
    assert!(words.contains("Notes from Ben need 140 ms"), "{words}");
    assert!(
        words.contains("one loop later, so that they fit"),
        "{words}"
    );
    assert!(words.contains("cable"), "{words}");
    assert!(!words.contains("Notes from Ana") && !words.contains("Notes from Zoë"));
}

/// Seven guests were fourteen stops on the way to "End session".
#[test]
fn the_keys_stop_once_at_every_person() {
    let mut s = stage("people", DESIGN);
    let mut stops = vec![];
    for _ in 0..80 {
        s.key(Modifiers::NONE, Key::Tab);
        let name = s.focused();
        if stops.first() == Some(&name) {
            break;
        }
        stops.push(name);
    }
    for person in ["Ana", "Ben", "Zoë"] {
        let mine = stops.iter().filter(|name| name.contains(person));
        assert_eq!(mine.count(), 1, "{person}: {stops:?}");
    }
    // The one that is left opens the same menu.
    while s.focused() != "Ben, Slow" {
        s.key(Modifiers::NONE, Key::Tab);
    }
    s.key(Modifiers::NONE, Key::Enter);
    s.pick("Listen");
    assert_eq!(deeds(&mut s), [Deed::May(3, Rights::Listen)]);
}

#[test]
fn a_band_is_let_in_together() {
    let mut s = stage("knocks", DESIGN);
    let all = s.find(Role::Button, "Let all 3 in");
    // Whose names they are is read first.
    for name in ["Ana", "Maximiliana from upstairs", "Ben"] {
        let one = s.find(Role::Button, &format!("Let {name} in"));
        assert!(one.bottom() <= all.top(), "{name}");
    }
    s.tap_at(all.center());
    assert_eq!(deeds(&mut s), [], "the last of them has only just appeared");
    s.wait(1.0);
    s.tap_at(all.center());
    let done = [1, 2, 3].map(Deed::LetIn);
    assert_eq!(deeds(&mut s), done);
    assert!(s.studio().jam().waiting().is_empty());

    // Two are quickly let in one by one, and a pedalboard is let in by its own name only.
    let mut s = stage("alone", DESIGN);
    let knock = |id: u64, controller| crate::studio::jam::Knock {
        id,
        name: format!("Guest {id}"),
        since: std::time::Instant::now(),
        controller,
    };
    let two = vec![knock(1, false), knock(2, false), knock(3, true)];
    s.studio().pretend_session(staged::wifi(), two, vec![]);
    s.rest(3);
    assert!(s.has("Let Guest 3 in"));
    assert!(!s.controls.iter().any(|c| c.1.starts_with("Let all")));
    // As many as there are places for.
    let five = (1..=5).map(|id| knock(id, false)).collect();
    let players = staged::guests(s.studio(), 3);
    s.studio().pretend_session(staged::wifi(), five, players);
    s.rest(3);
    assert!(!s.controls.iter().any(|c| c.1.starts_with("Let all")));
}

/// The one that sends somebody out in the middle of a song is not beside the harmless ones.
#[test]
fn remove_stands_apart_and_says_how_long_it_lasts() {
    for screen in SCREENS {
        let mut s = stage("people", screen);
        s.tap(Role::Button, "Ana, Good");
        let mute = s.find(Role::MenuItem, "Mute");
        let remove = s.find(Role::MenuItem, "Remove");
        assert!(remove.top() - mute.bottom() >= 32.0, "{screen:?}");
        let window = Rect::from_min_size(pos2(0.0, 0.0), screen);
        assert!(window.contains_rect(remove), "{screen:?}: {remove:?}");
        let all = s.read();
        let words = inside(&all, remove);
        assert!(words.contains("ten minutes"), "{words}");
        // The menu does not lie on the person it is about.
        let ana = all
            .iter()
            .find(|t| t.words == "Ana" && t.place.left() > 700.0);
        assert!(ana.is_some_and(|t| !t.covered), "{screen:?}");
    }
}

/// Three people play, and the host is anywhere but on this page.
#[test]
fn who_comes_and_goes_is_said_above_the_view() {
    let mut s = stage("alone", DESIGN);
    s.ui.state.session = false;
    s.rest(2);
    let mut players = staged::guests(s.studio(), 2);
    let now = |s: &mut Stage, players: &[crate::studio::jam::Player]| {
        s.wait(12.0);
        let all = players.to_vec();
        s.studio().pretend_session(staged::wifi(), vec![], all);
        s.rest(3);
    };
    now(&mut s, &players[..1]);
    assert!(s.has("Ana has joined."), "{:?}", s.controls);
    now(&mut s, &players);
    assert!(s.has("Ben has joined."));
    players[1].quality = LinkQuality::Away;
    now(&mut s, &players);
    assert!(s.has("Ben has lost the connection. Their place is kept."));
    players[1].quality = LinkQuality::Good;
    now(&mut s, &players);
    assert!(s.has("Ben is back."));
    // The page that lists them needs no words about it.
    s.tap(Role::Button, "Session, 3 people");
    now(&mut s, &players[..1]);
    assert!(s.has("Ana, Good") && !s.has("Ben has left."));
    // The host has ended it, and knows.
    s.ui.state.session = false;
    s.wait(12.0);
    s.studio().end_session();
    s.rest(3);
    assert!(!s.controls.iter().any(|c| c.1.starts_with("Ana has")));
}

#[test]
fn what_guests_did_to_the_song_can_be_read_later() {
    let mut s = stage("people", DESIGN);
    let (_, words) = read(&mut s);
    for said in ["Zoë changed the tempo. 4 minutes ago.", "Undo takes back"] {
        assert!(words.contains(said), "{said}: {words}");
    }
}

/// The link has just been sent, and the messenger is still in front.
#[test]
fn a_knock_calls_a_host_who_is_in_another_program() {
    use eframe::egui::{UserAttentionType, ViewportCommand, ViewportId};
    let mut s = stage("alone", DESIGN);
    s.ui.state.session = false;
    let calls = |s: &mut Stage, front: bool| {
        let output = s.drawn(front, vec![]);
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        let gently = UserAttentionType::Informational;
        let call = ViewportCommand::RequestUserAttention(gently);
        commands.iter().filter(|c| **c == call).count()
    };
    assert_eq!(calls(&mut s, false), 0);
    pretend_knock(s.studio.as_mut().unwrap(), "one");
    assert_eq!(calls(&mut s, false), 1);
    assert_eq!(calls(&mut s, false), 0, "once for everybody");
    pretend_knock(s.studio.as_mut().unwrap(), "several");
    assert_eq!(calls(&mut s, false), 1);
    pretend_knock(s.studio.as_mut().unwrap(), "nobody");
    calls(&mut s, true);
    pretend_knock(s.studio.as_mut().unwrap(), "one");
    assert_eq!(calls(&mut s, true), 0, "it is seen");
}

// ---------------------------------------------------------------- the rules

/// A lamp says that something is on. A choice has a line under it, like the pages above.
#[test]
fn a_choice_is_marked_by_a_line() {
    for screen in SCREENS {
        let mut s = stage("settings", screen);
        for group in [
            ["Listen", "Play", "Play and change the song"],
            ["Automatic", "Right away", "One loop later"],
        ] {
            let left = s.screen.x - crate::ui::ai::width(s.screen.x);
            let mine = |s: &Stage, name: &str| {
                let mut all = s.controls.iter();
                let mine = all
                    .find(|c| c.0 == Role::RadioButton && c.1 == name && c.2.left() > left - 1.0);
                mine.unwrap_or_else(|| panic!("{name}")).2
            };
            let at = group.map(|name| mine(&s, name));
            assert!(at.iter().all(|r| r.center().y == at[0].center().y));
            assert!(at.iter().all(|r| page(&s).contains_rect(*r)), "{screen:?}");
        }
        // What each means can be read when it is chosen.
        assert!(read(&mut s).1.contains("On a track of their own"));
        s.tap(Role::RadioButton, "Play and change the song");
        assert!(read(&mut s).1.contains("They can edit and mix every track"));
        assert!(read(&mut s).1.contains("Play and Stop"), "of the song");
    }
}

// ---------------------------------------------------------------- the button

#[test]
fn the_number_beside_session_counts_the_guests() {
    let label = |s: &mut Stage| {
        let all = s.read();
        let mut mine = all.iter().filter(|t| t.words.starts_with("Session"));
        mine.next().unwrap().words.clone()
    };
    let mut s = stage("alone", DESIGN);
    assert_eq!(label(&mut s), "Session", "nobody is here yet");
    let mut s = stage("eight", DESIGN);
    assert_eq!(label(&mut s), "Session 7");
    // Whoever has lost the connection keeps their place, so they count.
    let mut players = staged::guests(s.studio(), 2);
    players[0].quality = LinkQuality::Away;
    s.studio().pretend_session(staged::wifi(), vec![], players);
    s.rest(3);
    assert_eq!(label(&mut s), "Session 2");
}

#[test]
fn both_links_have_a_page() {
    let mut s = stage("second", DESIGN);
    assert_eq!(s.ui.session.tab, Tab::Link(LinkKind::Anywhere));
    for kind in invite::KINDS {
        s.tap(Role::RadioButton, invite::name(kind));
        assert_eq!(s.ui.session.tab, Tab::Link(kind));
    }
}
