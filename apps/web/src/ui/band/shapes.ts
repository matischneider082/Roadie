/**
 * The outlines of the band: bodies that are guitar picks or a round blob, and hair that follows their edge. Only
 * geometry, on a field of 120 x 144 with the middle at 60; Figure.tsx gives it colour.
 */
type Point = readonly [x: number, y: number];

/**
 * Half the width of a body at each height, from the top down. The picks keep the proportions of real ones, and all
 * are as tall as each other, so that nobody looks bigger.
 */
const HALVES = {
  pick: [[15, 0], [16.4, 17], [20.5, 33], [29, 44], [41, 49.5], [55, 49.5], [71, 44], [87, 35.5], [102, 26], [115, 16.5], [125, 8.5], [131, 0]],
  sharp: [[15, 0], [16.4, 15], [20.5, 29], [29, 39], [41, 44.5], [55, 44], [71, 38], [87, 29], [102, 19.5], [116, 10], [127, 3.6], [133, 0]],
  wide: [[16, 0], [17.2, 21], [21.5, 40], [30, 52], [41, 57], [54, 56], [70, 49], [86, 39], [101, 28], [114, 17.5], [123, 9], [129, 0]],
  blob: [[15, 0], [16.6, 15], [22, 30], [31, 42], [43, 50], [58, 54], [74, 54.5], [89, 51], [102, 42.5], [112, 29.5], [117.5, 15], [119, 0]],
} as const satisfies Record<string, readonly (readonly [y: number, half: number])[]>;
export type Cut = keyof typeof HALVES;

/** All the way round, from the top down the right side and up the left one. */
function edgeOf(cut: Cut): Point[] {
  const right = HALVES[cut].map(([y, half]): Point => [60 + half, y]);
  const left = HALVES[cut].slice(1, -1).reverse().map(([y, half]): Point => [60 - half, y]);
  return [...right, ...left];
}

/** Moves every point outwards by what `by` says for it, or inwards when that is negative. */
function grown(points: readonly Point[], by: (point: Point) => number): Point[] {
  return points.map((point, i) => {
    const [ax, ay] = points.at(i - 1)!;
    const [bx, by_] = points[(i + 1) % points.length]!;
    const length = Math.hypot(bx - ax, by_ - ay);
    const out = by(point) / length;
    return [point[0] + (by_ - ay) * out, point[1] - (bx - ax) * out];
  });
}

const at = ([x, y]: Point): string => `${x.toFixed(1)} ${y.toFixed(1)}`;

/** One smooth curve through four neighbours, from the second to the third. */
const curve = (a: Point, b: Point, c: Point, d: Point): string =>
  `C${at([b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6])} ${at([c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6])} ${at(c)}`;

/** A smooth line through all points that ends where it began. */
function closed(points: readonly Point[]): string {
  const n = points.length;
  return `M${at(points[0]!)}${points.map((b, i) => curve(points.at(i - 1)!, b, points[(i + 1) % n]!, points[(i + 2) % n]!)).join('')}z`;
}

/** A smooth line through all points, left open. */
function open(points: readonly Point[]): string {
  const last = points.length - 1;
  const parts = points.slice(0, -1).map((b, i) => curve(points[Math.max(i - 1, 0)]!, b, points[i + 1]!, points[Math.min(i + 2, last)]!));
  return `M${at(points[0]!)}${parts.join('')}`;
}

/** The body, and the same a little smaller for the light along its edge. */
export const bodyOf = (cut: Cut) => ({ outline: closed(edgeOf(cut)), rim: closed(grown(edgeOf(cut), () => -1.1)) });

/**
 * Hair that lies on the head: over the top it is the edge of the body, a little outside it, down to the height `to`;
 * below it is `hairline`, from its right end back to its left one.
 */
function lying(cut: Cut, to: number, hairline: (right: Point, left: Point) => string): string {
  const outside = grown(edgeOf(cut), ([, y]) => 2.2 * Math.max(-0.2, Math.min(1, (to - y) / 13 - 0.2)));
  const above = outside.filter(([, y]) => y <= to + 0.1);
  const left = above.filter(([x]) => x < 60).sort((a, b) => b[1] - a[1]);
  const right = above.filter(([x]) => x > 60).sort((a, b) => a[1] - b[1]);
  const over = [...left, ...above.filter(([x]) => x === 60), ...right];
  return `${open(over)}${hairline(over.at(-1)!, over[0]!)}z`;
}
const across = (right: Point, left: Point) => `Q60 ${(right[1] - 15).toFixed(1)} ${at(left)}`;

/** What a part of the hair is painted with: its colour, that colour in the shade, a light band, or only its line. */
export interface HairPart {
  d: string;
  paint?: 'shade' | 'ribbon' | 'line';
}
interface HairShape {
  label: string;
  behind?: readonly HairPart[];
  front?: (cut: Cut) => readonly HairPart[];
}

const BRIM = 'M13 22q47-11 94 0 4 1 4 5v3q0 5-5 4-46-10-92 0-5 1-5-4v-3q0-4 4-5z';

/** Hair and hats, each one flat shape. `behind` is seen past the body, `front` lies on it. */
export const HAIR = {
  none: { label: 'None' },
  quiff: {
    label: 'Quiff',
    front: (cut) => [
      { d: lying(cut, 36, (r, l) => `Q${at([r[0] - 14, 24])} ${at([r[0] - 26, 23])}H${(l[0] + 24).toFixed(1)}Q${at([l[0] + 10, 24])} ${at(l)}`) },
      { d: 'M25 27C25 7 45 6 60 2 74-2 84-8 93-6 101-3 102 12 94 27z' },
    ],
  },
  fringe: {
    label: 'Fringe',
    front: (cut) => [{ d: lying(cut, 44, (r, l) => `Q${at([r[0] - 10, 24])} ${at([r[0] - 24, 23])}Q58 42 ${at(l)}`) }],
  },
  mohawk: { label: 'Mohawk', behind: [{ d: 'M36 26C37 8 50-8 80-13 73-6 74-1 83 2 77 6 77 11 84 15 81 19 81 22 82 26z' }] },
  curls: {
    label: 'Curls',
    behind: [{ d: 'M12 44A10 10 0 0 1 13 25 11 11 0 0 1 25 9 13 13 0 0 1 47 0 14 14 0 0 1 73 0 13 13 0 0 1 95 9 11 11 0 0 1 107 25 10 10 0 0 1 108 44z' }],
    front: (cut) => [{ d: lying(cut, 36, across) }],
  },
  long: {
    label: 'Long',
    behind: [{ d: 'M60 5C24 5 7 22 7 50V88C7 99 22 101 26 90L42 40H78L94 90C98 101 113 99 113 88V50C113 22 96 5 60 5z' }],
    front: (cut) => [{ d: lying(cut, 42, (r, l) => `Q${at([r[0] - 20, 32])} 60 18Q${at([l[0] + 20, 32])} ${at(l)}`) }],
  },
  beanie: { label: 'Beanie', front: () => [{ d: 'M17 28C17-14 103-14 103 28z' }, { d: BRIM }, { d: BRIM, paint: 'shade' }] },
  hat: {
    label: 'Hat',
    front: () => [
      { d: 'M32 22L36-3q24-6 48 0l4 25z' },
      { d: 'M33 13h54l1 8H32z', paint: 'ribbon' },
      { d: 'M10 24q50-9 100 0-4 6-10 6H20q-6 0-10-6z' },
    ],
  },
  phones: {
    label: 'Headphones',
    behind: [{ d: 'M12 50C8-12 112-12 108 50', paint: 'line' }],
    front: () => [{ d: 'M11 40a7 7 0 0 1 7 7v16a7 7 0 0 1-14 0V47a7 7 0 0 1 7-7z' }, { d: 'M109 40a7 7 0 0 1 7 7v16a7 7 0 0 1-14 0V47a7 7 0 0 1 7-7z' }],
  },
} satisfies Record<string, HairShape>;
export type Hair = keyof typeof HAIR;
export const hairOf = (hair: Hair): HairShape => HAIR[hair];

export const MOUSTACHE = 'M60 71c-6-3-16-1-19 6-1 4-6 5-9 2 2 9 16 9 21 1 2-3 5-4 7-4s5 1 7 4c5 8 19 8 21-1-3 3-8 2-9-2-3-7-13-9-19-6z';
