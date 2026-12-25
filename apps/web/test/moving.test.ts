/** Songs and settings from the time of the old name. This file keeps the old names. */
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
let shelves: Set<string>;

beforeEach(() => {
  pocket = new Pocket();
  shelves = new Set();
  vi.stubGlobal('indexedDB', new IDBFactory());
  vi.stubGlobal('localStorage', pocket);
  vi.stubGlobal('location', { hash: '' });
  vi.stubGlobal('caches', { keys: async () => [...shelves], delete: async (name: string) => shelves.delete(name) });
});
afterEach(() => void vi.unstubAllGlobals());

const finished = <T,>(request: IDBRequest<T>): Promise<T> =>
  new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

/** What the version from before leaves behind. */
async function before(songs: Record<string, string>, values: Record<string, string> = {}): Promise<void> {
  const request = indexedDB.open('claude-midi', 1);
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

test('songs and settings come over once, and the old ones stay as they were', async () => {
  await before({ a: '{"a":1}', b: '{"b":2}' }, { settings: '{"own":"sounds"}', 'last-song': 'b' });
  pocket.setItem('claude-midi.port', 'Jamstik');
  pocket.setItem('claude-midi-ai', '{"provider":"claude"}');
  pocket.setItem('claude-midi-ai-key-claude', 'not-a-real-key');
  pocket.setItem('claude-midi.opening', 'a');
  pocket.setItem('somebody.else', 'x');
  const old = await everythingIn('claude-midi');
  const oldPocket = new Map(pocket.values);

  expect(await bringOver()).toBe(true);
  expect(await everythingIn('claude-midi')).toEqual(old);
  // Songs and settings are copied, a key is moved: it is only in one place.
  expect(pocket.getItem('claude-midi-ai-key-claude')).toBeNull();
  oldPocket.delete('claude-midi-ai-key-claude');
  for (const [key, value] of oldPocket) expect(pocket.getItem(key)).toBe(value);
  expect(Object.fromEntries([...pocket.values].filter(([key]) => !oldPocket.has(key)))).toEqual({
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

test('whatever is here already stays', async () => {
  await before({ a: 'old', b: 'old' }, { settings: 'old' });
  pocket.setItem('claude-midi.port', 'old');
  pocket.setItem('roadie.port', 'new');
  pocket.setItem('claude-midi-ai-key-claude', 'old');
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
  expect(pocket.getItem('claude-midi-ai-key-claude'), 'it is another one').toBe('old');
  await songs.close();
});

test('a new player notices nothing, and no empty database is made', async () => {
  expect(await bringOver()).toBe(false);
  expect(await names()).toEqual([]);
  expect(pocket.getItem('roadie.moved-in')).toBe('here');
});

test('a guest is left alone', async () => {
  await before({ a: 'old' });
  vi.stubGlobal('location', { hash: '#join=0123456789abcdef0123456789abcdef' });
  expect(await bringOver()).toBe(false);
  expect(pocket.values.size).toBe(0);
  expect(await names()).toEqual(['claude-midi']);
});

test('when it does not work, the next start tries again', async () => {
  await before({ a: 'old' });
  const warned = vi.spyOn(console, 'warn').mockImplementation(() => {});
  const full = vi.spyOn(pocket, 'setItem').mockImplementation(() => {
    throw new Error('full');
  });
  expect(await bringOver()).toBe(false);
  expect(warned).toHaveBeenCalled();
  full.mockRestore();
  warned.mockRestore();
  pocket.setItem('claude-midi.port', 'x');
  expect(await bringOver()).toBe(true);
});

test('old copies of the app itself go at the start after, and nothing else does', async () => {
  shelves = new Set(['claude-midi-0123456789ab', 'cm-instruments', 'rh-instruments', 'roadie-0123456789ab', 'claude-midi-notes']);
  await bringOver();
  expect(shelves.size).toBe(5);
  await bringOver();
  expect([...shelves]).toEqual(['rh-instruments', 'roadie-0123456789ab', 'claude-midi-notes']);
  expect(pocket.getItem('roadie.moved-in')).toBe('done');
});
