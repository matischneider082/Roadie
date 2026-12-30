# Brief for Antigravity: what would make Roadie easier than Logic Pro and Pro Tools?

You are working in the Roadie repository (`matischneider082/Roadie`). Roadie is a free, open-source music workstation: a shared Rust core in `crates/`, a desktop app in egui (`apps/native`) and a React and WebAssembly browser app (`apps/web`).

The goal is for Roadie to be easier than Logic Pro and Pro Tools for writing and arranging a whole song. One thing is decided: Roadie stays a notes-only workstation and will not record voices or guitars as audio. Nothing else is approved yet. I want you to use the browser app as a new player would, report where it is hard, and propose how arranging a song should feel.

## The question

How does a person who has never used a workstation get from one good loop to a finished song with verses and choruses, with the fewest decisions? And what in today's app should be simplified or removed first, so that adding new tools does not make it harder?

The first version is expected to cover four things that Roadie cannot do today:

1. Select several blocks at once.
2. Copy and paste them.
3. Mark the verse, the chorus and other parts of a song.
4. Export each track as its own audio file.

## Scope

- Test and design for the browser app first. Where the desktop app would have to differ, say so in a sentence.
- Do not propose recording audio. Do not design the engine or the file format, but do say what your screens need from them.
- Another design is being drafted at the same time. I have not described it here, because I want your independent view.

## Working rules

- Work from the latest `main` (these facts were checked at `1e42e88`) on a new branch called `antigravity/easier-review`.
- This is a design review. Your only change to the repository is one new folder, `.10x/reviews/easier/`. That includes `knowledge/`: `AGENTS.md` tells you to correct outdated concepts, but for this task list them in your review instead.
- Read `AGENTS.md` first, then `PRODUCT.md`, `docs/develop/interface.md` and `docs/develop/look.md`.
- `AGENTS.md` says not to commit or push unless asked. I am asking you to commit that one folder and push that branch. Do not open a pull request, merge anything or comment on GitHub. If you cannot push, give me the files directly instead.
- The repository is public. Before you commit, check that git uses a GitHub no-reply address (`docs/develop/release-checklist.md`, step 1). If it does not, stop and tell me.
- Commit only Markdown, HTML, and PNG or WebP pictures under 1 MB with their metadata removed. Do not commit exported songs, audio or video. Do not start a file name with `draft-`, `tmp-`, `temp-` or `scratch-`.
- Leave out personal names, email addresses, keys and home-folder paths. Run `node .github/scripts/nothing-private.mjs` before you commit. It searches every file for the name set in git, so a name such as "Antigravity" also matches old files. Only your own folder has to be clean. Do not edit the others.

## Start the browser app

You need Node.js 22 or newer and Rust.

```
cd apps/web
npm ci
npm run dev
```

The first start builds the Rust core, then prints the address, normally `http://localhost:5199`. You can play with the on-screen keys. Adding `?guitar=jamstik` to the address simulates a MIDI guitar: type `guitar.strum([0, 2, 0, 0, 0, 2])` in the browser's console. The recorded instruments are not in the repository, so simpler built-in sounds stand in for them. Do not judge the sound quality.

For a true first visit, open a new private window. Songs and settings are kept in the browser between visits.

## Part 1: use it as it is

Do each task in Chrome or Edge at 1180 × 720, then repeat tasks 1, 3, 6 and 7 at 390 × 844. For each one, note the number of taps, every moment you hesitated, and any word you did not understand. Work from what a new player can see. Look at the code or the guide only after you have finished or given up. Some tasks may have no direct way. If so, record what you tried, any workaround, and where you stopped.

1. From a first visit, find a sound you like and record eight bars.
2. Fix one wrong note in bar five.
3. Add a drummer and a bass part.
4. Make the bass louder in the last four bars only.
5. Change the sound of one track. List every way you can find to do it.
6. Move two blocks together to a later bar.
7. Repeat eight bars of the whole song, on every track, straight after themselves.
8. Export the song, then try to get the bass on its own as an audio file.

## Part 2: design arranging a song

Describe the whole path from one eight-bar loop to a song with an intro, two verses, two choruses and an ending. Cover each of these, including what the player sees when it goes wrong:

- **Choosing several blocks** by touch, by mouse and by keyboard. Today one finger scrolls the timeline, holding a block moves it, and tapping a chosen block opens the note editor. Say what happens to each of those.
- **Copying and pasting.** Where does the copy land, and how does the player know before it happens? What if something is already there?
- **Song parts.** How does somebody mark a chorus, name it, move it and remove it? What should tapping a part do? `Create` already writes songs whose blocks are named Intro, Verse, Chorus and Ending.
- **Repeating a chorus** across every track. Aim for as few taps as you can and count them.
- **Undo.** What counts as one step?
- **Separate track files.** Where is the button, what is it called, what does the player get on a computer and on a phone, and what do they see while it works?
- **A phone.** Which of these belong on a phone, and which do not?

## Part 3: make room for it

- **Sounds:** one reading of the code counted about 19 ways to change a sound in the desktop app. Check how many the browser app has. Which would you merge or remove?
- **Words:** the same reverb control is called `Space` on the sliders and in Mix, and `Reverb` on the pedalboard. Find other cases like this and pick one word for each.
- **Mix:** a strip has a fader, pan, `Space`, `Mute` and `Solo`. Is anything here in the way of arranging, and should any of it be hidden until asked for?
- **Panels:** [issue 14](https://github.com/matischneider082/Roadie/issues/14) says the dividing lines are confusing. It asks for "more of the format of VS Code", with clear navigation, a central work area, and panels that can be resized and collapsed. Propose one layout for wide screens and one for phones.

## Rules any proposal has to follow

- Touch targets are at least 48 px, and nothing may depend on hover, right-click or double-click.
- Meet WCAG 2.2 AA, with keyboard access and visible focus.
- Use plain British English and sentence case. Reuse Roadie's words from `docs/develop/interface.md` where they work.
- Play, Arrange and Mix exist in both apps and are built separately, in React and in egui. Prefer simple shapes to clever ones.
- Keep what already works: Capture, the few main views (`Create`, `Play`, `Arrange`, `Mix`), playing without setting anything up, and editing notes after recording.
- Do not copy the look of Logic Pro, Pro Tools or any other product. Borrowing the way panels are organised, as issue 14 asks, is fine.

## What to hand back

In `.10x/reviews/easier/`:

1. **`review.md`**, about 2,500 words at most, with these headings:
   - **Verdict:** the three changes that would do most to make Roadie easier, in order.
   - **What I tried:** a table with the task, screen size, taps, whether it worked, and where it was hard.
   - **Arranging a song:** the path from Part 2, step by step, with taps counted and the exact words on screen.
   - **Simplify first:** your answers to Part 3, and who might miss what you would remove.
   - **What the core must provide:** the states and numbers your screens need.
   - **Open questions:** what you could not settle without watching real people try it.
   - **Mistakes:** anything wrong or missing in this brief or in the repository's own documents, including if this is the wrong question.
2. **`mockup.html`**, one self-contained page with no outside requests. It shows choosing several blocks, copying a chorus and marking a part, at 1180 × 720 and 390 × 844. Use the app's normal dark colours from `apps/web/src/ui/tokens.css` and system fonts. The app has no light theme, so do not make one. Clicking through the steps is enough. It does not have to play anything.
3. **Up to eight screenshots** of today's app, only where a picture shows a problem better than a sentence. Use made-up song names.

Say what you saw yourself, what you read in the code and what you are guessing. Do not describe your own walkthrough as user research. If something would not start or you could not finish a task, say so and carry on with the rest.
