import { keyName } from '../../core/music';
import { AT_REST, GAUGES, HAND, palette, stringColor } from '../controls';
import { drawOctaveLetters, drawTip } from './drawLetters';
import type { NeckNote } from './neckNotes';
import { fretX, isInSight, stringY, type NeckShape } from './neckShape';
import type { TypedLetters } from './typedKeys';

/** A flat tone a little darker than the enamel: this is what is played. */
const BOARD = 'rgb(8 11 10 / 0.26)';
const INLAYS = [3, 5, 7, 9, 15, 17];
/** Behind a letter, so that the string does not run through it. */
const BEHIND = 10;
/** The most a string swings to either side, and the size of a finger, in distances of two strings. */
const WIDEST = 0.35;
const FINGER = 0.38;

export interface NeckPicture {
  shape: NeckShape;
  tuning: readonly number[];
  notes: readonly NeckNote[];
  /** How far each string swings, by its number, 0 to 1. */
  swing: readonly number[];
  /** x where the letters of the open strings begin. Without it there are no letters nor numbers: the neck is a strip. */
  letters?: number;
  typed?: TypedPlaces | null;
  /** The place that Enter would pluck. */
  marked?: { string: number; fret: number } | null;
  /** Said over the neck while nobody touches it. */
  tip?: string;
  /** The number of every fret, and not only of those with an inlay. */
  hasAllNumbers?: boolean;
  /** What a song asks for next. */
  due?: readonly Due[];
}

/** A note that is still to be played: a ring that fills until its time has come. */
export interface Due {
  key: number;
  /** Where the song shows it on the neck. No string has it when this is 0. */
  string: number;
  fret: number;
  /** From 0, when it comes into sight, to 1, when it is due. */
  near: number;
}

/** The letters of the computer's keyboard, while they play, and where on the neck lies what each of them plays. */
export interface TypedPlaces extends TypedLetters {
  places: readonly { string: number; fret: number; letter: string }[];
}

const pitchName = (key: number) => keyName(key).replace(/-?\d+$/, '');

export function drawNeck(g: CanvasRenderingContext2D, picture: NeckPicture): void {
  const { shape, tuning, notes, swing, letters } = picture;
  const { width, top, height, wires, spacing } = shape;
  const nut = wires[0]!;
  g.clearRect(0, 0, width, g.canvas.height);
  g.fillStyle = BOARD;
  g.fillRect(nut, top, width - nut, height);

  g.fillStyle = palette.hair;
  for (const wire of wires.slice(1)) g.fillRect(crisp(wire), top, 1, height);
  // Further up the neck there is one more wire, not the nut.
  const isNut = shape.first === 1;
  g.fillStyle = isNut ? palette.quiet : palette.hair;
  g.fillRect(isNut ? nut - 1.5 : crisp(nut), top, isNut ? 3 : 1, height);
  drawInlays(g, picture);

  for (let string = 1; string <= 6; string++) {
    const note = notes.find((one) => one.string === string);
    drawString(g, shape, string, note, swing[string] ?? 0);
  }
  if (picture.typed) for (const place of picture.typed.places) drawTypedLetter(g, shape, place);
  for (const one of picture.due ?? []) drawDue(g, shape, one);
  for (const note of notes) drawFinger(g, shape, note, letters !== undefined);
  if (letters === undefined) return;

  g.textBaseline = 'alphabetic';
  g.textAlign = 'left';
  g.font = `500 17px ${HAND}`;
  for (let string = 1; string <= 6; string++) {
    const name = pitchName(tuning[string - 1] ?? 0);
    // Where the disc of the open string reaches it, only the edge of the letter would look out.
    const isOpen = notes.some((note) => note.on === string && note.fret <= 0);
    if (isOpen && letters + g.measureText(name).width > nut - spacing * FINGER) continue;
    g.fillStyle = stringColor(string);
    g.fillText(name, letters, stringY(shape, string) + 6);
  }
  g.textAlign = 'center';
  g.fillStyle = palette.quiet;
  g.font = `500 15px ${HAND}`;
  const numbered = picture.hasAllNumbers ? wires.slice(1).map((_, i) => shape.first + i) : [...INLAYS, 12];
  for (const fret of numbered) {
    if (isInSight(shape, fret)) g.fillText(String(fret), fretX(shape, fret), top + height + Math.min(24, spacing * 0.56));
  }
  if (picture.typed) drawOctaveLetters(g, picture.typed, letters, width - 12, top - 7);
  if (picture.tip && !notes.some((note) => note.touched)) drawTip(g, picture.tip, width / 2, top - 7);
  if (picture.marked) {
    g.strokeStyle = palette.ivory;
    g.lineWidth = 2;
    g.beginPath();
    g.arc(fretX(shape, picture.marked.fret), stringY(shape, picture.marked.string), spacing * FINGER + 4, 0, Math.PI * 2);
    g.stroke();
  }
  g.textAlign = 'center';
  drawTouchedNames(g, shape, notes);
}

const crisp = (x: number): number => Math.round(x * devicePixelRatio) / devicePixelRatio;

function circle(g: CanvasRenderingContext2D, x: number, y: number, radius: number): void {
  g.beginPath();
  g.arc(x, y, radius, 0, Math.PI * 2);
  g.fill();
}

/** Between the strings. One that a finger nearly covers is left out. */
function drawInlays(g: CanvasRenderingContext2D, { shape, notes, letters }: NeckPicture): void {
  const isCovered = (fret: number, above: number) =>
    notes.some((note) => note.fret === fret && (note.on === above || note.on === above + 1));
  g.fillStyle = palette.engraved;
  g.globalAlpha = 0.75;
  const mark = (fret: number, above: number) => {
    if (!isInSight(shape, fret) || isCovered(fret, above)) return;
    circle(g, fretX(shape, fret), stringY(shape, above) + shape.spacing / 2, letters === undefined ? 2 : 3.5);
  };
  for (const fret of INLAYS) mark(fret, 3);
  mark(12, 2);
  mark(12, 4);
  g.globalAlpha = 1;
}

/** How far a bend pushes the string aside: towards the middle of the neck, as a player would. */
function push(shape: NeckShape, note: NeckNote): number {
  const amount = Math.min(shape.spacing * 0.8, Math.abs(note.bend) * shape.spacing * 0.36);
  return note.on <= 3 ? amount : -amount;
}

/** Only the part from the finger to the bridge sounds. It opens into the outline of its swing. */
function drawString(g: CanvasRenderingContext2D, shape: NeckShape, string: number, note: NeckNote | undefined, swing: number): void {
  const { width, wires, spacing } = shape;
  const y = stringY(shape, string);
  const nut = wires[0]!;
  // A strip is too low for strings of their full thickness.
  const thick = GAUGES[string]! * Math.min(1, spacing / 24);
  const line = (x0: number, y0: number, x1: number, y1: number, color: string, weight: number) => {
    g.strokeStyle = color;
    g.lineWidth = weight;
    g.beginPath();
    g.moveTo(x0, y0);
    g.lineTo(x1, y1);
    g.stroke();
  };
  if (!note) return line(nut, y, width, y, AT_REST[string]!, thick);

  const color = stringColor(string);
  const x = note.fret > 0 ? fretX(shape, note.fret) : nut;
  const aside = y + push(shape, note);
  if (x > nut) line(nut, y, x, aside, AT_REST[string]!, thick);
  // The bridge is somewhere beyond the window.
  const bridge = width + (width - x) * 0.25;
  const swell = swing * WIDEST * spacing;
  if (swell > 0.4) {
    const middle = (x + bridge) / 2;
    const level = (aside + y) / 2;
    g.beginPath();
    g.moveTo(x, aside);
    g.quadraticCurveTo(middle, level - swell * 2, bridge, y);
    g.quadraticCurveTo(middle, level + swell * 2, x, aside);
    g.globalAlpha = 0.13;
    g.fillStyle = color;
    g.fill();
    g.globalAlpha = 0.5;
    g.strokeStyle = color;
    g.lineWidth = 1;
    g.stroke();
    g.globalAlpha = 1;
  }
  line(x, aside, bridge, y, color, thick + 0.6);
}

function drawTypedLetter(g: CanvasRenderingContext2D, shape: NeckShape, { string, fret, letter }: TypedPlaces['places'][number]): void {
  if (!isInSight(shape, fret)) return;
  const x = fretX(shape, fret);
  const y = stringY(shape, string);
  g.fillStyle = palette.low;
  circle(g, x, y, BEHIND);
  g.fillStyle = palette.ivory;
  g.font = `600 15px ${HAND}`;
  g.textAlign = 'center';
  g.textBaseline = 'alphabetic';
  g.fillText(letter, x, y + 5);
}

function drawDue(g: CanvasRenderingContext2D, shape: NeckShape, { string, fret, near }: Due): void {
  if (!string || !isInSight(shape, fret)) return;
  const x = fretX(shape, fret);
  const y = stringY(shape, string);
  const radius = shape.spacing * FINGER;
  g.fillStyle = palette.ground;
  circle(g, x, y, radius);
  g.fillStyle = g.strokeStyle = stringColor(string);
  circle(g, x, y, radius * near);
  g.lineWidth = 2;
  g.beginPath();
  g.arc(x, y, radius, 0, Math.PI * 2);
  g.stroke();
}

function drawFinger(g: CanvasRenderingContext2D, shape: NeckShape, note: NeckNote, withLetter: boolean): void {
  const x = note.fret > 0 ? fretX(shape, note.fret) : shape.wires[0]!;
  const y = stringY(shape, note.on) + push(shape, note);
  // What came from no string is quiet when it is written down, and ivory while it sounds.
  g.fillStyle = note.string ? stringColor(note.string) : palette.ivory;
  circle(g, x, y, shape.spacing * (withLetter ? FINGER : 0.46));
  if (!withLetter) return;
  g.fillStyle = palette.low;
  g.font = `600 17px ${HAND}`;
  g.textAlign = 'center';
  g.textBaseline = 'alphabetic';
  // Beyond the drawn frets the number says where.
  g.fillText(isInSight(shape, note.fret) ? pitchName(note.key) : String(note.fret), x, y + 6);
}

/** Names above the fingers, which hide the discs. Moved apart where they would overlap. */
function drawTouchedNames(g: CanvasRenderingContext2D, shape: NeckShape, notes: readonly NeckNote[]): void {
  const touched = notes.filter((note) => note.touched).sort((a, b) => a.fret - b.fret || b.string - a.string);
  let free = 0;
  g.font = `600 22px ${HAND}`;
  for (const note of touched) {
    const text = keyName(note.key);
    const half = g.measureText(text).width / 2;
    const x = Math.max(fretX(shape, note.fret), free + half);
    g.fillStyle = note.string ? stringColor(note.string) : palette.ivory;
    g.fillText(text, x, shape.top - 7);
    free = x + half + 12;
  }
}
