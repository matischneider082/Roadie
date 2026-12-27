# What others made

The licence in [`LICENSE`](LICENSE) covers the code in this repository. These parts have their own.

| What | Where | Licence |
|---|---|---|
| Barlow and Barlow Semi Condensed typefaces, by The Barlow Project Authors | `assets/fonts`, `site/assets/fonts` | SIL Open Font License 1.1, see [`assets/fonts/OFL.txt`](assets/fonts/OFL.txt) |
| Hack typeface, by the Source Foundry Authors, with parts of Bitstream Vera | in the desktop app, through the package `epaint_default_fonts` | MIT, and the Bitstream Vera licence |
| Noto Emoji typeface, by Google | the same | SIL Open Font License 1.1 |
| Ubuntu Light typeface, by Canonical | the same | Ubuntu Font Licence 1.0 |
| Symbols of the emoji icon font, by John Slegers | the same | MIT |
| Recordings of real instruments | not in the repository; made into packs by `crates/rh-pack` from the recipes there | Public domain or Creative Commons Attribution, one by one in `assets/instruments/CREDITS.md`. Whoever passes the packs on must pass the credits on too. |
| Rust and JavaScript packages, and Rust's own library | fetched when building, exact versions in `Cargo.lock`, `apps/web/package-lock.json` and `site/package-lock.json` | Permissive (MIT, Apache 2.0, BSD, Boost, ISC, Zlib, Unicode, Unlicense, Python), and MPL-2.0 components used unchanged: `option-ext`, `lightningcss`, and alphaTab |
| [alphaTab 1.9.0](https://github.com/CoderLine/alphaTab) (unchanged; [source for this release](https://github.com/CoderLine/alphaTab/tree/v1.9.0)) | Local score import in browser | MPL-2.0; Roadie’s own code remains MIT |
| [PDF.js](https://github.com/mozilla/pdf.js) | Local PDF page rendering in browser | Apache-2.0 |

## The full texts

Every download has them in the folder `licences`, and the browser app has them in `licences.txt` beside its page: every
package with its version, licence, source code and the text of its licence, and the same for the typefaces.

`node scripts/licences.mjs --check` makes that list from the packages themselves and says when a text is missing. It runs
for every change. Which licences may come in at all is in [`deny.toml`](deny.toml).

## Names

Claude is a trademark of Anthropic. Jamstik is a trademark of its maker. Grand Theft Auto and the names of its
radio stations belong to Rockstar Games and Take-Two Interactive. Names of songs and artists belong to their owners. They
are named here only to say what this program works with. It is not made, supported or approved by any of them, and it
contains no music, recordings or artwork from the game.
