//! Notes of the other people in a live session. See `docs/develop/live-session-protocol.md`.
//!
//! A guest's note sounds on the track it names, either right away or one cycle later, exactly at
//! the place in the song where its player heard it. Every player numbers their notes as they like,
//! so each one gets a voice of its own here, and whatever follows an `On` goes where that went.
//!
//! What waits for the next round stands in two queues, in the order it comes round: beginnings and
//! ends in `turns`, bends and envelopes in `shapes`. There is always room for the end of a note that
//! has been let in, so none can hang. When the song stops going round, the queues are emptied and
//! the notes from them end.
//!
//! The host's tuner, sustain pedal and `RecordOnFirstNote` are the host's own business and have no
//! say here.

use crate::{core::Core, mixer::TailId};
use rh_dsp::TrackSound;
use rh_guitar::GuitarInput;
use rh_model::*;
use std::collections::VecDeque;

/// Voices of guests are numbered from 1 up to where those of the guitar begin.
const VOICES: NoteId = GuitarInput::FIRST_NOTE_ID - 1;
/// Notes all guests together can hold down. One more ends the oldest.
const MAX_HELD: usize = 256;
/// Notes that can wait for the next round: eight people, eight notes a second, half a minute.
const MAX_WAITING: usize = 2048;
/// Bends and envelopes that can wait. One more or less is hardly noticed.
const MAX_SHAPES: usize = 8192;
/// Two computers never agree exactly on where the song is. A place up to this far ahead of the
/// playhead was heard just now, not a whole round ago.
const AHEAD_SECS: f64 = 0.5;
/// The same key this close together is the same note: the one in the queue has been recorded in the
/// meantime, and the song plays it by itself.
const SAME_NOTE: Tick = PPQ / 8;
/// A note this late still belongs to the recording it was played in.
const LATE_SECS: f64 = 5.0;

/// [`EngineCmd::Guest`], checked.
#[derive(Clone, Copy)]
pub(crate) struct Played {
    pub player: u8,
    pub track: TrackId,
    pub tick: f64,
    pub later: bool,
    pub hearing: Hearing,
    pub ev: PerfEvent,
}

/// A place in the song and which time round. Rounds are counted from when the engine was made.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    round: u64,
    tick: Tick,
}

impl Place {
    /// This place, or the next time round if it comes before `other`.
    fn not_before(self, other: Self) -> Self {
        if self >= other {
            return self;
        }
        let round = other.round + u64::from(self.tick < other.tick);
        Self { round, ..self }
    }
}

#[derive(Clone, Copy)]
struct GuestNote {
    player: u8,
    /// That player's own number for it.
    id: NoteId,
    voice: NoteId,
    track: TrackId,
    /// The track has been given another sound since; this one still plays the note.
    tail: Option<TailId>,
    key: u8,
    vel: u8,
    /// Where in the song it belongs.
    at: Tick,
    /// Only for one that sounds a cycle later: the place of the last thing known about it.
    until: Option<Place>,
    /// It has begun to sound.
    begun: bool,
    /// Its player has not let go of it.
    held: bool,
}

#[derive(Clone, Copy)]
struct Turn {
    place: Place,
    voice: NoteId,
    player: u8,
    track: TrackId,
    begins: bool,
}

#[derive(Clone, Copy)]
enum Shape {
    Bend(f32),
    Expr(f32),
}

impl Shape {
    fn apply(self, sound: &mut TrackSound, voice: NoteId) {
        match self {
            Self::Bend(semis) => sound.bend(voice, semis),
            Self::Expr(value) => sound.expression(voice, value),
        }
    }
}

#[derive(Clone, Copy)]
struct Shaping {
    place: Place,
    voice: NoteId,
    player: u8,
    track: TrackId,
    shape: Shape,
}

/// The stretch recorded last, for notes that were still on their way when it ended.
#[derive(Clone, Copy)]
pub(crate) struct LastTake {
    pub start: Tick,
    pub end: Tick,
    /// The recording has gone round the cycle.
    pub went_round: bool,
    /// Frames since the engine was made, as the host heard them.
    pub ended: f64,
    /// The run of the song it was a part of. `None` while that goes on, without a stop or a jump.
    pub run: Option<LastRun>,
}

/// How a run of the song ended: with a stop or a jump.
#[derive(Clone, Copy)]
pub(crate) struct LastRun {
    /// Where the playhead was.
    pub end: f64,
    /// Start and length of the cycle, if the song was going round.
    pub round: Option<(Tick, Tick)>,
    /// Frames since the engine was made, as the host heard them.
    pub ended: f64,
}

pub(crate) struct Guests {
    /// Sounding or waiting. Never grows past [`MAX_HELD`] and [`MAX_WAITING`] together.
    notes: Vec<GuestNote>,
    /// Never more than two for each waiting note.
    turns: VecDeque<Turn>,
    /// Never grows past [`MAX_SHAPES`].
    shapes: VecDeque<Shaping>,
    round: u64,
    count: u32,
}

/// Keep a queue in order. What comes later goes behind what is at the same place already.
fn insert<T>(queue: &mut VecDeque<T>, item: T, place: impl Fn(&T) -> Place) {
    let at = queue.partition_point(|other| place(other) <= place(&item));
    queue.insert(at, item);
}

impl Guests {
    pub fn new() -> Self {
        Self {
            notes: Vec::with_capacity(MAX_HELD + MAX_WAITING),
            turns: VecDeque::with_capacity(2 * MAX_WAITING),
            shapes: VecDeque::with_capacity(MAX_SHAPES),
            round: 0,
            count: 0,
        }
    }

    /// The song has jumped back to the start of the cycle.
    pub fn next_round(&mut self) {
        self.round += 1;
    }

    /// Forget everything, because every sound has been silenced or replaced.
    pub fn clear(&mut self) {
        self.notes.clear();
        self.turns.clear();
        self.shapes.clear();
    }

    /// Forget what belongs to a track that is gone.
    pub fn forget_track(&mut self, track: TrackId) {
        self.notes.retain(|n| n.track != track);
        self.turns.retain(|t| t.track != track);
        self.shapes.retain(|s| s.track != track);
    }

    /// A track is getting another sound, and the old one becomes this tail. Notes sounding in it
    /// stay with it. Returns whether there are any.
    pub fn leave_with(&mut self, track: TrackId, tail: TailId) -> bool {
        let there = |n: &&mut GuestNote| n.begun && n.track == track && n.tail.is_none();
        let mut any = false;
        for note in self.notes.iter_mut().filter(there) {
            note.tail = Some(tail);
            any = true;
        }
        any
    }

    /// Does anybody hold a note in this replaced sound?
    pub fn hold(&self, tail: Option<TailId>) -> bool {
        self.notes.iter().any(|n| n.begun && n.tail == tail)
    }

    /// Is this note of the song being heard already, from the guest who played it?
    pub fn are_playing(&self, track: TrackId, key: u8, start: Tick) -> bool {
        self.notes.iter().any(|n| {
            let same_key = n.begun && n.track == track && n.key == key;
            same_key && (n.at - start).abs() <= SAME_NOTE
        })
    }

    /// Ticks at which the next waiting note begins or ends, and at which the next one is bent.
    pub fn next(&self) -> (Tick, Tick) {
        let tick = |place: Option<Place>| match place {
            Some(p) if p.round <= self.round => p.tick,
            _ => Tick::MAX,
        };
        let turn = tick(self.turns.front().map(|t| t.place));
        (turn, tick(self.shapes.front().map(|s| s.place)))
    }

    /// The note this player means, if they have not let go of it.
    fn held_by(&self, player: u8, id: NoteId) -> Option<usize> {
        let theirs = |n: &GuestNote| n.held && n.player == player && n.id == id;
        self.notes.iter().position(theirs)
    }

    fn voice(&self, voice: NoteId) -> Option<usize> {
        self.notes.iter().position(|n| n.voice == voice)
    }

    fn waiting_room_is_full(&self) -> bool {
        self.notes.iter().filter(|n| n.until.is_some()).count() >= MAX_WAITING
    }

    /// The note held longest among those that sound right away, if there is no room for another.
    fn one_too_many(&self) -> Option<usize> {
        let held = self.notes.iter().enumerate();
        let held = held.filter(|(_, n)| n.until.is_none());
        let count = held.clone().count();
        let oldest = held.min_by_key(|(_, n)| n.voice).map(|(i, _)| i);
        oldest.filter(|_| count >= MAX_HELD)
    }

    fn new_voice(&mut self) -> NoteId {
        self.count = self.count.wrapping_add(1);
        1 + self.count % VOICES
    }

    /// A note that will never sound after all.
    fn call_off(&mut self, index: usize) {
        let voice = self.notes.swap_remove(index).voice;
        self.turns.retain(|t| t.voice != voice);
    }
}

fn note_of(ev: &PerfEvent) -> NoteId {
    match *ev {
        PerfEvent::On { note, .. }
        | PerfEvent::Off { note }
        | PerfEvent::Bend { note, .. }
        | PerfEvent::Expr { note, .. } => note,
    }
}

impl Core {
    /// Somebody else played. What it sounds like is one thing; the news for the document layer
    /// always carries the place their player heard it at.
    pub fn guest(&mut self, played: Played) {
        // As for the host's own notes: first whatever is due on this very frame.
        self.step();
        let Played {
            player,
            hearing,
            ev,
            ..
        } = played;
        let begins = matches!(ev, PerfEvent::On { .. });
        let there = !begins || self.track(played.track).is_some();
        if begins && there && hearing == Hearing::Now && self.transport.nearly_recording(0.0) {
            self.open_take(self.transport.start);
        }
        if begins && there {
            self.in_company();
        }
        let place = self.place_in_take(&played);
        let tick = place.unwrap_or(played.tick);
        let played = Played { tick, ..played };
        let known = self.guests.held_by(player, note_of(&ev));
        let mut track = known.map_or(played.track, |i| self.guests.notes[i].track);
        match ev {
            PerfEvent::On { .. } => {
                if let Some(i) = known {
                    self.guest_lets_go(i, tick);
                }
                if !there {
                    return;
                }
                track = played.track;
                self.guest_begins(played);
            }
            PerfEvent::Off { .. } => {
                if let Some(i) = known {
                    self.guest_lets_go(i, tick);
                }
            }
            PerfEvent::Bend { semis, .. } => self.guest_shapes(known, tick, Shape::Bend(semis)),
            PerfEvent::Expr { value, .. } => self.guest_shapes(known, tick, Shape::Expr(value)),
        }
        if self.track(track).is_some() {
            self.report_guest(player, track, tick, place.is_some(), ev);
        }
    }

    /// End everything this player is holding, and forget what was to sound later.
    pub fn guest_left(&mut self, player: u8) {
        self.step();
        let tick = self.transport.tick();
        self.guests.turns.retain(|t| t.player != player);
        self.guests.shapes.retain(|s| s.player != player);
        for i in (0..self.guests.notes.len()).rev() {
            if self.guests.notes[i].player == player {
                let note = self.guests.notes.swap_remove(i);
                if note.held {
                    let off = PerfEvent::Off { note: note.id };
                    self.report_guest(player, note.track, tick, self.take_open, off);
                }
                self.end_guest_note(note);
            }
        }
    }

    fn report_guest(
        &mut self,
        player: u8,
        track: TrackId,
        tick: f64,
        recording: bool,
        ev: PerfEvent,
    ) {
        self.events.push(EngineEvent::Guest {
            player,
            track,
            tick,
            recording,
            ev,
        });
    }

    fn guest_begins(&mut self, played: Played) {
        let Played {
            player,
            track,
            tick,
            later,
            hearing,
            ev,
        } = played;
        let later = later && hearing == Hearing::Now;
        let PerfEvent::On {
            note: id, key, vel, ..
        } = ev
        else {
            return;
        };
        let place = later.then(|| self.one_round_later(tick)).flatten();
        if place.is_some() && self.guests.waiting_room_is_full() {
            return;
        }
        let voice = self.guests.new_voice();
        match place {
            Some(place) => {
                let turn = Turn {
                    place,
                    voice,
                    player,
                    track,
                    begins: true,
                };
                insert(&mut self.guests.turns, turn, |t| t.place);
            }
            None => {
                if let Some(i) = self.guests.one_too_many() {
                    let oldest = self.guests.notes.swap_remove(i);
                    self.end_guest_note(oldest);
                }
                if let Some(sound) = self.sound(Some(track)) {
                    sound.note_on(voice, key, vel);
                }
            }
        }
        self.guests.notes.push(GuestNote {
            player,
            id,
            voice,
            track,
            tail: None,
            key,
            vel,
            at: tick.round() as Tick,
            until: place,
            begun: place.is_none(),
            held: true,
        });
    }

    /// Where something belongs that is about a note sounding a cycle later. Never before the last
    /// thing about the same note, whatever order the connection made of them.
    fn after(&self, last: Place, tick: f64) -> Place {
        let place = self.one_round_later(tick).unwrap_or(last);
        place.not_before(last)
    }

    fn guest_lets_go(&mut self, index: usize, tick: f64) {
        let note = self.guests.notes[index];
        let Some(last) = note.until else {
            self.guests.notes.swap_remove(index);
            return self.end_guest_note(note);
        };
        let place = self.after(last, tick);
        let slot = &mut self.guests.notes[index];
        (slot.held, slot.until) = (false, Some(place));
        let turn = Turn {
            place,
            voice: note.voice,
            player: note.player,
            track: note.track,
            begins: false,
        };
        insert(&mut self.guests.turns, turn, |t| t.place);
    }

    fn guest_shapes(&mut self, index: Option<usize>, tick: f64, shape: Shape) {
        let Some(index) = index else { return };
        let note = self.guests.notes[index];
        let Some(last) = note.until else {
            if let Some(sound) = self.guest_sound(&note) {
                shape.apply(sound, note.voice);
            }
            return;
        };
        if self.guests.shapes.len() >= MAX_SHAPES {
            return;
        }
        let place = self.after(last, tick);
        self.guests.notes[index].until = Some(place);
        let shaping = Shaping {
            place,
            voice: note.voice,
            player: note.player,
            track: note.track,
            shape,
        };
        insert(&mut self.guests.shapes, shaping, |s| s.place);
    }

    /// The sound a note began in.
    fn guest_sound(&mut self, note: &GuestNote) -> Option<&mut TrackSound> {
        match note.tail {
            Some(id) => self.tail(id).map(|tail| &mut tail.instrument.sound),
            None => self.sound(Some(note.track)),
        }
    }

    /// The note has been taken off the list.
    fn end_guest_note(&mut self, note: GuestNote) {
        if !note.begun {
            return;
        }
        if let Some(sound) = self.guest_sound(&note) {
            sound.note_off(note.voice);
        }
        self.settle_tail(note.tail);
    }

    // ------------------------------------------------------------ one cycle later

    /// How many ticks ago the playhead was at `tick`, the last time round. Negative for a place
    /// just ahead of it.
    fn ticks_since(&self, tick: f64) -> f64 {
        self.ticks_back(self.transport.tick(), self.transport.round(), tick)
    }

    /// The same for a playhead at `here`, going round this start and length of a cycle.
    fn ticks_back(&self, here: f64, round: Option<(Tick, Tick)>, tick: f64) -> f64 {
        match round {
            Some((start, len)) if tick >= start as f64 && here >= start as f64 => {
                let len = len as f64;
                let ahead = (self.transport.clock.ticks_in(AHEAD_SECS) as f64).min(len / 4.0);
                let late = (here - tick).rem_euclid(len);
                if late > len - ahead {
                    late - len
                } else {
                    late
                }
            }
            _ => here - tick,
        }
    }

    /// Exactly one cycle after a player heard `tick`. If that is over by now, the next time the
    /// song comes by. `None` when it is not going round.
    fn one_round_later(&self, tick: f64) -> Option<Place> {
        let (start, len) = self.transport.round()?;
        let (start, len) = (start as f64, len as f64);
        let here = self.transport.tick();
        // Counted on from here as if there were no jump back.
        let mut to = here + len - self.ticks_since(tick);
        if to < here {
            to += ((here - to) / len).ceil() * len;
        }
        let rounds = ((to - start) / len).floor().max(0.0);
        let last = (start + len) as Tick - 1;
        let place = Place {
            round: self.guests.round + rounds as u64,
            tick: ((to - rounds * len).round() as Tick).min(last),
        };
        Some(place.not_before(self.unplayed()))
    }

    /// The first place the song has not played yet.
    fn unplayed(&self) -> Place {
        Place {
            round: self.guests.round,
            tick: self.transport.from,
        }
    }

    /// Do what is due up to and including tick `due`.
    pub fn run_guests(&mut self, due: Tick) {
        let unplayed = self.unplayed();
        let now = Place {
            tick: due,
            ..unplayed
        };
        while let Some(turn) = self.guests.turns.pop_front_if(|t| t.place <= now) {
            let Some(i) = self.guests.voice(turn.voice) else {
                continue;
            };
            let note = self.guests.notes[i];
            if !turn.begins {
                self.guests.notes.swap_remove(i);
                self.end_guest_note(note);
            } else if turn.place < unplayed || self.song_has(&note, turn.place.tick) {
                // The cycle was moved away from under it, or it has been recorded.
                self.guests.call_off(i);
            } else {
                let slot = &mut self.guests.notes[i];
                (slot.begun, slot.at) = (true, turn.place.tick);
                if let Some(sound) = self.sound(Some(note.track)) {
                    sound.note_on(note.voice, note.key, note.vel);
                }
            }
        }
        while let Some(s) = self.guests.shapes.pop_front_if(|s| s.place <= now) {
            let note = self.guests.voice(s.voice).map(|i| self.guests.notes[i]);
            if let Some(note) = note.filter(|n| n.begun) {
                if let Some(sound) = self.guest_sound(&note) {
                    s.shape.apply(sound, note.voice);
                }
            }
        }
    }

    fn song_has(&self, note: &GuestNote, tick: Tick) -> bool {
        let track = self.tracks.iter().find(|t| t.id == note.track);
        track.is_some_and(|t| {
            let song = &t.player.sequence;
            song.begins_near(note.key, tick, SAME_NOTE)
        })
    }

    /// The song has stopped or jumped, so nothing comes by again the way it was meant to.
    pub fn end_rounds(&mut self) {
        self.guests.turns.clear();
        self.guests.shapes.clear();
        for i in (0..self.guests.notes.len()).rev() {
            if self.guests.notes[i].until.is_some() {
                let note = self.guests.notes.swap_remove(i);
                self.end_guest_note(note);
            }
        }
    }

    /// The cycle has been changed.
    pub fn check_rounds(&mut self) {
        if self.transport.round().is_none() {
            self.end_rounds();
        }
    }

    // ------------------------------------------------------------ recording

    /// Where in a recording this belongs: in the one that is going on, or in the last one if it was
    /// on its way when that ended. `None` when it is part of neither.
    fn place_in_take(&self, played: &Played) -> Option<f64> {
        let stopped = self.transport.state == TransportState::Stopped;
        match played.hearing {
            Hearing::Now if self.take_open => return Some(played.tick),
            // The host has yet to hear that the song has stopped.
            Hearing::Now if stopped => {}
            Hearing::Now if self.transport.rolling() => return self.place_after_take(played.tick),
            // The recording that is open now began after that.
            Hearing::Before if !self.take_open => {}
            _ => return None,
        }
        let take = self.last_take.as_ref()?;
        let run = take.run?;
        if self.secs_since(run.ended) > LATE_SECS {
            return None;
        }
        // Until the news reaches them, people play along with a song that has stopped already. They are
        // heard, but what they play then is no part of the take.
        let back = self.ticks_back(run.end, run.round, played.tick);
        // The song may have played on after the recording had ended.
        let gap = (run.ended - take.ended) / f64::from(self.sample_rate);
        if back <= 0.0 || self.secs(back) <= gap || !take.reaches_back_to(played.tick) {
            return None;
        }
        // Rounding must not carry the last moment past the end.
        let begins = matches!(played.ev, PerfEvent::On { .. });
        let last = take.end - Tick::from(begins);
        Some(if back < 1.0 { last as f64 } else { played.tick })
    }

    /// The recording has ended and the song plays on. Was this played before that?
    fn place_after_take(&self, tick: f64) -> Option<f64> {
        let take = self.last_take.as_ref().filter(|take| take.run.is_none())?;
        let ago = self.secs(self.ticks_since(tick));
        let since = self.secs_since(take.ended);
        (take.reaches_back_to(tick) && (since..=LATE_SECS).contains(&ago)).then_some(tick)
    }

    fn secs(&self, ticks: f64) -> f64 {
        ticks_to_secs(ticks, self.bpm)
    }

    /// `frame` counts from when the engine was made.
    fn secs_since(&self, frame: f64) -> f64 {
        (self.elapsed() as f64 - frame) / f64::from(self.sample_rate)
    }
}

impl LastTake {
    /// A little before the start is close enough: the document layer knows about eager players.
    fn reaches_back_to(&self, tick: f64) -> bool {
        self.went_round || tick >= (self.start - SAME_NOTE) as f64
    }
}
