//! Instruments and effects. No I/O, no threads, no allocation after construction.
//!
//! [`TrackSound`] is one track's complete sound. Voices live in `voices/`, one file per
//! instrument, each implementing [`bank::VoiceCore`]; polyphony, bends, sustain and stealing are
//! shared in [`bank::Poly`]. Factory sounds are JSON in `presets/`.

pub mod bank;
mod body;
pub mod fx;
pub mod presets;
pub mod samples;
pub mod track_sound;
pub mod voices;

pub use fx::{Click, Limiter, Reverb};
pub use presets::{factory_patches, find_patch};
pub use track_sound::TrackSound;

/// Callers never render more frames than this at once.
pub const MAX_BLOCK: usize = 128;
