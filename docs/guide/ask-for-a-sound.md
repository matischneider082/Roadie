# Roadie and Sound design

Tap **Roadie** in the corner of Play, Arrange or Mix, or press `S`. On a phone it is under **Menu**. Ask a question such as “How do I loop?” to search this guide on your device. This works without a model, account or key. On large screens, tap **Float** to take Roadie off its side: drag it by its title, size it at its lower right corner, and push it against the left or right side to dock it there. In the browser app, a tap on that corner offers sizes and places without any dragging. In the desktop app, **Window** then gives Roadie a window of its own. Escape goes back one page at a time before it closes the panel. Tap Roadie again to close it at once.

Roadie is the guitar pick beside that word. In the browser app it looks glad when it has changed something and while new sounds wait for you, and it nods while your song plays. Tap **Change** below the large pick in the panel to choose its shape and colour. Your choice stays on this device.

![Roadie beside the fretboard after adding a blues shuffle and setting the tempo to 96 bpm](../../site/pictures/roadie.webp)

## Local commands

Say it in your own words: **Set the tempo to 72**, **Turn the click on**, **Loop bars 1 to 4** or **Turn the bass down**. Roadie touches your song only when it understood every word. When it did not, it says so and offers requests that work. **Commands** at the foot of the panel lists what it can do, and **Guide** opens this guide. You can tap each request and each page it names.

Try **Play blues backing at 96 bpm**. If there is no drum part, Roadie adds eight bars, cues the backing and plays. **Play backing** uses an existing drum part. **Make the drums quieter** changes the backing level. **Stop** ends playback. **Check my mix** reports levels, muted tracks and solos.

- **Tempo 110**, **Click on**, **Cycle on** and **Rewind** control playback. The tempo goes from 30 to 300.
- **More space**, **Less echo**, **Brighter**, **Drive 25** or **Warmer** shape the selected sound.
- **Volume −6 dB**, **Volume 65%**, **Pan left 20**, **Louder** and **Quieter** change the selected track. **Main 75** sets the output.
- **Mute drums**, **Unmute track 2**, **Solo track 1** and **Unsolo track 1** work across tracks.
- **Fix my timing** finds the rhythm you played on the selected track, eighths, triplets, a shuffle and so on, and pulls your notes toward it. It tells you how far off they were. Your playing is kept: **Timing as I played it** brings it back. **Tighten the rhythm a little** or **completely** does less or more.
- **Build an effect: warm tape echo with a little spring reverb** sets up units on the pedalboard from your description. **Add heavy tremolo to the drums**, **Remove the echo** and words like **lo-fi**, **dreamy**, **underwater** or **telephone** work too. The sound stays about as loud as it was, every part can be changed on the **Pedalboard**, and Roadie says which words it did not know.

The last two work on notes and on Roadie's own sounds. Roadie does not record audio clips, so it cannot chop, reverse or separate them.

Use **Undo** for the last edit. Adding backing and changing tempo are separate edits. During a take you can read the guide and check the mix. Finish the take before asking Roadie to change anything.

## Sound design

Describe the tone you want — such as "darker, like a cellar bar" or "tight palm-muted 90s stack" — and a language model turns your request into full voice and pedalboard settings ready to play. The first sound goes straight onto the track you play. **Back to …** brings back the sound from before the last wish. In the browser app it also offers the one from before the whole conversation.

![Sound design with a wish, the answer in a sentence, and three new sounds in a list, each with a button to hear it and one to keep it](../../site/pictures/ask.webp)

1. Open **Roadie** and tap **Sound design**.
2. Type your description, or tap a starter prompt such as "More space" or "Like an old record".
3. Play through the suggestions on your MIDI keyboard or guitar. Ask for follow-up adjustments, try another variation, or tap **Keep** to save it under **My sounds**. In the browser app, **Tune** opens the sound on your track on the **Pedalboard**.

Each reply returns one, two or three sound ideas — set **Sounds in one answer** on the service settings page. Generation can take a few seconds to a minute depending on the model, and your current sound stays playable while you wait.

In the browser app you can close the panel meanwhile. A notice says when the sounds are ready, and nothing changes until you tap one. In the desktop app, closing the panel cancels the wish.

**Start over** empties the conversation. **Bring it back** returns it for as long as you have not asked for anything new.

To request a tone for a song missing from [Which song?](song-tones.md#a-song-that-is-not-in-the-list), tap **Not in the list. Ask for it** there to pre-fill the prompt.

## Choose who answers

On first use, **Who should answer?** asks which one you can use. **Sign in with your subscription** comes first, then the services that take an API key. **Ollama**, **LM Studio** and any other service are under **More ways**. On a phone or tablet, the browser app leaves out the two that run on a computer.

### Sign in with your subscription (no API key, no terminal)

Open **Sound design → Sign in with your subscription** to use your existing **Antigravity**, **Claude**, or **ChatGPT** account via its official local CLI — Roadie never sees, copies, or stores your OAuth tokens.

- **Desktop app:** Click **Sign in** beside a provider to open browser OAuth or show a copyable one-time device code, then click **Use for Sound design** and pick a model. Switch on **Allow browser sign-in bridge** to let the browser app, at whichever address you open it, pair securely over `127.0.0.1:47621` with PKCE + a matching code.
- **Browser app:** Click **Pair with this computer**, confirm the matching code in the approval card, and ask for sounds as with any other service. The page shows the address of the bridge. If a link names another one, Roadie asks before it uses it.
- **Phone or no Desktop app:** Copy a ready-made prompt into the Antigravity, Claude, or ChatGPT app, then paste the reply back. Roadie makes the sounds from it and matches their loudness, and **Tune** opens the one on your track on the **Pedalboard**.

See [Subscription bridge, AG-UI, and MCP Apps cards](../develop/subscription-bridge.md) for the open protocol and self-hosting guide.

### API keys and local models

| Service | What you need |
|---|---|
| **Claude** | An Anthropic API key with credit (a key is paid for apart from a subscription). In the desktop app, if you are signed in locally with Anthropic's CLI tools, you can instead switch on **Use this computer's Claude sign-in**, or [connect Claude Code or Claude Desktop](let-an-ai-app-do-it.md) without an API key |
| **Google Gemini** | An API key from Google AI Studio. Includes a free tier; Google may use free-tier requests to improve its products |
| **OpenAI** | An OpenAI API key with credit |
| **OpenRouter** | One key covering models from many providers, including free options |
| **Ollama** | Nothing to buy. Runs locally and privately on your computer — start Ollama first |
| **LM Studio** | Nothing to buy. Runs locally and privately on your computer — load a model and start LM Studio's server first. In the browser app, enable **Enable CORS** in LM Studio's server settings |
| **Other service** | Any endpoint compatible with the OpenAI chat completions format, with an optional key (**Key, if it needs one**). Browser use requires CORS support on the server |

**Test** tries out a key, **Change** takes another one, and **Forget** asks before it deletes it. Under **Model** the ones that suit sounds come first, each with what it is good for. You can also type any other name.

Paid APIs bill per request; set a monthly spend cap in your provider dashboard.

> [!NOTE]
> Tone quality depends on model capability. Small local models generally know less about studio rigs and synthesis parameters than frontier models.

## Your key

- **Desktop app & paired browser (`API Key Vault`):** stores keys directly in your operating system's credential store — Windows Credential Manager, macOS Keychain, or Linux Secret Service (on Linux systems without a keyring, keys stay in memory only until Roadie closes). Raw keys are never sent back to the browser page. You can also store keys from stdin with `roadie --set-key <claude|openai|gemini|openrouter> --verify`, check status with `roadie --check-setup`, and [connect an AI app](let-an-ai-app-do-it.md#connect-the-desktop-app).
- **Browser app, page of a service:** a key you paste there is forgotten when you close the page. **Remember on this device** keeps it in this browser instead. It is not encrypted there, so others who use this device could find it. The switch is missing at web addresses that other pages share, such as `github.io`.
- **Browser app, vault:** when the desktop bridge is not running, the page **Sign in with your subscription** also has a vault, which encrypts Claude and OpenAI keys locally in your browser using `PBKDF2-SHA256` (310,000 iterations) and `AES-256-GCM` with a passphrase you choose. While it is locked, the pages of Claude and OpenAI offer **Unlock the vault**. Unlocked keys are in memory only while the tab stays open. On public shared domains such as `github.io`, vault ciphertext and pairing tokens are kept in `sessionStorage` rather than `localStorage`.
- Keys are sent exclusively to the provider you selected and are never written into `.roadie.json` songs, `.rhsound.json` sounds, `.rhprofile.json` profiles or preferences. A sign-in bridge on another computer gets a key only after you allow it on the page **Sign in with your subscription**.

## What has not been tried

This workflow has been tested against a simulated server that follows each provider's API format, not yet live against every commercial and local provider one by one. If a provider rejects a request or returns malformed patches, [open an issue](https://github.com/matischneider082/Roadie/issues) naming the service and error message — without pasting your API key.

## What is sent

Only your prompt, the current sound's patch parameters, and earlier turns of the current tone conversation — never your MIDI notes, recordings or other songs. [Privacy](privacy.md) lists every network call in detail.
