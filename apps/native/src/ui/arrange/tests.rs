//! Fingers, mouse and keys on the real surfaces, with a real session and engine and no hardware.
//!
//! Every edit is checked for its effect and for being undone in one step.

use super::{scene, time::Axis};
use crate::{
    files::Places,
    host::bridge::{AudioEnd, EngineId, Rig},
    studio::Studio,
    theme,
    ui::{
        arrange, mix,
        state::{Selection, UiState, View},
    },
};
use eframe::egui::{
    self, pos2, vec2, Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect,
    TouchDeviceId, TouchId, TouchPhase, Vec2,
};
use rh_model::*;
use std::path::PathBuf;

mod whole_song;

const BAR: Tick = PPQ * 4;

/// Arrange or Mix in a window of its own.
pub struct Bench {
    pub ctx: Context,
    pub studio: Studio,
    pub state: UiState,
    end: AudioEnd,
    rig: Rig,
    size: Vec2,
    time: f64,
    pub texts: Vec<(String, Rect)>,
    /// Seconds until the interface wants to be drawn again.
    repaint_after: f32,
    /// The last field, because the studio still writes to it on its way out.
    _folder: Folder,
}

/// Where the bench keeps its songs and settings. Gone when the bench is.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Bench {
    pub fn new(name: &str, template: Template) -> Self {
        let folder = std::env::temp_dir().join(format!("roadie-ui-{name}-{}", std::process::id()));
        let ctx = Context::default();
        theme::install(&ctx);
        let (mut studio, end) = Studio::detached(ctx.clone(), Places::under(&folder));
        let rig = Rig::new(EngineId {
            epoch: 1,
            sample_rate: 48_000.0,
        });
        studio.attach(rig.id);
        studio.dispatch(Action::NewProject { template });
        let state = UiState {
            view: View::Arrange,
            ..UiState::default()
        };
        let mut bench = Self {
            ctx,
            studio,
            state,
            end,
            rig,
            size: vec2(1500.0, 740.0),
            time: 0.0,
            texts: vec![],
            repaint_after: 0.0,
            _folder: Folder(folder),
        };
        bench.rest(3);
        bench
    }

    pub fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            ..RawInput::default()
        };
        let (studio, state) = (&mut self.studio, &mut self.state);
        let mut output = self.ctx.run_ui(input, |ui| {
            state.tidy(studio.view(), studio.songs_opened());
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(ui, |ui| match state.view {
                    View::Mix => mix::show(ui, studio, state),
                    _ => arrange::show(ui, studio, state),
                });
        });
        output.textures_delta.clear();
        let window = &output.viewport_output[&egui::ViewportId::ROOT];
        self.repaint_after = window.repaint_delay.as_secs_f32();
        self.texts = output.shapes.iter().flat_map(|s| texts(&s.shape)).collect();
        for _ in 0..6 {
            self.end
                .render(&mut self.rig, &mut [0.0; 128], &mut [0.0; 128]);
        }
        self.studio.tick();
    }

    pub fn rest(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.frame(vec![]));
    }

    /// Events of one finger; the first one also moves the mouse, as Windows does it.
    fn finger(&mut self, id: u64, phase: TouchPhase, pos: Pos2) -> Vec<Event> {
        let mut events = vec![Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(id),
            phase,
            pos,
            force: None,
        }];
        if id == 1 {
            events.push(Event::PointerMoved(pos));
            match phase {
                TouchPhase::Start => events.push(button(pos, true)),
                TouchPhase::End => events.extend([button(pos, false), Event::PointerGone]),
                _ => {}
            }
        }
        events
    }

    pub fn tap(&mut self, pos: Pos2) {
        let events = self.finger(1, TouchPhase::Start, pos);
        self.frame(events);
        self.rest(2);
        let events = self.finger(1, TouchPhase::End, pos);
        self.frame(events);
        self.rest(2);
    }

    /// Down, along the way, and stay there.
    pub fn hold(&mut self, from: Pos2, to: Pos2) {
        let events = self.finger(1, TouchPhase::Start, from);
        self.frame(events);
        for i in 1..=10 {
            let events = self.finger(1, TouchPhase::Move, from.lerp(to, i as f32 / 10.0));
            self.frame(events);
        }
        // Come to rest, so that nothing glides.
        self.rest(8);
    }

    pub fn lift(&mut self, at: Pos2) {
        let events = self.finger(1, TouchPhase::End, at);
        self.frame(events);
        self.rest(2);
    }

    pub fn swipe(&mut self, from: Pos2, to: Pos2) {
        self.hold(from, to);
        self.lift(to);
    }

    pub fn mouse(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from), button(from, true)]);
        for i in 1..=10 {
            self.frame(vec![Event::PointerMoved(from.lerp(to, i as f32 / 10.0))]);
        }
        self.frame(vec![button(to, false)]);
        self.rest(2);
    }

    /// With a key held down.
    fn click(&mut self, at: Pos2, keys: Modifiers) {
        self.frame(vec![Event::ModifiersChanged(keys), Event::PointerMoved(at)]);
        self.mouse(at, at);
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    fn pinch(&mut self, middle: Pos2, from: Vec2, to: Vec2) {
        let mut events = self.finger(1, TouchPhase::Start, middle - from);
        events.extend(self.finger(2, TouchPhase::Start, middle + from));
        self.frame(events);
        for i in 1..=10 {
            let way = from + (to - from) * (i as f32 / 10.0);
            let mut events = self.finger(1, TouchPhase::Move, middle - way);
            events.extend(self.finger(2, TouchPhase::Move, middle + way));
            self.frame(events);
        }
        let mut events = self.finger(1, TouchPhase::End, middle - to);
        events.extend(self.finger(2, TouchPhase::End, middle + to));
        self.frame(events);
        self.rest(2);
    }

    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![
                Event::ModifiersChanged(modifiers),
                Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                },
            ]);
        }
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// Tap the last thing on screen with this label.
    pub fn press(&mut self, label: &str) {
        let found = self.texts.iter().rev().find(|(t, _)| t == label);
        let Some((_, rect)) = found else {
            let all: Vec<&String> = self.texts.iter().map(|(t, _)| t).collect();
            panic!("nothing says {label:?}: {all:?}")
        };
        self.tap(rect.center());
    }

    pub fn says(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t == text)
    }

    pub fn project(&self) -> &Project {
        &self.studio.view().project
    }

    fn region(&self, track: usize) -> &Region {
        &self.project().tracks[track].regions[0]
    }

    /// Everything that was changed since `before` goes away with one Undo and comes back with Redo.
    pub fn undoes(&mut self, before: &Project) {
        let after = self.project().clone();
        assert_ne!(content(before), content(&after), "nothing has changed");
        self.studio.dispatch(Action::Undo);
        assert_eq!(content(self.project()), content(before), "one step back");
        self.studio.dispatch(Action::Redo);
        assert_eq!(content(self.project()), content(&after), "and forward");
        self.rest(2);
    }

    fn arrange<R>(&self, read: impl FnOnce(&mut super::Arrange) -> R) -> R {
        type Memory = std::sync::Arc<std::sync::Mutex<super::Arrange>>;
        let memory = self.ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<Memory>(egui::Id::unique("arrange"))
                .clone()
        });
        let mut arrange = memory.lock().unwrap();
        read(&mut arrange)
    }

    fn axis(&self) -> Axis {
        self.arrange(|a| a.axis)
    }

    /// Where things are while no notes are open.
    fn scene(&self) -> scene::Scene {
        let mut area = Rect::from_min_size(Pos2::ZERO, self.size);
        if super::sections::named(self.studio.view()).next().is_some() {
            area.min.y += super::sections::ROW;
        }
        scene::Scene::new(area, self.size.x, self.project().tracks.len(), false)
    }

    /// A place on the timeline: bars from the start of the song, and a track.
    fn at(&self, bar: f64, track: usize) -> Pos2 {
        let scroll = self.arrange(|a| a.scroll);
        let x = scene::heads_width(1500.0) + self.axis().x(bar * BAR as f64);
        let lane = self.scene().lane(track, scroll);
        pos2(x, lane.top() + lane.height() * 0.6)
    }

    /// What can be touched in the header of a track.
    fn head(&self, track: usize) -> super::heads::Parts {
        let scene = self.scene();
        super::heads::parts(&scene, scene.head(track, 0.0))
    }

    /// The middle of a note in the editor, `along` its length.
    fn note(&self, id: NoteId, along: f32) -> Pos2 {
        let (roll, area) = self.arrange(|a| (a.editor.roll(), a.editor.grid_area()));
        let region = self.state.open_region.expect("the editor is open");
        let (_, region) = scene::find(self.project(), region).unwrap();
        let mut found = None;
        super::heard::between(region, 0, Tick::MAX / 4, |h| {
            if h.note.id == id && h.repeat == 0 {
                found = Some(roll.note(area, &h));
            }
        });
        let rect = found.expect("the note is there");
        pos2(rect.left() + rect.width() * along, rect.center().y)
    }

    /// Where a moment of the region and a key are in the editor.
    fn spot(&self, tick: Tick, key: u8) -> Pos2 {
        let (roll, area) = self.arrange(|a| (a.editor.roll(), a.editor.grid_area()));
        pos2(
            area.left() + roll.axis.x(tick as f64),
            area.top() + roll.y(roll.rows.row(key)) + roll.row / 2.0,
        )
    }

    fn edit(&mut self, track: usize) -> RegionId {
        let id = self.region(track).id;
        let place = self.at(2.5, track);
        self.tap(place);
        self.press("Edit");
        self.rest(3);
        assert_eq!(self.state.open_region, Some(id));
        id
    }

    fn keys_sounding(&mut self) -> Vec<u8> {
        self.rest(1);
        let keys = self.studio.status().keys;
        (0..128u8)
            .filter(|k| keys[*k as usize / 32] >> (k % 32) & 1 == 1)
            .collect()
    }
}

/// A project without the counter for new ids, which never runs backwards.
fn content(project: &Project) -> Project {
    Project {
        next_id: 0,
        ..project.clone()
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn texts(shape: &egui::Shape) -> Vec<(String, Rect)> {
    match shape {
        egui::Shape::Text(t) => vec![(t.galley.job.text.clone(), t.visual_bounding_rect())],
        egui::Shape::Vec(v) => v.iter().flat_map(texts).collect(),
        _ => vec![],
    }
}

// ---------------------------------------------------------------- timeline

#[test]
fn a_guest_is_named_on_their_track() {
    use crate::{studio::jam::Invitation, ui::jam::pretend_guests};
    let mut b = Bench::new("guest", Template::SlowSoul);
    let players = pretend_guests(&mut b.studio, 2);
    let ben = players[1].track.unwrap();
    let link = Invitation::new("http://127.0.0.1:1", "0");
    b.studio.pretend_session(link, vec![], players);
    let name = "Bridge".into();
    b.studio.dispatch(Action::RenameTrack { track: ben, name });
    for view in [View::Arrange, View::Mix] {
        b.state.view = view;
        b.rest(3);
        assert!(b.says("Ana"), "{view:?}");
        assert!(b.says("Bridge"), "{view:?}");
        let ben = b.texts.iter().any(|(text, _)| text.starts_with("Ben"));
        assert!(
            ben,
            "{view:?}: whose track it is, although it has another name"
        );
    }
    let sound = b.project().tracks[0].patch.name.clone();
    assert!(b.says("Main") && b.says(&sound));
}

#[test]
fn a_finger_scrolls_until_a_region_is_selected() {
    let mut b = Bench::new("scroll", Template::SlowSoul);
    b.studio.dispatch(Action::ResizeRegion {
        region: b.region(1).id,
        len: 60 * BAR,
    });
    b.studio.dispatch(Action::EndGesture);
    b.rest(2);
    let before = b.project().clone();
    let (from, to) = (b.at(6.0, 1), b.at(3.0, 1));
    b.swipe(from, to);
    assert_eq!(
        content(b.project()),
        content(&before),
        "looking changes nothing"
    );
    let axis = b.axis();
    assert!((axis.from / BAR as f64 - 3.0).abs() < 0.2, "{}", axis.from);

    // The same movement on the selected region moves it.
    let (from, to) = (b.at(6.0, 1), b.at(8.0, 1));
    b.tap(from);
    assert_eq!(
        b.state.selected.only(),
        Some(before.tracks[1].regions[0].id)
    );
    let before = b.project().clone();
    b.swipe(from, to);
    assert_eq!(b.region(1).start, 2 * BAR);
    b.undoes(&before);
}

#[test]
fn a_region_moves_to_another_track_and_snaps() {
    let mut b = Bench::new("move", Template::SlowSoul);
    let id = b.region(1).id;
    let from = b.at(2.0, 1);
    b.tap(from);
    let before = b.project().clone();
    // A little off the beat and off the row.
    let to = b.at(4.0, 0) + vec2(5.0, 14.0);
    b.hold(from, to);
    assert_eq!(
        content(b.project()),
        content(&before),
        "only a preview so far"
    );
    assert!(b.says("Bar 3"), "says where it would land");
    b.lift(to);
    let (row, region) = scene::find(b.project(), id).unwrap();
    assert_eq!((row, region.start), (0, 2 * BAR));
    assert_eq!(b.state.selected.only(), Some(id));
    b.undoes(&before);
}

#[test]
fn a_mouse_moves_a_region_at_once_and_stretches_it_by_its_edge() {
    let mut b = Bench::new("mouse", Template::SlowSoul);
    let before = b.project().clone();
    let (from, to) = (b.at(2.0, 2), b.at(3.0, 2));
    b.mouse(from, to);
    assert_eq!(b.region(2).start, BAR);
    b.undoes(&before);

    b.state.selected.clear();
    let before = b.project().clone();
    let from = b.at(8.0, 3) - vec2(4.0, 0.0);
    let to = b.at(11.0, 3);
    b.mouse(from, to);
    assert_eq!(b.region(3).len, 11 * BAR, "goes on as a loop");
    assert_eq!(b.region(3).content_len, 8 * BAR);
    b.undoes(&before);
}

#[test]
fn the_handles_of_the_selected_region_resize_and_trim() {
    let mut b = Bench::new("handles", Template::SlowSoul);
    let place = b.at(4.0, 1);
    b.tap(place);
    let before = b.project().clone();
    // The thumb lands beside the edge, not on it.
    let (from, to) = (
        b.at(8.0, 1) + vec2(18.0, 0.0),
        b.at(11.0, 1) + vec2(18.0, 0.0),
    );
    b.hold(from, to);
    assert!(b.says("11 bars"));
    b.lift(to);
    assert_eq!(b.region(1).len, 11 * BAR);
    b.undoes(&before);

    let before = b.project().clone();
    let (from, to) = (
        b.at(0.0, 1) + vec2(12.0, 0.0),
        b.at(2.0, 1) + vec2(12.0, 0.0),
    );
    b.swipe(from, to);
    let region = b.region(1);
    assert_eq!(
        (region.start, region.start + region.len),
        (2 * BAR, 11 * BAR)
    );
    b.undoes(&before);
}

#[test]
fn a_second_finger_cancels_what_the_first_one_did() {
    let mut b = Bench::new("cancel", Template::SlowSoul);
    let place = b.at(4.0, 1);
    b.tap(place);
    let before = b.project().clone();
    let (from, to) = (b.at(8.0, 1), b.at(12.0, 1));
    b.hold(from, to);
    assert_ne!(b.region(1).len, 8 * BAR);
    let second = b.finger(2, TouchPhase::Start, to + vec2(-200.0, 0.0));
    b.frame(second);
    assert_eq!(content(b.project()), content(&before));
    let mut events = b.finger(2, TouchPhase::End, to);
    events.extend(b.finger(1, TouchPhase::End, to));
    b.frame(events);
    assert_eq!(content(b.project()), content(&before));
    let label = b.studio.view().undo_label.clone();
    assert!(!label.starts_with("Resize"), "nothing left to undo");
}

#[test]
fn two_fingers_zoom_around_their_middle() {
    let mut b = Bench::new("pinch", Template::SlowSoul);
    let middle = b.at(4.0, 1);
    let before = b.axis();
    b.pinch(middle, vec2(60.0, 10.0), vec2(150.0, 10.0));
    let after = b.axis();
    assert!((after.scale / before.scale - 2.5).abs() < 0.05);
    let x = after.x(4.0 * BAR as f64) + scene::heads_width(1500.0);
    assert!((x - middle.x).abs() < 2.0, "{x} {}", middle.x);
}

#[test]
fn the_cycle_is_dragged_and_tapped() {
    let mut b = Bench::new("cycle", Template::SlowSoul);
    let strip = |b: &Bench, bar: f64| pos2(b.at(bar, 0).x, 18.0);
    let cycle = |b: &Bench| {
        let c = b.project().cycle;
        (c.on, c.start / BAR, c.end / BAR)
    };
    assert_eq!(cycle(&b), (true, 0, 8));
    let before = b.project().clone();
    let (from, to) = (strip(&b, 8.0) - vec2(6.0, 0.0), strip(&b, 4.0));
    b.swipe(from, to);
    assert_eq!(cycle(&b), (true, 0, 4));
    b.undoes(&before);

    let before = b.project().clone();
    let (from, to) = (strip(&b, 2.0), strip(&b, 5.0));
    b.swipe(from, to);
    assert_eq!(cycle(&b), (true, 3, 7));
    b.undoes(&before);

    let place = strip(&b, 5.0);
    let before = b.project().clone();
    b.tap(place);
    assert_eq!(cycle(&b), (false, 3, 7));
    b.undoes(&before);

    // Where there is no cycle, a new one is drawn, and turned on in the same step.
    let before = b.project().clone();
    let (from, to) = (strip(&b, 11.0), strip(&b, 9.0));
    b.swipe(from, to);
    assert_eq!(cycle(&b), (true, 9, 11));
    b.undoes(&before);
}

#[test]
fn the_ends_of_the_cycle_reach_down_over_the_bar_numbers() {
    let mut b = Bench::new("cycle ends", Template::SlowSoul);
    let numbers = |b: &Bench, bar: f64| pos2(b.at(bar, 0).x, 60.0);
    let cycle = |b: &Bench| (b.project().cycle.start / BAR, b.project().cycle.end / BAR);
    let before = b.project().clone();
    let (from, to) = (numbers(&b, 8.0) + vec2(10.0, 0.0), numbers(&b, 5.0));
    b.swipe(from, to);
    assert_eq!(cycle(&b), (0, 5));
    b.undoes(&before);

    // The playhead stands on the first bar line, and there it goes first.
    let (from, to) = (numbers(&b, 0.0), numbers(&b, 3.0));
    b.swipe(from, to);
    b.rest(4);
    assert_eq!(cycle(&b), (0, 5));
    assert_eq!(b.studio.status().tick.round() as Tick, 3 * BAR);
    // Now it is out of the way.
    let (from, to) = (numbers(&b, 0.0), numbers(&b, 2.0));
    b.swipe(from, to);
    assert_eq!(cycle(&b), (2, 5));
}

#[test]
fn the_ruler_moves_the_playhead() {
    let mut b = Bench::new("ruler", Template::SlowSoul);
    let place = pos2(b.at(5.0, 0).x + 3.0, 60.0);
    b.tap(place);
    b.rest(4);
    assert_eq!(b.studio.status().tick.round() as Tick, 5 * BAR);
    let to = pos2(b.at(2.0, 0).x, 60.0);
    b.swipe(place, to);
    b.rest(4);
    assert_eq!(b.studio.status().tick.round() as Tick, 2 * BAR);
}

#[test]
fn the_buttons_of_the_action_bar_do_what_they_say() {
    let mut b = Bench::new("bar", Template::SlowSoul);
    let id = b.region(1).id;
    let place = b.at(3.0, 1);
    b.tap(place);

    let before = b.project().clone();
    b.press("Duplicate");
    assert_eq!(b.project().tracks[1].regions.len(), 2);
    assert_ne!(b.state.selected.only(), Some(id), "the copy is selected");
    b.undoes(&before);
    b.studio.dispatch(Action::Undo);
    b.state.selected = Selection::of(id);

    b.studio.dispatch(Action::Seek { tick: 3 * BAR });
    b.rest(6);
    let before = b.project().clone();
    b.press("More");
    b.press("Split at playhead");
    let lens: Vec<Tick> = b.project().tracks[1]
        .regions
        .iter()
        .map(|r| r.len / BAR)
        .collect();
    assert_eq!(lens, [3, 5]);
    b.undoes(&before);

    let before = b.project().clone();
    b.press("More");
    b.press("Mute");
    assert!(b.region(1).muted);
    b.undoes(&before);

    let before = b.project().clone();
    b.press("Delete");
    assert_eq!(b.project().tracks[1].regions.len(), 1);
    assert!(b.state.selected.is_empty());
    b.undoes(&before);
}

#[test]
fn tidy_timing_is_one_step_however_often_it_is_adjusted() {
    let mut b = Bench::new("tidy", Template::SlowSoul);
    let place = b.at(3.0, 1);
    b.tap(place);
    let before = b.project().clone();
    b.press("More");
    b.press("Tidy timing");
    b.press("1/8 triplet");
    assert_eq!(b.region(1).quantize.grid, 320);
    b.press("1/16");
    let strength = b.texts.iter().rev().find(|(t, _)| t == "85 %").unwrap().1;
    // The cap stands at 85 percent of its rail, below the words.
    let cap = pos2(strength.right() - 45.0, strength.center().y + 36.0);
    b.swipe(cap, cap - vec2(120.0, 0.0));
    let q = b.region(1).quantize;
    assert_eq!(q.grid, 240);
    assert!((0.3..0.7).contains(&q.strength), "{}", q.strength);
    b.key(Key::Escape, Modifiers::NONE);
    assert!(!b.says("Strength"), "closed");
    b.undoes(&before);
}

#[test]
fn transposing_goes_by_steps_and_drums_stay() {
    let mut b = Bench::new("transpose", Template::SlowSoul);
    let place = b.at(3.0, 1);
    b.tap(place);
    let before = b.project().clone();
    b.press("More");
    b.press("Transpose");
    b.press("Octave");
    assert_eq!(b.region(1).transpose.abs(), 12);
    b.key(Key::Escape, Modifiers::NONE);
    b.undoes(&before);

    let place = b.at(3.0, 3);
    b.tap(place);
    b.press("More");
    b.press("Transpose");
    assert!(!b.says("As played"), "the button is off on a drum track");
}

#[test]
fn the_keyboard_edits_regions() {
    let mut b = Bench::new("keys", Template::SlowSoul);
    let id = b.region(1).id;
    let place = b.at(3.0, 1);
    b.tap(place);
    let before = b.project().clone();
    b.key(Key::ArrowRight, Modifiers::NONE);
    let step = b.region(1).start;
    assert!(step > 0 && BAR % step == 0);
    b.undoes(&before);
    let before = b.project().clone();
    b.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(b.region(1).start, 0);
    b.undoes(&before);

    let before = b.project().clone();
    b.key(Key::D, Modifiers::COMMAND);
    assert_eq!(b.project().tracks[1].regions.len(), 2);
    b.undoes(&before);
    b.studio.dispatch(Action::Undo);
    b.state.selected = Selection::of(id);
    let before = b.project().clone();
    b.key(Key::Delete, Modifiers::NONE);
    assert!(b.project().tracks[1].regions.is_empty());
    b.undoes(&before);
}

#[test]
fn select_adds_and_removes_with_taps_and_draws_a_box() {
    let mut b = Bench::new("select", Template::SlowSoul);
    let before = b.project().clone();
    let ids = [1, 2, 3].map(|i| b.region(i).id);
    assert!(b.says("Tap a block to move, loop or edit it."));
    b.press("Select");
    assert!(b.state.selecting && b.says("Two fingers scroll."));
    let places = [1, 2, 3].map(|i| b.at(3.0, i));
    b.tap(places[0]);
    b.tap(places[1]);
    assert_eq!(b.state.selected.regions(), &ids[..2]);
    assert!(b.says("2 blocks") && b.says("Bars 1 to 8"));
    assert!(!b.says("Edit"), "there is no opening two at once");
    b.tap(places[0]);
    assert_eq!(b.state.selected.regions(), &ids[1..2]);
    b.tap(places[1]);
    assert!(b.state.selected.is_empty(), "taken away, and not opened");
    assert_eq!(b.state.open_region, None);

    // From any place that is not selected, over two of them.
    b.tap(places[2]);
    let (from, to) = (b.at(10.0, 1), b.at(6.0, 2));
    b.hold(from, to);
    assert_eq!(b.state.selected.regions(), [ids[2], ids[0], ids[1]]);
    // Back again: only what the box touches now is added.
    let back = b.finger(1, TouchPhase::Move, b.at(6.0, 1));
    b.frame(back);
    assert_eq!(b.state.selected.regions(), [ids[2], ids[0]]);
    b.lift(to);
    assert_eq!(b.axis().from, 0.0, "a box does not scroll");

    // An empty place lets go of all, and offers nothing.
    let empty = b.at(10.0, 1);
    b.tap(empty);
    assert!(b.state.selected.is_empty() && !b.says("Add an empty block"));
    assert_eq!(content(b.project()), content(&before));
    b.press("Select");
    assert!(!b.state.selecting);
}

#[test]
fn a_box_that_becomes_a_pinch_leaves_the_selection_as_it_was() {
    let mut b = Bench::new("box pinch", Template::SlowSoul);
    let id = b.region(3).id;
    b.press("Select");
    let place = b.at(3.0, 3);
    b.tap(place);
    let (from, to) = (b.at(10.0, 1), b.at(6.0, 2));
    b.hold(from, to);
    assert_eq!(b.state.selected.regions().len(), 3);
    let second = b.finger(2, TouchPhase::Start, to + vec2(-200.0, 0.0));
    b.frame(second);
    assert_eq!(b.state.selected.regions(), [id]);
    let mut events = b.finger(2, TouchPhase::End, to);
    events.extend(b.finger(1, TouchPhase::End, to));
    b.frame(events);

    // Two fingers go on zooming, whatever is on.
    let before = b.axis();
    let middle = b.at(4.0, 1);
    b.pinch(middle, vec2(60.0, 10.0), vec2(150.0, 10.0));
    assert!(b.axis().scale > before.scale * 2.0);
    assert_eq!(b.state.selected.regions(), [id]);
}

#[test]
fn a_mouse_chooses_several_with_shift_or_ctrl() {
    let mut b = Bench::new("shift", Template::SlowSoul);
    let ids = [1, 2, 3].map(|i| b.region(i).id);
    let places = [1, 2, 3].map(|i| b.at(3.0, i));
    b.click(places[0], Modifiers::NONE);
    b.click(places[1], Modifiers::SHIFT);
    b.click(places[2], Modifiers::COMMAND);
    assert_eq!(b.state.selected.regions(), ids);
    b.click(places[1], Modifiers::COMMAND);
    assert_eq!(b.state.selected.regions(), [ids[0], ids[2]]);
    assert!(!b.state.selecting, "the switch stays off");
    let missed = b.at(10.0, 1);
    b.click(missed, Modifiers::SHIFT);
    assert_eq!(b.state.selected.regions().len(), 2, "a miss costs nothing");
    // Without a key, one of several is selected alone, and only then opened.
    b.click(places[2], Modifiers::NONE);
    assert_eq!(b.state.selected.only(), Some(ids[2]));
    assert_eq!(b.state.open_region, None);

    let before = b.project().clone();
    b.frame(vec![Event::ModifiersChanged(Modifiers::SHIFT)]);
    let (from, to) = (b.at(7.0, 1), b.at(6.0, 2));
    b.mouse(from, to);
    b.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!(b.state.selected.regions(), [ids[2], ids[0], ids[1]]);
    assert_eq!(
        content(b.project()),
        content(&before),
        "a box, although it began on a block"
    );
}

#[test]
fn several_are_held_together_and_show_where_they_go() {
    let mut b = Bench::new("group", Template::SlowSoul);
    let ids = [1, 2].map(|i| b.region(i).id);
    b.state.selected = ids.to_vec().into();
    b.rest(2);
    // The finger is on one of them; it goes down as well, but they are on two tracks.
    let (from, to) = (b.at(2.0, 1), b.at(4.0, 3));
    b.hold(from, to);
    let held = |b: &Bench| b.arrange(|a| a.hold.clone());
    let super::Hold::Move(moving) = held(&b) else {
        panic!("{:?}", held(&b));
    };
    assert_eq!(
        (moving.region, (moving.row, moving.start)),
        (ids[0], (1, 2 * BAR))
    );
    assert!(b.says("Bar 3"));
    b.lift(to);
    assert_eq!(b.state.selected.regions(), ids, "still selected");

    // On one track they may go to another. To the left they stop together at bar 1.
    let mut b = Bench::new("group row", Template::SlowSoul);
    let region = b.region(1).id;
    b.studio.dispatch(Action::DuplicateRegion { region });
    b.studio.dispatch(Action::EndGesture);
    let ids: Vec<_> = b.project().tracks[1].regions.iter().map(|r| r.id).collect();
    b.state.selected = ids.clone().into();
    b.rest(2);
    let (from, to) = (b.at(10.0, 1), b.at(3.0, 0));
    b.hold(from, to);
    let super::Hold::Move(moving) = held(&b) else {
        panic!("{:?}", held(&b));
    };
    assert_eq!(
        (moving.region, (moving.row, moving.start)),
        (ids[1], (0, 8 * BAR))
    );
}

#[test]
fn escape_puts_back_what_is_held() {
    let mut b = Bench::new("escape", Template::SlowSoul);
    let before = b.project().clone();
    let place = b.at(4.0, 1);
    b.tap(place);
    let to = b.at(7.0, 1);
    b.hold(place, to);
    b.key(Key::Escape, Modifiers::NONE);
    b.lift(to);
    assert_eq!(content(b.project()), content(&before));
    assert_eq!(b.state.selected.only(), Some(b.region(1).id));
}

#[test]
fn the_edges_of_several_do_not_stretch_them() {
    let mut b = Bench::new("group edges", Template::SlowSoul);
    let before = b.project().clone();
    b.state.selected = vec![b.region(1).id, b.region(2).id].into();
    b.rest(2);
    let from = b.at(8.0, 1) - vec2(4.0, 0.0);
    b.frame(vec![Event::PointerMoved(from), button(from, true)]);
    b.frame(vec![Event::PointerMoved(from + vec2(60.0, 0.0))]);
    assert!(matches!(
        b.arrange(|a| a.hold.clone()),
        super::Hold::Move(_)
    ));
    b.frame(vec![button(from, false)]);
    assert_eq!(b.region(1).len, before.tracks[1].regions[0].len);
}

#[test]
fn the_keyboard_reaches_blocks_and_adds_more() {
    let mut b = Bench::new("reach", Template::SlowSoul);
    let ids = [1, 2, 3].map(|i| b.region(i).id);
    let track = b.project().tracks[2].id;
    b.studio.dispatch(Action::ArmTrack { track });
    b.rest(1);
    let before = b.project().clone();
    b.key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(b.state.selected.only(), Some(ids[1]), "on the armed track");
    b.key(Key::ArrowUp, Modifiers::SHIFT);
    assert_eq!(b.state.selected.regions(), [ids[1], ids[0]]);
    b.key(Key::ArrowDown, Modifiers::SHIFT);
    assert_eq!(b.state.selected.regions(), [ids[1], ids[0], ids[2]]);
    assert_eq!(
        content(b.project()),
        content(&before),
        "Shift with an arrow moves nothing"
    );
    b.key(Key::Escape, Modifiers::NONE);
    assert!(b.state.selected.is_empty());

    // From one that was let go of, the arrows lead to its neighbours, so that every block can be had alone.
    let region = ids[1];
    b.studio.dispatch(Action::DuplicateRegion { region });
    b.studio.dispatch(Action::EndGesture);
    b.rest(1);
    let copy = b.project().tracks[2].regions[1].id;
    for (way, wanted) in [
        (Key::ArrowRight, ids[1]),
        (Key::ArrowRight, copy),
        (Key::ArrowRight, copy),
        (Key::ArrowLeft, ids[1]),
    ] {
        b.key(way, Modifiers::NONE);
        assert_eq!(b.state.selected.only(), Some(wanted));
        b.key(Key::Escape, Modifiers::NONE);
    }

    b.key(Key::A, Modifiers::COMMAND);
    let all = b.project().tracks.iter().flat_map(|t| &t.regions).count();
    assert_eq!(b.state.selected.regions().len(), all);
    b.key(Key::Enter, Modifiers::NONE);
    assert_eq!(b.state.open_region, None, "there is no opening all of them");

    // Escape first lets go of the blocks and then of the switch.
    b.state.selecting = true;
    b.key(Key::Escape, Modifiers::NONE);
    assert!(b.state.selected.is_empty() && b.state.selecting);
    b.key(Key::Escape, Modifiers::NONE);
    assert!(!b.state.selecting);
}

#[test]
fn select_goes_off_when_the_notes_open_and_when_leaving() {
    let mut b = Bench::new("select off", Template::SlowSoul);
    b.press("Select");
    let place = b.at(3.0, 1);
    b.tap(place);
    b.press("Edit");
    b.rest(2);
    assert!(b.state.open_region.is_some() && !b.state.selecting);
    b.press("Done");
    b.rest(2);
    b.press("Select");
    b.state.view = View::Mix;
    b.rest(2);
    b.state.view = View::Arrange;
    b.rest(2);
    assert!(!b.state.selecting);
}

#[test]
fn an_empty_lane_offers_a_new_region() {
    let mut b = Bench::new("slot", Template::JustPlay);
    assert!(b.says("Press record, or play something and tap Capture."));
    let place = b.at(4.5, 0);
    b.tap(place);
    assert!(b.says("Add an empty block"));
    let before = b.project().clone();
    b.tap(place);
    let region = b.region(0);
    assert_eq!((region.start, region.len), (4 * BAR, 4 * BAR));
    assert_eq!(b.state.open_region, Some(region.id), "ready for notes");
    b.undoes(&before);
}

#[test]
fn the_view_follows_the_song_but_not_against_a_finger() {
    let mut b = Bench::new("follow", Template::SlowSoul);
    let region = b.region(3).id;
    b.studio.dispatch(Action::SetCycle {
        cycle: Cycle::default(),
    });
    b.studio.dispatch(Action::ResizeRegion {
        region,
        len: 60 * BAR,
    });
    b.studio.dispatch(Action::Seek { tick: 11 * BAR });
    b.studio.dispatch(Action::PlayStop);
    b.rest(240);
    let turned = b.axis().from;
    let playhead = b.studio.status().tick;
    assert!(playhead > 11.0 * BAR as f64);
    assert!(turned > 8.0 * BAR as f64, "turned the page: {turned}");
    // Looking somewhere else stays there.
    let (from, to) = (
        b.at(turned / BAR as f64 + 2.0, 1),
        b.at(turned / BAR as f64 + 10.0, 1),
    );
    b.swipe(from, to);
    let looked = b.axis().from;
    b.rest(120);
    if b.axis().x(b.studio.status().tick) > 1300.0 {
        assert_eq!(b.axis().from, looked);
        assert!(b.says("Follow the song"));
        b.press("Follow the song");
        b.rest(60);
        assert!(b.axis().x(b.studio.status().tick) < 1300.0);
    }
}

#[test]
fn a_resting_view_does_not_ask_for_more_frames() {
    let mut b = Bench::new("rest", Template::SlowSoul);
    let quiet = |b: &mut Bench, what: &str| {
        // Let popping notes, meters and animations come to an end.
        b.rest(240);
        assert!(b.repaint_after > 1.0, "{what}: {} s", b.repaint_after);
    };
    quiet(&mut b, "timeline");
    let place = b.at(3.0, 1);
    b.tap(place);
    quiet(&mut b, "selected region");
    b.press("Edit");
    let place = b.spot(PPQ * 3 + 500, 44);
    b.tap(place);
    quiet(&mut b, "editor after a note was heard");
    b.state.view = View::Mix;
    quiet(&mut b, "mixer");
    b.studio.dispatch(Action::PlayStop);
    b.rest(20);
    assert!(b.repaint_after < 0.1, "but it does while the song runs");
}

/// Songs count their blocks from the same number, so the ids of one are often there in the next as well.
#[test]
fn another_song_begins_with_nothing_selected() {
    let mut b = Bench::new("another song", Template::SlowSoul);
    let (at, name) = (0, "Verse".into());
    b.studio.dispatch(Action::AddSection { at, name });
    b.rest(2);
    let json = serde_json::to_string(b.project()).unwrap();
    let (bass, verse) = (b.region(1).id, b.project().sections[0].id);
    let everything = b.project().tracks.iter().flat_map(|t| &t.regions);
    let everything: Vec<RegionId> = everything.map(|r| r.id).collect();
    let section = Chosen::Section { id: verse };
    for selected in [Selection::of(bass), everything.into(), section.into()] {
        (b.state.selected, b.state.selecting) = (selected, true);
        b.rest(2);
        assert!(!b.state.selected.is_empty() && b.state.selecting);
        // A file that cannot be read changes nothing.
        let broken = "{".into();
        b.studio.dispatch(Action::LoadProject { json: broken });
        b.rest(2);
        assert!(!b.state.selected.is_empty() && b.state.selecting);
        let json = json.clone();
        b.studio.dispatch(Action::LoadProject { json });
        b.rest(2);
        assert!(b.state.selected.is_empty() && !b.state.selecting);
        let before = b.project().clone();
        b.key(Key::Delete, Modifiers::NONE);
        assert_eq!(*b.project(), before);
    }
    b.edit(1);
    b.state.selected_notes = vec![b.region(1).notes[0].id];
    b.studio.dispatch(Action::LoadProject { json });
    b.rest(2);
    assert_eq!(b.state.open_region, None);
    assert!(b.state.selected_notes.is_empty());
}

// ---------------------------------------------------------------- headers

#[test]
fn headers_arm_mute_and_reorder() {
    let mut b = Bench::new("heads", Template::SlowSoul);
    let ids: Vec<TrackId> = b.project().tracks.iter().map(|t| t.id).collect();
    let heads = [0, 1, 2].map(|i| b.head(i));
    b.tap(heads[2].name.center());
    assert_eq!(b.studio.view().armed, Some(ids[2]));

    let before = b.project().clone();
    b.tap(heads[1].mute.center());
    assert!(b.project().tracks[1].mix.mute);
    assert_eq!(b.studio.view().armed, Some(ids[2]), "mute does not arm");
    b.undoes(&before);

    let before = b.project().clone();
    let down = heads[2].name.center().y - heads[0].name.center().y;
    let from = pos2(20.0, heads[0].name.center().y);
    b.swipe(from, from + vec2(4.0, down + 10.0));
    let now: Vec<TrackId> = b.project().tracks.iter().map(|t| t.id).collect();
    assert_eq!(now, [ids[1], ids[2], ids[0], ids[3]]);
    b.undoes(&before);

    let before = b.project().clone();
    let volume = b.project().tracks[0].mix.volume;
    let from = heads[0].volume.center();
    b.swipe(from, from + vec2(-30.0, 2.0));
    let now = b.project().tracks[0].mix.volume;
    assert!((0.2..0.4).contains(&(volume - now)), "{volume} {now}");
    b.undoes(&before);
}

#[test]
fn tracks_are_added_named_and_deleted() {
    let mut b = Bench::new("tracks", Template::JustPlay);
    let before = b.project().clone();
    b.press("Track");
    assert!(b.says("Add a track"));
    b.press("Drums");
    b.press("Studio Kit");
    assert_eq!(b.project().tracks.len(), 2);
    assert_eq!(b.project().tracks[1].name, "Studio Kit");
    b.undoes(&before);

    let before = b.project().clone();
    b.press("Drummer");
    b.press("4");
    b.press("Neo soul");
    let region = b.region(1);
    assert_eq!(region.len, 4 * BAR);
    assert_eq!(b.state.selected.only(), Some(region.id));
    b.undoes(&before);

    let menu = b.head(0).more.center();
    b.tap(menu);
    b.press("Rename");
    let before = b.project().clone();
    b.rest(3);
    b.frame(vec![Event::Text("Lead sheet".into())]);
    b.key(Key::Enter, Modifiers::NONE);
    assert_eq!(b.project().tracks[0].name, "Lead sheet");
    b.undoes(&before);

    let before = b.project().clone();
    b.tap(menu);
    b.press("Change sound");
    // Those at the top of the list, whatever they are called by now.
    let patches = b.studio.catalog().patches.iter();
    let mut keys = patches.filter(|p| p.category == Category::Keys);
    let [first, second] = [1, 0].map(|n| keys.nth(n).unwrap().name.clone());
    b.press(&first);
    b.press(&second);
    // The cross has no word to tap.
    b.key(Key::Escape, Modifiers::NONE);
    assert_eq!(b.project().tracks[0].patch.name, second);
    b.undoes(&before);

    let before = b.project().clone();
    b.tap(menu);
    b.press("Delete track");
    assert_eq!(b.project().tracks.len(), 1);
    b.undoes(&before);
}

// ---------------------------------------------------------------- editor

#[test]
fn notes_are_added_moved_stretched_and_deleted() {
    let mut b = Bench::new("notes", Template::SlowSoul);
    b.edit(1);
    let armed = b.studio.view().armed;
    assert_eq!(
        armed,
        Some(b.project().tracks[1].id),
        "the guitar plays this track now"
    );

    // Empty space: a note, which is heard.
    let before = b.project().clone();
    let count = b.region(1).notes.len();
    let place = b.spot(PPQ * 3 + 500, 44);
    b.tap(place);
    assert_eq!(b.region(1).notes.len(), count + 1);
    let id = b.state.selected_notes[0];
    let find = |b: &Bench, id| {
        b.region(1)
            .notes
            .iter()
            .find(|n| n.id == id)
            .cloned()
            .unwrap()
    };
    let added = find(&b, id);
    assert_eq!((added.start, added.key), (PPQ * 3 + 480, 44));
    b.undoes(&before);
    let place = b.note(id, 0.5);
    b.tap(place);
    assert_eq!(b.state.selected_notes, [id]);
    assert_eq!(b.keys_sounding(), [44]);
    b.rest(30);
    assert!(b.keys_sounding().is_empty(), "and falls silent by itself");

    // Two semitones up and one beat to the right.
    let before = b.project().clone();
    let from = b.note(id, 0.4);
    let to = b.spot(added.start + PPQ, 46) + (from - b.spot(added.start, 44));
    b.hold(from, to);
    assert!(b.says("A#2"), "says which key it is on");
    b.lift(to);
    let moved = find(&b, id);
    assert_eq!((moved.start, moved.key), (added.start + PPQ, 46));
    b.undoes(&before);

    let before = b.project().clone();
    let from = b.note(id, 1.0) + vec2(12.0, 0.0);
    let one_beat = b.spot(PPQ, 44).x - b.spot(0, 44).x;
    b.swipe(from, from + vec2(one_beat, 3.0));
    assert_eq!(find(&b, id).len, moved.len + PPQ);
    b.undoes(&before);

    let before = b.project().clone();
    b.press("Octave");
    assert_eq!(find(&b, id).key, 58, "the last of the two buttons goes up");
    b.undoes(&before);

    let before = b.project().clone();
    b.key(Key::ArrowDown, Modifiers::ALT);
    assert_eq!(find(&b, id).key, 57);
    b.undoes(&before);

    let before = b.project().clone();
    b.press("Delete");
    assert_eq!(b.region(1).notes.len(), count);
    b.undoes(&before);
}

#[test]
fn a_finger_on_an_unselected_note_scrolls() {
    let mut b = Bench::new("safe", Template::SlowSoul);
    b.edit(1);
    let id = b.region(1).notes[4].id;
    let before = b.project().clone();
    let from = b.note(id, 0.5);
    b.swipe(from, from + vec2(-120.0, 0.0));
    assert_eq!(content(b.project()), content(&before));
    let now = b.note(id, 0.5);
    assert!((from.x - now.x - 120.0).abs() < 12.0, "scrolled");
    // A mouse is precise enough to grab it.
    b.mouse(now, now + vec2(0.0, -40.0));
    assert_ne!(content(b.project()), content(&before));
    b.undoes(&before);
}

#[test]
fn many_notes_are_selected_with_a_box_and_get_louder_together() {
    let mut b = Bench::new("box", Template::SlowSoul);
    b.edit(2);
    b.press("Select");
    let (from, to) = (b.spot(-40, 67), b.spot(BAR - 200, 53));
    b.swipe(from, to);
    assert_eq!(b.state.selected_notes.len(), 4, "the first chord");
    let chord = b.state.selected_notes.clone();
    // A tap adds and removes.
    let fifth = b.region(2).notes[4].id;
    let place = b.note(fifth, 0.5);
    b.tap(place);
    assert_eq!(b.state.selected_notes.len(), 5);
    b.tap(place);
    assert_eq!(b.state.selected_notes, chord);

    let before = b.project().clone();
    let vel = |b: &Bench| -> Vec<u8> {
        let notes = &b.region(2).notes;
        notes
            .iter()
            .filter(|n| chord.contains(&n.id))
            .map(|n| n.vel)
            .collect()
    };
    let was = vel(&b);
    let lane = b.arrange(|a| a.editor.grid_area()).bottom() + 50.0;
    let stem = pos2(b.spot(0, 60).x, lane);
    b.swipe(stem, stem - vec2(0.0, 20.0));
    let now = vel(&b);
    assert!(now.iter().zip(&was).all(|(a, b)| a > b), "{was:?} {now:?}");
    assert!(now.iter().zip(&was).all(|(a, b)| a - b == now[0] - was[0]));
    b.undoes(&before);

    b.press("All");
    assert_eq!(b.state.selected_notes.len(), b.region(2).notes.len());
    b.key(Key::Escape, Modifiers::NONE);
    assert!(b.state.selected_notes.is_empty());
    b.key(Key::Escape, Modifiers::NONE);
    assert_eq!(b.state.open_region, None);
}

#[test]
fn the_keyboard_at_the_side_can_be_played() {
    let mut b = Bench::new("gutter", Template::SlowSoul);
    b.edit(1);
    let keys = b.arrange(|a| a.editor.grid_area()).left() - 40.0;
    let row = |b: &Bench, key| pos2(keys, b.spot(0, key).y);
    let (low, high) = (row(&b, 40), row(&b, 43));
    let mut events = b.finger(1, TouchPhase::Start, low);
    events.extend(b.finger(2, TouchPhase::Start, high));
    b.frame(events);
    assert_eq!(b.keys_sounding(), [40, 43]);
    let to = row(&b, 41);
    let events = b.finger(1, TouchPhase::Move, to);
    b.frame(events);
    assert_eq!(b.keys_sounding(), [41, 43]);
    let mut events = b.finger(1, TouchPhase::End, to);
    events.extend(b.finger(2, TouchPhase::End, high));
    b.frame(events);
    assert!(b.keys_sounding().is_empty());
}

#[test]
fn the_line_above_the_notes_can_be_pulled_and_the_tracks_shrink_to_lines() {
    let mut b = Bench::new("pull", Template::SlowSoul);
    b.edit(1);
    let grid = |b: &Bench| b.arrange(|a| a.editor.grid_area());
    assert_eq!(b.arrange(|a| a.row), scene::LINE);
    let before = grid(&b);
    assert!(before.top() > scene::ZONE + 3.0 * scene::LINE, "{before:?}");
    // By the name of the region, and by the ruler when the finger goes down instead of along it.
    for x in [100.0, 700.0] {
        let was = grid(&b);
        let from = pos2(x, was.top() - 14.0);
        b.swipe(from, from + vec2(2.0, 40.0));
        assert!((grid(&b).top() - was.top() - 40.0).abs() < 12.0, "{x}");
    }
    assert_eq!(b.studio.status().tick, 0.0, "nothing was sought");
    b.press("Full height");
    b.rest(2);
    assert!(grid(&b).top() < 60.0, "{:?}", grid(&b));
    assert!(!b.says("Velvet Room"), "no tracks");
    b.press("Show the tracks");
    b.rest(2);
    assert!(b.says("Velvet Room") && b.says("Show all"));
    b.press("Done");
    b.rest(2);
    assert!(b.arrange(|a| a.row) >= scene::ROW);
}

#[test]
fn undo_in_the_editor_keeps_it_open_and_deleting_the_region_closes_it() {
    let mut b = Bench::new("open", Template::SlowSoul);
    let id = b.edit(1);
    let place = b.spot(PPQ * 3 + 500, 44);
    b.tap(place);
    b.studio.dispatch(Action::Undo);
    b.rest(2);
    assert_eq!(b.state.open_region, Some(id));
    assert!(b.state.selected_notes.is_empty());
    b.studio.dispatch(Action::DeleteRegion { region: id });
    b.rest(2);
    assert_eq!(b.state.open_region, None);
    assert!(b.says("Drummer"), "the add buttons are back");
}
