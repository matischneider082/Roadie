# Security review: arrange a whole song

| Severity | Finding | State |
|---|---|---|
| High | A guest who may only play could make the host's app ask for gigabytes and stop, by moving a block next to a very long loop | Fixed, with a test. The same attack now takes 0.02 s and no extra memory |
| Medium | A small song file could use up the memory when a section was duplicated, copied or deleted | Fixed, with two tests. Such edits are refused, below 100 MB |
| Low | Clearing a cancelled export followed a link put in place of its folder, and could delete files elsewhere | Fixed, with a test. A race of a few instructions remains for somebody who can already write to the folder |
| Low | A second window could remove the lock of an export that had just begun, so its leftovers would stay | Fixed, with a test |

**Found sound:** 420,000 edits of 17,000 crafted songs, all new Actions for every kind of guest, file names, the ZIP, names on the screen, and the code on the audio thread.

**Not checked:** Windows and macOS, names such as `COM¹`, folders that two computers share, and known faults in existing packages.
