# Build and compare a tone

Run the [offline example](../../../../crates/rh-ai/examples/sonic_profile.rs) from the Roadie root.
It uses a fresh in-memory session and leaves the player's library untouched.

1. Inspect a factory ID from [the presets](../../../../crates/rh-dsp/presets). For instance, try
   `cargo run --locked -q -p rh-ai --example sonic_profile -- soft-electric`.
2. Write a JSON object of **changes** in a working folder outside the checkout. Name the sound for
   its character and put the playing tip in `blurb`. Keep citations and research notes outside the patch.
   Use the [worked example](studio-example.md) for the input format.
3. Replace the ID and paths below. The output folder must be new and its parent must exist.

```sh
cargo run --locked -q -p rh-ai --example sonic_profile -- soft-electric change.json take-1
```

## Control units

Use the [named controls](../../../../crates/rh-ai/src/format.rs) printed by the first command.
Values are absolute. Omitted fields retain the base setting. Start each revision from the same base
with all intended changes in one object.

- Use whole numbers 0–100 for ordinary knobs, −100 to 100 for EQ gains and pan. Keep units for
  `midHz`, `glideMs`, `decaySecs`, semitone transposition and the decimal `velocityCurve`.
  The exported file uses a different representation. Let the helper generate it.
- Set the motion effect with `motion` and its amount with `macros.motion`. Check `bypass` for disabled
  effects. `shape.room` adds early reflections. `macros.space` sends to a hall. The
  [echo](../../../../crates/rh-dsp/src/fx/echo.rs) follows project tempo. Its macro controls amount and
  feedback together. The test phrase uses the engine's default tempo.
- Keep chords polyphonic. Try a velocity curve below 1 for soft picks and adjust `play.expression`
  for string damping. Check bends and note lengths on the controller when available.
- Layers match by position. `{"layers":[{},{"remove":true}]}` removes a second layer. Choose a base in
  the intended category so both renders use the same notes.

## Read the result

The command prints effective settings, gain, measurements and any missing packs in `modelledSubstitutes`.
Check that the settings survived conversion. If substitutes appear, disclose them. A player with those packs
installed will hear recorded instruments instead. Choose a modelled base for a reproducible alternative.

- Compare `base.wav` with `preview.wav`. Both use the same level-matched Roadie test phrase. The
  `before` and `after` numbers describe each unattenuated render. Use attack, decay, brightness,
  dynamics, width and peak to check the intended change. These numbers say nothing about the original
  record unless it was independently measured under comparable conditions.
- Return `tone.rhsound.json` and `preview.wav`. Tell the player to use **My sounds → Import sounds**.
  Mention the base ID and the decisive changes so they can reproduce the result. If they request a
  factory addition, follow [Add a sound](../../../../docs/develop/add-a-sound.md) separately.
