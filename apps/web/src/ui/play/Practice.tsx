import { useEffect, useMemo, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from 'react';
import { Icon, isKeyboardUser } from '../controls';
import type { PianoKey } from './keyShape';
import { Keys } from './Keys';
import { lessonOn, type Learning } from './Learn';
import { firstFor, keyMarks, nearestMark, neckMarks, towards, type Mark } from './lessonMarks';
import { Neck, neckFrom } from './Neck';
import { ENOUGH_FRETS, stringY, type NeckShape } from './neckShape';
import { WAYS } from './useMark';

const idOf = ({ string, fret }: Mark) => `${string}-${fret}`;
const NONE: readonly Mark[] = [];

/** The lesson on the instrument itself: its marks lie where the neck or the keys have the notes, and all of it can be played. */
export function Practice({ learning }: { learning: Learning }) {
  const { lesson, isChord, fingering, withDegrees, example, chart, fingers, isAsHeard, setShort } = learning;
  const isOnKeys = lessonOn.use() === 'keys';
  const from = neckFrom.use();
  const [neck, setNeck] = useState<NeckShape | null>(null);
  const [keys, setKeys] = useState<readonly PianoKey[]>([]);
  const marks = useMemo(() => {
    if (!lesson) return NONE;
    if (isOnKeys) return keyMarks(lesson, keys, !isChord && withDegrees);
    return neck && (fingering || !isChord) ? neckMarks(lesson, fingering, neck, withDegrees) : NONE;
  }, [lesson, isOnKeys, keys, neck, fingering, isChord, withDegrees]);
  const begin = useMemo(() => (fingering ? (count: number) => firstFor(fingering, count) : from), [fingering, from]);
  const marked = useMemo(() => new Set(marks.map(({ key }) => key)), [marks]);

  /** The one that the Tab key reaches. */
  const [at, setAt] = useState('');
  const current = marks.find((mark) => idOf(mark) === at) ?? marks[0];
  const onKeyDown = (event: KeyboardEvent) => {
    const way = WAYS[event.key];
    if (!way || !current || !isKeyboardUser()) return;
    event.preventDefault();
    chart.current?.querySelector<HTMLElement>(`[data-mark="${idOf(towards(marks, current, ...way))}"]`)?.focus();
  };
  useEffect(() => () => fingers.current.clear(), [fingers]);
  const lift = (event: PointerEvent) => fingers.current.delete(event.pointerId);

  const size = isOnKeys ? 30 : Math.min(38, Math.max(22, (neck?.spacing ?? 0) * 0.8));
  return (
    <div
      ref={chart}
      className="practice"
      role="group"
      aria-label={isOnKeys ? 'Practice keys' : 'Practice fretboard'}
      style={{ '--mark': `${size}px` } as CSSProperties}
      onKeyDown={onKeyDown}
      onPointerDownCapture={(event) => fingers.current.add(event.pointerId)}
      onPointerDown={(event) => {
        // A mark is played like the place that it lies on.
        const instrument = event.currentTarget.querySelector('canvas');
        if (event.target === instrument) return;
        event.stopPropagation();
        instrument?.dispatchEvent(new window.PointerEvent('pointerdown', event.nativeEvent));
      }}
      onPointerUp={lift}
      onPointerCancel={lift}
      onLostPointerCapture={lift}
    >
      {isOnKeys ? <Keys onPlaced={setKeys} lesson={{ marked, isAsHeard }} /> : (
        <Neck
          from={begin}
          onPlaced={(shape) => {
            setNeck(shape);
            setShort(shape.wires.length <= ENOUGH_FRETS);
          }}
          lesson={{
            marked, isAsHeard,
            aim: (x, y) => {
              const mark = nearestMark(marks, x, y, neck?.spacing ?? 0);
              return mark ? [mark.x, mark.y] : [x, y];
            },
          }}
        />
      )}
      {marks.map((mark) => (
        <button
          key={idOf(mark)}
          type="button"
          data-mark={idOf(mark)}
          data-key={mark.key}
          data-root={mark.isRoot || undefined}
          tabIndex={mark === current ? 0 : -1}
          aria-label={mark.name}
          style={{ left: mark.x, top: mark.y, '--wire': mark.string ? `var(--string-${mark.string})` : 'var(--choice)' } as CSSProperties}
          onFocus={() => setAt(idOf(mark))}
          onClick={(event) => event.detail === 0 && example.play([mark.key], false)}
        >
          <b>{mark.label}</b>
        </button>
      ))}
      {!isOnKeys && neck && fingering?.frets.map((fret, i) => fret === null && (
        <span key={i} className="muted" aria-hidden="true" style={{ left: neck.wires[0], top: stringY(neck, i + 1), '--wire': `var(--string-${i + 1})` } as CSSProperties}>
          <Icon name="close" />
        </span>
      ))}
    </div>
  );
}
