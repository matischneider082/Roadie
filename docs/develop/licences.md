# Licences and recordings

Roadie's code is under the [MIT License](../../LICENSE), which allows commercial use. Include the copyright and permission notices in all copies or substantial portions of the software. Your own [contributions](../../CONTRIBUTING.md#licence) use the same licence. Third-party software, fonts and recordings keep [their own licences](../../THIRD_PARTY.md).

This page is practical advice, not legal advice.

## Which recordings can be used

An app that contains recordings passes them on to everybody who gets the app. Many licences allow using a recording in a piece of music, but not that. "Free" and "royalty-free" say nothing about it.

| Licence | Can it go into a pack |
|---|---|
| Public domain, CC0 | Yes. We name the author all the same |
| CC BY 3.0 or 4.0 | Yes, with the credit it asks for |
| CC BY-SA | Not at the moment. Whatever is made from the recordings would have to carry the same licence, and it is not clear how far that reaches |
| Any licence with NC, "non-commercial" | No. Musicians may sell what they make with Roadie |
| Any licence with ND, "no derivatives" | No. Cutting, looping and levelling are changes |
| "Royalty-free", "free for your music" | No, unless it also says that the recordings may be passed on by themselves or in software |
| No licence at all | No. Ask the author, and keep the answer |

**Live drum kit source.** The live and rock kits use the [FreePats stereo version of MuldjordKit](https://github.com/freepats/muldjordkit/blob/719fe72bc6693b94f1229674e202881145ab44ed/README.txt). Keep the DrumGizmo credit with both kits.

**Excluded source.** The [pinned SFZ port](https://github.com/sfzinstruments/DrumGizmo.DRSKit/blob/b01448990a31f722542f1812e56159a97a6a2a82/README.md) names DRSKit v1.0 and CC BY 4.0. In the [original archive](https://drumgizmo.org/kits/DRSKit/DRSKit.zip), `DRSKit/README.TXT` names CC BY-NC 3.0. The [current kit page](https://www.drumgizmo.org/wiki/doku.php?id=kits:drskit) lists CC BY 4.0. The [v2.1 archive](https://drumgizmo.org/kits/DRSKit/DRSKit2_1.zip) describes a rebuild from raw recordings in `DRSKit/README.md`.

`instrument-sums.mjs` rejects the affected pin. Obtain evidence covering the v1 recordings before removing the check, if you ever reintroduce them. Check microphone routing, dynamics and credits again.

Before using a set of recordings, follow these steps.

1. Read the licence where the **recordings** are published. The licence of a repository is sometimes only for its code.
2. Look for where they came from. A free library that was made from a commercial one is not free.
3. Write the author, licence, address and the exact credit into the recipe.
4. Name the exact commit or the SHA-256 of the files, so that it stays clear what was used.

## Credits

`rh-pack list` writes `assets/instruments/CREDITS.md` from the recipes, and the app shows the same list under "About the sounds". Whoever passes the packs on has to pass the credits on.

A changed recording has to say so. The recipes do that with the word "edited".

## Songs, games and products

- **Names** may be used to say what something is for: "sounds that suit this song", "works with this guitar". They do not go into names of sounds, into the icon or the picture for links, or where they would suggest that somebody approved of Roadie.
- **Melodies, lyrics, tabs and recordings** of others are not included, not even short ones.
- **Our own name** is also that of the Roadie tuners by Band Industries. We are not connected with them, and say so in the README, in the guide and on every page of the website. Do not add anything that would mix the two up.
- **Sounds** follow a kind of instrument. Do not rebuild one recording or sample it.
- **Amps and pedals** are drawn in our own shapes, without the names and looks of real products.

## Packages

Every Rust package has to have a licence on the list in [`deny.toml`](../../deny.toml). A check on GitHub stops anything else, so that a person reads it first. [`THIRD_PARTY.md`](../../THIRD_PARTY.md) says what others made.
