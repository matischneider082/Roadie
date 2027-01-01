# Roadie and Sound design

Tap **Roadie** in the corner of Play, Arrange or Mix, or press `S`. On a phone it is under **Menu**. You can do two things there:

- **Ask or tell Roadie** something, such as “How do I loop?” or “Set the tempo to 72”. Roadie looks it up in this guide or does it. This happens on your device, without an account, a key or a language model.
- **Describe a sound** under **Sound design**, such as “darker, like a cellar bar”. A language model works it out. You choose which one answers.

![Roadie beside the fretboard after adding a blues shuffle and setting the tempo to 96 bpm](../../site/pictures/roadie.webp)

`Esc` goes back one page at a time and then closes the panel. Tap **Roadie** again to close it at once. On a large screen you can [let the panel float](layout-and-clips.md#let-roadie-float).

Roadie is the guitar pick beside that word. In the browser app it looks glad when it has changed something and while new sounds wait for you, and it nods while your song plays. Tap **Change** below the large pick to choose its shape and its colour. Your choice stays on this device.

## Local commands

Say it in your own words: **Set the tempo to 72**, **Turn the click on**, **Loop bars 1 to 4** or **Turn the bass down**. Roadie touches your song only when it has understood every word. Otherwise it says so and offers requests that work.

**Commands** at the foot of the panel lists what Roadie can do, and **Guide** opens this guide. You can tap each request and each page that it names.

- **Play blues backing at 96 bpm** plays a backing. If there is no drum part, Roadie adds eight bars first. **Play backing** uses the drum part you have. **Make the drums quieter** changes how loud it is, and **Stop** ends it.
- **Check my mix** tells you about levels, and about tracks that are muted or solo.
- **Tempo 110**, **Click on**, **Cycle on** and **Rewind** are about playing. The tempo goes from 30 to 300.
- **More space**, **Less echo**, **Brighter**, **Drive 25** or **Warmer** change the sound of the track you play.
- **Volume −6 dB**, **Volume 65%**, **Pan left 20**, **Louder** and **Quieter** change that track in the mix. **Main 75** sets the volume of everything.
- **Mute drums**, **Unmute track 2**, **Solo track 1** and **Unsolo track 1** work on any track.
- **Fix my timing** finds the rhythm you played on a track, such as eighths, triplets or a shuffle, and pulls your notes towards it. It tells you how far off they were. Your playing is kept: **Timing as I played it** brings it back. **Tighten the rhythm a little** or **completely** does less or more.
- **Build an effect: warm tape echo with a little spring reverb** sets up the pedalboard from your description. **Add heavy tremolo to the drums**, **Remove the echo** and words such as **lo-fi**, **dreamy**, **underwater** or **telephone** work too. The sound stays about as loud as it was. You can change every part of it on the **Pedalboard**, and Roadie says which words it did not know.

Roadie works on your notes and on its own sounds. It does not record sound, so it cannot cut, reverse or separate a recording.

**Undo** takes back the last change. Adding a backing and changing the tempo are two changes. While you record, you can read the guide and check the mix. Finish the take before you ask Roadie to change anything.

## Sound design

Describe the sound you want, such as “darker, like a cellar bar” or “tight palm-muted 90s stack”. A language model turns that into the settings of a sound and its pedalboard.

![Sound design with a wish, the answer in a sentence, and three new sounds in a list, each with a button to hear it and one to keep it](../../site/pictures/ask.webp)

1. Open **Roadie** and tap **Sound design**.
2. Type your description, or tap one of the examples, such as “More space” or “Like an old record”.
3. The first sound is on the track you play, so play it. Tap another one to try that, or say what should change.
4. Tap **Keep** to have a sound under **My sounds**. In the browser app, **Tune** opens the one on your track on the **Pedalboard**.

You get one, two or three sounds for each wish. Choose how many under **Sounds in one answer**, on the page of your service. It takes a few seconds to a minute, and you can go on playing meanwhile.

- **Back to …** brings back the sound from before your last wish. In the browser app it also offers the one from before the whole conversation.
- **Start over** empties the conversation. **Bring it back** returns it, until you ask for something new.
- **If you close the panel** in the browser app, a notice says when the sounds are ready, and nothing changes until you tap one. In the desktop app, closing the panel cancels the wish.

For the sound of a song that is [not in the list](song-tones.md#a-song-that-is-not-in-the-list), tap **Not in the list. Ask for it** there. Your wish is then already written.

## Choose who answers

The first time, Roadie asks **Who should answer?** If you pay for Antigravity, Claude or ChatGPT, sign in with that. Otherwise take a key from one of the services, or run a model on your own computer.

### Sign in with your subscription

Under **Sound design → Sign in with your subscription** you use the account you already have with **Antigravity**, **Claude** or **ChatGPT**. You need no key and no terminal. You sign in with the program of that company on your computer, so Roadie never sees your sign-in.

- **In the desktop app**, tap **Sign in** beside a name. Your browser opens, or you get a code to copy. Then tap **Use for Sound design** and choose a model. If the program of the company is missing, **Install** leads you to it.
- **In the browser app**, with the desktop app on the same computer: switch on **Allow browser sign-in bridge** in the desktop app. Then tap **Pair with this computer** in the browser app, and approve it if both show the same code. The page shows the address of the bridge. If a link names another one, Roadie asks before it uses it.
- **On a phone, or without the desktop app**, tap **Copy sound-design prompt** and paste it into the app of Antigravity, Claude or ChatGPT. Copy the whole answer, paste it into the field in Roadie, and tap **Build the sounds**.

How this works, and how to run it on a site of your own, is on the page [Sign in with a subscription](../develop/subscription-bridge.md) for developers.

### API keys and local models

An API key is a long password that lets one program use a service. You create it on the website of the service, and it is paid for apart from a subscription.

| Service | What you need |
|---|---|
| **Claude** | An API key from Anthropic, with credit. If you use Anthropic's own tools on this computer, the desktop app offers **Use this computer's Claude sign-in** instead. You can also [connect Claude Code or Claude Desktop](let-an-ai-app-do-it.md) without a key |
| **Google Gemini** | An API key from Google AI Studio. Some use of it is free, and Google may use free requests to improve its products |
| **OpenAI** | An API key from OpenAI, with credit |
| **OpenRouter** | One key for models of many makers, some of them free |
| **Ollama** | Nothing to buy. It runs on your computer, and nothing leaves it. Start Ollama first |
| **LM Studio** | Nothing to buy. It runs on your computer, and nothing leaves it. Load a model and start the server of LM Studio first. For the browser app, switch on **Enable CORS** in its settings |
| **Other service** | The address of a service that works like the one of OpenAI, and a key if it needs one. For the browser app, its server has to allow requests from web pages (CORS) |

**Ollama**, **LM Studio** and **Other service** are under **More ways**. On a phone or a tablet, the browser app leaves out the two that run on a computer.

- **Test** tries out a key, **Change** takes another one, and **Forget** asks before it deletes it.
- **Model** lists the ones that suit sounds first, each with what it is good for. You can also type any other name.

> [!NOTE]
> A paid service charges for each wish, so set a monthly limit on its website. Large models know more about amps and synthesisers than small ones on your own computer.

## Your key

Your API key goes only to the service you chose. It is never written into your songs, sounds, profiles or settings. Where it is stored depends on the app:

- **In the desktop app**, in the password store of your computer: the Windows Credential Manager, the macOS Keychain or the Linux Secret Service. On a Linux computer without one, Roadie forgets the key when you close it. A browser app that you paired can use these keys, but never gets to see them.
- **In the browser app**, nowhere: a key that you paste on the page of a service is forgotten when you close the page. **Remember on this device** keeps it in this browser. It is not encrypted there, so others who use this device could find it. The switch is missing at addresses that Roadie shares with other pages.
- **In the browser app, with a passphrase**: **API Key Vault** on the page **Sign in with your subscription** keeps keys for Claude and OpenAI encrypted in this browser, with a passphrase only you know. The pages of these two services then offer **Unlock the vault**. Once unlocked, the keys stay in memory until you close the tab.

A sign-in bridge on another computer gets a key only after you have allowed it on the page **Sign in with your subscription**.

## What has not been tried

We have tested this with a stand-in that answers in the way of each service, and not yet with every one of the services themselves. If one refuses your wish or its answer makes no sense, [tell us](https://github.com/matischneider082/Roadie/issues) its name and the message. Leave your key out. GitHub asks for an account.

## What is sent

Only your wish, the settings of the sound on your track, and what was said before in the same conversation. Your notes, recordings and other songs are never sent. [Privacy](privacy.md) lists everything that Roadie sends.
