# Add a sound

The easiest way to make a sound is to [ask for one](../guide/ask-for-a-sound.md), turn its knobs, and [share the file](../guide/play-and-change-sounds.md#keep-a-sound). This page is about the factory sounds bundled with Roadie.

Factory sounds are JSON entries in [`crates/rh-dsp/presets`](../../crates/rh-dsp/presets), grouped by file (`recorded.json`, `keys.json`, `guitar.json`, `amps.json`, `bass.json`, `synth.json`, `drums.json`, `bands.json`, `clubs.json`).

1. Copy a preset block you like, from `{` to `}`, and paste it after another entry in the appropriate JSON file.
2. Give it an unused `id` slug in lowercase letters and hyphens (for example `"patio-nylon"`), a unique `name`, and a short `blurb` telling a player when to reach for it.
3. Adjust the parameters. Most continuous values run from `0` to `1` (`low`, `mid` and `high` run from `-1` to `1`; `pan` from `-1` to `1`).
4. Regenerate the content-addressed derivation lockfile ([`crates/rh-dsp/presets/lock.json`](../../crates/rh-dsp/presets/lock.json)):

```
cargo test -p rh-ai write_preset_lock -- --ignored
```

5. Run `cargo test -p rh-dsp` and `cargo test -p rh-ai`. These checks catch unknown or misspelled fields, duplicate IDs or names, presets whose loudness drifts from their neighbours (adjust with `gainDb`), and any mismatch between the preset files and `lock.json`.
6. Start the app again. The sound appears in its `category`.

## What is in a sound

```json
{
  "id": "patio-nylon",
  "name": "Patio Nylon",
  "category": "guitar",
  "blurb": "Warm nylon strings for unhurried fingerstyle chords.",
  "layers": [
    {
      "voice": {
        "type": "plucked",
        "material": "nylon",
        "pickPosition": 0.42,
        "body": 0.6,
        "decaySecs": 6,
        "attack": 0.22,
        "pickup": "piezo",
        "palmMute": 0
      },
      "level": 1,
      "transpose": 0,
      "pan": 0
    }
  ],
  "dirt": { "kind": "none", "amount": 0.5, "tone": 0.5 },
  "shape": {
    "amp": "acoustic",
    "ampMod": "stock",
    "comp": "optical",
    "echoKind": "tape",
    "spaceKind": "studio",
    "gate": 0,
    "preEcho": false,
    "cab": "matched",
    "mic": "condenser87",
    "low": 0.05,
    "mid": 0,
    "midHz": 900,
    "high": 0.08,
    "squash": 0.14,
    "room": 0.32,
    "width": 0.58
  },
  "motion": "chorus",
  "bypass": {
    "leveler": false,
    "dirt": false,
    "amp": false,
    "motion": false,
    "echo": false,
    "space": false
  },
  "macros": [0.5, 0.2, 0, 0.3, 0, 0.5],
  "play": { "mono": false, "glideMs": 0, "velocityCurve": 0.85, "expression": 0.2 },
  "gainDb": 0.2
}
```

| Part | What it is |
|---|---|
| `id`, `name`, `category`, `blurb` | Stable lowercase slug, display name, one of the seven categories (`keys`, `organ`, `guitar`, `bass`, `pads`, `leads`, `drums`), and one-line playing description |
| `layers` | One or two voices (`sampled`, `live`, `electric`, `grand`, `organ`, `plucked`, `synth` or `drums`), each with `level`, `transpose` and `pan` |
| `dirt` | Front-of-amp drive pedal: `kind` (`none`, `overdrive`, `distortion`, `fuzz`, `boost`, `transparent`, `rodent`, `octaveFuzz`), `amount` and `tone` |
| `shape` | Rig and signal chain: `amp` (18 heads or `none`), `ampMod` (`stock`, `preampBoost`, `hotRod`), `cab` (14 cabinets, `matched` or `direct`), `mic` (6 placements), `comp` (`optical`, `fet`, `stomp`), `gate`, `echoKind` (`tape`, `analog`, `digital`, `reverse`), `preEcho` (moves Echo and Space before the amp head), `spaceKind` (`studio`, `spring`, `plate`, `hall`, `shimmer`), three-band EQ (`low`, `mid`, `midHz`, `high`), `squash` (levelling), `room` and stereo `width` |
| `motion` | Modulation unit driven by the Motion slider (`none`, `tremolo`, `autoPan`, `chorus`, `rotary`, `phaser`, `flanger`, `wah`, `vibrato`, `microPitch`) |
| `bypass` | Pedalboard footswitch states (`leveler`, `dirt`, `amp`, `motion`, `echo`, `space`); `true` means bypassed while keeping its settings |
| `macros` | Starting positions (`0..=1`) of the six sliders: Tone, Drive, Motion, Space, Echo, Sustain |
| `play` | Polyphony (`mono`), legato `glideMs`, `velocityCurve` and string/aftertouch `expression` |
| `gainDb` | Loudness trim in dB (`-18..=18`) so switching sounds mid-song keeps levels even |

Fields with `#[serde(default)]` (`dirt`, `bypass`, and newer `shape` or `plucked` fields) may be omitted when keeping their neutral defaults, and a round-trip test verifies that no field name contains a typo. [`crates/rh-model/src/patch.rs`](../../crates/rh-model/src/patch.rs) documents every struct and enum variant.

## Derivation lockfile (`roadie-derivation/v1`)

Every factory preset is pinned in [`crates/rh-dsp/presets/lock.json`](../../crates/rh-dsp/presets/lock.json) as a content-addressed `roadie-derivation/v1` entry ([`crates/rh-ai/src/repro.rs`](../../crates/rh-ai/src/repro.rs)). Each entry records:

- `configHash` — `sha256:<hex>` of the canonical RFC 8785 / ECMAScript JSON serialisation of the `Patch`
- `metrics` and `metricsHash` — deterministic offline acoustic measurements rendered with reference phrase `roadie-ref-v1` at 32 kHz
- `stats` — five `0..=100` perceptual summary scores (`output`, `sustain`, `brightness`, `attack`, `warmth`) used by the 3D Showroom, `ProfileStudio` and `roadie-mcp`

Whenever you add or edit a factory preset, re-run `cargo test -p rh-ai write_preset_lock -- --ignored` and commit the updated `lock.json` alongside your preset change.

## What is measured on a sound

In the showroom of the browser app, **For developers** stands at the foot of the card of an instrument or a profile. It shows these numbers and the `configHash`, and **Copy as JSON** copies the whole entry.

| On the card | On a factory sound | On a note you recorded |
|---|---|---|
| **Note** | | `fundamentalHz`, `nearestNote` and `centsOff`: the pitch, and how far it is from the next note |
| **Loudness** | `loudness`, in LUFS | `rmsDbfs` and `peakDbfs`: the average and the highest level, in dBFS |
| **Brightness** | `brightnessHz`: the spectral centroid, in Hz | `centroidHz`: the same |
| **Attack** | `attackMs`, in milliseconds | `attackMs`: from a tenth to nine tenths of the peak |
| **Decay** | `decaySecs`, in seconds | `decayT60Secs`: how long it takes to fall by 60 dB |
| **Low, middle, high** | | `lowDb`, `midDb` and `highDb`: the energy from 40 to 280 Hz, up to 1.6 kHz and up to 8 kHz |

The numbers of a factory sound come from `lock.json`. Those of a recorded note come from `measureAudio` in [`apps/web/src/core/measureProfile.ts`](../../apps/web/src/core/measureProfile.ts). From them the page works out the five scores from 0 to 100, and suggests an amp, effects and a pickup. The recording is neither kept nor sent.

A profile is saved as a `.rhprofile.json` file of up to 512 KB, with the schema `roadie-derivation/v1`. It holds the `Patch`, the measurements and a hash of each. Opening one checks the hashes and works the scores and the rig out again.

## Hear it without the app

```
cargo run --release -p rh-dsp --example audition -- patio-nylon some-folder
```

This renders a short phrase to a WAV file, writes a spectrogram PNG, and prints acoustic measurements.

## Before you send it in

- Play it from both a MIDI keyboard and a MIDI guitar if you have one, including soft picking, bends and aftertouch.
- Names are our own: never name a preset after a commercial product, brand, song, artist or game.
- Match loudness to neighbouring presets so switching mid-song never startles the player.
- Two identical layers at the same pitch partially cancel each other differently on each note; transpose a second layer an octave up or down, or pair distinct voice types.
- Choose a meaningful `motion` even when the Motion macro starts at `0`, so raising the slider always does something musical.
