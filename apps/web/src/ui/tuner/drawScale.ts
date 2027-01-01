/**
 * The scale of the tuner: the six strings themselves, the high e at the top as on the neck. How far a string is off is how far
 * its mark stands from the band in the middle, and at its end that is said in words. All of it is drawn on one canvas.
 */
import type { TunerReading } from '../../core/tuner';
import { AT_REST, GAUGES, HAND, palette, READ, stringColor, type CanvasSize } from '../controls';
import { farWords, stringWords } from './words';

/** Cents from the middle to either end. */
const RANGE = 50;
/** In tune is within this many cents, the band in the middle. */
const BAND = 2;
/** Room over the strings for "In tune", and below them for the end of the band. */
const HEAD = 38;
const FOOT = 6;
/** From the end of the scale to the end of the strings: what is off the scale has its arrow there. */
const BEYOND = 52;
/** Clear between the end of a string and the words about it. */
const CLEAR = 22;
/** One winding and the gap after it. */
const WINDING = 16;
/** So many of them pass while the strobe turns once. At its fastest that is still less than half a winding for each picture. */
const EACH_TURN = 5;
/** How thick the string is drawn that is being tuned, so that its windings can be seen from two metres away. */
const WOUND = 9;
/** Clear ground around a mark, which keeps it apart from the band when that is lit. */
const RING = 3;
/** So far before the mark ends the string that is being tuned: it would lie in the windings otherwise. */
const GAP = 8;
/** The marks. That of the string being tuned is the largest, and as wide as the band where there is room. */
const MARK = 9;
const LEAST = 12;
const LARGEST = 16;
/** A letter has a line under it only where the next one is clear of it. */
const UNDERLINED_FROM = 24;
/** Seconds after a string has died away until its reading is as faint as it gets. */
const FADE_SECS = 4;

export interface ScaleShape {
  width: number;
  /** x where the strings begin and end. */
  nut: number;
  end: number;
  /** x of a string that is in tune. */
  middle: number;
  /** Pixels for one cent. */
  cent: number;
  /** y of string 1, and the distance to the next. */
  first: number;
  spacing: number;
  /** Upper and lower end of the band. */
  top: number;
  bottom: number;
  /** x where the letters begin. */
  letters: number;
  /** Size of the words at the end of the strings, and the room for them. */
  size: number;
  words: number;
  /** Gap between the end of each string and its status words. */
  clear: number;
}

/** What the styles say about the place. */
export interface ScalePlace extends Pick<ScaleShape, 'nut' | 'letters' | 'words' | 'size'> {
  /** Clear at the right edge. */
  margin: number;
}

/** Width threshold below which the scale tightens margins and centers between nut and words for phones. */
const NARROW_WIDTH = 700;
/** Height threshold below which the header label band compacts for phones. */
const SHORT_HEIGHT = 220;

/** Computes responsive geometry for the 6-string tuner scale, preserving exact desktop geometry at 700px+. */
export function scaleShape({ width, height }: CanvasSize, { nut, letters, margin, words, size }: ScalePlace): ScaleShape {
  const head = width < NARROW_WIDTH || height < SHORT_HEIGHT ? 26 : HEAD;
  const clear = width < NARROW_WIDTH ? 10 : CLEAR;
  const spacing = Math.max(1, (height - head - FOOT) / 6);
  const end = Math.max(nut + 40, width - margin - words - clear);
  // Desktop centers the band over the full window under the note; narrow phones center symmetrically between nut and words.
  const middle = width < NARROW_WIDTH ? Math.round((nut + end) / 2) : Math.round(width / 2);
  const beyond = width < NARROW_WIDTH ? BEYOND / 2 : BEYOND;
  const cent = Math.max(1, end - beyond - middle) / RANGE;
  return { width, nut, end, middle, cent, first: head + spacing / 2, spacing, top: head - 4, bottom: height, letters, size, words, clear };
}

export const stringY = (shape: ScaleShape, string: number): number => shape.first + (string - 1) * shape.spacing;

/** Where a distance from the target is on the scale. What is off the scale stays at its end. */
export function centsX(shape: ScaleShape, cents: number): number {
  return shape.middle + Math.min(RANGE, Math.max(-RANGE, cents)) * shape.cent;
}

/** Left edges of the gaps between the windings. They run to the right while the string is sharp, to the left while it is flat. */
export function windings(shape: ScaleShape, turns: number): number[] {
  const first = shape.nut + ((((turns * EACH_TURN) % 1) + 1) % 1) * WINDING - WINDING;
  const gaps: number[] = [];
  for (let x = first; x < shape.end; x += WINDING) gaps.push(x);
  return gaps;
}

/** How strongly to draw a reading that is this many seconds old. */
export const freshness = (age: number): number => 1 - 0.7 * Math.min(1, Math.max(0, age) / FADE_SECS);

export interface ScalePicture {
  reading: TunerReading;
  /** The string that somebody holds, or 0. */
  held: number;
  /** Any note counts, so the strings only stand by. What is heard stands between them, in the colour of what is read. */
  anyNote: boolean;
  /** With less movement there are no windings: standing still, they would say that the string is in tune. */
  calm: boolean;
}

/** Everything that can be seen, for finding out whether it changed. */
export const pictureKey = ({ reading, held, anyNote, calm }: ScalePicture): string => {
  const { state, string, cents, hold, age, strobe, strings } = reading;
  const now = state === 'waiting' ? [] : [string, cents.toFixed(2), hold.toFixed(2), age.toFixed(1), calm ? '' : strobe.toFixed(3)];
  const known = strings.map(({ note, known, inTune, cents }) => [note.letter, note.accidental, note.octave, known && `${inTune}${cents.toFixed(1)}`]);
  return [state, held, anyNote, ...now, ...known].join();
};

/** How far a mark reaches to the left and to the right of its place. Off the scale it is an arrow that points to where the string is. */
const reach = (cents: number, radius: number): [left: number, right: number] => {
  if (Math.abs(cents) <= RANGE) return [radius, radius];
  const [tip, base] = [radius * 1.5 + 6, radius * 0.4];
  return cents < 0 ? [tip, base] : [base, tip];
};

type Piece = [from: number, to: number];

/** The string that is being tuned, without the place of its mark. */
function around(shape: ScaleShape, cents: number, radius: number): Piece[] {
  const [left, right] = reach(cents, radius);
  const x = centsX(shape, cents);
  const pieces: Piece[] = [
    [shape.nut, x - left - GAP],
    [x + right + GAP, shape.end],
  ];
  return pieces.filter(([from, to]) => to > from);
}

export function drawScale(g: CanvasRenderingContext2D, shape: ScaleShape, picture: ScalePicture): void {
  const { reading, held, anyNote, calm } = picture;
  const { state, age, strings, cents, strobe } = reading;
  const tuned = anyNote ? 0 : reading.string;
  const isHeard = state !== 'waiting';
  const fresh = freshness(age);
  const radius = Math.max(LEAST, Math.min(LARGEST, shape.cent * BAND - 1));
  const pieces = around(shape, cents, radius);
  g.clearRect(0, 0, shape.width, shape.bottom);
  g.textBaseline = 'alphabetic';

  drawLines(g, shape);
  drawBand(g, shape);
  for (let string = 1; string <= 6; string++) {
    const isTuned = isHeard && tuned === string;
    for (const [from, to] of isTuned ? pieces : [[shape.nut, shape.end] as const]) line(g, from, to, stringY(shape, string), GAUGES[string]!, AT_REST[string]!);
  }
  if (isHeard) {
    const y = stringY(shape, tuned || 3.5);
    const color = tuned ? stringColor(tuned) : palette.ivory;
    g.globalAlpha = fresh;
    if (calm) for (const [from, to] of pieces) line(g, from, to, y, tuned ? GAUGES[tuned]! + 1.6 : 3, color);
    else drawWound(g, shape, pieces, y, color, strobe);
    g.globalAlpha = 1;
  }
  drawLight(g, shape, reading, fresh);
  strings.forEach((one, i) => {
    if (one.known && !anyNote && !(isHeard && tuned === i + 1)) drawMark(g, shape, stringY(shape, i + 1), one.cents, stringColor(i + 1), Math.min(MARK, shape.spacing * 0.4), 1);
  });
  if (isHeard) drawMark(g, shape, stringY(shape, tuned || 3.5), cents, tuned ? stringColor(tuned) : palette.ivory, radius, fresh);
  strings.forEach((one, i) => {
    const string = i + 1;
    const y = stringY(shape, string);
    drawLetter(g, shape, y, one.note, stringColor(string), held === string);
    if (anyNote) return;
    const isTuned = isHeard && tuned === string;
    g.textAlign = 'left';
    // After a strum those that need somebody stand out.
    g.fillStyle = !one.known ? palette.quiet : one.inTune && !isTuned ? palette.choice : palette.ivory;
    writeWords(g, one, shape, y, isTuned ? 500 : 400);
  });
  if (!anyNote || !isHeard) return;
  g.textAlign = 'left';
  g.fillStyle = palette.ivory;
  writeWords(g, { known: true, inTune: state === 'inTune', cents }, shape, stringY(shape, 3.5), 500);
}

/** At the end of a string. "2 semitones low" is longer than what is usual, and takes the narrower letters. Even those have no room for eleven. */
function writeWords(g: CanvasRenderingContext2D, one: Parameters<typeof stringWords>[0], shape: ScaleShape, y: number, weight: number): void {
  const { end, size, words, clear } = shape;
  const fits = (text: string) =>
    [READ, HAND].some((face) => {
      g.font = `${weight} ${size}px ${face}`;
      return g.measureText(text).width <= words + 2;
    });
  const text = stringWords(one);
  const short = one.known ? farWords(one.cents) : text;
  g.fillText(fits(text) || !fits(short) ? text : short, end + clear, y + size * 0.35);
}

const crisp = (x: number): number => Math.round(x * devicePixelRatio) / devicePixelRatio;

function line(g: CanvasRenderingContext2D, from: number, to: number, y: number, thick: number, color: string): void {
  g.fillStyle = color;
  g.fillRect(from, y - thick / 2, to - from, thick);
}

/** One for every ten cents, as thin as fret wires, and the nut where the strings begin. */
function drawLines(g: CanvasRenderingContext2D, shape: ScaleShape): void {
  const { top, bottom, nut } = shape;
  g.fillStyle = palette.hair;
  for (let cents = -RANGE; cents <= RANGE; cents += 10) {
    if (cents !== 0) g.fillRect(crisp(centsX(shape, cents)), top, 1, bottom - top);
  }
  g.fillStyle = palette.quiet;
  g.fillRect(nut - 1.5, top, 3, bottom - top);
  g.font = `400 ${shape.width < NARROW_WIDTH ? 15 : 17}px ${READ}`;
  g.textAlign = 'center';
  const labelY = Math.max(14, top - (shape.top < 26 ? 8 : 14));
  g.fillText('Low', centsX(shape, -RANGE), labelY);
  g.fillText('High', centsX(shape, RANGE), labelY);
}

/** Where a string belongs. */
function drawBand(g: CanvasRenderingContext2D, shape: ScaleShape): void {
  const { top, bottom } = shape;
  const left = crisp(centsX(shape, -BAND));
  const right = crisp(centsX(shape, BAND));
  g.fillStyle = palette.body;
  g.fillRect(left, top, right - left, bottom - top);
  g.fillStyle = palette.ivory;
  g.fillRect(left, top, 1.5, bottom - top);
  g.fillRect(right - 1.5, top, 1.5, bottom - top);
  writeInTune(g, shape, palette.ivory);
}

function writeInTune(g: CanvasRenderingContext2D, shape: ScaleShape, color: string): void {
  g.font = `500 ${shape.width < NARROW_WIDTH ? 16 : 20}px ${READ}`;
  g.textAlign = 'center';
  g.fillStyle = color;
  g.fillText('In tune', shape.middle, Math.max(14, shape.top - (shape.top < 26 ? 8 : 14)));
}

/** Fills the band from the middle outwards while a string is held at the right pitch, and lights all of it once that is so. */
function drawLight(g: CanvasRenderingContext2D, shape: ScaleShape, { state, hold }: TunerReading, fresh: number): void {
  if (state === 'waiting' || (hold <= 0 && state !== 'inTune')) return;
  const { middle, top, bottom, cent } = shape;
  const isRight = state === 'inTune';
  const half = cent * BAND * (isRight ? 1 : hold);
  g.fillStyle = palette.lamp;
  g.globalAlpha = isRight ? fresh : 0.35;
  g.fillRect(middle - half, top, half * 2, bottom - top);
  if (!isRight) g.globalAlpha = 1;
  else {
    g.globalAlpha = 1;
    const { width } = g.measureText('In tune');
    g.clearRect(middle - width, 0, width * 2, top - 6);
    g.globalAlpha = fresh;
    writeInTune(g, shape, palette.lamp);
    g.globalAlpha = 1;
  }
}

/** The string that is being tuned, so near that its windings can be seen to run. */
function drawWound(g: CanvasRenderingContext2D, shape: ScaleShape, pieces: Piece[], y: number, color: string, strobe: number): void {
  const top = y - WOUND / 2;
  for (const [from, to] of pieces) line(g, from, to, y, WOUND, color);
  g.save();
  g.beginPath();
  for (const [from, to] of pieces) g.rect(from, top, to - from, WOUND);
  g.clip();
  g.fillStyle = palette.low;
  g.globalAlpha *= 0.72;
  for (const x of windings(shape, strobe)) {
    g.beginPath();
    g.moveTo(x, top);
    g.lineTo(x + 4, top);
    g.lineTo(x + 4 + WOUND * 0.7, top + WOUND);
    g.lineTo(x + WOUND * 0.7, top + WOUND);
    g.fill();
  }
  g.restore();
}

function drawMark(g: CanvasRenderingContext2D, shape: ScaleShape, y: number, cents: number, color: string, radius: number, strength: number): void {
  const x = centsX(shape, cents);
  const isOff = Math.abs(cents) > RANGE;
  const draw = (r: number) => {
    g.beginPath();
    if (isOff) {
      // Off the scale: an arrow at its end, pointing to where the string is.
      const out = Math.sign(cents);
      g.moveTo(x + out * (r * 1.5 + 6), y);
      g.lineTo(x - out * (r * 0.4), y - r * 1.15);
      g.lineTo(x - out * (r * 0.4), y + r * 1.15);
      g.closePath();
    } else g.arc(x, y, r, 0, Math.PI * 2);
    g.fill();
  };
  g.fillStyle = palette.ground;
  draw(radius + RING);
  g.globalAlpha = strength;
  g.fillStyle = color;
  draw(radius);
  g.globalAlpha = 1;
}

/** As beside the neck, but large enough for two metres. The one that is held has a line under it. */
function drawLetter(
  g: CanvasRenderingContext2D,
  { letters, size, spacing }: ScaleShape,
  y: number,
  { letter, accidental, octave }: TunerReading['note'],
  color: string,
  isHeld: boolean,
): void {
  const tall = Math.min(size + 4, spacing * 1.1);
  g.textAlign = 'left';
  g.fillStyle = color;
  g.font = `500 ${tall}px ${READ}`;
  g.fillText(letter, letters, y + tall * 0.35);
  let x = letters + g.measureText(letter).width + 1;
  if (accidental) {
    g.font = `500 ${tall * 0.68}px ${READ}`;
    g.fillText(accidental, x, y + tall * 0.06);
    x += g.measureText(accidental).width;
  }
  g.fillStyle = palette.quiet;
  g.font = `500 15px ${HAND}`;
  g.fillText(String(octave), x + 2, y + tall * 0.35);
  if (!isHeld || spacing < UNDERLINED_FROM) return;
  x += 2 + g.measureText(String(octave)).width;
  g.fillStyle = palette.ivory;
  g.fillRect(letters, y + tall * 0.35 + 5, x - letters, 2);
}
