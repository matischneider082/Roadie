//! The timeline: cycle strip, ruler and lanes. What fingers do there, and how it looks.
//!
//! One finger on a region that is not selected scrolls, so that looking around never moves anything.
//! Moving a region and changing the cycle are shown under the finger and dispatched when it lifts;
//! resizing and trimming are dispatched as they happen, because loops have to be seen growing.

use super::{
    act,
    gesture::{Gesture, Glide},
    paint::{self, Showing},
    rolling,
    scene::{self, CycleGrip, Grip, Scene},
    time::{self, Axis},
    words, Arrange,
};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        state::UiState,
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
use rh_model::{Action, Category, Cycle, Project, Region, RegionId, Tick, TrackId, TransportState};

/// What the finger on the timeline is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub region: RegionId,
    /// From the start of the region to the finger.
    off: f64,
    /// From the top of its row to the finger.
    down: f32,
    at: Pos2,
    /// Where it would land.
    row: usize,
    start: Tick,
}

/// An offer to add an empty region, made by tapping an empty lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    track: TrackId,
    start: Tick,
    len: Tick,
}

impl Slot {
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
        for gesture in self.time.track(ui, scene.timed()) {
            match gesture {
                Gesture::Down { .. } => {
                    self.glide.stop();
                    self.heading = None;
                }
                Gesture::Tap { pos, .. } => self.tap(studio, state, scene, pos),
                Gesture::Drag {
                    from,
                    pos,
                    delta,
                    first,
                    touch,
                } => {
                    if first {
                        self.hold = self.take_hold(studio, state, scene, from, touch);
                        if self.hold != Hold::Scroll {
                            self.slot = None;
                        }
                    }
                    self.drag(studio, scene, pos, delta);
                }
                Gesture::Drop { velocity } => self.drop(studio, state, scene, velocity),
                Gesture::Cancel => self.let_go(studio),
                Gesture::Pinch { center, pan, zoom } => {
                    self.axis.zoom(center.x - origin, zoom.x);
                    self.axis.scroll(pan.x);
                    self.scroll -= pan.y;
                    self.follow = false;
                }
            }
        }
        if !self.time.is_down() && self.hold != Hold::None {
            self.let_go(studio);
        }
        self.push_view(ui, studio, scene);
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

    fn tap(&mut self, studio: &mut Studio, state: &mut UiState, scene: &Scene, pos: Pos2) {
        let project = &studio.view().project;
        let x = pos.x - scene.lanes.left();
        let sig = project.time_sig;
        if scene.cycle.contains(pos) {
            let cycle = Cycle {
                on: !project.cycle.on,
                ..project.cycle
            };
            return act(studio, Action::SetCycle { cycle });
        }
        if scene.ruler.contains(pos) {
            let tick = self.axis.snap(self.axis.tick(x), self.axis.step(sig), []);
            return studio.dispatch(Action::Seek { tick });
        }
        let row = scene.row_at(pos.y, self.scroll);
        let track = usize::try_from(row)
            .ok()
            .and_then(|i| project.tracks.get(i));
        let Some(track) = track else {
            state.selected_region = None;
            self.slot = None;
            return;
        };
        if let Some(region) = scene::region_at(&track.regions, &self.axis, x) {
            let id = region.id;
            self.slot = None;
            self.panel = None;
            if state.selected_region == Some(id) || state.open_region.is_some() {
                self.open_editor(studio, state, id);
            } else {
                state.selected_region = Some(id);
                // Not behind the bar that appears now.
                self.reveal = Some(id);
            }
            return;
        }
        let tick = self.axis.tick(x);
        if let Some(slot) = self.slot.take() {
            let inside = (slot.start as f64..(slot.start + slot.len) as f64).contains(&tick);
            if slot.track == track.id && inside {
                let next_id = project.next_id;
                act(
                    studio,
                    Action::AddRegion {
                        track: slot.track,
                        start: slot.start,
                        len: slot.len,
                    },
                );
                if let Some(id) = super::newest_region(&studio.view().project, next_id) {
                    self.open_editor(studio, state, id);
                }
            }
            return;
        }
        if state.selected_region.take().is_some() || state.open_region.is_some() {
            return;
        }
        let bar = sig.bar_ticks();
        self.slot = scene::free_slot(&track.regions, tick, bar, 4 * bar).map(|(start, len)| Slot {
            track: track.id,
            start,
            len,
        });
    }

    fn take_hold(
        &mut self,
        studio: &Studio,
        state: &mut UiState,
        scene: &Scene,
        from: Pos2,
        touch: bool,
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
        let Some(track) = usize::try_from(row)
            .ok()
            .and_then(|i| project.tracks.get(i))
        else {
            return Hold::Scroll;
        };
        let selected = track
            .regions
            .iter()
            .find(|r| Some(r.id) == state.selected_region);
        let grip = |r: &Region, selected| {
            let edge = |t: Tick| self.axis.x(t as f64);
            scene::grip(x, edge(r.start), edge(r.start + r.len), selected, touch)
        };
        let held = selected
            .and_then(|r| Some((r, grip(r, true)?)))
            .or_else(|| {
                let region = scene::region_at(&track.regions, &self.axis, x)?;
                (!touch).then_some((region, grip(region, false).unwrap_or(Grip::Body)))
            });
        let Some((region, grip)) = held else {
            return Hold::Scroll;
        };
        state.selected_region = Some(region.id);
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

    /// The part of the cycle that a drag from here takes. Its ends reach down over the bar numbers, so that they are
    /// easy to hit; only the playhead, when it stands right there, goes first.
    fn cycle_under(&self, studio: &Studio, scene: &Scene, from: Pos2) -> Option<CycleGrip> {
        let cycle = studio.view().project.cycle;
        let x = from.x - scene.lanes.left();
        let [start, end] = [cycle.start, cycle.end].map(|t| self.axis.x(t as f64));
        let grip = scene::cycle_grip(x, start, end);
        if scene.cycle.contains(from) {
            return Some(grip);
        }
        let playhead = self.axis.x(studio.status().tick);
        let ends = matches!(grip, CycleGrip::Start | CycleGrip::End);
        let taken = ends && cycle.on && (playhead - x).abs() > 24.0;
        (taken && scene.ruler.contains(from)).then_some(grip)
    }

    fn drag(&mut self, studio: &mut Studio, scene: &Scene, pos: Pos2, delta: Vec2) {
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
                held.at = pos;
                let last = project.tracks.len() as i64 - 1;
                held.row = scene.row_at(pos.y, self.scroll).clamp(0, last) as usize;
                let near = &project.tracks[held.row].regions;
                let ends = near
                    .iter()
                    .filter(|r| r.id != region.id)
                    .flat_map(|r| [r.start, r.start + r.len]);
                // Either edge can meet a neighbour or the playhead.
                let edges = ends
                    .chain([playhead])
                    .flat_map(|e| [e, e - region.len])
                    .chain((home != held.row).then_some(region.start))
                    .filter(|e| *e >= 0);
                held.start = self.axis.snap(tick - held.off, step, edges);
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
            Hold::None | Hold::Seek(_) => {}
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
                if (home, region.start) != (held.row, held.start) {
                    let to_track = project.tracks[held.row].id;
                    act(
                        studio,
                        Action::MoveRegion {
                            region: held.region,
                            to_track,
                            start: held.start,
                        },
                    );
                }
                state.selected_region = Some(held.region);
            }
            Hold::Resize { .. } | Hold::Trim { .. } => studio.dispatch(Action::EndGesture),
        }
    }

    /// Put back whatever a drag was doing: it became a pinch, or the finger was lost.
    fn let_go(&mut self, studio: &mut Studio) {
        match std::mem::take(&mut self.hold) {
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
    fn push_view(&mut self, ui: &Ui, studio: &mut Studio, scene: &Scene) {
        let moves_rows = matches!(self.hold, Hold::Move(_));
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
        self.drag(studio, scene, pos, Vec2::ZERO);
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
        let sideways = if !scene.lanes.contains(pos) {
            let grip = self.cycle_under(studio, scene, pos);
            matches!(grip, Some(CycleGrip::Start | CycleGrip::End))
        } else {
            let row = scene.row_at(pos.y, self.scroll);
            let track = usize::try_from(row)
                .ok()
                .and_then(|i| project.tracks.get(i));
            track.is_some_and(|t| {
                t.regions.iter().any(|r| {
                    let chosen = state.selected_region == Some(r.id);
                    let (a, b) = (edge(r.start), edge(r.start + r.len));
                    let grip = scene::grip(x, a, b, chosen, false);
                    matches!(grip, Some(Grip::Left | Grip::Right))
                })
            })
        };
        if sideways || matches!(self.hold, Hold::Resize { .. } | Hold::Trim { .. }) {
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
            empty(&painter, scene, count, self.scroll);
        }
        self.paint_slot(&painter, project, scene);
        if let Hold::Move(held) = self.hold {
            self.paint_move(&painter, project, scene, &held);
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
        self.paint_tags(&all, project, scene);
        self.follow_button(ui, studio, scene);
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
        // The take lies on top of what was there.
        let tracks = project.tracks.iter().enumerate();
        let rows = tracks.filter(|(_, t)| Some(t.id) != taking);
        for (i, region) in rows.flat_map(|(i, t)| t.regions.iter().map(move |r| (i, r))) {
            let row = self.row_of(&project.tracks, i);
            let rect = scene.region(&self.axis, row, self.scroll, region.start, region.len);
            let lifted = matches!(&self.hold, Hold::Move(m) if m.region == region.id);
            if !lifted && rect.x_range().contains(x) {
                let lit = state.selected_region == Some(region.id);
                paint::title(painter, rect, region, lit, Some(x));
            }
        }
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
                    selected: state.selected_region == Some(region.id),
                    lifted: matches!(&self.hold, Hold::Move(m) if m.region == region.id),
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
        let text = "Add an empty region";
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

    fn paint_move(&self, painter: &Painter, project: &Project, scene: &Scene, held: &Move) {
        let Some((home_row, region)) = scene::find(project, held.region) else {
            return;
        };
        let place = scene.region(&self.axis, held.row, self.scroll, held.start, region.len);
        painter.rect_filled(place, size::REGION, theme::TOUCH.gamma_multiply(0.5));
        let edge = Stroke::new(1.5, theme::QUIET);
        painter.rect_stroke(place, size::REGION, edge, StrokeKind::Inside);
        let at = Axis {
            from: self.axis.from,
            ..self.axis
        };
        // The region itself stays under the finger, a little above the lanes.
        let left = held.at.x - (held.off * self.axis.scale) as f32;
        let home = scene.lanes.left() + self.axis.x(region.start as f64);
        let top = held.at.y - held.down + scene.pad();
        let rect = Rect::from_min_size(pos2(left, top), place.size());
        let mut air = painter.clone();
        air.set_opacity(0.82);
        let origin = scene.lanes.left() + left - home;
        let how = Showing {
            floating: true,
            drums: project.tracks[home_row].patch.category == Category::Drums,
            ..Showing::default()
        };
        paint::region(&air, rect, region, &at, origin, how);
    }

    fn paint_tags(&self, painter: &Painter, project: &Project, scene: &Scene) {
        let sig = project.time_sig;
        let (id, words) = match self.hold {
            Hold::Move(m) => (m.region, words::position(m.start, sig)),
            Hold::Trim { region, .. } => match scene::find(project, region) {
                Some((_, r)) => (region, words::position(r.start, sig)),
                None => return,
            },
            Hold::Resize { region, .. } => match scene::find(project, region) {
                Some((_, r)) => (region, words::length(r.len, sig)),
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
        let (row, start) = match self.hold {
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

/// What to do when there is nothing yet.
fn empty(painter: &Painter, scene: &Scene, tracks: usize, scroll: f32) {
    let below = scene.lane(tracks, scroll).top().max(scene.lanes.top());
    let free = Rect::from_min_max(pos2(scene.lanes.left(), below), scene.lanes.max);
    let area = if free.height() > 110.0 {
        free
    } else {
        scene.lanes
    };
    let text = if tracks == 0 {
        "Add a track to begin."
    } else {
        "Press record, or play something and tap Capture."
    };
    let galley = painter.layout(
        text.into(),
        theme::medium(size::TITLE),
        theme::QUIET,
        area.width() - 48.0,
    );
    let at = area.center() - galley.size() / 2.0;
    // No bar line runs through it.
    let clear = Rect::from_min_size(at, galley.size()).expand2(vec2(16.0, 6.0));
    ground(painter, clear);
    painter.galley(at, galley, theme::QUIET);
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
