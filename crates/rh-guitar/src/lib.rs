//! Turns raw MIDI from a Jamstik (or any controller) into clean per-string notes.
//! No allocation after construction; runs on the audio thread.
//!
//! [`GuitarInput::feed`] takes one MIDI message at a time and answers with [`InputEvent`]s. On the
//! way a message passes through:
//!
//! 1. `midi`: bytes to messages, bend range and MPE parameters.
//! 2. `detect`: which of the guitar's three modes this is, which channel is which string, and how
//!    far a bend goes.
//! 3. `remote`: plucks high on the two lowest strings that are commands, not notes.
//! 4. `cleanup`: ghost notes are dropped, along with everything that belongs to them.
//! 5. `held`: the notes now sounding, with their bends and envelopes.
//!
//! Three things are learned from the player while playing: `picking` how hard they pick, so that
//! `cleanup` knows what is soft for them and `feel` can use a sound's whole range, and `intonation`
//! by how many cents each string is off, so that chords sound in tune.
//!
//! `neck` and `fingering` work out strings and frets when the guitar does not send them, and
//! [`chord`] names what is being held (that one is for the UI thread).
//!
//! To see what all this makes of a recording: `cargo run --example replay -- recording.csv`.

mod channel;
pub mod chord;
mod cleanup;
mod detect;
mod feel;
mod fingering;
pub mod harmony;
mod held;
mod input;
mod intonation;
mod midi;
mod neck;
mod picking;
mod remote;

pub use chord::chord_name;
pub use input::{GuitarInput, InputEvent};
pub use neck::place_on_neck;
pub use remote::command as remote_command;
