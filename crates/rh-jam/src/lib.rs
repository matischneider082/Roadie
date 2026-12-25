//! The rules of a live session (docs/develop/live-session-protocol.md), without network, clock or randomness: the caller
//! passes in the time, random bytes and what arrived, and gets back what to send and what to do.
//!
//! On the host's computer, [`Host`] is the whole session. For each connection the app moves text
//! between a socket and the host; everything else it does with [`Host::next_event`]:
//!
//! ```text
//! socket --text--> Host::receive        Host::next_message --text--> socket
//! host's session and engine --------->  Host::follow_song, follow_transport, on_engine_event
//! the panel: yes, no, mute, remove -->  Host::let_in, turn_away, mute, remove, set_rights ...
//! Host::next_event ------------------>  knock at the door, wish to do, command for the engine
//! ```
//!
//! On a guest's computer, [`Clock`] finds out what time it is on the host's, [`JamTransport`] where
//! the song is at that time, and [`delta::apply`] keeps the copy of the song up to date. The
//! browser does the same in TypeScript.
//!
//! Everything from the network is hostile until [`Host::receive`] has checked it: size, rate, shape,
//! ranges and rights, in that order.

mod clock;
pub mod delta;
#[cfg(test)]
mod dice;
#[cfg(test)]
mod fixtures;
mod host;
mod limits;
mod messages;
mod names;
mod outbox;
mod rights;
mod secret;
mod song;
mod transport;
mod voices;

pub use clock::{Clock, Pace};
pub use delta::{Edit, Step};
pub use host::{Entry, Event, Host, Knock, Outgoing, Problem};
pub use messages::*;
pub use rights::Rights;
pub use secret::Secret;
pub use song::GuestView;
pub use transport::JamTransport;

/// Milliseconds on one computer's own steady clock, counted from any moment that stays the same.
pub type Ms = f64;

/// Names a connection. The app chooses them and never uses one twice.
pub type ConnId = u64;
