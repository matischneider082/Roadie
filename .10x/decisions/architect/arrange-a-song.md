# Arrange a whole song: structure

- `rh-model`: `Section`, `Chosen`, `SectionSpan`, `ClipInfo` and the new Actions are the contract. The apps get section ends from the view and work nothing out themselves.
- `rh-session`: `chosen.rs` for groups and the clipboard, `sections.rs` for marks and for opening and closing time, `track_files.rs` for separate tracks.
- `rh-engine`: `render_track` beside `render_project`.
- Fails safely: a refused edit restores the song, and an export leaves nothing behind.
- Decision records: ADR-001 and ADR-002.
