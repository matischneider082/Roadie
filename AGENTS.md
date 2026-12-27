# Roadie

Roadie is a music workstation built around a shared Rust core (`crates/`), a desktop app in egui (`apps/native`), and a React/WebAssembly browser app (`apps/web`).

`CLAUDE.md` symlinks to this file — always edit `AGENTS.md` as the single source of truth. On Windows checkouts created with `core.symlinks=false`, enable Developer Mode and run `git config core.symlinks true` if needed to materialise the symlink.

## Knowledge bundle (OKF v0.3)

- **Read selectively:** before modifying a subsystem, read `knowledge/index.md` or run `node scripts/okf.mjs scan` (frontmatter-only) and open only the 1–2 relevant concepts — never load the whole bundle at once.
- **Check trust and freshness:** inspect `status`, `verified` vs `generated.at`, `stale_after`, and `sources`. When unverified knowledge conflicts with source code, trust the code and update the concept.
- **Maintain on change:** after changing architecture, contracts, invariants, CI/test commands, or policies, update the matching `knowledge/` concept(s), affected `index.md`, and `knowledge/log.md` (set `generated: { by: "<tool>/<model>", at: "<UTC RFC 3339 Z>" }`; never fabricate `verified` or `stale_after`), then run `node scripts/okf.mjs check --strict`.

## Key commands

### Rust workspace

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### TypeScript bindings (after `rh-model` edits)

```bash
TS_RS_EXPORT_DIR="$PWD/apps/web/src/core/types" cargo test -p rh-model --features ts
```

```powershell
$env:TS_RS_EXPORT_DIR = "$PWD/apps/web/src/core/types"; cargo test -p rh-model --features ts
```

### Factory preset lockfile (after preset edits)

```bash
cargo test -p rh-ai write_preset_lock -- --ignored
```

### Browser app

```bash
cd apps/web && npm run build && npm test
```

- Add `npm run test:look` after UI or layout edits (headless Chrome/Edge, local-only).
- Add `npm run test:guests` after live-session edits (host plus seven Playwright browsers).

### Website, privacy, licences, and OKF

```bash
node site/build.mjs --play apps/web/dist
node .github/scripts/nothing-private.mjs
node scripts/licences.mjs --check
node scripts/okf.mjs check --strict
```

## Non-negotiable invariants

- **Thin interfaces:** `apps/native` and `apps/web` hold no musical logic; shared logic belongs in `crates/rh-session` and the other `crates/`.
- **Real-time audio safety:** the audio thread (`Engine::apply`, `midi`, `process`) never allocates, frees, locks, or panics.
- **Wire contract:** `rh-model` is the wire and UI contract — regenerate TypeScript bindings whenever it changes.
- **Preset lockfile:** regenerate `crates/rh-dsp/presets/lock.json` via `write_preset_lock` after any factory preset edit; never edit hashes by hand.
- **Search parity:** keep song matching identical in `apps/web/src/ui/play/findSongs.ts` and `apps/native/src/ui/play/search.rs`.
- **Docs vs knowledge:** keep `docs/guide/` and `docs/develop/` pure Markdown starting with `# Title` (no YAML frontmatter, no unlisted `.md` files) because `site/build.mjs` validates them; all OKF files live in `knowledge/`.
- **Ingress validation:** validate and clamp all untrusted inputs (songs, sound profiles, `.rhpack`, LLM replies, live-session frames) at ingress; never leak keys or user data.
- **Copy and naming:** use plain British English, sentence case, shared Roadie vocabulary, and original naming (no third-party brands, songs, or artists in sound, file, or feature names; keep Roadie clearly separate from Band Industries tuners).
- **Dependencies and scripts:** add no new Cargo or npm packages without checking `deny.toml` and `node scripts/licences.mjs --check`; keep `.sh` and `.command` files executable (`100755`).
- **Git hygiene:** do not commit or push unless asked; run the relevant checks above and report anything you could not verify.
