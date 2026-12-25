# Interface rules

Both apps follow this page. When they disagree with it, one of the two is wrong. How things are drawn is on a page of its own: [the look](look.md).

## Principles

- **Readable from a guitar stool**, about 1.5 metres away: transport, bar number, name of the sound, count-in.
- **Made for fingers.** Touch targets are at least 48 px, the transport 64 px, with 8 px between them. A knob counts with its whole cell. Nothing works only by hovering, with a right click or a double click.
- **The same six sliders on every sound**: Tone, Drive, Motion, Space, Echo, Sustain. Always in one place.
- **One screen, three views**: Play, Arrange, Mix. The transport never moves.
- **Plain words, sentence case.** A control says what happens: "Capture", not "Retrospective record".
- It fits a laptop or tablet from 1180 by 720 points up. Only a guest's page also fits a phone.

## One wording

Both apps say the same. "Keep this sound", "Save changes", "Import sounds", "Show all", "Main" for the last volume, "Hands-free" for the buttons on the two lowest strings, "Which song?", "Sounds | Pedalboard", "Session", "Invite people". On a Mac, shortcuts show the Mac's own keys.

Where there is a yes and a no, the button that goes on is on the right.

Small differences between the apps are in the guide, for example "Bends" and "Bend range". Rather than adding one, take the word that is there.

## The frame

- **Top line**: song, rewind, play, record, Capture, bar and beat, tempo with time signature, Cycle, Click, undo and redo, volume with the main meter.
- **Second line**: the three views, what belongs to the open one, Tuner, Session. Messages appear in its free room.
- **Record** opens a menu on a long press: "Count me in" or "Start when I play". A chevron beside it says that there is more. In the browser it can be tapped as well.
- **The guitar** stands where a guitarist looks, at the line above the neck: a lamp and "Jamstik, mode III", or the one sentence that helps, such as "No guitar yet. Plug in the USB-C cable, or tap the neck to play." A tap opens the guitar sheet.
- **The guitar sheet** has four pages. In the app: Guitar, Tuning and feel, Hands-free, Sound output. In the browser: Guitar, Tuning and feel, Hands-free, Other guitars.
- **What you play is always in sight**: in Arrange and Mix a thin neck with the chord and the guitar lies at the foot, when there is room.
- **The count-in** covers the view with one very large number.

## Play

The name of the sound very large, its line of description under it, two large arrows beside it. The sounds as a list by category, six sliders, and a neck or keys along the bottom that can be played with several fingers. Where a key is touched sets how loud it is. On the neck, sliding along a string bends it, and bends are drawn as a push to the side.

- A slider that was moved shows a small arrow beside its number, and a ring on its line where the sound had it. Tapping the number goes back there.
- A slider whose part is switched off on the pedalboard is dark and says "Off" where its number is. A tap on that switches the part on again.
- A sound whose recordings are loading shows a thin line, and says that a stand-in plays.
- **Roadie Radio** has the field "Which song?" and the stations on the left, and on the right the sounds of the chosen station with role and hint, and "Add drummer". What is missing in this version is left out.
- **Neck | Keys | Learn**, on the line above the neck. Learn takes the place of the sounds and sliders with a chord, scale or mode, and of the neck with a practice neck. Its examples are never recorded.

### Which song?

- The search takes all the room above the neck, because the keyboard on the screen covers the rest. Results come with every letter, and forgive accents, capitals, a leading "the" and small slips.
- The first result is marked. Enter takes it, the arrow keys move the mark by rows, Escape leaves. Letters always go into the field, also after a tap beside it: they must never run a shortcut.
- Choosing a song gives the current track the sound of its first part and **pins the song** above the name of the sound: title and artist, the parts, the hint, "Add drummer", "Preview", "YouTube Music", and a cross. The arrows beside the name, and "Next sound" on a pedal or fret, then go through its parts. The pin belongs to the screen, not to the song file.
- On a drum track the parts wait, and say so. The drummer keeps the drums.
- "Not in the list. Ask for it" opens the panel with the words filled in. What is kept takes the song's name.

The rules for searching are the same in `findSongs.ts` and `search.rs`. Change both, or neither.

### Pedalboard

**Sounds | Pedalboard**, in the second line, changes what is between the name and the neck. Everything else stays where it is.

- Seven units from left to right in the order of the signal, on one line: Instrument, Leveler, Dirt, Amp, Motion, Echo, Space. They fit without scrolling at 1180 px, unless a panel is open beside them. Where there is no room for them, the six sliders show instead.
- A unit has its name, the kind that was chosen, its knobs, and a footswitch: a ring on the line with a lamp in it, 64 px to touch. The menu of kinds has one plain line about each, opens below the unit, and never covers the transport.
- Off: the lamp is dark, the line goes around the ring, and the knobs are dark but can still be moved. Kind "none" shows a dotted ring and "Add dirt" or "Add motion". An amp of none keeps its four knobs, because they still work.
- Knobs are dragged up and down anywhere on them, and show their value meanwhile. They change a sound while it rings and never cut a note. One drag is one step to undo, and so is one press of a footswitch.
- The Instrument has Tone and Sustain, so that all six sliders are on the board, and "Hear it" in place of a footswitch. Its menu goes by family: pianos, guitars, basses, others. Recordings come first in each.
- Whoever adds an effect wants to hear it: it is switched on, and a motion near nothing starts at 40.
- Keys 1 to 6 press the footswitches while the board can be seen. Learned pedals and frets 15 to 20 on the A string press them in every view. When the board is not in sight, a short message says "Echo off". A switch whose place is empty says "No dirt in this sound" and changes nothing.
- The two valves are those of the icon, a small tube amp of our own. They glow with Gain and are dark when the amp is off.
- Drawn in our own shapes. No imitation of real products, and no colours of a brand.

**Your guitar** (desktop only) is an instrument too. Its unit has Gain and Gate, and at its foot the name and level of the input, or that the input is off. A tap there opens the switch, the choice of input, and the warning about loudspeakers. The switch is off at every start, so that a song from a stranger cannot make the computer listen.

## Arrange and Mix

**Arrange.** The tracks on the left, with mute, solo and volume. One tap on a track gives it to the guitar. One tap on a block selects it, and what can be done with it stands in a row at the foot: its name and bars, Edit, Duplicate, Split at playhead, Tidy timing, Transpose, Mute, and Delete alone at the far right. Dragging moves it, its right edge shortens or repeats it, two fingers zoom. Cycle is a line between two repeat signs above the bars, and its ends can be dragged.

The editor opens in the lower half, and the row at the foot is then for notes. The tracks above become one line each. A tap on an empty place adds a note, a tap on a note selects it, dragging moves it, its right end changes its length. Loudness is below, and a bend is a curve on the note.

**Mix.** One strip for each track with fader, meter, pan and Space, and Main. One scale at the left is for all. Mute and Solo are words here.

A guest's track carries their name and a thin ring with its first letter, in their colour. That colour is never one of a string.

## Tuner

It takes the place of the view. The two lines at the top stay. Readable from two metres: the note very large in the colour of its string, how far off it is ("14 cents low"), and one instruction ("Tighten"). Below it the six strings are the scale, high e on top as on the neck, with a mark on each and a band in the middle for "In tune". At the end of a string stands "8 low", "3 high", "In tune" or "Not heard yet". A tap on a string stays with it. In tune, the note, the band and the word turn to the colour of the lamp. Until the position of the guitar's switch is known, it asks for a few notes instead of naming a string.

## Ask for a sound

A panel at the right of the Play view, so that neck and sliders stay in reach. One text field, a few starters, the answer, and up to three ideas. The way back to the old sound is always there. The guitar keeps playing while it waits.

## Live session

**The host's panel** stands at the right of any view, also beside the tuner.

- Before a session: "Same Wi-Fi" and "Anywhere", each with one honest sentence, and the host's name. "Anywhere" asks before it fetches anything the first time.
- During one, four pages: People, Same Wi-Fi, Anywhere, Settings. "End session" is always at the bottom, with what it does, and asks again only if somebody is there.
- The code is dark on white with four light squares around it, and every square is a whole number of pixels wide.
- A person: a ring in their colour with the first letter, name, sound, the connection in a word ("Good", "Slow", "Away"), and a menu with Listen, Play, Play and change the song, Mute, Remove.
- "Ana wants to join" appears over every view, in the free room of the second line, with "Not now" and "Let in". It covers neither transport nor neck, and makes no sound. Its buttons wait 0.6 seconds, so that a double tap does not let in the next person.
- Session shows a lamp and the number of people.

**The guest's page** is one calm page with the amp: a name, then Join. Its valves are cold, warm up while somebody waits, and are hot inside. Every ending is one sentence and at most one button that helps.

- Inside, the bar is slimmer, and a line of people begins with the guest and what they may do. "Leave" asks once.
- What does not exist for guests is absent, not disabled: files, exports, Capture, asking for a sound, learning pedals. What they may not do at the moment looks and says so.
- Somebody who only listens gets a page that says that. On a phone there is only the instrument, its sound and the people.
- A silent instrument says once that it is heard through the host's speakers.

In the browser without an invitation, Session explains that the app does the inviting.

## With both hands on the guitar

- Plug in, and it plays: the guitar is found, its switch is recognised, the first track is ready, a sound is loaded.
- **Capture** remembers what was played, and one tap turns it into a block afterwards.
- **Start when I play** needs no count-in. **Cycle** adds a layer with each round, and Undo takes the last one away while it goes on.
- **Frets as buttons**: two plucks of the same high fret run a command. A pair only counts when nobody can have meant it as music: nothing between the two, no strum, no run, no overtone of a ringing string.
- **Learn**: any footswitch or knob can run any command, or move a slider.

## When something is missing or fails

- Say what happened, then what to do, with a button if one helps. No codes, no blame.
- **No guitar**: the line above the neck says so, and invites to tap the neck.
- **An empty song**: "Press record, or play something and tap Capture."
- **No sound**: what failed, and a button that tries again.
- **A song that took the app down** is not opened again by itself. The next start offers "Start empty" and "Open it anyway".

## For everybody

Every control has a name for screen readers and can be reached with the keyboard. The focus is visible. Colour is never the only sign: strings also have their letter, and in tune is also written.
