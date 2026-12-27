<img src="assets/brand/icon-128.png" alt="" width="96" height="96">

# Roadie

An open-source music workstation for MIDI keyboards, MIDI guitars and MPE controllers.

[![The Play screen: the patch name in a compact display, sounds to choose from, six sliders and a neck that shows a chord in the colours of the strings](site/pictures/play.webp)](https://getroadie.cloud/)

A MIDI keyboard, MPE pad or MIDI guitar becomes a grand piano, an upright bass, a string section or a wall of historic amps. Roadie records what you play as expressive notes — velocity, bends, polyphonic aftertouch, MPE slide and per-string dynamics — so you can change the instrument or rig after a take. Most of it works hands-free with a MIDI pedal, a phone or tablet in companion controller mode, or high frets on a guitar.

- **167 factory sounds & calibrated rigs:** 76 built with recordings from 45 real instruments and 36 calibrated studio rigs, all pinned in `lock.json` as reproducible `roadie-derivation/v1` derivations with SHA-256 hashes and measured acoustic metrics.
- **Historic pedalboard:** 19 amp choices (18 modelled heads plus direct desk) with 3 circuit mods (`Stock`, `Boost`, `Hot rod`), 16 cabinets with dynamic speaker breakup and 6 microphones, 7 dirt pedals, 3 compressors with input noise gate, 4 echoes (including Reverse) with pre/post-amp routing, 5 reverbs, 9 motion effects, and 9 guitar pickup models with palm mute. Shape any sound with six sliders or on the [pedalboard](docs/guide/song-tones.md#the-pedalboard).
- **3D Showroom & Profile Studio:** Browse 33 procedural WebGL2 3D models and a sourced 102-entry gear encyclopedia in the browser app, or measure a 3-second mic clip or audio file locally to match a studio rig and save a `.rhprofile.json` profile.
- **Which song?** Pick from 398 songs to get [a sound that suits it](docs/guide/song-tones.md), or jam with the 23 stations of [Roadie Radio](docs/guide/play-along.md).
- **[Create a song from words](docs/guide/create-a-song.md)** in the browser app: describe it and get editable tracks in one of 18 styles, written on your device. No singing or lyrics.
- **[Play a song](docs/guide/play-a-song.md)** from your takes, a friend’s MIDI file or a recording. Follow the beat or play the full part, then replay the bars that need work.
- **Learn** [chords, scales and modes](docs/guide/play-and-change-sounds.md#learn-a-chord-or-scale) on the neck, with hints while you play.
- **Record, loop, arrange and mix**, with 18 drummers, alternate guitar tunings, and a [Capture](docs/guide/record-and-loop.md#capture) button for the last five minutes you played when nothing was recording.
- **Tune** with a MIDI guitar's own pitch sensors or any microphone and audio input.
- **[Roadie](docs/guide/ask-for-a-sound.md)** answers guide questions, plays backing and adjusts the mix locally. Sound design can use a model you choose.
- **[Move the panels and controls](docs/guide/play-and-change-sounds.md#move-panels-and-reset-the-layout)** — float, drag, resize, edge-snap or pop out the Roadie agent panel into its own desktop window — and **[share a short video or GIF](docs/guide/play-and-change-sounds.md#share-a-video-or-gif)** of the neck or keys. Desktop clip export uses FFmpeg.
- **Design a sound** [in your own words](docs/guide/ask-for-a-sound.md) using your **Antigravity**, **Claude**, or **ChatGPT** subscription (zero-terminal sign-in, open-source PKCE/SAS bridge + **AG-UI** SSE stream for self-hosted web instances, and copy/paste fallback on phones), the **API Key Vault** (OS Keychain via `roadie-signin/v1` / `roadie --set-key`, or `PBKDF2-SHA256` + `AES-256-GCM` in standalone browsers), or connect **Claude Code**, **Codex (ChatGPT)**, **Claude Desktop**, **Antigravity**, **Cursor** or **VS Code** via 1-click setup / `roadie --connect-mcp all` through [`roadie-mcp`](docs/guide/let-an-ai-app-do-it.md) (27 local tools, 11 resources, and interactive **MCP Apps** Amp & Pedal cards inside Claude, ChatGPT and Antigravity).
- **Play on any screen, or with friends** who [join from a link](docs/guide/live-sessions.md) in their browser — on laptops, tablets and phones, or paired as a companion stage controller (`Pedals`, `Shortcuts`, `XY Pad`).

## Get it

| | |
|---|---|
| **[Browser app](https://getroadie.studio/)** | Nothing to install; runs on laptops, tablets and phones. Use Chrome or Edge for Web MIDI keyboards and MIDI guitars |
| **[Desktop app](https://github.com/matischneider082/Roadie/releases/latest)** | The shortest latency, local `roadie-mcp` AI tools, real guitar audio input, and hosting live sessions. Unsigned — [read this first](docs/guide/get-roadie.md#the-app) |

No MIDI controller at hand? Tap the on-screen neck or piano keys, or type notes on your computer keyboard. [The guide](docs/guide/README.md) explains the rest, and you can search it on [the website](https://getroadie.cloud/guide/).

## Where it stands

Roadie is young. Hands-on hardware testing so far has run on one Windows 11 laptop (with a Jamstik Core for MIDI guitar testing). These areas have automated tests, but fewer or no real-world hours yet:

- **macOS and Linux.** Desktop builds are produced automatically in CI.
- **Live sessions across separate devices.** Host, guests and companion controllers have been tested on one machine so far.
- **[Your real guitar](docs/guide/real-guitar.md) on an audio input,** MIDI keyboards across vendors, and other MIDI guitars.
- **[Sound design](docs/guide/ask-for-a-sound.md) against every live provider.** Tested against a mock server so far, not yet against each live service.

If you try one of them, [tell us how it went](https://github.com/matischneider082/Roadie/issues).

## Build it

You need [Rust](https://rustup.rs). On Windows also "Desktop development with C++" from Visual Studio Build Tools, on macOS `xcode-select --install`, and on Debian or Ubuntu:

```
sudo apt install build-essential pkg-config libasound2-dev libssl-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0
```

The desktop app:

```
cargo run --release -p roadie
```

Friends can only join a live session when the browser app has been built too, with `npm run build` in `apps/web`. To run the browser app in development, with [Node.js](https://nodejs.org) 22 or newer:

```
cd apps/web
npm ci
npm run dev
```

The recorded instruments are too large for the repository. Without them, modelled stand-ins play in their place. [Build from source](docs/develop/build-from-source.md) explains how to fetch or build them.

In the self-hosted web player, choose **Song → Enable live MCP** to let an AI app edit the
open song, turn guitar or bass tabs into tracks, shape sounds and control playback.
[Roadie MCP](services/tones/workflows.md) also supports saved server arrangements. The [self-hosting guide](services/tones/README.md)
covers the private FastMCP container and Tailscale Serve.

## Take part

A clear bug report helps as much as code. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to contribute, and [the developer pages](docs/develop/README.md) show how the crates and apps fit together. [A new sound](docs/develop/add-a-sound.md) is a small JSON entry locked with `lock.json`. For a security problem, please [report it privately](SECURITY.md).

## Licence and credits

Roadie is open source under the [MIT License](LICENSE). You can use, change, share and sell the software. Include the copyright and permission notices in all copies or substantial portions of the software.

**The music you make with Roadie is yours, and you may sell it.**

The recorded instruments were shared by the musicians and engineers who recorded them, under licences of their own. Some require attribution when you publish music that uses their recordings. Both apps list them under "About the sounds", and [`CREDITS.md`](assets/instruments/CREDITS.md) has the full list. [What others made](THIRD_PARTY.md) covers typefaces and open-source packages.

This Roadie is a music workstation and has nothing to do with the Roadie tuners by Band Industries, which only share the name. It is not affiliated with Band Industries, Zivix and its Jamstik guitars, Rockstar Games and Take-Two Interactive, Anthropic, or any artist, and none of them has endorsed it. Station, song and game titles only indicate what a sound suits. Roadie contains no music, recordings or artwork of theirs.
