//! Zero-credential local subscription harness for Antigravity, Claude, and ChatGPT.
//!
//! Each official CLI binary manages its own OAuth session and OS keychain storage. Roadie never
//! reads, copies, or stores provider tokens or cookies. Discovery, login, status checks, and
//! sandboxed sound-design requests run directly by argv (never through a shell) with strict
//! timeouts, output caps, and kill-on-drop cleanup.

use rh_ai::{
    prompt::{messages, repair, schema, system, Detail, Message, Role},
    provider::{Problem, ProblemKind},
    reply::read_reply,
    Ask, Reply,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::watch,
    time,
};

// ---------------------------------------------------------------- constants

/// Upper bound on any headless sound-design invocation.
pub const DESIGN_TIMEOUT: Duration = Duration::from_secs(90);
/// Upper bound on quick status probes so the UI stays responsive.
const STATUS_TIMEOUT: Duration = Duration::from_secs(10);
/// Upper bound on sign-out commands.
const SIGNOUT_TIMEOUT: Duration = Duration::from_secs(15);
/// Hard cap on stdout/stderr collected from a child process (2 MiB).
pub const MAX_OUTPUT_BYTES: usize = 2 << 20;
/// Maximum number of lines kept from login output while waiting for a link or code.
const MAX_LOGIN_LINE_CHARS: usize = 1024;
/// Curated default models shown when a CLI does not report its own list.
const ANTIGRAVITY_MODELS: &[&str] = &["gemini-2.5-pro", "gemini-2.5-flash"];
const CLAUDE_MODELS: &[&str] = &["sonnet", "opus", "haiku"];
const CHATGPT_MODELS: &[&str] = &["gpt-5", "gpt-5-mini", "o3"];

// ---------------------------------------------------------------- public types

/// Subscription-backed providers driven through their official local CLI binaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubscriptionProvider {
    Antigravity,
    Claude,
    #[serde(rename = "chatgpt", alias = "chatGpt")]
    ChatGpt,
}

impl SubscriptionProvider {
    /// Every supported provider in display order.
    pub const ALL: [Self; 3] = [Self::Antigravity, Self::Claude, Self::ChatGpt];

    /// Wire identifier used in `roadie-signin/v1` URLs and JSON payloads.
    pub fn id(self) -> &'static str {
        match self {
            Self::Antigravity => "antigravity",
            Self::Claude => "claude",
            Self::ChatGpt => "chatgpt",
        }
    }

    /// Parse a wire identifier back into a provider enum value.
    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "antigravity" | "agy" => Some(Self::Antigravity),
            "claude" => Some(Self::Claude),
            "chatgpt" | "codex" | "openai" => Some(Self::ChatGpt),
            _ => None,
        }
    }

    /// Friendly label shown on sign-in cards.
    pub fn name(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::Claude => "Claude",
            Self::ChatGpt => "ChatGPT",
        }
    }

    /// Executable base name expected on `PATH` or standard install locations.
    pub fn binary(self) -> &'static str {
        match self {
            Self::Antigravity => "agy",
            Self::Claude => "claude",
            Self::ChatGpt => "codex",
        }
    }

    /// Short non-technical note explaining how sign-in completes.
    pub fn login_hint(self) -> &'static str {
        match self {
            Self::Antigravity => "Signs in with Google through the Antigravity CLI.",
            Self::Claude => "Opens Claude sign-in in your browser using your subscription.",
            Self::ChatGpt => "Shows a short one-time code to enter at OpenAI.",
        }
    }

    /// Official installation page shown when the binary is missing.
    pub fn install_url(self) -> &'static str {
        match self {
            Self::Antigravity => "https://antigravity.google/",
            Self::Claude => "https://claude.ai/download",
            Self::ChatGpt => "https://openai.com/codex/",
        }
    }

    /// Built-in default model used when the player has not chosen one.
    pub fn default_model(self) -> &'static str {
        match self {
            Self::Antigravity => ANTIGRAVITY_MODELS[0],
            Self::Claude => CLAUDE_MODELS[0],
            Self::ChatGpt => CHATGPT_MODELS[0],
        }
    }

    /// Built-in model suggestions before dynamic discovery runs.
    pub fn fallback_models(self) -> &'static [&'static str] {
        match self {
            Self::Antigravity => ANTIGRAVITY_MODELS,
            Self::Claude => CLAUDE_MODELS,
            Self::ChatGpt => CHATGPT_MODELS,
        }
    }
}

/// Persisted selection of a subscription provider and preferred model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionChoice {
    pub provider: SubscriptionProvider,
    pub model: String,
}

impl SubscriptionChoice {
    /// Create a choice initialized with the provider's default model.
    pub fn of(provider: SubscriptionProvider) -> Self {
        Self {
            provider,
            model: provider.default_model().to_owned(),
        }
    }

    /// Return the chosen model or fall back to the provider default.
    pub fn effective_model(&self) -> &str {
        let trimmed = self.model.trim();
        if trimmed.is_empty() {
            self.provider.default_model()
        } else {
            trimmed
        }
    }
}

/// Availability and auth summary for one subscription provider.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatus {
    pub provider: SubscriptionProvider,
    pub installed: bool,
    /// Present only for local desktop diagnostics; stripped before sending over HTTP.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary_path: Option<String>,
    pub signed_in: bool,
    pub detail: Option<String>,
    pub models: Vec<String>,
    pub default_model: String,
    pub login_hint: String,
    pub install_url: String,
}

impl AccountStatus {
    /// Return a copy with local filesystem paths removed for browser bridge clients.
    pub fn to_public(&self) -> Self {
        let mut public = self.clone();
        public.binary_path = None;
        public
    }
}

/// Live state of an in-flight or completed browser/device sign-in flow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SignInState {
    Idle,
    Waiting {
        url: Option<String>,
        device_code: Option<String>,
        note: String,
    },
    Succeeded,
    Failed {
        message: String,
    },
    Cancelled,
}

/// Snapshot tying a provider to its current sign-in flow state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInFlow {
    pub provider: SubscriptionProvider,
    pub state: SignInState,
}

impl SignInFlow {
    /// Construct an idle snapshot for a provider with no active sign-in flow.
    pub fn idle(provider: SubscriptionProvider) -> Self {
        Self {
            provider,
            state: SignInState::Idle,
        }
    }
}

/// Optional per-provider overrides injected by tests to avoid calling real CLIs.
#[derive(Clone, Debug, Default)]
pub struct BinaryOverrides {
    paths: HashMap<SubscriptionProvider, PathBuf>,
}

impl BinaryOverrides {
    /// Override the resolved binary path for one provider.
    pub fn with(mut self, provider: SubscriptionProvider, path: PathBuf) -> Self {
        self.paths.insert(provider, path);
        self
    }

    /// Look up an overridden binary path if one was registered.
    fn get(&self, provider: SubscriptionProvider) -> Option<&Path> {
        self.paths.get(&provider).map(PathBuf::as_path)
    }
}

// ---------------------------------------------------------------- binary discovery

/// Locate the official CLI binary for `provider` across Roadie tools, `PATH`, and GUI install dirs.
pub fn find_binary(provider: SubscriptionProvider, tools_dir: Option<&Path>) -> Option<PathBuf> {
    let name = provider.binary();
    let path_var = std::env::var_os("PATH");
    let dirs = candidate_dirs(tools_dir, path_var.as_deref());
    find_binary_in(name, &dirs)
}

/// Search an explicit list of candidate directories for an executable matching `name`.
pub fn find_binary_in(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let filenames: &[String] = if cfg!(windows) {
        &[
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
            name.to_owned(),
        ]
    } else {
        &[name.to_owned()]
    };
    for dir in dirs {
        for file in filenames {
            let candidate = dir.join(file);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Collect ordered search directories including GUI-omitted install paths.
fn candidate_dirs(tools_dir: Option<&Path>, path_var: Option<&std::ffi::OsStr>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(tools) = tools_dir {
        dirs.push(tools.to_path_buf());
        dirs.push(tools.join("bin"));
    }
    if let Some(raw_path) = path_var {
        dirs.extend(std::env::split_paths(raw_path));
    }
    if let Some(home) = dirs::home_dir() {
        #[cfg(unix)]
        {
            dirs.push(home.join(".local/bin"));
            dirs.push(PathBuf::from("/opt/homebrew/bin"));
            dirs.push(PathBuf::from("/usr/local/bin"));
            dirs.push(home.join(".local/share/mise/shims"));
            dirs.push(home.join(".cargo/bin"));
            dirs.push(home.join(".npm-global/bin"));
        }
        #[cfg(windows)]
        {
            dirs.push(home.join(".local").join("bin"));
            if let Some(local) = dirs::data_local_dir() {
                dirs.push(local.join("Programs"));
                dirs.push(local.join("agy"));
                dirs.push(local.join("claude"));
                dirs.push(local.join("codex"));
            }
            if let Some(roaming) = dirs::config_dir() {
                dirs.push(roaming.join("npm"));
            }
        }
    }
    dirs
}

/// Check that a path points to a regular file with execute permission on Unix.
fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Resolve a provider binary using test overrides before normal discovery.
fn resolve_binary(
    provider: SubscriptionProvider,
    tools_dir: Option<&Path>,
    overrides: Option<&BinaryOverrides>,
) -> Option<PathBuf> {
    overrides
        .and_then(|map| map.get(provider))
        .map(Path::to_path_buf)
        .or_else(|| find_binary(provider, tools_dir))
}

// ---------------------------------------------------------------- output caps & command helpers

/// Read up to `limit` bytes from an async stream so a noisy child cannot exhaust memory.
async fn read_capped<R: AsyncRead + Unpin>(mut reader: R, limit: usize) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    let mut truncated = false;
    while let Ok(n) = reader.read(&mut buf).await {
        if n == 0 {
            break;
        }
        let room = limit.saturating_sub(out.len());
        if room == 0 {
            truncated = true;
            break;
        }
        let take = n.min(room);
        out.extend_from_slice(&buf[..take]);
        if take < n {
            truncated = true;
            break;
        }
    }
    (out, truncated)
}

/// Result of running a short CLI command with bounded output and timeout.
struct CommandOutput {
    success: bool,
    code: Option<i32>,
    stdout: String,
    stderr: String,
    truncated: bool,
}

/// Run a direct-argv command with optional stdin, timeout, output cap, and kill-on-drop.
async fn run_command(
    binary: &Path,
    args: &[String],
    cwd: Option<&Path>,
    stdin_data: Option<&[u8]>,
    timeout: Duration,
    max_bytes: usize,
) -> Result<CommandOutput, String> {
    let mut cmd = Command::new(binary);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not start {}: {e}", binary_label(binary)))?;
    let stdin_task = if let Some(bytes) = stdin_data {
        let owned = bytes.to_vec();
        child.stdin.take().map(|mut pipe| {
            tokio::spawn(async move {
                let _ = pipe.write_all(&owned).await;
                let _ = pipe.shutdown().await;
            })
        })
    } else {
        None
    };
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let run = async {
        let stdout_fut = async {
            match stdout_pipe {
                Some(pipe) => read_capped(pipe, max_bytes).await,
                None => (Vec::new(), false),
            }
        };
        let stderr_fut = async {
            match stderr_pipe {
                Some(pipe) => read_capped(pipe, max_bytes / 4).await,
                None => (Vec::new(), false),
            }
        };
        let ((stdout_bytes, out_cut), (stderr_bytes, err_cut), status) =
            tokio::join!(stdout_fut, stderr_fut, child.wait());
        if let Some(task) = stdin_task {
            let _ = task.await;
        }
        let status = status.map_err(|e| format!("Waiting for CLI failed: {e}"))?;
        Ok::<CommandOutput, String>(CommandOutput {
            success: status.success(),
            code: status.code(),
            stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
            stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
            truncated: out_cut || err_cut,
        })
    };
    match time::timeout(timeout, run).await {
        Ok(result) => result,
        Err(_) => {
            let _ = child.kill().await;
            Err("TIMED_OUT".into())
        }
    }
}

/// Return just the executable filename so errors never expose local home directories.
fn binary_label(binary: &Path) -> &str {
    binary
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("CLI tool")
}

// ---------------------------------------------------------------- status checks

/// Probe one provider's installed binary and current sign-in status without reading tokens.
pub async fn check_status(
    provider: SubscriptionProvider,
    tools_dir: Option<&Path>,
    overrides: Option<&BinaryOverrides>,
) -> AccountStatus {
    let fallback: Vec<String> = provider
        .fallback_models()
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let Some(binary) = resolve_binary(provider, tools_dir, overrides) else {
        return AccountStatus {
            provider,
            installed: false,
            binary_path: None,
            signed_in: false,
            detail: Some(format!(
                "{} is not installed on this computer yet.",
                provider.name()
            )),
            models: fallback,
            default_model: provider.default_model().to_owned(),
            login_hint: provider.login_hint().to_owned(),
            install_url: provider.install_url().to_owned(),
        };
    };
    let binary_str = binary.display().to_string();
    let (signed_in, detail, discovered_models) = match provider {
        SubscriptionProvider::Claude => probe_claude(&binary).await,
        SubscriptionProvider::ChatGpt => probe_codex(&binary).await,
        SubscriptionProvider::Antigravity => probe_antigravity(&binary).await,
    };
    let models = if discovered_models.is_empty() {
        fallback
    } else {
        discovered_models
    };
    let default_model = models
        .first()
        .cloned()
        .unwrap_or_else(|| provider.default_model().to_owned());
    AccountStatus {
        provider,
        installed: true,
        binary_path: Some(binary_str),
        signed_in,
        detail,
        models,
        default_model,
        login_hint: provider.login_hint().to_owned(),
        install_url: provider.install_url().to_owned(),
    }
}

/// Probe all supported providers in parallel so status refreshes finish quickly.
pub async fn check_all_statuses(
    tools_dir: Option<&Path>,
    overrides: Option<&BinaryOverrides>,
) -> Vec<AccountStatus> {
    let (agy, claude, chatgpt) = tokio::join!(
        check_status(SubscriptionProvider::Antigravity, tools_dir, overrides),
        check_status(SubscriptionProvider::Claude, tools_dir, overrides),
        check_status(SubscriptionProvider::ChatGpt, tools_dir, overrides),
    );
    vec![agy, claude, chatgpt]
}

/// Ask Claude CLI for its login status without printing account identifiers.
async fn probe_claude(binary: &Path) -> (bool, Option<String>, Vec<String>) {
    let args = vec!["auth".into(), "status".into(), "--json".into()];
    match run_command(binary, &args, None, None, STATUS_TIMEOUT, 64 * 1024).await {
        Ok(out) => parse_claude_status(&out.stdout, out.success),
        Err(_) => (
            false,
            Some("Could not check Claude sign-in status.".into()),
            Vec::new(),
        ),
    }
}

/// Parse `claude auth status --json` while discarding emails, IDs, and tokens.
pub fn parse_claude_status(stdout: &str, exit_ok: bool) -> (bool, Option<String>, Vec<String>) {
    let trimmed = stdout.trim();
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        let logged_in = value
            .get("loggedIn")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if logged_in {
            return (
                true,
                Some("Signed in with your Claude subscription.".into()),
                Vec::new(),
            );
        }
        return (false, Some("Not signed in yet.".into()), Vec::new());
    }
    if exit_ok && trimmed.to_ascii_lowercase().contains("logged in") {
        return (
            true,
            Some("Signed in with your Claude subscription.".into()),
            Vec::new(),
        );
    }
    (false, Some("Not signed in yet.".into()), Vec::new())
}

/// Ask Codex CLI for its login status.
async fn probe_codex(binary: &Path) -> (bool, Option<String>, Vec<String>) {
    let args = vec!["login".into(), "status".into()];
    match run_command(binary, &args, None, None, STATUS_TIMEOUT, 64 * 1024).await {
        Ok(out) => parse_codex_status(&out.stdout, &out.stderr, out.success),
        Err(_) => (
            false,
            Some("Could not check ChatGPT sign-in status.".into()),
            Vec::new(),
        ),
    }
}

/// Parse `codex login status` output without exposing tokens or user emails.
pub fn parse_codex_status(
    stdout: &str,
    stderr: &str,
    exit_ok: bool,
) -> (bool, Option<String>, Vec<String>) {
    let combined = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    let signed_in =
        exit_ok && combined.contains("logged in") && !combined.contains("not logged in");
    let detail = if signed_in {
        "Signed in with your ChatGPT subscription."
    } else {
        "Not signed in yet."
    };
    (signed_in, Some(detail.into()), Vec::new())
}

/// Query Antigravity CLI models as a non-mutating check that Google auth is active.
async fn probe_antigravity(binary: &Path) -> (bool, Option<String>, Vec<String>) {
    let args = vec!["models".into()];
    match run_command(binary, &args, None, None, STATUS_TIMEOUT, 128 * 1024).await {
        Ok(out) => parse_antigravity_models(&out.stdout, out.success),
        Err(_) => (
            false,
            Some("Could not check Antigravity sign-in status.".into()),
            Vec::new(),
        ),
    }
}

/// Parse `agy models` output into clean model IDs and infer whether login is active.
pub fn parse_antigravity_models(
    stdout: &str,
    exit_ok: bool,
) -> (bool, Option<String>, Vec<String>) {
    if !exit_ok {
        return (false, Some("Not signed in yet.".into()), Vec::new());
    }
    let mut models = Vec::new();
    for line in stdout.lines() {
        let token = line.split_whitespace().next().unwrap_or("").trim();
        if token.is_empty()
            || token.ends_with(':')
            || token.eq_ignore_ascii_case("model")
            || token.eq_ignore_ascii_case("models")
            || token.starts_with('-')
            || token.starts_with('=')
        {
            continue;
        }
        let looks_like_id = token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
        if looks_like_id && token.len() >= 3 && !models.iter().any(|m: &String| m == token) {
            models.push(token.to_owned());
        }
    }
    if models.is_empty() {
        (false, Some("Not signed in yet.".into()), Vec::new())
    } else {
        (
            true,
            Some("Signed in with your Antigravity account.".into()),
            models,
        )
    }
}

// ---------------------------------------------------------------- login URL / code parsing

/// Validate that a discovered login URL uses HTTPS and contains no unsafe characters.
pub fn validate_login_url(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_end_matches(['.', ',', ';', ')', ']', '>', '\'', '"']);
    if !trimmed.starts_with("https://") || trimmed.len() <= "https://".len() {
        return None;
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let after_scheme = &trimmed["https://".len()..];
    let host_part = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if host_part.is_empty() || host_part.contains('@') {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Extract a validated HTTPS authorization link and optional device code from CLI output.
pub fn parse_login_hint(line: &str) -> (Option<String>, Option<String>) {
    let url = line
        .split_whitespace()
        .find_map(|word| validate_login_url(word.trim_matches(['(', '[', '<', '\'', '"'])));
    let device_code = line.split_whitespace().find_map(looks_like_device_code);
    (url, device_code)
}

/// Recognize short uppercase one-time verification codes such as `ABCD-1234` or `K7MP-49QX`.
fn looks_like_device_code(word: &str) -> Option<String> {
    let clean =
        word.trim_matches(|c: char| matches!(c, ':' | '.' | ',' | ';' | ')' | '(' | '\'' | '"'));
    let (left, right) = clean.split_once('-')?;
    if right.contains('-') {
        return None;
    }
    let valid_part = |part: &str| {
        (4..=5).contains(&part.len())
            && part
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    };
    if !valid_part(left) || !valid_part(right) {
        return None;
    }
    // Avoid mistaking numeric years/ranges like "2025-2026" for device codes.
    let all_digits =
        left.bytes().all(|b| b.is_ascii_digit()) && right.bytes().all(|b| b.is_ascii_digit());
    if all_digits {
        return None;
    }
    Some(clean.to_owned())
}

// ---------------------------------------------------------------- sign-in flow manager

/// Tracks active login subprocesses so the UI or bridge can stream URLs, codes, and cancel cleanly.
#[derive(Clone, Default)]
pub struct SignInManager {
    tools_dir: Option<PathBuf>,
    overrides: Option<BinaryOverrides>,
    flows: Arc<Mutex<HashMap<SubscriptionProvider, ManagedFlow>>>,
}

/// State and cancellation channel for one provider's login attempt.
struct ManagedFlow {
    snapshot: SignInFlow,
    cancel: Option<watch::Sender<bool>>,
}

impl SignInManager {
    /// Create a manager searching `tools_dir` alongside normal binary paths.
    pub fn new(tools_dir: Option<PathBuf>) -> Self {
        Self {
            tools_dir,
            overrides: None,
            flows: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Create a manager with explicit binary overrides for automated tests.
    pub fn with_overrides(tools_dir: Option<PathBuf>, overrides: BinaryOverrides) -> Self {
        Self {
            tools_dir,
            overrides: Some(overrides),
            flows: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Return the current flow snapshot for one provider.
    pub fn flow(&self, provider: SubscriptionProvider) -> SignInFlow {
        let map = self.flows.lock().unwrap_or_else(PoisonError::into_inner);
        map.get(&provider)
            .map(|f| f.snapshot.clone())
            .unwrap_or_else(|| SignInFlow::idle(provider))
    }

    /// Return snapshots for all supported providers in display order.
    pub fn all_flows(&self) -> Vec<SignInFlow> {
        let map = self.flows.lock().unwrap_or_else(PoisonError::into_inner);
        SubscriptionProvider::ALL
            .iter()
            .map(|&provider| {
                map.get(&provider)
                    .map(|f| f.snapshot.clone())
                    .unwrap_or_else(|| SignInFlow::idle(provider))
            })
            .collect()
    }

    /// Cancel any active login subprocess for `provider` and mark it cancelled.
    pub fn cancel(&self, provider: SubscriptionProvider) -> SignInFlow {
        let mut map = self.flows.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = map.get_mut(&provider) {
            if let Some(tx) = entry.cancel.take() {
                let _ = tx.send(true);
            }
            entry.snapshot = SignInFlow {
                provider,
                state: SignInState::Cancelled,
            };
            return entry.snapshot.clone();
        }
        SignInFlow::idle(provider)
    }

    /// Begin official interactive sign-in without opening a terminal window.
    pub fn start(&self, provider: SubscriptionProvider, open_browser: bool) -> SignInFlow {
        let _ = self.cancel(provider);
        let Some(binary) =
            resolve_binary(provider, self.tools_dir.as_deref(), self.overrides.as_ref())
        else {
            let flow = SignInFlow {
                provider,
                state: SignInState::Failed {
                    message: format!("Install {} first to sign in.", provider.name()),
                },
            };
            self.set_state(provider, flow.state.clone());
            return flow;
        };
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let initial = SignInFlow {
            provider,
            state: SignInState::Waiting {
                url: None,
                device_code: None,
                note: provider.login_hint().to_owned(),
            },
        };
        {
            let mut map = self.flows.lock().unwrap_or_else(PoisonError::into_inner);
            map.insert(
                provider,
                ManagedFlow {
                    snapshot: initial.clone(),
                    cancel: Some(cancel_tx),
                },
            );
        }
        let manager = self.clone();
        tokio::spawn(async move {
            manager
                .drive_login(provider, binary, open_browser, cancel_rx)
                .await;
        });
        initial
    }

    /// Run the official login command, watch its output for URLs/codes, and record the final state.
    async fn drive_login(
        self,
        provider: SubscriptionProvider,
        binary: PathBuf,
        open_browser: bool,
        mut cancel_rx: watch::Receiver<bool>,
    ) {
        let args = login_args(provider);
        let mut child: Child = match Command::new(&binary)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                self.finish_state(
                    provider,
                    SignInState::Failed {
                        message: format!("Could not start {} sign-in: {e}", provider.name()),
                    },
                );
                return;
            }
        };
        let (line_tx, mut line_rx) = tokio::sync::mpsc::channel::<String>(32);
        if let Some(stdout) = child.stdout.take() {
            spawn_line_reader(stdout, line_tx.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_line_reader(stderr, line_tx);
        }
        let mut url: Option<String> = None;
        let mut device_code: Option<String> = None;
        let mut opened = false;
        let mut last_line: Option<String> = None;
        let timeout = time::sleep(Duration::from_secs(300));
        tokio::pin!(timeout);

        let outcome = loop {
            tokio::select! {
                _ = cancel_rx.changed() => {
                    let _ = child.kill().await;
                    break SignInState::Cancelled;
                }
                () = &mut timeout => {
                    let _ = child.kill().await;
                    break SignInState::Failed {
                        message: format!("{} sign-in timed out. Try again when ready.", provider.name()),
                    };
                }
                maybe_line = line_rx.recv() => {
                    let Some(line) = maybe_line else {
                        match child.wait().await {
                            Ok(status) if status.success() => break SignInState::Succeeded,
                            Ok(_) => {
                                let detail = last_line
                                    .as_deref()
                                    .filter(|s| !s.is_empty())
                                    .map(|s| format!("{} sign-in did not finish: {s}", provider.name()))
                                    .unwrap_or_else(|| format!("{} sign-in did not finish.", provider.name()));
                                break SignInState::Failed { message: detail };
                            }
                            Err(e) => break SignInState::Failed {
                                message: format!("{} sign-in stopped: {e}", provider.name()),
                            },
                        }
                    };
                    let (found_url, found_code) = parse_login_hint(&line);
                    let mut changed = false;
                    if let Some(u) = found_url {
                        if url.as_deref() != Some(u.as_str()) {
                            url = Some(u.clone());
                            changed = true;
                        }
                        if open_browser && !opened {
                            opened = true;
                            let _ = crate::host::system::open(&u);
                        }
                    }
                    if let Some(code) = found_code {
                        if device_code.as_deref() != Some(code.as_str()) {
                            device_code = Some(code);
                            changed = true;
                        }
                    }
                    let clean = line.trim();
                    if !clean.is_empty() && !clean.starts_with("https://") {
                        last_line = Some(clean.chars().take(160).collect());
                    }
                    if changed {
                        let note = match (&url, &device_code) {
                            (_, Some(_)) => "Open the link below and enter this one-time code.".to_owned(),
                            (Some(_), None) => "Finish signing in inside your browser tab.".to_owned(),
                            _ => provider.login_hint().to_owned(),
                        };
                        self.set_state(
                            provider,
                            SignInState::Waiting {
                                url: url.clone(),
                                device_code: device_code.clone(),
                                note,
                            },
                        );
                    }
                }
            }
        };
        self.finish_state(provider, outcome);
    }

    /// Replace a provider's live state without clearing its cancel handle.
    fn set_state(&self, provider: SubscriptionProvider, state: SignInState) {
        let mut map = self.flows.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = map.entry(provider).or_insert_with(|| ManagedFlow {
            snapshot: SignInFlow::idle(provider),
            cancel: None,
        });
        entry.snapshot = SignInFlow { provider, state };
    }

    /// Record a terminal state unless another flow or cancellation already replaced it.
    fn finish_state(&self, provider: SubscriptionProvider, state: SignInState) {
        let mut map = self.flows.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = map.get_mut(&provider) {
            entry.cancel = None;
            if !matches!(entry.snapshot.state, SignInState::Cancelled) {
                entry.snapshot = SignInFlow { provider, state };
            }
        }
    }
}

/// Forward lines from stdout/stderr into a bounded channel with per-line length truncation.
fn spawn_line_reader<R: AsyncRead + Unpin + Send + 'static>(
    stream: R,
    tx: tokio::sync::mpsc::Sender<String>,
) {
    tokio::spawn(async move {
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let short: String = line.chars().take(MAX_LOGIN_LINE_CHARS).collect();
            if tx.send(short).await.is_err() {
                break;
            }
        }
    });
}

/// Build the official non-terminal login arguments for each provider.
fn login_args(provider: SubscriptionProvider) -> Vec<String> {
    match provider {
        SubscriptionProvider::Claude => {
            vec!["auth".into(), "login".into(), "--claudeai".into()]
        }
        SubscriptionProvider::ChatGpt => {
            vec!["login".into(), "--device-auth".into()]
        }
        SubscriptionProvider::Antigravity => {
            vec!["acp".into(), "--login".into()]
        }
    }
}

/// Sign out via the provider's official logout subcommand when one exists.
pub async fn sign_out(
    provider: SubscriptionProvider,
    tools_dir: Option<&Path>,
    overrides: Option<&BinaryOverrides>,
) -> Result<String, String> {
    let args = match provider {
        SubscriptionProvider::Claude => vec!["auth".into(), "logout".into()],
        SubscriptionProvider::ChatGpt => vec!["logout".into()],
        SubscriptionProvider::Antigravity => {
            return Err("Sign out of Antigravity inside the Antigravity app or CLI.".into());
        }
    };
    let Some(binary) = resolve_binary(provider, tools_dir, overrides) else {
        return Err(format!(
            "{} is not installed on this computer.",
            provider.name()
        ));
    };
    let out = run_command(&binary, &args, None, None, SIGNOUT_TIMEOUT, 64 * 1024).await?;
    if out.success {
        Ok(format!("Signed out of {}.", provider.name()))
    } else {
        Err(format!("Could not sign out of {}.", provider.name()))
    }
}

// ---------------------------------------------------------------- sandboxed sound design

/// Design sounds using the player's signed-in subscription CLI with tools disabled and read-only sandbox.
pub async fn design_with_subscription(
    choice: &SubscriptionChoice,
    ask: &Ask,
    tools_dir: Option<&Path>,
    overrides: Option<&BinaryOverrides>,
) -> Result<Reply, Problem> {
    let provider = choice.provider;
    let Some(binary) = resolve_binary(provider, tools_dir, overrides) else {
        return Err(problem(
            ProblemKind::Unreachable,
            format!("{} is not installed on this computer.", provider.name()),
            format!(
                "Install {} from {} and sign in.",
                provider.name(),
                provider.install_url()
            ),
        ));
    };
    let model = choice.effective_model();
    let work_dir = TempDir::new().map_err(|e| {
        problem(
            ProblemKind::Other,
            "Could not prepare a temporary folder for sound design.",
            e.to_string(),
        )
    })?;
    let schema_json = schema().to_string();
    let schema_path = work_dir.path().join("schema.json");
    std::fs::write(&schema_path, &schema_json).map_err(|e| {
        problem(
            ProblemKind::Other,
            "Could not write the sound schema.",
            e.to_string(),
        )
    })?;
    let first_prompt = render_prompt(system(Detail::Full), &messages(ask));
    let first_text = invoke_design_cli(
        provider,
        &binary,
        model,
        work_dir.path(),
        &schema_path,
        &schema_json,
        &first_prompt,
    )
    .await?;
    match read_reply(&first_text) {
        Ok(reply) => Ok(reply),
        Err(unreadable) => {
            // Mirror `rh_ai::job`: allow exactly one repair pass when the reply JSON is malformed.
            let repair_prompt = render_prompt(
                system(Detail::Full),
                &repair(ask, &first_text, &unreadable.problem),
            );
            let retry_text = invoke_design_cli(
                provider,
                &binary,
                model,
                work_dir.path(),
                &schema_path,
                &schema_json,
                &repair_prompt,
            )
            .await?;
            read_reply(&retry_text).map_err(|err| {
                problem(
                    ProblemKind::Unreadable,
                    "The answer could not be turned into a sound. Try again, or say it another way.",
                    err.problem,
                )
            })
        }
    }
}

/// Flatten system text and turns into a single prompt for headless one-shot CLI execution.
fn render_prompt(system_text: &str, turns: &[Message]) -> String {
    let mut out = String::from(system_text);
    out.push_str("\n\n---\n\n");
    for msg in turns {
        let heading = match msg.role {
            Role::User => "Player",
            Role::Assistant => "Previous assistant reply",
        };
        out.push_str(heading);
        out.push_str(":\n");
        out.push_str(&msg.text);
        out.push_str("\n\n");
    }
    out.push_str("Return only one JSON object matching the schema.");
    out
}

/// Spawn one sandboxed headless design invocation and extract the model's answer text.
async fn invoke_design_cli(
    provider: SubscriptionProvider,
    binary: &Path,
    model: &str,
    work_dir: &Path,
    schema_path: &Path,
    schema_json: &str,
    prompt: &str,
) -> Result<String, Problem> {
    let last_message_path = work_dir.join("last-message.txt");
    let args = design_args(
        provider,
        model,
        schema_path,
        schema_json,
        &last_message_path,
    );
    let output = run_command(
        binary,
        &args,
        Some(work_dir),
        Some(prompt.as_bytes()),
        DESIGN_TIMEOUT,
        MAX_OUTPUT_BYTES,
    )
    .await
    .map_err(|err| {
        if err == "TIMED_OUT" {
            problem(
                ProblemKind::TimedOut,
                format!(
                    "{} took too long to answer. Try again, or pick a faster model.",
                    provider.name()
                ),
                "Process exceeded 90s timeout.".into(),
            )
        } else {
            problem(
                ProblemKind::Unreachable,
                format!("{} could not run on this computer.", provider.name()),
                err,
            )
        }
    })?;
    if output.truncated {
        return Err(problem(
            ProblemKind::CutOff,
            format!(
                "{} returned more data than expected. Try again.",
                provider.name()
            ),
            "Output exceeded 2 MiB limit.".into(),
        ));
    }
    if !output.success {
        return Err(classify_failure(
            provider,
            &output.stdout,
            &output.stderr,
            output.code,
        ));
    }
    let last_message = std::fs::read_to_string(&last_message_path).ok();
    Ok(extract_design_text(
        provider,
        &output.stdout,
        last_message.as_deref(),
    ))
}

/// Build direct-argv flags with tools disabled, no session persistence, and read-only sandboxing.
fn design_args(
    provider: SubscriptionProvider,
    model: &str,
    schema_path: &Path,
    schema_json: &str,
    last_message_path: &Path,
) -> Vec<String> {
    match provider {
        SubscriptionProvider::Claude => vec![
            "-p".into(),
            "--output-format".into(),
            "json".into(),
            "--json-schema".into(),
            schema_json.into(),
            "--tools".into(),
            String::new(),
            "--no-session-persistence".into(),
            "--model".into(),
            model.into(),
        ],
        SubscriptionProvider::ChatGpt => vec![
            "exec".into(),
            "--ephemeral".into(),
            "--skip-git-repo-check".into(),
            "--sandbox".into(),
            "read-only".into(),
            "--json".into(),
            "--output-schema".into(),
            schema_path.display().to_string(),
            "-o".into(),
            last_message_path.display().to_string(),
            "-m".into(),
            model.into(),
            "-".into(),
        ],
        SubscriptionProvider::Antigravity => vec![
            "-p".into(),
            "--output-format".into(),
            "json".into(),
            "--json-schema".into(),
            schema_path.display().to_string(),
            "--disable-slash-commands".into(),
            "--sandbox".into(),
            "--print-timeout".into(),
            "90s".into(),
            "--model".into(),
            model.into(),
        ],
    }
}

/// Extract the assistant JSON reply from CLI wrapper envelopes or fallback raw output.
pub fn extract_design_text(
    provider: SubscriptionProvider,
    stdout: &str,
    last_message_file: Option<&str>,
) -> String {
    if let Some(file_text) = last_message_file.map(str::trim).filter(|s| !s.is_empty()) {
        return file_text.to_owned();
    }
    let trimmed = stdout.trim();
    if provider == SubscriptionProvider::ChatGpt {
        // Codex `--json` emits JSONL events; prefer the last completed agent message.
        let mut last = None;
        for line in trimmed.lines() {
            if let Ok(event) = serde_json::from_str::<Value>(line) {
                let item = event.get("item").unwrap_or(&event);
                if let Some(text) = item
                    .get("text")
                    .or_else(|| event.get("text"))
                    .and_then(Value::as_str)
                {
                    if item.get("type").and_then(Value::as_str) == Some("agent_message")
                        || event.get("type").and_then(Value::as_str) == Some("agent_message")
                    {
                        last = Some(text.to_owned());
                    }
                }
            }
        }
        if let Some(text) = last {
            return text;
        }
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if let Some(structured) = value.get("structured_output") {
            return structured.to_string();
        }
        for key in ["result", "response", "text", "output"] {
            if let Some(inner) = value.get(key) {
                if let Some(s) = inner.as_str() {
                    return s.to_owned();
                }
                if inner.is_object() {
                    return inner.to_string();
                }
            }
        }
        if value.get("sounds").is_some() {
            return trimmed.to_owned();
        }
    }
    trimmed.to_owned()
}

/// Map non-zero CLI exits into actionable, secret-free `Problem` values.
fn classify_failure(
    provider: SubscriptionProvider,
    stdout: &str,
    stderr: &str,
    code: Option<i32>,
) -> Problem {
    let detail: String = format!("{stderr}\n{stdout}")
        .trim()
        .chars()
        .take(240)
        .collect();
    let lower = detail.to_ascii_lowercase();
    if lower.contains("not logged in")
        || lower.contains("login required")
        || lower.contains("unauthorized")
        || lower.contains("auth")
    {
        return problem(
            ProblemKind::BadKey,
            format!(
                "Your {} sign-in expired. Sign in again to keep designing sounds.",
                provider.name()
            ),
            detail,
        );
    }
    if lower.contains("rate limit") || lower.contains("too many requests") || lower.contains("429")
    {
        return problem(
            ProblemKind::TooFast,
            format!(
                "{} wants a short break between requests. Wait a minute, then try again.",
                provider.name()
            ),
            detail,
        );
    }
    if lower.contains("quota") || lower.contains("limit reached") || lower.contains("usage limit") {
        return problem(
            ProblemKind::LimitReached,
            format!(
                "Your {} subscription usage limit was reached.",
                provider.name()
            ),
            detail,
        );
    }
    if lower.contains("model") && (lower.contains("not found") || lower.contains("unknown")) {
        return problem(
            ProblemKind::BadModel,
            format!(
                "That model is not available with your {} account. Choose another one.",
                provider.name()
            ),
            detail,
        );
    }
    problem(
        ProblemKind::Other,
        format!("{} could not answer right now.", provider.name()),
        if detail.is_empty() {
            format!("Exited with status {code:?}.")
        } else {
            detail
        },
    )
}

/// Build a concise `Problem` with no URL leakage.
fn problem(kind: ProblemKind, say: impl Into<String>, detail: String) -> Problem {
    Problem {
        kind,
        say: say.into(),
        link: String::new(),
        detail,
        retry_after_secs: None,
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn write_mock_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path
    }

    #[test]
    fn binary_discovery_finds_executable_and_skips_non_executable() {
        let dir = TempDir::new().unwrap();
        let non_exec = dir.path().join("agy");
        std::fs::write(&non_exec, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            assert!(find_binary_in("agy", &[dir.path().to_path_buf()]).is_none());
            write_mock_script(dir.path(), "claude", "#!/bin/sh\nexit 0\n");
            let found = find_binary_in("claude", &[dir.path().to_path_buf()]);
            assert_eq!(found, Some(dir.path().join("claude")));
        }
    }

    #[test]
    fn status_parsers_do_not_leak_account_emails() {
        let (ok, detail, _) = parse_claude_status(
            r#"{"loggedIn":true,"email":"player@example.com","orgId":"org_123"}"#,
            true,
        );
        assert!(ok);
        assert!(!detail.unwrap().contains("example.com"));

        let (ok, _, _) = parse_codex_status("Logged in using ChatGPT", "", true);
        assert!(ok);
        let (ok, _, _) = parse_codex_status("Not logged in", "", false);
        assert!(!ok);

        let (ok, _, models) =
            parse_antigravity_models("Model\ngemini-2.5-pro  default\ngemini-2.5-flash\n", true);
        assert!(ok);
        assert_eq!(models, vec!["gemini-2.5-pro", "gemini-2.5-flash"]);
    }

    #[test]
    fn login_hint_validates_https_and_device_codes() {
        let (url, code) =
            parse_login_hint("Open https://auth.openai.com/codex/device and enter K7MP-49QX.");
        assert_eq!(url.as_deref(), Some("https://auth.openai.com/codex/device"));
        assert_eq!(code.as_deref(), Some("K7MP-49QX"));

        assert_eq!(
            validate_login_url("http://insecure.example.com/login"),
            None
        );
        assert_eq!(
            validate_login_url("https://user:pass@example.com/login"),
            None
        );
        assert_eq!(parse_login_hint("Copyright 2025-2026 Roadie"), (None, None));
    }

    #[test]
    fn extracts_structured_output_from_all_cli_envelopes() {
        let sound_json = r#"{"say":"Warm keys.","sounds":[]}"#;
        let claude = format!(r#"{{"type":"result","structured_output":{sound_json}}}"#);
        assert_eq!(
            extract_design_text(SubscriptionProvider::Claude, &claude, None),
            sound_json
        );

        let codex_jsonl = format!(
            "{{\"type\":\"turn.started\"}}\n{{\"type\":\"item.completed\",\"item\":{{\"type\":\"agent_message\",\"text\":\"{}\"}}}}",
            sound_json.replace('"', "\\\"")
        );
        assert_eq!(
            extract_design_text(SubscriptionProvider::ChatGpt, &codex_jsonl, None),
            sound_json
        );
        assert_eq!(
            extract_design_text(SubscriptionProvider::ChatGpt, "ignored", Some(sound_json)),
            sound_json
        );

        let agy = format!("{{\"response\":\"{}\"}}", sound_json.replace('"', "\\\""));
        assert_eq!(
            extract_design_text(SubscriptionProvider::Antigravity, &agy, None),
            sound_json
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn mock_cli_runs_end_to_end_and_parses_sound_reply() {
        let dir = TempDir::new().unwrap();
        let reply_json = r#"{"say":"Warm wooden room.","sounds":[{"name":"Pine Upright","blurb":"Soft intimate upright.","category":"keys","layers":[{"voice":{"type":"grand","felt":60,"noise":30,"shimmer":40,"width":50,"decaySecs":9},"level":100,"transpose":0,"pan":0}],"dirt":{"kind":"none","amount":0,"tone":50},"shape":{"amp":"none","ampMod":"stock","comp":"optical","echoKind":"tape","spaceKind":"studio","gate":0,"preEcho":false,"cab":"matched","mic":"dynamic57","low":0,"mid":0,"midHz":900,"high":-10,"squash":20,"room":35,"width":45},"motion":"none","macros":{"tone":50,"drive":0,"motion":0,"space":25,"echo":0,"sustain":50},"bypass":[],"play":{"mono":false,"glideMs":0,"velocityCurve":0.75,"expression":0}}]}"#;
        let script = format!(
            "#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{{\"structured_output\":{reply_json}}}'\n"
        );
        let mock = write_mock_script(dir.path(), "claude", &script);
        let overrides = BinaryOverrides::default().with(SubscriptionProvider::Claude, mock);
        let ask = Ask {
            wish: "soft upright piano".into(),
            current: rh_dsp::factory_patches()[0].clone(),
            turns: Vec::new(),
            ideas: 1,
        };
        let reply = design_with_subscription(
            &SubscriptionChoice::of(SubscriptionProvider::Claude),
            &ask,
            None,
            Some(&overrides),
        )
        .await
        .expect("mock CLI should produce a valid levelled reply");
        assert_eq!(reply.sounds.len(), 1);
        assert_eq!(reply.sounds[0].name, "Pine Upright");
        assert_eq!(reply.say, "Warm wooden room.");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn read_capped_stops_at_output_limit() {
        let data = vec![b'x'; 2048];
        let (bytes, truncated) = read_capped(data.as_slice(), 512).await;
        assert_eq!(bytes.len(), 512);
        assert!(truncated);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sign_in_manager_captures_device_code_and_cancels() {
        let dir = TempDir::new().unwrap();
        let mock = write_mock_script(
            dir.path(),
            "codex",
            "#!/bin/sh\necho 'Visit https://auth.openai.com/codex/device'\necho 'Code: ABCD-7K9M'\nsleep 30\n",
        );
        let overrides = BinaryOverrides::default().with(SubscriptionProvider::ChatGpt, mock);
        let mgr = SignInManager::with_overrides(None, overrides);
        let started = mgr.start(SubscriptionProvider::ChatGpt, false);
        assert!(matches!(started.state, SignInState::Waiting { .. }));

        let mut seen = false;
        for _ in 0..40 {
            let flow = mgr.flow(SubscriptionProvider::ChatGpt);
            if let SignInState::Waiting {
                url: Some(url),
                device_code: Some(code),
                ..
            } = flow.state
            {
                assert_eq!(url, "https://auth.openai.com/codex/device");
                assert_eq!(code, "ABCD-7K9M");
                seen = true;
                break;
            }
            time::sleep(Duration::from_millis(50)).await;
        }
        assert!(seen, "expected manager to parse login URL and device code");
        let cancelled = mgr.cancel(SubscriptionProvider::ChatGpt);
        assert_eq!(cancelled.state, SignInState::Cancelled);
    }
}
