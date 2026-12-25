//! Plays a few notes on the armed track by itself, so that a sound can be heard without picking up the
//! guitar. The notes are touches like those of a finger, with numbers no finger ever has.

use super::Studio;
use rh_ai::tools::PhraseNote;
use rh_model::EngineCmd;
use std::time::{Duration, Instant};

/// Neither recorded nor captured, and beyond the touches the editor uses to let notes be heard.
const FIRST_ID: u32 = rh_session::PREVIEW_TOUCH + 0x10_0000;
const IDS: u32 = 0x1000;
/// Longer phrases are cut off here.
const LONGEST: f32 = 30.0;

/// A chord spread out, then two notes above it: enough to hear attack, body and ring.
const DEMO: [(f32, f32, u8, u8); 6] = [
    (0.0, 1.9, 45, 62),
    (0.12, 1.8, 52, 54),
    (0.24, 1.7, 60, 58),
    (0.36, 1.6, 64, 62),
    (0.95, 0.4, 67, 70),
    (1.4, 1.2, 69, 76),
];

#[derive(Clone, Copy, Debug)]
struct Note {
    id: u32,
    on: Instant,
    off: Instant,
    key: u8,
    vel: u8,
    sounding: bool,
}

#[derive(Default)]
pub(super) struct Phrase {
    notes: Vec<Note>,
    last_id: u32,
}

impl Phrase {
    fn start(&mut self, notes: &[PhraseNote], now: Instant) {
        let time = |secs: f32| {
            let secs = if secs.is_finite() { secs } else { 0.0 };
            Duration::from_secs_f32(secs.clamp(0.0, LONGEST))
        };
        for note in notes {
            let on = now + time(note.at);
            self.last_id = (self.last_id + 1) % IDS;
            self.notes.push(Note {
                id: FIRST_ID + self.last_id,
                on,
                off: on + time(note.secs).max(Duration::from_millis(30)),
                key: note.key.min(127),
                vel: note.vel.clamp(1, 127),
                sounding: false,
            });
        }
    }

    /// Everything that is due, and when to ask again.
    fn due(&mut self, now: Instant) -> (Vec<EngineCmd>, Option<Duration>) {
        let mut cmds = Vec::new();
        for note in &mut self.notes {
            if !note.sounding && note.on <= now {
                note.sounding = true;
                cmds.push(EngineCmd::TouchOn {
                    id: note.id,
                    key: note.key,
                    vel: note.vel,
                    string: 0,
                });
            }
            if note.sounding && note.off <= now {
                cmds.push(EngineCmd::TouchOff { id: note.id });
            }
        }
        self.notes.retain(|n| !(n.sounding && n.off <= now));
        let next = self
            .notes
            .iter()
            .map(|n| if n.sounding { n.off } else { n.on });
        (cmds, next.min().map(|t| t.saturating_duration_since(now)))
    }

    /// Lift every note that sounds and forget the rest.
    fn stop(&mut self) -> Vec<EngineCmd> {
        let sounding = self.notes.drain(..).filter(|n| n.sounding);
        sounding.map(|n| EngineCmd::TouchOff { id: n.id }).collect()
    }

    /// The engine they sounded on is gone.
    pub(super) fn forget(&mut self) {
        self.notes.clear();
    }
}

impl Studio {
    /// Play a short phrase with the sound of the armed track. Starting again begins from the front.
    pub fn play_demo(&mut self) {
        let demo = DEMO.map(|(at, secs, key, vel)| PhraseNote { at, secs, key, vel });
        self.play_phrase(&demo);
    }

    /// Whether [`Studio::play_demo`] or an AI app's phrase is still playing.
    pub fn demo_is_playing(&self) -> bool {
        !self.phrase.notes.is_empty()
    }

    pub fn stop_demo(&mut self) {
        let cmds = self.phrase.stop();
        self.bridge.send(cmds);
    }

    pub(crate) fn play_phrase(&mut self, notes: &[PhraseNote]) {
        self.stop_demo();
        self.phrase.start(notes, Instant::now());
        self.carry_on_phrase();
    }

    pub(super) fn carry_on_phrase(&mut self) {
        let (cmds, next) = self.phrase.due(Instant::now());
        if !cmds.is_empty() {
            self.bridge.send(cmds);
        }
        if let Some(wait) = next {
            self.ctx.request_repaint_after(wait);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_note_that_starts_also_ends() {
        let start = Instant::now();
        let mut phrase = Phrase::default();
        let note = |at, secs| PhraseNote {
            at,
            secs,
            key: 60,
            vel: 64,
        };
        phrase.start(
            &[note(0.0, 0.5), note(0.2, 0.0), note(f32::NAN, 1e9)],
            start,
        );
        let (mut on, mut off) = (Vec::new(), Vec::new());
        for step in 0..4000 {
            let (cmds, _) = phrase.due(start + Duration::from_millis(step * 16));
            for cmd in cmds {
                match cmd {
                    EngineCmd::TouchOn { id, .. } => on.push(id),
                    EngineCmd::TouchOff { id } => off.push(id),
                    other => panic!("{other:?}"),
                }
            }
        }
        assert!(on.iter().all(|id| *id >= FIRST_ID));
        on.sort();
        off.sort();
        assert_eq!((on.len(), &on), (3, &off));
        assert!(phrase.notes.is_empty());
    }

    #[test]
    fn stopping_lifts_only_what_sounds() {
        let start = Instant::now();
        let mut phrase = Phrase::default();
        let note = |at| PhraseNote {
            at,
            secs: 1.0,
            key: 60,
            vel: 64,
        };
        phrase.start(&[note(0.0), note(5.0)], start);
        let (_, next) = phrase.due(start);
        assert_eq!(next, Some(Duration::from_secs(1)));
        assert_eq!(phrase.stop().len(), 1);
        assert_eq!(phrase.due(start + Duration::from_secs(9)), (vec![], None));
    }
}
