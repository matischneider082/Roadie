---
name: roadie
description: >-
  Choose and combine Roadie's project skills for designing sounds, implementing or reviewing real-time DSP,
  handling MIDI guitar and Jamstik MPE, recording and editing notes, or working on chords, scales and voicings.
  Route requests for an artist or song tone to sonic-profile. Also use to check or restore Roadie's skills.
---

# Roadie

Start with what the player should hear, play or see. Read the linked skill that fits that task. Follow its
references relative to its own folder. Add another skill only when a second decision needs it. Use the
player's language for the result, including when consulting the Chinese composition guides.

## Choose a specialist

| Task | Read | Apply it in Roadie |
|---|---|---|
| Research or emulate a song, artist or era | [sonic-profile](../sonic-profile/SKILL.md) | Verify the recording, map its defining traits to controls and audition the result. |
| Shape a preset or layer instruments | [mc-sound-design](../mc-sound-design/SKILL.md) | Translate register, attack, decay and brightness into an existing `Patch`. |
| Build a voice, filter, amp or effect | [dsp-algorithm-guide](../dsp-algorithm-guide/SKILL.md) | Choose the algorithm and a measurable check for `rh-dsp`. |
| Investigate dropouts or review callback changes | [audio-dsp-review](../audio-dsp-review/SKILL.md) | Trace the Rust call path, including destructors and queue overflow. |
| Record, loop, capture or assess a performance | [midi-capture-and-assessment](../midi-capture-and-assessment/SKILL.md) | Follow engine events into `rh-session`. |
| Edit MIDI, convert timing, spell pitches or detect keys | [symbolic-midi-and-theory](../symbolic-midi-and-theory/SKILL.md) | Use Roadie's tick, note and region types. |
| Name or harmonize chords, choose inversions or fretboard shapes | [mc-harmony](../mc-harmony/SKILL.md) | Check the bass, tuning and playable reach. |

For guitar input, per-string bends, expression, tuning or lost notes, start with the
[MIDI guitar trace](references/midi-guitar.md). A device decoding bug may need only that trace.
For a sound that clicks, first distinguish a discontinuity in the rendered signal from a missed audio
deadline. For a new synth voice, establish the timbre, implement the DSP, then review the real-time path.

## Apply Roadie's contracts

The [shared Rust core](../../../docs/develop/how-it-fits-together.md) drives both native and browser playback.
Use the specialists for musical reasoning and algorithms. Keep platform adapters thin and follow the project's
data types, timing and thread boundaries when examples assume a DAW, JUCE or a browser timer.

- **Sounds.** For a [preset](../../../docs/develop/add-a-sound.md), start in `crates/rh-dsp/presets`.
  Match the [patch schema](../../../crates/rh-model/src/patch.rs), one or two layers, and the macro order
  Tone, Drive, Motion, Space, Echo, Sustain. Compare soft picks, full chords and gain against a nearby preset.
  For a [new instrument](../../../docs/develop/add-an-instrument.md), follow `VoiceCore`, interpolate the
  pitch supplied by `VoiceMods` and check the AI format and generated web types.
- **Real time.** In [the engine](../../../crates/rh-engine/src/lib.rs), prepare commands off the audio
  thread. Keep `apply`, `midi`, `process` and their callees free of allocation, deallocation, locks and I/O.
  Return replaced objects as `Garbage` for disposal off the callback.
- **Recording.** Keep engine timestamps and [musical ticks](../../../crates/rh-model/src/time.rs).
  One quarter note is `PPQ` (960 ticks). Use `TimeSig` for meter.
  Keep [note starts](../../../crates/rh-model/src/project.rs) relative to regions and curves relative to notes.
  Preserve played timing through playback quantization.
  The Google clip validator accepts its own `MusicalClip` format only. Use Roadie's readers for saved songs.
- **Theory.** [Chord recognition](../../../crates/rh-guitar/src/chord.rs) considers the sounding bass and
  omitted tones. C, E, G and A can give C6 over C and Am7 over A. For the Play reference use
  [harmony](../../../crates/rh-guitar/src/harmony.rs) and [grips](../../../crates/rh-guitar/src/harmony/voicing.rs)
  with the player's tuning. Keep naming and shape searches off the audio thread.

## Verify the result

Choose checks for the affected path from [Roadie's tests](../../../docs/develop/tests.md). For a bug, cover
the failing gesture or event sequence. For advice alone, explain the musical result without changing files.

- Presets and DSP — `cargo test -p rh-dsp`. To compare a sound, run
  `cargo run -p rh-dsp --example audition -- nylon-evening OUTPUT_DIR` with the target ID and a temporary folder.
  Distinguish measurements from what someone actually heard.
- Audio thread — `cargo test -p rh-engine --test realtime`. Follow the engine stress checks for engine changes.
- Chords and voicings — `cargo test -p rh-guitar --test chords --test harmony`.
- Recording and playback — run the relevant `rh-guitar`, `rh-engine` and `rh-session` tests in the MIDI trace.

## Maintain the skill set

From the repository root, `npx skills list -a codex` shows local `roadie` and `sonic-profile` plus six specialists
in [skills-lock.json](../../../skills-lock.json). Keep Roadie-specific adaptations here so upstream updates
preserve them. If a guide is missing, identify it and continue with the relevant project docs where possible.
For a requested restore, check for local edits first, then run `npx skills install --frozen-lockfile -a codex`.
For a requested update, target the named specialist with `npx skills update NAME -p`, review its diff and
licence, then recheck the links above. Restore the two local skills from the repository.
