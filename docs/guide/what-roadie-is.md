# What Roadie is

Roadie turns a MIDI keyboard, MIDI guitar or MPE controller into a grand piano, an upright bass, a string section or a wall of historic amps, and records what you play as expressive notes. Musicians on keyboards and MIDI guitars have equal standing throughout the workstation.

![The Play screen: the patch name in a compact display, sounds to choose from, six sliders and a neck that shows what each string plays](../../site/pictures/play.webp)

## What you can do with it

- **Play 167 factory sounds**, including **36 calibrated studio rigs**. The full library uses 45 recording packs. The [first published set](credits.md) has 18, with modelled sounds for missing recordings.
- **Find or match a sound** by song title (398 songs), by radio station (23 stations), in the browser app's [3D showroom](song-tones.md#the-3d-showroom-and-profile-studio) (39 models and a sourced 102-entry gear encyclopedia), by measuring one note there under **Measure a sound**, or by describing it in your own words.
- **Shape it** with six sliders, or on a mix-and-match [pedalboard](song-tones.md#the-pedalboard): 19 amp choices with 3 circuit mods, 16 cabinets with dynamic speaker breakup, 6 microphones, 7 dirt pedals, 3 compressors with an input noise gate, 4 echoes (with pre/post-amp routing), 5 reverbs, 9 motion effects, and 8 guitar pickup models, an Auto setting and palm mute.
- **Learn** [chords, scales and modes](play-and-change-sounds.md#learn-a-chord-or-scale) on the neck, with hints while you play.
- **Tune** with a microphone, an audio input, or a MIDI guitar's per-string pitch readings.
- **Record** in layers, loop, and press **Capture** to recover the last five minutes you played when nothing was recording.
- **Arrange and mix** a full song, with 18 drummers and a note editor.
- **Play hands-free or on mobile** with any learned MIDI pedal or knob, a phone or tablet in **Companion Controller Mode** (`Pedals`, `Shortcuts`, `XY pad`), high frets on a MIDI guitar, or the full responsive browser workstation on phones and tablets.
- **Play with friends** who join a desktop live session from a browser link.

## Two versions

This table describes the current source. The [desktop download](get-roadie.md#the-app) is an earlier version.
Roadie comes as a native desktop app for Windows, macOS and Linux, and as a responsive browser app. Both run the same Rust sound engine and open each other's songs and sound files.

| | Desktop app | Browser app |
|---|---|---|
| Install | Download, unpack and open | Nothing to install |
| Works on | Windows, macOS, Linux | Laptops, tablets and phones. Use Chrome or Edge for Web MIDI keyboards and guitars; touch neck, piano keys and typing work in any modern browser |
| Songs and profiles | `.roadie.json` files in your Documents folder | Saved in browser storage, and exported as `.roadie.json`, `.rhsound.json` or `.rhprofile.json` files whenever you ask |
| Latency | Depends on your audio driver and buffer size | Usually a little longer |
| 3D showroom and **Measure a sound** | Via browser or `roadie-mcp` tools | Built in, with a 102-entry encyclopedia. One note, recorded or from a file, becomes a sound of your own on your device |
| Companion controller mode | Hosts paired phone/tablet controllers (`Control rig`) | Connects to a desktop host, or runs on its own as the **Stage controller** |
| Live sessions | Hosts and invites guests | Joins from a link or QR code |
| [Play a song](play-a-song.md) with optional single-note microphone scoring | Yes | Yes |
| Live guitar through the pedalboard | Yes | No |
| [Let an AI app change sounds and notes](let-an-ai-app-do-it.md) | Local `roadie-mcp` connection | Only in the self-hosted MCP player |

## What has been tried

Hands-on hardware testing so far has run on one Windows 11 laptop (with a Jamstik Core for MIDI guitar testing). Automated tests cover the following areas, with limited hands-on testing so far.

- **The desktop app for macOS and Linux** is built automatically. No person has tested those builds yet.
- **Live sessions and paired controllers** have been tested with host and browser clients on one computer, [not yet across separate networks](live-sessions.md#what-has-not-been-tried).
- **Your real guitar** has been [tested with a synthetic test signal](real-guitar.md#what-has-not-been-tried), not yet with a plugged-in guitar.
- **Other MIDI keyboards, MPE controllers and MIDI guitars** follow standard MIDI and MPE protocols, and welcome real-world hardware reports.
- **Sound design** has been [tested against a simulated server](ask-for-a-sound.md#what-has-not-been-tried), not yet live against every provider one by one.

If you try one, [tell us how it went](https://github.com/matischneider082/Roadie/issues) — even if it simply worked.

## What it costs

Roadie is free and open source under the [MIT License](credits.md#licence). You can use it commercially and sell the music you make. Playing locally needs no account. An independent host may require sign-in for sync. A guitar or a paid language model for [making sounds](ask-for-a-sound.md) can cost money.

## What it is not

Roadie does not record audio tracks. It records expressive notes: pitch, velocity, timing, pitch bends, polyphonic or channel aftertouch, and string/fret position when played on a guitar. That is why you can swap instruments, pickups, amps and cabinets after a take, and why it does not record vocals.

It has nothing to do with the Roadie tuners by Band Industries, which only share the name, and it is not affiliated with Zivix (makers of the Jamstik), Rockstar Games, Take-Two Interactive, Anthropic or any artist. [Credits](credits.md#names) explains the names you meet in the app.
