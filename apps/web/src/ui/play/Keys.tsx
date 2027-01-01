import { useEffect, useMemo, useRef, useState, type PointerEvent } from 'react';
import { keyName } from '../../core/music';
import { useFrame, useStudio } from '../../core/react';
import { heldKeys } from '../../core/status';
import { palette, stringColor, useCanvas } from '../controls';
import { keysOctave } from '../frame/state';
import { drawKeys } from './drawKeys';
import type { Due } from './drawNeck';
import { keysTips } from './gestures';
import { KeysTouch, pianoKeys, type PianoKey } from './keyShape';
import { BAND, soundOf, type Marked } from './Neck';
import { useTypedLetters } from './typedKeys';
import { ENTER, useMark } from './useMark';

/** How far down a key Enter strikes it, below the black ones. */
const STRUCK = 0.7;

interface KeysProps {
  /** As for the neck. */
  onPlaced?: (keys: readonly PianoKey[]) => void;
  hasTips?: boolean;
  isSilent?: boolean;
  due?: () => readonly Due[];
  lesson?: Marked;
}

/** A piano keyboard. Touching nearer to the front edge plays louder. */
export function Keys({ onPlaced, hasTips = false, isSilent = false, due, lesson }: KeysProps) {
  const studio = useStudio();
  const octave = keysOctave.use();
  const isLesson = !!lesson;
  const touch = useMemo(() => new KeysTouch(soundOf(studio, isLesson)), [studio, isLesson]);
  useEffect(() => () => touch.allUp(), [touch]);

  const keys = useRef<PianoKey[]>([]);
  const drawn = useRef('');
  const lowest = (octave + 1) * 12;
  const lay = () => {
    keys.current = pianoKeys(size.current.width, size.current.height, BAND, lowest);
    drawn.current = '';
    onPlaced?.(keys.current);
  };
  const { ref, size } = useCanvas(lay);
  useEffect(lay, [octave]);

  const typed = useTypedLetters();
  const letters = isLesson ? null : typed;
  /** In half steps from the lowest key, so that it stays in sight when the octave changes. */
  const [steps, setSteps] = useState(0);
  const marked = lowest + steps;
  const mark = useMark({
    move: (across, down) => setSteps(Math.min(keys.current.length - 1, Math.max(0, steps + across - 12 * down))),
    play: () => {
      const key = keys.current.find((one) => one.key === marked);
      if (key) touch.down(ENTER, key.x + key.width / 2, key.y + key.height * STRUCK, keys.current);
    },
    stop: () => touch.up(ENTER),
  });

  useFrame((status) => {
    if (!ref.current) return;
    const lit = new Map(heldKeys(status).map((key) => [key, palette.ivory as string]));
    status.strings.forEach((live, i) => live.on && lit.set(live.key, stringColor(i + 1)));
    const touched = new Set(touch.held.values());
    for (const key of touched) lit.set(key, palette.ivory);
    const more = { letters, marked: mark.isOn ? marked : null, tip: hasTips && !isSilent ? keysTips.now() : undefined, due: due?.() };
    const picture = [[...lit].join(), [...touched].join(), letters && [...letters.byKey].join(), more.marked, more.tip, JSON.stringify(more.due)].join('/');
    if (picture === drawn.current) return;
    drawn.current = picture;
    drawKeys(ref.current.getContext('2d')!, { keys: keys.current, ...size.current, lit, touched, ...more });
  });

  const at = (event: PointerEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return [event.clientX - box.left, event.clientY - box.top, keys.current] as const;
  };
  return (
    <>
      <canvas
        ref={ref}
        className="neck"
        inert={isSilent}
        {...(isLesson ? { 'aria-hidden': true } : {
          role: 'application', 'aria-label': 'Piano keys. Touch them to play, or use the arrow keys and Enter.', ...mark.listeners,
        })}
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          touch.down(event.pointerId, ...at(event));
          if (hasTips) keysTips.count();
        }}
        onPointerMove={(event) => touch.move(event.pointerId, ...at(event))}
        onLostPointerCapture={(event) => touch.up(event.pointerId)}
        // The browser took the finger to move the page with it. Of one that rests nothing more is heard.
        onPointerCancel={(event) => touch.up(event.pointerId)}
      />
      {!isLesson && <p className="place-news" role="status">{mark.isOn && keyName(marked)}</p>}
    </>
  );
}
