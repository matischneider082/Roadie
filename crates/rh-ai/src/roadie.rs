//! Local Roadie assistant. A run is synchronous on the control thread. The two hosts consume
//! the same ordered AG-UI events. Neither guide matches nor model replies are executable.

mod commands;
mod effects;
mod guide;
mod timing;

use rh_model::Action;
use rh_session::Session;
use serde::Serialize;

pub trait Workstation {
    fn session(&self) -> &Session;
    fn dispatch(&mut self, action: Action);
}

#[derive(Debug, Serialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    RunStarted {
        thread_id: &'static str,
        run_id: String,
    },
    ToolCallStart {
        tool_call_id: String,
        tool_call_name: &'static str,
    },
    ToolCallArgs {
        tool_call_id: String,
        delta: String,
    },
    ToolCallEnd {
        tool_call_id: String,
    },
    ToolCallResult {
        message_id: String,
        tool_call_id: String,
        role: &'static str,
        content: String,
    },
    TextMessageStart {
        message_id: String,
        role: &'static str,
    },
    TextMessageContent {
        message_id: String,
        delta: String,
    },
    TextMessageEnd {
        message_id: String,
    },
    RunFinished {
        thread_id: &'static str,
        run_id: String,
    },
}

/// Only the results and answers are spoken to the player.
impl Event {
    pub fn line(&self) -> Option<&str> {
        match self {
            Self::ToolCallResult { content, .. } => Some(content),
            Self::TextMessageContent { delta, .. } => Some(delta),
            _ => None,
        }
    }
}

struct Step {
    tool: &'static str,
    action: Action,
    result: String,
}

impl Step {
    fn new(tool: &'static str, action: Action, result: impl Into<String>) -> Self {
        Self {
            tool,
            action,
            result: result.into(),
        }
    }
}

const THREAD: &str = "roadie";

pub fn run(desk: &mut impl Workstation, number: u32, input: &str, audio_ready: bool) -> Vec<Event> {
    let run_id = number.to_string();
    let mut events = vec![Event::RunStarted {
        thread_id: THREAD,
        run_id: run_id.clone(),
    }];
    let mut answer = |text: String| {
        let message_id = format!("{number}-answer");
        events.push(Event::TextMessageStart {
            message_id: message_id.clone(),
            role: "assistant",
        });
        events.push(Event::TextMessageContent {
            message_id: message_id.clone(),
            delta: text,
        });
        events.push(Event::TextMessageEnd { message_id });
    };
    match commands::plan(desk.session(), input) {
        Err(text) => answer(text),
        Ok(_) if desk.session().is_recording() => {
            answer("Finish the take first. You can still ask about the guide.".into())
        }
        Ok(steps) if !audio_ready && steps.iter().any(|s| s.tool == "start_playback") => {
            answer("Start the sound output first, then try again.".into())
        }
        Ok(steps) => {
            for (n, step) in steps.into_iter().enumerate() {
                let tool_call_id = format!("{number}-{n}");
                events.push(Event::ToolCallStart {
                    tool_call_id: tool_call_id.clone(),
                    tool_call_name: step.tool,
                });
                events.push(Event::ToolCallArgs {
                    tool_call_id: tool_call_id.clone(),
                    delta: serde_json::to_string(&step.action).expect("serializable action"),
                });
                events.push(Event::ToolCallEnd {
                    tool_call_id: tool_call_id.clone(),
                });
                // A rejected edit must not start playback or run any later steps.
                let transport = matches!(
                    step.action,
                    Action::PlayStop | Action::Seek { .. } | Action::Rewind
                );
                let before = desk.session().view().revision;
                desk.dispatch(Action::EndGesture);
                desk.dispatch(step.action);
                let view = desk.session().view();
                let changed = transport || view.revision != before;
                let content = if changed {
                    step.result
                } else {
                    view.notice
                        .clone()
                        .unwrap_or_else(|| "Nothing changed.".into())
                };
                desk.dispatch(Action::EndGesture);
                events.push(Event::ToolCallResult {
                    message_id: format!("{tool_call_id}-result"),
                    tool_call_id,
                    role: "tool",
                    content,
                });
                if !changed {
                    break;
                }
            }
        }
    }
    events.push(Event::RunFinished {
        thread_id: THREAD,
        run_id,
    });
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Workstation for Session {
        fn session(&self) -> &Session {
            self
        }
        fn dispatch(&mut self, action: Action) {
            self.dispatch(action);
        }
    }

    fn ask(s: &mut Session, input: &str) -> String {
        run(s, 1, input, true)
            .iter()
            .filter_map(Event::line)
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn questions_search_the_offline_guide_and_invalid_inputs_cannot_edit() {
        let mut session = Session::new();
        let before = session.to_json();
        for (question, expected) in [
            ("How do I loop?", "Cycle"),
            ("How do I share a GIF?", "Silent GIF"),
            ("How do I reset the layout?", "Reset layout"),
            ("How do I check my longest streak?", "Play a song"),
            ("How do I mute drums?", "Guide"),
            ("Play backing at 999 bpm", "40 to 240"),
            ("Volume 120", "0 to 100"),
        ] {
            let answer = ask(&mut session, question);
            assert!(answer.contains(expected), "{question}: {answer}");
        }
        run(&mut session, 2, "Play backing", false);
        assert_eq!(session.to_json(), before);
        assert!(!session.is_playing());
    }

    #[test]
    fn cues_existing_backing_without_replacing_it_and_adjusts_only_the_drummer() {
        let mut session = Session::new();
        ask(&mut session, "Play blues backing at 96 bpm");
        assert!(session.is_playing());
        let tracks = &session.view().project.tracks;
        let part = tracks[1].regions.clone();
        let initial = tracks[1].mix.volume;
        let lead = tracks[0].mix.volume;
        ask(&mut session, "Make the drums quieter");
        assert!(session.view().project.tracks[1].mix.volume < initial);
        assert_eq!(session.view().project.tracks[0].mix.volume, lead);
        ask(&mut session, "Stop");
        ask(&mut session, "Stop");
        assert!(!session.is_playing());
        assert!(ask(&mut session, "Play jazz backing").contains("already"));
        assert!(!session.is_playing());
        ask(&mut session, "Play backing");
        assert!(session.is_playing());
        assert_eq!(session.view().project.tracks[1].regions, part);
    }

    #[test]
    fn the_recording_guard_applies_before_the_first_step() {
        let mut session = Session::new();
        session.dispatch(Action::ToggleRecord);
        let before = session.to_json();
        assert!(ask(&mut session, "Play backing at 124 bpm").contains("Finish"));
        assert!(ask(&mut session, "More space").contains("Finish"));
        assert!(ask(&mut session, "How do I loop?").contains("Guide"));
        assert_eq!(session.to_json(), before);
    }
}
