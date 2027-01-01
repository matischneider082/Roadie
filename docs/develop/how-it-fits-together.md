# How it fits together

Everything musical is in one core, written in Rust. The desktop app links it directly. The browser app runs the same code as WebAssembly. That is why both sound the same and open each other's songs.

![The apps send actions to the session. The session sends commands to the engine on the audio thread. Status and events come back](../../site/pictures/how-it-fits.svg)

## The two apps

| | `apps/native` (desktop app) | `apps/web` (browser app) |
|---|---|---|
| Interface | Rust, egui | TypeScript, React |
| Sound | System audio output (and optional live input) | An AudioWorklet that runs the engine |
| MIDI | System MIDI, through `midir` | Web MIDI |
| Songs | Files in the documents folder | Browser storage, plus open and save |

## The crates

| Crate | What it is for | Uses |
|---|---|---|
| `rh-model` | Types only: song, sound, engine messages, user actions | |
| `rh-dsp` | Instruments, amps, cabinets, microphones, effects, factory sounds, gear encyclopedia and derivation lockfile | `rh-model` |
| `rh-guitar` | MIDI bytes into clean notes, per-string bends, aftertouch and envelopes, chord names | `rh-model` |
| `rh-engine` | Transport, sequencer and mixer in real time, and faster than real time for offline export | `rh-model`, `rh-dsp`, `rh-guitar` |
| `rh-session` | The song: editing, undo, recording, capture, drummers, files | `rh-model`, `rh-dsp`, `rh-engine` |
| `rh-practice-audio` | Offline WAV and MP3 decoding, beat and pitch estimates, pitch-preserving speed changes | None |
| `rh-practice` | Read-only practice songs, MIDI import, cue generation, rendered backing and timing judgement | `rh-model`, `rh-dsp`, `rh-engine`, `rh-session`, `rh-practice-audio` |
| `rh-tuner` | Pitch, from a guitar's pitch-bend messages or from audio | `rh-model` |
| `rh-ai` | Sound design with language models, gear retrieval, reproducible sound derivations and MCP tools, without network code | `rh-model`, `rh-dsp`, `rh-session`, `rh-guitar`, `rh-lab` |
| `rh-jam` | The rules of live sessions and companion controllers, without network code | `rh-model` |
| `rh-wasm` | A C/WebAssembly interface for the browser over the runtime crates (excluding `rh-jam`, `rh-lab` and `rh-pack`; browser live-session guest logic lives in TypeScript under `apps/web/src/core/jam`) | `rh-model`, `rh-dsp`, `rh-guitar`, `rh-engine`, `rh-session`, `rh-ai`, `rh-tuner`, `rh-practice` |
| `rh-lab` | Measuring and picturing rendered audio, for tests, `rh-ai` and `rh-pack` | |
| `rh-pack` | A build tool that turns recordings into instrument packs | `rh-model`, `rh-dsp`, `rh-lab` |

Crates that decide something have no network, files or clock of their own. The app hands in what arrived and the time, and gets back what to do. So nearly everything can be tested without a sound card, a MIDI controller or a second computer.

## The way of a note

1. The MIDI keyboard or guitar sends MIDI bytes. The app puts them into a lock-free queue for the audio thread.
2. `rh-guitar` works out the string or channel, pick velocity, pitch bend and aftertouch or envelope, and drops unintended ghost notes.
3. The engine gives the event to the sound of the armed track. It is heard in the next audio block.
4. The engine reports it back. The session records it, or remembers it for Capture.

Notes from the screen are numbered by finger. Numbers from `PREVIEW_TOUCH` upwards are for auditioning only: they are never recorded or captured, and do not start a recording that waits for the first note.

## The way of a real guitar

A sound whose instrument is `VoiceParams::Live` is made of what arrives at an audio input. Only the desktop app has one, and it opens it only while the armed track has such a sound and the player has switched it on. Input and speakers are often two devices with two clocks, so [`host/feed.rs`](../../apps/native/src/host/feed.rs) keeps a few milliseconds in reserve, resamples slightly faster or slower to track drift, and fades around gaps. The audio goes only to the engine: it is not recorded on a track, exported to WAV or sent to a live session. It is part of the output mix, though, so a desktop [video clip](workspace.md#record-a-clip) includes it and writes it to disk.

## The pedalboard is the sound

The board has no state of its own. It shows the [`Patch`](../../crates/rh-model/src/patch.rs) of the armed track, which is also what a preset, a song and a language model write:

| On the board | In the `Patch` |
|---|---|
| Instrument | `layers` (first and optional second layer), with macros Tone (`macros[0]`) and Sustain (`macros[5]`), plus `pickup` and `palm_mute` on plucked strings or `gain_db` and `gate` on `Live` |
| Leveller | `shape.comp` (`Optical`, `Fet`, `Stomp`), `shape.gate` (Input gate, active even when bypassed), and `shape.squash` (Amount) |
| Dirt | `dirt.kind` (`DirtKind`), `dirt.amount`, and `dirt.tone` |
| Amp | `shape.amp` (`AmpKind`), `shape.amp_mod` (`Stock`, `PreampBoost`, `HotRod`), `shape.cab` (`CabKind`, including `Matched` and `Direct`), `shape.mic` (`MicKind`, inactive when `cab` resolves to `Direct`), macro Drive (`macros[1]`) as Gain, and `shape.low`, `shape.mid` (`shape.mid_hz`) and `shape.high` as Bass, Middle and Treble |
| Motion | `motion` (`MotionKind`), with macro Motion (`macros[2]`) as Amount |
| Echo | `shape.echo_kind` (`Tape`, `Analog`, `Digital`, `Reverse`), macro Echo (`macros[4]`) as Amount, and `shape.pre_echo` (`Pre` / `Post` routing before or after the amp head) |
| Space | `shape.space_kind` (`Studio`, `Spring`, `Plate`, `Hall`, `Shimmer`), macro Space (`macros[3]`) as Reverb, and `shape.room` as Room |

Switching a unit off sets its flag in `bypass` (`leveler`, `dirt`, `amp`, `motion`, `echo`, `space`) and keeps its settings intact. A finger, a key, a learned MIDI pedal, a companion controller and a fret remote all dispatch the same `RemoteCommand`, from `Stomp1` to `Stomp6`.

## The tuner

[`rh-tuner`](../../crates/rh-tuner) finds the pitch, and both apps draw it. With a Jamstik Core in position II or III (or another per-string MPE guitar sending continuous pitch bends), it reads the string bend messages directly, which carry each string's true pitch. Otherwise it listens to an audio input or microphone, only while the tuner is open. `Action::SetTuner` silences live playing meanwhile and continues displaying notes.

## Play a song

[`rh-practice`](../../crates/rh-practice) builds a transient song from a project snapshot, Standard MIDI File or local recording. Both hosts render a selected range away from the audio thread. The desktop transfers a finished mono buffer through bounded queues and retires it on the UI thread. The browser prepares it in a dedicated worker and uses the output clock for playback and judgement. The judge pairs one attack with one eligible pitch. `Fit` first brings the part within reach of the neck or keys it is played on, and `Judge::resume` says where the music goes on after a pause. Both apps use them. An optional input uses the tuner's pitch finder and confirms one pitch per pluck. Practice data never enters the saved project format.

## The way of a tap on the screen

1. The interface sends an `Action`, for example "transpose this region by two".
2. The session updates the song, records how to undo it, and returns a new `SessionView` to draw.
3. If the engine needs to know, the session also returns `EngineCmd`s. Heavy work is prepared off the audio thread so that the engine only swaps state in.

## Four rules

1. **Interfaces hold no musical logic.** They send `Action`s and draw `SessionView` and `EngineStatus`. If both apps need the same `if`, put it in `rh-session`.
2. **The audio thread never waits.** `Engine::apply`, `midi` and `process` do not allocate, free, lock or panic.
3. **`rh-model` is the contract.** After changing it, regenerate the TypeScript bindings: set `TS_RS_EXPORT_DIR` to `apps/web/src/core/types` and run `cargo test -p rh-model --features ts`.
4. **A new sound is text.** It needs no Rust code, only its preset JSON and an updated derivation lockfile. A new instrument voice is one Rust file.

## Files people have

| File | What is in it |
|---|---|
| `.roadie.json` | A song, including the sounds it uses |
| `.rhsound.json` | One or more sounds to share |
| `.rhprofile.json` | A content-addressed `roadie-derivation/v1` sound profile with hashes and measured acoustic stats |
| `.rhpack` | One recorded instrument |

Whatever is read from a file, a network connection or a language model is validated and clamped into range first. Songs and sound banks over 50 MB (and imported sound profiles over 512 KB) are rejected before parsing. User sounds that an older version cannot read are preserved rather than overwritten.

While a song is being restored at startup, a marker file sits beside it. If the app crashes during load, the marker remains on the next launch and Roadie offers to start empty instead of reopening the file automatically.

The core can also refuse the last song, because a newer version saved it or because it is damaged. The session then keeps the song it has and says why in `view.notice`. A host must not save that other song in the place of the refused one:

- The browser app takes over the id of a stored song only once the core has opened it. Until then changes belong to a new id, and the refused song stays under **Your songs** as it was. The same holds when the core crashes over a song and cannot put it back.
- The desktop app moves a whole song out of the recovery file, into a file that can be opened like any other, unless its own file already has it. A damaged recovery file is renamed and kept as it is. While that fails the app does not write the recovery file, and asks the player to save.

A song's file can also change while the song is open, because folders are often shared between computers. In the browser, other tabs can do the same. Neither app may save over a version it has not seen; when in doubt, both are kept:

- The browser app compares and writes in one transaction. It looks at the time of saving in the list first, and at the text only when that differs, because the text can be large or unreadable. If another tab has changed or deleted the song, this page's version goes under a new id. `currentSong` is that id; `opened` stays the same as long as the song is on the screen.
- The browser app also counts the changes to the open song. It leaves the song only when exactly the version on the screen is stored, or the player has it as a file. A page cannot tell whether that file has arrived, so it keeps trying to store such a song for as long as it is open.
- All tabs share the settings. Of **My sounds** a page writes only what it has changed itself, compared with what it last read or wrote.
- The desktop app remembers the length and a hash (FNV-1a, 64 bits) of what it last read or wrote in a song's file, also in the recovery file. Before it replaces or removes that file it looks again. If it holds anything else, the song goes into a new file beside it and a notice says so. Everything slow is done before that look, so only the moment until the rename is left. **Save as** is different: there the player has just agreed to replace the file.
- At the start the desktop app compares the restored song with its file. If the file was changed or is gone, the song goes on without it and counts as unsaved. A drive that does not answer within 0.8 seconds does not hold up the start: the song keeps its file and counts as unsaved until it is saved.
