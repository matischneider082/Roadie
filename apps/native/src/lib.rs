//! Roadie for Windows, macOS and Linux.
//!
//! * [`studio`]: the one object the interface uses.
//! * [`host`]: sound, MIDI and the threads they run on.
//! * [`files`]: songs, settings, recovery and exports.
//! * [`theme`] and [`ui`]: what you see.
//! * [`app`]: the window that holds it all together.
//! * [`checks`]: `--smoke` and `--offline-check`.

pub mod app;
pub mod checks;
pub mod files;
pub mod host;
pub mod moving;
pub mod studio;
pub mod theme;
pub mod ui;
