//! Arrange: tracks on the left, their regions along a timeline, and the editor below.
//!
//! | | |
//! |---|---|
//! | [`time`], [`scene`], [`heard`], [`words`] | plain calculations with tests |
//! | [`pick`] | several regions at once, and which one an arrow key means |
//! | [`gesture`] | fingers become taps, drags and pinches |
//! | [`paint`] | regions, notes, ruler |
//! | [`timeline`], [`heads`] | the two surfaces: what fingers do there, and how it looks |
//! | [`handles`] | the playhead and the ends of the cycle for somebody without a pointer |
//! | [`actions`], [`sheets`] | the bar for what is selected; adding and changing tracks |
//! | [`sections`] | verse and chorus: the row of names above the timeline, and naming them |
//! | [`editor`] | the notes of one region |
//!
//! Every frame first turns fingers into [`Action`]s and then draws the song as it is afterwards.

mod actions;
pub mod editor;
pub mod gesture;
mod handles;
mod heads;
pub mod heard;
pub mod paint;
mod pick;
pub mod scene;
mod sections;
mod sheets;
pub mod time;
mod timeline;
pub mod words;

pub use heads::sound_of;

use super::{
    frame, keys,
    mix::level::Meters,
    state::{Selection, UiState},
    widgets::focus_ring,
};
use crate::{studio::Studio, theme};
use editor::Editor;
use eframe::egui::{
    accesskit::Role, vec2, Context, Event, Id, Key, Modifiers, Rect, Sense, Ui, WidgetInfo,
};
use gesture::{Gestures, Glide};
use pick::Way;
use rh_model::{
    Action, Category, Chosen, Project, RegionId, SectionId, Tick, TrackId, TransportState,
};
use scene::Scene;
use sheets::{Drummer, Open, Sounds};
use std::sync::{Arc, Mutex};
use time::Axis;
use timeline::{Hold, Slot};

/// Fill the available space with the arrangement.
pub fn show(ui: &mut Ui, studio: &mut Studio, state: &mut UiState) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let memory: Arc<Mutex<Arrange>> = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Mutex<Arrange>>>(Id::unique("arrange"))
            .clone()
    });
    let mut arrange = memory.lock().unwrap_or_else(|e| e.into_inner());
    arrange.show(ui, area, studio, state);
}

/// What lies on top of Arrange, for pictures. `loop` lets the second track go on as a loop, mutes a region and looks
/// at it from close by; `far` looks away from the playhead. `select` turns `Select` on, and `several` also selects the
/// first regions of three tracks. The others are about sections, for a song that has some: `section` selects the second
/// one, `copied` has also copied the first, `naming` and `renaming` open the panels.
pub const PRETENDED: [&str; 18] = [
    "track",
    "added",
    "drummer",
    "menu",
    "rename",
    "tidy",
    "transpose",
    "grid",
    "slot",
    "loop",
    "far",
    "more",
    "select",
    "several",
    "section",
    "copied",
    "naming",
    "renaming",
];

/// Open one of [`PRETENDED`] with the next frame, as a finger would.
pub fn pretend(ctx: &Context, what: &str) {
    let memory: Arc<Mutex<Arrange>> = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Mutex<Arrange>>>(Id::unique("arrange"))
            .clone()
    });
    let mut arrange = memory.lock().unwrap_or_else(|e| e.into_inner());
    arrange.pretend = PRETENDED.into_iter().find(|p| *p == what);
}

/// What Arrange remembers between frames.
struct Arrange {
    axis: Axis,
    /// How far the track list is scrolled down.
    scroll: f32,
    /// The height of a track in the last frame.
    row: f32,
    glide: Glide,
    /// Where the view is heading when it turns the page.
    heading: Option<f64>,
    /// The view follows the playhead until the user looks elsewhere.
    follow: bool,
    was_rolling: bool,
    time: Gestures,
    heads: Gestures,
    hold: Hold,
    head_hold: heads::Hold,
    slot: Option<Slot>,
    panel: Option<actions::Panel>,
    /// Where `Paste` said it goes when a finger came down on it. The song may play on meanwhile.
    aimed: Option<Tick>,
    /// The section that was selected in the last frame.
    lit: Option<SectionId>,
    /// Where the button for a new section is.
    section_button: Rect,
    open: Option<Open>,
    /// A text field had the keys in the last frame. The Enter that ends it is still its own.
    typing: bool,
    /// When Ctrl + V was heard, until the key comes up. Held down it comes again and again.
    pasted: Option<f64>,
    /// Arrow keys are moving something; one undo step until they are released.
    nudging: bool,
    steps: handles::Steps,
    /// The track whose volume a key that is down is changing.
    turned: Option<TrackId>,
    /// The track that the guitar played in the last frame.
    armed: Option<TrackId>,
    /// The track that lent the guitar to the one whose notes are open or whose sound is being chosen, and that one.
    lent: Option<Loan>,
    /// The notes were closed with a key: the first deed of the row that comes back gets the focus.
    back_to_row: bool,
    /// The region that Escape let go of, and where the playhead was. From there the arrow keys go on.
    left_off: Option<(RegionId, Tick)>,
    meters: Meters,
    editor: Editor,
    reveal: Option<Sight>,
    /// The song the view was fitted to.
    fitted: Option<Fitted>,
    /// One of [`PRETENDED`].
    pretend: Option<&'static str>,
}

/// What to bring into view.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sight {
    Track(TrackId),
    Region(RegionId),
    Section(SectionId),
}

#[derive(Clone, Copy, PartialEq)]
struct Fitted {
    revision: u32,
    width: f32,
}

impl Default for Arrange {
    fn default() -> Self {
        Self {
            axis: Axis {
                scale: 0.02,
                from: 0.0,
            },
            scroll: 0.0,
            row: 0.0,
            glide: Glide::default(),
            heading: None,
            follow: true,
            was_rolling: false,
            time: Gestures::default(),
            heads: Gestures::default(),
            hold: Hold::None,
            head_hold: heads::Hold::None,
            slot: None,
            panel: None,
            aimed: None,
            lit: None,
            section_button: Rect::ZERO,
            open: None,
            typing: false,
            pasted: None,
            nudging: false,
            steps: handles::Steps::default(),
            turned: None,
            armed: None,
            lent: None,
            back_to_row: false,
            left_off: None,
            meters: Meters::default(),
            editor: Editor::default(),
            reveal: None,
            fitted: None,
            pretend: None,
        }
    }
}

/// The guitar on its way from one track to another.
#[derive(Clone, Copy)]
struct Loan {
    /// In another song the same numbers belong to other tracks.
    song: u32,
    from: TrackId,
    to: TrackId,
}

impl Loan {
    /// Not when somebody has chosen another track meanwhile.
    fn goes_on(&self, studio: &Studio) -> bool {
        self.song == studio.songs_opened() && studio.view().armed == Some(self.to)
    }
}

pub(super) fn rolling(studio: &Studio) -> bool {
    matches!(
        studio.status().state,
        TransportState::Playing | TransportState::Recording
    )
}

/// Dispatch and close the undo step.
pub(super) fn act(studio: &mut Studio, action: Action) {
    studio.dispatch(action);
    studio.dispatch(Action::EndGesture);
}

/// Words that are painted here. Screen readers find them, and say them whenever they change.
pub(super) fn status(ui: &Ui, rect: Rect, tag: &str, words: &str) {
    let response = ui.interact(rect, ui.unique_id().with(tag), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Status, true, words));
    frame::aloud(ui, &response, false);
}

/// The region that appeared between `before` and now, for example a copy.
fn newest_region(project: &Project, before: u32) -> Option<RegionId> {
    let regions = project.tracks.iter().flat_map(|t| &t.regions);
    regions.map(|r| r.id).filter(|id| *id >= before).max()
}

impl Arrange {
    fn show(&mut self, ui: &mut Ui, area: Rect, studio: &mut Studio, state: &mut UiState) {
        let now = ui.input(|i| i.time);
        if self.meters.feed(studio.status(), now) {
            theme::keep_moving(ui.ctx());
        }
        let window = ui.ctx().content_rect().width();
        let tracks = studio.view().project.tracks.len();
        let editing = state.open_region.is_some();
        let (mut above, below) = self.editor.split(area, tracks, editing);
        // The names of the sections, for as long as there are some and no notes are open.
        let names = !editing && sections::named(studio.view()).next().is_some();
        let names = names.then(|| {
            let (names, rest) = above.split_top_bottom_at_y(above.top() + sections::ROW);
            above = rest;
            names
        });
        let mut scene = Scene::new(above, window, tracks, editing);
        if !editing {
            // For every song with sections, so that the tracks stand still when one is tapped.
            let clip = studio.view().clip.is_some();
            let lines = actions::lines_above_foot(ui, &scene, names.is_some(), clip);
            scene = scene.with_lines_above_foot(lines, tracks);
        }
        if std::mem::replace(&mut self.row, scene.row) != scene.row {
            // The tracks became higher or lower: stay with the one that matters.
            let one = state.selected.only().map(Sight::Region);
            self.reveal = self.reveal.or(one);
        }
        let armed = studio.view().armed;
        let fingers = self.time.is_down() || self.heads.is_down();
        if std::mem::replace(&mut self.armed, armed) != armed && !fingers {
            // A key or a pedal may have led to one that is out of sight.
            self.reveal = self.reveal.or(armed.map(Sight::Track));
        }
        self.fit_new_song(studio, &scene);
        self.show_sight(studio, &scene);
        if let Some(row) = names {
            self.section_row(ui, studio, state, &scene, row);
        }

        if above.height() > scene::ZONE {
            self.touch_time(ui, studio, state, &scene);
            self.touch_heads(ui, studio, &scene);
            self.move_view(ui, studio, &scene);
            self.keys(ui, studio, state);
            let ring = self.ruler_keys(ui, studio, &scene);
            self.paint_time(ui, studio, state, &scene);
            if let Some(place) = ring {
                focus_ring(ui, place);
            }
            self.paint_heads(ui, studio, state, &scene, editing);
            if !editing {
                self.action_bar(ui, studio, state, &scene);
            }
        } else {
            // Out of sight behind the editor: nothing goes on by itself.
            self.time.reset();
            self.heads.reset();
            self.glide.stop();
            self.keys(ui, studio, state);
        }
        match (below, state.open_region) {
            (Some(rect), Some(region)) => {
                let end = self.editor.show(ui, rect, studio, state, region);
                if end {
                    self.close_editor(studio, state);
                    self.back_to_row = ui.ctx().memory(|m| m.focused().is_some());
                }
                if let Some(anchor) = self.editor.wants_tidy.take() {
                    self.open_tidy(region, anchor);
                }
            }
            _ => {
                self.editor.rest(studio);
                // Undo may have taken the block whose notes were open.
                if state.open_region.is_none() && !matches!(self.open, Some(Open::Sounds(_))) {
                    self.give_back(studio);
                }
            }
        }
        if let Some(what) = self.pretend.take() {
            self.pretended(studio, state, &scene, what);
        }
        self.sheets(ui, studio, state);
    }

    fn pretended(&mut self, studio: &mut Studio, state: &mut UiState, scene: &Scene, what: &str) {
        let project = &studio.view().project;
        let Some(track) = project.tracks.get(1) else {
            return;
        };
        let bar = project.time_sig.bar_ticks();
        let regions = [1, 2].map(|i| project.tracks.get(i)?.regions.first().map(|r| r.id));
        let anchor = heads::parts(scene, scene.head(1, self.scroll)).more;
        let deed = Rect::from_center_size(scene.foot.center(), vec2(120.0, 52.0));
        let (id, text) = (track.id, track.name.clone());
        let region = state.selected.only().unwrap_or_default();
        let firsts = project.tracks.iter().filter_map(|t| t.regions.first());
        let several: Vec<_> = firsts.take(3).map(|r| r.id).collect();
        let sections: Vec<_> = sections::named(studio.view()).map(|s| s.id).collect();
        match what {
            "track" => self.open = Some(Open::Sounds(Sounds::for_new_track(studio))),
            "added" => {
                let mut sounds = Sounds::for_new_track(studio);
                // Of the kind that the list opens with in the songs of the pictures.
                let mut patches = studio.catalog().patches.iter();
                let guitar = patches.find(|p| p.category == Category::Guitar);
                let preset = guitar.unwrap_or(&track.patch).id.clone();
                sounds.add(studio, preset);
                self.open = Some(Open::Sounds(sounds));
            }
            "drummer" => self.open = Some(Open::Drummer(Drummer::new(studio))),
            "menu" => self.open = Some(Open::Menu { track: id, anchor }),
            "rename" => {
                self.open = Some(Open::Rename {
                    track: id,
                    anchor,
                    text,
                });
            }
            "tidy" => self.open_tidy(region, deed),
            "transpose" => {
                self.panel = Some(actions::Panel::Transpose {
                    region,
                    anchor: deed,
                });
            }
            "grid" => self.editor.pretend_menu(),
            "loop" => {
                if let [Some(bass), Some(pad)] = regions {
                    let len = 28 * bar;
                    act(studio, Action::ResizeRegion { region: bass, len });
                    let muted = true;
                    act(studio, Action::MuteRegion { region: pad, muted });
                }
                self.axis.from = 6.6 * bar as f64;
                self.axis.scale *= 0.8;
                self.follow = false;
            }
            "far" => {
                self.axis.scale *= 4.2;
                self.axis.from = 1.3 * bar as f64;
                self.follow = false;
                self.heading = None;
            }
            "more" => {
                if let ([_, id, ..], true) = (&sections[..], state.selected.is_empty()) {
                    state.selected = Chosen::Section { id: *id }.into();
                }
                self.panel = Some(actions::Panel::More { anchor: deed });
            }
            "select" => state.selecting = true,
            "several" => (state.selecting, state.selected) = (true, several.into()),
            "naming" => {
                let own = String::new();
                self.open = Some(Open::NewSection {
                    at: 2 * bar,
                    anchor: self.section_button,
                    own,
                });
            }
            "section" | "copied" | "renaming" => {
                let [first, second, ..] = sections[..] else {
                    return;
                };
                if what == "copied" {
                    let what = Chosen::Section { id: first };
                    act(studio, Action::Copy { what });
                }
                state.selected = Chosen::Section { id: second }.into();
                if what == "renaming" {
                    self.rename_section(studio, second, deed);
                }
            }
            _ => self.slot = Slot::pretend(studio),
        }
    }

    fn close_editor(&mut self, studio: &mut Studio, state: &mut UiState) {
        self.editor.rest(studio);
        state.open_region = None;
        state.selected_notes.clear();
        self.give_back(studio);
    }

    /// Give the guitar to a track for as long as its notes are open or its sound is being chosen. Not while something is
    /// recorded: that goes on wherever the guitar goes.
    fn lend(&mut self, studio: &mut Studio, track: TrackId) {
        if studio.view().recording.is_some() {
            return;
        }
        // From one block to the next it is still on loan from the first track.
        let armed = studio.view().armed;
        let lent = self.lent.filter(|loan| loan.goes_on(studio));
        let from = lent.map(|loan| loan.from).or(armed);
        let from = from.filter(|from| *from != track);
        let song = studio.songs_opened();
        self.lent = from.map(|from| Loan {
            song,
            from,
            to: track,
        });
        studio.dispatch(Action::ArmTrack { track });
    }

    fn give_back(&mut self, studio: &mut Studio) {
        let lent = self.lent.take().filter(|loan| loan.goes_on(studio));
        if let Some(track) = lent.map(|loan| loan.from) {
            if studio.view().recording.is_some() {
                return;
            }
            if scene::track_index(&studio.view().project, track).is_some() {
                studio.dispatch(Action::ArmTrack { track });
                // It need not come into sight for that.
                self.armed = studio.view().armed;
            }
        }
    }

    /// Show a region's notes. Its track is played meanwhile, so that they sound as they will.
    fn open_editor(&mut self, studio: &mut Studio, state: &mut UiState, region: RegionId) {
        let project = &studio.view().project;
        let Some((track, _)) = scene::find(project, region) else {
            return;
        };
        let track = project.tracks[track].id;
        if state.open_region != Some(region) {
            state.selected_notes.clear();
        }
        state.selected = Selection::of(region);
        state.open_region = Some(region);
        self.slot = None;
        self.panel = None;
        self.editor.open(region);
        self.reveal = Some(Sight::Region(region));
        self.lend(studio, track);
    }

    /// Scroll as little as possible so that a track, a region or the bars of a section can be seen.
    fn show_sight(&mut self, studio: &Studio, scene: &Scene) {
        let view = studio.view();
        let (row, bars) = match self.reveal.take() {
            None => return,
            Some(Sight::Track(id)) => (scene::track_index(&view.project, id), None),
            Some(Sight::Section(id)) => {
                let span = sections::find(view, id);
                (None, span.map(|span| (span.start, span.end)))
            }
            Some(Sight::Region(id)) => match scene::find(&view.project, id) {
                Some((row, r)) => (Some(row), Some((r.start, r.start + r.len))),
                None => return,
            },
        };
        if let Some(row) = row {
            let top = row as f32 * scene.row;
            let least = (top + scene.row - scene.heads.height()).clamp(0.0, top);
            self.scroll = self.scroll.clamp(least, top);
        }
        let Some((start, end)) = bars else { return };
        let width = scene.lanes.width();
        let (left, right) = (self.axis.x(start as f64), self.axis.x(end as f64));
        if right < 40.0 || left > width - 40.0 {
            self.axis.from = start as f64 - (width * 0.08) as f64 / self.axis.scale;
            self.heading = None;
            self.follow = false;
        }
    }

    /// A song that was just opened is shown whole. An empty undo history gives it away.
    fn fit_new_song(&mut self, studio: &Studio, scene: &Scene) {
        let view = studio.view();
        let now = Fitted {
            revision: view.revision,
            width: scene.lanes.width(),
        };
        let fresh = !view.can_undo && !view.can_redo && view.recording.is_none();
        let first = self.fitted.is_none();
        if first || (fresh && self.fitted.is_some_and(|f| f.revision != now.revision)) {
            self.fit(&view.project, scene);
            self.scroll = 0.0;
            self.follow = true;
            self.left_off = None;
        }
        self.fitted = Some(now);
    }

    fn fit(&mut self, project: &Project, scene: &Scene) {
        let bar = project.time_sig.bar_ticks();
        let end = scene::last_end(project);
        // Some air behind the song, and never so close that eight bars fill the screen.
        let shown = (end + end / 12).max(12 * bar);
        self.axis = Axis::fit(0, shown, scene.lanes.width());
        self.heading = None;
        self.glide.stop();
    }

    fn song_end(&self, studio: &Studio) -> Tick {
        let view = studio.view();
        let p = &view.project;
        let also = p.cycle.end.max(studio.status().tick as Tick);
        time::song_end(
            p.tracks.iter().flat_map(|t| &t.regions),
            also,
            p.time_sig.bar_ticks(),
        )
    }

    /// Glide, follow the playhead, and stay within the song.
    fn move_view(&mut self, ui: &Ui, studio: &Studio, scene: &Scene) {
        let width = scene.lanes.width();
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        if self.glide.moving() {
            let way = self.glide.step(dt);
            self.axis.scroll(way.x);
            self.scroll -= way.y;
            theme::keep_moving(ui.ctx());
        }
        let now = rolling(studio);
        if now && !self.was_rolling {
            self.follow = true;
        }
        self.was_rolling = now;
        let playhead = studio.status().tick;
        if now && !self.time.is_down() && !self.glide.moving() {
            let x = self.axis.x(playhead);
            if self.follow {
                if self.heading.is_none() {
                    self.heading = time::follow(&self.axis, playhead, width);
                }
            } else if (width * 0.03..width * 0.9).contains(&x) {
                // Back in sight: carry on together.
                self.follow = true;
            }
        }
        if let Some(to) = self.heading {
            let way = to - self.axis.from;
            let px = (way * self.axis.scale) as f32;
            if px.abs() < 0.7 || px.abs() > width * 2.0 || !theme::motion() {
                self.axis.from = to;
                self.heading = None;
            } else {
                self.axis.from += way * (1.0 - (-dt * 14.0).exp()) as f64;
                theme::keep_moving(ui.ctx());
            }
        }
        self.axis.confine(self.song_end(studio), width);
        let deepest = scene.deepest(studio.view().project.tracks.len());
        self.scroll = self.scroll.clamp(0.0, deepest);
    }

    fn keys(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState) {
        let ctx = ui.ctx();
        let covered = !ui.is_enabled()
            || ctx.memory(|m| m.top_modal_layer().is_some())
            || self.open.is_some()
            || self.panel.is_some()
            || state.sheet.is_some();
        // With the editor open, keys are for notes. In a text field they are for the text.
        let typing = ctx.text_edit_focused();
        let typed = std::mem::replace(&mut self.typing, typing) || typing;
        if covered || state.open_region.is_some() || typed {
            return;
        }
        self.command_keys(ui, studio, state);
        // The others belong to the button that has the focus.
        if self.open.is_some() || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let pressed = |m: Modifiers, k: Key| ui.input_mut(|i| i.count_and_consume_key(m, k));
        // Before the plain arrows, as egui ignores an extra Shift.
        for (key, way) in [
            (Key::ArrowLeft, Way::Left),
            (Key::ArrowRight, Way::Right),
            (Key::ArrowUp, Way::Up),
            (Key::ArrowDown, Way::Down),
        ] {
            for _ in 0..pressed(Modifiers::SHIFT, key) {
                self.reach(studio, state, way);
            }
        }
        if self.holds_something() && pressed(Modifiers::NONE, Key::Escape) > 0 {
            return self.let_go(studio, state);
        }
        if state.selected.is_empty() {
            for (key, way) in [(Key::ArrowLeft, Way::Left), (Key::ArrowRight, Way::Right)] {
                if pressed(Modifiers::NONE, key) > 0 {
                    return self.reach(studio, state, way);
                }
            }
            if state.selecting && pressed(Modifiers::NONE, Key::Escape) > 0 {
                state.selecting = false;
            }
            return;
        }
        if pressed(Modifiers::NONE, Key::Escape) > 0 {
            let last = state.selected.regions().last();
            self.left_off = last.map(|id| (*id, studio.status().tick as Tick));
            return state.selected.clear();
        }
        if state.selected.regions().is_empty() {
            return;
        }
        if pressed(Modifiers::NONE, Key::Delete) + pressed(Modifiers::NONE, Key::Backspace) > 0 {
            return self.delete(studio, state);
        }
        if let Some(id) = state.selected.only() {
            if pressed(Modifiers::NONE, Key::Enter) > 0 {
                return self.open_editor(studio, state, id);
            }
        }
        let count = |m, k| pressed(m, k) as i64;
        let way = |m, back, on| count(m, on) - count(m, back);
        // With Alt first, as egui ignores an extra one.
        let down = way(Modifiers::ALT, Key::ArrowUp, Key::ArrowDown);
        let across = way(Modifiers::NONE, Key::ArrowLeft, Key::ArrowRight);
        if across != 0 || down != 0 {
            self.nudge(studio, state, across, down);
        }
        // Alone they lead to the next track, as everywhere. Left and Right then choose a block over there, and move
        // none that nobody is looking at.
        let offset = way(Modifiers::NONE, Key::ArrowUp, Key::ArrowDown) as i32;
        if offset != 0 {
            studio.dispatch(Action::ArmNeighbour { offset });
            if studio.view().project.tracks.len() > 1 {
                self.nudging = false;
                return state.selected.clear();
            }
        }
        let arrows = [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
        ];
        if self.nudging && !ui.input(|i| arrows.iter().any(|k| i.key_down(*k))) {
            self.nudging = false;
            studio.dispatch(Action::EndGesture);
        }
    }

    /// Keys that no button knows, so that whoever has gone to a section with Tab can copy it from there.
    fn command_keys(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState) {
        if self.holds_something() {
            return;
        }
        // Held down they do it once.
        let pressed = |m: Modifiers, k: Key| ui.input_mut(|i| keys::pressed(i, m, k));
        if pressed(Modifiers::COMMAND, Key::A) {
            let tracks = studio.view().project.tracks.iter();
            let all: Vec<_> = tracks.flat_map(|t| &t.regions).map(|r| r.id).collect();
            state.selected = all.into();
        }
        if pressed(Modifiers::COMMAND, Key::D) {
            self.duplicate(studio, state);
        }
        // egui makes events of their own out of Ctrl + C, X and V.
        let mut asked = vec![];
        let now = ui.input_mut(|i| {
            i.events.retain(|event| {
                if let Event::Key {
                    key: Key::V,
                    pressed: false,
                    ..
                } = event
                {
                    self.pasted = None;
                }
                let is_ours = matches!(
                    event,
                    Event::Copy | Event::Cut | Event::Paste(_) | Event::PasteImage(_)
                );
                if is_ours {
                    asked.push(event.clone());
                }
                !is_ours
            });
            i.time
        });
        for event in asked {
            match event {
                Event::Copy => self.copy(ui.ctx(), studio, state),
                Event::Cut => self.cut(ui.ctx(), studio, state),
                // Whatever another program has put on the clipboard of the system.
                _ => {
                    // Longer than it takes until a key that is held down repeats itself.
                    const HELD: f64 = 1.2;
                    let before = self.pasted.replace(now);
                    if before.is_none_or(|before| now - before > HELD) {
                        let at = actions::bar_of_the_playhead(studio);
                        self.paste(studio, state, at);
                    }
                }
            }
        }
        if keys::single_keys(ui.ctx()) && pressed(Modifiers::NONE, Key::M) {
            self.name_section(studio, state, self.section_button);
        }
    }

    /// Select a region with an arrow key: the first one on the track that plays, or one more beside the last.
    fn reach(&mut self, studio: &Studio, state: &mut UiState, way: Way) {
        let view = studio.view();
        let found = if state.selected.regions().is_empty() {
            let track = view
                .project
                .tracks
                .iter()
                .find(|t| Some(t.id) == view.armed);
            let at = studio.status().tick as Tick;
            let last = self.left_off.filter(|(_, was)| *was == at).map(|l| l.0);
            track.and_then(|t| pick::first(&t.regions, at, last, way))
        } else {
            pick::next(&view.project, state.selected.regions(), way)
        };
        if let Some(id) = found {
            state.selected.toggle(id);
            self.reveal = Some(Sight::Region(id));
        }
    }

    /// Move what is selected by so many lines of the grid and so many tracks.
    fn nudge(&mut self, studio: &mut Studio, state: &UiState, across: i64, down: i64) {
        let project = &studio.view().project;
        let ids = state.selected.regions();
        let Some(group) = pick::Group::of(&pick::found(project, ids)) else {
            return;
        };
        let step = self.axis.step(project.time_sig);
        let last = project.tracks.len() as i64 - 1;
        let row = match group.one_track {
            true => (group.row as i64 + down).clamp(0, last) as usize,
            false => group.row,
        };
        let start = time::beside(group.start, step, across);
        let to_track = project.tracks[row].id;
        let action = pick::moved(ids.to_vec(), group.first, to_track, start);
        self.reveal = Some(Sight::Region(group.first));
        studio.dispatch(action);
        self.nudging = true;
    }
}

#[cfg(test)]
pub mod tests;
