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

[`crates/rh-session/data/styles.json`](../../crates/rh-session/data/styles.json) has the 18 styles behind [Create](../guide/create-a-song.md): the words that name them, chord sequences, patterns for chords and bass, rhythms for the tune, and the sounds and drummers that fit. The table at the top of `crates/rh-session/src/compose.rs` explains the format. `brief.rs` beside it finds the words in a description. An instrument that somebody refuses can be in a sound with another name, so `is_heard_in` asks what a sound is made of and what its blurb says. Check there that it knows the instruments in a sound that you add to a style. Write patterns that belong to a kind of music, never the ones of a song. `cargo test -p rh-session --test compose` makes a song in every style and checks its shape, its range and its loudness.

## Drummers

[`crates/rh-session/data/grooves.json`](../../crates/rh-session/data/grooves.json) has the patterns, all of them written for Roadie. They follow the kind of beat a style uses, never the beat of one recording. The type at the top of `crates/rh-session/src/grooves.rs` explains the format.

`cargo test -p rh-session` checks that every sound and drummer that is named exists, and that patterns are about as loud as each other.

## Names

Names of songs, artists and stations are here only to say what suits what. That is the only place for them: a sound, a drummer or a picture never carries one. No logos, artwork, recordings or melodies.

## Song variations

[Song tones](../../crates/rh-session/data/song-tones.json) hold absolute pedalboard settings for each
part in [songs.json](../../crates/rh-session/data/songs.json). Match by artist and title. Keep the parts
in the same order and check the base instrument and role. Keep the existing tone ids when reordering
or renaming songs. Assign a fresh id to each new part. A catalogue test checks coverage and uniqueness.
The six percentages are Tone, Drive, Motion, Space, Echo and Sustain. The three signed EQ percentages
are Bass, Middle and Treble. Gain is in dB. Optional motion type and expression override the factory choice.

Both clients send the tone id when choosing a part or setting a footswitch row. The shared session
resolves it to a complete patch. A saved project keeps its sound even if a later catalogue changes.
The factory library and station lists stay separate.

### Evidence and interpretation

The [reference index](../../services/tones/references.json) uses the first part id of each song.
It records the specific preview edition, including remasters and the performers of classical works.
During the December 2026 pass we matched artist and title through the Deezer and Apple catalogues
and checked version differences. See the [session accounts](song-recording-notes.md) and
[studio guitar example](../../.agents/skills/sonic-profile/references/studio-example.md) for
first-hand evidence that informed individual patches.

We measured 386 full-mix previews from the start of each available clip for the indicated number
of seconds, up to 30. The offset within the complete track is unknown. In stereo at 22,050 Hz,
we used 2,048-sample Hann windows on the mid signal at 512-sample hops. Discard frames more than
30 dB below the strongest. The index gives the median power-weighted centroid, median share of
power below 150 Hz, the 95th to 20th percentile energy range in dB and the side-to-mid energy
ratio in dB over the whole clip. The service stores no excerpts and makes no streaming requests.

Use the measurements for context. For example, a dense low end suggests making space under a
chord part, while a wide mix can support a wide pad with the bass close to centre. The instrument
choice and playing cues guide larger changes such as shortening a muted stab, leaving gaps around
a delayed lead or keeping a bass line even. These are design decisions. The 12 entries without
measured seconds are provisional, including unresolved releases and mixes. A URL by itself
documents the release only. Avoid substituting a different song or the original for a requested remix.

### Audition

With the release packs in place, run the following from the repository root.

```sh
cargo run --locked --release -p rh-ai --bin roadie-tones -- audit
```

Each JSON line compares a factory instrument with its tuned variant on an original test phrase.
Add `--level` for suggested trim values. Check the full phrase after applying them. The hard pick
can peak higher than the short levelling pass. With the 18 published packs and the stored trims, all 1,011 variants
produced audible phrases. The highest sample peak was −0.4 dBFS. Applying the suggested
trims without checking the full phrases would push one peak to +1.5 dBFS.
The release manifest omits the stage electric piano, so the engine uses its modelled substitute.
The [FastMCP service](../../services/tones/README.md) supplies matched previews and importable files.
