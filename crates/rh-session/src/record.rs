//! From engine events to regions: takes, cycle passes and Capture.

use crate::{
    compile::note_of,
    curve,
    guests::{Closing, Late, HOST},
    history::{Lap, Pass},
    memory::{Place, EARLY},
    overdub::overdub,
    regions::*,
    take::Take,
    Session,
};
use rh_model::*;
use std::{collections::HashSet, ops::Range};

pub const TAKE: &str = "Record take";
/// Both plucks of the fret remote happen within this many seconds.
const PLUCKS: f64 = 1.2;

/// Touch ids from here up are for the note editor to let notes be heard: `EngineCmd::TouchOn` with
/// such an id sounds like any other, but Capture and recordings take no notice of it. Fingers on
/// the on-screen neck and keys use smaller ids.
///
/// The engine numbers touch notes from `0x8000_0000` in the order they come. For previews to be
/// told apart it must number those from `0x8000_0000 + PREVIEW_TOUCH` instead.
pub const PREVIEW_TOUCH: u32 = 0x0080_0000;
const FIRST_TOUCH_NOTE: NoteId = 0x8000_0000;
/// Above are the engine's own voices.
const PREVIEW_NOTES: Range<NoteId> = FIRST_TOUCH_NOTE + PREVIEW_TOUCH..0xC000_0000;

/// Notes played on one track, with absolute starts. Their ids are given to them later.
#[derive(Clone)]
pub struct Part {
    pub track: TrackId,
    pub notes: Vec<Note>,
}

/// Notes from here on would need a region past the end of time.
fn last_start(p: &Project) -> Tick {
    MAX_TICK - p.time_sig.bar_ticks()
}

/// Put played notes into the song. They get new ids, counting up from the project's next one in the
/// order of `parts`, even those that find no track. `before` are the ids of notes from the same recording that
/// are in the song already. Returns true if a muted region had to make way.
pub fn write(p: &mut Project, mut parts: Vec<Part>, before: &[Range<NoteId>]) -> bool {
    let (bar, last) = (p.time_sig.bar_ticks(), last_start(p));
    let mut replaced = false;
    let mut ids = Ids(&mut p.next_id);
    for note in parts.iter_mut().flat_map(|part| &mut part.notes) {
        note.id = ids.next();
        crate::repair::note(note, MAX_TICK);
        curve::thin(note);
    }
    // Guests hand in every note by itself. What belongs to one track has to come together, or each bar would
    // become a region of its own.
    for track in &mut p.tracks {
        let theirs = parts.iter_mut().filter(|part| part.track == track.id);
        let mut notes: Vec<Note> = theirs.flat_map(|part| part.notes.drain(..)).collect();
        notes.retain(|n| n.start < last);
        replaced |= overdub(
            &mut track.regions,
            notes,
            bar,
            &track.name,
            &mut ids,
            before,
        );
    }
    replaced
}

impl Session {
    pub(crate) fn recording_started(&mut self, tick: Tick) {
        self.transport.recording_started(tick);
        if self.take.as_ref().is_none_or(|t| t.confirmed) {
            self.begin_take(tick);
        }
        if let Some(take) = &mut self.take {
            take.confirmed = true;
        }
    }

    fn begin_take(&mut self, tick: Tick) {
        let Some(track) = self.view.armed else { return };
        self.recordings += 1;
        self.take = Some(Take::new(self.recordings));
        self.guests.begin(self.recordings, tick.max(0));
        self.view.recording = Some(RecordingPreview {
            track,
            start: tick.max(0),
            notes: Vec::new(),
        });
    }

    pub(crate) fn performed(
        &mut self,
        time: f64,
        tick: f64,
        recording: bool,
        ev: PerfEvent,
    ) -> Vec<EngineCmd> {
        // Tuning is not playing. A note from before the tuner opened may still end.
        let tuning = self.view.tuner && !matches!(ev, PerfEvent::Off { .. });
        if tuning || PREVIEW_NOTES.contains(&note_of(&ev)) {
            return vec![];
        }
        let mut exact = if tick.is_finite() { tick.max(0.0) } else { 0.0 };
        // The first note may be reported just before the news that recording has started.
        if recording && self.take.is_none() && self.transport.recording() {
            self.begin_take(exact.round() as Tick);
        }
        let mut rounds = 0;
        let mut in_take = false;
        if self.take.is_some() {
            (exact, rounds) = self.guests.rounds_ago(&self.view.project, exact);
            self.adopt_early_notes(time, exact, rounds);
        }
        if let Some(take) = &self.take {
            // The engine knows nothing of a note that was adopted.
            let id = note_of(&ev);
            in_take = recording || take.holds(id) || self.guests.has_late(HOST, id);
        }
        let tick = exact.round() as Tick;
        let cmds = match in_take {
            true => self.record_own(exact, rounds, ev),
            false => vec![],
        };
        let rolling = recording || self.transport.rolling();
        let run = self.transport.run();
        self.memory.hear(
            time,
            Place {
                tick: rolling.then_some(tick),
                run,
                in_take,
            },
            ev,
        );
        cmds
    }

    /// Something for the recording, `rounds` passes ago. The player hears the song later than the engine
    /// makes it, so around the loop point what they do may belong to a pass that has just been put into
    /// the song. What such a note still needs is then done there, as for a guest's note that was on its
    /// way.
    fn record_own(&mut self, tick: f64, rounds: i64, ev: PerfEvent) -> Vec<EngineCmd> {
        let note = note_of(&ev);
        let at = self.guests.place(tick, rounds);
        let end = self.guests.last_loop_point();
        let (Some(take), Some(preview)) = (&mut self.take, &mut self.view.recording) else {
            return vec![];
        };
        let track = preview.track;
        if !self.guests.has_late(HOST, note) {
            match ev {
                _ if rounds == 0 => {
                    take.hear(preview, at.tick, ev);
                    return vec![];
                }
                PerfEvent::On {
                    note: id,
                    key,
                    vel,
                    string,
                } if rounds == 1 && end - at.tick <= EARLY => {
                    let note = Note {
                        id,
                        start: at.tick,
                        len: 1,
                        key,
                        vel,
                        string,
                        bends: vec![],
                        expr: vec![],
                    };
                    take.begin_early(preview, note);
                    return vec![];
                }
                PerfEvent::On { .. } => {}
                _ => {
                    let ended = take.hear_before(preview, at.tick, ev);
                    return ended.map_or(vec![], |note| self.add_late(at.lap, track, note));
                }
            }
        }
        let cmds = self.heard_from(HOST, track, at, (true, true), ev);
        if matches!(ev, PerfEvent::Off { .. }) {
            self.memory.forget(&HashSet::from([note]));
        }
        cmds
    }

    /// One of the player's own notes, for a pass that is over.
    fn add_late(&mut self, lap: i64, track: TrackId, note: Note) -> Vec<EngineCmd> {
        let Ok(lap) = u32::try_from(lap) else {
            return vec![];
        };
        self.memory.forget(&HashSet::from([note.id]));
        let notes = vec![note];
        self.keep_late(lap, Late::Add(Part { track, notes }))
    }

    /// Notes played a hair before recording began, and still sounding, are part of the take. `tick` is
    /// where the player was at `time`, so many passes ago.
    fn adopt_early_notes(&mut self, time: f64, tick: f64, rounds: i64) {
        let (Some(take), Some(preview)) = (&mut self.take, &mut self.view.recording) else {
            return;
        };
        if !std::mem::take(&mut take.fresh) {
            return;
        }
        let tempo = self.view.project.tempo;
        // The preview has gone on to the next pass already.
        let start = match rounds {
            0 => preview.start,
            _ => self.guests.start(),
        };
        let mut early = vec![];
        for heard in self.memory.held() {
            let before = start as f64 - (tick - secs_to_ticks(time - heard.on, tempo));
            if before > 0.0 && before <= EARLY as f64 {
                let mut note = heard.note(start, time, tempo);
                let before = before.round() as Tick;
                note.len = (note.len - before).max(1);
                curve::cut_start(&mut note.bends, before);
                curve::cut_start(&mut note.expr, before);
                early.push(note);
            }
        }
        let lap = self.guests.place(tick, rounds).lap;
        for note in early {
            self.memory.claim(note.id);
            match rounds {
                0 => take.add(preview, note),
                _ => self.guests.add_held(HOST, preview.track, lap, note),
            }
        }
    }

    pub(crate) fn cycle_wrapped(&mut self) -> Vec<EngineCmd> {
        let cycle = self.view.project.cycle;
        let (Some(take), Some(preview)) = (&mut self.take, &mut self.view.recording) else {
            return vec![];
        };
        let (notes, held) = take.wrap(preview, cycle);
        let track = preview.track;
        self.transport.went_round(cycle.start);
        let closing = self.guests_wrap(cycle, Part { track, notes });
        self.keep_pass(closing, &held)
    }

    pub(crate) fn recording_stopped(&mut self, tick: Tick) -> Vec<EngineCmd> {
        self.transport.recording_stopped();
        let (Some(mut take), Some(mut preview)) = (self.take.take(), self.view.recording.take())
        else {
            return vec![];
        };
        let track = preview.track;
        let (exact, rounds) = self.guests.rounds_ago(&self.view.project, tick as f64);
        let at = self.guests.place(exact, rounds);
        let (mut cmds, mut end) = (vec![], at.tick);
        if rounds > 0 {
            // The engine had begun another pass, but the player had not heard that yet.
            for note in take.end_before(&mut preview, at.tick) {
                cmds.extend(self.add_late(at.lap, track, note));
            }
            for note in self.guests.late_of(HOST) {
                let off = PerfEvent::Off { note };
                cmds.extend(self.heard_from(HOST, track, at, (true, true), off));
            }
            end = preview.start;
        }
        let notes = take.finish(&mut preview, end);
        let closing = self.guests_stop(end, Part { track, notes });
        cmds.extend(self.keep_pass(closing, &[]));
        cmds
    }

    /// The guitar moves to another track in the middle of a take: what was played stays here.
    pub(crate) fn hand_over_take(&mut self, to: TrackId) -> Vec<EngineCmd> {
        let now = self.transport.tick();
        let (Some(take), Some(preview)) = (&mut self.take, &mut self.view.recording) else {
            return vec![];
        };
        let latest = preview
            .notes
            .iter()
            .map(|n| n.start + n.len)
            .max()
            .unwrap_or(0);
        let notes = take.finish(preview, now.max(latest));
        let track = std::mem::replace(&mut preview.track, to);
        let heard = ids_of(&notes);
        let pass = self.guests.open_lap();
        let (cmds, _) = self.add_performance(vec![Part { track, notes }], TAKE, pass);
        self.memory.forget(&heard);
        cmds
    }

    /// Write what everybody played in a pass into the song, as one step to undo. The player still holds
    /// the notes `held`, as far as we have heard.
    fn keep_pass(&mut self, closing: Option<Closing>, held: &[NoteId]) -> Vec<EngineCmd> {
        let Some(mut closing) = closing else {
            return vec![];
        };
        let parts = std::mem::take(&mut closing.parts);
        let heard = parts.first().map(|own| ids_of(&own.notes));
        let heard = heard.unwrap_or_default();
        let first = self.view.project.next_id;
        let guests = first + heard.len() as u32;
        let mut own = vec![];
        if let Some(part) = parts.first() {
            let notes = (first..).zip(&part.notes);
            let notes = notes.filter(|(_, note)| held.contains(&note.id));
            own.extend(notes.map(|(id, note)| (id, part.track, note.clone())));
        }
        let (cmds, kept) = self.add_performance(parts, TAKE, Some(closing.lap));
        self.guests_written(&closing, guests, kept);
        if kept {
            self.guests.watch(HOST, closing.lap, own);
        }
        self.memory.forget(&heard);
        cmds
    }

    /// Write played notes into the song. The second value tells whether there were any.
    pub(crate) fn add_performance(
        &mut self,
        parts: Vec<Part>,
        label: &str,
        lap: Option<Lap>,
    ) -> (Vec<EngineCmd>, bool) {
        let p = &mut self.view.project;
        let lands = |part: &Part| {
            let there = p.tracks.iter().any(|t| t.id == part.track);
            there && part.notes.iter().any(|n| n.start < last_start(p))
        };
        if !parts.iter().any(lands) {
            return (vec![], false);
        }
        let first = p.next_id;
        if write(p, parts, &[]) {
            self.view.notice = Some("The new notes replaced a muted region.".into());
        }
        let ids = first..p.next_id;
        let pass = lap.map(|lap| Pass {
            lap,
            ids: vec![ids],
        });
        (self.commit(label, None, pass), true)
    }

    /// Undo while recording: take back the last pass, or start the first one over.
    pub(crate) fn undo_pass(&mut self, recording: u32) -> Vec<EngineCmd> {
        match self.history.last_pass(recording) {
            Some((_, true)) => self.undo(),
            Some((pass, false)) => {
                // Something else was changed since, a macro for example. Leave that alone.
                let pass = pass.clone();
                for track in &mut self.view.project.tracks {
                    for region in &mut track.regions {
                        region.notes.retain(|n| !pass.has(n.id));
                    }
                    track
                        .regions
                        .retain(|r| !r.notes.is_empty() || !pass.has(r.id));
                }
                self.history.forget_pass(&pass.ids);
                self.commit("Remove take", None, None)
            }
            None => {
                if let (Some(take), Some(preview)) = (&mut self.take, &mut self.view.recording) {
                    take.discard(preview);
                    self.guests.discard();
                    self.memory.release_takes();
                }
                vec![]
            }
        }
    }

    /// The remote's plucks are commands, not music.
    pub(crate) fn drop_remote_plucks(&mut self) {
        let input = &self.view.input;
        // The remote lives high up the neck; anything lower was played just before it.
        let lowest = input.tuning[5] as i32 + input.transpose as i32 + 12;
        let plucks = self.memory.forget_plucks(lowest, PLUCKS);
        if let (Some(take), Some(preview)) = (&mut self.take, &mut self.view.recording) {
            take.remove(preview, &plucks);
            self.guests.drop_late(HOST, &plucks);
        }
    }

    pub(crate) fn capture(&mut self) -> Vec<EngineCmd> {
        let Some(track) = self.view.armed else {
            self.view.notice = Some("Add a track first, then capture onto it.".into());
            return vec![];
        };
        if !self.memory.has_news() {
            let text = if self.take.is_some() {
                "Already recording. Your take is kept when you finish."
            } else {
                "Nothing to capture yet. Play something first."
            };
            self.view.notice = Some(text.into());
            return vec![];
        }
        let p = &self.view.project;
        let bar = p.time_sig.bar_ticks();
        let tick = self.transport.tick();
        let here = Place {
            tick: self.transport.rolling().then_some(tick),
            run: self.transport.run(),
            in_take: false,
        };
        let notes = self.memory.take_phrase(p, here, bar_floor(tick, bar));
        let first = notes.iter().map(|n| n.start).min().unwrap_or(0);
        let count = notes.len();
        let (cmds, _) = self.add_performance(vec![Part { track, notes }], "Capture", None);
        if self.view.notice.is_none() {
            let noun = if count == 1 { "note" } else { "notes" };
            self.view.notice = Some(format!(
                "Captured {count} {noun} at bar {}.",
                first / bar + 1
            ));
        }
        cmds
    }
}

fn ids_of(notes: &[Note]) -> HashSet<NoteId> {
    notes.iter().map(|n| n.id).collect()
}
