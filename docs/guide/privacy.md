# Privacy

You can play and record without an account. Roadie saves your work locally by default and has no advertising, telemetry or analytics. Online services and sharing are optional.

## What is kept, and where

| What | Desktop app | Browser app |
|---|---|---|
| Songs (`.roadie.json`) | The `Roadie` folder inside your Documents | Browser storage (exportable as `.roadie.json` files) |
| Preferences and **My sounds** | Your local user configuration folder | Browser storage (exportable as `.rhsound.json` files) |
| The sounds you **Played lately** | In RAM only; cleared on quit | Browser storage, the last eight |
| Measured sound profiles (`.rhprofile.json`) | Imported into **My sounds** by a connected AI app (`roadie-mcp`) | Browser storage, under **Showroom → My profiles** (exportable as `.rhprofile.json` files; stores numeric measurements and patch settings only, never raw audio) |
| Language-model API keys | Your OS credential store (Credential Manager, Keychain, Secret Service) | In tab memory until closed, unless you switch on **Remember on this device**, which keeps them unencrypted in browser storage, or choose the [key vault](ask-for-a-sound.md#your-key), which keeps them encrypted with your passphrase (on `github.io` only until the tab closes) |
| Rolling five-minute buffer for **Capture** | In RAM only; cleared on quit | In RAM only; cleared when the tab closes |

Roadie searches the built-in guide and runs local commands on your device. The last twelve turns stay in memory while the app is open. Sound design has a separate conversation. Only requests there go to the service you choose.

Clips contain the instrument view and, for video, the output mix. On desktop FFmpeg runs locally and temporary files are removed after encoding. In a browser, **Share** opens your device’s sharing options. Saving a clip by itself sends nothing.

[Play a song](play-a-song.md) reads your chosen file locally. Starting a run does not import the file into your library or add your playing to Capture. The app can keep note corrections, personal bests and, in the browser, the last settings of each song under a local identifier in your desktop preferences or browser storage. Reopen the original file to practise it again. Microphone scoring is optional. It listens during play, and while **Measure with eight clicks** runs, and releases the input when you pause or leave.

Score files and PDF pages opened under **Import a score or tab** are processed locally. The original file and pasted text are not saved; converted notes become a normal locally saved Roadie song. Sharing a sound link puts only a sound configuration after the URL fragment; the recipient explicitly chooses whether to import it. A song exported or shared via a session still contains its notes, so only share songs you have permission to distribute.

Clearing site data in your browser removes all songs, custom sounds and profiles stored in that browser profile.

## What is sent, when, and to whom

| When | What | To whom |
|---|---|---|
| You use **Sound design** | Your prompt, active patch, earlier turns of that conversation and credentials when required | Your chosen provider or local model server |
| You pair the browser with the desktop sign-in bridge | Pairing details and the requests you send through the bridge | Roadie on this computer (`127.0.0.1:47621`), or another bridge whose address you confirmed, then the selected provider for model requests |
| You enable **Connect an AI app** (`roadie-mcp`) | Whichever studio state, gear search, sound profile or note bars your local AI client requests | That AI app on your computer, which forwards context to its own model provider |
| You enable [live MCP](let-an-ai-app-do-it.md#control-the-open-web-song) in a self-hosted player | The open song’s requested tracks, notes and settings, and replies to edits | The MCP server and any AI client with its token. Server projects are stored separately on that host |
| You host or join a **Same Wi-Fi** session | MIDI notes, rig and controller commands, display names and song structure | Devices in the session over unencrypted HTTP and WebSocket |
| You host or join an **Anywhere** session | The same session messages over HTTPS/WSS | Connected devices you admitted, routed through Cloudflare |
| You start an **Anywhere** tunnel | Reachability check for the newly generated tunnel hostname | Cloudflare |
| You approve the `cloudflared` download on Windows (first use, then roughly monthly), or tap **Download the program** on macOS or Linux, where your browser fetches the file | HTTPS download of the signed `cloudflared` binary | GitHub Releases (official Cloudflare repository) |
| You choose **YouTube Music** for a [pinned song](song-tones.md#the-pinned-song) | The artist and title, as a search that opens in your browser | YouTube Music, which belongs to Google |
| You open the browser app or load a recording | Requests for the app and instrument files | The server hosting the player |

On a self-hosted studio with sign-in, **Save to cloud** copies **My sounds** and MIDI input settings to that host. Its operator can read the copy. Each save replaces the previous copy. Save songs separately. Signing out leaves local sounds and settings on this device. A separate session room can also use external music players and model providers. Check the host’s privacy terms before joining.

- The browser can check for updated app files. Roadie sends no crash reports.
- Sound design does not need your recorded notes. A connected AI app can request them and may send them to its provider.
- The tuner, optional microphone scoring in [Play a song](play-a-song.md), **Measure a sound** in the showroom and [desktop guitar input](real-guitar.md) process audio locally. Live sessions share notes and controls, without streaming your microphone. Raw audio is not stored on disk either, with one exception: in the desktop app, a [video clip](play-and-change-sounds.md#share-a-video-or-gif) records Roadie's output, including a guitar you hear through Roadie. That sound is written to a temporary file, which is removed after encoding, and to the clip you choose to save.

## This website

[getroadie.cloud](https://getroadie.cloud/) serves the website and guide without tracking scripts, third-party fonts or advertising cookies. The release checklist for developers keeps your ticks in your browser until you clear them. **Play** opens [getroadie.studio](https://getroadie.studio/), which keeps its songs, sounds and settings there, in your browser. If you used the player on GitHub Pages, your browser keeps the songs, sounds and settings you saved there separate. The player can contact the model providers, local services and session hosts you choose. Each host receives ordinary web requests, including your IP address.

## Third-party AI providers

When you send a tone prompt to an external LLM API or connect an external AI app via `roadie-mcp`, that provider handles requests under its own privacy terms (and free API tiers may train on prompts). Check your provider's policy before typing anything personal.
