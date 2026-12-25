import type { ReactNode } from 'react';
import { Button, Chooser, Stepper } from '../controls';
import { Chord } from '../frame/Chord';
import { GuitarState } from '../frame/GuitarState';
import { TYPING_HINT } from '../frame/shortcuts';
import { keysOctave, surface, typing, useIsNeck } from '../frame/state';
import { Keys } from './Keys';
import { Neck } from './Neck';

const SURFACES = [
  { value: 'neck', label: 'Neck' },
  { value: 'keys', label: 'Keys' },
  { value: 'learn', label: 'Learn' },
] as const;

/**
 * The instrument along the bottom: neck or keys. On the line above it, where a guitarist looks, stand the guitar's state,
 * or what helps, and the chord being played.
 */
export function Surface({ children }: { children?: ReactNode }) {
  useIsNeck();
  const shown = surface.use();
  const typed = typing.use();
  const octave = keysOctave.use();
  const hasOptions = shown === 'keys' || typed;
  return (
    <section className="surface" aria-label="Play here">
      <div className="surface-bar" data-options={hasOptions || undefined}>
        <Chooser label="Instrument to touch" options={SURFACES} value={shown} onChange={surface.set} />
        {typed ? <p className="typing-hint">{TYPING_HINT}</p> : <GuitarState inFull={shown === 'neck'} />}
        <Chord withNotes />
        {hasOptions && (
          <div className="surface-options">
            <Button variant="switch" on={typed} title={TYPING_HINT} onClick={() => typing.set(!typed)}>
              Type to play
            </Button>
            <Stepper label="Octave" value={octave} min={1} max={6} format={(n) => `C${n}`} onChange={keysOctave.set} />
          </div>
        )}
      </div>
      {children ?? (shown === 'keys' ? <Keys /> : shown === 'neck' ? <Neck /> : null)}
    </section>
  );
}
