`made-tuning.csv` is what a Jamstik Core would send while somebody plays, with a time in milliseconds before the
three bytes of every MIDI message. Nobody played it: `crates/rh-guitar/examples/made_playing.rs` makes it up, and says
there what is played and how far out of tune every string is.
Before each stretch the switch position is announced the way the guitar does it (RPN 6: 0 for I and II, 6
for III). The high e is on the first string channel, and pitch bends span 2 semitones in II and 48 in III.
