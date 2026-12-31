# Arrange a whole song: security

- Untrusted: song files, messages from guests to the host, and the host's song on a guest's page.
- New Actions are refused for every guest. The clipboard never leaves the host's session.
- One edit may write out no more notes than a song can hold (`Losses` in `chosen.rs`).
- Track and song names become file names only through `file_names.rs`.
