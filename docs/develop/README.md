# For developers

Roadie is one core in Rust with two apps around it: a desktop app and a browser app. This section explains how it fits together and how to change it. You do not need to read all of it. To add a sound you need one page, and no Rust.

## Start here

- [Build from source](build-from-source.md): what each system needs, the commands, and what to do if it does not build
- [How it fits together](how-it-fits-together.md): the parts, and the way of a note and of a tap
- [Tests](tests.md): how to run them, what they check, and what to do when one fails
- [Send in a change](../../CONTRIBUTING.md): how to take part, what is checked and what is expected

## Add sounds and songs

- [Add a sound](add-a-sound.md): a few lines of text
- [Add an instrument](add-an-instrument.md): one Rust file
- [Make an instrument pack](make-an-instrument-pack.md): from recordings to something you can play
- [Songs, stations and drummers](songs-stations-and-drummers.md): lists you can add to
- [Studio recordings and Roadie song tones](song-recording-notes.md): session accounts and playing tests behind the song variations

## How it looks and speaks

- [Interface rules](interface.md): how both apps behave, and the words they use
- [The look](look.md): colours, type, sizes and how each part is drawn
- [The design system](design-system.md): the theme and the parts that the website and the amps and guitars are built from, and [the page that shows them](https://getroadie.cloud/design/)
- [Workspace layout and clips](workspace.md): a movable section for both apps, and how a clip is recorded
- [Extras](extras.md): what can be switched on and off as a whole, such as another look or the band

## How it talks to others

- [MIDI guitars, MPE and Jamstik Core](jamstik-core.md): what was measured on a MIDI guitar, and how bends and pressure are read
- [The sound designer and AI apps](sound-designer.md): how language models reach a sound, and what they cannot reach
- [Sign in with a subscription](subscription-bridge.md): the bridge for browser apps, where keys are kept, and the cards in AI apps
- [Live sessions: the protocol](live-session-protocol.md): messages, time and safety

## Publish

- [Make a release](make-a-release.md): from a tag to a download
- [Release checklist](release-checklist.md): what to tick off before each version, and what hosting needs
- [Licences and recordings](licences.md): which recordings and names may be used, and how
