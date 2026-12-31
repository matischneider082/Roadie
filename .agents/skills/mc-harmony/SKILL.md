---
name: mc-harmony
description: >-
  Harmonize a melody or guitar tab, identify a chord or inversion, choose playable voicings,
  and reharmonize a progression. Covers functional and modal harmony, cadences, extensions,
  borrowed chords, bass motion and voice leading in pop, rock, jazz and classical writing.
---

# Harmony

Start with the melody, the sounding bass and the phrase ending. Use the
[reference](reference.md) for non-chord tones, chord extensions, minor keys and substitutions.
For MIDI timing and pitch spelling use [symbolic MIDI](../symbolic-midi-and-theory/SKILL.md).

## Establish the musical setting

1. Identify the tonal centre or mode. State the evidence, such as the bass at phrase endings,
   repeated pedal notes and the direction of a leading tone. Give a second reading if needed.
2. Mark the meter, pickup, points where the harmony changes and any notes held across a change.
   Start with one chord per bar if the player has given no other rhythm.
3. Decide which line should feel settled and which should carry into the next section. Keep
   the original melody and groove unless the player asks to change them.
4. Check the instrument, tuning, capo, lowest available pitch and number of independent voices.
   Distinguish the chord shape a guitarist fingers from the pitch the audience hears.

## Hear the function

| Role in major | Typical chords | Behaviour |
|---|---|---|
| Tonic | I, vi | Home or a softer arrival |
| Predominant | ii, IV | Moves away from home or prepares the dominant |
| Dominant | V, V7, vii diminished | Creates a pull toward the tonic |

The mediant iii shares notes with both I and V. Try it as a tonic prolongation or a step toward
vi. A long run of iii, vi and ii can shift attention to the relative minor. Follow the bass and
phrase before assigning a function. In a riff, blues or modal vamp, check whether a pedal or
recurring shape explains the music better.

Try a direct return (C–G–C), gradual preparation (C–F–G–C) or a plagal return (C–F–C).
C–Am–F–Dm–G–C expands the same preparation by putting related chords together.

## Place cadences and shape sections

| Phrase goal | Try in C | What to listen for |
|---|---|---|
| Firm close | G7–C | B rises to C and F falls to E |
| Open ending | Dm–G | The next line supplies the arrival |
| Deflected arrival | G–Am | The expected C appears inside a different chord |
| Softer close | F–C | The top voice can hold C |
| Borrowed rock cadence | Ab–Bb–C | The bass ascends to the tonic |
| Modal return | Bb–C or G–Am in A minor | A whole step replaces the leading-tone pull |
| Blues turnaround | G7–F7–C7 | The tonic seventh can remain stable |

A verse can leave home and stop on V. Let the chorus land on I or surprise the listener with
vi. A bridge can start away from I and build to V. For contrast, vary the opening chord, add
one new colour, change phrase length or save the strongest close for the title line. Test the
same sung word over a major triad, a bare fifth, a minor chord and a seventh. Choose by the
meaning of the lyric and the sound of the sustained vowel.

## Harmonize bar by bar

List the long and accented melody notes in each bar. Find two chords containing those notes,
then check passing tones and suspensions before adding changes. Choose the chord whose bass
and inner voices best prepare the next important beat. The last tonic may also start a new phrase.

For an eight-bar sketch in F major, 3/4, use the following first phrase.

| Bar | Melody notes | Candidate | Reason |
|---|---|---|---|
| 1 | A F C | F | Establish the tonic |
| 2 | Bb D | Bb or Gm | Both prepare C |
| 3 | E G C | C | Dominant |
| 4 | A | F or Dm | Close or defer the arrival |

Finish with Bb–F–C–F. Compare the two versions of bar four against bar five. In minor, test the
natural and raised seventh against the melody before choosing v or V.

## Reharmonize in passes

Keep the original as a comparison. Each pass is optional.

1. Expand selected triads into sevenths. Keep space around the vocal.
2. Exchange chords with shared function, such as IV and ii7 or I and vi.
3. Prepare one destination with its own dominant. Check every raised note against the tune.
4. Give that dominant a preceding ii or half-diminished ii in minor.
5. Try a tritone substitute where the bass can approach by semitone.
6. Borrow iv, iv6, bVImaj7 or bVII7 from the parallel minor.
7. Join a whole-step bass gap with a passing diminished chord, smooth a leap with an inversion,
   or suspend a resolution.
8. Choose an extension that supports the top note. Remove a fifth or double before widening the grip.
9. Compare with the original at the same tempo and level. Remove changes that obscure the hook.

| Starting point | Variation | Audible purpose |
|---|---|---|
| C–Am–Dm–G | Cmaj7–Am7–Dm7–G7 | Sustained colour |
| C–Am–Dm–G | C–E7–Am–A7–Dm–G7 | Two local leading tones |
| C–Am–Dm–G | C–Bm7b5–E7–Am–Em7b5–A7–Dm7–G7 | Prepare the minor targets |
| Return to C | Em7–Eb7–Dm7–Db7–Cmaj9 | Descending chromatic bass |
| Return to C | C–Am–Fm6–G7sus4–G7–C | Borrowing and delayed resolution |

Other useful starting points are ii–V–I–vi and I–V–vi–iii–IV–I–ii–V. For the latter try a
descending inner line. To vary a repeat, try Dm–G–Em–Am followed by Dm–G–C–A7 back to Dm.

## Check the result in Roadie

- Read the played notes and their actual register. C E G A can suggest C6 over C or Am7 over A.
  For an incomplete grip, name what is missing and give the likeliest alternative.
- For guitar, use the tuning and voicing search in [rh-guitar](../../../crates/rh-guitar/src/harmony/voicing.rs).
  Check one pitch per string, reach, open strings, sustained fingers and the move between grips.
- Give the player bar numbers, chord symbols, bass pitches and one playable example. If producing
  an arrangement, include the scale degrees, harmonic rhythm and the intended cadence.
- Audition the line against the bass, then add the other voices. Report what was actually checked.
