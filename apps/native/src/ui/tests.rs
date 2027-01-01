//! Fingers, mouse and keys on the whole interface, with a real session and engine but no hardware.
//!
//! Controls are found by what a screen reader would say, so these tests also hold the interface to
//! having a name for everything.

use super::*;
use crate::{
    files::Places,
    host::bridge::{AudioEnd, EngineId, Rig},
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput,
    Rect, TouchDeviceId, TouchId, TouchPhase, Vec2,
};
use rh_model::*;
use std::path::PathBuf;

pub const SCREEN: Vec2 = Vec2::new(1536.0, 864.0);

/// The whole interface with pretend fingers. The tests of its parts use it as well.
pub struct Stage {
    pub ctx: Context,
    pub studio: Option<Studio>,
    pub end: AudioEnd,
    pub rig: Rig,
    pub ui: Ui,
    pub time: f64,
    /// Role, name and place of everything that can be touched, from the last frame.
    pub controls: Vec<(Role, String, Rect)>,
    /// Fingers on the screen; the first one also is egui's mouse pointer.
    pub down: Vec<u64>,
    pub screen: Vec2,
    pub folder: PathBuf,
    /// The keys of [`Stage::heard`], as the engine counts them.
    heard: [u32; 4],
}

impl Stage {
    pub fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("roadie-stage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let ctx = Context::default();
        theme::install(&ctx);
        ctx.enable_accesskit();
        let (mut studio, end) = Studio::detached(ctx.clone(), Places::under(&folder));
        studio.use_modelled_instruments();
        let id = EngineId {
            epoch: 1,
            sample_rate: 48_000.0,
        };
        studio.attach(id);
        let mut stage = Self {
            ctx,
            studio: Some(studio),
            end,
            rig: Rig::new(id),
            ui: Ui::new(),
            time: 0.0,
            controls: vec![],
            down: vec![],
            screen: SCREEN,
            folder,
            heard: [0; 4],
        };
        stage.rest(3);
        stage
    }

    pub fn studio(&mut self) -> &mut Studio {
        self.studio.as_mut().unwrap()
    }

    /// Close the program properly, and start it again after `meanwhile`. No picture has been drawn yet.
    pub fn restart(&mut self, meanwhile: impl FnOnce(&Places)) {
        let places = Places::under(&self.folder);
        self.studio = None;
        meanwhile(&places);
        let (mut studio, end) = Studio::detached(self.ctx.clone(), places);
        self.rig = Rig::new(self.rig.id);
        studio.attach(self.rig.id);
        (self.studio, self.end) = (Some(studio), end);
        self.ui = Ui::new();
    }

    /// Draw until this is so, however long the disk takes.
    #[track_caller]
    pub fn until(&mut self, what: &str, done: impl Fn(&Studio) -> bool) {
        for _ in 0..2000 {
            if done(self.studio()) {
                return self.rest(3);
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
            self.rest(1);
        }
        panic!("waited too long for {what}");
    }

    /// The messages on the screen that start like this.
    pub fn says(&self, start: &str) -> bool {
        let mut said = self.controls.iter().filter(|c| c.0 == Role::Status);
        said.any(|c| c.1.starts_with(start))
    }

    pub fn frame(&mut self, events: Vec<Event>) {
        let studio = self.studio.as_mut().unwrap();
        for _ in 0..6 {
            self.end
                .render(&mut self.rig, &mut [0.0; 128], &mut [0.0; 128]);
        }
        studio.tick();
        for (heard, now) in self.heard.iter_mut().zip(studio.status().keys) {
            *heard |= now;
        }
        self.time += 1.0 / 60.0;
        let input = RawInput {
            events,
            time: Some(self.time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.screen)),
            ..RawInput::default()
        };
        let ui = &mut self.ui;
        let mut output = self.ctx.run_ui(input, |root| ui.show(root, studio));
        output.textures_delta.clear();
        let Some(update) = output.platform_output.accesskit_update else {
            return;
        };
        self.controls = update
            .nodes
            .iter()
            .filter_map(|(_, node)| {
                let b = node.bounds()?;
                let rect = Rect::from_min_max(
                    pos2(b.x0 as f32, b.y0 as f32),
                    pos2(b.x1 as f32, b.y1 as f32),
                );
                Some((node.role(), node.label()?.to_string(), rect))
            })
            .collect();
    }

    pub fn rest(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.frame(vec![]));
    }

    /// Let time pass without drawing every frame of it.
    pub fn wait(&mut self, seconds: f64) {
        self.time += seconds;
        self.rest(2);
    }

    #[track_caller]
    pub fn find(&self, role: Role, name: &str) -> Rect {
        let found = self.controls.iter().find(|c| c.0 == role && c.1 == name);
        found
            .unwrap_or_else(|| {
                let all: Vec<_> = self.controls.iter().map(|c| (c.0, &c.1)).collect();
                panic!("no {role:?} \"{name}\" among {all:?}")
            })
            .2
    }

    pub fn has(&self, name: &str) -> bool {
        self.controls.iter().any(|c| c.1 == name)
    }

    /// Everything egui-winit sends for this finger.
    pub fn touch(&mut self, finger: u64, phase: TouchPhase, pos: Pos2) -> Vec<Event> {
        let mut events = vec![Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(finger),
            phase,
            pos,
            force: None,
        }];
        if phase == TouchPhase::Start {
            self.down.push(finger);
        }
        if self.down.first() == Some(&finger) {
            events.push(Event::PointerMoved(pos));
            if phase != TouchPhase::Move {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: phase == TouchPhase::Start,
                    modifiers: Modifiers::NONE,
                });
            }
            if phase == TouchPhase::End {
                events.push(Event::PointerGone);
            }
        }
        if phase == TouchPhase::End {
            self.down.retain(|f| *f != finger);
        }
        events
    }

    pub fn press(&mut self, finger: u64, pos: Pos2) {
        let events = self.touch(finger, TouchPhase::Start, pos);
        self.frame(events);
    }

    pub fn drag(&mut self, finger: u64, pos: Pos2) {
        let events = self.touch(finger, TouchPhase::Move, pos);
        self.frame(events);
    }

    pub fn lift(&mut self, finger: u64, pos: Pos2) {
        let events = self.touch(finger, TouchPhase::End, pos);
        self.frame(events);
    }

    pub fn tap_at(&mut self, pos: Pos2) {
        self.press(1, pos);
        self.lift(1, pos);
        self.rest(4);
    }

    #[track_caller]
    pub fn tap(&mut self, role: Role, name: &str) {
        let at = self.find(role, name).center();
        self.tap_at(at);
    }

    /// Pick something from the menu that is open, after bringing it into sight with a finger if need be.
    #[track_caller]
    pub fn pick(&mut self, name: &str) {
        let screen = Rect::from_min_size(Pos2::ZERO, self.screen).shrink(16.0);
        let column = self.find(Role::MenuItem, name).center().x;
        for _ in 0..60 {
            let items = self.controls.iter().filter(|c| c.0 == Role::MenuItem);
            let seen: Vec<Rect> = items
                .map(|c| c.2)
                .filter(|r| screen.contains_rect(*r))
                .collect();
            let at = self.find(Role::MenuItem, name);
            if seen.contains(&at) && at.top() > self.menu_top() + 8.0 {
                return self.tap_at(at.center());
            }
            let from = pos2(column, screen.bottom() - 120.0);
            let up = if at.center().y > from.y { -60.0 } else { 60.0 };
            self.press(1, from);
            (1..=6).for_each(|i| self.drag(1, from + vec2(0.0, up * i as f32 / 6.0)));
            self.lift(1, from + vec2(0.0, up));
            self.rest(20);
        }
        panic!("{name} never came into sight");
    }

    /// The menu hangs below the head of a unit, or somewhere else in the lower part of the window.
    fn menu_top(&self) -> f32 {
        theme::measures_at(SCREEN.x).content
    }

    pub fn key(&mut self, modifiers: Modifiers, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.rest(4);
    }

    pub fn state(&mut self) -> TransportState {
        self.studio().status().state
    }

    pub fn sounding(&mut self) -> Vec<u8> {
        keys(self.studio().status().keys)
    }

    /// What sounded in any frame since this was last asked. A note of a lesson rings for a third of a
    /// second by the clock, and on a busy computer that is over before the frames of a tap are.
    pub fn heard(&mut self) -> Vec<u8> {
        keys(std::mem::take(&mut self.heard))
    }

    pub fn preset(&mut self) -> String {
        self.studio().view().project.tracks[0].patch.id.clone()
    }
}

fn keys(bits: [u32; 4]) -> Vec<u8> {
    (0..128u8)
        .filter(|k| bits[*k as usize / 32] >> (k % 32) & 1 == 1)
        .collect()
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.studio = None;
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The neck in Play at this screen size: x of the middle of a fret, y of a string.
fn neck(fret: u8, string: u8) -> Pos2 {
    neck_below(false, fret, string)
}

/// The same below the pedalboard, which needs some of its room.
fn neck_below(board: bool, fret: u8, string: u8) -> Pos2 {
    let area = Rect::from_min_max(
        pos2(0.0, theme::measures_at(SCREEN.x).content),
        SCREEN.to_pos2(),
    );
    play::neck_spot(area, board, fret, string)
}

#[test]
fn play_and_record_buttons_do_what_they_say() {
    let mut s = Stage::new("transport");
    s.tap(Role::Button, "Play");
    assert_eq!(s.state(), TransportState::Playing);
    s.tap(Role::Button, "Stop");
    assert_eq!(s.state(), TransportState::Stopped);
    // A slow, careful press counts as well.
    let play = s.find(Role::Button, "Play").center();
    s.press(1, play);
    s.wait(2.0);
    s.lift(1, play);
    s.rest(4);
    assert_eq!(s.state(), TransportState::Playing);
    s.tap(Role::Button, "Stop");
    s.tap(Role::Button, "Record");
    assert_eq!(s.state(), TransportState::CountIn);
    assert!(!s.has("Tone"), "the number covers the view");
    s.tap(Role::Button, "Stop");
    assert_eq!(s.state(), TransportState::Stopped);
}

#[test]
fn a_track_that_cannot_be_heard_says_so_and_offers_the_way_out() {
    let mut s = Stage::new("unheard");
    s.studio().dispatch(Action::AddTrack {
        preset: "round-bass".into(),
    });
    s.rest(3);
    let mixes = |s: &mut Stage| -> Vec<Mix> {
        let project = &s.studio().view().project;
        project.tracks.iter().map(|t| t.mix).collect()
    };
    let armed = s.studio().view().armed.unwrap();
    let place = |s: &mut Stage, id| {
        let project = &s.studio().view().project;
        project.tracks.iter().position(|t| t.id == id).unwrap()
    };
    let mine = place(&mut s, armed);
    assert!(!s.has("Unmute") && !s.has("End solo"));
    let mix = Mix {
        mute: true,
        ..Mix::default()
    };
    s.studio().dispatch(Action::SetMix { track: armed, mix });
    s.rest(3);
    s.tap(Role::Button, "Unmute");
    assert!(!mixes(&mut s)[mine].mute);
    s.rest(3);
    assert!(!s.has("Unmute"));
    // On solo somewhere else.
    let tracks = &s.studio().view().project.tracks;
    let other = tracks.iter().find(|t| t.id != armed).unwrap().id;
    let mix = Mix {
        solo: true,
        ..Mix::default()
    };
    s.studio().dispatch(Action::SetMix { track: other, mix });
    s.rest(3);
    s.tap(Role::Button, "End solo");
    assert!(mixes(&mut s).iter().all(|mix| !mix.solo));
    // The one on solo is heard, so there it says nothing.
    s.studio().dispatch(Action::SetMix { track: armed, mix });
    s.rest(3);
    assert!(!s.has("End solo"));
}

#[test]
fn the_arrow_beside_record_opens_its_menu_and_starts_nothing() {
    let mut s = Stage::new("record-arrow");
    s.tap(Role::Button, "How recording starts");
    assert_eq!(s.ui.popup, Some(Popup::Record));
    assert_eq!(s.state(), TransportState::Stopped);
    s.tap(Role::RadioButton, "Start when I play");
    s.tap(Role::Button, "Record");
    assert_eq!(s.state(), TransportState::Waiting);
}

#[test]
fn holding_record_offers_to_start_with_the_first_note() {
    let mut s = Stage::new("record");
    let record = s.find(Role::Button, "Record").center();
    s.press(1, record);
    s.wait(0.6);
    assert_eq!(s.ui.popup, Some(Popup::Record));
    s.lift(1, record);
    s.rest(4);
    assert_eq!(s.ui.popup, Some(Popup::Record), "lifting leaves it open");
    assert_eq!(s.state(), TransportState::Stopped, "and starts nothing");
    s.tap(Role::RadioButton, "Start when I play");
    assert_eq!(s.ui.popup, None);
    s.tap(Role::Button, "Record");
    assert_eq!(s.state(), TransportState::Waiting);
    // The neck is still there to play the first note.
    s.press(1, neck(3, 6));
    s.rest(3);
    assert_eq!(s.state(), TransportState::Recording);
    assert_eq!(s.sounding(), [43]);
    s.lift(1, neck(3, 6));
    s.rest(20);
    s.tap(Role::Button, "Stop");
    let notes = &s.studio().view().project.tracks[0].regions[0].notes;
    assert_eq!((notes.len(), notes[0].key, notes[0].string), (1, 43, 6));
}

#[test]
fn sounds_change_with_arrows_and_tiles() {
    let mut s = Stage::new("sounds");
    let first = s.preset();
    s.tap(Role::Button, "Next sound");
    assert_ne!(s.preset(), first);
    s.tap(Role::Button, "Previous sound");
    assert_eq!(s.preset(), first);
    s.tap(Role::RadioButton, "Guitar");
    assert_eq!(
        s.preset(),
        first,
        "looking at a category changes nothing yet"
    );
    s.tap(Role::RadioButton, "Nylon Evening");
    assert_eq!(s.preset(), "nylon-evening");
    assert!(s.has("Soft Electric"), "its category stays open");
}

#[test]
fn several_fingers_play_a_chord_on_the_neck() {
    let mut s = Stage::new("chord");
    s.press(1, neck(2, 5));
    s.press(2, neck(2, 4));
    s.press(3, neck(0, 6));
    s.rest(2);
    assert_eq!(s.sounding(), [40, 47, 52]);
    let fret = |s: &mut Stage, string: usize| s.studio().status().strings[string - 1].fret;
    assert_eq!(
        (fret(&mut s, 5), fret(&mut s, 4), fret(&mut s, 6)),
        (2, 2, 0)
    );
    s.lift(2, neck(2, 4));
    s.rest(2);
    assert_eq!(s.sounding(), [40, 47]);
    s.lift(1, neck(2, 5));
    s.lift(3, neck(0, 6));
    s.rest(2);
    assert!(s.sounding().is_empty());
    assert!(
        s.studio().view().can_capture,
        "it was played, not previewed"
    );
}

/// With the real engine: a string that is held calms down as its sound dies away, and closes when it is let go.
#[test]
fn a_string_swings_as_long_as_it_sounds() {
    let mut s = Stage::new("swing");
    let track = s.studio().view().armed.unwrap();
    let preset = "nylon-evening".into();
    s.studio().dispatch(Action::SetPreset { track, preset });
    s.rest(3);
    s.press(1, neck(5, 3));
    s.rest(8);
    let swing = |s: &Stage| play::swing(&s.ui.play, 3);
    let early = swing(&s);
    assert!(early > 0.5, "{early}");
    s.rest(180);
    let late = swing(&s);
    assert!(late > 0.0 && late < early * 0.6, "{early} {late}");
    s.lift(1, neck(5, 3));
    s.rest(20);
    assert_eq!(swing(&s), 0.0);
}

#[test]
fn a_finger_slides_and_bends() {
    let mut s = Stage::new("slide");
    s.press(1, neck(5, 3));
    for fret in 6..=8 {
        s.drag(1, neck(fret, 3));
    }
    s.rest(2);
    let bend = |s: &mut Stage| s.studio().status().strings[2].bend;
    assert_eq!(bend(&mut s), 3.0, "three frets are three semitones exactly");
    assert_eq!(s.sounding(), [63], "one note, where the finger is now");
    // A slow push to the side bends, by less than the distance to the next string.
    let row = neck(8, 2).y - neck(8, 3).y;
    for i in 1..=30 {
        s.drag(1, neck(8, 3) + vec2(0.0, row * 0.5 * i as f32 / 30.0));
    }
    s.rest(2);
    let pushed = bend(&mut s);
    assert!((3.2..=4.0).contains(&pushed), "{pushed}");
    let nearest = 60 + pushed.round() as u8;
    assert_eq!(s.sounding(), [nearest], "still one note");
    s.lift(1, neck(8, 3));
    s.rest(2);
    assert!(s.sounding().is_empty());
}

#[test]
fn dragging_across_the_strings_strums_them() {
    let mut s = Stage::new("strum");
    // A quick strum passes more than one string per frame.
    let (from, to) = (neck(0, 6) + vec2(0.0, 10.0), neck(0, 1) - vec2(0.0, 10.0));
    s.press(1, from);
    for i in 1..=3 {
        s.drag(1, from + (to - from) * i as f32 / 3.0);
    }
    s.rest(2);
    assert_eq!(s.sounding(), [40, 45, 50, 55, 59, 64], "all six ring");
    let strings = s.studio().status().strings;
    assert!(strings.iter().all(|l| l.on && l.bend == 0.0), "{strings:?}");
    s.lift(1, to);
    s.rest(2);
    assert!(s.sounding().is_empty());
}

#[test]
fn hammer_on_and_pull_off_work_like_on_a_string() {
    let mut s = Stage::new("hammer");
    s.press(1, neck(5, 2));
    s.press(2, neck(7, 2));
    s.rest(2);
    assert_eq!(s.sounding(), [66], "one note per string");
    s.lift(2, neck(7, 2));
    s.rest(2);
    assert_eq!(s.sounding(), [64], "the lower finger is still there");
    s.lift(1, neck(5, 2));
    s.rest(2);
    assert!(s.sounding().is_empty());
}

#[test]
fn keys_play_and_leaving_the_view_ends_notes() {
    let mut s = Stage::new("keys");
    // There is a category of that name as well, further up.
    let keys = s
        .controls
        .iter()
        .filter(|c| c.0 == Role::RadioButton && c.1 == "Keys")
        .map(|c| c.2)
        .max_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap();
    s.tap_at(keys.center());
    assert!(s.ui.play.show_keys);
    s.press(1, pos2(40.0, SCREEN.y - 30.0));
    s.rest(1);
    assert_eq!(s.sounding(), [36]);
    s.key(Modifiers::NONE, Key::Num3);
    assert_eq!(s.ui.state.view, View::Mix);
    assert!(s.sounding().is_empty(), "nothing hangs");
}

#[test]
fn one_macro_drag_is_one_undo_step_and_never_jumps() {
    let mut s = Stage::new("macro");
    let tone = |s: &mut Stage| s.studio().view().project.tracks[0].patch.macros[0];
    let start = tone(&mut s);
    let slider = s.find(Role::Slider, "Tone");
    let low = pos2(slider.center().x, slider.bottom() - 60.0);
    s.press(1, low);
    s.rest(2);
    assert_eq!(
        tone(&mut s),
        start,
        "landing far from the value changes nothing"
    );
    for i in 1..=10 {
        s.drag(1, low - vec2(0.0, 12.0 * i as f32));
    }
    let up = low - vec2(0.0, 120.0);
    s.lift(1, up);
    s.rest(2);
    let dragged = tone(&mut s);
    assert!(dragged > start + 0.2, "{start} {dragged}");
    s.tap(Role::Button, "Undo");
    assert_eq!(tone(&mut s), start, "the whole drag");
    s.tap(Role::Button, "Redo");
    assert_eq!(tone(&mut s), dragged);
}

#[test]
fn two_macros_follow_two_fingers() {
    let mut s = Stage::new("two macros");
    let macros = |s: &mut Stage| s.studio().view().project.tracks[0].patch.macros;
    let before = macros(&mut s);
    let (a, b) = (
        s.find(Role::Slider, "Tone").center(),
        s.find(Role::Slider, "Sustain").center(),
    );
    s.press(1, a);
    s.press(2, b);
    for i in 1..=8 {
        let y = 8.0 * i as f32;
        s.drag(1, a - vec2(0.0, y));
        s.drag(2, b + vec2(0.0, y));
    }
    s.lift(1, a);
    s.lift(2, b);
    let after = macros(&mut s);
    assert!(after[0] > before[0] + 0.1, "{before:?} {after:?}");
    assert!(after[5] < before[5] - 0.1, "{before:?} {after:?}");
}

#[test]
fn shortcuts_work_but_not_while_typing() {
    let mut s = Stage::new("shortcuts");
    s.key(Modifiers::NONE, Key::Space);
    assert_eq!(s.state(), TransportState::Playing);
    s.key(Modifiers::NONE, Key::Space);
    assert_eq!(s.state(), TransportState::Stopped);
    s.key(Modifiers::NONE, Key::C);
    assert!(s.studio().view().project.cycle.on);
    s.key(Modifiers::NONE, Key::K);
    assert!(s.studio().view().project.metronome.on);
    s.key(Modifiers::COMMAND, Key::Z);
    s.key(Modifiers::COMMAND, Key::Z);
    assert!(!s.studio().view().project.cycle.on);
    s.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert!(s.studio().view().project.cycle.on, "redo");
    s.key(Modifiers::NONE, Key::Num2);
    assert_eq!(s.ui.state.view, View::Arrange);
    s.key(Modifiers::NONE, Key::Num1);

    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(3);
    // The name field is the first thing in the sheet.
    s.tap_at(pos2(200.0, widgets::Sheet::HEAD + 32.0));
    let typed = Event::Text("Rainy C k 2".into());
    s.frame(vec![typed]);
    s.key(Modifiers::NONE, Key::Space);
    assert_eq!(
        s.state(),
        TransportState::Stopped,
        "a space is just a space"
    );
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.studio().view().project.name, "Rainy C k 2");
}

#[test]
fn arrows_and_enter_belong_to_what_is_selected_in_arrange() {
    let mut s = Stage::new("arrows");
    let template = Template::SlowSoul;
    s.studio().dispatch(Action::NewProject { template });
    s.key(Modifiers::NONE, Key::Num2);
    s.rest(3);
    let armed = |s: &mut Stage| s.studio().view().armed;
    let before = armed(&mut s);
    s.key(Modifiers::NONE, Key::ArrowUp);
    assert_ne!(armed(&mut s), before, "nothing selected: walk the tracks");
    let before = armed(&mut s);

    let tracks = &s.studio().view().project.tracks;
    let bass = tracks
        .iter()
        .find(|t| t.patch.category == Category::Bass)
        .unwrap();
    let (track, region) = (bass.id, bass.regions[0].id);
    s.ui.state.selected = Selection::of(region);
    s.rest(2);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.ui.state.open_region, Some(region), "Enter opens it");

    s.rest(3);
    let armed_by_editor = armed(&mut s);
    assert_eq!(armed_by_editor, Some(track));
    assert_ne!(before, armed_by_editor);
    let note = s
        .studio()
        .view()
        .project
        .tracks
        .iter()
        .find(|t| t.id == track)
        .unwrap()
        .regions[0]
        .notes[0]
        .clone();
    s.ui.state.selected_notes = vec![note.id];
    s.rest(2);
    s.key(Modifiers::NONE, Key::ArrowUp);
    let track = s
        .studio()
        .view()
        .project
        .tracks
        .iter()
        .find(|t| t.id == track)
        .unwrap();
    let raised = track.regions[0]
        .notes
        .iter()
        .find(|n| n.id == note.id)
        .unwrap();
    assert_eq!(raised.key, note.key + 1);
    assert_eq!(
        armed(&mut s),
        armed_by_editor,
        "the guitar stays where it was"
    );
}

/// Beside the sounds there is little room at 1180 pixels: a shorter sentence, not half of the long one.
#[test]
fn an_app_that_knocks_says_it_in_a_whole_sentence() {
    for (screen, words) in [
        (SCREEN, "Claude wants to connect."),
        (vec2(1180.0, 720.0), "Claude wants in."),
    ] {
        let mut s = Stage::new(&format!("knock {}", screen.x));
        s.screen = screen;
        s.ui.pretend.knock = true;
        s.rest(3);
        assert!(s.has(words), "{:?}", s.controls);
    }
}

/// The arrows belong to the menu that is open, not to the tracks behind it.
#[test]
fn arrows_leave_the_track_alone_behind_a_menu() {
    let mut s = Stage::new("arrows and menus");
    let template = Template::SlowSoul;
    s.studio().dispatch(Action::NewProject { template });
    s.rest(3);
    let armed = |s: &mut Stage| s.studio().view().armed;
    let before = armed(&mut s);
    for popup in [Popup::Tracks, Popup::Record, Popup::Click, Popup::Tempo] {
        s.ui.popup = Some(popup);
        s.rest(20);
        s.key(Modifiers::NONE, Key::ArrowDown);
        s.key(Modifiers::NONE, Key::ArrowUp);
        s.key(Modifiers::NONE, Key::ArrowUp);
        assert_eq!(armed(&mut s), before, "{popup:?}");
        s.ui.popup = None;
        s.rest(3);
    }
    s.ui.state.board = true;
    s.rest(3);
    s.ui.play.board.pretend_menu(true);
    s.rest(20);
    s.key(Modifiers::NONE, Key::ArrowDown);
    assert_eq!(armed(&mut s), before, "the instruments");
    s.key(Modifiers::NONE, Key::Escape);
    s.rest(3);
    s.key(Modifiers::NONE, Key::ArrowDown);
    assert_ne!(armed(&mut s), before, "now they walk through the tracks");
}

#[test]
fn sheets_close_easily_and_shield_what_is_under_them() {
    let mut s = Stage::new("sheets");
    let open = |s: &mut Stage| {
        s.ui.state.sheet = Some(OpenSheet::Songs);
        s.rest(3);
    };
    open(&mut s);
    // A finger on the dimmed neck must not play it.
    s.press(1, neck(9, 3));
    s.rest(2);
    assert!(s.sounding().is_empty());
    s.lift(1, neck(9, 3));
    s.rest(3);
    assert_eq!(s.ui.state.sheet, None, "tapping outside closes it");
    open(&mut s);
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.sheet, None);
    open(&mut s);
    s.tap(Role::Button, "Close");
    assert_eq!(s.ui.state.sheet, None);
    s.press(1, neck(9, 3));
    s.rest(2);
    assert_eq!(s.sounding(), [64], "and then the neck works again");
}

#[test]
fn a_new_song_asks_before_it_replaces_unsaved_work() {
    let mut s = Stage::new("unsaved");
    s.tap(Role::Button, "Next sound");
    let mine = s.preset();
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(3);
    s.tap(Role::Button, "Slow soul");
    assert_eq!(s.studio().view().project.tracks.len(), 1, "it asks first");
    s.tap(Role::Button, "Cancel");
    assert_eq!(s.preset(), mine);
    s.tap(Role::Button, "Slow soul");
    s.tap(Role::Button, "Don't save");
    assert_eq!(s.studio().view().project.tracks.len(), 4);
    assert_eq!(s.ui.state.sheet, None, "and shows the new song");
    // Nothing has changed since, so there is nothing to ask.
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(3);
    s.tap(Role::Button, "Just play");
    assert_eq!(s.studio().view().project.tracks.len(), 1);
}

#[test]
fn saving_first_keeps_the_old_song_on_disk() {
    let mut s = Stage::new("save first");
    let name = "Keep me".to_string();
    s.studio().dispatch(Action::RenameProject { name });
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(3);
    s.tap(Role::Button, "Slow soul");
    s.tap(Role::Button, "Save first");
    for _ in 0..500 {
        if s.studio().view().project.tracks.len() == 4 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
        s.rest(1);
    }
    assert_eq!(s.studio().view().project.tracks.len(), 4);
    assert!(s.folder.join("songs").join("Keep me.roadie.json").exists());
}

/// A song in the songs folder, as another computer or a friend would put it there.
fn put_song(songs: &std::path::Path, title: &str) -> PathBuf {
    let mut session = rh_session::Session::new();
    let name = title.to_string();
    session.dispatch(Action::RenameProject { name });
    std::fs::create_dir_all(songs).unwrap();
    let path = songs.join(format!("{title}.roadie.json"));
    std::fs::write(&path, session.to_json()).unwrap();
    path
}

fn open_song(s: &mut Stage) -> String {
    s.studio().view().project.name.clone()
}

/// An answer to the question whether to save this song first.
const SAVE_FIRST: &str = "Don't save";

/// Started by opening a song file: the last song is back already.
#[test]
fn starting_with_a_song_file_asks_about_the_last_song() {
    let mut s = Stage::new("start with file");
    let name = "Mine".to_string();
    s.studio().dispatch(Action::RenameProject { name });
    let start = |s: &mut Stage| {
        let mut path = None;
        s.restart(|places| path = Some(put_song(&places.songs, "Theirs")));
        s.ui.songs.ask_to_open(path.unwrap());
        s.rest(20);
        assert!(s.has(SAVE_FIRST), "{:?}", s.controls);
        assert_eq!(open_song(s), "Mine");
    };
    start(&mut s);
    s.tap(Role::Button, "Cancel");
    s.rest(20);
    assert!(!s.has(SAVE_FIRST));
    assert_eq!(open_song(&mut s), "Mine");
    assert!(s.studio().has_unsaved_changes());

    start(&mut s);
    s.tap(Role::Button, "Save first");
    s.until("theirs", |s| s.view().project.name == "Theirs");
    assert!(s.folder.join("songs/Mine.roadie.json").exists());

    // Now nothing is unsaved, so there is nothing to ask.
    s.restart(|_| {});
    assert_eq!(open_song(&mut s), "Theirs");
    let mine = s.folder.join("songs/Mine.roadie.json");
    s.ui.songs.ask_to_open(mine);
    s.rest(1);
    assert!(!s.has(SAVE_FIRST));
    s.until("mine", |s| s.view().project.name == "Mine");
    assert!(!s.studio().has_unsaved_changes());
}

/// Reading the other one can take a while, and until it is there the player goes on with this one.
#[test]
fn a_change_made_while_another_song_is_read_is_asked_about() {
    let mut s = Stage::new("change meanwhile");
    let name = "Mine".to_string();
    s.studio().dispatch(Action::RenameProject { name });
    s.studio().save();
    s.until("the save", |s| !s.has_unsaved_changes());
    let theirs = put_song(&s.folder.join("songs"), "Theirs");
    s.ui.songs.ask_to_open(theirs);
    // Nothing is unsaved, so it is asked for at once. What comes of it is heard before the next picture.
    s.rest(1);
    s.studio().dispatch(Action::SetTempo { bpm: 91.0 });
    let wait_for_the_question = |s: &mut Stage| {
        for _ in 0..500 {
            if s.has(SAVE_FIRST) || open_song(s) == "Theirs" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
            s.rest(1);
        }
        assert_eq!(open_song(s), "Mine");
        s.rest(20);
        assert!(s.has(SAVE_FIRST), "{:?}", s.controls);
    };
    wait_for_the_question(&mut s);
    // It is read once more, and once more there is a change.
    let answer = s.find(Role::Button, "Don't save").center();
    s.press(1, answer);
    s.lift(1, answer);
    s.studio().dispatch(Action::SetTempo { bpm: 92.0 });
    wait_for_the_question(&mut s);
    s.tap(Role::Button, "Don't save");
    s.until("theirs", |s| s.view().project.name == "Theirs");
    assert!(!s.studio().has_unsaved_changes());
}

#[test]
fn a_file_that_is_no_song_does_not_cost_the_last_song() {
    let mut s = Stage::new("start with junk");
    let name = "Mine".to_string();
    s.studio().dispatch(Action::RenameProject { name });
    s.restart(|_| {});
    let junk = s.folder.join("junk.roadie.json");
    std::fs::write(&junk, "{}").unwrap();
    s.ui.songs.ask_to_open(junk);
    s.rest(20);
    s.tap(Role::Button, "Don't save");
    for _ in 0..500 {
        if s.controls.iter().any(|c| c.0 == Role::Status) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
        s.rest(1);
    }
    assert!(s.controls.iter().any(|c| c.0 == Role::Status), "says why");
    assert_eq!(open_song(&mut s), "Mine");
    assert!(s.studio().has_unsaved_changes());
}

/// One question after the other, and none of them answers the other one.
#[test]
fn a_song_that_was_held_back_waits_until_the_file_is_open() {
    let mut s = Stage::new("start held back");
    let name = "Mine".to_string();
    s.studio().dispatch(Action::RenameProject { name });
    for answer in ["Cancel", "Save first"] {
        let mut path = None;
        s.restart(|places| path = Some(put_song(&places.songs, "Theirs")));
        s.studio().pretend_held_back("Heavy");
        s.ui.songs.ask_to_open(path.unwrap());
        s.rest(20);
        assert!(s.has(SAVE_FIRST) && !s.has("Open it anyway"));
        s.tap(Role::Button, answer);
        if answer != "Cancel" {
            s.until("theirs", |s| s.view().project.name == "Theirs");
        }
        s.rest(20);
        assert!(!s.has(SAVE_FIRST) && s.has("Open it anyway"));
        assert!(s.studio().held_back().is_some(), "nobody has decided");
    }
}

/// It is kept elsewhere, so the empty song in its place may go.
#[test]
fn a_song_file_opens_at_once_when_the_last_song_did_not() {
    let mut s = Stage::new("start newer");
    let mut path = None;
    s.restart(|places| {
        path = Some(put_song(&places.songs, "Theirs"));
        let song = r#"{"version":999,"name":"Mine"}"#;
        let last = serde_json::json!({ "path": null, "unsaved": true, "song": song });
        std::fs::write(&places.recovery, last.to_string()).unwrap();
    });
    s.ui.songs.ask_to_open(path.unwrap());
    s.until("theirs", |s| s.view().project.name == "Theirs");
    let kept = s.folder.join("song left behind.roadie.json");
    assert!(std::fs::read_to_string(kept).unwrap().contains("Mine"));
}

/// Nothing opens during a recording, so nothing is asked, and the sheet does not close as if it had.
#[test]
fn the_songs_sheet_waits_for_the_end_of_a_recording() {
    let mut s = Stage::new("sheet recording");
    // So that the whole sheet is in sight.
    s.screen.y = 1800.0;
    put_song(&s.folder.join("songs"), "Theirs");
    // First without and then with something to save.
    for unsaved in [false, true] {
        if unsaved {
            s.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        }
        assert_eq!(s.studio().has_unsaved_changes(), unsaved);
        s.studio().dispatch(Action::RecordOnFirstNote);
        s.rest(4);
        s.studio().touch_on(1, 60, 100, 0);
        s.until("the recording", |s| s.view().recording.is_some());
        s.ui.state.sheet = Some(OpenSheet::Songs);
        s.rest(3);
        s.until("the list", |s| !s.recent_songs().is_empty());
        for wish in ["Slow soul", "Open Theirs", "Browse for a song"] {
            s.wait(30.0);
            assert!(!s.says("Finish recording first."));
            s.tap(Role::Button, wish);
            assert!(s.says("Finish recording first."), "{wish}");
            assert!(!s.has(SAVE_FIRST), "{wish}");
            assert_eq!(s.ui.state.sheet, Some(OpenSheet::Songs), "{wish}");
        }
        assert_eq!(open_song(&mut s), "Untitled");
        s.studio().dispatch(Action::PlayStop);
        s.until("the end", |s| s.view().recording.is_none());
        s.studio().touch_off(1);
        // The take is in the song now. Without it nothing is unsaved.
        s.studio().dispatch(Action::NewProject {
            template: Template::JustPlay,
        });
    }
}

/// The first note comes while the question is still there. No answer to it would open anything any more.
#[test]
fn a_question_about_the_song_goes_away_when_a_recording_begins() {
    let mut s = Stage::new("recording meanwhile");
    s.studio().dispatch(Action::SetTempo { bpm: 91.0 });
    s.studio().dispatch(Action::RecordOnFirstNote);
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(3);
    s.tap(Role::Button, "Slow soul");
    assert!(s.has(SAVE_FIRST), "waiting for a note is no recording yet");
    s.studio().touch_on(1, 60, 100, 0);
    s.until("the recording", |s| s.view().recording.is_some());
    assert!(!s.has(SAVE_FIRST) && s.says("Finish recording first."));
    assert_eq!(s.ui.state.sheet, Some(OpenSheet::Songs));
}

/// Both versions can be reached afterwards, and only the open one is marked.
#[test]
fn the_sheet_shows_both_versions_after_a_song_was_changed_elsewhere() {
    let mut s = Stage::new("sheet both");
    s.screen.y = 1800.0;
    let name = "Mine".to_string();
    s.studio().dispatch(Action::RenameProject { name });
    s.studio().save();
    s.until("the save", |s| !s.has_unsaved_changes());
    let mut theirs = rh_session::Session::new();
    let name = "Theirs".into();
    theirs.dispatch(Action::RenameProject { name });
    let songs = s.folder.join("songs");
    std::fs::write(songs.join("Mine.roadie.json"), theirs.to_json()).unwrap();
    s.studio().dispatch(Action::SetTempo { bpm: 91.0 });
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(3);
    s.tap(Role::Button, "Save");
    s.until("the other save", |s| !s.has_unsaved_changes());
    s.wait(30.0);
    s.until("the list", |s| s.recent_songs().len() == 2);
    assert!(s.has("Song: Mine, Saved"));
    // The row of the open song does nothing.
    s.tap(Role::Button, "Open Mine 2");
    s.rest(20);
    assert_eq!(s.ui.state.sheet, Some(OpenSheet::Songs));
    s.tap(Role::Button, "Open Mine");
    s.until("theirs", |s| s.view().project.name == "Theirs");
    assert_eq!(s.ui.state.sheet, None);
}

#[test]
fn separate_tracks_are_counted_and_can_be_cancelled_by_key() {
    let mut s = Stage::new("separate tracks");
    // Where the least is to be had, the three cards still stand side by side.
    s.screen = vec2(1180.0, 720.0);
    let template = Template::SlowSoul;
    s.studio().dispatch(Action::NewProject { template });
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(20);
    let cards = ["Audio (WAV)", "Notes (MIDI)", "Separate tracks"];
    let cards = cards.map(|name| s.find(Role::Button, name));
    assert!(cards.iter().all(|c| c.top() == cards[0].top()));
    assert!(cards.windows(2).all(|c| c[0].right() <= c[1].left()));
    let song = s.studio().view().project.clone();

    s.tap(Role::Button, "Separate tracks");
    let making = |s: &Stage, words: &str| {
        let mut shown = s.controls.iter();
        shown.any(|c| c.0 == Role::ProgressIndicator && c.1.starts_with(words))
    };
    let until = |s: &mut Stage, done: &dyn Fn(&mut Stage) -> bool| {
        for _ in 0..5000 {
            if done(s) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
            s.rest(1);
        }
        panic!("nothing came of it: {:?}", s.controls);
    };
    until(&mut s, &|s| making(s, "Track 1 of "));
    let cancel = s.find(Role::Button, "Cancel");
    assert!(cancel.width() >= 47.9 && cancel.height() >= 47.9);
    // Closing the sheet and coming back changes nothing about it.
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.state.sheet, None);
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(20);
    assert!(making(&s, "Track "));
    let on_cancel = |s: &Stage| {
        let focused = s.ctx.memory(|m| m.focused());
        let response = focused.and_then(|id| s.ctx.read_response(id));
        response.is_some_and(|r| r.rect.center() == s.find(Role::Button, "Cancel").center())
    };
    for _ in 0..60 {
        if on_cancel(&s) {
            break;
        }
        s.key(Modifiers::NONE, Key::Tab);
    }
    assert!(on_cancel(&s), "Tab leads there");
    s.key(Modifiers::NONE, Key::Enter);
    until(&mut s, &|s| s.studio().exporting().is_none());
    s.rest(2);
    assert!(!s.has("Cancel") && !s.has("Show in folder"));
    assert!(s.studio().view().project == song);

    // What is finished behind a closed sheet is still there when it opens again.
    let tracks = s.studio().view().project.tracks.clone();
    for region in tracks.iter().flat_map(|t| &t.regions) {
        let (region, len) = (region.id, PPQ);
        s.studio().dispatch(Action::ResizeRegion { region, len });
    }
    s.tap(Role::Button, "Separate tracks");
    s.key(Modifiers::NONE, Key::Escape);
    until(&mut s, &|s| s.studio().exporting().is_none());
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(20);
    assert!(s.has("Show in folder"), "{:?}", s.controls);
}

#[test]
fn everything_touchable_is_big_enough() {
    let mut s = Stage::new("sizes");
    let check = |s: &mut Stage, what: &str| {
        s.rest(3);
        for (role, name, rect) in &s.controls {
            if matches!(
                role,
                Role::Button | Role::RadioButton | Role::Slider | Role::Switch
            ) {
                let (w, h) = (rect.width(), rect.height());
                assert!(w >= 47.9 && h >= 47.9, "{what}: {name} is {w} x {h}");
            }
        }
    };
    check(&mut s, "Play");
    s.ui.state.board = true;
    check(&mut s, "Pedalboard");
    full_board(&mut s);
    check(&mut s, "Full pedalboard");
    s.ui.state.board = false;
    check(&mut s, "Changed sliders");
    pin_a_song(&mut s);
    check(&mut s, "Pinned song");
    s.ui.play.search.open();
    s.ui.play.search.typed = "feel".into();
    check(&mut s, "Which song?");
    s.ui.play.search.typed = "nothing like it".into();
    check(&mut s, "Song not found");
    s.ui.play.search.open = false;
    for view in [View::Arrange, View::Mix] {
        s.ui.state.view = view;
        check(&mut s, &format!("{view:?}"));
    }
    s.ui.state.view = View::Play;
    for command in [RemoteCommand::Stomp3, RemoteCommand::Stomp6] {
        s.studio().dispatch(Action::RunRemote { command });
    }
    check(&mut s, "Sliders that are off");
    s.ui.play.pretend.stations = stations(&mut s);
    own_sound(&mut s, "Dusty tape");
    for shelf in [play::Shelf::Mine, play::Shelf::Radio] {
        s.ui.play.shelf = Some(shelf);
        check(&mut s, &format!("{shelf:?}"));
    }
    s.screen = vec2(1180.0, 720.0);
    s.ui.play.shelf = Some(play::Shelf::Radio);
    check(&mut s, "Roadie Radio on a small screen, with a song");
    s.ui.state.board = true;
    check(&mut s, "Pedalboard on a small screen, with a song");
    s.ui.play.pinned = None;
    check(&mut s, "Pedalboard on a small screen");
    s.ui.state.board = false;
    check(&mut s, "Roadie Radio on a small screen");
    s.studio().open_tuner();
    check(&mut s, "Tuner on a small screen");
    s.screen = SCREEN;
    check(&mut s, "Tuner");
    s.tap(Role::Button, "Tuner settings: Standard, Guitar, A = 440 Hz");
    check(&mut s, "Tuner settings");
    s.key(Modifiers::NONE, Key::Escape);
    s.studio().close_tuner();
    for popup in [Popup::Tempo, Popup::Record, Popup::Click] {
        s.ui.popup = Some(popup);
        check(&mut s, &format!("{popup:?}"));
    }
    s.ui.popup = None;
    s.ui.state.sheet = Some(OpenSheet::Songs);
    check(&mut s, "Songs");
    s.ui.state.sheet = Some(OpenSheet::Credits);
    check(&mut s, "Credits");
    s.ui.state.sheet = Some(OpenSheet::Guitar);
    for tab in [
        guitar::Tab::Guitar,
        guitar::Tab::Playing,
        guitar::Tab::HandsFree,
        guitar::Tab::Sound,
    ] {
        s.ui.guitar.tab = tab;
        check(&mut s, &format!("{tab:?}"));
    }
}

#[test]
fn a_resting_interface_does_not_repaint() {
    let mut s = Stage::new("resting");
    s.rest(200);
    s.studio().tick();
    let input = RawInput {
        time: Some(s.time + 60.0),
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
        ..RawInput::default()
    };
    let (ctx, ui) = (s.ctx.clone(), &mut s.ui);
    let studio = s.studio.as_mut().unwrap();
    let mut wait = std::time::Duration::ZERO;
    for i in 0..5 {
        let input = RawInput {
            time: Some(input.time.unwrap() + i as f64),
            ..input.clone()
        };
        let mut output = ctx.run_ui(input, |root| ui.show(root, studio));
        output.textures_delta.clear();
        wait = output
            .viewport_output
            .values()
            .next()
            .unwrap()
            .repaint_delay;
    }
    assert!(wait > std::time::Duration::from_millis(900), "{wait:?}");
}

#[test]
fn the_tempo_can_be_nudged_tapped_and_typed() {
    let mut s = Stage::new("tempo");
    let tempo = |s: &mut Stage| s.studio().view().project.tempo;
    s.tap(Role::Button, "Tempo 86, 4/4");
    s.tap(Role::Button, "Faster");
    assert_eq!(tempo(&mut s), 87.0);
    let plus = s.find(Role::Button, "Faster").center();
    s.press(1, plus);
    s.rest(60);
    s.lift(1, plus);
    assert!(tempo(&mut s) > 92.0, "holding goes on: {}", tempo(&mut s));

    let pad = s.find(Role::Button, "Tap the beat").center();
    for _ in 0..5 {
        s.press(1, pad);
        s.lift(1, pad);
        s.rest(28); // 30 frames in all, half a second.
    }
    assert_eq!(tempo(&mut s), 120.0);

    let field = s.find(Role::Button, "Faster").left_center() - vec2(150.0, 0.0);
    s.tap_at(field);
    s.frame(vec![Event::Text("92,5".into())]);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(tempo(&mut s), 92.5);
    s.tap(Role::RadioButton, "6/8");
    let sig = s.studio().view().project.time_sig;
    assert_eq!((sig.num, sig.den), (6, 8));
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.ui.popup, None);
}

#[test]
fn the_guitar_sheet_changes_how_the_guitar_is_read() {
    let mut s = Stage::new("guitar sheet");
    let input = |s: &mut Stage| s.studio().view().input;
    s.ui.state.sheet = Some(OpenSheet::Guitar);
    s.rest(3);
    s.tap(Role::RadioButton, "Mode II");
    assert_eq!(input(&mut s).mode, ModeSetting::Multi);
    s.tap(Role::Button, "Automatic");
    assert_eq!(input(&mut s).mode, ModeSetting::Auto);
    s.tap(Role::RadioButton, "Tuning and feel");
    s.tap(Role::RadioButton, "Drop D");
    assert_eq!(input(&mut s).tuning, [64, 59, 55, 50, 45, 38]);
    s.tap(Role::Button, "String 1, lower");
    assert_eq!(input(&mut s).tuning[0], 63);
    s.tap(Role::Button, "Capo, more");
    assert_eq!(input(&mut s).transpose, 1);
    s.tap(Role::RadioButton, "Hands-free");
    s.tap(Role::Switch, "Use the two lowest strings as a remote");
    assert!(input(&mut s).fret_remote);
}

#[test]
fn a_pedal_learns_a_command_and_forgets_it() {
    let mut s = Stage::new("learn");
    s.ui.state.sheet = Some(OpenSheet::Guitar);
    s.ui.guitar.tab = guitar::Tab::HandsFree;
    s.rest(3);
    s.tap(Role::Button, "Learn: Record");
    assert_eq!(s.studio().view().learning, Some(RemoteCommand::Record));
    s.rig.engine.midi(&[0xB0, 80, 127]);
    s.rest(4);
    assert_eq!(s.studio().view().learning, None);
    assert_eq!(s.studio().view().mappings.len(), 1);
    s.tap(Role::Button, "Forget the control for Record");
    assert!(s.studio().view().mappings.is_empty());
    s.tap(Role::Button, "Learn: Undo");
    s.tap(Role::Button, "Close");
    assert_eq!(s.studio().view().learning, None, "closing stops waiting");
}

// ---------------------------------------------------------------- the tuner

impl Stage {
    /// Pluck a string in position III and let it ring for a while, this many cents off. The tuner listens
    /// to real time and the words change with the frames, so a slow computer takes longer to draw enough of them.
    fn ring(&mut self, string: u8, key: u8, cents: f32, seconds: f32) {
        let bend = (8192.0 + cents / 4800.0 * 8192.0).round() as u16;
        let bend = [0xE0 | string, (bend & 127) as u8, (bend >> 7) as u8];
        self.rig.engine.midi(&bend);
        self.rig.engine.midi(&[0x90 | string, key, 60]);
        let start = std::time::Instant::now();
        let enough = (seconds * 60.0) as usize;
        let mut frames = 0;
        while start.elapsed().as_secs_f32() < seconds || frames < enough {
            frames += 1;
            self.rig.engine.midi(&bend);
            self.rest(1);
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
    }
}

fn position_three(s: &mut Stage) {
    let config = InputConfig {
        mode: ModeSetting::Mpe,
        ..InputConfig::default()
    };
    s.studio().dispatch(Action::SetInput { config });
    s.rest(2);
}

#[test]
fn the_tuner_says_what_to_do_and_holds_a_string() {
    let mut s = Stage::new("tuner");
    position_three(&mut s);
    s.studio().open_tuner();
    s.rest(3);
    assert!(!s.has("Tone"), "it takes the place of the view");
    assert!(s.has("Plug in your guitar"), "{:?}", s.controls);
    let ears = Some(tuner::Ears::Guitar);
    tuner::pretend(
        &s.ctx,
        tuner::Pretend {
            ears,
            ..Default::default()
        },
    );
    // Words change after a moment, so that they never flicker.
    s.rest(12);
    assert!(s.has("Pluck a string"), "{:?}", s.controls);
    s.ring(5, 45, -20.0, 0.5);
    assert!(s.has("A2: Tighten"), "{:?}", s.controls);
    s.ring(5, 45, 15.0, 0.6);
    assert!(s.has("A2: Loosen"), "{:?}", s.controls);
    s.ring(5, 45, 0.5, 1.2);
    assert!(s.has("A2: In tune"), "{:?}", s.controls);

    s.tap(Role::Button, "String 6, E2");
    assert_eq!(s.studio().tuner_choice(), rh_tuner::Choice::String(6));
    assert!(s.has("E2: Pluck this string"), "{:?}", s.controls);
    s.tap(Role::Button, "String 6, E2");
    assert_eq!(s.studio().tuner_choice(), rh_tuner::Choice::Auto);
    assert!(s.sounding().is_empty() || s.studio().tuner_is_open());
    s.tap(Role::Button, "Close");
    assert!(!s.studio().tuner_is_open());
    assert!(s.has("Tone"));
}

#[test]
fn the_tuner_is_set_up_in_one_small_panel() {
    let mut s = Stage::new("tuner settings");
    s.studio().open_tuner();
    s.rest(3);
    s.tap(Role::Button, "Tuner settings: Standard, Guitar, A = 440 Hz");
    s.tap(Role::Button, "Pitch of A, more");
    s.tap(Role::Button, "Pitch of A, more");
    assert_eq!(s.studio().tuner_reference(), 442.0);
    s.tap(Role::Button, "Tuning, next");
    assert_eq!(
        s.studio().view().input.tuning,
        [64, 59, 55, 50, 45, 38],
        "drop D"
    );
    assert!(s.has("String 6, D2"));
    s.tap(Role::Switch, "Sweetened");
    assert!(s.studio().tuner_is_sweetened());
    s.tap(Role::Switch, "Any note");
    assert_eq!(s.studio().tuner_choice(), rh_tuner::Choice::Chromatic);
    s.key(Modifiers::NONE, Key::Escape);
    assert!(s.studio().tuner_is_open(), "Escape closes the panel first");
    assert!(s.has("Tuner settings: Any note, Guitar, A = 442 Hz"));
    s.key(Modifiers::NONE, Key::Escape);
    assert!(!s.studio().tuner_is_open());
}

// ---------------------------------------------------------------- the sound browser

fn own_sound(s: &mut Stage, name: &str) {
    let mut patch = s.studio().catalog().patches[2].clone();
    (patch.id, patch.name) = (String::new(), name.into());
    s.studio().dispatch(Action::SaveSound { patch });
}

/// Two stations made of sounds that exist, and one sound that does not.
fn stations(s: &mut Stage) -> Vec<Station> {
    let catalog = s.studio().catalog();
    let sound = |preset: &str, role, hint: &str| StationSound {
        tone: None,
        preset: preset.into(),
        role,
        hint: hint.into(),
    };
    let ids: Vec<&str> = catalog.patches.iter().map(|p| p.id.as_str()).collect();
    let station = |name: &str, sounds, groove: Option<String>| Station {
        id: name.to_lowercase(),
        name: name.into(),
        music: "Something with a beat".into(),
        sounds,
        groove,
    };
    let first = vec![
        sound(ids[0], StationRole::Chords, "hold big chords"),
        sound("not-in-this-version", StationRole::Lead, "nothing"),
    ];
    let second = vec![
        sound("nylon-evening", StationRole::Lead, "answer the singer"),
        sound(ids[4], StationRole::Bass, "steady eighths"),
    ];
    vec![
        station("First FM", first, None),
        station("Second FM", second, Some(catalog.grooves[0].id.clone())),
        station(
            "Nothing FM",
            vec![sound("gone", StationRole::Bass, "")],
            None,
        ),
    ]
}

#[test]
fn a_station_brings_its_sounds_and_a_drummer() {
    let mut s = Stage::new("stations");
    assert!(!s.has("Roadie Radio") || !s.studio().catalog().stations.is_empty());
    s.ui.play.pretend.stations = stations(&mut s);
    s.rest(2);
    s.tap(Role::RadioButton, "Roadie Radio");
    assert!(s.has("First FM") && s.has("Second FM"));
    assert!(
        !s.has("Nothing FM"),
        "without any of its sounds it is left out"
    );
    assert!(!s.has("Add drummer"), "this one has no pattern");
    s.tap(Role::RadioButton, "Second FM");
    s.tap(Role::RadioButton, "Nylon Evening");
    assert_eq!(s.preset(), "nylon-evening");
    assert!(s.has("Second FM"), "the stations stay open");
    s.tap(Role::Button, "Add drummer");
    let project = &s.studio().view().project;
    let drums = project.tracks.last().unwrap();
    assert_eq!(drums.patch.category, Category::Drums);
    let bar = project.time_sig.bar_ticks();
    let region = &drums.regions[0];
    assert_eq!((region.start, region.len), (0, 32 * bar));
    let (tempo, groove) = (project.tempo, s.studio().catalog().grooves[0].tempo);
    assert_eq!(tempo, groove, "an empty song takes the drummer's tempo");
    assert!(s.has("Drummer added"));
    s.tap(Role::Button, "Undo");
    assert!(s.has("Add drummer"), "and can be asked again");
    // A sound from elsewhere brings its own shelf.
    let track = s.studio().view().armed.unwrap();
    let mut others = s.studio().catalog().patches.iter();
    let preset = others.rfind(|p| p.category == Category::Pads);
    let preset = preset.unwrap().id.clone();
    s.studio().dispatch(Action::SetPreset { track, preset });
    s.rest(3);
    assert!(!s.has("Second FM"));
}

#[test]
fn own_sounds_are_saved_renamed_and_deleted() {
    let mut s = Stage::new("own sounds");
    s.tap(Role::RadioButton, "My sounds");
    s.tap(Role::Button, "Keep this sound");
    // It can be named at once.
    s.key(Modifiers::NONE, Key::Escape);
    let mine = |s: &mut Stage| s.studio().view().my_sounds.clone();
    assert_eq!(mine(&mut s).len(), 1);
    let name = mine(&mut s)[0].name.clone();
    assert!(s.has("Saved"), "nothing to save twice: {:?}", s.controls);
    let tone = s.find(Role::Slider, "Tone").center();
    s.press(1, tone);
    (1..=8).for_each(|i| s.drag(1, tone - vec2(0.0, 8.0 * i as f32)));
    s.lift(1, tone);
    s.rest(3);
    let before = mine(&mut s)[0].macros[0];
    s.tap(Role::Button, "Save changes");
    assert_ne!(mine(&mut s)[0].macros[0], before);
    assert_eq!(mine(&mut s).len(), 1, "in its place");

    s.tap(Role::Button, &format!("More for {name}"));
    s.tap(Role::MenuItem, "Rename");
    s.frame(vec![Event::Text("Porch at night".into())]);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(mine(&mut s)[0].name, "Porch at night");
    s.tap(Role::Button, "More for Porch at night");
    s.tap(Role::MenuItem, "Make a copy");
    s.frame(vec![Event::Text("Porch by day".into())]);
    s.tap(Role::Button, "Done");
    let names = |s: &mut Stage| mine(s).iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&mut s), ["Porch at night", "Porch by day"]);
    s.tap(Role::Button, "More for Porch at night");
    s.tap(Role::MenuItem, "Delete");
    assert_eq!(names(&mut s), ["Porch by day"]);
    s.tap(Role::Button, "Put it back");
    assert_eq!(names(&mut s).len(), 2);
    assert!(!s.has("Put it back"));
}

#[test]
fn neck_and_knobs_stay_when_a_sound_is_asked_for() {
    for screen in [SCREEN, vec2(1180.0, 720.0)] {
        let mut s = Stage::new(&format!("asking {}", screen.x));
        s.screen = screen;
        s.rest(3);
        let first = s.preset();
        s.tap(Role::Button, "Roadie");
        assert!(s.ui.state.ask.is_some());
        assert!(s.has("Sound design"), "the local panel opened");
        assert!(!s.has("Organ"), "the panel takes the place of the tiles");
        s.tap(Role::Button, "Next sound");
        assert_ne!(s.preset(), first);
        let panel = screen.x - ai::width(screen.x);
        for knob in MACRO_NAMES {
            let knob = s.find(Role::Slider, knob);
            assert!(knob.width() >= 48.0 && knob.height() >= 150.0, "{knob:?}");
            assert!(knob.right() <= panel + 0.1, "{knob:?}");
        }
        s.press(1, pos2(200.0, screen.y - 100.0));
        s.rest(1);
        assert_eq!(s.sounding().len(), 1, "the neck plays on");
        s.lift(1, pos2(200.0, screen.y - 100.0));
    }
}

// ---------------------------------------------------------------- the pedalboard

fn sound(s: &mut Stage) -> Patch {
    s.studio().view().project.tracks[0].patch.clone()
}

/// Every place taken, and every knob somewhere else than where the sound has it.
pub fn full_board(s: &mut Stage) {
    let track = s.studio().view().armed.unwrap();
    let mut patch = sound(s);
    patch.dirt = Dirt {
        kind: DirtKind::Fuzz,
        amount: 0.8,
        tone: 0.2,
    };
    patch.shape = Shape {
        amp: AmpKind::Stack,
        low: 0.5,
        mid: -0.4,
        high: 0.3,
        squash: 0.6,
        room: 0.7,
        ..patch.shape
    };
    patch.motion = MotionKind::Flanger;
    patch.macros = [0.11, 0.91, 0.83, 0.77, 0.69, 0.12];
    s.studio().dispatch(Action::SetSound { track, patch });
    s.studio().dispatch(Action::EndGesture);
    s.rest(2);
}

/// Drag a control up by so many pixels, in small steps. The finger stays down.
fn pull(s: &mut Stage, finger: u64, name: &str, up: f32) -> Pos2 {
    let from = s.find(Role::Slider, name).center();
    s.press(finger, from);
    for i in 1..=10 {
        s.drag(finger, from - vec2(0.0, up * i as f32 / 10.0));
    }
    from - vec2(0.0, up)
}

#[test]
fn the_pedalboard_takes_the_place_of_tiles_and_sliders() {
    for screen in [SCREEN, vec2(1180.0, 720.0)] {
        let mut s = Stage::new(&format!("board {}", screen.x));
        s.screen = screen;
        s.rest(3);
        let (name, ask) = (
            s.find(Role::Button, "Next sound"),
            s.find(Role::Button, "Roadie"),
        );
        s.tap(Role::RadioButton, "Pedalboard");
        assert!(s.ui.state.board);
        assert!(!s.has("Organ") && !s.has("Drive"), "{:?}", s.controls);
        assert_eq!(s.find(Role::Button, "Next sound"), name, "the name stays");
        assert_eq!(s.find(Role::Button, "Roadie"), ask);
        for unit in ["Leveller", "Amp", "Echo", "Space"] {
            let foot = s.find(Role::Switch, unit);
            assert!(foot.height() >= 64.0, "{unit}: {foot:?}");
            assert!(foot.right() <= screen.x, "{unit}: {foot:?}");
        }
        s.tap(Role::RadioButton, "Sounds");
        assert!(s.has("Organ") && s.has("Drive"));
    }
}

#[test]
fn footswitches_are_pressed_by_finger_and_by_key() {
    let mut s = Stage::new("footswitches");
    s.tap(Role::RadioButton, "Pedalboard");
    full_board(&mut s);
    let before = sound(&mut s);
    s.tap(Role::Switch, "Dirt");
    assert!(sound(&mut s).bypass.dirt, "off");
    assert_eq!(sound(&mut s).dirt, before.dirt, "with its settings kept");
    s.tap(Role::Switch, "Dirt");
    assert!(!sound(&mut s).bypass.dirt);
    let keys = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
    ];
    for key in keys {
        s.key(Modifiers::NONE, key);
    }
    let all_off = Bypass {
        leveler: true,
        dirt: true,
        amp: true,
        motion: true,
        echo: true,
        space: true,
    };
    assert_eq!(sound(&mut s).bypass, all_off);
    assert_eq!(s.ui.state.view, View::Play, "2 and 3 are footswitches here");
    s.tap(Role::Button, "Undo");
    assert!(
        !sound(&mut s).bypass.space,
        "each press is a step of its own"
    );
    assert!(sound(&mut s).bypass.echo);
}

#[test]
fn knobs_change_a_sound_while_it_rings() {
    let mut s = Stage::new("knobs");
    s.tap(Role::RadioButton, "Pedalboard");
    full_board(&mut s);
    let before = sound(&mut s);
    s.press(1, neck_below(true, 5, 3));
    s.rest(3);
    assert_eq!(s.sounding(), [60]);
    // Two other fingers on two knobs at the same time.
    let bass = pull(&mut s, 2, "Bass", -40.0);
    let room = pull(&mut s, 3, "Room", -40.0);
    assert_eq!(s.sounding(), [60], "the note goes on");
    let now = sound(&mut s);
    assert!(now.shape.low < before.shape.low - 0.2, "{:?}", now.shape);
    assert!(now.shape.room < before.shape.room - 0.1, "{:?}", now.shape);
    assert_eq!(
        now.shape.mid, before.shape.mid,
        "and nothing else has moved"
    );
    assert_eq!(now.macros, before.macros);
    s.lift(3, room);
    s.lift(2, bass);
    s.lift(1, neck_below(true, 5, 3));
    s.rest(3);
    s.tap(Role::Button, "Undo");
    assert_eq!(sound(&mut s), before, "one step");

    // Gain is the slider that is called Drive elsewhere.
    let end = pull(&mut s, 1, "Gain", -60.0);
    s.lift(1, end);
    s.rest(2);
    let gain = sound(&mut s).macros[1];
    assert!(gain < before.macros[1] - 0.2);
    s.tap(Role::RadioButton, "Sounds");
    let start = s.studio().catalog().patches[0].macros[1];
    s.tap(Role::Button, "Reset Drive");
    assert_eq!(sound(&mut s).macros[1], start, "where the sound has it");
    assert!(!s.has("Reset Drive"), "nothing to undo any more");
}

#[test]
fn a_tap_on_the_name_of_a_knob_leads_back() {
    let mut s = Stage::new("knob reset");
    s.tap(Role::RadioButton, "Pedalboard");
    let usual = sound(&mut s);
    assert!(!s.has("Reset Leveller amount"));
    let end = pull(&mut s, 1, "Leveller amount", 60.0);
    s.lift(1, end);
    s.rest(3);
    assert!(sound(&mut s).shape.squash > usual.shape.squash + 0.2);
    // A drag that begins on the name turns the knob and does not send it back.
    let foot = s.find(Role::Button, "Reset Leveller amount").center();
    let moved = sound(&mut s).shape.squash;
    s.press(1, foot);
    (1..=6).for_each(|i| s.drag(1, foot + vec2(0.0, 5.0 * i as f32)));
    s.lift(1, foot + vec2(0.0, 30.0));
    s.rest(3);
    let less = sound(&mut s).shape.squash;
    assert!(less < moved && less > usual.shape.squash, "{less}");
    s.tap(Role::Button, "Reset Leveller amount");
    assert_eq!(sound(&mut s).shape, usual.shape);
    s.tap(Role::Button, "Undo");
    assert_eq!(sound(&mut s).shape.squash, less, "a step of its own");
}

#[test]
fn places_on_the_board_are_filled_exchanged_and_emptied() {
    let mut s = Stage::new("kinds");
    s.tap(Role::RadioButton, "Pedalboard");
    let track = s.studio().view().armed.unwrap();
    let preset = "open-grand".into();
    s.studio().dispatch(Action::SetPreset { track, preset });
    s.rest(3);
    let bare = sound(&mut s);
    assert_eq!(bare.motion, MotionKind::None);
    // A place that is switched off comes on when something is put there.
    let command = RemoteCommand::Stomp2;
    s.studio().dispatch(Action::RunRemote { command });
    s.rest(2);
    s.tap(Role::Button, "Add dirt");
    assert!(!s.has("No dirt"), "there is nothing to take away");
    s.tap(Role::MenuItem, "Fuzz");
    let now = sound(&mut s);
    assert_eq!(now.dirt.kind, DirtKind::Fuzz);
    assert!(!now.bypass.dirt);
    s.tap(Role::Button, "Dirt: Fuzz");
    s.tap(Role::MenuItem, "Overdrive");
    assert_eq!(sound(&mut s).dirt.kind, DirtKind::Overdrive);
    s.tap(Role::Button, "Dirt: Overdrive");
    s.tap(Role::MenuItem, "No dirt");
    assert_eq!(sound(&mut s).dirt.kind, DirtKind::None);
    s.tap(Role::Button, "Undo");
    assert_eq!(sound(&mut s).dirt.kind, DirtKind::Overdrive);

    s.tap(Role::Button, "Add motion");
    s.tap(Role::MenuItem, "Tremolo");
    let now = sound(&mut s);
    assert_eq!(now.motion, MotionKind::Tremolo);
    assert!(now.macros[2] >= 0.3, "so much that it is heard");
    s.tap(Role::Button, "Amp: Add an amp");
    s.tap(Role::MenuItem, "Tweed");
    assert_eq!(sound(&mut s).shape.amp, AmpKind::Tweed);
    assert_eq!(sound(&mut s).shape.cab, CabKind::Matched);

    // Pick a historic head, explicit cabinet, and microphone; verify hidden mic survives Direct and undo.
    s.tap(Role::Button, "Amp: Tweed");
    s.tap(Role::MenuItem, "Amber hall");
    assert_eq!(sound(&mut s).shape.amp, AmpKind::Plexi);
    assert_eq!(sound(&mut s).shape.cab, CabKind::Matched);

    s.tap(Role::Button, "Cab: Matched cab");
    s.tap(Role::MenuItem, "4x12 bright stack");
    assert_eq!(sound(&mut s).shape.cab, CabKind::Cab4x12Vintage);

    s.tap(Role::Button, "Mic: Close dynamic");
    s.tap(Role::MenuItem, "Soft ribbon");
    assert_eq!(sound(&mut s).shape.mic, MicKind::Ribbon121);

    s.tap(Role::Button, "Cab: 4x12 bright stack");
    s.tap(Role::MenuItem, "Direct");
    assert_eq!(sound(&mut s).shape.cab, CabKind::Direct);
    assert_eq!(sound(&mut s).shape.mic, MicKind::Ribbon121);

    s.tap(Role::Button, "Undo");
    assert_eq!(sound(&mut s).shape.cab, CabKind::Cab4x12Vintage);
    assert_eq!(sound(&mut s).shape.mic, MicKind::Ribbon121);

    s.tap(Role::Button, "Amp: Amber hall");
    s.tap(Role::MenuItem, "Tweed");
    assert_eq!(sound(&mut s).shape.amp, AmpKind::Tweed);

    s.tap(Role::Button, "Instrument: Piano");
    s.pick("Nylon strings");
    let now = sound(&mut s);
    assert!(matches!(now.layers[0].voice, VoiceParams::Plucked(_)));
    assert_eq!(now.shape.amp, AmpKind::Tweed, "the board stays as it is");
    assert_eq!(now.id, bare.id);
}

#[test]
fn learned_footswitches_work_everywhere_and_say_what_they_did() {
    let mut s = Stage::new("learned footswitch");
    s.ui.state.sheet = Some(OpenSheet::Guitar);
    s.ui.guitar.tab = guitar::Tab::HandsFree;
    s.rest(3);
    // The list is longer than the screen, so it is only looked for and not tapped.
    assert!(s.has("Learn: Echo on or off") && s.has("Learn: Leveller on or off"));
    let command = Some(RemoteCommand::Stomp5);
    s.studio().dispatch(Action::Learn { command });
    s.rig.engine.midi(&[0xB0, 80, 127]);
    s.rest(4);
    s.rig.engine.midi(&[0xB0, 80, 0]);
    s.tap(Role::Button, "Close");
    s.rig.engine.midi(&[0xB0, 80, 127]);
    s.rest(4);
    assert!(sound(&mut s).bypass.echo);
    let studio = s.studio.as_mut().unwrap();
    assert_eq!(s.ui.play.listen(studio, 0.0), None, "it has been told");
    s.key(Modifiers::NONE, Key::Num3);
    s.rig.engine.midi(&[0xB0, 80, 0]);
    s.rest(2);
    s.rig.engine.midi(&[0xB0, 80, 127]);
    s.rest(4);
    assert!(!sound(&mut s).bypass.echo, "in Mix as well");
}

#[test]
fn the_board_stays_open_beside_a_panel_when_there_is_room() {
    let mut s = Stage::new("board and panel");
    s.tap(Role::RadioButton, "Pedalboard");
    s.tap(Role::Button, "Roadie");
    assert!(s.has("Leveller amount") && s.has("Sound design"));
    let panel = s.screen.x - ai::width(s.screen.x);
    let last = s.find(Role::Switch, "Space");
    assert!(last.right() <= panel, "{last:?}");
    s.screen = vec2(1180.0, 720.0);
    s.rest(3);
    assert!(
        !s.has("Leveller amount") && s.has("Drive"),
        "too narrow for it"
    );
    s.screen = SCREEN;
    s.rest(3);
    assert!(s.has("Leveller amount"), "and it comes back");
}

// ---------------------------------------------------------------- which song?

/// Songs made of sounds that exist.
fn songs(s: &mut Stage) -> Vec<SongTone> {
    let station = s.studio().catalog().stations[0].id.clone();
    let part = |preset: &str, role, hint: &str| StationSound {
        tone: None,
        preset: preset.into(),
        role,
        hint: hint.into(),
    };
    let song = |title: &str, artist: &str, parts| SongTone {
        title: title.into(),
        artist: artist.into(),
        station: Some(station.clone()),
        groove: None,
        parts,
    };
    use StationRole::*;
    vec![
        song(
            "Electric Feel",
            "MGMT",
            vec![
                part("flatwound", Bass, "Loop one riff"),
                part("not-in-this-version", Chords, "Nothing"),
                part("mellow-lead", Lead, "Airy single notes"),
            ],
        ),
        song(
            "Feels Good",
            "Toné",
            vec![part("open-grand", Chords, "Big ones")],
        ),
        song("Silence", "Nobody", vec![part("gone", Bass, "Nothing")]),
    ]
}

fn pin_a_song(s: &mut Stage) {
    s.ui.play.pretend.songs = songs(s);
    let studio = s.studio.as_mut().unwrap();
    s.ui.play.pin(studio, "Electric Feel");
    s.rest(3);
}

fn write(s: &mut Stage, words: &str) {
    for letter in words.chars() {
        s.frame(vec![Event::Text(letter.into())]);
    }
    s.rest(2);
}

#[test]
fn a_song_is_found_pinned_and_let_go() {
    let mut s = Stage::new("which song");
    s.ui.play.pretend.songs = songs(&mut s);
    s.ui.play.pretend.stations = stations(&mut s);
    s.rest(2);
    s.tap(Role::RadioButton, "Roadie Radio");
    s.tap(Role::Button, "Which song?");
    assert!(!s.has("Tone"), "the search has the room above the neck");
    write(&mut s, "FEEL");
    assert!(s.has("2 songs"), "{:?}", s.controls);
    assert!(
        s.has("Electric Feel by MGMT: Bass, Lead"),
        "{:?}",
        s.controls
    );
    s.tap(Role::Button, "Electric Feel by MGMT: Bass, Lead");
    assert_eq!(s.preset(), "flatwound", "its first part, at once");
    assert!(s.studio().demo_is_playing());
    assert!(s.has("Find the original on YouTube Music"));
    s.tap(Role::Button, "Stop preview");
    assert!(!s.studio().demo_is_playing());
    assert!(s.has("Tone") && s.has("Electric Feel by MGMT. Choose another song"));
    s.tap(Role::RadioButton, "Lead");
    assert_eq!(s.preset(), "mellow-lead");
    s.tap(Role::Button, "Next part");
    assert_eq!(s.preset(), "flatwound", "round and round");
    s.tap(Role::Button, "Previous part");
    assert_eq!(s.preset(), "mellow-lead");

    // From another sound the arrows come back to the song.
    let track = s.studio().view().armed.unwrap();
    let preset = "open-grand".into();
    s.studio().dispatch(Action::SetPreset { track, preset });
    s.rest(2);
    s.tap(Role::Button, "Next part");
    assert_eq!(s.preset(), "mellow-lead");
    // The pin belongs to the screen.
    let template = Template::JustPlay;
    s.studio().dispatch(Action::NewProject { template });
    s.rest(3);
    assert!(s.has("Let go of this song"));
    s.tap(Role::RadioButton, "Pedalboard");
    assert!(s.has("Let go of this song"), "over the board as well");
    s.tap(Role::Button, "Let go of this song");
    assert!(s.ui.play.pinned.is_none() && s.has("Next sound"));
}

#[test]
fn the_search_works_from_the_keyboard() {
    let mut s = Stage::new("song keys");
    s.ui.play.pretend.songs = songs(&mut s);
    s.ui.play.search.open();
    s.rest(3);
    write(&mut s, "eletric ");
    assert!(s.has("1 song"), "a slip is forgiven: {:?}", s.controls);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.preset(), "flatwound");
    assert!(!s.ui.play.search.open);
    assert!(s.studio().demo_is_playing());
    // Letters are shortcuts again.
    s.key(Modifiers::NONE, Key::C);
    assert!(s.studio().view().project.cycle.on);

    s.ui.play.search.open();
    s.rest(3);
    write(&mut s, "feel");
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.preset(), "open-grand", "its title begins with it");
    // What was typed is still there for the next time.
    s.ui.play.search.open();
    s.rest(3);
    s.key(Modifiers::NONE, Key::ArrowDown);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(
        s.preset(),
        "open-grand",
        "both are in one row, so there is nothing below"
    );
    // In a window as narrow as this they stand below each other.
    s.ui.play.search.open();
    s.ui.state.session = true;
    s.screen = vec2(1180.0, 720.0);
    s.rest(3);
    s.key(Modifiers::NONE, Key::ArrowDown);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.preset(), "flatwound", "the second one");
    (s.ui.state.session, s.screen) = (false, SCREEN);
    s.ui.play.search.open();
    s.rest(3);
    s.key(Modifiers::NONE, Key::Escape);
    assert!(!s.ui.play.search.open);
    assert_eq!(s.preset(), "flatwound");
}

#[test]
fn a_song_that_is_not_in_the_list_can_be_asked_for() {
    let mut s = Stage::new("song asked for");
    s.ui.play.pretend.songs = songs(&mut s);
    s.ui.play.search.open();
    s.rest(3);
    write(&mut s, "smoke  on the water");
    assert!(s.has("No song like that in the list"));
    let shell = frame::Shell::default();
    s.ui.play.ask_for_song(&shell);
    let wish = shell.wants_words().unwrap();
    assert_eq!(wish.wish, "The sound of smoke on the water");
    assert_eq!(wish.name, "Smoke On The Water");
    s.tap(Role::Button, "Not in the list. Ask for it");
    assert!(s.ui.state.ask.is_some());
    assert!(!s.ui.play.search.open);
}

/// What a real keyboard sends: each key, and the letter it makes.
fn type_on_keys(s: &mut Stage, letters: &str) {
    for letter in letters.chars() {
        let key = Key::from_name(&letter.to_uppercase().to_string()).unwrap();
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        s.frame(vec![event(true), Event::Text(letter.into())]);
        s.frame(vec![event(false)]);
    }
    s.rest(2);
}

#[track_caller]
fn nothing_was_run(s: &mut Stage) {
    assert_eq!(s.state(), TransportState::Stopped);
    let project = &s.studio().view().project;
    assert!(!project.cycle.on && !project.metronome.on);
    assert!(!s.studio().tuner_is_open() && s.ui.state.ask.is_none());
}

/// R, C and K record, go round and click elsewhere.
#[test]
fn whoever_clears_the_search_goes_on_typing_in_it() {
    let mut s = Stage::new("song clear");
    s.ui.play.pretend.songs = songs(&mut s);
    s.ui.play.search.open();
    s.rest(3);
    type_on_keys(&mut s, "mett");
    s.tap(Role::Button, "Clear");
    type_on_keys(&mut s, "rock");
    nothing_was_run(&mut s);
    assert_eq!(s.ui.play.search.typed, "rock");
    // The magnifier belongs to the field as well. What is there is marked, so typing replaces it.
    let field = s.find(Role::TextInput, "Title or artist of a song");
    s.tap_at(pos2(field.left() - 30.0, field.center().y));
    type_on_keys(&mut s, "feel");
    nothing_was_run(&mut s);
    assert_eq!(s.ui.play.search.typed, "feel");
}

/// A tap beside everything takes the cursor out of the field, but not the letters.
#[test]
fn letters_are_for_the_search_wherever_the_cursor_is() {
    let mut s = Stage::new("song letters");
    s.ui.play.pretend.songs = songs(&mut s);
    s.ui.play.search.open();
    s.rest(3);
    type_on_keys(&mut s, "ele");
    let count = s.find(Role::Status, "1 song");
    s.tap_at(pos2(s.screen.x - 60.0, count.center().y));
    assert!(s.ctx.memory(|m| m.focused().is_none()));
    type_on_keys(&mut s, "ctric");
    nothing_was_run(&mut s);
    assert_eq!(s.ui.play.search.typed, "electric");
    // Backspace and the clipboard are for it as well.
    s.tap_at(pos2(s.screen.x - 60.0, count.center().y));
    s.key(Modifiers::NONE, Key::Backspace);
    assert_eq!(s.ui.play.search.typed, "electri");
    s.tap_at(pos2(s.screen.x - 60.0, count.center().y));
    s.frame(vec![Event::Paste("c\n".into())]);
    s.rest(2);
    assert_eq!(s.ui.play.search.typed, "electric");
    s.tap_at(pos2(s.screen.x - 60.0, count.center().y));
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.preset(), "flatwound");
    // Afterwards they are shortcuts again.
    type_on_keys(&mut s, "c");
    assert!(s.studio().view().project.cycle.on);
}

/// Words that lead on to a language model are the same as in the browser.
#[test]
fn a_song_can_be_asked_for_below_those_that_were_found() {
    let mut s = Stage::new("another song");
    s.ui.play.pretend.songs = songs(&mut s);
    s.ui.play.search.open();
    s.rest(3);
    write(&mut s, "feel");
    assert!(s.has("Another song? Ask for it"), "{:?}", s.controls);
    s.ui.play.search.typed = "smoke on the water".into();
    s.rest(2);
    assert!(s.has("Not in the list. Ask for it"));
}

/// "Next sound" on a pedal is the arrow beside the name.
#[test]
fn pedals_step_through_the_parts_of_the_pinned_song() {
    let mut s = Stage::new("pinned pedals");
    pin_a_song(&mut s);
    assert_eq!(s.preset(), "flatwound");
    press_pedal(&mut s, RemoteCommand::NextSound);
    assert_eq!(s.preset(), "mellow-lead");
    let track = s.studio().view().armed.unwrap();
    let preset = "open-grand".into();
    s.studio().dispatch(Action::SetPreset { track, preset });
    s.rest(2);
    press_pedal(&mut s, RemoteCommand::NextSound);
    assert_eq!(s.preset(), "mellow-lead", "back to the part that was on");
    press_pedal(&mut s, RemoteCommand::NextSound);
    assert_eq!(s.preset(), "flatwound", "round and round");
    press_pedal(&mut s, RemoteCommand::PrevSound);
    assert_eq!(s.preset(), "mellow-lead");
    // A song with a single part leaves them all sounds, and so does letting go of it.
    let studio = s.studio.as_mut().unwrap();
    s.ui.play.pin(studio, "Feels Good");
    s.rest(2);
    press_pedal(&mut s, RemoteCommand::NextSound);
    assert!(!["open-grand", "mellow-lead", "flatwound"].contains(&s.preset().as_str()));
    pin_a_song(&mut s);
    s.tap(Role::Button, "Let go of this song");
    press_pedal(&mut s, RemoteCommand::NextSound);
    assert_ne!(s.preset(), "mellow-lead");
}

#[test]
fn the_arrows_leave_the_drummer_at_the_drums() {
    let mut s = Stage::new("pinned drummer");
    pin_a_song(&mut s);
    s.tap(Role::Button, "Next part");
    let groove = s.studio().catalog().grooves[0].id.clone();
    let add = Action::AddGroove {
        groove,
        start: 0,
        bars: 4,
    };
    s.studio().dispatch(add);
    let last = |s: &mut Stage| s.studio().view().project.tracks.last().unwrap().clone();
    let track = last(&mut s).id;
    s.studio().dispatch(Action::ArmTrack { track });
    s.rest(3);
    let kit = last(&mut s).patch.id;
    s.tap(Role::Button, "Next sound");
    let next = last(&mut s).patch;
    assert_eq!(next.category, Category::Drums, "another kit, not a piano");
    assert_ne!(next.id, kit);
    s.tap(Role::RadioButton, "Lead");
    assert_eq!(last(&mut s).patch.id, next.id, "parts are for other tracks");
    // Another song is only looked at from here.
    let studio = s.studio.as_mut().unwrap();
    s.ui.play.pin(studio, "Feels Good");
    s.rest(3);
    assert!(s.has("Feels Good by Toné. Choose another song"));
    assert_eq!(last(&mut s).patch.id, next.id);
}

#[test]
fn play_along_opens_at_the_station_that_is_on() {
    let mut s = Stage::new("reveal");
    let catalog = s.studio().catalog();
    let mut later = catalog.stations.iter().skip(8);
    let only_there = |station: &&Station| {
        let has = |other: &Station, id: &str| other.sounds.iter().any(|s| s.preset == id);
        let first = &station.sounds[0].preset;
        catalog.stations.iter().filter(|s| has(s, first)).count() == 1
    };
    let station = later.find(only_there).unwrap().clone();
    let track = s.studio().view().armed.unwrap();
    let preset = station.sounds[0].preset.clone();
    s.studio().dispatch(Action::SetPreset { track, preset });
    s.rest(3);
    s.tap(Role::RadioButton, "Roadie Radio");
    s.rest(30);
    let row = s.find(Role::RadioButton, &station.name);
    let (top, bottom) = (
        s.find(Role::Button, "Which song?").bottom(),
        s.find(Role::RadioButton, "Neck").top(),
    );
    assert!(
        row.top() >= top - 1.0 && row.bottom() <= bottom + 1.0,
        "{row:?} is not between {top} and {bottom}"
    );
}

// ---------------------------------------------------------------- footswitches that are not in sight

fn press_pedal(s: &mut Stage, command: RemoteCommand) {
    s.studio().dispatch(Action::RunRemote { command });
    s.rest(2);
}

#[test]
fn a_slider_says_that_its_part_is_off_and_switches_it_on_again() {
    let mut s = Stage::new("slider off");
    let off = |name: &str| format!("{name} is off. Switch it on");
    for (name, command) in [
        ("Drive", RemoteCommand::Stomp3),
        ("Echo", RemoteCommand::Stomp5),
        ("Space", RemoteCommand::Stomp6),
    ] {
        assert!(!s.has(&off(name)));
        press_pedal(&mut s, command);
        assert!(s.has(&off(name)), "{name}: {:?}", s.controls);
        s.tap(Role::Button, &off(name));
        assert!(!s.has(&off(name)));
        assert_eq!(sound(&mut s).bypass, Bypass::default(), "{name}");
    }
    // It can be set while it is off, from "Off" as well, and stays off.
    press_pedal(&mut s, RemoteCommand::Stomp6);
    let before = sound(&mut s).macros[3];
    // The very top of it.
    let from = s.find(Role::Button, &off("Space")).center_top() + vec2(0.0, 2.0);
    s.press(1, from);
    (1..=10).for_each(|i| s.drag(1, from + vec2(0.0, 6.0 * i as f32)));
    s.lift(1, from + vec2(0.0, 60.0));
    s.rest(2);
    let now = sound(&mut s);
    assert!(now.macros[3] < before - 0.1, "{before} {}", now.macros[3]);
    assert!(now.bypass.space);
    // Without a motion there is nothing to switch on.
    let track = s.studio().view().armed.unwrap();
    let preset = "open-grand".into();
    s.studio().dispatch(Action::SetPreset { track, preset });
    press_pedal(&mut s, RemoteCommand::Stomp4);
    assert_eq!(sound(&mut s).motion, MotionKind::None);
    assert!(!s.has(&off("Motion")));
}

#[test]
fn a_pedal_is_told_whenever_the_board_is_not_in_sight() {
    let mut s = Stage::new("pedal told");
    press_pedal(&mut s, RemoteCommand::Stomp5);
    assert!(s.has("Echo off"), "under the name of the sound");
    s.wait(3.0);
    assert!(!s.has("Echo off"));
    s.ui.state.board = true;
    s.rest(2);
    press_pedal(&mut s, RemoteCommand::Stomp5);
    assert!(!s.has("Echo on"), "the board shows it");
    // The search for a song is in its place.
    s.ui.play.search.open();
    s.rest(2);
    press_pedal(&mut s, RemoteCommand::Stomp5);
    assert!(s.has("Echo off"), "{:?}", s.controls);
    s.ui.play.search.open = false;
    s.wait(6.0);
    // Beside a panel there is no room for it.
    s.screen = vec2(1180.0, 720.0);
    s.ui.state.session = true;
    s.rest(3);
    assert!(s.has("Sustain"), "the sliders stand in for it");
    press_pedal(&mut s, RemoteCommand::Stomp5);
    assert!(s.has("Echo on"), "{:?}", s.controls);
    press_pedal(&mut s, RemoteCommand::Stomp2);
    assert!(s.has("No dirt in this sound"), "{:?}", s.controls);
    // With a song and the stations in a low window, the name has no line below it.
    (s.ui.state.session, s.ui.state.board) = (false, false);
    pin_a_song(&mut s);
    s.tap(Role::RadioButton, "Roadie Radio");
    s.wait(8.0);
    press_pedal(&mut s, RemoteCommand::Stomp5);
    assert!(s.has("Echo off"), "{:?}", s.controls);
}

// ---------------------------------------------------------------- the menu of the instruments

#[test]
fn the_menu_of_the_instruments_opens_below_its_unit_and_shows_the_current_one() {
    for screen in [SCREEN, vec2(1180.0, 720.0)] {
        let mut s = Stage::new(&format!("voices {}", screen.x));
        s.screen = screen;
        s.ui.state.board = true;
        let track = s.studio().view().armed.unwrap();
        // One that is far down in the list.
        let mut patch = sound(&mut s);
        let voices = s.studio().catalog().instruments.iter();
        let sax = voices
            .clone()
            .find(|i| i.name == "Tenor sax")
            .unwrap()
            .id
            .clone();
        patch.layers.truncate(1);
        patch.layers[0].voice = VoiceParams::Sampled(SampledParams {
            instrument: sax,
            ..SampledParams::default()
        });
        s.studio().dispatch(Action::SetSound { track, patch });
        s.rest(3);
        let unit = s.find(Role::Button, "Instrument: Tenor sax");
        s.tap_at(unit.center());
        s.rest(3);
        let items = s.controls.iter().filter(|c| c.0 == Role::MenuItem);
        let left = items.clone().map(|c| c.2.left()).fold(f32::MAX, f32::min);
        let right = items.clone().map(|c| c.2.right()).fold(0.0, f32::max);
        assert!(items.count() > 25);
        // Two columns at most, so that there is room beside it for a tap that closes it.
        assert!(
            right - left <= 820.0 && screen.x - right >= 200.0,
            "{left} to {right}"
        );
        let current = s.find(Role::MenuItem, "Tenor sax");
        assert!(
            current.top() >= unit.bottom() && current.bottom() <= screen.y,
            "{current:?} is not in sight"
        );
        // Everything above it stays in sight and in reach: a tap there only closes the menu.
        s.tap(Role::Button, "Play");
        assert!(!s.has("Tenor sax"));
        assert_eq!(s.state(), TransportState::Stopped);
        s.tap(Role::Button, "Play");
        assert_eq!(s.state(), TransportState::Playing);
    }
}

/// A real guitar on an audio input, as the board shows it.
#[test]
fn the_input_of_a_real_guitar_is_switched_on_at_the_board() {
    use crate::studio::guitar::GuitarInput;
    let mut s = Stage::new("live");
    s.ui.state.board = true;
    s.rest(3);
    s.tap(
        Role::Button,
        "Instrument, with soft piano: Stage electric piano",
    );
    s.pick("Your guitar");
    let voice = sound(&mut s).layers[0].voice.clone();
    assert!(matches!(voice, VoiceParams::Live(_)));
    assert!(s.has("Input gain") && s.has("Gate"));
    assert!(!s.studio().guitar_input().on, "it never listens by itself");
    s.studio()
        .pretend_guitar_input(GuitarInput::pretend("off").unwrap());
    s.rest(3);
    s.tap(Role::Button, "Audio input: Input is off");
    s.tap(Role::Switch, "Listen to your guitar");
    assert!(s.studio().guitar_input().on);
    let mut there = s.studio().guitar_input().devices.clone().into_iter();
    let (microphone, line) = (there.next().unwrap(), there.next().unwrap());
    s.tap(Role::RadioButton, &microphone.name);
    assert_eq!(s.studio().guitar_input().chosen, Some(microphone.id));
    s.studio()
        .pretend_guitar_input(GuitarInput::pretend("listening").unwrap());
    s.key(Modifiers::NONE, Key::Escape);
    assert!(
        s.has(&format!("Audio input: {}", line.name)),
        "{:?}",
        s.controls
    );
}

/// What is on the screen can be touched: see the tests that call it.
fn check_touch_areas(s: &Stage, what: &str) {
    let touched = [Role::Button, Role::RadioButton, Role::Switch, Role::Slider];
    // As far as they are in sight: a list cuts off what is scrolled out of it.
    // A small panel lies over other things, and nothing under it reacts.
    let top = s.ctx.memory(|m| m.top_modal_layer());
    let seen: Vec<(Rect, Rect, bool)> = s.ctx.viewport(|view| {
        let layers = view.prev_pass.widgets.layers();
        // A sheet covers everything else.
        let sheet = s.ui.state.sheet.is_some();
        let layers = layers.filter(|(id, _)| !sheet || id.order != eframe::egui::Order::Background);
        let all = layers.flat_map(|(_, layer)| layer);
        all.map(|w| (w.rect, w.interact_rect, Some(w.layer_id) == top))
            .collect()
    });
    let all: Vec<(Role, &str, Rect, (Rect, bool))> = s
        .controls
        .iter()
        .filter(|(role, ..)| touched.contains(role))
        .filter_map(|(role, name, rect)| {
            let same = |r: &Rect| (r.min - rect.min).length() + (r.max - rect.max).length() < 0.1;
            let (_, seen, on_top) = seen.iter().find(|(whole, ..)| same(whole))?;
            let there = seen.width() > 0.5 && seen.height() > 0.5;
            there.then_some((*role, name.as_str(), *rect, (*seen, *on_top)))
        })
        .collect();
    assert!(all.len() > 6, "{what}: {all:?}");
    for (i, (role, name, rect, (seen, on_top))) in all.iter().enumerate() {
        let (w, h) = (rect.width(), rect.height());
        assert!(w >= 47.9 && h >= 47.9, "{what}: {name} is {rect:?}");
        let hit = [
            "Play",
            "Stop",
            "Record",
            "Back to start",
            "Next sound",
            "Previous sound",
        ];
        let hit = *role == Role::Button && hit.contains(name);
        let foot = *role == Role::Switch && s.ui.state.board;
        assert!(
            !(hit || foot) || w.min(h) >= 63.9,
            "{what}: {name} is {rect:?}"
        );
        let same_layer = all[i + 1..].iter().filter(|(.., (_, top))| top == on_top);
        for (_, other, _, (there, _)) in same_layer {
            let both = seen.intersect(*there);
            let apart = both.width() < 0.6 || both.height() < 0.6;
            // The name of a changed control is a button inside it.
            let resets = |a: &str, b: &str| a.strip_prefix("Reset ") == Some(b);
            let inside = resets(name, other) || resets(other, name);
            assert!(
                apart || inside,
                "{what}: {name} {seen:?} and {other} {there:?}"
            );
        }
    }
}

#[test]
fn learn_turns_the_same_notes_and_hit_boxes_with_the_neck() {
    for screen in [SCREEN, vec2(1140.0, 660.0)] {
        let mut s = Stage::new(&format!("learn neck {}", screen.x));
        s.screen = screen;
        s.rest(3);
        s.tap(Role::RadioButton, "Learn");
        let notes = |s: &Stage| {
            s.controls
                .iter()
                .filter(|(_, name, _)| name.starts_with("String ") && name.contains(", fret "))
                .map(|(_, name, _)| name.clone())
                .collect::<Vec<_>>()
        };
        for kind in ["Chords", "Scales", "Modes"] {
            s.tap(Role::RadioButton, kind);
            if kind == "Chords" {
                s.tap(Role::Button, "Root (C)");
                s.pick("1st (E)");
                s.tap(Role::Button, "Fingering, more");
            } else {
                s.tap(Role::RadioButton, "Degrees");
            }
            let before = notes(&s);
            assert!(!before.is_empty());
            s.tap(Role::RadioButton, "Vertical");
            assert_eq!(notes(&s), before);
            if kind == "Chords" {
                assert!(s.has("1st (E)"));
            } else {
                let high = s.find(Role::Button, "String 1, fret 0, E");
                let low = s.find(Role::Button, "String 6, fret 0, E");
                let octave = s.find(Role::Button, "String 6, fret 12, E");
                assert!(low.right() < high.left() && octave.top() > low.bottom());
                s.tap_at(octave.center());
                assert_eq!(s.heard(), [52]);
            }
            s.tap(Role::RadioButton, "Horizontal");
            assert_eq!(notes(&s), before);
            if kind != "Chords" {
                let high = s.find(Role::Button, "String 1, fret 0, E");
                let low = s.find(Role::Button, "String 6, fret 0, E");
                let octave = s.find(Role::Button, "String 6, fret 12, E");
                assert!(high.bottom() < low.top() && octave.left() > low.right());
            }
        }
    }
}

#[test]
fn learn_keyboard_plays_the_focused_fret_with_a_panel_open() {
    let mut s = Stage::new("learn focus");
    s.screen = vec2(1140.0, 660.0);
    s.rest(3);
    s.tap(Role::RadioButton, "Learn");
    s.tap(Role::RadioButton, "Scales");
    s.tap(Role::Button, "Session");
    let activate = |s: &mut Stage, role, label| {
        let rect = s.find(role, label);
        let id = s.ctx.viewport(|view| {
            view.prev_pass
                .widgets
                .layers()
                .flat_map(|(_, layer)| layer)
                .find(|w| w.rect == rect)
                .unwrap()
                .id
        });
        s.ctx.memory_mut(|m| m.request_focus(id));
        s.key(Modifiers::NONE, Key::Enter);
    };
    activate(&mut s, Role::RadioButton, "Vertical");
    let low = s.find(Role::Button, "String 6, fret 0, E");
    let high = s.find(Role::Button, "String 1, fret 0, E");
    assert!(low.right() < high.left());
    activate(&mut s, Role::Button, "String 6, fret 0, E");
    assert_eq!(s.heard(), [40]);
}

#[test]
fn learn_switches_the_armed_sound_in_two_taps_and_stops_the_example() {
    let mut s = Stage::new("learn sound");
    s.tap(Role::RadioButton, "Learn");
    s.tap(Role::RadioButton, "Vertical");
    s.tap(Role::RadioButton, "Modes");
    s.tap(Role::Button, "Ionian");
    s.pick("Dorian");
    s.tap(Role::Button, "Long sustain");
    s.tap(Role::Button, "Listen");
    assert!(s.studio().demo_is_playing());
    let current = s.studio().view().project.tracks[0].patch.name.clone();
    let (name, id) = if current == "Velvet Room" {
        ("Velvet Lounge", "velvet-lounge")
    } else {
        ("Velvet Room", "velvet-room")
    };
    s.tap(Role::Button, &format!("Choose sound, now {current}"));
    s.tap(Role::MenuItem, name);
    assert_eq!(s.preset(), id);
    assert!(!s.studio().demo_is_playing());
    assert!(s.has("Dorian") && s.has(&format!("Choose sound, now {name}")));
    s.tap(Role::Button, "Listen");
    s.tap(Role::Button, "Stop example");
    assert!(!s.studio().demo_is_playing());
}

/// Capture the real Listen scheduler and engine without opening an audio device.
#[test]
#[ignore = "real-time audio for the Learn demo, requires ROADIE_LEARN_AUDIO output directory"]
fn render_learn_examples() {
    use std::time::{Duration, Instant};
    let folder = PathBuf::from(std::env::var_os("ROADIE_LEARN_AUDIO").unwrap());
    let mut s = Stage::new("learn audio");
    let track = s.studio().view().armed.unwrap();
    s.studio().dispatch(Action::SetPreset {
        track,
        preset: "slow-burn-organ".into(),
    });
    s.tap(Role::RadioButton, "Learn");
    for (name, seconds) in [("long", 7), ("short", 4)] {
        if name == "short" {
            s.tap(Role::Button, "Long sustain");
        }
        let mut left = vec![0.0; seconds * 48_000];
        let mut right = left.clone();
        s.tap(Role::Button, "Listen");
        let start = Instant::now();
        let mut released = None;
        for (i, (l, r)) in left.chunks_mut(128).zip(right.chunks_mut(128)).enumerate() {
            let at = Duration::from_secs_f64(i as f64 * 128.0 / 48_000.0);
            std::thread::sleep(at.saturating_sub(start.elapsed()));
            s.studio().tick();
            if !s.studio().demo_is_playing() && released.is_none() {
                released = Some(at);
            }
            s.end.render(&mut s.rig, l, r);
        }
        let release = released.unwrap().as_secs_f32();
        println!("{name} release at {release:.3}s");
        let expected = if name == "long" { 5.2 } else { 1.7 };
        assert!((release - expected).abs() < 0.2);
        assert!(left.iter().any(|x| x.abs() > 0.01));
        rh_lab::write_wav(folder.join(format!("{name}.wav")), &left, &right, 48_000).unwrap();
    }
}

#[test]
fn exploring_chords_and_modes_keeps_the_song_intact() {
    let mut s = Stage::new("study");
    let before = s.preset();
    s.tap(Role::RadioButton, "Learn");
    s.tap(Role::Button, "Root (C)");
    s.pick("1st (E)");
    assert!(s.has("1st (E)"));
    s.tap(Role::Button, "Fingering, more");
    s.tap(Role::Button, "Am, Relative minor");
    assert!(s.has("Minor"));
    s.tap(Role::Button, "Back");
    assert!(s.has("1st (E)"));
    s.tap(Role::RadioButton, "Modes");
    s.tap(Role::Button, "Ionian");
    s.pick("Dorian");
    s.tap(Role::RadioButton, "Degrees");
    assert!(s.has("Dorian"));
    s.tap(Role::Button, "Listen");
    assert!(s.studio().demo_is_playing());
    s.tap(Role::RadioButton, "Neck");
    assert!(!s.studio().demo_is_playing());
    assert_eq!(s.preset(), before);
}

/// Everything that can be touched on the way through the app, at both widths and in the smallest window: wide enough
/// for a finger, 64 pixels for what is hit while playing, and nothing on top of anything else.
#[test]
fn every_touch_area_is_large_enough_and_on_its_own() {
    let check = check_touch_areas;
    for screen in [SCREEN, vec2(1180.0, 720.0), vec2(1140.0, 660.0)] {
        let mut s = Stage::new(&format!("touch areas {}", screen.x));
        s.screen = screen;
        s.rest(3);
        check(&s, "sounds");
        s.tap(Role::RadioButton, "Pedalboard");
        check(&s, "pedalboard");
        full_board(&mut s);
        check(&s, "full pedalboard");
        s.tap(Role::RadioButton, "Sounds");
        for shelf in ["My sounds", "Roadie Radio"] {
            s.tap(Role::RadioButton, shelf);
            check(&s, shelf);
        }
        s.tap(Role::RadioButton, "Keys");
        s.tap(Role::Button, "Session");
        check(&s, "session");
        s.tap(Role::Button, "Close");
        s.tap(Role::Button, "Roadie");
        check(&s, "ask");
        s.tap(Role::Button, "Close");
        s.tap(Role::Button, "Tuner");
        check(&s, "tuner");
    }
}

/// The same for the views of the song and the sheets beside it.
#[test]
fn the_song_has_large_touch_areas_as_well() {
    for screen in [SCREEN, vec2(1180.0, 720.0), vec2(1140.0, 660.0)] {
        let mut s = Stage::new(&format!("touch areas of the song {}", screen.x));
        s.screen = screen;
        let template = Template::SlowSoul;
        s.studio().dispatch(Action::NewProject { template });
        s.rest(3);
        s.tap(Role::RadioButton, "Arrange");
        check_touch_areas(&s, "arrange");
        let region = s.studio().view().project.tracks[1].regions[0].id;
        s.ui.state.selected = Selection::of(region);
        s.rest(3);
        assert!(s.has("Edit") && s.has("Delete"));
        check_touch_areas(&s, "selected block");
        s.tap(Role::Button, "More");
        assert!(s.has("Split at playhead") && s.has("Tidy timing"));
        check_touch_areas(&s, "more for a block");
        s.key(Modifiers::NONE, Key::Escape);
        s.find(Role::Status, "Bass, bars 1 to 8, on Molasses Bass");
        let tracks = &s.studio().view().project.tracks;
        let all: Vec<_> = tracks.iter().flat_map(|t| &t.regions).collect();
        let all: Vec<_> = all.into_iter().map(|r| r.id).collect();
        s.ui.state.selected = all.into();
        s.rest(3);
        s.find(Role::Status, "3 blocks, bars 1 to 8");
        assert!(s.has("Select") && s.has("Duplicate") && !s.has("Edit"));
        check_touch_areas(&s, "several blocks");
        s.ui.state.open_region = Some(region);
        s.rest(3);
        assert!(s.has("An octave higher"));
        check_touch_areas(&s, "notes");
        s.ui.state.open_region = None;
        s.tap(Role::Button, "Session");
        check_touch_areas(&s, "arrange beside the session");
        s.ui.state.selected = Selection::of(region);
        s.rest(3);
        assert!(s.has("Edit") && s.has("Select") && s.has("More"));
        check_touch_areas(&s, "selected block beside the session");
        s.tap(Role::RadioButton, "Mix");
        check_touch_areas(&s, "mix beside the session");
        s.tap(Role::Button, "Close");
        check_touch_areas(&s, "mix");
        while s.studio().view().project.tracks.len() < MAX_TRACKS {
            let track = s.studio().view().project.tracks[0].id;
            s.studio().dispatch(Action::DuplicateTrack { track });
        }
        s.rest(3);
        check_touch_areas(&s, "mix with sixteen tracks");
        for sheet in [OpenSheet::Songs, OpenSheet::Credits, OpenSheet::Guitar] {
            s.ui.state.sheet = Some(sheet);
            s.rest(20);
            if sheet != OpenSheet::Credits {
                check_touch_areas(&s, &format!("{sheet:?}"));
            }
        }
        for page in ["Tuning and feel", "Hands-free", "Sound output"] {
            s.tap(Role::RadioButton, page);
            if page != "Sound output" {
                check_touch_areas(&s, page);
            }
        }
    }
}

/// Arrange with a song as Create makes it: `Intro`, `Verse`, `Chorus`, `Ending`.
fn song_with_sections(name: &str, screen: Vec2) -> Stage {
    let mut s = Stage::new(name);
    s.screen = screen;
    let song = rh_session::compose(&rh_session::Brief::default());
    let json = serde_json::to_string(&song).unwrap();
    s.studio().dispatch(Action::LoadProject { json });
    s.ui.state.view = View::Arrange;
    s.rest(3);
    s
}

fn section_names(s: &mut Stage) -> Vec<String> {
    let sections = s.studio().view().sections.iter();
    sections.map(|s| s.name.clone()).collect()
}

/// The row of sections, everything that can be done with one, and the panels for its name.
#[test]
fn sections_have_large_touch_areas_and_say_their_bars() {
    for screen in [SCREEN, vec2(1180.0, 720.0), vec2(1140.0, 660.0)] {
        let mut s = song_with_sections(&format!("sections {}", screen.x), screen);
        check_touch_areas(&s, "sections");
        for name in [
            "Intro, bars 1 to 4",
            "Verse, bars 5 to 12",
            "Ending, bars 21 to 24",
        ] {
            s.find(Role::Button, name);
        }
        s.tap(Role::Button, "Chorus, bars 13 to 20");
        s.find(Role::Status, "Section Chorus, bars 13 to 20");
        for name in [
            "Rename",
            "Copy",
            "Duplicate. Moves the rest of the song later",
            "Select",
            "More",
            "Delete. Moves the rest of the song earlier",
        ] {
            s.find(Role::Button, name);
        }
        s.tap(Role::Button, "Copy");
        s.find(
            Role::Button,
            "Paste at bar 13. Chorus, moves the rest later",
        );
        check_touch_areas(&s, "a copied section");
        s.tap(Role::Button, "More");
        s.find(Role::MenuItem, "Cut. Moves the rest of the song earlier");
        s.key(Modifiers::NONE, Key::Escape);
        s.rest(20);
        s.tap(Role::Button, "Rename");
        s.rest(20);
        s.find(Role::TextInput, "Own name");
        s.find(Role::Status, "Starts at bar 13");
        s.tap(Role::Button, "Starts at bar, more");
        s.find(Role::Status, "Starts at bar 14");
        check_touch_areas(&s, "renaming a section");
        s.tap(Role::Button, "Done");
        s.rest(20);
        s.tap(Role::Button, "Section");
        s.rest(20);
        assert!(s.has("Own name") && s.has("Section ends here"));
        check_touch_areas(&s, "a new section");
        s.key(Modifiers::NONE, Key::Escape);
        s.rest(20);
        s.tap(Role::Button, "Session");
        assert!(s.has("Copy") && s.has("Delete. Moves the rest of the song earlier"));
        check_touch_areas(&s, "sections beside the session");
    }
}

/// More names than fit: they can be pushed along, and the one that was made last comes into sight.
#[test]
fn a_long_row_of_sections_scrolls() {
    let mut s = song_with_sections("many sections", vec2(1140.0, 660.0));
    s.tap(Role::Button, "Chorus, bars 13 to 20");
    let row = s.find(Role::Button, "Chorus, bars 13 to 20").y_range();
    for _ in 0..14 {
        s.key(Modifiers::COMMAND, Key::D);
    }
    s.rest(30);
    let last = s.find(Role::Button, "Chorus, bars 125 to 132");
    assert!(last.right() <= s.screen.x, "{last:?}");
    let first = "Intro, bars 1 to 4";
    let was = s.find(Role::Button, first);
    assert!(was.right() < 270.0, "out of sight by now: {was:?}");
    let from = pos2(500.0, row.center());
    s.press(1, from);
    (1..=8).for_each(|i| s.drag(1, from + vec2(60.0 * i as f32, 0.0)));
    s.lift(1, from + vec2(480.0, 0.0));
    s.rest(4);
    assert!(s.find(Role::Button, first).left() > was.left() + 300.0);
    let chosen = s.ui.state.selected.section();
    assert_eq!(
        chosen,
        s.studio().view().sections.iter().rev().nth(1).map(|s| s.id),
        "pushing the row along taps nothing"
    );
}

/// Press Tab until this button has the focus.
#[track_caller]
fn tab_to(s: &mut Stage, name: &str) {
    for _ in 0..120 {
        s.key(Modifiers::NONE, Key::Tab);
        let focused = s.ctx.memory(|m| m.focused());
        let place = focused.and_then(|id| s.ctx.read_response(id));
        let there = place.map(|r| r.rect.center());
        if there.is_some_and(|at| at.distance(s.find(Role::Button, name).center()) < 1.0) {
            return;
        }
    }
    panic!("Tab never comes to {name}");
}

#[test]
fn a_chorus_is_repeated_without_a_mouse() {
    let mut s = song_with_sections("keyboard only", SCREEN);
    let before = s.studio().view().project.clone();
    tab_to(&mut s, "Chorus, bars 13 to 20");
    s.key(Modifiers::NONE, Key::Enter);
    // The button still has the focus.
    s.frame(vec![Event::Copy]);
    assert_eq!(typing::pretend::copied(), "Copied in Roadie: Chorus");
    tab_to(&mut s, "Ending, bars 21 to 24");
    s.key(Modifiers::NONE, Key::Enter);
    // Windows' Ctrl+V: without a clipboard of its own, egui only hears the key come up.
    s.frame(vec![Event::Key {
        key: Key::V,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    s.rest(3);
    let wanted = ["Intro", "Verse", "Chorus", "Chorus", "Ending"];
    assert_eq!(section_names(&mut s), wanted);
    s.key(Modifiers::NONE, Key::Escape);
    s.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(s.studio().view().project, before);

    // And a new one, from the key to its name.
    s.studio().dispatch(Action::Seek { tick: 8 * PPQ * 4 });
    s.rest(3);
    s.key(Modifiers::NONE, Key::M);
    s.rest(20);
    tab_to(&mut s, "Bridge");
    s.key(Modifiers::NONE, Key::Enter);
    let wanted = ["Intro", "Verse", "Bridge", "Chorus", "Ending"];
    assert_eq!(section_names(&mut s), wanted);
}

/// Whoever has come to a button with Tab still has the keys for the song. The button only keeps those that press it or
/// go on from it.
#[test]
fn a_button_with_the_focus_leaves_the_other_keys_alone() {
    let mut s = song_with_sections("keys beside the focus", SCREEN);
    let before = s.studio().view().project.clone();
    let chorus = "Chorus, bars 13 to 20";
    tab_to(&mut s, chorus);
    s.key(Modifiers::NONE, Key::Enter);
    s.frame(vec![Event::Copy]);
    s.frame(vec![Event::Paste("a word".into())]);
    s.rest(3);
    let twice = ["Intro", "Verse", "Chorus", "Chorus", "Ending"];
    assert_eq!(section_names(&mut s), twice);
    let after = s.studio().view().project.clone();
    // Without an Escape before it.
    s.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(s.studio().view().project, before);
    s.key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
    assert_eq!(s.studio().view().project, after);
    s.key(Modifiers::COMMAND, Key::Z);
    s.key(Modifiers::NONE, Key::K);
    assert_ne!(s.studio().view().project.metronome, before.metronome);

    tab_to(&mut s, chorus);
    let tick = 2 * PPQ * 4;
    let chorus = s.studio().view().sections[2].id;
    for key in [Key::Space, Key::Enter] {
        s.ui.state.selected = Selection::default();
        s.studio().dispatch(Action::Seek { tick });
        s.rest(3);
        s.key(Modifiers::NONE, key);
        assert_eq!(s.ui.state.selected.section(), Some(chorus), "{key:?}");
        assert_eq!(s.state(), TransportState::Stopped, "{key:?}");
        assert_eq!(s.studio().status().tick, 12.0 * (PPQ * 4) as f64);
    }
}

/// On Windows only the way up of Ctrl + V and Ctrl + Insert arrives.
#[test]
fn copying_with_insert_pastes_nothing_and_an_empty_clipboard_stops_nobody() {
    for focus in [true, false] {
        let mut s = song_with_sections(&format!("windows clipboard {focus}"), SCREEN);
        let once = ["Intro", "Verse", "Chorus", "Ending"];
        let up = |key| Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        if focus {
            tab_to(&mut s, "Chorus, bars 13 to 20");
            s.key(Modifiers::NONE, Key::Enter);
        } else {
            s.tap(Role::Button, "Chorus, bars 13 to 20");
        }
        s.frame(vec![Event::Copy]);
        s.frame(vec![up(Key::Insert)]);
        s.rest(3);
        assert_eq!(section_names(&mut s), once, "{focus}");
        // Meanwhile somebody has copied a picture elsewhere.
        typing::pretend::put("");
        s.frame(vec![up(Key::V)]);
        s.rest(3);
        let twice = ["Intro", "Verse", "Chorus", "Chorus", "Ending"];
        assert_eq!(section_names(&mut s), twice, "{focus}");
    }
}

/// In the smallest window the list above the notes is hardly higher than one track.
#[test]
fn a_track_can_be_held_above_open_notes_in_the_smallest_window() {
    for way in [90.0, -90.0, 4.0] {
        let mut s = Stage::new(&format!("low list {way}"));
        s.screen = vec2(1140.0, 660.0);
        let template = Template::SlowSoul;
        s.studio().dispatch(Action::NewProject { template });
        s.rest(3);
        s.tap(Role::RadioButton, "Arrange");
        let region = s.studio().view().project.tracks[1].regions[0].id;
        s.ui.state.selected = Selection::of(region);
        s.ui.state.open_region = Some(region);
        s.rest(20);
        for y in (190..=250).step_by(10) {
            // Left of its name, where a track is taken to another place.
            let from = pos2(10.0, y as f32);
            s.press(1, from);
            for i in 1..=10 {
                s.drag(1, from + vec2(0.0, way * i as f32 / 10.0));
            }
            s.rest(10);
            s.lift(1, from + vec2(0.0, way));
            s.rest(4);
        }
        assert_eq!(s.ui.state.open_region, Some(region));
    }
}

#[test]
fn in_a_text_field_the_keys_of_the_clipboard_are_for_the_text() {
    let mut s = song_with_sections("clipboard in a field", SCREEN);
    let before = s.studio().view().project.clone();
    let region = before.tracks[0].regions[0].id;
    s.ui.state.selected = Selection::of(region);
    s.tap(Role::Button, "Session");
    s.tap(Role::TextInput, "Your name");
    s.frame(vec![Event::Text("Mira".into())]);
    s.key(Modifiers::COMMAND, Key::A);
    assert_eq!(s.ui.state.selected.only(), Some(region));
    s.frame(vec![Event::Cut]);
    s.rest(2);
    assert_eq!(typing::pretend::copied(), "Mira");
    s.frame(vec![Event::Paste("Mira".into())]);
    s.frame(vec![Event::Text("m".into())]);
    s.key(Modifiers::NONE, Key::Enter);
    assert_eq!(s.studio().host_name(), "Miram");
    assert_eq!(s.studio().view().clip, None);
    assert_eq!(s.studio().view().project, before);
    // Outside of it they are for the block again.
    s.frame(vec![Event::Copy]);
    assert!(s.studio().view().clip.is_some());
    // A key that comes up after copying with Ctrl + Insert pastes nothing.
    s.frame(vec![Event::Key {
        key: Key::Insert,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    s.rest(2);
    assert_eq!(s.studio().view().project, before);
}

/// The last song took the app down while it opened: nothing happens to it before the player has decided.
#[test]
fn a_song_that_was_held_back_is_asked_about_and_waits_in_the_sheet() {
    let mut s = Stage::new("held back");
    s.studio().pretend_held_back("Slow soul");
    s.rest(20);
    s.tap(Role::Button, "Not now");
    s.rest(20);
    assert!(!s.has("Open it anyway"), "{:?}", s.controls);
    assert!(s.studio().held_back().is_some(), "nobody has decided");
    s.ui.state.sheet = Some(OpenSheet::Songs);
    s.rest(20);
    assert!(s.has("Open it anyway"));
    s.tap(Role::Button, "Start empty");
    s.rest(3);
    assert!(s.studio().held_back().is_none());
    assert!(!s.has("Open it anyway"));

    // The song that is open now has something in it: that comes first.
    let mut s = Stage::new("held back again");
    s.studio().pretend_held_back("Slow soul");
    s.studio().dispatch(Action::SetTempo { bpm: 91.0 });
    s.rest(20);
    s.tap(Role::Button, "Open it anyway");
    s.rest(20);
    s.tap(Role::Button, "Don't save");
    s.rest(3);
    assert!(s.studio().held_back().is_none());
}

#[test]
fn workspace_moves_the_live_controls_and_resets_without_editing_the_project() {
    let mut s = Stage::new("workspace");
    s.screen = vec2(1180.0, 720.0);
    s.rest(2);
    let revision = s.studio().view().revision;
    let before = s.find(Role::Slider, "Tone");
    s.tap(Role::Button, "Layout");
    for what in [
        "Neck or keys Top",
        "MIDI controls Left",
        "Patch display Bottom",
        "Roadie and Session Left",
        "Move Tone",
        "Move Echo",
        "Transport Bottom",
        "Views Bottom",
        "MIDI learn",
        "Move MIDI Record",
        "Move MIDI Undo",
        "Done",
    ] {
        s.tap(Role::Button, what);
    }
    assert_eq!(s.studio().workspace().midi[0], 6);
    assert!(s.find(Role::Button, "Record").top() > 600.0);
    assert!(s.find(Role::Slider, "Echo").left() < 80.0);
    assert!(s.find(Role::Slider, "Tone").left() > s.find(Role::Slider, "Drive").left());
    assert!(s.find(Role::Button, "Clip").top() < 50.0);
    assert!(s.find(Role::Button, "Next sound").top() > 400.0);
    s.tap(Role::Button, "Roadie");
    assert!(s.find(Role::Button, "Sound design").right() < 450.0);
    s.tap(Role::Button, "Roadie");
    s.tap(Role::Button, "Collapse sounds");
    assert!(!s.has("Tone"));
    s.tap(Role::Button, "Show sounds");
    s.tap(Role::Button, "Collapse instrument");
    assert!(s.ui.play.shown().instrument.is_none());
    s.tap(Role::Button, "Layout");
    s.tap(Role::Button, "Reset layout");
    s.tap(Role::Button, "Done");
    assert_eq!(s.find(Role::Slider, "Tone"), before);
    assert_eq!(s.studio().view().revision, revision);
    assert!(s.ui.play.shown().instrument.is_some());
}

#[test]
fn clip_picker_and_screenshot_only_run_while_the_instrument_is_visible() {
    let mut s = Stage::new("clip-picker");
    s.tap(Role::Button, "Clip");
    s.pick("Record video");
    assert!(s.studio().clip_remaining().is_some());
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, s.screen)),
        ..RawInput::default()
    };
    std::thread::sleep(std::time::Duration::from_millis(75));
    let mut output = s
        .ctx
        .run_ui(input, |ui| s.ui.show(ui, s.studio.as_mut().unwrap()));
    // On a slow computer the countdown has gone on by now, and shows a number that was not drawn before.
    output.textures_delta.clear();
    assert!(output
        .viewport_output
        .values()
        .flat_map(|v| &v.commands)
        .any(|command| matches!(command, eframe::egui::ViewportCommand::Screenshot(_))));
    s.tap(Role::RadioButton, "Mix");
    assert!(s.studio().clip_remaining().is_none());
}
