import { useEffect, useState, type ReactNode } from 'react';
import { useJam } from '../../core/react';
import { Button, Chooser, isKeyboardUser, Stepper } from '../controls';
import { Chord } from '../frame/Chord';
import { TYPING_HINT } from '../frame/shortcuts';
import { folded, keysOctave, surface, typing, useIsNeck } from '../frame/state';
import { useIsPhone } from '../mobile/viewport';
import { Clip } from './Clip';
import { Fold } from './Fold';
import { InstrumentState } from './InstrumentState';
import { Keys } from './Keys';
import { lessonOn } from './Learn';
import { Neck, neckFrom } from './Neck';
import { ENOUGH_FRETS } from './neckShape';
import { useSilence } from './NoTrack';
import { hasLetters } from './typedKeys';

/** Playable bottom surfaces available in Play view. */
const SURFACES = [
  { value: 'neck', label: 'Neck' },
  { value: 'keys', label: 'Keys' },
  { value: 'learn', label: 'Learn' },
] as const;
/** Where there is no room for lessons. */
const TO_TOUCH = SURFACES.filter(({ value }) => value !== 'learn');

interface SurfaceProps {
  /** The instrument with the marks of a lesson on it, in place of the bare one. */
  children?: ReactNode;
  hasLessons?: boolean;
  /** For playing a song: without anything that leads away from it. */
  focused?: boolean;
  /** Whether the line says if the player's own instrument is there. The pocket of a guest has a lamp of its own for that. */
  hasState?: boolean;
}

/**
 * The instrument along the bottom: neck or keys. Whether the player's own instrument is there stands over it, with the
 * chord, and at the end what else there is to set. On a phone it takes all the height its pedal has.
 */
export function Surface({ children, hasLessons = true, focused = false, hasState }: SurfaceProps) {
  useIsNeck();
  const chosen = surface.use();
  const shown = chosen === 'learn' && !hasLessons ? 'neck' : chosen;
  const typed = typing.use();
  const octave = keysOctave.use();
  const from = neckFrom.use();
  const [isShort, setShort] = useState(false);
  const isPhone = useIsPhone();
  const jam = useJam();
  useEffect(() => {
    if (chosen === 'learn') return;
    // The arrow keys pass the keys on the way from the neck to a lesson.
    const timer = setTimeout(() => lessonOn.set(chosen), isKeyboardUser() ? 1000 : 0);
    return () => clearTimeout(timer);
  }, [chosen]);
  const isOnKeys = lessonOn.use() === 'keys';
  const isWhole = !focused;
  const silence = useSilence();
  const isSilent = isWhole && silence !== null;
  const canType = hasLetters.use() && !isPhone && !focused;
  const closed = folded.use() === 'instrument' && isWhole && !isPhone;
  return (
    <section className="surface" data-folded={closed || undefined} data-pocket={isPhone && jam && isWhole ? shown : undefined} aria-label="Play here">
      <div className="surface-bar">
        <div className="surface-tools">
          <Chooser label="Instrument to touch" size={isPhone ? 'dense' : 'normal'} options={hasLessons ? SURFACES : TO_TOUCH} value={shown} onChange={(next) => {
            // A lesson has its words where the sounds are.
            if (closed || (next === 'learn' && folded.get() === 'sounds')) folded.set('none');
            surface.set(next);
          }} />
          {!isPhone && isWhole && <Fold panel="instrument" />}
        </div>
        {(hasState ?? !(isPhone && jam)) && <InstrumentState shown={shown} />}
        <div className="surface-end">
          <Chord withNotes={!isPhone} />
          <div className="surface-controls">
            {canType && (typed || (shown !== 'learn' && !isSilent)) && (
              <Button variant="switch" on={typed} className="type-to-play" title={TYPING_HINT} onClick={() => typing.set(!typed)}>
                Type to play
              </Button>
            )}
            {(shown === 'keys' || (typed && canType && !(shown === 'learn' && isOnKeys))) && (
              <Stepper label="Octave" value={octave} min={1} max={6} format={(n) => `C${n}`} onChange={keysOctave.set} />
            )}
            {isShort && shown === 'neck' && isWhole && (
              <Stepper label="Position" value={from} min={1} max={13} step={4} format={(n) => `Fret ${n}`} onChange={neckFrom.set} />
            )}
            {isWhole && !(isPhone && shown === 'learn') && <Clip closed={closed} />}
          </div>
        </div>
      </div>
      {isSilent && !closed && shown !== 'learn' && (isPhone && silence.help ? (
        // The pocket of a guest has no other place for it.
        <p className="no-sound-help">{silence.why} {silence.help}</p>
      ) : <p className="no-sound">{silence.why}</p>)}
      {closed ? null : children ?? (shown === 'keys' ? <Keys hasTips={isWhole} isSilent={isSilent} /> : shown === 'neck' ? (
        <Neck
          from={isWhole ? from : 1}
          onPlaced={({ wires }) => setShort(wires.length <= ENOUGH_FRETS)}
          hasTips={isWhole}
          isSilent={isSilent}
        />
      ) : null)}
    </section>
  );
}
