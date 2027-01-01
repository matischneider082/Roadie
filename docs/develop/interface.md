# Interface rules

Both apps follow these rules. When an app disagrees with one of them, one of the two is wrong. Colours, type and measures are in [the look](look.md).

Each point is one rule, and behind it stands its reason or how far it goes. What is in bold is on the screen, word for word, with “…” for the part that changes. Code style is for keys and for names in the source. Where a heading or the beginning of a point names one app, what follows holds for that app alone. Everything else holds for both.

The build of the website looks for every bold word in the source of the apps and stops at one that is not there. So for a word on the screen the apps are right, and this page follows them.

## Principles

- The transport, the number of the bar, the name of the sound and the count-in can be read from a stool, about 1.5 metres away.
- Whatever a finger touches is at least 48 px. The buttons of the transport, the footswitches of the pedalboard and the arrows that step through the sounds are 64 px.
- At least 8 px lie between two of them.
- A knob answers in its whole cell, not only on its ring.
- Nothing relies on hover, a right-click or a double-click.
- Every sound has the same six sliders: **Tone**, **Drive**, **Motion**, **Space**, **Echo** and **Sustain**. They stand in the order that the player chose in **Layout**.
- Both apps have **Play**, **Arrange** and **Mix**. The browser app also has **Create**.
- The transport keeps its chosen place in every view.
- Words are plain and in sentence case. A control says what happens: **Capture**, and not “Retrospective record”.
- The desktop app fits windows from 1180 × 720 points upwards.
- The browser app is a full workstation at three sizes, and beside them has the stage controller, which fills the whole screen (`ControllerView`).

| Size | The window of the browser app |
|---|---|
| Computer | 1180 px and wider |
| Tablet | 800 to 1179 px wide |
| Phone | 799 px and narrower, or on its side 559 px and lower. Examples are 390 × 844 and 844 × 390 |

## One wording

- Both apps use one set of words. Take a word that is there before you look for a new one.
- The choice that leaves a setting to Roadie is called **Automatic**.
- These are the same in both: **Keep this sound**, **Save changes**, **Import sounds**, **Show all**, **Which song?**, the choice between **Sounds** and **Pedalboard**, and the choice between **Neck**, **Keys** and **Learn**.
- **Main** is the volume of all that is heard.
- **Hands-free** is what frets, pedals and knobs control.
- **Session** is the live session: the button in the second line and the heading of its panel. Browser app: what opens there begins with **Invite people into your song**.
- A clip on the timeline is a block wherever a player can read it, and a `region` in the code.
- A section is a verse, a chorus or another part of the song, and nothing else. So in the desktop app the way back from **Order of the commands** in **Layout** is called **Controls**.
- On macOS the hints for shortcuts use the signs of a Mac keyboard.
- Where a question has a yes and a no, the yes stands on the right.

These things still have a name in each app. A new control gets one name for both.

| What it is | Browser app | Desktop app |
|---|---|---|
| The sheet of the controller | **MIDI controller** | **Guitar and sound** |
| Tuning by sound, in the tuner and its settings | **Use a microphone**, **Microphone** | **Use a microphone or cable**, **Microphone or cable** |
| The order of the commands for pedals | **Change the order**, in **Hands-free** | **Order of the commands**, in **Layout** |
| The sheet with the songs | **Song** | **Songs** |
| A song as sound and as notes | **Export WAV**, **Export MIDI** | **Audio (WAV)**, **Notes (MIDI)** |
| Each track as a file of its own | **Export separate tracks** | **Separate tracks** |

## The frame

### The top line

- Computers and tablets have it. It holds the song button, rewind, play or stop, record, **Capture**, the bar and beat, the tempo with the time signature, **Cycle**, **Click**, undo and redo, and **Main** with its meter.
- Below the name of the song stands how it is kept. Desktop app: whether it is saved. Browser app: **In this browser**, or **AI app can edit** with a lamp while an AI app is let in. The code of that tab stands in the songs sheet.
- A tap on the tempo opens a panel with the tempo, a pad to tap the beat on, **Time signature**, **Click while recording** and **Click volume**.
- The song button ends with a chevron. In the desktop app the time signature does too.
- A guest who may not start the song reads, in the place of the buttons, what the song does and who starts it.
- Desktop app: **Main** gives its place to the level in dB while it moves.
- Browser app:
  - In a window narrower than 900 px **Main** makes way for Play and Record, and a host finds it in **Mix**. Guests keep it, because they have no **Capture**.
  - Undo and redo keep the focus when nothing is left to undo.

### Create (browser app)

- On computers and tablets **Create** has a frame of its own. At the left stands a column with the ways to the other views, **Showroom**, **Tuner**, **Songs and files**, **Ask Roadie** and **Session**. The form is in the middle, the songs are at the right, and the top line lies along the bottom.
- It asks before another song, new or saved, takes the place of one that has undo steps.
- It opens no other song while something is recorded.
- What was chosen in **Advanced** counts over the words until it is taken back.
- It says what it understood and what it cannot do. An instrument that Roadie does not have is named.
- The same words sent once more write another take. Other words keep the notes as far as they fit.
- What came of a tap stands beside the button.

### The second line

- Computers and tablets have it. It holds the names of the views, the controls of the open view (**Sounds** and **Pedalboard** in **Play**), **Showroom** in the browser app, **Layout**, **Tuner**, **Session** and **Roadie**.
- The views stand in the order **Create**, **Play**, **Arrange** and **Mix**. Only the browser app has **Create**.
- Browser app: all of these keep their words at every width.
- The arrow keys go along the names of the views, and `Enter` or `Space` opens one.
- Where no neck is shown, a lamp stands here with the name of the instrument, or with a word or two for what is missing: **No MIDI** or **Allow MIDI**.
- While somebody is at the door and their name could not be read otherwise, **Sounds** and **Pedalboard**, or the way to **Guitar and sound**, make room for it.
- Desktop app:
  - **Guitar and sound** stands before the word **Tuner** while the tuner is open, and in **Arrange** and **Mix** where the strip with the strings has no room.
  - The line also says why there is no sound, with **Try again**. Where the reason has no room, **No sound. …** leads to **Sound output**.

### Notices

- A passing notice appears in the free space of the second line and covers no control.
- Undo and redo say what they did, such as “Undone: Delete block”. In the browser app only screen readers say it.
- Browser app:
  - Where there is no free space, a notice takes the place of a name for a moment.
  - It goes as soon as a sheet, a menu or a small panel is opened, unless it was said by the same tap.
  - In **Arrange** it stays clear of the names of the sections.
  - Trouble with the sound has a line of its own, with **Try again**.
- Desktop app:
  - What went wrong stays until it is tapped away. A long notice folds to one line once it could be read.
  - Beside an open sheet a message stands at the top of the dimmed part.
  - In **Mix**, when the free space is taken or too short, a message lies over the lower part of the faders. It covers no button, no knob and no number, and a fader can be taken hold of above it.

### On a phone (browser app)

- A phone shows one pedal at a time. From top to bottom there are four parts:
  - One line has the name of the song, the bar and beat with the tempo below it, undo, and **Menu**.
  - The pedal in front comes next.
  - Below it stand the names of the pedals. Buttons for the previous and the next one appear when the names do not fit. The open name stays in sight while you swipe or use the arrow keys.
  - At the foot are three switches that never move: **Capture**, Play or Stop, and Record. A long press on Record chooses how recording starts. No sheet covers them.
- On a phone on its side the names of the pedals stand in the first line, and the switches at the right.
- **Menu** leads to every view, **Songs and files**, **Roadie**, **Guitar and MIDI**, **Session**, **Stage controller**, **Showroom** and **Help**.
- Below these it has what is used while playing (**Tempo and click**, **Recording starts**, **Cycle**, **Back to the start** and **Redo**), the volume and the **Extras**.
- The pedals stand in the order **Create**, **Sounds**, **Play**, **Sliders**, **Pedalboard**, **Arrange**, **Mix** and **Tuner**. Each does one thing and has all the height for it.
- The pedals from **Sounds** to **Pedalboard** share the name of the sound and its arrows, in the same place.
- A swipe sideways brings the next pedal, and a tap on its name does the same.
- The neck, the keys, the timeline and the note editor keep every finger for themselves.
- Sliders and knobs let go of a finger that sets off sideways, and their value stays.
- Where a page scrolls, a finger that goes up or down over a sideways slider, a plus or a minus moves the page and changes nothing.
- Nothing on a pedal may need a sideways drag of its own, because that is the swipe. Lists scroll up and down. Only a row that goes on beyond the edge, such as a long row of words or the strips of **Mix**, moves sideways with the finger.
- The way back of a phone, its button or its swipe, closes what is open, one thing at a time, before it leaves Roadie.

### Record and the count-in

- A long press on Record, or a tap on the chevron beside it, opens how recording starts. Both apps have both ways.
- Browser app: the menu has four choices: **Count me in**, **Count me in for two bars**, **Start when I play** and **Start at once**.
- Desktop app:
  - The small panel has two choices, **Count me in** and **Start when I play**, with a line under the chosen one. Below them stands a row **Count-in** with **None**, **1 bar** and **2 bars**.
  - While the count-in is **None**, the first choice is called **Start at once**.
  - A long press on **Click** opens **Click while recording** and **Click volume** as well.
  - The small panels begin below the second line.
- The count-in lies over the view with one large number for the beat.
- Browser app: `Escape` ends the count-in, and the wait for the first note as well.
- Browser app: while a phone waits for the first note, only what stands above the strings is covered, so that they can be seen.

### The instrument

- The state of the instrument sits on the line above the neck or the keys: a lamp, and behind it what is connected, such as the name of the MIDI controller and its mode. When nothing is connected, one quiet sentence says what to do.
- A tap on it opens the sheet of the controller.
- Desktop app: it ends with a chevron, and says **Guitar and sound** before that sentence.
- Browser app: where there is less room it takes a few words, such as **No MIDI**, and at last only **MIDI** beside the lamp.
- In **Arrange** and **Mix** a slim live strip of the neck lies along the foot wherever the height allows it, with the chord that sounds and the state of the controller. So what you play stays in sight.
- On a phone lower than 868 px that strip makes room in **Arrange** for the names of the sections, when the song has any.

The sheet of the controller has four pages in each app.

- Browser app, **MIDI controller**:
  - **Connection** has the state and what helps, keys or strings that light up, **MIDI mode** and **Input** as one line each with a menu in words, **Open the tuner**, **Open the stage controller** and a link to the guide.
  - **Tuning and feel** has **Transpose**, **Bend range**, **Feel**, **Clean-up**, **Notes follow the string** and the tuning of the strings. The tuning comes first for a guitar and last otherwise.
  - **Hands-free** has pedals and knobs under **Song**, **Sounds and tracks**, **Pedalboard** and **Sliders**, and then **Use the two lowest strings as a remote**, which is left out for a keyboard.
  - **Strings** has **String order** and **First channel**.
  - **Tuning and feel** and **Strings** end with an **Undo** of their own and **Back to the usual settings**.
  - Guests have no **Hands-free**. Only those with **Control rig** have the stage controller. Guests on a phone have neither that nor the tuner.
- Desktop app, **Guitar and sound**:
  - **Connection** also has a line for an ordinary electric guitar, with **Set it up**.
  - **Tuning and feel** ends with **If something sounds wrong** (**Bend range**, **String order** and **First channel**) and **Back to the usual settings**.
  - **Hands-free** and **Sound output** are the other two.

### Keys

- Each app lists its keys by the place where they work, such as **On every page**, **Arrange** and **Notes of a block**. Browser app: in **Help**, those of the open page first. Desktop app: in the songs sheet.
- The switch **Letters and digits control the studio** stands with the list. Once it is off, every letter, digit and sign that works by itself rests, in all views. Only `+` and `-` still change how loud a note is, and only while the notes have the focus.
- While the letters play notes, the other letters rest.
- A control that has a key says so to a pointer that rests on it, to the focus and to screen readers.

### Help and the start screen (browser app)

- `?` opens **Help**. It has **What is what**, one line for every word on the screen, and **Keyboard shortcuts**.
- On the start screen **Start** has the focus, so `Enter` is enough. Other keys rest until then. For a guest who is back after a reload it says **Play on**.
- A question such as **Open the song from this link?** is answered in that place, and `Escape` gives the answer that changes nothing.

## Play

At the top stands the name of the sound, with one line below it and large arrows beside it. Then come the list of sounds and the six sliders, and along the bottom the instrument on the screen with the choice between **Neck**, **Keys** and **Learn**. How the parts can be moved is under [workspace layout and clips](workspace.md).

### The name of the sound

- The name leads to the search. Browser app: **Which song?** stands beside it, on phones above the kinds of sound. Desktop app: the name itself is the button, and where the list is out of sight **All sounds** leads there as well.
- The line under the name says first of all whatever is out of the ordinary, with what helps: that nothing is heard of the track (**Unmute**, **End solo**), or that a recording is on its way. Otherwise it says what the sound is for.
- Browser app: the line also says
  - whose track it is, when a guest may only look,
  - **Changed.**, with **Keep this sound** and **Put back**,
  - and that changes are gone, with **Put them back**.
- Desktop app: the line also says what a footswitch has just changed. A sound that was changed is marked **Changed** beside its name, and a tap on that word offers **Keep this sound** or **Save changes**, and **Put back**.

### The list of sounds

- It has seven kinds, from **Keys** to **Drums**, and beside them **My sounds** and **Roadie Radio**. **My sounds** also has the sounds **Played lately**.
- Browser app: **My sounds** comes first, and the radio stands apart at the end. Desktop app: both stand at the right.
- The arrows beside the name go along the shelves in their order, from the end of one kind to the next. Drums stay among drums.
- Browser app: the arrows stay within **My sounds** or a station while that is open.
- While a recorded instrument loads in the background, a thin line of progress says that a modelled stand-in plays.
- When a recording cannot be loaded at all, the app says so and what helps. Desktop app: once. Browser app: under the name of the sound, with **Try again**, and it asks again by itself once the connection is back.
- Browser app: a recording that Roadie does not have is no fault, so nothing asks to be pressed. **You hear a stand-in.** begins the description, and the list marks the sound **Stand-in**.

### The sliders

- A slider that was moved shows a reset arrow beside its number and a small ring at the place that is saved with the sound. A tap on the number resets it.
- A slider whose unit on the pedalboard is switched off is dimmed, and reads **Off** in place of its number. A tap on **Off** switches the unit on again.

### Neck and keys

- Both take several fingers at once.
- On **Keys** a tap nearer the front edge is louder.
- On **Neck** a finger that slides along a string goes from fret to fret. One that pulls across it bends the note, and the string is drawn to the side with it. One that sweeps over the strings strums.
- Browser app: it tells each of these once, on the instrument, after the first notes. Desktop app: it tells them together at the first touch.
- Browser app: both can also be played with `Tab`, the arrow keys and `Enter`.
- Browser app: where eight frets or fewer fit, **Position** moves the neck to fret 1, 5, 9 or 13.
- **Type to play**, or the key `N`, lets the letters of the computer keyboard play. They play by their place on it, and not by what is printed on them.
- Browser app: the letters play the neck as well, and stand on what they play. Desktop app: they play the keys, and `N` brings those into sight.

### Learn

- It teaches chords, scales and modes on the neck, or on the keys for whoever comes from **Keys**.
- Browser app: the marks lie on the instrument itself, which can be played around them, and the words stand where the sounds are. Desktop app: every fret and every key can be tapped.
- Desktop app: on the neck **Horizontal** and **Vertical** share one lesson, with its fingering and its notes.
- **Listen** becomes **Stop example** while the example plays, and only **Stop** on phones narrower than 360 px. On the keys it plays what lies under one hand.
- Under **Try a substitute** and **Chords in this scale** a chord has a few plain words for what it does, and a whole sentence for whoever looks at it or has chosen it.
- **Back** leads back to where such a chord was chosen, in the desktop app after every change of the lesson.
- Desktop app:
  - **Slower**, **Repeat** and **Long sustain** change the example.
  - **Long sustain** is on at first. It lets a chord or the last note of a scale sound 3.5 seconds longer. Single notes stay at 0.32 seconds.
  - The menu **Sound: …** changes the track that is armed (`SetPreset`) and says so. It offers the nearest sounds and leads to **All sounds**.

### Roadie Radio

- It shows its 23 stations first.
- A station opens in the same place, with its sounds for chords, lead and bass, each with its role and a hint how to play it, and with **Add drummer**. **All stations** leads back.
- Desktop app: **Which song?** stands above the stations, and a sentence says that Roadie plays no radio and what to do instead.

### Play a song

- It has one entry, among the songs.
- The chooser puts first what can be played at once: the song that is open, if it has notes, the songs saved last, and Roadie's example. Then come a file of the player's own and the suggestions from the catalogue, which need a matching file from the player.
- A file with another name is not refused. The browser app asks about it, and the desktop app opens it under its own name.
- Part, difficulty, speed, the range of bars, guide, input and corrections belong in the setup, before the run.
- Bars are typed. In the desktop app they are also chosen with one drag or two taps.
- While a song is played, the moving cues, the fixed playhead and the instrument get the room.
- The count-in, the timing, the streak and the progress stand near the music.
- Browser app: the notes of the next beat are marked on the neck or the keys. Desktop app: what comes next is named above them.
- A run is left only through its pause, which offers **Change settings and start over** and **Finish this run**.
- Browser app:
  - One button in the header is both **Pause** and **Resume**, and keeps its place.
  - In small windows the choice between neck and keys shows in the pause only.
- Desktop app: **Resume** stands beside the other two.
- After a pause, one bar is counted in before the music goes on.
- The results offer the weakest phrase, a slower or a faster run, the way back to the run it came from, and the settings.
- A run in which nothing was heard says so, and is no best.
- All four levels use the shared chart and the shared judge.
- The microphone is used only when the player chooses it, and only for **Rhythm** and **Notes**.
- Loading a file to practise leaves the open project, the history of recordings and **Capture** alone.
- Which music is supported and how a run is scored is in the [guide](../guide/play-a-song.md).

### Which song?

- The search takes the area above the neck, so that a keyboard on the screen never hides its results.
- The results follow every keystroke. They forgive missing accents, capital and small letters, a “the” at the beginning and small typing mistakes.
- The best match is marked. `Enter` takes it, the up and down arrows go from row to row, and `Escape` closes the search.
- Letters, `Space` and `Backspace` always go to the search field, also after a tap on the empty space beside it. They never set off a shortcut.
- The same search finds sounds: by name, instrument, kind and description.
- Browser app:
  - The number of songs and the number of sounds that were found are two buttons above the results. What was typed decides which comes first.
  - On phones the search closes when its pedal is left.
- Desktop app:
  - The two halves are called **Songs** and **Sounds**. Each shows 40 at most, and says how many fit.
  - From 900 px the results stand in two columns, and the left and right arrows go from one to the other.
  - A sound that was chosen leaves the search open until **Done**.
- A song that is picked puts the sound of its first part on the armed track, and is pinned above the name of the sound.
- A pinned song shows its title and artist, its parts (such as chords, lead and bass), a hint how to play, **Add drummer**, **Preview**, **YouTube Music** and a button to close it.
  - **Add drummer** reads **Drummer added** once there is one, and **Preview** reads **Stop preview** while it plays.
  - Browser app: **YouTube Music** and **Share this tone** are in the menu **More for this song**. On a small phone held sideways **Add drummer** is its first entry.
- While a song is pinned, the arrows beside the name of the sound, and the commands **Next sound** and **Previous sound**, step through its parts.
- The pin belongs to the view and is not saved into `.roadie.json`.
- On a drum track the melodic parts of a song wait and say why, so that the drummer keeps the kit.
- **Not in the list. Ask for it** opens **Sound design** with what was typed. A tone that is kept there is named after the song. Below what was found it says **Another song? Ask for it** or **Another sound? Ask for it** instead.
- How songs are matched is the same in [`findSongs.ts`](../../apps/web/src/ui/play/findSongs.ts) and [`search.rs`](../../apps/native/src/ui/play/search.rs). Change both together, or neither.

### Pedalboard

- It takes the place between the name of the sound and the instrument, and the rest of **Play** stays. On phones it is a pedal of its own.
- Seven units stand in the order of the signal: **Instrument**, **Leveller**, **Dirt**, **Amp**, **Motion**, **Echo** and **Space**.
- Desktop app: all of them stand side by side.
- Browser app:
  - They stand side by side in windows from about 1024 px. Upright tablets have two rows. Phones show one unit below the other, and held sideways two columns.
  - Where a row is wider than its place, as beside Roadie, its edge names what is behind it, and a tap goes there.
  - In a window that is too low for the board, or for the board and a song, what stands above the neck moves up and down, and the neck keeps its place.
  - The way of the signal stands in words beside the name of the sound, or in a row of its own where there is no room beside it.
- **Echo and space** chooses between **After the amp** and **Before the amp** (`shape.preEcho`), and belongs to both units. Browser app: it stands with the way of the signal. Desktop app: in the line above the board.
- Desktop app: in the menus of the board `Space` tries a kind and leaves the menu open, and `Enter` takes it.

Each unit has one or more choices in its head, its knobs, and a footswitch with a ring of 64 px and a warm lamp for its state.

- **Instrument** chooses the voice, with the recorded ones first, and has the knobs **Tone** and **Sustain**. In place of a switch it has **Hear it**.
  - The groups are **Pianos**, **Organs and keys**, **Guitars**, **Basses**, **Strings**, **Winds and brass**, **Voices**, **Percussion** and **Synths**. **Others** is only for what an add-on brings without a group.
  - Desktop app: **Your guitar** has the knobs **Input** and **Gate** instead.
  - Desktop app: while the menu is open, typing finds an instrument by its name.
  - Browser app: when its recording is not here, the unit says **Stand-in for** over the name.
- **Leveller** chooses the character of the compressor, **Optical**, **FET** or **Stomp**, and has the knobs **Gate** and **Amount**. **Gate** is for the noise of the input, and works also while the leveller is switched off.
- **Dirt** has seven circuits, **Overdrive**, **Distortion**, **Fuzz**, **Boost**, **Clear drive**, **Ratchet** and **Octave fuzz**, and the knobs **Amount** and **Tone**. While it is empty its place is dotted and reads **Add dirt**.
- **Amp** has four choices and four knobs.
  - **Amp** is the head: 18 of them under **Clean**, **On the edge**, **Heavy** and **Not an amp**, after **No amp**.
  - **Cab** is the speaker cabinet: 14 of them, with **Matched cab** and **Direct**.
  - **Mic** is the place of the microphone: 6 of them. It is dimmed and has no effect when the cabinet comes out as **Direct**, and says why: **Not used with Direct**, **Not used with this amp** or **Not used without an amp**.
  - **Mod** is **Stock**, **Boost** or **Hot rod**, on the heads that are modelled.
  - **Gain**, **Bass**, **Middle** and **Treble** work without an amp too.
  - Browser app: **Info** in its head, which screen readers call **Info about the rig**, opens what is known about the head, the cabinet and the microphone in use. Each has its notes, sources and links under the name it has on the unit. **Open in Showroom** stands below them.
- **Motion** has nine kinds of modulation and the knob **Amount**. While it is empty it reads **Add motion**. An effect that is added is switched on at once, and a **Motion** slider near zero goes to 40.
- **Echo** has four kinds, **Tape**, **Analogue**, **Digital** and **Reverse**, and the knob **Amount**.
- **Space** has five kinds, **Studio**, **Spring**, **Plate**, **Hall** and **Shimmer**, and the knobs **Reverb** and **Room**.

These hold for all units.

- A unit that is switched off has a dark lamp and dimmed knobs, and the line of the signal goes around the ring of its footswitch. Its knobs can still be turned.
- Browser app: a lamp on the board is lit only for what can be heard. An effect whose amount is 0 has a dark lamp too, and its footswitch brings it in at 40 %. Otherwise it would switch something silent off.
- Dragging up or down anywhere on the cell of a knob turns it smoothly, cuts off no note and shows the value as it changes, in dB for **Gate** and the tone of the amp.
- One drag, or one tap on a footswitch, is one step of undo.
- Browser app: presses of an arrow key that follow each other within 0.8 seconds are one step too, on every knob, slider and fader. The value shows in large type until they rest.
- The keys `1` to `6` switch **Leveller** to **Space** while the board is in sight, unless a menu or a text field is open. They rest while letters play notes, or when letters and digits are switched off. The footswitches then show no digits.
- MIDI pedals that were taught, the stage controller and frets 15 to 20 on the A string switch them from every view. A short notice says what happened, such as “Echo off” or “No dirt in this sound”.
- Browser app: on the board the lamp is the answer. What a key has done is always read aloud.
- An empty place has no lamp. In both apps its key switches nothing, and a notice says so.
- Two valves glow as far as **Gain** is turned up, when the amp is on and has room for them.
- The shapes of all gear are original. They never copy the look or the colours of a brand.

Desktop app: **Your guitar** (`VoiceParams::Live`) sends the input of an audio interface through the pedalboard.

- Its foot shows the input and its level, or that the input is off. A tap opens the switch, the choice of input and the warning about feedback from loudspeakers.
- The input is always off when Roadie starts, so that opening a song can never switch on a microphone unnoticed.

### 3D Showroom and `ProfileStudio` (browser app)

- **Showroom** in the second line, or **Open in Showroom** in the **Info** of the pedalboard, opens it (`GuitarShowroom.tsx`).
- It has 13 tabs: **Guitars**, **Basses**, **Drums**, **Keys**, **Strings**, **Trumpets**, **Sax**, **Flute**, **Amps**, **Cabs**, **Mics**, **FX** and **My profiles**.
- Its 39 models are made in code and drawn with WebGL2 (`SHOWCASE_MODELS` in `apps/web/src/ui/showroom/geometry.ts`). They can be turned, and have views to choose from.
- Cabinets, microphones and effects are named after their models here, and in plain words on the pedalboard. Each place says what the other calls them, and the search knows both names.
- Its search goes through the 102 entries of the encyclopedia (`crates/rh-dsp/presets/encyclopedia.json`), all with their sources: 33 instruments, 19 amps, 16 cabinets, 6 microphones and 28 effects.
- Beside them stand locked hashes (`roadie-derivation/v1`), measured numbers, and bars from 0 to 100 to compare sounds by.
- **Audition** plays an item just as the armed track would sound with it, and the main button (**Put on …**) puts it there. Both ask `soundWith` in `putOn.ts`.
- The room opens at what the track has.
- After the main button was pressed the room stays open, says what has changed and offers **Undo**. Where the track holds another kind of sound, **Add it on a new track** stands beside the button.
- Hashes and measured numbers are folded away under **For developers**, on instruments and profiles only.
- On a phone the search and the categories lie behind the button that names the category.
- **Measure a sound** under **My profiles** opens `ProfileStudio` (`apps/web/src/ui/showroom/ProfileStudio.tsx`). It measures a recording from a file, or one note through the microphone, whose three seconds begin with the note.
  - It measures in the browser, and the same recording always gives the same numbers (`apps/web/src/core/measureProfile.ts`).
  - It recommends a rig that fits and builds it: a pickup, the **Amp** with its modification, **Cabinet** and **Microphone**, **Drive** and **Compressor**, **Echo** and **Reverb**. **With an amp and effects that suit it** switches it on and off.
  - It opens `.rhprofile.json` (`roadie-derivation/v1`) and `.rhsound.json` files, and downloads a profile as `.rhprofile.json`.
  - **Save** keeps the profile and leaves the track alone.

## Arrange and Mix

### Tracks and blocks

- The heads of the tracks stand at the left, with **Mute**, **Solo** and the volume. On phones they can be folded away.
- **Mute** and **Solo** are words with a lamp, as in **Mix**.
- Below 1180 px the volume is in the menu of the track. From there notes can also be written at the playhead.
- A tap on a track arms it, so that you play it.
- A tap on a block selects it and shows along the foot what can be done with it.
- Dragging a block moves it. Dragging its right edge trims or loops it.
- While blocks are dragged nothing changes yet. The tag beside them says what the drop would replace.
- A pinch and the wheel zoom.
- **Cycle** is a span in the colour of the lamp, between two repeat signs in the ruler. Its handles are 48 px and can be dragged.
- Only its line and its signs belong to the cycle. Beside them and just below, its strip is a part of the ruler.
- The playhead and both ends of the cycle are sliders for the arrow keys.
- The track of a guest shows their name and a thin ring with their initial, in the colour they have in the session. These colours are not those of the six strings.

### What is selected

- What can be done with it keeps its place: **Edit** for a block or **Rename** for a section, then **Copy**, **Paste at bar …**, **Duplicate**, **Select**, **More** and **Delete**.
- **More** holds **Cut**, **Split at playhead**, **Tidy timing**, **Transpose** and **Mute**.
- Below 1180 px each of them is an icon over its word, at least 48 px wide, and nothing scrolls sideways. Adding a track and zooming step aside there while something is selected.
- Under 600 px the name and the bars stand in a line of their own above them.
- Under 375 px **Duplicate** stands in **More**.
- All these widths are those of the view, which Roadie's panel makes narrower.

### Copy and paste

- **Paste at bar …** is there once something was copied. It goes to the start of the bar that the playhead is in, and the number on it follows the playhead.
- Beside it stands what it will do, such as “Chorus, moves the rest later” or “5 blocks, replace what is there”. Where the button is only an icon and a word, that line says the bar as well.
- What **Paste** and **Duplicate** have made is selected.
- When something was replaced, a notice says so.
- Whoever has no undo is asked before a block, several notes or what a copy lands on is gone for good. That is a guest without the right to change the song.

### Sections

- The names of the sections are one row of words above the timeline, at least 48 px high at every size. A long row scrolls sideways.
- The row is there only while a song has named sections, and not while notes are edited.
- A tap on a name selects the section and lights its bars on every track. It also moves the playhead there, but not while recording.
- A second tap leads back to the first bar of the section. Once the playhead is there, a tap lets go of it. So does a tap on a block.
- **Section**, or the key `M`, opens **New section at bar …** with **Intro**, **Verse**, **Chorus**, **Bridge**, **Break**, **Ending** and **Own name**. Where another section goes on, **Section ends here** stands there too.
- If a section begins at that bar already, its **Rename** panel opens: the same names, **Starts at bar**, **Remove name** and **Done**.
- For a section, **Duplicate** and **Delete** move the rest of the song. For a block they leave it alone.
- What happens to the rest of the song can be read before the tap, and in full in the name for screen readers.
  - Beside **Paste at bar …** it is the line about what was copied.
  - Browser app: **makes room** stands below the word **Duplicate**, and **closes the gap** below **Delete**. Where a word stands under its icon, **Duplicate and Delete move the rest** stands beside the name of the section instead.
  - Desktop app: **Duplicate** also says **Makes room**, and **Delete** says **Closes the gap**. Where the buttons have no room for a second line, one line above them says both. It is kept free for every song with sections, so that the tracks stand still when one is tapped.
  - The same buttons for a block say nothing. A copy replaces what it lands on, and a notice says so afterwards.
- Only the **Delete** button removes a section, never the key.
- Guests in a live session do not see sections, and have no **Copy**, **Cut** and **Paste**.

### Several blocks

- **Select** is a switch, as in the note editor. While it is on,
  - a tap adds or removes a block,
  - a drag that begins anywhere but on a selected block draws a box, which adds to what is selected,
  - a drag on a selected block moves all of them,
  - and two fingers scroll.
- While it is off, every gesture of a finger is the one for a single block.
- Without the switch, a click with `Shift` or `Ctrl` (`Command` on a Mac) adds or removes a block, and a drag with `Shift` draws a box.
- Blocks from several tracks stay on their own tracks.
- Guests in a live session select one block at a time and do not see **Select**.

### With the keyboard

- When nothing is selected, the left and right arrows select the block on the armed track that is nearest to the playhead. After `Escape` they go on from the block that was let go, so that every block can be reached.
- With a block selected, the left and right arrows move it in time, and `Alt` with the up or down arrow takes it to another track. The up and down arrows alone always lead to the previous or next track.
- `Shift` with an arrow adds the next block that way, and `Enter` opens the notes of a block.
- `Ctrl + A` selects all blocks. `Escape` lets go of them and switches **Select** off.
- `Ctrl` with `C`, `X`, `V` and `D` copies, cuts, pastes and duplicates blocks or a section. On a Mac it is `Command`.
- While words are marked somewhere, such as an answer of Roadie, `Ctrl + C` copies those, until the timeline is used again.
- When a button at the foot is gone after it was pressed, the focus goes to the same place in the new line, or to the nearest one before it.
- A line for screen readers says what is selected and what was copied.
- Desktop app:
  - Only a text field keeps every key. A button, tile or slider that was reached with `Tab` keeps `Space`, `Enter` and the arrows. All other shortcuts, undo among them, still work from there.
  - Another song begins with nothing selected and **Select** off.

### Notes

- The note editor takes the lower half of **Arrange**. The tracks above it become narrow lanes, and the line at the foot has the tools for notes: **Select all**, **Octave down**, **Octave up**, **Tidy timing**, **Delete** and **Done**.
- Stalks below the notes show how loud each of them is, and curves over the notes show their bends.
- Browser app: **Draw** and **Select** choose what a finger does, and **Loudness** shows or hides the stalks. Desktop app: **Select** is a switch, and the stalks are always there.
- The left and right arrows choose a note, and then the arrows move it. `Shift` with left and right changes its length, `+` and `-` its loudness. Once `Tab` has brought you to the notes, `Enter` writes one, and only one while it is held.
- While notes or a sound are open, the instrument is lent to their track. It goes back when they close. Nothing is lent while Roadie records or waits to, because a recording stays on its track.

### Mix

- Each track has a strip with a fader, a meter for peak and level, **Pan**, **Space** for what goes into the room, and **Mute** and **Solo** as words with a lamp. **Main** stands with them. One scale in dB at the left is for all.
- The name of a strip has a lamp for the track you play, and a tap on it plays that track.
- While a track is on solo, every silent strip says so (**Silent, … is on solo**), and **Main** shows a lit **Solo** that ends it.
- **Too loud** appears at **Main**, here and wherever else that volume stands, while the loudest moments are held back and for three seconds after. Browser app: it takes the place of the meter lines.
- Browser app:
  - A tap on a number that was changed goes back to 0 dB, and a tap on **Pan** or **Space** to where it came from.
  - The arrow keys leave 0 dB with the first press, and stop there once on the way across. Only a finger is held there.
  - For guests **Only for you** stands under **Main**.
  - A song without tracks offers **Track** and **Drummer** in the place of the strips.
  - On phones the band stays in **Arrange**.
- Desktop app:
  - The number under a fader opens a small panel, in which the level is typed, goes in steps of half a decibel or back to 0 dB.
  - `Shift` makes a fader or a knob move a tenth as far.
  - A knob that was turned has the reset sign.

### Export

- **Separate tracks** in the desktop app and **Export separate tracks** in the browser app use one set of words, which come from the core.
- While it works, it says which track it is at, such as “Track 2 of 5: Molasses Bass”. At the end it says how many files there are, which tracks were left out and whether all were turned down.
- **Cancel** stands beside the count, is at least 48 px high, and can be reached with the keyboard.
- The result is all or nothing: no folder and no download before the last track is done.
- If another program keeps the finished folder from getting its name, the files stay where they were made, and the notice says where.
- An empty song says **There is nothing in this song to export yet.**, for the mix as well.

## Tuner

- It takes the place of the open view, and the way to the other views stays.
- It can be read from two metres away: the name of the note in the colour of its string, how far off it is, such as “14 cents low”, and what to do in one plain word, such as **Tighten**.
- Below stand the scales of the six strings, with the high e on top as on the neck, and one band **In tune** in the middle. Each string says how it is: how far off, such as “8 low” or “3 high”, **In tune** or **Not heard yet**.
- A tap on a string holds it, and a second one lets go.
- Browser app: on phones and in windows lower than 720 px each string has a key of its own for that. They are a row of six below the scale, or two columns of three at its left on a phone on its side and in those low windows.
- In tune, the note, the band and the label turn to the warm colour of the lamp.
- While the instrument that is tuned plays through Roadie, the tuner says **Your sound is off while you tune**. On phones it says **Sound off**.
- As long as nobody knows how the switch of a multi-channel guitar stands, the tuner asks for a few notes and does not guess a string.
- What is in the way stands in the place of the note: a short headline, a reason, and buttons for what helps. Examples in the browser app are **This microphone is silent**, **Stop the song first** and **This controller has no strings to tune**.
- **Any note** stays on until it is switched off. In the desktop app a tap on a string ends it too.
- The settings hold where it listens, the tuning, **Pitch of A** and **Sweetened**.
- Browser app:
  - A microphone that was used last listens again after a tap on **Tuner**, the key `T`, the menu or a pedal. A swipe on a phone that arrives at the tuner leaves it off until **Use a microphone** is tapped.
  - A tuning of one's own stays in the settings as **Own tuning**.
  - What is read aloud is one sentence, such as “String 4, D, 31 cents low, tighten.”
  - `Esc` closes a menu, then the settings, then the tuner.

## Roadie

- The button in the corner and the key `S` open Roadie beside the view.
- A request can search the guide or work the studio.
- The song is touched only when every word was understood. What was not is answered with requests that work, or with the place in the guide that leads on. Those lines are buttons.
- An answer is read from its beginning.
- After `Enter` the field keeps the keys, so that what is typed next is never a shortcut. The first `Escape` gives them back.
- **Float** lifts the panel off its side. Browser app: it goes to the lower right of the view, and its corner offers sizes and places, so that nothing has to be dragged.
- Roadie itself answers on the device, and that conversation stays private.

Sound design is a page of its own, for a model and up to three ideas.

- It has prompts to begin with, the setup of a service, one tap to compare, and a way back to the sound from before the last wish. In the browser app there is also a way back to the one from before the conversation.
- Browser app: a wish goes on while the panel is closed, and what comes of it waits for a tap. **Tune** opens the pedalboard beside the panel, and on phones in its place.
- Desktop app: the first idea goes on the track at once, and closing the panel cancels the wish.

On a phone **Menu → Roadie** opens the panel over the full width. On its side the picture and the commands stand beside the talk.

## Live session and Companion Controller

### The host's panel (desktop app)

- It opens at the right of any view, also beside the tuner.
- Before a session it has the name of the host, then **Same Wi-Fi** and **Anywhere**, each with one plain explanation.
- Whoever is about to invite people reads that no whole band has tried this yet, with the way to what the guide says about it.
- **Anywhere** asks for permission before it downloads or starts `cloudflared` for the first time. Where Cloudflare's program is missing on macOS or Linux, the panel leads through three steps, with a button that opens the file for this system.
- During a session it has four tabs: **People**, **Same Wi-Fi**, **Anywhere** and **Settings**.
- **End session** stays at the foot. It asks again only when guests are connected.
- Both tabs with an invitation have a switch **Controller** above the code, with the words **Phone or tablet as a pedalboard**. It adds `&mode=controller` to the code and to the link that is copied.
- Below the code stands whom it is for. No address is shown.
- A QR code is dark on white, with a quiet zone of four modules, and each module begins and ends on a whole pixel of the screen.
- Each person is shown with their initial in a ring of their colour, their name, their sound or **Controlling your rig**, their connection in one word (**Good**, **Slow** or **Away**) and a menu of what they may do.
- That menu has **Listen**, **Play**, **Play and change the song** and **Control rig**, and also **Mute** and **Remove**. **Remove** stands apart at the end and says how long it lasts.
- Under somebody who is slow stands what it means for the music.
- Under the list stands what guests did, the last ten things.
- A knock appears where the second line has its notices: **wants to join** or **wants to connect as a controller** after the name, with **Not now** and **Let in**. It covers neither the transport nor the neck.
- The two buttons answer only after 0.6 seconds, so that a double tap meant for something else does not press them. The name can always be read before **Let in** can be tapped.
- **… has joined.** and what guests did to the song pass through the same place.
- A knock asks the system for attention when Roadie is not in front.
- The button **Session** has a lit lamp and, from the first guest on, their number.

### The guest's door and workstation (browser app)

They are in `apps/web/src/ui/jam`.

- The door shows the glowing emblem of an amp, says in a sentence what Roadie is, and has a field for the name.
- It has two answers: **Join as a player**, which is chosen at first, and **Connect as a controller**, which `&mode=controller` chooses. The button then reads **Join** or **Connect**.
- After 20 seconds of waiting it says that a knock is only a quiet note on the host's screen.
- After a refusal the form is there again. Every end has a way on, at least **Play on by yourself**.
- A connection that was lost is called **Connecting again** everywhere, with **Try now**.
- The heading of each step takes the focus and names the tab of the browser.
- Guests who play or listen have a slim top line with the people and **Leave**.
- What only a host can do is left out, and not shown as switched off: opening and saving files, exporting, **Capture**, **Sound design** and teaching pedals.
- Whoever may only listen gets a calm view for that.
- A guest can look at the sound and the pedalboard of somebody else. What they may not change there is switched off and stays readable.
- Undo goes through everybody's changes, so it needs the right to change the song. Whoever does not have it reads why.
- A guest whose browser makes no sound is told once that their notes are heard from the host's speakers.
- After a reload the open view is there again.
- Guests on phones have one page:
  - the people and **Leave**,
  - whether the song stands, counts in, plays or records, and at which bar,
  - **Play** and **Record**, as far as the host allows them,
  - their own sound, with its list and the way back to the one before,
  - a lamp for the MIDI controller, and the neck or the keys,
  - and on a phone on its side that is narrower than 560 px all of this scrolls, so that the strings keep their distance.
- Listeners on phones have the state of the song, the bar and a volume of their own.
- Without a link to a session, **Session** explains that live sessions are hosted from the desktop app.

### The Companion Controller (browser app)

It is the stage controller, and its code is `apps/web/src/ui/controller/ControllerView.tsx`.

- It opens by itself for whoever is let into a session with **Control rig** (`Rights::Control`).
- It also opens without a session, for example on a phone under **Menu → Stage controller**.
- After a reload it is there again.
- In a session it has no track of its own and makes no sound on the phone. It mirrors `GuestView.armed` and `GuestView.tuner`, and works the rig and the transport of the host at once.
- It keeps the screen awake where the browser can. On a plain `http` address, so on **Same Wi-Fi**, no browser can, and a strip says so until **Got it**.
- Its head shows what is controlled: **This device only** with **How to connect**, or the host with a lamp and the connection in words.
- Beside that stand arrows to the previous and the next track with its place among them, such as “Track 1 of 4”, the bar and beat and the tempo as they run, and **Exit** where the controller is a view, or **Leave** where it is all that the device shows.
- While the connection is gone or the device is muted, the deck is dimmed under large words.

It has three decks, and each fills the window.

- **Pedals** has six large footswitches, **Leveller**, **Dirt**, **Amp**, **Motion**, **Echo** and **Space**, with lamps and the names of what is in them.
  - The keys `1` to `6` press them. An empty place opens **Add …** with the kinds of dirt or of motion.
  - **Tone and rig** lies over the footswitches, which never move. It has all six sliders and quick choices for **Dirt**, **Amp** and **Motion**.
- **Shortcuts** has the sound large at the top, with arrows to the previous and the next one. Right under it is quick recall: a pad for every track or for six sounds, as chosen with **Tracks** and **Sounds**, with the keys `1` to `9`.
  - Below are large pads for **Rewind**, **Play** or **Stop**, **Record**, **Start when I play**, **Capture**, **Cycle**, **Click**, **Tap tempo**, **Tuner**, **Undo** and **Redo**. **Record** follows the choice of the transport.
  - **Panic** stands apart.
- **XY pad** has two sliders on one pad over the whole screen, and keeps the finger that began on it.
  - There are four pairs of sliders to choose from, and any other pair. Two sliders change places when both directions would have the same.
  - A ring marks the values of the sound itself, and a tap on it goes back to them.
  - **Latch** keeps the place when the finger leaves. **Spring** goes back to the values of the sound.

## Hands-free on the instrument

- A MIDI keyboard or guitar that is connected works at once. The first track is armed with a sound that is ready, and Roadie finds out by itself whether the instrument uses one channel, several or MPE.
- **Capture** always keeps the last five minutes of playing. One tap makes a block of an idea that was not recorded.
- **Start when I play** waits for the first note and does not count in.
- **Cycle** records a new layer on each pass. Undo takes off the last pass, and the music goes on. So while Roadie records, a message about another change says that Undo can bring it back once the recording has stopped.
- Frets as buttons: the same high fret (15 to 20) plucked twice quickly on the low E or the A string works the transport, the sounds or the footswitches of the pedalboard. It counts only when what is played around it rules out notes, strums, runs and harmonics.
- Any footswitch or knob that sends MIDI can be taught to give a command (`RemoteCommand`) or to move a slider, under **Pedals and knobs** in **Hands-free**.

## When something is missing or fails

- Say plainly what happened, then what to do next, with one button that helps where there is one. No error codes, and no blame.
- No MIDI controller: the line above the neck says so, and invites to connect one or to tap the neck or the keys on the screen.
  - On an iPhone or iPad no browser has MIDI, so nobody is sent to another one there.
  - A question of the browser that was closed is not called blocked.
  - Once MIDI is allowed, Roadie connects without a reload.
- An empty song: **Press record, or play something and tap Capture.**
- No sound: say what failed and offer to try again. In the browser app that is no output, a file that did not arrive, or a browser that cannot run it.
- A song that made Roadie stop while it opened: the next start leaves it closed, and offers **Start empty** beside **Open it anyway**. Desktop app: a song that was never saved goes into the songs folder then, as “song left behind”.
- Browser app:
  - While Roadie opens, the page says **Opening Roadie…**. When a file does not arrive it loads itself once more, and then says **Roadie could not be loaded** with **Try again** (`apps/web/public/opening.js`).
  - A part that does not load later says so in its place, and can be tried again (`apps/web/src/ui/Fetched.tsx`).
  - In a browser that keeps nothing for the page, Roadie runs without saving, says so, and asks for the song to be saved as a file.
  - A link to a song that does not open tells apart a lost connection, a link that is used up or too old, and one that is not complete, each with what helps.

## Accessibility

- Every control has a name for screen readers, and the keyboard reaches it, with a ring of 2 px in ivory around what has the focus.
- Colour is never the only sign. Strings carry the letters of their notes, controls that are switched off read **Off**, and **In tune** is written out.
- The same answer given twice is said again.
- Browser app:
  - In a window at 400 per cent every view keeps its name, a way to its neighbours and the height it needs. What does not fit scrolls.
  - Two fingers, a touchpad, or `Ctrl` with the wheel make the page larger, as everywhere on the web.
  - Where fingers play, slide or move something they do only that: on the neck and the keys, sliders and knobs, the timeline and the note editor, the footswitches of a phone and the stage controller. Only across a slider that lies on its side does up and down still move the page.
  - While the page is larger, one finger moves it and no swipe brings the next pedal. Two fingers make it smaller again from everywhere, also from the neck.
  - So no style writes out what `touch-action` allows. It takes `--fingers`, `--fingers-x`, `--fingers-y`, `--fingers-slide` or `--fingers-play` from `App.css`.
