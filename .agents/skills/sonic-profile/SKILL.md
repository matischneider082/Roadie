---
name: sonic-profile
description: >-
  Research the sound of a song, artist, album or era and emulate it in Roadie. Use for requests like
  "get the tone from this record", "how did they make that sound?", artist signature sounds, reference
  matching, signal chains, and playable presets based on recordings. Supports research alone or a tested
  .rhsound.json and WAV preview. For a generic patch without a reference, use mc-sound-design.
---

# Sonic Profile

## Identify the sound

- For a **song**, pin down artist, version, section and part. Distinguish the studio release, remix,
  cover and live rig. Use the requested timestamp when available. If the likely target is clear, state
  the assumption and proceed. Ask only when different interpretations would change the work substantially.
- For an **artist**, choose two or three representative records in the requested period. Identify what
  recurs across them and what belongs to one session. If the sound changed radically, offer distinct
  eras or pick one and say why. Credit the player or producer responsible for the part when known.
- For a **whole mix**, describe the layers and their roles first. Emulate the defining playable part,
  or build separate sounds for the requested parts. Keep performance, arrangement and mix decisions
  separate from what one preset can reproduce.

## Look up the recording

Search the web for this reference unless the user limits research to provided material. Try the song
and album titles with the player's, producer's or engineer's name and terms such as `recording session`,
`isolated track`, `multitrack breakdown`, `interview`, `signal chain` or the specific instrument.
Try period publications and the artist's language when useful.

1. Open the underlying sources. Start with session credits, first-person interviews, studio notes and
   demonstrations by people who made the record. Use manuals to explain what equipment can do. Check
   that a gear claim actually concerns the target part and date. A later rig tour may explain a live variant.
2. Cross-check disputed or decisive details. Count reposts of one interview as a single source.
   Keep plausible alternatives when accounts disagree. Treat preset sites, forums and gear
   lists as leads. Cite direct links beside claims, with timestamps for relevant video or audio passages.
3. If usable reference audio is available, compare exposed passages and the part in context. Record the
   version, interval and whether it is a stem or full mix. Measure only what the material supports.
   A whole mix's spectrum cannot establish a guitar's EQ. Keep private audio local unless sharing is authorized.
4. Separate **documented facts**, **observations from audio actually examined**, and **design choices**.
   If sources are scarce or playback is unavailable, say so. Offer a provisional recipe based on the
   available evidence. Never invent a listening pass, studio setting, numerical match or citation.

## Turn evidence into a playable tone

Rank the two or three audible traits whose loss would make the part hard to recognize. For each, connect
the evidence to a playing instruction or a specific control, then say how to check the result.

- Listen for register, voicing, pick or key attack, muting, note overlap, dynamics, pitch movement and decay.
  Use [mc-harmony](../mc-harmony/SKILL.md) if the chord voicing supplies the color.
- Use [mc-sound-design](../mc-sound-design/SKILL.md) for the voice, layers, envelope and brightness.
  Then consider compression, breakup, EQ, modulation, repeats, room and stereo spread. Preserve the dry
  attack when adding width. Distinguish a doubled performance from a chorus effect.
- Check [Roadie's song list](../../../crates/rh-session/data/songs.json) and
  [factory sounds](../../../crates/rh-dsp/presets). Treat existing mappings as starting points.
  Choose a base by instrument and playing response. Translate documented gear into its audible function
  using [Roadie's pedalboard](../../../docs/guide/song-tones.md). Explain any approximation.

## Deliver and verify

For research or settings alone, return the scoped profile, citations, recommended controls and a short
playing tip. For emulation, follow [Build and compare a tone](references/render.md) to produce an importable
sound and preview. Keep artifacts outside the checkout unless the user requests a repository change.
When targeting another device or DAW, translate the same evidence to that target's actual controls.

Compare at matched loudness with a short original phrase. Test the defining traits in isolation and
in context when possible. Adjust the largest mismatch first. Report the closest result, one remaining
limitation and the most useful knob or gesture to try next. If a render cannot run, give exact manual
settings and mark them untested. See the [worked studio example](references/studio-example.md).
