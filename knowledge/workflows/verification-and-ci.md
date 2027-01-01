---
type: Playbook
title: "Verification and CI Playbook"
description: "Local test commands, binding and lockfile regeneration steps, and GitHub Actions workflow gates for Roadie."
tags:
  - ci
  - testing
  - verification
  - rust
  - wasm
  - web
generated: { by: "claude-code/claude-opus-5-6", at: "2027-01-01T16:07:14Z" }
sources:
  - id: web-restore
    resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/test/studio.test.ts"
    title: "Browser song restore and autosave checks"
  - id: verify-instruments
    resource: "https://github.com/matischneider082/Roadie/blob/main/scripts/verify-instruments.mjs"
    title: "Instrument Distribution Checks"
  - id: test-yml
    resource: "https://github.com/matischneider082/Roadie/blob/main/.github/workflows/test.yml"
    title: "Test GitHub Actions Workflow"
  - id: audit-yml
    resource: "https://github.com/matischneider082/Roadie/blob/main/.github/workflows/audit.yml"
    title: "Audit GitHub Actions Workflow"
  - id: dep-review-yml
    resource: "https://github.com/matischneider082/Roadie/blob/main/.github/workflows/dependency-review.yml"
    title: "Dependency Review Workflow"
  - id: codeql-yml
    resource: "https://github.com/matischneider082/Roadie/blob/main/.github/workflows/codeql.yml"
    title: "CodeQL Analysis Workflow"
  - id: tests-doc
    resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/tests.md"
    title: "Roadie Developer Tests Guide"
  - id: contributing
    resource: "https://github.com/matischneider082/Roadie/blob/main/CONTRIBUTING.md"
    title: "Roadie Contributing Guide"
  - id: web-pkg
    resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/package.json"
    title: "Browser App Package Manifest"
  - id: site-build
    resource: "https://github.com/matischneider082/Roadie/blob/main/site/build.mjs"
    title: "Static Website Build and Validator"
  - id: build-wasm
    resource: "https://github.com/matischneider082/Roadie/blob/main/scripts/build-wasm.mjs"
    title: "WebAssembly Core Build Script"
---

# Verification and CI Playbook

Use this playbook to select the exact local checks required before finishing a change and to understand every CI gate that blocks merges on `main`[^test-yml][^contributing].

## Core local checks

Use the checks for the files you changed. The pinned toolchain provides `clippy`, `rustfmt` and `wasm32-unknown-unknown`. CI uses Node.js 26 and `npm ci --ignore-scripts`[^test-yml][^contributing].

- **Rust workspace:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (CI adds `--locked`)[^test-yml][^tests-doc].
- **Browser app:** `cd apps/web && npm run build && npm test`. `npm run build` chains `npm run wasm` (`scripts/build-wasm.mjs`), `npm run typecheck` (`apps/web/build/typecheck.mjs`), and `vite build`; `npm test` runs `vitest run --project core`[^web-pkg][^tests-doc].
- **Switching songs.** Wait for the current song to save before opening another, including the first save of a generated song. A failed write must leave its bytes available for retry. Check for a new edit, a different session, pending audio start, a count-in or an armed first note after each wait. Only close the file, score or template picker on success. In `apps/web`, run `npm test -- test/library.test.ts test/studio.test.ts` for failed writes, concurrent saves and recording interlocks[^web-restore].
- **Player upgrades and rollbacks:** restore a readable song in place. A failed restore must keep its original bytes and metadata even after the next change. A fresh song gets its own id until the same session accepts the load and advances its revision. Check this after a second crash during recovery too. In two tabs, verify that a stale edit after another save or deletion gets its own copy. Compare the stored project with the last accepted bytes in the same write transaction. Close older players first because they can still overwrite a newer save. Check with disposable storage before changing the player or its redirect[^web-restore].
- **Website:** after `npm ci --ignore-scripts` in `site/`, run `node site/build.mjs --play apps/web/dist` and `node site/build.mjs --cloud`. The second command checks the standalone cloud site and writes its redirect include outside the public directory[^test-yml][^site-build]. While writing, `node site/build.mjs --lenient --out target/site-try` checks the pages in a few seconds and without the browser app. After a change in `site/`, also run `cd apps/web && npm run test:look -- website`, which builds the website into a folder of its own and visits it on a phone, a tablet and a computer. It opens every address in `site/moved.json` with and without scripts, and looks for every line that `site/download.json` asks for. It is not part of GitHub Actions. `npm test` covers the website's search in `test/website-search.test.ts`[^tests-doc].
- **Privacy, licences, and OKF:** run `node .github/scripts/nothing-private.mjs`, `node scripts/licences.mjs --check`, and `node scripts/okf.mjs check --strict` (see [Privacy, Licensing, and Release Policy](./privacy-and-release.md))[^contributing][^test-yml].

## Regeneration and parity workflows

- **Wire contract (`rh-model`):** after editing types in `crates/rh-model`, regenerate TypeScript bindings from the repository root with an absolute path (`ts-rs` resolves relative paths against `crates/rh-model`): `TS_RS_EXPORT_DIR="$PWD/apps/web/src/core/types" cargo test -p rh-model --features ts` (PowerShell: `$env:TS_RS_EXPORT_DIR = "$PWD/apps/web/src/core/types"; cargo test -p rh-model --features ts`)[^tests-doc] (see [Crate Graph and Core Architecture](../architecture/crate-graph.md)).
- **Factory presets and derivations:** after editing `crates/rh-dsp/presets/`, regenerate `crates/rh-dsp/presets/lock.json` via `cargo test -p rh-ai write_preset_lock -- --ignored`, then verify with `cargo test -p rh-dsp` and `cargo test -p rh-ai`[^tests-doc] (see [Presets, Encyclopedia, and Derivations](../domains/presets-and-derivations.md)).
- **Profiler parity:** `cargo test -p rh-lab` (`profiler_parity_vectors`) and `apps/web/test/measure-profile.test.ts` assert identical acoustic stats and SHA-256 hashes across Rust and TypeScript[^tests-doc].

## Targeted suites and stress tests

- **Browser geometry (`test:look`):** run `cd apps/web && npm run test:look` after UI, pedalboard, search, layout CSS or `apps/web/src/design` changes; it also covers the gear and design pages and the rest of the website, runs headless Chrome/Edge locally and is not part of GitHub Actions (`BROWSER_PATH` and `LOOK_PORT` override defaults)[^tests-doc][^contributing] (see [Interface Rules and Workspace Layout](../domains/interface-and-layout.md)).
- **Live sessions (`test:guests`):** run `cd apps/web && npm run build && npm run test:guests` (requiring Playwright Chromium, Firefox, and WebKit when `GUEST_BROWSERS=chromium,firefox,webkit` is set) after live-session edits[^test-yml][^tests-doc] (see [Live Sessions and Companion Controllers](../domains/live-sessions.md)).
- **Desktop smoke and screenshots:** run `cargo run --release -p roadie -- --offline-check` (no audio device) or `--smoke 3` (real window and low-volume audio). Off-screen PNG capture supports `--smoke 1 --shot <file.png> key=value ...` (forwards all scene keys to `checks.rs`) or `--shot <file.png> --view ...` (only the eight top-level picture flags)[^tests-doc].
- **Full-load stress:** after modifying `rh-engine`, `rh-dsp`, or `rh-wasm`, run `cargo run --release -p rh-engine --example stress -- 10` and `node crates/rh-wasm/examples/stress.mjs 5` to catch audio-thread allocations, panics, clipping, or WASM memory growth[^tests-doc] (see [Audio and MIDI Pipeline](../architecture/audio-and-midi.md)).
- **Self-hosted tones MCP (`services/tones`):** build `cargo build --release --locked -p rh-ai --bin roadie-tones`, then run `uv run --project services/tones --locked python services/tones/test_projects.py` (and `test_server.py` against a running `server.py` instance with `ROADIE_TOKEN_FILE`) after editing `services/tones/` or `rh_ai::arrange`.

## GitHub Actions gates and failure modes

- **`Test` (`.github/workflows/test.yml`):** runs `style` (`nothing-private.mjs`, `.agents/skills` English/no-Han check, `100755` executable check on `*.sh`/`*.command`, `cargo fmt`, `okf.mjs check --strict`, `CLAUDE.md` symlink check), `core` (Windows, macOS, Linux `clippy` + `test --locked`), `web` (Windows, Linux `licences.mjs --check`, web build/test, `site/build.mjs`), and `guests` (Ubuntu with PulseAudio null sink + Playwright). The `all` job (**All tests**) is the single required branch-protection check[^test-yml].
- The Linux web job builds the locked Rust worker and runs `services/tones/test_projects.py` with the locked Python environment. On the upstream repository it also runs `test_server.py` against the built player, verified recordings and an isolated loopback server with a temporary token and project directory[^test-yml].
- **Recordings:** both web jobs exercise manifest rejection with `node --test scripts/instrument-sums.test.mjs`. The upstream Linux web job fetches the published set and runs `node scripts/verify-instruments.mjs --stage-pages` before building the site. This explicitly runs the ignored DSP limits test, which needs real packs and decodes every zone. Source-only `cargo test --locked -p rh-pack --test shipped` checks the recipes and credits, skips binary comparison on an empty directory and rejects partial sets. Verify the full release with `node scripts/verify-instruments.mjs`[^verify-instruments].
- **`Session room` (`.github/workflows/room.yml`):** only on pull requests that touch `services/room` or `services/studio`, the optional self-hosted services. It runs their Node.js and Python tests with mocked providers, and validates the Caddyfile. Merging deploys neither service.
- **Security and dependency workflows:** `Audit` runs `cargo deny --locked check` and `npm audit` (`--omit=dev`, `--audit-level=high`, and `npm audit signatures`) in `apps/web` and `site`[^audit-yml]; `Dependency review` (**New packages**, failing on moderate+ severity and unapproved licences across Rust, npm, and `services/tones/uv.lock`)[^dep-review-yml] and `CodeQL` (`actions`, `javascript-typescript`, `rust`, with repository Default setup kept off)[^codeql-yml] gate public pull requests.
- **Common failure modes:**
  - `build-wasm.mjs` fails if `roadie.wasm` has any WebAssembly imports or contains local build paths or `Instant`/`SystemTime` panic strings; re-run `npm run wasm` whenever browser tests report a stale WASM core[^build-wasm][^tests-doc].
  - `site/build.mjs` fails if any `docs/guide/` or `docs/develop/` page omits a leading `# Title` (including YAML frontmatter), is unlisted in its `README.md`, breaks a link/anchor/image, violates the strict CSP, or drifts from `crates/rh-session/data/stations.json`[^site-build]. It also fails when
    - the list in a `README.md` calls a page by another name than its title,
    - an old address in `site/moved.json` still has its heading, its new place has none, or a link still uses the old one,
    - an entry in `site/download.json` names no heading, or the download links are about another version,
    - a name in bold in `docs/develop/interface.md` or `look.md` is not in the source of the app it is about, or a colour in `look.md` is not the one in `tokens.css` and `theme.rs`,
    - the tables of tools and resources in `docs/develop/sound-designer.md`, or the numbers of songs, sounds and amps that the pages tell, differ from the code,
    - a key that `shortcuts.ts` or `keys.rs` lists is missing in the table for its place under `Shortcuts` in `docs/guide/play-and-change-sounds.md`,
    - an app leads to a page or a heading of the guide that is not there. An old address in `site/moved.json` counts. Prefer it in an app for as long as the published website does not have the new page,
    - a page has one of the American spellings that it knows, or `->` for the way through menus.
  - Windows commits can drop executable bits on `*.sh`/`*.command`; restore with `git update-index --chmod=+x`[^test-yml].

[^verify-instruments]: Instrument Distribution Checks

[^test-yml]: Test GitHub Actions Workflow
[^audit-yml]: Audit GitHub Actions Workflow
[^dep-review-yml]: Dependency Review Workflow
[^codeql-yml]: CodeQL Analysis Workflow
[^tests-doc]: Roadie Developer Tests Guide
[^contributing]: Roadie Contributing Guide
[^web-pkg]: Browser App Package Manifest
[^site-build]: Static Website Build and Validator
[^build-wasm]: WebAssembly Core Build Script
