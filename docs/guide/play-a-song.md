# Play a song

Roadie plays the backing and shows you when to play your part. Try it with a take you just recorded, a saved song or a file from a friend. Tap the name of your song at the top left, or on a phone at the top, and choose **Play a song**. Your open song stays as it is, and you can still undo what you did in it.

## Try four bars

1. Under **Ready to play**, choose your current song, one you saved, or **Slow soul**, Roadie's own example. If your song is empty, [record a few notes](record-and-loop.md) first, or choose **Open a file**.
2. Pick a part and start with **Notes**. Lower **Speed** if you like. For a busy part, choose **Rhythm** first. To play only a phrase, set **First bar** and **Last bar**. In the browser app they are under **Loop and guide**.
3. Tap **Start playing**. Listen for one bar of clicks, then play each note as it reaches the vertical line. On the neck, each lane is a string and each number is a fret. Zero means an open string. Switch to **Keys** for the names of the notes (on a phone, during a pause). The browser app marks the notes that come next on the neck or the keys. The desktop app names them above.
4. Watch for **Early**, **In time** or **Late**. At the end you see your score: how many notes you hit, your longest streak and your personal best. Play the weakest few bars again, or run the part slower or a little faster.

While you play:

- A note you hit keeps its colour on the lanes, and one you missed turns hollow. After a wrong note, Roadie names the one that was due.
- Notes that lie outside the neck or the keys are moved by octaves, and the run says so. With **Keys**, a keyboard of your own gets the notes as they are written.
- **Guide volume** is how loud you hear the part you are learning. Lower it to play that part yourself. With a recording, it only changes the tone that Roadie adds. The recording itself stays as loud as it is.
- **Repeat these bars** plays a section again and again, each time with a count-in. Your last and your best result then stand beside the music.
- **Pause** stops the run, and **Resume** counts in one bar before the music goes on. **Change settings and start over** leads back to the settings. **Finish this run** counts only the notes that were due so far.
- When you have repeated a few bars, a button such as **Back to the whole song** returns to the run you came from.

## Choose a challenge

| Level | What to play |
|---|---|
| Rhythm | Tap once per beat. Any note counts |
| Notes | One note at a time, with space between them |
| Groove | Notes closer together, and chords of up to three notes |
| Full part | Every note of the part, chords included, with the strictest timing |

Each note of the part counts once. A wrong note, or one too many, lowers your result. The right note a little too early costs nothing the first time. A chord adds to your streak when you have played all its notes. What counts is when a note begins, so you can let it ring. **Speed** goes from 50% to 110% in steps of five.

## Choose an input

Play a MIDI instrument, tap the screen or use the computer keyboard. In **Rhythm** you can tap the beat with the space bar or anywhere on the lanes.

For a microphone or a guitar on a cable:

1. Choose it under **Play with** before you start, and wear headphones.
2. Choose **Rhythm** or **Notes** as the level, and play one note at a time. The other two levels do not work with a microphone.
3. **Measure with eight clicks** sets **Input timing**: pluck once with each click. To set it by hand, raise it if Roadie calls notes late that were on time, and lower it if it calls them early.

When you pause, Roadie lets go of this input. If your browser blocks the microphone, look at its permissions for this site, or play with MIDI, touch or the keyboard.

Stop recording and leave any live session first. In the browser app, a song that is playing stops by itself when a run starts. In the desktop app, **Play a song** waits until the song has stopped and the tuner is closed. What you play here is private and does not go into [Capture](record-and-loop.md#capture).

## Open music from another player

- **Roadie songs** (`.roadie.json`) bring their notes as the song plays them, with everything that repeats and every note you moved.
- **MIDI files** (`.mid` or `.midi`) bring notes, parts and timing. They play with Roadie's own sounds. If the tempo changes within the song, the notes follow it, and the bars keep the tempo and the metre of the beginning. If Roadie cannot read a file, export it again as a standard MIDI file.
- **Recordings** (WAV or MP3) stay on your device. Roadie estimates the beat and the notes that stand out. A dense mix, drums, chords and free timing can confuse it, so you can correct what it heard. If the notes are unclear, try **Rhythm**.

To correct what Roadie heard, open **Correct the estimated chart** in the browser app. In the desktop app it reads **Put right what was misheard** and stands beside the other settings. Compare a bar with the recording: **Hear the beat**, **Hear the notes**. Then change the tempo, the first beat, or the time and the pitch of a note, or remove a note. **Drop** takes back all your corrections, and **Bring back** returns them.

**Bring your own copy** names songs from Roadie's list of songs. Choose a file you have permission to use. The browser app sets the matching sound, and asks whether it is the right file if its name is another one. Roadie brings no recording, score or words of these songs. Use **Open a file** for any other.

A recording can be up to seven minutes long and 96 MB in size. MIDI files can be up to 8 MB, and Roadie songs up to 50 MB. A song can have up to 60,000 notes and last up to 30 minutes. If a long run does not fit into the memory of your device, choose fewer bars. A slow speed and a high sample rate need more of it.

Roadie keeps your corrections and personal bests [on this device](privacy.md). Open the same file again to use them. It keeps the last settings of each song too, in the desktop app until you close Roadie.
