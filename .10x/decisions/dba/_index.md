# dba

Found by reading the code at `1e42e88` on 2026-12-30. Not decisions, and not yet confirmed.

Roadie has no database server. This covers the song file and local storage.

- [DISCOVERED] `PROJECT_VERSION` is 1 and has never moved. There is no upgrade step for older files.
- [DISCOVERED] `repair::project` stamps the current version on every song it loads. After a bump, re-saving an old song would lock out older builds.
- [DISCOVERED] Unknown fields are dropped on the next save. Songs over 50 MB are refused on opening.
- [DISCOVERED] The browser keeps songs in IndexedDB version 1. Its upgrade code creates every store without checking for existing ones.
- Active: [arrange-a-song](arrange-a-song.md).
