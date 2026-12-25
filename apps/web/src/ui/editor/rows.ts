/** The rows of the note editor: every key of a piano, or one row for each drum. Row 0 is at the top. */
import { keyName } from '../../core/music';

export interface Rows {
  readonly drums: boolean;
  readonly count: number;
  /** The key a row plays. Rows outside the range give the nearest one. */
  keyAt(row: number): number;
  /** The row a key is drawn in. */
  rowOf(key: number): number;
  name(row: number): string;
  /** A black key of a piano. */
  black(row: number): boolean;
}

const BLACK = new Set([1, 3, 6, 8, 10]);
const clampRow = (row: number, count: number) => Math.max(0, Math.min(count - 1, Math.floor(row)));

export const pianoRows: Rows = {
  drums: false,
  count: 128,
  keyAt: (row) => 127 - clampRow(row, 128),
  rowOf: (key) => 127 - key,
  name: (row) => keyName(127 - row),
  black: (row) => BLACK.has((127 - row) % 12),
};

/** Top to bottom as a drummer sees it: cymbals above, kick at the foot. General MIDI keys. */
const DRUMS: readonly [number, string][] = [
  [49, 'Crash'],
  [51, 'Ride'],
  [46, 'Open hat'],
  [42, 'Hat'],
  [44, 'Pedal hat'],
  [54, 'Tambourine'],
  [70, 'Shaker'],
  [48, 'High tom'],
  [45, 'Mid tom'],
  [41, 'Low tom'],
  [39, 'Clap'],
  [38, 'Snare'],
  [37, 'Rim'],
  [36, 'Kick'],
];
const MORE_DRUMS: Record<number, string> = {
  35: 'Kick 2',
  40: 'Snare 2',
  43: 'Low tom 2',
  47: 'Mid tom 2',
  50: 'High tom 2',
  52: 'China',
  53: 'Bell',
  55: 'Splash',
  56: 'Cowbell',
  57: 'Crash 2',
  59: 'Ride 2',
  60: 'High bongo',
  61: 'Low bongo',
  62: 'Mute conga',
  63: 'High conga',
  64: 'Low conga',
};

/** The usual drums, plus a row at the top for every other key that is used. */
export function drumRows(used: Iterable<number>): Rows {
  const known = new Set(DRUMS.map(([key]) => key));
  const extra = [...new Set(used)].filter((key) => !known.has(key)).sort((a, b) => b - a);
  const list: [number, string][] = [...extra.map((key): [number, string] => [key, MORE_DRUMS[key] ?? `Drum ${keyName(key)}`]), ...DRUMS];
  const rowByKey = new Map(list.map(([key], row) => [key, row]));
  return {
    drums: true,
    count: list.length,
    keyAt: (row) => list[clampRow(row, list.length)]![0],
    rowOf: (key) => rowByKey.get(key) ?? list.length - 1,
    name: (row) => list[row]?.[1] ?? '',
    black: () => false,
  };
}
