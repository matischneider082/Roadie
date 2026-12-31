# A song that does not open is not saved over

- **Fault:** at the start the browser app took the last song's place before the song had opened. If the core refused it, because a newer Roadie saved it or because it was damaged, the next change wrote an empty song over it. The desktop app could do the same to its recovery file, when it could not move that file aside.
- **Fix:** an app takes a song's place only once the song is open. Until then changes belong to a new song, and the old one stays under Your songs. The desktop app moves it into a file of its own first.
- **Also covered:** a song that crashes the core, at the start, from the list or while it is put back.
- **Shown by:** 13 tests in `apps/web/test/studio.test.ts`, of which 10 fail without the fix, one in a real browser, and tests in `apps/native/src/studio.rs`.
- **Rules for later work:** `knowledge/architecture/crate-graph.md`, "A song the core does not open".
