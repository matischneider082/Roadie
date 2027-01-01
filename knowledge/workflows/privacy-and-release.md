---
type: Policy
title: "Privacy, Licensing, and Release Policy"
description: "Privacy scanning rules, dependency and recording licence policies, naming boundaries, and release governance for Roadie."
tags:
  - privacy
  - licensing
  - release
  - security
  - governance
generated: { by: "claude-code/claude-opus-5-6", at: "2027-01-01T22:15:33Z" }
sources:
  - id: verify-instruments
    resource: "https://github.com/matischneider082/Roadie/blob/main/scripts/verify-instruments.mjs"
    title: "Instrument Distribution Checks"
  - id: nothing-private
    resource: "https://github.com/matischneider082/Roadie/blob/main/.github/scripts/nothing-private.mjs"
    title: "Repository Privacy Scanner"
  - id: deny-toml
    resource: "https://github.com/matischneider082/Roadie/blob/main/deny.toml"
    title: "Cargo Deny Policy"
  - id: dep-review-yml
    resource: "https://github.com/matischneider082/Roadie/blob/main/.github/workflows/dependency-review.yml"
    title: "Dependency Review Workflow"
  - id: licences-script
    resource: "https://github.com/matischneider082/Roadie/blob/main/scripts/licences.mjs"
    title: "Third-Party Licence Inventory Script"
  - id: release-checklist
    resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/release-checklist.md"
    title: "Roadie Release Checklist"
  - id: tests-doc
    resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/tests.md"
    title: "Roadie Developer Tests Guide"
  - id: make-a-release
    resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/make-a-release.md"
    title: "Make a Release"
  - id: site-build
    resource: "https://github.com/matischneider082/Roadie/blob/main/site/build.mjs"
    title: "Static Website Build and Validator"
  - id: release-yml
    resource: "https://github.com/matischneider082/Roadie/blob/main/.github/workflows/release.yml"
    title: "Release GitHub Actions Workflow"
  - id: contributing
    resource: "https://github.com/matischneider082/Roadie/blob/main/CONTRIBUTING.md"
    title: "Roadie Contributing Guide"
  - id: security-md
    resource: "https://github.com/matischneider082/Roadie/blob/main/SECURITY.md"
    title: "Roadie Security Policy"
  - id: instrument-sums
    resource: "https://github.com/matischneider082/Roadie/blob/main/scripts/instrument-sums.mjs"
    title: "Instrument Pack Checksum Script"
  - id: gitattributes
    resource: "https://github.com/matischneider082/Roadie/blob/main/.gitattributes"
    title: "Git Line-Ending and Binary Attributes"
  - id: package-mjs
    resource: "https://github.com/matischneider082/Roadie/blob/main/scripts/package.mjs"
    title: "Desktop Release Packaging Script"
  - id: pages-yml
    resource: "https://github.com/matischneider082/Roadie/blob/main/.github/workflows/pages.yml"
    title: "GitHub Pages Publishing Workflow"
---

# Privacy, Licensing, and Release Policy

Roadie is public and open source under the MIT License; every commit, dependency, recording, and release archive must satisfy these non-negotiable rules[^contributing][^release-checklist].

## Privacy and repository hygiene

- **Mandatory scan:** run `node .github/scripts/nothing-private.mjs` before committing (and `--commits` before publishing history; set `OWN_NAMES="Full Name;Wi-Fi"` locally for extra checks). The scanner reports only file locations, never leaked values[^nothing-private][^tests-doc].
- **Forbidden content:** files over 1 MB, scratch/tmp/draft-prefixed filenames, personal song or sound files (`.roadie.json`, `.rhsound.json`), media/archive/key/database extensions (except `tests/data/tiny.*pack`), real playing recordings (20+ consecutive MIDI rows — use synthetic `made-<what>.csv` fixtures instead), home-folder paths, private keys, API tokens, live-session `trycloudflare.com` join links, audio-device GUIDs, Windows SIDs, private LAN IPs (except example `192.168.1.20`), MAC addresses, SSIDs, non-noreply emails, and image/audio metadata (`tEXt`/`zTXt`/`iTXt`/`eXIf`/`tIME` in PNG, `EXIF`/`XMP` in WebP/JPEG, ID3 tags, SVG creator tags)[^nothing-private].
- **Git and build hygiene:** use GitHub's no-reply commit email address (`CONTRIBUTING.md` says how, under "Keep private things private")[^contributing] with push protection enabled[^release-checklist], keep secrets and `.rhpack` archives gitignored, preserve LF endings (CRLF only for `*.cmd`; `-text` for `*.csv`)[^gitattributes], and keep `*.sh` and `*.command` files executable (`100755`)[^tests-doc]. Release builds remap local paths via `--remap-path-prefix`, and packaging stops if any staged file leaks build-machine paths[^package-mjs].

## Dependencies, licences, and recordings

- **Rust and JS dependencies:** `deny.toml` governs seven targets (x64 and ARM64 on Windows, macOS and Linux, plus `wasm32-unknown-unknown`), denying yanked crates, wildcards, `openssl-src`, unknown registries/git sources, and unapproved licences[^deny-toml]. Permitted licences are `0BSD`, `Apache-2.0` (with or without `LLVM-exception`), `BSD-2-Clause`, `BSD-3-Clause`, `BSL-1.0`, `ISC`, `MIT`, `Unicode-3.0`, `Unlicense`, and `Zlib`, with scoped exceptions for `option-ext` (`MPL-2.0`, unchanged) and `epaint_default_fonts` (`OFL-1.1`, `Ubuntu-font-1.0`)[^deny-toml].
- **Pull request dependency review (`services/tones` and build tools):** `.github/workflows/dependency-review.yml` additionally permits `MIT-0`, `MPL-2.0`, `PSF-2.0`, `Python-2.0`, and `Python-2.0.1` alongside the `deny.toml` licences for build tools and Python dependencies in `services/tones/uv.lock`[^dep-review-yml].
- **Full licence texts.** `node scripts/licences.mjs --check` checks all six desktop dependency trees, the installed Rust standard libraries, web packages (including `rolldown` and `vite`) and bundled typefaces. Resolve any missing texts before release. Each desktop archive includes notices for its own targets. The web app uses `apps/web/public/licences.txt`[^licences-script][^package-mjs]. Checking a target does not establish that a build has shipped or run on that system.
- **Recorded instruments:** packs are built from recipes in `crates/rh-pack/recipes` and never committed to Git. Only CC0, public domain, or CC BY 3.0/4.0 recordings directly from the original recordist are allowed (never NC, ND, SA, commercial libraries, or unverified "royalty-free" sources)[^contributing][^instrument-sums]. Every pack must match `instruments.json`, `assets/instruments/CREDITS.md` (including CC BY links and edit notices), and `assets/instruments/SHA256SUMS` validated by `node scripts/instrument-sums.mjs`[^instrument-sums] (see [Presets, Encyclopedia, and Derivations](../domains/presets-and-derivations.md)).

## Naming, trademarks, and security reporting

- **Original naming:** use original names for sounds, files, features, and hardware visuals — never third-party brands, artists, songs, or games, and never include third-party logos, artwork, melodies, lyrics, or tabs[^contributing][^release-checklist].
- **Non-affiliation:** keep explicit disclaimers separating Roadie from Band Industries tuners, Jamstik/Zivix, Rockstar Games/Take-Two, and Anthropic[^release-checklist].
- **Vulnerability disclosure:** report security issues privately through GitHub Security Advisories, never public issues; untrusted files, live-session frames, and AI outputs must never escape music making or leak keys[^security-md] (see [AI Sound Design and MCP Integration](../architecture/ai-and-mcp.md)).

## Release governance and immutability

- **Instrument releases first:** publish `.rhpack` files, `CREDITS.md`, and `SHA256SUMS` in a non-latest release (`instruments-N`, `--latest=false`) and commit `assets/instruments/SHA256SUMS`; pack updates require a new release number[^release-checklist][^instrument-sums].
- **Recording hold:** the manifest tool blocks the previous DRSKit v1.0 SFZ pin due to conflicting licence notices. The live and rock kits use credited FreePats MuldjordKit recordings[^instrument-sums].
- **Distribution checks:** run `node scripts/verify-instruments.mjs` with the complete library before packaging on each OS. Only the exact original `instruments-1` manifest can use the Pages transition. In a disposable checkout, `--stage-pages` verifies all 18 files and the original credit digest, stages their metadata and labels unavailable instruments as modelled before the WASM build. Keep those temporary edits out of Git[^verify-instruments].
- **Tagged app releases:** bump `[workspace.package].version` in `Cargo.toml`, sync `Cargo.lock`, and push tag `v<version>`. `.github/workflows/release.yml` checks tag/version parity, runs [Verification and CI Playbook](./verification-and-ci.md) (`test.yml`), builds clean uncached archives (requiring instrument packs) for Windows, macOS universal, and Linux, writes `SHA256SUMS`, signs build provenance via `actions/attest-build-provenance`, and creates a draft release[^release-yml].
- **Verification and immutability:** never upload locally built binaries (`scripts/package.mjs` is for local rehearsal only)[^release-checklist][^package-mjs]. Verify draft archives with `gh attestation verify <file> --repo matischneider082/Roadie` before publishing; never delete or replace published release assets — ship a newer release (and a security advisory if unsafe)[^release-checklist][^security-md]. The settings of the repository that have to stay as they are stand at the end of the checklist.
- **The website after a release:** the guide describes the code on `main`, and its pages are also the offline help in both apps. So no page says what an older version lacks. `site/download.json` lists what the published download does not have, and the website writes a line under each of those headings. With every release, link the three new files with their sizes in `docs/guide/get-roadie.md`, then set `version`, `lacks` and `table` in `site/download.json` by the code of the tag. Whatever the guide describes before the next release gets an entry as well. The build stops when the two name different versions, when an entry names a heading that is not there, or when a row of the table has no answer[^make-a-release][^site-build].
- **Independent releases.** The cloud documentation and its exact source and player redirects must come from the same successful `--cloud` build. They also hold the one address that `git clone` asks for, because that site names itself as the place of the source. Only the docs directory is public. Source links disclose their GitHub destinations when followed. All public player links and the two legacy cloud play routes must use the studio root at `https://getroadie.studio/`. Hold publication until that origin passes HTTPS, playback, saved-song and rollback checks. Keep older sites available for export only. Never use a Pages run to publish an authenticated studio[^release-checklist][^pages-yml].
- **Website and browser app hosting:** `.github/workflows/pages.yml` builds and publishes the site and browser app on pushes to `main` (and via manual `workflow_dispatch` after new instrument packs) without caches using only GitHub-owned actions; enforce HTTPS and isolate origin storage from untrusted projects[^pages-yml][^release-checklist]. GitHub Pages compresses every file it sends, recordings too, so `content-length` is less than what arrives. `apps/web/src/core/packs.ts` holds a pack to that length only when there is no `content-encoding`.

[^nothing-private]: Repository Privacy Scanner
[^deny-toml]: Cargo Deny Policy
[^dep-review-yml]: Dependency Review Workflow
[^licences-script]: Third-Party Licence Inventory Script
[^release-checklist]: Roadie Release Checklist
[^tests-doc]: Roadie Developer Tests Guide
[^make-a-release]: Make a Release
[^site-build]: Static Website Build and Validator
[^release-yml]: Release GitHub Actions Workflow
[^verify-instruments]: Instrument Distribution Checks
[^contributing]: Roadie Contributing Guide
[^security-md]: Roadie Security Policy
[^instrument-sums]: Instrument Pack Checksum Script
[^gitattributes]: Git Line-Ending and Binary Attributes
[^package-mjs]: Desktop Release Packaging Script
[^pages-yml]: GitHub Pages Publishing Workflow
