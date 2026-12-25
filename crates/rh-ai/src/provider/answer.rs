//! Reading responses.

use super::{
    problem::{Problem, ProblemKind, Told},
    ModelInfo, Provider, Service,
};
use serde_json::Value;

/// The model's text out of any response, or what went wrong. `key` is only used to remove it from messages.
pub fn read_answer(
    service: &Service,
    key: &str,
    status: u16,
    retry_after: Option<&str>,
    body: &str,
) -> Result<String, Problem> {
    let json = checked(service, key, status, retry_after, body)?;
    let part = match service.provider {
        Provider::Claude => Part::of_claude(&json),
        Provider::Gemini => Part::of_gemini(&json),
        Provider::Ollama => Part::of_ollama(&json),
        _ => Part::of_chat(&json),
    };
    part.text().map_err(|kind| Problem::of(kind, service))
}

/// The same for a message from Anthropic's library.
pub fn read_claude(stop_reason: Option<&str>, text: &str) -> Result<String, Problem> {
    let service = Service::of(Provider::Claude);
    Part::from_claude(stop_reason, text.to_string())
        .text()
        .map_err(|kind| Problem::of(kind, &service))
}

/// The body of a response that is not an error, not even one that calls itself a success.
fn checked(
    service: &Service,
    key: &str,
    status: u16,
    retry_after: Option<&str>,
    body: &str,
) -> Result<Value, Problem> {
    let json: Result<Value, _> = serde_json::from_str(body);
    let success = (200..300).contains(&status);
    let told = json.as_ref().ok().and_then(Told::find);
    match (json, told) {
        (Ok(json), None) if success => Ok(json),
        (json, told) => {
            let told =
                told.unwrap_or_else(|| Told::from_text(if json.is_err() { body } else { "" }));
            let status = if success {
                inner_status(json.as_ref().ok())
            } else {
                status
            };
            Err(match (success, json) {
                // A web page instead of an answer: the address is wrong, or a proxy is in the way.
                (true, Err(_)) => Problem::of(ProblemKind::Unreachable, service),
                _ => told.explain(service, status, retry_after, key),
            })
        }
    }
}

/// Errors inside a success carry their number along.
fn inner_status(json: Option<&Value>) -> u16 {
    let code = |json: &Value| {
        let error = [&json["error"], &json["choices"][0]["error"]]
            .into_iter()
            .find(|e| !e.is_null())?;
        error["code"].as_u64().and_then(|c| u16::try_from(c).ok())
    };
    json.and_then(code).unwrap_or(500)
}

/// What a model wrote and why it stopped.
struct Part {
    text: String,
    end: End,
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    Fine,
    CutOff,
    Refused,
    /// Broke its own rules about the format; asking again can help.
    Failed,
}

impl Part {
    fn text(self) -> Result<String, ProblemKind> {
        match self.end {
            End::Refused => Err(ProblemKind::Refused),
            End::CutOff => Err(ProblemKind::CutOff),
            End::Failed => Err(ProblemKind::Unreadable),
            End::Fine if self.text.trim().is_empty() => Err(ProblemKind::Unreadable),
            End::Fine => Ok(self.text),
        }
    }

    fn from_claude(stop_reason: Option<&str>, text: String) -> Self {
        let end = match stop_reason {
            Some("end_turn" | "stop_sequence") => End::Fine,
            Some("max_tokens" | "model_context_window_exceeded" | "server_timeout") => End::CutOff,
            Some("refusal") => End::Refused,
            Some("schema_enforcement_failed") | None => End::Failed,
            // A reason this version does not know: the text decides.
            Some(_) => End::Fine,
        };
        Self { text, end }
    }

    fn of_claude(json: &Value) -> Self {
        let blocks = json["content"].as_array().into_iter().flatten().rev();
        let text = blocks
            .filter_map(|b| b["text"].as_str().filter(|_| b["type"] == "text"))
            .next();
        Self::from_claude(
            json["stop_reason"].as_str(),
            text.unwrap_or_default().to_string(),
        )
    }

    fn of_gemini(json: &Value) -> Self {
        let steps = json["steps"].as_array().into_iter().flatten();
        let text = steps
            .filter(|step| step["type"] == "model_output")
            .flat_map(|step| step["content"].as_array().into_iter().flatten())
            .filter(|c| c["type"] == "text" || c["type"].is_null())
            .filter_map(|c| c["text"].as_str())
            .collect();
        let end = match json["status"].as_str() {
            Some("incomplete") => End::CutOff,
            Some("failed" | "cancelled") => End::Failed,
            _ => End::Fine,
        };
        Self { text, end }
    }

    fn of_ollama(json: &Value) -> Self {
        let end = if json["done_reason"] == "length" {
            End::CutOff
        } else {
            End::Fine
        };
        Self {
            text: written(&json["message"]),
            end,
        }
    }

    fn of_chat(json: &Value) -> Self {
        let choice = &json["choices"][0];
        let message = &choice["message"];
        let refused = message["refusal"].as_str().is_some_and(|r| !r.is_empty());
        let end = match choice["finish_reason"].as_str() {
            _ if refused => End::Refused,
            Some("content_filter") => End::Refused,
            Some("length") => End::CutOff,
            _ => End::Fine,
        };
        Self {
            text: written(message),
            end,
        }
    }
}

/// The text of a chat message. Some servers put the answer of a thinking model in the wrong place.
fn written(message: &Value) -> String {
    let content = match &message["content"] {
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect(),
        other => other.as_str().unwrap_or_default().to_string(),
    };
    if !content.trim().is_empty() {
        return content;
    }
    ["reasoning_content", "reasoning", "thinking"]
        .iter()
        .filter_map(|name| message[*name].as_str())
        .find(|text| text.contains('{'))
        .unwrap_or_default()
        .to_string()
}

/// `Ok` holds the sentence to show, e.g. "The key works."
pub fn read_test(service: &Service, key: &str, status: u16, body: &str) -> Result<String, Problem> {
    let name = service.provider.info().name;
    if service.provider == Provider::OpenRouter {
        checked(service, key, status, None, body)?;
        return Ok("The key works.".into());
    }
    let models = read_models(service, key, status, body)?;
    let keyless = !service.provider.info().needs_key;
    match (keyless, models.len()) {
        (false, _) => Ok("The key works.".into()),
        (true, 0) => {
            let mut problem = Problem::of(ProblemKind::BadModel, service);
            problem.say = match service.provider {
                Provider::Custom => {
                    "The service answers but has no models. Type the name of one.".into()
                }
                _ => format!("{name} is running but has no models yet. Download one there first."),
            };
            Err(problem)
        }
        (true, n) => {
            let subject = if service.provider == Provider::Custom {
                "The service"
            } else {
                name
            };
            let models = if n == 1 {
                "1 model".into()
            } else {
                format!("{n} models")
            };
            Ok(format!("{subject} is ready, with {models}."))
        }
    }
}

/// Only models that can write text, best choices first.
pub fn read_models(
    service: &Service,
    key: &str,
    status: u16,
    body: &str,
) -> Result<Vec<ModelInfo>, Problem> {
    let json = checked(service, key, status, None, body)?;
    let list = [&json["data"], &json["models"], &json]
        .into_iter()
        .find_map(Value::as_array);
    let mut models: Vec<ModelInfo> = list
        .into_iter()
        .flatten()
        .filter(|m| fits(service.provider, m))
        .filter_map(|m| {
            let id = ["id", "name", "model"]
                .iter()
                .find_map(|k| m[*k].as_str())?;
            let id = id.strip_prefix("models/").unwrap_or(id);
            let name = ["display_name", "displayName", "name"]
                .iter()
                .find_map(|k| m[*k].as_str());
            let name = name.filter(|n| !n.starts_with("models/")).unwrap_or(id);
            Some(ModelInfo {
                id: id.into(),
                name: name.into(),
            })
        })
        .collect();
    let favourites = service.provider.info().models;
    models.sort_by_key(|m| {
        favourites
            .iter()
            .position(|(id, _)| *id == m.id)
            .unwrap_or(usize::MAX)
    });
    models.dedup_by(|a, b| a.id == b.id);
    Ok(models)
}

fn fits(provider: Provider, model: &Value) -> bool {
    let id = model["id"]
        .as_str()
        .or_else(|| model["name"].as_str())
        .unwrap_or("");
    let has = |words: &[&str]| {
        id.split(['-', '/', '.', ':', '_'])
            .any(|part| words.contains(&part))
    };
    match provider {
        Provider::Claude => {
            model["capabilities"]["structured_outputs"]["supported"] != Value::Bool(false)
        }
        Provider::Gemini => {
            id.starts_with("models/gemini-")
                && !has(&[
                    "live",
                    "tts",
                    "image",
                    "transcribe",
                    "omni",
                    "robotics",
                    "embedding",
                    "banana",
                    "audio",
                    "computer",
                ])
        }
        Provider::OpenAi => {
            id.starts_with("gpt-")
                && !has(&[
                    "pro",
                    "audio",
                    "image",
                    "realtime",
                    "live",
                    "transcribe",
                    "tts",
                    "search",
                    "cyber",
                    "oss",
                    "codex",
                    "instruct",
                ])
        }
        Provider::OpenRouter => !id.ends_with(":batch"),
        Provider::Ollama | Provider::LmStudio => !id.contains("embed"),
        Provider::Custom => true,
    }
}
