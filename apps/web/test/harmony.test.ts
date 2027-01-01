import { describe, expect, test } from 'vitest';
import { SessionCore } from '../src/core/session';
import type { Study } from '../src/core/harmony';
import { pianoKeys } from '../src/ui/play/keyShape';
import { firstFor, keyMarks, nearestMark, neckMarks, towards, type Shape } from '../src/ui/play/lessonMarks';
import { neckShape } from '../src/ui/play/neckShape';
import { coreModule } from './support/core';

const core = new SessionCore(coreModule);
const standard = [64, 59, 55, 50, 45, 40];
const lesson = (change: Partial<Study> = {}, transpose = 0) =>
  core.lesson({ root: 0, kind: 'chord', index: 0, inversion: 0, shape: 0, ...change }, standard, transpose);

describe('the shared chord and scale assistant', () => {
  test('a slash chord sounds the illustrated strings, accounting for the capo', () => {
    const study = lesson({ inversion: 1 }, 2);
    expect(study.title).toBe('C/E');
    expect(study.preview[0]! % 12).toBe(4);
    const keys = study.shapes[0]!.frets.flatMap((f, i) => f === null ? [] : [f + standard[i]! + 2]);
    expect(study.preview).toEqual(keys.sort((a, b) => a - b));
  });

  test('a mode gives its parent, exact spelling, and links back to playable chords', () => {
    const dorian = lesson({ root: 2, kind: 'mode', index: 1 });
    expect(dorian.tip).toContain('C major');
    expect(dorian.tones.map((t) => t.name)).toEqual(['D', 'E', 'F', 'G', 'A', 'B', 'C']);
    expect(dorian.preview).toEqual([50, 52, 53, 55, 57, 59, 60, 62]);
    expect(dorian.links.map((link) => lesson(link.target).title)).toEqual(['Dm', 'Em', 'F', 'G', 'Am', 'Bdim', 'C']);
    expect(lesson(lesson().links[0]!.target).title).toBe('Am');
  });

  test('a chord comes for one hand on the keys as well, whatever the capo does', () => {
    for (const inversion of [0, 1, 2]) for (const capo of [0, 3]) {
      const { hand, tones } = lesson({ inversion }, capo);
      expect(hand.map((key) => key % 12)).toEqual(tones.map((_, i) => tones[(i + inversion) % tones.length]!.pitch));
      expect(hand.at(-1)! - hand[0]!).toBeLessThanOrEqual(12);
    }
  });

  test('a chord to try says why in a few words, and in a sentence', () => {
    const links = lesson().links;
    expect(links).not.toHaveLength(0);
    for (const { why, about } of links) {
      expect(why.length).toBeLessThan(20);
      expect(about).toMatch(/^[A-Z].{15,}\.$/);
    }
  });
});

describe('the marks of a lesson', () => {
  /** The neck on a phone, a tablet and a large screen, in a lesson about this shape. */
  const necks = (shape: Shape) => [[358, 46], [506, 46], [820, 68], [1536, 100]].map(([width, nut]) =>
    neckShape(width!, 230, { nut: nut!, band: 26, below: 22, from: (count) => firstFor(shape, count) }));

  test('has every finger of every shape in sight, however short the neck is', () => {
    let far = 0;
    for (let root = 0; root < 12; root++) for (const index of [0, 1, 2, 8]) for (const inversion of [0, 1]) {
      const study = lesson({ root, index, inversion });
      for (const shape of study.shapes) for (const neck of necks(shape)) {
        const marks = neckMarks(study, shape, neck, false);
        expect(marks.map(({ string, fret }) => [string, fret])).toEqual(shape.frets.flatMap((fret, i) => (fret === null ? [] : [[i + 1, fret]])));
        for (const { x, fret } of marks) expect(x > 0 && x < neck.width && (fret > 0) === x > neck.wires[0]!).toBe(true);
        if (neck.first > 1) far++;
      }
    }
    expect(far).toBeGreaterThan(20);
  });

  test('has a scale up to the octave where the frets fit, and everywhere in sight where one has to move', () => {
    const study = lesson({ kind: 'scale' });
    const long = neckMarks(study, null, neckShape(1536, 230, { nut: 100, band: 26, below: 22 }), false);
    expect(Math.max(...long.map(({ fret }) => fret))).toBe(12);
    const short = neckMarks(study, null, neckShape(358, 230, { nut: 46, band: 26, below: 22, from: 13 }), true);
    expect(new Set(short.map(({ fret }) => fret))).toEqual(new Set([0, 13, 14, 15, 16, 17].filter((fret) => short.some((mark) => mark.fret === fret))));
    expect(short.filter(({ fret }) => fret >= 13).length).toBeGreaterThan(12);
    expect(short.every(({ label, name }) => name.endsWith(`degree ${label}`))).toBe(true);
  });

  test('takes a finger for the nearest mark, and for none that is far away', () => {
    const study = lesson();
    const neck = neckShape(358, 230, { nut: 46, band: 26, below: 22 });
    const marks = neckMarks(study, study.shapes[0]!, neck, false);
    const second = marks.find(({ fret }) => fret === 2)!;
    expect(nearestMark(marks, second.x + 20, second.y - 14, neck.spacing)).toBe(second);
    expect(nearestMark(marks, second.x - 20, second.y + 14, neck.spacing)).toBe(second);
    expect(nearestMark(marks, neck.width - 10, second.y, neck.spacing)).toBeUndefined();
  });

  test('is walked through by the arrow keys', () => {
    const neck = neckShape(1536, 230, { nut: 100, band: 26, below: 22 });
    const at = ({ string, fret }: { string: number; fret: number }) => [string, fret];
    const study = lesson();
    const chord = neckMarks(study, study.shapes[0]!, neck, false);
    // One finger on a string: across means the nearest string that has one further on.
    let mark = chord[0]!;
    expect(at(mark)).toEqual([1, 0]);
    expect(at((mark = towards(chord, mark, 1, 0)))).toEqual([2, 1]);
    expect(at((mark = towards(chord, mark, 0, 1)))).toEqual([3, 0]);
    expect(at((mark = towards(chord, mark, 1, 0)))).toEqual([2, 1]);
    const [lowest] = [...chord].reverse();
    expect(towards(chord, lowest!, 0, 1)).toBe(lowest);
    const scale = neckMarks(lesson({ kind: 'scale' }), null, neck, false);
    const start = scale.find(({ string, fret }) => string === 6 && fret === 3)!;
    expect(at(towards(scale, start, 1, 0))).toEqual([6, 5]);
    expect(at(towards(scale, start, 0, -1))).toEqual([5, 3]);
  });

  test('has every key of a chord by its name, with the black ones', () => {
    const keys = pianoKeys(1536, 230, 26, 36);
    const marks = keyMarks(lesson({ root: 3 }), keys, false);
    expect(marks.slice(0, 4).map(({ key, name, isRoot }) => [key, name, isRoot])).toEqual([
      [39, 'Eb (D#2), degree 1', true], [43, 'G2, degree 3', false], [46, 'Bb (A#2), degree 5', false], [51, 'Eb (D#3), degree 1', true],
    ]);
    for (const { x, y, key } of marks) expect(keys.findLast((k) => x >= k.x && x < k.x + k.width && y >= k.y && y <= k.y + k.height)?.key).toBe(key);
  });
});
