//! Agent-User Interaction Protocol (AG-UI) event stream types, RFC 6902 JSON Patch diffing,
//! and Server-Sent Events (SSE) encoding shared across native and web hosts.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// ---------------------------------------------------------------- protocol types

/// Incoming message inside an [`AgUiRunInput`] conversation array.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgUiMessage {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub content: String,
}

/// Request payload sent to `POST /v1/ag-ui` by Roadie or third-party AG-UI clients.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgUiRunInput {
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub run_id: String,
    #[serde(default)]
    pub state: Value,
    #[serde(default)]
    pub messages: Vec<AgUiMessage>,
    #[serde(default)]
    pub forwarded_props: Value,
}

/// Single RFC 6902 JSON Patch operation emitted inside `STATE_DELTA`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JsonPatchOp {
    pub op: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

impl JsonPatchOp {
    /// Build an RFC 6902 `replace` operation for the given JSON Pointer path.
    pub fn replace(path: impl Into<String>, value: Value) -> Self {
        Self {
            op: "replace".into(),
            path: path.into(),
            value: Some(value),
        }
    }

    /// Build an RFC 6902 `add` operation for the given JSON Pointer path.
    pub fn add(path: impl Into<String>, value: Value) -> Self {
        Self {
            op: "add".into(),
            path: path.into(),
            value: Some(value),
        }
    }

    /// Build an RFC 6902 `remove` operation for the given JSON Pointer path.
    pub fn remove(path: impl Into<String>) -> Self {
        Self {
            op: "remove".into(),
            path: path.into(),
            value: None,
        }
    }
}

/// Standard AG-UI event envelope serialized with `SCREAMING_SNAKE_CASE` type tags.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AgUiEvent {
    #[serde(rename_all = "camelCase")]
    RunStarted {
        thread_id: String,
        run_id: String,
        timestamp: u64,
    },
    #[serde(rename_all = "camelCase")]
    StepStarted { step_name: String, timestamp: u64 },
    #[serde(rename_all = "camelCase")]
    StepFinished { step_name: String, timestamp: u64 },
    #[serde(rename_all = "camelCase")]
    TextMessageStart {
        message_id: String,
        role: String,
        timestamp: u64,
    },
    #[serde(rename_all = "camelCase")]
    TextMessageContent { message_id: String, delta: String },
    #[serde(rename_all = "camelCase")]
    TextMessageEnd { message_id: String },
    #[serde(rename_all = "camelCase")]
    ToolCallStart {
        tool_call_id: String,
        tool_call_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        parent_message_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    ToolCallArgs { tool_call_id: String, delta: String },
    #[serde(rename_all = "camelCase")]
    ToolCallEnd { tool_call_id: String },
    #[serde(rename_all = "camelCase")]
    ToolCallResult {
        message_id: String,
        tool_call_id: String,
        content: String,
        role: String,
    },
    #[serde(rename_all = "camelCase")]
    StateSnapshot { snapshot: Value },
    #[serde(rename_all = "camelCase")]
    StateDelta { delta: Vec<JsonPatchOp> },
    #[serde(rename_all = "camelCase")]
    Custom { name: String, value: Value },
    #[serde(rename_all = "camelCase")]
    RunFinished {
        thread_id: String,
        run_id: String,
        result: Value,
    },
    #[serde(rename_all = "camelCase")]
    RunError {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
}

// ---------------------------------------------------------------- SSE & diffing helpers

/// Custom AG-UI event name carrying a Roadie generative Amp, Pedal, or Rig card payload.
pub const CARD_EVENT_NAME: &str = "roadie.ui.card";

/// Encode one AG-UI event as a single SSE `data:` frame terminated by a blank line.
pub fn encode_sse(event: &AgUiEvent) -> String {
    let payload = serde_json::to_string(event).unwrap_or_else(|_| "{}".into());
    format!("data: {payload}\n\n")
}

/// Diff two canonical rig snapshots into deterministic RFC 6902 JSON Patch operations.
pub fn diff_rig_state(before: &Value, after: &Value) -> Vec<JsonPatchOp> {
    let mut ops = Vec::new();
    diff_values("", before, after, &mut ops);
    ops
}

/// Recursively emit RFC 6902 operations comparing `before` against `after` at `pointer`.
fn diff_values(pointer: &str, before: &Value, after: &Value, ops: &mut Vec<JsonPatchOp>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, old_val) in a {
                let child = format!("{pointer}/{}", escape_pointer(key));
                match b.get(key) {
                    Some(new_val) => diff_values(&child, old_val, new_val, ops),
                    None => ops.push(JsonPatchOp::remove(child)),
                }
            }
            for (key, new_val) in b {
                if !a.contains_key(key) {
                    let child = format!("{pointer}/{}", escape_pointer(key));
                    ops.push(JsonPatchOp::add(child, new_val.clone()));
                }
            }
        }
        _ => ops.push(JsonPatchOp::replace(
            if pointer.is_empty() { "/" } else { pointer },
            after.clone(),
        )),
    }
}

/// Escape `~` and `/` per RFC 6901 so JSON Pointer segments remain unambiguous.
fn escape_pointer(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

/// Wrap a serializable generative UI card as a `CUSTOM` `roadie.ui.card` AG-UI event.
pub fn card_event(card: Value) -> AgUiEvent {
    AgUiEvent::Custom {
        name: CARD_EVENT_NAME.into(),
        value: card,
    }
}

/// Build an AG-UI `RUN_FINISHED` event with reply and card bundle payload.
pub fn run_finished(thread_id: &str, run_id: &str, reply: Value, cards: Vec<Value>) -> AgUiEvent {
    AgUiEvent::RunFinished {
        thread_id: thread_id.into(),
        run_id: run_id.into(),
        result: json!({ "reply": reply, "cards": cards }),
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_tags_follow_ag_ui_screaming_snake_case() {
        let samples = vec![
            (
                AgUiEvent::RunStarted {
                    thread_id: "t1".into(),
                    run_id: "r1".into(),
                    timestamp: 10,
                },
                "RUN_STARTED",
            ),
            (
                AgUiEvent::StateSnapshot {
                    snapshot: json!({ "amp": { "head": "plexi" } }),
                },
                "STATE_SNAPSHOT",
            ),
            (
                AgUiEvent::StateDelta {
                    delta: vec![JsonPatchOp::replace("/amp/head", json!("tweed"))],
                },
                "STATE_DELTA",
            ),
            (
                AgUiEvent::Custom {
                    name: CARD_EVENT_NAME.into(),
                    value: json!({ "kind": "amp" }),
                },
                "CUSTOM",
            ),
            (
                AgUiEvent::RunFinished {
                    thread_id: "t1".into(),
                    run_id: "r1".into(),
                    result: json!({}),
                },
                "RUN_FINISHED",
            ),
        ];
        for (event, expected_type) in samples {
            let val = serde_json::to_value(&event).unwrap();
            assert_eq!(val["type"], expected_type);
            let sse = encode_sse(&event);
            assert!(sse.starts_with("data: "));
            assert!(sse.ends_with("\n\n"));
        }
    }

    #[test]
    fn diff_rig_state_emits_rfc6902_patch_ops() {
        let before = json!({
            "amp": { "head": "clean", "mod": "stock", "cab": "matched", "mic": "dynamic57" },
            "dirt": { "kind": "none", "amount": 0 },
            "macros": { "drive": 20, "tone": 50 },
            "bypass": ["motion"]
        });
        let after = json!({
            "amp": { "head": "plexi", "mod": "hotRod", "cab": "cab4x12Green", "mic": "ribbon121" },
            "dirt": { "kind": "overdrive", "amount": 40 },
            "macros": { "drive": 65, "tone": 50 },
            "bypass": []
        });
        let ops = diff_rig_state(&before, &after);
        assert!(ops.contains(&JsonPatchOp::replace("/amp/head", json!("plexi"))));
        assert!(ops.contains(&JsonPatchOp::replace("/amp/mod", json!("hotRod"))));
        assert!(ops.contains(&JsonPatchOp::replace("/dirt/kind", json!("overdrive"))));
        assert!(ops.contains(&JsonPatchOp::replace("/macros/drive", json!(65))));
        assert!(ops.contains(&JsonPatchOp::replace("/bypass", json!([]))));
        assert!(!ops.iter().any(|op| op.path == "/macros/tone"));
    }
}
