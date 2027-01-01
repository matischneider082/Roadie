use crate::{Cycle, Macros, Metronome, Mix, NoteId, Patch, Tick, TimeSig, TrackId, MAX_TRACKS};
use serde::{Deserialize, Serialize};

/// Guitarists' string numbers 1..=6; index 0 of per-string arrays is string 1 (high e).
pub const STRINGS: usize = 6;

// ---------------------------------------------------------------- to the engine

/// What the document layer asks of the audio engine. Produced by `rh-session`, consumed by
/// `rh-engine` (via `prepare`, off the audio thread).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EngineCmd {
    /// Replace everything. Stops playback.
    Load {
        project: EngineProject,
    },
    /// A practice loop with its own clock, outside the project and its transport.
    PreviewGroove {
        track: EngineTrack,
        bpm: f32,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        ticks: Tick,
    },
    StopGroove,
    /// Add a track, or replace the one with this id.
    PutTrack {
        track: EngineTrack,
    },
    RemoveTrack {
        id: TrackId,
    },
    SetPatch {
        id: TrackId,
        patch: Patch,
    },
    /// Replace a track's sequence; safe during playback.
    SetEvents {
        id: TrackId,
        events: Vec<SeqEvent>,
    },
    SetMix {
        id: TrackId,
        mix: Mix,
    },
    SetMacro {
        id: TrackId,
        index: u8,
        value: f32,
    },
    SetTempo {
        bpm: f32,
    },
    SetTimeSig {
        sig: TimeSig,
    },
    SetCycle {
        cycle: Cycle,
    },
    SetMetronome {
        metronome: Metronome,
    },
    SetMaster {
        volume: f32,
    },
    /// The track that live playing sounds on and records to.
    SetArmed {
        id: Option<TrackId>,
    },
    SetInput {
        config: InputConfig,
    },
    /// Mute live playing and stop reporting it as performed, but keep `EngineStatus::strings` alive.
    SetTuner {
        on: bool,
    },
    Play,
    Stop,
    /// Start recording. From a stop this honours the count-in; while playing it punches in.
    Record,
    /// Arm recording that begins, without a count-in, on the first note played.
    RecordOnFirstNote,
    /// Leave recording but keep playing.
    PunchOut,
    Seek {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        tick: Tick,
    },
    /// Silence everything now.
    Panic,
    /// On-screen playing. `id` identifies the finger; reuse is allowed after `TouchOff`.
    TouchOn {
        id: u32,
        key: u8,
        vel: u8,
        string: u8,
    },
    TouchBend {
        id: u32,
        semis: f32,
    },
    TouchOff {
        id: u32,
    },
    /// Somebody else in a live session played (see docs/develop/live-session-protocol.md). Note ids are that player's own.
    Guest {
        /// 1..=15.
        player: u8,
        track: TrackId,
        /// The musical position at which the player heard their note. It is recorded there.
        tick: f64,
        /// Sound it one cycle later, exactly in time, instead of right away. Only while cycling.
        later: bool,
        /// Which recording it can belong to. Not said means `now`.
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(optional, as = "Option<_>"))]
        hearing: Hearing,
        ev: PerfEvent,
    },
    /// End everything this player is still holding and forget what was to sound later.
    GuestLeft {
        player: u8,
    },
}

/// What somebody in a live session was hearing when they played. Their notes take a moment to arrive,
/// and by then the song may have stopped, jumped or started again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Hearing {
    /// The song as it goes now.
    #[default]
    Now,
    /// The song before it last stopped or jumped. This belongs to what was recorded then, and to
    /// nothing since.
    Before,
    /// Nothing that anybody records: the song stood still, or has been somewhere else since.
    Apart,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EngineProject {
    pub tempo: f32,
    pub time_sig: TimeSig,
    pub cycle: Cycle,
    pub metronome: Metronome,
    pub master_volume: f32,
    pub armed: Option<TrackId>,
    pub tracks: Vec<EngineTrack>,
    pub input: InputConfig,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EngineTrack {
    pub id: TrackId,
    pub patch: Patch,
    pub mix: Mix,
    /// Sorted by tick; at equal ticks `Off` comes before `On`.
    pub events: Vec<SeqEvent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SeqEvent {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub tick: Tick,
    pub ev: PerfEvent,
}

/// One thing that happens to a note, live or sequenced.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PerfEvent {
    On {
        note: NoteId,
        key: u8,
        vel: u8,
        string: u8,
    },
    Off {
        note: NoteId,
    },
    /// Absolute offset from the note's key, in semitones.
    Bend {
        note: NoteId,
        semis: f32,
    },
    /// String envelope, 0..=1.
    Expr {
        note: NoteId,
        value: f32,
    },
}

// ---------------------------------------------------------------- guitar input

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct InputConfig {
    pub mode: ModeSetting,
    /// Semitones; `None` follows the mode (2 for I and II, 48 for III) or an RPN 0 message.
    pub bend_range: Option<f32>,
    /// 1..=16, for Multi and Single. MPE is fixed at strings on 2..=7.
    pub first_channel: u8,
    pub string_order: StringOrder,
    /// Open notes for strings 1..=6 (index 0 is the high e). Standard is [64, 59, 55, 50, 45, 40].
    pub tuning: [u8; STRINGS],
    pub cleanup: Cleanup,
    pub feel: PickFeel,
    pub transpose: i8,
    /// Let the string envelope (CC11, CC7, CC71 or channel pressure) shape notes.
    pub envelope: bool,
    /// Controller 64 holds notes. The session switches it off while that pedal has learned a command.
    pub sustain_pedal: bool,
    /// Double-pluck high frets on the two lowest strings to control the app. See [`RemoteCommand`].
    pub fret_remote: bool,
}
impl Default for InputConfig {
    fn default() -> Self {
        Self {
            mode: ModeSetting::Auto,
            bend_range: None,
            first_channel: 1,
            string_order: StringOrder::Auto,
            tuning: [64, 59, 55, 50, 45, 40],
            cleanup: Cleanup::Light,
            feel: PickFeel::Auto,
            transpose: 0,
            envelope: true,
            sustain_pedal: true,
            fret_remote: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum ModeSetting {
    #[default]
    Auto,
    Single,
    Multi,
    Mpe,
}

/// Which string is on the first of the string channels. The Jamstik Core this was tested with has the
/// high e on channel 1 and the low E on channel 6 in position II, the reverse of its manual.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum StringOrder {
    #[default]
    Auto,
    LowFirst,
    HighFirst,
}

/// The Jamstik Core's three-way switch. Also describes ordinary MIDI keyboards (`Single`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum GuitarMode {
    /// Switch I: everything on one channel, bend range 2.
    #[default]
    Single,
    /// Switch II: one channel per string, six in a row (see [`StringOrder`]), bend range 2.
    Multi,
    /// Switch III: strings on channels 2..=7 (see [`StringOrder`]), bend range 48, string envelope on.
    Mpe,
}

/// How hard to filter the ghost notes MIDI guitars produce. Adds no latency at any level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Cleanup {
    Off,
    #[default]
    Light,
    Medium,
    Strong,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum PickFeel {
    /// Learns how hard this player picks and spreads that over the whole range.
    #[default]
    Auto,
    /// Light picking still speaks up.
    Soft,
    Natural,
    /// Needs a firm pick for loud notes.
    Firm,
    /// Every note equally loud.
    Even,
}

/// Things a player can trigger without touching the screen: by footswitch or any learned MIDI
/// message, or with the fret remote (two plucks of the same fret on the low E or the A string within 500 ms).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum RemoteCommand {
    /// Fret 20 on the low E.
    Record,
    /// Fret 19.
    PlayStop,
    /// Fret 18.
    Undo,
    /// Fret 17.
    NextSound,
    /// Fret 16.
    PrevSound,
    /// Fret 15.
    Capture,
    ToggleCycle,
    ToggleClick,
    Rewind,
    NextTrack,
    PrevTrack,
    Macro1,
    Macro2,
    Macro3,
    Macro4,
    Macro5,
    Macro6,
    TrackVolume,
    /// Open or close the tuner.
    Tuner,
    /// Footswitches of the pedalboard, left to right: leveler, dirt, amp, motion, echo, space. Frets 15 to 20 on the
    /// A string.
    Stomp1,
    Stomp2,
    Stomp3,
    Stomp4,
    Stomp5,
    Stomp6,
}

// ---------------------------------------------------------------- from the engine

/// Queued facts the document layer must not miss. Poll and pass to `Session::on_event`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EngineEvent {
    /// Everything played live, whether or not it is being recorded.
    Performed {
        /// Seconds since the engine started; runs even while stopped.
        time: f64,
        /// Where in the song the player heard it; meaningful while playing. In a cycle that is being recorded it
        /// can lie past the end, by one round for each time the song has gone round since.
        tick: f64,
        /// True when it should land in the recording.
        recording: bool,
        ev: PerfEvent,
    },
    RecordStarted {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        tick: Tick,
    },
    /// Cycle recording reached the end and jumped back; the pass that just ended is complete.
    CycleWrapped,
    /// A guest's note, reported so that it can be recorded into their track.
    Guest {
        player: u8,
        track: TrackId,
        tick: f64,
        recording: bool,
        ev: PerfEvent,
    },
    /// Recording ended at `tick`.
    RecordStopped {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        tick: Tick,
    },
    /// A controller moved that is not part of note expression; for learn and mappings.
    Control {
        trigger: Trigger,
        value: f32,
    },
    /// The fret remote fired.
    Remote {
        command: RemoteCommand,
    },
    ModeChanged {
        mode: GuitarMode,
    },
}

/// A MIDI message that can be mapped to a [`RemoteCommand`]. Channels are 1..=16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Trigger {
    Cc { channel: u8, number: u8 },
    Program { channel: u8, number: u8 },
}

impl Trigger {
    /// What a player calls it: by its name if every maker uses that number for the same thing. The browser app has the
    /// same words in `apps/web/src/ui/guitar/commands.ts`.
    pub fn name(self) -> String {
        match self {
            Self::Cc { number: 1, .. } => "Modulation wheel".into(),
            Self::Cc { number: 11, .. } => "Expression pedal".into(),
            Self::Cc { number: 64, .. } => "Sustain pedal".into(),
            Self::Cc { number, .. } => format!("Control {number}"),
            Self::Program { number, .. } => format!("Program {number}"),
        }
    }

    pub fn channel(self) -> u8 {
        match self {
            Self::Cc { channel, .. } | Self::Program { channel, .. } => channel,
        }
    }
}

/// Snapshot for drawing, taken about 60 times a second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: TransportState,
    pub tick: f64,
    /// Clicks left before recording starts; 0 when not counting in.
    pub count_in: u8,
    /// Peak since the last snapshot, linear, left and right.
    pub master_peak: [f32; 2],
    /// Same order as the engine's tracks; `id` 0 marks an unused slot.
    pub tracks: [TrackMeter; MAX_TRACKS],
    /// What each string is doing now; index 0 is string 1.
    pub strings: [StringLive; STRINGS],
    /// Every key sounding from live input, as a 128-bit set, lowest key in bit 0 of word 0.
    pub keys: [u32; 4],
    pub mode: GuitarMode,
    /// True once a guitar mode has been recognised from real MIDI.
    pub mode_known: bool,
    /// Semitones a full pitch bend stands for, as set or worked out.
    pub bend_range: f32,
    /// True when the first string channel is the high e.
    pub high_first: bool,
    #[serde(default)]
    pub previewing_groove: bool,
    /// Share of the available render time in use, 0..=1.
    pub load: f32,
    pub voices: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum TransportState {
    #[default]
    Stopped,
    CountIn,
    Playing,
    Recording,
    /// `RecordOnFirstNote` is waiting.
    Waiting,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TrackMeter {
    pub id: TrackId,
    pub peak: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StringLive {
    pub on: bool,
    pub key: u8,
    pub fret: u8,
    pub vel: u8,
    pub bend: f32,
    /// String envelope if the guitar sends one, otherwise 1 while held.
    pub level: f32,
}

impl Default for EngineStatus {
    fn default() -> Self {
        Self {
            state: TransportState::Stopped,
            tick: 0.0,
            count_in: 0,
            master_peak: [0.0; 2],
            tracks: [TrackMeter::default(); MAX_TRACKS],
            strings: [StringLive::default(); STRINGS],
            keys: [0; 4],
            mode: GuitarMode::Single,
            mode_known: false,
            bend_range: 2.0,
            high_first: false,
            previewing_groove: false,
            load: 0.0,
            voices: 0,
        }
    }
}

/// `[f32; 6]` of neutral macro positions.
pub const NEUTRAL_MACROS: Macros = [0.5, 0.0, 0.3, 0.25, 0.0, 0.5];
