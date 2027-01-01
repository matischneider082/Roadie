//! Made-up states of the panel, so that every one of them can be pictured without a language model.
//! `checks.rs` takes the pictures; nothing here is ever shown to a player.

use super::seen::Staged;
use crate::{
    studio::ai::{Designing, Lookup},
    ui::AskPage,
};
use rh_ai::{
    provider::{unreachable, ModelInfo, Problem, ProblemKind, Provider, Service},
    Reply, Turn,
};
use rh_model::Patch;
use std::time::{Duration, Instant};

const MINUTE: u64 = 60;

fn sound(name: &str, blurb: &str) -> Patch {
    let mut patch = rh_dsp::factory_patches()[0].clone();
    patch.id = name.to_lowercase().replace(' ', "-");
    (patch.name, patch.blurb) = (name.into(), blurb.into());
    patch
}

fn turn(wish: &str, say: &str, sounds: &[(&str, &str)], picked: Option<usize>) -> Turn {
    Turn {
        wish: wish.into(),
        reply: Reply {
            say: say.into(),
            sounds: sounds.iter().map(|(n, b)| sound(n, b)).collect(),
        },
        picked,
    }
}

fn first_turn() -> Turn {
    turn(
        "Like an old record",
        "I took the top off and let the pitch wander a little, as on a worn record.",
        &[
            ("Dusty Suitcase", "Worn electric piano, a little unsteady"),
            ("Back Room Reel", "The same, further away and softer"),
        ],
        Some(0),
    )
}

fn second_turn() -> Turn {
    turn(
        "Darker, like a cellar bar",
        "Three darker takes. The first keeps your electric piano and closes it down; the others lean on the room \
         and on a slower attack.",
        &[
            ("Smoky Cellar", "Low, warm keys behind a closed door"),
            ("Brick and Velvet", "Softer hammers in a small stone room"),
            ("Last Order", "Slow, round and very dark"),
        ],
        Some(0),
    )
}

fn problem(kind: ProblemKind, say: &str, link: &str, detail: &str) -> Problem {
    Problem {
        kind,
        say: say.into(),
        link: link.into(),
        detail: detail.into(),
        retry_after_secs: None,
    }
}

fn models(ids: &[(&str, &str)]) -> Lookup<Vec<ModelInfo>> {
    let model = |(id, name): &(&str, &str)| ModelInfo {
        id: (*id).into(),
        name: (*name).into(),
    };
    Lookup::Done(ids.iter().map(model).collect())
}

/// Every state there is: its name, and the page it belongs to.
pub const STATES: [(&str, AskPage); 39] = [
    ("new", AskPage::Ask),
    ("roadie", AskPage::Roadie),
    ("commands", AskPage::Roadie),
    ("steps", AskPage::Roadie),
    ("guide", AskPage::Roadie),
    ("forSound", AskPage::Roadie),
    ("noTrack", AskPage::Ask),
    ("typing", AskPage::Ask),
    ("waiting", AskPage::Ask),
    ("busy", AskPage::Ask),
    ("one", AskPage::Ask),
    ("answer", AskPage::Ask),
    ("untried", AskPage::Ask),
    ("long", AskPage::Ask),
    ("cleared", AskPage::Ask),
    ("offline", AskPage::Ask),
    ("noCredit", AskPage::Ask),
    ("services", AskPage::Services),
    ("inUse", AskPage::Services),
    ("moreWays", AskPage::Services),
    ("noKey", AskPage::Service),
    ("keySaved", AskPage::Service),
    ("keyWrong", AskPage::Service),
    ("keyForget", AskPage::Service),
    ("signIn", AskPage::Service),
    ("ollama", AskPage::Service),
    ("ollamaOff", AskPage::Service),
    ("custom", AskPage::Service),
    ("models", AskPage::Models),
    ("modelsLocal", AskPage::Models),
    ("modelsNone", AskPage::Models),
    ("appsOff", AskPage::Apps),
    ("appsOn", AskPage::Apps),
    ("appsHere", AskPage::Apps),
    ("appsAway", AskPage::Apps),
    ("appsKnock", AskPage::Apps),
    ("appsFailed", AskPage::Apps),
    ("appsDone", AskPage::Apps),
    ("appsByHand", AskPage::Apps),
];

impl Staged {
    /// The state of that name, and the page to show it on.
    pub fn named(name: &str) -> Option<(Self, AskPage)> {
        let (_, page) = STATES.iter().find(|s| s.0 == name)?;
        let mut s = Self {
            ready: true,
            has_key: true,
            before: None,
            ..Self::default()
        };
        match page {
            AskPage::Roadie => {
                s.asked = match name {
                    "commands" => "Commands",
                    "steps" => "How do I loop?",
                    "guide" => "The guide",
                    "forSound" => "warm electric piano in a small club at night",
                    _ => "",
                }
                .into()
            }
            AskPage::Ask => s.conversation(name),
            AskPage::Services => {
                (s.ready, s.has_key) = (name == "inUse", name == "inUse");
                s.more_ways = name == "moreWays";
                if s.more_ways {
                    s.typed = "A warm electric piano in a small club at night".into();
                }
            }
            AskPage::SignIn => {}
            AskPage::Service => s.one_service(name),
            AskPage::Models => s.list(name),
            AskPage::Apps => s.apps(name),
        }
        Some((s, *page))
    }

    fn conversation(&mut self, name: &str) {
        let thinking = |secs, busy| Designing::Thinking {
            wish: "Darker, like a cellar bar".into(),
            since: Instant::now()
                .checked_sub(Duration::from_secs(secs))
                .unwrap_or_else(Instant::now),
            busy,
        };
        self.no_track = name == "noTrack";
        let failed = |problem| Designing::Failed {
            wish: "Darker, like a cellar bar".into(),
            problem,
        };
        match name {
            "typing" => self.typed =
                "Something between a harmonium and a choir, breathing slowly, as if it stood in \
                     the next room"
                    .into(),
            "waiting" => self.state = thinking(2, false),
            "busy" => {
                self.turns = vec![first_turn()];
                self.state = thinking(48, true);
            }
            "one" => {
                self.state = Designing::Ready;
                self.turns = vec![turn(
                    "Softer attack",
                    "The hammers are padded now, so notes bloom instead of knocking.",
                    &[("Padded Suitcase", "Electric piano with felt hammers")],
                    Some(0),
                )];
                (self.trying, self.before) = (Some((0, 0)), Some("Velvet Room".into()));
            }
            "answer" => {
                self.state = Designing::Ready;
                self.turns = vec![first_turn(), second_turn()];
                (self.trying, self.before) = (Some((1, 0)), Some("Dusty Suitcase".into()));
                self.kept = vec![(1, 0)];
                self.phrase = true;
            }
            "untried" => {
                self.state = Designing::Ready;
                self.turns = vec![second_turn()];
            }
            "long" => {
                self.state = Designing::Ready;
                let long = [
                    (
                        "Tremolo Suitcase After Midnight",
                        "A wide, slowly swaying electric piano with a soft tape hiss and a long, dark room \
                         that never quite lets the chord go",
                    ),
                    (
                        "Underwater Ballroom Strings",
                        "Strings heard through a wall of water, swelling late and fading for ever",
                    ),
                    ("Hm", "Short"),
                ];
                self.turns = vec![
                    first_turn(),
                    second_turn(),
                    turn(
                        "A sound for the slow part in the middle where everything stops and only the guitar and a \
                         far away electric piano are left, with the room very big but not washy",
                        "This one was a balance: a big room, but with its low end cut so that it stays clear. The \
                         tremolo is slow enough to breathe with the song, and the hiss only shows when you stop \
                         playing. The second leaves the piano behind altogether.",
                        &long,
                        Some(0),
                    ),
                ];
                self.trying = Some((2, 0));
                self.before = Some("Brick and Velvet with the long name".into());
            }
            "cleared" => {
                (self.cleared, self.before) = (true, Some("Dusty Suitcase".into()));
            }
            "offline" => {
                self.turns = vec![first_turn()];
                let service = Service::of(Provider::Claude);
                self.state = failed(unreachable(&service, false));
            }
            "noCredit" => {
                self.state = failed(problem(
                    ProblemKind::NoCredit,
                    "This Claude account has no credit left. Add some, then try again.",
                    "https://platform.claude.com/settings/billing",
                    "Error 400: Your credit balance is too low to access the Anthropic API.",
                ))
            }
            _ => {}
        }
    }

    fn one_service(&mut self, name: &str) {
        match name {
            "noKey" => (self.ready, self.has_key) = (false, false),
            "keySaved" => self.test = Lookup::Done("Claude answers. The key works.".into()),
            "keyForget" => self.forgetting = true,
            "keyWrong" => {
                self.service = Some(Service::of(Provider::Gemini));
                self.test = Lookup::Failed(problem(
                    ProblemKind::BadKey,
                    "Google Gemini did not accept this key. Check that it was copied completely. A new key can \
                     take a minute to start working.",
                    "https://aistudio.google.com/apikey",
                    "",
                ));
            }
            "signIn" => {
                (self.has_key, self.signed_in, self.uses_sign_in) = (false, Some(true), true)
            }
            "ollama" => {
                self.has_key = false;
                let mut service = Service::of(Provider::Ollama);
                service.model = "gemma4:27b".into();
                self.service = Some(service);
                self.test = Lookup::Done("Ollama answers. It has 3 models.".into());
            }
            "ollamaOff" => {
                (self.ready, self.has_key) = (false, false);
                let service = Service::of(Provider::Ollama);
                self.test = Lookup::Failed(unreachable(&service, false));
                self.service = Some(service);
            }
            _ => {
                (self.ready, self.has_key) = (false, false);
                self.service = Some(Service::of(Provider::Custom));
            }
        }
    }

    fn list(&mut self, name: &str) {
        match name {
            "models" => {
                self.service = Some(Service::of(Provider::OpenRouter));
                self.models = models(&[
                    ("anthropic/claude-opus-5.6", "Claude"),
                    ("deepseek/deepseek-v5", "DeepSeek V5"),
                    ("mistralai/mistral-large-4", "Mistral Large 4"),
                    (
                        "some-maker/a-model-with-a-remarkably-long-name-and-date-2026-11-30",
                        "A model with a remarkably long name",
                    ),
                    ("qwen/qwen4-max", "Qwen4 Max"),
                ]);
            }
            "modelsLocal" => {
                self.has_key = false;
                let mut service = Service::of(Provider::Ollama);
                service.model = "gemma4:27b".into();
                self.service = Some(service);
                self.models = models(&[
                    ("gemma4:27b", "gemma4:27b"),
                    ("qwen4:14b", "qwen4:14b"),
                    ("llama5.1:8b", "llama5.1:8b"),
                ]);
            }
            _ => {
                (self.ready, self.has_key) = (false, false);
                self.service = Some(Service::of(Provider::Ollama));
                self.models = models(&[]);
            }
        }
    }

    fn apps(&mut self, name: &str) {
        self.allowed = matches!(name, "appsOn" | "appsHere" | "appsAway" | "appsFailed");
        let ago = |minutes| Duration::from_secs(minutes * MINUTE);
        let sound = || "Claude changed the sound: Smoky Cellar".to_owned();
        match name {
            "appsHere" => {
                self.here = vec![
                    ("Claude".into(), Some(ago(25))),
                    ("Antigravity".into(), Some(Duration::from_secs(20))),
                ];
                self.changes = vec![(sound(), ago(3), true)];
            }
            "appsAway" => {
                let deleted = "Antigravity deleted My cellar from My sounds";
                self.here = vec![
                    ("Claude".into(), Some(ago(25))),
                    ("Antigravity".into(), None),
                ];
                self.changes = vec![(sound(), ago(3), false), (deleted.into(), ago(8), true)];
            }
            "appsDone" => self.connected = Some(true),
            "appsByHand" => self.connected = Some(false),
            "appsFailed" => {
                self.failed = Some(
                    "AI apps cannot connect: another Roadie is open. Close it, then switch this off and on."
                        .into(),
                )
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_can_be_staged() {
        for (name, page) in STATES {
            assert_eq!(Staged::named(name).map(|s| s.1), Some(page), "{name}");
        }
        assert!(Staged::named("nothing").is_none());
    }
}
