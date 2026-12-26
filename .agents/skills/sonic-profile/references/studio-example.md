# The Police — “Every Breath You Take” (original studio recording)

Focus on the recurring guitar arpeggio. [Andy Summers recalls recording his part in one take](https://www.guitarplayer.com/music/albums-singles/every-breath-you-take-behind-andy-summers-lawsuit-against-sting).
[Stewart Copeland describes](https://www.mixonline.com/recording/polices-every-breath-you-take-365310)
the stacked power chords in the chorus as a separate set of overdubs.

## Three cues to preserve

- **Articulation.** Pick each note separately. Keep the pulse even through chord changes so the attacks
  carry the rhythm.
- **Harmony.** [Summers cites Bartók’s use of ninths](https://www.guitarplayer.com/guitarists/andy-summers-wants-credit-for-every-breath-you-take)
  when explaining the harmony. Let the ninth ring clearly enough to give the chord tension.
- **Stereo width.** [Engineer Hugh Padgham describes](https://www.mixonline.com/recording/polices-every-breath-you-take-365310)
  a Roland JC-120 with a dry signal from one speaker and slight pitch movement from the other. Panning the
  microphones apart created width. He mentions occasional double-tracking without confirming it for this part.

## One Roadie interpretation

Roadie's song entry suggests `chorus-coast`. Its second layer adds a high octave. For a single guitar
that works without sample packs, start from `soft-electric` instead. Keep its clean amp, widen the
chorus and shorten the tail so the next pick stays distinct. These are proposed settings.

Save the following as `change.json` and [render it](render.md) with `soft-electric`.

```json
{
  "name": "Glass Strands",
  "blurb": "Pick across a wide chord, lightly damping the low strings.",
  "shape": { "low": -16, "high": 14, "squash": 32, "room": 10, "width": 72 },
  "motion": "chorus",
  "macros": { "tone": 58, "drive": 16, "motion": 42, "space": 15, "echo": 0, "sustain": 37 },
  "play": { "mono": false, "expression": 32 }
}
```

Check whether the release is shorter and the stereo image wider than the base. Try a different add9
chord with even strokes. If the sustained notes wobble, lower Motion before narrowing the stereo image.
Roadie approximates the two-speaker setup with a stereo effect. The player supplies the voicing and pulse.
