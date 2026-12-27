# Add an instrument

An instrument voice is one Rust file that turns a note into audio. Polyphony, pitch bends, legato glide, aftertouch expression and the sustain pedal are handled around it.

Before writing a new voice, check whether an existing one already covers the physics you want:

- **Plucked strings and guitars** (`VoiceParams::Plucked` in [`crates/rh-dsp/src/voices/plucked.rs`](../../crates/rh-dsp/src/voices/plucked.rs)) already model string `material` (`nylon`, `steel`, `bassFlat`, `bassRound`), `pickPosition`, wooden `body` resonance, `decaySecs`, pick `attack`, bridge `palmMute` (`0..=1`), and nine `PickupKind` voicings (`auto`, `singleCoilNeck`, `singleCoilBridge`, `singleCoilQuack`, `p90`, `humbuckerNeck`, `humbuckerBridge`, `active`, `piezo`). Most new guitar or bass tones only need [a preset](add-a-sound.md), not a new Rust voice.
- **Recorded instruments** (`VoiceParams::Sampled`) need no Rust code at all: [make an instrument pack](make-an-instrument-pack.md). Hybrid sounds can layer a recorded pack with a modelled voice underneath.

To add a genuinely new synthesised or physical-modelling voice:

1. Write `crates/rh-dsp/src/voices/yours.rs` with a type that implements `VoiceCore`. The trait is documented in [`crates/rh-dsp/src/bank.rs`](../../crates/rh-dsp/src/bank.rs).
2. Add its parameters to `VoiceParams` in [`crates/rh-model/src/patch.rs`](../../crates/rh-model/src/patch.rs).
3. Register the voice in `make_bank` in [`crates/rh-dsp/src/voices/mod.rs`](../../crates/rh-dsp/src/voices/mod.rs).
4. Describe every new parameter in [`crates/rh-ai/src/format.rs`](../../crates/rh-ai/src/format.rs) so language models and MCP tools can read and write it. A test in `rh-ai` fails until every `Patch` field is covered.
5. [Add a sound](add-a-sound.md) that uses it, add a sourced entry to [`crates/rh-dsp/presets/encyclopedia.json`](../../crates/rh-dsp/presets/encyclopedia.json) if it introduces a new gear model for the Showroom and `roadie-mcp`, and regenerate [`crates/rh-dsp/presets/lock.json`](../../crates/rh-dsp/presets/lock.json) (`cargo test -p rh-ai write_preset_lock -- --ignored`).
6. Regenerate the TypeScript bindings for the browser app. In PowerShell, from the repository root:

```
$env:TS_RS_EXPORT_DIR = "$PWD/apps/web/src/core/types"
cargo test -p rh-model --features ts
```

On macOS and Linux:

```
TS_RS_EXPORT_DIR="$PWD/apps/web/src/core/types" cargo test -p rh-model --features ts
```

## What a voice has to do

- **Allocate in `new`**, and nowhere else. Everything after construction runs on the real-time audio thread.
- **Follow the pitch it is given.** `VoiceMods` provides the pitch at the start and end of each block, with bends and glide already folded in. Interpolate smoothly between them.
- **Honour Tone, Sustain and per-note expression.** `VoiceMods` gives you `expr` and `expr_end` at the start and end of each block, with the patch's expression depth already applied. Use `VoiceMods::expr_at` with the fraction of the block played to shape timbre. It returns a value from 0 to 1, with 1 leaving the original tone unchanged. The bank already applies expression to gain. The pedalboard (`Leveler`, `Dirt`, `Amp`, `Motion`, `Echo`, `Space`) runs after the voice.
- **Vary subtly.** `seed` differs per note so repeated notes never sound identical.
- **Fall silent cleanly**, and report when finished so the voice slot can be reused.

Resonances shared across all notes of a track — such as a piano soundboard or sympathetic strings — belong in an optional `Body`.
