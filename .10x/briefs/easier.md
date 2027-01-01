# Brief for Antigravity: what would make Roadie easier than Logic Pro and Pro Tools?

You are working in the Roadie repository (`matischneider082/Roadie`). Roadie is a free, open-source music workstation: a shared Rust core in `crates/`, a desktop app in egui (`apps/native`) and a React and WebAssembly browser app (`apps/web`).

The goal is for Roadie to be easier than Logic Pro and Pro Tools for writing and arranging a whole song. Roadie records notes, not audio, and that will stay so.

[Pull request 38](https://github.com/matischneider082/Roadie/pull/38) adds the first version of that: selecting several blocks, copy and paste, sections such as verse and chorus, and separate track files. It works, but nobody outside the team has used it. I want you to use it as a new player would and tell me where it is still hard.

## The question

Can a person who has never used a workstation get from a first visit to a finished song with verses and choruses, without help? Where do they stop, and what should be simplified before this is merged?

## Scope

- Test the browser app. The desktop app has the same tools and nearly the same screens.
- Do not propose recording audio.
- Do Part 1 before you read the guide or anything in `.10x/`, so that you see it with fresh eyes.

## Working rules

- Start from the branch `claude/lucid-fermi-zl12fp` and work on a new branch called `antigravity/easier-review`.
- This is a design review. Your only change to the repository is one new folder, `.10x/reviews/easier/`. That includes `knowledge/`: `AGENTS.md` tells you to correct outdated concepts, but for this task list them in your review instead.
- Read `AGENTS.md` first. Read `docs/develop/interface.md` and `docs/develop/look.md` after Part 1.
- `AGENTS.md` says not to commit or push unless asked. I am asking you to commit that one folder and push that branch. Do not open a pull request, merge anything or comment on GitHub. If you cannot push, give me the files directly instead.
- The repository is public. Before you commit, check that git uses a GitHub no-reply address (`CONTRIBUTING.md`, Keep private things private). If it does not, stop and tell me.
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

## Part 1: use it

Do each task in Chrome or Edge at 1180 × 720, then repeat tasks 2 to 6 at 390 × 844 with touch. For each one, note the number of taps, every moment you hesitated, any word you did not understand, and anything that surprised you. Work from what a new player can see. If you cannot find a way, record what you tried and where you stopped.

1. From a first visit, find a sound you like and record eight bars. Add a drummer.
2. Go to `Create` and make a full song. Then repeat the chorus once more before the ending.
3. Undo that, and check that you believe the song is as it was.
4. Go back to your own eight bars. Turn them into a song with an intro, two verses, two choruses and an ending, and name the sections.
5. Move three blocks on different tracks one bar later, together.
6. Copy one block to another place where something is already there. Did you know beforehand what would happen?
7. Give somebody only the bass of your song as an audio file.

## Part 2: judge these choices

They were made without watching a player. Say for each whether you would keep it, and why.

- Pasting a section moves the rest of the song later. Pasting blocks replaces what is there. The button says which.
- `Split at playhead`, `Tidy timing`, `Transpose` and `Mute` are behind `More`.
- A section is a name and a first bar. It lasts until the next one, and `Section ends here` stops it earlier.
- The names of the sections are a row of words that does not line up with the bars below.
- Several blocks are selected with a `Select` switch, not by holding a finger on one.
- Muted and empty tracks get no file.

## Part 3: make room for it

- **Sounds:** one reading of the code counted about 19 ways to change a sound in the desktop app. Check how many the browser app has. Which would you merge or remove?
- **Words:** the same reverb control is called `Space` on the sliders and in Mix, and `Reverb` on the pedalboard. Find other cases like this and pick one word for each.
- **Mix:** a strip has a fader, pan, `Space`, `Mute` and `Solo`. Should any of it be hidden until asked for?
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
   - **Verdict:** whether to merge it as it is, and the three changes that would do most to make it easier, in order.
   - **What I tried:** a table with the task, screen size, taps, whether it worked, and where it was hard.
   - **The choices:** your answers to Part 2.
   - **Simplify first:** your answers to Part 3, and who might miss what you would remove.
   - **What the core must provide:** the states and numbers your screens need.
   - **Open questions:** what you could not settle without watching real people try it.
   - **Mistakes:** anything wrong or missing in this brief or in the repository's own documents, including if this is the wrong question.
2. **`mockup.html`**, only if one of your three changes needs a picture to be understood: one self-contained page with no outside requests, at 1180 × 720 and 390 × 844, in the app's normal dark colours from `apps/web/src/ui/tokens.css` and system fonts. The app has no light theme.
3. **Up to eight screenshots** of the app, only where a picture shows a problem better than a sentence. Use made-up song names.

Say what you saw yourself, what you read in the code and what you are guessing. Do not describe your own walkthrough as user research. If something would not start or you could not finish a task, say so and carry on with the rest.
