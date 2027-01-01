import { useCallback, useEffect, useMemo, useRef } from 'react';
import { keyName } from '../../core/music';
import { useStudio, useView } from '../../core/react';
import type { PracticeChart, SongPractice } from '../../core/songPractice';
import type { Studio } from '../../core/studio';
import { useCanvas, useReducedMotion } from '../controls';
import { HAND, palette, stringColor } from '../controls/palette';
import { surface } from '../frame/state';
import type { Due } from '../play/drawNeck';

interface Place {
  string: number;
  fret: number;
}

/** One note of the run, or in Rhythm one beat, which has no key. */
interface Note {
  /** As in `SongPractice.struck`. */
  id: string;
  time: number;
  key: number | undefined;
  /** 0 when it lies on none. */
  string: number;
  label: string;
  /** Seconds to the next one beside it. */
  room: number;
}

const STRINGS = [1, 2, 3, 4, 5, 6];
/** Lower than this, and names of strings and frets run into each other. */
const LOWEST_LANE = 24;
/** Nothing is written smaller. */
const LEAST_TEXT = 15;
const FLASH_MS = 250;
/** So many steps from the first sight of a note to its time are enough for the eye. */
const STEPS = 24;
/** Where on the neck one looks for a note: first where a hand usually is, then from the nut up. */
const HANDS = [5, 0, 2, 9, 12];

const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(max, value));

interface Run {
  chart: PracticeChart;
  practice: SongPractice;
  beats: number;
  /** As many as can be reached. */
  frets: number;
}

function useNotes({ chart, frets }: Pick<Run, 'chart' | 'frets'>): Note[] {
  const studio = useStudio();
  const transpose = useView((view) => view.input.transpose);
  const isBare = surface.use() === 'keys' || chart.level === 0;
  return useMemo(() => layOut(chart, isBare ? null : { studio, frets, transpose }), [chart, isBare, studio, frets, transpose]);
}

/** For the instrument: the notes of the next beat that are still to be played, and always the ones that come next. */
export function useDue({ chart, practice, beats, frets }: Run): () => Due[] {
  const notes = useNotes({ chart, frets });
  const calm = useReducedMotion();
  return useCallback(() => {
    const beat = chart.bar / Math.max(1, beats);
    const elapsed = practice.time();
    const time = calm ? Math.floor(elapsed / beat) * beat : elapsed;
    const due: Due[] = [];
    let last = Infinity;
    // A second later each of them has been judged.
    for (let i = firstAt(notes, elapsed - 1); i < notes.length; i++) {
      const { id, time: at, key, string, label } = notes[i]!;
      if (at > time + beat && at > last) break;
      // As in the lanes: while it counts in, only what is still to come.
      if (key === undefined || practice.struck.has(id) || practice.isOver(at) || (elapsed < practice.setsIn && at < practice.setsIn)) continue;
      last = at;
      due.push({ key, string, fret: string ? Number(label) : 0, near: Math.round(clamp(1 - (at - time) / beat, 0, 1) * STEPS) / STEPS });
    }
    return due;
  }, [beats, calm, chart, notes, practice]);
}

export function SongHighway({ chart, practice, beats, frets }: Run) {
  const { tuning, transpose } = useView((view) => view.input);
  const rhythm = chart.level === 0;
  const useKeys = surface.use() === 'keys';
  const calm = useReducedMotion();
  const notes = useNotes({ chart, frets });
  const range = useMemo(() => pitchRange(notes), [notes]);
  /** When each hit was first drawn. */
  const seen = useRef(new Map<string, number>());
  const { ref, size } = useCanvas();

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext('2d');
    if (!ctx) return;
    let frame = 0;
    const beat = chart.bar / Math.max(1, beats);
    const used = STRINGS.filter((string) => notes.some((note) => note.string === string));
    const draw = (stamp: number) => {
      frame = requestAnimationFrame(draw);
      const { width, height } = size.current;
      if (width <= 0 || height <= 0) return;
      const isNarrow = width < 500;
      const isLow = height < 200;
      const left = isNarrow ? 29 : 50;
      const right = width - 1;
      const top = isLow ? 14 : 22;
      const bottom = height - (isLow ? 3 : 9);
      const playhead = left + (right - left) * (isNarrow ? 0.31 : 0.21);
      const pxPerBeat = isNarrow ? (right - left) / 6.4 : Math.max(60, (right - left) / 16);
      const scale = pxPerBeat / Math.max(0.08, beat);
      const elapsed = practice.time();
      const time = calm ? Math.floor(elapsed / beat) * beat : elapsed;
      const xAt = (t: number) => playhead + (t - time) * scale;
      const from = time + (left - playhead) / scale;
      const to = time + (right - playhead) / scale;

      const lanes = rhythm || useKeys ? [] : (bottom - top) / 6 < LOWEST_LANE ? used : STRINGS;
      const semitone = (bottom - top) / (range.top - range.bottom + 2);
      // Keys: a third apart, two notes of a chord still stand clear of each other.
      const lane = useKeys && !rhythm ? semitone * 3 : (bottom - top) / Math.max(1, lanes.length);
      const middle = (top + bottom) / 2;
      const pitchY = (key: number) => top + (range.top + 1 - key) * semitone;
      const stringY = (string: number) => lanes.includes(string) ? top + (lanes.indexOf(string) + 0.5) * lane : middle;
      const yOf = ({ key, string }: Note) => key === undefined ? middle : useKeys ? pitchY(key) : stringY(string);

      ctx.clearRect(0, 0, width, height);
      ctx.lineWidth = 1;
      for (let i = Math.ceil((from - chart.countIn) / beat); chart.countIn + i * beat <= to; i++) {
        const x = Math.round(xAt(chart.countIn + i * beat)) + 0.5;
        ctx.strokeStyle = i % beats === 0 ? palette.engraved : palette.hair;
        line(ctx, x, top, x, bottom);
      }
      ctx.font = `600 ${clamp(lane * 0.8, LEAST_TEXT, isNarrow ? 16 : 21)}px ${HAND}`;
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      const row = (y: number, name: string, stroke: string, ink = stroke) => {
        ctx.strokeStyle = stroke;
        line(ctx, left, y, right, y);
        ctx.fillStyle = ink;
        ctx.fillText(name, 4, y);
      };
      if (rhythm) row(middle, '', palette.engraved);
      else if (useKeys) {
        for (let c = Math.ceil(range.bottom / 12) * 12; c <= range.top; c += 12) row(Math.round(pitchY(c)) + 0.5, keyName(c), palette.engraved, palette.quiet);
      } else for (const string of lanes) row(stringY(string), keyName(tuning[string - 1]! + transpose).replace(/-?\d+$/, ''), stringColor(string));

      ctx.strokeStyle = ctx.fillStyle = palette.ivory;
      ctx.lineWidth = 2.5;
      line(ctx, playhead, top - 3, playhead, bottom + 3);
      ctx.beginPath();
      ctx.moveTo(playhead - 8, isLow ? 1 : 5);
      ctx.lineTo(playhead + 8, isLow ? 1 : 5);
      ctx.lineTo(playhead, top - (isLow ? 4 : 7));
      ctx.closePath();
      ctx.fill();

      const { struck, setsIn } = practice;
      if (!struck.size) seen.current.clear();
      const pill = clamp(lane * 0.75, 18, isNarrow ? 24 : 31);
      const longest = Math.min(59, pxPerBeat * 0.9);
      ctx.save();
      ctx.beginPath();
      ctx.rect(left, 0, right - left, height);
      ctx.clip();
      ctx.textAlign = 'center';
      for (let index = firstAt(notes, from - longest / scale); index < notes.length; index++) {
        const note = notes[index]!;
        if (note.time > to + longest / scale) break;
        // While it counts in, only what is still to come, which leaves the room for the number.
        if (elapsed < setsIn && note.time < setsIn) continue;
        const x = xAt(note.time);
        const y = yOf(note);
        const isHit = struck.has(note.id);
        const isMissed = !isHit && practice.isOver(note.time);
        const colour = rhythm ? palette.ivory : note.string ? stringColor(note.string) : palette.choice;
        const wide = clamp(note.room * scale - 3, 18, longest);
        ctx.beginPath();
        ctx.roundRect(x - wide / 2, y - pill / 2, wide, pill, pill / 2);
        // What was hit keeps its colour, and what was missed is an empty shell.
        ctx.fillStyle = isMissed ? palette.ground : colour;
        ctx.fill();
        if (isMissed) {
          ctx.strokeStyle = colour;
          ctx.lineWidth = 1.5;
          ctx.stroke();
        }
        if (isHit) {
          if (!seen.current.has(note.id)) seen.current.set(note.id, stamp);
          if (stamp - seen.current.get(note.id)! < FLASH_MS) {
            ctx.strokeStyle = palette.ivory;
            ctx.lineWidth = 2.5;
            ctx.beginPath();
            ctx.roundRect(x - wide / 2 - 4, y - pill / 2 - 4, wide + 8, pill + 8, pill / 2 + 4);
            ctx.stroke();
          }
        }
        ctx.fillStyle = isMissed ? colour : palette.low;
        ctx.font = `600 ${clamp((wide - 8) / (0.54 * note.label.length), LEAST_TEXT, Math.min(24, Math.max(LEAST_TEXT, pill * 0.83)))}px ${HAND}`;
        ctx.fillText(note.label, x, y + 0.5, wide - 2);
      }
      ctx.restore();
    };
    draw(performance.now());
    return () => cancelAnimationFrame(frame);
  }, [beats, calm, chart, notes, practice, range, ref, rhythm, size, transpose, tuning, useKeys]);

  return <canvas ref={ref} role="img" aria-label="Upcoming notes moving towards the play line" />;
}

function line(ctx: CanvasRenderingContext2D, ...[x, y, toX, toY]: [number, number, number, number]): void {
  ctx.beginPath();
  ctx.moveTo(x, y);
  ctx.lineTo(toX, toY);
  ctx.stroke();
}

interface OnNeck {
  studio: Studio;
  frets: number;
  transpose: number;
}

/** What stands on each note and how much room it has. Without a `neck` they are named and placed by pitch. */
function layOut({ cues, level }: PracticeChart, neck: OnNeck | null): Note[] {
  const chords = new Map<string, Map<number, Place>>();
  const placed = (keys: number[]) => {
    const name = keys.join();
    const known = chords.get(name) ?? onStrings(keys, neck!);
    chords.set(name, known);
    return known;
  };
  /** The last ones of each row, which are more than one in a chord on the keys. */
  const rows = new Map<number, Note[]>();
  const add = (note: Note): Note => {
    const before = rows.get(note.string);
    if (!before) rows.set(note.string, [note]);
    else if (before[0]!.time === note.time) {
      note.room = before[0]!.room;
      before.push(note);
    } else {
      note.room = note.time - before[0]!.time;
      for (const one of before) one.room = Math.min(one.room, note.room);
      rows.set(note.string, [note]);
    }
    return note;
  };
  return cues.flatMap(({ time, keys }, i) => {
    if (level === 0 || !keys.length) return add({ id: `${i}/`, time, key: undefined, string: 0, label: '•', room: Infinity });
    const places = neck ? placed(keys) : undefined;
    return keys.map((key) => {
      const place = places?.get(key);
      return add({ id: `${i}/${key}`, time, key, string: place?.string ?? 0, label: place ? String(place.fret) : keyName(key), room: Infinity });
    });
  });
}

/** A string sounds one note at a time, so those of a chord share none where that is possible. */
function onStrings(keys: number[], { studio, frets, transpose }: OnNeck): Map<number, Place> {
  const places = new Map<number, Place>();
  const taken = new Set<number>();
  for (const key of keys) {
    // The drawn neck moves with the capo, and the core counts from the open strings.
    const known = HANDS.flatMap((near) => studio.placeOnNeck(key - transpose, near) ?? []).filter(({ fret }) => fret <= frets);
    const place = known.find(({ string }) => !taken.has(string)) ?? known[0];
    if (!place) continue;
    taken.add(place.string);
    places.set(key, place);
  }
  return places;
}

/** An octave at least, so that there is always a C to go by. */
function pitchRange(notes: Note[]): { bottom: number; top: number } {
  let bottom = 127;
  let top = 0;
  for (const { key } of notes) {
    if (key === undefined) continue;
    bottom = Math.min(bottom, key);
    top = Math.max(top, key);
  }
  if (bottom > top) return { bottom: 48, top: 60 };
  const missing = Math.max(0, 12 - (top - bottom));
  return { bottom: bottom - Math.floor(missing / 2), top: top + Math.ceil(missing / 2) };
}

function firstAt(notes: Note[], time: number): number {
  let low = 0;
  let high = notes.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (notes[mid]!.time < time) low = mid + 1;
    else high = mid;
  }
  return low;
}
