/**
 * Brings songs, sounds and settings over from the time when Roadie was called Claude MIDI. This browser knew them
 * under other names, which are in this file on purpose.
 *
 * What the player has made is only read there, never changed or deleted. Only keys for AI services move, because a
 * copy that nobody knows of would still be there after "Forget". It happens once, before the app looks for
 * anything of its own. If it does not work, the app opens without it and the next start tries again.
 */

const OLD_DATABASE = 'claude-midi';
const DATABASE = 'roadie';
/** The same in both, see `storage.ts`. */
const STORES = ['songs', 'projects', 'values'] as const;
/** Says how far this has got: `here` after copying, `done` when the old copies of our own files are gone too. */
const PROGRESS = 'roadie.moved-in';
/** A song that did not open, by the old name. The next start finds out by itself. */
const NOT_NEEDED = 'claude-midi.opening';

const KEY = 'claude-midi-ai-key-';

/** `claude-midi.port` is `roadie.port`, and `claude-midi-ai` is `roadie-ai`. */
const newName = (key: string): string => key.replace(/^claude-midi/, 'roadie');

/**
 * True when something came over. Settings are read while the page loads, which is before this can run, so the page
 * then has to load once more.
 */
export async function bringOver(): Promise<boolean> {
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
  if (progress !== null) return false;
  try {
    const songs = await copyDatabase();
    const settings = copySettings();
    localStorage.setItem(PROGRESS, 'here');
    return songs + settings > 0;
  } catch (error) {
    console.warn('Songs and settings from before could not be brought over', error);
    return false;
  }
}

function copySettings(): number {
  const names = Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i) ?? '');
  let copied = 0;
  for (const old of names) {
    const value = localStorage.getItem(old);
    if (!old.startsWith('claude-midi') || old === NOT_NEEDED || value === null) continue;
    // Whatever is here already is newer.
    if (localStorage.getItem(newName(old)) === null) {
      localStorage.setItem(newName(old), value);
      copied++;
    }
    // Another key than the one here is not ours to throw away.
    if (old.startsWith(KEY) && localStorage.getItem(newName(old)) === value) localStorage.removeItem(old);
  }
  return copied;
}

interface Entry {
  store: (typeof STORES)[number];
  key: IDBValidKey;
  value: unknown;
}

async function copyDatabase(): Promise<number> {
  const old = await openOld();
  if (!old) return 0;
  let entries: Entry[];
  try {
    entries = await readAll(old);
  } finally {
    old.close();
  }
  if (entries.length === 0) return 0;
  const now = await openNew();
  try {
    return await addMissing(now, entries);
  } finally {
    now.close();
  }
}

/** Null when there is none. Asking for it must not make an empty one. */
function openOld(): Promise<IDBDatabase | null> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(OLD_DATABASE);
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
    const request = indexedDB.open(DATABASE, 1);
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

/** All of them or, when the browser runs out of space, none. Returns how many were missing. */
function addMissing(database: IDBDatabase, entries: Entry[]): Promise<number> {
  return new Promise((resolve, reject) => {
    let added = 0;
    const transaction = database.transaction([...STORES], 'readwrite');
    for (const { store, key, value } of entries) {
      const target = transaction.objectStore(store);
      const known = target.count(key);
      known.onsuccess = () => {
        if (known.result > 0) return;
        target.put(value, key);
        added++;
      };
    }
    transaction.oncomplete = () => resolve(added);
    transaction.onabort = () => reject(transaction.error);
  });
}

/**
 * Lets go of the old copies of the app's own files and of recorded instruments, which are hundreds of megabytes and
 * come from the network again. Only at the start after, when no old page is likely to be open any more.
 */
async function tidyUp(): Promise<void> {
  try {
    if (typeof caches !== 'undefined') {
      const ours = (await caches.keys()).filter((name) => /^claude-midi-[0-9a-f]{12}$/.test(name) || name === 'cm-instruments');
      await Promise.all(ours.map((name) => caches.delete(name)));
    }
    localStorage.setItem(PROGRESS, 'done');
  } catch {
    // Only space is lost, and the next start tries again.
  }
}
