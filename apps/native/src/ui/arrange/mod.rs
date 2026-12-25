//! Arrange: tracks on the left, their regions along a timeline, and the editor below.
//!
//! | | |
//! |---|---|
//! | [`time`], [`scene`], [`heard`], [`words`] | plain calculations with tests |
//! | [`gesture`] | fingers become taps, drags and pinches |
//! | [`paint`] | regions, notes, ruler |
//! | [`timeline`], [`heads`] | the two surfaces: what fingers do there, and how it looks |
//! | [`actions`], [`sheets`] | the bar for the selected region; adding and changing tracks |
//! | [`editor`] | the notes of one region |
//!
//! Every frame first turns fingers into [`Action`]s and then draws the song as it is afterwards.

mod actions;
pub mod editor;
pub mod gesture;
mod heads;
pub mod heard;
pub mod paint;
pub mod scene;
mod sheets;
pub mod time;
mod timeline;
pub mod words;

pub use heads::sound_of;

use super::{mix::level::Meters, state::UiState};
use crate::{studio::Studio, theme};
use editor::Editor;
use eframe::egui::{vec2, Context, Id, Key, Modifiers, Rect, Sense, Ui};
use gesture::{Gestures, Glide};
use rh_model::{Action, Category, Project, RegionId, Tick, TransportState};
use scene::Scene;
use sheets::Open;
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
/// at it from close by; `far` looks away from the playhead.
pub const PRETENDED: [&str; 10] = [
    "track",
    "drummer",
    "menu",
    "rename",
    "tidy",
    "transpose",
    "grid",
    "slot",
    "loop",
    "far",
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
    open: Option<Open>,
    /// Arrow keys are moving something; one undo step until they are released.
    nudging: bool,
    meters: Meters,
    editor: Editor,
    /// Bring this region into view.
    reveal: Option<RegionId>,
    /// The song the view was fitted to.
    fitted: Option<Fitted>,
    /// One of [`PRETENDED`].
    pretend: Option<&'static str>,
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
            open: None,
            nudging: false,
            meters: Meters::default(),
            editor: Editor::default(),
            reveal: None,
            fitted: None,
            pretend: None,
        }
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
        let (above, below) = self.editor.split(area, tracks, editing);
        let scene = Scene::new(above, window, tracks, editing);
        if std::mem::replace(&mut self.row, scene.row) != scene.row {
            // The tracks became higher or lower: stay with the one that matters.
            self.reveal = self.reveal.or(state.selected_region);
        }
        self.fit_new_song(studio, &scene);
        self.show_region(studio, &scene);

        if above.height() > scene::ZONE {
            self.touch_time(ui, studio, state, &scene);
            self.touch_heads(ui, studio, &scene);
            self.move_view(ui, studio, &scene);
            self.keys(ui, studio, state);
            self.paint_time(ui, studio, state, &scene);
            self.paint_heads(ui, studio, &scene, editing);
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
                }
                if let Some(anchor) = self.editor.wants_tidy.take() {
                    self.open_tidy(region, anchor);
                }
            }
            _ => self.editor.rest(studio),
        }
        if let Some(what) = self.pretend.take() {
            self.pretended(studio, state, &scene, what);
        }
        self.sheets(ui, studio, state);
    }

    fn pretended(&mut self, studio: &mut Studio, state: &UiState, scene: &Scene, what: &str) {
        let project = &studio.view().project;
        let Some(track) = project.tracks.get(1) else {
            return;
        };
        let bar = project.time_sig.bar_ticks();
        let regions = [1, 2].map(|i| project.tracks.get(i)?.regions.first().map(|r| r.id));
        let anchor = heads::parts(scene, scene.head(1, self.scroll)).more;
        let deed = Rect::from_center_size(scene.foot.center(), vec2(120.0, 52.0));
        let (id, text) = (track.id, track.name.clone());
        let region = state.selected_region.unwrap_or_default();
        match what {
            "track" => self.open = Some(Open::AddTrack(Category::Pads)),
            "drummer" => self.open = Some(Open::AddDrummer { bars: 8 }),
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
            _ => self.slot = Slot::pretend(studio),
        }
    }

    fn close_editor(&mut self, studio: &mut Studio, state: &mut UiState) {
        self.editor.rest(studio);
        state.open_region = None;
        state.selected_notes.clear();
    }

    /// Show a region's notes. Its track gets the guitar, so that notes sound as they will.
    fn open_editor(&mut self, studio: &mut Studio, state: &mut UiState, region: RegionId) {
        let project = &studio.view().project;
        let Some((track, _)) = scene::find(project, region) else {
            return;
        };
        let track = project.tracks[track].id;
        if state.open_region != Some(region) {
            state.selected_notes.clear();
        }
        state.selected_region = Some(region);
        state.open_region = Some(region);
        self.slot = None;
        self.panel = None;
        self.editor.open(region);
        self.reveal = Some(region);
        studio.dispatch(Action::ArmTrack { track });
    }

    /// Scroll as little as possible so that a region can be seen.
    fn show_region(&mut self, studio: &Studio, scene: &Scene) {
        let found = self
            .reveal
            .take()
            .and_then(|id| scene::find(&studio.view().project, id));
        let Some((row, region)) = found else { return };
        let top = row as f32 * scene.row;
        let seen = scene.heads.height();
        let least = (top + scene.row - seen).clamp(0.0, top);
        self.scroll = self.scroll.clamp(least, top);
        let width = scene.lanes.width();
        let (left, right) = (
            self.axis.x(region.start as f64),
            self.axis.x((region.start + region.len) as f64),
        );
        if right < 40.0 || left > width - 40.0 {
            self.axis.from = region.start as f64 - (width * 0.08) as f64 / self.axis.scale;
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
        }
        self.fitted = Some(now);
    }

    fn fit(&mut self, project: &Project, scene: &Scene) {
        let bar = project.time_sig.bar_ticks();
        let end = project
            .tracks
            .iter()
            .flat_map(|t| &t.regions)
            .map(|r| r.start + r.len)
            .max()
            .unwrap_or(0);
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
        let free = ui
            .ctx()
            .memory(|m| m.focused().is_none() && m.top_modal_layer().is_none())
            && ui.is_enabled()
            && self.open.is_none()
            && self.panel.is_none()
            && state.sheet.is_none();
        // With the editor open, keys are for notes.
        if !free || state.open_region.is_some() {
            return;
        }
        let project = &studio.view().project;
        let Some((track, region)) = state
            .selected_region
            .and_then(|id| scene::find(project, id))
        else {
            return;
        };
        let (id, start, sig) = (region.id, region.start, project.time_sig);
        let next_id = project.next_id;
        let tracks: Vec<_> = project.tracks.iter().map(|t| t.id).collect();
        let step = self.axis.step(sig);
        let pressed = |m: Modifiers, k: Key| ui.input_mut(|i| i.count_and_consume_key(m, k));
        if pressed(Modifiers::NONE, Key::Delete) + pressed(Modifiers::NONE, Key::Backspace) > 0 {
            state.selected_region = None;
            return act(studio, Action::DeleteRegion { region: id });
        }
        if pressed(Modifiers::COMMAND, Key::D) > 0 {
            act(studio, Action::DuplicateRegion { region: id });
            state.selected_region = newest_region(&studio.view().project, next_id).or(Some(id));
            self.reveal = state.selected_region;
            return;
        }
        if pressed(Modifiers::NONE, Key::Enter) > 0 {
            return self.open_editor(studio, state, id);
        }
        if pressed(Modifiers::NONE, Key::Escape) > 0 {
            state.selected_region = None;
            return;
        }
        let count = |k| pressed(Modifiers::NONE, k) as i64;
        let across = count(Key::ArrowRight) - count(Key::ArrowLeft);
        let down = count(Key::ArrowDown) - count(Key::ArrowUp);
        if across != 0 || down != 0 {
            let row = (track as i64 + down).clamp(0, tracks.len() as i64 - 1) as usize;
            // From between the lines to the next line, then line by line.
            let on_line = start % step == 0;
            let start = match across {
                0 => start,
                n if n > 0 => time::floor(start as f64, step) + n * step,
                n if on_line => start + n * step,
                n => time::floor(start as f64, step) + (n + 1) * step,
            };
            studio.dispatch(Action::MoveRegion {
                region: id,
                to_track: tracks[row],
                start: start.max(0),
            });
            self.nudging = true;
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
}

#[cfg(test)]
pub mod tests;
