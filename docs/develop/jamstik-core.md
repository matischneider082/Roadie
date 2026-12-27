# MIDI guitars, MPE and Jamstik Core measurements

Roadie treats MIDI keyboards, pad controllers and MIDI guitars as equal first-class inputs. Most MIDI keyboards and pad controllers follow standard single-channel MIDI, MPE or polyphonic aftertouch out of the box; optical/hexaphonic MIDI guitars add per-string channel layouts, continuous pitch-bend tracking and soft-pluck dynamics that [`crates/rh-guitar`](../../crates/rh-guitar) normalises on the audio thread.

Items marked **(M)** below were measured directly on a Jamstik Core hardware unit in December 2026 (where hardware behaviour differs from its printed manual, `rh-guitar` follows the hardware). CSV captures in the same format live in [`crates/rh-guitar/tests/data`](../../crates/rh-guitar/tests/data).

## Connection (Jamstik Core)

- USB-C, class-compliant USB MIDI, bus-powered. The Core has no Bluetooth radio.
- Windows enumerates two MIDI inputs: `"Jamstik"` and `"MIDIIN2 (Jamstik)"`. Musical notes arrive on the first port (M). The desktop app opens both and follows whichever sends notes.
- When opening a port fails on Windows without the multi-client MIDI service, another application is holding exclusive access (for example LOON, Jamstik Creator or a second Roadie instance); with the multi-client Windows MIDI service enabled, multiple apps receive input simultaneously.

## Channel modes and string order

| Position | Mode | Channels | Full pitch-bend range |
|---|---|---|---|
| I | Single | `1` (or configured `First channel`) | `±2` semitones (M) |
| II | Multi | `1..=6` (or `First channel .. +5`) | `±2` semitones (M) |
| III | MPE | Manager `1`, strings `2..=7` | `±48` semitones (M) |

- On the Jamstik Core, **high `e` is on the lowest member channel** and **low `E` on the highest** (M) — opposite to what its manual states. `StringOrder::Auto` therefore starts with high-string-first and flips automatically if incoming pitches prove low-string-first (common on several other MIDI guitars).
- Flipping the physical mode switch sends an announcement burst (M): `RPN 6` on channel 1 (`0` for Modes I/II, `6` for Mode III), `RPN 0` with the new bend sensitivity, and `CC 121` plus centred pitch bends across channels.
- Connecting while the guitar is already powered sends no announcement, so `Detector` infers the active mode and bend range from incoming notes, bends and envelopes unless the player pins a mode in the guitar sheet.
- Standard single-channel MIDI keyboards work immediately in `Auto` or `Single` mode, including sustain pedal (`CC 64`), pitch wheel and polyphonic aftertouch.

## Velocity, ghost notes and legato

- Guitar pickups report relatively low raw MIDI velocities during ordinary playing (M). `PickFeel::Auto` tracks each player's running velocity distribution per string so full dynamic timbre is reachable without slamming the strings.
- Lightly damped or brushed strings emit low-velocity ghost notes and occasional octave misreads (M). `Cleaner` judges attacks relative to the player's own recent picking level rather than against a fixed velocity threshold, while preserving deliberate legato slides and palm-muted chugs.

## Pitch bends, aftertouch and expression (`CC 11` vs MPE `CC 74` and `0xA0`)

`rh-guitar` separates pitch bends from three distinct MIDI expression/timbre paths so MIDI guitars, MPE surfaces and polyphonic-aftertouch keyboards all behave predictably:

- **Continuous pitch bends (`0xE0`)**: In Modes II and III, MIDI guitars stream pitch bend roughly 40 times per second per ringing string, encoding the **true physical pitch** (M) — a slightly flat open string appears as a steady negative bend, which [`rh-tuner`](../../crates/rh-tuner) reads directly and `Intonation` compensates during chord play. Just before `NoteOff`, hardware often snaps pitch bend to exact `0` while the release still rings (M); `Bend::before_reset` ignores that synthetic reset burst so bent notes do not chirp back to centre as they decay.
- **Jamstik per-string decay envelope (`CC 11`) and channel pressure (`0xD0`)**: In Mode III only, the Jamstik Core streams per-string amplitude envelope on **`CC 11`** every 10–30 ms, sometimes starting a few milliseconds before `NoteOn` (M). `rh-guitar` treats **`CC 11`** (along with `CC 7`, `CC 71` and **channel pressure / MPE aftertouch `0xD0`** on active string channels) as a *relative* envelope normalised against that pluck's initial 120 ms attack peak (`Envelope::follow`), so soft and loud plucks alike start at unity (`1.0`) and decay naturally with the string.
- **Polyphonic key pressure (`0xA0`, polyphonic aftertouch)**: Sent per `(channel, key)` by expressive keyboards and pad controllers — even on a single MIDI channel. Unlike a guitar pickup's decaying string level, key pressure is intentional finger force, so `GuitarInput::poly_pressure` maps `0xA0` directly as *absolute* per-note expression (`value / 127.0`), independent of attack peak.
- **MPE slide / timbre (`CC 74`)**: Generic MPE controllers send vertical finger slide on **`CC 74`** across MPE member channels (`2..=7`). Because `PerfEvent::Expr` drives amplitude envelope, `rh-guitar` consumes `CC 74` on MPE member channels (and on Multi-mode string channels when string envelope tracking is enabled) without overwriting the `CC 11` / pressure envelope peak — and keeps `CC 74` out of accidental MIDI learn triggers there — while leaving `CC 74` freely learnable on the MPE manager channel (channel 1) and in Single mode.

## Replay a captured MIDI CSV

```
cargo run -p rh-guitar --example replay -- recording.csv light
```

Prints the cleaned `InputEvent` stream produced from a raw timestamped MIDI capture. If you test another MIDI guitar or MPE controller, synthetic or dedicated short test captures (single notes, bends, chords, palm mutes) help verify `rh-guitar` without committing personal music.
