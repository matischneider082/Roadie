# The website

This folder builds the home page and documentation for [getroadie.cloud](https://getroadie.cloud/) from `docs/guide` and `docs/develop`. The Pages build includes the browser app under `play/`. The cloud site and the independent studio each have their own deployment. Browser songs, sounds and settings stay with their original address and browser profile.

## Two builds to check

Run these commands from the repository root after building the browser app. Use a disposable checkout and the [verified Pages recording set](../docs/develop/make-a-release.md#recorded-instruments) for a public rehearsal.

```sh
node site/build.mjs --play apps/web/dist --instruments assets/instruments
node site/build.mjs --cloud
```

The first command writes the combined website and player to `site/dist`. Pushing to `main` can publish that tree to GitHub Pages. The workflow has no deployment step for either custom domain.

The second command builds the documentation in `target/roadie-cloud/` and a private Caddy include beside it in `target/roadie-cloud.routes`. Only the directory belongs under the document root. The include lists the exact source links, the one address that `git clone` asks for, and the two player routes. Install both from the same successful build. An unsuccessful build removes the include. Never run the build against a live document root.

- All public Play links open `https://getroadie.studio/`. Only the old cloud paths `/play` and `/play/` redirect there, without a query or fragment. Never route playback to an account-named host. If the studio is unavailable, hold publication and preserve the original sites for export. Fixed source links still identify the project account once a visitor deliberately follows them to GitHub.
- The release check looks for the repository owner in the generated files and for email addresses or home folders in text assets. Check the rendered pages, search results and media as well. Keep the player and its required licence notices together on the player host.
- Before enabling a player redirect or restoring an older player, run the [saved-song compatibility checks](../docs/develop/release-checklist.md#the-website) against the exact destination build in a disposable profile. Block the change if it could overwrite an unreadable song.
- In staging, test both hostnames, the guide, the desktop download and the Play button. Check that an unknown source link returns 404. Verify the separate studio from a fresh browser and from an existing profile without clearing its data. A static build cannot provide sign-in, rooms or cloud copies. See [studio hosting](../services/studio/README.md) before changing its route.
- Switch only the reviewed Roadie site block after validating the complete server configuration. Keep the old release and its routes together for rollback. Restore that block and reload gracefully if navigation or neighbouring services regress.

## Preview locally

Run inside `site/`.

```
npm ci
npm run preview      builds it and shows it at http://127.0.0.1:5198/ (gear/ and design/ need npm run site in apps/web first)
npm run look -- some-folder      pictures of every page, on phone, laptop and wide screen, light and dark
```

## Write

- Write in `docs/guide` or `docs/develop`. A new page also goes into the list in the `README.md` of its folder, which is the table of contents. Its name there is its title. A new page of the guide also goes into `GUIDE` in `crates/rh-ai/src/roadie/guide.rs`, so that Roadie can answer from it.
- The pages describe the latest Roadie. What the published desktop app does not have goes into [`download.json`](#what-the-download-does-not-have), and a heading that gets another name or place into [`moved.json`](#what-has-moved).
- Use ordinary Markdown that reads well on GitHub: links to other `.md` files, pictures from `site/pictures`, and `> [!NOTE]`, `> [!TIP]` or `> [!WARNING]` for boxes. No HTML.
- Every picture needs a description that says what can be seen on it.
- Plain words, short sentences, sentence case, no exclamation marks. Only claims that are true today. What nobody has tried yet is said on the page where a reader needs it, and in the list "What has been tried" in `docs/guide/what-roadie-is.md`.
- A page about something that is not there yet can begin with a box that says `**Coming.**`. The contents then mark it. Take the box out when it is there.
- British spelling, and `→` for the way through menus: **Menu → Songs**.
- What the code knows better has to match it: the stations in `docs/guide/play-along.md`, the tools and resources in `docs/develop/sound-designer.md`, the numbers of songs, sounds and amps wherever a page tells them, the keys under **Shortcuts** in `docs/guide/play-and-change-sounds.md`, where every key stands that an app lists, the words in bold in `docs/develop/interface.md` and `docs/develop/look.md`, which have to be on the screen, and the colours in the second of them.
- In a narrow window the cells of a table stand below each other, each under the name of its column. So every column but the first needs a name that says something there.
- `- [ ]` becomes a box to tick. The ticks stay in the reader's browser, by the words of each task.
- A page with more than five headings gets a list of them in the contents. A command gets a button that copies it. A block drawn with lines such as `─►` keeps its lines and gets none.

`node site/build.mjs --play apps/web/dist` builds the combined site without the optional recordings. It checks all of this, and stops when a link, a heading, a picture or a file of the repository that is linked to does not exist. `--lenient` only warns about files and the browser app that are missing. `--out some-folder` builds into another folder, which is emptied first.

### What the download does not have

The same pages are the offline help inside the apps, so they never say what an older version lacks. `download.json` does. Under each page or heading in `lacks` the website shows one line:

| In `lacks` | The line on the website |
| --- | --- |
| `{}` | Not in the 0.1.0 download yet. The browser app has it. |
| `{ "part": "…" }` | The same about one part of what stands there |
| `{ "called": "…" }` | The name it has in the download |
| `{ "says": "…" }` | A sentence of its own, for everything else |

`part` and `says` are Markdown: names on buttons stand in bold there as well. `"browser": false` leaves the browser app out of the first two. What only the browser app has says so in its own text and gets no line. `table` answers each row of the table in `docs/guide/what-roadie-is.md` for the download. [Make a release](../docs/develop/make-a-release.md#after-it-is-published) says when to change all this.

### What has moved

Both apps, search engines and people keep addresses. When a heading gets another name or goes to another page, enter the old address and the new one in `moved.json`. `book.js` then goes on to the new place. Without scripts, the old page has a link to it at its foot, under "On other pages". Page names stay as they are.

## Scripts and tests

Every page can be read, and every link reached, without a script. What the scripts add:

| File in `assets` | What it does |
| --- | --- |
| `search.js` | The search on the pages of both books and at a wrong address |
| `book.js` | Shows the open page in the contents, copies commands, keeps ticks, and goes on to the new place of a heading that has moved |
| `picture.js` | Opens a picture over the page |
| `front.js` | Shows Play in the header while no other Play button is in sight |
| `neck.js` | The neck on the front page |

`npm run test:look -- website` in `apps/web` builds the website into a folder of its own and visits it on a phone, a tablet and a computer, with a finger, with the Tab key and without scripts. It opens every address in `moved.json`, and looks for every line about the download. It needs `npm ci` in `site/` once.

## Pictures

```
node site/tools/pictures.mjs              all of them
node site/tools/pictures.mjs tuner mix    only these
node site/tools/pictures.mjs --list       their names
```

Most are taken from the browser version, with a pretend guitar and a pretend language model. Two show what only the app has, `session` and `real-guitar`. People in them are made up, such as Ana and Ben. For these build the app first, with `cargo build --release -p roadie`, or say with `--app` where it is. No guitar, key, network or sound card is needed, and nobody is invited. The file says how each one is made. The drawings `session.svg` and `how-it-fits.svg` are written by hand. A drawing beside one with the same name and `-upright` gives way to that in a narrow window. In neither may a word end up under 15 px, which the test above measures.

In a narrow window the front page shows `play-phone.webp` and `pedalboard-phone.webp`: the scenes `play` and `pedalboard` in a window of 390 × 844 with a finger, at two dots for each pixel. The tool does not take these two yet.

`social.png` is what other websites show beside a link to this one. Build the site first, then `node site/tools/pictures.mjs social`.

## The neck on the front page

Neck, amp and colours follow [the look of the apps](../docs/develop/look.md). By day the pages below are ivory paper with slate ink. The colours come from [the design system](../docs/develop/design-system.md), so a change to the look changes them here too. The pages `gear/` and `design/` are drawn by `npm run site` in `apps/web`, and pictures of the instruments by `node site/tools/gear.mjs`.

The neck plays six open strings that the app rendered. After a change to those sounds: `node site/tools/sounds.mjs`.

## Typeface

The website and player share the five full Barlow faces in `site/assets/fonts`. They are WOFF2 copies of the desktop fonts in `assets/fonts`, compressed with FontTools without subsetting. See `assets/fonts/OFL.txt` for the SIL Open Font License.
