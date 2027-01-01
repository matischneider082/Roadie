# Arrange and mix

The **Arrange** view shows the whole song: one row per track, and blocks of notes for everything you recorded. Notes played on a MIDI guitar keep the colour of the string that played them.

![The Arrange view with tracks for keys, bass, strings, drums and a lead. One block is selected, with its editing actions along the bottom](../../site/pictures/arrange.webp)

## Move things around

- **Move** a block by dragging it along the timeline or onto another track.
- **Shorten or loop** it by dragging its right edge.
- **Tap a block** to show its actions along the bottom: **Edit**, **Copy**, **Duplicate**, **More** and, at the far right, **Delete**. **More** holds **Cut**, **Split at playhead**, **Tidy timing**, **Transpose** and **Mute**. **Transpose** raises or lowers the notes by semitones or octaves, so you can change the key of a part.
- **Take several blocks** with **Select**: tap the ones you want, or draw a box around them. Drag one of them and all move together. With a mouse, hold Shift or Ctrl (Command on a Mac) and click instead.
- **Zoom** with a two-finger pinch or the plus and minus buttons. **Show all** (**Fit** on a phone) fits the entire song on screen.

**Tidy timing** pulls notes toward the beat grid by the strength you set, while keeping your original performance so you can loosen or undo it later. In the browser app, listen to a change while the song plays, then keep it with **Apply** or drop it with **Cancel**. **Fix it** finds the grid and the swing you played in and shows you those. When there is no steady rhythm to find, it says so and changes nothing.

## Copy and paste blocks

Tap **Copy**, then tap the bar numbers where the copy should go. The button beside it now reads **Paste at bar 29**, or whichever bar the playhead is in. The blocks return to the tracks they came from and replace what is there. If they covered something, Roadie tells you, and Undo brings it back.

On a keyboard, Ctrl + C, X, V and D copy, cut, paste and duplicate (Command on a Mac).

## Work with verse and chorus

![The Arrange view of a song with sections. Their names stand in a row above the timeline. Ending is selected and lit on every track, and the button at the foot reads Paste at bar 49, with Chorus, moves the rest later below it](../../site/pictures/sections.webp)

Songs from **Create** in the browser app already know where their verse and chorus are. Their names stand in a row above the timeline. In your own songs, move the playhead to the first bar of a section and tap **Section** (under **Add** on a phone), or press M. Then tap a name, or type your own.

**Tap a name** to go there and to select everything in those bars on every track. You can now copy, duplicate or delete the whole section. Sections make room: whatever comes after a pasted chorus moves later, and deleting a verse closes the gap.

To play the chorus once more before the ending:

1. Tap **Chorus**, then **Copy**.
2. Tap **Ending**. The button reads **Paste at bar 49**.
3. Tap **Paste**.

**Rename** changes the name and the bar where a section starts. **Remove name** takes only the name away and leaves the music. A section lasts until the next one begins. To end it earlier, open **Section** where it should stop and tap **Section ends here**.

A note that rings on past the edge of a section ends there when you copy or cut it. Undo brings everything back as it was. While you record, whatever would move the rest of the song has to wait until you have finished.

An older version of Roadie still opens and plays a song with sections, but the names are gone if you save it there. In a [live session](live-sessions.md), only the host works with sections and with several blocks.

## Add tracks and a drummer

**Track**, below the track headers, adds a new instrument track. **Drummer** beside it adds a drum track preloaded with one of **18 grooves** — from slow ballad brushes to a blues shuffle, one-drop reggae and dembow. Drag the block's right edge to extend the beat for as many bars as you need.

Your MIDI controller always plays the armed track marked with the warm light beside its name. Tap another track header to arm it instead.

To delete a track, open the three dots beside its name and choose **Delete track**. **Undo** brings it back with everything on it.

## Edit notes

Select a block and tap **Edit**, or press Enter.

![The note editor in the lower half: a piano roll on the left, notes as coloured bars, and velocity stems below](../../site/pictures/editor.webp)

- Tap an empty spot to draw a note, or tap an existing note to select it. To marquee-select several notes, switch from **Draw** to **Select** in the browser app (or toggle **Select** on in the desktop app) and drag around them.
- Drag a note to move it in time or pitch, or drag its right end to resize it against the **Grid**.
- Velocity bars along the bottom show how hard each note was played (toggle **Loudness** in the browser app to show or hide them).
- Pitch bends appear as a curve directly on the note bar.
- Use **Select all**, **Octave down** / **Octave up**, **Tidy timing** and **Delete** along the bottom toolbar (**All** and **Octave** in the desktop app). The bottom bar now edits notes. Tap **Done** to close the editor.

## Mix

In the **Mix** view, every track gets a fader, level meter, stereo pan, and a **Space** send knob for reverb. **Solo** isolates a track, and **Mute** silences it (shown as headphone and muted-speaker icons in Arrange). **Main**, on the right, sets the overall output volume. While a track is on solo, the silent ones say so, and **Solo** under **Main** ends every solo at once.

Tap a name to play that track. Tap the number under a fader to go back to 0 dB; in the desktop app you can type a level there, too. Tap **Pan** to go back to the centre, and **Space** to go back to the amount the sound came with. In the desktop app, hold Shift to move a fader or a knob in small steps. If **Too loud** appears under **Main** there, turn **Main** down, or some of the tracks.

![The Mix view: a channel strip with a fader and meter for each track, and Main on the right](../../site/pictures/mix.webp)

## Save and share

Open the song panel by tapping the song's title at the top left (on a phone also under **Menu → Songs and files**).

| | Desktop app | Browser app |
|---|---|---|
| Your song | A `.roadie.json` file in the `Roadie` folder inside your Documents | Saved in browser storage; export a `.roadie.json` file copy to back it up or share it |
| Audio to share | WAV | WAV |
| Each track by itself | A folder of WAV files | A ZIP file of WAV files |
| Notes for other music software | MIDI | MIDI |

Songs saved in either app open directly in the other, and unsaved work is restored automatically the next time you open Roadie.

Many people keep their Documents in a folder that several computers share. The desktop app never saves over a version of a song that it has not seen. If the file was changed on another computer in the meantime, your song gets a file of its own beside it, such as `Rainy day 2`, and Roadie tells you so. Both versions stay, and you can open either from the song panel.

Exported WAV files render everything on your tracks. [Your real guitar](real-guitar.md) on a live audio input is not included, because Roadie records notes rather than live audio streams.

### Separate tracks

To mix a song in another program, or to give someone only your drums, tap **Separate tracks** in the desktop app or **Export separate tracks** in the browser app. You get one WAV file for each track you can hear, named after its place and its name, such as `01 Drums.wav`.

- All files are equally long and begin with the first beat, so line them up at the start of the other project. With every fader there at the same level, they add up to your Roadie mix.
- Fader, pan, **Main** and **Space** are in the files. The click is not, and neither is the limiter that keeps the finished mix from distorting. Several loud tracks together may need turning down in the other program.
- Tracks that are muted, empty or silenced by **Solo** get no file, and neither does [your real guitar](real-guitar.md). Roadie names them when it is done, so a forgotten **Solo** does not go unnoticed.
- If one track is too loud for a file, all of them are made again, quieter by the same amount. The message at the end says by how much.
- A private browser window has less room for files than a normal one. If Roadie says there is no room for that much audio, use a normal window, mute some tracks or use the desktop app.

A long song with many tracks takes a few minutes. Roadie counts the tracks as it goes, you can play on meanwhile, and **Cancel** leaves nothing behind.
