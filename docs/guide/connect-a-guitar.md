# Connect a controller or guitar

Plug in a MIDI keyboard, a pad controller or a MIDI guitar with a USB cable, or pair it over Bluetooth in the settings of your system, and play. Roadie finds it by itself. Without one you can [play on the screen or by typing](#play-without-a-midi-controller).

Roadie opens with **Velvet Room**, a stage piano. Above the neck or the keys a small lamp lights up beside the name of your controller. For a Jamstik its mode stands there too. Where there is little room, you read a word such as **No MIDI** instead.

![The first page of the controller panel: the connected guitar, its six strings that light up as they are played, the MIDI mode in words, and the ways to the tuner and the stage controller](../../site/pictures/guitar.webp)

## MIDI keyboards and MPE controllers

Pedal, bend and pressure work at once.

- **The sustain pedal** holds your notes, until you [teach it something else](record-and-loop.md#pedals-and-knobs).
- **Bend and pressure** shape the notes that sound. If your keyboard feels how hard you press each key, each note follows its own key.
- **MPE controllers** bend and press every note on its own. Roadie does not use their slide, the way up and down a key.

Leave **MIDI mode** on **Automatic**. If Roadie takes your instrument for something else, choose **All on one channel** for a keyboard, or **One channel per note (MPE)** for an MPE controller. If you set up your controller yourself, [the messages that Roadie understands](#midi-messages) are at the end of this page.

## MIDI guitars

Most MIDI guitars have a switch or a setting with up to three modes. Roadie finds out within a few notes which one yours is in. Use mode III if your guitar has it.

| Mode | In Roadie | What you get |
|---|---|---|
| **III (MPE)** | **One channel per note (MPE)** | The best for playing with expression. Each string bends, swells and fades on its own |
| **II (Multi-channel)** | **One channel per string** | Each string bends on its own, usually by up to two frets |
| **I (Single channel)** | **All on one channel** | A bend moves every note that sounds |

Hammer-ons, pull-offs and fast palm-muted notes come through, and a note that fades stays in tune when you let go of a bent string. If the strings light up in the wrong order or bends sound out of tune, [fit Roadie to your guitar](#make-it-fit-your-hands).

### Jamstik Core

1. Connect the guitar to your computer with a USB-C cable. It gets its power that way and needs no driver.
2. Set the switch on the guitar to **III**.
3. Play. Above the neck stands **Jamstik, mode III**. Roadie notices when you move the switch later.

If Roadie says that the device is busy, another program has it. Close Jamstik Creator, LOON, other music programs or a second Roadie, and your guitar comes back by itself. In the browser app, press **Try again** if it does not.

A person has tried this with a Jamstik Core on Windows 11, and with no other instrument yet. If yours does something strange, [tell us on GitHub](https://github.com/matischneider082/Roadie/issues) what it is called and what happened. GitHub asks for an account.

## Play without a MIDI controller

- **Touch or mouse.** Tap **Neck** or **Keys** along the bottom of the Play view. Slide along a string to reach other frets, pull across it to bend, and sweep over all six to strum. On the piano keys, a tap nearer the front edge is louder. On a phone, swipe to **Play**, where the neck or the keys have the whole height.
- **Computer keyboard.** Press `N`, or tap **Type to play** above the instrument. `A S D F G H J K L ;` are the white keys, and `W E T Y U O P` the black keys up to E above the octave. `Z` and `X` change the octave. In the browser app the letters play the neck as well, and stand on the keys and frets that they play.
- **On an iPhone or iPad** you play with your fingers, because browsers there have no MIDI. To use a controller, connect it to a computer or an Android device.
- **An electric guitar.** The desktop app can play [a guitar on an audio input](real-guitar.md) through the pedalboard.

## The controller panel

Here you choose your controller and fit Roadie to it. In the browser app, tap the name of your controller above the neck, or what stands there instead. The panel is called **MIDI controller**, and on a phone it is under **Menu → Guitar and MIDI**. In the desktop app, tap **Guitar and sound** above the neck. If more than one controller is connected, choose yours on the first page.

| Setting | Browser app | Desktop app |
|---|---|---|
| Your controller, **MIDI mode** | **Connection** | **Connection** |
| **Tuning**, **Transpose**, **Feel**, **Clean-up** | **Tuning and feel** | **Tuning and feel** |
| **Bend range** | **Tuning and feel** | **Tuning and feel → If something sounds wrong** |
| **String order**, **First channel** | **Strings** | **Tuning and feel → If something sounds wrong** |
| [Pedals, knobs and frets](record-and-loop.md#pedals-and-knobs) | **Hands-free** | **Hands-free** |
| [Delay and Fast response](when-notes-feel-late.md) | Not there | **Sound output** |

## Make it fit your hands

- **Tuning**: choose **Standard**, **Drop D**, **Semitone down**, **DADGAD** or **Open G**, or set each of the six strings yourself. The neck on the screen, the names of chords and the shapes in **Learn** follow it.
- **Transpose** moves everything you play up or down in semitones. Raise it to play as if with a capo.
- **Feel** decides how your touch becomes loud and soft. **Automatic** learns how hard you play. You can also choose **Soft**, **Natural**, **Firm** or **Even**.
- **Clean-up** leaves out notes you did not mean, such as a string you brushed: **Off**, **Light**, **Medium** or **Strong**. Choose less if very soft notes go missing.
- **Notes follow the string** lets each note swell and fade with its string. It needs mode III.
- **Bend range** is the number of semitones of a full bend: **Automatic**, **2**, **12**, **24** or **48**. Choose the one that is set on your instrument if bends sound out of tune.
- **String order** is **Automatic**, **High string first** or **Low string first**. Change it if the strings light up in the wrong order.
- **First channel**, from 1 to 16, is needed in modes I and II when the first string of your guitar does not start on channel 1.

**Back to the usual settings** stands at the foot of the page, in the browser app beside **Undo**.

## MIDI messages

For whoever sets up a controller: what Roadie does with what arrives.

| Message | What Roadie does |
|---|---|
| CC64, the sustain pedal | Holds the notes, until you teach the pedal something else |
| Pitch bend | Bends the notes on its channel: one note with MPE, one string in mode II, all of them in mode I |
| Channel aftertouch | Shapes the notes on its channel |
| Polyphonic aftertouch (0xA0) | Shapes one key, also when you transpose and when several notes share a channel |
| CC74, the slide of MPE | Nothing on channels 2 to 7, where MPE sends its notes: it is not heard and not recorded. On other channels, and from a keyboard in mode I, you can teach it as a knob |
| Most other controller numbers | You can teach them as a pedal or a knob under **Hands-free** |
