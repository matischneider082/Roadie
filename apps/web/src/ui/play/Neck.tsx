import { useEffect, useMemo, useRef, type PointerEvent } from 'react';
import { useFrame, useStudio, useView } from '../../core/react';
import { lengthOf, useCanvas, useReducedMotion } from '../controls';
import { NeckPainter } from './neckPainter';
import { NeckTouch } from './neckTouch';

/** Room above the strings for the names of touched notes. */
export const BAND = 26;

/** A playable fretboard that shows what the guitar and the fingers do. */
export function Neck() {
  const studio = useStudio();
  const isCalm = useReducedMotion();
  const input = useView((view) => view.input);
  const setup = useRef(input);
  setup.current = input;

  const touch = useMemo(() => {
    // The capo moves the drawn neck like the real one.
    const keyAt = (string: number, fret: number) => setup.current.tuning[string - 1]! + fret + setup.current.transpose;
    const sound = { on: studio.touchOn.bind(studio), bend: studio.touchBend.bind(studio), off: studio.touchOff.bind(studio) };
    return new NeckTouch(sound, keyAt);
  }, [studio]);
  useEffect(() => () => touch.allUp(), [touch]);

  const painter = useMemo(() => new NeckPainter(), []);
  const { ref, size } = useCanvas(() => {
    const element = ref.current;
    if (!element) return;
    const place = { nut: lengthOf(element, '--nut'), band: BAND, below: lengthOf(element, '--numbers') };
    painter.place(size.current.width, size.current.height, place, lengthOf(element, '--edge') + 2);
  });

  useFrame((status, _, now) => {
    if (!ref.current) return;
    const { tuning, transpose } = setup.current;
    const neck = { tuning, transpose, fingers: touch.voices, placeOf: (key: number) => studio.placeOnNeck(key) };
    painter.frame(ref.current.getContext('2d')!, status, neck, now, isCalm);
  });

  const at = (event: PointerEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return [event.clientX - box.left, event.clientY - box.top, event.timeStamp, painter.shape!] as const;
  };
  return (
    <canvas
      ref={ref}
      className="neck"
      role="img"
      aria-label="Guitar neck. Touch it to play."
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        touch.down(event.pointerId, ...at(event));
      }}
      onPointerMove={(event) => touch.move(event.pointerId, ...at(event))}
      onLostPointerCapture={(event) => touch.up(event.pointerId)}
    />
  );
}
