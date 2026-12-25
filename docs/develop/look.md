# The look: one surface

Both apps are drawn by these rules. What the parts do and how they are worded is in the [interface rules](interface.md). Sizes are in logical
pixels. Where a size has two values, the first is for windows 1400 px and wider and the second for smaller ones.

The window is one sheet of deep slate enamel, like the front of a small amplifier. Nothing sits in a box. Things are placed by one shared left edge,
by space and by type. Only music has a body: regions, notes and played strings are the only filled things. Controls are lines, words and glyphs.

The colours are tokens in one place for each app: `apps/native/src/theme.rs` and `apps/web/src/ui/tokens.css`. The website has its own in
`site/assets/style.css`.

## Rules

1. **No boxes.** Allowed are only: a menu or popover, a text field, a region, the QR code on white, and the one filled answer (rule 6).
2. **One lamp.** A small warm light means "on" (Cycle, Click, a footswitch, the guitar is connected, the current sound, a live session). It means nothing else.
3. **Where you are** is ivory with a 2 px ivory line under the word, in every chooser (Play Arrange Mix, Sounds Pedalboard, categories, Neck Keys, parts
   of a pinned song, session pages). Where you could go is `choice`. Never a pill, never a lamp.
4. **Deeds** (things that act: Ask for a sound, Tuner, Session, Add drummer, Edit, Duplicate ...) are ivory words with a small glyph before them.
   Whatever opens a menu has a chevron after it. Tabs never have a glyph. So a place can be told from a deed at once.
5. **Record red is only for recording.** String colours are only for strings and what they played. Nothing else has a colour.
6. **One filled ivory button at most** on a screen, for the answer the app is waiting for (Let in, Copy the link, Ask). A second answer is outlined.
7. Everything answers a touch at once: `touch` colour behind it, radius 8, fading in 120 ms after release. Focus is a 2 px ivory outline.
8. What is drawn may be thin; what can be touched is not: 48 px at least, 64 px for transport, footswitches and the arrows of the sound. Tested, no overlaps.
9. Barlow is read, Barlow Semi Condensed is touched. SemiBold only for what sounds now: the chord, the letters on played notes.

## Colours

| token | value | use |
|---|---|---|
| top, ground, low | `#212726` `#1b201f` `#161a1a` | the window: one vertical gradient. Flat `ground` where bands would show |
| ivory | `#f1ece0` | names, deeds, values, handles, playhead, selection |
| choice | `#c3c9c5` | what can be chosen: sounds, categories, views |
| quiet | `#a3aaa7` | descriptions, second lines, meters, notes without a string |
| engraved | `#707a77` | drawn but off: tracks, dark lamps, knob rings, signal line, disabled |
| hair | `#46504d` | fret wires, bar lines, dividers |
| body | `#2a3130` | regions, text fields |
| touch | `#37403e` | under a finger, open menu, selected region |
| lamp, halo | `#ffc774` `#ff9a3c` | on |
| record | `#ff4b40` | recording |
| strings 6 to 1 | `#f0685b` `#f39b43` `#e9d251` `#62c684` `#54a8ee` `#b68bf5` | low E to high e |

String at rest: 42 % mixed to the ground. Recorded note: 10 %. Sounding or selected: pure. Letter on a played note: `low`.

## Type

| what | font | size at 1400 px and wider / below |
|---|---|---|
| sound name | Barlow Medium, -0.02 em | 104 / 80, with a pinned song 76 / 54; fixed steps 104 92 80 68 56, never wraps |
| tuner note | Barlow Regular | 300, octave 44 |
| bar and beat | Semi Condensed Medium, fixed digits | 54 / 46; room for 128.4 |
| chord | Semi Condensed SemiBold | 44 / 38 over the neck. It is shown once on a screen |
| sounds in the list | Barlow Regular, the current one Medium | 25 / 22 |
| views | Semi Condensed Medium | 20 |
| other controls | Semi Condensed Medium | 18, dense rows 17 |
| descriptions | Barlow Regular | 20 / 18 |
| second lines, numbers on scales | Barlow Regular | 15, nothing smaller |

## Frame

Left text edge 48 / 36, right margin 40 / 28. Lamps hang in the margin, left of the edge. Top line (centre 40 / 38): song, rewind, play, record, Capture |
bar and beat, tempo and time signature (one touch area) | Cycle, Click, undo, redo | main meter and volume. Second line (centre 100 / 96): Play Arrange Mix |
what belongs to the view | Tuner, Session. No lines or fills between them.

The guitar's state stands at the line above the neck, where a guitarist looks: lamp, "Jamstik, mode III", or the plain sentence that helps. A tap opens the guitar sheet.
In Arrange and Mix a thin live neck strip (72 px) with the chord and the guitar's state lies at the foot when there is room, so that you see what you play.

## Parts

- **Sliders**: line 1.5 px engraved, travelled part 2.5 px ivory, handle 40 x 5 ivory with 6 px clear above and below. The whole column can be touched. When a value was changed,
  a reset glyph stands beside the number and a ring of 4 px marks the sound's own value on the line. A unit that is switched off: everything engraved, "Off" instead of the number.
- **Knobs**: ring of 270 degrees r 27 / 22, 1.5 px, value 2.5 px ivory, pointer from 0.3 r to the ring. Those with a middle start there.
- **Faders**: handle 48 x 7; meters quieter than the handle; one dB scale for all strips at the left. Strips are at most 200 px wide and share the width; with many tracks they get narrower down to 96 px and then scroll. Mute and Solo are words with a lamp.
- **Neck**: string pitch 44 / 36, with the board 38 / 32. Gauges 3.4 2.9 2.4 1.9 1.5 1.2. Wires hair, thinner than every string. Letters of the open strings in their colours. A finger is a disc of 0.38 pitch with the
  note's letter. Only the part from the finger to the bridge lights up and opens into the drawn outline of its swing; the width follows loudness, up to 0.35 pitch, and dies with the note. The strings run off the right edge of the window. A slightly darker flat tone behind the strings, no wood, no shadows. With reduced motion the swing stands still.
- **Pedalboard**: units on one signal line. A footswitch is a ring r 19 on the line with the lamp in it; off, the line passes over it in a half circle. An empty place is a dotted ring with "Add dirt". The two valves stand free in the amp unit, 112 px high, with shoulders, dark cap and heater; they glow with Gain and are the only showpiece.
- **Arrange**: region body with its name on a clear patch, notes in string colours, drums as short upright ticks, brightness from loudness. Selected: touch colour, 1.5 px ivory outline, grips on the frame. Cycle: one lamp-coloured line between two musical repeat signs. Its ends can be grabbed 48 px wide over the full height of the zone; elsewhere in the zone the playhead moves.
  The deeds of the selected region stand in a row at the foot: its name and bars at the left, Delete alone at the far right. While the editor is open the note deeds stand there instead, and the tracks above shrink to one line each.
- **Tuner**: the note huge in its string's colour, "8 cents low" at its left, "Tighten" at its right. Below it the six strings, high e on top as on the neck, are the only scale: a band in the middle with the words "In tune", a round mark on each string, at its end "8 low", "In tune" or "Not heard yet". The string being tuned shows moving windings that stand still when it is right. In tune: the note, the band and its words turn to the lamp colour at once.
- **Text field**: body, 1 px engraved outline, radius 6, focus 2 px ivory.
- **People**: the first letter of the name in a thin ring of their colour; the same ring beside their track.
- **Menus**: touch colour, radius 8, one soft shadow, rows of 48 px.
- **Count-in and recording**: the number as large as the window allows, ivory on the ground; while recording, the bar number and a 3 px line along the top edge of the window are red.

## Why it is like this

A guitarist reads the screen from a stool, one and a half metres away, with both hands busy. So size and brightness say what matters: the name of the
sound, the strings that ring, the bar. Boxes around things do not help with that, and neither does decoration. With almost no colour anywhere else, the
colour of a string can be read at a glance. The one lamp has one meaning, so nobody has to learn it. Before you add a frame, a second accent colour or a
glow, try more space first.

## Motion

Only as an answer or as sound: 120 ms for presses, 160 ms for menus and panels, the swing of strings, meters, the playhead, the tuner. Nothing moves by itself.
