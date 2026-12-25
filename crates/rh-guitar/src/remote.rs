//! The fret remote: two quick plucks of the same high fret on one of the two lowest strings run a command. The low E
//! has the transport and the sounds, the A string the six footswitches of the pedalboard.
//!
//! These frets do not sound while the remote is on, but they are played all the same: in chords far up the neck, in
//! runs that pass through, and by a guitar that hears a string an octave too high. A switch that goes off by itself
//! in the middle of a song is worse than one that has to be pressed again. So a pair only counts when nobody could
//! have meant it as music:
//!
//! * nothing else is played between the two plucks, on any string;
//! * the first one stands alone. It is not part of a strum, and the hand had the time to get there;
//! * the second one is not the first one ringing on, which is softer.

use rh_model::RemoteCommand;

/// The lowest of the six frets that belong to the remote.
const LOWEST: u8 = 15;

/// What two plucks of this fret do, counting strings as guitarists do: 5 is the A string and 6 the low E. `None`
/// for the rest of the neck, which is there to be played.
pub fn command(string: u8, fret: u8) -> Option<RemoteCommand> {
    use RemoteCommand::*;
    let commands = match string {
        5 => [Stomp1, Stomp2, Stomp3, Stomp4, Stomp5, Stomp6],
        6 => [Capture, PrevSound, NextSound, Undo, PlayStop, Record],
        _ => return None,
    };
    commands
        .get(usize::from(fret.checked_sub(LOWEST)?))
        .copied()
}

/// Two plucks this close are a command.
const WINDOW: f64 = 0.5;
/// Two this close are one pluck that the guitar reported twice.
const BOUNCE: f64 = 0.05;
/// Strings plucked this close together were strummed.
const STRUM: f64 = 0.05;
/// A hand that has just played needs at least this long to get to the remote.
const ON_ITS_WAY: f64 = 0.12;
/// Anything softer than this share of an ordinary note is a finger landing, not a pluck.
const SOFTEST: f32 = 0.3;
/// Softer than this share of the first pluck, the second one is still the first.
const FADED: f32 = 0.4;
const ROUNDING: f64 = 1e-6;

/// Somebody has plucked a string at one of the remote's frets.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pluck {
    pub string: u8,
    pub fret: u8,
    /// Its strength, compared with an ordinary note of this player on this string.
    pub share: f32,
    pub at: f64,
}

impl Pluck {
    fn place(self) -> (u8, u8) {
        (self.string, self.fret)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FretRemote {
    /// A pluck that still waits for its twin.
    first: Option<Pluck>,
    /// The string of the latest pluck, and when that was.
    latest: Option<(u8, f64)>,
    fired_at: f64,
    /// When something was played last that is no business of the remote's.
    played_at: f64,
}

impl FretRemote {
    pub const fn new() -> Self {
        Self {
            first: None,
            latest: None,
            fired_at: f64::NEG_INFINITY,
            played_at: f64::NEG_INFINITY,
        }
    }

    /// A pluck at a place that has a [`command`]. Returns it when this completes a pair.
    pub fn pluck(&mut self, new: Pluck) -> Option<RemoteCommand> {
        if new.share < SOFTEST || new.at - self.fired_at < BOUNCE {
            return None;
        }
        let before = self.latest.replace((new.string, new.at));
        let strummed = before
            .is_some_and(|(string, at)| string != new.string && new.at - at < STRUM - ROUNDING);
        if strummed {
            self.first = None;
            return None;
        }
        match self.first {
            Some(first)
                if first.place() == new.place() && new.at - first.at <= WINDOW + ROUNDING =>
            {
                if new.at - first.at < BOUNCE || new.share < first.share * FADED {
                    return None;
                }
                (self.first, self.fired_at) = (None, new.at);
                command(new.string, new.fret)
            }
            _ => {
                let has_time = new.at - self.played_at >= ON_ITS_WAY - ROUNDING;
                self.first = has_time.then_some(new);
                None
            }
        }
    }

    /// Whether a note of this strength, compared with an ordinary one, counts at all. A string that shakes along
    /// is softer.
    pub fn would_hear(&self, share: f32) -> bool {
        share >= SOFTEST
    }

    /// A note was played somewhere else, so a waiting pluck was music and not half of a pair.
    pub fn played(&mut self, now: f64) {
        (self.first, self.played_at) = (None, now);
    }

    /// Wait for nothing any more.
    pub fn forget(&mut self) {
        self.first = None;
    }
}
