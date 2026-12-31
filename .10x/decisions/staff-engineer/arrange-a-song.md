# Arrange a whole song: fitting in

- Every edit goes through `Session::commit`. New fields of a song must be in `Head` (`history.rs`), the browser delta, the live-session diff and the guest page's checks.
- New Actions are host only in `rights.rs` until somebody decides otherwise.
- No new packages. The browser's ZIP is written without compression by a small module of our own.
- `interface.md`, the guide and the matching `knowledge/` pages change together with the code.
