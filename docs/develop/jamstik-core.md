# What a Jamstik Core sends

Measured on one guitar in December 2026 where marked (M), otherwise from its manual. Files in the same form are in [`crates/rh-guitar/tests/data`](../../crates/rh-guitar/tests/data) and run in the tests. When the manual and the guitar disagree, believe the guitar.

## Connection

- USB-C, class compliant, powered by the cable. The Core has no Bluetooth.
- Windows shows two inputs, "Jamstik" and "MIDIIN2 (Jamstik)". The notes come from the first (M). The app opens both and follows the one that plays.
- When opening fails, the app names the likely reason: another program that holds the guitar, such as LOON, Jamstik Creator or the other version of Roadie. With the newer MIDI service of Windows several programs can listen at once. Then both versions of Roadie may sound together.

## The switch

| Position | Name | Channels | Full bend |
|---|---|---|---|
| I | Single | 1 | 2 semitones (M) |
| II | Multi | 1 to 6 | 2 semitones (M) |
| III | MPE | 2 to 7 | 48 semitones (M) |

- The **high e is on the first** of these channels and the low E on the last (M). The manual says the opposite. `StringOrder::Auto` therefore starts with the high string first, and lets the pitches prove it wrong.
- When the switch is flipped, the guitar announces it (M): RPN 6 on channel 1 with 0 for I and II or 6 for III, RPN 0 with the bend range, and a burst of CC 121 and centred bends on all channels.
- It says nothing when a program connects. Then the position has to be worked out from the notes.

## Notes

- Picking arrives soft: ordinary notes use only the lower part of the velocity range (M). `PickFeel::Auto` learns the player's range.
- Muted strings give very soft ghost notes (M). They have to be judged against the player's own level, never against fixed numbers.

## Bends and envelopes

- Bends are sent all the time, about 40 a second for each ringing string, and carry the **true pitch** (M). A string that is a little flat shows as a steady negative bend. This is what the tuner reads.
- When a string fades, a bend of exactly 0 can arrive while the note is still held (M). It is not a measurement.
- The loudness of each string comes as CC 11, in position III only, every 10 to 30 ms, and often begins before the note (M).

## Try a recording

```
cargo run -p rh-guitar --example replay -- recording.csv light
```

It prints what becomes of every note. If you have another MIDI guitar, a recording like this helps a lot. Play it for the purpose, a few single notes, bends and chords, because it is public once you send it in.
