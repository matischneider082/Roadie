/**
 * Where a region's notes sound: looped, tidied, transposed and cut at the edges. Mirrors `sound` in
 * `crates/rh-session/src/compile.rs`, so that what is drawn is what is heard; a test holds the two together.
 */
import type { Note, Quantize, Region } from '../../core/model';

/** Neighbouring notes this close were strummed together and move as one chord. */
const STRUM = 90;

export interface HeardNote {
  note: Note;
  /** 0 for the notes themselves, 1 and up for the repeats of a loop. */
  repeat: number;
  /** Absolute ticks. */
  start: number;
  end: number;
  key: number;
}

/** Rust's `f64::round`: halves go away from zero. Strength and swing are 32-bit there, hence `fround`. */
const round = (x: number): number => Math.sign(x) * Math.round(Math.abs(x));

/** Grid lines count from the start of the song; swing delays every second one. */
export function nearestLine(tick: number, q: Quantize): number {
  const late = round((Math.fround(q.swing) * q.grid) / 3);
  const at = Math.floor(tick / q.grid);
  let best = 0;
  let distance = Infinity;
  for (let i = at - 1; i <= at + 1; i++) {
    const line = i * q.grid + (i & 1 ? late : 0);
    const away = Math.abs(line - tick);
    if (line >= 0 && away < distance) {
      best = line;
      distance = away;
    }
  }
  return best;
}

function quantized(raw: number, chord: number, q: Quantize, from: number, to: number): number {
  if (q.grid <= 0) return raw;
  const line = nearestLine(chord, q);
  if (line >= to) return raw;
  return Math.max(from, Math.min(to - 1, raw + round((line - raw) * Math.fround(q.strength))));
}

const chordCache = new WeakMap<readonly Note[], { grid: number; starts: number[] }>();

/** For each note, the start of the first note of the chord it was strummed with. */
function chordStarts({ notes, quantize }: Region): readonly number[] {
  const known = chordCache.get(notes);
  if (known?.grid === quantize.grid) return known.starts;
  const reach = Math.min(STRUM, Math.floor(quantize.grid / 4));
  let first = -Infinity;
  const starts = notes.map((n) => {
    if (n.start - first > reach) first = n.start;
    return first;
  });
  chordCache.set(notes, { grid: quantize.grid, starts });
  return starts;
}

const longestCache = new WeakMap<readonly Note[], number>();

/** Length of the longest note, which tells how far back a search for visible notes must begin. */
function longest(notes: readonly Note[]): number {
  let length = longestCache.get(notes);
  if (length === undefined) {
    length = notes.reduce((max, n) => Math.max(max, n.len), 0);
    longestCache.set(notes, length);
  }
  return length;
}

/** Index of the first note that starts at or after `tick`. */
function firstFrom(notes: readonly Note[], tick: number): number {
  let low = 0;
  let high = notes.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (notes[middle]!.start < tick) low = middle + 1;
    else high = middle;
  }
  return low;
}

/**
 * Call `emit` with every note that sounds in `from..to`. The object passed is reused for the next note.
 * Only what may be in that range is walked through, so a long loop costs no more than a short one.
 */
export function eachHeard(region: Region, from: number, to: number, emit: (heard: HeardNote) => void): void {
  const { notes, quantize: q, start: origin } = region;
  if (notes.length === 0) return;
  const content = Math.max(1, region.contentLen);
  const regionEnd = origin + region.len;
  const chords = q.grid > 0 ? chordStarts(region) : null;
  // Tidying moves a note by at most this much.
  const shift = q.grid > 0 ? q.grid + STRUM : 0;
  const reach = Math.min(longest(notes), content) + shift;
  const firstRepeat = Math.max(0, Math.floor((from - shift - origin) / content));
  const lastTick = Math.min(regionEnd, to + shift);
  const heard: HeardNote = { note: notes[0]!, repeat: 0, start: 0, end: 0, key: 0 };

  for (let repeat = firstRepeat; origin + repeat * content < lastTick; repeat++) {
    const base = origin + repeat * content;
    for (let i = firstFrom(notes, from - base - reach); i < notes.length; i++) {
      const note = notes[i]!;
      const raw = base + note.start;
      if (note.start >= content || raw >= lastTick) break;
      const start = chords ? quantized(raw, base + chords[i]!, q, origin, regionEnd) : raw;
      const seam = origin + (Math.floor((start - origin) / content) + 1) * content;
      const end = Math.max(start + 1, Math.min(start + note.len, seam, regionEnd));
      if (end <= from || start >= to) continue;
      heard.note = note;
      heard.repeat = repeat;
      heard.start = start;
      heard.end = end;
      heard.key = Math.max(0, Math.min(127, note.key + region.transpose));
      emit(heard);
    }
  }
}

const rangeCache = new WeakMap<readonly Note[], { low: number; high: number }>();

/** Lowest and highest key, before transposing. Null without notes. */
export function keyRange(notes: readonly Note[]): { low: number; high: number } | null {
  if (notes.length === 0) return null;
  let range = rangeCache.get(notes);
  if (!range) {
    range = { low: 127, high: 0 };
    for (const { key } of notes) {
      if (key < range.low) range.low = key;
      if (key > range.high) range.high = key;
    }
    rangeCache.set(notes, range);
  }
  return range;
}

const ranksCache = new WeakMap<readonly Note[], Map<number, number>>();

/** For drums: the keys in use, numbered from the lowest without gaps. */
export function keyRanks(notes: readonly Note[]): ReadonlyMap<number, number> {
  let ranks = ranksCache.get(notes);
  if (!ranks) {
    const used = [...new Set(notes.map((n) => n.key))].sort((a, b) => a - b);
    ranks = new Map(used.map((key, rank) => [key, rank]));
    ranksCache.set(notes, ranks);
  }
  return ranks;
}
