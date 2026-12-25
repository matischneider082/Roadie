# Licences and recordings

The code is under the [PolyForm Noncommercial License 1.0.0](../../LICENSE). Everybody may use, change and pass it on for purposes that are not commercial, with the licence and its "Required Notice". An additional permission at its top lets everybody sell the music they make with Roadie. By sending in a change you agree that it is passed on under the same licence.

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

Before you use a set of recordings:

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
