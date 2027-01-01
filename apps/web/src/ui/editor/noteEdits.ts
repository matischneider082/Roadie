/** What dragging and the buttons do to notes. Pure: notes in, changed copies out. */
import type { Note, Point, Region } from '../../core/model';
import type { Rows } from './rows';

export const MIN_NOTE = 30;

const clamp = (value: number, low: number, high: number): number => Math.max(low, Math.min(high, value));

/**
 * Move notes together by ticks and rows, stopping when the first of them reaches an edge. Rows count
 * downwards, as on the screen. `transpose` is the region's: rows show keys as they sound.
 */
export function moveNotes(notes: readonly Note[], ticks: number, rowsDown: number, region: Region, rows: Rows): Note[] {
  if (notes.length === 0) return [];
  const starts = notes.map((n) => n.start);
  const at = notes.map((n) => rows.rowOf(clamp(n.key + region.transpose, 0, 127)));
  const by = clamp(ticks, -Math.min(...starts), Math.max(0, region.contentLen - 1 - Math.max(...starts)));
  const down = clamp(rowsDown, -Math.min(...at), rows.count - 1 - Math.max(...at));
  return notes.map((note, i) => ({
    ...note,
    start: note.start + by,
    key: down === 0 ? note.key : clamp(rows.keyAt(at[i]! + down) - region.transpose, 0, 127),
  }));
}

export const resizeNotes = (notes: readonly Note[], ticks: number): Note[] =>
  notes.map((note) => ({ ...note, len: Math.max(Math.min(MIN_NOTE, note.len), note.len + ticks) }));

/** One amount for all, so that the differences between them stay. */
export const louder = (notes: readonly Note[], by: number): Note[] =>
  notes.map((note) => ({ ...note, vel: clamp(Math.round(note.vel + by), 1, 127) }));

/** The note nearest to a time, and of a chord the lowest. */
export const noteNear = (notes: readonly Note[], at: number): Note | null =>
  notes.reduce<Note | null>((best, note) => (best && Math.abs(best.start - at) <= Math.abs(note.start - at) ? best : note), null);

/** The one before or after the place of another, by time and then by pitch. Beyond the last one there is that one. */
export function noteBeside(notes: readonly Note[], from: Note, way: -1 | 1): Note | null {
  const order = (note: Note) => note.start - from.start || note.key - from.key || note.id - from.id;
  const next = way > 0 ? notes.find((note) => order(note) > 0) : notes.findLast((note) => order(note) < 0);
  return next ?? notes.at(way > 0 ? -1 : 0) ?? null;
}

/** Null when a note would leave the keyboard, because then the chord would change. */
export function transposeNotes(notes: readonly Note[], semitones: number): Note[] | null {
  const moved = notes.map((note) => ({ ...note, key: note.key + semitones }));
  return moved.every((n) => n.key >= 0 && n.key <= 127) ? moved : null;
}

/**
 * The bend of a note as a line to draw, with times from the note's start: at rest before the first
 * point, straight between points, held after the last.
 */
export function bendLine(bends: readonly Point[], len: number): Point[] {
  const first = bends[0];
  if (!first) return [];
  const line: Point[] = [];
  if (first.at > 0) line.push({ at: 0, value: 0 }, { at: first.at, value: 0 });
  let last: Point | undefined;
  for (const point of bends) {
    if (point.at >= len) {
      if (last) line.push({ at: len, value: last.value + ((point.value - last.value) * (len - last.at)) / (point.at - last.at) });
      else line.push({ at: len, value: 0 });
      return line.filter((p) => p.at <= len);
    }
    line.push(point);
    last = point;
  }
  if (last) line.push({ at: len, value: last.value });
  return line;
}

export type NoteEdge = 'body' | 'right';

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * How well a pointer at `x`, `y` hits a note: 0 is inside, larger is worse, null is a miss. Small notes
 * get `slack` around them. The right edge of a selected note reaches out to where a finger can hold it.
 */
export function hitNote(box: Box, x: number, y: number, slack: number, reach: number): { edge: NoteEdge; miss: number } | null {
  const right = box.x + box.w;
  const dy = Math.max(box.y - y, y - (box.y + box.h), 0);
  const slackY = Math.max(0, Math.min(slack, 22 - box.h / 2));
  if (dy > slackY) return null;
  const inside = Math.min(12, box.w / 3);
  if (x >= right - inside && x <= right + reach) return { edge: 'right', miss: Math.max(0, x - right) + dy };
  const dx = Math.max(box.x - x, x - right, 0);
  if (dx > slack) return null;
  return { edge: 'body', miss: dx + dy };
}
