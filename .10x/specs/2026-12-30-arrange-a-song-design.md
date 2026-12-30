# Arrange a whole song: design of the first version

**Status:** accepted for building on 2026-12-30. The instruction was to get it done, so the choices marked "chosen here" were made by the team and can still be changed while the pull request is a draft.
**Record:** `../adrs/001-sections-and-group-edits.md`, `../adrs/002-separate-tracks.md`

## What a player can do afterwards

1. Select several blocks and move, duplicate, mute or delete them together, as one Undo step.
2. Copy, cut and paste blocks within a song.
3. Name the sections of a song (Intro, Verse, Chorus), tap one to go there, and copy, paste, duplicate or delete it as a whole.
4. Get one audio file for each track. Together they add up to the mix.
5. Reach the block actions on a phone, where they are off screen today.

Repeating a chorus after verse two in a song with sections: tap `Chorus`, `Copy`, tap `Ending`, `Paste at bar 29`.

## Words

`Block` for a clip and `Section` for verse and chorus, wherever a player can read it. The code keeps `region`. The button `Sections` in Layout becomes `Controls`. `MIDI rhythm` in the browser becomes `Tidy timing`.

## Blocks

- All edits of a group are one Action and one Undo step. Ids that are gone or repeated are skipped. If nothing is left, nothing happens.
- **Move:** the block being held goes to a place and the others keep their distance. The group stops as a whole at bar 1 and at the end of time. Blocks from several tracks stay on their own tracks. A group from one track may change track.
- **Landing:** the group is lifted out first, then only the ground under each block is replaced. Blocks in the gaps stay.
- **Duplicate:** one block as today. Several move on by whole bars, from the bar line before the first to the bar line after the last.
- **Copy** keeps the content in the session and is no Undo step. **Paste** lands at the start of the bar the playhead is in, on the tracks the blocks came from, and replaces what is there. A track counts as the same one if its id fits, both are drums or neither is, and its name or its sound is still the same, because Undo can give an id away again. Blocks whose track is gone are left out and the player is told. The copy is forgotten when another song opens.
- After Paste or Duplicate the new blocks are selected. If something was replaced, the notice is: "This replaced part of another block. Undo brings it back."
- Choosing everything and duplicating again and again may not grow a song past what can be opened again.

## Sections

- A section is a mark on a bar line with a name. It lasts until the next mark, the last one until the music ends. A mark without a name means "no section from here". It is written when a section is put into unnamed time. The panel for a new section offers it as `Section ends here`.
- Marks belong to time. Moving blocks never moves them. If the time signature changes, marks are read at the nearest bar line, and time always moves by whole bars.
- A section is a slice of time on every track, not a list of blocks, so a drum block that runs through the whole song is copied only where the section is.
- **Sections make room, blocks replace.** Pasting or duplicating a section moves everything after it later. Deleting or cutting one closes the gap. The button says which before the tap.
- A note that rings over a cut ends there, as with Split today. Undo restores the exact song. If a note that is heard on the section's first beat was played slightly early, the cut is made just before that note. No note is moved in time to make this work.
- The cycle moves with the music around it.
- While recording, commands that move time are refused: "Finish recording first. This moves the rest of the song." After time has moved, late notes and Capture must not land at old places.
- Delete and Backspace work on blocks only. Deleting a section takes its button.
- Tapping a block always lets go of the section.
- `Create` marks the sections it writes. MIDI export and the AI tools do not know about sections yet.

## Song file

`sections` is added with a default, and the version stays 1. An older Roadie opens the song and plays it correctly, but drops the marks when it saves. The alternative, a version 2, would make older builds refuse the song, and today's browser app can overwrite a song it refuses.

## Screens

- A `Select` switch, as in the note editor: tap adds or removes, a drag from an empty place draws a box, a drag on a selected block moves all, two fingers scroll. With a mouse, Shift-click and Ctrl-click (Command on a Mac) work without the switch. With `Select` off, every gesture of today stays.
- Keys: Ctrl + C, X, V, D and A, Delete, M for a new section, Escape to let go. Left and Right select the nearest block on the armed track when nothing is selected.
- The bar at the foot keeps its places: `Edit` or `Rename`, `Copy`, `Paste at bar N`, `Duplicate`, `Select`, `More`, `Delete`. `More` holds Cut, Split at playhead, Tidy timing, Transpose and Mute. Below 1180 px each action is an icon over its word, and nothing scrolls sideways.
- Sections are one row of word buttons at least 48 px high, above the timeline, at every size. The row is there only when a song has sections, and hides while the note editor is open. On short phone screens the neck strip gives way to it.
- Tapping a section selects it and moves the playhead to it, but not while recording.

## Separate tracks

- One 24-bit, 48 kHz WAV file for each track that can be heard, all the same length and all from the first beat. Fader, pan, Main and Space are in the file. The click and the final limiter are not.
- With every fader at the same level, they add up to the mix before the limiter. If a file would clip, all of them are turned down by the same amount and the player is told.
- Muted, soloed-out, empty and live-guitar tracks get no file, and are named at the end.
- Files are called "01 Drums.wav". The desktop makes a folder, the browser one ZIP. Progress reads "Track 2 of 5: Molasses Bass", with `Cancel`. Nothing is left behind after Cancel or a failure.
- An empty song says "There is nothing in this song to export yet", for the mix too.

## Left out on purpose

Dragging a section, transposing or tidying several blocks, copying into another song, group commands and sections for guests in a live session, sections in MIDI and AI tools, section names that follow the time axis, rendering tracks in parallel, and 32-bit float files.

## How it is proved

- Random edits with every new Action keep all promises about a song, and Undo and Redo return the exact song.
- Today's timeline tests pass unchanged with `Select` off.
- The sum of the separate tracks matches the mix to within -100 dBFS while the limiter is idle.
- A drum block from bar 1 to 32 loses nothing when a chorus is copied out of it.
- In a real browser at 390 × 844 and 1180 × 720, every action is on screen and at least 48 px.
