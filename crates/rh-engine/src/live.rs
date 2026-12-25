//! Notes played now: on the guitar, or by touching the screen.
//!
//! Every live note sounds on the track that was armed when it began, is reported as
//! [`EngineEvent::Performed`], and is marked as recorded or not. A note that the sustain pedal
//! holds is reported to end when it stops sounding, not when its key is let go, so a recording
//! lasts as long as what was heard.
//!
//! While the tuner is open none of this happens: playing is still shown, and that is all.

use crate::{
    core::Core,
    mixer::{Tail, TailId},
    transport::Heard,
};
use rh_guitar::{GuitarInput, InputEvent};
use rh_model::*;

/// Touch notes are numbered from here; guitar notes lie below and sequenced voices above.
const FIRST_TOUCH_NOTE: NoteId = 0x8000_0000;
/// Finger ids from here up are not fingers but an app letting a note be heard. They sound like any
/// other touch, and are numbered from `FIRST_TOUCH_NOTE + PREVIEW_TOUCH` so that recordings and
/// Capture can tell. The same number as `rh_session::PREVIEW_TOUCH`.
const PREVIEW_TOUCH: u32 = 0x0080_0000;
const FIRST_PREVIEW_NOTE: NoteId = FIRST_TOUCH_NOTE + PREVIEW_TOUCH;
/// Live notes held at once, more than there are keys.
const MAX_HELD: usize = 256;
/// Fingers on the screen at once.
const MAX_TOUCHES: usize = 16;

#[derive(Clone, Copy)]
struct Held {
    note: NoteId,
    /// `None` when nothing was armed, or the track is gone.
    track: Option<TrackId>,
    /// The track has been given another sound since; this one still plays the note.
    tail: Option<TailId>,
    /// Part of the take that is open now.
    recorded: bool,
    /// How many ticks later than it was played it stands in the take, because it was meant for its first
    /// beat.
    moved: f64,
    /// Frames of the player's delay that do not count. See [`Core::let_off`].
    let_off: f64,
}

#[derive(Clone, Copy)]
struct Touch {
    finger: u32,
    note: NoteId,
    key: u8,
    vel: u8,
    string: u8,
    bend: f32,
    /// The key it sounds nearest to, bend included.
    nearest: u8,
}

impl Touch {
    fn bend_to(&mut self, semis: f32) {
        self.bend = semis;
        let pitch = f32::from(self.key) + semis;
        // A little more than half way, so that a finger resting between two keys does not flicker.
        if (pitch - f32::from(self.nearest)).abs() > 0.6 {
            self.nearest = pitch.round().clamp(0.0, 127.0) as u8;
        }
    }
}

pub(crate) struct Live {
    pub armed: Option<TrackId>,
    /// The track whose sustain pedal is down.
    pub pedal: Option<TrackId>,
    /// The tuner is open.
    tuner: bool,
    tuning: [u8; STRINGS],
    /// Never grows past [`MAX_HELD`].
    held: Vec<Held>,
    /// Let go but still sounding under the pedal, oldest first. Never grows past [`MAX_HELD`].
    sustained: Vec<Held>,
    /// Never grows past [`MAX_TOUCHES`]; oldest first.
    touches: Vec<Touch>,
    touch_count: u32,
}

impl Live {
    pub fn new() -> Self {
        Self {
            armed: None,
            pedal: None,
            tuner: false,
            tuning: InputConfig::default().tuning,
            held: Vec::with_capacity(MAX_HELD),
            sustained: Vec::with_capacity(MAX_HELD),
            touches: Vec::with_capacity(MAX_TOUCHES),
            touch_count: 0,
        }
    }

    /// A new take begins: notes already held are not part of it.
    pub fn forget_recorded(&mut self) {
        let sounding = self.held.iter_mut().chain(&mut self.sustained);
        sounding.for_each(|h| h.recorded = false);
    }

    /// The tracks are being replaced: held notes no longer have one.
    pub fn disown(&mut self) {
        self.held
            .iter_mut()
            .for_each(|h| (h.track, h.tail) = (None, None));
        self.pedal = None;
    }

    /// A track is getting another sound, and the old one becomes this tail. Notes held in it stay
    /// with it. Returns whether there are any.
    pub fn leave_with(&mut self, track: TrackId, tail: TailId) -> bool {
        let on_track = |h: &&mut Held| h.track == Some(track) && h.tail.is_none();
        let mut any = false;
        for held in self.held.iter_mut().filter(on_track) {
            held.tail = Some(tail);
            any = true;
        }
        any
    }

    /// The track that hears the audio input: nobody while tuning.
    pub fn listener(&self) -> Option<TrackId> {
        self.armed.filter(|_| !self.tuner)
    }

    /// Does a hand hold a note in this replaced sound?
    fn hold(&self, tail: Option<TailId>) -> bool {
        self.held.iter().any(|h| h.tail == tail)
    }

    /// Add touches to what the guitar shows. The keys follow slides and bends, as they do for the
    /// guitar, so that the chord on display is the one that sounds.
    pub fn fill_status(&self, status: &mut EngineStatus) {
        for t in &self.touches {
            status.keys[usize::from(t.nearest / 32)] |= 1 << (t.nearest % 32);
            let Some(string) = (t.string as usize).checked_sub(1).filter(|s| *s < STRINGS) else {
                continue;
            };
            status.strings[string] = StringLive {
                on: true,
                key: t.key,
                fret: t.key.saturating_sub(self.tuning[string]),
                vel: t.vel,
                bend: t.bend,
                level: 1.0,
            };
        }
    }
}

impl Core {
    pub fn set_armed(&mut self, id: Option<TrackId>) {
        self.live.armed = id;
    }

    pub fn set_tuning(&mut self, tuning: [u8; STRINGS]) {
        self.live.tuning = tuning;
    }

    /// Open or close the tuner. Live notes that sound are let go, and until it closes no new ones
    /// begin. The song plays on.
    pub fn set_tuner(&mut self, on: bool) {
        if on && !self.live.tuner {
            self.end_held_notes();
            self.pedal(false);
        }
        self.live.tuner = on;
    }

    pub fn on_input(&mut self, event: InputEvent) {
        match event {
            InputEvent::Play(ev) => self.perform(ev),
            InputEvent::Pedal(true) if self.live.tuner => {}
            InputEvent::Pedal(down) => {
                // As for a note: first whatever is due on this very frame.
                self.step();
                self.pedal(down);
            }
            InputEvent::Control { trigger, value } => {
                self.events.push(EngineEvent::Control { trigger, value });
            }
            InputEvent::Remote(command) => self.events.push(EngineEvent::Remote { command }),
            InputEvent::ModeChanged(mode) => self.events.push(EngineEvent::ModeChanged { mode }),
        }
    }

    /// Sound a live event and report it.
    fn perform(&mut self, ev: PerfEvent) {
        if self.live.tuner {
            return;
        }
        // Whatever is due on this very frame, such as the jump back to a cycle's start, comes first. The
        // event is stamped with the position its player was hearing, which is counted back from there.
        self.step();
        match ev {
            PerfEvent::On { note, key, vel, .. } => self.live_on(ev, note, key, vel),
            PerfEvent::Off { note } => self.live_off(note),
            PerfEvent::Bend { note, semis } if semis.is_finite() => {
                self.live_shape(ev, note, |sound| sound.bend(note, semis));
            }
            PerfEvent::Expr { note, value } if value.is_finite() => {
                self.live_shape(ev, note, |sound| sound.expression(note, value));
            }
            PerfEvent::Bend { .. } | PerfEvent::Expr { .. } => {}
        }
    }

    fn live_on(&mut self, ev: PerfEvent, note: NoteId, key: u8, vel: u8) {
        // Listening to a note is not playing one: a recording that waits goes on waiting.
        let preview = note >= FIRST_PREVIEW_NOTE;
        if self.transport.state == TransportState::Waiting && !preview {
            self.transport.place(self.transport.start);
            self.start_alone();
            self.begin_recording();
        } else if self.nearly_recording() && !preview {
            self.open_take(self.transport.start);
        }
        let let_off = self.let_off();
        let heard = self.heard(let_off);
        let ahead = self.ahead_of_take(heard);
        let recorded = self.take_open && !preview && !self.long_before_take(heard);
        if self.live.held.len() == MAX_HELD {
            let oldest = self.live.held[0].note;
            self.live_off(oldest);
        }
        let track = self.live.armed;
        self.live.held.push(Held {
            note,
            track,
            tail: None,
            recorded,
            moved: if recorded { ahead } else { 0.0 },
            let_off,
        });
        if let Some(sound) = self.sound(track) {
            sound.note_on(note, key.min(127), vel);
        }
        self.report(ev, heard, 0.0, recorded);
    }

    fn nearly_recording(&mut self) -> bool {
        let frames = self.frames_behind();
        self.transport.nearly_recording(frames)
    }

    /// How many ticks before the first beat of the open take this is.
    fn ahead_of_take(&self, heard: Heard) -> f64 {
        if self.take.went_round || !self.take_open {
            return 0.0;
        }
        (self.take.start as f64 - heard.tick).max(0.0)
    }

    fn long_before_take(&self, heard: Heard) -> bool {
        !self.take.went_round && heard.tick < self.take.earliest
    }

    fn live_off(&mut self, note: NoteId) {
        let index = self.live.held.iter().position(|h| h.note == note);
        let held = index.map(|i| self.live.held.remove(i));
        // A note that began while the tuner was open was never reported, and nor is its end.
        let Some(held) = held else { return };
        if let Some(sound) = self.sound_of(held) {
            sound.note_off(note);
        }
        self.settle_tail(held.tail);
        if held.track.is_none() || held.track != self.live.pedal {
            return self.report_end(held);
        }
        if self.live.sustained.len() == MAX_HELD {
            let oldest = self.live.sustained.remove(0);
            self.report_end(oldest);
        }
        self.live.sustained.push(held);
    }

    fn report_end(&mut self, held: Held) {
        let recorded = self.take_open && held.recorded;
        let heard = self.heard(held.let_off);
        let mut at_least = 0.0;
        if recorded && held.moved > 0.0 && !self.take.went_round {
            // It was moved to the first beat. A short one keeps its length.
            let start = self.take.start as f64;
            let len = heard.tick - (start - held.moved);
            at_least = start + len.min(held.moved);
        }
        self.report(
            PerfEvent::Off { note: held.note },
            heard,
            at_least,
            recorded,
        );
    }

    /// The pedal no longer holds anything: report the end of every note it did.
    pub fn end_sustained(&mut self) {
        for i in 0..self.live.sustained.len() {
            self.report_end(self.live.sustained[i]);
        }
        self.live.sustained.clear();
    }

    fn live_shape(
        &mut self,
        ev: PerfEvent,
        note: NoteId,
        shape: impl FnOnce(&mut rh_dsp::TrackSound),
    ) {
        let held = self.live.held.iter().find(|h| h.note == note).copied();
        let Some(held) = held else { return };
        if let Some(sound) = self.sound_of(held) {
            shape(sound);
        }
        let recorded = self.take_open && held.recorded;
        let heard = self.heard(held.let_off);
        self.report(ev, heard, 0.0, recorded);
    }

    /// The sound a held note began in.
    fn sound_of(&mut self, held: Held) -> Option<&mut rh_dsp::TrackSound> {
        match held.tail {
            Some(id) => self.tail(id).map(|tail| &mut tail.instrument.sound),
            None => self.sound(held.track),
        }
    }

    /// A note held in a replaced sound was let go: perhaps it was the last one.
    pub fn settle_tail(&mut self, id: Option<TailId>) {
        let still_held = self.live.hold(id) || self.guests.hold(id);
        if let Some(tail) = id.and_then(|id| self.tail(id)) {
            tail.holds.hands = still_held;
            tail.release_if_idle();
        }
    }

    pub fn sound(&mut self, track: Option<TrackId>) -> Option<&mut rh_dsp::TrackSound> {
        self.track(track?)?
            .instrument
            .as_mut()
            .map(|i| &mut i.sound)
    }

    /// What is recorded has its place in the take, not before the first beat of it. Anything else is
    /// where the song was heard.
    fn report(&mut self, ev: PerfEvent, heard: Heard, at_least: f64, recording: bool) {
        let mut tick = if !recording {
            self.transport.place_heard(heard)
        } else if self.take.went_round {
            heard.tick
        } else {
            heard.tick.max(at_least).max(self.take.start as f64)
        };
        if self.take_open {
            tick = self.transport.counted_on(tick, heard.rounds);
        }
        let time = self.heard_secs();
        self.events.push(EngineEvent::Performed {
            time,
            tick,
            recording,
            ev,
        });
    }

    /// The pedal acts on the armed track, and comes up on the track it went down on.
    fn pedal(&mut self, down: bool) {
        let wanted = if down { self.live.armed } else { None };
        if self.live.pedal == wanted {
            return;
        }
        self.lift_pedal();
        self.live.pedal = wanted;
        self.press_pedal();
    }

    /// Hold what is held by hand, in replaced sounds too.
    fn press_pedal(&mut self) {
        let track = self.live.pedal;
        if let Some(sound) = self.sound(track) {
            sound.pedal(true);
        }
        let in_hand = |t: &&mut Tail| Some(t.track) == track && t.holds.hands;
        for tail in self.tails.iter_mut().filter(in_hand) {
            tail.instrument.sound.pedal(true);
            tail.holds.foot = true;
        }
    }

    /// Let go of everything that only the pedal is holding, in replaced sounds too.
    fn lift_pedal(&mut self) {
        let track = self.live.pedal;
        if let Some(sound) = self.sound(track) {
            sound.pedal(false);
        }
        for tail in self.tails.iter_mut().filter(|t| Some(t.track) == track) {
            tail.instrument.sound.pedal(false);
            tail.holds.foot = false;
            tail.release_if_idle();
        }
        self.end_sustained();
    }

    /// Let go of notes that only the pedal is holding, and keep the pedal down.
    pub fn pulse_pedal(&mut self) {
        self.lift_pedal();
        self.press_pedal();
    }

    // ------------------------------------------------------------ touch

    pub fn touch_on(&mut self, finger: u32, key: u8, vel: u8, string: u8) {
        self.touch_off(finger);
        if self.live.touches.len() == MAX_TOUCHES {
            self.touch_off(self.live.touches[0].finger);
        }
        let first = if finger >= PREVIEW_TOUCH {
            FIRST_PREVIEW_NOTE
        } else {
            FIRST_TOUCH_NOTE
        };
        let note = first + self.live.touch_count % PREVIEW_TOUCH;
        self.live.touch_count = self.live.touch_count.wrapping_add(1);
        self.live.touches.push(Touch {
            finger,
            note,
            key,
            vel,
            string,
            bend: 0.0,
            nearest: key,
        });
        self.perform(PerfEvent::On {
            note,
            key,
            vel,
            string,
        });
    }

    pub fn touch_bend(&mut self, finger: u32, semis: f32) {
        if let Some(touch) = self.live.touches.iter_mut().find(|t| t.finger == finger) {
            touch.bend_to(semis);
            let note = touch.note;
            self.perform(PerfEvent::Bend { note, semis });
        }
    }

    pub fn touch_off(&mut self, finger: u32) {
        if let Some(i) = self.live.touches.iter().position(|t| t.finger == finger) {
            let note = self.live.touches.remove(i).note;
            self.perform(PerfEvent::Off { note });
        }
    }

    // ------------------------------------------------------------ ending notes

    /// End guitar notes that the input layer has not ended itself.
    pub fn end_guitar_notes(&mut self) {
        while let Some(note) =
            self.first_held(|n| (GuitarInput::FIRST_NOTE_ID..FIRST_TOUCH_NOTE).contains(&n))
        {
            self.perform(PerfEvent::Off { note });
        }
    }

    /// End everything held by hand or foot.
    pub fn end_live_notes(&mut self) {
        while let Some(touch) = self.live.touches.first() {
            self.touch_off(touch.finger);
        }
        self.end_held_notes();
        self.pedal(false);
    }

    fn end_held_notes(&mut self) {
        self.step();
        while let Some(note) = self.first_held(|_| true) {
            self.live_off(note);
        }
    }

    fn first_held(&self, wanted: impl Fn(NoteId) -> bool) -> Option<NoteId> {
        self.live.held.iter().map(|h| h.note).find(|n| wanted(*n))
    }
}
