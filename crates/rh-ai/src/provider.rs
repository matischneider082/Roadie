//! The web requests of each service, and what its errors mean in plain words.
//!
//! Three formats cover everything: Anthropic Messages, Gemini Interactions and OpenAI-style chat. For Claude both
//! apps use Anthropic's own library, so there is a [`ClaudeCall`] instead of a raw request to ask it for sounds.
//! Nothing here sends anything. Keys are only ever put into request headers, never into addresses, error
//! messages or `Debug` output.
//!
//! * [`catalogue`]: what a settings page needs to know about each service.
//! * `request.rs`: building requests. `answer.rs`: reading responses. `problem.rs`: explaining errors.

mod answer;
mod catalogue;
mod problem;
mod request;

pub use answer::{read_answer, read_claude, read_models, read_test};
pub use catalogue::catalogue;
pub use problem::{unreachable, Problem, ProblemKind};
pub use request::{ask_request, claude_call, models_request, test_request};

pub(crate) use problem::UNREADABLE;
pub(crate) use request::{ask_plainly, claude_plainly};

use crate::prompt::{Detail, Message};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    Claude,
    Gemini,
    OpenAi,
    OpenRouter,
    Ollama,
    LmStudio,
    /// Any server that speaks the OpenAI chat format.
    Custom,
}
impl Provider {
    pub fn info(self) -> &'static ProviderInfo {
        catalogue()
            .iter()
            .find(|p| p.id == self)
            .unwrap_or(&catalogue()[0])
    }
}

/// What a settings page shows about a service.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: Provider,
    pub name: &'static str,
    /// One short line under the name.
    pub note: &'static str,
    /// Where to create a key. Empty when none is needed.
    pub key_page: &'static str,
    /// Where to add credit. Empty when it is free.
    pub billing_page: &'static str,
    pub needs_key: bool,
    /// Runs on the player's own computer.
    pub local: bool,
    /// Empty when the player has to pick or type one.
    pub default_model: &'static str,
    /// Good choices to show before the real list is loaded: id and a word about it.
    pub models: &'static [(&'static str, &'static str)],
    pub default_address: &'static str,
    /// Whether to offer the address for editing.
    pub edit_address: bool,
    /// Extra step in the browser version, e.g. LM Studio's switch. Empty when there is none.
    pub web_note: &'static str,
}

/// Which service to ask and how to reach it. Safe to save: holds no key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub provider: Provider,
    pub model: String,
    /// As typed by the player; it is tidied before use. Empty stands for the default.
    pub address: String,
}
impl Service {
    /// With the default model and address.
    pub fn of(provider: Provider) -> Self {
        let info = provider.info();
        Self {
            provider,
            model: info.default_model.into(),
            address: info.default_address.into(),
        }
    }

    /// Whether everything stays on the player's own computer.
    pub fn is_local(&self) -> bool {
        let address = self.base();
        let host = address.split("://").nth(1).unwrap_or("");
        let host = host.split(['/', ':']).next().unwrap_or("");
        host == "localhost"
            || host == "0.0.0.0"
            || host == "["
            || host.starts_with("127.")
            || host.ends_with(".localhost")
    }

    /// How much this model should be told.
    pub fn detail(&self) -> Detail {
        if self.is_local() {
            Detail::Short
        } else {
            Detail::Full
        }
    }

    /// The address without slips people make: a missing `http://`, a slash at the end, the full path of a page
    /// of the documentation, a missing `/v1`.
    pub(crate) fn base(&self) -> String {
        let typed = match self.address.trim() {
            "" => self.provider.info().default_address,
            typed => typed,
        };
        let mut base = typed.trim_end_matches('/').to_string();
        if !base.contains("://") {
            let here = ["localhost", "127.", "192.168.", "10.", "0.0.0.0"]
                .iter()
                .any(|h| base.starts_with(h));
            base = format!("{}://{base}", if here { "http" } else { "https" });
        }
        for tail in ["/chat/completions", "/messages", "/interactions", "/models"] {
            base = base
                .trim_end_matches(tail)
                .trim_end_matches('/')
                .to_string();
        }
        match self.provider {
            Provider::Claude => base.trim_end_matches("/v1").to_string(),
            Provider::Ollama => base
                .trim_end_matches("/v1")
                .trim_end_matches("/api")
                .to_string(),
            Provider::Gemini => base,
            _ => {
                let has_path = base
                    .split("://")
                    .nth(1)
                    .is_some_and(|rest| rest.contains('/'));
                if has_path {
                    base
                } else {
                    base + "/v1"
                }
            }
        }
    }
}

/// `Debug` hides the key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpRequest {
    /// `GET` or `POST`.
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// JSON.
    pub body: Option<String>,
    pub timeout_secs: u32,
}
impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.method, self.url)
    }
}

/// Everything Anthropic's library needs. Make the call on the **beta** messages endpoint:
///
/// ```text
/// client.beta.messages.stream({ model, max_tokens, system, messages,
///   output_config: { effort, format: { type: "json_schema", schema } },
///   betas: [beta], fallbacks: "default" })
/// ```
///
/// * Leave out what is empty here: `effort`, `beta` and `fallbacks` as a pair, and `format` when `schema` is
///   null. Not every model knows them.
/// * Do not set temperature, top_p, top_k or thinking.
/// * Switch the library's own retries off; [`Job`](crate::job::Job) waits and tries again for every service alike.
/// * Cache the system text if the library makes it easy.
///
/// Then report the final message with [`Answer::Claude`](crate::job::Answer::Claude), or, when the library
/// raises an API error, its status and body with [`Answer::Http`](crate::job::Answer::Http).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeCall {
    pub model: String,
    /// Pass on only when it differs from the library's own default.
    pub address: String,
    pub max_tokens: u32,
    pub system: String,
    pub messages: Vec<Message>,
    /// Null: leave `output_config.format` out.
    pub schema: Value,
    /// `low`, `medium`, ... For `output_config.effort`. Empty: leave it out (the model does not know it).
    pub effort: String,
    /// Beta header value that allows `fallbacks`. Empty: leave both out.
    pub beta: String,
    /// For the `fallbacks` parameter: `default`, or empty.
    pub fallbacks: String,
    pub timeout_secs: u32,
}

/// How the answer format is requested. Servers that refuse one get the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SchemaMode {
    /// The full schema, enforced by the service.
    Schema,
    /// "Any JSON object", described in words.
    Json,
    /// Only asked for in words.
    Words,
}
impl SchemaMode {
    pub fn first(_provider: Provider) -> Self {
        Self::Schema
    }
    /// What to try when a server refuses this one.
    pub fn next(self, provider: Provider) -> Option<Self> {
        match (self, provider) {
            // Claude has no such mode, and LM Studio refuses it.
            (Self::Schema, Provider::Claude | Provider::LmStudio) => Some(Self::Words),
            (Self::Schema, _) => Some(Self::Json),
            (Self::Json, _) => Some(Self::Words),
            (Self::Words, _) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
}

#[cfg(test)]
mod tests;
