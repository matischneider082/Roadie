# Privacy

You can play and record without an account. Roadie has no advertising, no telemetry and no analytics, so nobody counts or follows what you do. Your work stays on your device unless you decide otherwise. Online services and sharing are up to you.

## What is kept, and where

| What | Browser app | Desktop app |
|---|---|---|
| Your songs | In this browser. You can save them as files | In the folder **Roadie** in your Documents, as `.roadie.json` files |
| Your settings and **My sounds** | In this browser. You can save your sounds as files | In the settings folder of your user account |
| The sounds under **Played lately** | In this browser, the last eight | Only until you close Roadie |
| Sound profiles that you measured | In this browser, under **Showroom → My profiles**. They hold numbers and settings, never a recording. You can save them as files | Under **My sounds**, if a connected AI app puts one there |
| API keys for language models | Only until you close the page. **Remember on this device** keeps them in this browser, not encrypted. The [vault](ask-for-a-sound.md#your-key) keeps them encrypted with your passphrase. At an address that Roadie shares with other pages, the vault lasts only until you close the tab | In the password store of your computer: Windows Credential Manager, macOS Keychain or Linux Secret Service |
| The last five minutes you played, for **Capture** | Only until you close the tab | Only until you close Roadie |

If you clear the site data of your browser, the songs, sounds and profiles in it are gone.

- **When you ask Roadie something**, it looks in its own copy of this guide, and it carries out your requests on your device. It remembers the last twelve turns while it is open. **Sound design** is a separate conversation, and only what you write there goes to the service you chose.
- **A clip** shows your neck or keys, and a video has the sound that Roadie plays. In the desktop app, FFmpeg makes the file on your computer, and temporary files are removed afterwards. In the browser app, **Share** opens what your device offers for sharing. Saving a clip sends nothing.
- **[Play a song](play-a-song.md)** reads the file you choose on your device. The file does not become one of your songs, and what you play does not go into **Capture**. Your corrections, your personal bests and, in the browser app, the last settings for each song are kept on this device, without the file itself. Open the file again to go on with it.
- **Scoring with a microphone** is up to you. Roadie listens while you play and during **Measure with eight clicks**, and lets go of the microphone when you pause or leave.
- **Scores, tabs and PDF pages** that you [import](scores-and-tabs.md) are read on your device. Roadie does not keep the file or the text, only the song it makes of the notes.
- **A link to a sound** has only the settings of that sound in it. They stand in the part of the address that browsers do not send to a server. Whoever opens the link decides whether to take the sound.
- **A song** that you give away or play in a session has its notes in it. Share only songs that you may share.

## What is sent, when, and to whom

| When | What | To whom |
|---|---|---|
| You use **Sound design** | What you write, the settings of the sound on your track, what was said before in that conversation, and your key if the service needs one | The service you chose, or the model on your computer |
| You pair the browser app with the desktop app | What the pairing needs, and your requests | Roadie on this computer, or another bridge whose address you confirmed. Wishes for a sound go on to the service you chose |
| You [let an AI app in](let-an-ai-app-do-it.md) | What it asks for, such as the state of your song, gear, a sound profile or the notes of some bars | That AI app on your computer, which sends it on to the company behind its model |
| You switch on [live MCP](let-an-ai-app-do-it.md#control-the-open-web-song) in a player on a server of your own | The tracks, notes and settings that are asked for, and the answers to changes | That server, and every AI app that has its token. Projects on the server are stored there separately |
| You take part in a session on **Same Wi-Fi** | The song, notes, changes, and the names people typed | The devices in the session. This is not encrypted |
| You take part in a session on **Anywhere** | The same, encrypted | The devices that were let in, through the company Cloudflare |
| You open an **Anywhere** link | A test whether the new address can be reached | Cloudflare |
| You agree to download `cloudflared` on Windows, the first time and then about once a month, or tap **Download the program** on macOS or Linux, where your browser fetches the file | A request for this program | GitHub, where Cloudflare publishes it |
| You choose **YouTube Music** for a [pinned song](song-tones.md#the-pinned-song) | The artist and the title, as a search that opens in your browser | YouTube Music, which belongs to Google |
| You open the browser app or load a recorded instrument | Requests for these files | The server that has the player |

Somebody else can run Roadie on a server where you sign in. **Save to cloud** there copies **My sounds** and the settings of your controller to that server. Whoever runs it can read the copy, and each one you save replaces the last. Your songs are not in it, so save them separately. Signing out leaves your sounds and settings on your device. Such a server can also have rooms that use music players and language models of others. Read its privacy terms before you join.

- The browser can check whether there are newer files of the app. Roadie sends no crash reports.
- **Sound design** does not need the notes you recorded. An AI app that you let in can ask for them, and may send them to the company behind its model.
- The tuner, scoring with a microphone, **Measure a sound** in the [Showroom](showroom.md) and [your real guitar](real-guitar.md) in the desktop app all work on your device. A live session shares notes and changes, never your microphone.
- What comes in through a microphone or a cable is not stored, with one exception: in the desktop app, a [video clip](layout-and-clips.md#share-a-video-or-gif) has everything that Roadie plays in it, also a guitar that you hear through Roadie. This sound is in the clip you save. Until the clip is finished it is also in a temporary file.

## This website

[getroadie.cloud](https://getroadie.cloud/) has this guide and the pages around it. Nothing there follows you, no fonts come from elsewhere, and there are no cookies for advertising. The release checklist for developers keeps your ticks in your browser until you clear them.

**Play** opens [getroadie.studio](https://getroadie.studio/), which keeps your songs, sounds and settings in your browser, for that address only. If you have used the browser app at another address before, your browser still has [the songs from there](troubleshooting.md#songs-from-an-earlier-address).

The browser app can reach the services, the programs on your computer and the sessions that you choose. Each server gets what every website gets, your internet address (IP address) included.

## Third-party AI providers

When you ask the language model of another company for a sound, or let an AI app in, the privacy terms of that company apply. Some free offers use what you write to train their models. Read the terms before you write anything personal.
