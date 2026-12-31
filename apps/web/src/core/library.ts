/**
 * Which song is open, and keeping it saved.
 *
 * Saves the open song shortly after every change, remembers it for next time, and gives each new
 * or opened song a place of its own.
 *
 * Other tabs may have the same song open. A page never saves over a version it has not seen: its own song then gets
 * another place, and both are kept.
 */
import { Storage, type SavedSong, type StoredSong } from './storage';

const SAVE_AFTER_MS = 1000;
const LAST_SONG = 'last-song';
const SETTINGS = 'settings';

export interface LibrarySource {
  name(): string;
  projectJson(): string;
  settingsJson(): string;
  /**
   * Saving failed, e.g. the disk is full. Called once until it works again. `song` is the name of what is not safe, or
   * null when it is only the settings. It may no longer be the open one.
   */
  failed(song: string | null, isOpen: boolean): void;
  /** Another tab has changed the song too. That version stays as it is, and the one of this page is now kept beside it. */
  parted(song: string, isOpen: boolean): void;
}

/** What was kept from last time. */
export interface Restored {
  settings?: string;
  id?: string;
  project?: string;
  savedAt?: number | null;
  held?: SavedSong;
  /** The name of the last song, when this browser cannot read it. Empty if not even that can be found out. */
  songUnread?: string;
}

/** Where a song of this page is kept. What waits to be saved holds on to it when another song is open already. */
interface Place {
  id: string;
  /** `savedAt` of the version that was read from there or written to it last. Null when there was none. */
  seen: number | null;
  /** The player knows that it cannot be saved. */
  isTold: boolean;
}

export class Library {
  /** Another one for every song that is opened. Unlike `current` it stays when a song gets another place. */
  opened: string = crypto.randomUUID();
  #place: Place = { id: this.opened, seen: null, isTold: false };
  #storage = new Storage();
  #source: LibrarySource;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #unsaved = { song: false, settings: false };
  /** The player has the open song as a file, just as it is now. */
  #isInFile = false;
  /** There are settings from before that could not be read, so those in use only stand in for them. */
  settingsUnread = false;
  #settingsTold = false;
  #askedToKeep = false;
  /** Everything happens in turn, because a save has to know which version the one before it has left. */
  #last: Promise<unknown> = Promise.resolve();

  constructor(source: LibrarySource) {
    this.#source = source;
  }

  /** Id of the open song. It is only listed once something in it has changed. */
  get current(): string {
    return this.#place.id;
  }

  /**
   * The song open last time, and the settings of this device. The song `except` is only named, as `held`:
   * the page did not survive it last time. Never rejects: what can be read comes without what cannot.
   *
   * `current` stays a new song. Call `startNew(id, savedAt)` once the core has taken `project`: if it does not, the
   * next change would be saved over a song that nobody has seen.
   */
  async restore(except: string | null = null): Promise<Restored> {
    const [settings, last] = await Promise.all([
      this.#storage.getValue(SETTINGS).catch((error: unknown) => {
        console.warn('The settings could not be read', error);
        this.settingsUnread = true;
        return undefined;
      }),
      this.#storage.getValue(LAST_SONG).catch((error: unknown) => {
        console.warn('Which song was the last one could not be read', error);
        return null;
      }),
    ]);
    const found = settings ? { settings } : {};
    // Nothing at all can be read, which `settingsUnread` says already.
    if (last === null) return this.settingsUnread ? found : { ...found, songUnread: '' };
    if (!last) return found;
    try {
      if (last === except) {
        const held = (await this.#storage.listSongs()).find(({ id }) => id === last);
        return { ...found, ...(held && { held }) };
      }
      const song = await this.#storage.openSong(last);
      return { ...found, ...(song && { id: last, ...song }) };
    } catch (error) {
      console.warn('The last song could not be read', error);
      return { ...found, songUnread: await this.nameOf(last) };
    }
  }

  songChanged(): void {
    this.#unsaved.song = true;
    this.#isInFile = false;
    this.#schedule();
  }
  settingsChanged(): void {
    this.#unsaved.settings = true;
    this.#schedule();
  }
  /** The player has just been given the open song as a file, or it came from one. */
  savedAsFile(): void {
    this.#isInFile = true;
  }

  /**
   * Another song takes the place of the open one, which must have been flushed. For one that was read, `seen` is the
   * `savedAt` that came with it.
   */
  startNew(id: string = crypto.randomUUID(), seen: number | null = null): void {
    this.opened = crypto.randomUUID();
    this.#place = { id, seen, isTold: false };
    this.#unsaved.song = false;
    this.#isInFile = false;
  }

  /**
   * Save now what is waiting to be saved. Never rejects. False when the song could not be saved; whoever asks
   * `quietly` says so to the player.
   */
  flush(quietly = false): Promise<boolean> {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    const { song, settings } = this.#unsaved;
    this.#unsaved = { song: false, settings: false };
    // Everything is read now: when its turn comes, the open song may be another one.
    const place = this.#place;
    const isInFile = this.#isInFile;
    const name = this.#source.name();
    const project = song && readNow(() => this.#source.projectJson());
    const device = settings && readNow(() => this.#source.settingsJson());

    return this.#inTurn(async () => {
      const [settingsWent, songWent] = await Promise.allSettled([
        device && this.#saveSettings(device),
        project && this.#saveSong(place, name, project),
      ]);
      // What has failed stays marked, so that a later flush tries it again.
      const isOpen = place === this.#place;
      if (songWent.status === 'rejected') {
        console.error('Could not save the song', songWent.reason);
        if (isOpen) this.#unsaved.song = true;
        if (!isInFile) {
          if (!place.isTold && !quietly) this.#source.failed(name, isOpen);
          place.isTold = true;
        }
      } else if (project) {
        place.isTold = false;
      }
      if (settingsWent.status === 'rejected') {
        console.error('Could not save the settings', settingsWent.reason);
        this.#unsaved.settings = true;
        if (!this.#settingsTold && !quietly && songWent.status === 'fulfilled') {
          this.#source.failed(null, isOpen);
          this.#settingsTold = true;
        }
      } else if (device) {
        this.#settingsTold = false;
      }
      return songWent.status === 'fulfilled';
    });
  }

  /**
   * Make the open song safe, with everything that is changed meanwhile, so that another one can take its place at once.
   * False when it cannot be saved and the player does not have it as a file either. Tell them: nobody else does.
   */
  async makeSafe(): Promise<boolean> {
    do {
      if (!(await this.flush(true))) return this.#isInFile;
    } while (this.#unsaved.song);
    return true;
  }

  async list(): Promise<SavedSong[]> {
    await this.flush();
    return this.#storage.listSongs();
  }
  /** Rejects when this browser cannot read the song. */
  open(id: string): Promise<StoredSong | undefined> {
    return this.#inTurn(() => this.#storage.openSong(id));
  }
  /** Only to look at. */
  load(id: string): Promise<string | undefined> {
    return this.#inTurn(() => this.#storage.loadSong(id));
  }
  /** Empty when it is not known. */
  async nameOf(id: string): Promise<string> {
    const songs = await this.#storage.listSongs().catch(() => []);
    return songs.find((song) => song.id === id)?.name ?? '';
  }
  async delete(id: string): Promise<void> {
    const place = this.#place;
    if (id === place.id) this.#unsaved.song = false;
    await this.#inTurn(() => this.#storage.deleteSong(id));
    // What is found there from now on has come from another tab.
    if (id === place.id) place.seen = null;
  }
  /** Open this song next time. */
  async remember(): Promise<void> {
    const place = this.#place;
    await this.#inTurn(() => this.#rememberLast(place.id));
  }

  /** Start with a new song next time, unless another one is opened before. */
  async forgetLast(): Promise<void> {
    await this.#inTurn(() => this.#rememberLast(''));
  }

  async close(): Promise<void> {
    await this.flush();
    await this.#storage.close().catch(() => {});
  }

  async #saveSong(place: Place, name: string, project: () => string): Promise<void> {
    const guard = { seen: place.seen, otherwise: crypto.randomUUID() };
    const saved = await this.#storage.saveSong({ id: place.id, name, savedAt: Date.now() }, project(), guard);
    const hasParted = saved.id !== place.id;
    place.id = saved.id;
    place.seen = saved.savedAt;
    if (hasParted) this.#source.parted(name, place === this.#place);
    await this.#rememberLast(place.id);
    this.#keep();
  }

  async #saveSettings(settings: () => string): Promise<void> {
    // If the ones from before can be read by now, they are worth more.
    if (this.settingsUnread && (await this.#storage.getValue(SETTINGS).catch(() => undefined)) !== undefined) {
      throw new Error('The settings from before are still there');
    }
    await this.#storage.setValue(SETTINGS, settings());
    this.settingsUnread = false;
  }

  /** The song itself is safe, so it is no trouble if this fails. */
  #rememberLast(id: string): Promise<void> {
    return this.#storage.setValue(LAST_SONG, id).catch(() => {});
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

  #inTurn<T>(act: () => Promise<T>): Promise<T> {
    const turn = this.#last.then(act);
    this.#last = turn.catch(() => {});
    return turn;
  }
}

/** What goes wrong while reading is thrown where the text is wanted. */
function readNow(read: () => string): () => string {
  try {
    const text = read();
    return () => text;
  } catch (error) {
    return () => {
      throw error;
    };
  }
}
