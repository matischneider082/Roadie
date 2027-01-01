# The sound designer and AI apps

There are two ways for a language model to work with Roadie: **Sound design** inside the app, and external **AI apps** connected over the Model Context Protocol (`roadie-mcp`). In both paths, everything a model sends is untrusted data: it is validated against the schema, clamped into range, matched in loudness, and committed as a single Undo step.

## The local assistant

The Roadie button opens a local command and guide panel. The shared Rust module `rh_ai::roadie` accepts a bounded request and returns an ordered subset of [AG-UI events](https://github.com/ag-ui-protocol/ag-ui/blob/main/docs/sdk/js/core/events.mdx). Both hosts call it in process. There is no AG-UI network server. Tool arguments describe typed session actions. A guide answer is display text and can never dispatch an action. The local transcript stays separate from model prompts.

To teach it a command, add the words to `roadie/commands/said.rs` and what they do to `roadie/commands.rs`, validate all arguments before the first edit and return steps using existing session actions. A request has to be understood to its last word, or nothing is done. What is answered then is in `roadie/commands/unsure.rs`. Put the sentence into the tables of `roadie/commands/tests.rs`: one for what has to work, one for what must not be mistaken for a command. A question for the guide goes into the table in `roadie/guide.rs`. To improve a guide answer, edit the matching guide heading and its first paragraph, then rebuild both apps.

Three kinds of lines in an answer can be tapped in both apps: requests in “…”, `Guide · Title · Heading`, and `Sound design · “…”`. See [`answer.ts`](../../apps/web/src/ui/ai/answer.ts) for the browser and [`answer.rs`](../../apps/native/src/ui/ai/answer.rs) for the desktop, whose test reads the answers of the core.

Two commands do more than set a value. `roadie/timing.rs` asks `find_timing` in `rh-session` for the rhythm of a track and dispatches `FixTiming`, which only sets `Region::quantize`. `roadie/effects.rs` holds the words an effect can be described with: to teach it one, add a line to `WORDS`. Its result is an ordinary `Patch` for `SetSound`, matched in loudness to the sound before. `crates/rh-ai/tests/roadie_core.rs` and `crates/rh-session/tests/timing.rs` listen to what comes out of both.

## Sound design

The app sends a player's prompt to the service they configured, and parses one to three playable sounds from the reply.

- [`crates/rh-ai`](../../crates/rh-ai) holds everything except network I/O: system instructions, the JSON schema, parsing and repairing model replies, offline loudness matching and acoustic measurement (`listen.rs`), content-addressed `roadie-derivation/v1` profiles (`repro.rs`), gear encyclopedia search and rig matching (`encyclopedia.rs`), and each provider's wire format (`provider/`).
- `Job` drives the conversation state machine: timeouts, retrying without optional schema features a server rejects, and at most one repair turn when a reply is malformed. Both apps only execute its steps.
- A reply yields one to three sounds, matching the player's choice. A request launched from **Which song?** starts with `"The sound of <title>"`, and keeping a result names it after the song title.
- One table in [`crates/rh-ai/src/format.rs`](../../crates/rh-ai/src/format.rs) describes every field of `Patch` (including `dirt`, `bypass`, `pickup`, `palmMute`, `amp`, `ampMod`, `cab`, `mic`, `comp`, `gate`, `echoKind`, `preEcho` and `spaceKind`). The JSON schema, prompt reference and parser are all generated from it, and a test fails if any `Patch` field is missing.

The seven catalogue entries in `provider/catalogue.rs` are **Claude** (via Anthropic's SDK, or on desktop via local CLI authentication with **Use this computer's Claude sign-in**), **OpenAI**, **Gemini**, **OpenRouter**, **Ollama**, **LM Studio** (requires **Enable CORS** in LM Studio when used from the browser app), and **Other service** (any OpenAI-compatible endpoint, with an optional key). Redirects are never followed, and API keys are never sent over plain HTTP outside `localhost` or a local network.

### Keys

The desktop app stores API keys in the operating system's credential store; on Linux systems without one, keys stay in memory only and the player is told. The browser app keeps keys in memory by default and offers to remember one only on a dedicated origin not shared with other sites (never on `github.io`). Keys are placed solely in request headers and wiped from memory on drop — never written into songs, sounds, profiles, settings, logs or error messages. Keep it that way, and add a test whenever touching credential code.

## AI apps (`roadie-mcp`)

`roadie-mcp` (`apps/native/src/bin/roadie-mcp.rs`) is a small companion binary spawned by local AI clients (**Claude Code**, **Claude Desktop**, **Antigravity**, **Cursor**, **VS Code**). It speaks the [Model Context Protocol](https://modelcontextprotocol.io) over stdio, serves static `roadie://` resources directly in-process, and forwards live studio tool calls to the running desktop app over a local-only pipe/socket restricted to the current OS user.

- The local connection is off until the player switches it on in Roadie. Once it is switched off, nothing more is carried out, not even a call that is already waiting.
- Tools reach sounds, gear retrieval, reproducible sound profiles, tracks, notes, tempo, drummers and offline audio measurements. They cannot read or write arbitrary files, API keys or system settings.
- Every change is announced in the app with the connected AI client's name.
- An AI client can undo only its own most recent change, and only if the player has made no edits since.
- The player can send a single app away, which then can neither read nor change anything, and take back its latest change, also one to My sounds.
- While a recording is in progress, calls that play a phrase or change notes, tracks, the tempo or playback are refused, and so is undo. Sounds can still be changed.

### The MCP tools

[`tools.rs`](../../crates/rh-ai/src/tools.rs) defines the tools for the studio, gear, profiles, sounds and transport. Those for notes and tracks have [a table of their own](#tools-for-notes-and-tracks). The build of the website compares both tables with the code.

| Tool | What it does |
|---|---|
| `get_studio` | Read tracks, note counts, armed track, current `Patch`, tempo, transport state and connected MIDI controller |
| `list_sounds` | List factory presets and the player's saved sounds ("My sounds"), filtered by `category` or `search` |
| `list_instruments` | List recorded `.rhpack` instruments available to `sampled` voices |
| `show_gear_card` | Show an interactive amp, pedal or rig card in an app that supports MCP Apps, by `kind` (`amp`, `pedal`, `rig`) and optional `pedal` |
| `search_gear` | Search `encyclopedia.json` (instruments, amps, cabs, mics, pedals), locked factory derivations and "My sounds" by `kind`, `family`, `tag`, `id`, free-text `query` or acoustic bounds (`minWarmth`, `maxBrightnessHz`, `minSustain`) |
| `get_sound_profile` | Return the `roadie-derivation/v1` profile (config, SHA-256 hashes, `Heard` metrics and `0..=100` stats) for a track or `soundId` |
| `import_sound_profile` | Verify hashes and bounds, sanitise, level, check metric drift and save a `roadie-derivation/v1` profile or `.rhsound.json` object (up to 512 KB) into "My sounds", optionally equipping it on a track |
| `match_tone` | Rank the top 3 locked factory presets and recommend a concrete amp, mod, cab, mic, dirt, comp, echo, space and pickup rig from target acoustic metrics (`brightnessHz`, `decaySecs`, `lowDb`, `midDb`, `highDb`, `attackMs`, `warmth`, `sustain`) and/or `query` words and `tags` |
| `choose_sound` | Load an existing factory or saved sound onto a track by `id` |
| `set_sound` | Build a complete new `Patch`, level its loudness, put it on a track and report how it measures |
| `change_sound` | Modify selected fields of a track's current sound in one call, level it and report audible differences |
| `set_macro` | Set one of the six macro controls (`Tone`, `Drive`, `Motion`, `Space`, `Echo`, `Sustain`) from `0` to `100` |
| `listen_to_sound` | Render a short phrase silently offline and return acoustic measurements (plus an optional spectrogram PNG when `picture: true`) |
| `save_sound` | Save a track's current sound into "My sounds" with an optional new `name` and `blurb` |
| `rename_sound` | Rename one of the player's saved sounds |
| `delete_sound` | Remove one of the player's saved sounds (existing songs keep their embedded copy) |
| `play_phrase` | Audition up to 64 notes (within 15 s, velocity capped at 80) or a default test phrase through the speakers |
| `set_tempo` | Set song tempo in BPM (`40..=240`) |
| `add_drummer` | Add an 18-groove drum pattern (`1..=64` bars, default `8`) |
| `start_playback` | Start transport playback from the playhead |
| `stop_playback` | Stop transport playback |
| `undo` | Undo the AI client's own latest change |

### Tools for notes and tracks

They are defined in [`tools/notes.rs`](../../crates/rh-ai/src/tools/notes.rs).

| Tool | What it does | The `Action` behind it |
|---|---|---|
| `read_notes` | Read bars beat by beat: intended grid beat, millisecond offset, MIDI key, length, velocity and detected chords | none |
| `tidy_timing` | Quantise grid, strength, swing, millisecond lay-back (`behind`), strum `roll` and ghost-touch cleanup across all or selected bars | `TidyTrack` |
| `change_notes` | Move, resize, re-pitch, re-velocity or delete individual notes by `id` | `EditNotes` |
| `write_part` | Write notes onto a new track with a chosen sound, optionally muting the original track | `AddPart` |
| `change_track` | Set track `name`, `mute`, `solo` or `volume` | `SetTrack` |

- Models work in bars, beats, note names and milliseconds. `tools/notes.rs` converts to and from ticks using identical field names so read lines can be edited and sent back.
- `read_notes` reports what is actually heard — tidied, transposed and unrolled across loop repeats. Edits in [`crates/rh-session/src/notes.rs`](../../crates/rh-session/src/notes.rs) start from that heard timing and turn off region-level **Tidy timing** when moving notes explicitly.
- Notes within 45 ms of one another (up to 150 ms total span) are grouped as one strum, sharing a beat anchor and moving together.
- Each tool call is a single Undo step regardless of how many regions it touches.
- Replies cap at 32 bars and 400 notes per call (repeated bars are referenced rather than duplicated); write calls cap at 500 note edits or 1,000 new notes.
- Guests and companion controllers in a live session cannot dispatch these actions: [`crates/rh-jam/src/rights.rs`](../../crates/rh-jam/src/rights.rs) classifies them as `Touches::Host`.

### The MCP resources

[`roadie-mcp`](../../apps/native/src/host/agent/rpc.rs) serves JSON resources and [interactive HTML cards](../../crates/rh-ai/src/cards.rs) from embedded data without waking the UI thread. Use `resources/list` to find them and `resources/read` to fetch one.

| Resource URI | Contents |
|---|---|
| `roadie://encyclopedia` | Full 102-entry gear encyclopedia JSON (`instruments`, `amps`, `cabs`, `mics`, `fx`) |
| `roadie://encyclopedia/instruments` | Sourced instrument entries across guitars, basses, drums, keyboards and horns |
| `roadie://encyclopedia/amps` | Sourced amplifier head entries with matched cabs, power classes and circuit mods |
| `roadie://encyclopedia/cabs` | Sourced loudspeaker cabinet entries and voicing stats |
| `roadie://encyclopedia/mics` | Sourced studio microphone and placement entries |
| `roadie://encyclopedia/fx` | Sourced dirt, compressor, echo, space and motion pedal entries |
| `roadie://lock` | Content-addressed `roadie-derivation/v1` preset lockfile (`crates/rh-dsp/presets/lock.json`) covering 100% of factory sounds |
| `roadie://profiles/schema` | JSON schema, RFC 8785 canonical hash rules, `Heard` metric definitions and `0..=100` stat formulas for `roadie-derivation/v1` |
| `ui://roadie/amp-card` | Amp controls, cabinet and microphone |
| `ui://roadie/pedal-card` | Pedal controls and bypass switch |
| `ui://roadie/rig-card` | Full pedalboard and six macro controls |

[Cards in AI apps](subscription-bridge.md#cards-in-ai-apps) says what is on each card and how it talks to the app around it.

### Add a tool

A new MCP tool needs a schema and parser branch in [`crates/rh-ai/src/tools.rs`](../../crates/rh-ai/src/tools.rs) (with validation errors phrased so a model can self-correct) and a handler arm in `apps/native/src/studio/agents.rs`. Consider prompt-injection safety first: song, track and preset names may come from untrusted files and must never grant access to files, network calls or shell execution.
