# Studio recordings and Roadie song tones

Each entry covers the original studio album. Parts appear in [catalog order](../../crates/rh-session/data/songs.json),
with [factory sound IDs](../../crates/rh-dsp/presets) to distinguish parts that share a role.
The paragraphs summarize session accounts. The bullets propose [pedalboard](../guide/song-tones.md#the-pedalboard)
changes and playing tests. The [catalog audit](songs-stations-and-drummers.md#song-variations) renders original test phrases.
The measurements of commercial previews cover the full mix. They cannot establish the settings on an individual instrument.

To check a change, play the same short phrase at matched loudness with the factory sound and the
variation. Try it alone, then with the other parts.

## Money for Nothing — Dire Straits, *Brothers in Arms* (1985)

[Co-producer Neil Dorfsman, *Mix*, 1999](https://www.mixonline.com/recording/classic-tracks/classic-tracks-dire-straits-money-nothing-372507-2)
recalls an unusual phase interaction between guitar mics and extensive keyboard overdubs for the long intro.
[Mark Knopfler and technician Ron Eve](https://www.christies.com/en/lot/lot-6465715) describe setting the wah
in one position. Their amp details differ from Dorfsman’s. The [2006 session account](https://www.soundonsound.com/techniques/classic-tracks-dire-straits-money-nothing)
describes recording John Illsley’s bass with a mic and a direct feed.

- **Lead · `arena-crunch`** — Raise Middle on the Stack, trim Treble and leave Motion off.
  [Roadie’s wah](../../crates/rh-dsp/src/fx/motion/wah.rs) follows each pluck. A fixed boost keeps the vowel steady as you snap two strings and damp the rest.
- **Chords · `wide-curtain`** — Keep the slow swell, ease back the phaser and roll off Bass. Let the riff cut through a held chord.
- **Bass · `night-drive-bass`** — This synth stands in for bass guitar. Lower Tone, keep it dry and separate the eighth notes.

## Billie Jean — Michael Jackson, *Thriller* (1982)

[Bruce Swedien’s session account in *Mix*, November 1997, p. 184](https://www.worldradiohistory.com/Archive-All-Audio/Mix-Magazine/90s/97/Mix-1997-11.pdf#page=186)
places Louis Johnson on bass and David Williams on guitar together on the basic take.
[Bill Wolfer describes Greg Phillinganes reinforcing the tonic](https://www.musicradar.com/artists/singles-albums/michael-said-he-knew-when-he-was-writing-it-that-it-was-a-hit-quincy-thought-it-was-a-hit-but-i-dont-think-any-of-us-knew-how-huge-it-was-going-to-be-the-making-of-billie-jean-the-single-that-transformed-michael-jackson-into-a-phenomenon).
In [his 2022 account of the CS-80 chords](https://www.musicradar.com/news/bill-wolfer-michael-jackson-billie-jean),
Wolfer attributes their vocal quality to a blend of moving pulse-wave strings and soft sawtooth brass.

- **Bass · `flatwound`** — Raise Leveller slightly, shorten Sustain and use an even touch. Try reinforcing just the tonic with synth on a separate track.
- **Chords · `glass-pad`** — Soften Tone, shorten Sustain and cut Reverb and Echo. Keep a little chorus for movement. Check for a gap between stabs.
- **Chords · `kompa-shimmer`** — For the late guitar fills, remove the flanger and lower Gain. Clip the high notes so they clear the next bass attack.

## Get Lucky — Daft Punk, *Random Access Memories* (2013)

[Nile Rodgers, *GQ*, May 2013](https://www.gq.com/story/the-gqa-nile-rodgers-on-playing-with-daft-punk)
describes breaking his playing into separate passes, including single notes.
[Mixer Mick Guzauski, July 2013](https://www.soundonsound.com/people/recording-random-access-memories-daft-punk)
identifies two Rodgers parts on this song and recalls little processing beyond a treble lift.
[Nathan East](https://mmusicmag.com/m/2015/07/nathan-east/) says he recut the bass to fit Rodgers’s guitar.

- **Chords · `kompa-shimmer`** — Keep the bright Clean amp, lower Gain and turn off the flanger and Echo. Strum through the rests, releasing fret pressure between accents.
- **Bass · `round-bass`** — Use light leveling and a clear attack. Adjust note lengths against the guitar until the accents interlock.
- **Chords · `suitcase-soul`** — Reduce auto-pan and soften Tone. Hold the middle register under the guitar. The electric piano is a stand-in for the keys.

## Smells Like Teen Spirit — Nirvana, *Nevermind* (1991)

[Producer Butch Vig, 2016](https://www.steviechick.com/butch-vig-on-nevermind) recalls separate guitar
overdubs with distortion for the loud entrance and Small Clone chorus for the verse and build.
[In 1997 he described the album’s bass setup](https://www.soundonsound.com/people/butcvig-nevermind-garbage)
as a midrange-heavy mic on Krist Novoselic’s amp combined with a direct signal.

- **Chords · `arena-crunch`** — Use a dry Stack with Motion off. Back off Gain if the muted scratches between chords blur together.
- **Lead · `chorus-coast`** — For the quiet verse, lower Gain and Echo. Keep just enough chorus to move a held high note.
- **Bass · `grinder-bass`** — Keep Middle present and trim Gain if the pick disappears. The eighth notes should carry through the loud entrance.

## Superstition — Stevie Wonder, *Talking Book* (1972)

[Engineer Malcolm Cecil, *Tape Op*, 2004](https://tapeop.com/interviews/44/malcolm-cecil)
says they recorded the tape delay because Wonder played the Clavinet figure against its repeats.
[Robert Margouleff’s 2010 session interview](https://wsdg.com/pro-sound-news-behind-the-magic-recording-stevie-wonders-superstition/)
describes a Moog bass line and later horn parts that closely follow it.

- **Chords · `reed-and-smoke`** — Brighten the reed piano, shorten Sustain and turn off tremolo. Try a little Echo and leave gaps for replies. Roadie’s timed stereo repeats approximate the tape part.
- **Bass · `rubber-pulse`** — Keep the quick filter attack, soften Tone and leave the low notes dry. Stop each note before the next accent.
- **Chords · `sunset-brass`** — Shorten Sustain and cut Reverb. Release the whole voicing together with the bass. The pad’s slow second layer limits the bite of short hits.

## Sultans of Swing — Dire Straits, *Dire Straits* (1978)

[Mark Knopfler, quoted by *Guitar World* in 2016](https://www.guitarworld.com/artists/mark-knopfler-discusses-his-61-strat-and-sultans-swing),
recalls the solo on a Strat through a Fender Twin, with the selector held between positions.
[John Illsley](https://www.guitarworld.com/features/john-illsley-dire-straits) singles out the first two albums
when explaining how he left room around the bass for the guitars.

- **Lead · `dust-road-twang`** — Keep the Clean amp, ease off Leveller and turn off tremolo and Echo. Alternate soft finger plucks with snapped accents and check that both stay clean.
- **Chords · `soft-electric`** — Remove chorus and Echo, trim Reverb and release the strum before the lead answers.
- **Bass · `round-bass`** — Lower Gain and shorten Sustain a little. Leave space at the ends of phrases for guitar fills.

## Come as You Are — Nirvana, *Nevermind* (1991)

[Butch Vig, *Sound On Sound*, March 1997](https://www.soundonsound.com/people/butcvig-nevermind-garbage)
distinguishes the strong Small Clone chorus from the extra width of a second guitar performance.
[In *MOJO*, May 1998](https://www.livenirvana.com/sessions/reading/mojo54.php), Vig describes three bass passes
using regular bass, octave bass and a retuned bass with subharmonic processing. The interview also details
the layered guitars in the distorted sections.

- **Lead · `chorus-coast`** — Use deeper chorus than on the Teen Spirit verse. Cut Echo and ease back Treble to soften the preset’s octave layer. Check that low notes still start clearly.
- **Chords · `arena-crunch`** — Bring up Gain for the loud section and keep Motion off. For more width, play a second take and pan the two apart.
- **Bass · `round-bass`** — Keep a firm, centered low note under the riff. Try a quiet octave above on a separate track for the extra strings. Lower it if it competes with the guitar.
