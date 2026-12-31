//! What the panel shows, and what the player can do there.
//!
//! The pages only look at [`Seen`] and hand back [`Deed`]s. So a picture can be taken of every state without
//! a language model, and nothing is drawn from a studio that has already moved on.

use crate::{
    host::{
        llm::BridgeSnapshot,
        signin::{AccountStatus, SignInFlow, SubscriptionChoice, SubscriptionProvider},
    },
    studio::{
        ai::{about, Designing, Lookup},
        Studio,
    },
    ui::AskPage,
};
use rh_ai::{
    provider::{ModelInfo, Provider, ProviderInfo, Service},
    Turn,
};
use std::{path::PathBuf, time::Duration};

pub struct Seen<'a> {
    pub state: &'a Designing,
    pub turns: &'a [Turn],
    /// The idea on the track: turn and number.
    pub trying: Option<(usize, usize)>,
    pub before: Option<&'a str>,
    kept: &'a dyn Fn(usize, usize) -> bool,
    /// Ideas that were kept under another name.
    renamed: &'a [((usize, usize), String)],
    /// The app plays a phrase right now.
    pub phrase: bool,
    pub who: &'static ProviderInfo,
    pub service: Service,
    /// The service is set up.
    pub ready: bool,
    /// There is a track to put a sound on.
    pub has_track: bool,
    pub has_key: bool,
    /// Show where the key is kept, including when it lasts only until the app closes.
    pub key_storage: &'static str,
    /// Use the saved count for both the chooser and the advice after a failed wish.
    pub ideas: u8,
    /// Whether this computer is signed in to Claude; `None` until known.
    pub signed_in: Option<bool>,
    pub uses_sign_in: bool,
    pub test: &'a Lookup<String>,
    pub models: &'a Lookup<Vec<ModelInfo>>,
    pub subscription: Option<&'a SubscriptionChoice>,
    pub accounts: &'a [AccountStatus],
    pub flows: &'a [SignInFlow],
    pub bridge: &'a BridgeSnapshot,
    pub bridge_enabled: bool,
    pub signout_note: Option<&'a str>,
    pub apps: Apps<'a>,
}

/// AI apps that reach this one.
pub struct Apps<'a> {
    pub allowed: bool,
    pub failed: Option<&'a str>,
    /// Name, and how long it has been connected.
    pub visitors: Vec<(&'a str, Duration)>,
    /// The latest change, and how long ago it was.
    pub last: Option<(&'a str, Duration)>,
}

impl Seen<'_> {
    pub fn is_kept(&self, turn: usize, idea: usize) -> bool {
        (self.kept)(turn, idea)
    }

    /// What to call an idea: the name it came with, or the one it was kept under.
    pub fn name_of<'b>(&'b self, turn: usize, idea: usize, came_as: &'b str) -> &'b str {
        let mut renamed = self.renamed.iter();
        let kept = renamed.find(|(at, _)| *at == (turn, idea));
        kept.map_or(came_as, |(_, name)| name)
    }

    pub fn is_waiting(&self) -> bool {
        matches!(self.state, Designing::Thinking { .. })
    }

    /// Whether a wish can be sent now.
    pub fn can_ask(&self) -> bool {
        self.has_track && !self.is_waiting()
    }

    /// Nobody has asked for anything yet.
    pub fn is_new(&self) -> bool {
        self.turns.is_empty() && matches!(self.state, Designing::Idle | Designing::Ready)
    }
}

/// The state of a picture. Everything is empty at first.
#[derive(Clone, Debug, Default)]
pub struct Staged {
    pub state: Designing,
    pub turns: Vec<Turn>,
    pub trying: Option<(usize, usize)>,
    pub before: Option<String>,
    pub kept: Vec<(usize, usize)>,
    pub phrase: bool,
    /// What stands in the field.
    pub typed: String,
    pub service: Option<Service>,
    pub ready: bool,
    pub no_track: bool,
    pub has_key: bool,
    pub signed_in: Option<bool>,
    pub uses_sign_in: bool,
    pub test: Lookup<String>,
    pub models: Lookup<Vec<ModelInfo>>,
    pub allowed: bool,
    pub failed: Option<String>,
    pub visitors: Vec<(String, Duration)>,
    pub last: Option<(String, Duration)>,
}

/// Look at the studio, or at the made-up state of a picture.
pub fn look<R>(
    studio: &mut Studio,
    staged: Option<&Staged>,
    renamed: &[((usize, usize), String)],
    show: impl FnOnce(&Seen, &Studio) -> R,
) -> R {
    if let Some(s) = staged {
        let service = s
            .service
            .clone()
            .unwrap_or_else(|| Service::of(Provider::Claude));
        let kept = |turn, idea| s.kept.contains(&(turn, idea));
        let empty_bridge = BridgeSnapshot::default();
        // Keep staged pictures independent of the player's settings and key store.
        let seen = Seen {
            state: &s.state,
            turns: &s.turns,
            trying: s.trying,
            before: s.before.as_deref(),
            kept: &kept,
            renamed,
            phrase: s.phrase,
            who: about(service.provider),
            service,
            ready: s.ready,
            has_track: !s.no_track,
            has_key: s.has_key,
            key_storage: crate::host::system::KEEPS_KEYS,
            ideas: 3,
            signed_in: s.signed_in,
            uses_sign_in: s.uses_sign_in,
            test: &s.test,
            models: &s.models,
            subscription: None,
            accounts: &[],
            flows: &[],
            bridge: &empty_bridge,
            bridge_enabled: false,
            signout_note: None,
            apps: Apps {
                allowed: s.allowed,
                failed: s.failed.as_deref(),
                visitors: s.visitors.iter().map(|(n, t)| (n.as_str(), *t)).collect(),
                last: s.last.as_ref().map(|(text, t)| (text.as_str(), *t)),
            },
        };
        return show(&seen, studio);
    }
    let service = studio.ai_service();
    // The sign-in belongs to Claude; the setting stays when another service is chosen.
    let uses_sign_in = service.provider == Provider::Claude && studio.ai_uses_sign_in();
    let ready = studio.ai_is_set_up();
    let has_key = studio.ai_has_key(service.provider);
    let bridge_enabled = studio.ai_bridge_enabled();
    let subscription = studio.ai_subscription();
    let studio = &*studio;
    let (ai, agents) = (studio.ai(), studio.agents());
    let kept = |turn, idea| ai.is_kept(turn, idea);
    let visitors = agents.visitors().iter();
    // Read the storage message after checking the key, as the store may be unavailable.
    let seen = Seen {
        state: ai.state(),
        turns: ai.turns(),
        trying: ai.trying(),
        before: ai.before(),
        kept: &kept,
        renamed,
        phrase: studio.demo_is_playing(),
        who: about(service.provider),
        service,
        ready,
        has_track: studio.view().armed.is_some(),
        has_key,
        key_storage: studio.ai_keys_are_kept(),
        ideas: studio.ai_ideas(),
        signed_in: ai.signed_in(),
        uses_sign_in,
        test: ai.test(),
        models: ai.models(),
        subscription,
        accounts: ai.accounts(),
        flows: ai.flows(),
        bridge: ai.bridge(),
        bridge_enabled,
        signout_note: ai.signout_note(),
        apps: Apps {
            allowed: studio.agents_allowed(),
            failed: match agents.state() {
                crate::studio::agents::LinkState::Failed(why) => Some(why),
                _ => None,
            },
            visitors: visitors
                .map(|v| (v.name.as_str(), v.since.elapsed()))
                .collect(),
            last: agents
                .last_deed()
                .map(|d| (d.text.as_str(), d.at.elapsed())),
        },
    };
    show(&seen, studio)
}

/// Something the player did on the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    Go(AskPage),
    Close,
    /// Remember how many sounds to ask for so the next wish uses the same count.
    Ideas(u8),
    Ask(String),
    Cancel,
    /// Put an idea on the track: turn and number.
    Try(usize, usize),
    /// The same, and play a phrase with it.
    Hear(usize, usize),
    Hush,
    Keep(usize, usize),
    Back,
    StartOver,
    Choose(Provider),
    LookForSignIn,
    Model(String),
    Address(String),
    SignIn(bool),
    ForgetKey,
    Test,
    LookForModels,
    Allow(bool),
    RefreshAccounts,
    StartSubSignIn(SubscriptionProvider),
    CancelSubSignIn(SubscriptionProvider),
    SubSignOut(SubscriptionProvider),
    UseSubscription(Option<(SubscriptionProvider, String)>),
    SubModel(String),
    BridgeToggle(bool),
    BridgeRefresh,
    BridgeDecide {
        pair_id: String,
        approve: bool,
        remember: bool,
    },
    BridgeRevoke(String),
    ConnectMcp(PathBuf, String),
    /// Open a web page in the browser.
    Page(String),
    ShowFile(PathBuf),
}
