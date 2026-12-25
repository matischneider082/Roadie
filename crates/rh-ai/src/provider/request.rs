//! Building requests.

use super::{ClaudeCall, HttpRequest, Provider, SchemaMode, Service};
use crate::prompt::{self, Message, Role};
use serde_json::{json, Value};

/// Answers are short, but thinking counts too.
const MAX_TOKENS: u32 = 8_000;
const MAX_TOKENS_LOCAL: u32 = 4_000;
const MAX_TOKENS_CLAUDE: u32 = 16_000;
/// What Ollama should read at once. Its own default can be too short for a conversation.
const OLLAMA_CONTEXT: u32 = 8_192;
const TIMEOUT_CLOUD: u32 = 120;
const TIMEOUT_CLAUDE: u32 = 180;
/// The first answer of a local model includes loading it.
const TIMEOUT_LOCAL: u32 = 300;
const TIMEOUT_LIST: u32 = 20;
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
const CLAUDE_VERSION: &str = "2026-10-21";

/// Ask any service except Claude for sounds. [`Job`](crate::job::Job) calls this for you.
pub fn ask_request(
    service: &Service,
    key: &str,
    system: &str,
    messages: &[Message],
    mode: SchemaMode,
) -> HttpRequest {
    ask(service, key, system, messages, mode, true)
}

/// Without the extras that a model may not know, such as how hard to think.
pub(crate) fn ask_plainly(
    service: &Service,
    key: &str,
    system: &str,
    messages: &[Message],
    mode: SchemaMode,
) -> HttpRequest {
    ask(service, key, system, messages, mode, false)
}

fn ask(
    service: &Service,
    key: &str,
    system: &str,
    messages: &[Message],
    mode: SchemaMode,
    extras: bool,
) -> HttpRequest {
    let base = service.base();
    let (url, body) = match service.provider {
        Provider::Gemini => (
            format!("{base}/interactions"),
            gemini(service, system, messages, mode, extras),
        ),
        Provider::Ollama => (
            format!("{base}/api/chat"),
            ollama(service, system, messages, mode),
        ),
        // Only for completeness: the apps go through Anthropic's own library.
        Provider::Claude => (
            format!("{base}/v1/messages"),
            claude(service, system, messages, mode, extras),
        ),
        _ => (
            format!("{base}/chat/completions"),
            chat(service, system, messages, mode, extras),
        ),
    };
    let mut headers = vec![("content-type".to_string(), "application/json".to_string())];
    headers.extend(key_headers(service, key));
    HttpRequest {
        method: "POST".into(),
        url,
        headers,
        body: Some(body.to_string()),
        timeout_secs: if service.is_local() {
            TIMEOUT_LOCAL
        } else {
            TIMEOUT_CLOUD
        },
    }
}

fn key_headers(service: &Service, key: &str) -> Vec<(String, String)> {
    let key = key.trim();
    let mut out = Vec::new();
    let mut add = |name: &str, value: String| out.push((name.to_string(), value));
    match service.provider {
        Provider::Claude => {
            add("anthropic-version", CLAUDE_VERSION.into());
            // Without it a browser is not even allowed to ask.
            add("anthropic-dangerous-direct-browser-access", "true".into());
            if !key.is_empty() {
                add("x-api-key", key.into());
            }
        }
        // Any further header, even Google's own, makes browsers refuse the request.
        Provider::Gemini if !key.is_empty() => add("x-goog-api-key", key.into()),
        _ if !key.is_empty() => add("authorization", format!("Bearer {key}")),
        _ => {}
    }
    out
}

fn gemini(
    service: &Service,
    system: &str,
    messages: &[Message],
    mode: SchemaMode,
    extras: bool,
) -> Value {
    let mut body = json!({
        "model": service.model,
        "system_instruction": system,
        "input": transcript(messages),
        // Otherwise Google keeps the conversation.
        "store": false,
    });
    if extras {
        body["generation_config"] = json!({"thinking_level": "low"});
    }
    match mode {
        SchemaMode::Schema => {
            body["response_format"] =
                json!({"type": "text", "mime_type": "application/json", "schema": prompt::schema()})
        }
        SchemaMode::Json => {
            body["response_format"] = json!({"type": "text", "mime_type": "application/json"})
        }
        SchemaMode::Words => {}
    }
    body
}

/// A conversation as one text, for services that take only one.
fn transcript(messages: &[Message]) -> String {
    match messages {
        [] => String::new(),
        [only] => only.text.clone(),
        [earlier @ .., last] => {
            let mut out = String::from("Earlier in this conversation:\n\n");
            for m in earlier {
                let who = match m.role {
                    Role::User => "Request",
                    Role::Assistant => "Your answer",
                };
                out += &format!("{who}:\n{}\n\n", m.text);
            }
            out + "Now:\n" + &last.text
        }
    }
}

fn turns(system: &str, messages: &[Message]) -> Vec<Value> {
    let mut out = vec![json!({"role": "system", "content": system})];
    out.extend(messages.iter().map(turn));
    out
}

fn turn(m: &Message) -> Value {
    let role = match m.role {
        Role::User => "user",
        Role::Assistant => "assistant",
    };
    json!({"role": role, "content": m.text})
}

fn ollama(service: &Service, system: &str, messages: &[Message], mode: SchemaMode) -> Value {
    let mut body = json!({
        "model": service.model,
        "messages": turns(system, messages),
        "stream": false,
        "options": {"num_ctx": OLLAMA_CONTEXT, "num_predict": MAX_TOKENS_LOCAL},
    });
    match mode {
        SchemaMode::Schema => body["format"] = prompt::schema().clone(),
        SchemaMode::Json => body["format"] = json!("json"),
        SchemaMode::Words => {}
    }
    body
}

fn chat(
    service: &Service,
    system: &str,
    messages: &[Message],
    mode: SchemaMode,
    extras: bool,
) -> Value {
    let mut body = json!({"model": service.model, "messages": turns(system, messages)});
    match mode {
        SchemaMode::Schema => {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "sounds", "strict": true, "schema": prompt::schema()},
            })
        }
        SchemaMode::Json => body["response_format"] = json!({"type": "json_object"}),
        SchemaMode::Words => {}
    }
    match service.provider {
        Provider::OpenAi => {
            body["max_completion_tokens"] = json!(MAX_TOKENS);
            if extras {
                body["reasoning_effort"] = json!("low");
            }
        }
        Provider::OpenRouter => {
            body["max_tokens"] = json!(MAX_TOKENS);
            if mode != SchemaMode::Words {
                // Only makers that understand the format.
                body["provider"] = json!({"require_parameters": true});
            }
        }
        _ => {
            let most = if service.is_local() {
                MAX_TOKENS_LOCAL
            } else {
                MAX_TOKENS
            };
            body["max_tokens"] = json!(most);
        }
    }
    body
}

fn claude(
    service: &Service,
    system: &str,
    messages: &[Message],
    mode: SchemaMode,
    extras: bool,
) -> Value {
    let call = claude_with(service, system, messages, mode, extras);
    let mut body = json!({
        "model": call.model,
        "max_tokens": call.max_tokens,
        "system": call.system,
        "messages": messages.iter().map(turn).collect::<Vec<_>>(),
    });
    if !call.schema.is_null() {
        body["output_config"]["format"] = json!({"type": "json_schema", "schema": call.schema});
    }
    if !call.effort.is_empty() {
        body["output_config"]["effort"] = json!(call.effort);
    }
    body
}

/// Ask Claude for sounds, for Anthropic's own library.
pub fn claude_call(service: &Service, system: &str, messages: &[Message]) -> ClaudeCall {
    claude_with(service, system, messages, SchemaMode::Schema, true)
}

pub(crate) fn claude_plainly(
    service: &Service,
    system: &str,
    messages: &[Message],
    mode: SchemaMode,
) -> ClaudeCall {
    claude_with(service, system, messages, mode, false)
}

fn claude_with(
    service: &Service,
    system: &str,
    messages: &[Message],
    mode: SchemaMode,
    extras: bool,
) -> ClaudeCall {
    let knows = ClaudeSkills::of(&service.model);
    let text = |on: bool, text: &str| {
        if on && extras {
            text.to_string()
        } else {
            String::new()
        }
    };
    ClaudeCall {
        model: service.model.trim().into(),
        address: service.base(),
        max_tokens: MAX_TOKENS_CLAUDE,
        system: system.into(),
        messages: messages.to_vec(),
        schema: if mode == SchemaMode::Schema {
            prompt::schema().clone()
        } else {
            Value::Null
        },
        // The course in the system text does most of the thinking, and a player is waiting.
        effort: text(knows.effort, "low"),
        beta: text(knows.fallbacks, FALLBACK_BETA),
        fallbacks: text(knows.fallbacks, "default"),
        timeout_secs: TIMEOUT_CLAUDE,
    }
}

/// What a Claude model understands beyond the basics, by its name. Unknown names get the basics.
struct ClaudeSkills {
    effort: bool,
    fallbacks: bool,
}

impl ClaudeSkills {
    fn of(model: &str) -> Self {
        let none = Self {
            effort: false,
            fallbacks: false,
        };
        // claude-opus-5-6, claude-opus-5, claude-haiku-4-5-20251001
        let mut parts = model
            .trim()
            .strip_prefix("claude-")
            .unwrap_or("")
            .split('-');
        let family = parts.next().unwrap_or("");
        let Some(major) = parts.next().and_then(|p| p.parse::<u32>().ok()) else {
            return none;
        };
        // A date is no version.
        let minor = parts
            .next()
            .and_then(|p| p.parse::<u32>().ok())
            .filter(|m| *m < 100)
            .unwrap_or(0);
        let version = (major, minor);
        match family {
            "fable" | "mythos" => Self {
                effort: true,
                fallbacks: version >= (5, 0),
            },
            "opus" => Self {
                effort: version >= (4, 5),
                fallbacks: version >= (5, 0),
            },
            "sonnet" => Self {
                effort: version >= (4, 6),
                fallbacks: version >= (5, 5),
            },
            "haiku" => Self {
                effort: version >= (5, 5),
                fallbacks: false,
            },
            _ => none,
        }
    }
}

/// Cheapest request that proves the key and address work. Free of charge everywhere.
pub fn test_request(service: &Service, key: &str) -> HttpRequest {
    match service.provider {
        // Its list of models is public, so it proves nothing.
        Provider::OpenRouter => get(service, key, format!("{}/key", service.base())),
        _ => models_request(service, key),
    }
}

pub fn models_request(service: &Service, key: &str) -> HttpRequest {
    let base = service.base();
    let url = match service.provider {
        Provider::Claude => format!("{base}/v1/models?limit=1000"),
        Provider::Gemini => format!("{base}/models?pageSize=1000"),
        Provider::OpenRouter => format!("{base}/models?supported_parameters=structured_outputs"),
        Provider::Ollama => format!("{base}/api/tags"),
        _ => format!("{base}/models"),
    };
    get(service, key, url)
}

fn get(service: &Service, key: &str, url: String) -> HttpRequest {
    HttpRequest {
        method: "GET".into(),
        url,
        headers: key_headers(service, key),
        body: None,
        timeout_secs: TIMEOUT_LIST,
    }
}
