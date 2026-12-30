# architect

Found by reading the code at `1e42e88` on 2026-12-30. Not decisions, and not yet confirmed.

- [DISCOVERED] Interfaces send an `Action`, the session changes the song and returns engine commands. See `docs/develop/how-it-fits-together.md`.
- [DISCOVERED] One thread renders every track into one stereo bus with one shared reverb. The limit is 16 tracks.
- [DISCOVERED] Commands are built away from the audio thread, swapped in, and the old state is handed back to be freed. Desktop only: in the browser, building and freeing happen on the audio thread.
- [DISCOVERED] Several functions treat only notes as music, so recordings would be skipped or cut off.
- Active: [arrange-a-song](arrange-a-song.md).
