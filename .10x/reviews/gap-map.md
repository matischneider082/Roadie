# Roadie against Logic Pro and Pro Tools: an honest gap map

**Summary.** Roadie is a strong note recorder with an unusually good guitar rig. It is not yet a rival to either product, mainly because it cannot record a voice or a guitar as audio. I recommend closing that gap first, with one deliberately small feature: record one microphone or guitar, hear it back, cut it, save it and export it.

> **Decided on 2026-12-30: direction B.** Roadie stays notes only, starting with choosing several blocks, copy and paste, marks for verse and chorus, and separate track files. The recommendation below was for direction A and is kept as it was written. The rows about recorded audio (R1 and R3 to R10, E3, E6) are out of scope unless that changes.
>
> **Correction:** pull request 36 is less in the way than section 3 says. A trial merge conflicts only in four `knowledge/` files. In `action.rs` it adds one field to a type for song suggestions.

**How to read this**
- This is discovery only, checked against `1e42e88`. No feature was tried on real hardware and no code was changed. The browser app was started once, and an existing load test was run once in a small cloud container.
- Code facts come from four readers and a checker. I re-read the main files behind the recommendation and repeated the main searches myself.
- **[unverified]** marks a claim nobody confirmed. **[judgement]** marks an opinion.
- How often a home musician needs something is judgement throughout. No survey ranking feature use was found.
- Prices and versions were checked on 30 December 2026.

---

## 1. What Roadie does that Logic Pro and Pro Tools do not

**Confirmed on both sides**

| Roadie | Logic Pro | Pro Tools |
|---|---|---|
| Free, MIT-licensed, no account | $199.99 once, or a subscription | The free tier stops at 8 audio tracks. Artist is $99 a year at the regular price. Both need an iLok account |
| Runs in a browser, on Windows, macOS and Linux | Mac and iPad only | Mac and Windows only |
| A host sends a link. Guests play from a browser with no install or account, and their notes are recorded onto their own tracks | No live co-working found in its guide | Shared cloud projects, but free users cannot invite anyone |

**Confirmed for Roadie, not searched for in the other two**
- It remembers which string and fret each note came from, so guitar parts stay guitar parts.
- 27 tools that any AI app can use on the desktop (`crates/rh-ai/src/tools`). Logic's own assistant needs a subscription and sends requests to Google.
- `Create` writes editable tracks from a description, on the device, with no AI model.
- Finding a sound by song title, playing along to a song with scoring, and matching a sound from a short sample.
- A phone as a stage controller through a plain browser link.

**Not unique, so do not claim them**
- Capturing something you forgot to record. Logic has it for audio and notes, and free Pro Tools has it for notes.
- MPE expression, which both now support.
- A plain-language assistant. Several music apps now ship one.

**Cautions**
- No person has tested the macOS and Linux desktop builds (`docs/guide/get-roadie.md:28`).
- The desktop app is not code-signed, so the operating system warns people on first launch (`get-roadie.md:31`).
- The real-guitar input has only been tested with a synthetic signal (`docs/guide/real-guitar.md`, "What has not been tried").

---

## 2. The gaps

**Sizes**
- **Small:** one area of the code.
- **Medium:** the shared song format plus both apps.
- **Large:** a new subsystem, or work that crosses the sound thread, storage and both apps.

Most interface work is done twice, because the two apps share no screen code.

### Recording

| Gap | How often needed | Logic Pro and Pro Tools | Roadie today | Depends on | Size and reason |
|---|---|---|---|---|---|
| **R1. Record a voice or instrument as audio** | Nearly every song with vocals | Core of both | Absent. A region holds only notes (`rh-model/src/project.rs:119-139`). Input is heard, then discarded (`apps/native/src/host/guitar.rs:1-6`) | R2, R3, R4, R5, R6 | **Large.** Crosses song format, engine, files and both apps |
| **R2. A song format that can grow safely** | Invisible, but protects every song | Not compared | Version has never moved from 1 (`project.rs:9`). A version 1 file with unknown fields opens without a word and loses them on the next save (`rh-session/src/files.rs:45-80`) | Nothing | **Small.** Few files, but it must come first |
| **R3. Somewhere to keep recordings** | Every audio song | Not compared | Absent. A song is one JSON file, limited to 50 MB on opening | R2 | **Large.** New storage on desktop and browser, plus a file format for sharing |
| **R4. Play recordings on the timeline** | Every audio song | Core of both | Absent. The safe hand-over to the sound thread is mature and reusable (`rh-engine/src/message.rs`, `edit.rs`) | R2, R3 | **Large.** New player; three engine functions and the song comparison count only notes as music |
| **R5. Choose the input and channel, and see its level** | Every recording | Both offer it, and beginners often get stuck there | Partial. You pick a device; Roadie then uses the loudest channel, in mono, and can switch while you play (`host/ear/mod.rs`, `Mix::pick`). An input meter with a "Too loud" warning exists | Nothing | **Medium.** Two input back ends, also used by the tuner and practice |
| **R6. Line up a recording with what the player heard** | Every overdub | Both compensate | Partial. Very good for notes. Input delay is estimated for display only (`guitar.rs:110-123`) | R5 | **Medium.** The method exists; it needs input delay and real-hardware checks |
| **R7. Takes, and combining the best parts** | Most vocal songs | Logic: swipe the best parts. Pro Tools: takes on playlists, in every tier | Absent. Cycle passes are layered, and undo removes the last. Regions on a track may not overlap | R1, or notes alone | **Large.** Needs a new idea in the song format and both timelines |
| **R8. Automatic punch range and pre-roll** | Some songs | Punch-in is standard; exact modes not compared | Absent. Punch is a live toggle only | Nothing for notes | **Small to medium.** Transport, plus one control in each app |
| **R9. Record several inputs at once** | Rare alone, common for bands and drums | Free Pro Tools allows 4 inputs, Artist 16 | Absent. Only one track is armed, at every layer | R1, R5 | **Large.** Session and engine both assume one |
| **R10. Survive a crash mid-take** | Rare, but painful | Not checked | Partial. A long straight take is not in the recovery file until Stop | Nothing for notes | **Small** for notes; part of R1 for audio |

### Editing and arranging

| Gap | How often needed | Logic Pro and Pro Tools | Roadie today | Depends on | Size and reason |
|---|---|---|---|---|---|
| **E1. Select several regions; copy and paste** | Nearly every song | Standard | Absent. One region at a time (`apps/web/src/ui/selection.ts:18`, `apps/native/src/ui/state.rs:57`) | Nothing | **Medium.** New one-step group actions, two timelines, a touch route |
| **E2. Trim without losing anything** | Every song | Standard for audio | Partial. The right edge hides notes. The left edge normally deletes the notes it passes (`rh-session/src/regions.rs`, `cut_start`) | R2 | **Medium.** A start offset affects split, loop and move |
| **E3. Fades, crossfades and clip volume** | Every audio song | Clip gain in every Pro Tools tier | Absent | R4 | **Medium.** The no-overlap rule needs a decision for crossfades |
| **E4. Markers for verse and chorus** | Most songs | Not compared | Absent. `Create` knows the form but keeps it only as region names | R2 | **Small to medium.** A simple list, drawn twice |
| **E5. Tempo and time-signature changes** | Some songs | Logic can follow a performance's tempo | Absent. One tempo and one meter (`project.rs:19-20`) | R2 | **Large.** Constant-bar arithmetic is used in dozens of files |
| **E6. Fix timing and pitch of recordings** | Many vocal songs | Logic: Flex Time and Flex Pitch. Pro Tools: Elastic Audio, with bundled pitch tools on paid tiers | Absent for songs. A practice-only stretch exists: mono, 50–110% speed, at most 24 kHz | R1 | **Large.** Good quality is specialist work |
| **E7. Import audio and MIDI into a song, by dropping a file** | Many songs | Standard | Absent for audio. The browser opens MIDI as a new song. The desktop reads it only for practice. Neither app accepts a dropped file | R3, R4 for audio | **Medium.** Stereo WAV, AIFF, FLAC and Ogg reading already exists in `rh-pack`, but needs limits for untrusted files |

### Mixing

| Gap | How often needed | Logic Pro and Pro Tools | Roadie today | Depends on | Size and reason |
|---|---|---|---|---|---|
| **M1. Tone and level control for any track** | Nearly every song | Not itemised; expected in any mixer | Partial. A fixed pedalboard with three-band tone and a one-knob compressor (`rh-dsp/src/track_sound.rs`) | Nothing | **Medium.** Filters exist. A separate strip avoids changing the locked factory sounds |
| **M2. Group tracks and share effects** | Most larger songs | Logic makes the group's bus for you | Absent. One mix bus and one shared reverb (`rh-engine/src/mixer.rs`). "Space" is a shared send for some sounds and a private reverb for others | R2 | **Large.** Every track is rendered through one reused buffer |
| **M3. Volume and effect moves over time** | Most finished songs | Both. Pro Tools keeps "advanced" automation for higher tiers | Absent. Only per-note curves. Moving a knob while recording changes one fixed value | R2 | **Medium to large.** Needs its own stream, and a rule for when hand and curve disagree |
| **M4. Enough computing power** | Every busy song | Pro Tools can freeze a track in every tier | One thread does everything. Muted tracks still cost full power (`mixer.rs`, `add`). A code comment says sixteen full pedalboards are more than one processor can do | Freeze needs R4 | **Small** to skip silent tracks; **large** for several cores |
| **M5. More than 16 tracks** | Some songs | Free Pro Tools 8 audio; Artist 32; Studio 512 | 16 (`project.rs:8`) | M4, R2 | **Medium.** Many fixed sizes across both apps |
| **M6. Third-party plug-ins** | Many experienced users | Logic: Audio Units only. Pro Tools: AAX only | Absent | M4, M7, M2 | **Large.** Untrusted code, windows, saved state, crashes. Installed plug-ins cannot load in a browser |
| **M7. Delay compensation between tracks** | Hidden, but vital with plug-ins | In every Pro Tools tier | Absent. Harmless today; one pedal delays by 11 samples | M2 | **Medium.** Best designed with M2 |
| **M8. Loudness help** | Every finished song | Logic has a Mastering Assistant | Partial. Peak meters only. A tested loudness measurement already ships inside the AI code (`crates/rh-lab/src/lib.rs:135`) | Nothing | **Small** for a reading; **medium** for "make it ready to share" |

### Finishing and hardware

| Gap | How often needed | Logic Pro and Pro Tools | Roadie today | Depends on | Size and reason |
|---|---|---|---|---|---|
| **F1. Separate track files, and a choice of range or format** | Some songs; vital when working with others | Standard | Absent. One 48 kHz, 24-bit stereo WAV, plus MIDI | Nothing | **Small to medium.** Render per track, but tracks will not add up to the mix until the final limiter is bypassed |
| **F2. Choose the output device; ASIO on Windows** | Set up once | Core of both | Absent. Follows the system default (`apps/native/src/host/audio/portable.rs`) | Nothing | **Medium** for device choice. ASIO is a licence decision |
| **F3. Mixing desks and control surfaces** | Rare at home | Not compared | Partial. 25 learnable commands, one MIDI device, no MIDI output | Nothing | **Medium** |
| **F4. Stem separation, surround sound, video, broadcast exchange** | Occasional to rare | Both, mostly in higher Pro Tools tiers | Absent | Many | **Large. Recommend leaving out** |

**What "easier" should mean.** The best evidence is one student usability test, run at the maker of Cubase, a comparable product. 23 people gave it about 54 on the System Usability Scale, below average. The serious failures were finding the audio settings, understanding them, and being overwhelmed by the screen. People got lost before they made any music.

Roadie already avoids much of this, with three views and one "Fast response" switch. It also has its own clutter: one reader counted 19 places to change a sound **[unverified]**, and the same reverb control is called Space in some places and Reverb in another.

---

## 3. What has to come before what

1. **Settle pull request 36.** It is open, conflicts with the main branch, and changes `rh-model/src/action.rs` and `rh-session/src/lib.rs`, the files any new song feature needs.
2. **R2, safe song format.** Everything that adds to a song needs it. Each song should be saved with the lowest version it really needs. Otherwise simply re-saving an old song would lock out people on older builds.
3. **R3 storage, then R4 playback.** These can be proved with a test file before anyone plugs in a microphone.
4. **R5 input and R6 alignment, then R1 recording.**
5. **After R1:** R7 takes, E3 fades, E7 import, R9 several inputs, E6 timing and pitch.
6. **M4 power.** Skipping silent tracks can happen at any time. Freezing a track needs R4. Do some of this before M5 or M6.
7. **M2 groups, M7 compensation and multi-core together.** All three rework the same part of the mixer.
8. **M6 plug-ins last.** They lean on all of step 7.

**Independent of audio recording:** E1 multi-select, M1 track tone, M8 loudness, F1 separate files, F2 output choice. E4 markers and M3 automation need only R2.

**Fix whatever you choose**
- **Two pages of the guide disagree about audio.** `docs/guide/real-guitar.md` and `docs/guide/privacy.md` say incoming audio is never stored on disk. `docs/guide/play-and-change-sounds.md` says, correctly, that a video clip includes a guitar you hear through Roadie, and a clip is a saved file (`apps/native/src/host/bridge.rs`, `render_as_of`).
- Mix controls on the desktop do not tell a screen reader which track they belong to.
- `PRODUCT.md:30` and `docs/guide/what-roadie-is.md:54` say Roadie records MPE slide. The code consumes it and has nowhere to store it.

---

## 4. Three directions

### What parity is realistic

**Realistic:** for one person making a song at home, do every step from first idea to finished file, with less setup than either rival.

**Not realistic:**
- Logic's sound library, 1,000-strip mixer or years of polish.
- Pro Tools' film, broadcast and hardware work.
- Pitch correction as good as Logic's in a first version.
- Plug-in support in the browser equal to the desktop.
- Large audio songs on phones. The browser has one sound thread and holds everything in memory.

I have not offered "match them feature for feature" as a direction. It has no natural first slice, and it would work against "easier".

"Free, open and in the browser" is also not empty ground. openDAW already offers audio recording there with no account, by its own description. Roadie's clearest differences from it are the MIT licence, the desktop app and the guitar focus.

### Direction A: record the whole song

- **For:** singers, guitarists and songwriters working alone at home.
- **First slice:** on the desktop, press one button, sing or play, hear it back in time with the song, trim it, save it and export it.
- **Left out:** several inputs at once, combining takes, pitch correction, plug-ins, recording in the browser.
- **Main risks:** even the smallest version is large. Losing a recording is far worse than losing a setting. It cannot be proved without real microphones and interfaces. Browser users will see a feature they do not have yet.
- **Effect on the promise:** "Roadie records notes, not audio" ends. Much of its value can survive. If Roadie keeps the *untouched* input and plays it through the pedalboard, you can still change amp, cabinet and effects after the take. Possible new wording: "Roadie records what you play. Notes can become any instrument. Recordings keep your performance, and you can still change the sound." The engine already sends live input through the pedalboard, but doing so with a stored recording is a design idea, not a tested one.

### Direction B: the best notes studio, and a good neighbour

- **For:** keyboard players, MIDI guitarists, beat makers and learners who finish vocals elsewhere.
- **First slice:** arrange a full song. Select several regions, copy and paste them, mark verse and chorus, and export each track separately.
- **Left out:** all recording of voices and real instruments.
- **Main risks:** it does not honestly rival Pro Tools, which is above all an audio recorder. It fails the first thing many beginners try. People may treat Roadie as a stop on the way to Logic.
- **Effect on the promise:** kept, and made stronger. This is the safest direction, with the lowest ceiling.

### Direction C: make it together by link

- **For:** friends, bands, teachers and pupils on ordinary or school computers.
- **First slice:** two people make a notes-only song together, both in a browser, with no desktop app. Today only the desktop app can host.
- **Left out:** deep mixing, plug-ins, audio recording at first.
- **Main risks:** it probably needs an always-on service that somebody pays for and looks after **[judgement]**. Young users raise moderation and privacy duties. BandLab's free studio starts closing from 22 January 2027, but gradually, and Roadie cannot record the vocals many of those users want. Free alternatives already exist.
- **Effect on the promise:** kept at first. Pressure to add voices would come quickly, and sending recordings between people is harder than sending notes.

---

## 5. Recommendation

**Choose direction A, with "one take" as the first slice.** You asked to rival two audio recorders. Recording is the one gap that makes every other comparison fail, and it comes first in many of the other gaps. Direction B is worth mining for parts, especially multi-select, but it cannot meet the goal alone. Direction C builds on Roadie's best difference, yet it will soon need audio as well.

**What "one take" includes**
- One **Record audio** action that adds a track, listens for signal, shows a moving level and names the channel it chose. You can change the channel, and it never switches during a take.
- If nothing arrives, it says which link is broken and offers the fix.
- One input, mono, stored untouched and written to disk while you play, so a crash loses little.
- Playback in time with the song, through mute, solo, volume and the pedalboard.
- Move, trim, split, delete and undo, with nothing destroyed.
- Save, reopen, recover and export to WAV with the recording included.
- The browser app opens these songs, says plainly that a recording is not available there, and never drops it.
- Input stays off at every launch, as today. The privacy page and guide change in the same release.

**Build it in this order:** safe format, storage, playback of a test file, recording, then the one-button screen. Each step can be tested before the next.

**Finished when** newcomers can record and hear themselves without opening a settings page, and it has worked on real interfaces on each system you claim to support.

**Do not say "rivals Logic Pro and Pro Tools" publicly yet.** It would be fair for home songwriters once takes, fades, track tone, groups and automation exist.

---

## 6. Questions only you can answer

1. **Will you give up "Roadie records notes, not audio"?** Everything in direction A depends on it. Without it, choose B.
2. **Who is the first person this is for?** A singer with one microphone, a guitarist, a beat maker, or a band? I have assumed the first two.
3. **Is it acceptable for audio to reach the desktop first?** Doing both apps at once makes the first slice much bigger.
4. **Who can test with real microphones and audio interfaces on Windows, macOS and Linux?** I would not release recording without this.
5. **May a song stop being a single file?** Recordings need a folder or a bundle. That changes how people copy, back up and share songs.
6. **What happens to pull request 36:** merge, split or close? It blocks work on the same files.
7. **Will you pay for code signing?** An unsigned app that asks for the microphone is a hard start for a beginner.
8. **Should recorded guitar always be stored untouched, so its sound can change later?** I recommend yes.
9. **Later: are plug-ins in scope at all?** CLAP and VST3 are now MIT-licensed. ASIO needs either a GPLv3 build or a signed agreement with Steinberg.
10. **For issue 14 (panel dividers), which app did you mean?** The two behave differently.

---

## What I dropped, corrected or could not confirm

**Dropped or corrected**
- "Every track has a send to the shared reverb" and its opposite, "Space is not a send". Both are half right; 36 of 167 factory sounds use their own reverb instead.
- "No full-quality file reader or converter exists." One does, in the development-only crate `rh-pack`.
- "Nothing is done when the engine is overloaded." Players are warned, and buffers can grow.
- "No action edits several regions at once." Some whole-track actions do. What is missing is editing a chosen set.
- "openDAW has no plug-ins." It now loads some built for the browser.

**Unverified**
- Processor figures: 48% of one core for eight tracks, and 237% on average for sixteen full pedalboards plus seven guests. Each comes from one run in a small container.
- Editing speed figures, phone layouts and real loading times for instrument packs.
- Typical track counts in home songs, which rest on forum anecdotes only.
- openDAW's features, which are its own claims and were not tried.
- Licence points, which are a reading of published texts, not legal advice.
