/** Songs and settings kept in this browser, in IndexedDB. */

export interface SavedSong {
  id: string;
  name: string;
  /** Milliseconds since 1970. */
  savedAt: number;
}

// Use the existing database so upgrades can still read earlier projects.
const DATABASE = 'roadie';
/** `songs` lists them without their content, so that a long list opens quickly. */
const STORES = { songs: 'songs', projects: 'projects', values: 'values' } as const;

type Mode = 'readonly' | 'readwrite';

export class Storage {
  #database: Promise<IDBDatabase>;

  // Open once per connection and surface failures when the library needs storage.
  constructor() {
    this.#database = openDatabase();
    // Each use reports failure itself; without this, one that is never used would go unhandled.
    this.#database.catch(() => {});
  }

  /** Newest first. */
  async listSongs(): Promise<SavedSong[]> {
    const songs = await this.#run('readonly', (store) => store(STORES.songs).getAll() as IDBRequest<SavedSong[]>);
    return songs.sort((a, b) => b.savedAt - a.savedAt);
  }

  // Compare and write in one transaction, including saves from older tabs without version metadata.
  async saveSong(song: SavedSong, projectJson: string, expected?: string): Promise<string> {
    let id = song.id;
    await this.#run('readwrite', (store) => {
      // A changed or deleted original belongs to the other window. Save these edits separately.
      const projects = store(STORES.projects);
      const read = projects.get(id);
      read.onsuccess = () => {
        if (expected !== undefined && read.result !== expected && read.result !== projectJson) {
          id = crypto.randomUUID();
          projects.add(projectJson, id);
        } else projects.put(projectJson, id);
        store(STORES.songs).put({ ...song, id }, id);
      };
      return read;
    });
    return id;
  }

  // Read the exact saved bytes for both validation and the next comparison.
  async loadSong(id: string): Promise<string | undefined> {
    return this.#run('readonly', (store) => store(STORES.projects).get(id) as IDBRequest<string | undefined>);
  }

  // Remove the entry and its content together so neither can be orphaned.
  async deleteSong(id: string): Promise<void> {
    await this.#run('readwrite', (store) => {
      store(STORES.projects).delete(id);
      return store(STORES.songs).delete(id);
    });
  }

  // Load a browser preference independently of the open project.
  async getValue(key: string): Promise<string | undefined> {
    return this.#run('readonly', (store) => store(STORES.values).get(key) as IDBRequest<string | undefined>);
  }

  // Store a browser preference without rewriting the project.
  async setValue(key: string, value: string): Promise<void> {
    await this.#run('readwrite', (store) => store(STORES.values).put(value, key));
  }

  // Release this connection so other windows can upgrade the database.
  async close(): Promise<void> {
    (await this.#database).close();
  }

  /** One transaction; resolves once it is safely stored. */
  async #run<T>(mode: Mode, f: (store: (name: string) => IDBObjectStore) => IDBRequest<T>): Promise<T> {
    const transaction = (await this.#database).transaction(Object.values(STORES), mode);
    const request = f((name) => transaction.objectStore(name));
    return new Promise((resolve, reject) => {
      transaction.oncomplete = () => resolve(request.result);
      transaction.onabort = () => reject(transaction.error ?? new Error('Storage failed'));
    });
  }
}

// Create missing stores only on upgrade so existing songs survive a restart.
function openDatabase(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE, 1);
    request.onupgradeneeded = () => {
      for (const name of Object.values(STORES)) request.result.createObjectStore(name);
    };
    request.onsuccess = () => {
      const database = request.result;
      // Let a newer version of the app, in another tab, upgrade.
      database.onversionchange = () => database.close();
      resolve(database);
    };
    request.onerror = () => reject(request.error);
  });
}
