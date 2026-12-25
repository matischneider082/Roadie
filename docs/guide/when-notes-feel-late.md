# When notes feel late

The time between your pick and the sound is called latency. It should be so short that you do not notice it. Up to about 10 ms feels like a cable, and above 25 ms you start to play against it.

In the app the guitar panel says how long the computer takes, on the page **Sound output**. A MIDI guitar needs some time of its own before that, longest on the low strings, because it has to hear a note before it can name it.

## Try this first

1. **Use a cable.** Bluetooth headphones and speakers are always late, whatever you do.
2. **Use the app**, not the browser.
3. **Close programs** that keep the computer busy, and plug in the charger of a laptop.

## Fast response

The app can do better than usual. Switch on **Fast response** in the guitar panel, on the page **Sound output**.

On macOS and Linux it asks for smaller portions of sound. At 48 kHz Roadie starts by asking for 128 frames in normal use and 32 with Fast response. The sound device may need larger portions.

On Windows, programs normally share the speakers. With Fast response Roadie talks to the speakers directly. It starts with 4 ms of sound ready, or more if your driver needs it. That is only part of the delay. Check **Sound output** for the estimate on your computer. Roadie allows more time if it keeps missing a deadline.

- Other programs make no sound while it is on. A video or a game will be silent. Roadie lets go of the speakers when you minimise it, or when it has been quiet in the background for 15 seconds.
- Changing over makes a gap of up to half a second.

Some sound devices cannot do this. Then Roadie says so and plays as before.

[Your real guitar](real-guitar.md) has a second delay, from the audio input to Roadie. The panel of the input shows both together, from the string to your ear.

## Clicks and gaps

If the sound crackles, the computer cannot keep up. In the app the number beside **Dropouts since the start**, on the same page, goes up when it happens. Close other programs. If a song has many tracks, give some of them simpler sounds: a full pedalboard takes much more work than a plain piano. Sixteen tracks with a full pedalboard each were too much for the laptop Roadie was made on. If it only happens with Fast response, switch that off.
