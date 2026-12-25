# Add a sound

The easiest way to make a sound is to [ask for one](../guide/ask-for-a-sound.md), turn its knobs, and [share the file](../guide/play-and-change-sounds.md#keep-a-sound). This page is about the sounds that come with Roadie.

Sounds are text. They are in [`crates/rh-dsp/presets`](../../crates/rh-dsp/presets), by kind.

1. Copy the block of a sound you like, from its `{` to its `}`. Paste it after another one, with a comma in between.
2. Give it a new `id` in small letters and dashes, a `name`, and a `blurb` that tells a player when to reach for it.
3. Change the numbers. Most go from 0 to 1.
4. Run `cargo test -p rh-dsp`. It finds typing mistakes, and sounds that are too loud or too soft. Correct the loudness with `gainDb`.
5. Start the app again. The sound is in its category.

## What is in a sound

```json
{
  "id": "nylon-evening",
  "name": "Nylon Evening",
  "category": "guitar",
  "blurb": "Mellow nylon strings for fingerpicked ballads.",
  "layers": [
    { "voice": { "type": "plucked", "material": "nylon", "pickPosition": 0.42, "body": 0.6, "decaySecs": 6, "attack": 0.22 },
      "level": 1, "transpose": 0, "pan": 0 }
  ],
  "shape": { "amp": "none", "low": 0.05, "mid": 0, "midHz": 900, "high": 0.1, "squash": 0.14, "room": 0.36, "width": 0.58 },
  "motion": "none",
  "macros": [0.5, 0, 0, 0.3, 0, 0.5],
  "play": { "mono": false, "glideMs": 0, "velocityCurve": 0.85, "expression": 0.2 },
  "gainDb": 0.2
}
```

| Part | What it is |
|---|---|
| `layers` | One or two instruments, modelled or recorded |
| `shape` | Amp, tone, levelling, room and width |
| `motion` | What the Motion slider brings in |
| `macros` | Where the six sliders start: Tone, Drive, Motion, Space, Echo, Sustain |
| `play` | One note at a time or many, glide, and how it answers to soft and hard picking |

[`crates/rh-model/src/patch.rs`](../../crates/rh-model/src/patch.rs) explains every field.

## Hear it without the app

```
cargo run --release -p rh-dsp --example audition -- nylon-evening some-folder
```

This writes a short phrase as a WAV file, a picture of its spectrum, and a few measurements.

## Before you send it in

- Play it from a guitar, softly too. MIDI guitars often send low values for how hard you pick.
- Names are our own: no product, song, artist or game.
- It should be as loud as its neighbours, so that switching in the middle of a song does not startle anybody.
- Two layers at the same pitch partly cancel each other, by a different amount for each note. Put the second one an octave higher or lower.
- Give it a `motion` even if the Motion slider starts at 0, so that turning it does something.
