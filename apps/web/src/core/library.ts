/**
 * Which song is open, and keeping it saved.
 *
 * Saves the open song shortly after every change, remembers it for next time, and gives each new
 * or opened song a place of its own.
 */
import { Storage, type SavedSong } from './storage';

// Batch edits and remember the last successful save across restarts.
const SAVE_AFTER_MS = 1000;
const LAST_SONG = 'last-song';
const SETTINGS = 'settings';

export interface LibrarySource {
  name(): string;
  projectJson(): string;
  settingsJson(): string;
  /** Saving failed, e.g. the disk is full. Called once until it works again. */
  failed(): void;
}

export class Library {
  /** Id of the open song. It is only listed once something in it has changed. */
  current: string = crypto.randomUUID();
  #storage = new Storage();
  #source: LibrarySource;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #unsaved = { song: false, settings: false };
  #failing = false;
  #askedToKeep = false;

  // Read the active song at save time so a delayed write captures the latest edits.
  constructor(source: LibrarySource) {
    this.#source = source;
  }

  /**
   * The song open last time, and the settings of this device. The song `except` is only named, as `held`:
   * the page did not survive it last time. Keep the fresh autosave id until the core accepts the song.
   */
  async restore(except: string | null = null): Promise<{ project?: string; id?: string; settings?: string; held?: SavedSong }> {
    try {
      // Load the pointer alongside settings without committing to a save destination.
      const [settings, last] = await Promise.all([
        this.#storage.getValue(SETTINGS),
        this.#storage.getValue(LAST_SONG),
      ]);
      if (last && last === except) {
        const held = (await this.#storage.listSongs()).find(({ id }) => id === last);
        return { ...(settings && { settings }), ...(held && { held }) };
      }
      // Reading a record only proves it exists. Its version and contents still need checking.
      const project = last && (await this.#storage.loadSong(last));
      return { ...(settings && { settings }), ...(last && project && { project, id: last }) };
    } catch (error) {
      console.warn('Saved songs could not be read', error);
      return {};
    }
  }

  songChanged(): void {
    this.#unsaved.song = true;
    this.#schedule();
  }
  settingsChanged(): void {
    this.#unsaved.settings = true;
    this.#schedule();
  }

  /** Another song takes the place of the open one, which must have been flushed. */
  startNew(id: string = crypto.randomUUID()): void {
    this.current = id;
    this.#unsaved.song = false;
  }

  /** Save now what is waiting to be saved. Never rejects. */
  async flush(): Promise<void> {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    const { song, settings } = this.#unsaved;
    this.#unsaved = { song: false, settings: false };
    try {
      // Everything is read before the first await: the open song may be another one afterwards.
      const writes: Promise<void>[] = [];
      if (settings) writes.push(this.#storage.setValue(SETTINGS, this.#source.settingsJson()));
      if (song) writes.push(this.#saveSong());
      await Promise.all(writes);
      this.#failing = false;
    } catch (error) {
      // Keep the dirty flags set so a later flush or pagehide retries the failed save.
      this.#unsaved.song ||= song;
      this.#unsaved.settings ||= settings;
      console.error('Could not save', error);
      if (!this.#failing) this.#source.failed();
      this.#failing = true;
    }
  }

  async list(): Promise<SavedSong[]> {
    await this.flush();
    return this.#storage.listSongs();
  }
  load(id: string): Promise<string | undefined> {
    return this.#storage.loadSong(id);
  }
  async delete(id: string): Promise<void> {
    if (id === this.current) this.#unsaved.song = false;
    await this.#storage.deleteSong(id);
  }
  /** Open this song next time. */
  async remember(): Promise<void> {
    await this.#storage.setValue(LAST_SONG, this.current).catch(() => {});
  }

  /** Start with a new song next time, unless another one is opened before. */
  async forgetLast(): Promise<void> {
    await this.#storage.setValue(LAST_SONG, '').catch(() => {});
  }

  async close(): Promise<void> {
    await this.flush();
    await this.#storage.close().catch(() => {});
  }

  async #saveSong(): Promise<void> {
    const song = { id: this.current, name: this.#source.name(), savedAt: Date.now() };
    await this.#storage.saveSong(song, this.#source.projectJson());
    await this.#storage.setValue(LAST_SONG, song.id);
    this.#keep();
  }

  /** Ask the browser not to clear songs when the disk fills up. Chrome decides without a prompt. */
  #keep(): void {
    if (this.#askedToKeep) return;
    this.#askedToKeep = true;
    void globalThis.navigator?.storage?.persist?.().catch(() => {});
  }

  /** The first change starts the clock and later ones do not reset it, so a long drag is saved too. */
  #schedule(): void {
    this.#timer ??= setTimeout(() => void this.flush(), SAVE_AFTER_MS);
  }
}
