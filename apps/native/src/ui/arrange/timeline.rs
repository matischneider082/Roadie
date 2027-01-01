//! The timeline: cycle strip, ruler and lanes. What fingers do there, and how it looks.
//!
//! One finger on a region that is not selected scrolls, so that looking around never moves anything.
//! Moving a region and changing the cycle are shown under the finger and dispatched when it lifts;
//! resizing and trimming are dispatched as they happen, because loops have to be seen growing.
//!
//! With `Select` on, or with Shift, a tap adds and removes and a drag draws a box. Without them a finger does what
//! it always did.

use super::{
    act,
    gesture::{Gesture, Glide},
    paint::{self, Showing},
    pick, rolling,
    scene::{self, CycleGrip, Grip, Scene},
    sections,
    sheets::{Open, Sounds},
    status,
    time::{self, Axis},
    words, Arrange, Sight,
};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        state::{Selection, UiState},
        widgets::{
            line,
            paint::{fade_ends, fade_sides, ground, Lines},
            Button, Icon,
        },
    },
};
use eframe::egui::{
    self, pos2, vec2, Align2, Area, CursorIcon, Id, Order, Painter, Pos2, Rect, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};
use rh_model::{
    Action, Category, Cycle, Project, Region, RegionId, Tick, Track, TrackId, TransportState,
};
use std::{collections::HashSet, ops::Range};

/// What the finger on the timeline is doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Hold {
    #[default]
    None,
    Scroll,
    /// Moving the playhead; the moment last asked for.
    Seek(Option<Tick>),
    Cycle {
        grip: CycleGrip,
        from: f64,
        was: Cycle,
        now: Cycle,
    },
    Move(Move),
    Box(Framing),
    Resize {
        region: RegionId,
        /// Between the finger and the edge.
        off: f64,
        was: Tick,
    },
    Trim {
        region: RegionId,
        off: f64,
        was: Tick,
    },
}

/// Drawing a box around regions.
#[derive(Clone, Debug, PartialEq)]
pub struct Framing {
    /// Where it began: the moment, and the height in the list of tracks. It stays there when the view moves on.
    from: (f64, f32),
    to: Pos2,
    /// What was selected before.
    before: Selection,
}

impl Framing {
    fn rect(&self, axis: &Axis, scene: &Scene, scroll: f32) -> Rect {
        let left = scene.lanes.left() + axis.x(self.from.0);
        let from = pos2(left, scene.row_top(0, scroll) + self.from.1);
        Rect::from_two_pos(from, self.to)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    /// The one under the finger. Whatever else is selected goes with it.
    pub region: RegionId,
    /// From the start of the region to the finger.
    off: f64,
    /// From the top of its row to the finger.
    down: f32,
    at: Pos2,
    /// Where it would land.
    pub(super) row: usize,
    pub(super) start: Tick,
}

/// An offer to add an empty region, made by tapping an empty lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    track: TrackId,
    start: Tick,
    len: Tick,
}

impl Slot {
    /// Where there is room around a moment.
    fn at(project: &Project, track: &Track, tick: f64) -> Option<Self> {
        let bar = project.time_sig.bar_ticks();
        let free = scene::free_slot(&track.regions, tick, bar, 4 * bar);
        free.map(|(start, len)| Self {
            track: track.id,
            start,
            len,
        })
    }

    /// Behind the last region of the first track.
    pub fn pretend(studio: &Studio) -> Option<Self> {
        let project = &studio.view().project;
        let (track, bar) = (project.tracks.first()?, project.time_sig.bar_ticks());
        let start = track.regions.iter().map(|r| r.start + r.len).max();
        Some(Self {
            track: track.id,
            start: start.unwrap_or(0),
            len: 4 * bar,
        })
    }
}

/// How far down its strip a tap is one on the cycle.
const CYCLE_TAP: f32 = 30.0;

/// How fast the view moves when something is held at its edge, in pixels per second.
fn push(at: f32, from: f32, to: f32) -> f32 {
    const EDGE: f32 = 52.0;
    let speed = |depth: f32| (depth / EDGE).clamp(0.0, 1.5) * 700.0;
    if at < from + EDGE {
        speed(from + EDGE - at)
    } else if at > to - EDGE {
        -speed(at - to + EDGE)
    } else {
        0.0
    }
}

/// Whether the finger or the mouse chooses regions instead of using them: `Select` is on, or this key stands for it.
/// With the notes open there is one region at a time.
fn choosing(state: &UiState, key: bool) -> bool {
    state.open_region.is_none() && (state.selecting || key)
}

/// Where regions that are held come down if the finger is lifted now: each with its row and the time it takes there.
fn landings(project: &Project, state: &UiState, held: &Move) -> Vec<(usize, Range<Tick>)> {
    let regions = pick::found(project, &state.selected.along_with(held.region));
    let lead = regions.iter().find(|(_, r)| r.id == held.region);
    let (Some((_, lead)), Some(group)) = (lead, pick::Group::of(&regions)) else {
        return vec![];
    };
    let later = held.start - lead.start;
    let landing = |(row, r): &(usize, &Region)| {
        let row = if group.one_track { held.row } else { *row };
        (row, r.start + later..r.start + later + r.len)
    };
    regions.iter().map(landing).collect()
}

impl Arrange {
    // ------------------------------------------------------------ fingers

    pub(super) fn touch_time(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        scene: &Scene,
    ) {
        self.wheel(ui, studio, scene);
        let origin = scene.lanes.left();
        let keys = ui.input(|i| i.modifiers);
        for gesture in self.time.track(ui, scene.timed()) {
            match gesture {
                Gesture::Down { .. } => {
                    self.glide.stop();
                    self.heading = None;
                }
                Gesture::Tap { pos, .. } => {
                    let choosing = choosing(state, keys.shift || keys.command);
                    self.tap(studio, state, scene, pos, choosing);
                }
                Gesture::Drag {
                    from,
                    pos,
                    delta,
                    first,
                    touch,
                } => {
                    if first {
                        let choosing = choosing(state, keys.shift);
                        self.hold = self.take_hold(studio, state, scene, from, touch, choosing);
                        if self.hold != Hold::Scroll {
                            self.slot = None;
                        }
                    }
                    self.drag(studio, state, scene, pos, delta);
                }
                Gesture::Drop { velocity } => self.drop(studio, state, scene, velocity),
                Gesture::Cancel => self.let_go(studio, state),
                Gesture::Pinch { center, pan, zoom } => {
                    self.axis.zoom(center.x - origin, zoom.x);
                    self.axis.scroll(pan.x);
                    self.scroll -= pan.y;
                    self.follow = false;
                }
            }
        }
        if !self.time.is_down() && self.hold != Hold::None {
            self.let_go(studio, state);
        }
        self.push_view(ui, studio, state, scene);
        self.point(ui, studio, state, scene);
    }

    /// The mouse wheel scrolls, with Ctrl it zooms.
    fn wheel(&mut self, ui: &Ui, studio: &Studio, scene: &Scene) {
        let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let over = scene.timed().contains(pos) || scene.heads.contains(pos);
        let mine = ui.ctx().layer_id_at(pos).is_none_or(|l| l == ui.layer_id());
        if !over || !mine || ui.input(|i| i.any_touches()) {
            return;
        }
        let (delta, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
        if zoom != 1.0 {
            self.axis.zoom((pos.x - scene.lanes.left()).max(0.0), zoom);
            self.follow = false;
            return;
        }
        if delta == Vec2::ZERO {
            return;
        }
        let deepest = scene.deepest(studio.view().project.tracks.len());
        // When all tracks are visible, an ordinary wheel moves through time.
        let across = if deepest == 0.0 {
            delta.x + delta.y
        } else {
            self.scroll -= delta.y;
            delta.x
        };
        if across != 0.0 {
            self.axis.scroll(across);
            self.follow = false;
        }
    }

    fn tap(
        &mut self,
        studio: &mut Studio,
        state: &mut UiState,
        scene: &Scene,
        pos: Pos2,
        choosing: bool,
    ) {
        let project = &studio.view().project;
        let x = pos.x - scene.lanes.left();
        let sig = project.time_sig;
        if self.on_cycle(project.cycle, scene, pos) {
            let cycle = Cycle {
                on: !project.cycle.on,
                ..project.cycle
            };
            return act(studio, Action::SetCycle { cycle });
        }
        if scene.cycle.union(scene.ruler).contains(pos) {
            let tick = self.axis.snap(self.axis.tick(x), self.axis.step(sig), []);
            return studio.dispatch(Action::Seek { tick });
        }
        let row = scene.row_at(pos.y, self.scroll);
        let track = usize::try_from(row)
            .ok()
            .and_then(|i| project.tracks.get(i));
        // Who holds a key and misses keeps what was chosen so far.
        let keeps = choosing && !state.selecting;
        let Some(track) = track else {
            self.slot = None;
            if !keeps {
                state.selected.clear();
            }
            return;
        };
        if let Some(region) = scene::region_at(&track.regions, &self.axis, x) {
            let id = region.id;
            self.slot = None;
            self.panel = None;
            if choosing {
                state.selected.toggle(id);
            } else if state.selected.only() == Some(id) || state.open_region.is_some() {
                self.open_editor(studio, state, id);
            } else {
                state.selected = Selection::of(id);
                // Not behind the bar that appears now.
                self.reveal = Some(Sight::Region(id));
            }
            return;
        }
        if choosing {
            self.slot = None;
            if !keeps {
                state.selected.clear();
            }
            return;
        }
        let tick = self.axis.tick(x);
        if let Some(slot) = self.slot.take() {
            let inside = (slot.start as f64..(slot.start + slot.len) as f64).contains(&tick);
            if slot.track == track.id && inside {
                self.fill(studio, state, slot);
            }
            return;
        }
        if !state.selected.is_empty() || state.open_region.is_some() {
            return state.selected.clear();
        }
        self.slot = Slot::at(project, track, tick);
    }

    /// Put an empty region there and show its notes, for writing some.
    fn fill(&mut self, studio: &mut Studio, state: &mut UiState, slot: Slot) {
        let next_id = studio.view().project.next_id;
        let Slot { track, start, len } = slot;
        act(studio, Action::AddRegion { track, start, len });
        if let Some(id) = super::newest_region(&studio.view().project, next_id) {
            self.open_editor(studio, state, id);
        }
    }

    /// Show the notes that are at the playhead, or a place for new ones.
    pub(super) fn write_notes(&mut self, studio: &mut Studio, state: &mut UiState, track: TrackId) {
        let (tick, project) = (studio.status().tick, &studio.view().project);
        let Some(found) = project.tracks.iter().find(|t| t.id == track) else {
            return;
        };
        let here = |r: &&Region| (r.start as f64..(r.start + r.len) as f64).contains(&tick);
        match found.regions.iter().find(here).map(|r| r.id) {
            Some(region) => self.open_editor(studio, state, region),
            None => {
                if let Some(slot) = Slot::at(project, found, tick) {
                    self.fill(studio, state, slot);
                }
            }
        }
    }

    fn take_hold(
        &mut self,
        studio: &Studio,
        state: &mut UiState,
        scene: &Scene,
        from: Pos2,
        touch: bool,
        choosing: bool,
    ) -> Hold {
        let project = &studio.view().project;
        let x = from.x - scene.lanes.left();
        let tick = self.axis.tick(x);
        if let Some(grip) = self.cycle_under(studio, scene, from) {
            let was = project.cycle;
            return Hold::Cycle {
                grip,
                from: tick,
                was,
                now: was,
            };
        }
        if scene.ruler.contains(from) {
            return Hold::Seek(None);
        }
        let row = scene.row_at(from.y, self.scroll);
        let track = usize::try_from(row)
            .ok()
            .and_then(|i| project.tracks.get(i));
        let regions = track.map_or(&[][..], |t| &t.regions);
        let held = self.held(state, regions, x, touch, choosing);
        let Some((region, grip)) = held else {
            if !choosing {
                return Hold::Scroll;
            }
            self.panel = None;
            let down = from.y - scene.row_top(0, self.scroll);
            return Hold::Box(Framing {
                from: (tick, down),
                to: from,
                before: state.selected.clone(),
            });
        };
        if !state.selected.has(region.id) {
            state.selected = Selection::of(region.id);
        }
        self.panel = None;
        match grip {
            Grip::Body => Hold::Move(Move {
                region: region.id,
                off: tick - region.start as f64,
                down: from.y - scene.row_top(row as usize, self.scroll),
                at: from,
                row: row as usize,
                start: region.start,
            }),
            Grip::Left => Hold::Trim {
                region: region.id,
                off: tick - region.start as f64,
                was: region.start,
            },
            Grip::Right => Hold::Resize {
                region: region.id,
                off: tick - (region.start + region.len) as f64,
                was: region.len,
            },
        }
    }

    /// The region of a track that a drag from `x` takes, and by which part of it.
    fn held<'a>(
        &self,
        state: &UiState,
        regions: &'a [Region],
        x: f32,
        touch: bool,
        choosing: bool,
    ) -> Option<(&'a Region, Grip)> {
        let under = scene::region_at(regions, &self.axis, x);
        // Several have no handles: they only go somewhere else, together.
        let together = under.filter(|r| state.selected.has(r.id));
        if let Some(region) = together.filter(|_| choosing || state.selected.only().is_none()) {
            return Some((region, Grip::Body));
        }
        if choosing {
            return None;
        }
        let grip = |r: &Region, selected| {
            let edge = |t: Tick| self.axis.x(t as f64);
            scene::grip(x, edge(r.start), edge(r.start + r.len), selected, touch)
        };
        let alone = regions.iter().find(|r| Some(r.id) == state.selected.only());
        let alone = alone.and_then(|r| Some((r, grip(r, true)?)));
        alone.or_else(|| {
            let region = under.filter(|_| !touch)?;
            Some((region, grip(region, false).unwrap_or(Grip::Body)))
        })
    }

    /// The part of the cycle that a drag from here takes. Its ends reach down over the bar numbers, so that they are
    /// easy to hit; only the playhead, when it stands right there, goes first.
    fn cycle_under(&self, studio: &Studio, scene: &Scene, from: Pos2) -> Option<CycleGrip> {
        let cycle = studio.view().project.cycle;
        let x = from.x - scene.lanes.left();
        let grip = self.cycle_grip(cycle, x);
        if scene.cycle.contains(from) {
            return Some(grip);
        }
        let playhead = self.axis.x(studio.status().tick);
        let ends = matches!(grip, CycleGrip::Start | CycleGrip::End);
        let taken = ends && cycle.on && (playhead - x).abs() > 24.0;
        (taken && scene.ruler.contains(from)).then_some(grip)
    }

    fn cycle_grip(&self, cycle: Cycle, x: f32) -> CycleGrip {
        let [start, end] = [cycle.start, cycle.end].map(|t| self.axis.x(t as f64));
        scene::cycle_grip(x, start, end)
    }

    /// Whether a tap here means the cycle: what is drawn of it, and as much below as a finger misses it by. Beside
    /// that, a tap on its strip is one on the ruler.
    fn on_cycle(&self, cycle: Cycle, scene: &Scene, pos: Pos2) -> bool {
        let strip = scene.cycle.with_max_y(scene.cycle.top() + CYCLE_TAP);
        let grip = self.cycle_grip(cycle, pos.x - scene.lanes.left());
        strip.contains(pos) && grip != CycleGrip::New
    }

    fn drag(
        &mut self,
        studio: &mut Studio,
        state: &mut UiState,
        scene: &Scene,
        pos: Pos2,
        delta: Vec2,
    ) {
        let project = &studio.view().project;
        let sig = project.time_sig;
        let step = self.axis.step(sig);
        let tick = self.axis.tick(pos.x - scene.lanes.left());
        let playhead = studio.status().tick.round() as Tick;
        match &mut self.hold {
            Hold::None => {}
            Hold::Scroll => {
                self.axis.scroll(delta.x);
                self.scroll -= delta.y;
                self.follow = false;
            }
            Hold::Seek(last) => {
                let to = self.axis.snap(tick, step, []);
                if last.replace(to) != Some(to) {
                    studio.dispatch(Action::Seek { tick: to });
                }
            }
            Hold::Cycle {
                grip,
                from,
                was,
                now,
            } => {
                let axis = &self.axis;
                *now =
                    scene::drag_cycle(*was, *grip, *from, tick, step, |t| axis.snap(t, step, []));
            }
            Hold::Move(held) => {
                let Some((home, region)) = scene::find(project, held.region) else {
                    self.hold = Hold::None;
                    return;
                };
                let ids = state.selected.along_with(region.id);
                let Some(group) = pick::Group::of(&pick::found(project, &ids)) else {
                    return;
                };
                held.at = pos;
                if group.one_track {
                    let last = project.tracks.len() as i64 - 1;
                    held.row = scene.row_at(pos.y, self.scroll).clamp(0, last) as usize;
                }
                let near = &project.tracks[held.row].regions;
                let ends = near
                    .iter()
                    .filter(|r| !ids.contains(&r.id))
                    .flat_map(|r| [r.start, r.start + r.len]);
                // Either edge can meet a neighbour or the playhead.
                let edges = ends
                    .chain([playhead])
                    .flat_map(|e| [e, e - region.len])
                    .chain((home != held.row).then_some(region.start))
                    .filter(|e| *e >= 0);
                let start = self.axis.snap(tick - held.off, step, edges);
                // At bar 1 they stop together.
                held.start = start.max(region.start - group.start);
            }
            Hold::Box(framing) => {
                framing.to = pos;
                let area = framing.rect(&self.axis, scene, self.scroll);
                let mut ids = framing.before.regions().to_vec();
                let was: HashSet<RegionId> = ids.iter().copied().collect();
                for (row, track) in project.tracks.iter().enumerate() {
                    let lane = scene.lane(row, self.scroll);
                    if !lane.y_range().intersects(area.y_range()) {
                        continue;
                    }
                    let touched = track.regions.iter().filter(|r| {
                        let place = scene.region(&self.axis, row, self.scroll, r.start, r.len);
                        place.intersects(area) && !was.contains(&r.id)
                    });
                    ids.extend(touched.map(|r| r.id));
                }
                state.selected = ids.into();
            }
            Hold::Resize { region, off, .. } => {
                let (id, off) = (*region, *off);
                let Some((_, region)) = scene::find(project, id) else {
                    self.hold = Hold::None;
                    return;
                };
                let end = tick - off;
                // Whole repeats of a loop count as grid lines.
                let turns = ((end - region.start as f64) / region.content_len as f64).round();
                let seam = region.start + (turns as Tick).max(1) * region.content_len;
                let end = self.axis.snap(end, step, [seam, playhead]);
                let len = (end - region.start).max(step.min(region.len));
                if len != region.len {
                    studio.dispatch(Action::ResizeRegion { region: id, len });
                }
            }
            Hold::Trim { region, off, was } => {
                let (id, off, was) = (*region, *off, *was);
                let Some((_, region)) = scene::find(project, id) else {
                    self.hold = Hold::None;
                    return;
                };
                let last = region.start + region.len - step.min(region.len);
                let start = self.axis.snap(tick - off, step, [was, playhead]).min(last);
                if start != region.start {
                    studio.dispatch(Action::TrimRegionStart { region: id, start });
                }
            }
        }
    }

    fn drop(&mut self, studio: &mut Studio, state: &mut UiState, scene: &Scene, velocity: Vec2) {
        match std::mem::take(&mut self.hold) {
            Hold::None | Hold::Seek(_) | Hold::Box(_) => {}
            Hold::Scroll => {
                let deepest = scene.deepest(studio.view().project.tracks.len());
                let up = if deepest > 0.0 { velocity.y } else { 0.0 };
                self.glide = Glide::start(vec2(velocity.x, up));
            }
            Hold::Cycle { was, now, .. } => {
                if now != was {
                    act(studio, Action::SetCycle { cycle: now });
                }
            }
            Hold::Move(held) => {
                let project = &studio.view().project;
                let Some((home, region)) = scene::find(project, held.region) else {
                    return;
                };
                let ids = state.selected.along_with(held.region);
                if (home, region.start) != (held.row, held.start) {
                    let to_track = project.tracks[held.row].id;
                    let action = pick::moved(ids.clone(), held.region, to_track, held.start);
                    act(studio, action);
                }
                state.selected = ids.into();
            }
            Hold::Resize { .. } | Hold::Trim { .. } => studio.dispatch(Action::EndGesture),
        }
    }

    /// Whether a drag is about to change something, rather than the view or the playhead.
    pub(super) fn holds_something(&self) -> bool {
        !matches!(self.hold, Hold::None | Hold::Scroll | Hold::Seek(_))
    }

    /// Put back whatever a drag was doing: it became a pinch, or the finger was lost.
    pub(super) fn let_go(&mut self, studio: &mut Studio, state: &mut UiState) {
        match std::mem::take(&mut self.hold) {
            Hold::Box(framing) => state.selected = framing.before,
            Hold::Resize { region, was, .. } => {
                act(studio, Action::ResizeRegion { region, len: was })
            }
            Hold::Trim { region, was, .. } => {
                act(studio, Action::TrimRegionStart { region, start: was })
            }
            _ => {}
        }
    }

    /// Something held at the edge of the view pushes it along.
    fn push_view(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState, scene: &Scene) {
        let moves_rows = matches!(self.hold, Hold::Move(_) | Hold::Box(_));
        if matches!(self.hold, Hold::None | Hold::Scroll) {
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return;
        };
        let lanes = scene.lanes;
        let mut way = vec2(push(pos.x, lanes.left(), lanes.right()), 0.0);
        if self.axis.from <= 0.0 {
            way.x = way.x.min(0.0);
        }
        if moves_rows {
            way.y = push(pos.y, lanes.top(), scene.heads.bottom());
        }
        if way == Vec2::ZERO {
            return;
        }
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        self.axis.scroll(way.x * dt);
        let deepest = scene.deepest(studio.view().project.tracks.len());
        self.scroll = (self.scroll - way.y * dt).clamp(0.0, deepest);
        self.axis.confine(self.song_end(studio), lanes.width());
        self.follow = false;
        self.drag(studio, state, scene, pos, Vec2::ZERO);
        theme::keep_moving(ui.ctx());
    }

    /// Tell a mouse what it can do here.
    fn point(&self, ui: &Ui, studio: &Studio, state: &UiState, scene: &Scene) {
        let Some(pos) = ui.input(|i| i.pointer.hover_pos().filter(|_| !i.any_touches())) else {
            return;
        };
        let mine = ui.ctx().layer_id_at(pos).is_none_or(|l| l == ui.layer_id());
        if !scene.timed().contains(pos) || !mine {
            return;
        }
        let project = &studio.view().project;
        let x = pos.x - scene.lanes.left();
        let edge = |t: Tick| self.axis.x(t as f64);
        let choosing = choosing(state, ui.input(|i| i.modifiers.shift));
        let on_lanes = scene.lanes.contains(pos);
        let sideways = if !on_lanes {
            let grip = self.cycle_under(studio, scene, pos);
            matches!(grip, Some(CycleGrip::Start | CycleGrip::End))
        } else {
            let row = scene.row_at(pos.y, self.scroll);
            let track = usize::try_from(row)
                .ok()
                .and_then(|i| project.tracks.get(i));
            let one = state.selected.only();
            !choosing
                && track.is_some_and(|t| {
                    t.regions.iter().any(|r| {
                        // One of several has no edges to pull.
                        if one.is_none() && state.selected.has(r.id) {
                            return false;
                        }
                        let (a, b) = (edge(r.start), edge(r.start + r.len));
                        let grip = scene::grip(x, a, b, one == Some(r.id), false);
                        matches!(grip, Some(Grip::Left | Grip::Right))
                    })
                })
        };
        let framing = match self.hold {
            Hold::None => choosing && on_lanes,
            _ => matches!(self.hold, Hold::Box(_)),
        };
        if framing {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        } else if sideways || matches!(self.hold, Hold::Resize { .. } | Hold::Trim { .. }) {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        } else if matches!(self.hold, Hold::Move(_) | Hold::Scroll) {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
    }

    // ------------------------------------------------------------ looks

    pub(super) fn paint_time(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &UiState,
        scene: &Scene,
    ) {
        let view = studio.view();
        let project = &view.project;
        let sig = project.time_sig;
        let origin = scene.lanes.left();
        let painter = ui.painter_at(scene.lanes);

        let (from, to) = (self.axis.tick(0.0), self.axis.tick(scene.lanes.width()));
        let lines = time::lines(&self.axis, sig, from, to);
        let count = project.tracks.len();
        let status = studio.status();
        let recording = status.state == TransportState::Recording;
        paint::grid(&painter, scene.lanes, &self.axis, &lines, 48.0);
        let now = rolling(studio).then_some(status.tick as Tick);
        self.paint_regions(&painter, project, state, scene, now);
        if let Some(take) = &view.recording {
            if let Some(i) = scene::track_index(project, take.track) {
                let row = self.row_of(&project.tracks, i);
                let lane = scene.lane(row, self.scroll);
                let lane = lane.shrink2(vec2(0.0, scene.pad()));
                let end = studio.status().tick.max(take.start as f64);
                paint::take(
                    &painter,
                    lane,
                    &take.notes,
                    take.start,
                    end,
                    &self.axis,
                    origin,
                );
            }
        }
        if project.tracks.iter().all(|t| t.regions.is_empty()) && view.recording.is_none() {
            self.show_first_steps(ui, studio, scene);
        }
        self.paint_slot(&painter, project, scene);
        let lit = state.selected.section().filter(|_| !scene.in_lines());
        if let Some(span) = lit.and_then(|id| sections::find(view, id)) {
            self.light_section(&painter, scene, span);
        }
        match &self.hold {
            Hold::Move(held) => self.paint_move(&painter, project, state, scene, held),
            Hold::Box(framing) => {
                let area = framing.rect(&self.axis, scene, self.scroll);
                paint::frame(&painter, area);
            }
            _ => {}
        }

        let hidden = scene.deepest(count) - self.scroll;
        fade_ends(&painter, scene.lanes, [self.scroll, hidden]);
        // The ruler and the strip lie on top of everything that scrolls.
        let top = ui.painter_at(scene.cycle.union(scene.ruler));
        let cycle = self.shown_cycle(project);
        let matters = if cycle.on {
            cycle.start..cycle.end
        } else {
            0..Tick::MAX
        };
        paint::ruler(&top, scene.ruler, &self.axis, &lines, sig, matters);
        self.paint_cycle(&top, cycle, scene);
        let all = ui.painter_at(scene.timed());
        if self.axis.from > 0.0 {
            // What was scrolled out to the left goes softly under the names of the tracks.
            let hidden = (self.axis.from * self.axis.scale) as f32;
            fade_sides(&all, scene.timed(), [hidden, 0.0]);
        }
        let x = origin + self.axis.x(status.tick);
        let color = if recording {
            theme::RECORD
        } else {
            theme::IVORY
        };
        if (origin - 1.0..scene.lanes.right() + 8.0).contains(&x) {
            let top = scene.ruler.bottom() - paint::FLAG;
            paint::playhead(&all, x, top, scene.lanes.bottom(), color);
            let taking = view.recording.as_ref().map(|take| take.track);
            self.paint_names(&painter, project, state, scene, x, taking);
        }
        self.paint_tags(&all, project, state, scene);
        self.follow_button(ui, studio, scene);
    }

    /// What to do when there is nothing yet.
    fn show_first_steps(&mut self, ui: &Ui, studio: &Studio, scene: &Scene) {
        let tracks = studio.view().project.tracks.len();
        let below = scene.lane(tracks, self.scroll).top();
        let free = scene.lanes.with_min_y(below.max(scene.lanes.top()));
        let area = if free.height() > 110.0 {
            free
        } else {
            scene.lanes
        };
        let [first, second] = match tracks {
            0 => ["This song has no tracks yet.", ""],
            _ => [
                "Press record, or play something and tap Capture.",
                "You can also add a drummer, or tap a track here to write notes by hand.",
            ],
        };
        let painter = ui.painter_at(scene.lanes);
        let lay = |words: &str, font| {
            painter.layout(words.into(), font, theme::QUIET, area.width() - 48.0)
        };
        let above = lay(first, theme::medium(size::TITLE));
        let under = lay(second, theme::text(size::BODY));
        let add = Button::new("Add a track").icon(Icon::Plus);
        let second_size = match tracks {
            0 => add.size(ui),
            _ => under.size(),
        };
        let wide = above.size().x.max(second_size.x);
        let all = vec2(wide, above.size().y + 6.0 + second_size.y);
        let all = Rect::from_center_size(area.center(), all);
        // No bar line runs through it.
        ground(&painter, all.expand2(vec2(16.0, 6.0)));
        status(
            ui,
            all,
            "first steps",
            format!("{first} {second}").trim_end(),
        );
        let middle = |top: f32, size: Vec2| {
            Rect::from_min_size(pos2(all.center().x - size.x / 2.0, top), size)
        };
        let place = middle(all.bottom() - second_size.y, second_size);
        painter.galley(middle(all.top(), above.size()).min, above, theme::QUIET);
        if tracks > 0 {
            painter.galley(place.min, under, theme::QUIET);
        } else if add.at(ui, place).clicked() {
            self.open = Some(Open::Sounds(Sounds::for_new_track(studio)));
        }
    }

    /// The names of the regions that the playhead runs through: they stay clear of it.
    fn paint_names(
        &self,
        painter: &Painter,
        project: &Project,
        state: &UiState,
        scene: &Scene,
        x: f32,
        taking: Option<TrackId>,
    ) {
        let (selected, lifted) = self.marked(state);
        // The take lies on top of what was there.
        let tracks = project.tracks.iter().enumerate();
        let rows = tracks.filter(|(_, t)| Some(t.id) != taking);
        for (i, region) in rows.flat_map(|(i, t)| t.regions.iter().map(move |r| (i, r))) {
            let row = self.row_of(&project.tracks, i);
            let rect = scene.region(&self.axis, row, self.scroll, region.start, region.len);
            if !lifted.contains(&region.id) && rect.x_range().contains(x) {
                let lit = selected.contains(&region.id);
                paint::title(painter, rect, region, lit, Some(x));
            }
        }
    }

    /// What is selected, and what of it is on its way somewhere else.
    fn marked(&self, state: &UiState) -> (HashSet<RegionId>, HashSet<RegionId>) {
        let selected = state.selected.regions().iter().copied().collect();
        let lifted = match &self.hold {
            Hold::Move(m) => state.selected.along_with(m.region),
            _ => vec![],
        };
        (selected, lifted.into_iter().collect())
    }

    fn shown_cycle(&self, project: &Project) -> Cycle {
        match self.hold {
            Hold::Cycle { now, .. } => now,
            _ => project.cycle,
        }
    }

    /// One line between two repeat signs.
    fn paint_cycle(&self, painter: &Painter, cycle: Cycle, scene: &Scene) {
        ground(painter, scene.cycle);
        let ink = if cycle.on {
            theme::LAMP
        } else {
            theme::ENGRAVED
        };
        let x = |t: Tick| scene.cycle.left() + self.axis.x(t as f64);
        let (from, to) = (x(cycle.start), x(cycle.end).max(x(cycle.start) + 12.0));
        let y = scene.cycle.top() + 17.0;
        let mut lines = Lines::new(painter);
        let wide = if cycle.on { 2.0 } else { 1.5 };
        lines.across(from..=to, y, wide, ink);
        for (x, way) in [(from, 1.0), (to, -1.0)] {
            let high = y - 12.0..=y + 12.0;
            lines.down(x + way * 1.75, high.clone(), 3.5, ink);
            lines.down(x + way * 6.75, high, 1.5, ink);
        }
        lines.paint(painter);
        if to - from > 34.0 {
            for (x, way) in [(from, 1.0), (to, -1.0)] {
                for up in [-4.5, 4.5] {
                    painter.circle_filled(pos2(x + way * 13.0, y + up), 2.0, ink);
                }
            }
        }
    }

    fn paint_regions(
        &self,
        painter: &Painter,
        project: &Project,
        state: &UiState,
        scene: &Scene,
        now: Option<Tick>,
    ) {
        let any_solo = project.tracks.iter().any(|t| t.mix.solo);
        let origin = scene.lanes.left();
        let finger = self.time.resting().filter(|p| scene.lanes.contains(*p));
        let (selected, lifted) = self.marked(state);
        let alone = state.selected.only().filter(|_| !state.selecting);
        for (i, track) in project.tracks.iter().enumerate() {
            let row = self.row_of(&project.tracks, i);
            if !scene.lane(row, self.scroll).intersects(scene.lanes) {
                continue;
            }
            let silent = track.mix.mute || (any_solo && !track.mix.solo);
            let mut quiet = painter.clone();
            if silent {
                quiet.set_opacity(0.45);
            }
            for region in &track.regions {
                let rect = scene.region(&self.axis, row, self.scroll, region.start, region.len);
                let how = Showing {
                    selected: selected.contains(&region.id),
                    alone: alone == Some(region.id),
                    lifted: lifted.contains(&region.id),
                    floating: false,
                    open: state.open_region == Some(region.id),
                    touched: finger.is_some_and(|p| rect.contains(p)),
                    drums: track.patch.category == Category::Drums,
                    now: now.filter(|_| !silent),
                };
                paint::region(&quiet, rect, region, &self.axis, origin, how);
            }
        }
    }

    fn paint_slot(&self, painter: &Painter, project: &Project, scene: &Scene) {
        let Some(slot) = self.slot else { return };
        let Some(row) = scene::track_index(project, slot.track) else {
            return;
        };
        let rect = scene
            .region(&self.axis, row, self.scroll, slot.start, slot.len)
            .shrink(1.0);
        dashed(painter, rect, theme::QUIET);
        let see = rect.intersect(scene.lanes);
        let font = theme::label(size::LABEL);
        let text = "Add an empty block";
        let wide = crate::ui::widgets::line_width(painter, text, &font);
        let room = see.width() - 24.0;
        let with_text = room > wide + 30.0;
        let icon_x = if with_text {
            see.center().x - wide / 2.0 - 4.0
        } else {
            see.center().x
        };
        let icon = Rect::from_center_size(pos2(icon_x, see.center().y), vec2(20.0, 20.0));
        Icon::Plus.paint(painter, icon, theme::IVORY);
        if with_text {
            let at = pos2(icon_x + 20.0, see.center().y);
            line(
                painter,
                at,
                Align2::LEFT_CENTER,
                text,
                &font,
                theme::IVORY,
                wide + 2.0,
            );
        }
    }

    fn paint_move(
        &self,
        painter: &Painter,
        project: &Project,
        state: &UiState,
        scene: &Scene,
        held: &Move,
    ) {
        let regions = pick::found(project, &state.selected.along_with(held.region));
        let lead = regions.iter().find(|(_, r)| r.id == held.region);
        let (Some((home, lead)), Some(group)) = (lead, pick::Group::of(&regions)) else {
            return;
        };
        let place = |row: usize, region: &Region| {
            scene.region(&self.axis, row, self.scroll, region.start, region.len)
        };
        // What lies there now fades, as it will be gone then.
        let edge = Stroke::new(1.5, theme::QUIET);
        for (row, at) in landings(project, state, held) {
            let len = at.end - at.start;
            let place = scene.region(&self.axis, row, self.scroll, at.start, len);
            painter.rect_filled(place, size::REGION, theme::GROUND.gamma_multiply(0.6));
            painter.rect_stroke(place, size::REGION, edge, StrokeKind::Inside);
        }
        // They stay under the finger themselves, a little above the lanes. Those of several tracks keep to their rows.
        let left = held.at.x - (held.off * self.axis.scale) as f32;
        let across = left - scene.lanes.left() - self.axis.x(lead.start as f64);
        let down = if group.one_track {
            held.at.y - held.down - scene.row_top(*home, self.scroll)
        } else {
            0.0
        };
        let mut air = painter.clone();
        air.set_opacity(0.82);
        for (row, region) in &regions {
            let rect = place(*row, region).translate(vec2(across, down));
            let how = Showing {
                floating: true,
                drums: project.tracks[*row].patch.category == Category::Drums,
                ..Showing::default()
            };
            let origin = scene.lanes.left() + across;
            paint::region(&air, rect, region, &self.axis, origin, how);
        }
    }

    fn paint_tags(&self, painter: &Painter, project: &Project, state: &UiState, scene: &Scene) {
        let sig = project.time_sig;
        let (id, words) = match &self.hold {
            Hold::Move(m) => {
                let place = words::position(m.start, sig);
                let moving = state.selected.along_with(m.region);
                let goes = pick::what_goes(project, &landings(project, state, m), &moving);
                let words = goes.map_or(place.clone(), |goes| format!("{place}, {goes}"));
                (m.region, words)
            }
            Hold::Trim { region, .. } => match scene::find(project, *region) {
                Some((_, r)) => (*region, words::position(r.start, sig)),
                None => return,
            },
            Hold::Resize { region, .. } => match scene::find(project, *region) {
                Some((_, r)) => (*region, words::length(r.len, sig)),
                None => return,
            },
            Hold::Cycle { now, .. } => {
                let x = scene.cycle.left() + self.axis.x((now.start + now.end) as f64 / 2.0);
                let at = pos2(x, scene.ruler.center().y);
                let text = words::length(now.end - now.start, sig);
                return paint::tag(painter, at, &text, scene.ruler);
            }
            _ => return,
        };
        let Some((row, region)) = scene::find(project, id) else {
            return;
        };
        let (row, start) = match &self.hold {
            Hold::Move(m) => (m.row, m.start),
            _ => (row, region.start),
        };
        let rect = scene.region(&self.axis, row, self.scroll, start, region.len);
        let x = match self.hold {
            Hold::Resize { .. } => rect.right(),
            _ => rect.left(),
        };
        // Above the row, where no finger is in the way.
        let at = pos2(x, rect.top() - 18.0);
        paint::tag(painter, at, &words, scene.ruler.union(scene.lanes));
    }

    /// While the song plays somewhere else, a way back to it.
    fn follow_button(&mut self, ui: &Ui, studio: &Studio, scene: &Scene) {
        if !rolling(studio) || self.follow || self.time.is_down() {
            return;
        }
        // In the zone above the tracks, where it covers no music.
        let button = Button::new("Follow the song").icon(Icon::Play);
        let button = button.icon_size(18.0);
        let wide = button.size(ui).x;
        let margin = theme::measures(ui.ctx()).right - Button::AIR;
        let rect = Rect::from_min_size(
            pos2(scene.lanes.right() - margin - wide, scene.cycle.top() + 2.0),
            vec2(wide, size::TOUCH),
        );
        let clear = scene.cycle.union(scene.ruler).with_min_x(rect.left() - 8.0);
        let area = Area::new(Id::unique("follow the playhead"))
            .order(Order::Middle)
            .fixed_pos(rect.min)
            .constrain(false)
            .fade_in(false);
        let clicked = area.show(ui.ctx(), |ui| {
            ui.expand_to_include_rect(rect);
            let soft = clear.translate(vec2(-clear.width(), 0.0));
            fade_sides(&ui.painter().with_clip_rect(soft), soft, [0.0, 99.0]);
            ground(&ui.painter().with_clip_rect(clear), clear);
            button.at(ui, rect).clicked()
        });
        if clicked.inner {
            self.follow = true;
            self.heading = None;
            theme::keep_moving(ui.ctx());
        }
    }
}

fn dashed(painter: &Painter, rect: Rect, color: egui::Color32) {
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    painter.extend(Shape::dashed_line(
        &corners,
        Stroke::new(1.5, color),
        7.0,
        5.0,
    ));
}

#[cfg(test)]
mod tests {
    use super::push;

    #[test]
    fn only_the_edges_push() {
        assert_eq!(push(500.0, 0.0, 1000.0), 0.0);
        assert!(push(10.0, 0.0, 1000.0) > 0.0);
        assert!(push(995.0, 0.0, 1000.0) < 0.0);
    }
}
