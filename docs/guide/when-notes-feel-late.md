# When notes feel late

The delay between pressing a key or picking a string and hearing the note is called latency. Around 10 ms or below feels immediate, like an amp cable; above 25 ms you begin fighting the timing.

In the desktop app, open the controller panel (**Guitar and sound**) and choose **Sound output** to inspect Roadie's output buffer latency. **Play a note** there tells whether the sound comes from the right device. MIDI keyboards and pad controllers send Note On messages immediately on key strike, whereas pitch-to-MIDI guitars need a few extra milliseconds of string vibration first — longest on the low E and A strings — to detect pitch accurately.

## Try this first

1. **Use wired headphones or speakers.** Bluetooth audio always adds tens of milliseconds of buffering.
2. **Use the desktop app** rather than the browser app for critical tracking.
3. **Close heavy background apps** and plug in laptop power so CPU clock speeds stay high.

## Fast response

In the desktop app, switch on **Fast response** under **Sound output** in the controller panel.

On macOS and Linux, Roadie requests smaller audio callbacks — targeting 32 frames at 48 kHz instead of 128 frames, subject to what your audio hardware supports.

On Windows, normal playback shares the system mixer. **Fast response** switches to WASAPI exclusive mode, starting at a 4 ms buffer (or the smallest buffer your driver accepts) and stepping up automatically only if buffer underruns occur. Check **Sound output** for your device's live estimate.

- While exclusive mode holds the output device on Windows, other apps (browsers, games, video players) cannot play audio. Roadie releases the device automatically when minimised or after 15 seconds of silence in the background.
- Switching **Fast response** on or off causes a brief half-second audio pause while the stream reopens.

If an output device does not support exclusive or small-buffer mode, Roadie reports it and continues cleanly with shared output.

When playing [your real guitar](real-guitar.md) through an audio interface, input and output buffers add together; the **Your guitar** input panel displays the combined round-trip estimate.

## Clicks and gaps

Crackles or dropouts mean the CPU missed an audio buffer deadline. In the desktop app, **Dropouts since the start** on **Sound output** increments whenever this happens, and the line below it says what helps. Close background tasks, or put lighter patches (such as modelled **Velvet Lounge** without a full cabinet/reverb stack) on background tracks — sixteen simultaneous tracks each running a full amp, cabinet, echo and reverb chain can saturate a mid-range laptop CPU. If crackles appear only with **Fast response** enabled, turn **Fast response** off.
