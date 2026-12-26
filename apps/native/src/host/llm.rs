//! Talks to language-model services, on a thread of its own.
//!
//! What to say, when to try again and what an answer means is decided by `rh_ai`, shared with the browser
//! version. Here is only the network: Claude through Anthropic's own library, every other service through
//! plain web requests. The interface gives [`LlmHost`] an errand and looks for [`News`] once per frame.
//!
//! What leaves the computer is the wish, the sound's settings and earlier wishes, and only to the service the
//! player chose. A key is fetched from the [`KeyRing`] when it is needed and forgotten again afterwards.

use super::{
    keys::{Key, KeyRing},
    signin::{
        self, AccountStatus, SignInFlow, SignInManager, SignInState, SubscriptionChoice,
        SubscriptionProvider,
    },
    signin_server::{self, BridgeConfig, BridgeHandle, PairedSummary, PendingSummary},
    wake::Waker,
};
use anthropic::{
    credentials::profiles::ConfigDir,
    types::{
        beta::messages::{
            BetaCacheControl, BetaContentBlock, BetaEffortLevel, BetaFallbacksParam,
            BetaJsonOutputFormat, BetaMessage, BetaMessageParam, BetaOutputConfig,
            BetaTextBlockParam, MessageCreateParams,
        },
        models::ModelListParams,
    },
    ApiErrorKind, CallError, Client, ClientBuilder, StreamError,
};
use rh_ai::{
    job::{Answer, Job, Step},
    listen,
    prompt::Role,
    provider::{self, ClaudeCall, HttpRequest, ModelInfo, Problem, ProblemKind, SchemaMode},
    Ask, Provider, Reply, Service,
};
use rh_model::Patch;
use std::{
    net::IpAddr,
    path::PathBuf,
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::{sync::mpsc as orders, task::JoinHandle as Task, time};

/// Answers are a few kilobytes; a list of models can be a few hundred.
const LARGEST_ANSWER: usize = 16 << 20;
const CONNECT: Duration = Duration::from_secs(15);
const SIGN_IN_GONE: &str =
    "The Claude sign-in on this computer does not work any more. Sign in again with \
    \"ant auth login\", or use a key.";

/// Which service to call and how to prove who we are.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub service: Service,
    pub keys: KeyRing,
    /// Claude only: use what Anthropic's own tools on this computer are signed in with.
    pub sign_in: bool,
}

/// What came of an errand. `id` is the number the errand was given.
#[derive(Debug)]
pub enum News {
    /// The service is busy; it will be asked again in a moment by itself.
    Busy { id: u64 },
    /// Ideas, and the answer format that worked, or why there are none.
    Designed {
        id: u64,
        result: Result<(Reply, SchemaMode), Problem>,
    },
    /// The sentence to show when the service can be reached and accepts the key.
    Tested {
        id: u64,
        result: Result<String, Problem>,
    },
    Models {
        id: u64,
        result: Result<Vec<ModelInfo>, Problem>,
    },
    /// The sounds of a [`LlmHost::level`] errand.
    Levelled { id: u64, sounds: Vec<Patch> },
    /// Whether this computer has a sign-in of Anthropic's own tools.
    SignIn(bool),
    /// Latest subscription account statuses from local official CLIs.
    Accounts(Vec<AccountStatus>),
    /// Live sign-in flow update for Antigravity, Claude, or ChatGPT.
    SignInFlow(SignInFlow),
    /// Result of signing out of a subscription provider CLI.
    SignOut {
        provider: SubscriptionProvider,
        result: Result<String, String>,
    },
    /// Current state of the localhost PKCE/SAS + AG-UI bridge.
    Bridge(BridgeSnapshot),
}

/// Snapshot of the running (or stopped) localhost browser sign-in bridge.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BridgeSnapshot {
    pub running: bool,
    pub address: String,
    pub error: Option<String>,
    pub paired: Vec<PairedSummary>,
    pub pending: Vec<PendingSummary>,
}

enum Order {
    Design {
        id: u64,
        line: Line,
        ask: Box<Ask>,
        mode: Option<SchemaMode>,
    },
    SubscriptionDesign {
        id: u64,
        choice: SubscriptionChoice,
        ask: Box<Ask>,
        tools_dir: Option<PathBuf>,
    },
    Cancel,
    Test {
        id: u64,
        line: Line,
    },
    Models {
        id: u64,
        line: Line,
    },
    Level {
        id: u64,
        sounds: Vec<Patch>,
    },
    LookForSignIn,
    RefreshAccounts {
        tools_dir: Option<PathBuf>,
    },
    StartSignIn {
        provider: SubscriptionProvider,
        tools_dir: Option<PathBuf>,
    },
    CancelSignIn {
        provider: SubscriptionProvider,
    },
    SignOut {
        provider: SubscriptionProvider,
        tools_dir: Option<PathBuf>,
    },
    BridgeSet {
        enabled: bool,
        tools_dir: Option<PathBuf>,
    },
    BridgeDecide {
        pair_id: String,
        approve: bool,
        remember: bool,
    },
    BridgeRevoke {
        origin: String,
    },
    BridgeRefresh,
}

/// The name of a service's entry in the [`KeyRing`].
pub fn key_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "Claude",
        Provider::Gemini => "Gemini",
        Provider::OpenAi => "OpenAI",
        Provider::OpenRouter => "OpenRouter",
        Provider::Ollama => "Ollama",
        Provider::LmStudio => "LM Studio",
        Provider::Custom => "Other service",
    }
}

/// Owns the thread. Dropping it hangs up on whatever is under way.
pub struct LlmHost {
    orders: Option<orders::UnboundedSender<Order>>,
    news: mpsc::Receiver<News>,
    thread: Option<JoinHandle<()>>,
    last_id: u64,
}

impl LlmHost {
    pub fn start(waker: Waker) -> Self {
        let (orders, inbox) = orders::unbounded_channel();
        let (out, news) = mpsc::channel();
        let desk = Desk { out, waker };
        let thread = thread::Builder::new()
            .name("language models".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                match runtime {
                    Ok(runtime) => runtime.block_on(serve(inbox, desk)),
                    // Dropping `desk` makes every errand fail with a sentence, see `next_news`.
                    Err(e) => eprintln!("no runtime for language models: {e}"),
                }
            })
            .ok();
        Self {
            orders: Some(orders),
            news,
            thread,
            last_id: 0,
        }
    }

    /// Ask for sounds. Only one wish at a time: this cancels the one before.
    pub fn design(&mut self, line: Line, ask: Ask, mode: Option<SchemaMode>) -> u64 {
        let ask = Box::new(ask);
        self.send(|id| Order::Design {
            id,
            line,
            ask,
            mode,
        })
    }

    /// Hang up. Nothing more is heard of the wish under way.
    pub fn cancel(&mut self) {
        self.send(|_| Order::Cancel);
    }

    pub fn test(&mut self, line: Line) -> u64 {
        self.send(|id| Order::Test { id, line })
    }

    pub fn models(&mut self, line: Line) -> u64 {
        self.send(|id| Order::Models { id, line })
    }

    /// Make sounds as loud as all others. Listening to them takes a moment, which is why it happens here:
    /// they were levelled when they arrived, but the recordings some of them use may have come later.
    pub fn level(&mut self, sounds: Vec<Patch>) -> u64 {
        self.send(|id| Order::Level { id, sounds })
    }

    /// Ask for sounds using a signed-in local subscription CLI instead of an API key.
    pub fn design_subscription(
        &mut self,
        choice: SubscriptionChoice,
        ask: Ask,
        tools_dir: Option<PathBuf>,
    ) -> u64 {
        let ask = Box::new(ask);
        self.send(|id| Order::SubscriptionDesign {
            id,
            choice,
            ask,
            tools_dir,
        })
    }

    /// Refresh installed/signed-in status across Antigravity, Claude, and ChatGPT.
    pub fn refresh_accounts(&mut self, tools_dir: Option<PathBuf>) {
        self.send(|_| Order::RefreshAccounts { tools_dir });
    }

    /// Launch official browser/device sign-in for a subscription provider.
    pub fn start_subscription_signin(
        &mut self,
        provider: SubscriptionProvider,
        tools_dir: Option<PathBuf>,
    ) {
        self.send(|_| Order::StartSignIn {
            provider,
            tools_dir,
        });
    }

    /// Cancel an active subscription sign-in flow.
    pub fn cancel_subscription_signin(&mut self, provider: SubscriptionProvider) {
        self.send(|_| Order::CancelSignIn { provider });
    }

    /// Sign out via the provider's official logout subcommand.
    pub fn sign_out_subscription(
        &mut self,
        provider: SubscriptionProvider,
        tools_dir: Option<PathBuf>,
    ) {
        self.send(|_| Order::SignOut {
            provider,
            tools_dir,
        });
    }

    /// Start or stop the localhost PKCE/SAS browser sign-in & AG-UI bridge.
    pub fn set_bridge(&mut self, enabled: bool, tools_dir: Option<PathBuf>) {
        self.send(|_| Order::BridgeSet { enabled, tools_dir });
    }

    /// Approve or deny a pending browser pairing request.
    pub fn bridge_decide(&mut self, pair_id: String, approve: bool, remember: bool) {
        self.send(|_| Order::BridgeDecide {
            pair_id,
            approve,
            remember,
        });
    }

    /// Revoke all tokens belonging to `origin`.
    pub fn bridge_revoke(&mut self, origin: String) {
        self.send(|_| Order::BridgeRevoke { origin });
    }

    /// Poll paired origins and pending browser approvals.
    pub fn bridge_refresh(&mut self) {
        self.send(|_| Order::BridgeRefresh);
    }

    pub fn look_for_sign_in(&mut self) {
        self.send(|_| Order::LookForSignIn);
    }

    pub fn next_news(&self) -> Option<News> {
        self.news.try_recv().ok()
    }

    fn send(&mut self, order: impl FnOnce(u64) -> Order) -> u64 {
        self.last_id += 1;
        if let Some(orders) = &self.orders {
            let _ = orders.send(order(self.last_id));
        }
        self.last_id
    }
}

impl Drop for LlmHost {
    fn drop(&mut self) {
        self.orders = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ---------------------------------------------------------------- the thread

#[derive(Clone)]
struct Desk {
    out: mpsc::Sender<News>,
    waker: Waker,
}

impl Desk {
    fn tell(&self, news: News) {
        let _ = self.out.send(news);
        self.waker.wake();
    }
}

async fn serve(mut inbox: orders::UnboundedReceiver<Order>, desk: Desk) {
    let mut designing: Option<Task<()>> = None;
    let mut bridge: Option<BridgeHandle> = None;
    let mut managers: Option<(Option<PathBuf>, SignInManager)> = None;
    while let Some(order) = inbox.recv().await {
        match order {
            Order::Design {
                id,
                line,
                ask,
                mode,
            } => {
                hang_up(&mut designing);
                designing = Some(tokio::spawn(design(id, line, *ask, mode, desk.clone())));
            }
            Order::SubscriptionDesign {
                id,
                choice,
                ask,
                tools_dir,
            } => {
                hang_up(&mut designing);
                let desk = desk.clone();
                designing = Some(tokio::spawn(async move {
                    let result =
                        signin::design_with_subscription(&choice, &ask, tools_dir.as_deref(), None)
                            .await
                            .map(|reply| (reply, SchemaMode::Schema));
                    desk.tell(News::Designed { id, result });
                }));
            }
            Order::Cancel => hang_up(&mut designing),
            Order::Test { id, line } => {
                let desk = desk.clone();
                tokio::spawn(async move {
                    let result = test(&line).await;
                    desk.tell(News::Tested { id, result });
                });
            }
            Order::Models { id, line } => {
                let desk = desk.clone();
                tokio::spawn(async move {
                    let result = models(&line).await;
                    desk.tell(News::Models { id, result });
                });
            }
            Order::Level { id, mut sounds } => {
                for sound in &mut sounds {
                    // The error is one for models: a sound nobody can hear. It was heard before.
                    let _ = listen::level(sound);
                }
                desk.tell(News::Levelled { id, sounds });
            }
            Order::LookForSignIn => desk.tell(News::SignIn(signed_in())),
            Order::RefreshAccounts { tools_dir } => {
                let desk = desk.clone();
                tokio::spawn(async move {
                    let accounts = signin::check_all_statuses(tools_dir.as_deref(), None).await;
                    desk.tell(News::Accounts(accounts));
                });
            }
            Order::StartSignIn {
                provider,
                tools_dir,
            } => {
                let manager = match &managers {
                    Some((dir, mgr)) if *dir == tools_dir => mgr.clone(),
                    _ => {
                        let mgr = SignInManager::new(tools_dir.clone());
                        managers = Some((tools_dir.clone(), mgr.clone()));
                        mgr
                    }
                };
                let initial = manager.start(provider, true);
                desk.tell(News::SignInFlow(initial));
                let desk = desk.clone();
                tokio::spawn(async move {
                    // Poll flow output every 250 ms until login completes, fails, or is cancelled.
                    loop {
                        time::sleep(Duration::from_millis(250)).await;
                        let snap = manager.flow(provider);
                        let done = !matches!(snap.state, SignInState::Waiting { .. });
                        desk.tell(News::SignInFlow(snap));
                        if done {
                            let accounts =
                                signin::check_all_statuses(tools_dir.as_deref(), None).await;
                            desk.tell(News::Accounts(accounts));
                            break;
                        }
                    }
                });
            }
            Order::CancelSignIn { provider } => {
                if let Some((_, mgr)) = &managers {
                    desk.tell(News::SignInFlow(mgr.cancel(provider)));
                }
            }
            Order::SignOut {
                provider,
                tools_dir,
            } => {
                let desk = desk.clone();
                tokio::spawn(async move {
                    let result = signin::sign_out(provider, tools_dir.as_deref(), None).await;
                    desk.tell(News::SignOut { provider, result });
                    let accounts = signin::check_all_statuses(tools_dir.as_deref(), None).await;
                    desk.tell(News::Accounts(accounts));
                });
            }
            Order::BridgeSet { enabled, tools_dir } => {
                if enabled {
                    if bridge.is_none() {
                        match signin_server::start_bridge(BridgeConfig {
                            port: signin_server::DEFAULT_PORT,
                            tools_dir,
                            ..BridgeConfig::default()
                        })
                        .await
                        {
                            Ok(handle) => bridge = Some(handle),
                            Err(e) => {
                                desk.tell(News::Bridge(BridgeSnapshot {
                                    running: false,
                                    address: format!(
                                        "http://127.0.0.1:{}",
                                        signin_server::DEFAULT_PORT
                                    ),
                                    error: Some(format!(
                                        "Could not start bridge on 127.0.0.1:{}: {e}",
                                        signin_server::DEFAULT_PORT
                                    )),
                                    paired: Vec::new(),
                                    pending: Vec::new(),
                                }));
                                continue;
                            }
                        }
                    }
                } else if let Some(handle) = bridge.take() {
                    handle.stop();
                }
                desk.tell(News::Bridge(bridge_snapshot(bridge.as_ref())));
            }
            Order::BridgeDecide {
                pair_id,
                approve,
                remember,
            } => {
                if let Some(handle) = &bridge {
                    if approve {
                        handle.approve_pending(&pair_id, remember);
                    } else {
                        handle.deny_pending(&pair_id);
                    }
                }
                desk.tell(News::Bridge(bridge_snapshot(bridge.as_ref())));
            }
            Order::BridgeRevoke { origin } => {
                if let Some(handle) = &bridge {
                    handle.revoke_origin(&origin);
                }
                desk.tell(News::Bridge(bridge_snapshot(bridge.as_ref())));
            }
            Order::BridgeRefresh => {
                desk.tell(News::Bridge(bridge_snapshot(bridge.as_ref())));
            }
        }
    }
    if let Some(handle) = bridge.take() {
        handle.stop();
    }
    // The program is closing. Whatever is still running is dropped with the runtime.
}

/// Build a UI-friendly snapshot of the optional localhost bridge handle.
fn bridge_snapshot(bridge: Option<&BridgeHandle>) -> BridgeSnapshot {
    match bridge {
        Some(handle) => BridgeSnapshot {
            running: true,
            address: handle.address(),
            error: None,
            paired: handle.paired_origins(),
            pending: handle.pending_pairings(),
        },
        None => BridgeSnapshot::default(),
    }
}

/// Dropping a request closes its connection, so the service stops working on it.
fn hang_up(task: &mut Option<Task<()>>) {
    if let Some(task) = task.take() {
        task.abort();
    }
}

async fn design(id: u64, line: Line, ask: Ask, mode: Option<SchemaMode>, desk: Desk) {
    let result = converse(id, &line, ask, mode, &desk).await;
    desk.tell(News::Designed { id, result });
}

async fn converse(
    id: u64,
    line: &Line,
    ask: Ask,
    mode: Option<SchemaMode>,
    desk: &Desk,
) -> Result<(Reply, SchemaMode), Problem> {
    let access = Access::of(line);
    let mut job = Job::new(ask, line.service.clone(), access.key_or_stand_in());
    if let Some(mode) = mode {
        job = job.with_mode(mode);
    }
    let mut step = job.start();
    loop {
        step = match step {
            Step::Http { request } => job.answered(send(&request).await),
            Step::Claude { call } => job.answered(ask_claude(&access, &call).await?),
            Step::Wait { secs } => {
                desk.tell(News::Busy { id });
                time::sleep(Duration::from_secs_f32(secs.clamp(0.0, 90.0))).await;
                job.waited()
            }
            Step::Done { reply } => return Ok((reply, job.mode())),
            Step::Failed { problem } => return Err(access.explain(problem)),
        }
    }
}

/// Verify a configured service and KeyRing entry live without exposing the secret.
pub async fn test_line(line: &Line) -> Result<String, Problem> {
    test(line).await
}

/// Run a one-shot sound-design request using a KeyRing-backed API service (used by the AG-UI bridge).
pub async fn design_line(line: &Line, ask: Ask) -> Result<Reply, Problem> {
    let access = Access::of(line);
    let mut job = Job::new(ask, line.service.clone(), access.key_or_stand_in());
    let mut step = job.start();
    loop {
        step = match step {
            Step::Http { request } => job.answered(send(&request).await),
            Step::Claude { call } => job.answered(ask_claude(&access, &call).await?),
            Step::Wait { secs } => {
                time::sleep(Duration::from_secs_f32(secs.clamp(0.0, 90.0))).await;
                job.waited()
            }
            Step::Done { reply } => return Ok(reply),
            Step::Failed { problem } => return Err(access.explain(problem)),
        }
    }
}

async fn test(line: &Line) -> Result<String, Problem> {
    let access = Access::of(line);
    let service = &line.service;
    let key = access.key();
    let request = provider::test_request(service, key);
    match access.get(service, &request).await? {
        Answer::Http { status, body, .. } => {
            provider::read_test(service, key, status, &body).map_err(|p| access.explain(p))
        }
        silence => Err(no_answer(service, &silence)),
    }
}

async fn models(line: &Line) -> Result<Vec<ModelInfo>, Problem> {
    let access = Access::of(line);
    let service = &line.service;
    let key = access.key();
    let request = provider::models_request(service, key);
    match access.get(service, &request).await? {
        Answer::Http { status, body, .. } => {
            provider::read_models(service, key, status, &body).map_err(|p| access.explain(p))
        }
        silence => Err(no_answer(service, &silence)),
    }
}

fn no_answer(service: &Service, answer: &Answer) -> Problem {
    provider::unreachable(service, *answer == Answer::TimedOut)
}

/// How to prove who we are to one service.
enum Access {
    Nothing,
    Key(Key),
    SignIn,
}

impl Access {
    fn of(line: &Line) -> Self {
        let provider = line.service.provider;
        if line.sign_in && provider == Provider::Claude {
            return Self::SignIn;
        }
        line.keys
            .load(key_name(provider))
            .map_or(Self::Nothing, Self::Key)
    }

    fn key(&self) -> &str {
        match self {
            Self::Key(key) => key.reveal(),
            _ => "",
        }
    }

    /// `rh_ai` refuses to call Claude without a key, and with a sign-in there is none to give it.
    fn key_or_stand_in(&self) -> &str {
        match self {
            Self::SignIn => "signed in",
            _ => self.key(),
        }
    }

    /// A refused sign-in is not a wrong key.
    fn explain(&self, problem: Problem) -> Problem {
        match (self, problem.kind) {
            (Self::SignIn, ProblemKind::BadKey) => sign_in_gone(problem.detail),
            _ => problem,
        }
    }

    /// Send a small question that costs nothing. Claude is asked through Anthropic's library.
    async fn get(&self, service: &Service, request: &HttpRequest) -> Result<Answer, Problem> {
        if service.provider != Provider::Claude || matches!(self, Self::Nothing) {
            return Ok(send(request).await);
        }
        let limit = Duration::from_secs(request.timeout_secs.max(1).into());
        let address = request.url.split("/v1/").next().unwrap_or(&service.address);
        let client = self.claude(address, limit)?;
        let list = client.models().list(ModelListParams::new().limit(1000));
        match list.await {
            Ok(page) => Ok(Answer::Http {
                status: 200,
                retry_after: None,
                body: serde_json::to_string(&page).unwrap_or_default(),
            }),
            Err(e) => explain_call(e),
        }
    }

    fn claude(&self, address: &str, limit: Duration) -> Result<Client, Problem> {
        let mut builder = match self {
            Self::Key(key) => ClientBuilder::new().api_key(key.reveal()),
            _ => ClientBuilder::from_env(),
        };
        let usual = provider::catalogue()
            .iter()
            .find(|p| p.id == Provider::Claude)
            .is_some_and(|p| {
                p.default_address.trim_end_matches('/') == address.trim_end_matches('/')
            });
        if !usual && !address.is_empty() {
            builder = builder.base_url(address);
        }
        // `rh_ai::job` decides about trying again, for every service alike.
        builder
            .max_retries(0)
            .connect_timeout(CONNECT)
            .timeout(limit)
            .max_response_bytes(LARGEST_ANSWER)
            .build()
            .map_err(|e| match self {
                Self::SignIn => sign_in_gone(e.to_string()),
                _ => problem(
                    ProblemKind::Unreachable,
                    "This address cannot be used.",
                    e.to_string(),
                ),
            })
    }
}

fn problem(kind: ProblemKind, say: &str, detail: String) -> Problem {
    Problem {
        kind,
        say: say.into(),
        link: String::new(),
        detail,
        retry_after_secs: None,
    }
}

fn sign_in_gone(detail: String) -> Problem {
    problem(ProblemKind::BadKey, SIGN_IN_GONE, detail)
}

/// Whether Anthropic's own tools on this computer have a sign-in that [`Client::from_env`] would find.
fn signed_in() -> bool {
    let Ok(client) = Client::from_env() else {
        return false;
    };
    let saved = || {
        let folder = ConfigDir::from_env()?;
        folder.load(&folder.active_profile()?)
    };
    client.api_key().is_some() || client.auth_token().is_some() || saved().is_ok()
}

// ---------------------------------------------------------------- Claude

/// Make a call through Anthropic's library. Errors are only those that no other attempt can help.
async fn ask_claude(access: &Access, call: &ClaudeCall) -> Result<Answer, Problem> {
    let limit = Duration::from_secs(call.timeout_secs.max(1).into());
    let client = access.claude(&call.address, limit)?;
    match time::timeout(limit, finished_message(&client, call)).await {
        Err(_) => Ok(Answer::TimedOut),
        Ok(Ok(message)) => Ok(read_message(&message)),
        Ok(Err(e)) => explain_call(e),
    }
}

async fn finished_message(client: &Client, call: &ClaudeCall) -> Result<BetaMessage, CallError> {
    let stream = client
        .beta()
        .messages()
        .create_stream(claude_params(call))
        .accumulate()
        .await?;
    stream.final_message().await.map_err(|e| match e {
        StreamError::Timeout(e) => CallError::Timeout(e),
        StreamError::Connection(e) => CallError::Connection(e),
        StreamError::Decode(e) => CallError::Decode(e),
        other => CallError::other(other),
    })
}

fn claude_params(call: &ClaudeCall) -> MessageCreateParams {
    let messages = call.messages.iter().map(|m| match m.role {
        Role::User => BetaMessageParam::user(m.text.as_str()),
        Role::Assistant => BetaMessageParam::assistant(m.text.as_str()),
    });
    // Whatever is empty is something this model does not know.
    let mut output = BetaOutputConfig::new();
    if !call.schema.is_null() {
        output = output.format(BetaJsonOutputFormat::new(call.schema.clone()));
    }
    if !call.effort.is_empty() {
        output = output.effort(BetaEffortLevel::from_raw(&call.effort));
    }
    // The instructions are the same for every wish, so from the second one on they are nearly free.
    let system = BetaTextBlockParam::new(&call.system).cache_control(BetaCacheControl::ephemeral());
    let mut params =
        MessageCreateParams::new(call.model.as_str(), messages, call.max_tokens.into())
            .system([system])
            .output_config(output);
    // If the model declines a harmless wish by mistake, the service passes it to another one by itself.
    if !call.beta.is_empty() {
        params = params
            .add_beta(call.beta.as_str())
            .fallbacks(BetaFallbacksParam::Default);
    }
    params
}

fn read_message(message: &BetaMessage) -> Answer {
    let text = message.content.iter().rev().find_map(|block| match block {
        BetaContentBlock::Text(block) => Some(block.text.clone()),
        _ => None,
    });
    Answer::Claude {
        stop_reason: message.stop_reason.as_ref().map(|r| r.as_str().to_owned()),
        text: text.unwrap_or_default(),
    }
}

fn explain_call(error: CallError) -> Result<Answer, Problem> {
    let event = error.downcast_ref::<StreamError>().and_then(|e| match e {
        StreamError::Event(e) => Some(e),
        _ => None,
    });
    if let Some(event) = event {
        // The connection said 200 long before, so the status has to come from the kind of error.
        let status = match event.kind() {
            ApiErrorKind::BadRequest => 400,
            ApiErrorKind::Authentication => 401,
            ApiErrorKind::PaymentRequired => 402,
            ApiErrorKind::PermissionDenied => 403,
            ApiErrorKind::NotFound => 404,
            ApiErrorKind::RateLimit => 429,
            ApiErrorKind::Overloaded => 529,
            _ => 500,
        };
        return Ok(Answer::Http {
            status,
            retry_after: event.retry_after().map(|d| d.as_secs().to_string()),
            body: event.raw_body().to_owned(),
        });
    }
    Ok(match error {
        CallError::Api(e) => Answer::Http {
            status: e.status().as_u16(),
            retry_after: e.header("retry-after").map(str::to_owned),
            body: e.raw_body().to_owned(),
        },
        CallError::Timeout(_) => Answer::TimedOut,
        CallError::Decode(_) => Answer::Claude {
            stop_reason: None,
            text: String::new(),
        },
        CallError::Request(e) => return Err(sign_in_gone(e.to_string())),
        _ => Answer::Unreachable,
    })
}

// ---------------------------------------------------------------- every other service

/// Send a web request that `rh_ai` has written.
async fn send(request: &HttpRequest) -> Answer {
    let limit = Duration::from_secs(request.timeout_secs.max(1).into());
    match time::timeout(limit, exchange(request)).await {
        Err(_) => Answer::TimedOut,
        Ok(Ok(answer)) => answer,
        Ok(Err(e)) if e.is_timeout() => Answer::TimedOut,
        Ok(Err(_)) => Answer::Unreachable,
    }
}

async fn exchange(request: &HttpRequest) -> reqwest::Result<Answer> {
    let method = match request.method.as_str() {
        "POST" => reqwest::Method::POST,
        _ => reqwest::Method::GET,
    };
    // A redirect could carry the key to another address, so none is followed.
    let client = reqwest::Client::builder()
        .connect_timeout(CONNECT)
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut call = client.request(method, &request.url);
    let private = is_private(&request.url);
    for (name, value) in &request.headers {
        if !private && carries_key(name) {
            return Ok(Answer::Http {
                status: 400,
                retry_after: None,
                body: r#"{"error":{"message":"The address starts with http://, so a key would travel unprotected. Use https://."}}"#.into(),
            });
        }
        call = call.header(name, value);
    }
    if let Some(body) = &request.body {
        call = call.body(body.clone());
    }
    let mut response = call.send().await?;
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > LARGEST_ANSWER {
            break;
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Answer::Http {
        status,
        retry_after,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

fn carries_key(header: &str) -> bool {
    let header = header.to_ascii_lowercase();
    header == "authorization" || header.contains("key") || header.contains("token")
}

/// Whether nobody on the way can read a request: it is encrypted, or stays in the house.
fn is_private(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let at_home = match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        Err(_) => !host.contains('.') || host.ends_with(".localhost") || host.ends_with(".local"),
    };
    url.scheme() == "https" || at_home
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::wake::WakeThread;
    use serde_json::{json, Value};
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::{TcpListener, TcpStream},
        time::Instant,
    };

    /// Stands in for a service on the internet. Answers one request per script line and passes on what it heard.
    struct Pretend {
        address: String,
        heard: mpsc::Receiver<Heard>,
    }

    struct Heard {
        head: String,
        body: Value,
    }

    #[derive(Clone)]
    enum Line_ {
        Say(u16, &'static str, String),
        /// Says nothing until the caller hangs up, then reports that with an empty head.
        Silence,
    }

    fn json_line(status: u16, body: Value) -> Line_ {
        Line_::Say(status, "content-type: application/json", body.to_string())
    }

    impl Pretend {
        fn new(script: Vec<Line_>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = format!("http://{}", listener.local_addr().unwrap());
            let (tell, heard) = mpsc::channel();
            thread::spawn(move || {
                for line in script {
                    let Ok((mut caller, _)) = listener.accept() else {
                        return;
                    };
                    let Some(request) = read_request(&mut caller) else {
                        return;
                    };
                    let _ = tell.send(request);
                    match line {
                        Line_::Say(status, headers, body) => {
                            let length = body.len();
                            let _ = write!(
                                caller,
                                "HTTP/1.1 {status} X\r\n{headers}\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{body}"
                            );
                        }
                        Line_::Silence => {
                            let _ = caller.read(&mut [0; 8]);
                            let _ = tell.send(Heard {
                                head: String::new(),
                                body: Value::Null,
                            });
                        }
                    }
                }
            });
            Self { address, heard }
        }

        fn heard(&self) -> Heard {
            self.heard
                .recv_timeout(Duration::from_secs(20))
                .expect("a request")
        }
    }

    fn read_request(from: &mut TcpStream) -> Option<Heard> {
        let mut from = BufReader::new(from);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            if from.read_line(&mut head).ok()? == 0 {
                return None;
            }
        }
        let head = head.to_lowercase();
        let length = head
            .lines()
            .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok());
        let mut body = vec![0; length.unwrap_or(0)];
        from.read_exact(&mut body).ok()?;
        Some(Heard {
            head,
            body: serde_json::from_slice(&body).unwrap_or(Value::Null),
        })
    }

    /// A host with a key ring of its own, both gone afterwards.
    struct Setup {
        host: LlmHost,
        line: Line,
        _wake: WakeThread,
    }

    const SECRET: &str = "sk-pretend-0123456789";

    impl Setup {
        fn new(test: &str, provider: Provider, address: &str) -> Self {
            let setup = Self::without_key(test, provider, address);
            let key = Key::from_pasted(SECRET).unwrap();
            setup.line.keys.save(key_name(provider), &key).unwrap();
            setup
        }

        fn without_key(test: &str, provider: Provider, address: &str) -> Self {
            let keys = KeyRing::named(format!("Roadie test {test} {}", std::process::id()));
            let wake = WakeThread::start(|| {});
            Self {
                host: LlmHost::start(wake.waker()),
                line: Line {
                    service: Service {
                        address: address.into(),
                        model: "pretend-model".into(),
                        ..Service::of(provider)
                    },
                    keys,
                    sign_in: false,
                },
                _wake: wake,
            }
        }

        fn ask(&mut self) -> u64 {
            let ask = Ask {
                wish: "darker, like a cellar".into(),
                current: rh_dsp::factory_patches()[0].clone(),
                turns: Vec::new(),
                ideas: 1,
            };
            self.host.design(self.line.clone(), ask, None)
        }

        fn news(&self) -> News {
            let start = Instant::now();
            loop {
                if let Some(news) = self.host.next_news() {
                    assert!(!format!("{news:?}").contains(SECRET), "the key got out");
                    return news;
                }
                assert!(start.elapsed() < Duration::from_secs(60), "no news");
                thread::sleep(Duration::from_millis(5));
            }
        }

        fn designed(&self, wanted: u64) -> Result<Reply, Problem> {
            loop {
                match self.news() {
                    News::Busy { id } => assert_eq!(id, wanted),
                    News::Designed { id, result } => {
                        assert_eq!(id, wanted);
                        return result.map(|(reply, _)| reply);
                    }
                    other => panic!("{other:?}"),
                }
            }
        }
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            let _ = self.line.keys.forget(key_name(self.line.service.provider));
        }
    }

    /// What a model would write.
    fn idea(name: &str) -> String {
        let mut sound = rh_ai::reply::write_sound(&rh_dsp::factory_patches()[0]);
        sound["name"] = name.into();
        json!({"say": "Here you are.", "sounds": [sound]}).to_string()
    }

    fn chat(text: &str) -> Line_ {
        json_line(
            200,
            json!({"choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": text}}]}),
        )
    }

    /// A message as Claude streams it.
    fn claude(text: &str, stop_reason: &str) -> Line_ {
        let events = [
            json!({"type": "message_start", "message": {
                "id": "msg_1", "type": "message", "role": "assistant", "model": "pretend-model", "content": [],
                "stop_reason": null, "stop_sequence": null, "stop_details": null, "container": null,
                "context_management": null, "usage": {"input_tokens": 10, "output_tokens": 1},
            }}),
            json!({"type": "content_block_start", "index": 0,
                "content_block": {"type": "text", "text": "", "citations": null}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}}),
            json!({"type": "content_block_stop", "index": 0}),
            json!({"type": "message_delta", "delta": {"stop_reason": stop_reason, "stop_sequence": null},
                "usage": {"output_tokens": 20}}),
            json!({"type": "message_stop"}),
        ];
        let body = events
            .iter()
            .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
            .collect();
        Line_::Say(200, "content-type: text/event-stream", body)
    }

    #[test]
    fn any_compatible_service_can_make_a_sound() {
        let service = Pretend::new(vec![chat(&idea("Quiet Cellar"))]);
        let mut s = Setup::new("custom", Provider::Custom, &service.address);
        let id = s.ask();
        let reply = s.designed(id).unwrap();
        assert_eq!(reply.sounds[0].name, "Quiet Cellar");
        let heard = service.heard();
        assert!(heard.head.starts_with("post "), "{}", heard.head);
        assert!(heard
            .head
            .contains(&format!("authorization: bearer {SECRET}")));
        assert_eq!(heard.body["model"], "pretend-model");
        assert!(heard.body.to_string().contains("darker, like a cellar"));
    }

    #[test]
    fn claude_is_asked_through_its_own_library() {
        let service = Pretend::new(vec![claude(&idea("Blue Lamp"), "end_turn")]);
        let mut s = Setup::new("claude", Provider::Claude, &service.address);
        s.line.service.model = "claude-opus-5-6".into();
        let id = s.ask();
        assert_eq!(s.designed(id).unwrap().sounds[0].name, "Blue Lamp");
        let Heard { head, body } = service.heard();
        assert!(head.starts_with("post /v1/messages"), "{head}");
        assert!(
            head.contains(&format!("bearer {SECRET}"))
                || head.contains(&format!("x-api-key: {SECRET}"))
        );
        assert!(
            head.contains("anthropic-beta: server-side-fallback-"),
            "{head}"
        );
        assert_eq!(body["fallbacks"], "default");
        assert_eq!(body["stream"], true);
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        assert!(body["output_config"]["effort"].is_string());
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        for refused in ["temperature", "top_p", "top_k", "thinking"] {
            assert!(body.get(refused).is_none(), "{refused}");
        }
    }

    #[test]
    fn a_refusal_is_not_read_as_a_sound() {
        let service = Pretend::new(vec![claude("", "refusal"), claude("", "refusal")]);
        let mut s = Setup::new("refusal", Provider::Claude, &service.address);
        let id = s.ask();
        assert_eq!(s.designed(id).unwrap_err().kind, ProblemKind::Refused);
    }

    #[test]
    fn a_busy_service_is_asked_again_but_not_for_ever() {
        let busy = || {
            Line_::Say(
                529,
                "content-type: application/json\r\nretry-after: 0",
                json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}}).to_string(),
            )
        };
        let service = Pretend::new(vec![busy(), claude(&idea("Second Try"), "end_turn")]);
        let mut s = Setup::new("busy", Provider::Claude, &service.address);
        let id = s.ask();
        assert_eq!(s.designed(id).unwrap().sounds[0].name, "Second Try");

        let service = Pretend::new((0..9).map(|_| busy()).collect());
        s.line.service.address = service.address.clone();
        let id = s.ask();
        assert_eq!(s.designed(id).unwrap_err().kind, ProblemKind::Busy);
        assert_eq!(
            service.heard.try_iter().count(),
            3,
            "one call and two more tries"
        );
    }

    #[test]
    fn a_wrong_key_is_explained_without_showing_it() {
        let echo = json!({"error": {
            "message": format!("Incorrect API key provided: {SECRET}."),
            "type": "invalid_request_error", "code": "invalid_api_key",
        }});
        let script = vec![json_line(401, echo.clone()), json_line(401, echo)];
        let service = Pretend::new(script);
        let mut s = Setup::new("wrong", Provider::OpenAi, &service.address);
        let id = s.ask();
        let problem = s.designed(id).unwrap_err();
        assert_eq!(problem.kind, ProblemKind::BadKey);
        assert!(!problem.say.is_empty());
        let id = s.host.test(s.line.clone());
        let News::Tested { id: got, result } = s.news() else {
            panic!("no result");
        };
        assert_eq!((got, result.unwrap_err().kind), (id, ProblemKind::BadKey));
    }

    #[test]
    fn cancelling_hangs_up_at_once() {
        let service = Pretend::new(vec![Line_::Silence, chat(&idea("Next"))]);
        let mut s = Setup::new("cancel", Provider::Custom, &service.address);
        s.ask();
        assert!(!service.heard().head.is_empty());
        s.host.cancel();
        assert!(service.heard().head.is_empty(), "the connection was closed");
        let id = s.ask();
        assert!(s.designed(id).is_ok(), "and only the next wish is answered");
    }

    #[test]
    fn nobody_at_the_address_is_said_plainly() {
        // A port that was free a moment ago.
        let address = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };
        let mut s = Setup::new("nobody", Provider::LmStudio, &address);
        let id = s.ask();
        assert_eq!(s.designed(id).unwrap_err().kind, ProblemKind::Unreachable);
        s.line.service.provider = Provider::Claude;
        s.line
            .keys
            .save("Claude", &Key::from_pasted(SECRET).unwrap())
            .unwrap();
        let id = s.ask();
        assert_eq!(s.designed(id).unwrap_err().kind, ProblemKind::Unreachable);
        s.line.keys.forget("LM Studio").unwrap();
    }

    #[test]
    fn the_models_of_a_service_are_listed() {
        let list = json!({"object": "list", "data": [{"id": "llama-9"}, {"id": "mistral-7"}]});
        let service = Pretend::new(vec![json_line(200, list)]);
        let mut s = Setup::new("models", Provider::Custom, &service.address);
        s.host.models(s.line.clone());
        let News::Models { result, .. } = s.news() else {
            panic!("no list");
        };
        let ids: Vec<String> = result.unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["llama-9", "mistral-7"]);
    }

    #[test]
    fn the_models_of_claude_come_from_its_library() {
        let model = |id: &str, name: &str| {
            json!({"type": "model", "id": id, "display_name": name, "created_at": "2026-11-01T00:00:00Z",
                "capabilities": null, "deprecated_at": null, "lifecycle": "active", "line": "opus",
                "max_input_tokens": 1_000_000, "max_tokens": 128_000, "retires_at": null})
        };
        let list = json!({"data": [model("claude-opus-5-6", "Claude Opus 5.6")], "has_more": false,
            "first_id": null, "last_id": null});
        let service = Pretend::new(vec![json_line(200, list.clone()), json_line(200, list)]);
        let mut s = Setup::new("claude-models", Provider::Claude, &service.address);
        s.host.models(s.line.clone());
        let News::Models { result, .. } = s.news() else {
            panic!("no list");
        };
        assert_eq!(result.unwrap()[0].id, "claude-opus-5-6");
        assert!(service
            .heard()
            .head
            .starts_with("get /v1/models?limit=1000"));
        s.host.test(s.line.clone());
        let News::Tested { result, .. } = s.news() else {
            panic!("no result");
        };
        assert!(!result.unwrap().is_empty());
    }

    /// A sign-in is found through the environment, which belongs to a whole process. So this test runs itself
    /// again in processes of their own, none of which sees the real one.
    #[test]
    fn the_sign_in_on_this_computer_is_found_and_used() {
        const ROLE: &str = "ROADIE_TEST_SIGN_IN";
        match std::env::var(ROLE).as_deref() {
            Ok("nobody") => assert!(!signed_in()),
            Ok(_) => use_the_sign_in(),
            Err(_) => {
                let empty =
                    std::env::temp_dir().join(format!("roadie-no-login-{}", std::process::id()));
                std::fs::create_dir_all(&empty).unwrap();
                for role in ["nobody", "somebody"] {
                    let mut again = std::process::Command::new(std::env::current_exe().unwrap());
                    again
                        .args([
                            "--exact",
                            "host::llm::tests::the_sign_in_on_this_computer_is_found_and_used",
                        ])
                        .env(ROLE, role)
                        .env("ANTHROPIC_CONFIG_DIR", &empty)
                        .stdout(std::process::Stdio::null());
                    for (name, _) in std::env::vars().filter(|(n, _)| n.starts_with("ANTHROPIC_")) {
                        again.env_remove(name);
                    }
                    again.env("ANTHROPIC_CONFIG_DIR", &empty);
                    if role == "somebody" {
                        again.env("ANTHROPIC_AUTH_TOKEN", "pretend-token");
                    }
                    assert!(again.status().unwrap().success(), "{role}");
                }
                let _ = std::fs::remove_dir_all(&empty);
            }
        }
    }

    fn use_the_sign_in() {
        assert!(signed_in());
        let refused = json_line(
            401,
            json!({"type": "error", "error": {"type": "authentication_error", "message": "expired"}}),
        );
        // The library tries once more, in case the sign-in has just been renewed.
        let answers = vec![
            claude(&idea("Signed In"), "end_turn"),
            refused.clone(),
            refused,
        ];
        let service = Pretend::new(answers);
        let mut s = Setup::without_key("sign-in", Provider::Claude, &service.address);
        s.line.sign_in = true;
        let id = s.ask();
        assert_eq!(s.designed(id).unwrap().sounds[0].name, "Signed In");
        let head = service.heard().head;
        assert!(
            head.contains("bearer pretend-token") && !head.contains(SECRET),
            "{head}"
        );
        let id = s.ask();
        assert_eq!(s.designed(id).unwrap_err().say, SIGN_IN_GONE);
    }

    #[test]
    fn a_key_never_travels_unprotected() {
        for (url, private) in [
            ("https://example.com/v1", true),
            ("http://localhost:1234/v1", true),
            ("http://127.0.0.1:1234/v1", true),
            ("http://[::1]:1234/v1", true),
            ("http://192.168.1.20:1234/v1", true),
            ("http://studio-pc:1234/v1", true),
            ("http://example.com/v1", false),
            ("http://8.8.8.8/v1", false),
            ("nonsense", false),
        ] {
            assert_eq!(is_private(url), private, "{url}");
        }
        assert!(carries_key("Authorization") && carries_key("x-goog-api-key"));
        assert!(!carries_key("content-type"));
    }
}
