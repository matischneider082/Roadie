# For developers

Roadie is one core in Rust with two apps around it: a desktop app and a browser app. This section explains how it fits together and how to change it. You do not need to read all of it. To add a sound you need one page, and no Rust.

## Start here

- [Build from source](build-from-source.md): what each system needs, and the commands
- [How it fits together](how-it-fits-together.md): the parts, and the way of a note and of a tap
- [Tests](tests.md): how to run them, including in a real browser, on mobile viewports and under load, and what they check

## Add something

- [Workspace layout and clips](workspace.md) shows how to add a movable section and check both apps.
- [Extras](extras.md): what can be switched on and off as a whole, such as another look or the band

- [Add a sound](add-a-sound.md): a few lines of text
- [Add an instrument](add-an-instrument.md): one Rust file
- [Make an instrument pack](make-an-instrument-pack.md): from recordings to something you can play
- [Songs, stations and drummers](songs-stations-and-drummers.md): lists you can add to
- [Studio recordings and Roadie song tones](song-recording-notes.md): session accounts and playing tests behind the song variations

## Know the rules

- [Interface rules](interface.md): how both apps behave, and the words they use
- [The look](look.md): colours, type, sizes and how each part is drawn
- [The design system](design-system.md): the theme and the parts that the website and the amps and guitars are built from, and [the page that shows them](https://getroadie.cloud/design/)
- [MIDI guitars, MPE and Jamstik Core](jamstik-core.md): empirical MIDI measurements, polyphonic aftertouch and MPE handling
- [The sound designer and AI apps](sound-designer.md): how language models reach a sound, and what they cannot reach
- [Subscription bridge, AG-UI and MCP Apps cards](subscription-bridge.md): local CLI sign-in, Keychain API vault, browser AES-256-GCM vault and interactive cards
- [Live sessions: the protocol](live-session-protocol.md): messages, time and safety

## Publish

- [Make a release](make-a-release.md): from a tag to a download
- [Release checklist](release-checklist.md): what to tick off before the project is public, and before each version
- [Licences and recordings](licences.md): which recordings and names may be used, and how
