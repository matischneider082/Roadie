# Song tones, pedalboard and showroom

Pick a song and get a sound that suits it. You need no gear knowledge to start, and the full studio rig is one tap away when you want it.

## Which song?

1. In the browser app, tap **Which song?** beside the name of the sound (on a phone, above the kinds of sound). In the desktop app, tap the name itself.
2. Type a song title, an artist or a sound. Matches update as you type; accents, capitals and minor typos are ignored.
3. Tap a song (or use the arrow keys and press `Enter`) to pin it. When playback is stopped, Roadie plays a short phrase with the song's first tone and loops any matching drum beat at the song's tempo, without adding a track to your project yet.

The same search finds sounds: by name, by the instrument that was recorded (such as **violin**), by kind, or by what they are like. Above the results you choose between songs and sounds. In a wide window of the desktop app, both stand side by side.

![Which song: a few letters in the search field, how many songs and sounds match, and the songs with their available parts](../../site/pictures/which-song.webp)

**398 songs** are in the catalogue: **298** from [Roadie Radio's 23 stations](play-along.md), plus **100** widely played songs across rock, blues, indie, metal, funk and pop. Each song provides up to three parts — such as chords, lead or bass — with a short playing tip. Each part has its own settings: two songs can use the same guitar with different brightness, attack and decay, while the factory sound stays available on its usual shelf. Roadie contains no original recordings, lyrics or tablature.

## The pinned song

Choosing a song pins a strip above the sound's name.

![A pinned song above the name of the sound: its title and artist, part buttons, a playing tip and Add drummer](../../site/pictures/pinned-song.webp)

- **Part buttons** sit beside the title. Tap **Bass**, **Chords** or **Lead** to load that part's tone onto your armed track.
- **The playing tip** suggests how to approach the part, such as "Loop one riff and let it bounce".
- **Previous and Next sound** (arrows on screen, MIDI pedals, companion controller buttons, or guitar frets 16 and 17) cycle through the pinned song's parts when there is more than one.
- **Preview** / **Stop preview** replays or stops the tone-and-groove audition whenever the transport is stopped.
- **Add drummer** places the matching drum groove onto a drum track of its own (and changes to **Drummer added** once placed).
- **YouTube Music** opens a search for the original recording in a new browser tab and stops any running preview. In the browser app it is under **More for this song**, beside **Share this tone**. On a small phone held sideways, **Add drummer** is there too.
- **Tap the title** to pick another song, or the close button to unpin it.

If you arm the drummer's track, part switching pauses until you select a melodic track again. The pinned song strip is a performance helper and is not saved inside the song file.

## A song that is not in the list

Tap **Not in the list. Ask for it**. If other songs were found, it says **Another song? Ask for it** below them, and below sounds **Another sound? Ask for it**. Roadie opens [Sound design](ask-for-a-sound.md#sound-design) with the words already filled in, and a language model works out a sound. If you have not chosen a service yet, it asks for that first. A sound you keep gets the name of the song, and is then under **My sounds**.

## Import a score and practise privately

In the browser app, tap the name of your song at the top left (on a phone, at the top) and open
**Import a score or tab**. Choose a locally obtained Guitar Pro
(`.gp3`, `.gp4`, `.gp5`, `.gpx`, `.gp`), MusicXML (`.musicxml`, `.xml`, `.mxl`) or MIDI
(`.mid`, `.midi`) file. Choose which parts to open. Roadie creates a new editable song with
factory sounds matched by instrument family. Save as a Roadie file to use it in the desktop app.

The import is a note conversion, not full score engraving: notation layout, original string
fingerings, backing audio, continuous effects, and tempo/meter changes are not preserved.
Review the import warnings before opening. Opening a score stops the song that plays; a
recording has to be stopped first. Files are limited to 8 MB, 16 parts, 60,000 notes and
Roadie's timeline limit. Use smaller exports if necessary.

PDFs (up to 25 MB) are local, read-only page images with page and zoom controls. Text tabs can
be opened or pasted as a reference. A pasted tab, an opened text and a PDF stay in the song panel
until you choose **Clear reference** or **Close the PDF**, or close the page. They are never saved.
Export Apple Pages documents as PDF. For online tabs, use
a file the service permits you to download, or paste text you are entitled to use. Roadie does
not download, scrape or redistribute tabs.

For timing feedback without editing the arrangement, choose [Play a song](play-a-song.md).
Tap the name of your song and open **Bar and track controls** to change speed, loop the current
bar, toggle the click, mute or solo a part, and seek to a note. **Make this tempo 100%** makes the
present tempo the one that the speeds count from. These controls change the local project.
Use Arrange for its full piano roll and Mix for all channels. The original document is not saved
with the song; the converted notes are saved locally as part of your project. Do not export or
share an imported arrangement, invite live-session guests to it, or submit it to an AI provider
unless you have the rights and permission to do so.

**Share this tone**, under **More for this song** on a pinned song, exports a sound file, not the song. Under
**My sounds**, Copy sound link creates a small, self-contained link; opening it asks before
importing. Song titles and artists are references, not endorsements; presets are unofficial
approximations. Share only what you have rights to share. Public community hosting is not enabled.

## The pedalboard

In the Play view, switch from **Sounds** to **Pedalboard** in the line with the views (on a phone, swipe to **Pedalboard**). It lays out the active sound as seven units on one signal line. The browser app also says in words which way the signal goes.

![The pedalboard: seven units from Instrument to Space on one line, with knobs, round footswitches and two glowing valves in the amp](../../site/pictures/pedalboard.webp)

| Footswitch | Unit | Choices | Knobs & controls |
|---|---|---|---|
| | **Instrument** | Available recordings, modelled voices (including plucked guitars with 9 pickup modes and palm mute), drum kits, or **Your guitar** (desktop app) | Tone, Sustain (or Input, Gate for **Your guitar**), **Hear it** |
| 1 | **Leveller** | 3 compressors: **Optical**, **FET**, **Stomp** | **Gate** (stereo input noise gate, active even when Leveller is off), **Amount** |
| 2 | **Dirt** | 7 drive pedals: **Overdrive**, **Distortion**, **Fuzz**, **Boost**, **Clear drive**, **Ratchet**, **Octave fuzz** (or empty: **Add dirt**) | Amount, Tone |
| 3 | **Amp** | Mix-and-match **Amp** (18 modelled heads or **No amp**), **Cab** (16 choices), **Mic** (6 placements), **Mod** (**Stock**, **Boost**, **Hot rod** on modelled heads), plus **Info** (browser app) | Gain, Bass, Middle, Treble |
| 4 | **Motion** | 9 modulations: **Tremolo**, **Auto-pan**, **Chorus**, **Rotary**, **Phaser**, **Flanger**, **Wah**, **Vibrato**, **Detune** (or empty: **Add motion**) | Amount |
| 5 | **Echo** | 4 delay engines: **Tape**, **Analogue**, **Digital**, **Reverse** | Amount |
| 6 | **Space** | 5 reverb tanks: **Studio**, **Spring**, **Plate**, **Hall**, **Shimmer** | Reverb, Room |

- **Turn a knob** by dragging up or down. Every knob shows its number. Once you have changed it, it shows a reset arrow as well: tap the name underneath to go back to the sound's own value.
- **Swap any model** by tapping the unit header menu. Every option includes a one-line description. In the desktop app, `Space` tries one and leaves the menu open, and `Enter` takes it.
- **A dark footswitch** means that nothing is heard of that unit. Press it to bring the unit in. In the browser app, this also turns up an effect that was turned down to nothing.
- **Echo and space** can stand **Before the amp**, so repeats and room reflections drive the valves, or **After the amp**, behind the cabinet and microphone. The choice belongs to both units.
- **Info** on the **Amp** unit in the browser app opens sourced historical notes for the selected head, circuit mod, cabinet and microphone. **Open in Showroom** leads on to the amp in 3D.
- **36 calibrated studio rigs** in the factory library pair historic heads, cabinets, microphones, pedals and pickups at matched loudness.

Tone, Sustain, Gain, and the Motion, Echo and Reverb amounts are the exact same controls as the [six sliders](play-and-change-sounds.md#the-six-sliders). With **No amp** selected, the tone bands still shape EQ, and selecting **Direct** for the cabinet bypasses speaker breakup and microphone filtering while preserving your mic choice for later.

### The amps

Roadie offers **19 amp choices** — **No amp** (straight into the desk) plus **18 modelled heads**. Every head except **No amp** and **Tape** also offers three **Mod** voicings (**Stock**, **Boost** for extra input bite, and **Hot rod** for cascaded high-gain sustain). The menu lists them under **Clean**, **On the edge**, **Heavy** and **Not an amp**:

| Amp | Character |
|---|---|
| **Suitcase** | Round and warm, built for stage electric pianos |
| **Tweed** | Small valve combo that warms up and breaks up early |
| **Clean** | High-headroom American combo, scooped and glassy |
| **Chime** | Bright open-back combo that jangles when pushed |
| **Stack** | Loud four-speaker rock stack with thick mids |
| **Modern** | Tight low end and heavy saturation for modern riffs |
| **Bass** | Deep, solid foundation without top-end fizz |
| **Tape** | Worn tape deck saturation with soft highs and gentle wobble |
| **Radio** | Pocket radio speaker, thin and boxy |
| **Five watt room** | Single-ended small studio valve combo that blooms early |
| **Amber hall** | Clean British preamp breaking up wide in the power stage |
| **Silk current** | Smooth hand-wired overdrive with a vocal midrange lift |
| **Glass avenue** | High-headroom solid-state combo, crisp and sparkling |
| **Coastline lead** | Cascaded Californian lead channel with singing sustain |
| **Night wire** | Hot-rodded British high gain with a biting extra stage |
| **Fault line** | Massive lows, scooped mids and slow rectifier sag |
| **Low sun** | Thick, dark doom wall built for slow, heavy riffs |
| **Cedar air** | Wide, transparent acoustic amplifier for piezo and wood tones |

Pair any head with **16 cabinet choices** — **Matched cab** (follows the head automatically), **Direct** (no speaker or mic), or 14 physical cabinets (**1x8 small combo**, **1x12 open tweed**, **1x12 tight combo**, **2x12 open combo**, **2x12 chime combo**, **2x12 closed**, **4x12 warm stack**, **4x12 bright stack**, **4x12 heavy stack**, **1x15 warm**, **4x10 bass**, **8x10 tall bass**, **Stage piano cab**, **Pocket speaker**) modelled with speaker impedance loading, dynamic cone excursion / breakup, and cabinet edge reflections — and **6 microphones** (**Close dynamic**, **Angled dynamic**, **Soft ribbon**, **Studio condenser**, **Dynamic and ribbon**, **Across the room**).

All models describe archetypes of studio hardware rather than trademarked products, and all artwork is original.

### The six footswitches

Each effect unit has a lit footswitch ring on the signal line. Bypassing a unit routes the signal around it while keeping your knob positions intact. You can toggle the six footswitches in five ways:

| With | How | Where |
|---|---|---|
| Touch or mouse | Tap the footswitch ring | On the pedalboard |
| Computer keyboard | Press `1` to `6` | While the pedalboard is open (otherwise `1`, `2`, `3` switch views) |
| Phone or tablet | Tap stomp pads `1` to `6` on the **Pedals** deck | In [Companion Controller Mode](record-and-loop.md#companion-controller-mode), locally or paired to the desktop app |
| MIDI pedal | [Teach it](record-and-loop.md#pedals-and-knobs) under **Hands-free** in the controller panel | In every view |
| MIDI guitar | [Double-pluck frets 15 to 20 on the A string](record-and-loop.md#frets-as-buttons) | In every view, once enabled under **Hands-free** |

When the pedalboard is closed, a brief notice confirms any toggle (such as "Echo off"). Pressing a switch on an empty **Dirt** or **Motion** slot makes no change, and Roadie says "No dirt in this sound".

### Another instrument

Tap the **Instrument** header on the first unit to swap the sound source while keeping the entire pedalboard chain behind it. Choose among the [available recordings](credits.md), the modelled pianos, organs, synths and plucked guitars, drum kits on drum tracks, or **Your guitar** ([live audio input](real-guitar.md)) in the desktop app. There you can also type a name while the list is open.

## The 3D showroom and Profile Studio

In the browser app, tap **Showroom** in the second row (or **Menu → Showroom** on a phone, or **Info → Open in Showroom** on the pedalboard) to open Roadie's interactive 3D gear explorer. It opens at what your track has.

- **39 models in 3D** span **Guitars**, **Basses**, **Drums**, **Keys**, **Strings**, **Trumpets**, **Sax**, **Flute**, **Amps**, **Cabs**, **Mics**, **FX** and **My profiles**. Rotate, zoom, switch camera angles and try finishes. **Audition** plays anything the way the armed track would sound with it, and **Put on track 1** (or whichever track is armed) puts it there. The room stays open, says what has changed, and **Undo** takes it back. Where the track holds another kind of sound, **Add it on a new track** leaves that one alone. A guitar can bring **Its own amp** or play through **The track's amp**.
- **Search all gear** looks through 102 entries — 33 instruments, 19 amps, 16 cabinets, 6 microphones and 28 effects — by name, maker, era, tag or acoustic spec. Every entry includes technical specs, historical notes and an external source citation. Every entry but **House Pairing**, which sounds like the amp it follows, has tone comparison bars.
- **Reproducible derivations (`lock.json`)**: every factory preset is locked in `roadie-derivation/v1` format with a canonical SHA-256 config hash and measured offline metrics (LUFS loudness, spectral centroid in Hz, attack in ms, decay in seconds). Open **For developers** on the card of an instrument or a profile and tap **Copy as JSON** to share or inspect its exact specification.
- **Measure a sound** stands under **My profiles**. It makes a sound of your own from one note.
  - Tap **Record a note**, play one note and let it ring. Roadie waits for the note, and the three seconds begin with it. Or tap **Choose a recording** (`.wav`, `.mp3`, `.flac`, `.m4a`, `.ogg`, up to 12 MB). Roadie measures spectral centroid, T60 sustain, attack, peak/RMS loudness, low/mid/high energy and fundamental pitch locally in your browser — raw audio is never stored or uploaded. The switch **With an amp and effects that suit it** adds a rig that goes with what was measured.
  - Or tap **Open a profile** to load a `.rhprofile.json` derivation or `.rhsound.json` file (up to 512 KB).
  - **Save** keeps the profile in your browser and leaves the track alone. Its card then has **Put on track 1** like every other one, and a profile you put on a track is in **My sounds** too. **Download** saves it as a portable, content-addressed `.rhprofile.json` file.
