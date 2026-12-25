# rh-pack

Turns recordings into the instrument packs in `assets/instruments`. Only needed to add or change an
instrument; the apps never run it.

```
cargo run --release -p rh-pack -- fetch crates/rh-pack/recipes/grand-piano.json --cache some-folder
cargo run --release -p rh-pack -- build crates/rh-pack/recipes/grand-piano.json --cache some-folder
cargo run --release -p rh-pack -- check assets/instruments/grand-piano.rhpack --picture some-folder
cargo run --release -p rh-pack -- list --catalog crates/rh-dsp/presets/instruments.json --credits assets/instruments/CREDITS.md
```

The last one writes the catalogue the apps are built with from what is really in the packs. Run it after
every build, then build the apps again.

When only the name, the description or the credit in a recipe has changed, `rh-pack label <recipe.json>`
puts them into the finished pack. It needs no recordings and leaves the sound as it is, to the byte.

`tests/shipped.rs` compares the recipes, the catalogue, the credits, the factory sounds and the packs, and
says so when the packs are not there. It also refuses licences that do not allow passing recordings on.

## Writing a recipe

`src/recipe.rs` describes every field. In short:

- **sources**: a GitHub repository at one commit with a pattern for the files, a list of files with
  their size or SHA-256, or such a list out of one ZIP archive (`zip` instead of `base`). Only recordings
  whose licence allows passing them on inside an app.
- **maps**: a regular expression for the file names, whose named groups say which `note` (or `key`, or
  `drum`), `layer` and `round` a file is. A second map with `"part": "release"` adds what is heard when a
  key goes up, one with `"part": "noise"` the mechanics under the attack.
- **mix** in a map, mostly for drums: other microphones of the same hits with their level, delay and place
  (`mics`), `pan`, `mirror` for a kit recorded from the front, an equaliser (`tone`), a part cut out of a
  longer recording (`cut`), another tuning (`semitones`), and `loudness`: LUFS at velocities 20 and 120, which
  sets the balance of the kit. `src/mix.rs` describes them all.
- **held** under `sound`, for bows and winds, all of it off unless asked for: `settleSecs` brings slow starts
  forward, `riseSecs` softens recordings cut in the middle of the stroke, `calm` evens out swells, `width` and
  `lowCut` centre the player and remove rumble, `evenPartials` brings neighbouring notes together in colour,
  `loopSecs` and `fadeSecs` shape the loops, and `sections` joins maps whose `keys` overlap into one
  instrument, one giving way to the other. `src/held.rs` describes them all.
- for pianos and other instruments that ring, all under `sound` and off unless asked for: `tone` corrects how
  the whole set was equalised, `evenTone` and `evenRing` move notes that stick out towards their neighbours,
  `evenReach` turns a keyboard recorded in steps into a slope, `balance` keeps notes from jumping between left
  and right, `width` brings the sides of a piano recorded from right above the strings closer together,
  `attackDb` leaves out the key going down, `quietBelow` takes out what hums below a note once its attack is
  over, `gainDb` corrects the loudness of the whole, `saveBits` makes room by storing quiet recordings more
  coarsely. A recording that stops while it still rings goes on in a loop.
- **leaveOut** and **fixes**: files to skip, and repairs (`tone`, `gainDb`, `skipMs`) to single ones.
- **sizeMb**: notes are shortened, and go on in a loop, until the pack fits.

What the tool finds out by itself: where a note starts and ends, its true pitch (also when the names count
octaves differently), how loud and bright it is, and where it can be looped. What it says after a build and
what `check` warns about is worth reading: a warning is a place to listen to.

| `check` says | usually means |
|---|---|
| out of tune | a file under the wrong name; `"sound": { "trustNames": true }` if it has no clear pitch |
| keys far apart in loudness | one bad recording: leave it out with a narrower pattern |
| a harder velocity is softer | `layers` in the wrong order, or set `rangeDb` under `sound` |
| takes long to speak | silence or breath before the note |
