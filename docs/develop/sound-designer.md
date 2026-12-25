# The sound designer and AI apps

There are two ways for a language model to reach a sound. In both, whatever the model sends is data: it is checked against the format, brought into range, matched in loudness, and can be undone in one step.

## Ask for a sound

The app sends a wish to a service the player chose, and reads a sound from the answer.

- [`crates/rh-ai`](../../crates/rh-ai) holds everything that is not network: what the model is told, the JSON shape it must answer in, reading and repairing the answer, levelling it, and the request format of each service.
- `Job` takes every decision about the conversation: waiting, trying again without a feature that a server refuses, one request to repair an answer. Both apps only carry out its steps.
- An answer has one to three sounds, as many as the player chose. A wish that comes from "Which song?" says "The sound of" and the title, and what is kept takes the title as its name.
- One table in `format.rs` describes every field of a sound. The schema, the prompt and the reader are made from it. A test fails when a field of `Patch` is missing there.

Claude is reached through Anthropic's own library, the other services with plain web requests. Redirects are not followed, and a key is never sent over plain http outside the home network.

### Keys

The app keeps them in the system's password store. Where a Linux computer has none, they stay in memory and the player is told. The browser version keeps them in memory. It offers to remember one only at an address that no other pages share, so not on `github.io`. A key is only ever put into a request header. It never appears in songs, sounds, settings, logs or error messages. Please keep it that way, and write a test if you touch this.

## AI apps

`roadie-mcp` is a small program that AI apps start. It speaks the [Model Context Protocol](https://modelcontextprotocol.io) to them, and passes requests to the running app over a connection that only the same user on the same computer can open.

- The link is off until the player switches it on.
- The tools reach sounds, tracks, notes, tempo, drummers and measurements. They do not reach files, keys or settings.
- Every change is announced in the app with the name of the AI app.
- An AI app can undo only its own last change, and only while the player has not changed anything since.
- Nothing can be changed during a recording.

### The tools for notes

| Tool | What it does | The `Action` behind it |
|---|---|---|
| `read_notes` | Bar by bar: the beat a note is meant for, how early or late it comes, its key, length and velocity, and the chords | none |
| `tidy_timing` | Grid, strength, swing, and so many milliseconds behind the beat, for all bars or some | `TidyTrack` |
| `change_notes` | Place, length, key and velocity of single notes, by id, or takes them away | `EditNotes` |
| `write_part` | A list of notes on a new track, which can take the place of another one | `AddPart` |
| `change_track` | Mute, solo, volume and name | `SetTrack` |

- A model thinks in bars, beats, note names and milliseconds. [`tools/notes.rs`](../../crates/rh-ai/src/tools/notes.rs) turns them into ticks and back, and uses the same words both ways, so that a line that was read can be changed and sent back.
- What it reads is what is heard: tidied, transposed, and in every repeat of a loop. The edits in [`notes.rs`](../../crates/rh-session/src/notes.rs) of the session start from there too. Where they move notes, they write the timing that is heard into the region and switch off its **Tidy timing**.
- Notes within 45 ms of each other are one strum, up to 150 ms in all. They share a beat and move together.
- Each call is one step for Undo, whatever it touches. That is why these actions exist beside those for single regions.
- Answers have a limit: 32 bars and 400 notes at a time, and a bar that repeats is named, not written out again. So have requests: 500 changes, 1000 new notes.
- Guests in a live session cannot send these actions. [`rights.rs`](../../crates/rh-jam/src/rights.rs) refuses them, whatever the host allows.

### Add a tool

A new tool needs an entry in [`crates/rh-ai/src/tools.rs`](../../crates/rh-ai/src/tools.rs), with errors written for a model, and a line in the app that carries it out. Ask yourself first what a page on the web could make a model do with it.
