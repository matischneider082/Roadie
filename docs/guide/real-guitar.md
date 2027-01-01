# Play your real guitar

In the desktop app you can play an electric or electro-acoustic guitar through Roadie's [pedalboard](pedalboard.md), with all its amps, cabinets, microphones and effects. The browser app has no live input for a guitar.

> [!WARNING]
> Wear headphones, or turn your speakers down before you switch the input on. If a microphone hears your speakers, it will howl.

![The audio input panel open below Your guitar on the pedalboard: the Listen to your guitar switch, a speaker feedback warning, and available audio inputs](../../site/pictures/real-guitar.webp)

## What you need

- A guitar, its cable, and an audio interface with an instrument input, often marked Hi-Z. A microphone in front of an acoustic guitar or a cabinet works too.
- Headphones with a cable, best plugged into the same audio interface.

A MIDI keyboard or a MIDI guitar needs none of this. It sends notes and not sound, so [connect it over USB](connect-a-guitar.md).

## Set it up

1. Plug your guitar into the audio interface, and the interface into your computer.
2. In the Play view, choose a sound whose amp you like, for example **Arena Crunch**. Your guitar takes over its amp and its pedals.
3. Tap **Guitar and sound** above the neck, then **Set it up** beside **An ordinary electric guitar**. Your guitar gets a track of its own, and the audio inputs open.
4. Under **Audio input**, choose your audio interface. **Automatic** takes the usual input of your computer. On a laptop, that is usually the built-in microphone.
5. Switch on **Listen to your guitar** and play.

You can also start on the **Pedalboard**: tap **Instrument** at the top of the first unit, choose **Your guitar**, then tap the foot of that unit, where it says **Input is off**.

The same panel estimates how long a note takes from the string to your ear. If that is long, it offers [Fast response](when-notes-feel-late.md#fast-response).

Then set the two knobs of the **Instrument** unit:

- **Input** makes your guitar louder or quieter before it reaches the pedals. If the unit says **Too loud**, turn down the knob on your audio interface first, because the sound is distorted before Roadie gets it.
- **Gate** silences hum and hiss between phrases. Lower it if it cuts off long, quiet notes.

When you like what you hear, [keep the sound](play-and-change-sounds.md#keep-a-sound) under **My sounds**.

## When it listens

- **Listen to your guitar** is off each time Roadie starts, so a song file from somebody else can never switch on an audio input.
- Roadie opens the input only while the switch is on and you play a track that uses **Your guitar**. Your computer shows that a microphone is in use for exactly as long.
- What you play is never sent to a live session, and Roadie does not keep it. There is one exception: if you record a [video clip](layout-and-clips.md#share-a-video-or-gif) while you hear your guitar through Roadie, your guitar is in the clip. Once you choose where to save the clip, its sound is written to a temporary file, which is removed when the clip is finished.

Your guitar is for playing along: Roadie records notes and not sound, so what comes through the input is neither on a track nor in the files you export. While the tuner is open, you do not hear it.

## If there is no sound

Read the message on the **Instrument** unit and below the name of the sound. Tap the foot of the unit to read all of it:

- **No audio input was found**, or the chosen one is not connected: connect your audio interface again and tap **Try again**.
- **The system does not let Roadie use the microphone**: Windows and macOS treat every audio input as a microphone. Tap **Open the settings** and allow it for desktop apps.
- **Nothing arrives**: check the cable, the volume knob of your guitar, and which socket of the interface is its first input.

## What has not been tried

So far this has been tested with a made-up signal only, and not yet with an electric guitar on a real audio interface. Does it feel late? Does the gate suit your pickups? Does an interface with several inputs work? [Tell us](https://github.com/matischneider082/Roadie/issues). GitHub asks for an account.
