---
type: Contract
title: "Interface Rules and Workspace Layout"
description: "Shared vocabulary, responsive desktop/mobile layout, the second line, the focused song player, the tuner, pedalboard mapping and identical song search rules."
tags: [interface, layout, accessibility, pedalboard, search, showroom]
generated: { by: "claude-code/claude-opus-5-6", at: "2027-01-01T20:36:16Z" }
sources:
  - { id: "practice-guide", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/guide/play-a-song.md", title: "Play a song guide" }
  - { id: "interface-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/interface.md", title: "Interface Rules" }
  - { id: "look-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/look.md", title: "The Look" }
  - { id: "workspace-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/workspace.md", title: "Workspace Layout and Clips" }
  - { id: "fits-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/how-it-fits-together.md", title: "How It Fits Together" }
  - { id: "viewport", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/ui/mobile/viewport.ts", title: "Browser Viewport Classes" }
  - { id: "phone-shell", resource: "../../apps/web/src/ui/mobile/PhoneShell.tsx", title: "Browser Phone Shell" }
  - { id: "native-words", resource: "../../apps/native/src/ui/frame/words.rs", title: "Words of the Desktop Frame" }
  - { id: "web-pedals", resource: "../../apps/web/src/ui/board/pedals.ts", title: "Browser Pedals" }
  - { id: "web-board", resource: "../../apps/web/src/ui/board/board.css", title: "Browser Pedalboard Styles" }
  - { id: "sound-line", resource: "../../apps/web/src/ui/play/SoundLine.tsx", title: "Browser Line under the Name of a Sound" }
  - { id: "guitar-status", resource: "../../apps/web/src/ui/frame/guitarStatus.ts", title: "Browser Words for the Instrument" }
  - { id: "harmony", resource: "../../crates/rh-guitar/src/harmony.rs", title: "Lessons" }
  - { id: "web-bar", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/ui/arrange/ArrangeBar.tsx", title: "Browser Actions of Arrange" }
  - { id: "web-room", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/ui/arrange/room.ts", title: "Room at the Foot of Arrange" }
  - { id: "web-selection", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/ui/selection.ts", title: "Browser Selection" }
  - { id: "tokens", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/ui/tokens.css", title: "Browser Design Tokens" }
  - { id: "theme", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/theme.rs", title: "Desktop Theme" }
  - { id: "look-test", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/test/ui-look.test.ts", title: "Browser Colour Tests" }
  - { id: "web-workspace", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/ui/frame/workspace.ts", title: "Browser Workspace Layout" }
  - { id: "native-files", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/files.rs", title: "Desktop Files and Settings" }
  - { id: "web-search", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/ui/play/findSongs.ts", title: "Browser Song Search" }
  - { id: "native-search", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/ui/play/search.rs", title: "Desktop Song Search" }
  - { id: "geometry", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/ui/showroom/geometry.ts", title: "Showroom Model Geometry" }
  - { id: "put-on", resource: "../../apps/web/src/ui/showroom/putOn.ts", title: "What the Showroom Does to a Track" }
  - { id: "web-keys", resource: "../../apps/web/src/ui/frame/shortcuts.ts", title: "Keys of the Browser App" }
  - { id: "native-keys", resource: "../../apps/native/src/ui/keys.rs", title: "Keys of the Desktop App" }
  - { id: "ground-rules", resource: "../../apps/web/src/ui/App.css", title: "Browser Ground Rules" }
  - { id: "site-build", resource: "https://github.com/matischneider082/Roadie/blob/main/site/build.mjs", title: "Static Website Build and Validator" }
---

# Interface Rules and Workspace Layout

Both apps follow one specification. When an app disagrees with it, one of the two is wrong[^interface-doc]. The desktop app is egui in `apps/native/src/ui`; the browser app is React in `apps/web/src/ui`. They share no interface code, so most changes are made twice.

## Words

- Plain British English in sentence case. A control says what happens: `Capture`, `Keep this sound`, `Which song?`, `Hands-free`, `Main`[^interface-doc].
- Three views: `Play | Arrange | Mix` (the browser also offers `Create`). A clip on the timeline is a `block` on the screen and a `region` in code; `Section` is kept for verse and chorus[^interface-doc].
- Reuse an existing term before inventing one. Where a prompt offers yes and no, yes stands on the right[^interface-doc].
- When something fails, say what happened and then what to do next. No error codes, no blame[^interface-doc].
- The words in bold in `docs/develop/interface.md` and `look.md` are names on the screen. The website build looks for each of them in the source of the app that its heading, its sentence or its column names, and stops when it is not there[^site-build]. So a button that gets another name gets it on those pages in the same change.
- A few things still have a name in each app. They stand in a table of their own in `interface.md`. Take the row out when both apps say the same[^interface-doc].
- Cabinets, microphones and effects are named after their models in the showroom and in the encyclopedia, and in plain words on the pedalboard (`kinds.ts`, `kinds.rs`). Each place says the other name, and the search finds both.

## Keys

- Both apps keep one list, in groups by the place where the keys work: `SHORTCUTS`[^web-keys] and `LIST`[^native-keys]. The guests' list is `ui/jam/keys.ts`. Call the same place the same in all of them.
- A key that is added also goes into the table for its place in `docs/guide/play-and-change-sounds.md`. The website build compares both lists with these tables and stops at a place without one[^site-build].
- A key that works without `Ctrl`, `Alt` or `Cmd` can slip. It has to rest while **Letters and digits control the studio** is off, which the browser keeps as `roadie.single-keys` and the desktop app in its settings.

## Touch and access

- Targets are at least 48 px, or 64 px for transport, footswitches and sound arrows, with 8 px between them[^look-doc]. The desktop constants are `TOUCH`, `TRANSPORT` and `GAP` in `theme.rs`[^theme].
- Nothing depends on hover, right-click or double-click[^interface-doc].
- Every control has an accessible name, works from the keyboard and shows a 2 px ivory focus ring. Colour is never the only sign[^interface-doc].
- Amber lamp colour means "on" and record red means recording. String colours belong to strings and their notes. Use them for nothing else[^look-doc].
- Controls are lines, words and glyphs without a box. The browser app makes two exceptions on purpose: Play and Record, and the secondary buttons of **Play a song**, have a solid face[^look-doc].
- With the high-contrast colours of the system (`forced-colors`) a browser leaves out gradients and replaces colours. So a new layer over the page needs a plain ground in that block of `App.css`, and a lamp or a line that says something needs a system colour there[^ground-rules]. Drawings on a canvas keep our colours (`test/look/high-contrast.look.ts`).
- In the browser app every view keeps its name and a way to its neighbours in a window at 400 per cent, such as 320 × 256. What does not fit scrolls (`test/look/zoom.look.ts`)[^interface-doc].

## Colours live in one place per app

- Browser colours are in `tokens.css`[^tokens]. Canvas code reads `controls/palette.ts`; a test keeps the two equal, checks contrast, and rejects stray hex colours elsewhere in `apps/web/src/ui`[^look-test].
- Desktop colours are in `theme.rs`[^theme]. Change `theme.rs`, `tokens.css`, `palette.ts` and the table in `docs/develop/look.md` together. No test compares the two apps directly, but the website build holds that table against `tokens.css` and `theme.rs`[^site-build]. A colour that is not in the table is not compared.

## Sizes

| Class | Condition | Shell |
|---|---|---|
| Phone | width up to 799 px, or height up to 559 px | One pedal at a time, changed by a swipe, by its name or with step buttons when the names overflow: `Create`, `Sounds`, `Play`, `Sliders`, `Pedalboard`, `Arrange`, `Mix`, `Tuner`; `Menu` in the first line leads to everything else; `Capture`, Play and Record stay at the foot |
| Tablet | not a phone, and width up to 1179 px | The two desktop rows, tighter; Play and Record keep 64 px and 8 px around them, so below 900 px a host finds `Main` in `Mix` only |
| Desktop | from 1180 px | Two rows; the desktop app is designed from 1180 × 720 upwards |

`viewport.ts` defines the phone media query and the width and height checks for phone and tablet layouts[^viewport]. Keep the breakpoints in sync with the CSS `@media` rules. A wide but short window counts as a phone.

On a phone two things keep a finger from bringing the next pedal: the places in `NOT_FOR_SWIPES`, and a row that goes on beyond its edge. Such a row has `touch-action: var(--fingers-x)` in its style, as the strips of `Mix` do, and then moves with the finger[^phone-shell].

Two fingers, a touchpad, or Ctrl with the wheel make the page larger, except where fingers play, slide or move something. `App.css` says what `--fingers`, `--fingers-x`, `--fingers-y`, `--fingers-slide` (sliders that lie across) and `--fingers-play` allow, and means something else by them while the page is larger (`data-larger`, set by `larger.ts`), so that two fingers lead back from everywhere. Never write `touch-action: none` or a bare `pan-x`: a test refuses it. Code that takes the wheel or a sideways finger for itself asks `isLarger()` first (`test/look/larger.look.ts`)[^interface-doc].

Whatever follows a finger has to let go on `pointercancel` as well as on `lostpointercapture`. When the browser takes two fingers to enlarge the page, `pointercancel` is the last thing it says of one that rests, and without it a note would go on sounding or a slider stay held.

## The second line

- It holds the views, what belongs to the open view, and `Layout`, `Tuner`, `Session` and `Roadie`[^interface-doc].
- A notice stands in its free space and covers no control. Where there is none, it takes the place of a name for a moment in the browser app. In the desktop app the middle of the line makes room for somebody at the door[^interface-doc].
- In the browser app a notice goes when a sheet, a menu or a small panel is opened, because it would be read as being about that. Whatever opens over the view has to call `tellOpened` (`ui/controls/opened.ts`) once it is there. What was said by the same tap stays.
- `Guitar and sound` is the desktop's name for the sheet about guitars, keyboards, pedals and the sound (`PLACE`)[^native-words]. The way to it stands above the neck and before the strip with the strings, and in the second line where neither is there[^interface-doc]. In the browser app the sheet is called `MIDI controller`.

## The name of the sound and the instrument (browser)

- `SoundLine.tsx` writes the line under the name. It says the first of these that is so: a recording is on its way, whose track it is, nothing is heard of it, changes are gone, the sound was changed, a recording did not arrive. Otherwise it says what the sound is for[^sound-line]. New news about a sound goes there, with what helps beside it, and not into a notice.
- A recording that Roadie does not have (`absent.why` is `none`) is not a fault. Nothing asks to be pressed for it.
- What is said about the player's own instrument comes from `guitarStatus` and `missing` in `guitarStatus.ts` only, in every view and for guests[^guitar-status].
- A lesson is drawn on the instrument itself (`Practice.tsx`), on the neck or on the keys (`lessonOn`). Its texts come from `rh_guitar::harmony`, so both apps say the same: `why` is at most 19 characters, which is the room in the smallest desktop window, `about` a sentence, `hand` what one hand plays on the keys[^harmony].
- Every list of sounds is one stop of the Tab key, and the arrows move in it (`useListKeys.ts`).
- A guest may look at the sound and the pedalboard of somebody else (`useIsFixed`). Everything that would be refused is switched off there, each button and knob by itself (`BoardIsFixed` on the pedalboard), so that what only tells something, such as `Info`, still opens.
- `soundBeside` in `core/shelves.ts` says where the arrows beside a sound lead, because `studio.ts` has the recordings of both sounds fetched before one is pressed. My sounds and a station are gone round while they are open, which the page tells it with `goRound`.
- The desktop app marks a changed sound beside its name with `Changed`. Both apps compare what can be heard (`same_voice` in `rh-session` and the knobs, `isChanged` in `shelves.ts`), and not what was touched.

## The foot of Arrange (browser)

- `ArrangeBar.tsx` decides what the foot shows, and `ActionBar.tsx` holds the actions of a block, of several and of a section[^web-bar]. Each action has a `cell`, a place in a CSS grid, so nothing moves when an action is missing. Only `Paste` makes itself room in a wide view, when something was copied.
- How much room there is depends on the width of the view and not of the window, because Roadie's panel takes some of it. `room.ts` measures it and sets `data-room`, which `arrange.css` reads[^web-room]. Its thresholds are nowhere else.
- What a section is, what was copied and what an edit has made come from `SessionView.sections`, `clip` and `made`. A section without a name only says that none goes on there, and is not shown. After `Paste` and `Duplicate` select `made`, but only if `revision` has changed: after a refusal `made` still holds the last one.
- Whatever moves the rest of the song says so in words that can be seen, and not only in its `aria-label`: `Below` puts a second line under a button in a wide view, `warning` of `Actions` a line beside the name in the others[^web-bar].
- Most buttons at the foot are gone once they were pressed, because the line then is about something else. `useKeptFocus` in `ArrangeBar.tsx` moves the focus on to the same place, found by its `cell`[^web-bar].
- `SectionRow.tsx` holds the names above the timeline. On phones it is in the list of places that do not swipe to the next pedal, in `PhoneShell.tsx`. A lower phone hides the neck strip for it, see `SHORT_PHONE_QUERY`[^viewport].
- `selection.ts` holds a list of blocks or one section, never both. `region` is the only selected block, or null[^web-selection].
- One selected block sends the single Actions (`moveRegion`, `duplicateRegion`), several send the group ones (`moveRegions`, `duplicate`). Guests get no group Actions, so `Timeline` ignores Shift, Ctrl and `Select` for them.
- Undo belongs to the whole song, and a guest without the right to change the song has none. `question.tsx` asks them before a block, several notes or what a copy lands on is gone for good (`beforeLoss`). Whoever can take it back is not asked.
- `useInstrument.ts` lends the instrument to the track whose notes or sound are open, and gives it back when they close. It does not when the instrument went to another track meanwhile, nor while something is recorded or about to be: the take lands on the track that has the instrument when it begins. `view.recording` is still empty during the count-in and while Roadie waits for the first note, so the browser app asks for `status.state` too, and the desktop app asks `Studio::is_recording`.
- The playhead and both ends of the cycle are sliders for the keyboard: `RulerHandles.tsx`, and `arrange/handles.rs` in the desktop app. Nothing of them is seen but the focus ring. `Tab` reaches them before the blocks in the browser app, and before the tracks in the desktop app.

## The pedalboard is the `Patch`

The board has no state of its own. It shows the armed track's `Patch`, which presets, songs and language models write too[^fits-doc].

| Unit | Fields | Macro | Footswitch |
|---|---|---|---|
| Instrument | `layers` | Tone (0), Sustain (5) | none |
| Leveller | `shape.comp`, `shape.gate`, `shape.squash` | | `Stomp1` |
| Dirt | `dirt` | | `Stomp2` |
| Amp | `shape.amp`, `ampMod`, `cab`, `mic`, `low`, `mid`, `midHz`, `high` | Drive (1) | `Stomp3` |
| Motion | `motion` | Motion (2) | `Stomp4` |
| Echo | `shape.echoKind`, `shape.preEcho` | Echo (4) | `Stomp5` |
| Space | `shape.spaceKind`, `shape.room` | Space (3) | `Stomp6` |

- Switching a unit off sets its `bypass` flag and keeps its settings. The input gate works even while the Leveller is bypassed[^fits-doc].
- `preEcho` moves both Echo and Space in front of the amp[^interface-doc]. Both apps ask for it once for both units, away from either: the browser beside the way of the signal, the desktop in the line above the board.
- Fingers, keys 1 to 6, learned pedals, controllers and frets all send the same `RemoteCommand`[^fits-doc]. Add behaviour there, not in one input.
- **A lamp on the browser's board is lit only for what can be heard.** An effect whose amount stands at 0 is dark although its `bypass` flag is off, and its footswitch or key brings it in at 40 % (`isSilent`, `withHeard`)[^web-pedals]. The `RemoteCommand` only turns the flag, so learned pedals, frets, controllers and the desktop app do not follow this rule.
- The browser's board goes by the room it has and not by the window: one row from 1116 px; narrower, two rows from 764 px where it is at least 420 px high, or else one row without the valves from 980 px; otherwise a row that goes sideways. Phones show one unit below the other, or two columns on their side[^web-board]. The desktop's board always has all seven side by side.
- In low windows the names of the units stand closer, from 1300 px of width beside their knobs, and what stands above the neck scrolls where that is not enough. `.board-units` is what moves, and the line with the choice for Echo and Space lies above the board: never give `.board` an overflow, a mask or a padding[^web-board].
- Beware the order: macro 3 is Space and macro 4 is Echo, while the board shows Echo before Space.

## Layout the player can change

- Moving a slider or a row changes only where it is drawn. Each slider keeps its macro index, and layout never touches the song or creates an Undo step[^workspace-doc]. Until the panel **Layout** is closed, the button for a reset also takes it back (`Put my layout back`).
- The browser stores `roadie.workspace.v1` and `roadie.folded` on the device. An order with missing or repeated entries falls back to the default[^web-workspace]. The desktop counterpart is `Workspace` in `files.rs`[^native-files].
- In the browser, choosing a side for a floating Roadie panel docks it on that side. The layout editor separates bars, panels, sound sliders and extras. Selecting the same slot twice cancels a swap[^web-workspace]. The order of the learning list is changed where commands are taught, and `resetLayout` leaves it alone[^web-workspace].
- Keep identifiers stable and make the first option of a new dock today's arrangement, so old settings still load[^workspace-doc].

## Song search must match

The search finds songs and sounds in both apps. Only the rules for songs have to match. For sounds the browser has its own in `findSounds.ts`. The desktop finds the name of a sound like a title, and its description and shelf like an artist (`songs.rs`).

`findSongs.ts`[^web-search] and `search.rs`[^native-search] implement the rules for songs separately: the same scores, 40 results at most, one slip forgiven per five letters, then a second look with one per three. Each test suite has its own copy of the cases, so one side can drift unnoticed. Change both or neither, and add every new case to `apps/web/test/ui-tones.test.ts` and to the tests in `search.rs`.

## Play a song

Keep a single Songs entry for the focused player. Use the same Rhythm, Notes, Groove and Full part levels in both apps. The chooser puts what can be played at once first. Setup owns file choice, tempo corrections, loop, speed, guide and opt-in input. Keep the playhead, moving cues, feedback and instrument visible during a run. A run is left only through its pause, and a pause counts in one bar before the music goes on. Results offer the weakest phrase, a slower or faster run, the way back to the run it came from, and the settings. A run in which nothing was heard says so and is no best. Catalogue titles are suggestions that require a local file. Practice leaves the open arrangement unchanged[^practice-guide][^interface-doc].

## Tuner

- A tap on a string holds it, a second one lets go. On phones and in windows lower than 720 px each string has a key of its own for that in the browser app: a row of six below the scale, or two columns of three at its left[^interface-doc].
- What is in the way stands in the place of the note, with the reason and buttons for what helps[^interface-doc].
- While the tuner is open the engine plays no live notes. Both apps say so to whoever plays through Roadie.
- In the browser app only a deed that means the tuner lets a microphone listen: its button, `T`, the menu or a learned pedal. A swipe past it on a phone opens it with `listen = false` (`openTuner` in `core/studio.ts`).

## Showroom (browser only)

`SHOWCASE_MODELS` lists 39 models: 10 from `outlines`, then `bass`, 6 from `ORCHESTRA` and 22 from `stageModels`[^geometry]. Gear text comes from the encyclopedia (see [Presets, Encyclopedia, and Derivations](./presets-and-derivations.md)). The room stays open after a press. `soundWith` is the one function that makes the sound for the track, for `Audition` and for the words around the button[^put-on].

## Desktop only

**Your guitar** (`VoiceParams::Live`) starts switched off at every launch, so opening a song can never turn on a microphone[^interface-doc]. Hosting a live session also needs the desktop app (see [Live Sessions and Companion Controllers](./live-sessions.md)).

## Check a change

Look at Play, Arrange and Mix at 1180 × 720 and 1536 × 864, and at a phone size. Run `npm test`, then `npm run test:look`, which GitHub Actions does not run. For the desktop app, take pictures with `roadie --smoke 1 --shot` (see [Verification and CI Playbook](../workflows/verification-and-ci.md)). Add `window=visible` for what `open=` puts on top of Arrange: it is missing from the picture of a hidden window.

[^interface-doc]: Interface Rules
[^look-doc]: The Look
[^workspace-doc]: Workspace Layout and Clips
[^fits-doc]: How It Fits Together
[^viewport]: Browser Viewport Classes
[^phone-shell]: Browser Phone Shell
[^native-words]: Words of the Desktop Frame
[^web-pedals]: Browser Pedals
[^web-board]: Browser Pedalboard Styles
[^sound-line]: Browser Line under the Name of a Sound
[^guitar-status]: Browser Words for the Instrument
[^harmony]: Lessons
[^web-bar]: Browser Actions of Arrange
[^web-room]: Room at the Foot of Arrange
[^web-selection]: Browser Selection
[^tokens]: Browser Design Tokens
[^theme]: Desktop Theme
[^look-test]: Browser Colour Tests
[^web-workspace]: Browser Workspace Layout
[^native-files]: Desktop Files and Settings
[^web-search]: Browser Song Search
[^native-search]: Desktop Song Search
[^geometry]: Showroom Model Geometry
[^put-on]: What the Showroom Does to a Track
[^web-keys]: Keys of the Browser App
[^native-keys]: Keys of the Desktop App
[^ground-rules]: Browser Ground Rules
[^site-build]: Static Website Build and Validator
[^practice-guide]: Play a song guide
