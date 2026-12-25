/** The small parts that can be checked by themselves. */
import { describe, expect, test } from 'vitest';
import { fileName } from '../src/core/download';
import { barBeat, faderGain, keyName, PPQ } from '../src/core/music';
import { Playhead } from '../src/core/playhead';
import { memoizeSelector, shallowEqual } from '../src/core/select';
import { emptyStatus } from '../src/core/status';

describe('playhead', () => {
  const status = { ...emptyStatus(), state: 'playing' as const };
  const cycle = { on: true, start: 0, end: 4 * PPQ };
  const off = { ...cycle, on: false };
  const perSecond = 2 * PPQ;

  test('glides although snapshots arrive unevenly', () => {
    const playhead = new Playhead();
    let last = 0;
    for (let frame = 1; frame < 300; frame++) {
      const now = frame / 60;
      // Up to 10 ms late, on every third frame twice as rarely.
      const late = (frame % 5) / 500;
      if (frame % 3) playhead.update((now - late) * perSecond, now);
      const tick = playhead.read(status, 120, off, now);
      if (frame > 60) {
        expect(tick - last).toBeGreaterThan(perSecond / 60 / 2);
        expect(tick - last).toBeLessThan((perSecond / 60) * 1.5);
        expect(Math.abs(tick - now * perSecond)).toBeLessThan(PPQ / 32);
      }
      last = tick;
    }
  });

  test('follows a jump at once and never leaves the cycle', () => {
    const playhead = new Playhead();
    playhead.update(100, 0);
    playhead.read(status, 120, cycle, 0);
    playhead.update(3 * PPQ, 0.1);
    expect(playhead.read(status, 120, cycle, 0.1)).toBe(3 * PPQ);
    playhead.update(cycle.end - 5, 0.2);
    playhead.read(status, 120, cycle, 0.2);
    expect(playhead.read(status, 120, cycle, 0.216)).toBeLessThan(100);
  });
});

test('a selector returns the same object until something in it changes', () => {
  type State = { a: number; list: string[]; other: number };
  const select = (s: State) => ({ a: s.a, list: s.list });
  const pick = memoizeSelector<State, { a: number; list: string[] }>(() => ({ select, isEqual: shallowEqual }));
  const first: State = { a: 1, list: ['x'], other: 1 };
  const picked = pick(first);
  expect(pick({ ...first, other: 2 })).toBe(picked);
  expect(pick({ ...first, a: 2 })).not.toBe(picked);
  expect(shallowEqual([1, 2], { 0: 1, 1: 2 })).toBe(false);
  expect(shallowEqual({ a: undefined }, { b: undefined })).toBe(false);
});

test('music for display', () => {
  expect(barBeat(0, { num: 4, den: 4 })).toEqual({ bar: 1, beat: 1 });
  expect(barBeat(PPQ * 6, { num: 4, den: 4 })).toEqual({ bar: 2, beat: 3 });
  expect(barBeat(PPQ * 3, { num: 6, den: 8 })).toEqual({ bar: 2, beat: 1 });
  expect([40, 60, 61, 0].map(keyName)).toEqual(['E2', 'C4', 'C#4', 'C-1']);
  expect([0, 0.8, 1].map(faderGain).map((gain) => +gain.toFixed(3))).toEqual([0, 1, 1.995]);
});

test('file names Windows accepts', () => {
  expect(fileName('What? "Now"...', 'mid')).toBe('What Now.mid');
  expect(fileName(' // ', 'wav')).toBe('Untitled.wav');
});
