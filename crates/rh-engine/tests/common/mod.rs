//! An engine with a UI thread's manners, for tests.
#![allow(dead_code)] // each test file uses a different part

use rh_engine::{prepare, Engine};
use rh_model::*;

pub const RATE: f32 = 48_000.0;

pub struct Rig {
    pub engine: Engine,
    /// Frames rendered so far.
    pub frames: usize,
    /// Everything heard so far, left channel.
    pub heard: Vec<f32>,
}

impl Rig {
    pub fn new(project: EngineProject) -> Self {
        let mut rig = Self {
            engine: Engine::new(RATE),
            frames: 0,
            heard: vec![],
        };
        rig.cmd(EngineCmd::Load { project });
        rig
    }

    pub fn cmd(&mut self, cmd: EngineCmd) {
        drop(self.engine.apply(prepare(cmd, RATE)));
    }

    /// Render `frames` in blocks of `block`.
    pub fn run_in(&mut self, frames: usize, block: usize) {
        let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
        let mut left = frames;
        while left > 0 {
            let n = left.min(block);
            self.engine.process(&mut l[..n], &mut r[..n]);
            assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() <= 1.0));
            self.heard.extend(&l[..n]);
            while self.engine.take_garbage().is_some() {}
            left -= n;
        }
        self.frames += frames;
    }

    pub fn run(&mut self, frames: usize) {
        self.run_in(frames, 480);
    }

    pub fn run_secs(&mut self, secs: f64) {
        self.run((secs * RATE as f64).round() as usize);
    }

    pub fn status(&mut self) -> EngineStatus {
        self.engine.status()
    }

    pub fn voices(&mut self) -> u16 {
        self.status().voices
    }

    pub fn events(&mut self) -> Vec<EngineEvent> {
        std::iter::from_fn(|| self.engine.poll_event()).collect()
    }

    pub fn touch(&mut self, id: u32, key: u8) {
        self.cmd(EngineCmd::TouchOn {
            id,
            key,
            vel: 100,
            string: 0,
        });
    }

    pub fn lift(&mut self, id: u32) {
        self.cmd(EngineCmd::TouchOff { id });
    }

    /// Player `player` did something on track `track`, which they heard at `tick`.
    pub fn guest(&mut self, player: u8, track: TrackId, tick: f64, later: bool, ev: PerfEvent) {
        self.guest_hearing(Hearing::Now, player, track, tick, later, ev);
    }

    /// The same, when that is not the song as it goes now.
    pub fn guest_hearing(
        &mut self,
        hearing: Hearing,
        player: u8,
        track: TrackId,
        tick: f64,
        later: bool,
        ev: PerfEvent,
    ) {
        self.cmd(EngineCmd::Guest {
            player,
            track,
            tick,
            later,
            hearing,
            ev,
        });
    }
}

pub fn strike(note: NoteId, key: u8) -> PerfEvent {
    PerfEvent::On {
        note,
        key,
        vel: 100,
        string: 0,
    }
}

/// Short names for events, so that a sequence of them reads like a sentence. Leaves out the pedal,
/// which is also reported as a controller.
pub fn story(events: &[EngineEvent]) -> Vec<String> {
    let is_pedal = |e: &&EngineEvent| {
        matches!(
            e,
            EngineEvent::Control {
                trigger: Trigger::Cc { number: 64, .. },
                ..
            }
        )
    };
    events
        .iter()
        .filter(|e| !is_pedal(e))
        .map(|e| match e {
            EngineEvent::Performed {
                tick,
                recording,
                ev,
                ..
            } => {
                let mark = if *recording { "*" } else { "" };
                match ev {
                    PerfEvent::On { key, .. } => format!("on {key} @{tick:.0}{mark}"),
                    PerfEvent::Off { .. } => format!("off @{tick:.0}{mark}"),
                    PerfEvent::Bend { semis, .. } => format!("bend {semis} @{tick:.0}{mark}"),
                    PerfEvent::Expr { value, .. } => format!("expr {value} @{tick:.0}{mark}"),
                }
            }
            EngineEvent::RecordStarted { tick } => format!("start @{tick}"),
            EngineEvent::RecordStopped { tick } => format!("stop @{tick}"),
            EngineEvent::CycleWrapped => "wrap".into(),
            EngineEvent::Guest {
                player,
                track,
                tick,
                recording,
                ev,
            } => {
                let mark = if *recording { "*" } else { "" };
                let what = match ev {
                    PerfEvent::On { key, .. } => format!("on {key}"),
                    PerfEvent::Off { note } => format!("off #{note}"),
                    other => format!("{other:?}"),
                };
                format!("{player}/{track} {what} @{tick:.0}{mark}")
            }
            other => format!("{other:?}"),
        })
        .collect()
}

/// One organ voice: it sounds at full level for exactly as long as a note is held.
pub fn organ() -> Patch {
    Patch {
        id: "test-organ".into(),
        name: "Test organ".into(),
        category: Category::Organ,
        blurb: String::new(),
        layers: vec![Layer {
            voice: VoiceParams::Organ(OrganParams::default()),
            level: 0.6,
            transpose: 0,
            pan: 0.0,
        }],
        dirt: Default::default(),
        bypass: Default::default(),
        shape: Default::default(),
        motion: MotionKind::None,
        macros: [0.5, 0.0, 0.0, 0.0, 0.0, 0.0],
        play: PlayStyle::default(),
        gain_db: 0.0,
    }
}

pub fn on(tick: Tick, note: NoteId, key: u8) -> SeqEvent {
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

pub fn off(tick: Tick, note: NoteId) -> SeqEvent {
    SeqEvent {
        tick,
        ev: PerfEvent::Off { note },
    }
}

pub fn track(id: TrackId, events: Vec<SeqEvent>) -> EngineTrack {
    EngineTrack {
        id,
        patch: organ(),
        mix: Mix::default(),
        events,
    }
}

/// 120 bpm in 4/4, so a beat is 24000 frames; silent metronome, no count-in, first track armed.
pub fn project(tracks: Vec<EngineTrack>) -> EngineProject {
    EngineProject {
        tempo: 120.0,
        time_sig: TimeSig::default(),
        cycle: Cycle::default(),
        metronome: Metronome {
            on: false,
            on_while_recording: false,
            count_in_bars: 0,
            volume: 0.6,
        },
        master_volume: 0.8,
        armed: tracks.first().map(|t| t.id),
        tracks,
        input: InputConfig::default(),
    }
}
