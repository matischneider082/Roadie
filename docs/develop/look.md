# The look

Both apps are drawn by these rules, as one surface. What each control does and how it is worded stands in the [interface rules](interface.md).

Each point is one rule, and behind it stands its reason or how far it goes. What is in bold is on the screen, word for word. Code style is for names in the source, such as tokens, and for the values of colours. Where a heading or the beginning of a point names one app, what follows holds for that app alone.

The window is one sheet of deep slate enamel, like the faceplate of a studio amplifier.

- Nothing sits inside decorative cards. Space and type line everything up on one shared left edge of the text.
- Only music has a filled body: the blocks on the timeline, which are `region` in the code, notes, and strings that are played.
- Controls are lines, words and glyphs.

Sizes are in logical pixels. Where two values stand with a stroke between them, the first is for computers from 1400 px on, and the second for 1180 to 1399 px.

| Window | Width | What it changes |
|---|---|---|
| Computer | 1180 px and wider | In wide windows lower than 840 px the strings of the neck stand a little closer, so that everything fits without scrolling. What does not fit in windows lower than that is under [Frame](#frame) |
| Tablet, or a narrow window of the browser app | 800 to 1179 px | The two rows at the top stay, with narrower margins (24 and 20 px), a narrower rail for the tracks (224 px) and a nut of 68 px |
| Phone, in the browser app | 799 px and narrower, or on its side 559 px and lower | A smaller scale of type, margins for the safe area, sheets over the full width (`100vw`), and one pedal at a time. What a finger touches stays at least 48 px |

Every colour and size is a token, and each app has its tokens in one place: [`theme.rs`](../../apps/native/src/theme.rs) and [`tokens.css`](../../apps/web/src/ui/tokens.css). The website and the gear kit take theirs from [the design system](design-system.md), whose colours for the stage are the same ones. All of it can be seen on one page of the website, [the design page](https://getroadie.cloud/design/).

## Rules

1. There are no boxes. Filled are only an open menu or small panel, a text field, the display with the name of the sound, a block on the timeline, the white tile of a QR code, and the one filled button of rule 6.
   - Browser app: two exceptions are made on purpose. Play and Record are solid keys, and in **Play a song** the secondary buttons have a solid face, so that nobody takes a lane or a caption for a button.
2. There is one lamp. A small warm amber light means “on”: **Cycle**, **Click**, a footswitch that is on, a MIDI controller that is connected, the sound in use, a live session that is running. It means nothing else.
3. Where you are is `ivory` text with an `ivory` line of 2 px below it, in every chooser. It is never a pill and never a lamp. What is not chosen has the colour `choice`. The choosers are:
   - the views, **Play**, **Arrange** and **Mix**, and in **Play** the choice between **Sounds** and **Pedalboard**,
   - the kinds of sound, the parts of a pinned song, and **Neck**, **Keys** and **Learn**,
   - the tabs of a session, and those of the stage controller, **Pedals**, **Shortcuts** and **XY pad**,
   - the names of the pedals on a phone, **Create**, **Sounds**, **Play**, **Sliders**, **Pedalboard**, **Arrange**, **Mix** and **Tuner**,
   - and the kinds of gear on the page `gear/` of the website.
4. A deed is an `ivory` word with a small glyph before it, such as **Roadie**, **Layout**, **Showroom**, **Tuner**, **Session**, **Add drummer**, **Edit** and **Duplicate**.
   - **Roadie** has its pick there instead of a glyph.
   - A control that opens a menu ends with a chevron.
   - Places to go to never have a glyph, so that a place and a deed can be told apart at a glance.
5. Record red is only for recording. The colours of the strings belong only to the strings and to the notes that are played on them.
6. At most one filled `ivory` button is on the screen at a time. It is the answer that Roadie is waiting for, such as **Let in**, **Copy the link** or **Ask**. Other answers have an outline.
7. What is touched answers at once, with the background `touch` and corners of 8 px. It fades in 120 ms after the finger has left. What has the focus of the keyboard has an outline of 2 px in `ivory`.
8. Strokes are thin and targets are generous. A line may be drawn as thin as a hair, but what a finger has to hit is at least 48 px. For the main controls of the transport, the footswitches of the pedalboard and the arrows that step through the sounds it is 64 px. No two targets overlap.
9. Barlow is for reading, and Barlow Semi Condensed is for controls. Monospace is only for hashes and technical names. SemiBold is only for what sounds right now: the name of the chord, and the letters of the notes on strings that sound.

## Colours

| Token | Value | Use |
|---|---|---|
| `top`, `ground`, `low` | `#212726` `#1b201f` `#161a1a` | The window from top to bottom. `ground` alone where bands would show |
| `ivory` | `#f1ece0` | Names, deeds, values, handles, the playhead, what is selected |
| `choice` | `#c3c9c5` | Tabs, sounds, kinds and views that are not chosen |
| `quiet` | `#a3aaa7` | Descriptions, second lines, meters, notes that belong to no string |
| `engraved` | `#707a77` | What is drawn but not active: the tracks of sliders, dark lamps, the rings of knobs, the line of the signal past a unit that is off, controls that are switched off. Never text to read |
| `hair` | `#46504d` | Fret wires, bar lines, dividing lines |
| `body` | `#2a3130` | Blocks on the timeline, text fields |
| `touch` | `#37403e` | What is touched, open menus, a selected block |
| `lamp`, `halo` | `#ffc774` `#ff9a3c` | What is on |
| `record` | `#ff4b40` | Recording, and nothing else |
| `string-6` to `string-1` | `#f0685b` `#f39b43` `#e9d251` `#62c684` `#54a8ee` `#b68bf5` | The strings, from the low E to the high e |

- A string at rest has 42 % of its colour, mixed into `ground`.
- A recorded note has 90 % of the colour of its string, and 10 % of `ground`.
- A note that sounds or is selected has the pure colour of its string, and its letter is in `low`.
- Browser app: a few quiet tones of a studio, `walnut`, `anodized` and `brass`, and `ai-signal` inside **Sound design**, stay behind these colours.

### Create only

- **Create** is darker than the rest, so that the covers of the songs and one warm button are what is seen.
- It has tokens of its own in `tokens.css`: `night`, `night-raised` and `night-line` for surfaces, `spark` for the button **Create**, which is the one filled button of rule 6, and `cover-1` to `cover-6`. No other view uses them.
- What is chosen there has a heavier edge as well as another colour.

### Roadie, the pick

- The assistant is a guitar pick with a dark window for its eyes, and nothing else: no hair, no clothes, no limbs.
- It stands in the top right corner before the word **Roadie**, larger in its panel, and in place of a glyph wherever a button opens that panel.
- It never lies over the neck, the timeline or a control.
- Its colours are the `pick-` tokens in `tokens.css`. Its shapes are in [`pickLook.ts`](../../apps/web/src/ui/ai/pickLook.ts).
- Desktop app: it has the resting face only ([`pick.rs`](../../apps/native/src/ui/frame/pick.rs)).

It makes five faces, and the newest reason comes first.

- It is glad after it changed something, or while new sounds wait to be tried.
- It speaks after it only answered. A command that was refused is an answer, and not a success.
- It looks down while somebody writes to it.
- It nods while the song plays.
- Otherwise it rests.
- With reduced motion the faces change and nothing moves.

### Extras

What is described on this page is the usual look. Two things can be switched on in **Layout**, and are off at first. More about them is under [extras](extras.md).

- The graphite look is the same tokens with other values.
- The band is a stage with a roadie for each track. It has colours of its own, the `band-` and `dye-` tokens, which appear nowhere else.

## Type

| Element | Font | Computer | Phone |
|---|---|---|---|
| Name of the sound | Barlow Medium | 36 down to 16, in one line | 36 down to 16 |
| Note in the tuner | Barlow Regular | Desktop app 300 / 236, with the octave in 44. Browser app at most 420 / 236, and 200 on tablets | 220, also in windows lower than 720 px |
| Bar and beat | Semi Condensed Medium, with digits of one width | 54 / 46, with room for 128.4 | 20 |
| Chord | Semi Condensed SemiBold | 44 / 38 above the neck, once on a screen. Browser app: 22 where the neck is narrower than 560 px, such as on a tablet beside Roadie | 22. On a neck narrower than 720 px it takes the place of the state of the instrument for as long as it sounds |
| Titles of sheets and panels | Barlow Medium | 30 / 26 | 22 |
| Sounds in the list | Barlow Regular, the one in use Medium | 25 / 22 | 19 |
| Tracks, songs and people | Barlow Medium | 20 / 18 | 17 |
| Names of the views | Semi Condensed Medium | 20 | 17 |
| Other controls | Semi Condensed Medium | 18, in dense rows 17 | 16, in dense rows 15 |
| Descriptions | Barlow Regular | 20 / 18 | 15 |
| Second lines, numbers on scales | Barlow Regular | 15, and nothing smaller | 15, and nothing smaller |

On phones the number beside the note in the tuner is 34 to 56 px upright and at most 48 px on its side. A long word gets smaller until it fits.

## Frame

| Measure | Computer | Tablet | Phone |
|---|---|---|---|
| Left edge of the text, right margin | 48 / 36 left, 40 / 28 right | 24 left, 20 right | 16 px, or as much as the safe area needs (`safe-area-inset-left` and `-right`) |
| Rows at the top | Top line 72 / 70, its middle at 40 / 38. Second line 52 / 50, its middle at 100 / 96 | The same two. Top line 72 in windows from 900 px high, otherwise 62, and 58 below 960 px wide. Second line 50, and 48 below 960 px wide | One line of 56 px, or 48 px on its side, and `safe-area-inset-top` above it |
| Names of the pedals | None: the views stand in the second line | None | A line of 48 px under the pedal. On its side they stand in the first line |
| Footswitches | None: the transport is in the top line | None | 80 px and `safe-area-inset-bottom`. On its side a column of 88 px at the right |
| Width of panels and sheets | Panel 440 / 400, sheet 640 | Panel 400, sheet 640 | Sheets from below or from the side, over the full width (`100vw`) |
| Rail of the tracks in **Arrange**, and nut of the neck | Rail 328 / 270, nut 100 / 84 | Rail 224, nut 68 | Rail 144, which can be folded away, nut 46 |
| From string to string | 44 / 36, and 38 / 32 beside the pedalboard. Browser app: always as beside the pedalboard in windows lower than 720 px | 36, and 32 beside the pedalboard. Closer in windows up to 740 px high, and 60 in upright ones from 1000 px high | 30, and 28 beside the pedalboard. On its side 28 and 26. At least 24 in a lesson |

- **Layout** can move the transport and the row of the views to the bottom. See [workspace layout and clips](workspace.md).
- Browser app: where a window is too low for the pedalboard, or for the pedalboard and a song, what stands above the neck scrolls, also with a finger on the board. The neck keeps its place.
- Lamps hang in the left margin, outside the shared edge of the text.
- No dividing line and no filled ground separates the rows at the top.
- The state of the MIDI controller stands on the line right above the neck.
- In **Arrange** and **Mix** a thin live strip of the neck, 72 px high, lies at the foot where the height allows it, with the chord that sounds and the state of the controller.

## Parts

### Sliders

- The track is 1.5 px in `engraved`, and what is active of it 2.5 px in `ivory`.
- The handle is 40 × 5 px in `ivory`, with 6 px free above and below it. The whole column can be dragged.
- A value that was changed shows a reset glyph beside its number, and a ring of 4 px at the place that is saved with the sound.
- A slider whose unit is switched off is drawn in `engraved`, with **Off** in place of the number.
- Desktop app: in **Mix** the reset sign stands inside the ring of the knob, because there is no room beside the number when there are many tracks. A fader has no sign there. Its number leads to **Back to 0 dB**.

### A pedal on a phone (browser app)

- The view is one plate of a chassis (`chassis-face`, `chassis-bevel`, corners of 18 px) on a darker board, 8 px from the edges of the window. At both sides 4 px of its neighbours show.
- While a finger moves it, the next plate shows its name in `quiet`. It settles in 160 ms. With reduced motion the pedal changes at once.
- In very low windows, and on upright phones lower than 640 px, everything on a pedal keeps the height it needs, and the pedal scrolls.
- Below it Play and Record have the same solid faces as on larger screens, in the same place under every pedal.

### Play and Record (browser app)

- The face is 56 px with corners of 8 px, in a target of 64 px, or as high as the top line on a tablet. Play has 8 px at both sides.
- Play is `ivory`. It turns to the colour of the lamp while the song runs, and while it counts in.
- Record is a dark key with a red glyph. It has a red edge while it counts in or waits, and is filled with `record` while a take is recorded.

### Knobs

- The arc has 270 degrees and a radius of 27 / 22. On smaller screens and phones the cell is 52 px.
- The ring is 1.5 px, and what is active of it 2.5 px in `ivory`.
- A knob that goes both ways (**Bass**, **Middle**, **Treble** and **Pan**) has its middle at twelve o’clock.
- Browser app:
  - The number stands in the middle, 15 to 17 px and without its unit. A pointer goes from 0.74 of the radius to the ring.
  - The number is `quiet` while it is the sound’s own. Once it was changed it is `ivory`, a reset glyph stands below it in the opening of the ring, and a small ring marks the value of the sound.
- Desktop app: the pointer begins at 0.3 of the radius, and the value stands below the ring.

### Faders

- The handle is 48 × 7 px, and the meters are dimmer than it.
- One scale in dB at the left is for all.
- **Mute** and **Solo** are words with a lamp.
- Browser app:
  - A strip is at most 328 px wide, and gets narrower as tracks are added, down to 96 px. Where the desk is lower than 540 px it stops at 128 px, and where it is lower than 364 px at 178 px, because there the knobs and the words always stand beside the fader. After that the strips scroll sideways.
  - Below 136 px **Pan** stands above **Space**, and **Mute** above **Solo**.
  - A small reset arrow stands at a number that was changed.
- Desktop app:
  - The strips stand up to 324 px apart, and what is in them ends at 200 px.
  - The scale begins at +6.
  - From 184 px on the knobs stand beside the fader. Below 152 px **Mute** stands above **Solo**.

### Neck

- The strings are 3.4, 2.9, 2.4, 1.9, 1.5 and 1.2 px thick. The fret wires are in `hair`, and thinner than every string.
- The letters of the open strings have the colours of the strings.
- A note on a fret is a disc with its letter. Its radius is 0.38 of the way from string to string.
- Only the part of a string that sounds lights up, from the finger to the bridge. It swings with the loudness, by up to 0.35 of the way to the next string. With `prefers-reduced-motion` it stands still.

### Pedalboard

- The units stand along one level line of the signal. Browser app: in windows from about 1024 px. Upright tablets have two such lines.
- A footswitch is a ring with a radius of 19 and a lamp in its middle. When the unit is off, the line of the signal goes over it in a half circle.
- Browser app: for an effect that stands at 0 the lamp is dark and the line goes over the ring, too.
- An empty place for dirt or motion shows a dotted ring with **Add dirt** or **Add motion**.
- Two valves of 112 px stand free in the unit **Amp** where there is room for them, and glow with **Gain**.

### Arrange

- A block is filled with `body` and has a clear place for its title. Its notes have the colours of the strings, hits of the drums are upright ticks, and a louder note is brighter.
- A selected block is filled with `touch`, and has an outline of 1.5 px in `ivory` and grips at its edges.
- **Cycle** is a single bar in the colour `lamp` between two repeat signs, with 48 px at each end to take hold of.
- What can be done with the selected block stands in a single row at the foot, with **Delete** apart at the far right. The tools for notes take its place while the note editor is open in the lower half.

### Tuner

- The name of the note is very large and in the colour of its string. How far off it is stands at its left, and which way to turn at its right.
- The six strings below it are the only scale, with one band **In tune** in the middle. Their windings are drawn moving, and come to rest in tune.
- Browser app:
  - The mark of the string that is tuned is the largest, with a radius of 12 to 16 px, on clear ground. The windings end 8 px before it.
  - In tune, the note and the word also get the glow of a lit lamp, so that they change in brightness as well.
  - On phones the keys of the strings stand below the scale. On a phone on its side, and in windows lower than 720 px, they stand at its left.
  - On a phone on its side the settings have two columns. On every phone they end above Play and Record.

### Text fields

- They are filled with `body`, with an edge of 1 px in `engraved` and corners of 6 px. The ring of the focus is 2 px in `ivory`.

### People

- Each is an initial in a thin ring in their own colour. It stands at the head of their track as well.

### Menus and small panels

- They are filled with `touch`, with corners of 8 px, a soft shadow and rows of 48 px.
- Browser app: what is dangerous, such as **Delete**, stands apart at the end, below a line.

### High contrast (browser app)

Some people let their system replace all colours with a few strong ones (`forced-colors`).

- Words, grounds and edges then take the colours of the system. Lamps, the lines of sliders and knobs, and every layer over the page have to follow, because a browser does not know what they mean. It leaves out gradients, so such a layer needs a plain ground of its own.
- The neck, the keys, the timeline and the meters keep our colours and our ground, because there a colour says something.

### Count-in and recording

- The beat of the count-in is a number in `ivory` on `ground`, over the full height.
- While something is recorded, the bar counter and a line of 3 px along the upper edge of the window turn to `record`.

## Why it is like this

A player reads the screen from a metre and a half away, with both hands on an instrument. So size and contrast say what matters, which is the name of the sound, the strings that sound and the bar, and not borders or ornaments. Colour is scarce, so that the colours of the strings and the single warm lamp are seen from the corner of the eye.

Before you add a border, a second accent colour or a glow, try more space first.

## Motion

- Something moves only as an answer to a touch, or because something sounds. Nothing moves by itself for show.
- A touch fades in 120 ms. Menus and sheets take 160 ms.
- Strings that sound, meters, the playhead and the needle of the tuner move.
- In the **Showroom** the models can be turned. That follows `prefers-reduced-motion`.
