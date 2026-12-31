# No song is saved over, and none is left behind

- **Faults:** six older ways to lose work. A recording was dropped when another song was opened. The desktop app dropped unsaved work when it was started with a song file, and saved over a newer file from another computer. In the browser the last of two tabs won, a full disk cost the latest changes, and an unreadable last song took the settings and own sounds with it.
- **Rule:** never save over a version this app has not seen, and never leave a song whose changes are not safe without saying so. When in doubt keep both.
- **Joined with main:** pull requests 36, 40 and 42 had their own answer to two tabs and to switching songs. Kept from there: the names, a song deleted elsewhere stays deleted, and an edit or a take during the save keeps the song open. Kept from here: the check of the version, saving again after a full disk, the settings, and a reason for every refusal.
- **Found by the reviews:** quick taps while a save failed left the song unsaved, because two callers waited behind one failing save. Changes are counted now. A "Save as" that failed made the next save remove the version from before.
- **Also covered:** own sounds from two tabs are both kept.
- **Left open:** a change in the last second before a page is reloaded is still lost. Another program can still change a file in the moment between the look and the rename.
- **Rules for later work:** `knowledge/architecture/crate-graph.md`, "A song that changes somewhere else".
