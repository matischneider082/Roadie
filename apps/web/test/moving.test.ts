/** Songs and settings from the time when the app had other names. This file keeps those names. */
import { IDBFactory } from 'fake-indexeddb';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { bringOver } from '../src/core/moving';
import { Storage as Songs } from '../src/core/storage';

class Pocket {
  readonly values = new Map<string, string>();
  get length(): number {
    return this.values.size;
  }
  key = (i: number): string | null => [...this.values.keys()][i] ?? null;
  getItem = (key: string): string | null => this.values.get(key) ?? null;
  setItem = (key: string, value: string): void => void this.values.set(key, value);
  removeItem = (key: string): void => void this.values.delete(key);
}

let pocket: Pocket;
/** Caches, with the addresses of what is in them. */
let shelves: Map<string, Set<string>>;

beforeEach(() => {
  pocket = new Pocket();
  shelves = new Map();
  vi.stubGlobal('indexedDB', new IDBFactory());
  vi.stubGlobal('localStorage', pocket);
  vi.stubGlobal('location', { hash: '' });
  vi.stubGlobal('caches', {
    keys: async () => [...shelves.keys()],
    delete: async (name: string) => shelves.delete(name),
    open: async (name: string) => {
      if (!shelves.has(name)) shelves.set(name, new Set());
      const shelf = shelves.get(name)!;
      return { keys: async () => [...shelf].map((url) => ({ url })), delete: async ({ url }: { url: string }) => shelf.delete(url) };
    },
  });
});
afterEach(() => void vi.unstubAllGlobals());

const finished = <T,>(request: IDBRequest<T>): Promise<T> =>
  new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

/** What the version of that name leaves behind. */
async function before(old: string, songs: Record<string, string>, values: Record<string, string> = {}): Promise<void> {
  const request = indexedDB.open(old, 1);
  request.onupgradeneeded = () => {
    for (const name of ['songs', 'projects', 'values']) request.result.createObjectStore(name);
  };
  const database = await finished(request);
  const all = database.transaction(['songs', 'projects', 'values'], 'readwrite');
  Object.entries(songs).forEach(([id, text], i) => {
    all.objectStore('songs').put({ id, name: `Song ${id}`, savedAt: 1000 + i }, id);
    all.objectStore('projects').put(text, id);
  });
  for (const [key, value] of Object.entries(values)) all.objectStore('values').put(value, key);
  await new Promise((resolve) => (all.oncomplete = resolve));
  database.close();
}

async function everythingIn(name: string): Promise<unknown> {
  const database = await finished(indexedDB.open(name));
  const all = database.transaction(['songs', 'projects', 'values']);
  const read = ['songs', 'projects', 'values'].map(async (store) => [await finished(all.objectStore(store).getAllKeys()), await finished(all.objectStore(store).getAll())]);
  const found = await Promise.all(read);
  database.close();
  return found;
}

const names = async (): Promise<(string | undefined)[]> => (await indexedDB.databases()).map(({ name }) => name);

/** What is in the pocket and was not there before. */
const added = (before: Map<string, string>): Record<string, string> => Object.fromEntries([...pocket.values].filter(([key]) => !before.has(key)));

test.each(['rhoadie', 'claude-midi'])('songs and settings come over once from %s, and the old ones stay as they were', async (name) => {
  await before(name, { a: '{"a":1}', b: '{"b":2}' }, { settings: '{"own":"sounds"}', 'last-song': 'b' });
  pocket.setItem(`${name}.port`, 'Jamstik');
  pocket.setItem(`${name}-ai`, '{"provider":"claude"}');
  pocket.setItem(`${name}-ai-key-claude`, 'not-a-real-key');
  pocket.setItem(`${name}.opening`, 'a');
  // It says how far Rhoadie had got, which is not how far this has.
  pocket.setItem(`${name}.moved-in`, 'done');
  pocket.setItem('somebody.else', 'x');
  const old = await everythingIn(name);
  const oldPocket = new Map(pocket.values);

  expect(await bringOver()).toBe(true);
  expect(await everythingIn(name)).toEqual(old);
  // Songs and settings are copied, a key is moved: it is only in one place.
  expect(pocket.getItem(`${name}-ai-key-claude`)).toBeNull();
  oldPocket.delete(`${name}-ai-key-claude`);
  for (const [key, value] of oldPocket) expect(pocket.getItem(key)).toBe(value);
  expect(added(oldPocket)).toEqual({
    'roadie.port': 'Jamstik',
    'roadie-ai': '{"provider":"claude"}',
    'roadie-ai-key-claude': 'not-a-real-key',
    'roadie.moved-in': 'here',
  });

  // The app's own storage understands it.
  const songs = new Songs();
  expect((await songs.listSongs()).map(({ id }) => id)).toEqual(['b', 'a']);
  expect(await songs.loadSong('a')).toBe('{"a":1}');
  expect(await songs.getValue('settings')).toBe('{"own":"sounds"}');
  await songs.deleteSong('a');
  await songs.close();

  expect(await bringOver(), 'the page loads again only once').toBe(false);
  const later = new Songs();
  expect((await later.listSongs()).map(({ id }) => id), 'a deleted song does not come back').toEqual(['b']);
  await later.close();
});

test('where there was a Rhoadie nothing older is looked at', async () => {
  // Rhoadie had brought both songs over. One was changed there since, and one deleted.
  await before('claude-midi', { a: 'as it was', b: 'deleted' }, { settings: 'older', 'last-song': 'b' });
  await before('rhoadie', { a: 'changed', c: 'new' }, { settings: 'newer' });
  pocket.setItem('claude-midi.port', 'older');
  pocket.setItem('claude-midi.surface', 'keys');
  pocket.setItem('claude-midi-ai-key-gemini', 'not-a-real-key');
  pocket.setItem('rhoadie.port', 'newer');
  const old = await everythingIn('claude-midi');
  const oldPocket = new Map(pocket.values);

  expect(await bringOver()).toBe(true);
  expect(added(oldPocket)).toEqual({ 'roadie.port': 'newer', 'roadie.moved-in': 'here' });
  for (const [key, value] of oldPocket) expect(pocket.getItem(key)).toBe(value);
  const songs = new Songs();
  expect((await songs.listSongs()).map(({ id }) => id)).toEqual(['c', 'a']);
  expect(await songs.loadSong('a')).toBe('changed');
  expect(await songs.getValue('settings')).toBe('newer');
  expect(await songs.getValue('last-song')).toBeUndefined();
  await songs.close();
  expect(await everythingIn('claude-midi')).toEqual(old);
});

test('an emptied Rhoadie does not bring back what is older', async () => {
  await before('claude-midi', { a: 'old' });
  // The first thing Rhoadie ever wrote.
  pocket.setItem('rhoadie.moved-in', 'here');
  expect(await bringOver()).toBe(false);
  expect(await names()).toEqual(['claude-midi']);
  expect(pocket.getItem('roadie.moved-in')).toBe('here');
});

test('whatever is here already stays', async () => {
  await before('rhoadie', { a: 'old', b: 'old' }, { settings: 'old' });
  pocket.setItem('rhoadie.port', 'old');
  pocket.setItem('roadie.port', 'new');
  pocket.setItem('rhoadie-ai-key-claude', 'old');
  pocket.setItem('roadie-ai-key-claude', 'new');
  const songs = new Songs();
  await songs.saveSong({ id: 'a', name: 'New', savedAt: 5000 }, 'new');
  await songs.setValue('settings', 'new');
  expect(await bringOver()).toBe(true);
  expect(await songs.loadSong('a')).toBe('new');
  expect(await songs.loadSong('b')).toBe('old');
  expect(await songs.getValue('settings')).toBe('new');
  expect(pocket.getItem('roadie.port')).toBe('new');
  expect(pocket.getItem('roadie-ai-key-claude')).toBe('new');
  expect(pocket.getItem('rhoadie-ai-key-claude'), 'it is another one').toBe('old');
  await songs.close();
});

test('a new player notices nothing, and no empty database is made', async () => {
  expect(await bringOver()).toBe(false);
  expect(await names()).toEqual([]);
  expect(pocket.getItem('roadie.moved-in')).toBe('here');
});

test('a guest is left alone', async () => {
  await before('rhoadie', { a: 'old' });
  vi.stubGlobal('location', { hash: '#join=0123456789abcdef0123456789abcdef' });
  expect(await bringOver()).toBe(false);
  expect(pocket.values.size).toBe(0);
  expect(await names()).toEqual(['rhoadie']);
});

test('when it does not work half way, the next start does the rest', async () => {
  await before('rhoadie', { a: 'old', b: 'old' });
  await before('claude-midi', { older: 'older' });
  pocket.setItem('rhoadie.port', 'Jamstik');
  pocket.setItem('rhoadie-ai-key-claude', 'not-a-real-key');
  pocket.setItem('rhoadie.surface', 'keys');
  const warned = vi.spyOn(console, 'warn').mockImplementation(() => {});
  const put = pocket.setItem;
  const full = vi.spyOn(pocket, 'setItem').mockImplementation((key, value) => {
    if (key !== 'roadie.port') throw new Error('full');
    put(key, value);
  });
  expect(await bringOver()).toBe(false);
  expect(warned).toHaveBeenCalled();
  expect(pocket.getItem('rhoadie-ai-key-claude'), 'not lost on the way').toBe('not-a-real-key');
  full.mockRestore();
  warned.mockRestore();

  // The player goes on with what is there.
  const songs = new Songs();
  await songs.saveSong({ id: 'a', name: 'New', savedAt: 5000 }, 'new');
  pocket.setItem('roadie.port', 'another');
  expect(await bringOver()).toBe(true);
  expect(await songs.loadSong('a')).toBe('new');
  expect((await songs.listSongs()).map(({ id }) => id)).toEqual(['a', 'b']);
  await songs.close();
  expect(pocket.getItem('roadie.port')).toBe('another');
  expect(pocket.getItem('roadie.surface')).toBe('keys');
  expect(pocket.getItem('roadie-ai-key-claude')).toBe('not-a-real-key');
  expect(pocket.getItem('rhoadie-ai-key-claude')).toBeNull();
  expect(await bringOver()).toBe(false);
});

test('songs that could not be copied at first are said to be missing, and what came since does not hide them', async () => {
  const settings = (...sounds: object[]) => JSON.stringify({ version: 1, input: {}, mappings: [], mySounds: sounds });
  const [ours, both, since] = ['ours', 'both', 'since'].map((name) => ({ id: `my-${name}`, name }));
  await before('rhoadie', { a: 'old' }, { settings: JSON.stringify({ ...JSON.parse(settings(ours!, both!)), input: { mode: 'x' } }), 'last-song': 'a' });
  pocket.setItem('rhoadie.port', 'Jamstik');
  const old = await everythingIn('rhoadie');
  const warned = vi.spyOn(console, 'warn').mockImplementation(() => {});
  const failed = vi.fn();
  // The disk is full: the new database cannot be made.
  const real = indexedDB.open.bind(indexedDB);
  const full = vi.spyOn(indexedDB, 'open').mockImplementation((name, version) => {
    if (name === 'roadie') throw new Error('full');
    return real(name, version);
  });
  for (let start = 1; start <= 2; start++) {
    expect(await bringOver(failed)).toBe(false);
    expect(failed).toHaveBeenCalledTimes(start);
    expect(pocket.getItem('roadie.moved-in')).toBe('waiting');
  }
  full.mockRestore();
  warned.mockRestore();

  // The player goes on with an empty app.
  const songs = new Songs();
  await songs.saveSong({ id: 'n', name: 'New', savedAt: 5000 }, 'new');
  await songs.setValue('settings', settings(both!, since!));
  await songs.setValue('last-song', 'n');
  expect(await bringOver(failed)).toBe(true);
  expect(failed).toHaveBeenCalledTimes(2);
  expect((await songs.listSongs()).map(({ id }) => id)).toEqual(['n', 'a']);
  expect(await songs.getValue('last-song')).toBe('n');
  expect(JSON.parse((await songs.getValue('settings'))!)).toEqual({ version: 1, input: { mode: 'x' }, mappings: [], mySounds: [ours, both, since] });
  expect(pocket.getItem('roadie.port')).toBe('Jamstik');
  await songs.close();
  expect(await everythingIn('rhoadie')).toEqual(old);
  expect(await bringOver(failed)).toBe(false);
});

test('a new player is not told that something is missing', async () => {
  const warned = vi.spyOn(console, 'warn').mockImplementation(() => {});
  vi.spyOn(indexedDB, 'open').mockImplementation(() => {
    throw new Error('not in this browser');
  });
  const failed = vi.fn();
  expect(await bringOver(failed)).toBe(false);
  expect(failed).not.toHaveBeenCalled();
  warned.mockRestore();
});

test('old copies of the app itself go at the start after, and nothing else does', async () => {
  const ours = ['claude-midi-0123456789ab', 'rhoadie-0123456789ab', 'cm-instruments'];
  const stay = ['rh-instruments', 'roadie-0123456789ab', 'claude-midi-notes', 'rhoadie-notes'];
  for (const name of [...ours, ...stay]) shelves.set(name, new Set());
  // The website has moved. While somebody develops the app, its address is still the same.
  const old = 'https://example.org/rhoadie/play/instruments/flute.rhpack?kept';
  const now = ['https://example.org/Roadie/play/instruments/flute.rhpack?kept', 'http://localhost:5199/instruments/rhoadie.rhpack?kept'];
  shelves.set('rh-instruments', new Set([old, ...now]));
  await bringOver();
  expect(shelves.size).toBe(7);
  await bringOver();
  expect([...shelves.keys()]).toEqual(stay);
  expect([...shelves.get('rh-instruments')!]).toEqual(now);
  expect(pocket.getItem('roadie.moved-in')).toBe('done');
});

test('where no instrument is kept, no empty place for them is made', async () => {
  await bringOver();
  await bringOver();
  expect(shelves.size).toBe(0);
  expect(pocket.getItem('roadie.moved-in')).toBe('done');
});
