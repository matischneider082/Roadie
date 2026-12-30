# staff-engineer

Found by reading the code at `1e42e88` on 2026-12-30. Not decisions, and not yet confirmed.

- [DISCOVERED] The rules are in `AGENTS.md`. The two that shape this work most are thin interfaces and a real-time-safe audio thread.
- [DISCOVERED] `shoot` in `crates/rh-session/src/history.rs` and `track_difference` in `crates/rh-session/src/compile.rs` compare fixed lists of fields. New track fields are missed without a compiler error.
- [DISCOVERED] Most screens are written twice, in egui and in React.
- [DISCOVERED] `crates/rh-pack` can already read WAV, AIFF, FLAC and Ogg at full quality, but it is a development tool with no limits for untrusted files.
- Active: [arrange-a-song](arrange-a-song.md).
