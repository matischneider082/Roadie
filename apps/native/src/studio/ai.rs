//! Asking a language model for sounds.
//!
//! [`Studio::ai`] is what the panel draws; the `ai_...` methods are its buttons. A wish goes to
//! [`LlmHost`] and its answer arrives in [`Studio::tick`]. Every sound that comes back is played through the
//! same [`Action`]s as everything else, so each one is a single step to undo.

use super::Studio;
use crate::{
    files::AiSettings,
    host::{
        keys::KeyRing,
        llm::{key_name, BridgeSnapshot, Line, LlmHost, News},
        signin::{AccountStatus, SignInFlow, SubscriptionChoice, SubscriptionProvider},
    },
};
use rh_ai::{
    provider::{catalogue, ModelInfo, Problem, ProblemKind, ProviderInfo},
    Ask, Provider, Reply, Service, Turn,
};
use rh_model::*;
use std::time::{Duration, Instant};

/// How far the latest wish has got.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Designing {
    #[default]
    Idle,
    Thinking {
        wish: String,
        since: Instant,
        /// The service has asked to wait; it is tried again by itself.
        busy: bool,
    },
    /// The last one of [`Ai::turns`] is the answer.
    Ready,
    /// Show `problem.say`, and `problem.link` as a button when it is not empty.
    Failed { wish: String, problem: Problem },
}

/// Something that is looked up over the network.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Lookup<T> {
    #[default]
    NotYet,
    Running,
    Done(T),
    Failed(Problem),
}

/// The idea on the armed track right now.
#[derive(Clone, Debug, PartialEq)]
struct Trying {
    turn: usize,
    idea: usize,
    track: TrackId,
    /// Of the idea as it was put on the track. A different sound there means the player has moved on.
    id: String,
}

/// The sound a wish started from.
#[derive(Clone, Debug, PartialEq)]
struct Before {
    track: TrackId,
    patch: Patch,
}

/// Nobody waits for recordings longer than this; the sounds are good without them, and they come later.
const PATIENCE: Duration = Duration::from_secs(6);

#[derive(Clone, Debug)]
struct Arriving {
    wish: String,
    reply: Reply,
    since: Instant,
    /// Number of the errand that levels them.
    levelling: Option<u64>,
}

/// State of the sound designer.
#[derive(Default)]
pub struct Ai {
    /// Started with the first errand.
    host: Option<LlmHost>,
    state: Designing,
    turns: Vec<Turn>,
    trying: Option<Trying>,
    before: Option<Before>,
    /// An answer whose sounds are waiting for their recordings, or being levelled with those.
    arriving: Option<Arriving>,
    /// Ideas that are in My sounds: turn, idea.
    kept: Vec<(usize, usize)>,
    /// Services with a key in Windows. Asked once, because asking takes Windows a moment.
    keys: Option<Vec<Provider>>,
    signed_in: Option<bool>,
    accounts: Vec<AccountStatus>,
    flows: Vec<SignInFlow>,
    bridge: BridgeSnapshot,
    bridge_started: bool,
    signout_note: Option<String>,
    test: Lookup<String>,
    models: Lookup<Vec<ModelInfo>>,
    /// Numbers of the errands whose results are still wanted.
    asked: u64,
    tested: u64,
    listed: u64,
}

impl Ai {
    pub fn state(&self) -> &Designing {
        &self.state
    }

    /// Everything asked and answered in this conversation, oldest first. The model sees it too.
    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    /// The idea that is on the armed track now: which turn, and which of its sounds.
    pub fn trying(&self) -> Option<(usize, usize)> {
        self.trying.as_ref().map(|t| (t.turn, t.idea))
    }

    pub fn is_kept(&self, turn: usize, idea: usize) -> bool {
        self.kept.contains(&(turn, idea))
    }

    /// The name of the sound that [`Studio::ai_back`] brings back, while there is a point in it.
    pub fn before(&self) -> Option<&str> {
        self.trying.as_ref()?;
        self.before.as_ref().map(|b| b.patch.name.as_str())
    }

    /// Result of [`Studio::ai_test`]: the sentence to show.
    pub fn test(&self) -> &Lookup<String> {
        &self.test
    }

    /// Result of [`Studio::ai_load_models`].
    pub fn models(&self) -> &Lookup<Vec<ModelInfo>> {
        &self.models
    }

    /// Whether this computer is signed in to Claude with Anthropic's own tools; `None` until known.
    pub fn signed_in(&self) -> Option<bool> {
        self.signed_in
    }

    /// Cached local subscription CLI status cards for Antigravity, Claude, and ChatGPT.
    pub fn accounts(&self) -> &[AccountStatus] {
        &self.accounts
    }

    /// Active or latest sign-in flow snapshots across subscription providers.
    pub fn flows(&self) -> &[SignInFlow] {
        &self.flows
    }

    /// Latest status snapshot of the localhost PKCE/SAS browser sign-in bridge.
    pub fn bridge(&self) -> &BridgeSnapshot {
        &self.bridge
    }

    /// Short status line shown after a sign-out action.
    pub fn signout_note(&self) -> Option<&str> {
        self.signout_note.as_deref()
    }

    fn host(&mut self, waker: crate::host::wake::Waker) -> &mut LlmHost {
        self.host.get_or_insert_with(|| LlmHost::start(waker))
    }

    /// The service or its key changed, so what is known about it no longer holds.
    fn forget_lookups(&mut self) {
        (self.test, self.models) = (Lookup::NotYet, Lookup::NotYet);
        (self.tested, self.listed) = (0, 0);
    }
}

/// What the settings page shows about a service.
pub fn about(provider: Provider) -> &'static ProviderInfo {
    let all = catalogue();
    all.iter().find(|p| p.id == provider).unwrap_or(&all[0])
}

impl AiSettings {
    /// The service in use, with the player's changes to it.
    pub fn service(&self) -> Service {
        let provider = self.provider.unwrap_or(Provider::Claude);
        let edited = self.services.iter().find(|s| s.provider == provider);
        edited.cloned().unwrap_or_else(|| Service::of(provider))
    }

    fn put(&mut self, service: Service) {
        self.services.retain(|s| s.provider != service.provider);
        if service != Service::of(service.provider) {
            self.services.push(service);
        }
    }
}

impl Studio {
    pub fn ai(&self) -> &Ai {
        &self.ai
    }

    // ------------------------------------------------------------ asking

    /// Ask for one to three sounds. The answer arrives as [`Designing::Ready`], with the first idea already
    /// on the armed track unless a recording is running.
    pub fn ai_ask(&mut self, wish: &str, ideas: u8) {
        let wish = wish.trim();
        let Some((track, current)) = self.armed_sound() else {
            return self.notify("Add a track first, so there is something to put the sound on.");
        };
        if wish.is_empty() {
            return;
        }
        if let Some(problem) = self.ai_not_ready() {
            self.ai.state = Designing::Failed {
                wish: wish.into(),
                problem,
            };
            return self.ctx.request_repaint();
        }
        let ask = Ask {
            wish: wish.into(),
            current: current.clone(),
            turns: self.ai.turns.clone(),
            ideas: ideas.clamp(1, 3),
        };
        self.ai.before = Some(Before {
            track,
            patch: current,
        });
        self.ai.trying = None;
        self.ai.state = Designing::Thinking {
            wish: wish.into(),
            since: Instant::now(),
            busy: false,
        };
        let waker = self._wake.waker();
        if let Some(choice) = self.disk.settings.ai.subscription.clone() {
            let tools_dir = Some(self.disk.places.tools.clone());
            self.ai.asked = self
                .ai
                .host(waker)
                .design_subscription(choice, ask, tools_dir);
        } else {
            let line = self.ai_line();
            let mode = self.disk.settings.ai.format_of(&line.service);
            self.ai.asked = self.ai.host(waker).design(line, ask, mode);
        }
        self.ctx.request_repaint();
    }

    /// Stop waiting for the answer.
    pub fn ai_cancel(&mut self) {
        if !matches!(self.ai.state, Designing::Thinking { .. }) {
            return;
        }
        if let Some(host) = &mut self.ai.host {
            host.cancel();
        }
        (self.ai.asked, self.ai.arriving) = (0, None);
        self.ai.state = Designing::Idle;
        self.ctx.request_repaint();
    }

    /// Put an idea on the armed track, as one step to undo.
    pub fn ai_preview(&mut self, turn: usize, idea: usize) {
        let sounds = self.ai.turns.get(turn).map(|t| &t.reply.sounds);
        let Some(patch) = sounds.and_then(|s| s.get(idea)).cloned() else {
            return;
        };
        let Some((track, current)) = self.armed_sound() else {
            return;
        };
        if self.ai.trying.is_none() {
            self.ai.before = Some(Before {
                track,
                patch: current,
            });
        }
        let id = patch.id.clone();
        self.one_step(Action::SetSound { track, patch });
        self.ai.turns[turn].picked = Some(idea);
        self.ai.trying = Some(Trying {
            turn,
            idea,
            track,
            id,
        });
    }

    /// Keep an idea under My sounds. When it is on the track, it is kept as it sounds there, with the
    /// player's changes to the knobs.
    pub fn ai_keep(&mut self, turn: usize, idea: usize) {
        let sounds = self.ai.turns.get(turn).map(|t| &t.reply.sounds);
        let Some(mut patch) = sounds.and_then(|s| s.get(idea)).cloned() else {
            return;
        };
        if self.ai.trying() == Some((turn, idea)) {
            if let Some((_, playing)) = self.armed_sound().filter(|(_, p)| p.id == patch.id) {
                patch = playing;
            }
        }
        let before = self.session.view().my_sounds.clone();
        self.dispatch(Action::SaveSound { patch });
        // Nothing changes when My sounds is full, or when this very sound is there already.
        let kept = self.session.view().my_sounds != before;
        if kept && !self.ai.is_kept(turn, idea) {
            self.ai.kept.push((turn, idea));
        }
        // Keeping gives the sound its final name and id, on the track too.
        if let (Some(trying), Some((_, playing))) = (&self.ai.trying, self.armed_sound()) {
            if kept && (trying.turn, trying.idea) == (turn, idea) {
                self.ai.turns[turn].reply.sounds[idea] = playing.clone();
                self.ai.trying = Some(Trying {
                    id: playing.id,
                    ..trying.clone()
                });
            }
        }
    }

    /// Bring back the sound from before the idea that is being tried.
    pub fn ai_back(&mut self) {
        let (Some(trying), Some(before)) = (self.ai.trying.take(), self.ai.before.clone()) else {
            return;
        };
        if let Some(turn) = self.ai.turns.get_mut(trying.turn) {
            turn.picked = None;
        }
        self.one_step(Action::SetSound {
            track: before.track,
            patch: before.patch,
        });
    }

    /// Forget the conversation, for a new idea that has nothing to do with it. Sounds stay as they are.
    pub fn ai_start_over(&mut self) {
        self.ai_cancel();
        self.ai.turns.clear();
        self.ai.kept.clear();
        (self.ai.trying, self.ai.before) = (None, None);
        self.ai.state = Designing::Idle;
        self.ctx.request_repaint();
    }

    /// How many sounds to ask for at once, 1 to 3. Remembered.
    pub fn ai_ideas(&self) -> u8 {
        self.disk.settings.ai.ideas()
    }

    /// Keep the choice within the range accepted by the sound designer.
    pub fn set_ai_ideas(&mut self, ideas: u8) {
        self.disk.settings.ai.ideas = ideas.clamp(1, 3);
    }

    /// Where a key is kept, for next to the field and next to a key that is there. It depends on this computer, and
    /// may change once a key has been asked for.
    pub fn ai_keys_are_kept(&self) -> &'static str {
        KeyRing::says_where()
    }

    // ------------------------------------------------------------ which service

    /// The service in use, with its model and address.
    pub fn ai_service(&self) -> Service {
        self.disk.settings.ai.service()
    }

    /// False until the player has chosen a service or given a key; then offer the choice first.
    pub fn ai_is_set_up(&mut self) -> bool {
        self.ai_not_ready().is_none()
    }

    pub fn ai_choose(&mut self, provider: Provider) {
        self.disk.settings.ai.subscription = None;
        if self.disk.settings.ai.provider != Some(provider) {
            self.ai_cancel();
            self.ai.forget_lookups();
            self.disk.settings.ai.provider = Some(provider);
        }
    }

    /// Active subscription provider selection, if the player chose subscription mode.
    pub fn ai_subscription(&self) -> Option<&SubscriptionChoice> {
        self.disk.settings.ai.subscription.as_ref()
    }

    /// Switch Sound design to a signed-in subscription CLI (or back to API keys with `None`).
    pub fn ai_use_subscription(&mut self, choice: Option<SubscriptionChoice>) {
        self.ai_cancel();
        self.disk.settings.ai.subscription = choice;
        self.ai.forget_lookups();
        self.ctx.request_repaint();
    }

    /// Change the preferred model for the active subscription provider.
    pub fn ai_set_subscription_model(&mut self, model: &str) {
        if let Some(choice) = &mut self.disk.settings.ai.subscription {
            choice.model = model.trim().to_owned();
        }
        self.ctx.request_repaint();
    }

    /// Probe installed/signed-in status for Antigravity, Claude, and ChatGPT CLIs.
    pub fn ai_refresh_accounts(&mut self) {
        let tools_dir = Some(self.disk.places.tools.clone());
        let waker = self._wake.waker();
        self.ai.host(waker).refresh_accounts(tools_dir);
    }

    /// Start official browser/device sign-in for a subscription provider.
    pub fn ai_start_subscription_signin(&mut self, provider: SubscriptionProvider) {
        self.ai.signout_note = None;
        let tools_dir = Some(self.disk.places.tools.clone());
        let waker = self._wake.waker();
        self.ai
            .host(waker)
            .start_subscription_signin(provider, tools_dir);
    }

    /// Cancel an active subscription sign-in flow.
    pub fn ai_cancel_subscription_signin(&mut self, provider: SubscriptionProvider) {
        let waker = self._wake.waker();
        self.ai.host(waker).cancel_subscription_signin(provider);
    }

    /// Sign out via a provider's official logout subcommand.
    pub fn ai_signout_subscription(&mut self, provider: SubscriptionProvider) {
        let tools_dir = Some(self.disk.places.tools.clone());
        let waker = self._wake.waker();
        self.ai
            .host(waker)
            .sign_out_subscription(provider, tools_dir);
    }

    /// Whether the localhost browser sign-in & AG-UI bridge setting is enabled.
    pub fn ai_bridge_enabled(&self) -> bool {
        self.disk.settings.ai.signin_bridge
    }

    /// Enable or disable the localhost PKCE/SAS browser sign-in & AG-UI bridge.
    pub fn ai_set_signin_bridge(&mut self, enabled: bool) {
        self.disk.settings.ai.signin_bridge = enabled;
        self.ai.bridge_started = enabled;
        let tools_dir = Some(self.disk.places.tools.clone());
        let waker = self._wake.waker();
        self.ai.host(waker).set_bridge(enabled, tools_dir);
        self.ctx.request_repaint();
    }

    /// Approve or deny a pending browser pairing request shown in the native Sign-In UI.
    pub fn ai_bridge_decide(&mut self, pair_id: String, approve: bool, remember: bool) {
        let waker = self._wake.waker();
        self.ai
            .host(waker)
            .bridge_decide(pair_id, approve, remember);
    }

    /// Revoke all tokens belonging to a paired browser origin.
    pub fn ai_bridge_revoke(&mut self, origin: String) {
        self.disk
            .settings
            .ai
            .trusted_origins
            .retain(|o| o != &origin);
        let waker = self._wake.waker();
        self.ai.host(waker).bridge_revoke(origin);
    }

    /// Refresh pending browser pairing approvals and connected origins.
    pub fn ai_bridge_refresh(&mut self) {
        if self.ai.bridge.running {
            let waker = self._wake.waker();
            self.ai.host(waker).bridge_refresh();
        }
    }

    /// An empty name goes back to the suggested model.
    pub fn ai_set_model(&mut self, model: &str) {
        let mut service = self.ai_service();
        service.model = match model.trim() {
            "" => Service::of(service.provider).model,
            model => model.into(),
        };
        self.disk.settings.ai.put(service);
    }

    /// An empty address goes back to the usual one.
    pub fn ai_set_address(&mut self, address: &str) {
        let mut service = self.ai_service();
        let address = match address.trim().trim_end_matches('/') {
            "" => Service::of(service.provider).address,
            address => address.into(),
        };
        if address != service.address {
            service.address = address;
            self.disk.settings.ai.put(service);
            self.ai.forget_lookups();
        }
    }

    // ------------------------------------------------------------ keys

    /// Whether a key for this service is kept in Windows.
    pub fn ai_has_key(&mut self, provider: Provider) -> bool {
        let ring = &self.disk.places.keys;
        let keys = self.ai.keys.get_or_insert_with(|| {
            let with_key = |p: &&ProviderInfo| ring.has(key_name(p.id));
            catalogue().iter().filter(with_key).map(|p| p.id).collect()
        });
        keys.contains(&provider)
    }

    /// Keep a pasted key in Windows Credential Manager. The error is a sentence to show at the field.
    pub fn ai_set_key(&mut self, provider: Provider, pasted: &str) -> Result<(), String> {
        let key = crate::host::keys::Key::from_pasted(pasted)?;
        self.disk.places.keys.save(key_name(provider), &key)?;
        self.key_changed(provider);
        Ok(())
    }

    pub fn ai_forget_key(&mut self, provider: Provider) {
        if let Err(problem) = self.disk.places.keys.forget(key_name(provider)) {
            self.notify(problem);
        }
        self.key_changed(provider);
    }

    fn key_changed(&mut self, provider: Provider) {
        self.ai.keys = None;
        if self.ai_service().provider == provider {
            self.ai.forget_lookups();
        }
        self.ctx.request_repaint();
    }

    /// Look whether this computer has a Claude sign-in; see [`Ai::signed_in`]. Call when showing the page.
    pub fn ai_look_for_sign_in(&mut self) {
        let waker = self._wake.waker();
        self.ai.host(waker).look_for_sign_in();
    }

    /// Whether Claude is asked with that sign-in instead of a key.
    pub fn ai_uses_sign_in(&self) -> bool {
        self.disk.settings.ai.sign_in
    }

    pub fn ai_use_sign_in(&mut self, on: bool) {
        self.disk.settings.ai.sign_in = on;
        self.ai.forget_lookups();
    }

    /// Check the address and key without spending anything; see [`Ai::test`].
    pub fn ai_test(&mut self) {
        let (line, waker) = (self.ai_line(), self._wake.waker());
        self.ai.tested = self.ai.host(waker).test(line);
        self.ai.test = Lookup::Running;
        self.ctx.request_repaint();
    }

    /// Ask the service which models it has; see [`Ai::models`].
    pub fn ai_load_models(&mut self) {
        let (line, waker) = (self.ai_line(), self._wake.waker());
        self.ai.listed = self.ai.host(waker).models(line);
        self.ai.models = Lookup::Running;
        self.ctx.request_repaint();
    }

    fn ai_line(&self) -> Line {
        Line {
            service: self.ai_service(),
            keys: self.disk.places.keys.clone(),
            sign_in: self.disk.settings.ai.sign_in,
        }
    }

    /// What is missing before a wish can be sent.
    fn ai_not_ready(&mut self) -> Option<Problem> {
        if self.disk.settings.ai.subscription.is_some() {
            return None;
        }
        let service = self.ai_service();
        let info = about(service.provider);
        let signed_in = service.provider == Provider::Claude && self.ai_uses_sign_in();
        let missing = |kind, say: String, link: &str| Problem {
            kind,
            say,
            link: link.into(),
            detail: String::new(),
            retry_after_secs: None,
        };
        if info.needs_key && !signed_in && !self.ai_has_key(service.provider) {
            let say = format!(
                "{} needs a key first. You get one on its website.",
                info.name
            );
            return Some(missing(ProblemKind::NoKey, say, info.key_page));
        }
        if service.model.is_empty() {
            let say = format!("Choose a model for {} first.", info.name);
            return Some(missing(ProblemKind::BadModel, say, ""));
        }
        None
    }

    // ------------------------------------------------------------ every frame

    pub(super) fn hear_from_ai(&mut self) {
        if self.disk.settings.ai.signin_bridge && !self.ai.bridge_started {
            self.ai.bridge_started = true;
            let tools_dir = Some(self.disk.places.tools.clone());
            let waker = self._wake.waker();
            self.ai.host(waker).set_bridge(true, tools_dir);
        }
        while let Some(news) = self.ai.host.as_ref().and_then(LlmHost::next_news) {
            match news {
                News::Busy { id } if id == self.ai.asked => {
                    if let Designing::Thinking { busy, .. } = &mut self.ai.state {
                        *busy = true;
                    }
                }
                News::Designed { id, result } if id == self.ai.asked => {
                    self.ai.asked = 0;
                    let wish = match &self.ai.state {
                        Designing::Thinking { wish, .. } => wish.clone(),
                        _ => String::new(),
                    };
                    match result {
                        Ok((reply, mode)) => {
                            let service = self.ai_service();
                            self.disk.settings.ai.remember_format(&service, mode);
                            self.ai.arriving = Some(Arriving {
                                wish,
                                reply,
                                since: Instant::now(),
                                levelling: None,
                            });
                        }
                        Err(problem) => self.ai.state = Designing::Failed { wish, problem },
                    }
                }
                News::Tested { id, result } if id == self.ai.tested => {
                    self.ai.test = found(result);
                }
                News::Models { id, result } if id == self.ai.listed => {
                    self.ai.models = found(result);
                }
                News::Levelled { id, sounds } => {
                    let done = |a: &mut Arriving| a.levelling == Some(id);
                    if let Some(mut arrived) = self.ai.arriving.take_if(done) {
                        arrived.reply.sounds = sounds;
                        self.ai_answered(arrived.wish, arrived.reply);
                    }
                }
                News::SignIn(found) => self.ai.signed_in = Some(found),
                News::Accounts(accounts) => self.ai.accounts = accounts,
                News::SignInFlow(flow) => {
                    self.ai.flows.retain(|f| f.provider != flow.provider);
                    self.ai.flows.push(flow);
                }
                News::SignOut { result, .. } => {
                    self.ai.signout_note = Some(match result {
                        Ok(msg) | Err(msg) => msg,
                    });
                }
                News::Bridge(snapshot) => {
                    for item in &snapshot.paired {
                        if item.remember
                            && !self.disk.settings.ai.trusted_origins.contains(&item.origin)
                        {
                            self.disk
                                .settings
                                .ai
                                .trusted_origins
                                .push(item.origin.clone());
                        }
                    }
                    self.ai.bridge = snapshot;
                }
                // Of an errand nobody waits for any more.
                _ => {}
            }
            self.ctx.request_repaint();
        }
        self.receive_ideas();
        self.notice_other_sound();
    }

    /// Show an answer once the recordings its sounds use are there.
    fn receive_ideas(&mut self) {
        let waiting = |a: &mut Arriving| a.levelling.is_none();
        let Some(mut arrived) = self.ai.arriving.take_if(waiting) else {
            return;
        };
        let uses_recordings = arrived
            .reply
            .sounds
            .iter()
            .any(|s| rh_dsp::samples::needed_by(s).next().is_some());
        if !uses_recordings {
            return self.ai_answered(arrived.wish, arrived.reply);
        }
        let settled = self.fetch_instruments(&arrived.reply.sounds);
        if settled || arrived.since.elapsed() > PATIENCE {
            let (sounds, waker) = (arrived.reply.sounds.clone(), self._wake.waker());
            arrived.levelling = Some(self.ai.host(waker).level(sounds));
        } else {
            self.ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.ai.arriving = Some(arrived);
    }

    fn ai_answered(&mut self, wish: String, reply: Reply) {
        self.ai.turns.push(Turn {
            wish,
            reply,
            picked: None,
        });
        self.ai.state = Designing::Ready;
        // Play it at once, unless the player has gone on to something else meanwhile.
        let waiting = self.ai.before.as_ref().is_some_and(|before| {
            self.armed_sound()
                .is_some_and(|(track, p)| track == before.track && p.id == before.patch.id)
        });
        if waiting && self.session.view().recording.is_none() {
            self.ai_preview(self.ai.turns.len() - 1, 0);
        }
    }

    /// An undo, a tap on another sound or another track ends the trying of an idea.
    fn notice_other_sound(&mut self) {
        let Some(trying) = &self.ai.trying else {
            return;
        };
        let still_there = self
            .armed_sound()
            .is_some_and(|(track, p)| track == trying.track && p.id == trying.id);
        if !still_there {
            self.ai.trying = None;
        }
    }

    /// The armed track and its sound, with the knobs as they are now.
    pub(super) fn armed_sound(&self) -> Option<(TrackId, Patch)> {
        let view = self.session.view();
        let track = view
            .project
            .tracks
            .iter()
            .find(|t| Some(t.id) == view.armed)?;
        Some((track.id, track.patch.clone()))
    }
}

fn found<T>(result: Result<T, Problem>) -> Lookup<T> {
    match result {
        Ok(found) => Lookup::Done(found),
        Err(problem) => Lookup::Failed(problem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::tests::Bench;

    fn idea(name: &str, tone: f32) -> Patch {
        let mut patch = rh_dsp::factory_patches()[3].clone();
        patch.name = name.into();
        patch.macros[0] = tone;
        patch.id = rh_ai::reply::new_id(&patch);
        patch
    }

    /// As if a wish had been sent and a service had answered.
    fn answer(b: &mut Bench, names: &[&str]) {
        let studio = b.studio();
        let (track, patch) = studio.armed_sound().unwrap();
        studio.ai.before = Some(Before { track, patch });
        studio.ai.trying = None;
        let sounds = names.iter().map(|n| idea(n, 0.2)).collect();
        let say = "Here you are.".into();
        studio.ai_answered("darker".into(), Reply { say, sounds });
    }

    fn playing(b: &mut Bench) -> Patch {
        b.studio().armed_sound().unwrap().1
    }

    #[test]
    fn ideas_are_heard_at_once_and_each_is_one_step_to_undo() {
        let mut b = Bench::new("ideas");
        let first = playing(&mut b);
        answer(&mut b, &["Low Lamp", "Wet Brick"]);
        assert_eq!(*b.studio().ai().state(), Designing::Ready);
        assert_eq!(playing(&mut b).name, "Low Lamp");
        assert_eq!(b.studio().ai().trying(), Some((0, 0)));
        assert_eq!(b.studio().ai().before(), Some(first.name.as_str()));
        b.studio().ai_preview(0, 1);
        assert_eq!(playing(&mut b).name, "Wet Brick");
        assert_eq!(b.studio().ai().turns()[0].picked, Some(1));

        b.studio().dispatch(Action::Undo);
        assert_eq!(playing(&mut b).name, "Low Lamp");
        b.run(1);
        assert_eq!(
            b.studio().ai().trying(),
            None,
            "the player went another way"
        );
        b.studio().dispatch(Action::Undo);
        assert_eq!(playing(&mut b), first);
    }

    #[test]
    fn going_back_brings_the_sound_from_before_the_wish() {
        let mut b = Bench::new("back");
        let first = playing(&mut b);
        answer(&mut b, &["Low Lamp", "Wet Brick"]);
        b.studio().ai_preview(0, 1);
        b.studio().ai_back();
        assert_eq!(playing(&mut b), first);
        assert_eq!(b.studio().ai().trying(), None);
        assert_eq!(b.studio().ai().turns()[0].picked, None);
        b.studio().ai_back();
        assert_eq!(playing(&mut b), first, "nothing further to go back to");
        // The next wish starts from what is there then.
        b.studio().ai_preview(0, 0);
        answer(&mut b, &["Third"]);
        b.studio().ai_back();
        assert_eq!(playing(&mut b).name, "Low Lamp");
    }

    #[test]
    fn a_kept_idea_is_kept_as_it_sounds() {
        let mut b = Bench::new("keep");
        answer(&mut b, &["Low Lamp", "Wet Brick"]);
        let track = b.studio().view().armed.unwrap();
        b.studio().dispatch(Action::SetMacro {
            track,
            index: 3,
            value: 0.9,
        });
        b.studio().ai_keep(0, 0);
        let mine = b.studio().view().my_sounds.clone();
        assert_eq!((mine.len(), mine[0].name.as_str()), (1, "Low Lamp"));
        assert_eq!(mine[0].macros[3], 0.9, "with the player's own change");
        b.run(1);
        assert!(b.studio().ai().is_kept(0, 0) && !b.studio().ai().is_kept(0, 1));
        assert_eq!(
            b.studio().ai().trying(),
            Some((0, 0)),
            "still the one on the track"
        );
        b.studio().ai_keep(0, 1);
        assert_eq!(b.studio().view().my_sounds.len(), 2);
        assert_eq!(
            playing(&mut b).name,
            "Low Lamp",
            "keeping another one does not play it"
        );
        b.studio().ai_keep(5, 0);
        assert_eq!(b.studio().view().my_sounds.len(), 2);
    }

    #[test]
    fn an_idea_does_not_push_away_what_the_player_chose_meanwhile() {
        let mut b = Bench::new("meanwhile");
        let studio = b.studio();
        let (track, patch) = studio.armed_sound().unwrap();
        studio.ai.before = Some(Before { track, patch });
        studio.dispatch(Action::StepPreset { track, offset: 2 });
        let chosen = playing(&mut b);
        let say = "Here you are.".into();
        let sounds = vec![idea("Late", 0.2)];
        b.studio()
            .ai_answered("darker".into(), Reply { say, sounds });
        assert_eq!(playing(&mut b), chosen);
        assert_eq!(b.studio().ai().turns().len(), 1, "it is there to be tapped");
    }

    #[test]
    fn a_service_without_a_key_is_not_asked() {
        let mut b = Bench::new("no-key");
        assert!(!b.studio().ai_is_set_up());
        b.studio().ai_ask("darker", 1);
        let Designing::Failed { problem, .. } = b.studio().ai().state().clone() else {
            panic!("asked anyway");
        };
        assert_eq!(problem.kind, ProblemKind::NoKey);
        assert!(problem.link.starts_with("https://"));

        assert!(b
            .studio()
            .ai_set_key(Provider::Gemini, "two words")
            .is_err());
        b.studio().ai_choose(Provider::Gemini);
        b.studio()
            .ai_set_key(Provider::Gemini, " not-a-real-key ")
            .unwrap();
        assert!(b.studio().ai_has_key(Provider::Gemini));
        assert!(!b.studio().ai_has_key(Provider::Claude));
        assert!(b.studio().ai_is_set_up());
        b.studio().ai_forget_key(Provider::Gemini);
        assert!(!b.studio().ai_is_set_up());
    }

    #[test]
    fn the_choice_of_service_is_remembered_without_its_key() {
        let mut b = Bench::new("service");
        b.studio().ai_choose(Provider::Custom);
        b.studio().ai_set_address(" http://localhost:8080/v1/ ");
        b.studio().ai_set_model("mine");
        b.studio()
            .ai_set_key(Provider::Custom, "not-a-real-key")
            .unwrap();
        let settings = b.studio().disk.settings.to_bytes().unwrap();
        assert!(!String::from_utf8(settings)
            .unwrap()
            .contains("not-a-real-key"));
        b.run(2);
        b.restart();
        let service = b.studio().ai_service();
        assert_eq!(service.provider, Provider::Custom);
        assert_eq!(
            (service.model.as_str(), service.address.as_str()),
            ("mine", "http://localhost:8080/v1")
        );
        assert!(b.studio().ai_has_key(Provider::Custom));
        b.studio().ai_forget_key(Provider::Custom);
        b.studio().ai_set_model("");
        b.studio().ai_set_address("");
        assert_eq!(b.studio().ai_service(), Service::of(Provider::Custom));
    }

    #[test]
    fn every_service_can_be_shown() {
        for info in catalogue() {
            assert_eq!(about(info.id).id, info.id);
            assert!(!key_name(info.id).is_empty());
        }
    }
}
