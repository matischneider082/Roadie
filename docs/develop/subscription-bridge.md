# Subscription Bridge (`roadie-signin/v1`), AG-UI, and MCP Apps Cards

Roadie lets players use their existing **Antigravity**, **Claude**, and **ChatGPT** subscriptions without API keys, credential copying, or terminal commands — both in the desktop app and in any open-source self-hosted browser deployment — while rendering live interactive **Amp Head**, **Stompbox Pedal**, and **Full Rig** cards across Roadie, Claude, ChatGPT, and Antigravity.

```
Browser (any origin) ──PKCE S256 + SAS──► 127.0.0.1:47621 (roadie-signin/v1) ──direct argv──► agy / claude / codex
                     ◄──AG-UI SSE───────  POST /v1/ag-ui (STATE_DELTA + CUSTOM cards)
                                                                                              (official OS keychain auth)

Claude / ChatGPT / Antigravity ──MCP──► roadie-mcp ──io.modelcontextprotocol/ui──► ui://roadie/{amp,pedal,rig}-card
```

## 1. Zero-credential local CLI harness (`apps/native/src/host/signin.rs`)

- **No token scraping:** Roadie never reads, copies, caches, or transmits provider OAuth tokens, cookies, or credential files. Each official CLI manages its own session via the OS keychain:
  - **Antigravity:** `agy` (`agy models`, `agy acp --login`, `agy -p`)
  - **Claude:** `claude` (`claude auth status --json`, `claude auth login --claudeai`, `claude auth logout`, `claude -p`)
  - **ChatGPT:** `codex` (`codex login status`, `codex login --device-auth`, `codex logout`, `codex exec`)
- **Direct argv only:** Subprocesses never run through a shell (`sh -c`). Binary discovery checks Roadie's tools folder, `PATH`, and common GUI-omitted directories (`~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/share/mise/shims`, `~/.cargo/bin`, `~/.npm-global/bin`, and Windows equivalents).
- **Sandboxed design calls:** Sound-design invocations execute inside a fresh empty `tempfile::TempDir` with tools disabled / read-only sandboxing, ephemeral/no-persistence flags, a 90 s timeout, a 2 MiB output cap, and `kill_on_drop(true)`. Unreadable replies get one repair retry via `rh_ai::prompt::repair`.
- **Sanitised status output:** Emails, account IDs, and local filesystem paths are stripped before responses leave `roadie-signin/v1`.

## 2. `roadie-signin/v1` localhost bridge (`apps/native/src/host/signin_server.rs`)

The bridge binds strictly to `127.0.0.1:47621` (configurable port) inside Roadie Desktop or headlessly via:

```sh
roadie --signin-bridge [--port 47621]
```

| Endpoint | Auth | Purpose |
|---|---|---|
| `GET /v1/hello` | None | Returns `{ protocol: "roadie-signin/v1", version: 1, agUi: true, providers }`. Never leaks installed/signed-in status. |
| `POST /v1/pair/start` | `Origin` header | Accepts `{ codeChallenge, appName? }` (PKCE `S256`, 43–64 base64url chars). Returns `{ pairId, sasCode, approvalUrl, expiresInSecs }` (max 10 pending, 120 s TTL). |
| `GET /pair/<pairId>` | Loopback `Host` | Zero-JS, `X-Frame-Options: DENY`, strict-CSP HTML approval card displaying the exact requesting `Origin` and matching Short Authentication String (`XXX-XXX`), plus hidden 256-bit CSRF nonce. |
| `POST /pair/<pairId>/decide` | Loopback `Origin` + CSRF | Records `always`, `session`, or `deny` decision. |
| `POST /v1/pair/finish` | Exact `Origin` + PKCE | Returns `202 pending`, `403 denied`, or consumes the single-use pairing and mints a 256-bit random Bearer token bound strictly to that exact `Origin`. Only the token's SHA-256 hash is kept server-side. |
| `POST /v1/pair/revoke` | Exact `Origin` + Bearer | Immediately revokes the caller origin's token. |
| `GET /v1/accounts` | Exact `Origin` + Bearer | Returns sanitised provider statuses and active sign-in flows (URLs and copyable device codes). |
| `POST /v1/accounts/:provider/{signin,cancel,signout,test,design}` | Exact `Origin` + Bearer | Drives official login, cancel, logout, status probe, or one-shot JSON sound design. |
| `POST /v1/ag-ui` | Exact `Origin` + Bearer | Streams an AG-UI Server-Sent Events (`text/event-stream`) run with live deltas and generative cards. Pass `forwardedProps.mode: "apiKey"` to route through the OS Keychain instead of a subscription CLI. |
| `GET /v1/keys` | Exact `Origin` + Bearer | Returns OS Keychain store name and boolean `stored` flags for `claude`, `openAi`, `gemini`, and `openRouter`. Never returns secret material. |
| `POST /v1/keys/:provider` | Exact `Origin` + Bearer | Validates (`Key::from_pasted`), saves a key straight to the OS Keychain, and optionally probes auth live (`verify: true`). |
| `POST /v1/keys/:provider/{test,forget}` | Exact `Origin` + Bearer | Tests auth or deletes the stored key from the OS Keychain without exposing it. |

## 3. AG-UI event stream (`crates/rh-ai/src/agui.rs`)

`POST /v1/ag-ui` accepts standard `AgUiRunInput` payloads (`threadId`, `runId`, `state`, `messages`, `forwardedProps`) and streams `SCREAMING_SNAKE_CASE` events:

1. `RUN_STARTED`
2. `STATE_SNAPSHOT` (initial canonical rig snapshot)
3. `STEP_STARTED` / `STEP_FINISHED` (`invoke_subscription`)
4. `STEP_STARTED` (`render_cards`)
5. `TEXT_MESSAGE_START` → `TEXT_MESSAGE_CONTENT` → `TEXT_MESSAGE_END`
6. `STATE_DELTA` (deterministic RFC 6902 JSON Patch ops such as `{ "op": "replace", "path": "/amp/head", "value": "plexi" }`)
7. `STATE_SNAPSHOT` (updated rig snapshot)
8. `CUSTOM` events named `roadie.ui.card` for the primary **Amp Card**, every active **Pedal Card**, and the **Full Rig Card**
9. `STEP_FINISHED` (`render_cards`)
10. `RUN_FINISHED` (`{ reply, cards }`) — or `RUN_ERROR` on failure

On the web, `apps/web/src/core/ai/agui.ts` parses chunked SSE frames and applies RFC 6902 ops safely (blocking `__proto__`, `constructor`, and `prototype`). Whoever answers, the Sound design panel shows the same list of up to three sounds, and **Tune** opens the pedalboard with the one that is on the track (`apps/web/src/ui/ai/useBoard.ts`). The cards in the stream are for MCP apps.

## 4. MCP Apps interactive cards (`crates/rh-ai/src/cards.rs`)

`roadie-mcp` advertises the `io.modelcontextprotocol/ui` extension (`text/html;profile=mcp-app`) in both `initialize` and `server/discover`, publishes 27 tools (including `show_gear_card`) and 11 resources (8 `roadie://` JSON resources + 3 interactive HTML widget templates):

- `ui://roadie/amp-card` — Brushed anodized / tolex amp faceplate with jewel pilot lamp, `AmpMod` 3-way switch, rotary SVG knobs (`Drive`, `Tone`, `Low`, `Mid`, `High`, `Room`), 16 cabinets, 6 microphones, acoustic telemetry, historical provenance plaque, and `Audition` / `Keep` / `Undo`.
- `ui://roadie/pedal-card` — Die-cast enamel stompbox with slot switcher, LED, bypass footswitch, type selector, rotary knobs, `Pre-Amp` routing switch for Echo/Space, and provenance.
- `ui://roadie/rig-card` — Full signal-chain pedalboard (`Gate → Comp → Dirt → Amp → Motion → Echo → Space`), 6 macro knobs, multi-idea tab pills, and `Audition` / `Keep` / `Undo`.

Tools `get_studio`, `match_tone`, `choose_sound`, `set_sound`, and `change_sound` bind to `ui://roadie/rig-card` via `_meta.ui.resourceUri` and `_meta["openai/outputTemplate"]`, while `show_gear_card` accepts `kind: "amp" | "pedal" | "rig"` and optional `pedal`. Every widget HTML file is self-contained (zero external scripts, stylesheets, or fonts; builds DOM via `textContent`, never unsafe `innerHTML`) and speaks:

1. **MCP Apps** JSON-RPC 2.0 over `window.parent.postMessage` (`ui/initialize`, `ui/notifications/initialized`, `ui/notifications/size-changed`, `ui/notifications/tool-result`, `tools/call`).
2. **ChatGPT Apps SDK** (`window.openai.toolOutput` / `window.openai.callTool`).
3. **Antigravity / standalone preview** (`window.__ROADIE_CARD__` / `postMessage({ type: "roadie:card-action" })`).

## 5. Threat model & defences

- **DNS rebinding:** Rejects any request whose single `Host` header is not `127.0.0.1:<port>` or `localhost:<port>` (`403`).
- **CSRF & clickjacking:** Approval page sends `X-Frame-Options: DENY`, `frame-ancestors 'none'`, `default-src 'none'`, and validates a 256-bit CSRF nonce in constant time alongside same-origin checks.
- **Phishing & token theft:** Pairing requires PKCE `S256` + human SAS visual match, single-use consumption, exact-origin Bearer binding (`403` on cross-origin replay), and per-origin rate limits (20/min design & AG-UI, 60/min status).
- **Shared-host browser safety:** `SignInBridge` stores pairing tokens in `sessionStorage` on shared domains (`github.io`, `vercel.app`, etc.) and `localStorage` only on private origins.
- **Bridge URL validation & consent:** A bridge named in `?bridge=` is never used by itself. **Sign in** always shows the address of the bridge in use, and asks before it switches to the one from the link. A pairing token belongs to the exact origin of its bridge. Redirects are refused (`redirect: 'manual'`), and links that a bridge returns, for the approval or to a provider, are checked before they are opened. A remote `https://` bridge is never restored from storage. A raw API key goes to a bridge on another computer only after the player has allowed it. `?bridge=` and `window.__ROADIE_BRIDGE__` accept only loopback HTTP (`127.0.0.1`, `localhost`, `[::1]`) or `https://` origins; any other `http://` address is rejected.

## 6. Self-hosting any open-source Roadie instance

Because the bridge runs locally on the player's own computer and binds tokens to the requesting page's exact `Origin`, any self-hosted deployment of Roadie works without server-side API keys:

1. Deploy `apps/web/dist` to your own domain or run it locally.
2. On the player's computer, enable **Allow browser sign-in bridge** in Roadie Desktop (**Sound design → Sign in**), or run `roadie --signin-bridge --port 47621`.
3. Optionally use another bridge: open the page with `?bridge=http://127.0.0.1:48000` (or `https://your-tunneled-bridge.example`), then check the address in **Sign in** and confirm it. Or set `window.__ROADIE_BRIDGE__` in the page you serve yourself, before it loads Roadie.
4. Click **Pair with this computer** (**Pair with remote bridge** for one that runs elsewhere), verify the matching `XXX-XXX` code, and approve in the opened tab (or directly inside Roadie Desktop).

On phones or devices without Roadie Desktop, **Sign in** also includes a zero-install **Copy sound-design prompt / Paste JSON reply** workflow backed by `rh_ai_build_prompt` and `rh_ai_read_reply` in `roadie.wasm`, plus a zero-dependency **Encrypted browser vault** (`apps/web/src/core/ai/vault.ts`: `PBKDF2-SHA256`, 310,000 iterations, random 16-byte salt, `AES-256-GCM`, random 12-byte IV) that never stores plaintext keys.

## 7. Headless setup CLI helpers (`apps/native/src/main.rs`)

- `roadie --set-key <claude|openai|gemini|openrouter> [--verify]` — reads one API key strictly from `stdin` (never argv), validates it, saves it in the OS Keychain, optionally checks auth live, and prints a secret-free JSON status object.
- `roadie --check-setup` — prints a secret-free JSON report of OS Keychain key presence, subscription CLI status, and connected MCP apps.
- `roadie --connect-mcp [all|claude-desktop|antigravity|cursor|vscode]` — atomically writes `roadie-mcp` entries into supported desktop app configs with a `.roadie.bak` backup.
