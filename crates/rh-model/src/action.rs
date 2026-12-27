use crate::*;
use serde::{Deserialize, Serialize};

/// Everything a user can do. UIs never mutate a [`Project`]; they dispatch these to
/// `Session::dispatch`, which updates the document, records undo and returns [`EngineCmd`]s.
///
/// Continuous gestures (dragging a fader, moving a region) dispatch many times. Consecutive
/// actions on the same target merge into one undo step until [`Action::EndGesture`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Action {
    // Project
    NewProject {
        template: Template,
    },
    /// Load a `.roadie.json` file's text.
    LoadProject {
        json: String,
    },
    RenameProject {
        name: String,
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

    // Transport
    /// Space bar and the big button: start, or stop and return to where playback began.
    PlayStop,
    /// Record button: start recording, or finish the take. While playing it punches in and out.
    ToggleRecord,
    /// Start recording at the first note, no count-in.
    RecordOnFirstNote,
    Rewind,
    Seek {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        tick: Tick,
    },
    /// Turn what was just played, recorded or not, into a region.
    Capture,
    Panic,

    // Tracks
    AddTrack {
        preset: String,
    },
    DuplicateTrack {
        track: TrackId,
    },
    DeleteTrack {
        track: TrackId,
    },
    RenameTrack {
        track: TrackId,
        name: String,
    },
    MoveTrack {
        track: TrackId,
        to_index: u32,
    },
    /// Select a track; it becomes the one the guitar plays.
    ArmTrack {
        track: TrackId,
    },
    ArmNeighbour {
        offset: i32,
    },
    SetPreset {
        track: TrackId,
        preset: String,
    },
    /// Step through the sounds in catalog order, within the track's category when it is Drums.
    StepPreset {
        track: TrackId,
        offset: i32,
    },
    SetMacro {
        track: TrackId,
        index: u8,
        value: f32,
    },
    SetMix {
        track: TrackId,
        mix: Mix,
    },

    // Own sounds
    /// Give a track any sound, for example one a language model made. Out-of-range values are
    /// brought into range. Undo brings the previous sound back.
    SetSound {
        track: TrackId,
        patch: Patch,
    },
    /// Keep a sound under "My sounds" on this device. One with the same id is replaced; an id that is
    /// empty or belongs to a factory sound gets a new one.
    SaveSound {
        patch: Patch,
    },
    RenameSound {
        id: String,
        name: String,
    },
    DeleteSound {
        id: String,
    },
    /// Add sounds from a `.rhsound.json` file: one `Patch` or a list of them.
    ImportSounds {
        json: String,
    },

    // Regions
    AddRegion {
        track: TrackId,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        start: Tick,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        len: Tick,
    },
    /// Move to a time and track. Whatever it lands on is trimmed, split or removed.
    MoveRegion {
        region: RegionId,
        to_track: TrackId,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        start: Tick,
    },
    /// Drag the right edge. Going past the content loops it.
    ResizeRegion {
        region: RegionId,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        len: Tick,
    },
    /// Drag the left edge, hiding or revealing nothing: notes before the new start are dropped.
    TrimRegionStart {
        region: RegionId,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        start: Tick,
    },
    SplitRegion {
        region: RegionId,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        at: Tick,
    },
    /// Place a copy right after the original.
    DuplicateRegion {
        region: RegionId,
    },
    DeleteRegion {
        region: RegionId,
    },
    MuteRegion {
        region: RegionId,
        muted: bool,
    },
    QuantizeRegion {
        region: RegionId,
        quantize: Quantize,
    },
    TransposeRegion {
        region: RegionId,
        semitones: i8,
    },
    /// Start a temporary drum loop, or stop it with None. Never edits the song.
    PreviewGroove {
        groove: Option<String>,
    },
    /// Lay a drummer pattern on a drum track, creating the track if there is none.
    AddGroove {
        groove: String,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        start: Tick,
        bars: u16,
    },

    // Notes
    AddNote {
        region: RegionId,
        note: NewNote,
    },
    /// Replace notes with matching ids; used for moving, resizing and velocity.
    UpdateNotes {
        region: RegionId,
        notes: Vec<Note>,
    },
    DeleteNotes {
        region: RegionId,
        notes: Vec<NoteId>,
    },

    // Whole parts, each as one step, whatever regions they cover. Places and keys are those that are heard:
    // tidied, transposed, and in any repeat of a loop. Where a start changes, the timing that is heard is
    // written into the notes of the region, and its [`Region::quantize`] is switched off.
    /// Put notes on time, or behind it. A chord belongs to `from..to` when the grid line it is meant for does.
    TidyTrack {
        track: TrackId,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        from: Tick,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        to: Tick,
        tidy: Tidy,
        /// Leave the track as it is, muted, and tidy a copy of it on a new one.
        copy: bool,
    },
    /// Find the rhythm that a track, or one region of it, was played in, and pull the notes toward it by
    /// `strength`, 0..=1. Only [`Region::quantize`] changes: the playing is kept, and 0 brings it back.
    FixTiming {
        track: TrackId,
        region: Option<RegionId>,
        strength: f32,
    },
    /// Change or delete notes anywhere on a track. In a loop that changes every repeat.
    EditNotes {
        track: TrackId,
        edits: Vec<NoteEdit>,
    },
    /// Write notes onto a new track. Their starts count from the beginning of the song.
    AddPart {
        name: String,
        /// Boxed, or every action would be as large as this one.
        patch: Box<Patch>,
        notes: Vec<NewNote>,
        /// The new track takes the place of this one, which is muted: it gets its volume, and the guitar if
        /// that was there.
        mute: Option<TrackId>,
    },
    /// Name and mix of a track together.
    SetTrack {
        track: TrackId,
        name: String,
        mix: Mix,
    },

    // History
    Undo,
    Redo,
    EndGesture,

    // Guitar and remote control
    SetInput {
        config: InputConfig,
    },
    /// While the tuner is open, playing is shown but neither heard nor captured.
    SetTuner {
        open: bool,
    },
    /// The sounds of the song that is pinned on the screen. While there are any, "Next sound" and "Previous sound"
    /// on a pedal or the fret remote go round these. Empty when the song is let go. Not part of the song file.
    SetSoundRow {
        presets: Vec<String>,
    },
    /// The next controller message is bound to this command. `None` cancels.
    Learn {
        command: Option<RemoteCommand>,
    },
    RemoveMapping {
        trigger: Trigger,
    },
    RunRemote {
        command: RemoteCommand,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Template {
    /// One track with the Velvet Room keys, ready to play.
    JustPlay,
    /// Keys, bass, pad and a slow-soul drummer laid out over eight bars.
    SlowSoul,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct NewNote {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub start: Tick,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub len: Tick,
    pub key: u8,
    pub vel: u8,
    pub string: u8,
}

/// How [`Action::TidyTrack`] puts notes on time. Notes strummed together stay together.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Tidy {
    pub quantize: Quantize,
    /// The longest roll a chord may keep, from its first note to its last. 0 brings them all together.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub roll: Tick,
    /// Afterwards everything comes so much later. A laid-back player is behind the beat; negative is ahead.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub behind: Tick,
    /// Leave out notes that are so short and soft that the player hardly meant them. Never on drums.
    pub drop_touches: bool,
}

/// What changes about one note. What is `None` stays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct NoteEdit {
    pub id: NoteId,
    /// From the beginning of the song.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub start: Option<Tick>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub len: Option<Tick>,
    pub key: Option<u8>,
    pub vel: Option<u8>,
    pub delete: bool,
}

/// What a UI draws. Returned by every dispatch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub project: Project,
    /// Increases whenever `project` changes.
    pub revision: u32,
    pub armed: Option<TrackId>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// What Undo would revert, e.g. "Record take". Empty when there is nothing.
    pub undo_label: String,
    pub recording: Option<RecordingPreview>,
    /// True when [`Action::Capture`] would find something.
    pub can_capture: bool,
    pub input: InputConfig,
    pub mappings: Vec<Mapping>,
    pub learning: Option<RemoteCommand>,
    pub tuner: bool,
    /// Sounds the player kept, oldest first. They follow the factory sounds when stepping through.
    pub my_sounds: Vec<Patch>,
    /// One-off message for the user, already in plain words. Cleared by the next dispatch.
    pub notice: Option<String>,
}

/// The take in progress, for drawing it as it grows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RecordingPreview {
    pub track: TrackId,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub start: Tick,
    /// Starts are absolute here, not relative. Held notes have the length so far.
    pub notes: Vec<Note>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Mapping {
    pub trigger: Trigger,
    pub command: RemoteCommand,
}

/// Static lists a UI needs once at startup.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub patches: Vec<Patch>,
    pub grooves: Vec<GrooveInfo>,
    /// Recorded instruments a [`SampledParams`] can name.
    pub instruments: Vec<InstrumentInfo>,
    /// Sounds and drummers for playing along with a game's radio, station by station.
    pub stations: Vec<Station>,
    /// Songs and the sounds that suit them, for "Which song?".
    pub songs: Vec<SongTone>,
}

/// A song and what suits it. General advice, not a transcription.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SongTone {
    pub title: String,
    pub artist: String,
    /// [`Station::id`], or "score". A song that no station plays has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub station: Option<String>,
    /// A drummer pattern that fits, by [`GrooveInfo::id`]. A song on a station takes the station's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub groove: Option<String>,
    pub parts: Vec<StationSound>,
}

/// One radio station and what to play along with it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Station {
    pub id: String,
    /// The station's name, only to say which sounds go with it.
    pub name: String,
    /// What it plays, e.g. "80s pop".
    pub music: String,
    /// Best first.
    pub sounds: Vec<StationSound>,
    /// A drummer pattern that fits, by [`GrooveInfo::id`].
    pub groove: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StationSound {
    /// A song-specific variation of the factory preset. Use this id for playback and footswitches.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tone: Option<String>,
    /// [`Patch::id`].
    pub preset: String,
    pub role: StationRole,
    /// What to do with it, in a few words: "short chords off the beat".
    pub hint: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum StationRole {
    Chords,
    Lead,
    Bass,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct GrooveInfo {
    pub id: String,
    pub name: String,
    pub blurb: String,
    /// Tempo it was written for.
    pub tempo: f32,
}
