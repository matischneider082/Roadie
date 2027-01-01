# Tests

| What | Command | If it fails |
|---|---|---|
| Everything in Rust | `cargo test --workspace` | The message says what was expected. Repeat one test with a part of its name, such as `cargo test -p rh-session undo`. |
| One crate | `cargo test -p rh-session` | |
| Factory sounds and their lock file | `cargo test -p rh-dsp -p rh-ai` | After a change to a sound, write the [lock file](add-a-sound.md#derivation-lockfile-roadie-derivationv1) anew: `cargo test -p rh-ai write_preset_lock -- --ignored`. |
| Practice files, note estimates, tempo changes and judgement | `cargo test -p rh-practice -p rh-practice-audio` | |
| Formatting | `cargo fmt --all --check` | `cargo fmt --all` puts it right. |
| Clippy lints | `cargo clippy --workspace --all-targets -- -D warnings` | Change the line it names. Most messages show a better form. |
| Browser unit, UI, mobile and profiler parity tests | `cd apps/web && npm test` | When it says that `roadie.wasm` is missing or older than the crates, run `npm run wasm` there. |
| Browser WASM build and TypeScript check | `cd apps/web && npm run build` | When the core does not build, look under [If it does not build](build-from-source.md#if-it-does-not-build). After a change in `rh-model`, write the [TypeScript bindings](how-it-fits-together.md#four-rules) anew. |
| Browser layout and interaction, and the website, in headless Chrome or Edge | `cd apps/web && npm run test:look` | Repeat it alone, with a word of its name: `npm run test:look -- swipes`. On a busy computer, tests that measure time can fail by themselves. |
| A live session with eight people in real browsers | `cd apps/web && npm run test:guests` | Build the browser app and fetch the browsers first, as [below](#eight-people-in-real-browsers). |
| Website: links, headings, pictures, and the names and numbers that the code knows | `node site/build.mjs --play apps/web/dist` | Each line names the page and what is wrong there. While you write, `--lenient` goes on without the browser app. |
| Privacy check on tracked files | `node .github/scripts/nothing-private.mjs` | It names the file and the line, and never says what it found. Take it out before you commit. |
| Third-party licence inventory | `node scripts/licences.mjs --check` | Run `npm ci` in `apps/web` once. When the text of a licence is missing, add it or leave the package out. |
| OKF knowledge bundle conformance | `node scripts/okf.mjs check --strict` | It names the file, the line and the rule. |

GitHub Actions runs every check except `test:look` on each pull request and push, compiling and testing the Rust workspace across Windows, macOS and Linux, and `test:guests` on Linux. It also stops when a `.sh` or `.command` file is not marked as runnable, which Windows does not do by itself: `git update-index --chmod=+x <file>`.

For the desktop Learn view, run `cargo test -p roadie --lib learn`. To check the layout without an audio device, run `cargo run -p roadie -- --shot lesson.png --view learn --state vertical --size 1140x660 --scale 1`. Repeat at `1536x864` and with `--state horizontal`, `scale`, `mode`, `short`, `long` or `sounds` for the other views. The mode example shows Dorian with degrees. The short and long examples use Slow Burn Organ. To capture those two WAVs, set `ROADIE_LEARN_AUDIO` to an existing empty folder and run `cargo test -p roadie --lib render_learn_examples -- --ignored --nocapture`.

Browser tests load the most recently compiled WebAssembly core, so run `npm run wasm` in `apps/web` after a change in `crates/`.

## The privacy check

Everything in a public repository stays public for good, even if a later commit removes it. So run this before you commit:

```
node .github/scripts/nothing-private.mjs
```

It looks for the names that your computer and git know you by, for addresses, keys and home folders, and for details inside pictures. Give it more in `OWN_NAMES`, separated by a semicolon, such as your full name or the name of your Wi-Fi. With `--commits` it also looks through everything in earlier commits, and who they say made them. [Help with Roadie](../../CONTRIBUTING.md#keep-private-things-private) says how to keep your own address out of a commit.

## Browser, mobile viewports and real-browser layout

- **`npm test` (`vitest run --project core`)** runs fast deterministic suites covering the WASM bridge, live-session guest sync, Companion Controller decks (`ui-controller.test.ts`), the 3D Showroom and gear catalogue (`showroom-catalog.test.ts`, `ui-showroom.test.ts`), acoustic measurement parity (`measure-profile.test.ts`), and **mobile/tablet responsive rules** (`ui-mobile.test.ts`, `ui-touch.test.ts`). The mobile suites verify viewport classification, `viewport-fit=cover`, `100dvh` and safe-area CSS invariants, a pedalboard without sideways snapping, and non-overlapping touch geometry across portrait phones (`320 × 568`, `360 × 780`, `390 × 844`), landscape phones (`667 × 375`, `844 × 390`, `932 × 430`), tablets (`800–1179 px`) and desktop sizes (`1180 × 720`, `1536 × 864`).
  - Showroom: `showroom-put-on.test.ts` (what a press gives the track, and Undo), `showroom-audition.test.ts` (what is heard), `showroom-takes.test.ts` (catching one note), `showroom-models.test.ts` (what stands on the stage, and its cards) and `showroom-profiles.test.ts` (profiles that are made, kept and opened).
  - Arrange and Mix: `arrange-select.test.ts` (several blocks), `arrange-sections.test.ts` (sections, copy and paste), `tracks.test.ts` (one audio file per track, and the ZIP) and `ui-mix.test.ts` (values and words of the mixer).
  - Roadie: `conversation.test.ts` (what becomes of a wish and of the sounds in an answer), `ui-answer.test.ts` (what of an answer can be tapped) and `ui-ask-panel.test.ts` (its pages, who answers, the pick).
  - MIDI controller: `guitar-words.test.ts` (the state of the instrument in words) and `ui-guitar.test.ts` (its sheet).
  - Start and trouble: `opening.test.ts` (the page before the app), `startup-error.test.ts` (an app that cannot start), `audio-start.test.ts` (why there is no sound) and `site-data.test.ts` (a browser that keeps nothing).
  - Website: `website-search.test.ts` (its search).
- **`npm run test:look` (`vitest run --project look`)** launches headless Edge or Chrome with audio muted and network access disabled. It measures real DOM geometry at `1536 × 864` and `1180 × 720`, and much of it on tablets and phones too: verifying that preset names, pinned-song titles, tips and instrument menus never clip or overlap, that typing in **Which song?** never leaks into keyboard shortcuts, that footswitch notices appear cleanly across views, and that unencrypted Wi-Fi guest pages hide capabilities requiring a secure context. Set `BROWSER_PATH` to use a specific Chromium binary or `LOOK_PORT` to override port `5205`.
  - The files end in `.look.ts`. A word after `--` runs only those with it in their name, such as `npm run test:look -- swipes`.
  - Frame: `first-row`, `second-row`, `transport-buttons`, `messages`, `layout`, `popover` and `keys` (Enter and Space).
  - Phones and small windows: `menu`, `swipes`, `back` and `zoom` (a window at 400 per cent).
  - Start: `opening`, `start`, `questions` and `parts` (parts of the app that are fetched later).
  - Views: `app`, `gear` (pedalboard, mixer and tuner in every window), `guitar` (the sheet of the MIDI controller), `score` (scores in the song sheet), `play-song`, `ask` (Roadie) and `showroom`.
  - Live sessions: `jam` (the door, the people, a guest on a phone) and `controller`.
  - Website: `design-pages` builds and measures `gear/`, `design/` and the gear part of the front page from `320 × 640` to `1280 × 800`. `website` builds the website into a folder of its own and visits it on a phone, a tablet and a computer, with a finger, with the Tab key and without scripts. It opens every address that has moved, and looks for what `site/download.json` says about the download. It needs `npm ci` in `site/` once.

Run `npm run test:look` whenever you touch `Play`, the pedalboard, **Which song?**, layout CSS, `apps/web/src/design` or the live-session guest UI. After a change in `site/`, `npm run test:look -- website` is enough. Close heavy background workloads first so frame-timing assertions stay reliable.

## Eight people in real browsers

```
cd apps/web
npm run build
npx playwright-core install chromium firefox webkit
npm run test:guests
```

This starts the host as the desktop app runs it, and seven guests: Chromium, Firefox and WebKit, some as large as a laptop and some with the size and the touch screen of a phone. One of them comes through an address that is not encrypted, like that of the Same Wi-Fi link, and has no sound. Each has a connection of its own, which the tests cut or let fall silent. They check what arrives in every page and what sounds there, what the host records, and that a phone has room for everything. They do not need the recordings of instruments, and do not test them. One more test has each browser fetch a made-up recording from a server that compresses files on the way, as GitHub Pages does.

It takes about a minute once the desktop app is built. Browsers that are not installed are replaced by others, unless `GUEST_BROWSERS=chromium,firefox,webkit` says that they have to be there. `GUEST_PICTURES` names a folder for pictures of the pages.

WebKit is the engine of Safari, but this is not Safari, and nothing here is a real phone or a real network.

## Preset lockfile and `rh-lab` / browser profiler parity

- **`cargo test -p rh-dsp`** checks every factory preset for valid slugs, unique names, misspelled JSON fields, finite audio output, matched BS.1770 LUFS loudness, valid `encyclopedia.json` sections, and 100% preset coverage in `crates/rh-dsp/presets/lock.json`.
- **`cargo test -p rh-ai`** (`repro.rs` and `encyclopedia.rs`) verifies every `roadie-derivation/v1` entry in `lock.json`: RFC 8785 / ECMAScript canonical JSON serialisation, zero-dependency FIPS 180-4 SHA-256 `configHash` and `metricsHash` parity, cross-family deterministic re-rendering within tight loudness and spectral-centroid tolerances, and untrusted profile import bounds. After editing any factory preset, refresh the lockfile with `cargo test -p rh-ai write_preset_lock -- --ignored`.
- **`cargo test -p rh-lab`** (`profiler_parity_vectors`) and **`apps/web/test/measure-profile.test.ts`** test identical synthetic reference signals (such as a half-scale 440 Hz concert A and a multi-partial decaying pluck at 48 kHz) on both sides of the Rust/TypeScript boundary, pinning peak/RMS dBFS, pitch correlation in cents, spectral centroid in Hz, T60 decay time and canonical SHA-256 hashes so `ProfileStudio` in the browser agrees with `rh-lab` and `rh-ai`.

## Check the desktop app without ears

```
cargo run --release -p roadie -- --offline-check
cargo run --release -p roadie -- --smoke 3
```

`--offline-check` renders a chord through the session, ring buffers and engine without opening an audio device and verifies the output. `--smoke 3` opens the real desktop window with the system audio device at low volume for three seconds. Both print one line of JSON and run inside a temporary sandbox without touching your songs or settings.

## Take a picture of a desktop screen

```
cargo run --release -p roadie -- --smoke 1 --shot mix.png view=mix size=1180x720 template=busy show=play,notes
```

This renders off-screen without an audio device and writes a PNG. All scene keys (`view`, `state`, `beside`, `size`, `scale`, `template`, `tracks`, `region`, `open`, `show`, `window`, `hold`) are documented at the top of [`apps/native/src/checks.rs`](../../apps/native/src/checks.rs) — including `view=board`, `songs`, `song-pinned`, `session`, `session-live` and `knock`. Passing an unknown `state` prints the valid state names for that view. Add `window=visible` for what `open` puts on top of Arrange: it is missing from the picture of a hidden window.

**CLI flag distinction (`--smoke 1` vs `--flag`):** [`apps/native/src/main.rs`](../../apps/native/src/main.rs) accepts two forms:

- **With `--smoke <seconds> --shot <file.png>`**, trailing `key=value` arguments (including Arrange-specific keys such as `beside=arrange`, `tracks=8`, `region=0` and `open=tidy`) are forwarded straight to `checks.rs`.
- **Without `--smoke`**, `main.rs` requires `--flag value` syntax (for example `roadie --shot mix.png --view mix --size 1180x720 --template busy`) and recognises only the eight top-level picture flags (`--view`, `--state`, `--size`, `--scale`, `--template`, `--show`, `--hold`, `--window`). Passing bare `key=value` words without `--smoke`, or passing `--beside`, `--tracks`, `--region` or `--open` as `--` flags, exits with a usage error.

## Stress tests under full load

```
cargo run --release -p rh-engine --example stress -- 10
node crates/rh-wasm/examples/stress.mjs 5
```

These simulate sixteen tracks with full pedalboards, seven live-session guests, continuous expressive MIDI input and rapid transport seeks/stops for `N` simulated minutes offline. The Rust runner fails on any panic, stuck note, clipping sample or heap allocation on the audio thread; the Node runner exercises the compiled WebAssembly core and checks for WASM memory growth. Run both after changing `rh-engine`, `rh-dsp` or `rh-wasm`.

## Testing philosophy

- **Audio is measured, then listened to.** Automated tests check pitch accuracy, LUFS loudness, spectral centroid, decay and click-free preset switching, and listen with real ears before shipping.
- **Controller captures are reproducible.** Recorded MIDI streams across all three switch positions of a Jamstik Core — alongside synthetic MPE, polyphonic-aftertouch and single-channel test vectors (`made-<what>.csv`) — run through `rh-guitar` so personal playing recordings never need to be committed.
- **Editing is fuzz-tested.** Thousands of randomised `Action` sequences run against `rh-session` verifying that Undo restores exact prior state.
- **Untrusted inputs are adversarial-tested.** Truncated songs, corrupted `.rhpack` archives, malformed LLM JSON, oversized `.rhprofile.json` imports and rate-abusing live-session guests are fed to every parser boundary.

Whenever you fix a bug, add a regression test that fails without your fix.
