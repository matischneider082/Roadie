//! Everything that talks to the operating system and the outside world.
//!
//! * [`bridge`]: the lock-free rings between the UI thread and the audio thread.
//! * [`audio`]: the audio thread and its stream.
//! * [`format`]: from the engine's floats to what a sound card takes.
//! * [`timing`]: how much sound to keep queued, and noticing when it ran out.
//! * [`midi`]: MIDI input with hot-plugging.
//! * [`ear`]: opening microphones and audio inputs, and the tuner's use of them.
//! * [`guitar`]: a real guitar on an audio input. [`feed`]: its way to the audio thread.
//! * [`instruments`]: loads recordings of real instruments.
//! * [`wake`]: lets those threads wake a sleeping UI.
//! * [`llm`]: asks language-model services for sounds. [`keys`]: has the system keep their keys.
//! * [`signin`]: runs official local CLIs for subscription sign-in. [`signin_server`]: localhost PKCE/SAS bridge.
//! * [`agent`]: lets AI apps on this computer reach the running app.
//! * [`system`]: the rest of what differs between Windows, macOS and Linux.
//! * [`jam`]: lets guests into a live session from their browsers.

pub mod agent;
pub mod audio;
pub mod bridge;
pub mod ear;
pub mod feed;
pub mod format;
pub mod guitar;
pub mod instruments;
pub mod jam;
pub mod keys;
pub mod llm;
pub mod midi;
pub mod practice;
pub mod signin;
pub mod signin_server;
pub mod system;
pub mod timing;
pub mod wake;
