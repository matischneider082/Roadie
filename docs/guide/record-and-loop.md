# Record, loop and capture

Press the record button, wait for the count-in, and play. Press it again when you finish, and your take appears on the armed track.

![The menu below the record button that says how a recording starts: count me in, count me in for two bars, start when I play, or start at once](../../site/pictures/record-menu.webp)

## Start when I play

Choose **Start when I play**, and recording waits quietly until your first note — no count-in and no click beforehand.

Tap the chevron beside the record button (or hold the record button) to change how recording starts:

- **Browser app**: a four-item menu offers **Count me in** (one bar), **Count me in for two bars**, **Start when I play**, and **Start at once** (on a phone, open **Controls -> Recording starts**).
- **Desktop app**: a popover switches between **Count me in** and **Start when I play**, with a separate **Count-in** selector (**None**, **1 bar**, **2 bars**).

## Capture

You played something worth keeping while nothing was recording. Tap **Capture** (or press `Shift + R`). Roadie keeps the last five minutes of your playing in memory and drops the recent phrase onto the armed track as if you had pressed Record.

## Loop

1. Switch **Cycle** on. In the Arrange view, a bar above the ruler marks the repeating span; drag either end to resize it.
2. Press Record and play. Each pass through the cycle adds a new layer.
3. Tap **Undo** to peel off the latest pass without stopping the loop.

## Pedals and knobs

Any MIDI footswitch, expression pedal or continuous knob — on a MIDI keyboard, pedal controller or interface — can trigger transport commands, toggle footswitches or sweep a slider.

1. Open the [controller panel](connect-a-guitar.md), then choose **Hands-free**.
2. In the desktop app, tap **Learn** beside a command; in the browser app, tap the command button itself.
3. Step on the pedal or turn the knob.

Each of the six [pedalboard footswitches](song-tones.md#the-six-footswitches) can be learned too, so hardware pedals toggle your dirt, amp or echo from any view. A standard sustain pedal (CC64) works immediately without MIDI learn, and held notes record for their full sustained length.

## Companion controller mode

A phone or tablet can act as a full-screen stage controller with large, high-contrast touch targets and screen wake-lock:

- **Paired to the desktop app**: open **Session** on your computer, turn on **Controller** under **Same Wi-Fi** or **Anywhere**, and scan the `&mode=controller` QR code on your phone or tablet (see [Live sessions](live-sessions.md)). Once you let the device in with **Control rig**, it controls your computer's armed track and transport silently without creating an extra guest track.
- **Locally in the browser app**: tap **Control** in the phone bottom bar, **Controls -> Controller**, or **Open controller** on the first page of the **MIDI controller** panel.

Switch across three stage decks at the top:

- **Pedals**: six large stomp pads (`Leveler`, `Dirt`, `Amp`, `Motion`, `Echo`, `Space`) with live lamps, plus an expandable **Tone & Rig** drawer for the six sliders and quick `Dirt`, `Amp` and `Motion` model strips.
- **Shortcuts**: a large sound banner with previous/next arrows, stage transport pads (**Rewind**, **Play** / **Stop**, **Record**, **On note**, **Capture**), **Cycle**, **Click**, **Tap tempo**, **Tuner**, **Undo**, **Redo**, **Panic**, and six **Quick recall** pads that switch either **Tracks** or **Sounds**.
- **XY Pad**: a two-axis continuous expression pad controlling any pair of the six tone sliders at once, with axis presets and **Latch** (holds where you let go) or **Spring** (snaps back to the sound's home value on release).

## Frets as buttons

On a MIDI guitar, the highest frets of the two lowest strings can also act as hands-free switches. The low E string runs transport and sound stepping, and the A string toggles the six [pedalboard footswitches](song-tones.md#the-six-footswitches).

Open the [controller panel](connect-a-guitar.md#midi-guitars), choose **Hands-free**, and switch on **Use the two lowest guitar strings as a remote** (**Use the two lowest strings as a remote** in the desktop app). Then pluck the same fret twice quickly:

| Fret | On the low E string | On the A string |
|---|---|---|
| 15 | Capture | Leveler on or off |
| 16 | Previous sound | Dirt on or off |
| 17 | Next sound | Amp on or off |
| 18 | Undo | Motion on or off |
| 19 | Play or stop | Echo on or off |
| 20 | Record | Space on or off |

![The Hands-free page of the controller panel: frets 15 to 20 of the two lowest strings with their commands, and MIDI pedal learning below](../../site/pictures/hands-free.webp)

- Frets 15 to 20 on those two strings stay muted while this switch is on; the rest of the fretboard plays normally.
- Pluck twice cleanly at similar strength with no notes in between. Chords and melodic runs up the neck still play as music.
- While a [song is pinned](song-tones.md#the-pinned-song), frets 16 and 17 step through that song's parts.

## Good to know

- Recordings store expressive MIDI notes, not rendered audio, so you can change the instrument, rig, tempo and individual notes at any time.
- The metronome plays during recording by default; toggle **Click** to hear it during regular playback as well.
- The tuner closes automatically during recording so a take is never muted mid-bar.
