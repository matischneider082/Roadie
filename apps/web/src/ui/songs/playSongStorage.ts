import type { PracticeSettings, PracticeSong } from '../../core/songPractice';

const storageKey = (section: string, id: string) => `roadie.play-song.v1/${section}/${id}`;

export function readLocal<T>(section: string, id: string): T | undefined {
  try {
    const value = localStorage.getItem(storageKey(section, id));
    return value ? JSON.parse(value) as T : undefined;
  } catch { return undefined; }
}

export function writeLocal(section: string, id: string, value: unknown): void {
  try {
    const key = storageKey(section, id);
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // An unavailable or full local store must not block a run.
  }
}

export type NoteEdit = { time?: number; key?: number; removed?: boolean };
export interface Corrections {
  bpm: number;
  offset: number;
  notes: Record<number, NoteEdit>;
}

export function defaultCorrections(song: PracticeSong): Corrections {
  return { bpm: song.bpm, offset: song.offset, notes: {} };
}

export function loadCorrections(song: PracticeSong): Corrections {
  return readCorrections(song, 'chart') ?? defaultCorrections(song);
}

/** Making a correction, or bringing the dropped ones back, settles it: nothing else comes back over it. */
export function saveCorrections(song: PracticeSong, edits: Corrections): void {
  writeLocal('chart', song.id, edits);
  writeLocal('dropped', song.id, null);
}

/** Correcting a chart is slow handwork, so what is dropped can be brought back. */
export function dropCorrections(song: PracticeSong, edits: Corrections): void {
  writeLocal('dropped', song.id, edits);
  writeLocal('chart', song.id, null);
}

export function dropped(song: PracticeSong): Corrections | undefined {
  return readCorrections(song, 'dropped');
}

/** How much differs from what was read out of the recording: each note, the tempo and the first beat. */
export function corrected(song: PracticeSong, { bpm, offset, notes }: Corrections): number {
  const changed = Object.entries(notes).filter(([index, { time, key, removed }]) => {
    const note = song.parts[0]?.notes[Number(index)];
    return note && (removed || (time ?? note.time) !== note.time || (key ?? note.keys[0]) !== note.keys[0]);
  });
  return changed.length + Number(bpm !== song.bpm) + Number(offset !== song.offset);
}

function readCorrections(song: PracticeSong, section: 'chart' | 'dropped'): Corrections | undefined {
  const saved = readLocal<Corrections>(section, song.id);
  if (!song.estimated || !saved || typeof saved !== 'object') return undefined;
  const defaults = defaultCorrections(song);
  const notes: Record<number, NoteEdit> = {};
  for (const [index, edit] of Object.entries(saved.notes ?? {}).slice(0, 4096)) {
    const i = Number(index);
    if (!Number.isInteger(i) || String(i) !== index || !song.parts[0]?.notes[i] || !edit || typeof edit !== 'object') continue;
    const valid = {
      ...(Number.isFinite(edit.time) && edit.time! >= 0 && edit.time! < song.duration ? { time: edit.time } : {}),
      ...(Number.isInteger(edit.key) && edit.key! >= 0 && edit.key! <= 127 ? { key: edit.key } : {}),
      ...(edit.removed === true ? { removed: true } : {}),
    };
    if (Object.keys(valid).length > 0) notes[i] = valid;
  }
  return {
    bpm: Number.isFinite(saved.bpm) && saved.bpm >= 30 && saved.bpm <= 300 ? saved.bpm : defaults.bpm,
    offset: Number.isFinite(saved.offset) && saved.offset >= 0 && saved.offset < song.duration ? saved.offset : defaults.offset,
    notes,
  };
}

export function applyCorrections(song: PracticeSong, edit: Corrections): PracticeSong {
  if (!song.estimated) return song;
  return {
    ...song,
    bpm: edit.bpm,
    offset: edit.offset,
    parts: song.parts.map((part, index) => index > 0 ? part : {
      ...part,
      notes: part.notes.flatMap((note, i) => {
        const change = edit.notes[i];
        if (change?.removed) return [];
        return [{
          ...note,
          time: change?.time ?? note.time,
          keys: change?.key === undefined ? note.keys : [change.key],
        }];
      }).sort((a, b) => a.time - b.time),
    }),
  };
}

export const SPEEDS = Array.from({ length: 13 }, (_, index) => 50 + index * 5);
const WAYS = ['instrument', 'typing', 'mic'] as const;
/** What one plays with. */
export type Way = typeof WAYS[number];

export interface Played {
  settings: PracticeSettings;
  repeat: boolean;
}

/** How this song was last played, as far as it still fits the song. */
export function loadSettings(song: PracticeSong, bars: number): Played {
  const kept = readLocal<Partial<Played>>('settings', song.id);
  const { part, level, speed, guide, first, last }: Partial<PracticeSettings> = kept?.settings ?? {};
  const within = (value: number | undefined, min: number, max: number): value is number =>
    Number.isInteger(value) && value! >= min && value! <= max;
  const plays = song.parts.flatMap(({ notes }, index) => notes.length > 0 ? [index] : []);
  const span = within(first, 1, bars) && (last === 0 || within(last, first, bars));
  return {
    settings: {
      part: plays.includes(part!) ? part! : plays[0] ?? 0,
      level: plays.length === 0 ? 0 : within(level, 0, 3) ? level : 1,
      speed: SPEEDS.includes(speed!) ? speed! : 100,
      guide: Number.isFinite(guide) && guide! >= 0 && guide! <= 1 ? guide! : 0.65,
      first: span ? first : 1,
      last: span ? last! : 0,
    },
    repeat: kept?.repeat === true,
  };
}

export function saveSettings(song: PracticeSong, played: Played): void {
  writeLocal('settings', song.id, played);
}

export function loadInput(): Way {
  const kept = readLocal<Way>('input', 'with');
  return WAYS.find((way) => way === kept) ?? 'instrument';
}

interface Best {
  accuracy: number;
  streak: number;
}

export function saveBest(song: PracticeSong, settings: PracticeSettings, score: Best): { best: Best; improved: boolean } {
  const id = `${song.id}/${settings.part}-${settings.level}-${settings.speed}-${settings.first}-${settings.last}`;
  const previous = readLocal<Best>('best', id);
  const priorAccuracy = previous?.accuracy;
  const priorStreak = previous?.streak;
  const knownAccuracy = priorAccuracy !== undefined && Number.isFinite(priorAccuracy) && priorAccuracy >= 0 && priorAccuracy <= 100
    ? priorAccuracy : undefined;
  const knownStreak = priorStreak !== undefined && Number.isInteger(priorStreak) && priorStreak >= 0 ? priorStreak : 0;
  const improved = score.accuracy > (knownAccuracy ?? 0);
  const best = {
    accuracy: Math.max(score.accuracy, knownAccuracy ?? 0),
    streak: Math.max(score.streak, knownStreak),
  };
  writeLocal('best', id, best);
  return { best, improved };
}
