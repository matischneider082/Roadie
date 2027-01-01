import { useCallback, useMemo, useRef, useSyncExternalStore } from 'react';
import { useFrame, useStudio, useView } from '../../core/react';
import { useCanvas, useReducedMotion } from '../controls';
import { NeckPainter } from '../play/neckPainter';
import { Chord } from './Chord';
import { GuitarState } from './GuitarState';
import { typing, useIsNeck } from './state';

/** The nut stands this far inside the canvas, so that the finger on an open string is whole. */
const NUT = 8;
const RIM = 6;
const NO_FINGERS = [null, null, null, null, null, null, null] as const;

/** A lower window needs all of its height for the tracks: 600 px are left for the view, as in the desktop app. */
const roomy = globalThis.matchMedia?.('(min-height: 796px)');

/**
 * What the guitar plays, for the foot of a view that has no neck: the guitar's state, the chord, and the neck itself, 72 px
 * high in all. The strings begin at `--side`, where a timeline does. While it is there the frame leaves the chord and the
 * guitar's state to it, so put in one at most, and take it away when the view needs the room. In a low window there is none.
 */
export function NeckStrip() {
  const watch = useCallback((changed: () => void) => {
    roomy?.addEventListener('change', changed);
    return () => roomy?.removeEventListener('change', changed);
  }, []);
  return useSyncExternalStore(watch, () => roomy?.matches ?? true) ? <Strip /> : null;
}

function Strip() {
  useIsNeck();
  const studio = useStudio();
  const isCalm = useReducedMotion();
  const input = useView((view) => view.input);
  const setup = useRef(input);
  setup.current = input;
  const painter = useMemo(() => new NeckPainter(), []);
  const { ref, size } = useCanvas(() => {
    painter.place(size.current.width, size.current.height, { nut: NUT, band: RIM, below: RIM });
  });
  useFrame((status, _, now) => {
    if (!ref.current) return;
    const { tuning, transpose } = setup.current;
    // What is typed is reported as it sounds, and what a controller plays as if there were no capo.
    const placeOf = (key: number) => studio.placeOnNeck(typing.get() ? key - transpose : key);
    const neck = { tuning, transpose, fingers: NO_FINGERS, placeOf };
    painter.frame(ref.current.getContext('2d')!, status, neck, now, isCalm);
  });
  return (
    <section className="neck-strip" aria-label="What you play">
      <div>
        <GuitarState />
        <Chord />
      </div>
      <canvas ref={ref} aria-hidden="true" />
    </section>
  );
}
