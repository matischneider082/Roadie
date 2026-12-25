import { describe, expect, it } from 'vitest';
import type { EngineCmd, Note, Region } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { eachHeard } from '../src/ui/arrange/heard';
import { coreModule } from './support/core';

const BAR = 3840;
const decoder = new TextDecoder();

/** Small and repeatable, so that a failure can be looked at. */
function random(seed: number) {
  let state = seed;
  return (below: number) => (state = (state * 48271) % 2147483647) % below;
}

function region(seed: number, change: Partial<Region>): Region {
  const next = random(seed);
  const contentLen = change.contentLen ?? BAR;
  const notes: Note[] = Array.from({ length: 24 }, (_, i) => ({
    id: 100 + i,
    start: next(contentLen),
    len: 1 + next(2500),
    key: 30 + next(70),
    vel: 1 + next(127),
    string: next(7),
    bends: [],
    expr: [],
  }));
  notes.sort((a, b) => a.start - b.start || a.key - b.key || a.id - b.id);
  const quantize = { grid: 0, strength: 0.85, swing: 0 };
  return { id: 50, start: 0, len: contentLen, contentLen, name: 'x', muted: false, quantize, transpose: 0, notes, ...change };
}

/** Start, end and key of every note, as the core sends them to the engine. */
function fromCore(r: Region): string[] {
  const session = new SessionCore(coreModule);
  const project = structuredClone(session.view.project);
  project.tracks[0]!.regions = [r];
  project.nextId = 1000;
  session.dispatch({ type: 'loadProject', json: JSON.stringify(project) });
  const commands = JSON.parse(decoder.decode(session.fullSync()!)) as EngineCmd[];
  const load = commands.find((c) => c.type === 'load')!;
  const open = new Map<number, { start: number; key: number }>();
  const notes: string[] = [];
  for (const { tick, ev } of load.project.tracks[0]!.events) {
    if (ev.type === 'on') open.set(ev.note, { start: tick, key: ev.key });
    if (ev.type === 'off') notes.push(`${open.get(ev.note)!.start}-${tick} ${open.get(ev.note)!.key}`);
  }
  return notes.sort();
}

function drawn(r: Region, from = -1e9, to = 1e9): string[] {
  const notes: string[] = [];
  eachHeard(r, from, to, ({ start, end, key }) => notes.push(`${start}-${end} ${key}`));
  return notes.sort();
}

describe('what is drawn is what is heard', () => {
  const cases: [string, Partial<Region>][] = [
    ['as played', {}],
    ['shortened', { len: 2100 }],
    ['looped, cut in the middle of a repeat', { start: BAR, len: 3 * BAR + 700 }],
    ['transposed', { transpose: -7 }],
    ['tidied to eighths', { quantize: { grid: 480, strength: 1, swing: 0 } }],
    ['tidied a little, with swing', { quantize: { grid: 240, strength: 0.6, swing: 0.7 } }],
    ['tidied loop off the grid', { start: 777, contentLen: 3001, len: 9500, quantize: { grid: 320, strength: 0.85, swing: 0 } }],
  ];
  it.each(cases)('%s', (_, change) => {
    for (let seed = 1; seed <= 12; seed++) {
      const r = region(seed, change);
      expect(drawn(r)).toEqual(fromCore(r));
    }
  });

  it('a window shows exactly the notes that sound in it', () => {
    for (const [, change] of cases) {
      const r = region(5, change);
      for (const [from, to] of [[0, 500], [1000, 1010], [4000, 7000], [9000, 9001]] as const) {
        const expected = drawn(r).filter((text) => {
          const [start, end] = text.split(' ')[0]!.split('-').map(Number) as [number, number];
          return end > from && start < to;
        });
        expect(drawn(r, from, to)).toEqual(expected);
      }
    }
  });
});
