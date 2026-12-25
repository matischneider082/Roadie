# Add an instrument

An instrument is one Rust file that turns a note into sound. Chords, bends, glide and the pedal are done for you.

1. Write `crates/rh-dsp/src/voices/yours.rs` with a type that implements `VoiceCore`. The trait is explained in [`crates/rh-dsp/src/bank.rs`](../../crates/rh-dsp/src/bank.rs).
2. Add its settings to `VoiceParams` in [`crates/rh-model/src/patch.rs`](../../crates/rh-model/src/patch.rs).
3. Add one line to `make_bank` in [`crates/rh-dsp/src/voices/mod.rs`](../../crates/rh-dsp/src/voices/mod.rs).
4. [Add a sound](add-a-sound.md) that uses it.
5. Describe the new settings in [`crates/rh-ai/src/format.rs`](../../crates/rh-ai/src/format.rs), so that language models can use them. A test fails until you do.
6. Make the TypeScript types again. In PowerShell, from the top folder:

```
$env:TS_RS_EXPORT_DIR = "$PWD/apps/web/src/core/types"
cargo test -p rh-model --features ts
```

On macOS and Linux:

```
TS_RS_EXPORT_DIR="$PWD/apps/web/src/core/types" cargo test -p rh-model --features ts
```

## What a voice has to do

- **Allocate in `new`**, and nowhere else. Everything after that runs on the audio thread.
- **Follow the pitch it is given.** `VoiceMods` has the pitch at the start and the end of each block, with bend and glide in it. Go smoothly from one to the other.
- **Use the sliders.** Tone and Sustain reach the voice. The rest happens after it.
- **Vary.** `seed` differs for each note, so that two notes are never exactly the same.
- **Fall silent**, and say so, so that the voice can be used again.

What all notes share, such as a soundboard or strings that ring along, goes into a `Body`. It is optional.

## Good to know

A recorded instrument needs no code at all: [make a pack](make-an-instrument-pack.md). The best sounds often mix both, for example a recorded piano with a modelled pad under it.
