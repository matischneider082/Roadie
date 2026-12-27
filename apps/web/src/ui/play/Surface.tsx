import type { ReactNode } from 'react';
import { Button, Chooser, Stepper } from '../controls';
import { Chord } from '../frame/Chord';
import { GuitarState } from '../frame/GuitarState';
import { TYPING_HINT } from '../frame/shortcuts';
import { folded, keysOctave, surface, typing, useIsNeck } from '../frame/state';
import { useIsPhone } from '../mobile/viewport';
import { Clip } from './Clip';
import { Fold } from './Fold';
import { Keys } from './Keys';
import { Neck } from './Neck';

/** Playable bottom surfaces available in Play view. */
const SURFACES = [
  { value: 'neck', label: 'Neck' },
  { value: 'keys', label: 'Keys' },
  { value: 'learn', label: 'Learn' },
] as const;
/** Where there is no room for lessons. */
const TO_TOUCH = SURFACES.filter(({ value }) => value !== 'learn');

/**
 * The instrument along the bottom: neck or keys. The guitar's status and the chord stand over it. On a phone
 * the status is in the Controls sheet, and the instrument takes all the height its pedal has.
 */
export function Surface({ children, hasLessons = true, focused = false }: { children?: ReactNode; hasLessons?: boolean; focused?: boolean }) {
  useIsNeck();
  const chosen = surface.use();
  const shown = chosen === 'learn' && !hasLessons ? 'neck' : chosen;
  const typed = typing.use();
  const octave = keysOctave.use();
  const isPhone = useIsPhone();
  const closed = folded.use() === 'instrument' && !children && !isPhone && !focused;
  const hasOptions = shown === 'keys' || (typed && !focused);
  return (
    <section className="surface" data-folded={closed || undefined} aria-label="Play here">
      <div className="surface-bar" data-options={(!isPhone && hasOptions) || undefined}>
        <div className="surface-tools">
          <Chooser label="Instrument to touch" size={isPhone ? 'dense' : 'normal'} options={hasLessons ? SURFACES : TO_TOUCH} value={shown} onChange={(next) => {
            if (closed) folded.set('none');
            surface.set(next);
          }} />
          {!isPhone && !children && !focused && <Fold panel="instrument" />}
          {!children && !focused && <Clip closed={closed} />}
        </div>
        {!isPhone && (typed && !focused ? <p className="typing-hint">{TYPING_HINT}</p> : <GuitarState inFull={shown === 'neck'} />)}
        <Chord withNotes={!isPhone} />
        {isPhone || focused ? (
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
      {closed ? null : children ?? (shown === 'keys' ? <Keys /> : shown === 'neck' ? <Neck /> : null)}
    </section>
  );
}
