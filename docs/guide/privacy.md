# Privacy

What you play stays on your device. Roadie has no user accounts, no advertising, and no telemetry or analytics.

## What is kept, and where

| What | Desktop app | Browser app |
|---|---|---|
| Songs (`.roadie.json`) | The `Roadie` folder inside your Documents | Browser storage (exportable as `.roadie.json` files) |
| Preferences and **My sounds** | Your local user configuration folder | Browser storage (exportable as `.rhsound.json` files) |
| Measured sound profiles (`.rhprofile.json`) | Imported into **My sounds** via `roadie-mcp` or file import | Browser storage in **Showroom -> My Profiles** (exportable as `.rhprofile.json` files; stores numeric measurements and patch settings only, never raw audio) |
| Language-model API keys | Your OS credential store (Credential Manager, Keychain, Secret Service) | In tab memory until closed, unless you choose the [key vault](ask-for-a-sound.md#your-key), which keeps them encrypted with your passphrase (on `github.io` only until the tab closes) |
| Rolling five-minute buffer for **Capture** | In RAM only; cleared on quit | In RAM only; cleared when the tab closes |

Roadie searches the built-in guide and runs local commands on your device. The last twelve turns stay in memory while the app is open. Sound design has a separate conversation. Only requests there go to the service you choose.

Clips contain the instrument view and, for video, the output mix. On desktop FFmpeg runs locally and temporary files are removed after encoding. In a browser, **Share** opens your device’s sharing options. Saving a clip by itself sends nothing.

[Play a song](play-a-song.md) reads your chosen file locally. Starting a run does not import the file into your library or add your playing to Capture. The app can keep note corrections and personal bests under a local identifier in your desktop preferences or browser storage. Reopen the original file to practise it again. Microphone scoring is optional. It listens during play and releases the input when you pause or leave.

Score files and PDF pages opened under **Import a score or tab** are processed locally. The original file and pasted text are not saved; converted notes become a normal locally saved Roadie song. Sharing a sound link puts only a sound configuration after the URL fragment; the recipient explicitly chooses whether to import it. A song exported or shared via a session still contains its notes, so only share songs you have permission to distribute.

Clearing site data in your browser removes all songs, custom sounds and profiles stored in that browser profile.

## What is sent, when, and to whom

| When | What | To whom |
|---|---|---|
| You use **Sound design** | Your prompt, the active sound's patch settings, earlier turns of that tone conversation, and your API key | Your chosen model provider — or nobody at all when running Ollama or LM Studio locally |
| You enable **Connect an AI app** (`roadie-mcp`) | Whichever studio state, gear search, sound profile or note bars your local AI client requests | That AI app on your computer, which forwards context to its own model provider |
| You host or join a **Same Wi-Fi** session | MIDI notes, rig/controller commands, participant display names, and the active song structure | Connected devices you admitted on your local network (unencrypted HTTP/WebSocket) |
| You host or join an **Anywhere** session | The same session messages over HTTPS/WSS | Connected devices you admitted, routed through Cloudflare |
| You start an **Anywhere** tunnel | Reachability check for the newly generated tunnel hostname | Cloudflare |
| You approve `cloudflared` download on Windows (first use, then roughly monthly) | HTTPS download of the signed `cloudflared` binary | GitHub Releases (official Cloudflare repository) |
| You tap **YouTube Music** beside a [pinned song](song-tones.md#the-pinned-song) | The artist and title, as a search that opens in your browser | YouTube Music, which belongs to Google |
| You open the browser app or load a recorded instrument pack for the first time | Standard HTTPS asset requests | GitHub Pages (or whichever host serves your build) |

Nothing else leaves your device. Specifically:

- Roadie performs no background update checks and sends no crash reports.
- Your recorded notes and songs are never sent to a language model unless you explicitly enable **Connect an AI app** and ask that client to read notes on a track.
- Roadie uses audio input for the **Tuner**, optional microphone scoring in **Play a song**, a three-second measurement in **Profile Studio**, or **Listen to your guitar** in the desktop app ([Play your real guitar](real-guitar.md)). Raw audio is never transmitted over the network, even during a live session. It is not stored on disk either, with one exception: in the desktop app, a [video clip](play-and-change-sounds.md#share-a-video-or-gif) records Roadie's output, including a guitar you hear through Roadie. That sound is written to a temporary file, which is removed after encoding, and to the clip you choose to save.

## This website

The website sets no cookies, runs no trackers, and enforces a strict Content Security Policy (`default-src 'none'`) that loads zero third-party scripts, fonts or images. GitHub Pages hosts the static files and logs visitor IP addresses as described in [GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

## Third-party AI providers

When you send a tone prompt to an external LLM API or connect an external AI app via `roadie-mcp`, that provider handles requests under its own privacy terms (and free API tiers may train on prompts). Check your provider's policy before typing anything personal.
