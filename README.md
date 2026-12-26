<img src="assets/brand/icon-128.png" alt="" width="96" height="96">

# Roadie

An open-source music workstation for MIDI guitars / controllers.

[![The Play screen: the name of the sound in large letters, sounds to choose from, six sliders and a neck that shows a chord in the colours of the strings](site/pictures/play.webp)](https://matischneider082.github.io/Roadie/)

Your guitar becomes a grand piano, an upright bass, a string section or a wall of amps. Roadie records what you play as notes, so you can change the sound of a take afterwards. Most of it works with both hands on the strings.

- **Sounds:** more than 90, about half of them made with recordings of real instruments. Shape them with six sliders, or on a [pedalboard](docs/guide/song-tones.md#the-pedalboard).
- **Which song?** Type a title and get [a sound that suits it](docs/guide/song-tones.md), or play along with [the radio of GTA VI](docs/guide/play-along.md).
- **Record, loop, arrange and mix**, with a drummer, and with a [Capture](docs/guide/record-and-loop.md#capture) button for what you played when nothing was recording.
- **Tune** with what the guitar itself measures.
- **Ask for a sound** [in your own words](docs/guide/ask-for-a-sound.md), if you have an account with a language model or run one yourself.
- **Play with friends** who [join from a link](docs/guide/live-sessions.md) in their browser.

## Get it

| | |
|---|---|
| **[In the browser](https://matischneider082.github.io/Roadie/play/)** | Nothing to install. Use Chrome or Edge, because they can hear a MIDI guitar |
| **[The app](https://github.com/matischneider082/Roadie/releases/latest)** | The shortest delay, and live sessions start here. It is not signed, so [read this first](docs/guide/get-roadie.md#the-app) |

No guitar at hand? Tap the neck on the screen or use the virtual piano. [The guide](docs/guide/README.md) explains the rest, also on [the website](https://matischneider082.github.io/Roadie/guide/), where you can search it.

## Where it stands

Roadie is young. It is made and used on one Windows 11 laptop with one Jamstik Core. These have not been tried by a person yet:

- **macOS and Linux.** The app for them is built automatically.
- **Live sessions between real computers.** So far host and guests were on the same one.
- **[Your real guitar](docs/guide/real-guitar.md) on an audio input,** and MIDI guitars other than the Jamstik Core.
- **[Ask for a sound](docs/guide/ask-for-a-sound.md) with each of the real services.** So far a made-up language model has answered.

If you try one of them, [tell us how it went](https://github.com/matischneider082/Roadie/issues).

## Build it

You need [Rust](https://rustup.rs). On Windows also "Desktop development with C++" from Visual Studio Build Tools, on macOS `xcode-select --install`, and on Debian or Ubuntu:

```
sudo apt install build-essential pkg-config libasound2-dev libssl-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0
```

The app:

```
cargo run --release -p roadie
```

Friends can only join a session when the browser version has been built as well, with `npm run build` in `apps/web`. The browser version, with [Node.js](https://nodejs.org) 22 or newer:

```
cd apps/web
npm ci
npm run dev
```

The recorded instruments are too large for the repository. Without them, modelled ones play in their place. [Build from source](docs/develop/build-from-source.md) says how to get them, and has the details.

In the self-hosted web player, choose **Song → Enable live MCP** to let an AI app edit the
open song, turn guitar or bass tabs into tracks, shape sounds and control playback.
[Roadie MCP](services/tones/workflows.md) also supports saved server arrangements. The [self-hosting guide](services/tones/README.md)
covers the private FastMCP container and Tailscale Serve.

## Take part

A good description of a problem helps as much as code. [CONTRIBUTING.md](CONTRIBUTING.md) says how to send something in, and [the developer pages](docs/develop/README.md) explain how it fits together. [A new sound](docs/develop/add-a-sound.md) is a few lines of text. For a security problem, please [write in private](SECURITY.md).

## Licence and credits

The code is open for everybody to read, use, change and share, as long as it is not for commercial purposes and Roadie is credited. **The music you make with Roadie is yours, and you may sell it.** The exact terms are the [PolyForm Noncommercial License 1.0.0](LICENSE): whoever passes Roadie on, changed or not, passes on the licence and the line "Required Notice" at its top as well.

The recorded instruments were given away by the people who played and recorded them, under licences of their own. Some of them ask to be named when you publish music with their recordings. The app lists them all under "About the sounds", and so does [`CREDITS.md`](assets/instruments/CREDITS.md). [What others made](THIRD_PARTY.md) has the typefaces and the software.

This Roadie is a music workstation and has nothing to do with the Roadie tuners by Band Industries, which only share the name. It is not connected with Band Industries, with Zivix and its Jamstik guitars, with Rockstar Games and Take-Two Interactive, with Anthropic, or with any artist, and none of them has approved it. The names of stations, songs and games only say what a sound goes with. Roadie contains no music, recordings or artwork of theirs.
