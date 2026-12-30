# Brief for GPT-6.3 Astra: how should Roadie hold and play recorded audio?

You are working in the Roadie repository (`matischneider082/Roadie`). Roadie is a free, open-source music workstation: a shared Rust core in `crates/`, a desktop app in egui (`apps/native`) and a React and WebAssembly browser app (`apps/web`).

The goal is for Roadie to rival Logic Pro and Pro Tools while being easier to use. Nothing has been designed or approved yet. I want your independent, sceptical judgement on the audio core before a direction is chosen.

## The question

Roadie records notes, not audio. A song cannot hold a recorded voice or guitar. What is the smallest sound design that lets someone record a voice or guitar, hear it back in time and mix it with their note tracks, without having to be torn out when takes, automation and buses follow?

Also say whether that is the right first step. If you think something else should come first, argue for it.

## Scope

- Cover the desktop app and the browser app. Say where they must differ.
- Include WAV export. For live sessions, only say what guests should hear when the host's song contains a recording. Do not design a way to send it to them.
- For costs, assume a four-minute song at 48 kHz with eight mono recordings, two stereo recordings and six note tracks. You may estimate for phones if you mark it as an estimate.
- Antigravity is working separately on screens and wording. Do not design screens. Do say what a screen would need to be told, such as input level, delay or a missing recording.

## Working rules

- Work from the latest `main` (these facts were checked at `1e42e88`) on a new branch called `codex/audio-core-review`.
- This is a design review. Your only change to the repository is one new file, `.10x/reviews/audio-core.md`. That includes `knowledge/`: `AGENTS.md` tells you to correct outdated concepts, but for this task list them in your review instead.
- You may build a throwaway prototype outside the repository to measure something. Give the command and the numbers, and do not commit it.
- Read `AGENTS.md` first, then `knowledge/architecture/crate-graph.md` and `knowledge/architecture/audio-and-midi.md`. Where a document and the code disagree, trust the code.
- `AGENTS.md` says not to commit or push unless asked. I am asking you to commit that one file and push that branch. Do not open a pull request, merge anything or comment on GitHub. If you cannot push, give me the whole file as text instead.
- The repository is public. Before you commit, check that git uses a GitHub no-reply address (`docs/develop/release-checklist.md`, step 1). If it does not, stop and tell me.
- Leave personal names, email addresses, keys and home-folder paths out of the file. Run `node .github/scripts/nothing-private.mjs` before you commit. It searches every file for the name set in git, so a name such as "Codex" also matches old files. Only your own file has to be clean. Do not edit the others.

## Facts already checked in the code

Recheck any that your argument depends on.

**The song file**
- A `Region` holds only notes, and regions on one track may not overlap (`crates/rh-model/src/project.rs`). Loading a song shortens any that do (`crates/rh-session/src/repair.rs:183`).
- Positions are in ticks and a song has one tempo, so audio measured in seconds needs a rule for tempo changes.
- `PROJECT_VERSION` is 1. Newer versions are refused with a clear message (`crates/rh-session/src/files.rs`, `read_project`), and there is no upgrade step for older ones. Fields that a build does not know are ignored on opening, so they are gone after its next save.
- A song is one JSON file. Files over 50 MB are refused on opening.

**Places where a new field would be missed without a compiler error**
- `shoot` in `crates/rh-session/src/history.rs` compares only a track's name, mix, patch and regions. A change to any new track field would look like no change.
- `track_difference` and `sounds_same` in `crates/rh-session/src/compile.rs` skip regions that have no notes and compare a fixed list of fields. An audio region would never reach the engine.

**The engine**
- `Engine::apply`, `midi` and `process` must never allocate, free, lock or panic. `crates/rh-engine/tests/realtime.rs` and `apps/native/tests/real_time.rs` test this.
- All tracks add up into one stereo bus with one shared reverb, then the main fader, the click and a limiter (`crates/rh-engine/src/mixer.rs`).
- Effects live inside each track's sound, not in separate inserts. Their order is fixed, except that echo and room can come before or after the amp (`crates/rh-dsp/src/track_sound.rs`).
- `MAX_TRACKS` is 16. It fixes the size of a status array, and one processor core renders every track. A test comment in `mixer.rs` says sixteen tracks with every pedal on are more than one processor can do.
- Recorded instruments are already loaded by id and shared, away from the audio thread (`crates/rh-dsp/src/samples.rs`).

**Input**
- `Engine::process_with_input` already accepts stereo. The desktop app sends it the same mono signal twice (`apps/native/src/host/bridge.rs`).
- The desktop app picks the loudest channel of the input by itself and can change its mind while someone plays (`Mix::pick` in `apps/native/src/host/ear/mod.rs`).
- `apps/native/src/host/feed.rs` passes the sound straight on when input and output are one device. With two devices it stretches the signal slightly to follow the clocks, and it fades over gaps.
- In the browser, the engine's audio worklet has no input (`apps/web/src/core/audio.ts:245`), and each WebAssembly instance has its own private memory.
- The WAV and MP3 decoder in `crates/rh-practice-audio` is limited to mono, 24 kHz and 7 minutes. It was made for practice.

**Reported by an earlier reading, not rechecked**
- The stress example averaged about 237% of one core in a cloud container, with 16 full pedalboards and 7 guests.
- Several engine functions decide whether a song has any music by looking only at notes, so a recording could be cut off in an export.
- In the browser, preparing and freeing engine changes happens on the audio thread itself.

## Questions, in order of importance

1. **First step.** Is recorded audio the right first step towards the goal? What would you do instead, and why?
2. **The song file.** How should a recording appear in a song: a new kind of region, a new kind of track, or something else? Cover trimming without losing audio, looping, fades, tempo changes, the version number, and what an older Roadie should do with a newer song.
3. **Takes.** Regions may not overlap today. Which choice made now would let several takes and picking the best parts be added later without another file change?
4. **Where recordings live.** Cover desktop, browser, copying a song to somebody else, undo (up to 300 steps), crash recovery, and when it is safe to delete a recording.
5. **Playback.** Load whole recordings into memory or read ahead from disk? Give the memory and processor cost of the song described under Scope on a laptop, in a browser and on a phone.
6. **Recording in time.** Where should the untouched signal be taken from? How do you line it up with what the player heard, deal with two devices whose clocks differ, and keep a take when the app crashes halfway through?
7. **Mixing next.** In what order should automation, a shared bus or send, and effects on an audio track arrive? What must be separated from today's track sound first?
8. **Scale.** What stops Roadie at 16 tracks, and what would you measure before raising it? `cargo run --release -p rh-engine --example stress -- 1` runs the existing load test on one minute of simulated music. Expect it to take several minutes.
9. **Third-party plug-ins.** Should the desktop app ever host them? Say yes, no or later, with the current licence of anything you would depend on. `deny.toml` lists the licences Roadie accepts. Strong copyleft such as the GPL is not among them.

## What to hand back

One file, `.10x/reviews/audio-core.md`, of about 2,500 words at most, with these headings:

1. **Verdict:** your answer to the main question in five sentences or fewer.
2. **Decisions:** a table for questions 2 to 6 with the decision, your choice, the best alternative, why it lost, and how costly it is to change later.
3. **First slice:** the smallest version a player could use, what it leaves out, and the tests that would prove it works.
4. **What comes next:** your answers to questions 7, 8 and 9.
5. **Biggest risks:** up to five, each with the cheapest experiment that would show you are wrong.
6. **Do not build:** features of Logic Pro or Pro Tools that Roadie should refuse, and why.
7. **What the screens need to know:** the states and numbers the core must report.
8. **Mistakes:** anything wrong or missing in this brief or in the repository's own documents, including if this is the wrong question.

Give a file and line for the claims about the code that your decisions rest on, and a link for each outside claim. Mark every statement you did not check. Choose one answer where you can, instead of listing options. If you cannot finish a question, say what is missing.
