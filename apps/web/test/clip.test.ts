import { describe, expect, it } from 'vitest';
import { clipSize } from '../src/core/clip';

describe('The size of a clip', () => {
  it('is that of the instrument, flat or upright', () => {
    expect(clipSize(1640, 820, 800)).toEqual([800, 400]);
    expect(clipSize(1122, 1560, 480)).toEqual([346, 480]);
    expect(clipSize(500, 500, 480)).toEqual([480, 480]);
  });

  it('is even, as some videos have to be, and never a mere stripe', () => {
    for (const [width, height] of [[1537, 241], [373, 519], [2000, 80], [80, 2000]] as const) {
      for (const most of [480, 800]) {
        const size = clipSize(width, height, most);
        expect(size.every((side) => side % 2 === 0 && side >= 96 && side <= most)).toBe(true);
      }
    }
  });
});
