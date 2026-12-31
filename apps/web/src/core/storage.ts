/** Songs and settings kept in this browser, in IndexedDB. */

export interface SavedSong {
  id: string;
  name: string;
  /** Milliseconds since 1970. No two saves of a song have the same, so it also tells one version from another. */
  savedAt: number;
}

/** A song as it was read. `savedAt` says which version that was. */
export interface StoredSong {
  project: string;
  savedAt: number | null;
}

/** For a page that does not want to save over what it does not know. */
export interface Guard {
  /** `savedAt` of the version it has read or written last. Null if it has never seen one. */
  seen: number | null;
  /** The id that its song gets when there is another version by now. */
  otherwise: string;
}

const DATABASE = 'roadie';
/** `songs` lists them without their content, so that a long list opens quickly. */
const STORES = { songs: 'songs', projects: 'projects', values: 'values' } as const;

type Mode = 'readonly' | 'readwrite';

export class Storage {
  #database: Promise<IDBDatabase>;
  #isClosed = false;

  constructor() {
    this.#database = this.#open();
  }

  /** Newest first. */
  async listSongs(): Promise<SavedSong[]> {
    const songs = await this.#run('readonly', (store) => store(STORES.songs).getAll() as IDBRequest<SavedSong[]>);
    return songs.sort((a, b) => b.savedAt - a.savedAt);
  }

  /**
   * Returns the song as it is in the list now. With a `guard`, a version that it has not seen stays as it is and this
   * one goes under the other id. When there is none any more, somebody has deleted it, and nothing is in the way.
   *
   * Looking and writing are one transaction, and only one at a time can write, whichever tab it comes from.
   */
  async saveSong(song: SavedSong, projectJson: string, guard?: Guard): Promise<SavedSong> {
    return this.#run('readwrite', (store) => {
      const saved = { result: song };
      const known = store(STORES.songs).get(song.id) as IDBRequest<SavedSong | undefined>;
      known.onsuccess = () => {
        const before = known.result && (known.result.savedAt ?? 0);
        const isUnseen = guard !== undefined && before !== undefined && before !== guard.seen;
        saved.result = {
          ...song,
          id: isUnseen ? guard.otherwise : song.id,
          // Two tabs can save within one millisecond, and a clock can be set back.
          savedAt: Math.max(song.savedAt, (before ?? 0) + 1, (guard?.seen ?? 0) + 1),
        };
        store(STORES.projects).put(projectJson, saved.result.id);
        store(STORES.songs).put(saved.result, saved.result.id);
      };
      return saved;
    });
  }

  /** Undefined when there is no such song. Rejects when there is one that this browser cannot read. */
  async openSong(id: string): Promise<StoredSong | undefined> {
    const [project, song] = await this.#run('readonly', (store) => {
      const text = store(STORES.projects).get(id) as IDBRequest<string | undefined>;
      const entry = store(STORES.songs).get(id) as IDBRequest<SavedSong | undefined>;
      return {
        get result() {
          return [text.result, entry.result] as const;
        },
      };
    });
    if (project === undefined && song) throw new Error('This song is in the list, but its text is missing');
    return project === undefined ? undefined : { project, savedAt: song ? (song.savedAt ?? 0) : null };
  }

  async loadSong(id: string): Promise<string | undefined> {
    return (await this.openSong(id))?.project;
  }

  async deleteSong(id: string): Promise<void> {
    await this.#run('readwrite', (store) => {
      store(STORES.projects).delete(id);
      return store(STORES.songs).delete(id);
    });
  }

  async getValue(key: string): Promise<string | undefined> {
    return this.#run('readonly', (store) => store(STORES.values).get(key) as IDBRequest<string | undefined>);
  }

  async setValue(key: string, value: string): Promise<void> {
    await this.#run('readwrite', (store) => store(STORES.values).put(value, key));
  }

  async close(): Promise<void> {
    this.#isClosed = true;
    (await this.#database).close();
  }

  #open(): Promise<IDBDatabase> {
    const database = openDatabase();
    // Each use reports failure itself; without this, one that is never used would go unhandled.
    database.catch(() => {});
    return database;
  }

  /** One transaction; resolves once it is safely stored. */
  async #run<T>(mode: Mode, f: (store: (name: string) => IDBObjectStore) => { readonly result: T }): Promise<T> {
    const used = this.#database;
    let transaction: IDBTransaction;
    try {
      transaction = (await used).transaction(Object.values(STORES), mode);
    } catch (error) {
      if (this.#isClosed) throw error;
      // Chrome closes the connection when the disk is full, and does not open it again when there is room. Whoever
      // comes first opens it for all.
      if (this.#database === used) this.#database = this.#open();
      transaction = (await this.#database).transaction(Object.values(STORES), mode);
    }
    const request = f((name) => transaction.objectStore(name));
    const { db } = transaction;
    let closed = () => {};
    return new Promise<T>((resolve, reject) => {
      transaction.oncomplete = () => resolve(request.result);
      transaction.onabort = () => reject(transaction.error ?? new Error('Storage failed'));
      // One that Chrome has begun just before it closes the connection never gets as far as either. All saves after it
      // would wait for it, for ever.
      closed = () => reject(new Error('The browser has closed its database'));
      db.addEventListener('close', closed);
    }).finally(() => db.removeEventListener('close', closed));
  }
}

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
