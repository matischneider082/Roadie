/** Where the marks of a lesson lie, on the drawn neck or on the keys. Which notes they are, the shared core has said. */
import type { Lesson } from '../../core/harmony';
import { keyName } from '../../core/music';
import type { PianoKey } from './keyShape';
import { ENOUGH_FRETS, fretX, isInSight, stringY, wireOf, type NeckShape } from './neckShape';

export interface Mark {
  /** 1 to 6, or 0 on a key. */
  string: number;
  /** Or the key itself, where there are no frets. */
  fret: number;
  key: number;
  x: number;
  y: number;
  /** A finger that comes down so far beside it still means it. */
  reach: number;
  label: string;
  /** Read aloud. */
  name: string;
  isRoot: boolean;
}

export type Shape = Lesson['shapes'][number];

/** Half of what a finger needs. */
const FINGER = 24;
/** From here on a scale repeats itself. */
const OCTAVE = 12;

/** The fret to begin with on a neck that shows `count` of them: the lowest from which all fingers of the shape are in sight. */
export const firstFor = (shape: Shape, count: number): number =>
  Math.max(1, Math.max(...shape.frets.map((fret) => fret ?? 0)) - count + 1);

/** One finger on each string, or without a shape every note of the scale. */
export function neckMarks(lesson: Lesson, shape: Shape | null, neck: NeckShape, withDegrees: boolean): Mark[] {
  const isLong = neck.wires.length > ENOUGH_FRETS;
  return lesson.open.flatMap((open, i) => {
    const marks: Mark[] = [];
    for (let fret = 0; fret <= neck.frets; fret++) {
      const key = open + fret;
      const tone = lesson.tones.find(({ pitch }) => pitch === key % OCTAVE);
      if (!tone || key > 127 || !isInSight(neck, fret) || (shape ? shape.frets[i] !== fret : isLong && fret > OCTAVE)) continue;
      const finger = shape?.fingers[i];
      const x = fretX(neck, fret);
      marks.push({
        string: i + 1, fret, key, x, y: stringY(neck, i + 1),
        reach: fret ? Math.max(FINGER, wireOf(neck, fret) - x) : FINGER,
        label: finger ? String(finger) : shape ? '0' : withDegrees ? tone.degree : tone.name,
        name: `String ${i + 1}, fret ${fret}, ${tone.name}${finger ? `, finger ${finger}` : withDegrees && !shape ? `, degree ${tone.degree}` : ''}`,
        isRoot: tone.degree === '1',
      });
    }
    return marks;
  });
}

/** Every key in sight that belongs to it. */
export function keyMarks(lesson: Lesson, keys: readonly PianoKey[], withDegrees: boolean): Mark[] {
  return [...keys].sort((a, b) => a.key - b.key).flatMap(({ key, black, x, y, width, height }) => {
    const tone = lesson.tones.find(({ pitch }) => pitch === key % OCTAVE);
    if (!tone) return [];
    const at = keyName(key);
    const name = at.replace(/-?\d+$/, '') === tone.name ? at : `${tone.name} (${at})`;
    return {
      string: 0, fret: key, key, reach: width / 2,
      // Over the names that the keys have at their front edge.
      x: x + width / 2, y: y + height - (black ? 24 : 48),
      label: withDegrees ? tone.degree : tone.name,
      name: `${name}, degree ${tone.degree}`,
      isRoot: tone.degree === '1',
    };
  });
}

/** What a finger means that comes down here: the nearest mark, if there is one within its reach. */
export function nearestMark(marks: readonly Mark[], x: number, y: number, spacing: number): Mark | undefined {
  const high = Math.max(FINGER, spacing * 0.6);
  const away = (mark: Mark) => [Math.abs(x - mark.x) / mark.reach, Math.abs(y - mark.y) / high] as const;
  const near = marks.filter((mark) => Math.max(...away(mark)) <= 1);
  return near.sort((a, b) => Math.hypot(...away(a)) - Math.hypot(...away(b)))[0];
}

/** The next mark in this direction: along the string or on the nearest that has one, and down on the next string that has any. */
export function towards(marks: readonly Mark[], from: Mark, across: number, down: number): Mark {
  const way = (mark: Mark) => {
    const [strings, frets] = [mark.string - from.string, mark.fret - from.fret];
    return across ? [frets * across, Math.abs(strings), Math.abs(frets)] as const : [strings * down, Math.abs(strings), Math.abs(frets)] as const;
  };
  const [next] = marks.filter((mark) => way(mark)[0] > 0).sort((a, b) => way(a)[1] - way(b)[1] || way(a)[2] - way(b)[2]);
  return next ?? from;
}
