//! What the player played recently, whether or not it was recorded: the source of Capture.

use crate::{
    curve::{self, BEND_REST, EXPR_REST},
    regions::bar_ceil,
};
use rh_model::*;
use std::collections::{HashSet, VecDeque};

/// How long playing is remembered, in seconds.
const HORIZON: f64 = 300.0;
const MAX_NOTES: usize = 8_000;
const MAX_POINTS: usize = 400_000;
/// A silence this long separates two phrases.
const PAUSE: f64 = 3.0;
/// A note whose end never came is taken to have died away after this.
const LOST: f64 = 8.0;
/// Notes this close before the loop point were meant for the first beat, about 85 ms at 86 bpm.
pub const EARLY: Tick = PPQ / 8;
/// Notes this close together are one strum.
const STRUM: Tick = 90;

/// One note, timed in seconds. Its bends and envelope are timed in milliseconds.
pub struct Heard {
    pub id: NoteId,
    pub on: f64,
    off: Option<f64>,
    key: u8,
    vel: u8,
    string: u8,
    /// Where the playhead was, if it was moving.
    tick: Option<Tick>,
    /// Changes whenever the playhead starts, stops or jumps.
    run: u32,
    /// Belongs to a recording and will end up in the song anyway.
    in_take: bool,
    bends: Vec<Point>,
    expr: Vec<Point>,
}

impl Heard {
    pub fn held(&self) -> bool {
        self.off.is_none()
    }

    /// The note so far, at the project's tempo.
    pub fn note(&self, start: Tick, now: f64, tempo: f32) -> Note {
        let ticks = |secs: f64| secs_to_ticks(secs, tempo).round() as Tick;
        let line = |points: &[Point]| {
            let mut line: Vec<Point> = vec![];
            for p in points {
                let p = Point {
                    at: ticks(p.at as f64 / 1000.0),
                    value: p.value,
                };
                match line.last_mut() {
                    Some(last) if last.at >= p.at => last.value = p.value,
                    _ => line.push(p),
                }
            }
            line
        };
        Note {
            id: self.id,
            start,
            len: ticks(self.off.unwrap_or(now) - self.on).max(1),
            key: self.key,
            vel: self.vel,
            string: self.string,
            bends: line(&self.bends),
            expr: line(&self.expr),
        }
    }
}

/// Where the playhead is while a note is played.
#[derive(Clone, Copy)]
pub struct Place {
    pub tick: Option<Tick>,
    pub run: u32,
    pub in_take: bool,
}

#[derive(Default)]
pub struct Memory {
    notes: VecDeque<Heard>,
    points: usize,
    now: f64,
}

impl Memory {
    pub fn hear(&mut self, time: f64, place: Place, ev: PerfEvent) {
        if !time.is_finite() {
            return;
        }
        if time < self.now - 1.0 {
            // A new engine has a new clock.
            *self = Self::default();
        }
        self.now = self.now.max(time);
        match ev {
            PerfEvent::On {
                note,
                key,
                vel,
                string,
            } => {
                self.end(note, time);
                self.notes.push_back(Heard {
                    id: note,
                    on: time,
                    off: None,
                    key,
                    vel,
                    string,
                    tick: place.tick,
                    run: place.run,
                    in_take: place.in_take,
                    bends: vec![],
                    expr: vec![],
                });
                self.forget_old();
            }
            PerfEvent::Off { note } => self.end(note, time),
            PerfEvent::Bend { note, semis } => self.draw(note, time, |n, ms| {
                curve::extend(&mut n.bends, ms, semis, BEND_REST)
            }),
            PerfEvent::Expr { note, value } => self.draw(note, time, |n, ms| {
                curve::extend(&mut n.expr, ms, value, EXPR_REST)
            }),
        }
    }

    fn sounding(&mut self, id: NoteId) -> Option<&mut Heard> {
        self.notes.iter_mut().rev().find(|n| n.id == id && n.held())
    }

    fn end(&mut self, id: NoteId, time: f64) {
        if let Some(note) = self.sounding(id) {
            note.off = Some(time);
        }
    }

    fn draw(&mut self, id: NoteId, time: f64, add: impl FnOnce(&mut Heard, Tick)) {
        let Some(note) = self.sounding(id) else {
            return;
        };
        let before = note.bends.len() + note.expr.len();
        add(note, ((time - note.on) * 1000.0) as Tick);
        self.points += note.bends.len() + note.expr.len() - before;
        self.forget_old();
    }

    fn forget_old(&mut self) {
        while self.notes.len() > 1
            && (self.notes.len() > MAX_NOTES
                || self.points > MAX_POINTS
                || self.notes[0].on < self.now - HORIZON)
        {
            self.notes.pop_front();
            if self.points > MAX_POINTS {
                self.count_points();
            }
        }
    }

    fn count_points(&mut self) {
        self.points = self
            .notes
            .iter()
            .map(|n| n.bends.len() + n.expr.len())
            .sum();
    }

    pub fn held(&self) -> impl Iterator<Item = &Heard> {
        self.notes.iter().filter(|n| n.held())
    }

    /// Is there anything that is not in the song or about to be?
    pub fn has_news(&self) -> bool {
        self.notes.iter().rev().any(|n| !n.in_take)
    }

    pub fn claim(&mut self, id: NoteId) {
        if let Some(note) = self.notes.iter_mut().rev().find(|n| n.id == id) {
            note.in_take = true;
        }
    }

    /// These notes have become part of the song.
    pub fn forget(&mut self, ids: &HashSet<NoteId>) {
        self.notes.retain(|n| !ids.contains(&n.id));
        self.count_points();
    }

    /// The take was thrown away; its notes can still be captured.
    pub fn release_takes(&mut self) {
        self.notes.iter_mut().for_each(|n| n.in_take = false);
    }

    /// The song has moved under what was played along with it. It can still be captured, like something that was
    /// played freely.
    pub fn forget_places(&mut self) {
        self.notes.iter_mut().for_each(|n| n.tick = None);
    }

    /// Remove the plucks that worked the fret remote: the last fret played on the low E, if it is
    /// not below `lowest`, as often as it was played within so many seconds.
    pub fn forget_plucks(&mut self, lowest: i32, within: f64) -> Vec<NoteId> {
        let since = self.now - within;
        let on_low_e = |n: &&Heard| n.string == 6 && n.on >= since;
        let last = self.notes.iter().rev().find(on_low_e).map(|n| n.key);
        let Some(key) = last.filter(|key| *key as i32 >= lowest) else {
            return vec![];
        };
        let is_pluck = |n: &Heard| n.string == 6 && n.key == key && n.on >= since;
        let ids: Vec<_> = self
            .notes
            .iter()
            .filter(|n| is_pluck(n))
            .map(|n| n.id)
            .collect();
        self.notes.retain(|n| !is_pluck(n));
        self.count_points();
        ids
    }

    /// Take out the last phrase, with absolute starts, and forget everything before it.
    ///
    /// A phrase played along with the song stays where it was played. One played freely goes to
    /// `bar_start`, positioned so that its first strong note falls on a bar line. `here` is where
    /// the playhead is now.
    pub fn take_phrase(&mut self, p: &Project, here: Place, bar_start: Tick) -> Vec<Note> {
        let phrase = self.last_phrase();
        let notes = match phrase.first() {
            None => vec![],
            Some(first) if first.tick.is_some() => self.as_played(&phrase, p, here),
            Some(_) => self.bar_onwards(&phrase, p, bar_start),
        };
        self.notes.retain(|n| n.in_take);
        self.count_points();
        notes
    }

    fn last_phrase(&self) -> Vec<&Heard> {
        let mut phrase: Vec<&Heard> = vec![];
        let mut silent_from = f64::MIN;
        for note in self.notes.iter().filter(|n| !n.in_take) {
            let new_run = phrase.last().is_some_and(|last| last.run != note.run);
            if new_run || note.on - silent_from > PAUSE {
                phrase.clear();
                silent_from = f64::MIN;
            }
            silent_from = silent_from.max(note.off.unwrap_or(self.now.min(note.on + LOST)));
            phrase.push(note);
        }
        phrase
    }

    fn as_played(&self, phrase: &[&Heard], p: &Project, here: Place) -> Vec<Note> {
        let (tempo, cycle) = (p.tempo, p.cycle);
        let cycle_len = cycle.end - cycle.start;
        // Going round a cycle, later passes were played over earlier ones: keep the last time round.
        let lap = if cycle.on {
            ticks_to_secs(cycle_len as f64, tempo)
        } else {
            f64::INFINITY
        };
        let newest = phrase.last().map_or(0.0, |n| n.on);
        phrase
            .iter()
            .filter(|n| newest - n.on < lap)
            .map(|n| {
                let mut note = n.note(n.tick.unwrap_or(0), self.now, tempo);
                match here.tick {
                    _ if !n.held() => {}
                    Some(tick) if here.run == n.run => {
                        let wrapped = cycle.on && tick < note.start;
                        let tick = if wrapped { tick + cycle_len } else { tick };
                        note.len = note.len.max(tick - note.start);
                    }
                    _ => ring_out(&mut note, p.time_sig),
                }
                stay_in_cycle(&mut note, cycle);
                note
            })
            .collect()
    }

    fn bar_onwards(&self, phrase: &[&Heard], p: &Project, bar_start: Tick) -> Vec<Note> {
        let ticks = |secs: f64| secs_to_ticks(secs, p.tempo).round() as Tick;
        let first = phrase[0].on;
        let loudest = phrase.iter().map(|n| n.vel).max().unwrap_or(0) as f32;
        let strong = phrase
            .iter()
            .find(|n| n.vel as f32 >= loudest * 0.6)
            .map_or(first, |n| n.on);
        let pickup = ticks(strong - first);
        let bar = p.time_sig.bar_ticks();
        let is_pickup = pickup > STRUM && pickup <= bar;
        let shift = if is_pickup {
            bar_ceil(pickup, bar) - pickup
        } else {
            0
        };
        phrase
            .iter()
            .map(|n| {
                let start = bar_start + shift + ticks(n.on - first);
                let mut note = n.note(start, self.now, p.tempo);
                if n.held() {
                    ring_out(&mut note, p.time_sig);
                }
                note
            })
            .collect()
    }
}

/// Nobody tells the time while the song is stopped, so how long a note has been ringing since the
/// last event is unknown. Let it ring to the bar line, or through the next bar if it leads into it.
fn ring_out(note: &mut Note, sig: TimeSig) {
    let at_least = note.start + note.len.max(PPQ / 3);
    note.len = bar_ceil(at_least, sig.bar_ticks()) - note.start;
}

/// The cycle end is a wall. A note held across it either ends there or, if it only just came
/// before, was an early first beat.
pub fn stay_in_cycle(note: &mut Note, cycle: Cycle) {
    if !cycle.on || note.start >= cycle.end || note.start + note.len <= cycle.end {
        return;
    }
    let left = cycle.end - note.start;
    if left <= EARLY {
        note.start = cycle.start;
        note.len -= left;
        curve::cut_start(&mut note.bends, left);
        curve::cut_start(&mut note.expr, left);
    } else {
        note.len = left;
    }
}
