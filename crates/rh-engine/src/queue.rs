//! Events on their way to the document layer.
//!
//! A fixed ring, because the audio thread fills it. If nobody polls for a long time it overflows
//! gracefully: detail of a performance goes first, the notes and the transport last.

use rh_model::{EngineEvent, PerfEvent};

/// Several seconds of six strings all bending at once.
const CAPACITY: usize = 8192;

/// What an event is worth when space runs out, least valuable first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Worth {
    Expr,
    Bend,
    Control,
    Essential,
}

/// The classes that may be sacrificed, in order.
const EXPENDABLE: [Worth; 3] = [Worth::Expr, Worth::Bend, Worth::Control];

fn worth(event: &EngineEvent) -> Worth {
    match event {
        EngineEvent::Performed { ev, .. } | EngineEvent::Guest { ev, .. } => match ev {
            PerfEvent::Expr { .. } => Worth::Expr,
            PerfEvent::Bend { .. } => Worth::Bend,
            PerfEvent::On { .. } | PerfEvent::Off { .. } => Worth::Essential,
        },
        EngineEvent::Control { .. } => Worth::Control,
        _ => Worth::Essential,
    }
}

pub struct EventQueue {
    ring: Box<[EngineEvent]>,
    head: usize,
    len: usize,
    /// How many of each expendable class are queued, so a hopeless search is never started.
    expendable: [usize; EXPENDABLE.len()],
}

impl EventQueue {
    pub fn new() -> Self {
        Self::with_capacity(CAPACITY)
    }

    fn with_capacity(capacity: usize) -> Self {
        Self {
            ring: vec![EngineEvent::CycleWrapped; capacity].into_boxed_slice(),
            head: 0,
            len: 0,
            expendable: [0; EXPENDABLE.len()],
        }
    }

    fn slot(&self, index: usize) -> usize {
        (self.head + index) % self.ring.len()
    }

    /// Append an event. When full, the oldest event of the least valuable class makes way.
    pub fn push(&mut self, event: EngineEvent) {
        let worth = worth(&event);
        if self.len == self.ring.len() && !self.make_room(worth) {
            return;
        }
        let at = self.slot(self.len);
        self.ring[at] = event;
        self.len += 1;
        self.count(worth, 1);
    }

    pub fn pop(&mut self) -> Option<EngineEvent> {
        if self.len == 0 {
            return None;
        }
        let event = self.ring[self.head];
        self.drop_head();
        self.count(worth(&event), -1);
        Some(event)
    }

    fn drop_head(&mut self) {
        self.head = self.slot(1);
        self.len -= 1;
    }

    fn count(&mut self, worth: Worth, change: isize) {
        if let Some(n) = self.expendable.get_mut(worth as usize) {
            *n = n.saturating_add_signed(change);
        }
    }

    fn make_room(&mut self, incoming: Worth) -> bool {
        let victim = EXPENDABLE
            .into_iter()
            .find(|class| *class <= incoming && self.expendable[*class as usize] > 0);
        let Some(class) = victim else { return false };
        let Some(index) = (0..self.len).find(|i| worth(&self.ring[self.slot(*i)]) == class) else {
            return false;
        };
        // Close the gap from the front; the oldest victim is near it.
        for i in (0..index).rev() {
            self.ring[self.slot(i + 1)] = self.ring[self.slot(i)];
        }
        self.drop_head();
        self.count(class, -1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn performed(ev: PerfEvent) -> EngineEvent {
        EngineEvent::Performed {
            time: 0.0,
            tick: 0.0,
            recording: false,
            ev,
        }
    }
    fn on(note: u32) -> EngineEvent {
        performed(PerfEvent::On {
            note,
            key: 60,
            vel: 100,
            string: 0,
        })
    }
    fn bend(note: u32) -> EngineEvent {
        performed(PerfEvent::Bend { note, semis: 1.0 })
    }
    fn expr(note: u32) -> EngineEvent {
        performed(PerfEvent::Expr { note, value: 1.0 })
    }
    fn drain(q: &mut EventQueue) -> Vec<EngineEvent> {
        std::iter::from_fn(|| q.pop()).collect()
    }

    #[test]
    fn first_in_first_out_across_the_seam() {
        let mut q = EventQueue::with_capacity(4);
        for i in 0..50 {
            q.push(on(i));
            q.push(bend(i));
            assert_eq!((q.pop(), q.pop()), (Some(on(i)), Some(bend(i))));
        }
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn expression_goes_first_then_bends_and_notes_never() {
        let mut q = EventQueue::with_capacity(6);
        for e in [on(1), expr(1), bend(1), on(2), expr(2), bend(2)] {
            q.push(e);
        }
        q.push(on(3));
        q.push(on(4));
        assert_eq!(
            drain(&mut q),
            [on(1), bend(1), on(2), bend(2), on(3), on(4)]
        );

        for e in [bend(1), on(1), bend(2), on(2), on(3), on(4)] {
            q.push(e);
        }
        q.push(EngineEvent::RecordStopped { tick: 7 });
        q.push(EngineEvent::CycleWrapped);
        let kept = drain(&mut q);
        assert_eq!(kept[..4], [on(1), on(2), on(3), on(4)]);
        assert_eq!(
            kept[4..],
            [
                EngineEvent::RecordStopped { tick: 7 },
                EngineEvent::CycleWrapped
            ]
        );
    }

    #[test]
    fn a_full_queue_keeps_the_newest_bend_and_refuses_what_cannot_fit() {
        let mut q = EventQueue::with_capacity(3);
        for e in [on(1), bend(1), on(2)] {
            q.push(e);
        }
        q.push(expr(9)); // nothing cheaper than itself is queued
        q.push(bend(5));
        assert_eq!(drain(&mut q), [on(1), on(2), bend(5)]);
    }
}
