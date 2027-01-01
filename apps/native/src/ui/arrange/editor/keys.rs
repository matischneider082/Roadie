//! The notes for whoever has no pointer: the arrow keys choose one, move it and change its length, plus and minus
//! change how loud it is, and Enter writes one. What is chosen is also said in words, as a screen reader cannot see
//! the roll.

use super::{
    changed, key_name, page, picked,
    roll::{self, Roll},
    select_all, Editor, Layout, Page,
};
use crate::{
    studio::Studio,
    ui::{
        arrange::{heard, time, words},
        keys,
        state::UiState,
    },
};
use eframe::egui::{accesskit::Role, Event, EventFilter, Id, Key, Modifiers, Sense, Ui};
use rh_model::{Action, NewNote, RegionId, Tick};

/// About 5 % of the loudest, which can just be heard.
const LOUDER: i32 = 6;
const ARROWS: [Key; 4] = [
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
];
const LOUDNESS: [Key; 3] = [Key::Plus, Key::Equals, Key::Minus];

/// While the place of the notes has the focus, none of these leads away from it.
const HELD: EventFilter = EventFilter {
    tab: false,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: true,
};

/// What the Tab key leads to. Elsewhere Enter goes back to the start of the song; here it writes a note.
pub fn place() -> Id {
    Id::unique("notes")
}

impl Editor {
    /// Returns whether the place of the notes has the focus.
    pub(super) fn take_focus(&self, ui: &Ui, at: &Layout, drums: bool) -> bool {
        let response = ui.interact(at.grid, place(), Sense::focusable_noninteractive());
        if response.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(response.id, HELD));
        }
        if response.gained_focus() {
            // The arrows are held on to from the next frame on, which must not wait for the first of them.
            ui.ctx().request_repaint();
        }
        let long = if drums {
            ""
        } else {
            "With Shift, Left and Right change its length. "
        };
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Application);
            node.set_label("Notes");
            node.set_description(format!(
                "Left and Right choose a note, and then the arrows move it. {long}Plus and minus change its \
                 loudness. Enter writes a note."
            ));
        });
        response.has_focus()
    }

    /// Returns true when Escape closes the editor.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn keys(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
        at: &Layout,
        roll: &mut Roll,
        focused: bool,
    ) -> bool {
        let free = (focused || ui.ctx().memory(|m| m.focused().is_none()))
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
            self.leave_off(studio, state, id);
            state.selected_notes.clear();
        }
        if focused {
            if ui.input_mut(|i| keys::pressed(i, none, Key::Enter)) {
                self.write(ui, studio, state, id, at, roll);
            }
            if ui.input_mut(|i| keys::pressed(i, none, Key::Space)) {
                studio.dispatch(Action::PlayStop);
            }
        }
        let way = |m, back, on| pressed(m, on) - pressed(m, back);
        // With Shift first, as egui ignores an extra one.
        let longer = way(Modifiers::SHIFT, Key::ArrowLeft, Key::ArrowRight);
        let octaves = way(Modifiers::SHIFT, Key::ArrowDown, Key::ArrowUp);
        // With Alt as well, which takes a block to another track.
        let steps = way(Modifiers::ALT, Key::ArrowDown, Key::ArrowUp)
            + way(none, Key::ArrowDown, Key::ArrowUp);
        let across = way(none, Key::ArrowLeft, Key::ArrowRight);
        // Whoever dictates says signs without meaning them. With the Tab key one comes here on purpose.
        let louder = if focused || keys::single_keys(ui.ctx()) {
            pressed(none, Key::Plus) + pressed(none, Key::Equals) - pressed(none, Key::Minus)
        } else {
            0
        };
        let drums = page(studio, id).is_some_and(|p| p.drums);
        let up = steps + octaves * if drums { 1 } else { 12 };
        if state.selected_notes.is_empty() {
            if across != 0 {
                self.reach(ui, studio, state, id, at, roll, across);
            }
        } else if (up, across, longer, louder) != (0, 0, 0, 0) {
            self.nudging = if louder != 0 { &LOUDNESS } else { &ARROWS };
            if up != 0 || across != 0 {
                self.shift(ui, studio, state, id, across as Tick * self.grid, up);
            }
            if longer != 0 {
                self.stretch(studio, state, id, longer);
            }
            if louder != 0 {
                self.change_loudness(ui, studio, state, id, louder * LOUDER);
            }
            self.show_chosen(studio, state, id, at, roll);
        }
        let over = ui.input(|i| {
            // With Shift, plus can come up as another key than it went down as.
            let up = |event: &Event| matches!(event, Event::Key { key, pressed: false, .. } if LOUDNESS.contains(key));
            !self.nudging.iter().any(|k| i.key_down(*k)) || i.events.iter().any(up)
        });
        if !self.nudging.is_empty() && over {
            self.nudging = &[];
            studio.dispatch(Action::EndGesture);
        }
        false
    }

    /// Remember the last of the chosen notes, and where the playhead is: from there the arrow keys go on.
    pub(super) fn leave_off(&mut self, studio: &Studio, state: &UiState, id: RegionId) {
        let last = page(studio, id).and_then(|p| picked(p.region, &state.selected_notes).pop());
        self.left_off = last.map(|note| (note, studio.status().tick as Tick));
    }

    /// Choose the note at the playhead, or the one beside what was let go of there.
    #[allow(clippy::too_many_arguments)]
    fn reach(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
        at: &Layout,
        roll: &mut Roll,
        way: i32,
    ) {
        let Some(page) = page(studio, id) else { return };
        let region = page.region;
        let playhead = studio.status().tick as Tick;
        let last = self.left_off.as_ref().filter(|(_, was)| *was == playhead);
        let found = match last {
            Some((last, _)) => roll::beside(region, last, way),
            None => roll::near(region, playhead),
        };
        let Some(note) = found else { return };
        let (note, key) = (note.clone(), page.sounds(note.key));
        state.selected_notes = vec![note.id];
        self.preview(ui, studio, key, note.vel, note.string);
        self.show_chosen(studio, state, id, at, roll);
    }

    /// The first of them ends so many lines of the grid later, and the others change by as much.
    fn stretch(&mut self, studio: &mut Studio, state: &UiState, id: RegionId, lines: i32) {
        // Drums are struck, and have no length.
        let Some(page) = page(studio, id).filter(|p| !p.drums) else {
            return;
        };
        let (region, sig) = (page.region, page.sig);
        let was = picked(region, &state.selected_notes);
        let Some(first) = was.first() else { return };
        let start = region.start + first.start;
        let end = time::beside(start + first.len, self.grid, lines as i64);
        self.len = (end - start).max(self.grid.min(first.len));
        let new = roll::stretched(&was, self.len - first.len);
        let action = changed(region, new, id);
        if let Some(action) = action {
            studio.dispatch(action);
        }
        self.tell(studio, state, id, words::beats(self.len, sig));
    }

    fn change_loudness(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &UiState,
        id: RegionId,
        by: i32,
    ) {
        let Some(page) = page(studio, id) else { return };
        let new = roll::louder(&picked(page.region, &state.selected_notes), by);
        let Some(first) = new.first().cloned() else {
            return;
        };
        let key = page.sounds(first.key);
        if let Some(action) = changed(page.region, new, id) {
            studio.dispatch(action);
        }
        self.vel = first.vel;
        self.preview(ui, studio, key, first.vel, first.string);
        self.tell(studio, state, id, words::loudness(first.vel));
    }

    /// What a tap does for a finger: right behind the chosen note one like it, or a first one at the playhead.
    fn write(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
        at: &Layout,
        roll: &mut Roll,
    ) {
        let Some(page) = page(studio, id) else { return };
        let region = page.region;
        let like = picked(region, &state.selected_notes).pop();
        let line = match &like {
            Some(note) => {
                let from = region.start + note.start;
                let next = time::floor(from as f64, self.grid) + self.grid;
                time::nearest((from + note.len) as f64, self.grid).max(next)
            }
            None => {
                let inside = region.start + roll::inside(region, studio.status().tick as Tick);
                time::floor(inside as f64, self.grid)
            }
        };
        let start = (line - region.start).max(0);
        if start >= roll::once(region) {
            return self.tell(studio, state, id, "The block ends here".into());
        }
        let last = self.left_off.as_ref().map(|(note, _)| note);
        let middle = roll.key_at(at.grid.height() / 2.0).unwrap_or(60);
        let middle = (middle as i32 - region.transpose as i32).clamp(0, 127) as u8;
        let note = NewNote {
            start,
            len: like.as_ref().map_or(self.length(page.drums), |n| n.len),
            key: like.as_ref().or(last).map_or(middle, |n| n.key),
            vel: like.as_ref().map_or(self.vel, |n| n.vel),
            string: 0,
        };
        self.add(ui, studio, state, id, note);
        self.show_chosen(studio, state, id, at, roll);
    }

    /// Scroll as little as possible so that the first of the chosen notes can be seen.
    fn show_chosen(
        &mut self,
        studio: &Studio,
        state: &UiState,
        id: RegionId,
        at: &Layout,
        roll: &mut Roll,
    ) {
        let Some(page) = page(studio, id) else { return };
        let Some(first) = picked(page.region, &state.selected_notes)
            .into_iter()
            .next()
        else {
            return;
        };
        if let Some(heard) = heard::first_time(page.region, first.id) {
            if roll.reveal(at.grid, &heard) {
                self.heading = None;
                self.follow = false;
            }
        }
    }

    /// Say something about the chosen notes, until others are chosen or something else becomes of them.
    fn tell(&mut self, studio: &Studio, state: &UiState, id: RegionId, words: String) {
        let of = page(studio, id).map(|p| picked(p.region, &state.selected_notes));
        self.told = of.map(|of| (words, of));
    }

    /// What is chosen, or what has just been done to it.
    pub(super) fn words(&self, page: &Page, state: &UiState) -> Option<String> {
        let chosen = picked(page.region, &state.selected_notes);
        if let Some((words, _)) = self.told.as_ref().filter(|(_, of)| *of == chosen) {
            return Some(words.clone());
        }
        match &chosen[..] {
            [] => None,
            [one] => {
                let heard = heard::first_time(page.region, one.id)?;
                let place = words::position(heard.start, page.sig).to_lowercase();
                Some(format!("{}, {place}", key_name(heard.key, page.drums)))
            }
            several => Some(format!("{} notes selected", several.len())),
        }
    }
}
