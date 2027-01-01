# Arrange and mix

The **Arrange** view shows the whole song: a row for each track, with a block for everything you recorded. Notes from a MIDI guitar keep the colour of the string that played them. The **Mix** view sets how loud each track is and where it stands.

![The Arrange view with tracks for keys, bass, strings, drums and a lead. One block is selected, with its editing actions along the bottom](../../site/pictures/arrange.webp)

## Move things around

- **Move** a block by dragging it along the timeline or onto another track.
- **Shorten or loop** it by dragging its right edge.
- **Tap a block** to show its actions along the bottom: **Edit**, **Copy**, **Duplicate**, **More** and, at the far right, **Delete**. **More** holds **Cut**, **Split at playhead**, **Tidy timing**, **Transpose** and **Mute**. **Transpose** raises or lowers the notes by semitones or octaves, so you can change the key of a part.
- **Take several blocks** with **Select**: tap the ones you want, or draw a box around them. Drag one of them and all move together. With a mouse, hold `Shift` or `Ctrl` (`Command` on a Mac) and click instead.
- **Zoom** with two fingers or the plus and minus buttons. **Show all** fits the whole song on the screen.

**Tidy timing** pulls the notes toward the beat, as strongly as you choose. Your playing is kept, so you can loosen it again later. **Fix it** finds the rhythm and the swing you played in and shows you both. If there is no steady rhythm to find, it says so and changes nothing. In the browser app, listen to the change while the song plays, then keep it with **Apply** or drop it with **Cancel**.

## Copy and paste blocks

Tap **Copy**, then tap the bar numbers where the copy should go. The button beside it now reads **Paste at bar 29**, or whichever bar the playhead is in. The blocks return to the tracks they came from and replace what is there. If they covered something, Roadie tells you, and Undo brings it back.

On a keyboard, `Ctrl` with `C`, `X`, `V` and `D` copies, cuts, pastes and duplicates (`Command` on a Mac). All the keys for blocks are under [Shortcuts in Arrange](play-and-change-sounds.md#shortcuts-in-arrange).

## Work with verse and chorus

![The Arrange view of a song with sections. Their names stand in a row above the timeline. Ending is selected and lit on every track, and the button at the foot reads Paste at bar 49, with Chorus, moves the rest later below it](../../site/pictures/sections.webp)

Songs from **Create** in the browser app already know where their verse and chorus are. Their names stand in a row above the timeline. In your own songs, move the playhead to the first bar of a section and tap **Section** (under **Add** on a phone), or press `M`. Then tap a name, or type your own.

**Tap a name** to go there and to select everything in those bars on every track. You can now copy, duplicate or delete the whole section. Sections make room: whatever comes after a pasted chorus moves later, and deleting a verse closes the gap.

To play the chorus once more before the ending:

1. Tap **Chorus**, then **Copy**.
2. Tap **Ending**. The button reads **Paste at bar 49**.
3. Tap **Paste**.

**Rename** changes the name and the bar where a section starts. **Remove name** takes only the name away and leaves the music. A section lasts until the next one begins. To end it earlier, open **Section** where it should stop and tap **Section ends here**.

A note that rings on past the edge of a section ends there when you copy or cut it. Undo brings everything back as it was. While you record, whatever would move the rest of the song has to wait until you have finished.

An older version of Roadie still opens and plays a song with sections, but the names are gone if you save it there. In a [live session](live-sessions.md), only the host works with sections and with several blocks.

## Add tracks and a drummer

**Track**, below the names of the tracks, adds an instrument. **Drummer** beside it adds a track with one of 18 drummers, from slow brushes for a ballad to a blues shuffle, one-drop reggae and dembow. Tap a pattern to hear it, then **Add drummer**. The sheet says which bars it plays and what it would replace. To make the beat longer, drag the right edge of its block.

Your MIDI controller always plays the track with the warm light beside its name. Tap another track to play that one instead.

To delete a track, open the three dots beside its name and choose **Delete track**. **Undo** brings it back with everything on it.

## Edit notes

Select a block and tap **Edit**, or press `Enter`.

![The note editor in the lower half: a piano roll on the left, notes as coloured bars, and below them a stem for each that shows how loud it is](../../site/pictures/editor.webp)

- **Draw a note** by tapping an empty spot, and select one by tapping it. To take several, choose **Select** and draw a box around them.
- **Move a note** by dragging it, in time or to another pitch. Drag its right end to make it longer or shorter. It follows the **Grid** you choose.
- **See how loud it is** in the stems along the bottom: a taller one was played harder. In the browser app, **Loudness** shows or hides them.
- **See its bends** as a curve on the note itself.
- **Change what you have selected** with the buttons at the foot: **Octave down**, **Octave up**, **Tidy timing** and **Delete**. **Select all** takes every note of the block, and **Done** closes the editor.

On a computer keyboard you can choose, move and change notes with the [shortcuts for notes](play-and-change-sounds.md#shortcuts-for-notes).

## Mix

In the **Mix** view, every track has a fader, a meter, **Pan** for its place between left and right, and **Space** for how much of the room it gets. **Mute** silences a track, and **Solo** silences all the others. **Main**, on the right, sets how loud everything is.

While a track is on solo, the silent ones say so, and **Solo** under **Main** ends every solo at once.

- **Tap a name** to play that track.
- **Tap the number** under a fader to go back to 0 dB. In the desktop app you can also type a level there.
- **Tap Pan** to go back to the centre, and **Space** to go back to the amount that came with the sound.
- **Hold Shift** in the desktop app to move a fader or a knob in small steps.
- **Turn Main down**, or some of the tracks, if Roadie says **Too loud** at **Main**. You read it wherever that volume stands.

![The Mix view: a channel strip with a fader and meter for each track, and Main on the right](../../site/pictures/mix.webp)

## Save and share

Open the song panel by tapping the song's title at the top left (on a phone also under **Menu → Songs and files**).

| | Browser app | Desktop app |
|---|---|---|
| Your song | Saved in this browser as you go. **Save as a file** makes a copy to keep or to share | **Save** puts a file into the folder **Roadie** in your Documents |
| The song as audio to listen to | **Export WAV** | **Audio (WAV)** |
| Each track by itself | **Export separate tracks**, a ZIP file of WAV files | **Separate tracks**, a folder of WAV files |
| Notes for other music software | **Export MIDI** | **Notes (MIDI)** |

The name of a song file ends in `.roadie.json`. A song saved in either app opens in the other, and work that you have not saved is there again when you open Roadie.

A WAV file has everything that is on your tracks. [Your real guitar](real-guitar.md) through a cable is not in it, because Roadie records notes and not sound.

### Separate tracks

To mix a song in another program, or to give someone only your drums, tap **Separate tracks** in the desktop app or **Export separate tracks** in the browser app. Roadie saves one WAV file for each track you can hear, named after its place and its name, such as `01 Drums.wav`.

- All files are equally long and begin with the first beat, so line them up at the start of the other project. With every fader there at the same level, they add up to your Roadie mix.
- Fader, pan, **Main** and **Space** are in the files. The click is not, and neither is the limiter that keeps the finished mix from distorting. Several loud tracks together may need turning down in the other program.
- Tracks that are muted, empty or silenced by **Solo** get no file, and neither does [your real guitar](real-guitar.md). Roadie names them when it is done, so a forgotten **Solo** does not go unnoticed.
- If one track is too loud for a file, all of them are made again, quieter by the same amount. The message at the end says by how much.
- A private browser window has less room for files than a normal one. If Roadie says there is no room for that much audio, use a normal window, mute some tracks or use the desktop app.

A long song with many tracks takes a few minutes. Roadie counts the tracks as it goes, you can play on meanwhile, and **Cancel** leaves nothing behind.
