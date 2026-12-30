//! The real-time engine: transport, sequencer, metronome, live input, mixer.
//!
//! Threading: [`prepare`] turns an [`EngineCmd`] into an [`EngineMsg`] and may
//! allocate, so it runs on the UI thread. [`Engine::apply`], [`Engine::midi`] and
//! [`Engine::process`] never allocate, lock or free; whatever `apply` replaces comes back as
//! [`Garbage`] to be dropped elsewhere.
//!
//! An audio callback looks like this, with lock-free queues to and from the UI thread:
//!
//! ```
//! use rh_engine::{prepare, Engine};
//! use rh_model::EngineCmd;
//!
//! let mut engine = Engine::new(48_000.0);
//! let mut to_ui = vec![]; // stands in for a queue whose far end drops the garbage
//! let (mut l, mut r) = ([0.0; 480], [0.0; 480]);
//!
//! to_ui.push(engine.apply(prepare(EngineCmd::Play, 48_000.0))); // every waiting message
//! engine.midi(&[0x90, 60, 100]); // every waiting MIDI message
//! engine.process(&mut l, &mut r);
//! while let Some(garbage) = engine.take_garbage() {
//!     to_ui.push(garbage);
//! }
//! while let Some(event) = engine.poll_event() {
//!     let _ = event; // on to Session::on_event
//! }
//! let _ = engine.status();
//! ```
//!
//! | module | job |
//! |---|---|
//! | `message` | checking commands and building what they need |
//! | `transport` | tick arithmetic, cycle, click grid, count-in |
//! | `sequencer` | one track's notes through jumps, loops and edits |
//! | `mixer` | levels, reverb, limiter, sounds that ring out |
//! | `core` | ties these together: transport commands and the render loop |
//! | `edit` | changing tracks and sounds while they play |
//! | `live` | guitar and touch notes, what gets recorded |
//! | `guests` | notes of others in a live session, now or one cycle later |
//! | `queue` | events for the document layer |

mod core;
mod edit;
mod guests;
mod live;
mod message;
mod mixer;
pub mod offline;
mod queue;
mod sequencer;
mod transport;

use crate::core::Core;
use message::Msg;
use rh_guitar::{GuitarInput, InputEvent};
use rh_model::*;

pub use message::{prepare, EngineMsg, Garbage, Preparer};
pub use offline::{render_project, render_track, track_frames};

pub struct Engine {
    input: GuitarInput,
    core: Core,
    load: f32,
}

impl Engine {
    /// Allocates everything the engine will ever need for itself. A sample rate no sound card has
    /// is replaced by 48 kHz.
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = message::sane_rate(sample_rate);
        Self {
            input: GuitarInput::new(),
            core: Core::new(sample_rate),
            load: 0.0,
        }
    }

    /// Carry out a command. Drop the returned [`Garbage`] away from the audio thread.
    pub fn apply(&mut self, msg: EngineMsg) -> Garbage {
        let garbage = self.carry_out(msg);
        if garbage.is_empty() {
            // A free ride for a sound that has rung out, should the host forget to collect it.
            return self.take_garbage().unwrap_or_default();
        }
        garbage
    }

    fn carry_out(&mut self, msg: EngineMsg) -> Garbage {
        let Self { input, core, .. } = self;
        if matches!(
            msg.0,
            Msg::Load(_)
                | Msg::Play
                | Msg::Record
                | Msg::RecordOnFirstNote
                | Msg::Stop
                | Msg::Panic
                | Msg::SetTuner(true)
        ) {
            core.stop_preview();
        }
        match msg.0 {
            Msg::PreviewGroove(next) => {
                let old = if core.transport.state == TransportState::Stopped {
                    std::mem::replace(&mut core.preview, next)
                } else {
                    next
                };
                return old.map_or_else(Garbage::default, Garbage::of);
            }
            Msg::Nothing => {}
            Msg::Load(song) => {
                let config = song.input;
                let garbage = core.load(song);
                input.set_config(config, &mut |e| core.on_input(e));
                core.set_tuning(config.tuning);
                return garbage;
            }
            Msg::PutTrack(track) => return core.put_track(track),
            Msg::RemoveTrack(id) => return core.remove_track(id),
            Msg::SetPatch(id, instrument) => return core.set_patch(id, instrument),
            Msg::SetEvents(id, sequence) => return core.set_events(id, sequence),
            Msg::SetMix(id, mix) => core.set_mix(id, mix),
            Msg::SetMacro(id, index, value) => core.set_macro(id, index, value),
            Msg::SetTempo(bpm) => core.set_tempo(bpm),
            Msg::SetTimeSig(sig) => core.set_time_sig(sig),
            Msg::SetCycle(cycle) => core.set_cycle(cycle),
            Msg::SetMetronome(metronome) => core.set_metronome(metronome),
            Msg::SetMaster(volume) => core.mixer.set_master(volume),
            Msg::SetArmed(id) => core.set_armed(id),
            Msg::SetInput(config) => {
                input.set_config(config, &mut |e| core.on_input(e));
                core.set_tuning(config.tuning);
            }
            Msg::SetTuner(on) => {
                // First the notes under way end the ordinary way, then the strings go quiet.
                core.set_tuner(on);
                input.set_tuner(on);
            }
            Msg::Play => core.play(),
            Msg::Stop => core.stop(),
            Msg::Record => core.record(),
            Msg::RecordOnFirstNote => core.record_on_first_note(),
            Msg::PunchOut => core.punch_out(),
            Msg::Seek(tick) => core.seek(tick),
            Msg::Panic => {
                input.release_all(&mut |e| core.on_input(e));
                core.panic();
            }
            Msg::TouchOn {
                id,
                key,
                vel,
                string,
            } => core.touch_on(id, key, vel, string),
            Msg::TouchBend { id, semis } => core.touch_bend(id, semis),
            Msg::TouchOff { id } => core.touch_off(id),
            Msg::Guest(played) => core.guest(played),
            Msg::GuestLeft(player) => core.guest_left(player),
        }
        Garbage::default()
    }

    /// Memory that became free while rendering, such as a replaced sound that has finished ringing
    /// out. Hosts call this after every [`process`](Self::process), until it returns `None`, and
    /// drop the result away from the audio thread. If they do not, later calls to
    /// [`apply`](Self::apply) hand it over instead.
    pub fn take_garbage(&mut self) -> Option<Garbage> {
        self.core.take_garbage()
    }

    /// How late the player hears the engine: whatever is played or pressed from now on answers what was
    /// made so many seconds before the next processed frame. That is the way of the sound to the ear
    /// and, as far as the host knows it, the way of the note or the tap from the hand to here. Up to one
    /// second counts.
    ///
    /// It makes no difference to what sounds. Live notes sound with the next frame whatever it is, but
    /// in [`EngineEvent::Performed`] and in recordings they stand where the player heard the song. If the
    /// song has gone round the cycle since, then during a recording the ticks of these events, and that of
    /// [`EngineEvent::RecordStopped`], count on past the end of the cycle: one whole cycle is added for
    /// every time.
    pub fn set_hearing_delay(&mut self, secs: f64) {
        self.core.set_hearing_delay(secs);
    }

    /// One complete MIDI message from hardware, sounding from the next processed frame.
    pub fn midi(&mut self, bytes: &[u8]) {
        self.midi_at(bytes, 0.0);
    }

    /// One complete MIDI message from hardware that arrived `ago_secs` before the next processed frame.
    /// Keeps guitar timing windows anchored to arrival time instead of snapping to block boundaries.
    pub fn midi_at(&mut self, bytes: &[u8], ago_secs: f64) {
        let Self { input, core, .. } = self;
        let ago = if ago_secs.is_finite() {
            ago_secs.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let at = (core.seconds() - ago).max(0.0);
        input.feed(bytes, at, &mut |e| core.on_input(e));
    }

    /// The MIDI device went away: end its notes.
    pub fn midi_disconnected(&mut self) {
        let Self { input, core, .. } = self;
        input.release_all(&mut |e| core.on_input(e));
        core.on_input(InputEvent::Pedal(false));
        core.end_guitar_notes();
    }

    /// Render any number of frames, overwriting both slices.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.render(None, l, r);
    }

    /// Like [`process`](Self::process), with a guitar or anything else plugged into an audio input.
    /// It is heard through the armed track if that has a sound made from it
    /// ([`VoiceParams::Live`]), and nowhere while the tuner is open.
    ///
    /// `input` is the left and right side of the same stretch of time, as long as `l` and `r`; pass a
    /// mono input twice. Where it is shorter there is silence.
    pub fn process_with_input(&mut self, input: [&[f32]; 2], l: &mut [f32], r: &mut [f32]) {
        self.render(Some(input), l, r);
    }

    fn render(&mut self, input: Option<[&[f32]; 2]>, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        l[n..].fill(0.0);
        r[n..].fill(0.0);
        self.core.process(input, &mut l[..n], &mut r[..n]);
    }

    /// Take the next queued event, oldest first.
    pub fn poll_event(&mut self) -> Option<EngineEvent> {
        self.core.events.pop()
    }

    /// Snapshot for drawing; resets the peak meters.
    pub fn status(&mut self) -> EngineStatus {
        let mut status = EngineStatus {
            strings: self.input.strings(),
            keys: self.input.keys(),
            mode: self.input.mode(),
            mode_known: self.input.mode_known(),
            bend_range: self.input.bend_range(),
            high_first: self.input.high_first(),
            load: self.load,
            ..EngineStatus::default()
        };
        self.core.fill_status(&mut status);
        status
    }

    /// The host measures its own callback time and reports the share used, 0..=1.
    pub fn set_load(&mut self, load: f32) {
        self.load = if load.is_finite() {
            load.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
}
