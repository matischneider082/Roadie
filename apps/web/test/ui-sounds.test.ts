/** The sound browser's decisions, and what its buttons do to a real session. */
import { describe, expect, it } from 'vitest';
import { barTicks } from '../src/core/music';
import type { Patch, VoiceParams } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { emptyStatus } from '../src/core/status';
import type { InstrumentState } from '../src/core/studio';
import type { Station } from '../src/core/types/Station';
import { addDrummer } from '../src/ui/play/addDrummer';
import { keysOf, notesOnNeck, type NeckSetup } from '../src/ui/play/neckNotes';
import { isChanged, loadingShare, partOf, shelfAfter, shelfOf, stationRows, usualSound, type Stock } from '../src/ui/play/shelves';
import { coreModule } from './support/core';

const session = () => new SessionCore(coreModule);
const { patches, grooves } = session().catalog();
const [keys] = patches.filter((p) => p.category === 'keys') as [Patch];
const [bass] = patches.filter((p) => p.category === 'bass') as [Patch];

const station = (id: string, presets: string[], groove: string | null = null): Station => ({
  id,
  name: id,
  music: 'pop',
  groove,
  sounds: presets.map((preset) => ({ preset, role: 'chords', hint: 'Short chords' })),
});
const stock = (stations: Station[] = [], mySounds: Patch[] = []): Stock => ({
  catalog: { patches, grooves, stations },
  mySounds,
});

describe('shelves', () => {
  const own: Patch = { ...keys, id: 'my-dusty-tape-1', name: 'Dusty tape' };

  it('put own sounds together, whatever kind they are', () => {
    expect(shelfOf(own, stock([], [own]))).toBe('mine');
    expect(shelfOf(own, stock())).toBe('keys');
    expect(shelfOf(bass, stock())).toBe('bass');
  });

  it('follow the sound when an arrow or a pedal changes it', () => {
    expect(shelfAfter('keys', bass, stock())).toBe('bass');
    expect(shelfAfter('mine', bass, stock([], [own]))).toBe('bass');
    expect(shelfAfter('bass', own, stock([], [own]))).toBe('mine');
  });

  it('stay with the stations while their sounds are tried out', () => {
    const along = stock([station('flash', [keys.id])]);
    expect(shelfAfter('along', keys, along)).toBe('along');
    expect(shelfAfter('along', bass, along)).toBe('bass');
  });
});

describe('stations', () => {
  it('leave out what this version does not have', () => {
    const { catalog } = stock([
      station('flash', [keys.id, 'still-being-made', bass.id], grooves[0]!.id),
      station('silent', ['still-being-made'], grooves[0]!.id),
      station('slow', [bass.id], 'no-such-pattern'),
    ]);
    const rows = stationRows(catalog);
    expect(rows.map((row) => row.id)).toEqual(['flash', 'slow']);
    expect(rows[0]!.sounds.map(({ patch, role }) => [patch.id, role])).toEqual([
      [keys.id, 'Chords'],
      [bass.id, 'Chords'],
    ]);
    expect(rows[0]!.groove?.id).toBe(grooves[0]!.id);
    expect(rows[1]!.groove).toBeNull();
  });
});

describe('the part to play', () => {
  const rows = stationRows({
    ...stock().catalog,
    stations: [
      station('flash', [keys.id]),
      { ...station('slow', []), sounds: [{ preset: keys.id, role: 'lead', hint: 'Long notes' }] },
    ],
  });
  it('is the one of the station the sound was picked from', () => {
    expect(partOf(rows, 'slow', keys.id)).toBe('Lead: Long notes');
    expect(partOf(rows, 'flash', keys.id)).toBe('Chords: Short chords');
    expect(partOf(rows, '', keys.id)).toBe('Chords: Short chords');
    expect(partOf(rows, 'flash', bass.id)).toBeNull();
  });
});

describe('adding a drummer', () => {
  const host = (song = session()) => ({
    get view() {
      return song.view;
    },
    dispatch: (action: Parameters<SessionCore['dispatch']>[0]) => void song.dispatch(action),
  });
  const drums = (view: SessionCore['view']) => view.project.tracks.find((t) => t.patch.category === 'drums')!.regions;

  it('gives an empty song a long pattern at its own tempo', () => {
    const at = host();
    at.dispatch({ type: 'newProject', template: 'justPlay' });
    const groove = grooves.find((g) => g.tempo !== at.view.project.tempo)!;
    expect(addDrummer(at, groove, 0)).toMatchObject({ groove: groove.id, bar: 1 });
    const bar = barTicks(at.view.project.timeSig);
    expect(drums(at.view)).toMatchObject([{ start: 0, len: 32 * bar }]);
    expect(at.view.project.tempo).toBeCloseTo(groove.tempo);
  });

  it('goes with the rest of a song and leaves its tempo alone', () => {
    const at = host();
    at.dispatch({ type: 'newProject', template: 'justPlay' });
    const bar = barTicks(at.view.project.timeSig);
    const [track] = at.view.project.tracks;
    at.dispatch({ type: 'addRegion', track: track!.id, start: 0, len: 6 * bar });
    const { tempo } = at.view.project;
    const groove = grooves.find((g) => g.tempo !== tempo)!;
    expect(addDrummer(at, groove, 2.4 * bar)).toMatchObject({ bar: 3 });
    expect(drums(at.view)).toMatchObject([{ start: 2 * bar, len: 4 * bar }]);
    expect(at.view.project.tempo).toBe(tempo);
  });

  it('fills the part that is being repeated', () => {
    const at = host();
    const bar = barTicks(at.view.project.timeSig);
    at.dispatch({ type: 'setCycle', cycle: { on: true, start: 4 * bar, end: 8 * bar } });
    expect(addDrummer(at, grooves[0]!, 0)).toMatchObject({ bar: 5 });
    expect(drums(at.view)).toMatchObject([{ start: 4 * bar, len: 4 * bar }]);
  });

  it('says so when it could not', () => {
    const at = host();
    const { tempo } = at.view.project;
    expect(addDrummer(at, { ...grooves[0]!, id: 'no-such-pattern', tempo: 61 }, 0)).toBeNull();
    expect(at.view.notice).toBeTruthy();
    expect(at.view.project.tempo).toBe(tempo);
  });
});

describe('a sound that was changed', () => {
  const own: Patch = { ...keys, id: 'my-1', macros: [0.1, 0.2, 0.3, 0.4, 0.5, 0.6] };

  it('can be compared with how its maker left it', () => {
    const played: Patch = { ...own, macros: [0.9, 0.2, 0.3, 0.4, 0.5, 0.6] };
    expect(usualSound(played, [patches, [own]])).toBe(own);
    expect(usualSound({ id: 'gone' }, [patches, [own]])).toBeNull();
    expect(isChanged(played, own)).toBe(true);
  });
  it('is one with another knob, pedal or instrument, not one with another name', () => {
    expect(isChanged({ ...own, dirt: { ...own.dirt, kind: 'fuzz' } }, own)).toBe(true);
    expect(isChanged({ ...own, shape: { ...own.shape, low: own.shape.low + 0.1 } }, own)).toBe(true);
    expect(isChanged({ ...own, bypass: { ...own.bypass, echo: true } }, own)).toBe(true);
    expect(isChanged({ ...own, layers: bass.layers }, own)).toBe(true);
    expect(isChanged({ ...own, name: 'Other' }, own)).toBe(false);
  });
  it('is not one that only went through the core, which keeps fewer digits', () => {
    const macros = own.macros.map(Math.fround) as Patch['macros'];
    expect(isChanged({ ...own, macros }, own)).toBe(false);
  });
});

describe('the drawn neck', () => {
  const TUNING = [64, 59, 55, 50, 45, 40];
  const setup = (change: Partial<NeckSetup> = {}): NeckSetup => ({
    tuning: TUNING,
    transpose: 0,
    fingers: [],
    placeOf: (key) => ({ string: 1, fret: key - 64 }),
    ...change,
  });
  /** What the engine says while these strings ring: fret, bend, and the keys that are heard. */
  const status = (strings: Record<number, [fret: number, bend: number]>, keys: number[]) => {
    const now = emptyStatus();
    for (const [string, [fret, bend]] of Object.entries(strings)) {
      Object.assign(now.strings[Number(string) - 1]!, { on: true, fret, bend, key: TUNING[Number(string) - 1]! + fret, level: 1 });
    }
    for (const key of keys) now.keys[key >> 5] = (now.keys[key >> 5]! | (1 << (key & 31))) >>> 0;
    return now;
  };

  it('shows a bent string once, not a second time at the fret it was bent to', () => {
    // The G string at fret 5 is a C, bent up to D: that is the key the engine reports.
    const notes = notesOnNeck(status({ 3: [5, 2] }, [62]), setup());
    expect(notes).toMatchObject([{ string: 3, fret: 5, bend: 2, key: 60 }]);
  });
  it('shows it once wherever the bend is, also halfway between two keys', () => {
    for (let bend = -3; bend <= 3; bend += 0.05) {
      for (const heard of [Math.floor(60 + bend + 0.45), Math.ceil(60 + bend - 0.45)]) {
        expect(notesOnNeck(status({ 3: [5, bend] }, [heard]), setup()), `${bend} ${heard}`).toHaveLength(1);
      }
    }
  });
  it('still shows what a keyboard plays beside it', () => {
    expect([...keysOf(60, 0.1)]).toEqual([60]);
    const notes = notesOnNeck(status({ 3: [5, 0.1] }, [60, 61, 66]), setup());
    expect(notes.map(({ string, key }) => [string, key])).toEqual([[3, 60], [0, 61], [0, 66]]);
  });
  it('shows a finger that bends or has slid once as well', () => {
    const fingers = [null, null, null, { from: 5, fret: 7, bend: 1.5 }];
    const notes = notesOnNeck(status({}, [62, 63]), setup({ fingers }));
    expect(notes).toMatchObject([{ string: 3, fret: 7, bend: 1.5, touched: true }]);
  });
});

describe('recordings on their way', () => {
  const recorded = (...instruments: string[]): Patch => ({
    ...keys,
    layers: instruments.map((instrument) => ({
      ...keys.layers[0]!,
      voice: { type: 'sampled', instrument, softness: 0, swell: 0, noise: 0.5, size: 0.5 } satisfies VoiceParams,
    })),
  });
  const states = (all: Record<string, InstrumentState>) => new Map(Object.entries(all));

  it('show how much is there, over all instruments of the sound', () => {
    const half = states({ grand: { state: 'loading', share: 0.5 }, strings: { state: 'ready' } });
    expect(loadingShare(recorded('grand'), half)).toBe(0.5);
    expect(loadingShare(recorded('grand', 'strings'), half)).toBe(0.75);
  });
  it('are no news when they are there, missing, or not wanted', () => {
    expect(loadingShare(keys, new Map())).toBeNull();
    expect(loadingShare(recorded('grand'), states({ grand: { state: 'ready' } }))).toBeNull();
    expect(loadingShare(recorded('grand'), states({ grand: { state: 'missing' } }))).toBeNull();
    expect(loadingShare(recorded('grand'), states({ grand: { state: 'failed', reason: 'x' } }))).toBeNull();
  });
  it('count as waiting for the sound that plays, even before they are started on', () => {
    expect(loadingShare(recorded('grand'), new Map())).toBeNull();
    expect(loadingShare(recorded('grand'), new Map(), true)).toBe(0);
  });
});
