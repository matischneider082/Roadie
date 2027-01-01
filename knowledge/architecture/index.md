# Architecture

* [Crate Graph and Core Architecture](crate-graph.md) - Shared Rust workspace boundaries, wire contracts in `rh-model`, practice playback, native/WASM host separation, how hosts keep a song the core refuses, and how they keep one that changes somewhere else.
* [Audio and MIDI Pipeline](audio-and-midi.md) - Real-time lock-free audio thread guarantees, MIDI/MPE handling, live input, tuner, practice timing and export of separate tracks.
* [AI Sound Design and MCP Integration](ai-and-mcp.md) - Sound design, provider bridges, MCP tools and resources, private import links and live MCP validation.
