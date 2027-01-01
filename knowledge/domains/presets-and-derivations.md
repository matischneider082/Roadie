---
type: Contract
title: "Presets, Encyclopedia, and Derivations"
description: "Factory preset schema, recording maps, loudness calibration, sourced gear encyclopedia, and `roadie-derivation/v1` lockfile parity."
tags: [presets, sounds, encyclopedia, derivations, lockfile]
generated: { by: "claude-code/claude-opus-5-6", at: "2027-01-01T13:39:03Z" }
sources:
  - { id: "presets-rs", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-dsp/src/presets.rs", title: "Factory Preset Loader and Tests" }
  - { id: "songs-rs", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/src/songs.rs", title: "Song Catalogue and Per-Part Tone Variations" }
  - { id: "song-tones-json", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/data/song-tones.json", title: "Per-Part Song Tone Variations" }
  - { id: "patch-rs", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-model/src/patch.rs", title: "Patch Schema" }
  - { id: "lock-json", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-dsp/presets/lock.json", title: "Preset Derivation Lockfile" }
  - { id: "encyclopedia-json", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-dsp/presets/encyclopedia.json", title: "Gear Encyclopedia" }
  - { id: "instruments-json", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-dsp/presets/instruments.json", title: "Recorded Instrument Catalogue" }
  - { id: "repro", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/repro.rs", title: "Sound Derivations" }
  - { id: "listen", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-ai/src/listen.rs", title: "Offline Listening and Levelling" }
  - { id: "samples", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-dsp/src/samples.rs", title: "Instrument Pack Reader" }
  - { id: "sanitize", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/src/sanitize.rs", title: "Sound Sanitiser" }
  - { id: "measure-profile", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/measureProfile.ts", title: "Browser Acoustic Profiler" }
  - { id: "songs-json", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-session/data/songs.json", title: "Song Catalogue" }
  - { id: "add-sound-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/add-a-sound.md", title: "Add a Sound" }
  - { id: "pack-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/make-an-instrument-pack.md", title: "Make an Instrument Pack" }
  - { id: "songs-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/songs-stations-and-drummers.md", title: "Songs, Stations and Drummers" }
---

# Presets, Encyclopedia, and Derivations

A factory sound is JSON, not code. It is a `Patch`[^patch-rs], the same type a song stores, the pedalboard shows and a language model writes. Each one is pinned in `lock.json` with content hashes and measurements.

## What is there

Counted from the JSON on 2026-12-26. Count again before quoting a number, because prose copies drift.

| Data | Count |
|---|---|
| Factory presets, in nine files under `crates/rh-dsp/presets` | 167, of which 36 are rigs in `amps.json`[^presets-rs] |
| Presets with at least one recorded (`sampled`) layer | 76 |
| Recorded instruments, one recipe each in `crates/rh-pack/recipes` | 45[^instruments-json] |
| Encyclopedia entries | 102: 33 instruments, 19 amps, 16 cabs, 6 mics, 28 fx[^encyclopedia-json] |
| Songs, stations and drummers in `crates/rh-session/data` | 398, 23 and 18 |
| Song parts and per-part tuned variations (`song-*` in `song-tones.json`) | 1011, 1011[^song-tones-json] |

The website build compares such numbers in the README, on the front page and in the guide with the data. The published desktop app may hold less: `docs/guide/get-roadie.md` says how many recorded instruments come with the download, and `site/download.json` the rest.

## Rules for a preset

`cargo test -p rh-dsp` enforces these[^presets-rs]:

- `id` is a unique slug of lowercase letters, digits and hyphens. `name` is unique, and `blurb` is not empty.
- There are one or two layers. Macros and levels lie in 0 to 1, pan in -1 to 1, and `gainDb` within ±18 dB.
- No field name is misspelt: whatever is written must survive a round trip through `Patch`.
- Loudness stays within 3 dB of the median and peaks lie between -24 and 0 dBFS. Drums are compared only with drums. Correct a sound with `gainDb`.

Names are our own: never a product, brand, song, artist or game[^add-sound-doc] (see [Privacy, Licensing, and Release Policy](../workflows/privacy-and-release.md)). A new preset file must also be listed in `FILES` in `presets.rs`, or it is never loaded.

## The lockfile

Each entry in `lock.json` holds the whole `config`, its `configHash`, the measured `metrics`, their `metricsHash` and five `stats` from 0 to 100[^lock-json]. Hashes are SHA-256 over canonical JSON. Measurements come from the phrase `roadie-ref-v1` at 32 kHz[^repro].

After any preset edit, and after any DSP change that alters how presets measure:

```bash
cargo test -p rh-ai write_preset_lock -- --ignored
cargo test -p rh-ai
```

- `preset_lock_matches_all_factory_patches` compares entries by position, so moving a preset within or between files also needs a new lockfile[^repro].
- `preset_lock_reproduces_cross_family_metrics` renders seven presets again and allows 0.05 dB of loudness and 1% of brightness[^repro]. If it fails after a DSP edit, decide whether the change in sound was intended before writing a new lock.
- Never edit a hash by hand. The file has to stay under 1 MB[^repro].

## The same numbers in Rust and TypeScript

The browser's `ProfileStudio` measures and hashes on its own in `measureProfile.ts`[^measure-profile]. `profiler_parity_vectors` in `rh-lab` and `apps/web/test/measure-profile.test.ts` check both sides against the same made-up signals. Change a metric, a rounding rule or the canonical JSON on both sides, or on neither.

## Importing a profile

`parse_import_profile` is the trust boundary for `roadie-derivation/v1` profiles and plain sounds[^repro]:

- Anything over 512 KiB is refused first.
- Both envelopes are read: `format` with `config` from Rust, and `schema` with `patch` from the browser. A profile without the right version tag is refused.
- Hashes, metric bounds, stats and the source link are checked before anything is kept.
- `check_drift` then compares claimed with fresh measurements and reports differences.

Every sound from outside also passes `sanitize`, which brings numbers into range, cuts to two layers and keeps recorded instruments this version does not know[^sanitize]. `listen::level` matches its loudness to the factory sounds of its kind[^listen].

## Recorded instruments

- A `.rhpack` is built by `rh-pack` from a recipe that pins its sources. `rh-pack list` writes `instruments.json` and the credits from the finished packs, so do not edit those by hand[^pack-doc].
- Wooden Room Kit uses `live-kit`. Its FreePats MuldjordKit arrangement uses the right kick, second snare and two rides, with handclaps and congas from World Percussion. Keep all 25 MIDI keys and the hi-hat choke group (42, 44, 46) when changing recordings. Check with `cargo test --locked -p rh-pack --test shipped` and review the [source restrictions](../workflows/privacy-and-release.md).
- Packs are not in the repository. Until one is loaded, the closest modelled voice plays[^samples]. A missing pack is never an error[^pack-doc].

## Encyclopedia, songs, stations and drummers

- A new gear model needs a sourced entry in `encyclopedia.json`. The Showroom, `search_gear` and the `roadie://` resources all read that file (see [AI Sound Design and MCP Integration](../architecture/ai-and-mcp.md)).
- Every song has either a `station` or a `groove`, never both[^songs-json]. Hints are general advice in up to 60 letters, or 45 for a station, without notes, chords or lyrics[^songs-doc].
- Per-part song variations (`song-*` IDs in `song-tones.json`) extend factory presets with song-specific pedalboard and macro settings[^song-tones-json]. They are excluded from `catalog.patches` and Next Sound rotation, and are resolved on demand via `rh_session::songs::tone` / `rh_session::sounds::find` (exposed to the browser via `rh_sound` for Play-along and Play-a-song)[^songs-rs].
- The station table in `docs/guide/play-along.md` must match `stations.json`, or the website build stops[^songs-doc].

## Add a new parameter or voice

Extend `Patch` with a neutral default, describe it in `crates/rh-ai/src/format.rs`, regenerate the bindings (see [Crate Graph and Core Architecture](../architecture/crate-graph.md)), then write the lockfile again: `config` contains every field, so all hashes change.

[^presets-rs]: Factory Preset Loader and Tests
[^songs-rs]: Song Catalogue and Per-Part Tone Variations
[^song-tones-json]: Per-Part Song Tone Variations
[^patch-rs]: Patch Schema
[^lock-json]: Preset Derivation Lockfile
[^encyclopedia-json]: Gear Encyclopedia
[^instruments-json]: Recorded Instrument Catalogue
[^repro]: Sound Derivations
[^listen]: Offline Listening and Levelling
[^samples]: Instrument Pack Reader
[^sanitize]: Sound Sanitiser
[^measure-profile]: Browser Acoustic Profiler
[^songs-json]: Song Catalogue
[^add-sound-doc]: Add a Sound
[^pack-doc]: Make an Instrument Pack
[^songs-doc]: Songs, Stations and Drummers
