# Brief for GPT-6.3 Astra: try to break the new arranging tools

You are working in the Roadie repository (`matischneider082/Roadie`), a free, open-source music workstation: a shared Rust core in `crates/`, a desktop app in egui (`apps/native`) and a React and WebAssembly browser app (`apps/web`). Roadie records notes, not audio, and that will stay so.

[Pull request 38](https://github.com/matischneider082/Roadie/pull/38) lets players select several blocks, copy and paste them, work with whole sections such as a chorus, and export each track as its own file. It has been tested and reviewed, but only by the team that built it. I want an independent, sceptical second opinion before it is merged.

## The question

Can a player lose music, or get wrong music, with these tools? And will the design hold when Roadie later gets changes of volume over time, tempo changes and shared effects?

## Working rules

- Start from the branch `claude/lucid-fermi-zl12fp` and work on a new branch called `codex/arrange-challenge`.
- This is a review. Do not fix anything. You may write throwaway tests outside the repository.
- Read `AGENTS.md` first. It says not to commit or push unless asked. I am asking you to commit one new file, `.10x/reviews/challenge.md`, and push that branch. Do not open a pull request, merge anything or comment on GitHub. If you cannot push, give me the whole file as text directly instead.
- Change nothing else in the repository, `knowledge/` included. List what is wrong there in your review.
- The repository is public. Before you commit, check that git uses a GitHub no-reply address (`CONTRIBUTING.md`, Keep private things private). If it does not, stop and tell me.
- Leave out personal names, email addresses, keys and home-folder paths. Run `node .github/scripts/nothing-private.mjs` before you commit. It searches every file for the name set in git, so a name such as "Codex" also matches old files. Only your own file has to be clean.

## Read first

- `.10x/specs/2026-12-30-arrange-a-song-design.md` for what it should do, and the two records in `.10x/adrs/` for why.
- `crates/rh-session/src/chosen.rs`, `sections.rs` and `regions.rs` for the edits, `track_files.rs` and `crates/rh-engine/src/offline.rs` for the export.
- `.10x/reviews/` for what was found already. Do not report it again unless the fix is wrong.

## What to look at, in order of importance

1. **Lost or changed notes.** Look for songs in which copying, pasting, duplicating, moving, cutting or deleting loses, doubles or shifts a note without telling the player. Loops, bends, notes held over a section's edge, chords played slightly early, Tidy timing with swing, and time signatures such as 7/8 are the hard cases. `crates/rh-session/tests/random.rs` and `crates/rh-session/tests/sections.rs` are good starting points.
2. **Undo.** Is there a command after which Undo does not give back exactly the same song?
3. **Separate tracks.** Is there a song whose track files do not add up to the mix, although the limiter has nothing to do?
4. **Limits.** Can a small song file, or a guest in a live session, still make the app slow, use up its memory or stop?
5. **The song file.** It stays at version 1, so an older Roadie opens a song with sections and drops their names when it saves. The alternative was version 2, which older builds refuse. Which would you choose, and why?
6. **What comes next.** What in this design would have to be torn out for changes of volume over time, tempo changes or shared effects?

## What to hand back

One file, `.10x/reviews/challenge.md`, of about 1,500 words at most:

1. **Verdict:** merge, merge after fixes, or do not merge, in three sentences or fewer.
2. **Faults:** each with the steps or a test that shows it, what happens, what should happen, and how bad it is. Worst first. Leave out matters of style.
3. **Decisions you would change:** what, why, and what it costs to change later.
4. **What held up:** what you tried to break and could not.
5. **Not checked.**

Report a fault only if you have shown it. Put suspicions under "Not checked".
