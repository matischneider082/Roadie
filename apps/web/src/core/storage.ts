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
  /** The version that it has read or written last. Null if there was none. */
  seen: StoredSong | null;
  /** The id that its song gets when it cannot have its own any more. */
  otherwise: string;
}

/** What somebody else has done to a song since this page saw it. In practice that is another tab. */
export type Elsewhere = 'changed' | 'deleted';

const DATABASE = 'roadie';
/** `songs` lists them without their content, so that a long list opens quickly. */
const STORES = { songs: 'songs', projects: 'projects', values: 'values' } as const;
/** Under this key is the id of the song to open next time. */
export const LAST_SONG = 'last-song';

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
   * Returns the song as it is in the list now. The one that `isLast` is opened next time.
   *
   * With a `guard`, a version that it has not seen stays as it is, and a song that was deleted stays deleted: this one
   * goes under the other id, and `elsewhere` says why. Looking and writing are one transaction, and only one at a time
   * can write, whichever tab it comes from.
   */
  async saveSong(
    song: SavedSong,
    projectJson: string,
    guard?: Guard,
    isLast = true,
  ): Promise<{ song: SavedSong; elsewhere: Elsewhere | null }> {
    return this.#run('readwrite', (store) => {
      const saved = { result: { song, elsewhere: null as Elsewhere | null } };
      const write = (as: SavedSong, elsewhere: Elsewhere | null) => {
        saved.result = { song: as, elsewhere };
        store(STORES.projects).put(projectJson, as.id);
        store(STORES.songs).put(as, as.id);
        // Not in a transaction of its own: a page that is being closed may not get as far as a second one. The next
        // start would then open what the other tab has left, and nothing would tell where this song went.
        if (isLast) store(STORES.values).put(as.id, LAST_SONG);
      };
      if (!guard) {
        write(song, null);
        return saved;
      }

      const { seen, otherwise } = guard;
      const listed = store(STORES.songs).get(song.id) as IDBRequest<SavedSong | undefined>;
      listed.onsuccess = () => {
        const known = listed.result && (listed.result.savedAt ?? 0);
        // Two tabs can save within one millisecond, and a clock can be set back.
        const savedAt = Math.max(song.savedAt, (known ?? 0) + 1, (seen?.savedAt ?? 0) + 1);
        const keep = () => write({ ...song, savedAt }, null);
        const part = (elsewhere: Elsewhere) => write({ ...song, id: otherwise, savedAt }, elsewhere);
        if (known === (seen ? seen.savedAt : undefined)) return keep();
        // Somebody else was here. They may have put it back as it was, or have made the same of it. Only now is the
        // text worth reading: it can be large, and there are songs that this browser cannot read at all.
        const text = store(STORES.projects).get(song.id) as IDBRequest<string | undefined>;
        text.onsuccess = () => {
          const isThere = text.result !== undefined;
          if (isThere && (text.result === seen?.project || text.result === projectJson)) keep();
          else part(isThere || known !== undefined ? 'changed' : 'deleted');
        };
        text.onerror = (event) => {
          // Otherwise it would take the whole transaction with it.
          event.preventDefault();
          part('changed');
        };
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

  /** The entry and its text go together, so that neither is left without the other. */
  async deleteSong(id: string): Promise<void> {
    await this.#run('readwrite', (store) => {
      store(STORES.projects).delete(id);
      return store(STORES.songs).delete(id);
    });
  }

  async getValue(key: string): Promise<string | undefined> {
    return this.#run('readonly', (store) => store(STORES.values).get(key) as IDBRequest<string | undefined>);
  }

  /** `value` may depend on what is there, or undefined if nothing is or it cannot be read. */
  async setValue(key: string, value: string | ((before: string | undefined) => string)): Promise<void> {
    await this.#run<unknown>('readwrite', (store) => {
      const values = store(STORES.values);
      if (typeof value === 'string') return values.put(value, key);
      const before = values.get(key) as IDBRequest<string | undefined>;
      before.onsuccess = () => void values.put(value(before.result), key);
      before.onerror = (event) => {
        event.preventDefault();
        values.put(value(undefined), key);
      };
      return before;
    });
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

/** Missing stores are only made when the database is new, so songs from before stay. */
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
