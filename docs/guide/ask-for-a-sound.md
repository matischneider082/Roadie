# Ask for a sound

Say what you want to hear, such as "darker, like a cellar bar". A language model turns it into settings, and the new sound is on your guitar. One tap brings the old one back.

![Ask for a sound: a wish, the answer in a sentence, and three new sounds in a list, each with a button to hear it and one to keep it](../../site/pictures/ask.webp)

1. In the Play view tap **Ask for a sound**, or press `S`.
2. Type your wish. Or tap a starter, such as "More space" or "Like an old record".
3. Play. Ask for a change, try another idea, or tap **Keep** to put it under My sounds.

An answer has one to three ideas. You choose how many under **Sounds in one answer**, on the page of the service. It can take from a few seconds to a minute or two, and your guitar keeps the old sound until then.

For the sound of a song that [Which song?](song-tones.md#a-song-that-is-not-in-the-list) does not know, tap **Not in the list. Ask for it** there. The words are then already filled in.

## Choose who answers

The first time, Roadie asks which service to use. You need your own account there, or a program on your computer.

| Service | What you need |
|---|---|
| Claude | An API key from Anthropic, with credit. A Claude subscription alone is not enough. In the app you can also [let Claude do it](let-an-ai-app-do-it.md) with the subscription you have |
| Google Gemini | A key from Google AI Studio. There is a free tier, whose requests Google may use to improve its products |
| OpenAI | An API key with credit |
| OpenRouter | One key for models from many makers, some of them free |
| Ollama or LM Studio | Nothing. The model runs on your computer, and your wish does not leave it |
| Another service | Any address that speaks the same language as OpenAI's chat |

Paid services usually charge a little for each question. Set a limit in your account there.

> [!NOTE]
> The sound a model makes depends on the model. Small ones on your own computer know less about instruments than large ones do.

## Your key

- The app keeps it in the password store of your system: Credential Manager on Windows, the keychain on macOS, and the Secret Service on Linux. A Linux computer without one keeps the key only until you close Roadie.
- The browser version forgets it when you close the page. On the public website it cannot do otherwise, because other pages may live under the same `github.io` name and could read what it keeps. If you run the browser version from an address of your own, there is a switch **Remember on this computer**. The key is then kept in this browser without a password, and anybody who uses the browser can find it. For regular use, the app is the better place.
- It is sent to the service you chose and to nobody else. It is never written into songs, sounds or settings.

## What has not been tried

This has been tested with a made-up language model that answers as the services say they do. We have not yet gone through the real ones, one by one. If a service refuses your wish, or answers with something odd, [tell us which one](https://github.com/matischneider082/Roadie/issues) and what the panel said, but leave out your key.

## What is sent

Your wish, the settings of the current sound, and the earlier wishes and answers of the same conversation. Not what you play, and not your songs. [Privacy](privacy.md) has the whole list.
