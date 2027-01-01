# When notes feel late

A little time passes between playing a note and hearing it. This delay is also called latency. Up to about 10 milliseconds (ms) a note feels immediate, like an amp on a cable. Above 25 ms you begin to fight the timing.

The desktop app shows how long it is on your computer: open the [controller panel](connect-a-guitar.md#the-controller-panel) and choose **Sound output**. **Play a note** there tells you whether the sound comes from the right device.

A MIDI keyboard sends each note at once. Most MIDI guitars have to hear a string for a few milliseconds before they know its note, and longest on the low E and A strings.

## Try this first

1. **Use headphones or speakers with a cable.** Bluetooth always adds a delay that you notice.
2. **Use the desktop app** rather than the browser app when the timing matters.
3. **Close other large programs**, and plug in your laptop. On its battery it works more slowly.

## Fast response

Switch on **Fast response** under **Sound output** in the desktop app, and your notes come sooner.

- **On Windows, other programs are silent meanwhile**, such as your browser, a game or a film. They get the sound back when you minimise Roadie, or when it has been in the background and silent for 15 seconds.
- **On macOS and Linux**, how much it helps depends on your sound card.
- Switching it on or off stops the sound for half a second.
- If your sound card cannot do it, Roadie tells you and goes on as before.

When you play [your real guitar](real-guitar.md), the way in and the way out add up. The panel below **Your guitar** shows an estimate of both together.

For those who know sound cards: on macOS and Linux, Roadie asks for 32 frames at a time instead of 128, at 48 kHz. On Windows it uses the sound card alone, which is called WASAPI exclusive mode. It begins at 4 ms, or at the least your driver accepts, and takes more only if there are gaps.

## Clicks and gaps

When the sound crackles or has gaps, your computer did not finish a piece of it in time. In the desktop app, **Dropouts since the start** under **Sound output** counts them, and the line below says what helps.

- Close other programs.
- Use lighter sounds on the tracks in the background, such as **Velvet Lounge**, or switch off their amp and their reverb. Sixteen tracks with an amp, a cabinet, an echo and a reverb each can be too much for an ordinary laptop.
- If it crackles only with **Fast response** on, switch that off.
