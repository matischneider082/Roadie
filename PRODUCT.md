# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

This brief covers Roadie's responsive browser app (desktop, tablet and phone), companion device controller mode,
native desktop app (Windows, macOS and Linux), local `roadie-mcp` server, website and guide. Both apps share the
same Rust sound engine, reproducible `roadie-derivation/v1` preset lockfile and project format.

## Users

Musicians using any MIDI controller have equal priority: MIDI keyboards, pad and MPE controllers, and MIDI guitars
alike. A keyboard player dialing in a bass rig, a guitarist switching tones mid-song, a mobile player sketching on a
phone, and a friend or bandmate opening a session link — either to play on their own track or to run a phone/tablet
as a stage pedalboard controller — all have a first-class path.

## Product Purpose

Roadie helps musicians try sounds, keep ideas and play together. Two outcomes define success.

- A musician can find or match a sound, play and recover a take without breaking their flow, even if they never
  pressed Record.
- Friends and bandmates can get from a link or QR code to playing together or controlling a rig quickly.

## Positioning

Roadie records expressive notes — velocity, pitch bends, polyphonic aftertouch, MPE CC74 slide and per-string
envelopes — rather than fixed audio, so a musician can swap instruments, pickups, amp heads, cabinets and microphones
after a take while keeping the performance. Capture keeps the last five minutes of playing in memory so a spontaneous
idea becomes part of a song. Every factory sound is content-addressed and acoustically measured (`lock.json`), and
players can measure a three-second audio sample locally to match a rig and export a portable `.rhprofile.json`
derivation. A desktop host can invite guests to play in a browser or pair a phone/tablet as a silent stage controller
without installing software or creating an account.

## Operating Context

Players may sit or stand about 1.5 metres from a main screen with both hands on a keyboard or guitar, or play
directly on a tablet or phone. Hands-free control works through any learned MIDI pedal or knob, a paired phone or
tablet in Companion Controller Mode (`Pedals`, `Shortcuts`, `XY Pad`), or optional high-fret buttons on a MIDI
guitar. Essential tasks never depend on guitar-specific gestures.

In the browser app, somebody without an idea yet can describe a song and get editable tracks to play with (`Create`).
Players can pick a sound by song title, radio station, 3D Showroom search or audio tone match, shape it with six
sliders or the full mix-and-match pedalboard, record layers and loops, then arrange and mix a song.

## Capabilities and Constraints

- The desktop app hosts live sessions, exposes the local `roadie-mcp` Model Context Protocol server (26 tools and 8
  `roadie://` resources), and routes an electric guitar through an audio input. Roadie records notes, not a vocal or
  recorded audio track.
- Browser links support both guest players and companion controllers (`&mode=controller`, granted `Control rig`).
  With Same Wi-Fi, sound comes from the host's speakers. With Anywhere, guests hear their own device and can connect
  a Web MIDI controller over HTTPS; companion controllers stay silent on both links and control the host's armed
  track and transport.
- Chrome and Edge are the documented choices for Web MIDI. Touch neck, piano keys, chord/scale learning (`Learn`)
  and computer-keyboard typing let anyone play without hardware.
- `Create` writes songs on the device from Roadie's own patterns (`rh-session`). It has no singing, lyrics or generated
  audio, and says so. The desktop app has no screen for it yet.
- Songs and `.rhprofile.json` sound profiles stay on the player's device. Desktop songs are files; browser songs and
  saved profiles live in browser storage and can be exported as files. Profile Studio measures audio locally and
  stores only numeric metrics and sound settings, never raw audio. Explain clearly whenever a feature sends data
  elsewhere.
- Roadie is free and open source under the MIT License, with no ads or account requirement.
  Players may sell their music. Preserve instrument and encyclopedia credits.

## Brand Commitments

Use plain words, short sentences, sentence case and British English. Name actions by what happens. Use one shared
vocabulary across the desktop app, browser app, site and guide, including Create, Play, Arrange, Mix, Capture, Hands-free,
Main, Sounds, Pedalboard, Showroom, Session, Control rig and Which song?. Describe what works today and state what
remains untested where it affects a user's choice.

## Evidence on Hand

- [What Roadie is](docs/guide/what-roadie-is.md) records hands-on hardware use on Windows 11 (including MIDI guitar
  testing with a Jamstik Core). Equal priority for all MIDI controllers is a core product decision; cross-vendor
  hardware and macOS/Linux manual coverage remain limited.
- [Live sessions](docs/guide/live-sessions.md) describes testing host, guests and companion controllers on one
  machine. Avoid promising latency or reliability across untested networks.
- [Interface rules](docs/develop/interface.md) and [privacy details](docs/guide/privacy.md) define shared behaviour
  and data handling.
- [Brand assets](assets/brand/) and [product pictures](site/pictures/) are available. [Picture production
  notes](site/README.md) identify simulated inputs and fictional participants.

## Product Principles

1. Keep the musician playing. Let them recover an idea before asking them to organise it.
2. Give every MIDI controller and screen size a complete path. Keep guitar-specific shortcuts optional.
3. Make joining or pairing a phone controller as straightforward as hosting. Tell each person what happens next.
4. Protect trust. Keep measurements reproducible and local, and be clear about what is saved, shared and tested.

## Accessibility & Inclusion

Target WCAG 2.2 AA in both themes. Provide keyboard access, visible focus, reduced motion and alternatives to
colour-only cues. Keep transport, bar number, sound name and count-in legible at playing distance. Support touch
without relying on hover, right-click or double-click. The desktop and wide browser layouts scale from 1180 by 720
points up, while the responsive browser workstation and companion controller mode adapt to phones (such as 390 by
844 portrait and 844 by 390 landscape) and tablets with thumb-friendly navigation and touch-sized targets.
