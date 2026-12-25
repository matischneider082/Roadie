//! What went wrong, in one sentence a player can act on.

use super::{Provider, Service};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

pub(crate) const UNREADABLE: &str =
    "The answer could not be turned into a sound. Try again, or say it another way.";
const MAX_DETAIL: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProblemKind {
    /// Needs a key and has none.
    NoKey,
    BadKey,
    NoCredit,
    /// A spending or usage limit; trying again soon does not help.
    LimitReached,
    /// Too many requests in a short time; waiting helps.
    TooFast,
    /// The service is overloaded; waiting helps.
    Busy,
    /// No such model, or this key may not use it.
    BadModel,
    /// The server does not support the requested answer format.
    BadFormat,
    /// The model would not answer this.
    Refused,
    /// The answer stopped half way.
    CutOff,
    /// An answer without a usable sound.
    Unreadable,
    /// Nothing answered at this address.
    Unreachable,
    TimedOut,
    Other,
}

/// Why it did not work. `Display` and `say` are the exact sentence for the player; it never contains the key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub kind: ProblemKind,
    pub say: String,
    /// A page that helps, e.g. where to create a key. Empty when there is none.
    pub link: String,
    /// What the service itself said, shortened and with the key removed. For a "details" line.
    pub detail: String,
    pub retry_after_secs: Option<f32>,
}
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.say)
    }
}
impl std::error::Error for Problem {}

impl Problem {
    pub(crate) fn unreadable(detail: &str) -> Self {
        Self {
            kind: ProblemKind::Unreadable,
            say: UNREADABLE.into(),
            link: String::new(),
            detail: shorten(detail),
            retry_after_secs: None,
        }
    }

    /// With the usual sentence and page for this kind.
    pub(crate) fn of(kind: ProblemKind, service: &Service) -> Self {
        use ProblemKind::*;
        let info = service.provider.info();
        let name = match service.provider {
            Provider::Custom => "The service",
            _ => info.name,
        };
        let model = service.model.trim();
        let say = match kind {
            NoKey => format!("{name} needs a key. You can create one on its website."),
            BadKey if service.provider == Provider::Gemini => format!(
                "{name} did not accept this key. Check that it was copied completely. A new key can take a minute \
                 to start working."
            ),
            BadKey => format!(
                "{name} did not accept this key. Check that it was copied completely, or create a new one."
            ),
            NoCredit => format!("This {} account has no credit left. Add some, then try again.", info.name),
            LimitReached => format!("A spending or usage limit of this {} account has been reached.", info.name),
            TooFast => format!("{name} wants a short break between requests. Wait a minute, then try again."),
            Busy => format!("{name} is very busy right now. Try again in a minute, or choose another model."),
            BadModel if model.is_empty() => "Choose a model first.".into(),
            BadModel if service.provider == Provider::Ollama => {
                format!("Ollama does not have the model {model}. Download it there, or choose another one.")
            }
            BadModel => format!("The model {model} is not available with this account. Choose another one."),
            BadFormat => format!("The model {model} cannot answer in the form a sound needs. Choose another one."),
            Refused => "The model did not want to answer this. Try saying it another way.".into(),
            CutOff => "The answer stopped half way. Try again, or ask for fewer ideas.".into(),
            Unreadable => UNREADABLE.into(),
            Unreachable => match service.provider {
                Provider::Ollama => format!("Ollama did not answer at {}. Is it running?", service.base()),
                Provider::LmStudio => format!(
                    "LM Studio did not answer at {}. Is its server switched on?",
                    service.base()
                ),
                Provider::Custom => format!("Nothing answered at {}. Check the address.", service.base()),
                _ => format!("{name} could not be reached. Check the internet connection."),
            },
            TimedOut => format!("{name} took too long to answer. Try again, or choose a faster model."),
            Other => format!("{name} could not answer. Try again later."),
        };
        let link = match kind {
            NoKey | BadKey => info.key_page,
            NoCredit | LimitReached => info.billing_page,
            _ => "",
        };
        Self {
            kind,
            say,
            link: link.into(),
            detail: String::new(),
            retry_after_secs: None,
        }
    }

    fn saying(mut self, say: &str) -> Self {
        self.say = say.into();
        self
    }

    pub(crate) fn with_detail(mut self, detail: &str, key: &str) -> Self {
        self.detail = shorten(&without_keys(detail, key));
        self
    }
}

/// What to say when nothing came back at all.
pub fn unreachable(service: &Service, timed_out: bool) -> Problem {
    let kind = if timed_out {
        ProblemKind::TimedOut
    } else {
        ProblemKind::Unreachable
    };
    Problem::of(kind, service)
}

/// Services repeat the key they were sent, some of them with stars in the middle.
fn without_keys(text: &str, key: &str) -> String {
    let key = key.trim();
    let text = if key.len() >= 4 {
        text.replace(key, "(key)")
    } else {
        text.to_string()
    };
    let looks_like_key = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        word.len() > 7
            && ["sk-", "sk_", "AIza", "AQ.", "gsk_", "xai-"]
                .iter()
                .any(|start| word.starts_with(start))
    };
    let words = text.split_inclusive(char::is_whitespace).map(|word| {
        if looks_like_key(word) {
            "(key) "
        } else {
            word
        }
    });
    words.collect::<String>().trim().to_string()
}

fn shorten(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MAX_DETAIL) {
        Some((at, _)) => format!("{}...", &line[..at]),
        None => line,
    }
}

// ---------------------------------------------------------------- reading error bodies

/// An error object of any service, taken apart.
pub(super) struct Told {
    /// Everything that looks like a code, in lower case.
    codes: Vec<String>,
    message: String,
}

impl Told {
    /// Services put errors in different places, and Google puts them in a list.
    pub fn find(body: &Value) -> Option<Self> {
        let body = body
            .as_array()
            .and_then(|list| list.first())
            .unwrap_or(body);
        let choice = &body["choices"][0]["error"];
        let error = [&body["error"], choice]
            .into_iter()
            .find(|e| !e.is_null())?;
        let mut codes = Vec::new();
        let mut code = |v: &Value| codes.extend(v.as_str().map(str::to_lowercase));
        for holder in [error, &error["details"], &error["metadata"]] {
            for name in [
                "code",
                "type",
                "status",
                "error_code",
                "limit_source",
                "reason",
            ] {
                code(&holder[name]);
            }
        }
        for detail in error["details"].as_array().into_iter().flatten() {
            code(&detail["reason"]);
        }
        let message = error
            .as_str()
            .or_else(|| error["message"].as_str())
            .unwrap_or_default();
        Some(Self {
            codes,
            message: message.to_string(),
        })
    }

    /// For a body that is no JSON, such as a page of a proxy.
    pub fn from_text(body: &str) -> Self {
        let text = if body.trim_start().starts_with('<') {
            ""
        } else {
            body
        };
        Self {
            codes: Vec::new(),
            message: text.to_string(),
        }
    }

    fn has(&self, codes: &[&str]) -> bool {
        self.codes.iter().any(|c| codes.contains(&c.as_str()))
    }

    fn says(&self, phrases: &[&str]) -> bool {
        let message = self.message.to_lowercase();
        phrases.iter().any(|p| message.contains(p))
    }

    /// Named reasons come before the general meaning of a status, because services share the numbers.
    fn kind(&self, service: &Service, status: u16) -> ProblemKind {
        use ProblemKind::*;
        // OpenRouter: money is only set aside for requests that are still running.
        if self.has(&["openrouter_in_flight_budget"]) {
            return TooFast;
        }
        let own_limit = |c: &String| c.ends_with("_limit_exceeded") && c != "rate_limit_exceeded";
        if self.codes.iter().any(own_limit)
            || self.has(&["enforced_spend_limit_reached", "quota_exceeded"])
            || self.says(&[
                "specified api usage limits",
                "specified workspace api usage limits",
                "exceeded your current quota",
            ])
        {
            return LimitReached;
        }
        if status == 402
            || self.has(&[
                "credit_balance_exhausted",
                "insufficient_quota",
                "payment_required",
                "billing_error",
            ])
            || self.says(&["credit balance is too low", "insufficient credits"])
        {
            return NoCredit;
        }
        let about_key = self.has(&[
            "api_key_invalid",
            "invalid_api_key",
            "authentication",
            "authentication_error",
        ]) || self.says(&["valid api key", "invalid x-api-key"]);
        if status == 401 || about_key {
            return BadKey;
        }
        if self.is_too_long() {
            return Other;
        }
        if self.is_about_format(service, status) {
            return BadFormat;
        }
        if status == 404
            || self.has(&["model_not_found"])
            || self.says(&["model not found", "not a valid model"])
        {
            return BadModel;
        }
        match status {
            403 if service.provider == Provider::Gemini
                && self.says(&["unregistered callers", "api key"]) =>
            {
                BadKey
            }
            403 => BadModel,
            429 => TooFast,
            408 | 504 | 524 => TimedOut,
            500 | 502 | 503 | 529 => Busy,
            _ => Other,
        }
    }

    fn is_too_long(&self) -> bool {
        self.has(&["context_length_exceeded"])
            || self.says(&[
                "context length",
                "context window",
                "context size",
                "maximum context",
                "too many tokens",
            ])
    }

    fn is_about_format(&self, service: &Service, status: u16) -> bool {
        // Local servers answer 500 when they cannot make a grammar of the schema.
        let could_be =
            matches!(status, 400 | 404 | 415 | 422 | 501) || (status == 500 && service.is_local());
        let words = [
            "response_format",
            "schema",
            "format",
            "grammar",
            "structured output",
            "too complex",
            "requested parameters",
            "effort",
            "fallbacks",
            "thinking_level",
            "thinking level",
        ];
        could_be
            && (self.says(&words)
                || self.has(&["unsupported_parameter", "invalid_json_schema"])
                || (service.provider == Provider::Gemini && self.has(&["invalid_argument"])))
    }

    pub fn explain(
        &self,
        service: &Service,
        status: u16,
        retry_after: Option<&str>,
        key: &str,
    ) -> Problem {
        let kind = self.kind(service, status);
        let mut problem = Problem::of(kind, service);
        if self.says(&["cors requests are not allowed"]) {
            problem = Problem::of(ProblemKind::Other, service)
                .saying("This Claude account does not allow use from a web page. The desktop app works with it.");
        } else if self.is_too_long() && kind == ProblemKind::Other {
            problem = problem.saying("This conversation is too long for the model. Start a new one, or choose another model.");
        } else if self.says(&["anthropic-workspace-id"]) {
            problem = problem.saying("This key works for a whole organisation. Create one for a single workspace instead.");
            problem.link = service.provider.info().key_page.into();
        }
        problem.retry_after_secs = retry_after
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|s| s.is_finite() && *s >= 0.0);
        let detail = match self.message.as_str() {
            "" => format!("Error {status}"),
            message => format!("Error {status}: {message}"),
        };
        problem.with_detail(&detail, key)
    }
}
