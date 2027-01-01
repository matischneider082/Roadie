---
type: Architecture
title: "Audio and MIDI Pipeline"
description: "Real-time lock-free audio thread guarantees, MIDI/MPE handling, live input, tuner, practice timing and export of separate tracks."
tags: [architecture, audio, midi, mpe, real-time, tuner]
generated: { by: "claude-code/claude-opus-5-6", at: "2026-12-31T21:33:40Z" }
sources:
  - { id: "judge", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-practice/src/judge.rs", title: "Practice timing and microphone attacks" }
  - { id: "fit", resource: "../../crates/rh-practice/src/fit.rs", title: "Fitting a part to an instrument" }
  - { id: "practice-web", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/songPractice.ts", title: "Browser practice playback" }
  - { id: "practice-host", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/host/practice.rs", title: "Desktop practice playback" }
  - { id: "engine-lib", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-engine/src/lib.rs", title: "rh-engine Threading Contract" }
  - { id: "engine-realtime", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-engine/tests/realtime.rs", title: "Engine Heap Watch Test" }
  - { id: "host-realtime", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/tests/real_time.rs", title: "Desktop Audio Seam Heap Watch Test" }
  - { id: "bridge", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/host/bridge.rs", title: "Desktop UI to Audio Bridge" }
  - { id: "worklet", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/engine.worklet.ts", title: "Browser Engine AudioWorklet" }
  - { id: "guitar-input", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-guitar/src/input.rs", title: "GuitarInput State Machine" }
  - { id: "guitar-held", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-guitar/src/held.rs", title: "Held Notes, Bends and Envelopes" }
  - { id: "fret-remote", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-guitar/src/remote.rs", title: "Fret Remote" }
  - { id: "record", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/src/record.rs", title: "Recording and Preview Notes" }
  - { id: "memory", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/src/memory.rs", title: "Capture Memory" }
  - { id: "feed", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/host/feed.rs", title: "Live Input Feed" }
  - { id: "clip", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/studio/clip.rs", title: "Desktop Clip Recorder" }
  - { id: "tuner-lib", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-tuner/src/lib.rs", title: "rh-tuner" }
  - { id: "offline", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-engine/src/offline.rs", title: "Bouncing the Mix and Single Tracks" }
  - { id: "tracks-test", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-engine/tests/tracks.rs", title: "Tracks Add Up to the Mix" }
  - { id: "track-files", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/src/track_files.rs", title: "One Audio File for Each Track" }
  - { id: "native-files", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/files.rs", title: "Desktop Files and Exports" }
  - { id: "web-tracks", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/tracks.ts", title: "Browser Export of Separate Tracks" }
  - { id: "jamstik-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/jamstik-core.md", title: "MIDI Guitars, MPE and Jamstik Core Measurements" }
  - { id: "fits-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/how-it-fits-together.md", title: "How It Fits Together" }
---

# Audio and MIDI Pipeline

MIDI bytes go straight to the audio thread, `rh-guitar` turns them into notes there, `rh-engine` sounds them in the next block, and events travel back so `rh-session` can record them[^fits-doc].

## Audio-thread guarantees

- `Engine::apply`, `Engine::midi` and `Engine::process` never allocate, lock or free[^engine-lib]. They must not panic either[^fits-doc].
- `prepare` turns an `EngineCmd` into an `EngineMsg` on the UI thread and may allocate. All heavy work belongs there[^engine-lib].
- Whatever `apply` replaces comes back as `Garbage`. Hand it to another thread to drop, and drain `take_garbage` and `poll_event` after every block[^engine-lib].
- A counting allocator enforces this in `crates/rh-engine/tests/realtime.rs`, whose script sends every engine command[^engine-realtime], and in `apps/native/tests/real_time.rs` for the desktop side[^host-realtime]. Extend the script when you add a command.

## The seam to each host

- **Desktop:** `bridge.rs` connects the threads with lock-free `rtrb` rings for commands, garbage, events, status, MIDI, guest notes and live input. A full ring loses nothing: commands wait on the UI side, events wait in the engine, and a command is taken only when there is room to return the memory it replaces[^bridge].
- **Browser:** the AudioWorklet runs `roadie.wasm` in blocks of 128 frames and creates no objects in `process`. A panic becomes silence and a `crash` message[^worklet].

## Channel layouts

| Mode | Channels | Usual bend range |
|---|---|---|
| Single | one | ±2 semitones |
| Multi | six strings from `first_channel` | ±2 semitones |
| MPE | manager 1, strings 2 to 7 | ±48 semitones |

`Detector` infers the mode, string order and bend range from announcements and from the playing itself, unless the player pins them. On a Jamstik Core the high `e` has the lowest string channel, contrary to its manual[^jamstik-doc]. `GuitarInput` handles ordinary keyboards too; "guitar" in a name does not mean guitar only.

## Expression: three meanings, one output

Everything below ends in `PerfEvent::Expr`, which is gain. Mixing the rows up is the usual bug[^guitar-input].

| Message | Meaning | Handling |
|---|---|---|
| `CC 11`, `CC 7`, `CC 71`, channel pressure `0xD0` on a string channel | A ringing string's level | Relative to the peak of the first 120 ms, never above 1[^guitar-held] |
| Polyphonic pressure `0xA0` | A finger pressing one key | Absolute: `value / 127` for that channel and key |
| `CC 74` on a string channel | MPE slide | Swallowed in MPE, and in Multi while envelopes are on; never changes gain or the peak |
| `CC 74` elsewhere | An ordinary controller | Free for MIDI learn |
| `CC 64` | Sustain | Drives the pedal and always reaches MIDI learn as well |
| `CC 120` to `127` | Channel mode instructions | Never offered to MIDI learn |

- `InputConfig::envelope` turns string envelopes and key pressure off as gain; the string meter keeps moving[^guitar-input].
- Pitch bend `0xE0` is a string's true pitch. Guitars snap it to exactly zero just before a note ends, so `Bend::before_reset` restores the earlier bend for the release[^guitar-held].
- `Cleaner` judges ghost notes against how hard this player has been picking, not against a fixed velocity[^jamstik-doc].

## Fret remote

Two quick plucks of the same fret from 15 to 20 run a command. The A string has `Stomp1` to `Stomp6`; the low E has Capture, previous sound, next sound, Undo, Play/Stop and Record. The pair counts only when nothing else is played between and the first pluck stands alone[^fret-remote]. Loosening that makes music trigger switches.

## Notes that must stay out of recordings

Auditions from the screen use finger numbers from `PREVIEW_TOUCH` upwards. They are never recorded, captured, or taken as the first note of a waiting recording[^fits-doc]. The constant exists twice, in `rh-session` (`record.rs`) and `rh-engine` (`live.rs`), and both must stay `0x0080_0000`[^record].

Capture remembers the last 300 seconds of playing in `rh-session`, whether or not it was recorded[^memory].

## Live audio input (desktop only)

A sound with `VoiceParams::Live` plays what arrives at an audio input. `Feed` keeps a small reserve, reads slightly faster or slower to follow the other device's clock, and fades around gaps[^feed]. The audio is not recorded on a track, exported to WAV or sent to a live session[^fits-doc]. It reaches the disk in one case, a desktop video clip: `render_as_of` taps the output after live input is mixed in[^bridge], and the clip recorder writes that mix to a temporary file and then to the file the player chooses[^clip]. Input is off at every launch (see [Interface Rules and Workspace Layout](../domains/interface-and-layout.md)).

## Tuner

`Tuner::hear_guitar` reads pitch from note and bend messages. `PitchFinder` with `Tuner::hear_sound` listens to a microphone or audio input. `Tuner::reading` says what to draw, so both apps only paint it[^tuner-lib]. `Action::SetTuner` silences live playing while the tuner is open[^fits-doc].

## Playing along

Prepare backing audio and charts off the audio thread. Native hands the callback a complete guide through a bounded queue, counts output frames and retires the buffer on the UI side[^practice-host]. The browser schedules an AudioBuffer and uses the same smoothed speaker clock for both cues and input. Only practice batches carry the engine origin, so late events still stay out of Capture after exit[^practice-web][^worklet]. Drive scoring from audio time even if drawing stalls. Practice input stays out of record and Capture. Opt-in microphone scoring confirms one pitch per pluck, keeps its onset time and resets the detector on resume[^judge]. `Fit` brings a part within reach before it is judged[^fit], and `Judge::resume` says where it goes on after a pause[^judge]. Both apps fit the part, and count in one bar after a pause. The browser reaches the two through `rh_song_fit` and `rh_song_resume`.

## Export: the mix and separate tracks

`render_project` bounces the mix through the live code. `render_track` bounces one track so that all of them add up to what reaches the limiter, to within -100 dBFS[^offline][^tracks-test]. That only holds under these rules:

- **Load the whole song, sound one track.** Blocks end where any track's notes begin and end, and noise and bends depend on that. `Core::process` and `Core::process_track` must cut blocks alike: change one, change both.
- **Everything in the shared reverb depends on the frame alone.** Its drift counts frames, asleep or not. Tell it with `Reverb::pass` whenever `process_add` is skipped.
- **No click, no limiter, one length.** Every track is the song plus eight seconds. `render_project` leaves out the delay of its limiter (48 frames at 48 kHz), so the mix begins on the first beat as well.
- **One fade at the end.** The last half second of those eight fades out in the mix and in every track, whether or not anything still sounds.

`Session::track_files` decides who gets a file (exactly the tracks that can be heard), the names, and one gain for all. When a track is too loud it returns `Made::TooLoud`, and the host throws away what it has and goes on[^track-files].

- **Desktop:** the files are made in `.tracks-<process>-<n>.tmp` in the songs folder, which gets its name at the end. Beside it, `.tracks-<process>-<n>.lock` is locked while the export is alive. A lock file that nobody holds means the program died, and the next start or export deletes both. Windows renames no folder while a file in it is open, so the app waits up to 30 seconds, and after that keeps the files under the working name and says so[^native-files].
- **Browser:** the worker hands one file at a time to the page, which joins them into an uncompressed ZIP of at most 4 GB. A browser without room for a blob drops it silently, so the page reads a few bytes of each one back before it counts it as made[^web-tracks].

## Check a change

- `cargo test -p rh-practice -p rh-practice-audio` checks local imports, PCM preparation, pitch, timing and scoring.

- `cargo test -p rh-guitar`, `cargo test -p rh-engine` and `cargo test -p rh-tuner`.
- `cargo run -p rh-guitar --example replay -- recording.csv light` prints what becomes of each raw message. Commit only made-up captures named `made-<what>.csv` (see [Privacy, Licensing, and Release Policy](../workflows/privacy-and-release.md)).
- `cargo run --release -p roadie -- --offline-check` renders a chord through the desktop path without an audio device.
- Run the stress tests in [Verification and CI Playbook](../workflows/verification-and-ci.md) after changing `rh-engine`, `rh-dsp` or `rh-wasm`.

[^engine-lib]: rh-engine Threading Contract
[^engine-realtime]: Engine Heap Watch Test
[^host-realtime]: Desktop Audio Seam Heap Watch Test
[^bridge]: Desktop UI to Audio Bridge
[^worklet]: Browser Engine AudioWorklet
[^guitar-input]: GuitarInput State Machine
[^guitar-held]: Held Notes, Bends and Envelopes
[^fret-remote]: Fret Remote
[^record]: Recording and Preview Notes
[^memory]: Capture Memory
[^feed]: Live Input Feed
[^clip]: Desktop Clip Recorder
[^tuner-lib]: rh-tuner
[^offline]: Bouncing the Mix and Single Tracks
[^tracks-test]: Tracks Add Up to the Mix
[^track-files]: One Audio File for Each Track
[^native-files]: Desktop Files and Exports
[^web-tracks]: Browser Export of Separate Tracks
[^jamstik-doc]: MIDI Guitars, MPE and Jamstik Core Measurements
[^fits-doc]: How It Fits Together
[^practice-host]: Desktop practice playback
[^practice-web]: Browser practice playback
[^judge]: Practice timing and microphone attacks
[^fit]: Fitting a part to an instrument
