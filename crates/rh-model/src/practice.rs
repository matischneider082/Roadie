//! Practice data is transient and deliberately separate from the saved Project.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PracticeCue {
    pub time: f64,
    pub duration: f64,
    pub keys: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PracticePart {
    pub name: String,
    pub notes: Vec<PracticeCue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PracticeSong {
    pub id: String,
    pub name: String,
    /// Beats per minute in the score's meter.
    pub bpm: f32,
    pub beats: u8,
    /// Time in the recording of the first beat, in seconds.
    pub offset: f64,
    pub duration: f64,
    pub estimated: bool,
    pub parts: Vec<PracticePart>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PracticeSettings {
    pub part: usize,
    pub level: u8,
    pub speed: u8,
    pub guide: f32,
    /// One-based, inclusive. A last bar of zero means the end.
    pub first: u32,
    pub last: u32,
}

impl Default for PracticeSettings {
    fn default() -> Self {
        Self {
            part: 0,
            level: 0,
            speed: 100,
            guide: 0.4,
            first: 1,
            last: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PracticeChart {
    /// All times in seconds from the beginning of the count-in.
    pub cues: Vec<PracticeCue>,
    pub count_in: f64,
    pub bar: f64,
    pub duration: f64,
    pub first: u32,
    pub level: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PracticeProgress {
    pub hits: u32,
    pub total: u32,
    pub streak: u32,
    pub best: u32,
    pub accuracy: u8,
    pub feedback: String,
    pub weak: u32,
}
