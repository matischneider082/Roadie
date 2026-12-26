# Play and change sounds

The **Play** view is where you start. It shows the current sound's name in large letters, the sound browser, six tone sliders, and **Neck**, **Keys** and **Learn** along the bottom. A warm light marks whatever is active.

![The Play view with a chord on the neck, each string in its own colour](../../site/pictures/play.webp)

## Change the sound

- Tap a sound in the list. Filter across the seven instrument categories (**keys**, **organ**, **guitar**, **bass**, **pads**, **leads**, **drums**), [your own sounds](#keep-a-sound) under **My sounds**, or [song tones and radio stations](song-tones.md) under **Roadie Radio**.
- Tap the previous or next arrows beside the sound's name to step through sounds one by one.
- In the browser app, open **Showroom** to browse and equip instruments, amps, cabinets, microphones, pedals and custom tone profiles in 3D (see [The 3D showroom and Profile Studio](song-tones.md#the-3d-showroom-and-profile-studio)).
- Step hands-free with a [learned MIDI pedal](record-and-loop.md#pedals-and-knobs), a phone or tablet in [Companion Controller Mode](record-and-loop.md#companion-controller-mode), or [frets 16 and 17 on a MIDI guitar's low E string](record-and-loop.md#frets-as-buttons).

## Recorded and modelled instruments

Roadie includes **130 factory sounds** — **46** built with recordings from 19 real instruments (pianos, guitars, basses, strings, winds, vibraphone and two drum kits), plus **84** modelled patches including **36 calibrated studio rigs**. Many sounds layer a recording with a physical or synth model, and modelled plucked guitars include **9 pickup voicings** (`Auto`, `Neck single`, `Bridge single`, `Two singles`, `Fat single`, `Neck double`, `Bridge double`, `Active`, `Piezo`) and bridge **palm mute** damping. [Credits](credits.md) names everyone who recorded the samples.

The first time you pick a recorded sound in the browser app, a thin bar under the title shows that its sample pack is loading. Keep playing while it loads: a modelled stand-in plays until the samples are ready.

Two electric pianos have similar names. **Velvet Room** is the opening sound, a recorded stage piano through a warm suitcase amp. **Velvet Lounge** is purely modelled: rounder, lighter on CPU, and ready immediately offline.

## The six sliders

Every sound maps to the same six sliders in the same order.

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

- **Neck**: each of the six strings has its own colour, which follows its notes into recorded blocks and the note editor. Bends curve the string live, and string vibration width reflects loudness.
- **Keys**: a touch and mouse piano keyboard with an octave stepper (`C1` to `C6`) and, in the browser app on wider screens, a **Type to play** toggle for your computer keyboard.

The chord you hold is named live above the playing surface.

## Learn a chord or scale

Beside **Neck** and **Keys**, choose **Learn**. Pick a root and a pattern, then tap **Listen** to hear it through your current sound (while playing, the button reads **Stop example**). Tap any marked fret or degree chip to audition a single note. Preview notes are never recorded or captured.

- **Chords** displays fingerings adapted to your active tuning. Read frets from lowest string to highest: `x` mutes a string, `0` leaves it open, and numbered dots (`1` index to `4` little finger) show finger placement, including barres.
- Change the **Inversion** menu to put another chord tone in the bass (for example **1st (E)** on C major for C/E), and step through **`Shape 1 of N`** to try alternate neck positions. Play the chord on your MIDI guitar or keyboard for live hints about missing notes, extra notes or the bass note.
- Pick a suggested chord substitution to hear what the two chords share, and tap **Back** to return to the previous chord.
- **Scales** and **Modes** map every scale tone across the fretboard with ringed roots. Toggle **Degrees** to inspect intervals, or tap a diatonic chord to practise it in key.

Roadie searches up to five complete voicings using four fingers across four adjacent frets up to fret 15. If an inversion has no full four-fret shape in your tuning, **Listen** still plays its exact notes.

## Keep a sound

Adjusted a tone you want to reuse? Open **My sounds** and tap **Keep this sound** (or **Save changes** when updating one of your own). Kept sounds are available in every song.

- Use the three-dot menu beside a kept sound to rename, duplicate, export or delete it.
- **Share as a file** saves a compact `.rhsound.json` file, and **Import sounds** loads one. In the browser app's [Profile Studio](song-tones.md#the-3d-showroom-and-profile-studio) (and via desktop `roadie-mcp`), you can also export and import content-addressed `.rhprofile.json` (`roadie-derivation/v1`) profiles with pinned SHA-256 hashes and acoustic measurements.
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
| S | Ask for a sound |
| N | Letters play notes, on or off (browser app) |
| 1, 2, 3 | Play, Arrange, Mix |
| 1 to 6 | Pedalboard footswitches, while the pedalboard is open |
| Up, Down | Previous or next track |
| Ctrl + Z | Undo |
| Ctrl + Shift + Z or Ctrl + Y | Redo |
| Ctrl + S | Save (in the browser app, exports a file copy) |
| Esc | Close the open panel or menu |

On macOS, use Command instead of Ctrl.
