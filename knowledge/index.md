---
okf_version: "0.3"
title: "Roadie Knowledge Bundle"
description: "Architecture, contracts, invariants, and verification playbooks for Roadie; use this bundle before modifying crates, apps, presets, live sessions, or CI."
license: MIT
---

# Directories

* [architecture/](architecture/) - Core crate layering, real-time audio and MIDI pipeline, and AI/MCP sound design boundaries.
* [domains/](domains/) - Factory presets and derivations, live sessions and companion controllers, and cross-app UI contracts.
* [workflows/](workflows/) - Verification commands, CI quality gates, privacy hygiene, licensing, and release policies.

# Architecture

* [Crate Graph and Core Architecture](architecture/crate-graph.md) - Shared Rust workspace boundaries, wire contracts in `rh-model`, practice playback, native/WASM host separation, how hosts keep a song the core refuses, and how they keep one that changes somewhere else.
* [Audio and MIDI Pipeline](architecture/audio-and-midi.md) - Real-time lock-free audio thread guarantees, MIDI/MPE handling, live input, tuner, practice timing and export of separate tracks.
* [AI Sound Design and MCP Integration](architecture/ai-and-mcp.md) - Sound design, provider bridges, MCP tools and resources, private import links and live MCP validation.

# Domains

* [Presets, Encyclopedia, and Derivations](domains/presets-and-derivations.md) - Factory preset schema, recording maps, loudness calibration, sourced gear encyclopedia, and `roadie-derivation/v1` lockfile parity.
* [Live Sessions and Companion Controllers](domains/live-sessions.md) - Host/guest live-session protocol, role permissions, timing sync, the host's panel and Companion Controller mode.
* [Interface Rules and Workspace Layout](domains/interface-and-layout.md) - Shared vocabulary, viewport breakpoints and browser docking, the second line, the focused song player, the tuner, pedalboard mapping and identical song search rules.

# Workflows

* [Verification and CI Playbook](workflows/verification-and-ci.md) - Local tests, binding and lockfile regeneration, safe song switching, autosave and concurrent edits, published instruments and MCP service checks.
* [Privacy, Licensing, and Release Policy](workflows/privacy-and-release.md) - Privacy scans, licences for x64, ARM64 and WebAssembly, instrument distribution, branded player links and separate website releases.
