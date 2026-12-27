# The website

This folder makes [getroadie.cloud](https://getroadie.cloud/): the front page, the user guide from `docs/guide`, the developer pages from `docs/develop`, and the browser app under `play/`. Players open the app at [getroadie.studio](https://getroadie.studio/), a server that passes on what is under `play/`, so that the app shares its storage in the browser with no other page. The result is plain HTML and CSS with two small scripts, and one more on the page about the design system. It loads nothing from anywhere else, and works without the scripts too.

```
npm ci
npm run preview      builds it and shows it at http://127.0.0.1:5198/ (gear/ and design/ need npm run site in apps/web first)
npm run look -- some-folder      pictures of every page, on phone, laptop and wide screen, light and dark
```

## Write

- Write in `docs/guide` or `docs/develop`. A new page also goes into the list in the `README.md` of its folder, which is the table of contents.
- Use ordinary Markdown that reads well on GitHub: links to other `.md` files, pictures from `site/pictures`, and `> [!NOTE]`, `> [!TIP]` or `> [!WARNING]` for boxes. No HTML.
- Every picture needs a description that says what can be seen on it.
- Plain words, short sentences, sentence case, no exclamation marks. Only claims that are true today. What nobody has tried yet is said on the page where a reader needs it, and in the list "What has been tried" in `docs/guide/what-roadie-is.md`.
- A page about something that is not there yet can begin with a box that says `**Coming.**`. The contents then mark it. Take the box out when it is there.
- The table of stations in `docs/guide/play-along.md` has to match `stations.json`. The build compares them.

`node site/build.mjs --play apps/web/dist` builds what is published. It stops when a link, a heading, a picture or a file of the repository that is linked to does not exist. `--lenient` only warns about files and the browser app that are missing.

## Pictures

```
node site/tools/pictures.mjs              all of them
node site/tools/pictures.mjs tuner mix    only these
node site/tools/pictures.mjs --list       their names
```

Most are taken from the browser version, with a pretend guitar and a pretend language model. Two show what only the app has, `session` and `real-guitar`. People in them are made up, such as Ana and Ben. For these build the app first, with `cargo build --release -p roadie`, or say with `--app` where it is. No guitar, key, network or sound card is needed, and nobody is invited. The file says how each one is made. The drawings `session.svg` and `how-it-fits.svg` are written by hand.

`social.png` is what other websites show beside a link to this one. Build the site first, then `node site/tools/pictures.mjs social`.

## The neck on the front page

Neck, amp and colours follow [the look of the apps](../docs/develop/look.md). By day the pages below are ivory paper with slate ink. The colours come from [the design system](../docs/develop/design-system.md), so a change to the look changes them here too. The pages `gear/` and `design/` are drawn by `npm run site` in `apps/web`, and pictures of the instruments by `node site/tools/gear.mjs`.

The neck plays six open strings that the app rendered. After a change to those sounds: `node site/tools/sounds.mjs`.

## Typeface

`assets/fonts` has the letters of Barlow that are needed for Western languages, as WOFF2, made from `assets/fonts` in the top folder. Licence: SIL Open Font License, see `OFL.txt` there.
