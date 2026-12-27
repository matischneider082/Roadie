# Make a release

A tag makes GitHub build the app for every system and prepare a draft. Nobody sees the draft until a person publishes it.

## Before

1. Everything is on `main`, and all tests pass there.
2. Play for ten minutes with a MIDI controller (guitar or keyboard), in the desktop app and in the browser app: change sounds, record a loop, tune, export. Tests do not have ears.
3. Try each language-model service you have a key for with one wish.
4. Host a session, and join it once from a phone on the same Wi-Fi network (including Companion Controller mode) and once over the Anywhere link.
5. If there are new recorded instruments, check their licences and run `rh-pack list`. Then follow "Recorded instruments" below.
6. Take the pictures of the guide again if a screen has changed: `node site/tools/pictures.mjs`.
7. Read what has and has not been tried: in the guide ("What Roadie is", and the pages it links to), in the README and on the front page. Take out what a person has tried since, and only that.

## The release

1. Set the new version in `Cargo.toml`, under `[workspace.package]`. Run `cargo check`, so that `Cargo.lock` follows, and commit both.
2. Tag that commit and push the tag:

```
git tag v0.2.0
git push origin v0.2.0
```

3. Wait for the workflow called Release. It stops if the tag and the version differ or if a test fails. It then builds for Windows, macOS and Linux, writes `SHA256SUMS`, and signs a statement of where the files were built.
4. Open the draft on GitHub. Download the file for your own system, check its sum, unpack it in a new folder, and open it as a new user would.
5. Write what is new in the words of a player, not of a programmer. Then publish.

If something is wrong with a published release, make a new one. Do not replace files, because people have checked their sums.

## Recorded instruments

They are too large for the repository, so they are files of a release of their own, for example `instruments-1`.

1. In a clean checkout, build every pack and review the warnings from `rh-pack check`. Check source licences, edit notices and music credit requests, including the original DRSKit terms for redistribution in a sampler.
2. Run `rh-pack list` on the complete set. Review the catalogue, key ranges and credits against the recipes. Keep recordings out of Git.
3. Choose an unused tag, for example `instruments-2`. Run `node scripts/instrument-sums.mjs instruments-2` and then `node scripts/verify-instruments.mjs`. This checks hashes, whole-file sizes against decimal MB targets, recipe and credit agreement, and decoding of every recording.
4. After approval, publish the packs, `CREDITS.md` and `SHA256SUMS` together as a non-latest release. Keep earlier releases intact. Land the matching manifest, catalogue and credits together once the files are available.
5. Compare the packs and credits in the website and each desktop archive against that release. Check first load, offline playback and cached replacements for grand piano, string section and upright bass.

Desktop release builds require the complete set on every platform. While Pages uses the original `instruments-1` manifest, it verifies those exact 18 packs, derives their credits and marks the remaining instruments as modelled before compiling the browser app. Run `node scripts/verify-instruments.mjs --stage-pages` only in a disposable checkout. It replaces the local catalogue and credits for this build. Any other manifest requires the complete set.

## The website

It is built and published from `main` by the workflow called Pages, together with the browser app. There is nothing else to do. After new instrument packs, start it once by hand.
