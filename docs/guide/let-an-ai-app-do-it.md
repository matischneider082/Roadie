# Let an AI app do it

Ask your AI app to make a sound warmer, add a bass part from a tab or play the song.
Choose the connection for the player you are using.

## Control the open web song

1. Open the [self-hosted Roadie player](../../services/tones/README.md) at `/app/` and start sound.
   Connect your AI app to the same server’s `/mcp` endpoint using its private bearer token.
   Keep the token in the AI app’s connection settings.
2. Open the song you want, click its name and choose **Enable live MCP**. The song button
   shows **MCP live** and a six-character code.
3. Tell the AI app the code. Try “On my live tab, turn the guitar tone down to 35,
   pan it 15 left, then play it.” You see the edits in the player and hear playback there.
4. Use **Undo** in the player to revert a change. Choose **Song → Disconnect MCP** to end
   access. Switching songs, reloading or losing the connection also ends access.

Anyone with the server token can inspect this song and edit it while connected.
Edits autosave in this browser. The AI app can read requested tracks and notes, change
sounds, mix and tempo, add tracks, select the instrument and start or stop playback.
Recording stays under your control. Remote changes pause while you record.
See the [live tools and examples](../../services/tones/workflows.md#control-an-open-web-song).

## Connect the desktop app

1. In the Play view tap **Ask for a sound**, then open the list of services and choose **Connect an AI app**.
2. Switch on **Let AI apps change my sounds and notes**. It is off until you do.
3. Choose your app and follow the steps shown for it. **Copy** gives you exactly what to paste.
4. Close the AI app and open it again, then ask it for a sound.

We have connected Claude Code ourselves. The steps for the other apps follow their own manuals. If one of them does not work, [tell us](https://github.com/matischneider082/Roadie/issues).

The page shows who is connected and what they last did, and Roadie says so on the screen each time something changes.

## What an AI app can do on the desktop

- See the tracks and sounds of the open song, and read the notes on a track.
- Change a sound, the tempo and the drummer.
- Put a recording on time, or a little behind the beat.
- Repair single notes: a slipped fret, or one that is too loud.
- Write a part on a new track and mute yours meanwhile.
- Mute a track, let it play alone, set its volume, or rename it.
- Play a short phrase, and start or stop the song.
- Keep, rename and delete your own sounds.

## Put a recording right

Record something first. Then ask in your own words:

| You say | What happens |
|---|---|
| "Put my recording on time" | Every note moves to its beat. The notes of a chord stay together |
| "Not so strict, leave some life in it" | The notes move only a part of the way |
| "Play it lazier, behind the beat" | Everything comes a few hundredths of a second later, with a little swing if you like |
| "I slipped in bar 3, repair it" | Only the notes that went wrong change |
| "Play my chords like a relaxed soul player, on a new track" | A new part with the same chords. Your recording is muted, not deleted |
| "Go back" | The last change is taken back |

- Say which track and which bars you mean, if it is not all of what you just played.
- Your original comes back with **Undo** until you close the song. To keep both, say "on a new track".
- If you were playing on a track that is replaced, your guitar goes along to the new one.
- An AI app reads the notes. It does not hear how they feel. Listen, and tell it what is still wrong.

We have tried this with made-up recordings, and with one recording from a real guitar.

## Limits of the local desktop connection

- See your files, your other songs or your keys.
- Undo your work. It can take back only its own changes.
- Change notes, tracks, the tempo or the drummer while you record. It can still change the sound you play.
- Reach Roadie from another computer or another user account.

Everything it changes can be undone with **Undo**. If Roadie is closed when the AI app needs it, it opens by itself. To end the connection, switch it off again.

> [!NOTE]
> The AI app sends what it reads here to its own maker, as with everything else you use it for: names of tracks and sounds, their settings, the notes it reads, and your request.
