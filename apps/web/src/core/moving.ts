/**
 * Brings songs, sounds and settings over from the time when Roadie had another name. At first it was called
 * Claude MIDI, then Rhoadie. This browser knew them under those names, which are in this file on purpose.
 *
 * Everything comes from the latest name that was used in this browser, in one step. Rhoadie took over what it
 * found of Claude MIDI. So where there was a Rhoadie, nothing older is looked at.
 *
 * What the player has made is only read there, never changed or deleted. Only keys for AI services move,
 * because a copy that nobody knows of would still be there after "Forget". It happens once, before the app
 * looks for anything of its own. If it does not work, the app opens without it and the next start tries
 * again.
 */

/** The latest first. The database of that time was called this, and the settings began with it. */
const OLD_NAMES = ['rhoadie', 'claude-midi'] as const;
type OldName = (typeof OLD_NAMES)[number];
const NAME = 'roadie';
/** Where the guitar set-up, learned pedals and own sounds are among the `values`, see `library.ts`. */
const SETTINGS = 'settings';

/** The same in all of them, see `storage.ts`. */
const STORES = ['songs', 'projects', 'values'] as const;
/**
 * Says how far this has got: `waiting` when the songs could not be copied, `here` after copying, `done` when the
 * old copies of our own files are gone too.
 */
const PROGRESS = 'roadie.moved-in';
/** For the player, when it did not work. */
export const NOT_HERE_YET =
  'Your songs from before could not be brought over. They are still in this browser, and Roadie tries again the next time you open it.';
/**
 * Settings that stay behind: how far Rhoadie had got with the same, and a song that did not open. The next
 * start finds out about that one by itself.
 */
const NOT_NEEDED = /\.(moved-in|opening)$/;

/** Copies of the app's own files, and the recorded instruments of the oldest version. */
const OLD_CACHES = /^((rhoadie|claude-midi)-[0-9a-f]{12}|cm-instruments)$/;
/** Recorded instruments are still kept in this one, see `packs.ts`, but by the address they came from. */
const INSTRUMENTS = 'rh-instruments';
const OLD_ADDRESS = /^\/rhoadie\//i;

/**
 * True when something came over. Settings are read while the page loads, which is before this can run, so the
 * page then has to load once more. `failed` is called when there is something that could not come.
 */
export async function bringOver(failed: () => void = () => {}): Promise<boolean> {
  // Guests are in somebody else's song. Loading again would also lose the secret of their link.
  if (/^#join=/.test(globalThis.location?.hash ?? '')) return false;
  let progress: string | null;
  try {
    progress = localStorage.getItem(PROGRESS);
  } catch {
    // A browser that keeps nothing has nothing to bring either.
    return false;
  }
  if (progress === 'here') await tidyUp();
  if (progress !== null && progress !== 'waiting') return false;
  try {
    const copied = await copyEverything(progress === 'waiting', failed);
    localStorage.setItem(PROGRESS, 'here');
    return copied > 0;
  } catch (error) {
    console.warn('Songs and settings from before could not be brought over', error);
    return false;
  }
}

/** Returns how much was copied. `again` when an earlier start could not copy the songs. */
async function copyEverything(again: boolean, failed: () => void): Promise<number> {
  for (const old of OLD_NAMES) {
    const settings = settingsOf(old);
    let database: IDBDatabase | null = null;
    try {
      database = await openOld(old);
      // It was never called that here.
      if (!database && settings.length === 0) continue;
      const songs = database ? await copyDatabase(database, again) : 0;
      // From here on only settings are missing, and what the player changes from now on is newer.
      if (again) localStorage.removeItem(PROGRESS);
      return songs + copySettings(old, settings);
    } catch (error) {
      if (database || settings.length > 0) failed();
      throw error;
    }
  }
  return 0;
}

/** `rhoadie.port` or `rhoadie-ai`, for example. */
function settingsOf(old: OldName): string[] {
  const names = Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i) ?? '');
  return names.filter((name) => name.startsWith(`${old}.`) || name.startsWith(`${old}-`));
}

function copySettings(old: OldName, settings: string[]): number {
  let copied = 0;
  for (const setting of settings) {
    const value = localStorage.getItem(setting);
    if (NOT_NEEDED.test(setting) || value === null) continue;
    const now = NAME + setting.slice(old.length);
    // Whatever is here already is newer.
    if (localStorage.getItem(now) === null) {
      localStorage.setItem(now, value);
      copied++;
    }
    // Another key than the one here is not ours to throw away.
    if (setting.startsWith(`${old}-ai-key-`) && localStorage.getItem(now) === value) localStorage.removeItem(setting);
  }
  return copied;
}

interface Entry {
  store: (typeof STORES)[number];
  key: IDBValidKey;
  value: unknown;
}

async function copyDatabase(old: IDBDatabase, again: boolean): Promise<number> {
  try {
    const entries = await readAll(old).finally(() => old.close());
    if (entries.length === 0) return 0;
    const now = await openNew();
    return await addMissing(now, entries, again).finally(() => now.close());
  } catch (error) {
    // The app opens without them and soon keeps settings of its own, which must not hide the old ones for good.
    localStorage.setItem(PROGRESS, 'waiting');
    throw error;
  }
}

/** Null when there is none. Asking for it must not make an empty one. */
function openOld(name: OldName): Promise<IDBDatabase | null> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(name);
    let missing = false;
    request.onupgradeneeded = () => {
      missing = true;
      request.transaction?.abort();
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => (missing ? resolve(null) : reject(request.error));
  });
}

function openNew(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(NAME, 1);
    request.onupgradeneeded = () => {
      for (const name of STORES) request.result.createObjectStore(name);
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

function readAll(database: IDBDatabase): Promise<Entry[]> {
  const there = STORES.filter((name) => database.objectStoreNames.contains(name));
  if (there.length === 0) return Promise.resolve([]);
  return new Promise((resolve, reject) => {
    const entries: Entry[] = [];
    const transaction = database.transaction(there, 'readonly');
    for (const store of there) {
      const request = transaction.objectStore(store).openCursor();
      request.onsuccess = () => {
        const cursor = request.result;
        if (!cursor) return;
        entries.push({ store, key: cursor.key, value: cursor.value });
        cursor.continue();
      };
    }
    transaction.oncomplete = () => resolve(entries);
    transaction.onabort = () => reject(transaction.error);
  });
}

/**
 * All of them or, when the browser runs out of space, none. Returns how many were missing. When this is not the
 * first try, the settings here are only from the time in between, so the old ones are taken up into them.
 */
function addMissing(database: IDBDatabase, entries: Entry[], again: boolean): Promise<number> {
  return new Promise((resolve, reject) => {
    let added = 0;
    const transaction = database.transaction([...STORES], 'readwrite');
    for (const { store, key, value } of entries) {
      const target = transaction.objectStore(store);
      const known: IDBRequest<unknown> = target.get(key);
      known.onsuccess = () => {
        const isSettings = store === 'values' && key === SETTINGS;
        if (known.result !== undefined && !(again && isSettings)) return;
        target.put(known.result === undefined ? value : withSoundsOf(value, known.result), key);
        added++;
      };
    }
    transaction.oncomplete = () => resolve(added);
    transaction.onabort = () => reject(transaction.error);
  });
}

/** The old guitar set-up and learned pedals, with the own sounds of both. The core gives every sound a free name. */
function withSoundsOf(old: unknown, now: unknown): unknown {
  try {
    const [settings, since] = [old, now].map((text) => JSON.parse(String(text)) as { mySounds?: unknown[] });
    const all = new Map([...(settings!.mySounds ?? []), ...(since!.mySounds ?? [])].map((sound) => [JSON.stringify(sound), sound]));
    return JSON.stringify({ ...settings, mySounds: [...all.values()] });
  } catch {
    return now;
  }
}

/**
 * Lets go of the old copies of the app's own files and of recorded instruments, which are hundreds of megabytes
 * and come from the network again. Only the next time the page loads, once everything has come over.
 */
async function tidyUp(): Promise<void> {
  try {
    if (typeof caches !== 'undefined') {
      const names = await caches.keys();
      await Promise.all(names.filter((name) => OLD_CACHES.test(name)).map((name) => caches.delete(name)));
      // Asking for one that is not there would make it.
      if (names.includes(INSTRUMENTS)) await forgetOldAddress(await caches.open(INSTRUMENTS));
    }
    localStorage.setItem(PROGRESS, 'done');
  } catch {
    // Only space is lost, and the next start tries again.
  }
}

/** The page has moved, so nobody asks for what came from its old address any more. */
async function forgetOldAddress(cache: Cache): Promise<void> {
  const kept = await cache.keys();
  const old = kept.filter(({ url }) => OLD_ADDRESS.test(new URL(url).pathname));
  await Promise.all(old.map((request) => cache.delete(request)));
}
