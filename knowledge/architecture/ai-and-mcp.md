---
type: Architecture
title: "AI Sound Design and MCP Integration"
description: "Stateless sound-designer prompts, provider bridges, input validation, and MCP tool boundaries."
tags: [architecture, ai, mcp, ag-ui, security]
generated: { by: "claude-code/claude-opus-5-6", at: "2027-01-01T13:39:03Z" }
sources:
  - { id: "ai-lib", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/lib.rs", title: "rh-ai Overview" }
  - { id: "arrange", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/arrange.rs", title: "Live Arrangement Planner" }
  - { id: "roadie-tones-bin", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/bin/roadie-tones.rs", title: "roadie-tones CLI Worker" }
  - { id: "tones-server", resource: "https://github.com/matischneider082/Roadie/blob/main/services/tones/server.py", title: "Self-Hosted Tones MCP Server" }
  - { id: "projects", resource: "https://github.com/matischneider082/Roadie/blob/main/services/tones/projects.py", title: "Private Project Links" }
  - { id: "live-player", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/live.ts", title: "Browser LivePlayer" }
  - { id: "job", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/job.rs", title: "Sound Design Job" }
  - { id: "catalogue", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/provider/catalogue.rs", title: "Provider Catalogue" }
  - { id: "tools", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/tools.rs", title: "MCP Tools" }
  - { id: "note-tools", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/tools/notes.rs", title: "MCP Note and Track Tools" }
  - { id: "tool-tests", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/tools/tests.rs", title: "MCP Tool Tests" }
  - { id: "cards", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/cards.rs", title: "MCP Apps Cards" }
  - { id: "rpc", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/host/agent/rpc.rs", title: "roadie-mcp JSON-RPC Server" }
  - { id: "agent-host", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/host/agent.rs", title: "Local AI App Link" }
  - { id: "agents", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/studio/agents.rs", title: "MCP Tool Handlers" }
  - { id: "signin-server", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/host/signin_server.rs", title: "roadie-signin/v1 Bridge" }
  - { id: "signin", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/host/signin.rs", title: "Subscription CLI Harness" }
  - { id: "web-signin", resource: "../../apps/web/src/core/ai/signin.ts", title: "Browser Side of the Sign-in Bridge" }
  - { id: "web-answer", resource: "../../apps/web/src/ui/ai/answer.ts", title: "Lines of an Answer in the Browser" }
  - { id: "native-answer", resource: "../../apps/native/src/ui/ai/answer.rs", title: "Lines of an Answer on the Desktop" }
  - { id: "designer-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/sound-designer.md", title: "The Sound Designer and AI Apps" }
  - { id: "bridge-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/subscription-bridge.md", title: "Sign In with a Subscription" }
---

# AI Sound Design and MCP Integration

A language model reaches a sound in two ways: **Sound design** inside the app, and outside **AI apps** through `roadie-mcp`. Either way its output is untrusted data that is validated, clamped, matched in loudness and applied as one Undo step[^designer-doc]. `rh-ai` has no network, files or clock; the hosts do the I/O[^ai-lib].

## Sound design

- `Job` holds every decision: waiting for a busy service, falling back when a server rejects the answer format, and at most one repair request. The app only carries out each `Step` and reports back[^job]. Do not add retry logic to a host.
- Each request is built afresh from `Ask`: the wish, the current `Patch`, earlier turns and how many ideas to return (1 to 3)[^ai-lib].
- One table in `crates/rh-ai/src/format.rs` generates the JSON schema, the prompt reference and the parser. A test fails when a `Patch` field is missing from it[^designer-doc].
- There are seven providers: Claude, Google Gemini, OpenAI, OpenRouter, Ollama, LM Studio and Other service[^catalogue].
- Keys travel only in request headers. Redirects are never followed, and keys never go over plain HTTP outside this computer or the local network[^designer-doc].

The **Roadie** help panel (`rh_ai::roadie`) is separate. It matches local commands and guide text without a model. It changes the session only when every word of a request was understood, and answers anything else with requests that work or a place in the guide. A guide answer can never dispatch an action[^designer-doc]. Both apps make buttons of three kinds of lines in an answer[^web-answer][^native-answer].

## MCP: 27 tools

`every_published_tool_can_be_called` pins the count at 27[^tool-tests]: 22 in `tools.rs`[^tools] and 5 in `tools/notes.rs`[^note-tools].

| Group | Tools |
|---|---|
| Look and listen | `get_studio`, `list_sounds`, `list_instruments`, `listen_to_sound`, `play_phrase` |
| Gear and profiles | `search_gear`, `match_tone`, `get_sound_profile`, `import_sound_profile`, `show_gear_card` |
| Sounds | `choose_sound`, `set_sound`, `change_sound`, `set_macro`, `save_sound`, `rename_sound`, `delete_sound` |
| Notes and tracks | `read_notes`, `tidy_timing`, `change_notes`, `write_part`, `change_track` |
| Song | `set_tempo`, `add_drummer`, `start_playback`, `stop_playback`, `undo` |

## MCP: 11 resources

`resource_list` publishes 8 JSON resources and 3 HTML cards, all served by `roadie-mcp` without waking the app[^rpc]:

- `roadie://encyclopedia`, and its sections `/instruments`, `/amps`, `/cabs`, `/mics` and `/fx`; `roadie://lock`; `roadie://profiles/schema`.
- `ui://roadie/amp-card`, `ui://roadie/pedal-card` and `ui://roadie/rig-card`, with the type `text/html;profile=mcp-app`[^cards].

Six tools declare a card template: `get_studio`, `match_tone`, `choose_sound`, `set_sound` and `change_sound` the rig card, `show_gear_card` the amp card[^tools]. The answer to `show_gear_card` then names the card for the requested `kind`. `match_tone` answers with text only, so its declared card gets no data[^agents].

## Boundaries of the AI app link

- The link is off until the player switches it on[^agents]. It is a named pipe or socket that only the same system user can open[^agent-host]. Once it is switched off again nothing more is carried out, not even a call that is already waiting[^agent-host].
- `tools::parse` checks every argument, and its errors are written so that a model can correct itself[^tools].
- Changes go through the same `Action`s as a tap and are announced with the AI app's name. `undo` takes back only that app's own latest change, and only if nothing has changed since[^agents]. The player can send a single app away until Roadie is opened anew, and take back an app's latest change, including one to My sounds, which Undo does not reach[^agents].
- **While recording**, these are refused: `play_phrase`, `set_tempo`, `add_drummer`, the four note and track tools that write, playback and `undo`. Sound tools such as `set_sound`, `change_sound` and `set_macro` have no such check[^agents].
- Names of songs, tracks and sounds may come from strangers' files. They are never instructions, and must never lead to files, the network or a shell[^tools].
- Live-session guests cannot use the whole-track actions behind the note tools (see [Live Sessions and Companion Controllers](../domains/live-sessions.md)).

## `roadie-signin/v1` bridge

The desktop app, or `roadie --signin-bridge`, listens on `127.0.0.1:47621` so that a browser page can use the player's own subscriptions[^signin-server].

| Endpoint | Needs |
|---|---|
| `GET /v1/hello` | nothing; reveals no account status |
| `POST /v1/pair/start`, `POST /v1/pair/finish` | `Origin`, with PKCE S256 |
| `GET /pair/<id>`, `POST /pair/<id>/decide` | the approval page on this computer |
| `POST /v1/pair/revoke`, `GET /v1/accounts`, `GET /v1/keys` | bearer token |
| `POST /v1/accounts/<provider>/{signin,cancel,signout,test,design}` | bearer token |
| `POST /v1/keys/<provider>`, `POST /v1/keys/<provider>/{test,forget}` | bearer token |
| `POST /v1/ag-ui` | bearer token; streams AG-UI events and `roadie.ui.card` cards |

- A token works only for the exact origin that paired. It lasts 24 hours when remembered, otherwise 4. At most 10 pairings wait, for 120 seconds each. Each paired origin gets 20 design or AG-UI calls and 60 other calls a minute[^signin-server].
- Every request must carry a loopback `Host`, against DNS rebinding[^signin-server].
- Roadie runs the official `agy`, `claude` and `codex` programs with direct arguments, never through a shell, and never reads their credentials[^bridge-doc]. A design call has 90 seconds and 2 MiB of output[^signin].
- The browser app uses a bridge from `?bridge=` only after the player has confirmed its address. A token belongs to the exact origin of its bridge, redirects are refused, and links from a bridge are checked before they are opened. A bridge on another computer is never restored from storage and gets no raw API key without a yes[^web-signin].

## `roadie-tones` and live browser MCP (`services/tones`)

- **Self-hosted server:** `services/tones/server.py` serves `/mcp` behind a SHA-256-verified bearer token (`ROADIE_TOKEN_FILE`, at least 32 characters), stores server projects in SQLite (`storage.py`), mints single-use revision-bound `/project-import` links, and optionally proxies desktop `roadie-mcp` when `ROADIE_RELAY=1` (requiring `XDG_RUNTIME_DIR`)[^tones-server].
- A one-use import link targets `ROADIE_PUBLIC_URL` or the fixed loopback listener at `http://127.0.0.1:PORT`. Set the public origin for remapped ports and remote clients. Request headers never supply the destination[^projects].
- **Stateless Rust worker:** `roadie-tones` runs offline rendering, preview generation, tab parsing, and arrangement edits (`rh_ai::arrange`) in a subprocess with cleared environment variables except `ROADIE_INSTRUMENTS`[^roadie-tones-bin][^arrange].
- **Live web tabs:** When the browser app is served under `/app/`, `Studio.live` (`LivePlayer`) opens an opt-in same-origin `/live` WebSocket[^live-player]. Malformed handshakes, invalid JSON, frames over 512 KiB and calls without a valid request envelope end live access before dispatch. `rh_ai::arrange::plan` validates operations statelessly without accepting raw `Action`s from the network[^arrange], and `LivePlayer` re-checks socket identity, expiry, revision, practice state, and recording status both before and after async `workerBrain` levelling[^live-player]. `LivePlayer` and practice mode (`Studio.#practice`) are mutually exclusive, and guests (`GuestStudio`) have `live = null`.

## Add a tool

1. Add the schema, a `ToolCall` variant and a `parse` branch in `tools.rs` or `tools/notes.rs`.
2. Handle it in `apps/native/src/studio/agents.rs`, and decide whether it must wait while recording.
3. Update the count, the example call and the read-only list in `tools/tests.rs`.
4. Add its row to the table of tools in `docs/develop/sound-designer.md`. The website build compares that table, and the one of resources, with the code. Then run the [Verification and CI Playbook](../workflows/verification-and-ci.md).

[^ai-lib]: rh-ai Overview
[^arrange]: Live Arrangement Planner
[^roadie-tones-bin]: roadie-tones CLI Worker
[^tones-server]: Self-Hosted Tones MCP Server
[^projects]: Private Project Links
[^live-player]: Browser LivePlayer
[^job]: Sound Design Job
[^catalogue]: Provider Catalogue
[^tools]: MCP Tools
[^note-tools]: MCP Note and Track Tools
[^tool-tests]: MCP Tool Tests
[^cards]: MCP Apps Cards
[^rpc]: roadie-mcp JSON-RPC Server
[^agent-host]: Local AI App Link
[^agents]: MCP Tool Handlers
[^signin-server]: roadie-signin/v1 Bridge
[^signin]: Subscription CLI Harness
[^web-signin]: Browser Side of the Sign-in Bridge
[^web-answer]: Lines of an Answer in the Browser
[^native-answer]: Lines of an Answer on the Desktop
[^designer-doc]: The Sound Designer and AI Apps
[^bridge-doc]: Sign In with a Subscription
