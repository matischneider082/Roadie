//! Play, record, rewind: what each button means in each state.

use crate::{regions::MAX_TICK, Session};
use rh_model::*;

/// How many status snapshots may still show the state from before a command.
const PATIENCE: u8 = 4;

/// What the engine is doing, as far as we know. Commands take effect a moment after they are sent,
/// so the expected state counts until the engine has caught up. That way a quick double tap works.
pub struct Transport {
    state: TransportState,
    tick: f64,
    /// Where playback began and will return to.
    origin: Tick,
    /// Recording began from a stop, so it ends with one.
    from_stop: bool,
    /// Counts starts, stops and jumps.
    run: u32,
    patience: u8,
}

impl Default for Transport {
    fn default() -> Self {
        let state = TransportState::Stopped;
        Self {
            state,
            tick: 0.0,
            origin: 0,
            from_stop: true,
            run: 0,
            patience: 0,
        }
    }
}

impl Transport {
    pub fn tick(&self) -> Tick {
        self.tick.max(0.0).round() as Tick
    }

    /// The same, exactly.
    pub fn place(&self) -> f64 {
        self.tick.max(0.0)
    }

    pub fn run(&self) -> u32 {
        self.run
    }

    /// The playhead is moving through the song.
    pub fn rolling(&self) -> bool {
        matches!(
            self.state,
            TransportState::Playing | TransportState::Recording
        )
    }

    /// Recording, or about to.
    pub fn recording(&self) -> bool {
        use TransportState::*;
        matches!(self.state, CountIn | Recording | Waiting)
    }

    /// A new song was loaded, which stops the engine.
    pub fn reset(&mut self) {
        self.origin = 0;
        self.expect(TransportState::Stopped, 0);
    }

    fn expect(&mut self, state: TransportState, tick: Tick) {
        self.state = state;
        self.tick = tick as f64;
        self.run = self.run.wrapping_add(1);
        self.patience = PATIENCE;
    }

    pub fn observe(&mut self, status: &EngineStatus) {
        let kind = |state| match state {
            TransportState::Stopped => 0,
            TransportState::Playing => 1,
            _ => 2,
        };
        let same_place =
            self.state != TransportState::Stopped || (status.tick - self.tick).abs() <= 1.0;
        let caught_up = kind(status.state) == kind(self.state) && same_place;
        if self.patience > 0 && !caught_up {
            self.patience -= 1;
            return;
        }
        let was_rolling = self.rolling();
        self.patience = 0;
        self.state = status.state;
        self.tick = if status.tick.is_finite() {
            status.tick
        } else {
            0.0
        };
        if self.rolling() != was_rolling {
            self.run = self.run.wrapping_add(1);
        }
    }

    pub fn recording_started(&mut self, tick: Tick) {
        if !self.rolling() {
            self.run = self.run.wrapping_add(1);
        }
        self.state = TransportState::Recording;
        self.tick = tick as f64;
    }

    /// The recording has jumped back to the start of the cycle.
    pub fn went_round(&mut self, start: Tick) {
        if self.state == TransportState::Recording {
            self.tick = start as f64;
        }
    }

    /// Recording ended without us asking.
    pub fn recording_stopped(&mut self) {
        if self.state == TransportState::Recording {
            self.state = TransportState::Playing;
        }
    }
}

impl Session {
    /// Include commands in flight so rapid play and stop requests stay idempotent.
    pub fn transport_position(&self) -> (TransportState, Tick) {
        (self.transport.state, self.transport.tick())
    }

    pub(crate) fn play_stop(&mut self) -> Vec<EngineCmd> {
        if self.transport.state != TransportState::Stopped {
            return self.stop_at(self.transport.origin);
        }
        let tick = self.transport.tick();
        self.transport.origin = tick;
        self.transport.expect(TransportState::Playing, tick);
        vec![EngineCmd::Play]
    }

    fn stop_at(&mut self, tick: Tick) -> Vec<EngineCmd> {
        self.transport.expect(TransportState::Stopped, tick);
        vec![EngineCmd::Stop, EngineCmd::Seek { tick }]
    }

    pub(crate) fn toggle_record(&mut self) -> Vec<EngineCmd> {
        if self.transport.recording() {
            self.finish_recording()
        } else {
            self.record(TransportState::CountIn, EngineCmd::Record)
        }
    }

    /// Pressing it again gives up waiting, or finishes the take.
    pub(crate) fn record_on_first_note(&mut self) -> Vec<EngineCmd> {
        if self.transport.recording() {
            self.finish_recording()
        } else {
            self.record(TransportState::Waiting, EngineCmd::RecordOnFirstNote)
        }
    }

    fn record(&mut self, from_stop: TransportState, cmd: EngineCmd) -> Vec<EngineCmd> {
        if self.view.armed.is_none() {
            self.view.notice = Some("Add a track first, then record onto it.".into());
            return vec![];
        }
        let mut cmds = Vec::from_iter(self.close_tuner());
        let tick = self.transport.tick();
        self.transport.from_stop = !self.transport.rolling();
        if self.transport.from_stop {
            self.transport.origin = tick;
            self.transport.expect(from_stop, tick);
            cmds.push(cmd);
        } else {
            // The song is running, so there is nothing to wait for.
            self.transport.expect(TransportState::Recording, tick);
            cmds.push(EngineCmd::Record);
        }
        cmds
    }

    fn finish_recording(&mut self) -> Vec<EngineCmd> {
        if self.transport.from_stop {
            return self.stop_at(self.transport.origin);
        }
        self.transport
            .expect(TransportState::Playing, self.transport.tick());
        vec![EngineCmd::PunchOut]
    }

    pub(crate) fn rewind(&mut self) -> Vec<EngineCmd> {
        let cycle = self.view.project.cycle;
        let past_start = cycle.on && self.transport.tick() > cycle.start;
        let target = if past_start { cycle.start } else { 0 };
        if self.transport.recording() {
            return self.stop_at(target);
        }
        self.seek(target)
    }

    pub(crate) fn seek(&mut self, tick: Tick) -> Vec<EngineCmd> {
        let state = self.transport.state;
        if matches!(state, TransportState::Recording | TransportState::CountIn) {
            self.view.notice = Some("Finish recording before moving the playhead.".into());
            return vec![];
        }
        let tick = tick.clamp(0, MAX_TICK);
        self.transport.origin = tick;
        self.transport.expect(state, tick);
        vec![EngineCmd::Seek { tick }]
    }
}
