# Tune

Tap **Tuner** (or press `T`) and play a string or note. While the tuner is open your live instrument is muted so you can tune silently, even if playback continues.

![The tuner: an A in large letters, 14 cents low, and the word Tighten. Below it the six strings, each with a mark showing how far it sits from the centre band](../../site/pictures/tuner.webp)

The readout gives one clear instruction at a time: **Tighten**, **Loosen** or **In tune**, alongside the offset in cents (100 cents equal one semitone).

Below the note, six string gauges remember where each string sat when you last plucked it: left of the centre band is flat, right is sharp, and the label at the end prints the exact offset (such as `9 low`). Once a string lands in tune, its note and centre band light up. Strum all six strings and the tuner automatically focuses on whichever string needs attention most.

- **Lock onto one string**: tap its row (on a phone, the key with its letter); tap it again to return to automatic string detection.
- **Hands-free**: teach a MIDI pedal to toggle the tuner under [Hands-free](record-and-loop.md#pedals-and-knobs), or toggle **Tuner** from the **Shortcuts** deck in [Companion Controller Mode](record-and-loop.md#companion-controller-mode).
- **Close it**: tap **Tuner** again, or press `T` or `Esc`. On a phone, swipe to another view.

## With a microphone or audio input

For any acoustic guitar, electric guitar or other instrument, tap **Use a microphone** (**Use a microphone or cable** in the desktop app) where the tuner offers it, or open its settings and choose **Microphone** (**Microphone or cable**) under **Listen to**. Your browser or operating system will ask permission the first time. If you play [your real guitar](real-guitar.md) through the desktop app, the tuner listens to the same input by itself.

The microphone opens only while the tuner is visible, and every audio buffer is measured and discarded immediately. It also hears a song that plays through your speakers. The browser app then says **Stop the song first** and has a button for it; in the desktop app, stop the song yourself.

## With a MIDI guitar that measures pitch

MIDI guitars that report continuous per-string pitch (such as a Jamstik Core set to switch position **II** or **III**) tune over USB without a microphone: the guitar measures its own strings and Roadie displays the reading directly.

If Roadie reports that pitch bends are not arriving from a Jamstik, enable **Pitch Bend Send** in the Jamstik utility app, or switch the tuner to **Microphone** (**Microphone or cable** in the desktop app).

## Settings

In the desktop app, tap the active tuning name at the top left (for example **Standard**). In the browser app, tap **Settings** at the top right.

| Setting | What it is for |
|---|---|
| Tuning | **Standard**, **Drop D**, **Semitone down**, **DADGAD**, **Open G**, or **Own tuning**, which you set string by string in the controller panel — synced with that panel. Your own tuning stays in the list while you try another one |
| Pitch of A (**Reference pitch** in the browser app) | From 430 to 450 Hz, for tuning to instruments pitched away from 440 Hz |
| Sweetened | Offsets selected strings slightly flat so open chords ring more smoothly |
| Any note | Chromatic mode showing the nearest note instead of guitar strings, for wind, brass, bass or other instruments. The browser app keeps it on until you switch it off; in the desktop app, tapping a string ends it, too |
