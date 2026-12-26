---
name: mc-sound-design
description: >-
  Design a playable sound or layer for an arrangement. Choose register, oscillator or sample,
  amplitude and filter envelopes, brightness and movement. Diagnose weak bass on small speakers,
  buried attacks, harsh leads and pads that mask the melody. Includes Roadie patch examples.
---

# Sound design for an arrangement

Start with the part the player needs to hear. For a specific song, artist or record,
use [sonic-profile](../sonic-profile/SKILL.md) to establish the evidence first. See the
[recipe index](reference.md) for concrete starting points and synthesis techniques.

## Answer four questions

| Decision | What to establish | First control to try |
|---|---|---|
| What excites the sound? | Pitched vibration, noise, impact or a blend | Voice, sample, waveform, noise mix |
| Where does it sit? | Lowest and highest sounding notes, melody, bass or inner voice | Register, layer transpose, octave |
| How does it move through time? | Attack, decay, held level and tail after release | Amplitude envelope, velocity response |
| How bright is it? | Harmonics at the attack and during the sustain | Source spectrum, cutoff, filter envelope |

Write one sentence from those answers. For example, a rounded bass needs to speak below the
guitar, start distinctly on each eighth note, and leave room for the next kick. Play the actual
line early. A sound tuned on middle C may lose definition two octaves lower.

## Establish a baseline

1. For a new synth voice, listen to a single oscillator at a safe level with effects and
   modulation down. Open the low-pass filter, reduce resonance, and use a short clean attack
   and release. For an acoustic instrument, choose a recording or model with the right attack.
2. When modifying a Roadie sound, keep a copy or record the project revision. Inspect the
   current patch, bypass list, register and layers. Use the closest playable preset as a baseline.
3. Compare a quiet pick, a hard pick, repeated notes and a held chord. Change one cause at a
   time while auditioning. Submit related changes together when controlling a live track.
4. Set the octave before adjusting the EQ. Check the sounding pitch when a bass preset already
   transposes the input. Keep the foundation centred when widening upper layers.

## Design the onset, body and release

- The beginning often identifies an instrument. Listen for pick noise, a hammer, breath or
  bow friction before changing sustained brightness. Preserve that transient when trimming samples.
- A short, quiet, fast layer can give definition to a swelling pad. Reduce its sustain and
  decide whether its pitch should double the body or sit an octave higher. Check for clipping
  at full velocity and a hollow sound in mono.
- A pluck decays toward a low sustain. A held organ needs a steady level. A string swell needs
  time between the note start and its peak. Set the release against the next chord change.
- Test staccato and legato separately. Mono glide can connect a lead line but cuts off the
  lower notes of a chord. Check note overlap and the player's picking pattern.
- Separate amplitude movement from brightness movement. To soften a bright attack while retaining
  the body, shorten the filter sweep or lower its peak. Cutting all treble may dull the sustain.

## Choose a source and shape the spectrum

A saw supplies a dense harmonic series. A square emphasizes odd partials, a variable pulse changes
their balance, a triangle has weaker upper partials, and a sine carries only the fundamental.
Noise adds breath or impact. A filter can remove partials already present. To add new ones try a
richer source, gentle saturation, oscillator sync, FM or a second layer where available.

| Filter | Use | Listen for |
|---|---|---|
| Low-pass | Tame a saw, round a bass or soften a pad | Loss of articulation below the useful cutoff |
| High-pass | Leave the bass line space under a pad | Loss of the lowest intended chord tone |
| Band-pass | Make a narrow lead, phone effect or focused attack | A whistle when resonance is high |
| Notch | Carve a narrow conflict or create motion with a sweep | A hollow centre |
| Comb | Create pitched peaks with short delays | Pitch-dependent cancellation in mono |

More resonance emphasizes the cutoff. Check it quietly across the whole keyboard. Keyboard
tracking raises cutoff as the line climbs. A positive envelope can brighten an onset and settle
back. A negative envelope can start closed and open later. Use an LFO for repeated movement and
an envelope for movement triggered by a note. Keep vibrato out of a sharp attack when appropriate.

## Keep bass audible on small speakers

A low sine can disappear when a speaker attenuates the fundamental. The ear can infer a missing
fundamental from related upper harmonics. For a low A at 55 Hz, check the contribution around
110, 165 and 220 Hz. An octave alone may just sound higher.

- Blend a quieter harmonically rich layer, or apply a little drive to the midrange. Leave the
  deepest layer stable. Avoid widening or heavily detuning the sub.
- Compare at matched level in mono, then on a small speaker when one is available. A high-pass
  listening test is a useful proxy. State which checks were performed.
- If the line still vanishes, check the octave and note duration against the kick before
  boosting the low end. Deliberate sub-only playback is a valid choice for a full-range system.

## Apply and verify in Roadie

Use [the patch schema](../../../crates/rh-model/src/patch.rs) and [the sound guide](../../../docs/develop/add-a-sound.md).
Each patch has one or two layers. Check the actual voice fields before suggesting controls.
Roadie's assistant format uses Tone, Drive, Motion, Space, Echo and Sustain on a 0–100 scale.
The saved file uses the engine's units. Let Roadie perform the conversion.

For a server project use `read_track`, then `edit_track` with the latest revision. For a
connected native session use `get_studio` and `change_sound`. A small starting change is
`{"macros":{"tone":42,"echo":8},"shape":{"width":30}}`. A bypassed effect may need enabling.
Use `preview_project` for the mix, then solo the track to isolate a problem. Keep the player
in control of live playback and saving.

Deliver the musical purpose, the settings actually changed, a short playing instruction and
the listening test. For an arrangement specification put the instrument in `roster[].instrument`,
the audible description in `roster[].timbre` and the matching parameters in `roster[].synth_params`.
Describe material and movement for text-only tools. Include units for a programmable synth.
