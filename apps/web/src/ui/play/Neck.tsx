import { useEffect, useMemo, useRef, useState, type PointerEvent } from 'react';
import { keyName } from '../../core/music';
import { useFrame, useStudio, useView } from '../../core/react';
import { PREVIEW_TOUCH } from '../../core/session';
import { lengthOf, useCanvas, useReducedMotion } from '../controls';
import { typing } from '../frame/state';
import { createStore } from '../store';
import type { Due } from './drawNeck';
import { neckTips } from './gestures';
import { NeckPainter } from './neckPainter';
import { fretX, stringY, type NeckPlace, type NeckShape } from './neckShape';
import { NeckTouch, type TouchSound } from './neckTouch';
import { useTypedLetters } from './typedKeys';
import { ENTER, useMark } from './useMark';

/** Room above the strings for the names of touched notes. */
export const BAND = 26;
/** The fret at which a neck begins that is too short to show enough of them. */
export const neckFrom = createStore(1);

/** What lies over an instrument in a lesson. Then it is heard as an example is: nothing of it is written to a take. */
export interface Marked {
  /** The keys that have a mark, which lights up by itself. */
  marked: ReadonlySet<number>;
  /** Whether the keys are now reported as they sound. A controller's are as it played them, without the capo. */
  isAsHeard: () => boolean;
}

interface NeckProps {
  from?: NeckPlace['from'];
  /** Told how it lies whenever that has changed. */
  onPlaced?: (shape: NeckShape) => void;
  /** Whether to tell what else a finger can do. */
  hasTips?: boolean;
  /** Whether there is nothing that would sound. Then a finger does not make the strings swing either. */
  isSilent?: boolean;
  /** What a song asks for next, at every refresh of the screen. */
  due?: () => readonly Due[];
  /** `aim` says where a finger was meant to come down. */
  lesson?: Marked & { aim: (x: number, y: number) => readonly [x: number, y: number] };
}

const FIRST_LESSON_ID = PREVIEW_TOUCH + 0x30_0000;

/** Where fingers are heard. */
export function soundOf(studio: ReturnType<typeof useStudio>, isLesson: boolean): TouchSound {
  const first = isLesson ? FIRST_LESSON_ID : 0;
  return {
    on: (id, key, vel, string) => studio.touchOn(first + id, key, vel, string),
    bend: (id, semis) => studio.touchBend(first + id, semis),
    off: (id) => studio.touchOff(first + id),
  };
}

/** A playable fretboard that shows what the guitar and the fingers do. */
export function Neck({ from = 1, onPlaced, hasTips = false, isSilent = false, due, lesson }: NeckProps) {
  const studio = useStudio();
  const isCalm = useReducedMotion();
  const input = useView((view) => view.input);
  const setup = useRef(input);
  setup.current = input;

  // The capo moves the drawn neck like the real one.
  const keyAt = (string: number, fret: number) => setup.current.tuning[string - 1]! + fret + setup.current.transpose;
  const isLesson = !!lesson;
  const touch = useMemo(() => new NeckTouch(soundOf(studio, isLesson), keyAt), [studio, isLesson]);
  useEffect(() => () => touch.allUp(), [touch]);

  const painter = useMemo(() => new NeckPainter(), []);
  const place = () => {
    const element = ref.current;
    if (!element) return;
    const at = { nut: lengthOf(element, '--nut'), band: BAND, below: lengthOf(element, '--numbers'), from };
    painter.place(size.current.width, size.current.height, at, lengthOf(element, '--edge') + 2);
    onPlaced?.(painter.shape!);
  };
  const { ref, size } = useCanvas(place);
  useEffect(() => {
    touch.allUp();
    place();
  }, [from]);

  // Where a player would look for a key that no string made: in the middle of what can be seen.
  const placeOf = (key: number) =>
    studio.placeOnNeck(key, painter.shape && painter.shape.first > 1 ? painter.shape.first + 2 : undefined);
  /** The same for a key that sounds now. */
  const placeOfSounding = (key: number) => {
    const { transpose } = setup.current;
    const played = typing.get() || lesson?.isAsHeard() ? key - transpose : key;
    return lesson?.marked.has(played + transpose) ? null : placeOf(played);
  };
  const letters = useTypedLetters();
  const typed = useMemo(() => letters && !isLesson ? {
    ...letters,
    places: [...letters.byKey].flatMap(([key, letter]) => {
      const at = placeOf(key - input.transpose);
      return at ? [{ ...at, letter }] : [];
    }),
  } : null, [letters, input, from, isLesson]);

  const [marked, setMarked] = useState({ string: 6, fret: 0 });
  const mark = useMark({
    move: (across, down) => {
      const { first, frets } = painter.shape!;
      // The open strings lie beside the first fret in sight, wherever that is.
      const next = marked.fret + across;
      const fret = across > 0 && next < first ? first : across < 0 && next < first ? 0 : Math.min(frets, next);
      setMarked({ string: Math.min(6, Math.max(1, marked.string + down)), fret });
    },
    play: () => {
      const shape = painter.shape!;
      touch.down(ENTER, fretX(shape, marked.fret), stringY(shape, marked.string), performance.now(), shape);
    },
    stop: () => touch.up(ENTER),
  });

  useFrame((status, _, now) => {
    if (!ref.current) return;
    const { tuning, transpose } = setup.current;
    const more = { typed, marked: mark.isOn ? marked : null, tip: hasTips && !isSilent ? neckTips.now() : undefined, hasAllNumbers: isLesson, due: due?.() };
    const playing = { tuning, transpose, fingers: touch.voices, placeOf: placeOfSounding };
    painter.frame(ref.current.getContext('2d')!, status, playing, now, isCalm, more);
  });

  /** How far from where it was meant to be each finger came down. */
  const missed = useRef(new Map<number, readonly [number, number]>());
  const at = (event: PointerEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const [across, down] = missed.current.get(event.pointerId) ?? [0, 0];
    return [event.clientX - box.left - across, event.clientY - box.top - down, event.timeStamp, painter.shape!] as const;
  };
  const stringName = keyName(input.tuning[marked.string - 1] ?? 0).replace(/-?\d+$/, '');
  return (
    <>
      <canvas
        ref={ref}
        className="neck"
        inert={isSilent}
        {...(isLesson ? { 'aria-hidden': true } : {
          role: 'application', 'aria-label': 'Guitar neck. Touch it to play, or use the arrow keys and Enter.', ...mark.listeners,
        })}
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          missed.current.delete(event.pointerId);
          if (lesson) {
            const [x, y] = at(event);
            const [meantX, meantY] = lesson.aim(x, y);
            missed.current.set(event.pointerId, [x - meantX, y - meantY]);
          }
          touch.down(event.pointerId, ...at(event));
          if (hasTips) neckTips.count();
        }}
        onPointerMove={(event) => touch.move(event.pointerId, ...at(event))}
        onLostPointerCapture={(event) => touch.up(event.pointerId)}
        // The browser took the finger to move the page with it. Of one that rests nothing more is heard.
        onPointerCancel={(event) => touch.up(event.pointerId)}
      />
      {!isLesson && (
        <p className="place-news" role="status">
          {mark.isOn && `${marked.fret ? `Fret ${marked.fret}` : 'Open'}, ${stringName} string, ${keyName(keyAt(marked.string, marked.fret))}`}
        </p>
      )}
    </>
  );
}
