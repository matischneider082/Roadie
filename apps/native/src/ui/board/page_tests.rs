//! The pedalboard as somebody meets it: whether everything on it can be read, what each word leads to, and what it says
//! when something is not as it should be.

use crate::{
    studio::guitar::{GuitarInput, InputState},
    theme::{self, size},
    ui::{
        frame::by_eye::{inside, Text},
        jam,
        tests::{full_board, Stage},
    },
};
use eframe::egui::{accesskit::Role, vec2, Event, Key, Modifiers, Rect, Shape, Vec2};
use rh_model::*;

const SMALLEST: Vec2 = vec2(1140.0, 660.0);
const LARGE: Vec2 = vec2(1536.0, 864.0);
const SIZES: [Vec2; 5] = [
    SMALLEST,
    vec2(1180.0, 720.0),
    vec2(1366.0, 768.0),
    LARGE,
    vec2(1920.0, 1200.0),
];
/// One of two that differ at the beginning and at the end.
const LONG_INPUT: &str = "Input 2 of the audio interface on the desk (left and right)";
/// What can be exchanged on the board, by the first word that is said about it.
const PLACES: [&str; 10] = [
    "Instrument",
    "Leveller: ",
    "Dirt: ",
    "Amp: ",
    "Mod: ",
    "Cab: ",
    "Mic: ",
    "Motion: ",
    "Echo: ",
    "Space: ",
];

fn stage(name: &str, screen: Vec2) -> Stage {
    let mut s = Stage::new(name);
    s.screen = screen;
    s.ui.state.board = true;
    s.rest(4);
    s
}

fn sound(s: &mut Stage) -> Patch {
    s.studio().view().project.tracks[0].patch.clone()
}

/// Change something about the sound, as a step of its own.
fn change(s: &mut Stage, edit: impl FnOnce(&mut Patch)) {
    let track = s.studio().view().armed.unwrap();
    let mut patch = sound(s);
    edit(&mut patch);
    s.studio().dispatch(Action::SetSound { track, patch });
    s.studio().dispatch(Action::EndGesture);
    s.rest(3);
}

fn put_instrument(s: &mut Stage, name: &str) {
    let all = &s.studio().catalog().instruments;
    let found = all.iter().find(|i| i.name == name);
    let instrument = found.unwrap_or_else(|| panic!("no {name}")).id.clone();
    change(s, |sound| {
        sound.layers.truncate(1);
        sound.layers[0].voice = VoiceParams::Sampled(SampledParams {
            instrument,
            ..SampledParams::default()
        });
    });
}

/// The longest name that can stand in each place.
const LONGEST: [&str; 9] = [
    "Extended-range rock bass",
    "Octave fuzz",
    "Five watt room",
    "Hot rod",
    "2x12 chime combo",
    "Dynamic and ribbon",
    "Auto-pan",
    "Analogue",
    "Shimmer",
];

fn longest(s: &mut Stage) {
    put_instrument(s, LONGEST[0]);
    change(s, |sound| {
        sound.dirt.kind = DirtKind::OctaveFuzz;
        sound.motion = MotionKind::AutoPan;
        let shape = &mut sound.shape;
        (shape.amp, shape.amp_mod) = (AmpKind::SmallStudio, AmpMod::HotRod);
        (shape.cab, shape.mic) = (CabKind::Combo2x12Alnico, MicKind::Blend57121);
        shape.echo_kind = EchoKind::Analog;
        shape.space_kind = SpaceKind::Shimmer;
    });
}

/// From the head of the first unit to the foot of the last one.
fn board(s: &Stage) -> Rect {
    let mut all = s.controls.iter().filter(|c| c.0 == Role::Button);
    let first = all.find(|c| c.1.starts_with("Instrument"));
    let first = first
        .unwrap_or_else(|| panic!("no board: {:?}", s.controls))
        .2;
    let last = s.find(Role::Switch, "Space");
    first.union(last).expand2(vec2(14.0, 2.0))
}

fn on_board(s: &mut Stage) -> Vec<Text> {
    let board = board(s);
    let mut all = s.read();
    all.retain(|t| board.contains(t.place.center()) && !t.words.trim().is_empty());
    all
}

/// Everything there can be read: nothing is cut, covered or too small, and no word stands on another one.
#[track_caller]
fn readable(s: &mut Stage, what: &str) -> String {
    let all = on_board(s);
    let wide = s.screen.x;
    for text in &all {
        assert!(!text.cut && !text.covered, "{wide}, {what}: {text:?}");
        assert!(text.size >= size::SMALL, "{wide}, {what}: {text:?}");
    }
    for (i, one) in all.iter().enumerate() {
        for other in &all[..i] {
            let inner = |text: &Text| text.place.shrink2(vec2(0.0, 3.0));
            assert!(
                !inner(one).intersects(inner(other)),
                "{wide}, {what}: \"{}\" stands on \"{}\"",
                one.words,
                other.words
            );
        }
    }
    let words: Vec<_> = all.iter().map(|t| t.words.as_str()).collect();
    words.join(" | ")
}

/// The names of what stands in each place.
fn kinds(s: &Stage) -> Vec<String> {
    let buttons = s.controls.iter().filter(|c| c.0 == Role::Button);
    let mut all: Vec<_> = buttons
        .filter(|c| PLACES.iter().any(|place| c.1.starts_with(place)))
        .map(|c| (c.2.left() as i32, c.1.split_once(": ").unwrap().1))
        .collect();
    all.sort_unstable();
    all.into_iter().map(|(_, name)| name.into()).collect()
}

/// A song with a sound for it, which takes a strip above the board.
fn pin_a_song(s: &mut Stage) {
    s.ui.play.pretend.songs = vec![SongTone {
        title: "A song with a name of its own".into(),
        artist: "Somebody".into(),
        station: None,
        groove: None,
        parts: vec![StationSound {
            tone: None,
            preset: "flatwound".into(),
            role: StationRole::Bass,
            hint: "Short notes on the low strings".into(),
        }],
    }];
    let studio = s.studio.as_mut().unwrap();
    s.ui.play.pin(studio, "A song with a name of its own");
    s.rest(4);
}

/// Everything that is written in the window.
fn written(s: &mut Stage) -> String {
    inside(&s.read(), Rect::EVERYTHING)
}

/// Letters as a keyboard sends them: a key and what it writes.
fn write(s: &mut Stage, words: &str) {
    for letter in words.chars() {
        let key = Key::from_name(&letter.to_uppercase().to_string()).unwrap();
        for pressed in [true, false] {
            let mut events = vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }];
            if pressed {
                events.push(Event::Text(letter.into()));
            }
            s.frame(events);
        }
    }
    s.rest(4);
}

/// What a menu offers, as one reads it: row by row.
fn items(s: &Stage) -> Vec<String> {
    let all = s.controls.iter().filter(|c| c.0 == Role::MenuItem);
    let mut all: Vec<_> = all.collect();
    all.sort_by_key(|c| (c.2.top() as i32, c.2.left() as i32));
    all.into_iter().map(|c| c.1.clone()).collect()
}

/// With Tab alone.
#[track_caller]
fn reach(s: &mut Stage, name: &str) {
    for _ in 0..140 {
        s.key(Modifiers::NONE, Key::Tab);
        if s.focused() == name {
            return;
        }
    }
    panic!("Tab never comes to {name}");
}

/// The sound is made of the player's own guitar, and its input is in this state.
fn live(s: &mut Stage, state: &str) {
    change(s, |sound| {
        sound.layers.truncate(1);
        sound.layers[0].voice = VoiceParams::Live(LiveParams::default());
    });
    hear(s, GuitarInput::pretend(state).unwrap());
}

fn hear(s: &mut Stage, input: GuitarInput) {
    s.studio().pretend_guitar_input(input);
    s.rest(3);
}

fn open_the_input(s: &mut Stage) {
    let mut all = s.controls.iter();
    let button = all.find(|c| c.0 == Role::Button && c.1.starts_with("Audio input: "));
    let at = button
        .unwrap_or_else(|| panic!("no input: {:?}", s.controls))
        .2;
    s.tap_at(at.center());
    s.rest(20);
}

// ------------------------------------------------------------ what can be read

#[test]
fn every_name_on_the_board_is_whole() {
    for screen in SIZES {
        let mut s = stage(&format!("board names {}", screen.x), screen);
        readable(&mut s, "as it comes");
        full_board(&mut s);
        readable(&mut s, "with every place taken");
        longest(&mut s);
        let words = readable(&mut s, "with the longest names");
        for name in LONGEST {
            assert!(words.contains(name), "{}: no {name}: {words}", screen.x);
        }
    }
}

#[test]
fn every_name_is_whole_beside_a_panel_and_under_a_song() {
    let mut s = stage("board beside roadie", LARGE);
    s.tap(Role::Button, "Roadie");
    readable(&mut s, "beside Roadie");
    longest(&mut s);
    readable(&mut s, "with long names beside Roadie");
    for screen in [SMALLEST, LARGE] {
        let mut s = stage(&format!("board under a song {}", screen.x), screen);
        pin_a_song(&mut s);
        readable(&mut s, "under a song");
        longest(&mut s);
        readable(&mut s, "with long names under a song");
    }
}

/// Otherwise the shortest word shouts.
#[test]
fn whatever_stands_on_the_board_is_written_in_one_size() {
    for screen in [SMALLEST, LARGE] {
        let mut s = stage(&format!("board letters {}", screen.x), screen);
        for fill in [|_: &mut Stage| {}, full_board, longest] {
            fill(&mut s);
            let names = kinds(&s);
            assert!(names.len() >= 8, "{names:?}");
            let all = on_board(&mut s);
            let size = |name: &String| {
                let found = all.iter().find(|t| t.words == *name);
                found
                    .unwrap_or_else(|| panic!("{name} is not whole: {all:#?}"))
                    .size
            };
            let sizes: Vec<f32> = names.iter().map(size).collect();
            assert!(
                sizes.windows(2).all(|pair| pair[0] == pair[1]),
                "{names:?} in {sizes:?}"
            );
        }
    }
}

#[test]
fn the_figure_beside_a_switch_is_its_key() {
    let mut s = stage("board keys", SMALLEST);
    full_board(&mut s);
    let names = ["Leveller", "Dirt", "Amp", "Motion", "Echo", "Space"];
    for (i, name) in names.into_iter().enumerate() {
        let node = s.node(name);
        let key = (i + 1).to_string();
        assert_eq!(node.keyboard_shortcut(), Some(key.as_str()), "{name}");
    }
    // It is drawn as what it is: a key, with an edge around it.
    let board = board(&s);
    let figures = on_board(&mut s);
    let figures: Vec<_> = figures
        .iter()
        .filter(|t| t.words.len() == 1 && "123456".contains(&t.words))
        .collect();
    assert_eq!(figures.len(), 6, "{figures:?}");
    let output = s.drawn(true, vec![]);
    let mut caps = vec![];
    for shape in &output.shapes {
        edges(&shape.shape, &mut caps);
    }
    for figure in figures {
        let middle = figure.place.center();
        let cap = caps
            .iter()
            .find(|r| r.contains(middle) && (16.0..=28.0).contains(&r.height()));
        assert!(cap.is_some_and(|r| board.contains_rect(*r)), "{figure:?}");
    }
}

/// Rectangles of which only the edge is drawn.
fn edges(shape: &Shape, all: &mut Vec<Rect>) {
    match shape {
        Shape::Rect(it) if it.fill.a() == 0 && it.stroke.width > 0.0 => all.push(it.rect),
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| edges(shape, all)),
        _ => {}
    }
}

// ------------------------------------------------------------ the amp and what stands around it

#[test]
fn it_is_said_where_echo_and_space_stand() {
    for screen in [SMALLEST, LARGE] {
        let mut s = stage(&format!("board route {}", screen.x), screen);
        let words = written(&mut s);
        for part in ["Echo and space", "After the amp", "Before the amp"] {
            assert!(words.contains(part), "{}: no {part}: {words}", screen.x);
        }
        assert!(!words.contains("FX"), "{words}");
        assert!(!sound(&mut s).shape.pre_echo);
        let after = s.find(Role::RadioButton, "After the amp");
        s.tap(Role::RadioButton, "Before the amp");
        assert!(sound(&mut s).shape.pre_echo);
        let still = s.find(Role::RadioButton, "After the amp");
        assert_eq!(still, after, "nothing else moves");
        s.tap(Role::Button, "Undo");
        assert!(!sound(&mut s).shape.pre_echo, "a step of its own");
        s.tap(Role::RadioButton, "Sounds");
        assert!(!s.has("After the amp"), "it belongs to the board");
    }
}

#[test]
fn the_way_to_the_next_sound_stays_where_it_is_beside_a_panel() {
    let mut s = stage("board arrows", LARGE);
    s.tap(Role::Button, "Roadie");
    let arrow = s.find(Role::Button, "Next sound");
    let route = s.find(Role::RadioButton, "After the amp");
    assert!(arrow.right() + size::GAP <= route.left(), "{arrow:?}");
    s.tap(Role::RadioButton, "Sounds");
    assert_eq!(s.find(Role::Button, "Next sound"), arrow);
}

#[test]
fn amps_are_grouped_from_clean_to_heavy() {
    for screen in [SMALLEST, LARGE] {
        let mut s = stage(&format!("board amps {}", screen.x), screen);
        full_board(&mut s);
        s.tap(Role::Button, "Amp: Stack");
        s.rest(20);
        let all = s.read();
        let heading = |name: &str| {
            let found = all
                .iter()
                .find(|t| t.words == name && t.size == size::SMALL);
            found
                .unwrap_or_else(|| panic!("no heading {name}"))
                .place
                .center()
                .y
        };
        let names = ["Clean", "On the edge", "Heavy", "Not an amp"];
        let tops = names.map(heading);
        assert!(tops.is_sorted(), "{tops:?}");
        let group = |amp: &str| {
            let y = s.find(Role::MenuItem, amp).center().y;
            tops.iter().filter(|top| **top < y).count()
        };
        assert_eq!(group("No amp"), 0, "it takes the amp away");
        assert_eq!(
            [group("Clean"), group("Glass avenue"), group("Bass")],
            [1; 3]
        );
        assert_eq!([group("Tweed"), group("Amber hall")], [2; 2]);
        assert_eq!([group("Stack"), group("Low sun")], [3; 2]);
        assert_eq!([group("Tape"), group("Radio")], [4; 2]);
        s.pick("Tape");
        assert_eq!(sound(&mut s).shape.amp, AmpKind::Tape);
    }
}

#[test]
fn a_microphone_that_is_not_used_says_why() {
    let mut s = stage("board microphone", SMALLEST);
    for (amp, cab, why) in [
        (AmpKind::Tweed, CabKind::Direct, "Not used with Direct"),
        (AmpKind::None, CabKind::Matched, "Not used without an amp"),
        (
            AmpKind::Acoustic,
            CabKind::Matched,
            "Not used with this amp",
        ),
    ] {
        change(&mut s, |sound| {
            (sound.shape.amp, sound.shape.cab) = (amp, cab);
        });
        let words = readable(&mut s, why);
        assert!(words.contains(why), "{words}");
        let said = s.said("Mic: ");
        let about = said.description().unwrap_or_default();
        assert!(about.contains(why), "{:?}: {about}", said.label());
    }
    change(&mut s, |sound| {
        (sound.shape.amp, sound.shape.cab) = (AmpKind::Tweed, CabKind::Matched);
    });
    let words = readable(&mut s, "in use");
    assert!(
        words.contains("Close dynamic") && !words.contains("Not used"),
        "{words}"
    );
}

// ------------------------------------------------------------ menus without a mouse

#[test]
fn an_instrument_is_found_by_typing_its_name() {
    let mut s = stage("board find", SMALLEST);
    let head = |s: &Stage| {
        let mut all = s.controls.iter().filter(|c| c.0 == Role::Button);
        let found = all.find(|c| c.1.starts_with("Instrument"));
        let found = found.unwrap_or_else(|| panic!("no instrument: {:?}", s.controls));
        // "Instrument, with soft piano: Alto sax".
        let (_, name) = found.1.split_once(": ").unwrap();
        (name.to_string(), found.2.center())
    };
    let open = |s: &mut Stage| {
        let at = head(s).1;
        s.tap_at(at);
        s.rest(4);
    };
    let before = head(&s).0;
    open(&mut s);
    let all = items(&s);
    assert!(all.len() > 25, "{all:?}");
    let how = written(&mut s);
    assert!(how.contains("Type a name"), "nobody would know: {how}");
    // Two of these letters are shortcuts, and here they are letters.
    write(&mut s, "rock");
    assert_eq!(s.state(), TransportState::Stopped, "R does not record");
    let found = items(&s);
    assert!(!found.is_empty() && found.len() < all.len(), "{found:?}");
    for name in &found {
        assert!(name.to_lowercase().contains("rock"), "{found:?}");
    }
    assert_eq!(s.focused(), found[0], "Enter would take it");
    assert!(written(&mut s).contains("rock"), "what was typed is seen");
    for _ in 0..4 {
        s.key(Modifiers::NONE, Key::Backspace);
    }
    assert_eq!(items(&s), all);
    write(&mut s, "sax");
    let sax = items(&s)[0].clone();
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(items(&s), Vec::<String>::new(), "it is done");
    assert_eq!(head(&s).0, sax);

    open(&mut s);
    assert_eq!(items(&s), all, "the next one begins anew");
    write(&mut s, "qqq");
    let words = written(&mut s);
    assert!(words.contains("No instrument is called that"), "{words}");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(head(&s).0, sax, "{before} or not");
    assert_eq!(s.state(), TransportState::Stopped);
}

#[test]
fn a_name_of_two_words_can_be_typed() {
    let mut s = stage("board find two", LARGE);
    let mut all = s.controls.iter().filter(|c| c.0 == Role::Button);
    let at = all.find(|c| c.1.starts_with("Instrument")).unwrap().2;
    s.tap_at(at.center());
    write(&mut s, "synth");
    s.frame(vec![
        Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" ".into()),
    ]);
    s.rest(2);
    write(&mut s, "pad");
    assert_eq!(items(&s), ["Synth pad"], "the space takes nothing yet");
    assert_eq!(s.state(), TransportState::Stopped, "nor does it play");
}

#[test]
fn kinds_are_tried_one_after_the_other_while_the_menu_stays() {
    let mut s = stage("board try", LARGE);
    change(&mut s, |sound| {
        sound.shape.amp = AmpKind::Tweed;
        sound.shape.cab = CabKind::Combo1x12Tweed;
    });
    let words = written(&mut s);
    assert!(!words.contains("Space tries"), "there is no menu: {words}");
    reach(&mut s, "Cab: 1x12 open tweed");
    s.key(Modifiers::NONE, Key::Enter);
    s.rest(4);
    assert_eq!(
        s.focused(),
        "1x12 open tweed",
        "it begins at the current one"
    );
    let how = written(&mut s);
    let words = "Space tries one, Enter takes it.";
    assert!(how.contains(words), "nobody would know: {how}");
    assert!(s.has(words), "nor would somebody who cannot see it");
    let mut tried = vec![];
    for _ in 0..2 {
        s.key(Modifiers::NONE, Key::ArrowDown);
        let name = s.focused();
        s.key(Modifiers::NONE, Key::Space);
        assert!(s.has(&format!("Cab: {name}")), "{name} is not heard");
        assert!(items(&s).contains(&name), "{name}: the menu is gone");
        assert_eq!(s.focused(), name, "and goes on from there");
        tried.push(name);
    }
    assert_ne!(tried[0], tried[1]);
    s.key(Modifiers::NONE, Key::ArrowUp);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(items(&s), Vec::<String>::new(), "Enter is the answer");
    assert!(s.has(&format!("Cab: {}", tried[0])), "{:?}", s.controls);
    s.tap(Role::Button, "Undo");
    assert!(s.has(&format!("Cab: {}", tried[1])), "each is one step");
}

/// The place of the empty kind may not appear under somebody's hands.
#[test]
fn an_empty_place_is_filled_by_trying_as_well() {
    let mut s = stage("board try dirt", LARGE);
    change(&mut s, |sound| sound.dirt.kind = DirtKind::None);
    reach(&mut s, "Add dirt");
    s.key(Modifiers::NONE, Key::Enter);
    s.rest(4);
    let all = items(&s);
    for _ in 0..20 {
        if all.contains(&s.focused()) {
            break;
        }
        s.key(Modifiers::NONE, Key::Tab);
    }
    let first = s.focused();
    s.key(Modifiers::NONE, Key::Space);
    assert_ne!(sound(&mut s).dirt.kind, DirtKind::None);
    assert_eq!(items(&s), all, "the same list as before");
    assert_eq!(s.focused(), first);
    s.key(Modifiers::NONE, Key::Escape);
    assert!(s.has(&format!("Dirt: {first}")), "{:?}", s.controls);
}

// ------------------------------------------------------------ one's own guitar

#[test]
fn trouble_at_the_input_says_what_to_do_and_looks_like_trouble() {
    for screen in [SMALLEST, LARGE] {
        let mut s = stage(&format!("board trouble {}", screen.x), screen);
        live(&mut s, "listening");
        readable(&mut s, "listening");
        let all = on_board(&mut s);
        let name = all.iter().find(|t| t.words.starts_with("Line"));
        let usual = name.unwrap_or_else(|| panic!("no name: {all:#?}")).ink;
        for (state, first, next, whole) in [
            (
                "too-loud",
                "Too loud",
                "Turn the gain down",
                "Too loud. Turn the gain on your audio interface down.",
            ),
            (
                "silent",
                "Nothing arrives",
                "Check the cable",
                "Nothing arrives. Check the cable and the volume of your guitar.",
            ),
            (
                "blocked",
                "No input",
                "Tap to see why",
                "Its audio input does not work. Tap it below to see why.",
            ),
        ] {
            hear(&mut s, GuitarInput::pretend(state).unwrap());
            let words = readable(&mut s, state);
            assert!(words.contains(first) && words.contains(next), "{words}");
            let all = s.read();
            let text = |words: &str| {
                let found = all.iter().find(|t| t.words == words);
                found.unwrap_or_else(|| panic!("{}: no \"{words}\"", screen.x))
            };
            assert_ne!(text(first).ink, usual, "it looks like any name");
            assert_eq!(text(whole).ink, theme::IVORY);
        }
        hear(&mut s, GuitarInput::pretend("listening").unwrap());
        let words = written(&mut s);
        assert!(!words.contains("Nothing arrives"), "{words}");
    }
}

#[test]
fn it_is_said_what_a_tap_on_the_input_does() {
    let mut s = stage("board input off", SMALLEST);
    live(&mut s, "off");
    let words = readable(&mut s, "off");
    assert!(
        words.contains("Input is off") && words.contains("Tap to set it up"),
        "{words}"
    );
    open_the_input(&mut s);
    assert!(s.has("Listen to your guitar") && !s.studio().guitar_input().on);
}

#[test]
fn the_name_of_an_input_keeps_both_of_its_ends() {
    for screen in [SMALLEST, LARGE] {
        let mut s = stage(&format!("board input name {}", screen.x), screen);
        live(&mut s, "listening");
        let mut input = GuitarInput::pretend("listening").unwrap();
        input.state = InputState::Listening {
            name: LONG_INPUT.into(),
            delay_ms: 9.0,
            silent: None,
        };
        hear(&mut s, input);
        let words = readable(&mut s, "a long name");
        let mut all = words.split(" | ");
        let name = all.find(|t| t.contains('…')).unwrap_or_default();
        assert!(
            name.starts_with("Input 2") && name.ends_with(')'),
            "{}: \"{name}\" in {words}",
            screen.x
        );
        assert!(s.has(&format!("Audio input: {LONG_INPUT}")), "said whole");
    }
}

#[test]
fn the_level_of_the_input_is_not_called_like_that_of_the_amp() {
    let mut s = stage("board input knob", LARGE);
    live(&mut s, "listening");
    let all = on_board(&mut s);
    let count = |words: &str| all.iter().filter(|t| t.words == words).count();
    assert_eq!((count("Input"), count("Gain")), (1, 1), "{all:#?}");
    assert!(s.has("Input gain") && s.has("Gain"));
}

#[test]
fn it_is_said_that_guests_do_not_hear_the_real_guitar() {
    const WORDS: &str = "Guests do not hear your real guitar. Only notes are sent.";
    let mut s = stage("board guests", LARGE);
    live(&mut s, "listening");
    open_the_input(&mut s);
    assert!(!written(&mut s).contains("Guests"), "there are none");
    s.key(Modifiers::NONE, Key::Escape);
    let studio = s.studio.as_mut().unwrap();
    jam::pretend(studio, &mut s.ui.session, &mut s.ui.pretend.links, "people");
    s.rest(4);
    open_the_input(&mut s);
    let words = written(&mut s);
    assert!(words.contains(WORDS), "{words}");
}

#[test]
fn a_switch_shows_no_figure_while_letters_play_notes() {
    let mut s = stage("board letters", LARGE);
    full_board(&mut s);
    assert_eq!(s.node("Dirt").keyboard_shortcut(), Some("2"));
    // The keys come into sight, and the letters play them.
    s.key(Modifiers::NONE, Key::N);
    s.rest(3);
    let before = sound(&mut s);
    s.key(Modifiers::NONE, Key::Num2);
    assert_eq!(sound(&mut s), before);
    assert_eq!(s.node("Dirt").keyboard_shortcut(), None);
}
