# Let an AI app do it

Ask your AI app to make a sound warmer, add a bass part from a tab or play the song.
Choose the connection for the player you are using.

## Control the open web song

This needs a self-hosted Roadie MCP server. The public [browser player](get-roadie.md#in-the-browser) has no live MCP connection.
1. Open the [self-hosted Roadie player](../../services/tones/README.md) at `/app/` and start sound.
   Connect your AI app to the same server’s `/mcp` endpoint using its private bearer token.
   Keep the token in the AI app’s connection settings.
2. Open the song you want, tap its name at the top left and choose **Enable live MCP**. The song
   panel shows a tab code of six characters, and the song button says **AI app can edit**.
3. Tell the AI app the code. Try “On my live tab, turn the guitar tone down to 35,
   pan it 15 left, then play it.” You see the edits in the player and hear playback there.
4. Use **Undo** in the player to revert a change. Tap the name of your song at the top left
   and choose **Disconnect MCP** to end access. Switching songs, reloading or losing the connection also ends access.

Anyone with the server token can inspect this song and edit it while connected.
Edits autosave in this browser. The AI app can read requested tracks and notes, change
sounds, mix and tempo, add tracks, select the instrument and start or stop playback.
Recording stays under your control. Remote changes pause while you record.
See the [live tools and examples](../../services/tones/workflows.md#control-an-open-web-song).

## Connect the desktop app

Connect your AI app to the Roadie desktop app over the Model Context Protocol (`roadie-mcp`). Ask in your own chat — "make my lead smokier", "match a warm ribbon-miked tweed combo", "add a slow shuffle drummer", or "put bar 3 on time" — using your existing app sign-in and no separate API key. This local desktop connection works with the desktop app only, because local desktop programs cannot attach directly to a standalone browser tab.

1. Tap **Roadie**, then **Sound design**, then open the list of services and choose **Connect an AI app**.
2. Switch on **Let AI apps change my sounds and notes** (off by default).
3. For **Claude Desktop**, **Antigravity**, **Cursor** or **VS Code**, choose the app and tap **Connect automatically**; the steps for doing it by hand stand below. For **Claude Code** or **Codex (ChatGPT)**, copy the command shown and run it in a terminal.
4. Restart your AI app and ask it to inspect or change your studio.

The command `roadie --connect-mcp all` updates settings files only where the configuration folder already exists. Claude Code and Codex still need their individual commands. We have tested Claude Code end to end. If any client fails to connect, [let us know](https://github.com/matischneider082/Roadie/issues).

The connection page shows which apps are connected and what they changed last, and Roadie displays an on-screen notice whenever an AI app changes a sound, track or note. **Send away** beside an app shuts out that one until you tap **Let in again** or open Roadie anew. **Take it back** reverses its last change for as long as you have changed nothing since.

## What an AI app can do on the desktop

`roadie-mcp` publishes **27 local tools** and **11 resources**, 8 of them read-only `roadie://` data and 3 interactive cards:

- **Search the gear encyclopedia and match tones**: `search_gear` filters Roadie's sourced 102-entry gear catalogue (instruments, amp heads, cabinets, microphones and effects), locked factory presets and **My sounds** by category, tag, text query or acoustic bounds (warmth, brightness in Hz, sustain). `match_tone` ranks the top three locked factory presets and recommends a complete pickup, head, cabinet, microphone and pedal rig from target acoustic metrics or descriptive tags.
- **Inspect and exchange reproducible sound profiles**: `get_sound_profile` returns the content-addressed `roadie-derivation/v1` profile (patch config, SHA-256 hashes, measured loudness, brightness, attack, decay and 0–100 stats) for any track or preset. `import_sound_profile` verifies, sanitises, levels and imports a `.rhprofile.json` or `.rhsound.json` object into **My sounds**, reporting any metric drift and optionally equipping it on a track.
- **Read catalogue and lockfile resources directly**: AI clients can read `roadie://encyclopedia` (plus `/instruments`, `/amps`, `/cabs`, `/mics` and `/fx`), `roadie://lock` (all 167 pinned factory derivations), and `roadie://profiles/schema`.
- **Design, measure and manage sounds**: inspect the open project (`get_studio`, `list_sounds`, `list_instruments`), load or sculpt rigs (`choose_sound`, `set_sound`, `change_sound`, `set_macro`), render silent offline acoustic measurements and optional spectrograms (`listen_to_sound`), audition a quiet phrase (`play_phrase`), and save, rename or remove user presets (`save_sound`, `rename_sound`, `delete_sound`).
- **Shape grooves, tracks and recorded notes**: read timing offsets (`read_notes`), quantise or lay a take behind the beat (`tidy_timing`), fix individual notes (`change_notes`), arrange a new part on a fresh track while muting the original (`write_part`), adjust track volume/mute/solo/name (`change_track`), set tempo or add one of the 18 drummers (`set_tempo`, `add_drummer`), control playback (`start_playback`, `stop_playback`), and revert AI edits (`undo`).

## Put a recording right

Record a phrase on your MIDI keyboard or guitar first, then ask in plain language:

| You say | What happens |
|---|---|
| "Put my recording on time" | Notes snap toward the beat grid while chord voicings stay intact |
| "Not so strict, leave some life in it" | Partial quantise strength preserves natural human timing |
| "Play it lazier, behind the beat" | Notes shift slightly late by a few milliseconds, with optional swing |
| "I slipped in bar 3, repair it" | Only the mistimed or wrong-pitched notes in bar 3 are edited |
| "Play my chords like a relaxed soul player, on a new track" | Writes a new part onto a fresh track and mutes your original take without deleting it |
| "Go back" | Reverts the AI app's latest change |

- Name the track and bar range when editing a specific section rather than your latest take.
- **Undo** restores your original performance at any point while the song stays open; ask for changes "on a new track" to compare both side by side.
- If the AI replaces the track you had armed, your MIDI controller moves automatically to the new track.
- The AI reads note timing, velocity and offline acoustic measurements rather than hearing room feel — listen back and tell it what to adjust.

Note-editing tools have been tested with synthetic test recordings and a live MIDI guitar take.

## What the desktop connection blocks

- Reading arbitrary files on your computer, unopened songs or stored API keys.
- Undoing edits that you performed yourself in the Roadie UI.
- Modifying notes, tracks, tempo or drummers while recording is active (live tone adjustments remain allowed).
- Connecting over the network from another machine or another OS user account.

**Undo** reverses what an AI app did to your song. A sound of yours that it deleted, renamed or replaced comes back with **Take it back** on the connection page, for as long as Roadie stays open. If Roadie is closed when a configured AI client invokes `roadie-mcp`, Roadie launches automatically. Switch **Let AI apps change my sounds and notes** off to close access at once, even for edits already waiting.

> [!NOTE]
> Whatever an AI app reads through `roadie-mcp` — track and preset names, patch parameters, sound profiles, requested note bars, and your chat messages — is sent to that AI app's provider under your account's terms.
