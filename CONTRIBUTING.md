# Help with Roadie

Thank you for wanting to. You do not have to be a programmer: a good description of a problem, a new sound or a
clearer sentence in the guide is just as welcome.

| You want to | Do this |
|---|---|
| tell us that something does not work | [open a bug report](https://github.com/matischneider082/Roadie/issues/new/choose) |
| wish for a sound, or share an idea | the same page, with another form |
| report a security problem | [not in an issue](SECURITY.md) |
| fix a small thing | send a pull request right away |
| change something larger | open an issue first, so that nobody works for nothing |

## Try a small change

[Move a workspace section](docs/develop/workspace.md), improve a [local Roadie answer](docs/develop/sound-designer.md#the-local-assistant), or [add a sound](docs/develop/add-a-sound.md). For a layout bug, include your window size, which panels were open, where you moved them and whether **Reset layout** helped. You can reproduce most problems with the on-screen keys.

## Build it

You need [Rust](https://rustup.rs). The browser app also needs [Node.js](https://nodejs.org) 22.12 or newer. Rust
fetches the version and the parts it needs on the first build.

- **Windows:** also "Desktop development with C++" from Visual Studio Build Tools.
- **macOS:** also Apple's command-line tools: `xcode-select --install`.
- **Linux:** also a few libraries. On Debian and Ubuntu:
  `sudo apt install build-essential pkg-config libasound2-dev libssl-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0`

```
cargo run --release -p roadie          the desktop app
cd apps/web && npm ci && npm run dev   the browser app, at http://localhost:5199
```

The recorded instruments are not in the repository, because they are large. Without them the apps play their
modelled voices, which is enough for most work.

## Test it

These are the same checks that run on every pull request, on Windows, macOS and Linux:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
node .github/scripts/nothing-private.mjs
node scripts/licences.mjs --check
cd apps/web && npm run build && npm test
```

`nothing-private.mjs` finds folder names, e-mail addresses, keys and the like before everybody else does. The licence
check needs `npm ci` in `apps/web` once.

If you change a screen of the browser app, also run `npm run test:look` there. It needs Edge or Chrome, and is not part
of the checks on GitHub. If you change live sessions, run `npm run test:guests`, which is.
[Tests](docs/develop/tests.md) says what they look at, and what to do when one fails.

A bug fix should come with a test that fails without it. Please also say what you tried by hand and with which
guitar, and what you could not try. That somebody has used the app on macOS or Linux, or a live session between two
real computers, is worth telling us by itself.

## Style

- `cargo fmt` decides how Rust looks. For everything else, `.editorconfig` and the code around yours do.
- Interfaces hold no musical logic. It goes into the shared crates, so that both apps behave the same.
- The code on the audio thread never allocates, waits for a lock or panics.
- Everything that comes from outside (files, guests, language models) is checked once, where it comes in.
- Comments say why, in plain words. So do messages to the player: short sentences, no blame, no exclamation marks.
- A new package has to earn its place. `deny.toml` lists the licences that are allowed, and the text of its licence has
  to come along: `scripts/licences.mjs` collects them for every download.

The [developer pages](docs/develop/README.md) explain how the parts fit together.

## Add a sound

Sounds are text, in `crates/rh-dsp/presets`. Copy one you like, give it a new `id`, `name` and `blurb`, change the
numbers, and run `cargo test -p rh-dsp`. The test finds typing mistakes and sounds that are too loud or too soft.
The [developer pages](docs/develop/README.md) have the details.

- **Names are our own.** No artists, songs, games, brands or product names. "Neon Lift", not the name of the
  synthesizer or the hit it reminds you of.
- **A sound recreates a kind of instrument,** not somebody's recording. No riffs or melodies from songs.
- It has to work on a guitar: with soft picking, with bends, and as loud as the others.

## Add recordings

Recordings of real instruments come in through a recipe in `crates/rh-pack/recipes`. They need permission that
anybody can check:

- **Allowed:** recordings you made yourself and give away under CC0, and recordings under CC0, public domain or
  Creative Commons Attribution (CC BY) 3.0 or 4.0.
- **Not allowed:** anything marked non-commercial (NC), no derivatives (ND) or share alike (SA), "free
  download" and "royalty free" without a licence, sounds taken from commercial libraries, plug-ins, records or
  games, and anything whose origin you are not sure about.
- **Where the permission comes from:** the person who made the recording. A licence that somebody else added
  later is not enough.
- **The recipe names** the author, the licence, the address of the recordings and the exact version. Write the
  credit the way the author asks for it. It appears in the app and has to travel with the pack.
- If you made the recording: no voices, names or other private things in it or in the file's details.

Never add recordings, packs or exported audio to a pull request. The recipe is enough.

## Names of others

Roadie works with things other people made, and may say so: "works with the Jamstik Core", "sounds to play along
with GTA VI's radio". It must never look as if they made or approved it. So no logos, artwork, screenshots, music,
lyrics or tabs of theirs, and no names of theirs in the names of our sounds, files or features. Band
Industries sells tuners that are called Roadie, too. We are not connected with them, so please keep the two apart.

## Keep private things private

Everything in an issue or a pull request is public for good, also after you delete it. Before you send something,
take out keys, invitation links, e-mail addresses and folder names with your own name in them. How you play is yours as
well: for a test make something up, and call the file `made-<what>.csv`.

Commits show an e-mail address too. GitHub can
[hide yours](https://docs.github.com/en/account-and-profile/setting-up-and-managing-your-personal-account-on-github/managing-email-preferences/setting-your-commit-email-address):
under Settings, Emails, switch on "Keep my email addresses private" and "Block command line pushes that expose my email".
Then give git the address that it shows there, of the form `<number>+<name>@users.noreply.github.com`:

```
git config --local user.name "<your GitHub name>"
git config --local user.email "<the no-reply address>"
```

Commits show your time zone as well. If you do not want that, commit with `TZ=UTC git commit`.

## Licence

Roadie uses the [MIT License](LICENSE). By submitting a pull request, you agree to license your own
contributions under MIT and confirm you have the right to do so. There is nothing to sign.
Keep the original licences and credits for third-party material. If a tool or a language model wrote part of it, you
are still the one who has read it, understood it and tested it.
