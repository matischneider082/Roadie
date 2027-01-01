# Connect a controller or guitar

Plug in a MIDI keyboard, pad controller or MIDI guitar over USB (or pair it via Bluetooth MIDI in your system) and start playing. Roadie detects it automatically, and opens on **Velvet Room**, a stage electric piano.

Above the neck or piano keys in the Play view, a small lamp lights beside the name of your controller, with the detected MIDI mode of a Jamstik. In the browser app, tap that name, or what stands there instead, to open the settings called **MIDI controller**. On a phone they are under **Menu → Guitar and MIDI**. In the desktop app, tap **Guitar and sound** above the neck, or the name of your controller there. If more than one MIDI device is connected, pick yours on the first page, **Connection** (behind **Choose input** in the desktop app). Where there is little room, a word such as **No MIDI** stands beside the lamp.

![The first page of the controller panel: the connected guitar, its six strings that light up as they are played, the MIDI mode in words, and the ways to the tuner and the stage controller](../../site/pictures/guitar.webp)

## MIDI keyboards and MPE controllers

Standard MIDI keyboards, synth controllers and pad grids work out of the box with **MIDI mode** left on **Auto** (**Automatic** in the desktop app). You can also set it to **All on one channel** for keyboards (mode I) or **One channel per note (MPE)** for MPE instruments (mode III):

- **Sustain pedal (CC64)** holds notes without any setting up, until you teach it something else.
- **Pitch bend and channel aftertouch** shape pitch and expression across sounding notes.
- **Polyphonic aftertouch** (per-key pressure, `0xA0`) shapes each held key independently — even when transposed or when several notes share one MIDI channel.
- **MPE controllers (mode III)** get per-note pitch bend and per-note channel pressure. Roadie does not use MPE slide (**CC74**): on the note channels, 2 to 7, it does not change the sound and is not recorded. On other channels, and on a keyboard in mode I, you can learn CC74 as a knob under **Hands-free**.

## MIDI guitars

MIDI guitars typically offer three channel modes, and Roadie's **Auto** detector recognises which one is arriving within a few notes:

| Mode | What it does |
|---|---|
| **III (MPE)** | **One channel per note (MPE)** in Roadie. Best for expressive playing. Each string has its own channel, wide pitch bends, and continuous per-string envelope tracking. |
| **II (Multi-channel)** | **One channel per string** in Roadie. Each string on its own MIDI channel, typically with bends up to two frets. |
| **I (Single channel)** | **All on one channel** in Roadie. All strings share one channel; a bend moves every sounding note together. |

Roadie tracks fast legato hammer-ons and pull-offs, recognises palm-muted chug repeats without letting ghost notes open the noise gate, and filters pitch-bend return-to-zero snaps when you release a string so decaying notes stay in tune.

If strings light up in the wrong order or pitch bends sound sharp or flat, adjust the settings below. In the browser app, **String order** and **First channel** are on the page **Strings**, and **Bend range** is under **Tuning & feel**. In the desktop app, all three are under **Tuning and feel → If something sounds wrong**:

- **String order**: `Automatic`, `High string first`, or `Low string first`.
- **Bend range**: `Auto` (`Automatic` on desktop), `2`, `12`, `24` or `48` semitones — match your controller's pitch-bend range.
- **First channel**: `1` to `16`. Required in modes **I** and **II** when your MIDI guitar's first string starts on a channel other than 1.

### Jamstik Core

1. Connect the guitar to your computer with a USB-C cable (which also powers it; no driver is needed).
2. Set the hardware switch on the guitar to **III**.
3. Play — the line above the neck says `Jamstik, mode III` once detected, and notices automatically if you flip the switch later.

If Roadie says the device is busy, another program holds the MIDI port. Close Jamstik Creator, LOON, other DAWs, or the other build of Roadie, and it reconnects on its own. In the browser app, press **Try again** if it does not.

Hands-on MIDI hardware testing so far has used a Jamstik Core on Windows 11. If another keyboard or MIDI guitar behaves unexpectedly, [open an issue](https://github.com/matischneider082/Roadie/issues) with the device name and what happened.

## Play without a MIDI controller

- **Touch or mouse.** Tap **Neck** or **Keys** along the bottom of the Play view. Slide along a string to reach other frets, pull across it to bend, and sweep over all six to strum. On the piano keys, a tap nearer the front edge is louder. On a phone, swipe to **Play**, where the fretboard or keyboard has the whole height.
- **Computer keyboard**: press `N`, or tap **Type to play** above the instrument. `A S D F G H J K L ;` play the white keys and `W E T Y U O P` play the black keys up to E above the octave. `Z` and `X` shift the octave. In the browser app the letters play the neck as well, and stand on the keys and frets that they play.
- **On an iPhone or iPad** you play with your fingers: browsers there have no MIDI. Connect your instrument to a computer or an Android device instead.
- **An electric guitar on an audio input.** In the desktop app you can [route an audio interface input straight through the pedalboard](real-guitar.md).

## Make it fit your hands

Open the controller panel and choose **Tuning & feel** (**Tuning and feel** in the desktop app):

- **Tuning**: **Standard**, **Drop D**, **Semitone down**, **DADGAD**, **Open G**, or adjust each of the six strings individually so the on-screen neck, chord names and **Learn** shapes match your guitar.
- **Transpose**: shifts everything you play up or down in semitones. Raise it to play as if with a capo.
- **Feel**: **Automatic** (**Auto** in the browser app) adapts continuously to your touch so you can reach both soft and full dynamics; or pick **Soft**, **Natural**, **Firm** or **Even**.
- **Clean-up**: filters accidental string brushes and tracking ghosts (**Off**, **Light**, **Medium**, **Strong**). Lower it to **Light** or **Off** if very soft notes drop out.
- **Notes follow the string**: each note follows its string as it swells and fades, from per-note MPE pressure (mode **III**).

**Back to the usual settings** stands at the foot of the page, in the browser app beside **Undo**.
