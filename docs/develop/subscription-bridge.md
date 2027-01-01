# Sign in with a subscription

Players can use the **Antigravity**, **Claude** or **ChatGPT** subscription they already have. They need no API key, copy no credentials and type no commands, neither in the desktop app nor in a browser app that somebody hosts.

This page also describes the cards that Roadie shows inside Claude, ChatGPT and Antigravity: one for an amp, one for a pedal and one for a full rig. The bridge speaks a protocol of its own, `roadie-signin/v1`. What a model answers arrives as AG-UI events, and the cards follow MCP Apps.

```
Browser, any origin
  ├── PKCE S256 + SAS ──► 127.0.0.1:47621 (roadie-signin/v1)
  │                         └── direct argv ──► agy / claude / codex
  │                                             (official OS keychain auth)
  ◄── AG-UI SSE ───────── POST /v1/ag-ui (STATE_DELTA + CUSTOM cards)

Claude / ChatGPT / Antigravity
  └── MCP ──► roadie-mcp
                └── io.modelcontextprotocol/ui ──► ui://roadie/{amp,pedal,rig}-card
```

## The program of each service

The desktop app starts the official command-line program of the service and asks it. The code is in [`signin.rs`](../../apps/native/src/host/signin.rs).

- **No token scraping:** Roadie never reads, copies, caches or transmits provider OAuth tokens, cookies or credential files. Each official program manages its own session via the OS keychain:
  - **Antigravity:** `agy` (`agy models`, `agy acp --login`, `agy -p`)
  - **Claude:** `claude` (`claude auth status --json`, `claude auth login --claudeai`, `claude auth logout`, `claude -p`)
  - **ChatGPT:** `codex` (`codex login status`, `codex login --device-auth`, `codex logout`, `codex exec`)
- **Direct argv only:** Subprocesses never run through a shell (`sh -c`). Binary discovery checks Roadie's tools folder, `PATH`, and common directories that programs with a window do not see (`~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/share/mise/shims`, `~/.cargo/bin`, `~/.npm-global/bin`, and Windows equivalents).
- **Sandboxed design calls:** Sound-design invocations execute inside a fresh empty `tempfile::TempDir` with tools disabled / read-only sandboxing, ephemeral/no-persistence flags, a 90 s timeout, a 2 MiB output cap, and `kill_on_drop(true)`. Unreadable replies get one repair retry via `rh_ai::prompt::repair`.
- **Sanitised status output:** Emails, account IDs and local filesystem paths are stripped before responses leave `roadie-signin/v1`.

## The bridge on the player's computer

Through the bridge a browser app can use the programs on the same computer. It binds strictly to `127.0.0.1:47621` (the port can be changed), inside the desktop app or without a window. The code is in [`signin_server.rs`](../../apps/native/src/host/signin_server.rs).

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
| `GET /v1/keys` | Exact `Origin` + Bearer | Returns OS Keychain store name and boolean `stored` flags for `claude`, `openAi`, `gemini` and `openRouter`. Never returns secret material. |
| `POST /v1/keys/:provider` | Exact `Origin` + Bearer | Validates (`Key::from_pasted`), saves a key straight to the OS Keychain and optionally probes auth live (`verify: true`). |
| `POST /v1/keys/:provider/{test,forget}` | Exact `Origin` + Bearer | Tests auth or deletes the stored key from the OS Keychain without exposing it. |

## The event stream

The events are built in [`agui.rs`](../../crates/rh-ai/src/agui.rs). `POST /v1/ag-ui` accepts standard `AgUiRunInput` payloads (`threadId`, `runId`, `state`, `messages`, `forwardedProps`) and streams `SCREAMING_SNAKE_CASE` events:

1. `RUN_STARTED`
2. `STATE_SNAPSHOT` (initial canonical rig snapshot)
3. `STEP_STARTED` / `STEP_FINISHED` (`invoke_subscription`)
4. `STEP_STARTED` (`render_cards`)
5. `TEXT_MESSAGE_START` → `TEXT_MESSAGE_CONTENT` → `TEXT_MESSAGE_END`
6. `STATE_DELTA` (deterministic RFC 6902 JSON Patch ops such as `{ "op": "replace", "path": "/amp/head", "value": "plexi" }`)
7. `STATE_SNAPSHOT` (updated rig snapshot)
8. `CUSTOM` events named `roadie.ui.card` for the primary **Amp Card**, every active **Pedal Card** and the **Full Rig Card**
9. `STEP_FINISHED` (`render_cards`)
10. `RUN_FINISHED` (`{ reply, cards }`) — or `RUN_ERROR` on failure

On the web, `apps/web/src/core/ai/agui.ts` parses chunked SSE frames and applies RFC 6902 ops safely (blocking `__proto__`, `constructor` and `prototype`). Whoever answers, the Sound design panel shows the same list of up to three sounds, and **Tune** opens the pedalboard with the one that is on the track (`apps/web/src/ui/ai/useBoard.ts`). The cards in the stream are for MCP apps.

## Cards in AI apps

[`cards.rs`](../../crates/rh-ai/src/cards.rs) draws the cards. `roadie-mcp` advertises the `io.modelcontextprotocol/ui` extension (`text/html;profile=mcp-app`) in both `initialize` and `server/discover`. Beside its [tools](sound-designer.md#the-mcp-tools) and [JSON resources](sound-designer.md#the-mcp-resources) it has a template for each card:

- `ui://roadie/amp-card` — Brushed, anodised or vinyl-covered amp faceplate with jewel pilot lamp, `AmpMod` 3-way switch, rotary SVG knobs (`Drive`, `Tone`, `Low`, `Mid`, `High`, `Room`), 16 cabinets, 6 microphones, acoustic telemetry, historical provenance plaque, and `Audition` / `Keep` / `Undo`.
- `ui://roadie/pedal-card` — Die-cast enamel stompbox with slot switcher, LED, bypass footswitch, type selector, rotary knobs, `Pre-Amp` routing switch for Echo/Space, and provenance.
- `ui://roadie/rig-card` — Full signal-chain pedalboard (`Gate → Comp → Dirt → Amp → Motion → Echo → Space`), 6 macro knobs, multi-idea tab pills, and `Audition` / `Keep` / `Undo`.

Tools `get_studio`, `match_tone`, `choose_sound`, `set_sound` and `change_sound` bind to `ui://roadie/rig-card` via `_meta.ui.resourceUri` and `_meta["openai/outputTemplate"]`, while `show_gear_card` accepts `kind: "amp" | "pedal" | "rig"` and optional `pedal`. Every widget HTML file is self-contained (zero external scripts, stylesheets, or fonts; builds DOM via `textContent`, never unsafe `innerHTML`) and speaks:

1. **MCP Apps** JSON-RPC 2.0 over `window.parent.postMessage` (`ui/initialize`, `ui/notifications/initialized`, `ui/notifications/size-changed`, `ui/notifications/tool-result`, `tools/call`).
2. **ChatGPT Apps SDK** (`window.openai.toolOutput` / `window.openai.callTool`).
3. **Antigravity / standalone preview** (`window.__ROADIE_CARD__` / `postMessage({ type: "roadie:card-action" })`).

## Threats and defences

- **DNS rebinding:** Rejects any request whose single `Host` header is not `127.0.0.1:<port>` or `localhost:<port>` (`403`).
- **CSRF and clickjacking:** The approval page sends `X-Frame-Options: DENY`, `frame-ancestors 'none'`, `default-src 'none'`, and validates a 256-bit CSRF nonce in constant time alongside same-origin checks.
- **Phishing and token theft:** Pairing requires PKCE `S256` and a person who compares the code, can be used once, binds the Bearer token to the exact origin (`403` on cross-origin replay), and has rate limits for each origin (20 a minute for designs and AG-UI, 60 a minute for the status).
- **Shared hosts:** On domains that many people share (`github.io`, `vercel.app` and the like), `SignInBridge` keeps pairing tokens in `sessionStorage`, and the browser vault keeps its ciphertext there too. Only an origin of its own gets `localStorage`.
- **The address of the bridge, and consent:** A bridge named in `?bridge=` is never used by itself. **Sign in** always shows the address of the bridge in use, and asks before it switches to the one from the link. A pairing token belongs to the exact origin of its bridge. Redirects are refused (`redirect: 'manual'`), and links that a bridge returns, for the approval or to a provider, are checked before they are opened. A remote `https://` bridge is never restored from storage. A raw API key goes to a bridge on another computer only after the player has allowed it. `?bridge=` and `window.__ROADIE_BRIDGE__` accept only loopback HTTP (`127.0.0.1`, `localhost`, `[::1]`) or `https://` origins; any other `http://` address is rejected.

## Host Roadie yourself

The bridge runs on the player's own computer and binds its tokens to the exact `Origin` of the page that asks. So any deployment of Roadie works without API keys on a server:

1. Deploy `apps/web/dist` to your own domain or run it locally.
2. On the player's computer, switch on **Allow browser sign-in bridge** in the desktop app (**Sound design → Sign in with your subscription**), or run `roadie --signin-bridge --port 47621`.
3. Optionally use another bridge: open the page with `?bridge=http://127.0.0.1:48000` (or `https://your-tunneled-bridge.example`), then check the address in **Sign in** and confirm it. Or set `window.__ROADIE_BRIDGE__` in the page you serve yourself, before it loads Roadie.
4. Click **Pair with this computer** (**Pair with remote bridge** for one that runs elsewhere), verify the matching `XXX-XXX` code, and approve in the opened tab (or directly inside the desktop app).

Two more ways on the same page need no desktop app:

- **Copy sound-design prompt** and a field for the answer let somebody use the service's own app or website. They are backed by `rh_ai_build_prompt` and `rh_ai_read_reply` in `roadie.wasm`.
- **API Key Vault** keeps API keys encrypted in the browser and never stores them as plain text. [`vault.ts`](../../apps/web/src/core/ai/vault.ts) has no dependencies: `PBKDF2-SHA256` with 310,000 iterations and a random 16-byte salt, then `AES-256-GCM` with a random 12-byte IV.

## Set it up without a window

These options of the desktop app are read in [`main.rs`](../../apps/native/src/main.rs). Each prints one line of JSON.

- `roadie --set-key <claude|openai|gemini|openrouter> [--verify]` — reads one API key strictly from `stdin` (never argv), validates it, saves it in the OS Keychain, optionally checks auth live, and prints a secret-free JSON status object.
- `roadie --check-setup` — prints a secret-free JSON report of OS Keychain key presence, subscription CLI status and connected MCP apps.
- `roadie --connect-mcp [all|claude-desktop|antigravity|cursor|vs-code]` — atomically writes `roadie-mcp` entries into the settings files of these apps and keeps a `.roadie.bak` backup. With `all`, an app whose settings folder does not exist is skipped. Spaces and hyphens in a name do not count, and a name that fits no app ends with `"ok": false` and the names to choose from. Claude Code and Codex are not among them: they have a command of their own, which the page **Connect an AI app** shows.
