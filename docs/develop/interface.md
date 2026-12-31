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

Both apps share one vocabulary: `Keep this sound`, `Save changes`, `Import sounds`, `Show all`, `Main` for master output volume, `Hands-free` for fret-remote and learned pedal controls, `Which song?`, `Sounds | Pedalboard`, `Neck | Keys | Learn`, `Session` for the top-bar live-session button, and `Invite people` for the panel heading before a session starts. A clip on the timeline is a `block` wherever a player can read it, and a `region` in code. `Section` means verse or chorus and nothing else, so the switch back from `MIDI learn` in `Layout` is called `Controls`. On macOS, shortcut hints use macOS modifier symbols.

Where a prompt offers a yes and a no, the affirmative action stands on the right.

Small intentional label differences between the desktop app and browser app are documented in the guide (for example `Feel` / `Automatic` vs `Pick feel` / `Auto`, `Bends` vs `Bend range`, `Song` vs `Songs`). Reuse existing terms rather than inventing new ones.

## The frame

- **Top line** (desktop and tablet): song button, rewind, play/stop, record, `Capture`, bar and beat, tempo with time signature, `Cycle`, `Click`, undo and redo, `Main` volume with meter.
- **Create** (browser app, desktop and tablet) has a frame of its own: the ways to the other views, `Showroom`, `Tuner`, `Songs and files`, `Ask Roadie` and `Session` in a column at the left, the form in the middle, the songs at the right, and the first line along the bottom. It asks before it replaces a song that has undo steps, and never replaces one that is being recorded. It says what it understood and what it cannot do.
- **Second line** (desktop and tablet): `Create | Play | Arrange | Mix` (`Create` in the browser app only), the open view's own controls (`Sounds | Pedalboard` in `Play`), `Showroom` (browser app), `Layout`, `Tuner`, `Session`, `Roadie`. Transient notices appear in the free space of the second line without covering controls.
- **Phone shell** (browser app on phones, `<= 799 px` wide or `<= 559 px` tall): **one pedal at a time**. From top to bottom:
  - One line with the song's name, bar and beat, Undo, and `More controls`, which opens the `Controls` sheet (tempo, time signature, record-start mode, `Cycle`, `Click`, Redo, `Main` volume, Extras, MIDI and guitar, `Create`, `Roadie`, `Showroom`, `Controller`, `Session`).
  - The pedal in front, and none of them while `Create` is open. In order: `Sounds`, `Play`, `Sliders`, `Pedalboard`, `Arrange`, `Mix`, `Tuner`. Each does one thing and has all the height for it. The first four share the name of the sound and its arrows, in the same place.
  - The names of the pedals. Previous and next buttons appear when the names do not fit. The active name stays in view as you swipe or use the arrow keys.
  - Three switches that never move: `Capture`, Play/Stop, Record (a long press chooses how recording starts).
  - In landscape the names stand in the first line and the switches at the right.
- **Swiping on a phone.** A swipe sideways brings the next pedal, and a tap on its name does the same. The neck, the keys, the timeline and the note editor keep every finger for themselves. Sliders and knobs let go of a finger that sets off sideways, and their value stays. So nothing on a pedal may need a sideways drag of its own: lists scroll up and down, and only a row of words that is too long scrolls sideways.
- **Record** opens its start options on a long press **or** when tapping the chevron beside it in **both** the desktop app and the browser app. The browser menu lists four flat choices (`Count me in`, `Count me in for two bars`, `Start when I play`, `Start at once`); the desktop popover offers the two modes (`Count me in`, `Start when I play`) plus a `Count-in` row (`None`, `1 bar`, `2 bars`).
- **Controller / guitar status** sits on the line above the playable surface: a connection lamp and device summary (for example `"Jamstik, mode III"` or the connected MIDI controller name), or one actionable sentence when nothing is connected. Tapping it opens the guitar sheet.
- **The guitar sheet** has four tabs — desktop app: `Guitar`, `Tuning and feel`, `Hands-free`, `Sound output`; browser app: `Guitar`, `Tuning and feel`, `Hands-free`, `Other guitars` (including `First channel`, `String order`, `Pick feel`, `Bend range` and MPE / aftertouch expression).
- **What you play stays visible**: in `Arrange` and `Mix`, a slim live neck strip with the detected chord and controller status sits along the foot whenever vertical height permits. On a phone lower than 868 px it makes room in `Arrange` for the names of the sections, when the song has any.
- **The count-in** overlays the view with one large beat number.

## Play

The inset display shows the patch name, with a description below it and large arrows beside it. See [workspace layout and clips](workspace.md). Below sit the sound list by category, the six macro sliders, and the playable surface chooser **`Neck | Keys | Learn`** along the bottom.

- **Neck and Keys** support multi-touch. On `Keys`, vertical touch position sets velocity, and in the browser **`Type to play`** toggles computer-keyboard note entry. On `Neck`, sliding along a string bends pitch smoothly, drawn as a sideways string deflection.
- **Learn** teaches chords, scales and modes. On desktop, **Horizontal** and **Vertical** share a lesson, fingering and note targets. The sound menu changes the armed track via `SetPreset`. **Listen** becomes **Stop example** during playback. **Long sustain** defaults to on and extends the chord or final tonic by 3.5 seconds. Individual fret taps stay at 0.32 seconds.
- A moved slider displays a reset arrow beside its readout and a small ring at the preset's saved position; tapping the readout resets it.
- A slider whose pedalboard unit is bypassed is dimmed and reads **`Off`** in place of its number; tapping `Off` re-engages the unit.
- While a recorded instrument pack loads in the background, a thin progress line notes that a modelled stand-in is playing.
- **Roadie Radio** pairs the **`Which song?`** search trigger and the 23 stations on the left with the station's curated chord, lead and bass sounds (with role, playing hint and **`Add drummer`**) on the right.

### Play a song

Keep one entry in Songs. The chooser offers the current song, saved songs and a local file. Catalogue suggestions require a matching file supplied by the player. Keep part, difficulty, speed, bar range, guide, input and corrections in setup. During play, give the moving cues, fixed playhead and instrument the room. Show count-in, timing, streak and progress near the music. Pause before changing settings. Results offer the weakest phrase and another run.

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

- Seven units stand left to right in signal order: **`Instrument`**, **`Leveler`**, **`Dirt`**, **`Amp`**, **`Motion`**, **`Echo`**, **`Space`**, with a live signal-chain readout along the foot (updating when `Pre` moves Echo and Space ahead of the amp). On phones the units stand one below the other in the same order.
- Each unit shows its header picker(s), parameter knobs and a 64 px footswitch ring carrying a warm status lamp:
  - **Instrument**: voice picker grouped by family (recorded packs first), **Tone** and **Sustain** knobs (or **Gain** and **Gate** for desktop `Your guitar`), and **Hear it** in place of a bypass switch.
  - **Leveler**: compressor character (`Optical`, `FET`, `Stomp`), input noise **Gate** (which stays active even when the leveler is bypassed) and **Amount**.
  - **Dirt**: 7 drive circuits (`Overdrive`, `Distortion`, `Fuzz`, `Boost`, `Transparent`, `Rodent`, `Octave fuzz`), **Amount** and **Tone** (or a dotted empty slot reading `Add dirt` when set to `None`).
  - **Amp**: independent **Amp** head (18 heads plus `None`), **Cab** (14 speaker cabinets plus `Matched` and `Direct`), **Mic** (6 placements, dimmed and bypassed when `Cab` resolves to `Direct`), and **Mod** (`Stock`, `Preamp boost`, `Hot-rod` on modelled heads), plus four knobs (**Gain**, **Bass**, **Middle**, **Treble**) that remain active even when `Amp` is `None`. In the browser app, an **`Info`** (`"About rig"`) button on the amp header opens a popover with sourced historical notes and links for the active head, cabinet and microphone, plus **`Open in Showroom`**.
  - **Motion**: 9 modulation types and **Amount** (or `Add motion` when `None`). Adding an effect turns it on automatically, raising a near-zero Motion slider to `40`.
  - **Echo**: 4 delay modes (`Tape`, `Analog`, `Digital`, `Reverse`), **Amount**, and a **`Pre` / `Post`** routing toggle (`shape.preEcho`) that places Echo and Space before or after the amp head.
  - **Space**: 5 reverb characters (`Studio`, `Spring`, `Plate`, `Hall`, `Shimmer`), **Reverb** and **Room**.
- Bypassed units dim their lamp and knobs and route the signal line around the footswitch ring; knobs remain adjustable while bypassed.
- Dragging vertically anywhere on a knob cell adjusts it smoothly without cutting sounding notes and shows live values (`dB` on Gate and EQ bands). One drag or footswitch tap is one Undo step.
- Number keys `1` to `6` toggle footswitches `Leveler` through `Space` while the board is visible (unless a menu or text field is open). Learned MIDI pedals, companion controllers and frets `15` to `20` on the A string toggle them from any view, raising a brief notice such as `"Echo off"` or `"No dirt in this sound"`.
- Two custom amplifier valves glow proportionally to **Gain** when the amp is active. All hardware shapes are original — never copies of commercial trade dress or brand colours.

**Your guitar** (desktop app only, `VoiceParams::Live`) routes a physical audio interface input through the pedalboard. Its footer shows the input device and level, or that live input is off; tapping opens the enable switch, input selector and speaker-feedback warning. Live input always starts **off** at launch so opening a song file can never activate a microphone silently.

### 3D Showroom and `ProfileStudio` (browser app)

**`Showroom`** in the browser's second line (or **`Open in Showroom`** from the Pedalboard's `Info` popover) opens `GuitarShowroom.tsx`:

- **13 tabs**: `Guitars`, `Basses`, `Drums`, `Keys`, `Strings`, `Trumpets`, `Sax`, `Flute`, `Amps`, `Cabs`, `Mics`, `FX`, and `My Profiles`.
- **33 procedural WebGL2 models** (`SHOWCASE_MODELS` in `apps/web/src/ui/showroom/geometry.ts`) rendered with interactive orbit/camera presets, paired with Smart Search across the 102-entry sourced gear encyclopedia (`crates/rh-dsp/presets/encyclopedia.json`) and locked `roadie-derivation/v1` hashes, metrics and `0..=100` comparison bars. Any item can be auditioned or equipped straight onto the armed track.
- **`ProfileStudio`** (`apps/web/src/ui/showroom/ProfileStudio.tsx`, under `My Profiles`) measures an uploaded audio clip or live microphone recording with the browser's deterministic acoustic profiler (`apps/web/src/core/measureProfile.ts`), recommends and builds a matched studio rig (`Pickup`, `Head` + `Mod`, `Cab` + `Mic`, `Drive` + `Comp`, `Echo` + `Space`), and imports or downloads reproducible `.rhprofile.json` (`roadie-derivation/v1`) and `.rhsound.json` files.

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

**Mix.** One channel strip per track with fader, peak/level meter, pan, `Space` send, word toggles for `Mute` and `Solo` with lamps, plus `Main` output against a shared dB scale on the left.

Guest tracks show the guest's name and a thin initial ring in their assigned session colour (chosen from a palette distinct from the six string colours).

### Export

`Separate tracks` in the desktop app and `Export separate tracks` in the browser app follow one set of words, which come from the core: `Track 2 of 5: Molasses Bass` while it works, and at the end how many files there are, which tracks were left out and whether all were turned down. `Cancel` is beside the count, at least 48 px high, and the keyboard reaches it. The result is all or nothing: no folder and no download before the last track is done. If another program keeps the finished folder from getting its name, the files stay where they were made and the notice says where. An empty song says `There is nothing in this song to export yet`, for the mix as well.

## Tuner

Replaces the active view while keeping the top navigation. Readable from two metres: detected note name in its string colour, cent offset (`"14 cents low"`) and plain action (`"Tighten"`). Beneath sit the six string scales (high `e` on top, matching the neck) with a central `"In tune"` band and per-string status (`"8 low"`, `"3 high"`, `"In tune"`, `"Not heard yet"`). Tapping a string locks focus to it. When in tune, the note, band and label turn to the warm lamp colour. Before a multi-channel guitar's switch position is known, the tuner asks for a few notes rather than guessing a string.

## Roadie

The corner button and S open local help beside the current view. A request can search the guide or operate the workstation. Sound design opens a separate page for a model and up to three ideas. The local conversation stays private.
On phones, use **Controls → Roadie** to open the full-width panel. Sound design includes starter prompts, provider setup, one-tap comparison and a way to restore the previous sound.

## Live session and Companion Controller

**The host's panel** (desktop app) opens on the right of any view, including beside the tuner.

- Before starting: **`Same Wi-Fi`** and **`Anywhere`**, each with one plain explanation, plus the host's display name. `Anywhere` asks permission before downloading or starting `cloudflared` the first time.
- While live, four tabs: `People`, `Same Wi-Fi`, `Anywhere`, `Settings`, with `End session` anchored at the foot (confirming only when guests are connected).
- Both invite tabs include a **`Controller`** switch (`"Phone or tablet as a pedalboard"`) that appends `&mode=controller` to the QR code and copied link. QR codes render dark modules on white with a four-module quiet zone aligned to integer device pixels.
- Each connected person shows their coloured initial ring, name, active sound or `"Controlling your rig"`, one-word link quality (`Good`, `Slow`, `Away`), and a role menu: **`Listen`**, **`Play`**, **`Play and change the song`**, **`Control rig`**, plus `Mute` and `Remove`.
- Knock banners (`"Ana wants to join"` or `"Ana wants to connect as a controller"`) appear in the second line's notice slot with `Not now` and `Let in`, covering neither transport nor neck and arming buttons after 0.6 s to prevent accidental double-taps.
- The `Session` button displays a live lamp and participant count.

**The guest's door and workstation** (`apps/web/src/ui/jam`):

- The door shows the glowing amp emblem, a name field, an optional **`Connect as a controller`** toggle (pre-selected when `&mode=controller` is in the URL), and `Join`.
- Regular player and listener guests see a streamlined top bar with the participant strip and `Leave`. Host-only capabilities — file open/save, audio export, `Capture`, `Sound design` and MIDI pedal learning — are omitted rather than shown disabled. Listener-only guests get a calm listening view. A silent guest browser displays a one-time notice that their notes play through the host's speakers.
- Without an invite link in the browser app, `Session` explains that live sessions are hosted from the desktop app.

**Companion Controller surface** (`apps/web/src/ui/controller/ControllerView.tsx`):

- Opens automatically when admitted to a live session with **`Control rig`** (`Rights::Control`), and can also be opened standalone locally in the browser app (for example via **`Controls`** -> **`Controller`** on phones). A paired controller owns no separate guest track and makes no audio on the phone; it mirrors `GuestView.armed` and `GuestView.tuner` and drives the host's rig and transport in real time (keeping screen wake lock active where supported).
- Header shows connection lamp and link status, previous/next armed track switcher (`1 / N`), live `Bar.Beat` and `BPM`, and `Leave` or `Exit`.
- Three full-viewport performance decks:
  1. **`Pedals`**: giant 6-stompbox grid (`Leveler`, `Dirt`, `Amp`, `Motion`, `Echo`, `Space`) with lamps and active model names, plus an expandable **`Tone & Rig`** drawer exposing all six macro sliders and quick `Dirt`, `Amp` and `Motion` selectors.
  2. **`Shortcuts`**: large current-sound banner with previous/next sound arrows, oversized stage pads for `Rewind`, `Play`/`Stop`, `Record`, `Capture`, `Undo`, `Redo`, `Cycle`, `Click`, **`Tap Tempo`**, **`Tuner`** and **`Panic`**, plus 6 quick recall pads switchable between **`Tracks`** and **`Sounds`**.
  3. **`XY Pad`**: full-screen dual-axis expression pad with pointer capture, quick axis-pair presets, arbitrary X/Y macro assignment, and **`Latch`** vs **`Spring`** (return-to-preset-neutral on release) modes.

## Hands-free on the instrument

- **Plug and play**: connecting a MIDI keyboard or guitar makes it active immediately, arms the first track with a ready sound, and auto-detects single-channel, multi-channel or MPE layout.
- **Capture** keeps a rolling five-minute buffer of recent playing so one tap turns an unrecorded idea into a region afterwards.
- **Start when I play** waits for the first note instead of counting in. **Cycle** overdubs a new layer on each pass while Undo peels back the latest pass without stopping.
- **Frets as buttons**: plucking the same high fret (`15`–`20`) twice rapidly on the low E or A string triggers transport, sound-stepping or pedalboard footswitch commands whenever surrounding context rules out musical notes, strums, scalar runs or string harmonics.
- **MIDI learn**: any external footswitch or CC knob can be taught to fire a `RemoteCommand` or sweep a macro slider.

## When something is missing or fails

- State plainly what happened, then what to do next, with one recovery button where helpful — no error codes, no blame.
- **No MIDI controller**: the status line above the neck says so and invites tapping the on-screen neck or keys.
- **Empty song**: `"Press record, or play something and tap Capture."`
- **Audio unavailable**: explains what failed and offers a retry button.
- **Crash during song restore**: the next launch leaves the crashing song closed and offers `Start empty` alongside `Open it anyway`.

## Accessibility

Every interactive control carries an accessible name for screen readers and is reachable by keyboard with a visible 2 px ivory focus ring. Colour is never the sole indicator: strings carry their note letters, bypassed controls read `Off`, and `In tune` is written out in words.
