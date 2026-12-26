//! What travels between the host's computer and a guest's browser: JSON text, one message each.
//!
//! ```text
//! guest                                   host
//! hello      ------------------------->   checks the secret
//!            <-------------------------   waiting         (the host is asked)
//!            <-------------------------   welcome         (or closed)
//! ping       ------------------------->
//!            <-------------------------   pong            (several times a second at first)
//! notes      ------------------------->   checked, passed on to everybody as notes
//! wish       ------------------------->   checked, done by the host's session
//!            <-------------------------   answer, then change to everybody
//! ```
//!
//! A page that follows these rules is never cut off:
//!
//! * Every `On` is followed by an `Off` for the same note, also when the player was muted or got
//!   another track in between. An `Off` for a note the host has ended already does no harm.
//! * Notes heard in different runs of the transport travel in different messages, each with its
//!   `run`. What was played before a `transport` arrived belongs to the run before it.
//! * A ping at least every few seconds. Whoever is silent for seven seconds loses the notes they hold.
//! * In a second at most 400 messages, 100 beginnings of notes, 1200 bends and string envelopes and
//!   40 wishes; for a moment it may be twice as much. Wishes beyond that are refused, the rest is
//!   dropped. No message over [`crate::Host::MAX_MESSAGE`] bytes.
//! * Whole numbers where the types in `rh-model` have them. A message that cannot be read is dropped
//!   and ends the player's notes; many of them end the connection.
//! * After a [`Change::seq`] that does not follow, or an [`Edit`](crate::Edit) that does not fit, connect again with
//!   the ticket.
//!
//! Times called `t0`, `t1`, `at` and so on are milliseconds on one computer's own steady clock:
//! `performance.now()` in a browser. Only [`crate::Clock`] relates two of them.
//!
//! TypeScript types: `cargo test -p rh-jam --features ts` with `TS_RS_EXPORT_DIR` set. It writes
//! the types of `rh-model` too, so export to an empty folder and copy the new ones.

use crate::{JamTransport, Rights};
use rh_model::{Action, PerfEvent, TrackId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Raise this when a message changes in a way that an older page would misread.
pub const PROTOCOL: u32 = 1;

/// Who somebody is in this session: 1 is the host, guests are 2 to [`MAX_PLAYERS`]. The same number
/// goes into `EngineCmd::Guest` on every computer.
pub type PlayerId = u8;

pub const HOST: PlayerId = 1;

/// The host included.
pub const MAX_PLAYERS: usize = 8;

// ---------------------------------------------------------------- guest to host

/// Everything a guest's page can say.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GuestMsg {
    /// Always the first message, sent once.
    Hello(Hello),
    /// Ask the host's session to do something. Answered by [`HostMsg::Answer`] with the same number.
    /// Send at most about 20 a second while dragging, and always the last position.
    Wish { id: u32, action: Action },
    /// Playing on the guest's own track. Send at once, or a few milliseconds' worth together.
    Notes {
        track: TrackId,
        notes: Vec<PlayedNote>,
        /// [`JamTransport::run`] of the transport their player was hearing. After a stop it tells
        /// what was still on its way from what is played while the song stands still. A page that
        /// leaves it out is believed to be up to date.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        run: Option<u32>,
    },
    /// Compare clocks. See [`crate::Clock::next_ping_ms`] for how often.
    Ping {
        n: u32,
        t0: f64,
        /// What the guest's [`crate::Clock`] has found out so far.
        link: Option<LinkReport>,
    },
    /// The guest's browser started or stopped making sound itself.
    MakesSound { on: bool },
    /// Going now. The place is free at once; the track stays for when they knock again.
    Leave,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    /// [`PROTOCOL`].
    pub protocol: u32,
    /// From the link, after the `#`.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub secret: Hidden,
    pub name: String,
    /// The sound they would like, by `Patch::id`.
    pub sound: Option<String>,
    /// Version of the page, only to be shown when something goes wrong.
    pub app: String,
    /// True when the browser makes the sound itself; false when the host's speakers do.
    pub makes_sound: bool,
    /// [`Welcome::ticket`] from before, to come back without asking again.
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub ticket: Option<Hidden>,
    /// True when connecting as a companion controller rather than a player.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub controller: bool,
}

/// One thing that happened to a note, and where in the song its player heard it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PlayedNote {
    pub tick: f64,
    pub ev: PerfEvent,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct LinkReport {
    /// One way, in milliseconds.
    pub delay_ms: f32,
    /// How much later than that messages sometimes are.
    pub jitter_ms: f32,
}

// ---------------------------------------------------------------- host to guest

/// Everything the host can say to a guest's page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum HostMsg {
    /// The link is right. Now a person has to say yes.
    Waiting { host: String },
    /// In. Everything needed to show and play the song. Nothing else is sent before it.
    Welcome(Box<Welcome>),
    /// Somebody came, left, was muted, got other rights, or the host changed a setting.
    /// Always the whole list.
    Players {
        players: Vec<JamPlayer>,
        settings: JamSettings,
    },
    /// What became of a wish.
    Answer { id: u32, refused: Option<Refusal> },
    /// The song changed. Every guest gets every change in the same order.
    Change(Change),
    /// The song started, stopped, jumped, or simply a reminder of where it is.
    Transport { transport: JamTransport },
    /// Somebody else played. Never sent to the player who did.
    Notes {
        player: PlayerId,
        track: TrackId,
        /// Sound them one cycle later instead of right away. For `EngineCmd::Guest::later`.
        later: bool,
        notes: Vec<PlayedNote>,
    },
    /// End everything this player is still holding: `EngineCmd::GuestLeft`.
    Silence { player: PlayerId },
    /// `t1` is when the ping arrived and `t2` when this left, both on the host's clock.
    Pong { n: u32, t0: f64, t1: f64, t2: f64 },
    /// The last message. The connection ends after it.
    Closed(Closed),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Welcome {
    pub protocol: u32,
    pub you: PlayerId,
    /// Keep it in this browser tab only. It opens the door again for ten minutes after a lost
    /// connection.
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub ticket: Hidden,
    pub players: Vec<JamPlayer>,
    pub settings: JamSettings,
    /// The next [`Change::seq`] is one higher.
    pub seq: u32,
    /// The whole song.
    #[cfg_attr(feature = "ts", ts(as = "rh_model::Project"))]
    pub project: Value,
    /// What else a guest's screen shows. See [`crate::GuestView`].
    #[cfg_attr(feature = "ts", ts(as = "crate::GuestView"))]
    pub view: Value,
    pub transport: JamTransport,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// Counts up by one. After a gap, reconnect with the ticket: something was lost.
    pub seq: u32,
    /// Who did it.
    pub by: PlayerId,
    /// For the guest's own engine.
    #[cfg_attr(feature = "ts", ts(as = "Vec<rh_model::EngineCmd>"))]
    pub cmds: Vec<Value>,
    /// For the guest's copy of the song. See [`crate::delta`].
    pub edits: Vec<crate::Edit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct JamPlayer {
    pub id: PlayerId,
    /// Unique in the session.
    pub name: String,
    /// `#rrggbb`, theirs for the whole session.
    pub color: String,
    /// The track they play on. A listener has none.
    pub track: Option<TrackId>,
    pub rights: Rights,
    /// The host has silenced them for now.
    pub muted: bool,
    pub makes_sound: bool,
    pub link: LinkQuality,
    /// One way to the host's computer. Rounded, and only updated now and then.
    pub delay_ms: Option<u16>,
    /// The host hears them one loop later rather than right away.
    pub later: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum LinkQuality {
    /// Not measured yet.
    #[default]
    New,
    /// Playing together right away feels natural.
    Good,
    /// Noticeably late.
    Fair,
    /// Far away or uneven.
    Poor,
    /// Not connected at the moment. Their place is kept for ten minutes.
    Away,
}

/// What the host decides for everybody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct JamSettings {
    /// What people may do when they come in.
    pub rights: Rights,
    /// Everyone can start and stop.
    pub everyone_transport: bool,
    pub timing: Timing,
}

/// When notes from other computers sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Timing {
    /// Right away between people who are near each other, one loop later otherwise.
    #[default]
    Auto,
    RightAway,
    /// Only while the cycle runs. Without one there is no next round, so right away.
    OneLoopLater,
}

/// Why a wish was not granted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub why: Why,
    /// The same in plain words, ready to be shown.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// They only listen.
    Listening,
    Muted,
    /// It belongs to somebody else, and they may only change their own track.
    NotYours,
    /// It changes the song for everybody, and they may only play.
    ChangesTheSong,
    /// Starting and stopping is the host's.
    Transport,
    /// Never possible from another computer.
    HostOnly,
    /// It is not in the song any more, or the numbers made no sense.
    Pointless,
    TooFast,
    /// The host's session said no; the text says why.
    Session,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Closed {
    pub why: ClosedWhy,
    /// In plain words, ready to be shown.
    pub text: String,
    /// Connecting again with the ticket, without asking anybody, is worth trying.
    pub come_back: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum ClosedWhy {
    WrongLink,
    /// Page and host speak different versions.
    OtherVersion,
    Full,
    /// The host said not now, or did not answer.
    NotNow,
    Removed,
    SessionEnded,
    /// The same person connected again somewhere else.
    MovedElsewhere,
    TooSlow,
    /// Too much, or things that make no sense.
    Misbehaved,
}

/// Text that must not end up in a log. Printing it for debugging shows dots.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Hidden(pub String);

impl fmt::Debug for Hidden {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("\"...\"")
    }
}
