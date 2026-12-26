import type { ReactNode } from 'react';
import { Button, Chooser, Stepper } from '../controls';
import { Chord } from '../frame/Chord';
import { GuitarState } from '../frame/GuitarState';
import { TYPING_HINT } from '../frame/shortcuts';
import { keysOctave, surface, typing, useIsNeck } from '../frame/state';
import { useIsPhone } from '../mobile/viewport';
import { Keys } from './Keys';
import { Neck } from './Neck';

/** Playable bottom surfaces available in Play view. */
const SURFACES = [
  { value: 'neck', label: 'Neck' },
  { value: 'keys', label: 'Keys' },
  { value: 'learn', label: 'Learn' },
] as const;

/**
 * The instrument along the bottom: neck or keys. The guitar's status and the chord stand over it. On a phone
 * the status is in the Controls sheet, and the instrument takes all the height its pedal has.
 */
export function Surface({ children }: { children?: ReactNode }) {
  useIsNeck();
  const shown = surface.use();
  const typed = typing.use();
  const octave = keysOctave.use();
  const isPhone = useIsPhone();
  const hasOptions = shown === 'keys' || typed;
  return (
    <section className="surface" aria-label="Play here">
      <div className="surface-bar" data-options={(!isPhone && hasOptions) || undefined}>
        <Chooser label="Instrument to touch" size={isPhone ? 'dense' : 'normal'} options={SURFACES} value={shown} onChange={surface.set} />
        {!isPhone && (typed ? <p className="typing-hint">{TYPING_HINT}</p> : <GuitarState inFull={shown === 'neck'} />)}
        <Chord withNotes={!isPhone} />
        {isPhone ? (
          shown === 'keys' && (
            <Stepper label="Octave" value={octave} min={1} max={6} format={(n) => `C${n}`} onChange={keysOctave.set} />
          )
        ) : (
          hasOptions && (
            <div className="surface-options">
              <Button variant="switch" on={typed} title={TYPING_HINT} onClick={() => typing.set(!typed)}>
                Type to play
              </Button>
              <Stepper label="Octave" value={octave} min={1} max={6} format={(n) => `C${n}`} onChange={keysOctave.set} />
            </div>
          )
        )}
      </div>
      {children ?? (shown === 'keys' ? <Keys /> : shown === 'neck' ? <Neck /> : null)}
    </section>
  );
}
