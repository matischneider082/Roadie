//! What an interface draws.

use crate::notes::NoteName;
use rh_model::STRINGS;
use serde::Serialize;

/// Everything there is to show, ready to draw. Ask for one per frame with
/// [`Tuner::reading`](crate::Tuner::reading).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub source: Source,
    pub state: State,
    /// The string being tuned, 1..=6, or 0 when there is none or it does not matter.
    pub string: u8,
    /// The note to reach. Of no meaning while `state` is [`State::Waiting`] and `string` is 0.
    pub note: NoteName,
    /// Measured frequency; 0 when nothing has been heard.
    pub hz: f32,
    /// The frequency to reach.
    pub target_hz: f32,
    /// Distance from the target, eased like a good needle: quick when far away, calm when close.
    /// Beyond 100 the string is off by whole semitones.
    pub cents: f32,
    /// Strobe pattern position in turns, 0..1. It stands still when the string is in tune, rises
    /// while the string is sharp and falls while it is flat, one turn a second for every 20 cents.
    pub strobe: f32,
    /// What to do, when there is something to do.
    pub turn: Turn,
    /// How much of the time needed at the right pitch has passed, 0..=1. At 1 it counts as tuned.
    pub hold: f32,
    /// Loudness for a meter, 0..=1.
    pub level: f32,
    /// Seconds since the string was last heard, 0 while it sounds. For fading the needle.
    pub age: f32,
    pub hint: Hint,
    /// The whole guitar at a glance; index 0 is string 1 (high e).
    pub strings: [StringState; STRINGS],
    /// All six strings were in tune when last heard.
    pub all_in_tune: bool,
}

/// Where the pitch comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The guitar measures its own strings.
    #[default]
    Guitar,
    /// A microphone or audio input.
    Microphone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Nothing to show yet: "Pluck a string".
    #[default]
    Waiting,
    /// A string sounds and is not where it should be.
    Off,
    /// Close enough, but not yet for long enough. See [`Reading::hold`].
    Close,
    InTune,
}

/// Which way to turn the peg.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Turn {
    #[default]
    None,
    /// Too low.
    Tighten,
    /// Too high.
    Loosen,
}

impl Turn {
    pub const ALL: [Self; 3] = [Self::None, Self::Tighten, Self::Loosen];

    /// The word to show, empty when there is nothing to do.
    pub fn word(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Tighten => "Tighten",
            Self::Loosen => "Loosen",
        }
    }
}

/// Something the player may have missed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "type", content = "value")]
pub enum Hint {
    #[default]
    None,
    /// The string seems to be held down at this fret.
    Fretted(u8),
    /// One string was chosen, and another one was plucked.
    OtherString(u8),
    /// The guitar's switch is on I, where it does not say which string is which.
    UseSwitchTwo,
    /// The guitar sends notes but no pitch bends, so there is no telling how far off they are.
    NoPitch,
    /// Nothing has come from the guitar for a while. It may ignore a string that is far too low.
    Unheard,
    /// Every string is off by the same number of semitones: another tuning, or a capo.
    AllShifted(i8),
}

impl Hint {
    /// A sentence for the player, empty for [`Hint::None`].
    pub fn text(self) -> String {
        match self {
            Self::None => String::new(),
            Self::Fretted(fret) => {
                format!("That sounds like fret {fret}. Pluck the open string.")
            }
            Self::OtherString(string) => format!(
                "That was string {string}. Pluck the chosen string, or let the tuner choose."
            ),
            Self::UseSwitchTwo => {
                "Move the switch on the guitar to II, so that each string can be heard on its own."
                    .into()
            }
            Self::NoPitch => {
                "The guitar does not send exact notes. Turn on pitch bends in its settings (Pitch Bend Send on a Jamstik), or use the microphone."
                    .into()
            }
            Self::Unheard => {
                "Nothing heard yet. The guitar may ignore a string that is far too loose: tighten it a little, or use the microphone."
                    .into()
            }
            Self::AllShifted(by) => {
                let (much, unit) = (by.unsigned_abs(), if by.abs() == 1 { "semitone" } else { "semitones" });
                let side = if by < 0 { "low" } else { "high" };
                format!("All strings are {much} {unit} too {side}. If you want it that way, choose that tuning instead.")
            }
        }
    }
}

/// The last thing known about one string.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StringState {
    /// The note of the open string.
    pub note: NoteName,
    /// False until this string has been heard.
    pub known: bool,
    /// Sounding right now.
    pub live: bool,
    pub in_tune: bool,
    /// Distance from its target when last heard.
    pub cents: f32,
}
