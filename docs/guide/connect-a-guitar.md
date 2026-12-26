# Connect a controller or guitar

Plug in a MIDI keyboard, pad controller or MIDI guitar over USB (or pair it via Bluetooth MIDI in your system) and start playing. Roadie detects it automatically, and opens on **Velvet Room**, a recorded stage electric piano.

Above the neck or piano keys in the Play view, a small connection light shows your active controller and detected MIDI mode. Tap that status line to open the controller settings (**MIDI controller** in the browser app, **Guitar and sound** in the desktop app, or **Controls -> Guitar and MIDI** on a phone). If more than one MIDI device is connected, pick yours on the first page (behind **Choose input** in the desktop app).

![The controller panel with its four pages: connection status, string/channel activity meters, and the three-position MIDI mode selector](../../site/pictures/guitar.webp)

## MIDI keyboards and MPE controllers

Standard MIDI keyboards, synth controllers and pad grids work out of the box with **MIDI mode** left on **Auto** (or set explicitly to **I** for single-channel keyboards, and **III** for MPE instruments):

- **Sustain pedal (CC64)** holds notes automatically without MIDI learn.
- **Pitch bend and channel aftertouch** shape pitch and expression across sounding notes.
- **Polyphonic aftertouch** (per-key pressure, `0xA0`) shapes each held key independently — even when transposed or when several notes share one MIDI channel.
- **MPE controllers (mode III)** get per-note pitch bend, per-note channel pressure and **CC74** timbre/slide. CC74 modulates brightness without stealing gain from note pressure; outside MPE member channels, CC74 remains available to learn as a knob under **Hands-free**.

## MIDI guitars

MIDI guitars typically offer three channel modes, and Roadie's **Auto** detector recognises which one is arriving within a few notes:

| Mode | What it does |
|---|---|
| **III (MPE)** | Best for expressive playing. Each string has its own channel, wide pitch bends, and continuous per-string envelope tracking. |
| **II (Multi-channel)** | Each string on its own MIDI channel, typically with bends up to two frets. |
| **I (Single channel)** | All strings share one channel; a bend moves every sounding note together. |

Roadie tracks fast legato hammer-ons and pull-offs, recognises palm-muted chug repeats without letting ghost notes open the noise gate, and filters pitch-bend return-to-zero snaps when you release a string so decaying notes stay in tune.

If strings light up in the wrong order or pitch bends sound sharp or flat, adjust the per-string mapping (under **MIDI guitars** in the browser app, or **Tuning and feel** in the desktop app):

- **String order**: `Automatic`, `High string first`, or `Low string first`.
- **Bend range** (**Bends** in the desktop app): `Auto` (`Automatic` on desktop), `2`, `12`, `24` or `48` semitones — match your controller's pitch-bend range.
- **First channel**: `1` to `16`. Required in modes **I** and **II** when your MIDI guitar's first string starts on a channel other than 1.

### Jamstik Core

1. Connect the guitar to your computer with a USB-C cable (which also powers it; no driver is needed).
2. Set the hardware switch on the guitar to **III**.
3. Play — the status bar reports `Jamstik, mode III` once detected, and notices automatically if you flip the switch later.

If Roadie says the device is busy, another program holds the MIDI port. Close Jamstik Creator, LOON, other DAWs, or the other build of Roadie, and it reconnects on its own.

Hands-on MIDI hardware testing so far has used a Jamstik Core on Windows 11. If another keyboard or MIDI guitar behaves unexpectedly, [open an issue](https://github.com/matischneider082/Roadie/issues) with the device name and what happened.

## Play without a MIDI controller

- **Touch or mouse.** Tap **Neck** or **Keys** along the bottom of the Play view. Slide along a string to bend; on the piano keys, vertical tap position controls velocity. On a phone, tap the expand arrow beside the octave stepper to give the fretboard or keyboard more screen height.
- **Computer keyboard** (browser app): press `N`, or tap **Type to play** while **Keys** is selected. `A S D F G H J K L ;` play the white keys and `W E T Y U O P` play the black keys up to E above the octave. `Z` and `X` shift the octave from `C1` to `C6`.
- **An electric guitar on an audio input.** In the desktop app you can [route an audio interface input straight through the pedalboard](real-guitar.md).

## Make it fit your hands

Open the controller panel and choose **Tuning & feel** (**Tuning and feel** in the desktop app). Where the browser app uses a different label, it appears in brackets:

- **Tuning**: **Standard**, **Drop D**, **Half step down**, **DADGAD**, **Open G**, or adjust each of the six strings individually so the on-screen neck, chord names and **Learn** shapes match your guitar.
- **Capo** (**Transpose** in the browser app): shifts everything you play up or down in semitones.
- **Feel** (**Velocity & pick feel** in the browser app): **Automatic** (**Auto** in the browser app) adapts continuously to your touch so you can reach both soft and full dynamics; or pick **Soft**, **Natural**, **Firm** or **Even**.
- **Clean-up**: filters accidental string brushes and tracking ghosts (**Off**, **Light**, **Medium**, **Strong**). Lower it to **Light** or **Off** if very soft notes drop out.
- **Notes follow the string** (**Follow how the strings ring** in the browser app): shapes note swell and decay from per-note MPE pressure (mode **III**).
