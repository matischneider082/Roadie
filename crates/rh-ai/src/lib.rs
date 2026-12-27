//! Sound design with any language model.
//!
//! No network, files or clock here, so both apps share it. The app sends the wish, the model answers
//! with sounds as JSON, and this crate checks, repairs and levels them:
//!
//! ```text
//! wish + current sound --prompt--> model --read_reply--> level --> Action::SetSound
//! ```
//!
//! * [`prompt`]: what the model is told, and the JSON shape it must answer in.
//! * [`reply`]: from the model's text to safe, playable [`Patch`]es.
//! * [`provider`]: the web requests of each service, and what its errors mean in plain words.
//! * [`job`]: one wish from start to finish: what to send next, when to wait, when to ask again.
//! * [`listen`]: hears a sound without ears: loudness, brightness, attack, decay. Used to make every new
//!   sound as loud as the others, and given to models as feedback.
//! * [`tools`]: the same abilities as tools for AI apps that connect through the Model Context Protocol.
//!
//! # Making a sound
//!
//! ```no_run
//! use rh_ai::{job::{Answer, Job, Step}, provider::{Provider, Service}, Ask};
//! # fn send(_: &rh_ai::provider::HttpRequest) -> Answer { unimplemented!() }
//! # fn claude_sdk(_: &rh_ai::provider::ClaudeCall) -> Answer { unimplemented!() }
//! # let ask: Ask = unimplemented!();
//! let mut job = Job::new(ask, Service::of(Provider::Gemini), "the key");
//! let mut step = job.start();
//! let result = loop {
//!     step = match step {
//!         Step::Http { request } => { let a = send(&request); job.answered(a) }
//!         Step::Claude { call } => { let a = claude_sdk(&call); job.answered(a) }
//!         Step::Wait { secs } => {
//!             std::thread::sleep(std::time::Duration::from_secs_f32(secs));
//!             job.waited()
//!         }
//!         Step::Done { reply } => break Ok(reply),
//!         Step::Failed { problem } => break Err(problem.to_string()),
//!     }
//! };
//! ```

pub mod agui;
pub mod arrange;
pub mod cards;
pub mod encyclopedia;
mod format;
pub mod job;
pub mod listen;
mod loose;
pub mod prompt;
pub mod provider;
pub mod reply;
pub mod repro;
pub mod roadie;
pub mod tools;

pub use job::{Answer, Job, Step};
pub use provider::{Problem, Provider, Service};

use rh_model::Patch;
use serde::{Deserialize, Serialize};

/// One exchange: what the player asked for and what came back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub wish: String,
    pub reply: Reply,
    /// Which of the reply's sounds the player went on with.
    pub picked: Option<usize>,
}

/// Everything the model gets to know.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub wish: String,
    /// The sound on the armed track, with the macro positions as they are now.
    pub current: Patch,
    /// Earlier exchanges, oldest first.
    pub turns: Vec<Turn>,
    /// How many different ideas to return, 1..=3.
    pub ideas: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    /// One or two sentences to the player.
    pub say: String,
    /// Checked, repaired and levelled. Never empty.
    pub sounds: Vec<Patch>,
}
