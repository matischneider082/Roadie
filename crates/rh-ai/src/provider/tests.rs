use super::*;
use crate::prompt::{self, Role};
use serde_json::json;

const KEY: &str = "sk-test-0123456789abcdef";

fn conversation() -> Vec<Message> {
    let m = |role, text: &str| Message {
        role,
        text: text.into(),
    };
    vec![
        m(Role::User, "a harp"),
        m(Role::Assistant, "{}"),
        m(Role::User, "darker"),
    ]
}

/// The request in one readable piece, with the schema replaced by its name.
fn golden(provider: Provider, model: &str, mode: SchemaMode) -> Value {
    let mut service = Service::of(provider);
    if !model.is_empty() {
        service.model = model.into();
    }
    let r = ask_request(&service, KEY, "SYSTEM", &conversation(), mode);
    let body = r
        .body
        .unwrap()
        .replace(&prompt::schema().to_string(), "\"SCHEMA\"");
    let headers: Map = r.headers.into_iter().map(|(k, v)| (k, json!(v))).collect();
    assert_eq!(r.method, "POST");
    json!({"url": r.url, "headers": headers, "body": serde_json::from_str::<Value>(&body).unwrap()})
}
type Map = serde_json::Map<String, Value>;

#[test]
fn gemini_request() {
    assert_eq!(
        golden(Provider::Gemini, "", SchemaMode::Schema),
        json!({
            "url": "https://generativelanguage.googleapis.com/v1beta/interactions",
            // One more header and browsers refuse to send it.
            "headers": {"content-type": "application/json", "x-goog-api-key": KEY},
            "body": {
                "model": "gemini-helium",
                "system_instruction": "SYSTEM",
                "input": "Earlier in this conversation:\n\nRequest:\na harp\n\nYour answer:\n{}\n\nNow:\ndarker",
                "store": false,
                "generation_config": {"thinking_level": "low"},
                "response_format": {"type": "text", "mime_type": "application/json", "schema": "SCHEMA"},
            },
        })
    );
}

#[test]
fn openai_request() {
    assert_eq!(
        golden(Provider::OpenAi, "", SchemaMode::Schema),
        json!({
            "url": "https://api.openai.com/v1/chat/completions",
            "headers": {"content-type": "application/json", "authorization": format!("Bearer {KEY}")},
            "body": {
                "model": "gpt-6.2-sol",
                "messages": [
                    {"role": "system", "content": "SYSTEM"},
                    {"role": "user", "content": "a harp"},
                    {"role": "assistant", "content": "{}"},
                    {"role": "user", "content": "darker"},
                ],
                "response_format": {
                    "type": "json_schema",
                    "json_schema": {"name": "sounds", "strict": true, "schema": "SCHEMA"},
                },
                "max_completion_tokens": 8000,
                "reasoning_effort": "low",
            },
        })
    );
}

#[test]
fn openrouter_request() {
    let r = golden(Provider::OpenRouter, "maker/model", SchemaMode::Schema);
    assert_eq!(r["url"], "https://openrouter.ai/api/v1/chat/completions");
    assert_eq!(r["body"]["provider"], json!({"require_parameters": true}));
    assert_eq!(r["body"]["max_tokens"], 8000);
    // A referer would list this app publicly.
    assert_eq!(r["headers"].as_object().unwrap().len(), 2);
    assert!(golden(Provider::OpenRouter, "m", SchemaMode::Words)["body"]
        .get("provider")
        .is_none());
}

#[test]
fn ollama_request() {
    assert_eq!(
        golden(Provider::Ollama, "some-model:8b", SchemaMode::Schema)["body"],
        json!({
            "model": "some-model:8b",
            "messages": [
                {"role": "system", "content": "SYSTEM"},
                {"role": "user", "content": "a harp"},
                {"role": "assistant", "content": "{}"},
                {"role": "user", "content": "darker"},
            ],
            "stream": false,
            "options": {"num_ctx": 8192, "num_predict": 4000},
            "format": "SCHEMA",
        })
    );
    assert_eq!(
        golden(Provider::Ollama, "m", SchemaMode::Json)["body"]["format"],
        "json"
    );
}

#[test]
fn local_and_custom_requests() {
    let r = golden(Provider::LmStudio, "m", SchemaMode::Schema);
    assert_eq!(r["url"], "http://localhost:1234/v1/chat/completions");
    assert_eq!(r["body"]["response_format"]["type"], "json_schema");
    assert!(golden(Provider::Custom, "m", SchemaMode::Words)["body"]
        .get("response_format")
        .is_none());
    let mut service = Service::of(Provider::Custom);
    service.model = "m".into();
    let without_key = ask_request(&service, "", "S", &conversation(), SchemaMode::Json);
    assert!(without_key
        .headers
        .iter()
        .all(|(name, _)| name != "authorization"));
    assert_eq!(without_key.timeout_secs, 300);
}

#[test]
fn nobody_is_sent_a_temperature() {
    for info in catalogue() {
        let body = golden(info.id, "m", SchemaMode::Schema)["body"].to_string();
        for word in ["temperature", "top_p", "top_k", KEY] {
            assert!(!body.contains(word), "{}: {word}", info.name);
        }
    }
}

#[test]
fn claude_gets_only_what_the_model_knows() {
    let call = |model: &str| {
        let mut service = Service::of(Provider::Claude);
        service.model = model.into();
        claude_call(&service, "SYSTEM", &conversation())
    };
    let best = call("claude-opus-5-6");
    assert_eq!(
        (best.effort.as_str(), best.fallbacks.as_str()),
        ("low", "default")
    );
    assert_eq!(best.beta, "server-side-fallback-2026-07-01");
    assert_eq!(best.max_tokens, 16_000);
    assert_eq!(best.schema, *prompt::schema());
    for (model, effort, fallbacks) in [
        ("claude-sonnet-5-6", true, true),
        ("claude-sonnet-5", true, false),
        ("claude-opus-4-8", true, false),
        ("claude-opus-5", true, true),
        ("claude-fable-5-2", true, true),
        ("claude-haiku-5-5", true, false),
        ("claude-haiku-4-5", false, false),
        ("claude-haiku-4-5-20251001", false, false),
        ("something-else", false, false),
        ("claude-", false, false),
    ] {
        let c = call(model);
        assert_eq!(
            (!c.effort.is_empty(), !c.beta.is_empty()),
            (effort, fallbacks),
            "{model}"
        );
        assert_eq!(c.beta.is_empty(), c.fallbacks.is_empty());
    }
}

#[test]
fn addresses_are_forgiving() {
    for (provider, typed, wanted) in [
        (
            Provider::Custom,
            "localhost:8080",
            "http://localhost:8080/v1",
        ),
        (
            Provider::Custom,
            "https://api.example.com/openai/v1/",
            "https://api.example.com/openai/v1",
        ),
        (
            Provider::Custom,
            "api.example.com/v1/chat/completions",
            "https://api.example.com/v1",
        ),
        (
            Provider::Custom,
            "192.168.1.20:1234",
            "http://192.168.1.20:1234/v1",
        ),
        (Provider::LmStudio, "", "http://localhost:1234/v1"),
        (
            Provider::Ollama,
            "http://localhost:11434/v1",
            "http://localhost:11434",
        ),
        (
            Provider::Ollama,
            "http://localhost:11434/api/",
            "http://localhost:11434",
        ),
        (
            Provider::Claude,
            "https://api.anthropic.com/v1/messages",
            "https://api.anthropic.com",
        ),
    ] {
        let service = Service {
            provider,
            model: String::new(),
            address: typed.into(),
        };
        assert_eq!(service.base(), wanted, "{typed}");
    }
    assert!(Service::of(Provider::Ollama).is_local());
    let far = Service {
        provider: Provider::Ollama,
        model: "m".into(),
        address: "http://localhost.example.com".into(),
    };
    assert!(!far.is_local());
}

#[test]
fn tests_and_lists() {
    let url = |p: Provider| test_request(&Service::of(p), KEY).url;
    assert_eq!(
        url(Provider::Claude),
        "https://api.anthropic.com/v1/models?limit=1000"
    );
    assert_eq!(
        url(Provider::Gemini),
        "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000"
    );
    assert_eq!(
        url(Provider::OpenRouter),
        "https://openrouter.ai/api/v1/key"
    );
    assert_eq!(url(Provider::Ollama), "http://localhost:11434/api/tags");
    assert_eq!(url(Provider::LmStudio), "http://localhost:1234/v1/models");
    for info in catalogue() {
        for r in [
            test_request(&Service::of(info.id), KEY),
            models_request(&Service::of(info.id), KEY),
        ] {
            assert_eq!((r.method.as_str(), &r.body), ("GET", &None));
            assert!(!r.url.contains(KEY) && !format!("{r:?}").contains(KEY));
        }
    }
}

#[test]
fn model_lists_hold_what_can_write() {
    let ids = |p: Provider, body: Value| -> Vec<String> {
        let list = read_models(&Service::of(p), KEY, 200, &body.to_string()).unwrap();
        list.into_iter().map(|m| m.id).collect()
    };
    assert_eq!(
        ids(
            Provider::Claude,
            json!({"data": [
                {"id": "claude-sonnet-5-6", "display_name": "Claude Sonnet 5.6", "capabilities": {"structured_outputs": {"supported": true}}},
                {"id": "claude-opus-5-6", "display_name": "Claude Opus 5.6", "capabilities": {"structured_outputs": {"supported": true}}},
                {"id": "claude-old", "display_name": "Old", "capabilities": {"structured_outputs": {"supported": false}}},
            ]})
        ),
        ["claude-opus-5-6", "claude-sonnet-5-6"]
    );
    assert_eq!(
        ids(
            Provider::Gemini,
            json!({"models": [
                {"name": "models/gemini-4-neon"}, {"name": "models/gemini-helium", "displayName": "Gemini Helium"},
                {"name": "models/gemini-helium-tts"}, {"name": "models/gemini-4-live"}, {"name": "models/text-embedding-9"},
            ]})
        ),
        ["gemini-helium", "gemini-4-neon"]
    );
    assert_eq!(
        ids(
            Provider::OpenAi,
            json!({"data": [
                {"id": "gpt-5.4-pro"}, {"id": "gpt-6-luna"}, {"id": "gpt-6.2-sol"}, {"id": "gpt-6-audio"}, {"id": "whisper-1"},
            ]})
        ),
        ["gpt-6.2-sol", "gpt-6-luna"]
    );
    assert_eq!(
        ids(
            Provider::OpenRouter,
            json!({"data": [{"id": "a/b"}, {"id": "a/b:batch"}, {"id": "c/d:free"}]})
        ),
        ["a/b", "c/d:free"]
    );
    assert_eq!(
        ids(
            Provider::Ollama,
            json!({"models": [{"name": "some:8b"}, {"name": "nomic-embed-text"}]})
        ),
        ["some:8b"]
    );
}

#[test]
fn good_tests_say_so() {
    let say = |p: Provider, body: &str| read_test(&Service::of(p), KEY, 200, body).unwrap();
    assert_eq!(say(Provider::Gemini, r#"{"models": []}"#), "The key works.");
    assert_eq!(
        say(Provider::OpenRouter, r#"{"data": {"label": "x"}}"#),
        "The key works."
    );
    assert_eq!(
        say(Provider::Ollama, r#"{"models": [{"name": "a"}]}"#),
        "Ollama is ready, with 1 model."
    );
    let empty =
        read_test(&Service::of(Provider::Ollama), "", 200, r#"{"models": []}"#).unwrap_err();
    assert_eq!(empty.kind, ProblemKind::BadModel);
}

/// The text of an answer in each service's own wrapping.
#[test]
fn answers_are_unwrapped() {
    let read =
        |p: Provider, body: Value| read_answer(&Service::of(p), KEY, 200, None, &body.to_string());
    let text = |p, body| read(p, body).unwrap();
    assert_eq!(
        text(
            Provider::Gemini,
            json!({"status": "completed", "steps": [
                {"type": "thought", "content": [{"type": "text", "text": "hm"}]},
                {"type": "model_output", "content": [{"type": "text", "text": "{\"a\""}, {"type": "text", "text": ":1}"}]},
            ]})
        ),
        "{\"a\":1}"
    );
    let chat = |message: Value, end: &str| json!({"choices": [{"message": message, "finish_reason": end}]});
    assert_eq!(
        text(Provider::OpenAi, chat(json!({"content": "{}"}), "stop")),
        "{}"
    );
    assert_eq!(
        text(
            Provider::OpenRouter,
            chat(json!({"content": [{"type": "text", "text": "{}"}]}), "stop")
        ),
        "{}"
    );
    assert_eq!(
        text(
            Provider::LmStudio,
            chat(json!({"content": "", "reasoning_content": "so {}"}), "stop")
        ),
        "so {}"
    );
    assert_eq!(
        text(
            Provider::Custom,
            chat(json!({"content": null, "reasoning": "{}"}), "stop")
        ),
        "{}"
    );
    assert_eq!(
        text(
            Provider::Ollama,
            json!({"message": {"content": "{}"}, "done_reason": "stop"})
        ),
        "{}"
    );
    assert_eq!(
        text(
            Provider::Claude,
            json!({"stop_reason": "end_turn", "content": [
                {"type": "text", "text": "first"}, {"type": "fallback"}, {"type": "text", "text": "{}"},
            ]})
        ),
        "{}"
    );

    let kind = |p, body| read(p, body).unwrap_err().kind;
    assert_eq!(
        kind(Provider::OpenAi, chat(json!({"refusal": "No."}), "stop")),
        ProblemKind::Refused
    );
    assert_eq!(
        kind(Provider::OpenRouter, chat(json!({"content": ""}), "length")),
        ProblemKind::CutOff
    );
    assert_eq!(
        kind(
            Provider::OpenAi,
            chat(json!({"content": "{"}), "content_filter")
        ),
        ProblemKind::Refused
    );
    assert_eq!(
        kind(
            Provider::Gemini,
            json!({"status": "incomplete", "steps": []})
        ),
        ProblemKind::CutOff
    );
    assert_eq!(
        kind(
            Provider::Ollama,
            json!({"message": {"content": "{"}, "done_reason": "length"})
        ),
        ProblemKind::CutOff
    );
    assert_eq!(
        kind(Provider::Custom, json!({"hello": 1})),
        ProblemKind::Unreadable
    );
    for (reason, wanted) in [
        ("refusal", ProblemKind::Refused),
        ("max_tokens", ProblemKind::CutOff),
        ("schema_enforcement_failed", ProblemKind::Unreadable),
    ] {
        assert_eq!(read_claude(Some(reason), "{}").unwrap_err().kind, wanted);
    }
    assert_eq!(read_claude(Some("end_turn"), "{}").unwrap(), "{}");
}

/// Error bodies as documented or observed on 2026-12-23.
#[test]
fn errors_are_understood() {
    use ProblemKind::*;
    let cases: &[(Provider, u16, Value, ProblemKind)] = &[
        (
            Provider::Claude,
            401,
            json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}),
            BadKey,
        ),
        (
            Provider::Claude,
            400,
            json!({"error": {"type": "invalid_request_error", "message": "Your credit balance is too low to access the Anthropic API."}}),
            NoCredit,
        ),
        (
            Provider::Claude,
            402,
            json!({"error": {"type": "billing_error", "message": "x"}}),
            NoCredit,
        ),
        (
            Provider::Claude,
            429,
            json!({"error": {"type": "rate_limit_error", "message": "x", "details": {"error_code": "enforced_spend_limit_reached"}}}),
            LimitReached,
        ),
        (
            Provider::Claude,
            400,
            json!({"error": {"type": "invalid_request_error", "message": "You have reached your specified API usage limits."}}),
            LimitReached,
        ),
        (
            Provider::Claude,
            429,
            json!({"error": {"type": "rate_limit_error", "message": "slow"}}),
            TooFast,
        ),
        (
            Provider::Claude,
            529,
            json!({"error": {"type": "overloaded_error", "message": "Overloaded"}}),
            Busy,
        ),
        (
            Provider::Claude,
            404,
            json!({"error": {"type": "not_found_error", "message": "model: claude-x"}}),
            BadModel,
        ),
        (
            Provider::Claude,
            400,
            json!({"error": {"type": "invalid_request_error", "message": "Schema is too complex for compilation."}}),
            BadFormat,
        ),
        (
            Provider::Claude,
            400,
            json!({"error": {"type": "invalid_request_error", "message": "This model does not support the effort parameter."}}),
            BadFormat,
        ),
        (
            Provider::Gemini,
            400,
            json!([{"error": {"code": 400, "message": "API key not valid. Please pass a valid API key.", "status": "INVALID_ARGUMENT", "details": [{"reason": "API_KEY_INVALID"}]}}]),
            BadKey,
        ),
        (
            Provider::Gemini,
            401,
            json!({"error": {"code": "authentication", "message": "x"}}),
            BadKey,
        ),
        (
            Provider::Gemini,
            400,
            json!({"error": {"code": 400, "message": "The specified schema produces a constraint that has too many states", "status": "INVALID_ARGUMENT"}}),
            BadFormat,
        ),
        (
            Provider::Gemini,
            402,
            json!({"error": {"code": "payment_required", "message": "x"}}),
            NoCredit,
        ),
        (
            Provider::Gemini,
            429,
            json!({"error": {"code": "quota_exceeded", "message": "x"}}),
            LimitReached,
        ),
        (
            Provider::Gemini,
            429,
            json!({"error": {"code": "rate_limit_exceeded", "message": "x"}}),
            TooFast,
        ),
        (
            Provider::Gemini,
            503,
            json!({"error": {"code": "service_unavailable", "message": "x"}}),
            Busy,
        ),
        (
            Provider::OpenAi,
            401,
            json!({"error": {"message": "Incorrect API key provided", "type": "invalid_request_error", "code": "invalid_api_key"}}),
            BadKey,
        ),
        (
            Provider::OpenAi,
            429,
            json!({"error": {"message": "x", "type": "insufficient_quota", "code": "credit_balance_exhausted"}}),
            NoCredit,
        ),
        (
            Provider::OpenAi,
            429,
            json!({"error": {"message": "x", "type": "insufficient_quota", "code": "project_spend_limit_exceeded"}}),
            LimitReached,
        ),
        (
            Provider::OpenAi,
            429,
            json!({"error": {"message": "x", "type": "requests", "code": "rate_limit_exceeded"}}),
            TooFast,
        ),
        (
            Provider::OpenAi,
            400,
            json!({"error": {"message": "Unsupported parameter: 'reasoning_effort'", "code": "unsupported_parameter"}}),
            BadFormat,
        ),
        (
            Provider::OpenAi,
            404,
            json!({"error": {"message": "The model does not exist", "code": "model_not_found"}}),
            BadModel,
        ),
        (
            Provider::OpenAi,
            400,
            json!({"error": {"message": "This model's maximum context length is 8192 tokens", "code": "context_length_exceeded"}}),
            Other,
        ),
        (
            Provider::OpenRouter,
            401,
            json!({"error": {"code": 401, "message": "User not found."}}),
            BadKey,
        ),
        (
            Provider::OpenRouter,
            402,
            json!({"error": {"code": 402, "message": "x"}}),
            NoCredit,
        ),
        (
            Provider::OpenRouter,
            402,
            json!({"error": {"code": 402, "message": "x", "metadata": {"limit_source": "openrouter_in_flight_budget"}}}),
            TooFast,
        ),
        (
            Provider::OpenRouter,
            404,
            json!({"error": {"code": 404, "message": "No endpoints found that support the requested parameters"}}),
            BadFormat,
        ),
        // Errors that arrive inside a success.
        (
            Provider::OpenRouter,
            200,
            json!({"error": {"code": 502, "message": "x"}}),
            Busy,
        ),
        (
            Provider::OpenRouter,
            200,
            json!({"choices": [{"error": {"code": 429, "message": "x"}}]}),
            TooFast,
        ),
        (
            Provider::Ollama,
            404,
            json!({"error": "model \"x\" not found, try pulling it first"}),
            BadModel,
        ),
        (
            Provider::Ollama,
            500,
            json!({"error": "failed to load model vocabulary required for format"}),
            BadFormat,
        ),
        (
            Provider::LmStudio,
            400,
            json!({"error": "'response_format.type' must be 'json_schema' or 'text'"}),
            BadFormat,
        ),
    ];
    for (provider, status, body, wanted) in cases {
        let mut service = Service::of(*provider);
        service.model = "some-model".into();
        let problem = read_answer(&service, KEY, *status, None, &body.to_string()).unwrap_err();
        assert_eq!(problem.kind, *wanted, "{provider:?} {status} {body}");
        assert!(
            problem.say.ends_with('.') && !problem.say.contains('!'),
            "{}",
            problem.say
        );
        assert!(
            !problem.say.contains('{') && !problem.say.contains("null"),
            "{}",
            problem.say
        );
    }
}

#[test]
fn a_key_never_shows_up_in_a_problem() {
    let service = Service::of(Provider::OpenAi);
    for message in [
        format!("Incorrect API key provided: {KEY}. You can find your key at https://platform.openai.com"),
        "Incorrect API key provided: sk-test-****************cdef.".into(),
        format!("\"{KEY}\""),
    ] {
        let body = json!({"error": {"message": message, "code": "invalid_api_key"}}).to_string();
        let problem = read_answer(&service, KEY, 401, None, &body).unwrap_err();
        let all = format!("{problem} {problem:?} {}", serde_json::to_string(&problem).unwrap());
        assert!(!all.contains("sk-test") && !all.contains("cdef"), "{all}");
    }
    let page = read_answer(
        &service,
        KEY,
        502,
        None,
        "<html><body>Bad gateway</body></html>",
    )
    .unwrap_err();
    assert_eq!(
        (page.kind, page.detail.as_str()),
        (ProblemKind::Busy, "Error 502")
    );
    let page = read_answer(&service, KEY, 200, None, "<html>login</html>").unwrap_err();
    assert_eq!(page.kind, ProblemKind::Unreachable);
}

#[test]
fn waiting_times_are_read() {
    let body = json!({"error": {"type": "rate_limit_error", "message": "x"}}).to_string();
    let wait = |header| {
        read_answer(&Service::of(Provider::Claude), KEY, 429, header, &body)
            .unwrap_err()
            .retry_after_secs
    };
    assert_eq!(wait(Some("7")), Some(7.0));
    assert_eq!(wait(Some("Wed, 23 Dec 2026 20:00:00 GMT")), None);
    assert_eq!(wait(None), None);
}

#[test]
fn catalogue_is_complete() {
    use Provider::*;
    let ids: Vec<Provider> = catalogue().iter().map(|p| p.id).collect();
    assert_eq!(
        ids,
        [Claude, Gemini, OpenAi, OpenRouter, Ollama, LmStudio, Custom]
    );
    for p in catalogue() {
        assert_eq!(p.needs_key, !p.key_page.is_empty(), "{}", p.name);
        assert!(
            p.default_model.is_empty() || p.models.iter().any(|(id, _)| *id == p.default_model)
        );
        assert!(
            !p.note.contains("  ") && p.note.ends_with('.'),
            "{}",
            p.note
        );
        assert_eq!(
            serde_json::from_value::<Provider>(json!(p.id)).unwrap(),
            p.id
        );
    }
    assert_eq!(json!([OpenAi, LmStudio]), json!(["openAi", "lmStudio"]));
}
