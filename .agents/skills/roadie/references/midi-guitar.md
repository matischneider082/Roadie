# Trace a MIDI guitar gesture

Locate the first point where the behavior changes. Compare live playing, the recorded take, playback and
export as relevant. For example, if the live bend sounds right and playback bends both notes, inspect the
recorded note IDs and curves before changing the input detector.

## From wire to string

Use [the Jamstik measurements](../../../../docs/develop/jamstik-core.md) for the Core. These observations
come from one guitar. Keep manual overrides and detection for other controllers.

| Switch | MIDI channels shown to a player | Observed full bend |
|---|---|---|
| I, Single | 1 shared | ±2 semitones |
| II, Multi | 1–6 | ±2 semitones |
| III, MPE | 1 manager, 2–7 members | ±48 semitones on members |

- [Parsing](../../../../crates/rh-guitar/src/midi.rs) uses zero-based channel indices. String 1 is high E,
  string 6 low E, and 0 means no string. The measured order starts high. Allow `StringOrder::Auto` to adapt.
- [Detection](../../../../crates/rh-guitar/src/detect.rs) must handle a cold connection with no announcement
  as well as switch changes. Check RPN 6 for the zone and RPN 0 for bend sensitivity. For a member bend,
  [channel state](../../../../crates/rh-guitar/src/channel.rs) prefers the configured range, then the
  announced range, then the detected default. Add the manager's bend at its own range. A member bend
  should leave other strings alone. In Single mode the channel is shared.
- [Input](../../../../crates/rh-guitar/src/input.rs) receives CC 11 string envelopes in MPE, sometimes
  before note-on. Check that a rejected ghost note cannot bend or mute a held note. Preserve adaptive
  picking thresholds. A late centered wheel value during decay is unreliable for tuning. Compare the
  raw tuner reading with the [per-note intonation correction](../../../../crates/rh-guitar/src/intonation.rs).

## From string to take

Follow `GuitarInput::feed` → `InputEvent::Play` → [engine live input](../../../../crates/rh-engine/src/live.rs)
→ [recording](../../../../crates/rh-session/src/record.rs) → [take](../../../../crates/rh-session/src/take.rs).
Pair `On`, `Bend`, `Expr` and `Off` by live `NoteId`. Two strings can play the same MIDI key simultaneously.
Writing a take assigns project IDs. Preserve each note's string, velocity, bend in semitones and expression
in 0–1. Avoid the generic recorder's pitch-only map, fixed velocity and quarter-beat duration floor.
Preview touches at or above `PREVIEW_TOUCH` must stay out of recording and Capture.

For playback inspect [compilation](../../../../crates/rh-session/src/compile.rs) and
[sequencing](../../../../crates/rh-engine/src/sequencer.rs). For MIDI files check
[the exporter](../../../../crates/rh-session/src/smf.rs) independently. It assigns channels for playback,
so compare sounding pitches, timing and bends instead of requiring the original input channel numbers.

## Reproduce and test

Use synthetic `made-*.csv` fixtures from `crates/rh-guitar/tests/data`. Keep private performances out of Git.
The replay example reports mode and note decisions. Assert bend and expression values in tests.

```sh
cargo run -p rh-guitar --example replay -- crates/rh-guitar/tests/data/made-bends-iii.csv light
cargo test -p rh-guitar --test modes --test recordings
cargo test -p rh-engine --test input --test recording
cargo test -p rh-session --test recording --test capture --test playback --test export
```

To test MPE in standard tuning, play the open high E and the fifth fret of the B string together.
Both are MIDI 64. Bend the fretted note, vary its envelope, release it, then release the open string.
Check that only the fretted note's ID receives those changes and each note releases once. Repeat through
recording and playback if the bug crosses that boundary.
