# Interface rules

Both apps follow this specification. When an app disagrees with it, one of the two is wrong. Visual tokens, typography and geometry live in [the look](look.md).

## Principles

- **Readable from a stool**, about 1.5 metres away: transport, bar number, sound name, count-in.
- **Made for fingers.** Touch targets are at least 48 px — 64 px for transport buttons, pedalboard footswitches and sound-stepping arrows — with at least 8 px between targets. A knob responds across its whole cell. Nothing relies on hover, right-click or double-click.
- **The same six sliders on every sound**: Tone, Drive, Motion, Space, Echo, Sustain. Use the order the player chose in Layout.
- **One workspace.** Both apps have `Play`, `Arrange` and `Mix`. The browser also has `Create`. The transport keeps its chosen position across views.
- **Plain words, sentence case.** Controls name what happens: `Capture`, not "Retrospective record".
- **Responsive across desktop, tablet and phone.** The desktop app fits windows from `1180 × 720` points upwards. The browser app runs as a full workstation across desktop (`1180 px` and wider), tablet (`800–1179 px`), and phone viewports (`799 px` and narrower in portrait, or `559 px` and shorter in landscape, such as `390 × 844` and `844 × 390`), plus a dedicated full-screen companion **Controller** mode (`ControllerView`).

## One wording

Both apps share one vocabulary: `Keep this sound`, `Save changes`, `Import sounds`, `Show all`, `Main` for master output volume, `Hands-free` for fret-remote and learned pedal controls, `Which song?`, `Sounds | Pedalboard`, `Neck | Keys | Learn`, `Session` for the top-bar live-session button, and `Invite people` for the panel heading before a session starts. A clip on the timeline is a `block` wherever a player can read it, and a `region` in code. `Section` means verse or chorus and nothing else, so in the desktop app the switch back from `MIDI learn` in `Layout` is called `Controls`. On macOS, shortcut hints use macOS modifier symbols.

Where a prompt offers a yes and a no, the affirmative action stands on the right.

Small intentional label differences between the desktop app and browser app are documented in the guide (for example `Automatic` vs `Auto`, `Guitar and sound` vs `MIDI controller`, `Songs` vs `Song`). Reuse existing terms rather than inventing new ones.

## The frame

- **Top line** (desktop and tablet): song button, rewind, play/stop, record, `Capture`, bar and beat, tempo with time signature, `Cycle`, `Click`, undo and redo, `Main` volume with meter. Below the song's name the desktop app says whether it is saved. The browser app says `In this browser` there, or `AI app can edit` with a lamp while an AI app is let in, whose `Tab code` stands in the songs sheet. A tap on the tempo opens a panel with the tempo, a pad to tap the beat on, `Time signature`, `Click while recording` and `Click volume`. The song button ends with a chevron, in the desktop app the time signature as well, and there `Main` gives its place to the level in dB while it moves. In the browser app Undo and Redo keep the focus when nothing is left to undo. A guest who may not start the song reads in the place of the buttons what the song does and who starts it.
- **Create** (browser app, desktop and tablet) has a frame of its own: the ways to the other views, `Showroom`, `Tuner`, `Songs and files`, `Ask Roadie` and `Session` in a column at the left, the form in the middle, the songs at the right, and the first line along the bottom. It asks before another song, new or saved, takes the place of one that has undo steps, and opens none while something is recorded. What was chosen in `Advanced` counts over the words until it is taken back. It says what it understood and what it cannot do, and what came of a tap stands beside the button.
- **Second line** (desktop and tablet): `Create | Play | Arrange | Mix` (`Create` in the browser app only), the open view's own controls (`Sounds | Pedalboard` in `Play`), `Showroom` (browser app), `Layout`, `Tuner`, `Session`, `Roadie`. In the browser app each of them keeps its word at every width. The arrow keys go along the names of the views, and `Enter` or `Space` opens one. Where no neck is shown, a lamp stands there with the name of the instrument, or with a word or two for what is missing (`No MIDI`, `Allow MIDI`). In the desktop app `Guitar and sound` stands before the word `Tuner` while the tuner is open, and in `Arrange` and `Mix` where the strip with the strings has no room. While somebody is at the door and their name would otherwise not be readable, `Sounds` and `Pedalboard`, or the way to `Guitar and sound`, make room for it. The desktop app also says there why there is no sound, with `Try again`; where the reason has no room, `No sound` leads to `Sound output`.
- **Transient notices** appear in the free space of the second line without covering controls. Undo and Redo say what they did (`Undone: Delete block`), in the browser app to screen readers only.
  - Browser app: where there is no free space, a notice takes the place of a name for a moment. In `Arrange` it stays clear of the names of the sections. Trouble with the sound has a line of its own with `Try again`.
  - Desktop app: what went wrong stays until it is tapped away, and a long one folds to one line after it could be read. Beside an open sheet a message stands at the top of the dimmed part. In `Mix`, when the free space is taken or too short, a message lies over the lower part of the faders: it covers no button, no knob and no number, and a fader can be taken hold of above it.
- **Phone shell** (browser app on phones, `<= 799 px` wide or `<= 559 px` tall): **one pedal at a time**. From top to bottom:
  - One line with the song's name, bar and beat with the tempo below it, Undo, and `Menu`. The menu leads to every view, `Songs and files`, `Roadie`, `Guitar and MIDI`, `Session`, `Stage controller`, `Showroom` and `Help`. Below them stand what is used while playing (`Tempo and click`, `Recording starts`, `Cycle`, `Back to the start`, `Redo`), the volume and the `Extras`.
  - The pedal in front. In order: `Create`, `Sounds`, `Play`, `Sliders`, `Pedalboard`, `Arrange`, `Mix`, `Tuner`. Each does one thing and has all the height for it. `Sounds` to `Pedalboard` share the name of the sound and its arrows, in the same place.
  - The names of the pedals. Previous and next buttons appear when the names do not fit. The active name stays in view as you swipe or use the arrow keys.
  - Three switches that never move: `Capture`, Play/Stop, Record (a long press chooses how recording starts). No sheet covers them.
  - In landscape the names stand in the first line and the switches at the right.
- **Swiping on a phone.** A swipe sideways brings the next pedal, and a tap on its name does the same. The neck, the keys, the timeline and the note editor keep every finger for themselves. Sliders and knobs let go of a finger that sets off sideways, and their value stays. So nothing on a pedal may need a sideways drag of its own: lists scroll up and down. Only a row that goes on beyond the edge, such as a long row of words or the strips of `Mix`, moves sideways with the finger.
- **The way back of a phone**, its button or its swipe, closes what is open, one thing at a time, before it leaves Roadie.
- **Record** opens its start options on a long press **or** when tapping the chevron beside it in **both** the desktop app and the browser app. The browser menu lists four flat choices (`Count me in`, `Count me in for two bars`, `Start when I play`, `Start at once`); the desktop popover offers two ways (`Count me in`, which is called `Start at once` while the count-in is `None`, and `Start when I play`), with a line under the chosen one, plus a `Count-in` row (`None`, `1 bar`, `2 bars`). In the desktop app a long press on `Click` opens `Click while recording` and `Click volume` as well, and the small panels begin below the second line.
- **The state of the instrument** sits on the line above the playable surface: a lamp, and behind it what is connected (for example `"Jamstik, mode III"` or the name of the MIDI controller), or one quiet sentence that says what to do when nothing is. Tapping it opens the guitar sheet. In the desktop app it carries a chevron, and says `Guitar and sound` before that sentence.
- **The guitar sheet** has four pages in each app:
  - Desktop app, `Guitar and sound`: `Connection`, with a line for an ordinary electric guitar (`Set it up`); `Tuning and feel`, which ends with `If something sounds wrong` (`Bend range`, `String order`, `First channel`) and `Back to the usual settings`; `Hands-free`; and `Sound output`.
  - Browser app, `MIDI controller`: `Connection` (state and what helps, keys or strings that light up, `MIDI mode` and `Input` as one line each with a menu in words, `Open the tuner`, `Open the stage controller`, a link to the guide); `Tuning & feel` (`Transpose`, `Bend range`, `Feel`, `Clean-up`, `Notes follow the string`, and the tuning of the strings, first for a guitar and last otherwise); `Hands-free` (pedals and knobs under `Song`, `Sounds and tracks`, `Pedalboard` and `Sliders`, then the frets, which are left out for a keyboard); and `Strings` (`String order`, `First channel`). `Tuning & feel` and `Strings` end with an `Undo` of their own and `Back to the usual settings`. Guests have no `Hands-free`, only those with `Control rig` have the stage controller, and guests on a phone have neither that nor the tuner.
- **What you play stays visible**: in `Arrange` and `Mix`, a slim live neck strip with the detected chord and controller status sits along the foot whenever vertical height permits. On a phone lower than 868 px it makes room in `Arrange` for the names of the sections, when the song has any.
- **The count-in** overlays the view with one large beat number. In the browser app `Escape` ends it, and the wait for the first note as well.
- **Help** (browser app): `?` opens it, with `What is what`, one line for every word on the screen, and `Keyboard shortcuts`. The switch `Letters and digits control the studio` turns those keys off. While the letters play notes, the other letters rest.
- **The start screen** (browser app): `Tap to start` has the focus, so `Enter` is enough. Other keys rest until then. A question such as `Open the song from this link?` is answered in that place, and `Escape` gives the answer that changes nothing.

## Play

The inset display shows the patch name, with a description below it and large arrows beside it. See [workspace layout and clips](workspace.md). Below sit the sound list by category, the six macro sliders, and the playable surface chooser **`Neck | Keys | Learn`** along the bottom.

- **Neck and Keys** support multi-touch. On `Keys`, vertical touch position sets velocity, and in the browser **`Type to play`** toggles computer-keyboard note entry. On `Neck`, sliding along a string bends pitch smoothly, drawn as a sideways string deflection.
- **Learn** teaches chords, scales and modes. On desktop, **Horizontal** and **Vertical** share a lesson, fingering and note targets. The sound menu changes the armed track via `SetPreset`. **Listen** becomes **Stop example** during playback. **Long sustain** defaults to on and extends the chord or final tonic by 3.5 seconds. Individual fret taps stay at 0.32 seconds.
- A moved slider displays a reset arrow beside its readout and a small ring at the preset's saved position; tapping the readout resets it.
- A slider whose pedalboard unit is bypassed is dimmed and reads **`Off`** in place of its number; tapping `Off` re-engages the unit.
- While a recorded instrument pack loads in the background, a thin progress line notes that a modelled stand-in is playing. When a recording cannot be loaded at all, the desktop app says so once and what helps.
- **Roadie Radio** pairs the **`Which song?`** search trigger and the 23 stations on the left with the station's curated chord, lead and bass sounds (with role, playing hint and **`Add drummer`**) on the right.

### Play a song

Keep one entry in Songs. The chooser puts what can be played at once first: the current song if it has notes, the songs saved last and Roadie's example. Then come a local file and the catalogue suggestions, which need a matching file supplied by the player. A file with another name is not refused: the browser app asks about it, and the desktop app opens it under its own name. Keep part, difficulty, speed, bar range, guide, input and corrections in setup. Bars are typed, and in the desktop app also chosen with one drag or two taps.

During play, give the moving cues, fixed playhead and instrument the room. Show count-in, timing, streak and progress near the music. A run is left only through its pause, which offers `Change settings and start over` and `Finish this run`. In the browser app one button in the header is both `Pause` and `Resume` and keeps its place, and in small windows the choice between neck and keys shows in the pause only. In the desktop app `Resume` stands beside the other two. A pause counts in one bar before the music goes on.

Results offer the weakest phrase, a slower or faster run, the way back to the run it came from, and the settings. A run in which nothing was heard says so and is no best.

Use the shared chart and judge for all four levels. Microphone input is opt-in and restricted to Rhythm and Notes. Loading a practice file must leave the open project, recording history and Capture alone. The [player guide](../guide/play-a-song.md) covers supported music and scoring.

### Which song?

- Opening search claims the area above the neck so on-screen keyboards never hide results. Matches update on every keystroke and tolerate missing accents, case differences, a leading `"the"` and minor typos.
- The top match is highlighted: `Enter` selects it, Up/Down move by row, `Escape` closes. Letter keys, `Space` and `Backspace` always go to the search field — even after tapping whitespace beside it — and never fire global shortcuts.
- Picking a song loads its first part's sound onto the armed track and **pins the song** above the sound name: title and artist, part tabs (`chords`, `lead`, `bass`), playing hint, **`Preview`** (toggling to **`Stop preview`**), **`YouTube Music`**, **`Add drummer`** (reading **`Drummer added`** once placed), and a close button. While pinned, the arrows beside the sound name and `Next sound` / `Previous sound` step through the song's parts. The pin is view state, not saved into `.roadie.json`.
- On a drum track, melodic song parts wait and explain why so the drummer keeps its kit.
- **`Not in the list. Ask for it`** opens **Sound design** pre-filled with the song query, and keeping a generated tone names it after the song.

Song matching rules must stay identical in [`apps/web/src/ui/play/findSongs.ts`](../../apps/web/src/ui/play/findSongs.ts) and [`apps/native/src/ui/play/search.rs`](../../apps/native/src/ui/play/search.rs). Change both together, or neither.

### Pedalboard

**`Sounds | Pedalboard`** (on phones, a pedal of its own) swaps the area between the sound name and the playable surface while keeping the rest of `Play` in place.

- Seven units stand in signal order: **`Instrument`**, **`Leveller`**, **`Dirt`**, **`Amp`**, **`Motion`**, **`Echo`**, **`Space`**. In the desktop app all of them stand side by side. In the browser app they do so in windows from about 1024 px; upright tablets have two rows, phones show one unit below the other, and held sideways two columns. Where a row is wider than its place, as beside Roadie, its edge names what is behind it, and a tap goes there.
- In the browser app the way of the signal stands in words beside the name of the sound, or in a row of its own where there is no room beside it. With it goes the choice **`Echo and space`**: `After the amp` | `Before the amp` (`shape.preEcho`), which belongs to both units.
- Each unit shows its header picker(s), parameter knobs and a 64 px footswitch ring carrying a warm status lamp:
  - **Instrument**: voice picker grouped by family (recorded packs first), **Tone** and **Sustain** knobs (or **Gain** and **Gate** for desktop `Your guitar`), and **Hear it** in place of a bypass switch. The groups of the browser app are `Pianos`, `Organs and keys`, `Guitars`, `Basses`, `Strings`, `Winds and brass`, `Voices`, `Percussion` and `Synths`, with `Others` only for what an add-on brings without a group. The desktop app has `Pianos`, `Guitars`, `Basses` and `Others`. In the browser app a recording that is not here is said on the unit, `Stand-in for` over its name.
  - **Leveller**: compressor character (`Optical`, `FET`, `Stomp`), input noise **Gate** (which stays active even when the leveller is bypassed) and **Amount**.
  - **Dirt**: 7 drive circuits (`Overdrive`, `Distortion`, `Fuzz`, `Boost`, `Clear drive`, `Ratchet`, `Octave fuzz`), **Amount** and **Tone** (or a dotted empty slot reading `Add dirt` when there is none).
  - **Amp**: independent **Amp** head (18 heads plus `No amp`), **Cab** (14 speaker cabinets plus `Matched cab` and `Direct`), **Mic** (6 placements, dimmed and bypassed when `Cab` resolves to `Direct`; the browser app says why, `Not used with Direct`, `Not used with this amp` or `Not used without an amp`), and **Mod** (`Stock`, `Boost`, `Hot rod` on modelled heads), plus four knobs (**Gain**, **Bass**, **Middle**, **Treble**) that remain active even without an amp. In the browser app, an **`Info`** button on the amp header (`"Info about the rig"` for screen readers) opens a popover with sourced historical notes and links for the active head, cabinet and microphone, each headed by its name on the unit, plus **`Open in Showroom`**.
  - **Motion**: 9 modulation types and **Amount** (or `Add motion` when there is none). Adding an effect turns it on automatically, raising a near-zero Motion slider to `40`.
  - **Echo**: 4 delay modes (`Tape`, `Analogue`, `Digital`, `Reverse`) and **Amount**. In the desktop app it also carries the **`Pre` / `Post`** routing toggle (`shape.preEcho`) that places Echo and Space before or after the amp head.
  - **Space**: 5 reverb characters (`Studio`, `Spring`, `Plate`, `Hall`, `Shimmer`), **Reverb** and **Room**.
- Bypassed units dim their lamp and knobs and route the signal line around the footswitch ring; knobs remain adjustable while bypassed. On the board of the browser app a lamp is lit only for what can be heard: an effect whose amount stands at 0 has a dark lamp as well, and its footswitch brings it in at 40 % instead of switching something silent off.
- Dragging vertically anywhere on a knob cell adjusts it smoothly without cutting sounding notes and shows live values (`dB` on Gate and EQ bands). One drag or footswitch tap is one Undo step.
- Number keys `1` to `6` toggle footswitches `Leveller` through `Space` while the board is visible (unless a menu or text field is open). Learned MIDI pedals, companion controllers and frets `15` to `20` on the A string toggle them from any view, raising a brief notice such as `"Echo off"` or `"No dirt in this sound"`. On the board of the browser app the lamp is the answer. An empty place has none, so there the notice says it, and what a key has done is always read aloud.
- Two custom amplifier valves glow proportionally to **Gain** when the amp is active and has room for them. All hardware shapes are original — never copies of commercial trade dress or brand colours.

**Your guitar** (desktop app only, `VoiceParams::Live`) routes a physical audio interface input through the pedalboard. Its footer shows the input device and level, or that live input is off; tapping opens the enable switch, input selector and speaker-feedback warning. Live input always starts **off** at launch so opening a song file can never activate a microphone silently.

### 3D Showroom and `ProfileStudio` (browser app)

**`Showroom`** in the browser's second line (or **`Open in Showroom`** from the Pedalboard's `Info` popover) opens `GuitarShowroom.tsx`:

- **13 tabs**: `Guitars`, `Basses`, `Drums`, `Keys`, `Strings`, `Trumpets`, `Sax`, `Flute`, `Amps`, `Cabs`, `Mics`, `FX`, and `My profiles`.
- **39 procedural WebGL2 models** (`SHOWCASE_MODELS` in `apps/web/src/ui/showroom/geometry.ts`) rendered with interactive orbit/camera presets, paired with Smart Search across the 102-entry sourced gear encyclopedia (`crates/rh-dsp/presets/encyclopedia.json`) and locked `roadie-derivation/v1` hashes, metrics and `0..=100` comparison bars.
- **`Audition`** plays any item just as the armed track would sound with it, and the main button (`Put on track 1`) puts it there; both ask `soundWith` in `putOn.ts`. The room opens at what the track has. After a press it stays open, says what has changed and offers `Undo`; `Add it on a new track` stands beside the main button where the track holds another kind of sound. Hashes and measured numbers are folded away under `For developers`, on instruments and profiles only. On a phone the search and the categories lie behind the button that names the category.
- **`ProfileStudio`** (`apps/web/src/ui/showroom/ProfileStudio.tsx`, `Measure a sound` under `My profiles`) measures a recording from a file, or one note through the microphone, whose three seconds begin with the note. It uses the browser's deterministic acoustic profiler (`apps/web/src/core/measureProfile.ts`), recommends and builds a matched studio rig (`Pickup`, `Head` + `Mod`, `Cab` + `Mic`, `Drive` + `Comp`, `Echo` + `Space`), opens `.rhprofile.json` (`roadie-derivation/v1`) and `.rhsound.json` files and downloads a profile as `.rhprofile.json`. `Save` keeps the profile and leaves the track alone.

## Arrange and Mix

**Arrange.** Track headers stand on the left (collapsible on phones) with mute, solo and volume. Tapping a track arms it for live playing. Tapping a block selects it and reveals its actions along the foot. Dragging moves a block, dragging its right edge trims or loops it, and pinch/wheel gestures zoom. `Cycle` is a lamp-coloured span between two repeat signs in the ruler with draggable 48 px handles.

**The actions of what is selected** keep their places: `Edit` for a block or `Rename` for a section, `Copy`, `Paste at bar N`, `Duplicate`, `Select`, `More`, `Delete`. `More` holds `Cut`, `Split at playhead`, `Tidy timing`, `Transpose` and `Mute`. Below 1180 px each action is an icon over its word, at least 48 px wide, and nothing scrolls sideways. There, adding a track and zooming step aside while something is selected. Under 600 px the name and the bars stand in a line of their own above the actions, and under 375 px `Duplicate` stands in `More`. These widths are those of the view, which Roadie's panel makes narrower.

**Copy and paste.** `Paste` is there once something was copied. It goes to the start of the bar the playhead is in, and the number on it follows the playhead. Beside it stands what it will do: `Chorus, moves the rest later` or `5 blocks, replace what is there`. Where the button is only an icon and a word, that line says the bar as well. What `Paste` and `Duplicate` have made is selected. When something was replaced, a notice says so.

**Sections.** The names of the sections are one row of words above the timeline, at least 48 px high at every size. A long row scrolls sideways. It is there only while a song has named sections, and not while notes are edited. Tapping a name selects the section, lights its bars on every track and moves the playhead to it, but not while recording. Tapping it again leads back to its first bar, and once the playhead is there lets go of it. So does tapping a block. `Section`, or M, opens `New section at bar N` with `Intro`, `Verse`, `Chorus`, `Bridge`, `Break`, `Ending`, `Own name` and, where another section goes on, `Section ends here`. If a section begins at that bar already, its `Rename` panel opens: the same names, `Starts at bar`, `Remove name` and `Done`. For a section `Duplicate` and `Delete` move the rest of the song, while for a block they leave it alone. So that can be read before the tap: `makes room` and `closes the gap` below their words, or `Duplicate and Delete move the rest` beside the name of the section where a word stands under its icon. Only the `Delete` button removes a section, never the key. Guests in a live session do not see sections and have no `Copy`, `Cut` and `Paste`.

**Several blocks.** `Select` is a switch, as in the note editor. While it is on, a tap adds or removes a block, a drag that begins anywhere but on a selected block draws a box, a drag on a selected block moves all of them, and two fingers scroll. A box adds to what is selected. Without the switch, Shift-click and Ctrl-click (Command on a Mac) add or remove a block and Shift-drag draws a box. While `Select` is off, every finger gesture is the one for a single block. Blocks from several tracks stay on their own tracks. Guests in a live session select one block at a time and do not see `Select`.

**With the keyboard**, Left and Right select the block on the armed track that is nearest to the playhead when nothing is selected. After Escape they go on from the block that was let go, so that every block can be reached. With a block selected the arrows move it, Shift with an arrow adds the next block that way, and Enter opens its notes. Ctrl + A selects all blocks, and Escape lets go of them and switches `Select` off. Ctrl + C, X, V and D copy, cut, paste and duplicate blocks or a section (Command on a Mac). While words are marked somewhere, such as an answer of Roadie, Ctrl + C copies those, until the timeline is used again. When a button at the foot is gone after it was pressed, the focus goes to the same place in the new line, or to the nearest one before it. A status line for screen readers says what is selected and what was copied.

Opening the note editor claims the lower half of `Arrange`, collapsing tracks above to compact lanes and switching the bottom bar to note tools (desktop: `Select`, `All`, `Octave`, `Delete`, `Done`; browser: `Draw` / `Select`, `Loudness` lane toggle, `Select all`, `Octave down`, `Octave up`, `Delete`, `Done`), with velocity stalks below and per-note pitch-bend curves overlaid on notes.

**What a section's actions do to the rest of the song** is on the screen before the tap, and in full in the name for screen readers. Beside `Paste` it is the line about what was copied. In the desktop app `Duplicate` also says `Makes room` and `Delete` says `Closes the gap`. Where the buttons have no room for a second line, one line above them says both, and that line is kept free for every song with sections so that the tracks stand still when one is tapped. The same buttons for a block say nothing: a copy replaces what it lands on, and a notice says so afterwards.

**Keys and the focus** (desktop). Only a text field keeps every key. A button, tile or slider that was reached with Tab keeps `Space`, `Enter` and the arrows, and all other shortcuts, Undo among them, still work from there. Another song begins with nothing selected and `Select` off.

**Mix.** One channel strip per track with fader, peak/level meter, pan, `Space` send, word toggles for `Mute` and `Solo` with lamps, plus `Main` output against a shared dB scale on the left. The name of a strip carries a lamp for the track you play, and a tap on it plays that track. While a track is on solo every silent strip says so (`Silent, … is on solo`), and `Main` shows a lit `Solo` that ends it.

In the browser app a tap on a changed number goes back to 0 dB, and a tap on `Pan` or `Space` to where it came from. The arrow keys leave 0 dB with the first press and stop there once on the way across; only a finger is held there. For guests `Only for you` stands under `Main`. A song without tracks offers `Track` and `Drummer` in the place of the strips. On phones the band stays in `Arrange`.

In the desktop app the number under a fader opens a panel in which the level is typed, goes in steps of half a decibel or back to 0 dB. Holding Shift moves a fader or a knob a tenth as far. A knob that was turned has the reset sign. `Too loud` appears at `Main`, here and in the first line of every view, while the loudest moments are held back.

Guest tracks show the guest's name and a thin initial ring in their assigned session colour (chosen from a palette distinct from the six string colours).

### Export

`Separate tracks` in the desktop app and `Export separate tracks` in the browser app follow one set of words, which come from the core: `Track 2 of 5: Molasses Bass` while it works, and at the end how many files there are, which tracks were left out and whether all were turned down. `Cancel` is beside the count, at least 48 px high, and the keyboard reaches it. The result is all or nothing: no folder and no download before the last track is done. If another program keeps the finished folder from getting its name, the files stay where they were made and the notice says where. An empty song says `There is nothing in this song to export yet`, for the mix as well.

## Tuner

Replaces the active view while keeping the top navigation. Readable from two metres: detected note name in its string colour, cent offset (`"14 cents low"`) and plain action (`"Tighten"`). Beneath sit the six string scales (high `e` on top, matching the neck) with a central `"In tune"` band and per-string status (`"8 low"`, `"3 high"`, `"In tune"`, `"Not heard yet"`). A tap on a string holds it, a second one lets go. In the browser app each string has a key of its own for that on phones and in windows lower than 720 px: a row of six below the scale, and two columns of three at its left in landscape and in those low windows. When in tune, the note, band and label turn to the warm lamp colour. Before a multi-channel guitar's switch position is known, the tuner asks for a few notes rather than guessing a string.

What is in the way stands in the place of the note, as a short headline and a reason, with buttons for what helps (in the browser app for example `This microphone is silent`, `Stop the song first` or `This controller has no strings to tune`). `Any note` stays on until it is switched off; in the desktop app a tap on a string ends it too. In the browser app a tuning of one's own stays in the settings as `Own tuning`, what is read aloud is one sentence (`String 4, D, 31 cents low, tighten.`), and `Esc` closes a menu, then the settings, then the tuner.

## Roadie

The corner button and S open Roadie beside the current view. A request can search the guide or operate the workstation. The song is touched only when every word was understood; what was not is answered with requests that work, or with the place in the guide that leads on. Those lines are buttons, and an answer is read from its beginning. After `Enter` the field keeps the keys, so that what is typed next is never a shortcut; the first `Escape` gives them back. **Float** lifts the panel off its side; in the browser app it goes to the lower right of the view, and its corner offers sizes and places, so that nothing has to be dragged. The local conversation stays private.

Sound design is a page of its own for a model and up to three ideas. In the browser app a wish goes on while the panel is closed, and what comes of it waits for a tap; **Tune** opens the pedalboard beside the panel, and on phones in its place. In the desktop app the first idea goes on the track at once, and closing the panel cancels the wish.

On phones, use **Menu → Roadie** to open the full-width panel. Sound design includes starter prompts, provider setup, one-tap comparison and a way back to the sound from before the last wish, in the browser app also to the one from before the conversation. On a phone on its side the picture and the commands stand beside the talk.

## Live session and Companion Controller

**The host's panel** (desktop app) opens on the right of any view, including beside the tuner.

- Before starting: the host's display name, then **`Same Wi-Fi`** and **`Anywhere`**, each with one plain explanation. `Anywhere` asks permission before downloading or starting `cloudflared` the first time. Where Cloudflare's program is missing on macOS or Linux, the panel leads through three steps with a button that opens the file for this system.
- While live, four tabs: `People`, `Same Wi-Fi`, `Anywhere`, `Settings`, with `End session` anchored at the foot (confirming only when guests are connected).
- Both invite tabs have a **`Controller`** switch above the code (`"Phone or tablet as a pedalboard"`) that appends `&mode=controller` to the QR code and copied link. Below the code stands whom it is for, and no address is shown. QR codes render dark modules on white with a four-module quiet zone aligned to integer device pixels.
- Each connected person shows their coloured initial ring, name, active sound or `"Controlling your rig"`, one-word link quality (`Good`, `Slow`, `Away`), and a role menu: **`Listen`**, **`Play`**, **`Play and change the song`**, **`Control rig`**, plus `Mute` and `Remove`. Under somebody who is slow stands what it means for the music. `Remove` stands apart at the end and says how long it lasts. What guests did stands under the list, the last ten.
- Knock banners (`"Ana wants to join"` or `"Ana wants to connect as a controller"`) appear in the second line's notice slot with `Not now` and `Let in`, covering neither transport nor neck and arming buttons after 0.6 s to prevent accidental double-taps. The name is always readable before `Let in` can be tapped. `Ana has joined.` and what guests did to the song pass through the same place. A knock asks the system for attention when Roadie is not in front.
- The `Session` button displays a live lamp and, from the first one on, the number of guests.

**The guest's door and workstation** (`apps/web/src/ui/jam`):

- The door shows the glowing amp emblem, says in a sentence what Roadie is and has a name field and two answers, **`Join as a player`** (chosen) and **`Connect as a controller`** (chosen by `&mode=controller`), with `Join` or `Connect`. After 20 seconds of waiting it says that a knock is only a quiet note on the host's screen. After a refusal the form is there again, and every end has a way on, at least `Play on by yourself`. A lost connection is `Connecting again` everywhere, with `Try now`. The heading of each step takes the focus and names the tab.
- Regular player and listener guests see a streamlined top bar with the participant strip and `Leave`. Host-only capabilities — file open/save, audio export, `Capture`, `Sound design` and MIDI pedal learning — are omitted rather than shown disabled. Listener-only guests get a calm listening view. A silent guest browser displays a one-time notice that their notes play through the host's speakers. After a reload the open view is there again.
- Guests on phones have one page: people and `Leave`, whether the song stands, counts in, plays or records and at which bar, `Play` and `Record` as far as the host allows them, their own sound with its list and the way back to the one before, a lamp for the MIDI controller, and neck or keys. Listeners have the state, the bar and their own volume.
- Without an invite link in the browser app, `Session` explains that live sessions are hosted from the desktop app.

**Companion Controller surface** (`apps/web/src/ui/controller/ControllerView.tsx`):

- Opens automatically when admitted to a live session with **`Control rig`** (`Rights::Control`), and can also be opened standalone locally in the browser app (for example via **`Menu`** -> **`Stage controller`** on phones). After a reload it is there again. A paired controller owns no separate guest track and makes no audio on the phone; it mirrors `GuestView.armed` and `GuestView.tuner` and drives the host's rig and transport in real time (keeping screen wake lock active where supported). On a plain `http` address, so on `Same Wi-Fi`, there is no wake lock, and a strip says so until `Got it`.
- The header shows what is controlled: `This device only` with `How to connect`, or the host with a lamp and the connection in words. Beside it stand the previous/next armed track switcher (`Track 1 of 4`), live `Bar.Beat` and `BPM`, and `Exit` where the controller is a view, `Leave` where it is all the device shows. While the connection is gone or the device is muted, the deck is dimmed under large words.
- Three full-viewport performance decks:
  1. **`Pedals`**: giant 6-stompbox grid (`Leveller`, `Dirt`, `Amp`, `Motion`, `Echo`, `Space`) with lamps and active model names. The keys `1` to `6` press the pads, and an empty place opens the sheet `Add dirt` or `Add motion`. The sheet **`Tone and rig`** lies over pads that never move, with all six macro sliders and quick `Dirt`, `Amp` and `Motion` selectors.
  2. **`Shortcuts`**: large current-sound banner with previous/next sound arrows, and quick recall right under it: a pad for every track or six sounds, switchable between **`Tracks`** and **`Sounds`**, with the keys `1` to `9`. Oversized stage pads for `Rewind`, `Play`/`Stop`, `Record` (which follows the choice of the transport), **`Start when I play`**, `Capture`, `Cycle`, `Click`, **`Tap tempo`**, **`Tuner`**, `Undo` and `Redo`, with **`Panic`** apart.
  3. **`XY pad`**: full-screen dual-axis expression pad with pointer capture, four pairs of sliders and any other pair: two sliders change places when both axes would have the same. A ring marks the sound's own values, and a tap on it goes back. **`Latch`** keeps the place on release, **`Spring`** returns to the sound's own values.

## Hands-free on the instrument

- **Plug and play**: connecting a MIDI keyboard or guitar makes it active immediately, arms the first track with a ready sound, and auto-detects single-channel, multi-channel or MPE layout.
- **Capture** keeps a rolling five-minute buffer of recent playing so one tap turns an unrecorded idea into a region afterwards.
- **Start when I play** waits for the first note instead of counting in. **Cycle** overdubs a new layer on each pass while Undo peels back the latest pass without stopping.
- **Frets as buttons**: plucking the same high fret (`15`–`20`) twice rapidly on the low E or A string triggers transport, sound-stepping or pedalboard footswitch commands whenever surrounding context rules out musical notes, strums, scalar runs or string harmonics.
- **MIDI learn**: any external footswitch or CC knob can be taught to fire a `RemoteCommand` or sweep a macro slider, under `Pedals and knobs` in `Hands-free`.

## When something is missing or fails

- State plainly what happened, then what to do next, with one recovery button where helpful — no error codes, no blame.
- **No MIDI controller**: the line above the neck says so and invites connecting one or tapping the on-screen neck or keys. On iPhone and iPad no browser has MIDI, so nobody is sent to another one there. A browser question that was closed is not called blocked, and once MIDI is allowed Roadie connects without a reload.
- **Empty song**: `"Press record, or play something and tap Capture."`
- **Audio unavailable**: explains what failed (in the browser app no output, a file that did not arrive, or a browser that cannot run it) and offers a retry button.
- **Crash during song restore**: the next launch leaves the crashing song closed and offers `Start empty` alongside `Open it anyway`. In the desktop app a song that was never saved then goes into the songs folder as `…, left behind`.
- **The browser app does not open**: the page before it says `Opening Roadie…`. When a file does not arrive it loads itself once more, and then says `Roadie could not be loaded` with `Try again` (`apps/web/public/opening.js`).
- **A part of the browser app that does not load later** says so in its place and can be tried again (`apps/web/src/ui/Fetched.tsx`).
- **A browser that keeps nothing for the page**: Roadie runs without saving, says so and asks for the song to be saved as a file.
- **A link to a song that does not open** (browser app): a lost connection, a link that is used up or too old, and one that is not complete are told apart, each with what helps.

## Accessibility

Every interactive control carries an accessible name for screen readers and is reachable by keyboard with a visible 2 px ivory focus ring. Colour is never the sole indicator: strings carry their note letters, bypassed controls read `Off`, and `In tune` is written out in words. In the browser app every view keeps its name, a way to its neighbours and the height it needs in a window at 400 per cent; what does not fit scrolls. The same answer given twice is said again.
