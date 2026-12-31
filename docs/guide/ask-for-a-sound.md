# Roadie and Sound design

Tap **Roadie** in the corner of Play, Arrange or Mix, or press `S`. Ask a question such as “How do I loop?” to search this guide on your device. This works without a model, account or key. On desktop screens, tap **Float** (or double-click the header) to drag Roadie freely, resize it from the bottom-right grip, or snap it near the left or right edge to dock; the desktop app also offers a pop-out OS window. Close the panel with Escape or tap Roadie again.

Roadie is the guitar pick beside that word. It looks glad when it has changed something, and nods while your song plays. In the browser app, tap the large pick in the panel to choose its shape and colour. Your choice stays on this device.

![Roadie beside the fretboard after adding a blues shuffle and setting the tempo to 96 bpm](../../site/pictures/roadie.webp)

## Local commands

Try **Play blues backing at 96 bpm**. If there is no drum part, Roadie adds eight bars, cues the backing and plays. **Play backing** uses an existing drum part. **Make the drums quieter** changes the backing level. **Stop** ends playback. **Check my mix** reports levels, muted tracks and solos.

- **Tempo 110**, **Click on**, **Cycle on** and **Rewind** control playback.
- **More space**, **Less echo**, **Brighter**, **Drive 25** or **Warmer** shape the selected sound.
- **Fix my timing** finds the rhythm you played on the selected track, eighths, triplets, a shuffle and so on, and pulls your notes toward it. It tells you how far off they were. Your playing is kept: **Timing as I played it** brings it back. **Tighten the rhythm a little** or **completely** does less or more.
- **Build an effect: warm tape echo with a little spring reverb** sets up units on the pedalboard from your description. **Add heavy tremolo to the drums**, **Remove the echo** and words like **lo-fi**, **dreamy**, **underwater** or **telephone** work too. The sound stays about as loud as it was, every part can be changed on the **Pedalboard**, and Roadie says which words it did not know.

Both work on notes and on Roadie's own sounds. Roadie does not record audio clips, so it cannot chop, reverse or separate them.
- **Volume 65**, **Pan left 20**, **Louder** and **Quieter** change the selected track. **Main 75** sets the output.
- **Mute drums**, **Unmute track 2**, **Solo track 1** and **Unsolo track 1** work across tracks.

Use **Undo** for the last edit. Adding backing and changing tempo are separate edits. During a take you can read the guide and check the mix. Finish the take before asking Roadie to change anything.

## Sound design

Describe the tone you want — such as "darker, like a cellar bar" or "tight palm-muted 90s stack" — and a language model turns your request into full voice and pedalboard settings ready to play. One tap restores your previous sound.

![Sound design with a wish, the answer in a sentence, and three new sounds in a list, each with a button to hear it and one to keep it](../../site/pictures/ask.webp)

1. Open **Roadie** and tap **Sound design**.
2. Type your description, or tap a starter prompt such as "More space" or "Like an old record".
3. Play through the suggestions on your MIDI keyboard or guitar. Ask for follow-up adjustments, try another variation, or tap **Keep** to save it under **My sounds**.

Each reply returns one, two or three sound ideas — set **Sounds in one answer** on the service settings page. Generation can take a few seconds to a minute depending on the model, and your current sound stays playable while you wait.

To request a tone for a song missing from [Which song?](song-tones.md#a-song-that-is-not-in-the-list), tap **Not in the list. Ask for it** there to pre-fill the prompt.

## Choose who answers

On first use, either **sign in with your own subscription** or pick an API-key / local model service.

### Sign in with your subscription (no API key, no terminal)

Open **Sound design → Sign in with your subscription** to use your existing **Antigravity**, **Claude**, or **ChatGPT** account via its official local CLI — Roadie never sees, copies, or stores your OAuth tokens.

- **Desktop app:** Click **Sign in** beside a provider to open browser OAuth or show a copyable one-time device code, then pick a model and click **Use for Sound design**. Switch on **Allow browser sign-in bridge** to let Roadie Web (GitHub Pages, localhost, or any self-hosted deployment) pair securely over `127.0.0.1:47621` with PKCE + a matching code.
- **Browser app:** Click **Pair with this computer**, confirm the matching code in the approval card, and design sounds over live **AG-UI** streams with interactive **Amp** and **Pedal** cards.
- **Phone or no Desktop app:** Copy a ready-made prompt into the Antigravity, Claude, or ChatGPT app, then paste the JSON reply back to build, loudness-level, and tune the sound with interactive **Amp** and **Pedal** cards.

See [Subscription bridge, AG-UI, and MCP Apps cards](../develop/subscription-bridge.md) for the open protocol and self-hosting guide.

### API keys and local models

| Service | What you need |
|---|---|
| **Claude** | An Anthropic API key with credit (a consumer Claude subscription alone does not cover direct API calls). In the desktop app, if you are signed in locally with Anthropic's CLI tools, you can instead switch on **Use this computer's Claude sign-in**, or [connect Claude Code or Claude Desktop](let-an-ai-app-do-it.md) without an API key |
| **Google Gemini** | An API key from Google AI Studio. Includes a free tier; Google may use free-tier requests to improve its products |
| **OpenAI** | An OpenAI API key with credit |
| **OpenRouter** | One key covering models from many providers, including free options |
| **Ollama** | Nothing to buy. Runs locally and privately on your computer — start Ollama first |
| **LM Studio** | Nothing to buy. Runs locally and privately on your computer — load a model and start LM Studio's server first. In the browser app, enable **Enable CORS** in LM Studio's server settings |
| **Other service** | Any endpoint compatible with the OpenAI chat completions format, with an optional key (**Key, if it needs one**). Browser use requires CORS support on the server |

Paid APIs bill per request; set a monthly spend cap in your provider dashboard.

> [!NOTE]
> Tone quality depends on model capability. Small local models generally know less about studio rigs and synthesis parameters than frontier models.

## Your key

- **Desktop app & paired browser (`API Key Vault`):** stores keys directly in your operating system's credential store — Windows Credential Manager, macOS Keychain, or Linux Secret Service (on Linux systems without a keyring, keys stay in memory only until Roadie closes). Raw keys are never sent back to the browser page. You can also store keys from stdin with `roadie --set-key <claude|openai|gemini|openrouter> --verify`, check status with `roadie --check-setup`, and [connect an AI app](let-an-ai-app-do-it.md#connect-the-desktop-app).
- **Standalone browser app:** when the desktop bridge is not running, **Sign in & API Key Vault** lets you encrypt Claude and OpenAI keys locally in your browser using `PBKDF2-SHA256` (310,000 iterations) and `AES-256-GCM` with a passphrase you choose. Keys are never written in plain text and load into memory only while the tab stays open. On public shared domains such as `github.io`, vault ciphertext and pairing tokens are kept in `sessionStorage` rather than `localStorage`.
- Keys are sent exclusively to the provider you selected and are never written into `.roadie.json` songs, `.rhsound.json` sounds, `.rhprofile.json` profiles or preferences.

## What has not been tried

This workflow has been tested against a simulated server that follows each provider's API format, not yet live against every commercial and local provider one by one. If a provider rejects a request or returns malformed patches, [open an issue](https://github.com/matischneider082/Roadie/issues) naming the service and error message — without pasting your API key.

## What is sent

Only your prompt, the current sound's patch parameters, and earlier turns of the current tone conversation — never your MIDI notes, recordings or other songs. [Privacy](privacy.md) lists every network call in detail.
