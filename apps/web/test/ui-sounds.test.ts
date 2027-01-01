/** The sound browser's decisions, and what its buttons do to a real session. */
import { describe, expect, it } from 'vitest';
import { barTicks } from '../src/core/music';
import type { Patch, VoiceParams } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { emptyStatus } from '../src/core/status';
import type { InstrumentState } from '../src/core/studio';
import type { Station } from '../src/core/types/Station';
import { addDrummer } from '../src/ui/play/addDrummer';
import { indexSounds, isSpelled, searchSounds } from '../src/ui/play/findSounds';
import { readPlayed, withPlayed } from '../src/ui/play/lately';
import { questionFor } from '../src/ui/play/MoveSounds';
import { keysOf, notesOnNeck, type NeckSetup } from '../src/ui/play/neckNotes';
import { aboutSound, absentIn, isChanged, KINDS, loadingShare, partOf, shelfAfter, shelfOf, soundAfter, stationRows, usualSound, type Stock } from '../src/ui/play/shelves';
import { unheard } from '../src/ui/play/SoundLine';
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

  it('stay with My sounds for what was played lately, which stands there too', () => {
    expect(shelfAfter('mine', bass, stock([], [own]), [bass.id])).toBe('mine');
    expect(shelfAfter('keys', bass, stock([], [own]), [bass.id])).toBe('bass');
  });
});

describe('the sound after this one', () => {
  const of = (kind: string) => patches.filter(({ category }) => category === kind).map(({ id }) => id);
  const after = (id: string, step: 1 | -1, open: Parameters<typeof soundAfter>[2] = null) =>
    soundAfter(patches.find((patch) => patch.id === id)!, step, open, stock());

  it('is the next one in the list, and at the end of a kind the first of the next kind', () => {
    const [first, second] = of('keys');
    expect(after(first!, 1)).toBe(second);
    expect(after(second!, -1)).toBe(first);
    expect(after(of('keys').at(-1)!, 1)).toBe(of('organ')[0]);
    expect(after(of('organ')[0]!, -1)).toBe(of('keys').at(-1));
    expect(after(of('leads').at(-1)!, 1)).toBe(first);
  });
  it('passes every sound of every kind once, in the order of the shelves', () => {
    const order = KINDS.filter((kind) => kind !== 'drums').flatMap(of);
    const met = order.reduce<string[]>((had) => [...had, after(had.at(-1)!, 1)], [order[0]!]);
    expect(met).toEqual([...order, order[0]]);
  });
  it('stays with the drums for a drummer', () => {
    expect(after(of('drums').at(-1)!, 1)).toBe(of('drums')[0]);
    expect(after(of('drums')[0]!, -1)).toBe(of('drums').at(-1));
  });
  it('goes round what the player kept, and round a station, for as long as that is open', () => {
    const open = { shelf: 'mine', sounds: ['my-own', bass.id, keys.id] } as const;
    expect(after(bass.id, 1, open)).toBe(keys.id);
    expect(after(keys.id, 1, open)).toBe('my-own');
    expect(after(of('organ')[0]!, 1, open)).toBe(of('organ')[1]);
    expect(after(bass.id, 1, { shelf: 'bass', sounds: [bass.id] })).toBe(of('bass')[1]);
  });
  it('is the first of its kind after a sound that stands nowhere', () => {
    const idea = { ...bass, id: 'an-idea' };
    expect(soundAfter(idea, 1, null, stock())).toBe(of('bass')[0]);
    expect(soundAfter(idea, -1, null, stock())).toBe(of('bass').at(-1));
  });
});

describe('what a sound says about itself', () => {
  it('is for an own one what it was made from, as long as it has no words of its own', () => {
    const own: Patch = { ...keys, id: 'mine-1', name: 'Rehearsal lead' };
    expect(aboutSound(keys, stock([], [own]))).toBe(keys.blurb);
    expect(aboutSound(own, stock([], [own]))).toBe(`Made from ${keys.name}.`);
    expect(aboutSound({ ...own, blurb: 'For the second verse' }, stock([], [own]))).toBe('For the second verse');
    expect(aboutSound(own, stock())).toBe(keys.blurb);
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

describe('finding a sound', () => {
  const { instruments } = session().catalog();
  const own: Patch = { ...keys, id: 'my-dusty-tape-1', name: 'Dusty tape', blurb: '' };
  const index = indexSounds(stock([], [own]), instruments);
  const find = (typed: string) => searchSounds(index, typed);

  it('shows all of them in the order of the shelves until something is typed', () => {
    const { found, isSure } = find('  ');
    expect(found.map(({ sound }) => sound.id)).toEqual([own.id, ...KINDS.flatMap((kind) => patches.filter(({ category }) => category === kind).map(({ id }) => id))]);
    expect(isSure).toBe(false);
  });
  it('finds each by its name, before all others', () => {
    for (const { name } of [own, ...patches]) expect([name, find(name).found[0]?.sound.name]).toEqual([name, name]);
  });
  it('finds them by what they are, which is seldom in their names', () => {
    for (const { id, name } of instruments) {
      const having = patches.filter(({ layers }) => layers.some(({ voice }) => voice.type === 'sampled' && voice.instrument === id));
      const found = find(name).found.map(({ sound }) => sound.id);
      expect([name, having.filter((sound) => !found.includes(sound.id))]).toEqual([name, []]);
    }
    expect(find('guitar').found.filter(({ sound }) => sound.category === 'guitar')).toHaveLength(patches.filter(({ category }) => category === 'guitar').length);
  });
  it('wants every word, in any order, and forgives a slip without being sure of it', () => {
    const [first, last] = keys.name.toLowerCase().split(' ') as [string, string];
    expect(find(`${last} ${first}`).found[0]!.sound.id).toBe(keys.id);
    expect(find(`${first} qqqq`).found).toEqual([]);
    expect(find('guitar').isSure).toBe(true);
    expect(find('guitra')).toMatchObject({ isSure: false });
    expect(find('guitra').found.length).toBeGreaterThan(0);
  });
  it('knows a word that is only like another one from one that is spelled out', () => {
    expect(isSpelled('blue mo', 'Blue Morning')).toBe(true);
    expect(isSpelled('blew mo', 'Blue Morning')).toBe(false);
  });
});

describe('what was played lately', () => {
  it('has the newest first, each once, and no more than one can take in', () => {
    expect(withPlayed(['a', 'b', 'c'], 'c')).toEqual(['c', 'a', 'b']);
    expect(withPlayed(['1', '2', '3', '4', '5', '6', '7', '8'], '9')).toEqual(['9', '1', '2', '3', '4', '5', '6', '7']);
  });
  it('begins anew when what was remembered cannot be read', () => {
    expect(readPlayed('["a","b"]')).toEqual(['a', 'b']);
    for (const text of [null, '', '{', '{"a":1}', 'null', '7']) expect(readPlayed(text)).toEqual([]);
    expect(readPlayed('["a",7,null,"b"]')).toEqual(['a', 'b']);
  });
});

describe('a track that cannot be heard', () => {
  const tracks = () => {
    const at = session();
    for (const preset of [keys.id, bass.id, bass.id]) at.dispatch({ type: 'addTrack', preset });
    return at.view.project.tracks;
  };
  const mixed = (changes: { mute?: boolean; solo?: boolean }[]) => tracks().map((track, i) => ({ ...track, mix: { ...track.mix, ...changes[i] } }));

  it('says why, and how to hear it again', () => {
    const [first, ...others] = mixed([{ mute: true }]);
    expect(unheard([first!, ...others], first!)).toMatchObject({ why: 'This track is muted.', way: 'Unmute', deeds: [{ track: first!.id, mix: { mute: false } }] });
    expect(unheard([first!, ...others], others[0]!)).toBeNull();
  });
  it('ends every solo at once, and is not said to be silent while it is on solo itself', () => {
    const all = mixed([{}, { solo: true }, { solo: true }]);
    expect(unheard(all, all[0]!)!.deeds.map((deed) => 'track' in deed && deed.track)).toEqual([all[1]!.id, all[2]!.id]);
    expect(unheard(all, all[0]!)!.why).toBe(`${all[1]!.name} is on solo, so this track is silent.`);
    expect(unheard(all, all[1]!)).toBeNull();
  });
});

describe('opening a file with sounds', () => {
  it('says how many come in, and what happens to the settings', () => {
    expect(questionFor(1)).toBe('Add 1 sound? Your MIDI settings are replaced.');
    expect(questionFor(12)).toBe('Add 12 sounds? Your MIDI settings are replaced.');
    expect(questionFor(0)).toBe('There are no sounds in this file. Replace your MIDI settings with those in it?');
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
  it('are said to be absent once it is known, and why, first of all one that can be asked for again', () => {
    const both = recorded('grand', 'strings');
    expect(absentIn(both, new Map())).toBeNull();
    expect(absentIn(both, states({ grand: { state: 'loading', share: 0.5 }, strings: { state: 'ready' } }))).toBeNull();
    expect(absentIn(both, states({ grand: { state: 'ready' }, strings: { state: 'missing' } }))).toEqual({ id: 'strings', why: 'none' });
    expect(absentIn(both, states({ grand: { state: 'failed', reason: 'x', isFinal: true } }))).toEqual({ id: 'grand', why: 'noRoom' });
    expect(absentIn(both, states({ grand: { state: 'missing' }, strings: { state: 'failed', reason: 'x' } }))).toEqual({ id: 'strings', why: 'brokeOff' });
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
