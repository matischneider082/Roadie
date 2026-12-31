# Arrange a whole song: when something goes wrong

Roadie runs on the player's device and reports nothing, so there are no dashboards or alerts. What there is instead:

| A player says | Look at |
|---|---|
| "My sections are gone" | Whether the song was saved in an older version |
| "Paste put the notes in the wrong place" | `chosen.rs` and `sections.rs`. Ask for the song file and the time signature |
| "The tracks do not add up" | Whether all faders in the other program are level, and `rh-engine/tests/tracks.rs` |
| "The export left a folder" | `.tracks-*` in the Roadie folder. It goes at the next start |
| "No room for that much audio" | A private browser window. Use a normal one or the desktop app |
