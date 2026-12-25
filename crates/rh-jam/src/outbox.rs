//! What waits to be sent to one guest.
//!
//! Every connection has its own, so a slow one never holds up the others. When one falls behind,
//! the shapes of notes (bends, string envelope) are thinned out to the latest of each. Beginnings and
//! ends of notes and changes of the song are never left out; a connection that cannot even carry those
//! is given up, and its guest comes back with a ticket and a fresh copy of everything.

use crate::{
    voices::{is_shape, note_of},
    Closed, HostMsg, Ms, Outgoing, PlayedNote, PlayerId,
};
use rh_model::TrackId;
use std::{collections::VecDeque, sync::Arc};

/// Notes waiting before their shapes are thinned out, and before new shapes are left out.
const BEHIND: usize = 48;
const FAR_BEHIND: usize = 256;
/// Beyond these the connection is given up.
const MOST_NOTES: usize = 2048;
const MOST_BYTES: usize = 8 << 20;
const MOST_WAIT_MS: Ms = 15_000.0;
/// Events in one message.
const BATCH: usize = 64;
const MOST_PONGS: usize = 8;

/// Somebody's playing on its way to one listener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sounding {
    pub player: PlayerId,
    pub track: TrackId,
    pub later: bool,
    pub note: PlayedNote,
}

enum Parcel {
    Text(Arc<str>),
    /// The list of players as it is when its turn comes.
    Players,
    Notes(Sounding),
}

struct Pong {
    n: u32,
    t0: Ms,
    t1: Ms,
}

/// How a connection ends.
struct End {
    words: Option<Arc<str>>,
    not_before: Ms,
}

#[derive(Default)]
pub(crate) struct Outbox {
    pongs: VecDeque<Pong>,
    /// Only the latest matters, and it goes first.
    transport: Option<Arc<str>>,
    players: Option<Arc<str>>,
    /// With the time they were put here.
    queue: VecDeque<(Ms, Parcel)>,
    notes: usize,
    bytes: usize,
    /// The first thing in the queue is the welcome, which has to come before anything else.
    welcome: bool,
    overflowing: bool,
    end: Option<End>,
    ended: bool,
}

pub(crate) fn to_text(message: &HostMsg) -> Arc<str> {
    serde_json::to_string(message).unwrap_or_default().into()
}

impl Outbox {
    // ------------------------------------------------------------ in

    pub fn text(&mut self, now: Ms, text: Arc<str>) {
        if self.end.is_some() {
            return;
        }
        // A single message may be as long as it needs to be.
        self.overflowing |= self.bytes > 0 && self.bytes + text.len() > MOST_BYTES;
        if !self.overflowing {
            self.bytes += text.len();
            self.queue.push_back((now, Parcel::Text(text)));
        }
    }

    /// Everything before it is out of date.
    pub fn welcome(&mut self, now: Ms, text: Arc<str>) {
        *self = Outbox {
            pongs: std::mem::take(&mut self.pongs),
            ..Outbox::default()
        };
        self.text(now, text);
        self.welcome = true;
    }

    pub fn transport(&mut self, text: Arc<str>) {
        self.transport = Some(text);
    }

    /// In line behind what is waiting, since it may be about tracks that are only just coming.
    pub fn players(&mut self, now: Ms, text: Arc<str>) {
        if self.players.replace(text).is_some() {
            self.queue.retain(|(_, p)| !matches!(p, Parcel::Players));
        }
        self.queue.push_back((now, Parcel::Players));
    }

    pub fn pong(&mut self, now: Ms, n: u32, t0: Ms) {
        if self.pongs.len() < MOST_PONGS {
            self.pongs.push_back(Pong { n, t0, t1: now });
        }
    }

    pub fn note(&mut self, now: Ms, sounding: Sounding) {
        if self.end.is_some() {
            return;
        }
        let thin_out = is_shape(&sounding.note.ev) && self.notes >= BEHIND;
        if thin_out && (self.replace(&sounding) || self.notes >= FAR_BEHIND) {
            return;
        }
        self.overflowing |= self.notes >= MOST_NOTES;
        if !self.overflowing {
            self.notes += 1;
            self.queue.push_back((now, Parcel::Notes(sounding)));
        }
    }

    /// Put a shape in the place of the last one of its kind, if that is still here.
    fn replace(&mut self, new: &Sounding) -> bool {
        let id = note_of(&new.note.ev);
        let kind = std::mem::discriminant(&new.note.ev);
        let waiting = self.queue.iter_mut().rev();
        let same_note = waiting.filter_map(|(_, parcel)| match parcel {
            Parcel::Notes(s) if s.player == new.player && note_of(&s.note.ev) == id => Some(s),
            _ => None,
        });
        // Not beyond the beginning of the note: before that it was another one.
        let shapes = same_note.take_while(|s| is_shape(&s.note.ev));
        for old in shapes {
            if std::mem::discriminant(&old.note.ev) == kind {
                old.note = new.note;
                return true;
            }
        }
        false
    }

    /// Say goodbye, or just close. Nothing else is sent any more.
    pub fn close(&mut self, not_before: Ms, words: Option<Closed>) {
        if self.end.is_some() {
            return;
        }
        *self = Outbox {
            end: Some(End {
                words: words.map(|closed| to_text(&HostMsg::Closed(closed))),
                not_before,
            }),
            ..Outbox::default()
        };
    }

    // ------------------------------------------------------------ out

    pub fn next(&mut self, now: Ms) -> Option<Outgoing> {
        if let Some(end) = &mut self.end {
            if self.ended || now < end.not_before {
                return None;
            }
            if let Some(words) = end.words.take() {
                return Some(Outgoing::Text(words));
            }
            self.ended = true;
            return Some(Outgoing::Close);
        }
        // Clocks are compared by these, so they do not wait.
        if let Some(Pong { n, t0, t1 }) = self.pongs.pop_front() {
            let pong = HostMsg::Pong {
                n,
                t0,
                t1,
                t2: now.max(t1),
            };
            return Some(Outgoing::Text(to_text(&pong)));
        }
        if !self.welcome {
            if let Some(transport) = self.transport.take() {
                return Some(Outgoing::Text(transport));
            }
        }
        self.welcome = false;
        self.next_in_line().map(Outgoing::Text)
    }

    fn next_in_line(&mut self) -> Option<Arc<str>> {
        match self.queue.pop_front()?.1 {
            Parcel::Text(text) => {
                self.bytes -= text.len();
                Some(text)
            }
            Parcel::Players => self.players.take(),
            Parcel::Notes(first) => {
                self.notes -= 1;
                Some(self.batch(first))
            }
        }
    }

    /// All that follows from the same player goes along.
    fn batch(&mut self, first: Sounding) -> Arc<str> {
        let mut notes = vec![first.note];
        while let Some((_, Parcel::Notes(next))) = self.queue.front() {
            let same = Sounding {
                note: next.note,
                ..first
            } == *next;
            if !same || notes.len() == BATCH {
                break;
            }
            notes.push(next.note);
            self.queue.pop_front();
            self.notes -= 1;
        }
        to_text(&HostMsg::Notes {
            player: first.player,
            track: first.track,
            later: first.later,
            notes,
        })
    }

    /// This connection does not keep up even with what is needed.
    pub fn hopeless(&self, now: Ms) -> bool {
        let waiting = self.queue.front().map_or(0.0, |(since, _)| now - since);
        self.end.is_none() && (self.overflowing || waiting > MOST_WAIT_MS)
    }

    #[cfg(test)]
    pub fn size(&self) -> usize {
        self.queue.len() + self.pongs.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClosedWhy;
    use rh_model::PerfEvent;

    /// The beginning or the end of a note.
    fn is_edge(ev: &PerfEvent) -> bool {
        !is_shape(ev)
    }

    fn sounding(ev: PerfEvent, tick: f64) -> Sounding {
        Sounding {
            player: 2,
            track: 1,
            later: false,
            note: PlayedNote { tick, ev },
        }
    }

    fn on(note: u32) -> PerfEvent {
        PerfEvent::On {
            note,
            key: 60,
            vel: 90,
            string: 0,
        }
    }

    fn bend(note: u32, semis: f32) -> PerfEvent {
        PerfEvent::Bend { note, semis }
    }

    fn sent(outbox: &mut Outbox, now: Ms) -> Vec<HostMsg> {
        std::iter::from_fn(|| outbox.next(now))
            .filter_map(|out| match out {
                Outgoing::Text(text) => Some(serde_json::from_str(&text).unwrap()),
                Outgoing::Close => None,
            })
            .collect()
    }

    #[test]
    fn notes_of_one_player_travel_together_and_in_order() {
        let mut outbox = Outbox::default();
        outbox.note(0.0, sounding(on(1), 0.0));
        outbox.note(0.0, sounding(bend(1, 0.5), 1.0));
        let other = Sounding {
            later: true,
            ..sounding(on(2), 2.0)
        };
        outbox.note(0.0, other);
        let sent = sent(&mut outbox, 1.0);
        assert_eq!(sent.len(), 2);
        assert!(matches!(&sent[0], HostMsg::Notes { notes, later: false, .. } if notes.len() == 2));
        assert!(matches!(&sent[1], HostMsg::Notes { notes, later: true, .. } if notes.len() == 1));
        assert_eq!((outbox.notes, outbox.bytes), (0, 0));
    }

    #[test]
    fn a_connection_that_falls_behind_loses_shapes_but_no_note() {
        let mut outbox = Outbox::default();
        let mut edges = vec![];
        for i in 0..200 {
            let events = [on(i), bend(i, 0.1), bend(i, 0.2), bend(i, 0.3)];
            for ev in events.into_iter().chain([PerfEvent::Off { note: i }]) {
                edges.extend(is_edge(&ev).then_some(ev));
                outbox.note(0.0, sounding(ev, i as f64));
            }
        }
        assert!(!outbox.hopeless(1.0));
        assert!(outbox.size() < 600, "{}", outbox.size());
        let got: Vec<PerfEvent> = sent(&mut outbox, 1.0)
            .into_iter()
            .flat_map(|m| match m {
                HostMsg::Notes { notes, .. } => notes,
                other => panic!("{other:?}"),
            })
            .map(|n| n.ev)
            .collect();
        let got_edges: Vec<_> = got.iter().copied().filter(is_edge).collect();
        assert_eq!(got_edges, edges);
        // What is left of a bend is where it ended up.
        assert!(got.contains(&bend(40, 0.3)) && !got.contains(&bend(40, 0.1)));
    }

    #[test]
    fn a_dead_connection_is_given_up_with_little_in_memory() {
        let mut outbox = Outbox::default();
        for i in 0..100_000 {
            outbox.note(0.0, sounding(on(i), 0.0));
            outbox.text(0.0, "x".repeat(1000).into());
        }
        assert!(outbox.hopeless(0.0));
        assert!(outbox.size() <= MOST_NOTES + MOST_BYTES / 1000 + 1);
        let mut stuck = Outbox::default();
        stuck.text(0.0, "x".into());
        assert!(!stuck.hopeless(10_000.0));
        assert!(stuck.hopeless(16_000.0));
    }

    #[test]
    fn pongs_overtake_everything_and_know_when_they_left() {
        let mut outbox = Outbox::default();
        outbox.text(0.0, "\"x\"".into());
        outbox.pong(5.0, 7, 1.0);
        let Some(Outgoing::Text(text)) = outbox.next(9.0) else {
            panic!()
        };
        let pong: HostMsg = serde_json::from_str(&text).unwrap();
        assert_eq!(
            pong,
            HostMsg::Pong {
                n: 7,
                t0: 1.0,
                t1: 5.0,
                t2: 9.0
            }
        );
    }

    #[test]
    fn the_welcome_comes_before_the_transport_and_replaces_all_before_it() {
        let mut outbox = Outbox::default();
        outbox.text(0.0, "old".into());
        outbox.welcome(1.0, "welcome".into());
        outbox.transport("transport".into());
        outbox.players(1.0, "players 1".into());
        outbox.text(1.0, "change".into());
        outbox.players(1.0, "players 2".into());
        let texts: Vec<String> = std::iter::from_fn(|| outbox.next(2.0))
            .map(|out| match out {
                Outgoing::Text(text) => text.to_string(),
                Outgoing::Close => "close".into(),
            })
            .collect();
        assert_eq!(texts, ["welcome", "transport", "change", "players 2"]);
    }

    #[test]
    fn goodbye_is_the_last_word_and_can_be_slow() {
        let mut outbox = Outbox::default();
        outbox.text(0.0, "x".into());
        let words = Closed {
            why: ClosedWhy::WrongLink,
            text: "No.".into(),
            come_back: false,
        };
        outbox.close(1500.0, Some(words));
        outbox.text(0.0, "y".into());
        assert_eq!(outbox.next(1000.0), None);
        assert!(matches!(outbox.next(1500.0), Some(Outgoing::Text(t)) if t.contains("No.")));
        assert_eq!(outbox.next(1500.0), Some(Outgoing::Close));
        assert_eq!(outbox.next(1500.0), None);
    }
}
