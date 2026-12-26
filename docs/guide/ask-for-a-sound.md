# Ask for a sound

Describe the tone you want — such as "darker, like a cellar bar" or "tight palm-muted 90s stack" — and a language model turns your request into full voice and pedalboard settings ready to play. One tap restores your previous sound.

![Ask for a sound: a prompt, a one-sentence explanation, and three generated sounds, each with buttons to audition and keep](../../site/pictures/ask.webp)

1. In the Play view tap **Ask for a sound** (or press `S`; on a phone open **Controls -> Ask for a sound**).
2. Type your description, or tap a starter prompt such as "More space" or "Like an old record".
3. Play through the suggestions on your MIDI keyboard or guitar. Ask for follow-up adjustments, try another variation, or tap **Keep** to save it under **My sounds**.

Each reply returns one, two or three sound ideas — set **Sounds in one answer** on the service settings page. Generation can take a few seconds to a minute depending on the model, and your current sound stays playable while you wait.

To request a tone for a song missing from [Which song?](song-tones.md#a-song-that-is-not-in-the-list), tap **Not in the list. Ask for it** there to pre-fill the prompt.

## Choose who answers

On first use, pick which language-model service should answer. You bring your own API key or run a local model on your computer.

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

- **Desktop app**: stores keys in your operating system's credential store — Windows Credential Manager, macOS Keychain, or Linux Secret Service (on Linux systems without a keyring, keys stay in memory only until Roadie closes).
- **Browser app**: holds keys in memory only until you close the tab. On the public `github.io` site persistent storage is intentionally disabled because sibling pages on the same origin domain share browser storage. When self-hosted on your own origin, an optional **Remember on this computer** switch stores the key in browser storage without encryption — use the desktop app for routine API-key use.
- Keys are sent exclusively to the provider you selected and are never written into `.roadie.json` songs, `.rhsound.json` sounds, `.rhprofile.json` profiles or preferences.

## What has not been tried

This workflow has been tested against a simulated server that follows each provider's API format, not yet live against every commercial and local provider one by one. If a provider rejects a request or returns malformed patches, [open an issue](https://github.com/matischneider082/Roadie/issues) naming the service and error message — without pasting your API key.

## What is sent

Only your prompt, the current sound's patch parameters, and earlier turns of the current tone conversation — never your MIDI notes, recordings or other songs. [Privacy](privacy.md) lists every network call in detail.
