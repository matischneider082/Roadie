# Arrange a whole song: what was built

Everything in the spec, in the core and in both apps. Undo is one step for each command and each drag.

**Different from the spec, and why**
- A tap on a section that is already selected leads back to its first bar. Only when the playhead is there does it let go of the section.
- The buttons say "makes room" and "closes the gap", because longer words do not fit at 1180 px.
- When an early first beat reaches into the block before it, short notes there go on in the later block. Where that cannot be, the player is told.
- Tidy timing is written into a block when a cut or a move would change what is heard, and can then not be loosened any more. A loop that would come to more than 120,000 notes stays a loop, and its last notes may be a little off the grid.
- Undo has a limit on memory as well as on steps. In very large songs fewer steps can be taken back.
- The exported mix begins on the first beat now. It used to be 1 ms late.

**Found and fixed on the way**
- The browser's playhead jumped to bar 1 when its sound started again.
- The desktop app could fall over when a track was dragged above open notes in the smallest window.
- An empty song was exported as an empty file on the desktop.

**Left for later**
- The browser app can save an empty song over one that it could not open at the start. This is older, and is a task of its own.
- The two interfaces share no code, so every change to Arrange is made twice.
