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
  /** Another window changed the original while this song was open. */
  copied?(): void;
}

export class Library {
  /** Id of the open song. It is only listed once something in it has changed. */
  get current(): string { return this.#open.id; }
  // Keep one baseline per open project and serialise rapid saves from this window.
  #open: { id: string; project?: string } = { id: crypto.randomUUID() };
  #saving: Promise<void> = Promise.resolve();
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
   * the page did not survive it last time.
   *
   * `current` stays a new song. Call `startNew(id, project)` once the core has taken `project`: if it does not, the
   * next change would be saved over a song that nobody has seen.
   */
  async restore(
    except: string | null = null,
  ): Promise<{ id?: string; project?: string; settings?: string; held?: SavedSong }> {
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
      return { ...(settings && { settings }), ...(last && project && { id: last, project }) };
    } catch (error) {
      console.warn('Saved songs could not be read', error);
      return {};
    }
  }

  // Batch project edits to limit disk writes.
  songChanged(): void {
    this.#unsaved.song = true;
    this.#schedule();
  }
  // Save settings without adding a blank song.
  settingsChanged(): void {
    this.#unsaved.settings = true;
    this.#schedule();
  }

  /** Another song takes the place of the open one, which must have been flushed. */
  startNew(id: string = crypto.randomUUID(), project?: string): void {
    this.#open = { id, project };
    this.#unsaved.song = false;
  }

  /** True only when this song has no outstanding edits or writes. A failed save stays retryable. */
  async flush(): Promise<boolean> {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    // Keep retries tied to the project that actually failed.
    const open = this.#open;
    const { song, settings } = this.#unsaved;
    this.#unsaved = { song: false, settings: false };
    try {
      // Everything is read before the first await: the open song may be another one afterwards.
      const writes: Promise<void>[] = [];
      if (settings) writes.push(this.#storage.setValue(SETTINGS, this.#source.settingsJson()));
      writes.push(song ? this.#saveSong() : this.#saving);
      // A second flush may start while we wait, even if the dirty flag is already clear.
      const pending = this.#saving;
      // Wait for both writes so a late song failure cannot mark a successful settings retry dirty.
      const failure = (await Promise.allSettled(writes)).find((result) => result.status === 'rejected');
      if (failure) throw failure.reason;
      if (this.#open !== open || pending !== this.#saving || this.#unsaved.song) return false;
      this.#failing = false;
      return true;
    } catch (error) {
      // Keep the dirty flags set so a later flush or pagehide retries the failed save.
      if (this.#open === open) this.#unsaved.song ||= song;
      this.#unsaved.settings ||= settings;
      console.error('Could not save', error);
      if (!this.#failing) this.#source.failed();
      this.#failing = true;
      return false;
    }
  }

  // Finish pending writes so the list includes the newest save.
  async list(): Promise<SavedSong[]> {
    await this.flush();
    return this.#storage.listSongs();
  }
  // Return the stored bytes before the core decides whether to open them.
  load(id: string): Promise<string | undefined> {
    return this.#storage.loadSong(id);
  }
  // Cancel unsaved changes to a song being removed.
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

  // Finish pending writes before releasing the database.
  async close(): Promise<void> {
    await this.flush();
    await this.#storage.close().catch(() => {});
  }

  // Snapshot before yielding, then use the id and bytes committed by the previous write.
  #saveSong(): Promise<void> {
    const open = this.#open;
    const project = this.#source.projectJson();
    const name = this.#source.name();
    const save = this.#saving.then(async () => {
      // A conflicting save may have moved this project to a copy while this write waited.
      const id = open.id;
      open.id = await this.#storage.saveSong({ id, name, savedAt: Date.now() }, project, open.project);
      open.project = project;
      if (this.#open === open) {
        if (open.id !== id) this.#source.copied?.();
        await this.#storage.setValue(LAST_SONG, open.id);
      }
      this.#keep();
    });
    // Mark the song dirty before a second flush waiting on this queue can authorise a switch.
    this.#saving = save.catch(() => {
      if (this.#open === open) this.#unsaved.song = true;
    });
    return save;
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
