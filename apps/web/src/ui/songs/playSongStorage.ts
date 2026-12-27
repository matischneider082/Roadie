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
  const saved = readLocal<Corrections>('chart', song.id);
  if (!song.estimated || !saved || typeof saved !== 'object') return defaultCorrections(song);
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
  const improved = knownAccuracy === undefined || score.accuracy > knownAccuracy;
  const best = {
    accuracy: Math.max(score.accuracy, knownAccuracy ?? 0),
    streak: Math.max(score.streak, knownStreak),
  };
  writeLocal('best', id, best);
  return { best, improved };
}
