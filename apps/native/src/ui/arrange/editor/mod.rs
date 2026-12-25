//! The editor: the notes of one region on a piano roll.
//!
//! Tap empty space to add a note, tap a note to select it, drag a selected note to move it or its
//! right edge to change its length. One finger elsewhere scrolls, two zoom. With the Select tool a
//! finger draws a box around notes instead.
//!
//! What can be done with notes stands in the row at the foot, where the deeds of the region are otherwise. The left
//! column has the name of the region, the tool and the grid. The line above is a handle: the name, and the ruler when
//! it is pulled up or down, move it.

mod look;
pub mod roll;
mod tools;

use super::{
    act,
    gesture::{Gesture, Gestures, Glide},
    rolling,
    scene::{self, Grip},
    time, words,
};
use crate::{
    studio::Studio,
    ui::{
        state::UiState,
        touch::{Finger, Fingers},
    },
};
use eframe::egui::{pos2, CursorIcon, Key, Modifiers, Pos2, Rangef, Rect, Ui, Vec2};
use rh_model::{Action, Category, NewNote, Note, NoteId, Region, RegionId, Tick, PPQ};
use roll::Roll;
use std::collections::{HashMap, HashSet};

const RULER: f32 = 48.0;
/// The keyboard, with the names of its keys.
const KEYS: f32 = 92.0;
/// For the name of a drum in it.
pub(super) const NAME: f32 = 76.0;
const LOUDNESS: f32 = 84.0;
/// Below this height the arrangement above makes no sense.
const LEAST_ABOVE: f32 = scene::ZONE + scene::LINE;
/// Seconds a note sounds when it is touched.
const PREVIEW: f64 = 0.28;

/// Where things are in the editor.
#[derive(Clone, Copy, Debug)]
struct Layout {
    /// The name of the region, in the column that the names of the tracks have above.
    title: Rect,
    /// Under it, the tool and the grid.
    side: Rect,
    ruler: Rect,
    keys: Rect,
    grid: Rect,
    /// Missing when there is no height for it.
    loudness: Option<Rect>,
    /// What can be done with notes.
    foot: Rect,
    /// Where the text of the window begins, and where everything ends.
    text: Rangef,
}

impl Layout {
    /// `heads` is the width of the column at the left.
    fn new(rect: Rect, heads: f32, text: Rangef) -> Self {
        let x = rect.left() + heads;
        let ruler_end = rect.top() + RULER;
        let foot = rect.bottom() - scene::FOOT;
        let tall = foot - ruler_end > 230.0;
        let grid_end = foot - if tall { LOUDNESS } else { 0.0 };
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| {
            Rect::from_min_max(pos2(x0, y0), pos2(x1.max(x0), y1.max(y0)))
        };
        Self {
            title: r(rect.left(), rect.top(), x, ruler_end),
            side: r(rect.left(), ruler_end, x - KEYS, foot),
            ruler: r(x, rect.top(), rect.right(), ruler_end),
            keys: r(x - KEYS, ruler_end, x, grid_end),
            grid: r(x, ruler_end, rect.right(), grid_end),
            loudness: tall.then(|| r(x, grid_end, rect.right(), foot)),
            foot: r(rect.left(), foot, rect.right(), rect.bottom()),
            text,
        }
    }
}

/// The height that the arrangement keeps above the notes: whole tracks, as many as fit into less than half of it. On
/// a small window the notes need all the height there is.
fn usually_above(height: f32, tracks: usize) -> f32 {
    /// What the notes need at least.
    const NOTES: f32 = 400.0;
    let most = (height * 0.47).min(height - NOTES);
    let rows = ((most - scene::ZONE) / scene::LINE).floor();
    let rows = rows.min(tracks as f32);
    if rows < 1.0 {
        0.0
    } else {
        scene::ZONE + rows * scene::LINE + 4.0
    }
}

/// What the finger on the roll is doing.
#[derive(Clone, Debug, Default, PartialEq)]
enum Hold {
    #[default]
    None,
    Scroll,
    Seek(Option<Tick>),
    /// Pulling the line above the notes, from this far below it.
    Handle(f32),
    /// Drawing a box; what was selected before it.
    Box {
        from: Pos2,
        to: Pos2,
        before: Vec<NoteId>,
    },
    Move(Edit),
    Stretch(Edit),
    Louder {
        was: Vec<Note>,
        from: f32,
    },
}

/// A drag of notes, always calculated from how they were when it began.
#[derive(Clone, Debug, PartialEq)]
struct Edit {
    was: Vec<Note>,
    /// Where the touched note sounded, and on which row.
    start: Tick,
    end: Tick,
    row: i32,
    /// How loud it is and which string it came from.
    vel: u8,
    string: u8,
    from: Pos2,
    /// The row it was last heard on.
    heard: i32,
}

pub struct Editor {
    region: Option<RegionId>,
    /// Share of the height it takes; 1 is all of it, and nothing said is [`usually_above`].
    share: Option<f32>,
    /// The share to go back to from full height.
    usual: Option<f32>,
    /// It fills the height, because somebody wanted that or because the window is low.
    full: bool,
    /// What [`usually_above`] says about this window.
    above: f32,
    /// How far below the line above the notes the finger took it by the name of the region.
    held_at: f32,
    /// The arrangement and the editor together.
    whole: Rect,
    roll: Option<Roll>,
    /// The height the roll was made for, and whether the user has scrolled or zoomed since.
    made_for: f32,
    moved: bool,
    hold: Hold,
    glide: Glide,
    surface: Gestures,
    bar: Gestures,
    keyboard: Fingers,
    /// Keys under fingers on the keyboard, if there is one there.
    pressed: Vec<(u32, Option<u8>)>,
    /// Previews that still sound: finger number, key, when they end.
    ringing: Vec<(u32, u8, f64)>,
    next_preview: u32,
    /// Grid in ticks for adding and moving.
    grid: Tick,
    /// Length and loudness of the next note: like the last one touched.
    len: Tick,
    vel: u8,
    /// The Select tool is on.
    selecting: bool,
    grid_menu: Option<Rect>,
    /// A note to be heard at the next opportunity: key, loudness, string.
    wants_heard: Option<(u8, u8, u8)>,
    /// The Tidy button was tapped; Arrange opens the panel next to it.
    pub wants_tidy: Option<Rect>,
    /// Where the notes were drawn last.
    #[cfg(test)]
    shown: Option<Rect>,
    heading: Option<f64>,
    follow: bool,
    was_rolling: bool,
    nudging: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            region: None,
            share: None,
            usual: None,
            full: false,
            above: 0.0,
            held_at: 0.0,
            whole: Rect::ZERO,
            roll: None,
            made_for: 0.0,
            moved: false,
            hold: Hold::None,
            glide: Glide::default(),
            surface: Gestures::default(),
            bar: Gestures::default(),
            keyboard: Fingers::new(),
            pressed: vec![],
            ringing: vec![],
            next_preview: 0,
            grid: PPQ / 4,
            len: PPQ / 2,
            vel: 92,
            selecting: false,
            grid_menu: None,
            wants_heard: None,
            wants_tidy: None,
            #[cfg(test)]
            shown: None,
            heading: None,
            follow: true,
            was_rolling: false,
            nudging: false,
        }
    }
}

/// What the editor draws and edits: the region and what matters about its surroundings.
struct Page<'a> {
    region: &'a Region,
    drums: bool,
    sig: rh_model::TimeSig,
}

fn page(studio: &Studio, id: RegionId) -> Option<Page<'_>> {
    let project = &studio.view().project;
    let (track, region) = scene::find(project, id)?;
    Some(Page {
        region,
        drums: project.tracks[track].patch.category == Category::Drums,
        sig: project.time_sig,
    })
}

/// Copies of the notes with these ids.
fn picked(region: &Region, ids: &[NoteId]) -> Vec<Note> {
    let ids: HashSet<NoteId> = ids.iter().copied().collect();
    let chosen = region.notes.iter().filter(|n| ids.contains(&n.id));
    chosen.cloned().collect()
}

fn ids(notes: &[Note]) -> Vec<NoteId> {
    notes.iter().map(|n| n.id).collect()
}

#[cfg(test)]
impl Editor {
    pub fn roll(&self) -> Roll {
        self.roll.expect("the editor has been shown")
    }
    pub fn grid_area(&self) -> Rect {
        self.shown.expect("the editor has been shown")
    }
}

impl Editor {
    /// Divide the space between the arrangement and the editor.
    pub fn split(&mut self, area: Rect, tracks: usize, open: bool) -> (Rect, Option<Rect>) {
        self.whole = area;
        if !open {
            return (area, None);
        }
        self.above = usually_above(area.height(), tracks);
        let above = match self.share {
            Some(share) => area.height() * (1.0 - share),
            None => self.above,
        };
        self.full = above < LEAST_ABOVE;
        let above = if self.full { 0.0 } else { above };
        let y = (area.top() + above).round();
        let above = Rect::from_min_max(area.min, pos2(area.right(), y));
        (
            above,
            Some(Rect::from_min_max(pos2(area.left(), y), area.max)),
        )
    }

    /// Start with this region, showing all of it.
    pub fn open(&mut self, region: RegionId) {
        if self.region != Some(region) {
            self.region = Some(region);
            self.roll = None;
            self.moved = false;
            self.follow = true;
        }
    }

    /// Forget where somebody looked, and show all notes.
    pub fn show_all(&mut self) {
        (self.roll, self.moved) = (None, false);
    }

    /// The editor is not shown: nothing may go on sounding.
    pub fn rest(&mut self, studio: &mut Studio) {
        for (id, ..) in self.ringing.drain(..) {
            studio.touch_off(id);
        }
        for (id, _) in self.pressed.drain(..) {
            studio.touch_off(id);
        }
        self.keyboard.release_all();
        self.surface.reset();
        self.bar.reset();
        self.hold = Hold::None;
        self.grid_menu = None;
        self.region = None;
    }

    /// Returns true when the user is done.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
    ) -> bool {
        self.open(id);
        let window = ui.ctx().content_rect().width();
        let look = crate::theme::measures_at(window);
        let text = Rangef::new(rect.left() + look.left, rect.right() - look.right);
        let at = Layout::new(rect, scene::heads_width(window), text);
        #[cfg(test)]
        {
            self.shown = Some(at.grid);
        }
        let Some(page) = page(studio, id) else {
            return true;
        };
        let bar = page.sig.bar_ticks();
        let playhead = studio.status().tick as Tick;
        let tall = at.grid.height();
        let resized = std::mem::replace(&mut self.made_for, tall) - tall;
        let mut roll = match self.roll {
            // Nobody has looked around yet: make the best of the new size.
            Some(_) if resized != 0.0 && !self.moved => None,
            // Otherwise the middle stays in the middle.
            Some(roll) => Some(Roll {
                top: roll.top - resized / roll.row / 2.0,
                ..roll
            }),
            None => None,
        }
        .unwrap_or_else(|| Roll::fit(page.region, page.drums, at.grid, bar, playhead));
        let before = roll;
        if page.drums {
            roll.rows = roll::Rows::drums(page.region);
        }
        roll.confine(page.region, at.grid);

        self.end_previews(ui, studio);
        if let Some((key, vel, string)) = self.wants_heard.take() {
            self.preview(ui, studio, key, vel, string);
        }
        self.resize(ui, &at);
        self.play_keys(ui, studio, &at, &roll);
        self.touch(ui, studio, state, id, &at, &mut roll);
        self.move_view(ui, studio, &at, &mut roll);
        let mut done = self.keys(ui, studio, state, id);
        if let Some(page) = self::page(studio, id) {
            roll.confine(page.region, at.grid);
        }
        self.moved |=
            (roll.top, roll.row, roll.axis.scale) != (before.top, before.row, before.axis.scale);
        self.paint(ui, studio, state, id, &at, &roll);
        done |= self.tools(ui, studio, state, id, &at, &mut roll);
        self.roll = Some(roll);
        done
    }

    // ------------------------------------------------------------ sound

    /// Let a note be heard for a moment. A new one on the same key replaces the last.
    fn preview(&mut self, ui: &Ui, studio: &mut Studio, key: u8, vel: u8, string: u8) {
        for (id, ..) in self.ringing.drain(..) {
            studio.touch_off(id);
        }
        // Far from the numbers of real fingers.
        self.next_preview = (self.next_preview + 1) % 4096;
        let id = 0xE000_0000 + self.next_preview;
        studio.touch_on(id, key, vel, string);
        let until = ui.input(|i| i.time) + PREVIEW;
        self.ringing.push((id, key, until));
        ui.ctx().request_repaint_after_secs(PREVIEW as f32);
    }

    fn end_previews(&mut self, ui: &Ui, studio: &mut Studio) {
        let now = ui.input(|i| i.time);
        let mut next: Option<f64> = None;
        self.ringing.retain(|(id, _, until)| {
            let over = now >= *until;
            if over {
                studio.touch_off(*id);
            } else {
                next = Some(next.map_or(*until, |n: f64| n.min(*until)));
            }
            !over
        });
        if let Some(until) = next {
            ui.ctx()
                .request_repaint_after_secs((until - now) as f32 + 0.002);
        }
    }

    /// The keyboard at the left can be played, also by sliding along it.
    fn play_keys(&mut self, ui: &Ui, studio: &mut Studio, at: &Layout, roll: &Roll) {
        for finger in self.keyboard.track(ui, at.keys) {
            match finger {
                Finger::Down { id, pos } => {
                    self.press(studio, id, roll.key_at(pos.y - at.keys.top()))
                }
                Finger::Move { id, pos } => {
                    let key = roll.key_at(pos.y - at.keys.top());
                    if self.pressed.iter().any(|(i, k)| *i == id && *k != key) {
                        self.lift(studio, id);
                        self.press(studio, id, key);
                    }
                }
                Finger::Up { id, .. } => self.lift(studio, id),
            }
        }
    }

    fn press(&mut self, studio: &mut Studio, id: u32, key: Option<u8>) {
        if let Some(key) = key {
            studio.touch_on(id, key, 92, 0);
        }
        self.pressed.push((id, key));
    }

    fn lift(&mut self, studio: &mut Studio, id: u32) {
        studio.touch_off(id);
        self.pressed.retain(|(i, _)| *i != id);
    }

    // ------------------------------------------------------------ fingers on the roll

    /// The name of the region is a handle between arrangement and editor, like the ruler beside it.
    fn resize(&mut self, ui: &Ui, at: &Layout) {
        for gesture in self.bar.track(ui, at.title) {
            match gesture {
                Gesture::Drag {
                    pos, from, first, ..
                } => {
                    if first {
                        self.held_at = from.y - at.title.top();
                    }
                    self.pull(pos.y - self.held_at);
                }
                Gesture::Drop { .. } => self.pulled(),
                _ => {}
            }
        }
    }

    /// The line above the notes is wanted at this height.
    fn pull(&mut self, top: f32) {
        let tall = self.whole.height().max(1.0);
        let least = ((RULER + 150.0 + scene::FOOT) / tall).min(1.0);
        let share = (self.whole.bottom() - top) / tall;
        self.share = Some(share.clamp(least, 1.0));
    }

    fn pulled(&mut self) {
        // Too little room above: take it all.
        let share = self.share.unwrap_or(1.0);
        if self.whole.height() * (1.0 - share) < LEAST_ABOVE {
            self.share = Some(1.0);
        } else {
            self.usual = Some(share);
        }
    }

    fn touch(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
        at: &Layout,
        roll: &mut Roll,
    ) {
        let mut surface = at.ruler.union(at.grid);
        if let Some(lane) = at.loudness {
            surface = surface.union(lane);
        }
        self.wheel(ui, at, surface, roll);
        for gesture in self.surface.track(ui, surface) {
            match gesture {
                Gesture::Down { .. } => {
                    self.glide.stop();
                    self.heading = None;
                }
                Gesture::Tap { pos, .. } => self.tap(ui, studio, state, id, at, roll, pos),
                Gesture::Drag {
                    from,
                    pos,
                    delta,
                    first,
                    touch,
                } => {
                    if first {
                        let way = pos - from;
                        self.hold = if at.ruler.contains(from) && way.y.abs() > way.x.abs() {
                            Hold::Handle(from.y - at.ruler.top())
                        } else {
                            self.take_hold(ui, studio, state, id, at, roll, from, touch)
                        };
                    }
                    self.drag(ui, studio, state, id, at, roll, pos, delta);
                }
                Gesture::Drop { velocity } => {
                    if self.hold == Hold::Scroll {
                        self.glide = Glide::start(velocity);
                    }
                    self.settle(studio, state, id);
                }
                Gesture::Cancel => self.let_go(studio, id),
                Gesture::Pinch { center, pan, zoom } => {
                    roll.axis.zoom(center.x - at.grid.left(), zoom.x);
                    roll.zoom_keys(center.y - at.grid.top(), zoom.y);
                    roll.axis.scroll(pan.x);
                    roll.top += pan.y / roll.row;
                    self.follow = false;
                }
            }
        }
        if !self.surface.is_down() && self.hold != Hold::None {
            self.settle(studio, state, id);
        }
        self.point(ui, studio, state, id, at, roll);
    }

    fn wheel(&mut self, ui: &Ui, at: &Layout, surface: Rect, roll: &mut Roll) {
        let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let mine = ui.ctx().layer_id_at(pos).is_none_or(|l| l == ui.layer_id());
        let over = surface.contains(pos) || at.keys.contains(pos);
        if !over || !mine || ui.input(|i| i.any_touches()) {
            return;
        }
        let (delta, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
        if zoom != 1.0 {
            roll.axis.zoom((pos.x - at.grid.left()).max(0.0), zoom);
            self.follow = false;
        } else if delta != Vec2::ZERO {
            roll.axis.scroll(delta.x);
            roll.top += delta.y / roll.row;
            self.follow &= delta.x == 0.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tap(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
        at: &Layout,
        roll: &Roll,
        pos: Pos2,
    ) {
        let Some(page) = page(studio, id) else { return };
        let region = page.region;
        let tick = roll.axis.tick(pos.x - at.grid.left());
        if at.ruler.contains(pos) {
            let tick = time::nearest(tick, self.grid);
            return studio.dispatch(Action::Seek { tick });
        }
        if at.loudness.is_some_and(|lane| lane.contains(pos)) {
            if let Some(note) = self.stem(region, roll, at, pos.x, &state.selected_notes) {
                state.selected_notes = vec![note.id];
                self.vel = note.vel;
            }
            return;
        }
        let adding_to = self.selecting || ui.input(|i| i.modifiers.shift || i.modifiers.command);
        if let Some(h) = roll.note_at(region, at.grid, pos, &state.selected_notes) {
            let (note, key) = (h.note.clone(), h.key);
            if !adding_to {
                state.selected_notes = vec![note.id];
            } else if state.selected_notes.contains(&note.id) {
                state.selected_notes.retain(|n| *n != note.id);
            } else {
                state.selected_notes.push(note.id);
            }
            (self.len, self.vel) = (note.len, note.vel);
            return self.preview(ui, studio, key, note.vel, note.string);
        }
        let end = region.start + region.len;
        let start = time::floor(tick, self.grid).max(region.start);
        let outside = tick < region.start as f64 || start >= end;
        if adding_to || state.selected_notes.len() > 1 || outside {
            return state.selected_notes.clear();
        }
        let Some(key) = roll.key_at(pos.y - at.grid.top()) else {
            return;
        };
        let raw = key as i32 - region.transpose as i32;
        if !(0..=127).contains(&raw) {
            return;
        }
        // A drum hit has no length worth keeping.
        let len = if page.drums { PPQ / 8 } else { self.len };
        let next_id = studio.view().project.next_id;
        let note = NewNote {
            start: start - region.start,
            len,
            key: raw as u8,
            vel: self.vel,
            string: 0,
        };
        act(studio, Action::AddNote { region: id, note });
        if studio.view().project.next_id != next_id {
            state.selected_notes = vec![next_id];
            self.preview(ui, studio, key, note.vel, 0);
        }
    }

    /// The note whose stem in the loudness lane is nearest to `x`.
    fn stem<'a>(
        &self,
        region: &'a Region,
        roll: &Roll,
        at: &Layout,
        x: f32,
        selected: &[NoteId],
    ) -> Option<&'a Note> {
        const REACH: f32 = 24.0;
        let mut best: Option<(f32, &Note)> = None;
        self.stems(region, roll, at.grid, |stem, h| {
            let away = (stem + 1.5 - x).abs();
            let bonus = if selected.contains(&h.note.id) {
                REACH / 2.0
            } else {
                0.0
            };
            if away <= REACH && best.is_none_or(|(d, _)| away - bonus < d) {
                best = Some((away - bonus, h.note));
            }
        });
        best.map(|(_, note)| note)
    }

    #[allow(clippy::too_many_arguments)]
    fn take_hold(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
        at: &Layout,
        roll: &Roll,
        from: Pos2,
        touch: bool,
    ) -> Hold {
        let Some(page) = page(studio, id) else {
            return Hold::None;
        };
        let region = page.region;
        if at.ruler.contains(from) {
            return Hold::Seek(None);
        }
        let chosen = |ids: &[NoteId]| picked(region, ids);
        if at.loudness.is_some_and(|lane| lane.contains(from)) {
            let Some(note) = self.stem(region, roll, at, from.x, &state.selected_notes) else {
                return Hold::Scroll;
            };
            if !state.selected_notes.contains(&note.id) {
                state.selected_notes = vec![note.id];
            }
            return Hold::Louder {
                was: chosen(&state.selected_notes),
                from: from.y,
            };
        }
        let boxing = self.selecting || ui.input(|i| i.modifiers.shift);
        let hit = self.grab(region, state, at, roll, from, touch);
        if let Some((h, grip)) =
            hit.filter(|(h, _)| !boxing || state.selected_notes.contains(&h.note.id))
        {
            if !state.selected_notes.contains(&h.note.id) {
                state.selected_notes = vec![h.note.id];
            }
            let edit = Edit {
                was: chosen(&state.selected_notes),
                start: h.start,
                end: h.end,
                row: roll.rows.row(h.key),
                vel: h.note.vel,
                string: h.note.string,
                from,
                heard: roll.rows.row(h.key),
            };
            if grip == Grip::Right {
                return Hold::Stretch(edit);
            }
            self.preview(ui, studio, h.key, edit.vel, edit.string);
            return Hold::Move(edit);
        }
        if boxing {
            return Hold::Box {
                from,
                to: from,
                before: state.selected_notes.clone(),
            };
        }
        Hold::Scroll
    }

    /// The note a drag takes hold of. A finger only gets selected ones, so that scrolling is safe.
    fn grab<'a>(
        &self,
        region: &'a Region,
        state: &UiState,
        at: &Layout,
        roll: &Roll,
        from: Pos2,
        touch: bool,
    ) -> Option<(super::heard::Heard<'a>, Grip)> {
        let selected = &state.selected_notes;
        let mut best: Option<(super::heard::Heard, Grip)> = None;
        let (a, b) = {
            let reach = (30.0 / roll.axis.scale) as Tick;
            let t = roll.axis.tick(from.x - at.grid.left()) as Tick;
            (t - reach, t + reach)
        };
        super::heard::between(region, a, b, |h| {
            let rect = roll.note(at.grid, &h);
            let is_selected = selected.contains(&h.note.id);
            let slop = if is_selected && touch {
                (24.0 - roll.row / 2.0).max(0.0)
            } else {
                0.0
            };
            if !(rect.top() - slop..rect.bottom() + slop).contains(&from.y) {
                return;
            }
            if touch && !is_selected {
                return;
            }
            let Some(grip) = scene::grip(from.x, rect.left(), rect.right(), is_selected, touch)
            else {
                return;
            };
            // The left edge of a note has no handle of its own.
            let grip = if grip == Grip::Left { Grip::Body } else { grip };
            let on_it = rect.contains(from);
            if best.is_none() || on_it {
                best = Some((h, grip));
            }
        });
        best
    }

    #[allow(clippy::too_many_arguments)]
    fn drag(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
        at: &Layout,
        roll: &mut Roll,
        pos: Pos2,
        delta: Vec2,
    ) {
        let Some(page) = page(studio, id) else { return };
        let region = page.region;
        let mut hear = None;
        let mut send = None;
        match &mut self.hold {
            Hold::None => {}
            Hold::Handle(off) => {
                let top = pos.y - *off;
                self.pull(top);
            }
            Hold::Scroll => {
                roll.axis.scroll(delta.x);
                roll.top += delta.y / roll.row;
                self.follow = false;
            }
            Hold::Seek(last) => {
                let to = time::nearest(roll.axis.tick(pos.x - at.grid.left()), self.grid);
                if last.replace(to) != Some(to) {
                    send = Some(Action::Seek { tick: to });
                }
            }
            Hold::Box { from, to, before } => {
                *to = pos;
                let selection = Rect::from_two_pos(*from, *to);
                let mut picked = roll.notes_in(region, at.grid, selection);
                picked.extend(
                    before
                        .iter()
                        .filter(|n| !picked.contains(n))
                        .copied()
                        .collect::<Vec<_>>(),
                );
                state.selected_notes = picked;
            }
            Hold::Move(edit) => {
                let way = (pos.x - edit.from.x) as f64 / roll.axis.scale;
                let to = roll
                    .axis
                    .snap(edit.start as f64 + way, self.grid, [edit.start]);
                let up = ((edit.from.y - pos.y) / roll.row).round() as i32;
                let by = to - edit.start;
                let new = roll::moved(
                    &edit.was,
                    by,
                    up,
                    region.content_len,
                    &roll.rows,
                    region.transpose,
                );
                let row = |n: &Note| {
                    let key = n.key as i32 + region.transpose as i32;
                    roll.rows.row(key.clamp(0, 127) as u8)
                };
                let first = edit.was.first().zip(new.first());
                let now = edit.row + first.map_or(0, |(a, b)| row(b) - row(a));
                if now != edit.heard {
                    edit.heard = now;
                    let key = roll.rows.key(now);
                    hear = key.map(|key| (key, edit.vel, edit.string));
                }
                send = changed(region, new, id);
            }
            Hold::Stretch(edit) => {
                let way = (pos.x - edit.from.x) as f64 / roll.axis.scale;
                let to = roll.axis.snap(edit.end as f64 + way, self.grid, [edit.end]);
                let new = roll::stretched(&edit.was, to - edit.end);
                if let Some(note) = new.first() {
                    self.len = note.len;
                }
                send = changed(region, new, id);
            }
            Hold::Louder { was, from } => {
                let tall = at.loudness.map_or(1.0, |l| (l.height() - 20.0).max(1.0));
                let by = ((*from - pos.y) / tall * 127.0).round() as i32;
                let new = roll::louder(was, by);
                if let Some(note) = new.first() {
                    self.vel = note.vel;
                }
                send = changed(region, new, id);
            }
        }
        if let Some(action) = send {
            studio.dispatch(action);
        }
        if let Some((key, vel, string)) = hear {
            self.preview(ui, studio, key, vel, string);
        }
    }

    /// The finger is up.
    fn settle(&mut self, studio: &mut Studio, state: &UiState, id: RegionId) {
        match std::mem::take(&mut self.hold) {
            Hold::Handle(_) => self.pulled(),
            Hold::Move(_) | Hold::Stretch(_) => studio.dispatch(Action::EndGesture),
            Hold::Louder { .. } => {
                studio.dispatch(Action::EndGesture);
                // Hear the difference.
                let found = page(studio, id).and_then(|p| {
                    let note = p
                        .region
                        .notes
                        .iter()
                        .find(|n| state.selected_notes.contains(&n.id))?;
                    let key = note.key as i32 + p.region.transpose as i32;
                    Some((key, note.vel, note.string))
                });
                if let Some((key @ 0..=127, vel, string)) = found {
                    self.wants_heard = Some((key as u8, vel, string));
                }
            }
            _ => {}
        }
    }

    /// A second finger landed: put back what the first one did.
    fn let_go(&mut self, studio: &mut Studio, id: RegionId) {
        let was = match std::mem::take(&mut self.hold) {
            Hold::Move(e) | Hold::Stretch(e) => e.was,
            Hold::Louder { was, .. } => was,
            _ => return,
        };
        act(
            studio,
            Action::UpdateNotes {
                region: id,
                notes: was,
            },
        );
    }

    fn move_view(&mut self, ui: &Ui, studio: &Studio, at: &Layout, roll: &mut Roll) {
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        if self.glide.moving() {
            let way = self.glide.step(dt);
            roll.axis.scroll(way.x);
            roll.top += way.y / roll.row;
            crate::theme::keep_moving(ui.ctx());
        }
        let now = rolling(studio);
        if now && !self.was_rolling {
            self.follow = true;
        }
        self.was_rolling = now;
        let playhead = studio.status().tick;
        let inside = self
            .region
            .and_then(|id| page(studio, id))
            .is_some_and(|p| {
                let r = p.region;
                (r.start as f64..(r.start + r.len) as f64).contains(&playhead)
            });
        let width = at.grid.width();
        if now && inside && !self.surface.is_down() && !self.glide.moving() {
            let x = roll.axis.x(playhead);
            if self.follow && self.heading.is_none() {
                self.heading = time::follow(&roll.axis, playhead, width);
            } else if !self.follow && (width * 0.03..width * 0.9).contains(&x) {
                self.follow = true;
            }
        }
        if let Some(to) = self.heading {
            let way = to - roll.axis.from;
            let px = (way * roll.axis.scale) as f32;
            if px.abs() < 0.7 || px.abs() > width * 2.0 || !crate::theme::motion() {
                roll.axis.from = to;
                self.heading = None;
            } else {
                roll.axis.from += way * (1.0 - (-dt * 14.0).exp()) as f64;
                crate::theme::keep_moving(ui.ctx());
            }
        }
    }

    fn point(
        &self,
        ui: &Ui,
        studio: &Studio,
        state: &UiState,
        id: RegionId,
        at: &Layout,
        roll: &Roll,
    ) {
        let Some(pos) = ui.input(|i| i.pointer.hover_pos().filter(|_| !i.any_touches())) else {
            return;
        };
        let mine = ui.ctx().layer_id_at(pos).is_none_or(|l| l == ui.layer_id());
        if mine && at.title.contains(pos) {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
        if !mine || !at.grid.contains(pos) {
            return;
        }
        let Some(page) = page(studio, id) else { return };
        let icon = match &self.hold {
            Hold::Stretch(_) => CursorIcon::ResizeHorizontal,
            Hold::Move(_) | Hold::Scroll => CursorIcon::Grabbing,
            Hold::Box { .. } => CursorIcon::Crosshair,
            _ => match self.grab(page.region, state, at, roll, pos, false) {
                Some((_, Grip::Right)) => CursorIcon::ResizeHorizontal,
                Some(_) => CursorIcon::Grab,
                None if self.selecting => CursorIcon::Crosshair,
                None => CursorIcon::Default,
            },
        };
        ui.ctx().set_cursor_icon(icon);
    }

    // ------------------------------------------------------------ keys and commands

    /// Returns true when Escape closes the editor.
    fn keys(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState, id: RegionId) -> bool {
        let free = ui.ctx().memory(|m| m.focused().is_none())
            && self.grid_menu.is_none()
            && state.sheet.is_none()
            && ui.ctx().memory(|m| m.top_modal_layer().is_none());
        if !free {
            return false;
        }
        let pressed = |m: Modifiers, k: Key| ui.input_mut(|i| i.count_and_consume_key(m, k)) as i32;
        let none = Modifiers::NONE;
        if pressed(none, Key::Delete) + pressed(none, Key::Backspace) > 0 {
            self.delete(studio, state, id);
        }
        if pressed(Modifiers::COMMAND, Key::A) > 0 {
            select_all(studio, state, id);
        }
        if pressed(none, Key::Escape) > 0 {
            if state.selected_notes.is_empty() {
                return true;
            }
            state.selected_notes.clear();
        }
        let shift = Modifiers::SHIFT;
        let octaves = pressed(shift, Key::ArrowUp) - pressed(shift, Key::ArrowDown);
        let octave = if page(studio, id).is_some_and(|p| p.drums) {
            1
        } else {
            12
        };
        // With Alt as well, for when plain arrows walk through the tracks.
        let steps = [none, Modifiers::ALT]
            .map(|m| pressed(m, Key::ArrowUp) - pressed(m, Key::ArrowDown))
            .iter()
            .sum::<i32>();
        let up = steps + octaves * octave;
        let across = pressed(none, Key::ArrowRight) - pressed(none, Key::ArrowLeft);
        if up != 0 || across != 0 {
            self.shift(ui, studio, state, id, across as Tick * self.grid, up);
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
        false
    }

    fn delete(&mut self, studio: &mut Studio, state: &mut UiState, id: RegionId) {
        let notes = std::mem::take(&mut state.selected_notes);
        if !notes.is_empty() {
            act(studio, Action::DeleteNotes { region: id, notes });
        }
    }

    /// Move the selected notes and let one be heard. The caller ends the gesture.
    fn shift(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &UiState,
        id: RegionId,
        by: Tick,
        up: i32,
    ) {
        let Some(page) = page(studio, id) else { return };
        let region = page.region;
        let chosen = picked(region, &state.selected_notes);
        let rows = if page.drums {
            roll::Rows::drums(region)
        } else {
            roll::Rows::all()
        };
        let new = roll::moved(&chosen, by, up, region.content_len, &rows, region.transpose);
        let first = new.first().map(|n| {
            let key = (n.key as i32 + region.transpose as i32).clamp(0, 127);
            (key as u8, n.vel, n.string)
        });
        let Some(action) = changed(region, new, id) else {
            return;
        };
        studio.dispatch(action);
        if let Some((key, vel, string)) = first.filter(|_| up != 0) {
            self.preview(ui, studio, key, vel, string);
        }
    }
}

fn select_all(studio: &Studio, state: &mut UiState, id: RegionId) {
    if let Some(page) = page(studio, id) {
        state.selected_notes = ids(&page.region.notes);
    }
}

/// The action that brings these notes about, if they are any different.
fn changed(region: &Region, notes: Vec<Note>, id: RegionId) -> Option<Action> {
    let now: HashMap<NoteId, &Note> = region.notes.iter().map(|n| (n.id, n)).collect();
    let same = |n: &Note| now.get(&n.id).is_some_and(|o| *o == n);
    (!notes.iter().all(same)).then_some(Action::UpdateNotes { region: id, notes })
}

/// How a key is called in the gutter: a drum on a drum track, otherwise the note.
fn key_name(key: u8, drums: bool) -> String {
    match words::drum(key).filter(|_| drums) {
        Some(drum) => drum.into(),
        None => words::key(key),
    }
}
