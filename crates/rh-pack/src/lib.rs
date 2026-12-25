//! From recordings on the internet to `assets/instruments/<id>.rhpack`.
//!
//! ```text
//! recipes/<id>.json --fetch--> cache folder --build--> <id>.rhpack --check--> report and picture
//! ```
//!
//! * [`recipe`]: what a recipe says, and which note each file is.
//! * [`fetch`]: downloads the sources, politely, and checks them.
//! * [`audio`]: reads WAV, AIFF, FLAC and Ogg Vorbis, and changes sample rates.
//! * [`pitch`]: how high a note really is.
//! * [`shape`]: where a recording starts and ends, and how loud it is over time.
//! * [`spectrum`]: changes the colour of a recording little by little.
//! * [`tone`]: corrects the tone of whole recordings.
//! * [`neighbours`]: moves notes that stick out towards the ones beside them.
//! * [`sides`]: keeps notes from jumping between left and right.
//! * [`mix`]: several microphones to one recording, and its place between left and right.
//! * [`held`]: care for notes that are bowed or blown for as long as the player likes.
//! * [`plucked`]: care for guitars and basses.
//! * [`looping`]: makes a stretch of a recording repeat without a seam.
//! * [`build`]: puts it all together.
//! * [`check`]: plays the finished instrument and measures what comes out.
//! * [`catalogue`]: the app's list of instruments and the credits, from what is in the packs.
//!
//! Recordings are never part of the project. A pack can always be built again from its recipe.

pub mod audio;
pub mod build;
pub mod catalogue;
pub mod check;
pub mod fetch;
pub mod held;
pub mod looping;
pub mod mix;
pub mod neighbours;
pub mod pitch;
pub mod plucked;
pub mod recipe;
pub mod shape;
pub mod sides;
pub mod spectrum;
pub mod tone;
mod zip;

/// Everything that can go wrong is explained to a person at a terminal.
pub type Result<T> = std::result::Result<T, String>;

/// Decibels of a linear level.
pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}
/// Linear level of decibels.
pub fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}
