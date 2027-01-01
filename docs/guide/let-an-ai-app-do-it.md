# Let an AI app do it

An AI app on your computer can work on your song, such as Claude Code, Claude Desktop, Codex, Antigravity, Cursor or VS Code. You ask in its own chat, such as “make my lead smokier” or “put bar 3 on time”, and hear the change in Roadie. You need no API key, because the AI app uses the account you have there.

This works with the desktop app. The browser app can only do it [with a server of your own](#control-the-open-web-song).

## Connect the desktop app

1. Tap **Roadie**, then **Sound design**. Open the list of services and choose **Connect an AI app**.
2. Switch on **Let AI apps change my sounds and notes**. It is off until you do.
3. Choose your AI app. For **Claude Desktop**, **Antigravity**, **Cursor** and **VS Code**, tap **Connect automatically**, or follow the steps below the button yourself. For **Claude Code** and **Codex (ChatGPT)**, copy the command you see and run it in a terminal.
4. Start your AI app again, and ask it what it sees in Roadie.

If Roadie is closed when the AI app needs it, it opens by itself.

Only Claude Code has been tried from beginning to end so far. If another one does not connect, [tell us](https://github.com/matischneider082/Roadie/issues). GitHub asks for an account.

## What you can ask for

Say it in your own words. These are only examples:

| What you want | You could say |
|---|---|
| A sound that comes close to something | “Find me something like a warm tweed combo with a soft microphone” |
| Another sound on your track | “Make my lead smokier”, “Less echo and a little more drive” |
| To know what you hear | “What is on my pedalboard?”, “Is this bass darker than the last one?” |
| To hear it first | “Play a quiet phrase with it” |
| To keep it | “Save this as Smoky lead”, “Put the sound from this file under My sounds” |
| To know about gear | “Which cabinet suits this amp, and why?” |
| More tracks | “Add a slow shuffle drummer”, “Write a bass line for bars 1 to 8” |
| A better balance | “Turn the drums down a little and mute the organ” |
| Another tempo | “Set the tempo to 92 and play it” |
| The last change gone | “Go back” |

For a sound, the AI app can look through Roadie's own sounds, **My sounds** and everything in the [Showroom](showroom.md). It does not hear as you do: it gets measurements of a sound, such as how loud, how bright and how long it is. So listen, and tell it what to change.

## Put a recording right

Record something first, then ask:

| You say | What happens |
|---|---|
| “Put my recording on time” | The notes move to the beat, and chords stay together |
| “Not so strict, leave some life in it” | They move only part of the way |
| “Play it lazier, behind the beat” | They come a few milliseconds late, with some swing if you like |
| “I slipped in bar 3, repair it” | Only the notes in bar 3 that were late or wrong change |
| “Play my chords like a relaxed soul player, on a new track” | A new part stands on a track of its own, and your take is muted and not deleted |
| “Go back” | The last change of the AI app is undone |

- Say which track and which bars you mean, unless you mean your latest take.
- **Undo** brings back what you played, for as long as the song is open. Ask for changes “on a new track” to compare both.
- If the AI app replaces the track you play, your keyboard or guitar moves to the new one by itself.

We have tried this with recordings made for testing and with a live take on a MIDI guitar.

## What it cannot do

- It cannot read files on your computer, songs that are not open, or your keys.
- It cannot undo what you did yourself.
- It cannot change notes, tracks, the tempo or drummers while you record. It can still change a sound.
- It cannot connect from another computer, or from another user's account on yours.

## Keep an eye on it

- Roadie shows a notice whenever an AI app changes something. The page **Connect an AI app** shows which ones are connected and what they changed last.
- **Undo** takes back what an AI app did to your song.
- **Take it back** on that page undoes its last change, for as long as you have changed nothing since. It also brings back a sound of yours that was deleted, renamed or replaced, until you close Roadie.
- **Send away** keeps one AI app out until you tap **Let in again** or start Roadie again.
- Switch **Let AI apps change my sounds and notes** off, and no AI app gets in any more. Changes that were already waiting are not made.

> [!NOTE]
> Whatever an AI app reads in Roadie is sent to the company behind it, under the terms of your account there: the names of your tracks and sounds, their settings, the notes of the bars it looks at, and what you write in the chat.

## Control the open web song

The public [browser app](get-roadie.md#in-the-browser) has no connection for AI apps. If you run [a Roadie server of your own](../../services/tones/README.md), an AI app can change the song that is open in a tab.

1. Open the player on your server at `/app/` and start its sound. Connect your AI app to the address `/mcp` of the same server with its private token. Keep the token in the settings of the AI app.
2. Open the song you want, tap its name at the top left and choose **Enable live MCP**. You see a code of six characters for this tab, and the song button says **AI app can edit**.
3. Tell the AI app the code, such as “On my live tab, turn the tone of the guitar down to 35, pan it 15 left, then play it.” You see and hear the changes in the player.
4. **Undo** in the player takes back a change. To end it, tap the name of your song and choose **Disconnect MCP**. It also ends when you open another song, reload the page or lose the connection.

The AI app can read the tracks and notes it asks for, change sounds, the mix and the tempo, add tracks, choose the one you play, and start or stop playback. It cannot record, and it has to wait while you do. Changes are saved in this browser as you go.

Whoever has the token of the server can see this song and change it while it is connected. [The pages of the server](../../services/tones/workflows.md#control-an-open-web-song) have more examples.
