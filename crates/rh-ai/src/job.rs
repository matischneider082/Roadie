//! One wish from start to finish, without doing any network itself.
//!
//! A [`Job`] says what to do next as a [`Step`]; the app does it and reports back. Everything that is a
//! decision lives here, once for both apps: waiting and trying again when a service is busy, falling back
//! when a server does not understand the answer format, and the single repair request when an answer cannot
//! be read or changed nothing that can be heard. To cancel, drop the job.

use crate::{
    listen, prompt,
    provider::{
        ask_plainly, ask_request, claude_call, claude_plainly, read_answer, read_claude,
        unreachable, ClaudeCall, HttpRequest, Problem, ProblemKind, Provider, SchemaMode, Service,
    },
    reply::read_reply,
    Ask, Reply,
};
use rh_model::{Patch, VoiceParams};
use serde::{Deserialize, Serialize};

/// How often to try again when a service is busy, and how long to wait when it does not say.
const WAITS: [f32; 2] = [2.0, 4.0];
/// Nobody waits longer than this in front of a spinner.
const LONGEST_WAIT: f32 = 20.0;

/// What the app has to do next.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Step {
    /// Send this and pass the outcome to [`Job::answered`].
    Http {
        request: HttpRequest,
    },
    /// Make this call through Anthropic's own library and pass the outcome to [`Job::answered`].
    Claude {
        call: ClaudeCall,
    },
    /// The service is busy. Wait this long, then call [`Job::waited`].
    Wait {
        secs: f32,
    },
    Done {
        reply: Reply,
    },
    /// Show `problem.say` to the player.
    Failed {
        problem: Problem,
    },
}

/// What came of a [`Step`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Answer {
    /// A response of any status. `retry_after` is the header of that name.
    Http {
        status: u16,
        retry_after: Option<String>,
        body: String,
    },
    /// A finished message from Anthropic's library: `stop_reason`, and the text of the **last** text block
    /// (empty when there is none).
    Claude {
        stop_reason: Option<String>,
        text: String,
    },
    /// Nothing came back: refused, no route, or a browser that blocked the call.
    Unreachable,
    TimedOut,
}

pub struct Job {
    ask: Ask,
    service: Service,
    key: String,
    mode: SchemaMode,
    /// Leave out the extras a model may not know.
    plain: bool,
    waits: usize,
    /// The unusable answer and what was wrong with it, once a repair has been asked for.
    repair: Option<(String, String)>,
    /// Better than nothing if the repair goes wrong.
    spare: Option<Reply>,
}

impl Job {
    /// `key` may be empty for services that need none.
    pub fn new(ask: Ask, service: Service, key: &str) -> Self {
        let mode = SchemaMode::first(service.provider);
        Self {
            ask,
            service,
            key: key.trim().to_string(),
            mode,
            plain: false,
            waits: 0,
            repair: None,
            spare: None,
        }
    }

    /// Start with the answer format that worked for this service last time. See [`Job::mode`].
    pub fn with_mode(mut self, mode: SchemaMode) -> Self {
        self.mode = mode;
        self
    }

    /// The answer format in use. Worth remembering per address and model after [`Step::Done`].
    pub fn mode(&self) -> SchemaMode {
        self.mode
    }

    pub fn start(&mut self) -> Step {
        let missing = if self.key.is_empty() && self.service.provider.info().needs_key {
            Some(ProblemKind::NoKey)
        } else if self.service.model.trim().is_empty() {
            Some(ProblemKind::BadModel)
        } else {
            None
        };
        match missing {
            Some(kind) => Step::Failed {
                problem: Problem::of(kind, &self.service),
            },
            None => self.send(),
        }
    }

    pub fn waited(&mut self) -> Step {
        self.send()
    }

    pub fn answered(&mut self, answer: Answer) -> Step {
        let text = match answer {
            Answer::Http {
                status,
                retry_after,
                body,
            } => read_answer(
                &self.service,
                &self.key,
                status,
                retry_after.as_deref(),
                &body,
            ),
            Answer::Claude { stop_reason, text } => read_claude(stop_reason.as_deref(), &text),
            Answer::Unreachable => Err(unreachable(&self.service, false)),
            Answer::TimedOut => Err(unreachable(&self.service, true)),
        };
        match text {
            Ok(text) => self.read(text),
            Err(problem) => self.recover(problem),
        }
    }

    fn send(&self) -> Step {
        let system = prompt::system(self.service.detail());
        let messages = match &self.repair {
            Some((answer, problem)) => prompt::repair(&self.ask, answer, problem),
            None => prompt::messages(&self.ask),
        };
        let (service, key, mode) = (&self.service, self.key.as_str(), self.mode);
        if service.provider == Provider::Claude {
            let call = if self.plain || mode != SchemaMode::Schema {
                claude_plainly(service, system, &messages, mode)
            } else {
                claude_call(service, system, &messages)
            };
            return Step::Claude { call };
        }
        let write = if self.plain { ask_plainly } else { ask_request };
        Step::Http {
            request: write(service, key, system, &messages, mode),
        }
    }

    fn read(&mut self, text: String) -> Step {
        match read_reply(&text) {
            Ok(mut reply) => {
                reply.sounds.truncate(self.ask.ideas.clamp(1, 3) as usize);
                // The player's own guitar stays plugged in: only what follows it was asked for.
                let layers = &self.ask.current.layers;
                if layers
                    .iter()
                    .any(|l| matches!(l.voice, VoiceParams::Live(_)))
                {
                    for sound in &mut reply.sounds {
                        sound.layers.clone_from(layers);
                        sound.id = crate::reply::new_id(sound);
                    }
                }
                match self.unheard(&reply) {
                    Some(problem) if self.repair.is_none() => {
                        self.spare = Some(reply);
                        self.ask_for_repair(text, problem)
                    }
                    _ => Step::Done { reply },
                }
            }
            Err(e) if self.repair.is_none() => self.ask_for_repair(text, e.problem),
            Err(e) => self.give_up(Problem::unreadable(&e.problem)),
        }
    }

    /// Models like to report a change that nobody can hear. Only looked for when there is a single idea, and not
    /// when just the words were changed.
    fn unheard(&self, reply: &Reply) -> Option<String> {
        let [sound] = reply.sounds.as_slice() else {
            return None;
        };
        let now = &self.ask.current;
        // Other instruments sound different. Measuring takes a moment.
        let kinds = |p: &Patch| {
            p.layers
                .iter()
                .map(|l| std::mem::discriminant(&l.voice))
                .collect::<Vec<_>>()
        };
        if kinds(sound) != kinds(now) {
            return None;
        }
        let same_settings = sound.layers == now.layers
            && sound.dirt == now.dirt
            && sound.shape == now.shape
            && sound.bypass == now.bypass
            && sound.motion == now.motion
            && sound.macros == now.macros
            && sound.play == now.play;
        if same_settings && sound.name != now.name && self.ask.wish.to_lowercase().contains("name")
        {
            return None;
        }
        let (before, mut after) = (listen::hear(now), listen::hear(sound));
        // The app itself makes every new sound as loud as the others. That is no change the model made.
        after.loudness = before.loudness;
        (!listen::audible(&before, &after)).then(|| {
            format!(
                "The new sound cannot be told apart from the one before: it went from {:.0} to {:.0} Hz of \
                 brightness and nothing else moved. Go much further with what was asked, 25 to 40 on the knobs \
                 that matter.",
                before.brightness_hz, after.brightness_hz
            )
        })
    }

    fn ask_for_repair(&mut self, answer: String, problem: String) -> Step {
        self.repair = Some((answer, problem));
        self.waits = 0;
        self.send()
    }

    fn recover(&mut self, problem: Problem) -> Step {
        match problem.kind {
            ProblemKind::TooFast | ProblemKind::Busy => {
                let wait = WAITS
                    .get(self.waits)
                    .map(|usual| problem.retry_after_secs.unwrap_or(*usual));
                match wait.filter(|secs| *secs <= LONGEST_WAIT) {
                    Some(secs) => {
                        self.waits += 1;
                        // A service that says 0 still means "not at once".
                        Step::Wait {
                            secs: secs.max(0.5),
                        }
                    }
                    None => self.give_up(problem),
                }
            }
            ProblemKind::BadFormat if !self.plain && self.has_extras() => {
                self.plain = true;
                self.send()
            }
            ProblemKind::BadFormat => match self.mode.next(self.service.provider) {
                Some(mode) => {
                    self.mode = mode;
                    self.send()
                }
                None => self.give_up(problem),
            },
            // Nothing or nonsense came back. Asking again often helps.
            ProblemKind::Unreadable if self.repair.is_none() => {
                self.ask_for_repair(String::new(), "The answer was empty.".into())
            }
            _ => self.give_up(problem),
        }
    }

    /// Only these are told how hard to think.
    fn has_extras(&self) -> bool {
        matches!(
            self.service.provider,
            Provider::Claude | Provider::Gemini | Provider::OpenAi
        )
    }

    fn give_up(&mut self, problem: Problem) -> Step {
        match self.spare.take() {
            Some(reply) => Step::Done { reply },
            None => Step::Failed { problem },
        }
    }
}

#[cfg(test)]
mod tests;
