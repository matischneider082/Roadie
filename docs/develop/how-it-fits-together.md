# How it fits together

Everything musical is in one core, written in Rust. The native app links it. The browser app runs the same code as WebAssembly. That is why both sound the same and open each other's songs.

![The apps send actions to the session. The session sends commands to the engine on the audio thread. Status and events come back](../../site/pictures/how-it-fits.svg)

## The two apps

| | `apps/native` | `apps/web` |
|---|---|---|
| Interface | Rust, egui | TypeScript, React |
| Sound | The system's own sound interface | An AudioWorklet that runs the engine |
| Guitar | The system's MIDI, through midir | Web MIDI |
| Songs | Files in the documents folder | The browser's storage, plus open and save |

## The crates

| Crate | What it is for | Uses |
|---|---|---|
| `rh-model` | Types only: song, sound, engine messages, user actions | |
| `rh-dsp` | Instruments, amps, effects, and the sounds that come with the app | `rh-model` |
| `rh-guitar` | MIDI bytes into clean notes per string, chord names | `rh-model` |
| `rh-engine` | Transport, sequencer and mixer in real time, and faster than that for export | `rh-dsp`, `rh-guitar` |
| `rh-session` | The song: editing, undo, recording, capture, drummers, files | `rh-engine`, `rh-dsp` |
| `rh-tuner` | Pitch, from the guitar's messages or from sound | `rh-model` |
| `rh-ai` | Sound design with language models, and what AI apps can do, without any network code | `rh-dsp`, `rh-session` |
| `rh-jam` | The rules of live sessions, without any network code | `rh-model` |
| `rh-wasm` | A C interface over all of this for the browser | |
| `rh-lab` | Measuring sound, for tests and for `rh-ai` | |
| `rh-pack` | A tool that turns recordings into instrument packs | |

Crates that decide something have no network, files or clock of their own. The app hands in what arrived and the time, and gets back what to do. So nearly everything can be tested without a sound card, a guitar or a second computer.

## The way of a note

1. The guitar sends MIDI bytes. The app puts them into a queue for the audio thread.
2. `rh-guitar` works out which string it was, how hard, and whether it was meant.
3. The engine gives it to the sound of the current track. It is heard with the next block of sound.
4. The engine reports it. The session hears about it and records it, or remembers it for Capture.

Notes from the screen are numbered by finger. Numbers from `PREVIEW_TOUCH` up are only for listening: they are never recorded or captured, and do not start a recording that waits for the first note.

## The way of a real guitar

A sound whose instrument is `VoiceParams::Live` is made of what arrives at an audio input. Only the native app has one, and it opens it only while the current track has such a sound and the player has switched it on. Input and speakers are often two devices with two clocks, so [`host/feed.rs`](../../apps/native/src/host/feed.rs) keeps a few milliseconds in reserve, reads a trace faster or slower, and fades around gaps. The sound goes to the engine and nowhere else: it is not recorded, exported or sent to a session.

## The pedalboard is the sound

The board has no data of its own. It shows the [`Patch`](../../crates/rh-model/src/patch.rs) of the current track, which is also what a preset, a song and a language model write:

| On the board | In the `Patch` |
|---|---|
| Instrument | The first layer |
| Leveler | `shape.squash` |
| Dirt | `dirt` |
| Amp | `shape.amp`, with the slider Drive as Gain |
| Motion | `motion`, with the slider Motion |
| Echo | The slider Echo |
| Space | The slider Space, and `shape.room` |

Switching a unit off sets a flag in `bypass` and leaves the settings alone. A finger, a key, a pedal and a fret all send the same `RemoteCommand`, from `Stomp1` to `Stomp6`.

## The tuner

[`rh-tuner`](../../crates/rh-tuner) finds the pitch, and both apps draw it. With a Jamstik in position II or III it reads the bend messages of the guitar, which carry the true pitch of each string. With other guitars it listens to a microphone, only while the tuner is open. `Action::SetTuner` silences live playing meanwhile and goes on showing it.

## The way of a tap on the screen

1. The interface sends an `Action`, for example "transpose this block by two".
2. The session changes the song, notes how to undo it, and answers with a new `SessionView` to draw.
3. If the engine has to know, the session also returns `EngineCmd`s. They are prepared off the audio thread, so that the engine only has to swap them in.

## Four rules

1. **Interfaces hold no musical logic.** They send `Action`s and draw `SessionView` and `EngineStatus`. If both apps would need the same `if`, it belongs into the session.
2. **The audio thread never waits.** `Engine::apply`, `midi` and `process` do not allocate, free, lock or panic.
3. **`rh-model` is the contract.** After changing it, make the TypeScript types again: set `TS_RS_EXPORT_DIR` to `apps/web/src/core/types` and run `cargo test -p rh-model --features ts`.
4. **A new sound is text.** It needs no code. A new instrument is one file.

## Files people have

| File | What is in it |
|---|---|
| `.roadie.json` | A song, with the sounds it uses |
| `.rhsound.json` | One or more sounds to give away |
| `.rhpack` | One recorded instrument |

Whatever is read from a file, a network or a language model is checked and brought into range first. Songs and sounds over 50 MB are refused before they are read. A player's own sounds that an older version cannot read are kept, not lost.

While a song is being restored at the start, a marker lies beside it. If the app does not survive that, the marker is still there the next time, and the song is not opened by itself again.
