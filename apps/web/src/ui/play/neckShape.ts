/** Where strings and frets lie on the drawn neck. String 1, the high e, is at the top, as in tablature. */

export interface NeckShape {
  width: number;
  /** The upper edge of the board, a little above the high e. Over it is a band for the names of touched notes. */
  top: number;
  /** Of the board. Below it stand the numbers of the frets. */
  height: number;
  /** The last one whose wire can be seen. The strings run on beyond it, off the edge. */
  frets: number;
  /** x of the nut and of every fret wire; the nut is number 0. */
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
}

/** The board reaches this far beyond the outer strings, as a share of the distance of two strings. */
const RIM = 0.42;
/** Narrower frets are hard to hit. */
const NARROWEST_FRET = 46;
const MOST_FRETS = 17;
const FEWEST_FRETS = 5;
/** So much of one more fret shows at the edge, that the neck plainly goes on. */
const GOES_ON = 0.6;

/** Share of the string to the left of a fret, as on a real neck. */
const reach = (fret: number) => 1 - 2 ** (-fret / 12);

export function neckShape(width: number, canvasHeight: number, { nut, band, below }: NeckPlace): NeckShape {
  const room = Math.max(1, width - nut);
  const at = (fret: number, frets: number) => nut + (reach(fret) / reach(frets + GOES_ON)) * room;
  let frets = MOST_FRETS;
  while (frets > FEWEST_FRETS && at(frets, frets) - at(frets - 1, frets) < NARROWEST_FRET) frets--;
  const wires = Array.from({ length: frets + 1 }, (_, fret) => at(fret, frets));
  const height = Math.max(1, canvasHeight - band - below);
  return { width, top: band, height, frets, wires, spacing: height / (5 + 2 * RIM) };
}

export const stringY = (shape: NeckShape, string: number): number => shape.top + (string - 1 + RIM) * shape.spacing;

/** Where a finger or a disc goes: between the wires, or on the nut for the open string. */
export function fretX(shape: NeckShape, fret: number): number {
  // A hair to the left of it, which is where the open string is touched.
  if (fret <= 0) return shape.wires[0]! - 0.5;
  const at = Math.min(fret, shape.frets);
  return (shape.wires[at - 1]! + shape.wires[at]!) / 2;
}

export function fretAt(shape: NeckShape, x: number): number {
  const right = shape.wires.findIndex((wire) => x < wire);
  return right === -1 ? shape.frets : right;
}

export function stringAt(shape: NeckShape, y: number): number {
  return Math.min(6, Math.max(1, Math.round((y - shape.top) / shape.spacing - RIM) + 1));
}
