import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PracticeSettings, PracticeSong } from '../src/core/songPractice';
import { applyCorrections, defaultCorrections, loadCorrections, saveBest, writeLocal } from '../src/ui/songs/playSongStorage';

const song: PracticeSong = {
  id: 'exercise', name: 'Exercise', bpm: 100, offset: 0.25, beats: 4, duration: 5, estimated: true,
  parts: [
    { name: 'Played', notes: [
      { time: 0.25, duration: 0.25, keys: [60] },
      { time: 1.25, duration: 0.25, keys: [64] },
      { time: 2.25, duration: 0.25, keys: [67] },
    ] },
    { name: 'Other part', notes: [{ time: 1, duration: 0.5, keys: [48] }] },
  ],
};
const settings: PracticeSettings = { part: 0, level: 1, speed: 100, guide: 0.65, first: 1, last: 0 };
const kept = new Map<string, string>();

beforeEach(() => {
  kept.clear();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => kept.set(key, value),
    removeItem: (key: string) => kept.delete(key),
  });
});
afterEach(() => vi.unstubAllGlobals());

describe('corrections to estimated charts', () => {
  it('discards invalid JSON and keeps only in-range changes from saved values', () => {
    kept.set('roadie.play-song.v1/chart/exercise', '{broken');
    expect(loadCorrections(song)).toEqual(defaultCorrections(song));

    writeLocal('chart', song.id, { bpm: 0, offset: -2, notes: {
      '00': { removed: true },
      0: { time: 5, key: 128, removed: 'true' },
      1: { time: 0, key: 0 },
      2: null,
      3: { time: 2, key: 64, removed: true },
    } });
    expect(loadCorrections(song)).toEqual({ bpm: 100, offset: 0.25, notes: { 1: { time: 0, key: 0 } } });
  });

  it('restores edits for only that song and applies them without changing the source', () => {
    const edits = { bpm: 90, offset: 0.5, notes: { 0: { time: 2.5, key: 61 }, 2: { removed: true } } };
    writeLocal('chart', song.id, edits);
    expect(loadCorrections({ ...song, id: 'another' })).toEqual(defaultCorrections(song));
    const recovered = loadCorrections(song);
    expect(recovered).toEqual(edits);
    expect(applyCorrections(song, recovered)).toMatchObject({
      bpm: 90, offset: 0.5, parts: [
        { notes: [{ time: 1.25, keys: [64] }, { time: 2.5, keys: [61] }] },
        song.parts[1],
      ],
    });
    expect(song.parts[0]?.notes).toHaveLength(3);
    expect(song.parts[0]?.notes[0]?.keys).toEqual([60]);
    const supplied = { ...song, estimated: false };
    expect(loadCorrections(supplied)).toEqual(defaultCorrections(supplied));
    expect(applyCorrections(supplied, recovered)).toBe(supplied);
    writeLocal('chart', song.id, null);
    expect(loadCorrections(song)).toEqual(defaultCorrections(song));
  });
});

describe('personal bests', () => {
  it('retains best accuracy and longest streak independently', () => {
    expect(saveBest(song, settings, { accuracy: 84, streak: 4 })).toEqual({ best: { accuracy: 84, streak: 4 }, improved: true });
    expect(saveBest(song, settings, { accuracy: 80, streak: 7 })).toEqual({ best: { accuracy: 84, streak: 7 }, improved: false });
    expect(saveBest(song, settings, { accuracy: 91, streak: 3 })).toEqual({ best: { accuracy: 91, streak: 7 }, improved: true });
  });

  it('keeps separate bests for songs, parts, levels, speeds and bar spans', () => {
    const high = { accuracy: 99, streak: 12 };
    const low = { accuracy: 52, streak: 4 };
    expect(saveBest(song, settings, high)).toEqual({ best: high, improved: true });
    expect(saveBest({ ...song, id: 'another' }, settings, low)).toEqual({ best: low, improved: true });
    for (const change of [{ part: 1 }, { level: 0 }, { speed: 80 }, { first: 2, last: 5 }]) {
      expect(saveBest(song, { ...settings, ...change }, low)).toEqual({ best: low, improved: true });
    }
    expect(saveBest(song, { ...settings, guide: 0.3 }, low)).toEqual({ best: high, improved: false });
  });

  it('recovers after an invalid local best', () => {
    kept.set('roadie.play-song.v1/best/exercise/0-1-100-1-0', '{"accuracy":103,"streak":-4}');
    expect(saveBest(song, settings, { accuracy: 40, streak: 2 })).toEqual({ best: { accuracy: 40, streak: 2 }, improved: true });
  });
});
