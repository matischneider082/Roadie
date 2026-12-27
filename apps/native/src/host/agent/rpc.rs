//! The Model Context Protocol, as spoken by `roadie-mcp` with an AI app.
//!
//! One JSON-RPC message per line. Two generations of the protocol are in use, and an AI app may start with
//! either: since 2026-07-28 every request says which version it speaks, before that a conversation begins
//! with `initialize`. [`Rpc::hear`] serves both, request by request, and never gives up on a message it does
//! not know. Nothing here reads or writes; the program around it does.

use super::wire::Answer;
use rh_ai::{
    cards::{self, CARD_URIS, MCP_APP_MIME},
    encyclopedia, repro,
    tools::{instructions, tools, Tool},
};
use serde_json::{json, Map, Value};

const MODERN: &str = "2026-07-28";
/// Newest first.
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_KEY: &str = "io.modelcontextprotocol/clientInfo";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";
/// The tools only change with a new version of the program. In milliseconds.
const GOOD_FOR: u32 = 3_600_000;

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const NO_SUCH_METHOD: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
/// MCP standard JSON-RPC error code when a requested resource URI does not exist.
const RESOURCE_NOT_FOUND: i32 = -32002;
const WRONG_VERSION: i32 = -32022;

/// What to do about a line.
#[derive(Debug, PartialEq)]
pub enum Reaction {
    Nothing,
    Say(Value),
    /// Run a tool, then say [`Call::answered`].
    Run(Call),
    /// The answer to this request is no longer wanted.
    Forget(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub id: Value,
    pub tool: String,
    pub args: Value,
    modern: bool,
}

impl Call {
    pub fn answered(&self, answer: &Answer) -> Value {
        let mut content = vec![json!({"type": "text", "text": answer.text})];
        if let Some(data) = &answer.picture {
            content.push(json!({"type": "image", "data": data, "mimeType": "image/png"}));
        }
        let mut result = json!({"content": content, "isError": answer.error});
        if let Some(structured) = &answer.structured {
            result["structuredContent"] = structured.clone();
        }
        if let Some(uri) = &answer.card_uri {
            result["_meta"] = json!({
                "ui": { "resourceUri": uri },
                "openai/outputTemplate": uri,
            });
        }
        if self.modern {
            result["resultType"] = "complete".into();
        }
        success(&self.id, result)
    }
}

/// Everything known about the AI app on the other side.
pub struct Rpc {
    tools: Vec<Tool>,
    client: Option<String>,
}

impl Default for Rpc {
    fn default() -> Self {
        Self::new()
    }
}

impl Rpc {
    pub fn new() -> Self {
        Self {
            tools: tools(&rh_session::catalog().grooves),
            client: None,
        }
    }

    /// The AI app's name as a player knows it, once it has introduced itself.
    pub fn client(&self) -> Option<&str> {
        self.client.as_deref()
    }

    pub fn hear(&mut self, line: &str) -> Reaction {
        let line = line.trim();
        if line.is_empty() {
            return Reaction::Nothing;
        }
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return failure(&Value::Null, PARSE_ERROR, "That line is not JSON.");
        };
        let id = message.get("id").cloned();
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            let answer_to_us = message.get("result").is_some() || message.get("error").is_some();
            return if answer_to_us {
                Reaction::Nothing
            } else {
                failure(&id.unwrap_or_default(), INVALID_REQUEST, "Not a request.")
            };
        };
        let nothing = Value::Null;
        let params = message.get("params").unwrap_or(&nothing);
        self.meet(params);
        match id {
            Some(id) => self.request(id, method, params),
            None if method == "notifications/cancelled" => {
                Reaction::Forget(params["requestId"].clone())
            }
            None => Reaction::Nothing,
        }
    }

    fn request(&mut self, id: Value, method: &str, params: &Value) -> Reaction {
        let version = params["_meta"][VERSION_KEY].as_str();
        if let Some(wrong) = version.filter(|v| *v != MODERN && method != "initialize") {
            return Reaction::Say(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": WRONG_VERSION,
                    "message": "Unsupported protocol version",
                    "data": {"supported": [MODERN], "requested": wrong},
                },
            }));
        }
        let modern = version.is_some();
        let result = match method {
            "server/discover" => json!({
                "supportedVersions": [MODERN],
                "capabilities": server_capabilities(),
                "instructions": instructions(),
                "_meta": {SERVER_KEY: server_info()},
            }),
            "initialize" => {
                let wanted = params["protocolVersion"].as_str().unwrap_or("");
                let version = LEGACY.iter().find(|v| **v == wanted).unwrap_or(&LEGACY[0]);
                return Reaction::Say(success(
                    &id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": server_capabilities(),
                        "serverInfo": server_info(),
                        "instructions": instructions(),
                    }),
                ));
            }
            "ping" => return Reaction::Say(success(&id, json!({}))),
            "tools/list" => json!({"tools": self.tools}),
            "tools/call" => return self.call(id, params, modern),
            "resources/list" => json!({"resources": resource_list()}),
            "resources/read" => match read_resource(params) {
                Ok(result) => result,
                Err((code, message)) => return failure(&id, code, &message),
            },
            _ => {
                return failure(
                    &id,
                    NO_SUCH_METHOD,
                    &format!("There is no method {method}."),
                )
            }
        };
        let cached = modern || method == "server/discover";
        Reaction::Say(success(&id, if cached { lasting(result) } else { result }))
    }

    fn call(&self, id: Value, params: &Value, modern: bool) -> Reaction {
        let tool = params["name"].as_str().unwrap_or("");
        if !self.tools.iter().any(|t| t.name == tool) {
            return failure(&id, INVALID_PARAMS, &format!("Unknown tool: {tool}"));
        }
        let args = match params.get("arguments") {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(args) => args.clone(),
        };
        Reaction::Run(Call {
            id,
            tool: tool.into(),
            args,
            modern,
        })
    }

    fn meet(&mut self, params: &Value) {
        let info = [&params["clientInfo"], &params["_meta"][CLIENT_KEY]]
            .into_iter()
            .find(|i| i.is_object());
        if let Some(info) = info {
            self.client = Some(known_as(info)).filter(|n| !n.is_empty());
        }
    }
}

fn server_info() -> Value {
    json!({"name": "roadie", "title": "Roadie", "version": env!("CARGO_PKG_VERSION")})
}

/// Capabilities advertised to MCP clients, including the MCP Apps interactive UI extension.
fn server_capabilities() -> Value {
    json!({
        "tools": {},
        "resources": {},
        "extensions": {
            "io.modelcontextprotocol/ui": {
                "mimeTypes": [MCP_APP_MIME]
            }
        }
    })
}

/// Static MCP resource descriptors served directly from embedded assets without a pipe round-trip.
fn resource_list() -> Value {
    const ENTRIES: [(&str, &str, &str); 8] = [
        (
            "roadie://encyclopedia",
            "Gear Encyclopedia",
            "Full Roadie gear encyclopedia JSON (instruments, amps, cabs, mics, and fx).",
        ),
        (
            "roadie://encyclopedia/instruments",
            "Encyclopedia Instruments",
            "Sourced instrument entries across guitars, basses, drums, keyboards, and horns.",
        ),
        (
            "roadie://encyclopedia/amps",
            "Encyclopedia Amps",
            "Sourced amplifier head entries with matched cabs, power classes, and circuit mods.",
        ),
        (
            "roadie://encyclopedia/cabs",
            "Encyclopedia Cabinets",
            "Sourced loudspeaker cabinet entries and acoustic voicing stats.",
        ),
        (
            "roadie://encyclopedia/mics",
            "Encyclopedia Microphones",
            "Sourced studio microphone and placement entries.",
        ),
        (
            "roadie://encyclopedia/fx",
            "Encyclopedia Effects",
            "Sourced dirt, compressor, echo, space, and motion pedal entries.",
        ),
        (
            "roadie://lock",
            "Preset Derivation Lockfile",
            "Content-addressed roadie-derivation/v1 lockfile covering 100% of Roadie factory presets.",
        ),
        (
            "roadie://profiles/schema",
            "Sound Derivation Schema",
            "Schema, canonical JSON hash rules, metric definitions, and stats formulas for roadie-derivation/v1.",
        ),
    ];
    let mut items: Vec<Value> = ENTRIES
        .iter()
        .map(|(uri, name, description)| {
            json!({
                "uri": uri,
                "name": name,
                "description": description,
                "mimeType": "application/json",
            })
        })
        .collect();
    for (uri, name, description) in CARD_URIS {
        items.push(json!({
            "uri": uri,
            "name": name,
            "description": description,
            "mimeType": MCP_APP_MIME,
        }));
    }
    Value::Array(items)
}

/// Resolve a static `roadie://` or `ui://roadie/*` resource URI directly in-process, returning `-32002` when unknown.
fn read_resource(params: &Value) -> Result<Value, (i32, String)> {
    let Some(uri) = params.get("uri").and_then(Value::as_str).map(str::trim) else {
        return Err((
            INVALID_PARAMS,
            "resources/read requires a string uri parameter.".into(),
        ));
    };
    if let Some(html) = cards::render_card_html(uri) {
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": MCP_APP_MIME,
                "text": html,
            }]
        }));
    }
    let text = match uri {
        "roadie://encyclopedia" => rh_dsp::presets::encyclopedia_json().to_owned(),
        "roadie://encyclopedia/instruments" => {
            encyclopedia::encyclopedia_section_json("instruments")
                .ok_or_else(|| (RESOURCE_NOT_FOUND, format!("Unknown resource: {uri}")))?
        }
        "roadie://encyclopedia/amps" => encyclopedia::encyclopedia_section_json("amps")
            .ok_or_else(|| (RESOURCE_NOT_FOUND, format!("Unknown resource: {uri}")))?,
        "roadie://encyclopedia/cabs" => encyclopedia::encyclopedia_section_json("cabs")
            .ok_or_else(|| (RESOURCE_NOT_FOUND, format!("Unknown resource: {uri}")))?,
        "roadie://encyclopedia/mics" => encyclopedia::encyclopedia_section_json("mics")
            .ok_or_else(|| (RESOURCE_NOT_FOUND, format!("Unknown resource: {uri}")))?,
        "roadie://encyclopedia/fx" => encyclopedia::encyclopedia_section_json("fx")
            .ok_or_else(|| (RESOURCE_NOT_FOUND, format!("Unknown resource: {uri}")))?,
        "roadie://lock" => rh_dsp::presets::lock_json().to_owned(),
        "roadie://profiles/schema" => repro::profile_schema().to_string(),
        _ => {
            return Err((
                RESOURCE_NOT_FOUND,
                format!("Resource not found: {uri}. Call resources/list to see available URIs."),
            ))
        }
    };
    Ok(json!({
        "contents": [{
            "uri": uri,
            "mimeType": "application/json",
            "text": text,
        }]
    }))
}

fn success(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn failure(id: &Value, code: i32, message: &str) -> Reaction {
    let error = json!({"code": code, "message": message});
    Reaction::Say(json!({"jsonrpc": "2.0", "id": id, "error": error}))
}

/// What the newer protocol adds to an answer that may be kept for a while.
fn lasting(mut result: Value) -> Value {
    result["resultType"] = "complete".into();
    result["ttlMs"] = GOOD_FOR.into();
    result["cacheScope"] = "public".into();
    result
}

/// The name under which a player knows an AI app. Programs introduce themselves as "claude-ai" and such.
fn known_as(info: &Value) -> String {
    let text = |key| info[key].as_str().unwrap_or("").trim();
    let name = text("name").to_lowercase();
    const KNOWN: [(&str, &str); 9] = [
        ("claude-code", "Claude Code"),
        ("claude", "Claude"),
        ("antigravity", "Antigravity"),
        ("chatgpt", "ChatGPT"),
        ("openai", "ChatGPT"),
        ("cursor", "Cursor"),
        ("visual studio code", "VS Code"),
        ("vscode", "VS Code"),
        ("codex", "Codex"),
    ];
    if let Some((_, known)) = KNOWN.iter().find(|(start, _)| name.starts_with(start)) {
        return (*known).into();
    }
    let own = if text("title").is_empty() {
        text("name")
    } else {
        text("title")
    };
    super::wire::short_name(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(rpc: &mut Rpc, line: Value) -> Value {
        match rpc.hear(&line.to_string()) {
            Reaction::Say(message) => message,
            other => panic!("expected an answer, got {other:?}"),
        }
    }

    fn meta(version: &str) -> Value {
        json!({VERSION_KEY: version, CLIENT_KEY: {"name": "claude-ai", "version": "1"}})
    }

    #[test]
    fn older_apps_shake_hands_first() {
        let mut rpc = Rpc::new();
        for (asked, got) in [("2025-06-18", "2025-06-18"), ("1999-01-01", "2025-11-25")] {
            let hello = said(
                &mut rpc,
                json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
                    "protocolVersion": asked, "capabilities": {},
                    "clientInfo": {"name": "claude-code", "version": "2"},
                }}),
            );
            assert_eq!(hello["id"], 0);
            assert_eq!(hello["result"]["protocolVersion"], got);
            assert_eq!(hello["result"]["serverInfo"]["name"], "roadie");
        }
        assert_eq!(rpc.client(), Some("Claude Code"));
        let quiet = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        assert_eq!(rpc.hear(&quiet.to_string()), Reaction::Nothing);
        let list = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": "a", "method": "tools/list"}),
        );
        assert!(list["result"]["tools"].is_array());
        assert!(
            list["result"].get("resultType").is_none(),
            "only newer apps expect it"
        );
        let ping = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": 5, "method": "ping"}),
        );
        assert_eq!(ping["result"], json!({}));
    }

    #[test]
    fn newer_apps_say_their_version_every_time() {
        let mut rpc = Rpc::new();
        let found = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": "d", "method": "server/discover",
                "params": {"_meta": meta(MODERN)}}),
        );
        let result = &found["result"];
        assert_eq!(result["supportedVersions"], json!([MODERN]));
        assert_eq!(result["resultType"], "complete");
        assert_eq!(result["_meta"][SERVER_KEY]["title"], "Roadie");
        assert_eq!(rpc.client(), Some("Claude"));
        let list = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {"_meta": meta(MODERN)}}),
        );
        assert_eq!(list["result"]["cacheScope"], "public");
        let wrong = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {"_meta": meta("2030-01-01")}}),
        );
        assert_eq!(wrong["error"]["code"], WRONG_VERSION);
        assert_eq!(wrong["error"]["data"]["supported"], json!([MODERN]));
    }

    #[test]
    fn nothing_an_app_says_ends_the_conversation() {
        let mut rpc = Rpc::new();
        assert_eq!(rpc.hear("  \r\n"), Reaction::Nothing);
        for (line, code) in [
            ("{ half", PARSE_ERROR),
            ("[]", INVALID_REQUEST),
            ("{\"id\": 4}", INVALID_REQUEST),
            ("{\"id\": 4, \"method\": \"prompts/list\"}", NO_SUCH_METHOD),
            (
                "{\"id\": 4, \"method\": \"tools/call\", \"params\": {\"name\": \"rm\"}}",
                INVALID_PARAMS,
            ),
            ("{\"id\": 4, \"method\": \"tools/call\"}", INVALID_PARAMS),
        ] {
            let Reaction::Say(answer) = rpc.hear(line) else {
                panic!("no answer to {line}");
            };
            assert_eq!(answer["error"]["code"], code, "{line}");
        }
        assert_eq!(rpc.hear("{\"id\": 1, \"result\": {}}"), Reaction::Nothing);
        assert_eq!(
            rpc.hear("{\"method\": \"notifications/cancelled\", \"params\": {\"requestId\": 7}}"),
            Reaction::Forget(json!(7))
        );
    }

    #[test]
    fn answers_carry_words_and_pictures() {
        let call = |modern| Call {
            id: json!(9),
            tool: "x".into(),
            args: json!({}),
            modern,
        };
        let answer = Answer {
            text: "Darker.".into(),
            picture: Some("AAAA".into()),
            structured: Some(json!({"kind": "amp"})),
            card_uri: Some("ui://roadie/amp-card".into()),
            error: false,
        };
        let message = call(true).answered(&answer);
        let result = &message["result"];
        assert_eq!(result["content"][0]["text"], "Darker.");
        assert_eq!(result["content"][1]["mimeType"], "image/png");
        assert_eq!(result["structuredContent"]["kind"], "amp");
        assert_eq!(result["_meta"]["ui"]["resourceUri"], "ui://roadie/amp-card");
        assert_eq!(
            (&result["isError"], &result["resultType"]),
            (&json!(false), &json!("complete"))
        );
        let message = call(false).answered(&Answer::problem("No."));
        assert_eq!(message["result"]["isError"], true);
        assert!(message["result"].get("resultType").is_none());
    }

    #[test]
    fn apps_are_called_what_people_call_them() {
        let known = |name: &str, title: &str| known_as(&json!({"name": name, "title": title}));
        assert_eq!(known("claude-code", "Claude Code"), "Claude Code");
        assert_eq!(known("claude-ai", ""), "Claude");
        assert_eq!(known("Antigravity-client", ""), "Antigravity");
        assert_eq!(known("Visual Studio Code - Insiders", ""), "VS Code");
        assert_eq!(known("my-agent", "My agent"), "My agent");
        assert_eq!(known("line\nbreak\u{7}", ""), "line break");
        assert!(known(&"x".repeat(500), "").chars().count() <= 40);
    }

    // Verify resources capability, MCP Apps UI extension, resources/list, resources/read for all 11 URIs, and -32002.
    #[test]
    fn resources_are_advertised_listed_and_read_directly() {
        let mut rpc = Rpc::new();
        let hello = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "claude-code", "version": "1"},
            }}),
        );
        assert_eq!(hello["result"]["capabilities"]["resources"], json!({}));
        assert_eq!(
            hello["result"]["capabilities"]["extensions"]["io.modelcontextprotocol/ui"]
                ["mimeTypes"],
            json!([MCP_APP_MIME])
        );

        let discover = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": 2, "method": "server/discover",
                "params": {"_meta": meta(MODERN)}}),
        );
        assert_eq!(discover["result"]["capabilities"]["resources"], json!({}));

        let list = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": 3, "method": "resources/list"}),
        );
        let resources = list["result"]["resources"].as_array().unwrap();
        assert_eq!(resources.len(), 11);

        for res in resources {
            let uri = res["uri"].as_str().unwrap();
            let got = said(
                &mut rpc,
                json!({"jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": {"uri": uri}}),
            );
            let content = &got["result"]["contents"][0];
            assert_eq!(content["uri"], uri);
            if uri.starts_with("ui://") {
                assert_eq!(content["mimeType"], MCP_APP_MIME);
                let html = content["text"].as_str().unwrap();
                assert!(html.contains("ui/initialize"), "{uri}");
            } else {
                assert_eq!(content["mimeType"], "application/json");
                let parsed: Value = serde_json::from_str(content["text"].as_str().unwrap())
                    .unwrap_or_else(|e| panic!("{uri} is not valid JSON: {e}"));
                assert!(parsed.is_object() || parsed.is_array(), "{uri}");
            }
        }

        // Unknown URI returns MCP standard -32002 Resource Not Found.
        let missing = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": 5, "method": "resources/read", "params": {"uri": "roadie://nope"}}),
        );
        assert_eq!(missing["error"]["code"], RESOURCE_NOT_FOUND);

        // Missing uri parameter returns -32602 Invalid Params.
        let bad = said(
            &mut rpc,
            json!({"jsonrpc": "2.0", "id": 6, "method": "resources/read", "params": {}}),
        );
        assert_eq!(bad["error"]["code"], INVALID_PARAMS);
    }
}
