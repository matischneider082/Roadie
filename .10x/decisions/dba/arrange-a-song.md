# Arrange a whole song: the song file

- `sections` is new, with a default. The version stays 1. Songs without the field open as before.
- An older build plays a song with sections and drops them when it saves.
- Marks from a file are sorted, cleaned, given unique ids and kept within the song. At most 128 are kept. If the field cannot be read, the music still opens and the player is told.
- An edit that would make a song too large to open again is refused.
