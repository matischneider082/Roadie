# Make an instrument pack

A pack is one file with one recorded instrument: `assets/instruments/<id>.rhpack`. It is built from public recordings by a recipe, so that anybody can make the same pack again and see where every sound comes from.

```
recordings on the web  --rh-pack-->  assets/instruments/<id>.rhpack  -->  a sound
```

## The four steps

```
cargo run --release -p rh-pack -- fetch crates/rh-pack/recipes/pianet.json --cache some-folder
cargo run --release -p rh-pack -- build crates/rh-pack/recipes/pianet.json --cache some-folder
cargo run --release -p rh-pack -- check assets/instruments/pianet.rhpack --picture some-folder
cargo run --release -p rh-pack -- list --catalog crates/rh-dsp/presets/instruments.json --credits assets/instruments/CREDITS.md
```

`list` writes the catalogue that the apps are built with, and the credits, from what is really in the packs. Run it after every build. Then build the apps again.

If only the name, the description or the credit in a recipe has changed, `rh-pack label <recipe>` puts them into the finished pack. It needs no recordings and leaves the sound as it is, to the byte. Then run `list`.

`cargo test -p rh-pack` compares recipes, packs, catalogue, credits and sounds with each other, and refuses licences that do not allow passing the recordings on. Without the packs it compares the rest and says so.

## The recipe

This one is complete:

```json
{
  "id": "pianet",
  "name": "Mellow reed piano",
  "category": "keys",
  "blurb": "Plucked reeds, rounder and softer than the other electric pianos.",
  "author": "Who recorded it",
  "licence": "CC BY 4.0",
  "home": "https://github.com/sfzinstruments/GregSullivan.E-Pianos",
  "credit": "The sentence the licence asks for, with links",
  "sources": [
    { "github": "sfzinstruments/GregSullivan.E-Pianos",
      "commit": "8c3e581acda3594b553948ff0222d4f84a698376",
      "files": "Pianet T/Samples/*.flac" }
  ],
  "maps": [
    { "files": "/(?<key>\\d+)_[A-G]#?\\d_(?<layer>P|FF)\\.flac$", "layers": ["P", "FF"], "splits": [82] },
    { "files": "/(?<key>\\d+)_[A-G]#?\\d_release\\.flac$", "part": "release" }
  ],
  "sizeMb": 20
}
```

- **`sources`** names a repository at one exact commit, or single files with their size or SHA-256. So a pack cannot change because somebody changed the web.
- **`maps`** are regular expressions for the file names. Their groups say which `key` or `note`, `layer` and `round` a file is. `"part": "release"` is what is heard when a key goes up, `"part": "noise"` the mechanics under the attack.
- **`undampedFrom`** gives the first MIDI key without a damper. On a `keys` pack it also enables sympathetic strings. Held keys let matching strings ring, and the sustain pedal opens them all. Leave it out for electric keys and harpsichords.
- **`sizeMb`**: notes are shortened, and go on in a loop, until the pack fits.

[`crates/rh-pack/README.md`](../../crates/rh-pack/README.md) and [`src/recipe.rs`](../../crates/rh-pack/src/recipe.rs) have every field, and what the warnings of `check` usually mean.

## What the tool does by itself

It finds where a note begins and ends, measures its true pitch and loudness, finds a place to loop, evens out the layers, and matches the loudness to the other instruments. A warning is a place to listen to.

## How a pack is played

- Packs load in the background when a sound first needs them. Until then the closest modelled instrument plays.
- A missing pack is never an error.
- In the browser, packs are fetched from `instruments/` beside the page and kept for the next time.

## Before you send in a recipe

Read [Licences and recordings](licences.md) first. Most sample libraries on the web may be used in music, but not passed on inside an app. Those cannot be used here, however good they sound.
