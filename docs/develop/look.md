# The look: one surface

Both apps are drawn by these rules. What each control does and how it is worded lives in the [interface rules](interface.md). Sizes are in logical pixels:

- **Desktop**: `1400 px` and wider (first value) vs `1180–1399 px` (second value; wide windows shorter than `840 px` also step the neck pitch down slightly so everything fits without scrolling; what does not fit in windows lower than that is described under [Frame](#frame)).
- **Tablet / narrow window** (browser app, `800–1179 px`): keeps the desktop two-row frame with tighter side margins (`24 / 20 px`), a narrower track rail (`224 px`) and a `68 px` nut.
- **Phone** (browser app, `<= 799 px` wide in portrait or `<= 559 px` tall in landscape): switches to a compact mobile type scale, safe-area margins, full-width sheets (`100vw`) and the one-pedal layout below, while preserving the `48 px` minimum touch target.

The window is one sheet of deep slate enamel, like the faceplate of a studio amplifier. Nothing sits inside decorative cards. Elements align to one shared left text edge by space and typography. Only music has a filled body: regions (called `blocks` in the player guide), notes and played strings. Controls are lines, words and glyphs.

Tokens live in one place per app: [`apps/native/src/theme.rs`](../../apps/native/src/theme.rs) and [`apps/web/src/ui/tokens.css`](../../apps/web/src/ui/tokens.css). The website and the gear kit take theirs from [the design system](design-system.md), whose colours for the stage are the same ones. One page of the website shows all of it: [the design page](https://getroadie.cloud/design/).

## Rules

1. **No boxes.** Filled surfaces are limited to: an open menu or popover, a text field, the patch display, a timeline region (`block`), a white QR code tile, and at most one primary filled action button (rule 6). The browser app makes two exceptions on purpose: Play and Record are solid keys, and in **Play a song** the secondary buttons have a solid face, so that nobody takes a lane or a caption for a button.
2. **One lamp.** A small warm amber light means "on" (`Cycle`, `Click`, an active footswitch, a connected MIDI controller, the current sound, an active live session). It means nothing else.
3. **Where you are** is `ivory` text with a 2 px `ivory` underline in every chooser: `Play | Arrange | Mix`, `Sounds | Pedalboard`, sound categories, `Neck | Keys | Learn`, pinned-song parts, session tabs, Companion Controller tabs (`Pedals | Shortcuts | XY pad`), the names of the pedals on a phone (`Create | Sounds | Play | Sliders | Pedalboard | Arrange | Mix | Tuner`), and the kinds of gear on the page `gear/` of the website. Unselected destinations use `choice`. Never a pill, never a lamp.
4. **Deeds** (actions such as `Roadie`, `Layout`, `Showroom`, `Tuner`, `Session`, `Add drummer`, `Edit`, `Duplicate`) are `ivory` words preceded by a small glyph. `Roadie` has its pick there instead of a glyph. Controls that open a menu end with a chevron. Navigation tabs never carry glyphs, so a destination is distinguishable from an action at a glance.
5. **Record red is only for recording.** String colours belong exclusively to strings and the notes played on them.
6. **At most one filled ivory button** on screen at a time, reserved for the primary answer Roadie is waiting on (`Let in`, `Copy the link`, `Ask`). Secondary answers are outlined.
7. **Immediate touch feedback**: `touch` background with 8 px radius, fading out over 120 ms on release. Keyboard focus is a 2 px `ivory` outline.
8. **Thin strokes, generous targets**: drawn lines may be hairline-thin, but touch hitboxes are at least 48 px — and 64 px for primary transport controls, pedalboard footswitches and sound-stepping arrows — verified with zero overlaps.
9. **Typography**: Barlow is for reading, Barlow Semi Condensed is for controls, and monospace is reserved for content hashes and technical identifiers. SemiBold appears only on what is sounding right now (live chord symbol and note letters on active strings).

## Colours

| Token | Value | Use |
|---|---|---|
| `top`, `ground`, `low` | `#212726` `#1b201f` `#161a1a` | Window vertical gradient; flat `ground` where banding would show |
| `ivory` | `#f1ece0` | Names, deeds, values, handles, playhead, selection |
| `choice` | `#c3c9c5` | Unselected tabs, sounds, categories, views |
| `quiet` | `#a3aaa7` | Descriptions, second lines, meters, unstringed notes |
| `engraved` | `#707a77` | Drawn but inactive: slider tracks, unlit lamps, knob rings, bypassed signal lines, disabled controls (never for body copy) |
| `hair` | `#46504d` | Fret wires, bar lines, dividers |
| `body` | `#2a3130` | Timeline regions (`blocks`), text fields |
| `touch` | `#37403e` | Active touch highlight, open menus, selected region |
| `lamp`, `halo` | `#ffc774` `#ff9a3c` | Active / "on" indicator |
| `record` | `#ff4b40` | Recording state only |
| `strings 6 to 1` | `#f0685b` `#f39b43` `#e9d251` `#62c684` `#54a8ee` `#b68bf5` | Low E (string 6) to high e (string 1) |

String at rest: 42% mixed into `ground`. Recorded note: 90% string colour (10% ground). Sounding or selected note: pure string colour with `low` letter label. Subtle studio undertones in the browser (`walnut`, `anodized`, `brass`, and `ai-signal` inside the `Sound design` drawer) stay subordinate to this palette.

### Create only

`Create` is darker than the rest, so that the covers of the songs and one warm button are what is seen. It has its own tokens in `tokens.css`: `night`, `night-raised` and `night-line` for surfaces, `spark` for the `Create` button, which is the one filled button of rule 6, and `cover-1` to `cover-6`. What is chosen there has a heavier edge as well as another colour. None of these are used in other views.

### Roadie, the pick

The assistant is a guitar pick with a dark window for its eyes, and nothing else: no hair, no clothes, no limbs. It stands in the top right corner before the word `Roadie`, larger in its panel, and in place of a glyph wherever a button opens that panel. It never lies over the neck, the timeline or a control. Its colours are the `pick-` tokens in `tokens.css`; the shapes are in [`pickLook.ts`](../../apps/web/src/ui/ai/pickLook.ts). The desktop app draws it too, with the resting face only ([`pick.rs`](../../apps/native/src/ui/frame/pick.rs)).

It makes five faces, the newest reason first: glad after it changed something or while new sounds wait to be tried, speaking after it only answered, looking down while somebody writes to it, nodding while the song plays, and otherwise resting. A command that was refused is an answer, not a success. With reduced motion the faces change and nothing moves.

### Extras

What is described here is the usual look. Two things can be switched on in **Layout** and are off at first: a graphite look, which is the same tokens with other values, and the band, a stage with a roadie for each track. The band has colours of its own, the `band-` and `dye-` tokens, which appear nowhere else. See [extras](extras.md).

## Type

| Element | Font | Desktop `>= 1400 px` / `1180–1399 px` | Phone (`<= 799 px` or `<= 559 px` tall) |
|---|---|---|---|
| Patch display | Barlow Medium | `36` down to `16`, one line | `36` down to `16` |
| Tuner note | Barlow Regular | Desktop app `300 / 236`, octave `44`; browser app at most `420 / 236`, on tablets `200` | `220`, also in windows lower than `720 px` |
| Bar and beat | Semi Condensed Medium, tabular digits | `54 / 46` (room for `128.4`) | `20` |
| Chord | Semi Condensed SemiBold | `44 / 38` above the neck (shown once per screen); in the browser app `22` where the neck is narrower than `560 px`, such as on a tablet beside Roadie | `22`; on a neck narrower than `720 px` it takes the place of the state of the instrument for as long as it sounds |
| Sheet / panel title | Barlow Medium | `30 / 26` | `22` |
| Sounds in list | Barlow Regular, current Medium | `25 / 22` | `19` |
| Track / song / person item | Barlow Medium | `20 / 18` | `17` |
| Views | Semi Condensed Medium | `20` | `17` |
| Other controls | Semi Condensed Medium | `18`, dense rows `17` | `16`, dense rows `15` |
| Descriptions / blurbs | Barlow Regular | `20 / 18` | `15` |
| Second lines, scale numbers | Barlow Regular | `15`, nothing smaller | `15`, nothing smaller |

On phones the number beside the tuner note is `34` to `56 px` upright and at most `48 px` in landscape, and a long word gets smaller until it fits.

## Frame

| Measure | Desktop `>= 1400 px` / `1180–1399 px` | Tablet `800–1179 px` | Phone `<= 799 px` or `<= 559 px` tall |
|---|---|---|---|
| Left text edge / right margin | `48 / 36` left, `40 / 28` right | `24` left, `20` right | `max(16 px, safe-area-inset-left / right)` |
| Top chrome | Top bar `72 / 70` (centre `40 / 38`), second row `52 / 50` (centre `100 / 96`) | Same two rows: top bar `72` in windows at least `900 px` tall, otherwise `62` (`58` below `960 px` wide); second row `50` (`48` below `960 px` wide) | Single `56 px` top bar (`48 px` short landscape) + `safe-area-inset-top` |
| Names of the pedals | None (views live in second row) | None | `48 px` line under the pedal; in the first line in landscape |
| Footswitches | None (transport in top bar) | None | `80 px` + `safe-area-inset-bottom`; an `88 px` column at the right in landscape |
| Side panel / sheet width | Panel `440 / 400`, sheet `640` | Panel `400`, sheet `640` | `100vw` full-width bottom/side sheets |
| Arrange track rail / neck nut | Rail `328 / 270`, nut `100 / 84` | Rail `224`, nut `68` | Rail `144` (collapsible), nut `46` |
| String pitch (play / with board) | `44 / 36` (`38 / 32` with board); in the browser app always as with the board in windows lower than `720 px` | `36` (`32` with board), closer in windows up to `740 px` high, and `60` in upright ones from `1000 px` high | `30` (`28` with board; `28 / 26` in short landscape); at least `24` in a lesson |

Use **Layout** to move the transport and view rows to the bottom. See [workspace layout and clips](workspace.md).

Where a window of the browser app is too low for the pedalboard, or for the pedalboard and a song, what stands above the neck scrolls, also with a finger on the board. The neck keeps its place.

Lamps hang in the left margin outside the shared text edge. No divider lines or background boxes separate the top rows.

Controller status sits on the line immediately above the neck. In `Arrange` and `Mix`, a thin 72 px live neck strip with the detected chord and controller status sits at the foot when vertical space allows.

## Parts

- **Sliders**: 1.5 px `engraved` track, 2.5 px `ivory` active travel, `40 × 5 px` `ivory` handle with 6 px clearance above and below; the entire column is draggable. Modified values show a reset glyph beside the number and a 4 px ring at the preset's saved position. Bypassed units render `engraved` with `Off` in place of the number. In the desktop app's Mix the reset sign stands inside the ring of the knob, because there is no room beside the number when there are many tracks. A fader has no sign there: its number leads to `Back to 0 dB`.
- **A pedal on a phone**: the view is one chassis plate (`chassis-face`, `chassis-bevel`, corners `18 px`) on a darker board, `8 px` from the edges of the window. `4 px` of its neighbours show at both sides. While a finger moves it, the next plate shows its name in `quiet`. It settles in 160 ms; with reduced motion the pedal changes at once. In very low windows, and on upright phones lower than `640 px`, everything on a pedal keeps the height it needs, and the pedal scrolls. Below it Play and Record have the same solid faces as on larger screens, in the same place under every pedal.
- **Play and Record** (browser app): a face of `56 px` with corners of `8 px` in a target of `64 px`, or as high as the top bar on a tablet, with `8 px` at both sides of Play. Play is `ivory` and turns to the colour of the lamp while the song runs, count-in included. Record is a dark key with a red glyph. It has a red edge while it counts in or waits, and fills with `record` red while a take is recorded.
- **Knobs**: 270-degree arc (`r = 27 / 22`, `52 px` cell on smaller screens and phones), 1.5 px ring, 2.5 px `ivory` active arc. In the browser app the number stands in the middle, `15` to `17 px` and without its unit, and a pointer goes from `0.74 r` to the ring. The number is `quiet` while it is the sound's own. Once it has been changed it is `ivory`, a reset glyph stands below it in the opening of the ring, and a small ring marks the sound's own value. In the desktop app the pointer begins at `0.3 r` and the value stands below the ring. Bipolar knobs (`Bass`, `Middle`, `Treble`, `Pan`) centre at twelve o'clock.
- **Faders**: `48 × 7 px` handle; meters dimmer than the handle; one shared dB scale on the left. `Mute` and `Solo` are words paired with a lamp.
  - Browser app: channel strips cap at 328 px wide and narrow down to 96 px as track count grows, to 128 px where the desk is lower than 540 px and to 178 px where it is lower than 364 px, because dials and words always stand beside the fader there. Beyond that they scroll horizontally. Below 136 px `Pan` stands above `Space` and `Mute` above `Solo`. A small reset arrow stands at a changed number.
  - Desktop app: the strips stand up to 324 px apart, and what is in them ends at 200 px. The scale begins at +6. From 184 px the knobs stand beside the fader, and below 152 px `Mute` stands above `Solo`.
- **Neck**: string gauges `3.4, 2.9, 2.4, 1.9, 1.5, 1.2 px`; fret wires in `hair`, thinner than every string; open-string letters in string colours. Fretted notes draw a `0.38 × pitch` disc carrying the note letter. Only the vibrating segment from finger to bridge illuminates and oscillates up to `0.35 × pitch` with loudness, standing still when `prefers-reduced-motion` is set.
- **Pedalboard**: units sit along one horizontal signal line, in the browser app in windows from about 1024 px; upright tablets have two such lines. Each footswitch is an `r = 19` ring with a centred lamp; when bypassed, the signal line arcs over it in a semicircle. In the browser app the lamp is dark and the line arcs over the ring for an effect that stands at 0 too. Empty `Dirt` or `Motion` slots show a dotted ring with `Add dirt` or `Add motion`. Two 112 px valves stand free in the `Amp` unit where there is room for them, and glow with `Gain`.
- **Arrange**: timeline regions (`blocks` in the guide) use `body` fill with a clear title patch, notes in string colours, drum hits as upright ticks, brightness scaled by velocity. Selected regions switch to `touch` fill with a 1.5 px `ivory` outline and edge grips. `Cycle` is a single `lamp`-coloured bar between musical repeat signs with 48 px grab zones at each end. Selected region actions sit in a single row at the foot (`Delete` isolated at the far right), replaced by note-editing actions when the lower-half piano-roll editor is open.
- **Tuner**: oversized note name in its string colour, cent offset on the left, tuning direction on the right, and the six strings below as the sole scale with a central `"In tune"` band and animated string windings that settle still when in tune. In the browser app the mark of the string that is tuned is the largest, `12` to `16 px` in radius, on clear ground: the windings end `8 px` before it. In tune, note and word also get the glow of a lit lamp, so that they change in brightness as well. On phones the string keys stand below the scale, in landscape and in windows lower than `720 px` at its left. In landscape the settings have two columns, and on every phone they end above Play and Record.
- **Text fields**: `body` fill, 1 px `engraved` border, 6 px radius, 2 px `ivory` focus ring.
- **People**: initial letter inside a thin ring of the participant's assigned colour, echoed on their track header.
- **Menus and popovers**: `touch` fill, 8 px radius, soft elevation shadow, 48 px row height.
- **Count-in and recording**: full-height `ivory` beat numeral on `ground`; during active recording, the bar counter and a 3 px line along the top window edge turn `record` red.

## Why it is like this

A player reads the screen from a metre and a half away with both hands on an instrument. Hierarchy therefore comes from scale and contrast — the sound name, active strings and bar counter — rather than borders or chrome. Keeping colour scarce lets string colours and the single warm lamp read effortlessly in peripheral vision. Before adding a border, a second accent colour or a glow, try adding space first.

## Motion

Motion appears only as direct feedback or live sound: 120 ms for touch releases, 160 ms for menus and sheets, plus vibrating strings, level meters, the playhead, the tuner needle and optional interactive 3D orbit in the Showroom (which honours `prefers-reduced-motion`). Nothing animates gratuitously on its own.
