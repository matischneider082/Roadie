/** Where strings and frets lie on the drawn neck. String 1, the high e, is at the top, as in tablature. */

export interface NeckShape {
  width: number;
  /** The upper edge of the board, a little above the high e. Over it is a band for the names of touched notes. */
  top: number;
  /** Of the board. Below it stand the numbers of the frets. */
  height: number;
  /** The first fret and the last whose wire can be seen. The strings run on beyond it, off the edge. */
  first: number;
  frets: number;
  /** x of the nut, or of the wire before the first fret, and of the wire of every fret. */
  wires: readonly number[];
  /** Distance between two strings. */
  spacing: number;
}

export interface NeckPlace {
  /** x of the nut; left of it is the open string. */
  nut: number;
  /** Room above the board, and below it. */
  band: number;
  below: number;
  /** The fret to begin with: a number on a neck that is too short to show enough of them, or on any neck what this says for so many. */
  from?: number | ((frets: number) => number);
}

/** The board reaches this far beyond the outer strings, as a share of the distance of two strings. */
const RIM = 0.42;
/** Narrower frets are hard to hit. */
const NARROWEST_FRET = 46;
const MOST_FRETS = 17;
const FEWEST_FRETS = 5;
/** With fewer in sight the neck can be moved. */
export const ENOUGH_FRETS = 9;
/** So much of one more fret shows at the edge, that the neck plainly goes on. */
const GOES_ON = 0.6;

/** Share of the string to the left of a fret, as on a real neck. */
const reach = (fret: number) => 1 - 2 ** (-fret / 12);

export function neckShape(width: number, canvasHeight: number, { nut, band, below, from = 1 }: NeckPlace): NeckShape {
  const room = Math.max(1, width - nut);
  const at = (fret: number, frets: number) => nut + (reach(fret) / reach(frets + GOES_ON)) * room;
  let count = MOST_FRETS;
  while (count > FEWEST_FRETS && at(count, count) - at(count - 1, count) < NARROWEST_FRET) count--;
  const first = typeof from === 'function' ? from(count) : count < ENOUGH_FRETS ? from : 1;
  // Every fret is as much narrower than the one before it, so these stand in the same places wherever one looks.
  const wires = Array.from({ length: count + 1 }, (_, fret) => at(fret, count));
  const height = Math.max(1, canvasHeight - band - below);
  return { width, top: band, height, first, frets: first + count - 1, wires, spacing: height / (5 + 2 * RIM) };
}

export const stringY = (shape: NeckShape, string: number): number => shape.top + (string - 1 + RIM) * shape.spacing;

/** The wire at the far end of a fret. */
export const wireOf = (shape: NeckShape, fret: number): number => shape.wires[fret - shape.first + 1] ?? 0;

export const isInSight = ({ first, frets }: NeckShape, fret: number): boolean => fret <= 0 || (fret >= first && fret <= frets);

/** Where a finger or a disc goes: between the wires, or on the nut for the open string. */
export function fretX(shape: NeckShape, fret: number): number {
  // A hair to the left of it, which is where the open string is touched.
  if (fret <= 0) return shape.wires[0]! - 0.5;
  const at = Math.min(shape.frets, Math.max(shape.first, fret));
  return (wireOf(shape, at - 1) + wireOf(shape, at)) / 2;
}

export function fretAt(shape: NeckShape, x: number): number {
  const right = shape.wires.findIndex((wire) => x < wire);
  return right === -1 ? shape.frets : right === 0 ? 0 : right + shape.first - 1;
}

export function stringAt(shape: NeckShape, y: number): number {
  return Math.min(6, Math.max(1, Math.round((y - shape.top) / shape.spacing - RIM) + 1));
}
