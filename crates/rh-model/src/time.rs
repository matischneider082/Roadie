use serde::{Deserialize, Serialize};

/// Ticks per quarter note.
pub const PPQ: i64 = 960;
/// Musical position or length. Always relative to 4/4 quarter notes, never to samples.
pub type Tick = i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TimeSig {
    pub num: u8,
    /// 2, 4 or 8.
    pub den: u8,
}

impl Default for TimeSig {
    fn default() -> Self {
        Self { num: 4, den: 4 }
    }
}

impl TimeSig {
    pub fn beat_ticks(self) -> Tick {
        PPQ * 4 / self.den.max(1) as Tick
    }
    pub fn bar_ticks(self) -> Tick {
        self.beat_ticks() * self.num.max(1) as Tick
    }
}

/// `bpm` counts quarter notes per minute.
pub fn ticks_to_secs(ticks: f64, bpm: f32) -> f64 {
    ticks / PPQ as f64 * 60.0 / bpm.max(1.0) as f64
}

pub fn secs_to_ticks(secs: f64, bpm: f32) -> f64 {
    secs * bpm as f64 / 60.0 * PPQ as f64
}
