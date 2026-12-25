//! Recording the other people in a live session, each into their own track. See `docs/develop/live-session-protocol.md`.
//!
//! A guest's note says where in the song its player heard it, and arrives a moment later. By then the
//! cycle may have gone round, or the recording may be over. So every note is first given its pass:
//!
//! ```text
//! on, bends, off --locate--> pass that is open now  --wrap, stop--> into the song with the host's own
//!                      \---> pass that is over      --------------> into the song at once, as a part of
//!                                                                   the undo step of that pass
//! ```
//!
//! A note still held when its pass ends goes into the song up to there. If it turns out that its
//! player let go earlier, and that the news of it was slow, it is shortened afterwards.
//!
//! The engine decides whether a note belongs to a recording at all; only it has a clock.
//!
//! The player at this computer has a take of their own, see `take.rs`. But they too hear the song later
//! than it is made, so for a moment after the cycle went round they still play in the pass before. What
//! they do then takes the same way, as player [`HOST`].

use crate::{
    curve::{self, BEND_REST, EXPR_REST},
    history::Lap,
    memory::EARLY,
    record::Part,
    Session,
};
use rh_model::*;
use std::collections::VecDeque;

/// More than fifteen people play in the longest pass anybody would record in one go.
const MAX_NOTES: usize = 20_000;
/// Bends and envelope of one note.
const MAX_POINTS: usize = 10_000;
/// Passes remembered for late notes. None is ever this late.
const MAX_LAPS: usize = 64;
/// The computers never agree exactly on where the song is. A place up to this far ahead of the
/// playhead is not from the last time round. The same as in the engine.
const AHEAD_SECS: f64 = 0.5;
/// The player at this computer. Guests are numbered from 1.
pub const HOST: u8 = 0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Still held.
    Held,
    /// Let go of; goes into the song when the pass ends.
    Done,
    /// In the song under this id, up to the end of the pass, while its player may still hold it.
    /// `news` has been heard of it since.
    Written { id: NoteId, news: bool },
}

struct GuestNote {
    player: u8,
    /// That player's own number for it.
    id: NoteId,
    track: TrackId,
    lap: u32,
    /// Its start is absolute.
    note: Note,
    state: State,
}

/// The recording going on, or the last one.
#[derive(Default)]
pub struct Guests {
    /// Passes are counted from 0.
    now: Option<Lap>,
    start: Tick,
    /// Where it ended, once it has.
    end: Option<Tick>,
    /// Start and end of the cycle when it last went round.
    round: (Tick, Tick),
    /// Since then the player at this computer has done nothing that they heard after it.
    just_wrapped: bool,
    notes: Vec<GuestNote>,
    /// Passes that went into the song, whether or not they are still there.
    kept: VecDeque<u32>,
}

/// Where in the recording something was heard. Passes before the first one count too.
#[derive(Clone, Copy)]
pub struct Heard {
    pub lap: i64,
    pub tick: Tick,
}

/// What a note that arrives after the end of its pass does to the song.
pub enum Late {
    Add(Part),
    /// A note that is in the song already, `was` long, has turned out like this.
    Mend {
        id: NoteId,
        was: Tick,
        note: Note,
    },
}

impl Guests {
    pub fn begin(&mut self, recording: u32, start: Tick) {
        *self = Self {
            now: Some(Lap { recording, lap: 0 }),
            start,
            ..Self::default()
        };
    }

    /// Another song, or nothing left to record onto.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    fn lap(&self) -> i64 {
        self.now.map_or(0, |now| now.lap as i64)
    }

    /// The pass that is open now.
    pub fn open_lap(&self) -> Option<Lap> {
        self.now.filter(|_| self.end.is_none())
    }

    /// Has anybody played in the pass that is open?
    pub fn have_played(&self) -> bool {
        let lap = self.lap();
        self.end.is_none() && self.notes.iter().any(|n| n.lap as i64 == lap)
    }

    /// Start the open pass over.
    pub fn discard(&mut self) {
        let lap = self.lap();
        self.notes.retain(|n| (n.lap as i64) < lap);
    }

    /// `here` is where the playhead is; `round` the start and length of the cycle, if the song is
    /// going round.
    fn locate(&self, tick: f64, here: f64, round: Option<(Tick, Tick)>, tempo: f32) -> Heard {
        let now = self.lap();
        let lap = match (self.end, round) {
            (Some(end), _) => now - i64::from(tick > end as f64 && now > 0),
            (None, Some((start, len))) if tick >= start as f64 && here >= start as f64 => {
                let len = len as f64;
                let ahead = secs_to_ticks(AHEAD_SECS, tempo).min(len / 4.0);
                if (here - tick).rem_euclid(len) > len - ahead {
                    now + i64::from(tick < here)
                } else {
                    now - i64::from(tick > here)
                }
            }
            _ => now,
        };
        // Rounding must not carry anything past the end of the cycle.
        let last = round.map(|(start, len)| start + len - 1);
        let last = last.filter(|last| tick < (last + 1) as f64);
        Heard {
            lap,
            tick: (tick.round() as Tick).min(last.unwrap_or(Tick::MAX)),
        }
    }

    /// The position of something that the player at this computer did, and how many passes ago that was.
    /// The engine counts a place on past the end of the cycle, by a whole round for every time that the
    /// song has gone round since it was heard.
    pub fn rounds_ago(&mut self, p: &Project, tick: f64) -> (f64, i64) {
        let (start, end) = self.round;
        let len = (end - start).max(p.time_sig.beat_ticks());
        // Once the cycle has been moved or switched off, the song goes on past its old end.
        let same = p.cycle.on && (p.cycle.start, p.cycle.end) == self.round;
        if !self.just_wrapped || !same || tick < (start + len) as f64 {
            self.just_wrapped = false;
            return (tick, 0);
        }
        let rounds = ((tick - start as f64) / len as f64).floor();
        (tick - rounds * len as f64, rounds as i64)
    }

    /// Rounding must not carry anything past the end of the cycle that it was heard in.
    pub fn place(&self, tick: f64, rounds: i64) -> Heard {
        let last = if rounds > 0 {
            self.round.1 - 1
        } else {
            Tick::MAX
        };
        Heard {
            lap: self.lap().saturating_sub(rounds),
            tick: (tick.round() as Tick).min(last),
        }
    }

    pub fn last_loop_point(&self) -> Tick {
        self.round.1
    }

    /// Where the recording began.
    pub fn start(&self) -> Tick {
        self.start
    }

    /// A note that began in a pass before the one that is open, and that its player still holds.
    pub fn add_held(&mut self, player: u8, track: TrackId, lap: i64, note: Note) {
        let Ok(lap) = u32::try_from(lap) else { return };
        self.notes.push(GuestNote {
            player,
            id: note.id,
            track,
            lap,
            note,
            state: State::Held,
        });
    }

    /// Is something still to be heard of this note, although its pass is over?
    pub fn has_late(&self, player: u8, id: NoteId) -> bool {
        self.held_by(player, id).is_some()
    }

    pub fn late_of(&self, player: u8) -> Vec<NoteId> {
        let held = |n: &&GuestNote| n.player == player && n.state != State::Done;
        self.notes.iter().filter(held).map(|n| n.id).collect()
    }

    /// These were commands, not notes.
    pub fn drop_late(&mut self, player: u8, ids: &[NoteId]) {
        let gone = |n: &GuestNote| n.player == player && ids.contains(&n.id);
        self.notes.retain(|n| n.state != State::Held || !gone(n));
    }

    /// Notes of a pass that are in the song up to its end, each with its id there. Their player may turn
    /// out to have let go of them earlier.
    pub fn watch(&mut self, player: u8, lap: Lap, notes: Vec<(NoteId, TrackId, Note)>) {
        for (written, track, note) in notes {
            self.notes.push(GuestNote {
                player,
                id: note.id,
                track,
                lap: lap.lap,
                note,
                state: State::Written {
                    id: written,
                    news: false,
                },
            });
        }
    }

    /// The end of a pass, as far as it is known.
    fn end_of(&self, lap: u32) -> Tick {
        match self.end {
            Some(end) if lap as i64 == self.lap() => end,
            _ => self.round.1,
        }
    }

    fn is_over(&self, lap: u32) -> bool {
        self.end.is_some() || (lap as i64) < self.lap()
    }

    fn held_by(&self, player: u8, id: NoteId) -> Option<usize> {
        let theirs = |n: &GuestNote| n.state != State::Done && n.player == player && n.id == id;
        self.notes.iter().position(theirs)
    }

    fn strike(&mut self, player: u8, track: TrackId, at: Heard, (id, key, vel, string): Key) {
        let mut start = at.tick;
        if at.lap == 0 && start < self.start && self.start - start <= EARLY {
            start = self.start;
        }
        let too_early = at.lap < 0 || (at.lap == 0 && start < self.start);
        let lap = at.lap.max(0) as u32;
        let too_late = self.is_over(lap) && start >= self.end_of(lap);
        if too_early || too_late || self.notes.len() >= MAX_NOTES {
            return;
        }
        let note = Note {
            id: 0,
            start,
            len: 1,
            key,
            vel,
            string,
            bends: vec![],
            expr: vec![],
        };
        self.notes.push(GuestNote {
            player,
            id,
            track,
            lap,
            note,
            state: State::Held,
        });
    }

    /// Something was heard of a held note in a later pass than its own. If it began only just
    /// before the cycle went round, it was the first beat of the next pass, played early.
    fn carry_over(&mut self, index: usize, at: Heard) {
        let (from, to) = self.round;
        let n = &mut self.notes[index];
        let gone = to - n.note.start;
        let next = at.lap == n.lap as i64 + 1;
        if n.state == State::Held && next && (0..=EARLY).contains(&gone) {
            n.lap += 1;
            n.note.start = from;
            curve::cut_start(&mut n.note.bends, gone);
            curve::cut_start(&mut n.note.expr, gone);
        }
    }

    fn shape(&mut self, index: usize, at: Heard, draw: impl FnOnce(&mut Note, Tick)) {
        self.carry_over(index, at);
        let n = &mut self.notes[index];
        let points = n.note.bends.len() + n.note.expr.len();
        if at.lap == n.lap as i64 && points < MAX_POINTS {
            let since = at.tick - n.note.start;
            draw(&mut n.note, since);
            if let State::Written { news, .. } = &mut n.state {
                *news = true;
            }
        }
    }

    /// The player has let go of a note. `known` is false if where they did is not to be believed.
    fn let_go(&mut self, index: usize, at: Heard, known: bool) -> Option<(u32, Late)> {
        self.carry_over(index, at);
        let n = &self.notes[index];
        let (lap, over) = (n.lap, self.is_over(n.lap));
        // In a pass that is open, the end of the cycle will do until the pass ends there.
        let end = if over || self.round.1 > n.note.start {
            self.end_of(lap)
        } else {
            Tick::MAX
        };
        let within = known && at.lap == lap as i64 && at.tick > n.note.start;
        let crossed = at.lap > lap as i64;
        let len = if within {
            at.tick.min(end) - n.note.start
        } else if crossed || over {
            end - n.note.start
        } else {
            1
        };
        let state = n.state;
        if state == State::Held && !over {
            let n = &mut self.notes[index];
            (n.note.len, n.state) = (len.clamp(1, Tick::MAX / 2), State::Done);
            return None;
        }
        let mut n = self.notes.swap_remove(index);
        let was = n.note.len;
        n.note.len = len.max(1);
        let late = match state {
            State::Written { id, news } if news || n.note.len < was => {
                let note = n.note;
                Late::Mend { id, was, note }
            }
            State::Written { .. } => return None,
            _ => Late::Add(Part {
                track: n.track,
                notes: vec![n.note],
            }),
        };
        Some((lap, late))
    }

    /// The open pass ends at `end`. Hands over its notes, one part for each, with the place of
    /// those here whose player still holds them. Report back with [`Guests::written`].
    fn close(&mut self, end: Tick, wraps: bool) -> (Vec<Part>, Vec<Option<usize>>) {
        let lap = self.lap() as u32;
        let (from, to) = self.round;
        // Long over, and nothing more was heard of them.
        self.notes
            .retain(|n| n.lap >= lap || n.state == State::Held);
        let (mut parts, mut held, mut kept) = (vec![], vec![], vec![]);
        for mut n in std::mem::take(&mut self.notes) {
            let mut still_held = n.state == State::Held;
            let mut left = end - n.note.start;
            if n.lap < lap {
                // Held through a whole round, so perhaps it was an early first beat of this one.
                if (0..=EARLY).contains(&(to - n.note.start)) {
                    n.lap = lap;
                    n.note.start = from;
                    left = end - from;
                    (n.note.bends, n.note.expr) = (vec![], vec![]);
                } else {
                    still_held = false;
                    left = to - n.note.start;
                    n.note.len = left;
                }
            }
            let early = wraps && still_held && left <= EARLY;
            if n.lap > lap || early {
                kept.push(n);
                continue;
            }
            if left <= 0 {
                continue;
            }
            n.note.len = if still_held {
                left
            } else {
                n.note.len.min(left)
            };
            let (track, notes) = (n.track, vec![n.note.clone()]);
            parts.push(Part { track, notes });
            held.push(still_held.then_some(kept.len()));
            if still_held {
                kept.push(n);
            }
        }
        self.notes = kept;
        (parts, held)
    }

    /// The parts of [`Guests::close`] are in the song, the first note under id `first`.
    fn written(&mut self, first: NoteId, held: &[Option<usize>]) {
        for (id, index) in (first..).zip(held) {
            if let Some(n) = index.and_then(|i| self.notes.get_mut(i)) {
                n.state = State::Written { id, news: false };
            }
        }
    }

    fn keep(&mut self, lap: u32) {
        self.kept.push_back(lap);
        if self.kept.len() > MAX_LAPS {
            self.kept.pop_front();
        }
    }
}

/// Note, key, velocity and string.
type Key = (NoteId, u8, u8, u8);

/// The open pass with everybody's notes: the host's own first.
pub struct Closing {
    pub parts: Vec<Part>,
    pub lap: Lap,
    held: Vec<Option<usize>>,
}

impl Session {
    pub(crate) fn guest_played(
        &mut self,
        player: u8,
        track: TrackId,
        tick: f64,
        recording: bool,
        ev: PerfEvent,
    ) -> Vec<EngineCmd> {
        if !tick.is_finite() || self.guests.now.is_none() {
            return vec![];
        }
        let p = &self.view.project;
        let (here, round) = (
            self.transport.place(),
            going_round(p, self.transport.place()),
        );
        let tick = tick.clamp(0.0, crate::regions::MAX_TICK as f64);
        let at = self.guests.locate(tick, here, round, p.tempo);
        // Once the recording is over, only what the engine still counts as a part of it.
        let known = recording || self.guests.end.is_none();
        self.heard_from(player, track, at, (recording, known), ev)
    }

    /// Somebody did something at this place of the recording. `recording` says whether a note that begins
    /// there is a part of it, and `known` whether the place is to be believed.
    pub(crate) fn heard_from(
        &mut self,
        player: u8,
        track: TrackId,
        at: Heard,
        (recording, known): (bool, bool),
        ev: PerfEvent,
    ) -> Vec<EngineCmd> {
        let index = self.guests.held_by(player, crate::compile::note_of(&ev));
        let late = match (ev, index) {
            (
                PerfEvent::On {
                    note,
                    key,
                    vel,
                    string,
                },
                index,
            ) => {
                let before = index.and_then(|i| self.guests.let_go(i, at, known));
                if recording {
                    self.guests
                        .strike(player, track, at, (note, key, vel, string));
                }
                before
            }
            (_, None) => None,
            (PerfEvent::Off { .. }, Some(i)) => self.guests.let_go(i, at, known),
            (PerfEvent::Bend { semis, .. }, Some(i)) => {
                if known {
                    self.guests.shape(i, at, |note, since| {
                        curve::extend(&mut note.bends, since, semis, BEND_REST)
                    });
                }
                None
            }
            (PerfEvent::Expr { value, .. }, Some(i)) => {
                if known {
                    self.guests.shape(i, at, |note, since| {
                        curve::extend(&mut note.expr, since, value, EXPR_REST)
                    });
                }
                None
            }
        };
        late.map_or(vec![], |(lap, late)| self.keep_late(lap, late))
    }

    /// Everybody's part of the pass that has just gone round.
    pub(crate) fn guests_wrap(&mut self, cycle: Cycle, host: Part) -> Option<Closing> {
        let lap = self.guests.open_lap()?;
        self.guests.round = (cycle.start, cycle.end);
        self.guests.just_wrapped = true;
        let (guests, held) = self.guests.close(cycle.end, true);
        self.guests.now = Some(Lap {
            lap: lap.lap + 1,
            ..lap
        });
        Some(Closing::new(lap, host, guests, held))
    }

    /// Everybody's part of the last pass, which ended at `end`.
    pub(crate) fn guests_stop(&mut self, end: Tick, host: Part) -> Option<Closing> {
        let lap = self.guests.open_lap()?;
        let (guests, held) = self.guests.close(end, false);
        self.guests.end = Some(end);
        Some(Closing::new(lap, host, guests, held))
    }

    /// Everybody's part is in the song, or there was none. The guests' notes begin with id `first`.
    pub(crate) fn guests_written(&mut self, closing: &Closing, first: NoteId, kept: bool) {
        self.guests.written(first, &closing.held);
        if kept {
            self.guests.keep(closing.lap.lap);
        }
    }

    /// Put a note where it belongs although its pass is over.
    pub(crate) fn keep_late(&mut self, lap: u32, late: Late) -> Vec<EngineCmd> {
        let Some(now) = self.guests.now else {
            return vec![];
        };
        let pass = Lap { lap, ..now };
        if !self.guests.kept.contains(&lap) {
            // Nobody else had played in that pass.
            let Late::Add(part) = late else { return vec![] };
            let (cmds, _) = self.add_performance(vec![part], crate::record::TAKE, Some(pass));
            if self.history.has_pass(pass) {
                self.guests.keep(lap);
            }
            return cmds;
        }
        match late {
            Late::Add(part) => {
                let before = self.history.ids_of(pass);
                self.amend_pass(pass, move |p| {
                    crate::record::write(p, vec![part.clone()], &before);
                })
            }
            Late::Mend { id, was, mut note } => {
                crate::repair::note(&mut note, crate::regions::MAX_TICK);
                curve::thin(&mut note);
                self.amend_pass(pass, move |p| {
                    let regions = p.tracks.iter_mut().flat_map(|t| &mut t.regions);
                    let mut notes = regions.flat_map(|r| &mut r.notes);
                    // Whoever has changed it since knows better.
                    if let Some(n) = notes.find(|n| n.id == id && n.len == was) {
                        n.len = note.len;
                        n.bends.clone_from(&note.bends);
                        n.expr.clone_from(&note.expr);
                    }
                })
            }
        }
    }

    /// Change the song as it has been since a pass, unless that was undone.
    fn amend_pass(&mut self, pass: Lap, change: impl Fn(&mut Project)) -> Vec<EngineCmd> {
        if !self.history.has_pass(pass) {
            return vec![];
        }
        let first = self.view.project.next_id;
        change(&mut self.view.project);
        let ids = first..self.view.project.next_id;
        let project = &self.view.project;
        let before = self.history.amend_pass(pass, project, ids, &|version| {
            // The same ids everywhere, and none that an older version has given away.
            version.next_id = version.next_id.max(first);
            change(version);
        });
        before.map_or(vec![], |before| self.changed_from(before))
    }
}

impl Closing {
    fn new(lap: Lap, host: Part, guests: Vec<Part>, held: Vec<Option<usize>>) -> Self {
        let parts = std::iter::once(host).chain(guests).collect();
        Self { parts, lap, held }
    }
}

/// Start and length of the cycle if a playhead at `here` is on its way to the end of it. As in the
/// engine, a cycle lasts at least a beat.
fn going_round(p: &Project, here: f64) -> Option<(Tick, Tick)> {
    let Cycle { on, start, end } = p.cycle;
    let len = (end - start).max(p.time_sig.beat_ticks());
    (on && here < (start + len) as f64).then_some((start, len))
}
