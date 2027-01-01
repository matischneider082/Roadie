---
type: Architecture
title: "Crate Graph and Core Architecture"
description: "Shared Rust workspace boundaries, wire contracts in `rh-model`, practice playback, native/WASM host separation, how hosts keep a song the core refuses, and how they keep one that changes somewhere else."
tags: [architecture, rust, wasm, workspace, contracts]
generated: { by: "claude-code/claude", at: "2027-01-01T03:20:12Z" }
sources:
  - { id: "practice-wasm", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-wasm/src/play_song.rs", title: "Practice WASM interface" }
  - { id: "practice-lib", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-practice/src/lib.rs", title: "Practice song and chart" }
  - { id: "workspace-manifest", resource: "https://github.com/matischneider082/Roadie/blob/main/Cargo.toml", title: "Cargo Workspace Manifest" }
  - { id: "native-manifest", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/Cargo.toml", title: "Desktop App Manifest" }
  - { id: "ai-manifest", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/Cargo.toml", title: "rh-ai Manifest" }
  - { id: "wasm-manifest", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-wasm/Cargo.toml", title: "rh-wasm Manifest" }
  - { id: "model-lib", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-model/src/lib.rs", title: "rh-model Shared Vocabulary" }
  - { id: "session-sections", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/src/sections.rs", title: "Sections of a song" }
  - { id: "session-chosen", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/src/chosen.rs", title: "Edits of several regions, and the clipboard" }
  - { id: "session-lib", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/src/lib.rs", title: "rh-session Document Layer" }
  - { id: "wasm-lib", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-wasm/src/lib.rs", title: "rh-wasm C Interface" }
  - { id: "jam-messages", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/messages.rs", title: "Live Session Wire Messages" }
  - { id: "fits-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/how-it-fits-together.md", title: "How It Fits Together" }
  - { id: "web-library", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/library.ts", title: "Browser Song Library" }
  - { id: "web-storage", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/storage.ts", title: "Browser Storage" }
  - { id: "web-studio", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/studio.ts", title: "Browser Studio" }
  - { id: "native-files", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/files.rs", title: "Desktop Files and Recovery" }
  - { id: "native-studio", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/studio.rs", title: "Desktop Studio" }
  - { id: "add-instrument-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/add-an-instrument.md", title: "Add an Instrument" }
---

# Crate Graph and Core Architecture

Everything musical is written once, in Rust. The desktop app links the crates directly and the browser app runs the same code as WebAssembly, which is why both sound the same and open each other's songs[^fits-doc].

## Members and direct dependencies

The workspace is `crates/*` plus `apps/native`: 13 crates and one app package called `roadie`[^workspace-manifest]. `apps/web` and `site` are npm projects outside it.

| Crate | Job | Normal dependencies on workspace crates |
|---|---|---|
| `rh-model` | Types only: song, sound, actions, engine messages | none |
| `rh-lab` | Measures and pictures rendered audio | none |
| `rh-dsp` | Voices, effects, factory presets, encyclopedia, lockfile | `rh-model` |
| `rh-guitar` | MIDI bytes into clean notes, chord names | `rh-model` |
| `rh-tuner` | Pitch from bend messages or from sound | `rh-model` |
| `rh-jam` | Live-session rules | `rh-model` |
| `rh-engine` | Transport, sequencer, mixer, offline render | `rh-model`, `rh-dsp`, `rh-guitar` |
| `rh-session` | Document, undo, recording, files | `rh-model`, `rh-dsp`, `rh-engine` |
| `rh-practice-audio` | Local audio decoding, analysis and stretching | none |
| `rh-practice` | Practice charts, MIDI import, fitting a part to an instrument, guide rendering and judgement | `rh-model`, `rh-dsp`, `rh-engine`, `rh-session`, `rh-practice-audio` |
| `rh-ai` | Sound design, MCP tools, derivations, `roadie-tones` worker | `rh-model`, `rh-dsp`, `rh-session`, `rh-guitar`, `rh-lab` |
| `rh-pack` | Build tool for `.rhpack` files | `rh-model`, `rh-dsp`, `rh-lab` |
| `rh-wasm` | C interface for the browser | `rh-model`, `rh-dsp`, `rh-guitar`, `rh-engine`, `rh-session`, `rh-ai`, `rh-tuner`, `rh-practice` |
| `roadie` | Desktop app | every crate above except `rh-pack`, `rh-wasm` and the transitive `rh-practice-audio` |

- `rh-dsp`, `rh-engine` and `rh-session` also use `rh-lab`, but only as a dev-dependency.
- `rh-lab` calls itself "development only", yet it ships: `rh-ai` measures with it at run time, so it reaches both apps, including through `rh-wasm`[^ai-manifest].
- `rh-jam` is not in `rh-wasm`[^wasm-manifest]. Browser guests implement their side in TypeScript under `apps/web/src/core/jam`, so a protocol change means two implementations (see [Live Sessions and Companion Controllers](../domains/live-sessions.md)).

The practice crates take a project snapshot or local bytes and never dispatch edits. The shared `Practice*` types describe a transient chart and run, separate from the saved project format. Native links the player directly and the browser uses private worker and scoring instances of the WASM module[^practice-lib][^practice-wasm].

## Layering rules

- **Interfaces hold no musical logic.** They dispatch an `Action` and draw `SessionView` and `EngineStatus`. When both apps need the same `if`, it belongs in `rh-session`[^fits-doc].
- **Deciding crates own no network, files or clock.** The host passes in bytes, time and randomness, and gets back what to do[^fits-doc]. Keep new I/O in `apps/native/src/host` or `apps/web/src/core`.
- **One way from edit to engine.** Every change ends in `Session::commit`, which compares the project with the last snapshot, stores an undo step and derives the fewest `EngineCmd`s. Undo and redo use the same comparison[^session-lib]. Never send an engine command beside an edit; document and engine would drift apart.
- **Several regions or a whole section are one action.** `Chosen` names either, and never both. The clipboard is content held in `Session`, because the ids are gone after a cut[^session-chosen]. A section is a mark in time and a slice of every track, not a list of regions: a drum loop may run through the whole song. Regions replace what they land on, sections make room[^session-sections].
- **Never write out a loop without counting first.** A file of a few kilobytes, or a guest with one track, can make loops of billions of notes. `Losses::write` counts what one edit writes out, and `within_reason` refuses the edit when it is more than a song can hold. Compare only the repeats near a cut[^session-chosen].
- **A new field of a song has five more places** that the compiler does not all point out: `Head` in `history.rs`, `repair.rs`, the browser's `delta.rs`, the live-session diff in `rh-jam/src/song.rs` and the guest page's check in `apps/web/src/core/jam/messages.ts`.
- **Untrusted sounds** pass through `rh_session::sanitize` before anything else sees them[^session-lib].

## `rh-model` is the wire contract

- JSON is camelCase, and enums that carry data have a `type` tag[^model-lib]. Songs, both apps, language models and live sessions share these types.
- `PROJECT_VERSION` is still 1. `sections` has a default, so older songs open as they are. An older build plays a song with sections, but leaves them out when it saves. A higher version would have made it refuse the song.
- `apps/web/src/core/types` is generated by `ts-rs`. Do not edit it by hand.
- **Give `TS_RS_EXPORT_DIR` an absolute path.** `ts-rs` resolves a relative one against the crate being tested, so `apps/web/src/core/types` on its own silently writes to `crates/rh-model/apps/web/src/core/types` and leaves the real bindings stale. From the repository root[^add-instrument-doc]:

```bash
TS_RS_EXPORT_DIR="$PWD/apps/web/src/core/types" cargo test -p rh-model --features ts
```

```powershell
$env:TS_RS_EXPORT_DIR = "$PWD/apps/web/src/core/types"; cargo test -p rh-model --features ts
```

- Fresh output has trailing spaces that the checked-in files lack. A diff of only those is not drift.
- Live-session types share the folder but come from `cargo test -p rh-jam --features ts`. That run writes the `rh-model` types too, so export to an empty folder and copy the new files[^jam-messages].
- No GitHub Actions step regenerates or compares bindings, so check the diff yourself.

## The WebAssembly boundary

- `rh-wasm` exposes plain C functions without wasm-bindgen, because one `roadie.wasm` has to run both on the page (session) and inside an AudioWorklet (engine). Only `apps/web/src/core/wasm.ts` calls them[^wasm-lib].
- Session exports also cover live MCP validation/application (`rh_session_transport`, `rh_session_live_plan`, `rh_session_live_apply`), on-demand factory/song sound lookup (`rh_sound`), local Roadie commands (`rh_session_roadie`), and on-device composition (`rh_styles`, `rh_understand`, `rh_compose`)[^wasm-lib].
- Any call may grow the memory and detach JavaScript views. Read `memory.buffer` again after every call[^wasm-lib].
- Handles count from 1; 0 is never valid. An unknown handle is reported, not followed[^wasm-lib].
- A panic is a trap. That instance is finished, apart from `rh_panic_ptr` and `rh_panic_len`, which need `rh_init` to have run first[^wasm-lib].

## A song the core does not open

`Action::LoadProject` can be refused, for a higher `version` or damaged JSON. The session then keeps the song it has, leaves `revision` alone and says why in `view.notice`[^session-lib]. Hosts save by themselves, so whatever is open next must never be written over the refused song:

- **Browser:** `Library.restore()` only names the last song. `library.current` becomes its id through `startNew(id, project, savedAt)` after the core has opened it, at the start as well as from **Your songs**[^web-library][^web-studio].
- **Compare `revision` within one `SessionCore` only.** After a crash the rebuilt session counts from the start, so a different number does not mean that a song was opened[^web-studio].
- **Crash recovery:** when the song cannot be put back, `#recover` goes on with a new id, and with the settings of the device[^web-studio].
- **Desktop:** `Recovery::set_aside` gives a whole song a file that can be opened like any other, and keeps a damaged recovery file as it is. While that fails, `recovery_writable` is false and `write_everything` leaves the file alone[^native-files][^native-studio].

## A song that changes somewhere else

Song folders are shared between computers, and browser storage between tabs. A host never saves over a version it has not seen, never brings back a song that was deleted, and never leaves a song whose changes are not safe without saying so. When in doubt it keeps both.

- **Core:** `NewProject` and `LoadProject` are refused from the moment a take is asked for, which includes the count-in and the wait for the first note. `revision` stays and `view.notice` says why[^session-lib].
- **Browser, which version:** `Storage.saveSong` compares the `savedAt` of the entry with the one this page has seen, inside the transaction that writes. The text is read only when they differ. If it is unseen, or the entry is gone, the song goes under another id. `studio.currentSong` changes then; `studio.opened` changes only with another song[^web-storage][^web-studio].
- **Browser, leaving a song:** use `replaceSong`, `create`, `openFile` or `openSaved`. They are true only when that song is open, and `studio.said` has the reason when it is not. `Library` counts changes; ask `isSafe(change)`, never whether something is waiting to be saved, because two callers can wait behind the same failing save[^web-library][^web-studio].
- **Browser, settings:** tabs share them. After the core has taken them, `settingsTaken(settings)` notes each of My sounds, and a save writes only those this page has changed since. A sound changed in two tabs is kept under a second id, `my-` and a random part[^web-library].
- **Browser, notices:** show `studio.said`, a new object each time something is said. Comparing the words of `view.notice` hides a notice that is said twice[^web-studio].
- **Desktop:** `Seen` is the length and FNV-1a 64 hash of what the app last read or wrote in a song's file, and is kept in `Recovery` too. The clerk looks again before it replaces or removes that file, decides where the song goes and answers `Saved` or `NotSaved`, both with the file the song belongs to now. **Save as** replaces what the player has agreed to[^native-files].
- **Desktop, at the start:** `Look` waits at most 0.8 s for the last song's file. When nobody can tell what it holds, the song counts as unsaved[^native-files][^native-studio].

## The desktop package

- `roadie` builds two programs: `roadie` (the default) and `roadie-mcp`, which AI apps start[^native-manifest] (see [AI Sound Design and MCP Integration](./ai-and-mcp.md)).
- Windows has its own audio code. The feature `portable-audio` swaps in the `cpal` path that macOS and Linux use, to try it on Windows[^native-manifest].
- `rh-dsp` and `rh-engine` are optimised in debug builds so audio keeps up. The `anthropic` crate is deliberately not optimised, even in release builds[^workspace-manifest].

## Before you change a shared type

1. A new `Action` is host-only in live sessions until `crates/rh-jam/src/rights.rs` says otherwise. Decide on purpose.
2. A new `Patch` field needs a neutral `#[serde(default)]`, a row in `crates/rh-ai/src/format.rs`, and a new lockfile (see [Presets, Encyclopedia, and Derivations](../domains/presets-and-derivations.md)).
3. A new `EngineCmd` must stay free of allocation on the audio thread (see [Audio and MIDI Pipeline](./audio-and-midi.md)).
4. Regenerate bindings, rebuild the core with `npm run wasm`, then run the checks in [Verification and CI Playbook](../workflows/verification-and-ci.md).

[^workspace-manifest]: Cargo Workspace Manifest
[^native-manifest]: Desktop App Manifest
[^ai-manifest]: rh-ai Manifest
[^wasm-manifest]: rh-wasm Manifest
[^model-lib]: rh-model Shared Vocabulary
[^session-lib]: rh-session Document Layer
[^session-sections]: Sections of a song
[^session-chosen]: Edits of several regions, and the clipboard
[^wasm-lib]: rh-wasm C Interface
[^jam-messages]: Live Session Wire Messages
[^fits-doc]: How It Fits Together
[^add-instrument-doc]: Add an Instrument
[^practice-lib]: Practice song and chart
[^web-library]: Browser Song Library
[^web-storage]: Browser Storage
[^web-studio]: Browser Studio
[^native-files]: Desktop Files and Recovery
[^native-studio]: Desktop Studio
[^practice-wasm]: Practice WASM interface
