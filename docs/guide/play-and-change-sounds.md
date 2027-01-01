# Play and change sounds

The **Play** view is where you start. At the top stands the name of the sound you play, with arrows beside it to step through sounds. Below it are the sound browser, six sliders and the **Neck**, **Keys** and **Learn** tabs. A warm light marks what is on, such as **Cycle**, **Click** or the sound you play, and a line runs under the name of the open view.

Is a word new to you? In the browser app, tap the name of your song at the top left, then **What is what**, for one line about each word on the page. On a phone, choose **Menu → Help**.

![The Play view with a chord on the neck, each string in its own colour](../../site/pictures/play.webp)

## Move panels and reset the layout

Open **Layout** on the line with the views. Tap the side you want for each part; in the desktop app you can also drag one word onto the other. Move the transport and views to either edge, put the neck or keys above the sounds, or move the sound's name below them. Roadie and Session can dock on either side. **Reset layout** restores all positions and opens both panels. Until you close the panel, **Put my layout back** undoes that. Your song, sounds and MIDI assignments stay as they were.

You can also detach **Roadie** itself: choose **Float** to drag it by its title anywhere over the workspace, size it at its lower right corner, and push it against the left or right side to dock it there. In the browser app, a tap on that corner offers sizes and places without any dragging. In the desktop app, **Window** then moves Roadie into its own operating system window. On phones, Roadie fills the screen.

![Layout with the neck above the sounds and the sliders on the left](../../site/pictures/layout.webp)

The browser app has two extras in the same place, and on a phone, which has no **Layout**, under **Menu**. Both are off at first. **Graphite look** makes everything darker and cooler. **The band** puts a roadie on a stage for each track, in Arrange and Mix (on a phone only in Arrange). You are the one at the track you play: tap another to play that one, or **Your roadie** to change how you look and what you hold.

To move a slider, drag its name onto another under **Order of the sliders** in **Layout**, or tap the two names in turn. The sliders trade places. Their names and MIDI assignments travel with them. On a wide screen you can also move the whole bank to the left or right of the sound list. In the desktop app, **Layout** says so when the sliders are away or take the whole width, as they do while the pedalboard or a panel is open. Roadie remembers these choices on this device.

You can also arrange the commands that a pedal or a knob can learn. In the browser app, open **MIDI controller → Hands-free** (**Teach a pedal or knob** in **Layout** leads there) and tap **Change the order**. In the desktop app, choose **Layout → MIDI learn**. Drag a command onto another or tap the two names, then choose **Done** (**Controls** in the desktop app) to return. This only changes where you find each command. As long as you have not moved anything, the commands stand under four headings; after that they follow your order.

## Collapse sounds or the instrument

In the browser app, tap the chevron beside the sound's name to give the neck or keys more room, and the one beside **Learn** to give the sounds or pedalboard more room. In the desktop app, both stand at the right end of the line between the sounds and the neck. Tap again to reopen the panel. One panel always stays open. On a phone each of them has a page of its own.

## Share a video or GIF

Tap **Clip** beside the instrument, choose **Record video** or **Silent GIF**, and play on the neck, the keys or a MIDI instrument. Tap **Stop** when you finish. The clip stops by itself after 15 seconds, and in the browser app also when you leave Play. It waits for you there: the button then says **Clip ready**, and **New clip** keeps the last one until the new one is there. A video includes Roadie’s output, including any backing you hear. A GIF loops the notes silently.

In the browser, review the take and choose **Save clip** or **Share** if available. Depending on the browser, video saves as MP4 or WebM. If the browser cannot record video, you can still make a GIF. On desktop choose where to save your MP4 or GIF. Desktop export needs FFmpeg on your path with H.264 and AAC support for video.

**Clip** records the instrument view. It leaves the rest of the screen out and opens no microphone or camera. A guitar input you already hear through Roadie is in the mix. You can use Clip outside a live session. For notes you played before pressing a button, use [Capture](record-and-loop.md#capture).

## Change the sound

- Tap a sound in the list. It has seven kinds: **Keys**, **Organ**, **Guitar**, **Bass**, **Pads**, **Leads** and **Drums**. [Your own sounds](#keep-a-sound) and those you **Played lately** are under **My sounds**, and the [radio stations](play-along.md) under **Roadie Radio**.
- Search for a sound by its name, its instrument or what it is like. In the browser app, tap **Which song?** beside the name of the sound. In the desktop app, tap the name itself. The same search finds [songs](song-tones.md#which-song).
- Tap the arrows beside the sound's name to step through the sounds one by one. They go along the list in its order, from the end of one kind to the next. In the browser app they stay within **My sounds** or a station while you have that open.
- In the browser app, open **Showroom** to browse instruments, amps, cabinets, microphones, pedals and your own tone profiles in 3D and put them on your track (see [the showroom](song-tones.md#the-3d-showroom-and-profile-studio)).
- Step hands-free with a [learned MIDI pedal](record-and-loop.md#pedals-and-knobs), a phone or tablet in [Companion Controller Mode](record-and-loop.md#companion-controller-mode), or [frets 16 and 17 on a MIDI guitar's low E string](record-and-loop.md#frets-as-buttons).

## Recorded and modelled instruments

The browser app using `instruments-1` has 18 recordings. It uses modelled sounds for the other 27 instruments, even when you are online. Check **About the sounds** for availability. Where you hear a modelled sound in place of a missing recording, the line under its name says **You hear a stand-in**, and the list marks it **Stand-in**.

The full library includes **167 factory sounds** — **76** built with recordings from 45 real instruments (pianos, keyboards, organs, accordion, guitars, harp, basses, orchestral strings, brass, choir, woodwinds, pitched percussion and four drum kits), plus **91** modelled patches including **36 calibrated studio rigs**. Many sounds layer a recording with a physical or synth model, and modelled plucked guitars include **9 pickup voicings** (`Auto`, `Neck single`, `Bridge single`, `Two singles`, `Fat single`, `Neck double`, `Bridge double`, `Active`, `Piezo`) and bridge **palm mute** damping. [Credits](credits.md) names everyone who recorded the samples.

The first time you pick a recorded sound in the browser app, a thin bar under the title shows that its sample pack is loading. Keep playing while it loads: a modelled stand-in plays until the samples are ready. If a recording does not arrive, the same line says so, with **Try again**. Roadie also tries again by itself once you are back online.

Two electric pianos have similar names. **Velvet Room** is the opening sound: a stage piano with a soft piano under it, both recorded, through a warm suitcase amp. **Velvet Lounge** is purely modelled: rounder, lighter on CPU, and ready immediately offline.

## The six sliders

They are the same for every sound and follow the order you chose in Layout.

| Slider | What it does |
|---|---|
| Tone | From dark and felted to bright and open |
| Drive | How hard the amp head is pushed |
| Motion | Tremolo, chorus, rotary, vibrato, detune or whichever modulation is loaded |
| Space | Reverb tail |
| Echo | Tempo-synced repeats |
| Sustain | How long notes ring and decay |

Drag anywhere on a slider. Once moved, a small reset arrow appears beside its number and a ring marks the factory setting; tap the number to jump back.

If a slider says **Off**, its unit is bypassed on the [pedalboard](song-tones.md#the-pedalboard). Tap **Off** to switch that unit back on.

## The neck and keys

Switch between **Neck** and **Keys** along the bottom bar (on a phone they are on the **Play** pedal, and the sliders are one swipe further).

- **Neck**: slide along a string to reach other frets, pull across it to bend, and sweep over all six to strum. Each string has its own colour, which follows its notes into recorded blocks and the note editor. Bends curve the string live, and the louder a string is, the wider it swings. Where few frets fit in the browser app, as on a phone, **Position** moves the neck to fret 1, 5, 9 or 13.
- **Keys**: a piano keyboard for fingers and mouse, with an octave stepper (`C1` to `C6`). A tap nearer the front edge is louder.
- **Type to play**, or the key `N`, lets the [letters of your computer keyboard](connect-a-guitar.md#play-without-a-midi-controller) play.

The chord you hold is named live above the playing surface.

## Learn a chord or scale

Beside **Neck** and **Keys**, choose **Learn**. Pick a root and a pattern, then tap **Listen** to hear it through your current sound. Tap **Stop example** to cut it short. The lesson is marked on the neck, or on the keys if you come from **Keys**. Tap a marked note to hear just that one. In the browser app you can play around the marks, and in the desktop app every fret and key can be tapped. Preview notes are never recorded or captured.

In the desktop app you can also do the following without leaving the lesson.

- Choose **Vertical** to read the neck like a chord diagram. The low E is on the left in standard tuning, the high E on the right, and fret numbers increase down the neck. Choose **Horizontal** to put the high E back on top. The same shape stays selected.
- **Long sustain** starts on. It adds 3.5 seconds to the chord or the last note of a scale or mode. Turn it off before tapping **Listen** for the original timing. Some sounds fade naturally while you hold a note.
- **Slower** gives you time to follow the example, and **Repeat** starts it again until you stop it.
- Tap **Sound: …** beside **Long sustain**, then choose a sound, or **All sounds** to look through the whole list. This changes the armed track and stops any running example. Tap **Listen** again to compare the same lesson.

### Practise a pattern

- **Chords** displays fingerings adapted to your active tuning. Read frets from lowest string to highest: `×` mutes a string, `0` leaves it open, and numbered dots (`1` index to `4` little finger) show finger placement, including barres.
- Change the **Lowest note** menu to put another chord tone in the bass (for example **1st (E)** on C major for C/E), and step through the shapes under **Fingering** to try other places on the neck. Play the chord on your MIDI guitar or keyboard for live hints about missing notes, extra notes or the bass note.
- **Try a substitute** lists chords that can take the place of this one. Each has a few words for what it does, such as "Close, but sadder", and tells you more when you point at it or choose it. Tap **Back** to return to the previous chord.
- **Scales** and **Modes** mark every note of the scale, with a ring around each root. Choose **Degrees** to see the intervals, or tap one of the **Chords in this scale** to practise it.

Roadie searches up to five complete voicings using four fingers across four adjacent frets up to fret 15. If a chord has no full four-fret shape with that lowest note in your tuning, **Listen** still plays its exact notes. On the keys it plays what one hand can hold.

## Keep a sound

Adjusted a tone you want to reuse? Open **My sounds** and tap **Keep this sound** (or **Save changes** when updating one of your own). In the browser app, the same button stands under the name of the sound as soon as you change it, beside **Put back**. Kept sounds are available in every song.

- The three-dot menu beside a kept sound has **Rename**, **Make a copy**, **Share as a file** and **Delete**. Deleted the wrong one? Put it back in the same list: until you close the app on the desktop, and straight away in the browser.
- **Share as a file** saves a compact `.rhsound.json` file, and **Import sounds** loads one (in the browser app under **Back up or move sounds**, at the end of **My sounds**). Under [**Measure a sound**](song-tones.md#the-3d-showroom-and-profile-studio) in the browser app's showroom (and via desktop `roadie-mcp`), you can also export and import content-addressed `.rhprofile.json` (`roadie-derivation/v1`) profiles with pinned SHA-256 hashes and acoustic measurements.
- Every `.roadie.json` song embeds the full patches of its tracks, so a project always sounds identical on another computer even if a custom sound was removed from **My sounds**.

## Shortcuts

| Key | What it does |
|---|---|
| Space | Play or stop |
| R | Record |
| Shift + R | Capture what you just played |
| Enter or , | Back to the start |
| C | Cycle on or off |
| K | Click on or off |
| T | Tuner on or off |
| S | Open Roadie for help, commands or Sound design |
| N | Letters play notes, on or off |
| 0 | Create (browser app) |
| Ctrl + Enter | In Create: write the song (browser app) |
| 1, 2, 3 | Play, Arrange, Mix |
| 1 to 6 | Pedalboard footswitches, while the pedalboard is open |
| Up, Down | Previous or next track |
| M, Shift + M | In Mix: mute or solo the chosen track (browser app) |
| Ctrl + Z | Undo |
| Ctrl + Shift + Z or Ctrl + Y | Redo |
| Ctrl + S | Save (in the browser app, exports a file copy) |
| Ctrl + O, Ctrl + N | Open the songs, to choose one or start a new one (desktop app) |
| Esc | Close the open panel or menu |
| ? | Help (browser app) |

On macOS, use Command instead of Ctrl. While letters play notes, the other letters and digits rest. In the browser app, **Letters and digits control the studio** in **Help** turns them off.
