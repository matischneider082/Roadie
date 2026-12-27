import { describe, expect, it } from 'vitest';
import type { Patch } from '../src/core/model';
import { inParts } from '../src/core/studioCopy';

describe('a studio copy', () => {
  it('goes back in parts of at most 100 sounds, and an empty one in none', () => {
    const sounds = Array.from({ length: 230 }, (_, i) => ({ id: `my-${i}` }) as Patch);
    const parts = inParts(sounds);
    expect(parts.map(({ length }) => length)).toEqual([100, 100, 30]);
    expect(parts.flat()).toEqual(sounds);
    expect(inParts([])).toEqual([]);
  });
});
