//! Roadie's shared vocabulary. Every other crate and both apps speak these types.
//!
//! * [`project`]: the document a user edits and saves.
//! * [`patch`]: a sound. Factory sounds are plain data, so adding one needs no DSP code.
//! * [`engine_api`]: messages to and from the real-time audio engine.
//! * [`action`]: everything a user can do. Both UIs only ever dispatch [`action::Action`]s.
//!
//! JSON is camelCase; enums carry a `type` tag. TypeScript types are generated from here.

pub mod action;
pub mod engine_api;
pub mod patch;
pub mod practice;
pub mod project;
pub mod time;

pub use action::*;
pub use engine_api::*;
pub use patch::*;
pub use practice::*;
pub use project::*;
pub use time::*;
