//! The take in progress. Its notes live in the view's [`RecordingPreview`], where the UI draws
//! them, until a pass is complete.

use crate::{
    curve::{self, BEND_REST, EXPR_REST},
    memory::EARLY,
};
use rh_model::*;

pub struct Take {
    /// Tells the passes of one recording from those of another.
    pub id: u32,
    /// The engine has said that recording started.
    pub confirmed: bool,
    /// No event has arrived yet.
    pub fresh: bool,
    /// Live ids of the notes that are still sounding.
    held: Vec<NoteId>,
    /// Notes that began just before the loop point, as they were played. Here they stand for the first
    /// beat after it, until it turns out that they ended before it as well.
    early: Vec<Note>,
}

fn find(preview: &mut RecordingPreview, id: NoteId) -> Option<&mut Note> {
    preview.notes.iter_mut().rev().find(|n| n.id == id)
}

impl Take {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            confirmed: false,
            fresh: true,
            held: vec![],
            early: vec![],
        }
    }

    pub fn hear(&mut self, preview: &mut RecordingPreview, tick: Tick, ev: PerfEvent) {
        match ev {
            PerfEvent::On {
                note: id,
                key,
                vel,
                string,
            } => {
                self.end(preview, id, tick);
                let start = tick.max(preview.start);
                let (bends, expr) = (vec![], vec![]);
                self.add(
                    preview,
                    Note {
                        id,
                        start,
                        len: 1,
                        key,
                        vel,
                        string,
                        bends,
                        expr,
                    },
                );
            }
            PerfEvent::Off { note } => self.end(preview, note, tick),
            PerfEvent::Bend { note, semis } => {
                self.draw(preview, note, |n| {
                    curve::extend(&mut n.bends, tick - n.start, semis, BEND_REST)
                });
            }
            PerfEvent::Expr { note, value } => {
                self.draw(preview, note, |n| {
                    curve::extend(&mut n.expr, tick - n.start, value, EXPR_REST)
                });
            }
        }
    }

    /// Is this note a part of the take, and still sounding?
    pub fn holds(&self, id: NoteId) -> bool {
        self.held.contains(&id)
    }

    /// Add a note that is still sounding.
    pub fn add(&mut self, preview: &mut RecordingPreview, note: Note) {
        self.held.push(note.id);
        preview.notes.push(note);
    }

    fn draw(&self, preview: &mut RecordingPreview, id: NoteId, draw: impl FnOnce(&mut Note)) {
        if self.held.contains(&id) {
            if let Some(note) = find(preview, id) {
                draw(note);
            }
        }
    }

    fn end(&mut self, preview: &mut RecordingPreview, id: NoteId, tick: Tick) {
        if let Some(i) = self.held.iter().position(|h| *h == id) {
            self.held.swap_remove(i);
            if let Some(note) = find(preview, id) {
                note.len = (tick - note.start).max(1);
            }
        }
    }

    /// Let held notes grow up to the playhead.
    pub fn grow(&self, preview: &mut RecordingPreview, tick: Tick) {
        for id in &self.held {
            if let Some(note) = find(preview, *id) {
                note.len = (tick - note.start).max(note.len);
            }
        }
    }

    /// End everything at `tick` and hand over the notes.
    pub fn finish(&mut self, preview: &mut RecordingPreview, tick: Tick) -> Vec<Note> {
        self.early.clear();
        for id in std::mem::take(&mut self.held) {
            if let Some(note) = find(preview, id) {
                note.len = (tick - note.start).max(1);
            }
        }
        std::mem::take(&mut preview.notes)
    }

    /// The cycle went round: hand over the pass, and say which of its notes are still held. These end at
    /// the loop point, except those that only just began: they are the first beat of the next pass,
    /// played early.
    pub fn wrap(
        &mut self,
        preview: &mut RecordingPreview,
        cycle: Cycle,
    ) -> (Vec<Note>, Vec<NoteId>) {
        let (mut early, mut as_played) = (vec![], vec![]);
        for id in self.held.clone() {
            let at = preview.notes.iter().rposition(|n| n.id == id);
            if let Some(i) = at.filter(|i| cycle.end - preview.notes[*i].start <= EARLY) {
                let mut note = preview.notes.remove(i);
                self.held.retain(|h| *h != id);
                as_played.push(note.clone());
                let gone = (cycle.end - note.start).max(0);
                curve::cut_start(&mut note.bends, gone);
                curve::cut_start(&mut note.expr, gone);
                early.push(Note {
                    start: cycle.start,
                    len: 1,
                    ..note
                });
            }
        }
        let held = self.held.clone();
        let pass = self.finish(preview, cycle.end);
        preview.start = cycle.start;
        early.into_iter().for_each(|note| self.add(preview, note));
        self.early = as_played;
        (pass, held)
    }

    /// A note that was played just before the loop point and arrived after it.
    pub fn begin_early(&mut self, preview: &mut RecordingPreview, as_played: Note) {
        let start = preview.start;
        self.add(
            preview,
            Note {
                start,
                ..as_played.clone()
            },
        );
        self.early.push(as_played);
    }

    /// Something was done to a note before the loop point. When that is its end, it was no first beat:
    /// it is handed over as it was played, to go where it belongs.
    pub fn hear_before(
        &mut self,
        preview: &mut RecordingPreview,
        tick: Tick,
        ev: PerfEvent,
    ) -> Option<Note> {
        let id = crate::compile::note_of(&ev);
        let index = self.early.iter().position(|n| n.id == id)?;
        let note = &mut self.early[index];
        let since = tick - note.start;
        match ev {
            PerfEvent::Bend { semis, .. } => {
                curve::extend(&mut note.bends, since, semis, BEND_REST);
            }
            PerfEvent::Expr { value, .. } => {
                curve::extend(&mut note.expr, since, value, EXPR_REST);
            }
            PerfEvent::On { .. } | PerfEvent::Off { .. } => {
                let mut note = self.early.swap_remove(index);
                note.len = since.max(1);
                self.remove(preview, &[id]);
                return Some(note);
            }
        }
        // On the first beat it has the pitch that it has reached by then.
        self.hear(preview, preview.start, ev);
        None
    }

    /// The recording was ended before the loop point: so were these.
    pub fn end_before(&mut self, preview: &mut RecordingPreview, tick: Tick) -> Vec<Note> {
        let ids: Vec<NoteId> = self.early.iter().map(|n| n.id).collect();
        let ends = ids.into_iter().map(|note| PerfEvent::Off { note });
        ends.filter_map(|ev| self.hear_before(preview, tick, ev))
            .collect()
    }

    /// Forget everything played since the last completed pass.
    pub fn discard(&mut self, preview: &mut RecordingPreview) {
        self.held.clear();
        self.early.clear();
        preview.notes.clear();
    }

    pub fn remove(&mut self, preview: &mut RecordingPreview, ids: &[NoteId]) {
        self.held.retain(|h| !ids.contains(h));
        self.early.retain(|n| !ids.contains(&n.id));
        preview.notes.retain(|n| !ids.contains(&n.id));
    }
}
