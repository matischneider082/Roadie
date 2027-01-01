# Play your real guitar

An electric or electro-acoustic guitar can run straight through Roadie's [pedalboard](song-tones.md#the-pedalboard): your live strings driving Roadie's compressors, dirt pedals, 18 amp heads, 16 cabinets, 6 microphones, modulations, echoes and reverbs. Live audio input is available in the desktop app only, not in the browser app. **Set it up** under **Guitar and sound** gives your guitar a track of its own.

> [!WARNING]
> Wear headphones, or turn your speakers down before enabling live input. If a microphone picks up your speakers, it will feed back and howl.

![The audio input panel open below Your guitar on the pedalboard: the Listen to your guitar switch, a speaker feedback warning, and available audio inputs](../../site/pictures/real-guitar.webp)

## What you need

- A guitar, a standard instrument cable, and an audio interface with an instrument (Hi-Z) input. A microphone placed in front of an acoustic guitar or cabinet works too.
- Wired headphones, ideally plugged into the same audio interface.

A MIDI keyboard or MIDI guitar sends MIDI notes rather than live audio and needs none of this — [connect it over USB](connect-a-guitar.md) instead.

## Set it up

1. Plug your guitar into the audio interface, and connect the interface to your computer.
2. In the desktop app's Play view, pick a preset whose rig you like (for example **Arena Crunch**). Your guitar takes over its amp and pedals.
3. Tap **Guitar and sound** above the neck, then **Set it up** beside **An ordinary electric guitar**. Your guitar gets a track of its own, and the audio inputs open.
4. Under **Audio input**, select your audio interface. **Automatic** uses the system default input, which on laptops is usually the built-in microphone.
5. Switch on **Listen to your guitar** and play.

You can also start on the **Pedalboard**: tap the **Instrument** header on the first unit, choose **Your guitar**, then tap the foot of that unit where it says **Input is off**.

The input panel estimates round-trip latency from string to ear and offers [Fast response](when-notes-feel-late.md#fast-response) when the buffer is large.

Adjust the two input knobs on the **Instrument** unit:

- **Input**: boosts or trims the input level driving the pedalboard. If the unit warns **Too loud**, turn down the physical gain knob on your audio interface first, as the converter is clipping before audio reaches Roadie.
- **Gate**: silences pickup hum and hiss between phrases. Lower it if quiet sustaining tails get cut short.

Once dialled in, [keep the sound](play-and-change-sounds.md#keep-a-sound) to store the rig under **My sounds**.

## When it listens

- **Listen to your guitar** resets to **off every time Roadie launches**, so opening a downloaded song file can never activate an audio input silently.
- Roadie opens the input device only while the switch is on *and* the armed track uses **Your guitar**. Your operating system's microphone indicator appears for that exact span.
- Incoming audio is processed in real time and never transmitted in a live session. Roadie does not keep it, with one exception: if you record a [video clip](play-and-change-sounds.md#share-a-video-or-gif) while you hear your guitar through Roadie, your guitar is in the clip. Once you choose where to save the clip, its sound is written to a temporary file, which is removed after encoding, and to the clip itself.

Because Roadie records MIDI notes rather than audio waveforms, live guitar input is for jamming and monitoring over your tracks: it is not recorded onto the timeline or rendered into WAV exports, and it mutes automatically while the tuner is open.

## If there is no sound

Check the status message on the **Instrument** unit and underneath the sound title. Tap the foot of the unit to read all of it:

- **No audio input was found** (or the chosen one is not connected): reconnect your interface and tap **Try again**.
- **The system does not let Roadie use the microphone**: Windows and macOS govern all audio inputs under Microphone privacy settings. Tap **Open the settings** to allow desktop apps access.
- **Nothing arrives**: verify your cable, guitar volume knob, and which physical input channel your interface exposes first.

## What has not been tried

So far this path has been tested with a synthetic audio signal only, not yet with an electric guitar plugged into a physical audio interface. Round-trip latency, noise-gate feel, and multi-input interface channel selection are what we would most welcome [real-world reports on](https://github.com/matischneider082/Roadie/issues).
