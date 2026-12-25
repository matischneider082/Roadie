import { describe, expect, test } from 'vitest';
import { SessionCore } from '../src/core/session';
import type { Study } from '../src/core/harmony';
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
});
