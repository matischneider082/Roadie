//! The sheet as a player meets it: what can be read there, what a finger does, and what the keys reach.

use super::{Tab, WIDTH};
use crate::{
    studio::guitar::{GuitarInput, STATES},
    theme,
    ui::{
        frame::by_eye::{inside, Text},
        tests::Stage,
        OpenSheet,
    },
};
use eframe::egui::{accesskit::Role, pos2, vec2, Color32, Key, Modifiers, Rect, Vec2};
use rh_model::*;

const SMALLEST: Vec2 = vec2(1140.0, 660.0);
const SCREENS: [Vec2; 2] = [SMALLEST, vec2(1536.0, 864.0)];
/// High enough for all of a page, however long that is.
const ENDLESS: Vec2 = vec2(1140.0, 3000.0);

const SET_UP: &str = "Set up an ordinary electric guitar";

fn sheet(name: &str, screen: Vec2, tab: Tab) -> Stage {
    let mut s = Stage::new(&format!("guitar-{name}-{}-{}", screen.x, screen.y));
    s.screen = screen;
    s.ui.guitar.tab = tab;
    s.ui.state.sheet = Some(OpenSheet::Guitar);
    s.rest(3);
    s.wait(1.0);
    s
}

fn window(s: &Stage) -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), s.screen)
}

/// What stands on the sheet and is not hidden by anything on top of it.
fn read(s: &mut Stage) -> Vec<Text> {
    let left = s.screen.x - WIDTH;
    let all = s.read().into_iter();
    all.filter(|t| t.place.left() > left && !t.covered)
        .collect()
}

/// The line that says just this, or else the first one that begins like it.
#[track_caller]
fn said<'a>(all: &'a [Text], begins: &str) -> &'a Text {
    let whole = all.iter().find(|t| t.words == begins);
    let line = whole.or_else(|| all.iter().find(|t| t.words.starts_with(begins)));
    line.unwrap_or_else(|| panic!("nowhere it says {begins:?}: {:#?}", words(all)))
}

fn words(all: &[Text]) -> Vec<&str> {
    all.iter().map(|t| t.words.as_str()).collect()
}

/// How well something can be read, as the guidelines for the web count it.
fn contrast(ink: Color32, ground: Color32) -> f32 {
    let light = |c: Color32| {
        let part = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b()) + 0.05
    };
    let (a, b) = (light(ink), light(ground));
    a.max(b) / a.min(b)
}

fn input(s: &mut Stage) -> InputConfig {
    s.studio().view().input
}

/// Turn the wheel until a finger can reach this button.
fn scroll_to(s: &mut Stage, name: &str) {
    for _ in 0..20 {
        if s.find(Role::Button, name).bottom() < s.screen.y - 16.0 {
            return;
        }
        s.roll(pos2(s.screen.x - 300.0, s.screen.y - 100.0), -120.0);
    }
    panic!("{name} never comes into sight");
}

fn set(s: &mut Stage, change: impl FnOnce(&mut InputConfig)) {
    let mut config = input(s);
    change(&mut config);
    s.studio().dispatch(Action::SetInput { config });
    // The engine tells now and then how it goes.
    s.rest(6);
}

// ---------------------------------------------------------------- an ordinary electric guitar

/// Whoever owns one reads that nothing is connected, and has to find the way from here.
#[test]
fn an_ordinary_electric_guitar_is_named_on_the_first_page() {
    for screen in SCREENS {
        let mut s = sheet("ordinary", screen, Tab::Guitar);
        let all = read(&mut s);
        let title = said(&all, "An ordinary electric guitar");
        assert!(!title.cut && title.size >= 20.0, "{title:?}");
        let about = said(&all, "Plug it into your audio interface");
        assert!(!about.cut, "{about:?}");
        // A take that is not there afterwards cannot be played again.
        assert!(about.words.contains("not recorded"), "{about:?}");
        assert!(title.place.bottom() <= about.place.top() + 4.0);
        let button = s.find(Role::Button, SET_UP);
        assert!(window(&s).contains_rect(button), "{screen:?}: {button:?}");
        assert!(button.center().y - title.place.center().y < 60.0);
    }
}

#[test]
fn a_guitar_gets_a_track_of_its_own_and_nobody_listens_yet() {
    for screen in SCREENS {
        let mut s = sheet("set-up", screen, Tab::Guitar);
        let before = s.studio().view().project.clone();
        s.tap(Role::Button, SET_UP);
        let now = s.studio().view().project.clone();
        let old = before.tracks.len();
        assert_eq!(now.tracks.len(), old + 1);
        assert_eq!(now.tracks[..old], before.tracks[..], "nothing else changes");
        let mine = &now.tracks[old];
        assert_eq!(mine.name, "Your guitar");
        assert_eq!(mine.patch.layers.len(), 1);
        assert!(matches!(mine.patch.layers[0].voice, VoiceParams::Live(_)));
        assert_ne!(mine.patch.shape.amp, AmpKind::None, "it needs an amplifier");
        assert_eq!(s.studio().view().armed, Some(mine.id));
        // The switch is there, and the player's to use.
        assert!(!s.studio().guitar_input().on);
        let switch = s.find(Role::Switch, "Listen to your guitar");
        assert!(window(&s).contains_rect(switch), "{screen:?}: {switch:?}");
        s.tap(Role::Switch, "Listen to your guitar");
        assert!(s.studio().guitar_input().on);
        s.key(Modifiers::NONE, Key::Escape);
        assert!(!s.has("Listen to your guitar"));
        assert_eq!(s.ui.state.sheet, Some(OpenSheet::Guitar));

        // It is there already, wherever one played in the meantime.
        let other = before.tracks[0].id;
        s.studio().dispatch(Action::ArmTrack { track: other });
        s.rest(2);
        s.tap(Role::Button, SET_UP);
        assert_eq!(s.studio().view().armed, Some(mine.id));
        assert_eq!(s.studio().view().project.tracks.len(), old + 1);
        s.key(Modifiers::NONE, Key::Escape);
        s.tap(Role::Button, "Audio input of your guitar");
        s.find(Role::Switch, "Listen to your guitar");
        assert_eq!(s.studio().view().project.tracks.len(), old + 1);
    }
}

/// The button is called something else afterwards, and is still the place where the keys were.
#[test]
fn the_keys_come_back_from_the_list_of_audio_inputs() {
    let mut s = sheet("set-up-by-key", SMALLEST, Tab::Guitar);
    for _ in 0..12 {
        if s.focused() == SET_UP {
            break;
        }
        s.key(Modifiers::NONE, Key::Tab);
    }
    assert_eq!(s.focused(), SET_UP);
    s.key(Modifiers::NONE, Key::Enter);
    s.rest(4);
    assert_eq!(s.focused(), "Listen to your guitar");
    s.key(Modifiers::NONE, Key::Escape);
    s.rest(4);
    assert_eq!(s.focused(), "Audio input of your guitar");
}

#[test]
fn a_full_song_says_why_there_is_no_room_for_a_guitar() {
    let mut s = sheet("full", SMALLEST, Tab::Guitar);
    while s.studio().view().project.tracks.len() < MAX_TRACKS {
        let preset = s.studio().catalog().patches[0].id.clone();
        s.studio().dispatch(Action::AddTrack { preset });
    }
    s.rest(2);
    let all = read(&mut s);
    let why = said(&all, "It needs a track of its own");
    assert!(!why.cut && why.words.contains("Delete one"), "{why:?}");
    s.tap(Role::Button, SET_UP);
    assert!(!s.has("Listen to your guitar"));
    assert_eq!(s.studio().view().project.tracks.len(), MAX_TRACKS);
}

/// The same sentence as on the pedalboard, where the switch is as well.
#[test]
fn what_the_audio_input_does_is_told_beside_its_button() {
    for state in STATES {
        let mut s = sheet(state, SMALLEST, Tab::Guitar);
        s.tap(Role::Button, SET_UP);
        s.key(Modifiers::NONE, Key::Escape);
        let shown = GuitarInput::pretend(state).unwrap();
        s.studio().pretend_guitar_input(shown.clone());
        s.rest(3);
        let all = read(&mut s);
        assert!(!said(&all, "Your guitar").cut);
        let line = said(&all, &shown.sentence().unwrap());
        assert!(!line.cut, "{state}: {line:?}");
        assert!(all
            .iter()
            .all(|t| t == line || !t.place.shrink(1.0).intersects(line.place)));
    }
}

// ---------------------------------------------------------------- controllers

/// To compare the positions nobody has to change the setting three times.
#[test]
fn each_position_of_the_mode_switch_says_what_it_is() {
    for screen in SCREENS {
        let mut s = sheet("modes", screen, Tab::Guitar);
        let all = read(&mut s);
        for (numeral, name) in [
            ("I", "All on one channel"),
            ("II", "One channel per string"),
            ("III", "One channel per note (MPE)"),
        ] {
            let (text, sign) = (said(&all, name), said(&all, numeral));
            assert!(!text.cut && text.size >= 15.0, "{screen:?}: {text:?}");
            let across = text.place.center().x - sign.place.center().x;
            assert!(across.abs() < 2.0 && text.place.top() > sign.place.top());
            assert_eq!(s.described(&format!("Mode {numeral}")), name);
        }
    }
}

/// Whoever has just plugged something in wants to know whether it was looked for.
#[test]
fn a_search_for_controllers_that_found_none_says_so() {
    let mut s = sheet("none", SMALLEST, Tab::Guitar);
    s.tap(Role::Button, "Choose input");
    s.wait(1.0);
    let all = read(&mut s);
    assert!(!said(&all, "Nothing found").cut);
    assert!(!said(&all, "Check the cable, and that the device is switched on").cut);
    s.tap(Role::MenuItem, "Nothing found");
    assert!(s.has("Nothing found"), "there is nothing to choose");
}

/// A keyboard has no strings, no tuning and no frets.
#[test]
fn a_keyboard_is_not_shown_as_a_guitar() {
    let mut s = sheet("keyboard", ENDLESS, Tab::Guitar);
    s.ui.pretend.plugged = Some("Stage piano");
    s.rest(3);
    // Nothing tells yet what it is.
    let all = read(&mut s);
    assert!(said(&all, "Stage piano is connected").size > 20.0);
    said(&all, "Play a note to see that it arrives");
    assert!(!s.has("Strings of your guitar") && !s.has("Keys that are held"));

    set(&mut s, |c| c.mode = ModeSetting::Single);
    s.find(Role::Image, "Keys that are held");
    assert!(!s.has("Strings of your guitar"));
    for key in [60, 64, 67] {
        s.rig.engine.midi(&[0x90, key, 90]);
    }
    s.rest(4);
    let all = read(&mut s);
    let page = inside(&all, window(&s));
    assert!(page.contains("C4 E4 G4"), "{page}");
    assert!(!page.contains("fret"), "{page}");

    s.tap(Role::RadioButton, "Tuning and feel");
    let all = read(&mut s);
    let top = |what: &str| said(&all, what).place.top();
    assert!(top("Transpose") < top("Feel") && top("Feel") < top("Tuning"));
    s.tap(Role::Button, "If something sounds wrong");
    said(&read(&mut s), "Bend range");
    assert!(!s.has("High string first") && !s.has("First channel"));

    s.tap(Role::RadioButton, "Hands-free");
    assert!(!s.has("Use the two lowest strings as a remote"));
    assert!(s.has("Learn: Record"));
}

#[test]
fn a_guitar_is_known_by_its_name_or_by_its_notes() {
    let mut s = sheet("kinds", ENDLESS, Tab::Guitar);
    for (name, mode) in [
        ("Stage piano", ModeSetting::Multi),
        ("Wireless MIDI Guitar", ModeSetting::Single),
    ] {
        s.ui.pretend.plugged = Some(name);
        set(&mut s, |c| c.mode = mode);
        s.find(Role::Image, "Strings of your guitar");
        assert!(!s.has("Keys that are held"), "{name}");
    }
}

// ---------------------------------------------------------------- finding one's way

#[test]
fn the_tabs_stay_where_they_are_while_a_page_scrolls() {
    for screen in SCREENS {
        for tab in [Tab::Playing, Tab::HandsFree] {
            let mut s = sheet(&format!("tabs-{tab:?}"), screen, tab);
            let tabs = [
                "Connection",
                "Tuning and feel",
                "Hands-free",
                "Sound output",
            ];
            let at = |s: &Stage| tabs.map(|name| s.find(Role::RadioButton, name));
            let before = at(&s);
            let place = |s: &mut Stage| {
                let all = read(s);
                let mut below = all.iter().filter(|t| !tabs.contains(&t.words.as_str()));
                below.find(|t| t.place.top() > 140.0).unwrap().place.top()
            };
            let first = place(&mut s);
            s.roll(pos2(screen.x - 300.0, screen.y - 200.0), -300.0);
            assert_eq!(at(&s), before, "{screen:?}, {tab:?}");
            // Nothing shines through them.
            let row = before[0].union(before[3]);
            for text in read(&mut s) {
                let own = tabs.contains(&text.words.as_str());
                let through = text.seen.is_positive() && text.seen.intersects(row.shrink(2.0));
                assert!(own || !through, "{screen:?}, {tab:?}: {text:?}");
            }
            s.tap(Role::RadioButton, "Sound output");
            s.tap(
                Role::RadioButton,
                tabs[1 + usize::from(tab == Tab::HandsFree)],
            );
            assert_eq!(place(&mut s), first, "a page begins at its beginning");
        }
    }
}

/// The keys go down the page and up again, and nothing they reach is hidden below the tabs.
#[test]
fn what_the_keys_reach_is_in_sight_below_the_tabs() {
    let mut s = sheet("keys", SMALLEST, Tab::Playing);
    let tabs = s.find(Role::RadioButton, "Hands-free");
    for (key, steps) in [(Modifiers::NONE, 40), (Modifiers::SHIFT, 40)] {
        for _ in 0..steps {
            s.key(key, Key::Tab);
            s.rest(40);
            let Some(id) = s.ctx.memory(|m| m.focused()) else {
                continue;
            };
            let it = s.ctx.read_response(id).unwrap();
            let (all, seen) = (it.rect, it.interact_rect);
            assert!(seen.height() >= all.height() - 0.5, "{:?}", s.focused());
            let own = (all.top() - tabs.top()).abs() < 1.0 || all.bottom() < tabs.top() + 1.0;
            assert!(own || all.top() >= tabs.bottom(), "{:?}", s.focused());
        }
    }
}

// ---------------------------------------------------------------- tuning and feel

/// The first ones change from song to song, the last ones once in the life of a guitar.
#[test]
fn what_is_set_once_in_a_guitars_life_is_folded_away() {
    let mut s = sheet("fold", ENDLESS, Tab::Playing);
    let once = ["Bend range", "String order", "First channel"];
    let all = read(&mut s);
    for name in ["Tuning", "Transpose", "Clean-up", "Feel"] {
        said(&all, name);
    }
    assert!(once.iter().all(|name| !words(&all).contains(name)));
    s.tap(Role::Button, "If something sounds wrong");
    let all = read(&mut s);
    for name in once {
        assert!(!said(&all, name).cut);
    }
    // Each says by which sign one notices that it is needed, before anything has been chosen.
    said(&all, "In semitones. Change it if bends sound out of tune");
    assert!(words(&all)
        .iter()
        .any(|w| w.contains("if notes show up on the wrong strings")));
    assert!(words(&all)
        .iter()
        .any(|w| w.contains("strings stay silent")));
    assert!(!words(&all).iter().any(|w| w.contains("modes I and II")));
    s.tap(Role::Button, "If something sounds wrong");
    assert!(!words(&read(&mut s)).contains(&"Bend range"));
    // What was changed there is not hidden from whoever comes back.
    set(&mut s, |c| c.first_channel = 2);
    s.tap(Role::Button, "Close");
    s.ui.state.sheet = Some(OpenSheet::Guitar);
    s.rest(3);
    said(&read(&mut s), "First channel");
}

/// No capo makes a guitar sound lower.
#[test]
fn a_fret_is_named_only_where_a_capo_can_be() {
    let mut s = sheet("transpose", SMALLEST, Tab::Playing);
    for (value, shown, about) in [
        (0, "0", "In semitones. Raise it to play as if with a capo."),
        (2, "+2", "Sounds like a capo on fret 2."),
        (-1, "\u{2212}1", "Everything sounds 1 semitone lower."),
        (-3, "\u{2212}3", "Everything sounds 3 semitones lower."),
    ] {
        set(&mut s, |c| c.transpose = value);
        let all = read(&mut s);
        assert!(words(&all).contains(&shown), "{:?}", words(&all));
        assert!(!said(&all, about).cut);
    }
}

#[test]
fn there_is_a_way_back_to_the_usual_settings_and_back_again() {
    const BACK: &str = "Back to the usual settings";
    const AGAIN: &str = "Put my settings back";
    let mut s = sheet("usual", ENDLESS, Tab::Playing);
    assert!(!s.has(BACK) && !s.has(AGAIN), "nothing was changed");
    // What stands on other pages is not meant.
    set(&mut s, |c| {
        (c.mode, c.fret_remote) = (ModeSetting::Mpe, true);
    });
    assert!(!s.has(BACK));
    s.tap(Role::RadioButton, "Drop D");
    s.tap(Role::Button, "Capo, more");
    s.tap(Role::RadioButton, "Firm");
    let mine = input(&mut s);
    said(&read(&mut s), "Changed: Tuning, Transpose and Feel.");
    s.tap(Role::Button, BACK);
    let usual = InputConfig {
        mode: ModeSetting::Mpe,
        fret_remote: true,
        ..InputConfig::default()
    };
    assert_eq!(input(&mut s), usual);
    assert!(!s.has(BACK));
    s.tap(Role::Button, AGAIN);
    assert_eq!(input(&mut s), mine);
    s.tap(Role::Button, BACK);
    s.tap(Role::Button, "Close");
    s.ui.state.sheet = Some(OpenSheet::Guitar);
    s.rest(3);
    assert!(!s.has(BACK) && !s.has(AGAIN), "it was for this visit");
}

// ---------------------------------------------------------------- hands-free

/// One reads it before switching it on, to decide and to learn it.
#[test]
fn what_each_fret_does_can_be_read_while_that_is_off() {
    let mut s = sheet("frets", ENDLESS, Tab::HandsFree);
    let all = read(&mut s);
    let neck = said(&all, "Pedals and knobs").place.top();
    for name in ["15", "20", "Capture", "Record", "Leveller", "Space"] {
        let text = said(&all, name);
        assert!(text.place.top() < neck);
        let contrast = contrast(text.ink, theme::GROUND);
        assert!(contrast >= 4.5, "{name}: {contrast}");
    }
}

/// Every word stands below its fret and by itself, and the smallest window shows that the page goes on.
#[test]
fn below_the_frets_the_commands_begin_in_every_window() {
    for screen in SCREENS {
        let mut s = sheet("below", screen, Tab::HandsFree);
        let all = read(&mut s);
        let said = |name: &str| said(&all, name).place;
        let (from, to) = (said("15").bottom(), said("Pedals and knobs").top());
        let here = |t: &&Text| t.place.top() >= from && t.place.bottom() <= to;
        let words: Vec<_> = all.iter().filter(here).collect();
        assert_eq!(words.len(), 12, "{words:?}");
        for (i, one) in words.iter().enumerate() {
            assert_eq!(one.lines, 1, "{one:?}");
            let near = one.place.expand2(vec2(8.0, 0.0));
            let mut others = words[i + 1..].iter();
            assert!(others.all(|t| !t.place.intersects(near)), "{one:?}");
        }
        let first = s.find(Role::Button, "Learn: Record");
        assert!(first.bottom() <= screen.y, "{screen:?}: {first:?}");
    }
}

#[test]
fn the_commands_stand_under_what_they_are_about() {
    let mut s = sheet("commands", ENDLESS, Tab::HandsFree);
    let all = read(&mut s);
    // In Play, Learn is a place for practising.
    assert!(!words(&all).iter().any(|w| w.starts_with("Learn")));
    let from = said(&all, "Pedals and knobs").place.top();
    let below = |name: &str| {
        let mut here = all.iter().filter(|t| t.place.top() > from);
        let found = here.find(|t| t.words == name);
        found.unwrap_or_else(|| panic!("no {name}")).place.top()
    };
    let order = [
        ("Song", ["Record", "Play or stop", "Tuner", "Click"]),
        (
            "Sounds and tracks",
            ["Next sound", "Previous sound", "Next track", "Track volume"],
        ),
        (
            "Pedalboard",
            [
                "Leveller on or off",
                "Dirt on or off",
                "Echo on or off",
                "Space on or off",
            ],
        ),
        (
            "Sliders",
            [
                "Tone slider",
                "Drive slider",
                "Echo slider",
                "Sustain slider",
            ],
        ),
    ];
    let mut last = from;
    for (heading, commands) in order {
        assert!(below(heading) > last, "{heading}");
        last = below(heading);
        for name in commands {
            assert!(below(name) >= last, "{name} under {heading}");
            last = below(name);
        }
    }
    let buttons = s.controls.iter().filter(|c| c.1.starts_with("Learn: "));
    let all: Vec<_> = buttons.collect();
    assert_eq!(all.len(), 25);
    assert!(all
        .iter()
        .all(|c| c.2.width() >= 47.9 && c.2.height() >= 47.9));
}

/// What a player has arranged under Layout is not sorted again.
#[test]
fn an_order_of_ones_own_is_kept() {
    let mut s = sheet("own-order", ENDLESS, Tab::HandsFree);
    let mut own = s.studio().workspace();
    own.midi.reverse();
    s.studio().place_workspace(own);
    s.rest(3);
    let all = read(&mut s);
    assert!(!words(&all).contains(&"Sliders"));
    let place = |name: &str| s.find(Role::Button, name).top();
    assert!(place("Learn: Space on or off") < place("Learn: Record"));
}

#[test]
fn learning_a_pedal_says_what_it_waits_for() {
    for screen in SCREENS {
        let mut s = sheet("learning", screen, Tab::HandsFree);
        s.tap(Role::RadioButton, "Tuning and feel");
        s.tap(Role::RadioButton, "Hands-free");
        scroll_to(&mut s, "Learn: Record");
        s.tap(Role::Button, "Learn: Record");
        assert_eq!(s.studio().view().learning, Some(RemoteCommand::Record));
        let line = |s: &mut Stage, begins: &str| {
            let all = read(s);
            let text = said(&all, begins);
            assert!(!text.cut, "{screen:?}: {text:?}");
        };
        line(&mut s, "Connect a controller first");
        s.ui.pretend.guitar = true;
        s.rest(2);
        line(&mut s, "Press the pedal or turn the knob for Record now.");
        s.wait(8.0);
        line(&mut s, "Press the pedal or turn the knob for Record now.");
        s.wait(3.0);
        line(
            &mut s,
            "Nothing has arrived. Pads that send notes cannot be used here.",
        );
        let cancel = s.find(Role::Button, "Cancel");
        assert!(window(&s).contains_rect(cancel), "{screen:?}: {cancel:?}");
        s.tap(Role::Button, "Cancel");
        assert_eq!(s.studio().view().learning, None);
        assert!(!s.has("Cancel"));
        // Another one begins to wait anew.
        scroll_to(&mut s, "Learn: Undo");
        s.tap(Role::Button, "Learn: Undo");
        line(&mut s, "Press the pedal or turn the knob for Undo now.");
        s.rig.engine.midi(&[0xB0, 80, 127]);
        s.rest(4);
        line(&mut s, "Control 80, channel 1");
        assert!(s.has("Forget the control for Undo") && !s.has("Cancel"));
    }
}

// ---------------------------------------------------------------- sound output

#[test]
fn a_few_notes_tell_whether_the_sound_comes_out() {
    let mut s = sheet("hear", SMALLEST, Tab::Sound);
    s.ui.pretend.sound = true;
    s.rest(3);
    s.tap(Role::Button, "Play a note");
    assert!(s.studio().demo_is_playing());
    // With a sound that is made of real strings, there is nothing to play.
    s.studio().stop_demo();
    s.ui.guitar.tab = Tab::Guitar;
    s.rest(2);
    s.tap(Role::Button, SET_UP);
    s.key(Modifiers::NONE, Key::Escape);
    s.ui.guitar.tab = Tab::Sound;
    s.rest(2);
    assert!(!s.has("Play a note"));
}

#[test]
fn gaps_in_the_sound_come_with_what_helps() {
    const LIGHTER: &str = "Close other programs, or choose lighter sounds on the other tracks.";
    for screen in SCREENS {
        let mut s = sheet("gaps", screen, Tab::Sound);
        s.ui.pretend.sound = true;
        s.rest(3);
        let all = read(&mut s);
        assert!(!words(&all).contains(&LIGHTER), "there are none");
        s.ui.pretend.gaps = 7;
        s.rest(3);
        assert!(!said(&read(&mut s), LIGHTER).cut);
        s.studio().set_fast_response(true);
        s.rest(3);
        let all = read(&mut s);
        assert!(!said(&all, "Switch Fast response off").cut);
        assert!(!words(&all).contains(&LIGHTER));
    }
}

/// Where a system has an address for that page. Elsewhere the sentence says where it is.
#[test]
fn the_systems_own_settings_are_a_tap_away() {
    let mut s = sheet("settings", SMALLEST, Tab::Sound);
    s.ui.pretend.sound = true;
    s.rest(3);
    let there = cfg!(any(windows, target_os = "macos"));
    assert_eq!(s.has("Open the sound settings"), there);
    let all = read(&mut s);
    assert!(!said(&all, "To use another device").cut);
    assert!(all.iter().all(|t| !t.cut), "{all:#?}");
}
