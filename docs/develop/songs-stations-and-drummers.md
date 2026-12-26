# Songs, stations and drummers

These are lists in text files. You can add to them without writing code.

## Songs

[`crates/rh-session/data/songs.json`](../../crates/rh-session/data/songs.json) says which of our sounds suits a song:

```json
{
  "title": "Name of the song", "artist": "Who plays it", "station": "flash-fm",
  "parts": [
    { "role": "bass", "preset": "rubber-pulse", "hint": "Loop one riff and let it bounce" },
    { "role": "lead", "preset": "mellow-lead", "hint": "Airy single notes, slide into the long ones" }
  ]
}
```

- The role is `chords`, `lead` or `bass`. The first part is the one a player gets when they choose the song.
- `station` is the id of a station. Its drummer is offered with the song.
- A song that no station plays has `"groove"` in place of `"station"`: the id of the drummer to offer, such as `"blues-shuffle"`. It is found by typing. Every song has one of the two, never both.
- The hint is general advice in up to 60 letters, or 45 for a station, because it has to fit on the screen. It must not contain notes, tabs, chords or words of the song.
- A part whose sound does not exist is left out, and a song without any is not shown.

## Stations

[`crates/rh-session/data/stations.json`](../../crates/rh-session/data/stations.json) lists the radio stations of GTA VI, and its score, with the sounds that sit well beside their music. Each has at least a chord sound, a lead and a bass, so that any role can be taken, and the drummer that fits. Names and genres of the stations were read in December 2026 from the song lists of Vice, MusicEXP and Consequence and from Rockstar's own page. They may still change.

The table in [the guide](../guide/play-along.md) has to list the same stations and sounds. The build of the website stops when it does not.

What a sound for a station has to be:

- A kind of instrument, not a copy of a recording.
- Playable from any MIDI controller — keyboard or MIDI guitar — including soft picking and bends.
- Good beside music that comes from a television.
- As loud as all other sounds.

## Styles that Create knows

[`crates/rh-session/data/styles.json`](../../crates/rh-session/data/styles.json) has the 18 styles behind [Create](../guide/create-a-song.md): the words that name them, chord sequences, patterns for chords and bass, rhythms for the tune, and the sounds and drummers that fit. The table at the top of `crates/rh-session/src/compose.rs` explains the format. `brief.rs` beside it finds the words in a description. Write patterns that belong to a kind of music, never the ones of a song. `cargo test -p rh-session --test compose` makes a song in every style and checks its shape, its range and its loudness.

## Drummers

[`crates/rh-session/data/grooves.json`](../../crates/rh-session/data/grooves.json) has the patterns, all of them written for Roadie. They follow the kind of beat a style uses, never the beat of one recording. The type at the top of `crates/rh-session/src/grooves.rs` explains the format.

`cargo test -p rh-session` checks that every sound and drummer that is named exists, and that patterns are about as loud as each other.

## Names

Names of songs, artists and stations are here only to say what suits what. That is the only place for them: a sound, a drummer or a picture never carries one. No logos, artwork, recordings or melodies.
