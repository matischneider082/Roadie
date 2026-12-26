//! Origin-bound PKCE + human SAS localhost bridge (`roadie-signin/v1`).
//!
//! Lets any open-source Roadie web deployment (localhost, GitHub Pages, or self-hosted) connect
//! to the player's local Antigravity, Claude, and ChatGPT subscriptions without API keys,
//! server-side credentials, or exposing tokens to other websites on the same machine.

use super::{
    keys::{Key, KeyRing},
    llm::{self, key_name, Line},
    signin::{
        self, AccountStatus, BinaryOverrides, SignInFlow, SignInManager, SubscriptionChoice,
        SubscriptionProvider,
    },
    system::KEEPS_KEYS,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use futures_util::Stream;
use http_body_util::{combinators::BoxBody, BodyExt, Full, Limited, StreamBody};
use hyper::{
    body::{Bytes, Frame, Incoming},
    header::{self, HeaderMap, HeaderName, HeaderValue},
    server::conn::http1,
    service::service_fn,
    Method, Request, Response, StatusCode,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use rh_ai::{
    agui::{self, AgUiEvent, AgUiRunInput},
    cards::{self, CardKind, PedalSlot},
    repro::sha256,
    Ask, Provider, Reply, Service,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    convert::Infallible,
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, watch},
    task::JoinSet,
    time,
};

/// Boxed HTTP body allowing standard JSON/HTML responses and live AG-UI SSE streams.
type HttpBody = BoxBody<Bytes, Infallible>;

// ---------------------------------------------------------------- protocol constants

/// Default loopback TCP port listened on by Roadie Desktop and `--signin-bridge`.
pub const DEFAULT_PORT: u16 = 47621;
/// Protocol identifier returned by `GET /v1/hello` and `GET /v1/accounts`.
pub const PROTOCOL: &str = "roadie-signin/v1";
/// Protocol version number.
pub const VERSION: u32 = 1;
/// Maximum pending pairing requests held at once.
const MAX_PENDING: usize = 10;
/// Lifetime of an unapproved pairing request before expiry.
const PAIR_TTL: Duration = Duration::from_secs(120);
/// Lifetime of issued bearer tokens (24 hours for remembered origins, 4 hours for session-only).
const REMEMBERED_TOKEN_TTL_SECS: u64 = 24 * 60 * 60;
const SESSION_TOKEN_TTL_SECS: u64 = 4 * 60 * 60;
/// Request body size limits for JSON API endpoints and approval form submissions.
const MAX_JSON_BODY: usize = 256 * 1024;
const MAX_FORM_BODY: usize = 4 * 1024;
/// Per-origin sliding-window rate limits per minute.
const DESIGN_LIMIT_PER_MIN: usize = 20;
const STATUS_LIMIT_PER_MIN: usize = 60;
const RATE_WINDOW: Duration = Duration::from_secs(60);
/// Unambiguous alphabet for human Short Authentication Strings (`XXX-XXX`).
const SAS_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

// ---------------------------------------------------------------- public handle & callbacks

/// Summary of a paired browser origin safe to display in Desktop settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedSummary {
    pub origin: String,
    pub app_name: String,
    pub remember: bool,
}

/// Summary of an unanswered pairing request for native desktop approval UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSummary {
    pub pair_id: String,
    pub origin: String,
    pub app_name: String,
    pub sas_code: String,
}

/// Optional persistence hooks allowing Desktop to save/remove remembered origins.
pub type OriginHook = Arc<dyn Fn(&str) + Send + Sync>;

/// Running handle for the localhost sign-in bridge server.
#[derive(Clone)]
pub struct BridgeHandle {
    pub port: u16,
    state: Arc<BridgeState>,
    stop: watch::Sender<bool>,
}

impl BridgeHandle {
    /// Return the base loopback HTTP URL advertised to the player.
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Snapshot every currently paired browser origin (never exposes token material).
    pub fn paired_origins(&self) -> Vec<PairedSummary> {
        let mut inner = self
            .state
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        inner.prune_expired();
        let mut list: Vec<PairedSummary> = inner
            .tokens
            .values()
            .map(|t| PairedSummary {
                origin: t.origin.clone(),
                app_name: t.app_name.clone(),
                remember: t.remember,
            })
            .collect();
        list.sort_by(|a, b| a.origin.cmp(&b.origin));
        list
    }

    /// Snapshot pending pairings still awaiting approval.
    pub fn pending_pairings(&self) -> Vec<PendingSummary> {
        let mut inner = self
            .state
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        inner.prune_expired();
        inner
            .pending
            .values()
            .filter(|p| matches!(p.decision, PairDecision::Waiting))
            .map(|p| PendingSummary {
                pair_id: p.pair_id.clone(),
                origin: p.origin.clone(),
                app_name: p.app_name.clone(),
                sas_code: p.sas_code.clone(),
            })
            .collect()
    }

    /// Approve a pending pairing directly from the native Desktop UI.
    pub fn approve_pending(&self, pair_id: &str, remember: bool) -> bool {
        let mut inner = self
            .state
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        inner.prune_expired();
        if let Some(entry) = inner.pending.get_mut(pair_id) {
            entry.decision = PairDecision::Approved { remember };
            return true;
        }
        false
    }

    /// Deny a pending pairing directly from the native Desktop UI.
    pub fn deny_pending(&self, pair_id: &str) -> bool {
        let mut inner = self
            .state
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        inner.prune_expired();
        if let Some(entry) = inner.pending.get_mut(pair_id) {
            entry.decision = PairDecision::Denied;
            return true;
        }
        false
    }

    /// Revoke every issued token belonging to `origin`.
    pub fn revoke_origin(&self, origin: &str) {
        let mut notify = false;
        {
            let mut inner = self
                .state
                .inner
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let before = inner.tokens.len();
            inner.tokens.retain(|_, t| t.origin != origin);
            if inner.tokens.len() != before {
                notify = true;
            }
        }
        if notify {
            if let Some(hook) = &self.state.on_revoke {
                hook(origin);
            }
        }
    }

    /// Ask the accept loop to stop serving and close the listener.
    pub fn stop(&self) {
        let _ = self.stop.send(true);
    }
}

/// Configuration for starting a bridge instance.
#[derive(Clone, Default)]
pub struct BridgeConfig {
    pub port: u16,
    pub tools_dir: Option<PathBuf>,
    pub overrides: Option<BinaryOverrides>,
    pub keys: Option<KeyRing>,
    pub on_pair: Option<OriginHook>,
    pub on_revoke: Option<OriginHook>,
}

// ---------------------------------------------------------------- internal state

/// Decision attached to an active pairing request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PairDecision {
    Waiting,
    Approved { remember: bool },
    Denied,
}

/// Pending PKCE + SAS pairing entry waiting for human approval and verifier completion.
struct PendingPair {
    pair_id: String,
    origin: String,
    app_name: String,
    code_challenge: String,
    sas_code: String,
    csrf_nonce: String,
    created_at: Instant,
    decision: PairDecision,
}

/// Issued origin-bound bearer token record (stores only SHA-256 hash of the token).
struct IssuedToken {
    token_hash: [u8; 32],
    origin: String,
    app_name: String,
    remember: bool,
    expires_at: Instant,
}

/// Sliding-window timestamps for one origin's status and design budgets.
#[derive(Default)]
struct RateBucket {
    status: VecDeque<Instant>,
    design: VecDeque<Instant>,
}

/// Mutable pairing, token, and rate-limit state guarded by a mutex.
#[derive(Default)]
struct BridgeInner {
    pending: HashMap<String, PendingPair>,
    tokens: HashMap<String, IssuedToken>,
    rates: HashMap<String, RateBucket>,
}

impl BridgeInner {
    /// Drop expired pairings, tokens, and stale rate-limit windows.
    fn prune_expired(&mut self) {
        let now = Instant::now();
        self.pending
            .retain(|_, p| now.saturating_duration_since(p.created_at) < PAIR_TTL);
        self.tokens.retain(|_, t| now < t.expires_at);
        self.rates.retain(|_, bucket| {
            prune_window(&mut bucket.status, now);
            prune_window(&mut bucket.design, now);
            !bucket.status.is_empty() || !bucket.design.is_empty()
        });
    }

    /// Consume one slot from an origin's rate bucket or report limit exhaustion.
    fn allow(&mut self, origin: &str, is_design: bool) -> bool {
        let now = Instant::now();
        let bucket = self.rates.entry(origin.to_owned()).or_default();
        let (window, limit) = if is_design {
            (&mut bucket.design, DESIGN_LIMIT_PER_MIN)
        } else {
            (&mut bucket.status, STATUS_LIMIT_PER_MIN)
        };
        prune_window(window, now);
        if window.len() >= limit {
            return false;
        }
        window.push_back(now);
        true
    }
}

/// Shared immutable context cloned per HTTP connection.
struct BridgeState {
    port: u16,
    tools_dir: Option<PathBuf>,
    overrides: Option<BinaryOverrides>,
    keys: KeyRing,
    manager: SignInManager,
    inner: Mutex<BridgeInner>,
    on_pair: Option<OriginHook>,
    on_revoke: Option<OriginHook>,
}

/// Trim timestamps older than [`RATE_WINDOW`] from the front of a queue.
fn prune_window(queue: &mut VecDeque<Instant>, now: Instant) {
    while let Some(&front) = queue.front() {
        if now.saturating_duration_since(front) >= RATE_WINDOW {
            queue.pop_front();
        } else {
            break;
        }
    }
}

// ---------------------------------------------------------------- server lifecycle

/// Bind strictly to `127.0.0.1:<port>` and spawn the HTTP/1 bridge loop on the current Tokio runtime.
pub async fn start_bridge(config: BridgeConfig) -> std::io::Result<BridgeHandle> {
    let port = if config.port == 0 { 0 } else { config.port };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = TcpListener::bind(addr).await?;
    let bound_port = listener.local_addr()?.port();
    let manager = match config.overrides.clone() {
        Some(overrides) => SignInManager::with_overrides(config.tools_dir.clone(), overrides),
        None => SignInManager::new(config.tools_dir.clone()),
    };
    let state = Arc::new(BridgeState {
        port: bound_port,
        tools_dir: config.tools_dir,
        overrides: config.overrides,
        keys: config.keys.unwrap_or_else(KeyRing::standard),
        manager,
        inner: Mutex::new(BridgeInner::default()),
        on_pair: config.on_pair,
        on_revoke: config.on_revoke,
    });
    let (stop, stop_rx) = watch::channel(false);
    tokio::spawn(serve_loop(listener, state.clone(), stop_rx));
    Ok(BridgeHandle {
        port: bound_port,
        state,
        stop,
    })
}

/// Run the bridge headlessly until Ctrl+C for `roadie --signin-bridge [--port <port>]`.
pub async fn run_standalone(port: u16) -> Result<(), String> {
    let handle = start_bridge(BridgeConfig {
        port,
        ..BridgeConfig::default()
    })
    .await
    .map_err(|e| format!("Could not start sign-in bridge on 127.0.0.1:{port}: {e}"))?;
    eprintln!(
        "Roadie sign-in bridge ({PROTOCOL}) listening on {}",
        handle.address()
    );
    eprintln!("Press Ctrl+C to stop.");
    std::future::pending::<()>().await;
    handle.stop();
    Ok(())
}

/// Accept loopback TCP connections until `stop_rx` signals shutdown.
async fn serve_loop(
    listener: TcpListener,
    state: Arc<BridgeState>,
    mut stop_rx: watch::Receiver<bool>,
) {
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _peer)) => {
                    if tasks.len() < 64 {
                        tasks.spawn(handle_connection(stream, state.clone()));
                    }
                }
                Err(_) => time::sleep(Duration::from_millis(50)).await,
            },
            Some(_) = tasks.join_next() => {}
            () = closed(&mut stop_rx) => break,
        }
    }
    drop(listener);
    tasks.shutdown().await;
}

/// Resolve when the bridge shutdown signal flips true (kept `Send` across `select!`).
async fn closed(stop_rx: &mut watch::Receiver<bool>) {
    let _ = stop_rx.wait_for(|done| *done).await;
}

/// Serve one HTTP/1 connection with tight header timeouts and buffer limits.
async fn handle_connection(stream: tokio::net::TcpStream, state: Arc<BridgeState>) {
    let _ = stream.set_nodelay(true);
    let service = service_fn(move |req| {
        let state = state.clone();
        async move { Ok::<_, Infallible>(route(state, req).await) }
    });
    let conn = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(10))
        .max_buf_size(16 * 1024)
        .serve_connection(TokioIo::new(stream), service);
    let _ = time::timeout(Duration::from_secs(120), conn).await;
}

// ---------------------------------------------------------------- routing

/// Route every incoming request behind strict DNS-rebinding `Host` checks.
async fn route(state: Arc<BridgeState>, req: Request<Incoming>) -> Response<HttpBody> {
    if !is_loopback_host(req.headers(), state.port) {
        return json_response(
            StatusCode::FORBIDDEN,
            &json!({ "error": "Invalid Host header." }),
            None,
        );
    }
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let origin = valid_origin(req.headers());

    if method == Method::OPTIONS && path.starts_with("/v1/") {
        return preflight_response(origin.as_deref());
    }
    if method == Method::GET && path == "/v1/hello" {
        return json_response(
            StatusCode::OK,
            &json!({
                "protocol": PROTOCOL,
                "version": VERSION,
                "agUi": true,
                "providers": SubscriptionProvider::ALL
                    .iter()
                    .map(|p| p.id())
                    .collect::<Vec<_>>(),
            }),
            origin.as_deref(),
        );
    }
    if method == Method::POST && path == "/v1/pair/start" {
        return handle_pair_start(state, origin, req).await;
    }
    if method == Method::POST && path == "/v1/pair/finish" {
        return handle_pair_finish(state, origin, req).await;
    }
    if method == Method::GET && path.starts_with("/pair/") {
        let pair_id = path.trim_start_matches("/pair/").to_owned();
        return handle_pair_page(state, &pair_id);
    }
    if method == Method::POST && path.starts_with("/pair/") && path.ends_with("/decide") {
        let pair_id = path
            .trim_start_matches("/pair/")
            .trim_end_matches("/decide")
            .to_owned();
        return handle_pair_decide(state, &pair_id, req).await;
    }

    // All remaining API endpoints require a valid Origin-bound bearer token.
    if path == "/v1/ag-ui" && method == Method::POST {
        return handle_ag_ui(state, origin, req).await;
    }
    if path == "/v1/keys" && method == Method::GET {
        return handle_keys_list(state, origin, req.headers());
    }
    if let Some(rest) = path.strip_prefix("/v1/keys/") {
        if method == Method::POST {
            if let Some((provider_id, action)) = rest.split_once('/') {
                return handle_key_action(state, origin, provider_id, action, req).await;
            }
            return handle_key_save(state, origin, rest, req).await;
        }
    }
    if path == "/v1/pair/revoke" && method == Method::POST {
        return handle_pair_revoke(state, origin, req.headers());
    }
    if path == "/v1/accounts" && method == Method::GET {
        return handle_accounts(state, origin, req.headers()).await;
    }
    if let Some(rest) = path.strip_prefix("/v1/accounts/") {
        if let Some((provider_id, action)) = rest.split_once('/') {
            if method == Method::POST {
                return handle_account_action(state, origin, provider_id, action, req).await;
            }
        }
    }
    json_response(
        StatusCode::NOT_FOUND,
        &json!({ "error": "Not found." }),
        origin.as_deref(),
    )
}

// ---------------------------------------------------------------- pairing handlers

/// Body accepted by `POST /v1/pair/start`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairStartBody {
    code_challenge: String,
    #[serde(default)]
    app_name: Option<String>,
}

/// Body accepted by `POST /v1/pair/finish`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairFinishBody {
    pair_id: String,
    code_verifier: String,
}

/// Create a pending PKCE + SAS pairing entry bound to the caller's exact `Origin`.
async fn handle_pair_start(
    state: Arc<BridgeState>,
    origin: Option<String>,
    req: Request<Incoming>,
) -> Response<HttpBody> {
    let Some(origin) = origin else {
        return json_response(
            StatusCode::FORBIDDEN,
            &json!({ "error": "A valid Origin header is required to pair." }),
            None,
        );
    };
    let Some(body) = read_json::<PairStartBody>(req, MAX_JSON_BODY).await else {
        return json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "Invalid pairing request." }),
            Some(&origin),
        );
    };
    if !is_valid_challenge(&body.code_challenge) {
        return json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "Invalid PKCE code challenge." }),
            Some(&origin),
        );
    }
    let Some(pair_id) = random_token(16) else {
        return json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &json!({ "error": "Random source unavailable." }),
            Some(&origin),
        );
    };
    let Some(csrf_nonce) = random_token(32) else {
        return json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &json!({ "error": "Random source unavailable." }),
            Some(&origin),
        );
    };
    let Some(sas_code) = random_sas() else {
        return json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &json!({ "error": "Random source unavailable." }),
            Some(&origin),
        );
    };
    let app_name = body
        .app_name
        .unwrap_or_else(|| "Roadie Web".into())
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect::<String>();
    {
        let mut inner = state.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.prune_expired();
        if inner.pending.len() >= MAX_PENDING {
            return json_response(
                StatusCode::TOO_MANY_REQUESTS,
                &json!({ "error": "Too many pending pairing requests. Try again shortly." }),
                Some(&origin),
            );
        }
        inner.pending.insert(
            pair_id.clone(),
            PendingPair {
                pair_id: pair_id.clone(),
                origin: origin.clone(),
                app_name,
                code_challenge: body.code_challenge,
                sas_code: sas_code.clone(),
                csrf_nonce,
                created_at: Instant::now(),
                decision: PairDecision::Waiting,
            },
        );
    }
    let approval_url = format!("http://127.0.0.1:{}/pair/{pair_id}", state.port);
    json_response(
        StatusCode::OK,
        &json!({
            "pairId": pair_id,
            "sasCode": sas_code,
            "approvalUrl": approval_url,
            "expiresInSecs": PAIR_TTL.as_secs(),
        }),
        Some(&origin),
    )
}

/// Render the zero-JS HTML approval card showing the requesting `Origin` and SAS code.
fn handle_pair_page(state: Arc<BridgeState>, pair_id: &str) -> Response<HttpBody> {
    let entry = {
        let mut inner = state.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.prune_expired();
        inner.pending.get(pair_id).map(|p| {
            (
                p.origin.clone(),
                p.app_name.clone(),
                p.sas_code.clone(),
                p.csrf_nonce.clone(),
                p.decision,
            )
        })
    };
    let Some((origin, app_name, sas_code, csrf_nonce, decision)) = entry else {
        return html_response(
            StatusCode::NOT_FOUND,
            "<h1>Pairing expired</h1><p>Go back to Roadie and start pairing again.</p>",
        );
    };
    if !matches!(decision, PairDecision::Waiting) {
        return html_response(
            StatusCode::OK,
            "<h1>Decision recorded</h1><p>You can close this tab and return to Roadie.</p>",
        );
    }
    let html = format!(
        "<h1>Approve browser access</h1>\
         <p class=\"lead\"><strong>{}</strong> wants to use your signed-in subscriptions through this computer.</p>\
         <div class=\"card\">\
           <div class=\"label\">Website</div>\
           <div class=\"origin\">{}</div>\
           <div class=\"label\">Matching code</div>\
           <div class=\"sas\">{}</div>\
         </div>\
         <p class=\"warn\">Only approve if the code above matches what you see in your Roadie tab.</p>\
         <form method=\"POST\" action=\"/pair/{}/decide\">\
           <input type=\"hidden\" name=\"csrf\" value=\"{}\">\
           <div class=\"buttons\">\
             <button class=\"primary\" type=\"submit\" name=\"decision\" value=\"always\">Approve &amp; remember</button>\
             <button type=\"submit\" name=\"decision\" value=\"session\">This session only</button>\
             <button class=\"danger\" type=\"submit\" name=\"decision\" value=\"deny\">Deny</button>\
           </div>\
         </form>",
        escape_html(&app_name),
        escape_html(&origin),
        escape_html(&sas_code),
        escape_html(pair_id),
        escape_html(&csrf_nonce),
    );
    html_response(StatusCode::OK, &html)
}

/// Process the approval card form POST after validating loopback origin and CSRF nonce.
async fn handle_pair_decide(
    state: Arc<BridgeState>,
    pair_id: &str,
    req: Request<Incoming>,
) -> Response<HttpBody> {
    if !is_same_loopback_origin(req.headers(), state.port) {
        return html_response(
            StatusCode::FORBIDDEN,
            "<h1>Request blocked</h1><p>Approval must be submitted from this approval page.</p>",
        );
    }
    let Some(bytes) = read_body_limited(req, MAX_FORM_BODY).await else {
        return html_response(
            StatusCode::BAD_REQUEST,
            "<h1>Invalid form</h1><p>Try opening the approval link again.</p>",
        );
    };
    let form = parse_form(&String::from_utf8_lossy(&bytes));
    let Some(csrf) = form.get("csrf") else {
        return html_response(StatusCode::FORBIDDEN, "<h1>Missing security token</h1>");
    };
    let decision = match form.get("decision").map(String::as_str) {
        Some("always") => PairDecision::Approved { remember: true },
        Some("session") => PairDecision::Approved { remember: false },
        Some("deny") => PairDecision::Denied,
        _ => return html_response(StatusCode::BAD_REQUEST, "<h1>Unknown action</h1>"),
    };
    let mut inner = state.inner.lock().unwrap_or_else(PoisonError::into_inner);
    inner.prune_expired();
    let Some(entry) = inner.pending.get_mut(pair_id) else {
        return html_response(
            StatusCode::NOT_FOUND,
            "<h1>Pairing expired</h1><p>Go back to Roadie and start pairing again.</p>",
        );
    };
    if !constant_time_eq(csrf.as_bytes(), entry.csrf_nonce.as_bytes()) {
        return html_response(StatusCode::FORBIDDEN, "<h1>Invalid security token</h1>");
    }
    entry.decision = decision;
    let body = match decision {
        PairDecision::Denied => {
            "<h1>Denied</h1><p>No access was granted. You can close this tab.</p>"
        }
        _ => "<h1>Approved</h1><p>You can close this tab and return to Roadie.</p>",
    };
    html_response(StatusCode::OK, body)
}

/// Complete PKCE pairing once approved, issuing a single-use origin-bound bearer token.
async fn handle_pair_finish(
    state: Arc<BridgeState>,
    origin: Option<String>,
    req: Request<Incoming>,
) -> Response<HttpBody> {
    let Some(origin) = origin else {
        return json_response(
            StatusCode::FORBIDDEN,
            &json!({ "error": "Origin header required." }),
            None,
        );
    };
    let Some(body) = read_json::<PairFinishBody>(req, MAX_JSON_BODY).await else {
        return json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "Invalid pairing completion payload." }),
            Some(&origin),
        );
    };
    if !is_valid_verifier(&body.code_verifier) {
        return json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "Invalid PKCE code verifier." }),
            Some(&origin),
        );
    }
    let expected_challenge = URL_SAFE_NO_PAD.encode(sha256(body.code_verifier.as_bytes()));
    let mut remembered_origin = None;
    let response = {
        let mut inner = state.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.prune_expired();
        let Some(entry) = inner.pending.get(&body.pair_id) else {
            return json_response(
                StatusCode::NOT_FOUND,
                &json!({ "error": "Pairing request expired or unknown." }),
                Some(&origin),
            );
        };
        if entry.origin != origin {
            return json_response(
                StatusCode::FORBIDDEN,
                &json!({ "error": "Origin mismatch." }),
                Some(&origin),
            );
        }
        if !constant_time_eq(
            expected_challenge.as_bytes(),
            entry.code_challenge.as_bytes(),
        ) {
            return json_response(
                StatusCode::FORBIDDEN,
                &json!({ "error": "PKCE verification failed." }),
                Some(&origin),
            );
        }
        match entry.decision {
            PairDecision::Waiting => {
                return json_response(
                    StatusCode::ACCEPTED,
                    &json!({ "status": "pending" }),
                    Some(&origin),
                );
            }
            PairDecision::Denied => {
                inner.pending.remove(&body.pair_id);
                return json_response(
                    StatusCode::FORBIDDEN,
                    &json!({ "status": "denied", "error": "Pairing was denied." }),
                    Some(&origin),
                );
            }
            PairDecision::Approved { remember } => {
                let consumed = inner.pending.remove(&body.pair_id).expect("checked above");
                let Some(raw_token) = random_token(32) else {
                    return json_response(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &json!({ "error": "Random source unavailable." }),
                        Some(&origin),
                    );
                };
                let ttl_secs = if remember {
                    REMEMBERED_TOKEN_TTL_SECS
                } else {
                    SESSION_TOKEN_TTL_SECS
                };
                let token_hash = sha256(raw_token.as_bytes());
                let key = URL_SAFE_NO_PAD.encode(token_hash);
                inner.tokens.insert(
                    key,
                    IssuedToken {
                        token_hash,
                        origin: consumed.origin.clone(),
                        app_name: consumed.app_name,
                        remember,
                        expires_at: Instant::now() + Duration::from_secs(ttl_secs),
                    },
                );
                if remember {
                    remembered_origin = Some(consumed.origin.clone());
                }
                json!({
                    "status": "approved",
                    "token": raw_token,
                    "origin": consumed.origin,
                    "remember": remember,
                    "expiresInSecs": ttl_secs,
                })
            }
        }
    };
    if let (Some(hook), Some(orig)) = (&state.on_pair, remembered_origin) {
        hook(&orig);
    }
    json_response(StatusCode::OK, &response, Some(&origin))
}

/// Revoke the caller origin's active bearer token.
fn handle_pair_revoke(
    state: Arc<BridgeState>,
    origin: Option<String>,
    headers: &HeaderMap,
) -> Response<HttpBody> {
    let origin = match authorize(&state, origin, headers, false) {
        Ok(origin) => origin,
        Err(resp) => return resp,
    };
    let mut inner = state.inner.lock().unwrap_or_else(PoisonError::into_inner);
    inner.tokens.retain(|_, t| t.origin != origin);
    drop(inner);
    if let Some(hook) = &state.on_revoke {
        hook(&origin);
    }
    json_response(
        StatusCode::OK,
        &json!({ "ok": true, "origin": origin }),
        Some(&origin),
    )
}

// ---------------------------------------------------------------- authenticated account handlers

/// Return sanitized account statuses and live sign-in flows to a paired origin.
async fn handle_accounts(
    state: Arc<BridgeState>,
    origin: Option<String>,
    headers: &HeaderMap,
) -> Response<HttpBody> {
    let origin = match authorize(&state, origin, headers, false) {
        Ok(origin) => origin,
        Err(resp) => return resp,
    };
    let providers: Vec<AccountStatus> =
        signin::check_all_statuses(state.tools_dir.as_deref(), state.overrides.as_ref())
            .await
            .into_iter()
            .map(|status| status.to_public())
            .collect();
    let flows: Vec<SignInFlow> = state.manager.all_flows();
    json_response(
        StatusCode::OK,
        &json!({
            "protocol": PROTOCOL,
            "providers": providers,
            "flows": flows,
        }),
        Some(&origin),
    )
}

/// Optional body for `POST /v1/accounts/:provider/signin`.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct SignInBody {
    #[serde(default)]
    open_browser: bool,
}

/// Body for `POST /v1/accounts/:provider/design`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DesignBody {
    ask: Ask,
    #[serde(default)]
    model: Option<String>,
}

/// Dispatch sign-in, cancel, sign-out, test, and design requests for a single provider.
async fn handle_account_action(
    state: Arc<BridgeState>,
    origin: Option<String>,
    provider_id: &str,
    action: &str,
    req: Request<Incoming>,
) -> Response<HttpBody> {
    let is_design = action == "design";
    let origin = match authorize(&state, origin, req.headers(), is_design) {
        Ok(origin) => origin,
        Err(resp) => return resp,
    };
    let Some(provider) = SubscriptionProvider::from_id(provider_id) else {
        return json_response(
            StatusCode::NOT_FOUND,
            &json!({ "error": "Unknown provider." }),
            Some(&origin),
        );
    };
    match action {
        "signin" => {
            let body = read_json::<SignInBody>(req, MAX_JSON_BODY)
                .await
                .unwrap_or_default();
            let flow = state.manager.start(provider, body.open_browser);
            json_response(StatusCode::OK, &flow, Some(&origin))
        }
        "cancel" => {
            let flow = state.manager.cancel(provider);
            json_response(StatusCode::OK, &flow, Some(&origin))
        }
        "signout" => match signin::sign_out(
            provider,
            state.tools_dir.as_deref(),
            state.overrides.as_ref(),
        )
        .await
        {
            Ok(message) => json_response(
                StatusCode::OK,
                &json!({ "ok": true, "message": message }),
                Some(&origin),
            ),
            Err(message) => json_response(
                StatusCode::BAD_REQUEST,
                &json!({ "ok": false, "message": message }),
                Some(&origin),
            ),
        },
        "test" => {
            let status = signin::check_status(
                provider,
                state.tools_dir.as_deref(),
                state.overrides.as_ref(),
            )
            .await
            .to_public();
            let message = status
                .detail
                .clone()
                .unwrap_or_else(|| "Checked account status.".into());
            json_response(
                StatusCode::OK,
                &json!({
                    "ok": status.installed && status.signed_in,
                    "message": message,
                    "status": status,
                }),
                Some(&origin),
            )
        }
        "design" => {
            let Some(body) = read_json::<DesignBody>(req, MAX_JSON_BODY).await else {
                return json_response(
                    StatusCode::BAD_REQUEST,
                    &json!({ "error": "Invalid sound-design request." }),
                    Some(&origin),
                );
            };
            let choice = SubscriptionChoice {
                provider,
                model: body.model.unwrap_or_default(),
            };
            match signin::design_with_subscription(
                &choice,
                &body.ask,
                state.tools_dir.as_deref(),
                state.overrides.as_ref(),
            )
            .await
            {
                Ok(reply) => {
                    json_response(StatusCode::OK, &json!({ "reply": reply }), Some(&origin))
                }
                Err(problem) => json_response(
                    StatusCode::BAD_GATEWAY,
                    &json!({ "problem": problem }),
                    Some(&origin),
                ),
            }
        }
        _ => json_response(
            StatusCode::NOT_FOUND,
            &json!({ "error": "Unknown account action." }),
            Some(&origin),
        ),
    }
}

// ---------------------------------------------------------------- security & HTTP helpers

/// Minimal `futures_util::Stream` adapter over a Tokio mpsc channel for SSE streaming.
struct SseStream(mpsc::Receiver<Result<Frame<Bytes>, Infallible>>);

impl Stream for SseStream {
    type Item = Result<Frame<Bytes>, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

/// Return current Unix epoch milliseconds for AG-UI event timestamps.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Map a wire provider name to a KeyRing-backed API `Provider`.
fn parse_key_provider(raw: &str) -> Option<Provider> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "claude" | "anthropic" => Some(Provider::Claude),
        "openai" | "gpt" | "chatgpt" => Some(Provider::OpenAi),
        "gemini" | "google" => Some(Provider::Gemini),
        "openrouter" => Some(Provider::OpenRouter),
        _ => None,
    }
}

/// Supported API-key vault providers exposed by `/v1/keys`.
const KEY_PROVIDERS: [Provider; 4] = [
    Provider::Claude,
    Provider::OpenAi,
    Provider::Gemini,
    Provider::OpenRouter,
];

/// Return boolean Keychain presence for each supported API provider (never returns secret material).
fn handle_keys_list(
    state: Arc<BridgeState>,
    origin: Option<String>,
    headers: &HeaderMap,
) -> Response<HttpBody> {
    let origin = match authorize(&state, origin, headers, false) {
        Ok(origin) => origin,
        Err(resp) => return resp,
    };
    let providers: Vec<Value> = KEY_PROVIDERS
        .iter()
        .map(|&p| {
            let name = key_name(p);
            json!({
                "id": serde_json::to_value(p).unwrap_or(Value::Null),
                "name": name,
                "stored": state.keys.has(name),
            })
        })
        .collect();
    json_response(
        StatusCode::OK,
        &json!({ "store": KEEPS_KEYS, "providers": providers }),
        Some(&origin),
    )
}

/// Body accepted by `POST /v1/keys/:provider`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveKeyBody {
    key: String,
    #[serde(default)]
    verify: bool,
}

/// Validate and store an API key inside the OS Keychain, optionally verifying auth live.
async fn handle_key_save(
    state: Arc<BridgeState>,
    origin: Option<String>,
    provider_id: &str,
    req: Request<Incoming>,
) -> Response<HttpBody> {
    let origin = match authorize(&state, origin, req.headers(), false) {
        Ok(origin) => origin,
        Err(resp) => return resp,
    };
    let Some(provider) = parse_key_provider(provider_id) else {
        return json_response(
            StatusCode::NOT_FOUND,
            &json!({ "error": "Unknown API provider." }),
            Some(&origin),
        );
    };
    let Some(body) = read_json::<SaveKeyBody>(req, MAX_FORM_BODY).await else {
        return json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "Invalid key payload." }),
            Some(&origin),
        );
    };
    let key = match Key::from_pasted(&body.key) {
        Ok(key) => key,
        Err(msg) => {
            return json_response(
                StatusCode::BAD_REQUEST,
                &json!({ "ok": false, "error": msg }),
                Some(&origin),
            );
        }
    };
    let name = key_name(provider);
    if let Err(err) = state.keys.save(name, &key) {
        return json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &json!({ "ok": false, "error": err }),
            Some(&origin),
        );
    }
    let (verified, say) = if body.verify {
        let line = Line {
            service: Service::of(provider),
            keys: state.keys.clone(),
            sign_in: false,
        };
        match llm::test_line(&line).await {
            Ok(msg) => (Some(true), msg),
            Err(prob) => (Some(false), prob.say),
        }
    } else {
        (None, format!("Saved {name} key in {}.", KEEPS_KEYS))
    };
    json_response(
        StatusCode::OK,
        &json!({
            "ok": verified.unwrap_or(true),
            "provider": provider_id,
            "stored": true,
            "verified": verified,
            "say": say,
        }),
        Some(&origin),
    )
}

/// Test or delete a Keychain-backed API key without revealing it.
async fn handle_key_action(
    state: Arc<BridgeState>,
    origin: Option<String>,
    provider_id: &str,
    action: &str,
    req: Request<Incoming>,
) -> Response<HttpBody> {
    let origin = match authorize(&state, origin, req.headers(), false) {
        Ok(origin) => origin,
        Err(resp) => return resp,
    };
    let Some(provider) = parse_key_provider(provider_id) else {
        return json_response(
            StatusCode::NOT_FOUND,
            &json!({ "error": "Unknown API provider." }),
            Some(&origin),
        );
    };
    let name = key_name(provider);
    match action {
        "test" => {
            let line = Line {
                service: Service::of(provider),
                keys: state.keys.clone(),
                sign_in: false,
            };
            match llm::test_line(&line).await {
                Ok(say) => json_response(
                    StatusCode::OK,
                    &json!({ "ok": true, "provider": provider_id, "verified": true, "say": say }),
                    Some(&origin),
                ),
                Err(prob) => json_response(
                    StatusCode::OK,
                    &json!({ "ok": false, "provider": provider_id, "verified": false, "say": prob.say }),
                    Some(&origin),
                ),
            }
        }
        "forget" => match state.keys.forget(name) {
            Ok(()) => json_response(
                StatusCode::OK,
                &json!({ "ok": true, "provider": provider_id, "stored": false }),
                Some(&origin),
            ),
            Err(err) => json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "ok": false, "error": err }),
                Some(&origin),
            ),
        },
        _ => json_response(
            StatusCode::NOT_FOUND,
            &json!({ "error": "Unknown key action." }),
            Some(&origin),
        ),
    }
}

/// Execution backend selected for an AG-UI SSE run (subscription CLI or Keychain-backed API key).
enum AgUiTarget {
    Subscription(SubscriptionChoice),
    ApiKey(Service),
}

/// Stream a real AG-UI SSE run (`RUN_STARTED`, `STATE_SNAPSHOT`, `STATE_DELTA`, `CUSTOM` cards, `RUN_FINISHED`).
async fn handle_ag_ui(
    state: Arc<BridgeState>,
    origin: Option<String>,
    req: Request<Incoming>,
) -> Response<HttpBody> {
    let origin = match authorize(&state, origin, req.headers(), true) {
        Ok(origin) => origin,
        Err(resp) => return resp,
    };
    let Some(input) = read_json::<AgUiRunInput>(req, MAX_JSON_BODY).await else {
        return json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "Invalid AG-UI run input." }),
            Some(&origin),
        );
    };
    let Some((target, ask)) = resolve_ag_ui_input(&input) else {
        return json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "Provide a provider and a wish (or forwardedProps.ask)." }),
            Some(&origin),
        );
    };
    let thread_id = if input.thread_id.is_empty() {
        random_token(8).unwrap_or_else(|| "thread".into())
    } else {
        input.thread_id
    };
    let run_id = if input.run_id.is_empty() {
        random_token(8).unwrap_or_else(|| "run".into())
    } else {
        input.run_id
    };
    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, Infallible>>(32);
    tokio::spawn(run_ag_ui_stream(state, target, ask, thread_id, run_id, tx));
    let body = StreamBody::new(SseStream(rx)).boxed();
    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
        .body(body)
        .unwrap();
    add_api_headers(resp.headers_mut(), Some(&origin));
    resp
}

/// Extract target backend (subscription CLI or Keychain API key) and `Ask` from an AG-UI payload.
fn resolve_ag_ui_input(input: &AgUiRunInput) -> Option<(AgUiTarget, Ask)> {
    let props = &input.forwarded_props;
    let ask = if let Some(raw_ask) = props.get("ask") {
        serde_json::from_value::<Ask>(raw_ask.clone()).ok()?
    } else {
        let wish = input
            .messages
            .iter()
            .rev()
            .find(|m| m.role == "user" || m.role.is_empty())
            .map(|m| m.content.trim().to_owned())
            .filter(|s| !s.is_empty())?;
        let current = input
            .state
            .get("currentPatch")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_else(|| rh_dsp::factory_patches()[0].clone());
        let ideas = props
            .get("ideas")
            .and_then(Value::as_u64)
            .map(|n| n.clamp(1, 3) as u8)
            .unwrap_or(3);
        Ask {
            wish,
            current,
            turns: Vec::new(),
            ideas,
        }
    };
    if props.get("mode").and_then(Value::as_str) == Some("apiKey") {
        let provider = props
            .get("provider")
            .and_then(Value::as_str)
            .and_then(parse_key_provider)?;
        let mut service = Service::of(provider);
        if let Some(model) = props
            .get("model")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            service.model = model.to_owned();
        }
        return Some((AgUiTarget::ApiKey(service), ask));
    }
    let provider = props
        .get("provider")
        .and_then(Value::as_str)
        .and_then(SubscriptionProvider::from_id)
        .unwrap_or(SubscriptionProvider::Claude);
    let model = props
        .get("model")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| provider.default_model().to_owned());
    Some((
        AgUiTarget::Subscription(SubscriptionChoice { provider, model }),
        ask,
    ))
}

/// Execute either a subscription CLI or Keychain-backed API key call and stream AG-UI events.
async fn run_ag_ui_stream(
    state: Arc<BridgeState>,
    target: AgUiTarget,
    ask: Ask,
    thread_id: String,
    run_id: String,
    tx: mpsc::Sender<Result<Frame<Bytes>, Infallible>>,
) {
    let send = |event: AgUiEvent| {
        let tx = tx.clone();
        async move {
            let chunk = Bytes::from(agui::encode_sse(&event));
            tx.send(Ok(Frame::data(chunk))).await.is_ok()
        }
    };
    let before_snap = cards::rig_snapshot(&ask.current, None);
    let _ = send(AgUiEvent::RunStarted {
        thread_id: thread_id.clone(),
        run_id: run_id.clone(),
        timestamp: now_ms(),
    })
    .await;
    let _ = send(AgUiEvent::StateSnapshot {
        snapshot: before_snap.clone(),
    })
    .await;
    let step_name = match &target {
        AgUiTarget::Subscription(_) => "invoke_subscription",
        AgUiTarget::ApiKey(_) => "invoke_keychain_api",
    };
    let _ = send(AgUiEvent::StepStarted {
        step_name: step_name.into(),
        timestamp: now_ms(),
    })
    .await;
    let outcome: Result<Reply, _> = match target {
        AgUiTarget::Subscription(choice) => {
            signin::design_with_subscription(
                &choice,
                &ask,
                state.tools_dir.as_deref(),
                state.overrides.as_ref(),
            )
            .await
        }
        AgUiTarget::ApiKey(service) => {
            let line = Line {
                service,
                keys: state.keys.clone(),
                sign_in: false,
            };
            llm::design_line(&line, ask.clone()).await
        }
    };
    let _ = send(AgUiEvent::StepFinished {
        step_name: step_name.into(),
        timestamp: now_ms(),
    })
    .await;
    match outcome {
        Ok(reply) => {
            let _ = send(AgUiEvent::StepStarted {
                step_name: "render_cards".into(),
                timestamp: now_ms(),
            })
            .await;
            let message_id = format!("msg-{run_id}");
            let _ = send(AgUiEvent::TextMessageStart {
                message_id: message_id.clone(),
                role: "assistant".into(),
                timestamp: now_ms(),
            })
            .await;
            let _ = send(AgUiEvent::TextMessageContent {
                message_id: message_id.clone(),
                delta: reply.say.clone(),
            })
            .await;
            let _ = send(AgUiEvent::TextMessageEnd { message_id }).await;

            let primary = &reply.sounds[0];
            let after_snap = cards::rig_snapshot(primary, None);
            let delta = agui::diff_rig_state(&before_snap, &after_snap);
            if !delta.is_empty() {
                let _ = send(AgUiEvent::StateDelta { delta }).await;
            }
            let _ = send(AgUiEvent::StateSnapshot {
                snapshot: after_snap,
            })
            .await;

            // Emit generative Amp, active Pedal, and full Rig cards as AG-UI CUSTOM events.
            let mut emitted = Vec::new();
            let amp_card = cards::build_card(CardKind::Amp, primary, None, None);
            let amp_json = serde_json::to_value(&amp_card).unwrap_or(Value::Null);
            let _ = send(agui::card_event(amp_json.clone())).await;
            emitted.push(amp_json);

            for pedal in &amp_card.pedals {
                if pedal.active && pedal.slot != PedalSlot::Gate {
                    let pedal_card =
                        cards::build_card(CardKind::Pedal, primary, None, Some(pedal.slot));
                    let pedal_json = serde_json::to_value(&pedal_card).unwrap_or(Value::Null);
                    let _ = send(agui::card_event(pedal_json.clone())).await;
                    emitted.push(pedal_json);
                }
            }
            let rig_card = cards::build_card(CardKind::Rig, primary, None, None);
            let rig_json = serde_json::to_value(&rig_card).unwrap_or(Value::Null);
            let _ = send(agui::card_event(rig_json.clone())).await;
            emitted.push(rig_json);

            let _ = send(AgUiEvent::StepFinished {
                step_name: "render_cards".into(),
                timestamp: now_ms(),
            })
            .await;
            let reply_json = serde_json::to_value(&reply).unwrap_or(Value::Null);
            let _ = send(agui::run_finished(&thread_id, &run_id, reply_json, emitted)).await;
        }
        Err(problem) => {
            let code = serde_json::to_value(problem.kind)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned));
            let _ = send(AgUiEvent::RunError {
                message: problem.say,
                code,
            })
            .await;
        }
    }
}

/// Enforce exact `Origin` binding, constant-time bearer verification, and per-origin rate limits.
fn authorize(
    state: &BridgeState,
    origin: Option<String>,
    headers: &HeaderMap,
    is_design: bool,
) -> Result<String, Response<HttpBody>> {
    let Some(origin) = origin else {
        return Err(json_response(
            StatusCode::FORBIDDEN,
            &json!({ "error": "A valid Origin header is required." }),
            None,
        ));
    };
    let Some(auth) = single_header(headers, header::AUTHORIZATION) else {
        return Err(json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "Pairing token required." }),
            Some(&origin),
        ));
    };
    let Some(token) = auth
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err(json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "Malformed Authorization header." }),
            Some(&origin),
        ));
    };
    let digest = sha256(token.as_bytes());
    let key = URL_SAFE_NO_PAD.encode(digest);
    let mut inner = state.inner.lock().unwrap_or_else(PoisonError::into_inner);
    inner.prune_expired();
    let Some(record) = inner.tokens.get(&key) else {
        return Err(json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "Pairing token expired or revoked." }),
            Some(&origin),
        ));
    };
    if !constant_time_eq(&digest, &record.token_hash) {
        return Err(json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "Pairing token invalid." }),
            Some(&origin),
        ));
    }
    if record.origin != origin {
        return Err(json_response(
            StatusCode::FORBIDDEN,
            &json!({ "error": "Token is bound to a different website origin." }),
            Some(&origin),
        ));
    }
    if !inner.allow(&origin, is_design) {
        return Err(json_response(
            StatusCode::TOO_MANY_REQUESTS,
            &json!({ "error": "Rate limit reached. Wait a moment and try again." }),
            Some(&origin),
        ));
    }
    Ok(origin)
}

/// Reject DNS-rebinding attempts by allowing only exact loopback `Host` headers.
fn is_loopback_host(headers: &HeaderMap, port: u16) -> bool {
    let Some(host) = single_header(headers, header::HOST) else {
        return false;
    };
    host.eq_ignore_ascii_case(&format!("127.0.0.1:{port}"))
        || host.eq_ignore_ascii_case(&format!("localhost:{port}"))
}

/// Ensure the approval form POST comes from this loopback approval page itself.
fn is_same_loopback_origin(headers: &HeaderMap, port: u16) -> bool {
    if let Some(origin) = single_header(headers, header::ORIGIN) {
        return origin.eq_ignore_ascii_case(&format!("http://127.0.0.1:{port}"))
            || origin.eq_ignore_ascii_case(&format!("http://localhost:{port}"));
    }
    let fetch_site = headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    !fetch_site.eq_ignore_ascii_case("cross-site")
}

/// Extract and validate an exact `http://` or `https://` origin header.
fn valid_origin(headers: &HeaderMap) -> Option<String> {
    let raw = single_header(headers, header::ORIGIN)?.trim();
    if raw.is_empty() || raw == "null" || raw == "*" {
        return None;
    }
    let after = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))?;
    if after.is_empty()
        || after.contains('/')
        || after.contains('?')
        || after.contains('#')
        || after.contains('@')
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    Some(raw.to_owned())
}

/// Return a header value only if it appears exactly once and is valid UTF-8.
fn single_header(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    let mut all = headers.get_all(name).iter();
    let first = all.next()?.to_str().ok()?;
    all.next().is_none().then_some(first)
}

/// Validate a base64url-encoded SHA-256 PKCE code challenge (43–64 unpadded chars).
fn is_valid_challenge(challenge: &str) -> bool {
    (43..=64).contains(&challenge.len())
        && challenge
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && URL_SAFE_NO_PAD
            .decode(challenge)
            .is_ok_and(|b| b.len() == 32)
}

/// Validate an RFC 7636 PKCE code verifier (43–128 unreserved chars).
fn is_valid_verifier(verifier: &str) -> bool {
    (43..=128).contains(&verifier.len())
        && verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// Compare two byte slices in constant time with respect to their contents.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Generate a cryptographically random base64url token.
fn random_token(byte_len: usize) -> Option<String> {
    let mut buf = vec![0u8; byte_len];
    getrandom::fill(&mut buf).ok()?;
    Some(URL_SAFE_NO_PAD.encode(buf))
}

/// Generate a 6-character unambiguous human verification code (`XXX-XXX`).
fn random_sas() -> Option<String> {
    let mut buf = [0u8; 6];
    getrandom::fill(&mut buf).ok()?;
    let pick = |b: u8| SAS_ALPHABET[usize::from(b) % SAS_ALPHABET.len()] as char;
    Some(format!(
        "{}{}{}-{}{}{}",
        pick(buf[0]),
        pick(buf[1]),
        pick(buf[2]),
        pick(buf[3]),
        pick(buf[4]),
        pick(buf[5]),
    ))
}

/// Read an HTTP request body strictly bounded to `limit` bytes.
async fn read_body_limited(req: Request<Incoming>, limit: usize) -> Option<Bytes> {
    Limited::new(req.into_body(), limit)
        .collect()
        .await
        .ok()
        .map(|c| c.to_bytes())
}

/// Read and deserialize a bounded JSON request body.
async fn read_json<T: serde::de::DeserializeOwned>(
    req: Request<Incoming>,
    limit: usize,
) -> Option<T> {
    let bytes = read_body_limited(req, limit).await?;
    serde_json::from_slice(&bytes).ok()
}

/// Parse an `application/x-www-form-urlencoded` body into key-value pairs.
fn parse_form(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

/// Decode percent-encoded form fields safely (handles `+` as space).
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Escape untrusted text strictly before interpolating it into HTML.
fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Attach standard non-caching security headers and optional exact-origin CORS echo.
fn add_api_headers(headers: &mut HeaderMap, origin: Option<&str>) {
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if let Some(origin) = origin {
        if let Ok(value) = HeaderValue::from_str(origin) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
            headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        }
    }
}

/// Build a JSON HTTP response with security and exact-origin CORS headers.
fn json_response<T: Serialize>(
    status: StatusCode,
    payload: &T,
    origin: Option<&str>,
) -> Response<HttpBody> {
    let body = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
    let mut resp = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .body(Full::new(Bytes::from(body)).boxed())
        .unwrap();
    add_api_headers(resp.headers_mut(), origin);
    resp
}

/// Answer CORS preflight checks echoing only a validated exact requesting origin.
fn preflight_response(origin: Option<&str>) -> Response<HttpBody> {
    let mut resp = Response::builder()
        .status(StatusCode::NO_CONTENT)
        .body(Full::new(Bytes::new()).boxed())
        .unwrap();
    let headers = resp.headers_mut();
    add_api_headers(headers, origin);
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Authorization, Content-Type"),
    );
    headers.insert(
        header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("600"),
    );
    resp
}

/// Render a zero-JS, frame-denied Roadie-styled HTML approval or confirmation page.
fn html_response(status: StatusCode, inner_html: &str) -> Response<HttpBody> {
    let page = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Roadie Sign-In Bridge</title>\
         <style>\
         body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;\
         background:#141312;color:#f3ede4;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;padding:24px}}\
         main{{max-width:460px;width:100%;background:#1e1c1a;border:1px solid #39342f;border-radius:16px;padding:28px}}\
         h1{{margin:0 0 10px;font-size:22px;letter-spacing:-0.01em}}\
         p{{margin:0 0 16px;color:#c9bfb2;line-height:1.5;font-size:15px}}\
         .card{{background:#141312;border:1px solid #39342f;border-radius:12px;padding:16px;margin:18px 0}}\
         .label{{font-size:12px;text-transform:uppercase;letter-spacing:0.08em;color:#9a8f80;margin-bottom:4px}}\
         .origin{{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:14px;color:#f3ede4;margin-bottom:14px;word-break:break-all}}\
         .sas{{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:30px;font-weight:700;letter-spacing:0.12em;color:#e5a95e}}\
         .warn{{font-size:13px;color:#e5a95e}}\
         .buttons{{display:flex;flex-direction:column;gap:10px;margin-top:20px}}\
         button{{min-height:48px;border-radius:10px;border:1px solid #4d463e;background:#2b2723;color:#f3ede4;font-size:15px;font-weight:600;cursor:pointer}}\
         button.primary{{background:#e5a95e;border-color:#e5a95e;color:#141312}}\
         button.danger{{background:transparent;color:#e4887a;border-color:#683d37}}\
         </style></head><body><main>{inner_html}</main></body></html>"
    );
    let mut resp = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        )
        .header(header::X_FRAME_OPTIONS, "DENY")
        .body(Full::new(Bytes::from(page)).boxed())
        .unwrap();
    add_api_headers(resp.headers_mut(), None);
    resp
}

// ---------------------------------------------------------------- integration tests

#[cfg(test)]
mod tests {
    use super::*;

    fn test_client() -> reqwest::Client {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
    }

    async fn post_json(
        client: &reqwest::Client,
        url: &str,
        origin: &str,
        bearer: Option<&str>,
        payload: &Value,
    ) -> reqwest::Response {
        let mut req = client
            .post(url)
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(serde_json::to_string(payload).unwrap());
        if let Some(token) = bearer {
            req = req.header("Authorization", format!("Bearer {token}"));
        }
        req.send().await.unwrap()
    }

    fn pkce_pair(verifier: &str) -> String {
        URL_SAFE_NO_PAD.encode(sha256(verifier.as_bytes()))
    }

    fn extract_hidden_csrf(html: &str) -> String {
        let marker = "name=\"csrf\" value=\"";
        let start = html.find(marker).expect("csrf input present") + marker.len();
        let end = html[start..].find('"').expect("closing quote");
        html[start..start + end].to_owned()
    }

    #[tokio::test]
    async fn hello_never_leaks_auth_and_rejects_dns_rebinding() {
        let handle = start_bridge(BridgeConfig::default()).await.unwrap();
        let client = test_client();
        let url = format!("{}/v1/hello", handle.address());

        let rebind = client
            .get(&url)
            .header("Host", "evil.example.com:47621")
            .send()
            .await
            .unwrap();
        assert_eq!(rebind.status(), StatusCode::FORBIDDEN);

        let hello = client
            .get(&url)
            .header("Origin", "https://roadie.example")
            .send()
            .await
            .unwrap();
        assert_eq!(hello.status(), StatusCode::OK);
        let text = hello.text().await.unwrap();
        assert!(text.contains(PROTOCOL));
        assert!(!text.contains("signedIn"));
        assert!(!text.contains("binaryPath"));
        handle.stop();
    }

    #[tokio::test]
    async fn pkce_sas_csrf_origin_binding_and_revocation_flow() {
        let handle = start_bridge(BridgeConfig::default()).await.unwrap();
        let client = test_client();
        let base = handle.address();
        let origin = "https://roadie.example";
        let verifier = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH";
        let challenge = pkce_pair(verifier);

        // Unpaired request must be rejected with 401.
        let unauth = client
            .get(format!("{base}/v1/accounts"))
            .header("Origin", origin)
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // Start pairing.
        let start_resp = post_json(
            &client,
            &format!("{base}/v1/pair/start"),
            origin,
            None,
            &json!({ "codeChallenge": challenge, "appName": "Roadie Test" }),
        )
        .await;
        assert_eq!(start_resp.status(), StatusCode::OK);
        let started: Value = serde_json::from_str(&start_resp.text().await.unwrap()).unwrap();
        let pair_id = started["pairId"].as_str().unwrap();
        let approval_url = started["approvalUrl"].as_str().unwrap();
        let sas = started["sasCode"].as_str().unwrap();
        assert_eq!(sas.len(), 7);

        // Approval HTML page displays origin and matching SAS without JS.
        let page_resp = client.get(approval_url).send().await.unwrap();
        assert_eq!(page_resp.status(), StatusCode::OK);
        assert_eq!(page_resp.headers().get("x-frame-options").unwrap(), "DENY");
        let html = page_resp.text().await.unwrap();
        assert!(html.contains(origin));
        assert!(html.contains(sas));
        let csrf = extract_hidden_csrf(&html);

        // Missing or wrong CSRF nonce fails with 403.
        let bad_csrf = client
            .post(format!("{approval_url}/decide"))
            .header("Origin", &base)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body("csrf=wrong&decision=always")
            .send()
            .await
            .unwrap();
        assert_eq!(bad_csrf.status(), StatusCode::FORBIDDEN);

        // Legitimate CSRF approval succeeds.
        let ok_decide = client
            .post(format!("{approval_url}/decide"))
            .header("Origin", &base)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(format!("csrf={csrf}&decision=always"))
            .send()
            .await
            .unwrap();
        assert_eq!(ok_decide.status(), StatusCode::OK);

        // Wrong PKCE verifier fails with 403.
        let wrong_pkce = post_json(
            &client,
            &format!("{base}/v1/pair/finish"),
            origin,
            None,
            &json!({
                "pairId": pair_id,
                "codeVerifier": "ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ"
            }),
        )
        .await;
        assert_eq!(wrong_pkce.status(), StatusCode::FORBIDDEN);

        // Correct PKCE verifier mints an origin-bound token.
        let finish_ok = post_json(
            &client,
            &format!("{base}/v1/pair/finish"),
            origin,
            None,
            &json!({ "pairId": pair_id, "codeVerifier": verifier }),
        )
        .await;
        assert_eq!(finish_ok.status(), StatusCode::OK);
        let finished: Value = serde_json::from_str(&finish_ok.text().await.unwrap()).unwrap();
        let token = finished["token"].as_str().unwrap();

        // Cross-origin replay with stolen token is rejected with 403.
        let replay = client
            .get(format!("{base}/v1/accounts"))
            .header("Origin", "https://attacker.example")
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(replay.status(), StatusCode::FORBIDDEN);

        // Authorized origin gets sanitized account status list.
        let accounts = client
            .get(format!("{base}/v1/accounts"))
            .header("Origin", origin)
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(accounts.status(), StatusCode::OK);
        let body = accounts.text().await.unwrap();
        assert!(body.contains("antigravity"));
        assert!(!body.contains("binaryPath"));

        // Single-use pairing cannot be finished a second time.
        let reused = post_json(
            &client,
            &format!("{base}/v1/pair/finish"),
            origin,
            None,
            &json!({ "pairId": pair_id, "codeVerifier": verifier }),
        )
        .await;
        assert_eq!(reused.status(), StatusCode::NOT_FOUND);

        // Revocation invalidates the token immediately.
        let revoked = client
            .post(format!("{base}/v1/pair/revoke"))
            .header("Origin", origin)
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(revoked.status(), StatusCode::OK);

        let after_revoke = client
            .get(format!("{base}/v1/accounts"))
            .header("Origin", origin)
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(after_revoke.status(), StatusCode::UNAUTHORIZED);

        handle.stop();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn ag_ui_route_streams_lifecycle_delta_and_generative_cards() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::TempDir::new().unwrap();
        let reply_json = r#"{"say":"Warm British crunch.","sounds":[{"name":"Amber Plexi","blurb":"Classic crunchy stack.","category":"guitar","layers":[{"voice":{"type":"plucked","material":"steel","pickup":"humbuckerBridge","pickPosition":40,"body":60,"attack":40,"decaySecs":5},"level":100,"transpose":0,"pan":0}],"dirt":{"kind":"overdrive","amount":45,"tone":55},"shape":{"amp":"plexi","ampMod":"hotRod","comp":"optical","echoKind":"tape","spaceKind":"studio","gate":0,"preEcho":false,"cab":"cab4x12Green","mic":"dynamic57","low":0,"mid":15,"midHz":900,"high":10,"squash":15,"room":30,"width":50},"motion":"none","macros":{"tone":55,"drive":60,"motion":0,"space":25,"echo":0,"sustain":60},"bypass":[],"play":{"mono":false,"glideMs":0,"velocityCurve":0.75,"expression":0}}]}"#;
        let mock = dir.path().join("claude");
        std::fs::write(
            &mock,
            format!("#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{{\"structured_output\":{reply_json}}}'\n"),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&mock).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&mock, perms).unwrap();

        let overrides = BinaryOverrides::default().with(SubscriptionProvider::Claude, mock);
        let handle = start_bridge(BridgeConfig {
            overrides: Some(overrides),
            ..BridgeConfig::default()
        })
        .await
        .unwrap();
        let client = test_client();
        let base = handle.address();
        let origin = "https://roadie.example";
        let verifier = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH";
        let challenge = pkce_pair(verifier);

        let started: Value = serde_json::from_str(
            &post_json(
                &client,
                &format!("{base}/v1/pair/start"),
                origin,
                None,
                &json!({ "codeChallenge": challenge }),
            )
            .await
            .text()
            .await
            .unwrap(),
        )
        .unwrap();
        let pair_id = started["pairId"].as_str().unwrap();
        assert!(handle.approve_pending(pair_id, false));
        let finished: Value = serde_json::from_str(
            &post_json(
                &client,
                &format!("{base}/v1/pair/finish"),
                origin,
                None,
                &json!({ "pairId": pair_id, "codeVerifier": verifier }),
            )
            .await
            .text()
            .await
            .unwrap(),
        )
        .unwrap();
        let token = finished["token"].as_str().unwrap();

        let sse_resp = post_json(
            &client,
            &format!("{base}/v1/ag-ui"),
            origin,
            Some(token),
            &json!({
                "threadId": "t-1",
                "runId": "r-1",
                "messages": [{ "id": "u-1", "role": "user", "content": "crunchy plexi overdrive" }],
                "forwardedProps": { "provider": "claude", "model": "sonnet" }
            }),
        )
        .await;
        assert_eq!(sse_resp.status(), StatusCode::OK);
        assert!(sse_resp
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("text/event-stream"));
        let stream = sse_resp.text().await.unwrap();
        for expected in [
            "\"type\":\"RUN_STARTED\"",
            "\"type\":\"STATE_SNAPSHOT\"",
            "\"type\":\"TEXT_MESSAGE_CONTENT\"",
            "\"type\":\"STATE_DELTA\"",
            "\"name\":\"roadie.ui.card\"",
            "\"kind\":\"amp\"",
            "\"kind\":\"pedal\"",
            "\"kind\":\"rig\"",
            "\"type\":\"RUN_FINISHED\"",
        ] {
            assert!(stream.contains(expected), "missing {expected} in {stream}");
        }
        assert!(stream.contains("RUN_FINISHED"));
        handle.stop();
    }

    #[tokio::test]
    async fn keychain_vault_routes_never_leak_secrets_and_require_pairing() {
        let ring = KeyRing::named("Roadie test bridge vault");
        let handle = start_bridge(BridgeConfig {
            keys: Some(ring.clone()),
            ..BridgeConfig::default()
        })
        .await
        .unwrap();
        let client = test_client();
        let base = handle.address();
        let origin = "https://roadie.example";

        // Unauthenticated vault read must fail with 401.
        let unauth = client
            .get(format!("{base}/v1/keys"))
            .header("Origin", origin)
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // Pair cleanly.
        let verifier = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH";
        let challenge = pkce_pair(verifier);
        let started: Value = serde_json::from_str(
            &post_json(
                &client,
                &format!("{base}/v1/pair/start"),
                origin,
                None,
                &json!({ "codeChallenge": challenge }),
            )
            .await
            .text()
            .await
            .unwrap(),
        )
        .unwrap();
        let pair_id = started["pairId"].as_str().unwrap();
        assert!(handle.approve_pending(pair_id, false));
        let finished: Value = serde_json::from_str(
            &post_json(
                &client,
                &format!("{base}/v1/pair/finish"),
                origin,
                None,
                &json!({ "pairId": pair_id, "codeVerifier": verifier }),
            )
            .await
            .text()
            .await
            .unwrap(),
        )
        .unwrap();
        let token = finished["token"].as_str().unwrap();

        let fake_secret = "pretend-vault-check-value-0001";
        let saved = post_json(
            &client,
            &format!("{base}/v1/keys/claude"),
            origin,
            Some(token),
            &json!({ "key": fake_secret, "verify": false }),
        )
        .await;
        assert_eq!(saved.status(), StatusCode::OK);
        let saved_text = saved.text().await.unwrap();
        assert!(!saved_text.contains(fake_secret), "must never echo key");

        let list = client
            .get(format!("{base}/v1/keys"))
            .header("Origin", origin)
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(list.status(), StatusCode::OK);
        let list_text = list.text().await.unwrap();
        assert!(!list_text.contains(fake_secret));
        let parsed: Value = serde_json::from_str(&list_text).unwrap();
        assert_eq!(parsed["providers"][0]["stored"], true);

        let forgot = post_json(
            &client,
            &format!("{base}/v1/keys/claude/forget"),
            origin,
            Some(token),
            &json!({}),
        )
        .await;
        assert_eq!(forgot.status(), StatusCode::OK);
        let _ = ring.forget("Claude");
        handle.stop();
    }
}
