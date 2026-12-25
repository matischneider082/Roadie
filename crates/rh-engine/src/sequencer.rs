//! Playing back one track's notes.
//!
//! [`Sequence`] is a track's event list, checked and indexed away from the audio thread so that
//! nothing in it can leave a note hanging. [`Player`] walks through it, and copes with jumps, loops
//! and the list being replaced under notes that are still sounding.

use rh_dsp::TrackSound;
use rh_model::{NoteId, PerfEvent, SeqEvent, Tick, PPQ};
use std::collections::HashMap;

/// A note already under way at the playhead is started only if more than this much of it is left.
const WORTH_STARTING: Tick = PPQ / 2;
/// Length given to a note whose end is missing.
const ORPHAN_LEN: Tick = PPQ / 2;
/// When a note is written just behind the playhead, play it late rather than not at all, unless
/// less than this is left.
const WORTH_CATCHING: Tick = PPQ / 16;
/// Latest position accepted, about ten years of music. Keeps arithmetic far from overflow.
pub const MAX_TICK: Tick = 1 << 40;
/// Sequenced notes one track can hold down at once.
const MAX_SOUNDING: usize = 64;
/// Every sequenced note gets a fresh voice id from here up, because one note may still be ringing
/// from the last lap when the next lap plays it again. Live ids lie below.
const FIRST_VOICE: NoteId = 0xC000_0000;

/// Where notes go: a [`TrackSound`], or a notebook in tests.
pub trait NoteSink {
    fn note_on(&mut self, note: NoteId, key: u8, vel: u8);
    fn note_off(&mut self, note: NoteId);
    fn bend(&mut self, note: NoteId, semis: f32);
    fn expression(&mut self, note: NoteId, value: f32);
}

impl NoteSink for TrackSound {
    fn note_on(&mut self, note: NoteId, key: u8, vel: u8) {
        TrackSound::note_on(self, note, key, vel);
    }
    fn note_off(&mut self, note: NoteId) {
        TrackSound::note_off(self, note);
    }
    fn bend(&mut self, note: NoteId, semis: f32) {
        TrackSound::bend(self, note, semis);
    }
    fn expression(&mut self, note: NoteId, value: f32) {
        TrackSound::expression(self, note, value);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    id: NoteId,
    key: u8,
    vel: u8,
    start: Tick,
    end: Tick,
    /// Latest end among this note and all before it, which makes "what is sounding at" a search
    /// instead of a scan.
    reach: Tick,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum StepKind {
    Off,
    On { key: u8, vel: u8 },
    Bend(f32),
    Expr(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    tick: Tick,
    id: NoteId,
    kind: StepKind,
    /// Tick of the first On or Off from here on.
    next_note: Tick,
}

/// One track's events, ready to play: sorted, every note ended, stray events removed.
#[derive(Default)]
pub struct Sequence {
    /// By start.
    spans: Vec<Span>,
    /// By tick; at equal ticks notes end, then begin, then bend.
    steps: Vec<Step>,
}

impl Sequence {
    pub fn new(events: &[SeqEvent]) -> Self {
        let mut events: Vec<SeqEvent> = events.to_vec();
        events
            .iter_mut()
            .for_each(|e| e.tick = e.tick.clamp(0, MAX_TICK));
        events.sort_by_key(|e| (e.tick, rank(&e.ev)));

        let mut spans: Vec<Span> = Vec::new();
        let mut steps: Vec<Step> = Vec::with_capacity(events.len());
        let mut open: HashMap<NoteId, usize> = HashMap::new();
        for SeqEvent { tick, ev } in events {
            let mut step = |id, kind| {
                steps.push(Step {
                    tick,
                    id,
                    kind,
                    next_note: Tick::MAX,
                })
            };
            match ev {
                PerfEvent::On {
                    note: id, key, vel, ..
                } => {
                    let (key, vel) = (key.min(127), vel.clamp(1, 127));
                    if let Some(earlier) = open.insert(id, spans.len()) {
                        let cut: &mut Span = &mut spans[earlier];
                        cut.end = tick.min(cut.start + ORPHAN_LEN);
                    }
                    let end = tick + ORPHAN_LEN;
                    spans.push(Span {
                        id,
                        key,
                        vel,
                        start: tick,
                        end,
                        reach: 0,
                    });
                }
                PerfEvent::Off { note } => {
                    if let Some(i) = open.remove(&note) {
                        spans[i].end = tick;
                    }
                }
                PerfEvent::Bend { note, semis }
                    if semis.is_finite() && open.contains_key(&note) =>
                {
                    step(note, StepKind::Bend(semis.clamp(-48.0, 48.0)));
                }
                PerfEvent::Expr { note, value }
                    if value.is_finite() && open.contains_key(&note) =>
                {
                    step(note, StepKind::Expr(value.clamp(0.0, 1.0)));
                }
                PerfEvent::Bend { .. } | PerfEvent::Expr { .. } => {}
            }
        }

        // Doubled notes at one tick leave an empty one behind.
        spans.retain(|s| s.end > s.start);
        let mut reach = 0;
        for span in &mut spans {
            reach = reach.max(span.end);
            span.reach = reach;
            let on = StepKind::On {
                key: span.key,
                vel: span.vel,
            };
            for (tick, kind) in [(span.start, on), (span.end, StepKind::Off)] {
                steps.push(Step {
                    tick,
                    id: span.id,
                    kind,
                    next_note: Tick::MAX,
                });
            }
        }
        steps.sort_by_key(|s| {
            let rank = match s.kind {
                StepKind::Off => 0,
                StepKind::On { .. } => 1,
                StepKind::Bend(_) | StepKind::Expr(_) => 2,
            };
            (s.tick, rank)
        });
        let mut next_note = Tick::MAX;
        for step in steps.iter_mut().rev() {
            if matches!(step.kind, StepKind::Off | StepKind::On { .. }) {
                next_note = step.tick;
            }
            step.next_note = next_note;
        }
        Self { spans, steps }
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Tick of the last event, 0 when empty.
    pub fn end(&self) -> Tick {
        self.steps.last().map_or(0, |s| s.tick)
    }

    /// Notes that began before `from` and end after it, in order of starting.
    fn under_way(&self, from: Tick) -> impl Iterator<Item = &Span> {
        let first = self.spans.partition_point(|s| s.reach <= from);
        let last = self.spans.partition_point(|s| s.start < from).max(first);
        self.spans[first..last].iter().filter(move |s| s.end > from)
    }

    fn contains(&self, note: &Span) -> bool {
        let first = self.spans.partition_point(|s| s.start < note.start);
        self.spans[first..]
            .iter()
            .take_while(|s| s.start == note.start)
            .any(|s| s.id == note.id && s.key == note.key)
    }

    /// Does this key begin within so many ticks of `tick`?
    pub fn begins_near(&self, key: u8, tick: Tick, within: Tick) -> bool {
        let first = self.spans.partition_point(|s| s.start < tick - within);
        self.spans[first..]
            .iter()
            .take_while(|s| s.start <= tick + within)
            .any(|s| s.key == key)
    }

    /// Bend and expression a note has reached just before step `cursor`.
    fn shape_at(&self, id: NoteId, cursor: usize) -> (f32, f32) {
        let (mut bend, mut expr) = (None, None);
        for step in self.steps[..cursor].iter().rev().filter(|s| s.id == id) {
            match step.kind {
                StepKind::Bend(v) => bend = bend.or(Some(v)),
                StepKind::Expr(v) => expr = expr.or(Some(v)),
                StepKind::On { .. } | StepKind::Off => break,
            }
            if bend.is_some() && expr.is_some() {
                break;
            }
        }
        (bend.unwrap_or(0.0), expr.unwrap_or(1.0))
    }
}

fn rank(ev: &PerfEvent) -> u8 {
    match ev {
        PerfEvent::Off { .. } => 0,
        PerfEvent::On { .. } => 1,
        PerfEvent::Bend { .. } | PerfEvent::Expr { .. } => 2,
    }
}

#[derive(Clone, Copy)]
struct Sounding {
    id: NoteId,
    key: u8,
    voice: NoteId,
}

/// Notes of a song that go on in a sound whose track already plays with another.
#[derive(Default)]
pub struct CarriedNotes {
    /// Voice, and the tick it ends at.
    notes: [(NoteId, Tick); Self::MOST],
    len: usize,
}

impl CarriedNotes {
    /// More than anyone holds down on one track.
    const MOST: usize = 24;

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// False when there is no room.
    fn add(&mut self, voice: NoteId, end: Tick) -> bool {
        let slot = self.notes.get_mut(self.len);
        slot.map(|slot| *slot = (voice, end))
            .map(|()| self.len += 1)
            .is_some()
    }

    /// End the notes that are over at tick `due`.
    pub fn run(&mut self, due: Tick, sink: &mut impl NoteSink) {
        let mut i = 0;
        while i < self.len {
            let (voice, end) = self.notes[i];
            if end <= due {
                sink.note_off(voice);
                self.len -= 1;
                self.notes[i] = self.notes[self.len];
            } else {
                i += 1;
            }
        }
    }
}

/// A position in a [`Sequence`] and the notes it is holding down.
pub struct Player {
    pub sequence: Box<Sequence>,
    cursor: usize,
    /// Never grows past the capacity it was made with.
    sounding: Vec<Sounding>,
    next_voice: NoteId,
}

impl Player {
    /// Allocates; call off the audio thread.
    pub fn new(sequence: Box<Sequence>) -> Self {
        Self {
            sequence,
            cursor: 0,
            sounding: Vec::with_capacity(MAX_SOUNDING),
            next_voice: FIRST_VOICE,
        }
    }

    /// Tick of the next note start or end.
    pub fn next_note(&self) -> Tick {
        self.sequence
            .steps
            .get(self.cursor)
            .map_or(Tick::MAX, |s| s.next_note)
    }

    /// Tick of the next event of any kind.
    pub fn next_step(&self) -> Tick {
        self.sequence
            .steps
            .get(self.cursor)
            .map_or(Tick::MAX, |s| s.tick)
    }

    /// Play everything up to and including tick `due`.
    pub fn run(&mut self, due: Tick, sink: &mut impl NoteSink) {
        while let Some(&step) = self.sequence.steps.get(self.cursor) {
            if step.tick > due {
                break;
            }
            self.cursor += 1;
            match step.kind {
                StepKind::On { key, vel } => {
                    self.start(step.id, key, vel, sink);
                }
                StepKind::Off => {
                    if let Some(i) = self.sounding.iter().position(|s| s.id == step.id) {
                        sink.note_off(self.sounding.remove(i).voice);
                    }
                }
                StepKind::Bend(semis) => {
                    if let Some(voice) = self.voice_of(step.id) {
                        sink.bend(voice, semis);
                    }
                }
                StepKind::Expr(value) => {
                    if let Some(voice) = self.voice_of(step.id) {
                        sink.expression(voice, value);
                    }
                }
            }
        }
    }

    /// Continue from tick `from`, which has not been played. Long notes already under way there
    /// are picked up with the bend they have reached.
    pub fn locate(&mut self, from: Tick, sink: &mut impl NoteSink) {
        self.release(sink);
        self.cursor = self.sequence.steps.partition_point(|s| s.tick < from);
        self.pick_up(from, None, 0, &|_, _| false, sink);
    }

    /// End every note this player holds down.
    pub fn release(&mut self, sink: &mut impl NoteSink) {
        for s in self.sounding.drain(..) {
            sink.note_off(s.voice);
        }
    }

    /// Forget held notes whose sound has been silenced or replaced.
    pub fn forget(&mut self) {
        self.sounding.clear();
    }

    /// Leave the notes held down to the sound that is playing them, which gets replaced under this
    /// player. They are not played again; the next ones go to the new sound.
    pub fn hand_over(&mut self, from: Tick, sink: &mut impl NoteSink) -> CarriedNotes {
        let mut carried = CarriedNotes::default();
        for s in self.sounding.drain(..) {
            let span = self.sequence.under_way(from).find(|n| n.id == s.id);
            if !span.is_some_and(|n| carried.add(s.voice, n.end)) {
                sink.note_off(s.voice);
            }
        }
        carried
    }

    /// Swap in a new sequence; `new` receives the old one. `playing` is the first unplayed tick
    /// and how far back a note may have begun and still be caught, or `None` when stopped.
    ///
    /// Notes that exist in both and are sounding carry on untouched, notes that are gone or have
    /// changed key end, and notes that now cross the playhead begin. Unless `heard` says of a key and
    /// its start that it sounds already, from somebody who is playing it.
    pub fn replace(
        &mut self,
        new: &mut Box<Sequence>,
        playing: Option<(Tick, Tick)>,
        heard: &dyn Fn(u8, Tick) -> bool,
        sink: &mut impl NoteSink,
    ) {
        std::mem::swap(&mut self.sequence, new);
        let Some((from, grace)) = playing else { return };
        self.cursor = self.sequence.steps.partition_point(|s| s.tick < from);
        let (sequence, cursor) = (&self.sequence, self.cursor);
        self.sounding.retain(|s| {
            let kept = sequence
                .under_way(from)
                .any(|n| n.id == s.id && n.key == s.key);
            if kept {
                let (bend, expr) = sequence.shape_at(s.id, cursor);
                sink.bend(s.voice, bend);
                sink.expression(s.voice, expr);
            } else {
                sink.note_off(s.voice);
            }
            kept
        });
        self.pick_up(from, Some(new), grace, heard, sink);
    }

    /// Start notes that are under way at `from` and not sounding. Those that `old` already had at
    /// the same place have had their turn.
    fn pick_up(
        &mut self,
        from: Tick,
        old: Option<&Sequence>,
        grace: Tick,
        heard: &dyn Fn(u8, Tick) -> bool,
        sink: &mut impl NoteSink,
    ) {
        // Walk by index, because starting a note needs all of `self`.
        let first = self.sequence.spans.partition_point(|s| s.reach <= from);
        for i in first..self.sequence.spans.len() {
            let span = self.sequence.spans[i];
            if span.start >= from {
                break;
            }
            let left = span.end - from;
            let worth_it =
                left > WORTH_STARTING || (from - span.start <= grace && left >= WORTH_CATCHING);
            let sounding = self.voice_of(span.id).is_some();
            let had_its_turn =
                old.is_some_and(|o| o.contains(&span)) || heard(span.key, span.start);
            if worth_it && !sounding && !had_its_turn {
                let (bend, expr) = self.sequence.shape_at(span.id, self.cursor);
                let voice = self.start(span.id, span.key, span.vel, sink);
                sink.bend(voice, bend);
                sink.expression(voice, expr);
            }
        }
    }

    fn voice_of(&self, id: NoteId) -> Option<NoteId> {
        self.sounding.iter().find(|s| s.id == id).map(|s| s.voice)
    }

    fn start(&mut self, id: NoteId, key: u8, vel: u8, sink: &mut impl NoteSink) -> NoteId {
        if let Some(i) = self.sounding.iter().position(|s| s.id == id) {
            sink.note_off(self.sounding.remove(i).voice);
        }
        if self.sounding.len() == self.sounding.capacity() {
            sink.note_off(self.sounding.remove(0).voice);
        }
        let voice = self.next_voice;
        self.next_voice = if voice >= NoteId::MAX - 1 {
            FIRST_VOICE
        } else {
            voice + 1
        };
        self.sounding.push(Sounding { id, key, voice });
        sink.note_on(voice, key, vel);
        voice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes down what a sound would have been told.
    #[derive(Default)]
    struct Notebook {
        held: Vec<(NoteId, u8)>,
        log: Vec<String>,
    }
    impl NoteSink for Notebook {
        fn note_on(&mut self, note: NoteId, key: u8, _vel: u8) {
            self.held.push((note, key));
            self.log.push(format!("on {key}"));
        }
        fn note_off(&mut self, note: NoteId) {
            let i = self
                .held
                .iter()
                .position(|h| h.0 == note)
                .expect("only held notes are ended");
            self.log.push(format!("off {}", self.held.remove(i).1));
        }
        fn bend(&mut self, _note: NoteId, semis: f32) {
            if semis != 0.0 {
                self.log.push(format!("bend {semis}"));
            }
        }
        fn expression(&mut self, _note: NoteId, _value: f32) {}
    }
    impl Notebook {
        fn take(&mut self) -> Vec<String> {
            std::mem::take(&mut self.log)
        }
    }

    fn on(tick: Tick, note: NoteId, key: u8) -> SeqEvent {
        SeqEvent {
            tick,
            ev: PerfEvent::On {
                note,
                key,
                vel: 100,
                string: 0,
            },
        }
    }
    fn off(tick: Tick, note: NoteId) -> SeqEvent {
        SeqEvent {
            tick,
            ev: PerfEvent::Off { note },
        }
    }
    fn bend(tick: Tick, note: NoteId, semis: f32) -> SeqEvent {
        SeqEvent {
            tick,
            ev: PerfEvent::Bend { note, semis },
        }
    }
    fn seq(events: &[SeqEvent]) -> Box<Sequence> {
        Box::new(Sequence::new(events))
    }

    #[test]
    fn faulty_lists_are_repaired_so_nothing_hangs() {
        // Out of order, a zero-length note, a missing end, a repeated start, a stray end, NaN.
        let events = [
            on(5000, 1, 50),
            on(100, 2, 52),
            off(100, 2),
            on(200, 3, 53),
            on(300, 3, 54),
            off(9000, 9),
            bend(210, 3, f32::NAN),
            bend(220, 9, 1.0),
            on(6000, 4, 70),
            on(6000, 4, 71),
            off(6100, 4),
        ];
        let mut p = Player::new(seq(&events));
        let mut n = Notebook::default();
        p.run(300, &mut n);
        assert_eq!(n.take(), ["on 52", "on 53", "off 53", "on 54"]);
        p.run(MAX_TICK, &mut n);
        assert_eq!(
            n.take(),
            ["off 52", "off 54", "on 50", "off 50", "on 71", "off 71"]
        );
        assert!(n.held.is_empty() && p.sounding.is_empty());
    }

    #[test]
    fn long_notes_under_way_are_picked_up_with_their_bend() {
        let list = seq(&[
            on(0, 1, 40),
            bend(100, 1, 1.0),
            bend(900, 1, 2.0),
            bend(1100, 1, 3.0),
            on(500, 2, 60),
            off(1400, 2),
            off(4000, 1),
        ]);
        let mut p = Player::new(list);
        let mut n = Notebook::default();
        p.locate(1000, &mut n);
        // Key 60 has less than an eighth left and stays out.
        assert_eq!(n.take(), ["on 40", "bend 2"]);
        p.run(1100, &mut n);
        assert_eq!(n.take(), ["bend 3"]);
        p.locate(0, &mut n);
        assert_eq!(n.take(), ["off 40"]);
        p.locate(4000, &mut n);
        assert_eq!(n.take(), [""; 0]);
    }

    #[test]
    fn replacing_the_list_reconciles_sounding_notes() {
        let nobody = |_, _| false;
        let mut p = Player::new(seq(&[
            on(0, 1, 40),
            off(4000, 1),
            on(0, 2, 44),
            off(4000, 2),
            on(0, 3, 47),
            off(4000, 3),
            on(0, 4, 52),
            off(500, 4),
        ]));
        let mut n = Notebook::default();
        p.run(1000, &mut n);
        n.take();
        // 1 stays (now shorter), 2 changes key, 3 disappears, 4 is lengthened after it ended,
        // 5 is new and long, 6 is new and just begun, 7 is new and nearly over.
        let mut new = seq(&[
            on(0, 1, 40),
            off(2000, 1),
            on(0, 2, 45),
            off(4000, 2),
            on(0, 4, 52),
            off(4000, 4),
            on(200, 5, 60),
            off(3000, 5),
            on(980, 6, 62),
            off(1200, 6),
            on(700, 7, 64),
            off(1200, 7),
        ]);
        p.replace(&mut new, Some((1001, 100)), &nobody, &mut n);
        assert_eq!(n.take(), ["off 44", "off 47", "on 45", "on 60", "on 62"]);
        // The very same list again changes nothing.
        let mut same = seq(&[on(0, 1, 40), off(2000, 1), on(200, 5, 60), off(3000, 5)]);
        p.replace(&mut same, Some((1001, 100)), &nobody, &mut n);
        assert_eq!(n.take(), ["off 45", "off 62"]);
        p.run(2000, &mut n);
        assert_eq!(n.take(), ["off 40"]);
        p.run(MAX_TICK, &mut n);
        assert!(n.held.is_empty());
    }

    #[test]
    fn overlapping_laps_of_one_note_use_different_voices() {
        let mut p = Player::new(seq(&[on(0, 1, 40), off(960, 1)]));
        let mut n = Notebook::default();
        p.run(100, &mut n);
        let first = n.held[0].0;
        p.locate(0, &mut n);
        p.run(100, &mut n);
        assert_ne!(first, n.held[0].0);
    }

    #[test]
    fn a_wall_of_notes_steals_instead_of_growing() {
        let many: Vec<_> = (0..200)
            .map(|i| on(i as Tick, i, (i % 100) as u8))
            .collect();
        let mut p = Player::new(seq(&many));
        let mut n = Notebook::default();
        p.run(200, &mut n);
        assert_eq!(
            (n.held.len(), p.sounding.capacity()),
            (MAX_SOUNDING, MAX_SOUNDING)
        );
    }
}
