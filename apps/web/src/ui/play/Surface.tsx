import type { ReactNode } from 'react';
import { Button, Chooser, IconButton, Stepper } from '../controls';
import { Chord } from '../frame/Chord';
import { GuitarState } from '../frame/GuitarState';
import { TYPING_HINT } from '../frame/shortcuts';
import { keysOctave, surface, typing, useIsNeck } from '../frame/state';
import { surfaceExpanded } from '../mobile/state';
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
 * The instrument along the bottom: neck or keys. On desktop it shows guitar status and the chord; on phones
 * it adds an Expand/Compact toggle so players can browse sounds or maximize the touch fretboard/keyboard.
 */
export function Surface({ children }: { children?: ReactNode }) {
  useIsNeck();
  const shown = surface.use();
  const typed = typing.use();
  const octave = keysOctave.use();
  const isPhone = useIsPhone();
  const expanded = surfaceExpanded.use();
  const hasOptions = shown === 'keys' || typed;
  return (
    <section className="surface" aria-label="Play here">
      <div className="surface-bar" data-options={(!isPhone && hasOptions) || undefined}>
        <Chooser label="Instrument to touch" size={isPhone ? 'dense' : 'normal'} options={SURFACES} value={shown} onChange={surface.set} />
        {!isPhone && (typed ? <p className="typing-hint">{TYPING_HINT}</p> : <GuitarState inFull={shown === 'neck'} />)}
        <Chord withNotes={!isPhone} />
        {isPhone ? (
          <div className="surface-mobile-end">
            {shown === 'keys' && (
              <Stepper label="Octave" value={octave} min={1} max={6} format={(n) => `C${n}`} onChange={keysOctave.set} />
            )}
            <IconButton
              className="surface-expand"
              icon={expanded ? 'down' : 'up'}
              label={expanded ? 'Compact instrument' : 'Expand instrument'}
              title={expanded ? 'Show sounds and sliders' : 'Expand instrument'}
              aria-pressed={expanded}
              onClick={() => surfaceExpanded.set(!expanded)}
            />
          </div>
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
