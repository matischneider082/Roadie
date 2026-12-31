//! The mixer for whoever mixes: what fingers, a mouse, the keys and a screen reader find on it.

use crate::ui::{frame::by_eye::Text, jam::pretend_knock, mix::level, tests::Stage};
use eframe::egui::{
    accesskit::{self, Node, Role, Toggled},
    pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2,
};
use rh_model::{Action, Mix, Project, Template, Track};

const SCREENS: [Vec2; 2] = [vec2(1536.0, 864.0), vec2(1140.0, 660.0)];
/// The tracks of "Slow soul".
const KEYS: &str = "Velvet Room";
const BASS: &str = "Molasses Bass";
const PAD: &str = "Silver Screen Strings";

/// The mixer with this song in a window of this size.
fn mixer(name: &str, screen: Vec2, template: Template) -> Stage {
    let mut s = Stage::new(&format!("{name}-{}", screen.x));
    s.screen = screen;
    s.studio().dispatch(Action::NewProject { template });
    s.rest(4);
    s.tap(Role::RadioButton, "Mix");
    s.rest(20);
    s
}

fn song(s: &mut Stage) -> Project {
    s.studio().view().project.clone()
}

fn track(s: &mut Stage, name: &str) -> Track {
    let mut tracks = song(s).tracks.into_iter();
    tracks.find(|t| t.name == name).unwrap()
}

/// How loud a track is, in words, or the whole song.
fn level_of(s: &mut Stage, name: &str) -> String {
    let volume = match name {
        "Main" => song(s).master_volume,
        _ => track(s, name).mix.volume,
    };
    level::fader_words(volume)
}

fn set(s: &mut Stage, name: &str, change: impl Fn(&mut Mix)) {
    let Track { id, mut mix, .. } = track(s, name);
    change(&mut mix);
    s.studio().dispatch(Action::SetMix { track: id, mix });
    s.studio().dispatch(Action::EndGesture);
    s.rest(3);
}

/// As many tracks as this. Those that the song comes with stay in front.
fn many(s: &mut Stage, tracks: usize) {
    while song(s).tracks.len() < tracks {
        let before: Vec<_> = song(s).tracks.iter().map(|t| t.id).collect();
        let track = before[0];
        s.studio().dispatch(Action::DuplicateTrack { track });
        let mut all = song(s).tracks.into_iter();
        let track = all.find(|t| !before.contains(&t.id)).unwrap().id;
        let to_index = before.len() as u32;
        s.studio().dispatch(Action::MoveTrack { track, to_index });
    }
    s.rest(3);
}

/// The control of this strip that begins with these words. Its name may go on with that of the track.
#[track_caller]
fn control(s: &Stage, strip: &str, what: &str) -> Rect {
    let head = head(s, strip);
    let here = |r: &Rect| r.left() < head.right() && r.right() > head.left() + 20.0;
    let named = |name: &str| name.split(',').next() == Some(what);
    let mut all = s.controls.iter();
    let found = all.find(|(role, name, r)| *role != Role::RadioButton && named(name) && here(r));
    let all: Vec<_> = s.controls.iter().map(|c| &c.1).collect();
    found
        .unwrap_or_else(|| panic!("{strip} has no {what} in {all:?}"))
        .2
}

/// Where the name of a track stands.
#[track_caller]
fn head(s: &Stage, strip: &str) -> Rect {
    s.find(Role::RadioButton, strip)
}

/// The number under a fader.
fn is_number(name: &str, strip: &str) -> bool {
    let level = name.strip_suffix(&format!(", {strip}"));
    level.is_some_and(|level| level.ends_with(" dB") || level == "Off")
}

#[track_caller]
fn number(s: &Stage, strip: &str) -> Rect {
    let mut all = s.controls.iter();
    let found = all.find(|(role, name, _)| *role == Role::Button && is_number(name, strip));
    let all: Vec<_> = s.controls.iter().map(|c| &c.1).collect();
    found
        .unwrap_or_else(|| panic!("no number of {strip} in {all:?}"))
        .2
}

/// With a mouse, which leaves nothing on the screen when it goes.
fn click(s: &mut Stage, pos: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    s.frame(vec![Event::PointerMoved(pos), button(true)]);
    s.frame(vec![button(false)]);
    s.rest(20);
}

fn write(s: &mut Stage, text: &str) {
    s.frame(vec![Event::Text(text.into())]);
    s.rest(1);
}

/// The panel of a level is open.
fn is_open(s: &Stage) -> bool {
    s.has("Back to 0 dB")
}

/// All that can be read, as it can be read.
fn words(all: &[Text]) -> Vec<&str> {
    let seen = all.iter().filter(|t| !t.cut && !t.covered);
    seen.map(|t| t.words.as_str()).collect()
}

/// How often this stands somewhere as a whole.
fn written(s: &mut Stage, what: &str) -> usize {
    let all = s.read();
    words(&all).iter().filter(|w| **w == what).count()
}

fn undo(s: &mut Stage) {
    s.studio().dispatch(Action::Undo);
    s.rest(3);
}

/// What a screen reader asks for.
fn ask(s: &mut Stage, is_it: impl Fn(&Node) -> bool, action: accesskit::Action) {
    let output = s.drawn(true, vec![]);
    let update = output.platform_output.accesskit_update.unwrap();
    let mut nodes = update.nodes.iter();
    let target_node = nodes.find(|(_, node)| is_it(node)).unwrap().0;
    s.frame(vec![Event::AccessKitActionRequest(
        accesskit::ActionRequest {
            action,
            target_tree: accesskit::TreeId::ROOT,
            target_node,
            data: None,
        },
    )]);
    s.rest(3);
}

/// The track that a strip belongs to, as it is read out before the controls of that strip.
fn named(s: &mut Stage, strip: &str) -> Node {
    let is_it = |node: &Node| node.role() == Role::RadioButton && node.label() == Some(strip);
    s.the_one(is_it)
        .unwrap_or_else(|| panic!("nobody says {strip}"))
}

#[test]
fn whoever_listens_is_told_which_track_a_strip_belongs_to() {
    for screen in SCREENS {
        let mut s = mixer("strips-heard", screen, Template::SlowSoul);
        let all = song(&mut s).tracks;
        let armed = s.studio().view().armed;
        for track in &all {
            let node = named(&mut s, &track.name);
            let on = armed == Some(track.id);
            assert_eq!(node.toggled(), Some(Toggled::from(on)), "{}", track.name);
        }
        // What the eye reads under the name.
        let sound = named(&mut s, BASS).description().map(str::to_owned);
        let sound = sound.expect("nothing is said about the bass");
        assert_eq!(written(&mut s, &sound), 1, "{sound}");
        // It can be chosen from there as well, and is no stop on the way through the controls.
        let is_it = |node: &Node| node.role() == Role::RadioButton && node.label() == Some(PAD);
        ask(&mut s, is_it, accesskit::Action::Click);
        let chosen = track(&mut s, PAD).id;
        assert_eq!(s.studio().view().armed, Some(chosen));
        assert_eq!(named(&mut s, PAD).toggled(), Some(Toggled::True));
        // A finger does what it always did.
        s.tap_at(head(&s, KEYS).center());
        let chosen = track(&mut s, KEYS).id;
        assert_eq!(s.studio().view().armed, Some(chosen));
    }
}

#[test]
fn one_tap_brings_a_knob_back() {
    for screen in SCREENS {
        for tracks in [4, 16] {
            let mut s = mixer(&format!("knobs-{tracks}"), screen, Template::SlowSoul);
            many(&mut s, tracks);
            let what = format!("{screen:?}, {tracks} tracks");
            let resets = |s: &Stage| -> Vec<String> {
                let all = s.controls.iter().map(|c| c.1.clone());
                all.filter(|name| name.starts_with("Reset ")).collect()
            };
            assert_eq!(resets(&s), [""; 0], "{what}: nobody has turned a knob yet");
            // The middle for one, and for the other what the sound came with, which is not nothing.
            let usual = track(&mut s, PAD).patch.macros[3];
            assert!(usual > 0.2);
            for (knob, by) in [("Pan", 60.0), ("Space", 40.0)] {
                let before = song(&mut s);
                let from = control(&s, PAD, knob).center();
                s.press(1, from);
                (1..=6).for_each(|i| s.drag(1, from + vec2(0.0, -by * i as f32 / 6.0)));
                s.lift(1, from + vec2(0.0, -by));
                s.rest(3);
                assert_ne!(song(&mut s), before, "{what}: {knob} has not moved");
                let way = control(&s, PAD, &format!("Reset {knob}"));
                assert!(way.size().min_elem() >= 47.9, "{what}: {way:?}");
                assert_eq!(resets(&s).len(), 1, "{what}: {:?}", resets(&s));
                let turned = song(&mut s);
                s.tap_at(way.center());
                assert_eq!(song(&mut s).tracks, before.tracks, "{what}: {knob}");
                assert_eq!(resets(&s), [""; 0], "{what}");
                undo(&mut s);
                assert_eq!(song(&mut s).tracks, turned.tracks, "{what}: one step");
                undo(&mut s);
                assert_eq!(
                    song(&mut s).tracks,
                    before.tracks,
                    "{what}: and one before it"
                );
            }
            // With the keys, which stay with the knob then.
            set(&mut s, BASS, |mix| mix.pan = 0.5);
            let found = (0..60).any(|_| {
                s.key(Modifiers::NONE, Key::Tab);
                s.focused().starts_with("Reset Pan")
            });
            assert!(found, "{what}");
            s.key(Modifiers::NONE, Key::Space);
            assert_eq!(track(&mut s, BASS).mix.pan, 0.0, "{what}");
            assert!(s.focused().starts_with("Pan"), "{what}: {}", s.focused());
        }
    }
}

#[test]
fn a_level_can_be_typed() {
    for screen in SCREENS {
        let mut s = mixer("typed-level", screen, Template::SlowSoul);
        for strip in [BASS, "Main"] {
            for (typed, wanted) in [
                ("-3", "−3.0 dB"),
                ("−12,5 dB", "−12.5 dB"),
                ("+2.25", "+2.3 dB"),
                ("off", "Off"),
                ("-6.04", "−6.0 dB"),
                ("0", "0 dB"),
            ] {
                let before = song(&mut s);
                let at = number(&s, strip);
                assert!(at.size().min_elem() >= 47.9, "{strip}: {at:?}");
                click(&mut s, at.center());
                assert!(is_open(&s), "{strip}: nothing opens");
                write(&mut s, typed);
                s.key(Modifiers::NONE, Key::Enter);
                s.rest(3);
                assert!(!is_open(&s), "{strip}: {typed} is done");
                assert_eq!(level_of(&mut s, strip), wanted, "{strip}: {typed}");
                assert!(written(&mut s, wanted) >= 1, "{strip}: {wanted}");
                let after = song(&mut s);
                undo(&mut s);
                assert_eq!(song(&mut s).tracks, before.tracks, "one step");
                assert_eq!(song(&mut s).master_volume, before.master_volume);
                s.studio().dispatch(Action::Redo);
                s.rest(3);
                assert_eq!(song(&mut s).tracks, after.tracks);
            }
        }
    }
}

#[test]
fn what_is_no_level_says_so_and_leaves_the_fader_where_it_is() {
    for screen in SCREENS {
        let mut s = mixer("no-level", screen, Template::SlowSoul);
        let before = song(&mut s);
        for (typed, said) in [
            ("9", "Too much. A fader goes up to +6 dB."),
            ("loud", "Type a number up to +6, or Off."),
            ("nan", "Type a number up to +6, or Off."),
        ] {
            let at = number(&s, BASS).center();
            click(&mut s, at);
            assert_eq!(written(&mut s, "Off to +6 dB"), 1, "what there is");
            write(&mut s, typed);
            s.key(Modifiers::NONE, Key::Enter);
            s.rest(3);
            assert!(is_open(&s), "{typed}: it is not done");
            assert_eq!(written(&mut s, said), 1, "{typed}");
            assert_eq!(song(&mut s).tracks, before.tracks, "{typed}");
            // The next try goes on right there.
            write(&mut s, "-7.5");
            s.key(Modifiers::NONE, Key::Enter);
            s.rest(3);
            assert!(!is_open(&s));
            assert_eq!(level_of(&mut s, BASS), "−7.5 dB");
            undo(&mut s);
        }
        // Escape leaves everything as it was, and so does looking without touching anything.
        let revision = s.studio().view().revision;
        for typed in ["-40", ""] {
            let at = number(&s, BASS).center();
            click(&mut s, at);
            if !typed.is_empty() {
                write(&mut s, typed);
            }
            s.key(Modifiers::NONE, Key::Escape);
            s.rest(3);
            assert!(!is_open(&s));
        }
        assert_eq!(s.studio().view().revision, revision);
    }
}

#[test]
fn the_panel_of_a_level_leads_back_to_0_db_and_goes_in_small_steps() {
    for screen in SCREENS {
        let mut s = mixer("level-back", screen, Template::SlowSoul);
        let before = song(&mut s);
        for strip in [BASS, "Main"] {
            if strip == "Main" {
                s.studio().dispatch(Action::SetMaster { volume: 0.5 });
                s.studio().dispatch(Action::EndGesture);
                s.rest(3);
            }
            let was = song(&mut s);
            // A finger does not get the keyboard over the window before it asks for it.
            s.tap_at(number(&s, strip).center());
            s.rest(20);
            assert!(!s.ctx.egui_wants_keyboard_input(), "{strip}");
            let first = level_of(&mut s, strip);
            s.tap(Role::Button, "Louder");
            let louder = level_of(&mut s, strip);
            assert_ne!(louder, first);
            assert!(louder.ends_with(".0 dB") || louder.ends_with(".5 dB"));
            s.tap(Role::Button, "Quieter");
            s.tap(Role::Button, "Quieter");
            assert_ne!(level_of(&mut s, strip), louder);
            s.tap(Role::Button, "Back to 0 dB");
            s.rest(3);
            assert!(!is_open(&s), "{strip}: that was all");
            assert_eq!(level_of(&mut s, strip), "0 dB");
            undo(&mut s);
            assert_eq!(
                song(&mut s).tracks,
                was.tracks,
                "{strip}: one step for all of it"
            );
            assert_eq!(song(&mut s).master_volume, was.master_volume);
        }
        assert_eq!(song(&mut s).tracks, before.tracks);
    }
}

#[test]
fn a_level_can_be_typed_without_a_mouse() {
    let mut s = mixer("level-by-key", SCREENS[1], Template::SlowSoul);
    let found = (0..60).any(|_| {
        s.key(Modifiers::NONE, Key::Tab);
        is_number(&s.focused(), BASS)
    });
    assert!(found, "Tab does not lead to the number");
    assert_eq!(
        s.node("−7.5 dB, Molasses Bass").description(),
        Some("Type a level")
    );
    s.key(Modifiers::NONE, Key::Enter);
    s.rest(20);
    assert_eq!(s.focused(), "Volume, Molasses Bass", "the field is ready");
    write(&mut s, "-9");
    s.key(Modifiers::NONE, Key::Enter);
    s.rest(6);
    assert_eq!(level_of(&mut s, BASS), "−9.0 dB");
    assert_eq!(
        s.focused(),
        "−9.0 dB, Molasses Bass",
        "and back where it came from"
    );
}

/// A mouse drags from here by so much, with Shift held or not.
fn dragged(s: &mut Stage, from: Pos2, by: Vec2, keys: Modifiers) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: keys,
    };
    s.frame(vec![
        Event::ModifiersChanged(keys),
        Event::PointerMoved(from),
    ]);
    s.frame(vec![button(from, true)]);
    for i in 1..=20 {
        s.frame(vec![Event::PointerMoved(from + by * i as f32 / 20.0)]);
    }
    s.frame(vec![button(from + by, false)]);
    s.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    s.rest(3);
}

#[test]
fn with_shift_a_control_moves_a_tenth_as_far() {
    for screen in SCREENS {
        let mut s = mixer("fine", screen, Template::SlowSoul);
        set(&mut s, BASS, |mix| (mix.volume, mix.pan) = (0.5, 0.4));
        s.studio().dispatch(Action::SetMaster { volume: 0.5 });
        s.studio().dispatch(Action::EndGesture);
        s.rest(3);
        let values = |s: &mut Stage| {
            let Track { mix, patch, .. } = track(s, BASS);
            [mix.volume, mix.pan, patch.macros[3], song(s).master_volume]
        };
        let before = values(&mut s);
        // The other one lies on its side in the first line.
        let mut mains = s.controls.iter().filter(|c| c.1 == "Main volume");
        let main = mains.find(|c| c.2.height() > c.2.width()).unwrap().2;
        for (i, at) in [
            control(&s, BASS, "Volume"),
            control(&s, BASS, "Pan"),
            control(&s, BASS, "Space"),
            main,
        ]
        .into_iter()
        .enumerate()
        {
            let from = pos2(at.center().x, at.center().y);
            let mut went = [0.0; 2];
            for (went, keys) in went.iter_mut().zip([Modifiers::NONE, Modifiers::SHIFT]) {
                dragged(&mut s, from, vec2(0.0, -40.0), keys);
                *went = values(&mut s)[i] - before[i];
                undo(&mut s);
                let what = format!("{screen:?}, {i} with {keys:?} by {went}");
                assert_eq!(values(&mut s), before, "{what}: one step");
            }
            let share = went[1] / went[0];
            assert!((0.08..0.12).contains(&share), "{screen:?}, {i}: {went:?}");
        }
    }
}

/// What stands above the line of the main volume, in the first line of every view.
fn at_the_top(s: &mut Stage) -> Vec<String> {
    let edge = s.screen.x * 0.8;
    let all = s.read();
    let here = all
        .iter()
        .filter(|t| !t.cut && t.place.top() < 60.0 && t.place.left() > edge);
    here.map(|t| t.words.clone()).collect()
}

#[test]
fn that_the_song_is_too_loud_is_said_in_words() {
    const LOUD: &str = "Too loud";
    for screen in SCREENS {
        let mut s = mixer("too-loud", screen, Template::SlowSoul);
        assert_eq!(written(&mut s, "+6"), 1, "the scale goes on above 0");
        // Never for a song as it comes.
        s.tap(Role::Button, "Play");
        for _ in 0..40 {
            s.rest(10);
            assert_eq!(written(&mut s, LOUD), 0);
        }
        s.tap(Role::Button, "Stop");
        for name in song(&mut s).tracks.into_iter().map(|t| t.name) {
            set(&mut s, &name, |mix| mix.volume = 1.0);
        }
        s.studio().dispatch(Action::SetMaster { volume: 1.0 });
        s.studio().dispatch(Action::EndGesture);
        s.studio().dispatch(Action::Seek { tick: 0 });
        s.tap(Role::Button, "Play");
        s.rest(150);
        // At Main, and at the main volume that every view has.
        assert_eq!(written(&mut s, LOUD), 2, "{screen:?}");
        let main = s.find(Role::Slider, "Main volume");
        assert_eq!(at_the_top(&mut s), [LOUD], "{main:?}");
        let status = s.the_one(|node| node.role() == Role::Status && node.label() == Some(LOUD));
        let status = status.expect("nobody is told");
        assert_eq!(status.live(), Some(accesskit::Live::Polite));
        let way_out = status.description().unwrap_or_default().to_owned();
        assert!(way_out.contains("Turn Main"), "{way_out}");
        for view in ["Play", "Arrange"] {
            s.tap(Role::RadioButton, view);
            s.rest(60);
            assert_eq!(at_the_top(&mut s), [LOUD], "{view}");
        }
        s.tap(Role::RadioButton, "Mix");
        s.tap(Role::Button, "Stop");
        s.wait(2.0);
        s.wait(4.0);
        assert_eq!(written(&mut s, LOUD), 0, "it goes with what caused it");
        assert_eq!(at_the_top(&mut s), ["Main"]);
    }
}

#[test]
fn an_empty_desk_gets_its_first_track_right_there() {
    for screen in SCREENS {
        for session in [false, true] {
            let mut s = mixer("empty-desk", screen, Template::Empty);
            s.ui.state.session = session;
            s.rest(20);
            assert_eq!(song(&mut s).tracks.len(), 0);
            let what = "Each track gets a fader here";
            assert_eq!(written(&mut s, what), 1, "{screen:?}, {session}");
            let all = s.read();
            let said = all.iter().find(|t| t.words == what).unwrap().place;
            let mut buttons = s.controls.iter().filter(|c| c.1 == "Add a track");
            let near = |r: &Rect| r.top() > said.top() && (r.left() - said.left()).abs() < 24.0;
            let button = buttons.find(|c| near(&c.2)).expect("no way to do it").2;
            s.tap_at(button.center());
            s.rest(6);
            assert_eq!(song(&mut s).tracks.len(), 1);
            let name = song(&mut s).tracks[0].name.clone();
            head(&s, &name);
            assert_eq!(written(&mut s, what), 0);
        }
    }
}

/// The tracks that are on solo.
fn alone(s: &mut Stage) -> usize {
    let tracks = song(s).tracks;
    tracks.iter().filter(|t| t.mix.solo).count()
}

#[test]
fn one_tap_ends_every_solo() {
    for screen in SCREENS {
        let mut s = mixer("solos", screen, Template::SlowSoul);
        many(&mut s, 16);
        assert!(!s.has("End solo"));
        // One of them is far out of sight.
        let last = song(&mut s).tracks.last().unwrap().name.clone();
        for name in [BASS, PAD, &last] {
            set(&mut s, name, |mix| mix.solo = true);
        }
        assert_eq!(alone(&mut s), 3);
        let end = s.find(Role::Button, "End solo");
        let main = s.screen.x - 160.0;
        assert!(
            end.left() > main && end.size().min_elem() >= 47.9,
            "{end:?}"
        );
        assert_eq!(s.node("End solo").toggled(), Some(Toggled::True));
        s.tap_at(end.center());
        assert_eq!(alone(&mut s), 0);
        assert!(!s.has("End solo"));
        // With the keys, which then stand on what is next to it.
        set(&mut s, BASS, |mix| mix.solo = true);
        let found = (0..220).any(|_| {
            s.key(Modifiers::NONE, Key::Tab);
            s.focused() == "End solo"
        });
        assert!(found);
        s.key(Modifiers::NONE, Key::Space);
        assert_eq!(alone(&mut s), 0);
        assert_eq!(s.focused(), "Main volume");
    }
}

#[test]
fn a_track_that_is_silent_for_another_one_says_so() {
    for screen in SCREENS {
        let mut s = mixer("silent", screen, Template::SlowSoul);
        let why = "Silent, Molasses Bass is on solo";
        set(&mut s, BASS, |mix| mix.solo = true);
        set(&mut s, PAD, |mix| mix.mute = true);
        let about = |s: &mut Stage, name: &str| {
            let node = named(s, name);
            node.description().unwrap_or_default().to_owned()
        };
        assert_eq!(about(&mut s, KEYS), why);
        assert!(!about(&mut s, BASS).contains("Silent"), "it is heard");
        // Its own lamp says it already.
        assert!(!about(&mut s, PAD).contains("solo"));
        // The two that are neither muted nor on solo.
        assert_eq!(written(&mut s, why), 2, "{screen:?}");
        for tracks in [6, 9, 16] {
            many(&mut s, tracks);
            assert_eq!(about(&mut s, KEYS), why);
            let all = s.read();
            let part = head(&s, KEYS).expand(2.0);
            let short =
                |t: &Text| t.words.starts_with("Silent, ") && part.contains(t.place.center());
            let cut = all.iter().find(|t| short(t)).is_some_and(|t| t.cut);
            assert!(!cut, "{screen:?}, {tracks} tracks: {:?}", words(&all));
        }
        set(&mut s, BASS, |mix| mix.solo = false);
        assert!(!about(&mut s, KEYS).contains("Silent"));
    }
}

#[test]
fn a_name_that_has_no_room_can_be_read() {
    const LONG: &str = "Second guitar, fingerpicked quietly";
    for screen in SCREENS {
        for tracks in [7, 12] {
            let mut s = mixer(&format!("names-{tracks}"), screen, Template::SlowSoul);
            many(&mut s, tracks);
            let id = track(&mut s, BASS).id;
            let name = LONG.to_string();
            s.studio().dispatch(Action::RenameTrack { track: id, name });
            s.rest(6);
            let what = format!("{screen:?}, {tracks} tracks");
            assert_eq!(written(&mut s, LONG), 0, "{what}: there is room for it");
            // A mouse that rests on it.
            let place = head(&s, LONG);
            s.frame(vec![Event::PointerMoved(place.center())]);
            s.rest(60);
            assert_eq!(written(&mut s, LONG), 1, "{what}: a mouse rests on it");
            s.frame(vec![Event::PointerGone]);
            s.rest(3);
            assert_eq!(written(&mut s, LONG), 0, "{what}: and is gone");
            // A finger that holds something of this strip.
            for held in ["Volume", "Pan", "Space"] {
                let at = control(&s, LONG, held).center();
                s.press(1, at);
                (1..=4).for_each(|i| s.drag(1, at + vec2(0.0, 5.0 * i as f32)));
                assert_eq!(written(&mut s, LONG), 1, "{what}: {held} is held");
                let all = s.read();
                let whole = all.iter().find(|t| t.words == LONG).unwrap();
                let value = all.iter().rfind(|t| {
                    let words = t.words.as_str();
                    words.starts_with("Left ") || words.ends_with(" %")
                });
                if let Some(value) = value.filter(|_| held != "Volume") {
                    assert!(!value.covered && !value.place.intersects(whole.place));
                }
                s.lift(1, at + vec2(0.0, 20.0));
                s.rest(3);
                assert_eq!(written(&mut s, LONG), 0, "{what}: {held} is let go");
            }
            // The keys have led to it.
            let found = (0..90).any(|_| {
                s.key(Modifiers::NONE, Key::Tab);
                is_number(&s.focused(), LONG)
            });
            assert!(found, "{what}");
            assert_eq!(written(&mut s, LONG), 1, "{what}: it has the focus");
        }
        // Where there is room nothing unfolds.
        let mut s = mixer("names-short", screen, Template::SlowSoul);
        let place = head(&s, BASS);
        s.frame(vec![Event::PointerMoved(place.center())]);
        s.rest(60);
        assert_eq!(written(&mut s, BASS), 1);
    }
}

#[test]
fn space_says_that_it_is_reverb() {
    const REVERB: &str = "Reverb: how much room is around the sound";
    for screen in SCREENS {
        let mut s = mixer("space", screen, Template::SlowSoul);
        let at = control(&s, KEYS, "Space");
        let is_it = |node: &Node| {
            let name = node.label().and_then(|name| name.split(',').next());
            node.role() == Role::Slider && name == Some("Space")
        };
        let node = s.the_one(is_it).unwrap();
        assert_eq!(node.description(), Some(REVERB));
        assert_eq!(written(&mut s, REVERB), 0);
        s.frame(vec![Event::PointerMoved(at.center_top() + vec2(0.0, 24.0))]);
        s.rest(60);
        assert_eq!(written(&mut s, REVERB), 1, "{screen:?}");
    }
}

#[test]
fn numbers_are_large_enough_and_in_the_way_of_nothing() {
    for screen in SCREENS {
        for tracks in [1, 3, 5, 6, 8, 11, 12, 13, 16] {
            let mut s = mixer(&format!("numbers-{tracks}"), screen, Template::JustPlay);
            many(&mut s, tracks);
            let first = song(&mut s).tracks[0].name.clone();
            set(&mut s, &first, |mix| mix.solo = true);
            let window = Rect::from_min_size(Pos2::ZERO, screen);
            let main = number(&s, "Main");
            let own = number(&s, &first);
            // Strips can be scrolled away under the one for the whole song.
            let last = song(&mut s).tracks.last().unwrap().name.clone();
            let scrolls = head(&s, &last).right() > main.left();
            let whole = ["End solo", "Main volume", "0 dB, Main"];
            let seen = |name: &str, r: &Rect| match scrolls && !whole.contains(&name) {
                true => r.with_max_x(r.right().min(main.left() - 10.0)),
                false => *r,
            };
            for at in [main, own, s.find(Role::Button, "End solo")] {
                assert!(window.contains_rect(at), "{tracks} tracks: {at:?}");
                assert!(at.size().min_elem() >= 47.9, "{tracks} tracks: {at:?}");
                for (role, name, other) in &s.controls {
                    let touched = matches!(role, Role::Button | Role::RadioButton | Role::Slider);
                    let other = seen(name, other);
                    if !touched || other == at || !other.is_positive() {
                        continue;
                    }
                    let both = other.intersect(at).shrink(0.3);
                    assert!(
                        !both.is_positive(),
                        "{tracks} tracks: {at:?}, {name} {other:?}"
                    );
                }
            }
            let all = s.read();
            let mut numbers = all.iter().filter(|t| own.contains(t.place.center()));
            let whole = numbers.next().is_some_and(|t| !t.cut);
            assert!(whole && numbers.next().is_none());
        }
    }
}

/// Somebody is at the door, so a message has no room in the line at the top. On the desk it may lie on the faders alone,
/// because they can be taken hold of anywhere.
#[test]
fn a_message_leaves_everything_within_reach() {
    const NEWS: &str = "Finish recording before moving the playhead.";
    const TROUBLE: &str = "The last song could not be brought back. What is left of it is here: \
        C:\\Users\\Ana\\AppData\\Roadie\\damaged song.roadie.json";
    for screen in [SCREENS[0], SCREENS[1], vec2(1180.0, 720.0)] {
        for tracks in [0, 1, 3, 4, 5, 8, 12] {
            let template = if tracks == 0 {
                Template::Empty
            } else {
                Template::JustPlay
            };
            let mut s = mixer(&format!("message-{tracks}"), screen, template);
            if tracks > 0 {
                many(&mut s, tracks);
            }
            // A knob that was turned has a button as well.
            for track in song(&mut s).tracks {
                let mix = Mix {
                    pan: -0.4,
                    ..track.mix
                };
                let track = track.id;
                s.studio().dispatch(Action::SetMix { track, mix });
                let (index, value) = (3, 0.9);
                s.studio().dispatch(Action::SetMacro {
                    track,
                    index,
                    value,
                });
            }
            pretend_knock(s.studio(), "one");
            for text in [NEWS, TROUBLE] {
                s.studio().notify(text);
                s.rest(20);
                let told = format!("{tracks} tracks in {screen:?}: {text}");
                let place = s.find(Role::Status, text);
                let all = s.read();
                assert!(words(&all).contains(&text), "{told}");
                for (role, name, rect) in &s.controls {
                    let both = rect.intersect(place).shrink(0.3);
                    let fader = name.starts_with("Volume") || name == "Main volume";
                    let least = match role {
                        Role::Slider if fader => 0.75 * rect.height(),
                        Role::Slider | Role::Button | Role::RadioButton => rect.height(),
                        _ => continue,
                    };
                    let free = rect.height() - both.height().max(0.0);
                    let apart = !both.is_positive();
                    assert!(
                        apart || free >= least,
                        "{told}: {place:?} on {name} {rect:?}"
                    );
                }
                s.tap_at(place.center());
                s.rest(20);
                assert!(!s.has(text), "{told}");
            }
        }
    }
}
