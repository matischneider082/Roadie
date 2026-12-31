use crate::{Patch, Tick, TimeSig, PPQ};
use serde::{Deserialize, Serialize};

pub type TrackId = u32;
pub type RegionId = u32;
pub type NoteId = u32;
pub type SectionId = u32;

pub const MAX_TRACKS: usize = 16;
pub const PROJECT_VERSION: u32 = 1;
/// Marks beyond this are left out when a song is read.
pub const MAX_SECTIONS: usize = 128;

/// The saved document. Both apps read and write the same `.roadie.json` file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub version: u32,
    pub name: String,
    pub tempo: f32,
    pub time_sig: TimeSig,
    pub cycle: Cycle,
    pub metronome: Metronome,
    /// 0..=1 fader position; 0.8 is unity. See [`fader_gain`].
    pub master_volume: f32,
    pub tracks: Vec<Track>,
    /// Verse, chorus and so on, sorted by start and no two at one place. A build from before 2027 does not
    /// know them: it plays the song and leaves them out when it saves.
    #[serde(default)]
    pub sections: Vec<Section>,
    /// Source of unique ids for tracks, regions, notes and sections.
    pub next_id: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Cycle {
    pub on: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub start: Tick,
    /// Exclusive.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub end: Tick,
}
impl Default for Cycle {
    fn default() -> Self {
        Self {
            on: false,
            start: 0,
            end: PPQ * 16,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Metronome {
    pub on: bool,
    /// Click while recording even when `on` is false.
    pub on_while_recording: bool,
    /// 0, 1 or 2.
    pub count_in_bars: u8,
    pub volume: f32,
}
impl Default for Metronome {
    fn default() -> Self {
        Self {
            on: false,
            on_while_recording: true,
            count_in_bars: 1,
            volume: 0.6,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: TrackId,
    pub name: String,
    /// The full sound, including the live macro values. `patch.id` names the preset it came from.
    pub patch: Patch,
    pub mix: Mix,
    /// Sorted by start. Regions on one track may not overlap.
    pub regions: Vec<Region>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Mix {
    /// 0..=1 fader position; 0.8 is unity.
    pub volume: f32,
    /// -1..=1.
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
}
impl Default for Mix {
    fn default() -> Self {
        Self {
            volume: 0.8,
            pan: 0.0,
            mute: false,
            solo: false,
        }
    }
}

/// Fader position to linear gain: 0 is silent, 0.8 is 0 dB, 1.0 is +6 dB.
pub fn fader_gain(pos: f32) -> f32 {
    let p = pos.clamp(0.0, 1.0);
    if p <= 0.0 {
        0.0
    } else if p >= 0.8 {
        10f32.powf((p - 0.8) / 0.2 * 6.0 / 20.0)
    } else {
        (p / 0.8).powi(3)
    }
}

/// Where a part of the song begins. It lasts until the next one, the last until the music ends. Marks belong
/// to time: moving regions leaves them where they are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub id: SectionId,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub start: Tick,
    /// Shown to the player. Empty means that no section goes on from here.
    pub name: String,
}

/// A block of notes on the timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Region {
    pub id: RegionId,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub start: Tick,
    /// Timeline length. Longer than `content_len` means the content loops to fill it.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub len: Tick,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub content_len: Tick,
    pub name: String,
    pub muted: bool,
    /// Applied at playback; the recorded timing is never lost.
    pub quantize: Quantize,
    pub transpose: i8,
    /// Sorted by start, then key. Starts are relative to the region.
    pub notes: Vec<Note>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Quantize {
    /// Grid in ticks; 0 is off. 960 = 1/4, 480 = 1/8, 320 = 1/8 triplet, 240 = 1/16, 160 = 1/16T.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub grid: Tick,
    /// 0..=1: how far notes move toward the grid.
    pub strength: f32,
    /// 0..=1: delays every second grid step, 1 being full triplet swing.
    pub swing: f32,
}
impl Default for Quantize {
    fn default() -> Self {
        Self {
            grid: 0,
            strength: 0.85,
            swing: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: NoteId,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub start: Tick,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub len: Tick,
    pub key: u8,
    /// 1..=127.
    pub vel: u8,
    /// 1..=6 as guitarists count them (6 is the low E), or 0 when it did not come from a string.
    pub string: u8,
    /// Pitch bends in semitones, times relative to the note start. Empty for a straight note.
    #[serde(default)]
    pub bends: Vec<Point>,
    /// String envelope 0..=1, times relative to the note start.
    #[serde(default)]
    pub expr: Vec<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Point {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub at: Tick,
    pub value: f32,
}
