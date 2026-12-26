# Tests

| What | Command |
|---|---|
| Everything in Rust | `cargo test --workspace` |
| One crate | `cargo test -p rh-session` |
| Style | `cargo fmt --all --check` |
| Common mistakes | `cargo clippy --workspace --all-targets -- -D warnings` |
| The browser version | `cd apps/web`, then `npm test` |
| Types and build of the browser version | `cd apps/web`, then `npm run build` |
| The browser version in a real browser | `cd apps/web`, then `npm run test:look` |
| A live session with eight people in real browsers | `cd apps/web`, then `npm run test:guests` |
| The website, its links and pictures | `node site/build.mjs --play apps/web/dist` |
| Nothing private in what git would publish | `node .github/scripts/nothing-private.mjs` |
| The licences of all packages are there | `node scripts/licences.mjs --check` |

GitHub runs all but `test:look` for every change, the Rust ones on Windows, macOS and Linux, and `test:guests` on Linux.

The tests of the browser version use the core that was built last. If one says that the core is older than the crates, run `npm run wasm`.

## In a real browser

`npm run test:look` opens Edge or Chrome without a window, without sound and without a way to other computers. It checks what only a browser can tell: that names, song titles and hints can be read at 1536 by 864 and at 1180 by 720, that letters reach the search field and not a shortcut, what a footswitch says in each view, and what a guest sees on a page that is not encrypted. It takes about two minutes, and does nothing if neither browser is installed. `BROWSER_PATH` names another one, and `LOOK_PORT` another port than 5205.

Run it when you change the Play view, the pedalboard, "Which song?" or a guest's page. Close other heavy work first: the tests wait for things to happen on the screen.

## Eight people in real browsers

```
cd apps/web
npm run build
npx playwright-core install chromium firefox webkit
npm run test:guests
```

This starts the host as the desktop app runs it, and seven guests: Chromium, Firefox and WebKit, some as large as a laptop and some with the size and the touch screen of a phone. One of them comes through an address that is not encrypted, like that of the Same Wi-Fi link, and has no sound. Each has a connection of its own, which the tests cut or let fall silent. They check what arrives in every page and what sounds there, what the host records, and that a phone has room for everything. They do not need the recordings of instruments, and do not test them.

It takes about a minute once the desktop app is built. Browsers that are not installed are replaced by others, unless `GUEST_BROWSERS=chromium,firefox,webkit` says that they have to be there. `GUEST_PICTURES` names a folder for pictures of the pages.

WebKit is the engine of Safari, but this is not Safari, and nothing here is a real phone or a real network.

## Check the app without ears

```
cargo run --release -p roadie -- --offline-check
cargo run --release -p roadie -- --smoke 3
```

The first plays a chord through everything but the sound card, and checks the result. The second opens the real window with real sound for three seconds, quietly. Both print one line of JSON, and never touch your songs or settings.

## Take a picture of a screen

```
cargo run --release -p roadie -- --smoke 1 --shot mix.png view=mix size=1180x720 template=busy show=play,notes
```

This needs no sound device and makes no sound. The words are explained at the top of [`apps/native/src/checks.rs`](../../apps/native/src/checks.rs). Among them are `view=board`, `songs`, `song-pinned`, `session`, `session-live` and `knock`, with made-up people and inputs. A wrong word for `state` is answered with the right ones.

## Everything at once

```
cargo run --release -p rh-engine --example stress -- 10
node crates/rh-wasm/examples/stress.mjs 5
```

Sixteen tracks with full pedalboards, seven guests, a guitar and somebody who keeps stopping and jumping, for so many minutes of music and without a sound. The first stops at a panic, a note that hangs, a sample that is too loud, or a trip to the heap on the audio thread. The second does the same with the core of the browser and watches its memory. Ten minutes of music take longer than ten minutes. Run them after a change to the engine.

## What the tests are like

- **Sound is measured.** Tests check pitch, loudness, brightness and how a note dies away, and that a change of sound does not click. They cannot say whether it is beautiful. Listen as well.
- **What a guitar sends is in there**, in every position of the switch of a Jamstik Core, and runs through the input code. Files for new tests are made up, and called `made-<what>.csv`: how somebody plays is theirs.
- **Editing is tested by chance.** Thousands of random actions run against the session, and undo has to bring everything back.
- **Strangers are tried out.** Damaged songs, broken packs, odd answers from language models and hostile guests are fed to the code that reads them.

When you fix a mistake, add a test that fails without your fix.
