import { useEffect, useMemo, useRef, type PointerEvent } from 'react';
import { useFrame, useStudio } from '../../core/react';
import { heldKeys } from '../../core/status';
import { palette, stringColor, useCanvas } from '../controls';
import { keysOctave } from '../frame/state';
import { drawKeys } from './drawKeys';
import { KeysTouch, pianoKeys, type PianoKey } from './keyShape';
import { BAND } from './Neck';

/** A piano keyboard. Touching nearer to the front edge plays louder. */
export function Keys() {
  const studio = useStudio();
  const octave = keysOctave.use();
  const touch = useMemo(
    () => new KeysTouch({ on: studio.touchOn.bind(studio), bend: studio.touchBend.bind(studio), off: studio.touchOff.bind(studio) }),
    [studio],
  );
  useEffect(() => () => touch.allUp(), [touch]);

  const keys = useRef<PianoKey[]>([]);
  const drawn = useRef('');
  const lay = () => {
    keys.current = pianoKeys(size.current.width, size.current.height, BAND, (octave + 1) * 12);
    drawn.current = '';
  };
  const { ref, size } = useCanvas(lay);
  useEffect(lay, [octave]);

  useFrame((status) => {
    if (!ref.current) return;
    const lit = new Map(heldKeys(status).map((key) => [key, palette.ivory as string]));
    status.strings.forEach((live, i) => live.on && lit.set(live.key, stringColor(i + 1)));
    const touched = new Set(touch.held.values());
    for (const key of touched) lit.set(key, palette.ivory);
    const picture = [...lit].join() + '/' + [...touched].join();
    if (picture === drawn.current) return;
    drawn.current = picture;
    drawKeys(ref.current.getContext('2d')!, { keys: keys.current, ...size.current, lit, touched });
  });

  const at = (event: PointerEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return [event.clientX - box.left, event.clientY - box.top, keys.current] as const;
  };
  return (
    <canvas
      ref={ref}
      className="neck"
      role="img"
      aria-label="Piano keys. Touch them to play."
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
