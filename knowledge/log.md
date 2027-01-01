# Roadie Knowledge Bundle Log

## 2027-01-01

- Noted in [Privacy, Licensing, and Release Policy](workflows/privacy-and-release.md) that GitHub Pages compresses the recordings it sends, and that the browser app must not count on their announced length.
- Said in [Interface Rules and Workspace Layout](domains/interface-and-layout.md) that a take that has yet to begin keeps its track too, and how the page tells which sounds the arrows go round.
- Added to [Interface Rules and Workspace Layout](domains/interface-and-layout.md) that whatever follows a finger lets go on `pointercancel`, what a slider that lies across leaves to the page, how somebody else's pedalboard is switched off, and where the order of the shelves stands.
- Described the lists of keys in groups, the names of the gear, when a notice goes, what high contrast asks of a new layer, what a guest may look at, and when a microphone listens, in [Interface Rules and Workspace Layout](domains/interface-and-layout.md). The website build now also follows every link from the apps into the guide, see [Verification and CI Playbook](workflows/verification-and-ci.md).
- Described where the browser says what is out of the ordinary with a sound, where a lesson and its words come from, the pedalboard in low windows and the search for sounds in [Interface Rules and Workspace Layout](domains/interface-and-layout.md). Both apps now ask for the place of Echo and Space once, for both units.
- Divided long pages of the guide and arranged the pages for developers anew. Described what the website build now holds against the code, and that it marks what the published download lacks, in [Verification and CI Playbook](workflows/verification-and-ci.md) and [Privacy, Licensing, and Release Policy](workflows/privacy-and-release.md).
- Added to [Interface Rules and Workspace Layout](domains/interface-and-layout.md) that names and colours on the pages of rules are compared with both apps, that a guest without Undo is asked before something is gone, who has the instrument while notes or a sound are open, and the sliders of the ruler.
- Corrected what the published download holds in [Presets, Encyclopedia, and Derivations](domains/presets-and-derivations.md), the last step of adding a tool in [AI Sound Design and MCP Integration](architecture/ai-and-mcp.md), and the titles of two pages.

## 2026-12-31

- Aligned the developer guide with the [MCP tools and card resources](architecture/ai-and-mcp.md) and clarified which [viewport checks](domains/interface-and-layout.md) the browser uses.
- Added what a section says before it moves the rest of the song, and how the foot of Arrange keeps the focus, to [Interface Rules and Workspace Layout](domains/interface-and-layout.md).
- Brought six concepts in line with both apps: the second line, `Guitar and sound`, the lamp rule and the widths of the pedalboard, the tuner's string keys, the results of a run and the 39 models in [Interface Rules and Workspace Layout](domains/interface-and-layout.md); the host's panel, where a guest's page keeps the secret and the dark screen in [Live Sessions and Companion Controllers](domains/live-sessions.md); what Roadie understands, taking back an AI app's change and the consent to a sign-in bridge in [AI Sound Design and MCP Integration](architecture/ai-and-mcp.md); fitting a part and going on after a pause in [Audio and MIDI Pipeline](architecture/audio-and-midi.md) and [Crate Graph and Core Architecture](architecture/crate-graph.md); the browser checks of the website in [Verification and CI Playbook](workflows/verification-and-ci.md).

## 2026-12-30

- Added the rules for [exporting separate tracks](architecture/audio-and-midi.md) that add up to the mix.
- The exported mix now begins on the first beat and fades out like the [separate tracks](architecture/audio-and-midi.md). Documented how each app copes when the files cannot be kept, renamed or deleted.
- Described the actions at the foot of Arrange, selecting several blocks and the words `block` and `section` in [Interface Rules and Workspace Layout](domains/interface-and-layout.md).
- Added group edits, sections and the places a new field of a song needs to [Crate Graph and Core Architecture](architecture/crate-graph.md), and what guests may not do with them to [Live Sessions and Companion Controllers](domains/live-sessions.md).
- Added copy and paste, the row of sections and where the browser gets both from to [Interface Rules and Workspace Layout](domains/interface-and-layout.md).
- Documented how both apps keep [a song the core does not open](architecture/crate-graph.md#a-song-the-core-does-not-open) from being saved over.
- Extended [dependency and licence checks](workflows/privacy-and-release.md) to the Windows and Linux ARM64 packaging targets.
- Added [song switching checks](workflows/verification-and-ci.md) for failed first saves, edits during a write and recording before the first note.
- Kept [public player links on the studio origin](workflows/privacy-and-release.md) and documented how to retain browser songs during migration.
- Covered conflicting saves in two tabs and failed crash recovery in the [browser checks](workflows/verification-and-ci.md).
- Added the [saved-song compatibility gate](workflows/verification-and-ci.md) for player upgrades, redirects and rollbacks.
- Documented [browser docking](domains/interface-and-layout.md), [website and WASM checks](workflows/verification-and-ci.md) and [separate documentation and player releases](workflows/privacy-and-release.md).
- Documented [private import links and live frame validation](architecture/ai-and-mcp.md) and the [Linux project and loopback checks](workflows/verification-and-ci.md).
- Noted in [Audio and MIDI Pipeline](architecture/audio-and-midi.md) that a desktop video clip saves live guitar input to disk as part of the output mix.

## 2026-12-27

- Documented `roadie-tones`, `rh_ai::arrange`, `services/tones`, `LivePlayer` practice mutual exclusion, `song-*` tone variations (`rh_sound`), `.agents/skills` CI checks, and `dependency-review.yml` Python licences across [AI Sound Design and MCP Integration](architecture/ai-and-mcp.md), [Crate Graph and Core Architecture](architecture/crate-graph.md), [Presets, Encyclopedia, and Derivations](domains/presets-and-derivations.md), [Verification and CI Playbook](workflows/verification-and-ci.md), and [Privacy, Licensing, and Release Policy](workflows/privacy-and-release.md).
- Replaced the disputed live kit source with FreePats MuldjordKit and documented its [drum mapping](domains/presets-and-derivations.md).

- Added [published pack checks](workflows/verification-and-ci.md) and documented [the DRSKit hold, Pages credits and desktop release requirements](workflows/privacy-and-release.md).

- Added the [practice crates](architecture/crate-graph.md), [audio clock and scoring boundaries](architecture/audio-and-midi.md) and [Play a song workflow](domains/interface-and-layout.md) for both apps.

- Described the one-pedal phone layout in [Interface Rules and Workspace Layout](domains/interface-and-layout.md), and the `Session room` workflow of the self-hosted services in [Verification and CI Playbook](workflows/verification-and-ci.md).

## 2026-12-26

- Created the initial Roadie OKF v0.3 knowledge bundle, root and subdirectory indexes, and repository-wide `AGENTS.md`.
- Added architecture concepts: [Crate Graph and Core Architecture](architecture/crate-graph.md), [Audio and MIDI Pipeline](architecture/audio-and-midi.md), and [AI Sound Design and MCP Integration](architecture/ai-and-mcp.md).
- Added domain concepts: [Presets, Encyclopedia, and Derivations](domains/presets-and-derivations.md), [Live Sessions and Companion Controllers](domains/live-sessions.md), and [Interface Rules and Workspace Layout](domains/interface-and-layout.md).
- Added workflow concepts: [Verification and CI Playbook](workflows/verification-and-ci.md) and [Privacy, Licensing, and Release Policy](workflows/privacy-and-release.md).
- Recounted presets, recorded instruments, encyclopedia entries and Showroom models after 37 presets and the new Showroom models reached `main`.
