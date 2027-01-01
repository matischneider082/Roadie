import { describe, expect, it } from 'vitest';
import { faderGain, gainDb } from '../src/core/music';
import type { Note, Region } from '../src/core/model';
import { bendLine, hitNote, louder, moveNotes, resizeNotes, transposeNotes } from '../src/ui/editor/noteEdits';
import { namesBeside } from '../src/ui/editor/drawEditor';
import { drumRows, pianoRows } from '../src/ui/editor/rows';
import { dbPosition, FLOOR_DB, MeterLevel, SCALE } from '../src/ui/controls/level';
import { transposeText } from '../src/ui/arrange/ActionBar';

const note = (id: number, start: number, key: number, change: Partial<Note> = {}): Note => ({
  id, start, len: 480, key, vel: 80, string: 0, bends: [], expr: [], ...change,
});
const region = { contentLen: 3840, transpose: 0 } as Region;

describe('note edits', () => {
  it('a chord stops as a whole at the edges', () => {
    const chord = [note(1, 100, 60), note(2, 200, 64)];
    expect(moveNotes(chord, -500, 0, region, pianoRows).map((n) => n.start)).toEqual([0, 100]);
    expect(moveNotes(chord, 9000, 0, region, pianoRows).map((n) => n.start)).toEqual([3739, 3839]);
    expect(moveNotes(chord, 0, -100, region, pianoRows).map((n) => n.key)).toEqual([123, 127]);
    expect(moveNotes(chord, 0, 1, region, pianoRows).map((n) => n.key)).toEqual([59, 63]);
  });
  it('on drums, a row further is the next drum', () => {
    const rows = drumRows([36, 38, 57]);
    expect(rows.name(0)).toBe('Crash 2');
    expect(rows.name(rows.count - 1)).toBe('Kick');
    const [moved] = moveNotes([note(1, 0, 36)], 0, -1, region, rows);
    expect(rows.name(rows.rowOf(moved!.key))).toBe('Rim');
  });
  it('lengths and loudness stay possible', () => {
    expect(resizeNotes([note(1, 0, 60)], -5000)[0]!.len).toBe(30);
    expect(louder([note(1, 0, 60, { vel: 120 }), note(2, 0, 61, { vel: 3 })], 20).map((n) => n.vel)).toEqual([127, 23]);
  });
  it('refuses an octave that would change the chord', () => {
    expect(transposeNotes([note(1, 0, 60), note(2, 0, 120)], 12)).toBeNull();
    expect(transposeNotes([note(1, 0, 60)], 12)![0]!.key).toBe(72);
  });
});

describe('the names beside the keys', () => {
  const names = (rowH: number, named: number[]) =>
    [...namesBeside({ rows: pianoRows, rowH, named: new Set(named.map(pianoRows.rowOf)) }, pianoRows.rowOf(60), pianoRows.rowOf(48))]
      .sort((a, b) => a - b)
      .map(pianoRows.name);
  it('are those of all white keys, or of C, E and A where the rows are too low', () => {
    expect(names(22, [])).toEqual(['C4', 'B3', 'A3', 'G3', 'F3', 'E3', 'D3', 'C3']);
    expect(names(8, [])).toEqual(['C4', 'A3', 'E3', 'C3']);
  });
  it('include what is chosen at any height, and never touch each other', () => {
    // F is too close to E at 8 px, and a black key has a name as soon as somebody needs it.
    expect(names(8, [53])).toEqual(['C4', 'A3', 'F3', 'C3']);
    expect(names(22, [54])).toContain('F#3');
    expect(names(8, [53, 54, 55])).toEqual(['C4', 'A3', 'G3', 'F3', 'C3']);
  });
});

describe('bend line', () => {
  it('rests before the first point and holds after the last', () => {
    const line = bendLine([{ at: 100, value: 0 }, { at: 200, value: 2 }], 500);
    expect(line).toEqual([
      { at: 0, value: 0 }, { at: 100, value: 0 }, { at: 100, value: 0 }, { at: 200, value: 2 }, { at: 500, value: 2 },
    ]);
  });
  it('is cut where the note ends', () => {
    expect(bendLine([{ at: 0, value: 0 }, { at: 400, value: 4 }], 100).at(-1)).toEqual({ at: 100, value: 1 });
    expect(bendLine([{ at: 400, value: 4 }], 100)).toEqual([{ at: 0, value: 0 }, { at: 100, value: 0 }]);
    expect(bendLine([], 100)).toEqual([]);
  });
});

it('small notes are easier to hit than they look, and the handle sticks out', () => {
  const box = { x: 100, y: 100, w: 20, h: 12 };
  expect(hitNote(box, 92, 106, 12, 0)).toEqual({ edge: 'body', miss: 8 });
  expect(hitNote(box, 110, 90, 12, 0)).toMatchObject({ edge: 'body' });
  expect(hitNote(box, 60, 106, 12, 0)).toBeNull();
  expect(hitNote(box, 145, 106, 12, 34)).toMatchObject({ edge: 'right' });
});

describe('levels', () => {
  it('the marks of the scale are where the fader has that gain', () => {
    for (const db of [...SCALE, 3, 6]) expect(gainDb(faderGain(dbPosition(db)))).toBeCloseTo(db, 6);
    expect(dbPosition(-Infinity)).toBe(0);
  });
  it('jump up, fall slowly and hold the peak for a moment', () => {
    const level = new MeterLevel();
    level.update(1, 0.016);
    expect(level.db).toBe(0);
    for (let i = 0; i < 30; i++) level.update(0, 1 / 60);
    expect(level.db).toBeLessThan(-10);
    expect(level.db).toBeGreaterThan(-16);
    expect(level.peak).toBe(0);
    for (let i = 0; i < 400; i++) level.update(0, 1 / 60);
    expect(level.peak).toBe(FLOOR_DB);
    expect(level.update(0, 1 / 60)).toBe(false);
  });
});

it('says how far a region is transposed', () => {
  expect([0, 1, -5, 12, -24].map(transposeText)).toEqual(['As played', '1 semitone up', '5 semitones down', '1 octave up', '2 octaves down']);
});
