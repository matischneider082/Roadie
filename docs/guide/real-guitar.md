# Play your real guitar

An electric guitar can go through the [pedalboard](song-tones.md#the-pedalboard) as itself: its own strings, with Roadie's dirt, amps, echo and reverb behind them. This is for the app only, not for the browser version.

> [!WARNING]
> Use headphones, or turn the volume down first. If a microphone hears the loudspeakers, the sound goes round in a circle and starts to howl, loudly.

![The panel of the audio input, open below Your guitar on the pedalboard: the switch Listen to your guitar, a warning about loudspeakers, and a list of inputs](../../site/pictures/real-guitar.webp)

## What you need

- A guitar with a cable, and an audio interface: the small box with an input for guitars. A microphone in front of an amp should do as well.
- Headphones, best plugged into the same interface.

A Jamstik Core sends MIDI and needs none of this. [Connect it](connect-a-guitar.md) with its USB cable.

## Set it up

1. Plug the guitar into the interface, and the interface into the computer.
2. In the Play view choose a sound you like the amp of, for example Arena Crunch, and switch to **Pedalboard**.
3. Tap the name of the instrument, and choose **Your guitar**.
4. Tap the foot of that unit, where it says **Input is off**.
5. Under **Audio input** choose your interface. "Automatic" takes the one your system uses, and on a laptop that is usually the microphone.
6. Switch on **Listen to your guitar**, and play.

The panel says how long the sound takes from the string to your ear. If that is long, it offers [Fast response](when-notes-feel-late.md#fast-response).

Then set two knobs:

- **Gain**: as loud as the sound needs. If the unit says **Too loud**, turn down the gain on the interface instead, because the sound is already broken before it reaches Roadie.
- **Gate**: closes when you stop playing, so that hum and hiss are not heard between notes. Turn it down if it cuts off notes that fade.

Like it? [Keep the sound](play-and-change-sounds.md#keep-a-sound), and it is under My sounds.

## When it listens

- The switch is **off every time Roadie starts**. A song from somebody else can never make your computer listen.
- The input is open only while the switch is on and the current track has such a sound. Your system shows its microphone symbol for exactly that long.
- What comes in is played and forgotten. It is not stored or sent anywhere, and friends in a live session do not hear it.

Roadie records notes, not sound. So a real guitar can be played over a song, but not recorded into it, and it is not in the audio you export. It is silent while the tuner is open.

## If there is no sound

The unit and the line under the name of the sound say what is wrong.

- **No input was found**, or it is not connected: plug it in, then tap **Try again**.
- **The system does not allow it**: Windows and macOS count every input as a microphone. **Open the settings** leads to the page where desktop apps may use it.
- **Nothing arrives**: look at the cable, the volume of the guitar, and whether the right input is chosen.

## What has not been tried

So far this has run with a made-up signal only. Nobody has played a real guitar through a real interface yet. The delay, the hum filter and the choice of the right socket on an interface with several are what we would most like to [hear about](https://github.com/matischneider082/Roadie/issues).
