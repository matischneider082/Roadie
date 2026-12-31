/**
 * Which song is open, and keeping it saved.
 *
 * Saves the open song shortly after every change, remembers it for next time, and gives each new
 * or opened song a place of its own.
 *
 * Other tabs may have the same song open. A page never saves over a version it has not seen, and never brings back a
 * song that was deleted: its own then gets another place. All tabs share the settings, and of My sounds a page only
 * writes what it has changed itself.
 */
import { LAST_SONG, Storage, type Elsewhere, type SavedSong, type StoredSong } from './storage';

const SAVE_AFTER_MS = 1000;
const SETTINGS = 'settings';

export interface LibrarySource {
  name(): string;
  projectJson(): string;
  settingsJson(): string;
  /**
   * Saving failed, e.g. the disk is full. Called once until it works again. `song` is the name of the open one, or null
   * when it is only the settings that are not safe.
   */
  failed(song: string | null): void;
  /**
   * Another tab has changed or deleted the song. That stays as it is, and the song of this page, `name`, is kept beside
   * it: its id was `from` and is `to`.
   */
  copied(name: string, elsewhere: Elsewhere, from: string, to: string): void;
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

/**
 * A song of this page. What is on its way to the storage holds on to it, because another one may be open by the time
 * that it gets there.
 *
 * Its changes are counted, and the numbers after `changes` say up to which of them something has happened. "Is it
 * saved?" is always a question about one of these: an answer about an earlier one, or about somebody else's try, must
 * not let go of a song.
 */
interface OpenSong {
  /** Unlike the id it stays when the song gets another place. */
  readonly key: string;
  id: string;
  /** What was read from that place or written to it last. Null when there was nothing. */
  seen: StoredSong | null;
  changes: number;
  /** Given to the storage. */
  handed: number;
  /** Taken by the storage. */
  saved: number;
  /** In a file that the player has. */
  inFile: number;
  /** What the storage did not take, up to `change`. */
  refused: { name: string; project: () => string; change: number } | null;
  /** The player knows that it cannot be saved. */
  isTold: boolean;
}

const placed = (id: string, seen: StoredSong | null): OpenSong => ({
  key: crypto.randomUUID(),
  id,
  seen,
  changes: 0,
  handed: 0,
  saved: 0,
  inFile: 0,
  refused: null,
  isTold: false,
});

export class Library {
  #song = placed(crypto.randomUUID(), null);
  /** Songs that are not open any more, and that the storage has not taken as they were in the end. */
  #owed = new Set<OpenSong>();
  #storage = new Storage();
  #source: LibrarySource;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #settingsWait = false;
  /** There are settings from before that could not be read, so those in use only stand in for them. */
  settingsUnread = false;
  #settingsTold = false;
  /** By the id that they have in this page. */
  #sounds: ReadonlyMap<string, OwnSound> = new Map();
  #askedToKeep = false;
  /** Everything happens in turn, because a save has to know which version the one before it has left. */
  #last: Promise<unknown> = Promise.resolve();

  constructor(source: LibrarySource) {
    this.#source = source;
  }

  /** Id of the open song. It is only listed once something in it has changed. */
  get current(): string {
    return this.#song.id;
  }
  /** Another one for every song that is opened. Unlike `current` it stays when a song gets another place. */
  get opened(): string {
    return this.#song.key;
  }
  /** Counts the changes to the open song. */
  get changes(): number {
    return this.#song.changes;
  }
  /** Nothing of the open song has to be saved, and nothing is on its way. */
  get isSaved(): boolean {
    return this.#song.saved === this.#song.changes;
  }

  /**
   * The song open last time, and the settings of this device. The song `except` is only named, as `held`:
   * the page did not survive it last time. Never rejects: what can be read comes without what cannot.
   *
   * `current` stays a new song. Call `startNew(id, project, savedAt)` once the core has taken `project`: if it does
   * not, the next change would be saved over a song that nobody has seen. In the same way `settingsTaken(settings)`.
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

  /** The core has taken what was read. Its own text of a sound can be another one, for example with another name. */
  settingsTaken(settings: string): void {
    const there = soundsIn(settings);
    const here = soundsIn(this.#source.settingsJson()) ?? [];
    this.#sounds = new Map([...here].map(([id, text]) => [id, { here: text, there: there?.get(id) ?? text, id }]));
  }

  songChanged(): void {
    this.#song.changes++;
    this.#schedule();
  }
  settingsChanged(): void {
    this.#settingsWait = true;
    this.#schedule();
  }
  /** The player has just been given the open song as a file, or it came from one. */
  savedAsFile(): void {
    this.#song.inFile = this.#song.changes;
  }

  /**
   * Another song takes the place of the open one, which must be safe. For one that is kept here already, `project` and
   * `savedAt` are what was read of it.
   */
  startNew(id: string = crypto.randomUUID(), project?: string, savedAt: number | null = null): void {
    // The player has this one as a file. But nobody can tell whether that has arrived, and a full disk has no room for
    // it either. So it is still saved as soon as there is some.
    if (this.#song.refused) this.#owed.add(this.#song);
    const owed = this.#owedAs(id);
    if (owed) this.#owed.delete(owed);
    this.#song = owed ? { ...owed, key: crypto.randomUUID() } : placed(id, project === undefined ? null : { project, savedAt });
  }
  #owedAs(id: string): OpenSong | undefined {
    return [...this.#owed].find((song) => song.id === id);
  }

  /**
   * Save now what is waiting to be saved. Never rejects. True only when nothing of the song that was open is left to
   * save. What has failed is tried again by the next flush. Whoever asks `quietly` tells the player about the song.
   */
  flush(quietly = false): Promise<boolean> {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    // Everything is read now: when its turn comes, there may be more changes or another song.
    const song = this.#song;
    const change = song.changes;
    const name = this.#source.name();
    const project = change > song.handed && readNow(() => this.#source.projectJson());
    const settings = this.#settingsWait && readNow(() => this.#source.settingsJson());
    song.handed = change;
    this.#settingsWait = false;

    return this.#inTurn(async () => {
      const [settingsWent, songWent] = await Promise.allSettled([
        settings && this.#saveSettings(settings),
        // It may have been deleted since, with all that was waiting.
        project && change > song.saved && this.#saveSong(song, name, project),
      ]);
      const isOpen = song === this.#song;
      if (songWent.status === 'rejected') {
        console.error('Could not save the song', songWent.reason);
        song.handed = song.saved;
        if (project) song.refused = { name, project, change };
        if (!isOpen && song.refused) this.#owed.add(song);
        // Only after a crash can another one be open, and then the player has heard that changes may be lost.
        if (isOpen && !quietly && !song.isTold && song.inFile < change) {
          song.isTold = true;
          this.#source.failed(name);
        }
      } else if (project) {
        song.saved = Math.max(song.saved, change);
        song.handed = Math.max(song.handed, change);
        song.refused = null;
        song.isTold = false;
        // It may have been left with only a file of it since this was asked for.
        this.#owed.delete(song);
      }
      if (settingsWent.status === 'rejected') {
        console.error('Could not save the settings', settingsWent.reason);
        this.#settingsWait = true;
        // One notice at a time, and the song matters more.
        if (!this.#settingsTold && songWent.status === 'fulfilled') {
          this.#settingsTold = true;
          this.#source.failed(null);
        }
      } else if (settings) {
        this.#settingsTold = false;
      }
      for (const one of this.#owed) await this.#saveOwed(one);
      return isOpen && this.isSaved;
    });
  }

  /** The open song is saved up to this change, or the player has that as a file. */
  isSafe(change: number): boolean {
    return Math.max(this.#song.saved, this.#song.inFile) >= change;
  }
  /** The player has heard from somebody else that the open song cannot be saved. */
  told(): void {
    this.#song.isTold = true;
  }

  async list(): Promise<SavedSong[]> {
    await this.flush();
    return this.#storage.listSongs();
  }
  /** Rejects when this browser cannot read the song. */
  open(id: string): Promise<StoredSong | undefined> {
    return this.#inTurn(async () => {
      const owed = this.#owedAs(id);
      // The storage only has it as it was before the player has left it.
      if (owed) return { project: owed.refused!.project(), savedAt: owed.seen?.savedAt ?? null };
      return this.#storage.openSong(id);
    });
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
    const song = this.#song;
    const { changes } = song;
    await this.#inTurn(async () => {
      await this.#storage.deleteSong(id);
      for (const one of this.#owed) if (one.id === id) this.#owed.delete(one);
      // There is nothing to part from any more, also when it was only opened meanwhile.
      if (id === this.#song.id) this.#song.seen = null;
      if (id !== song.id) return;
      // What was waiting to be saved has gone too.
      song.seen = null;
      song.saved = Math.max(song.saved, changes);
      song.handed = Math.max(song.handed, changes);
      song.refused = null;
    });
  }
  /** Open this song next time. */
  async remember(): Promise<void> {
    const { id } = this.#song;
    await this.#inTurn(() => this.#rememberLast(id));
  }

  /** Start with a new song next time, unless another one is opened before. */
  async forgetLast(): Promise<void> {
    await this.#inTurn(() => this.#rememberLast(''));
  }

  async close(): Promise<void> {
    await this.flush();
    await this.#storage.close().catch(() => {});
  }

  async #saveSong(song: OpenSong, name: string, project: () => string, isLast = true): Promise<void> {
    const text = project();
    const from = song.id;
    const guard = { seen: song.seen, otherwise: crypto.randomUUID() };
    const saved = await this.#storage.saveSong({ id: from, name, savedAt: Date.now() }, text, guard, isLast);
    song.id = saved.song.id;
    song.seen = { project: text, savedAt: saved.song.savedAt };
    if (saved.elsewhere) this.#source.copied(name, saved.elsewhere, from, song.id);
    this.#keep();
  }

  /** The player has heard about it when it was open, so nothing is said if this fails again. */
  async #saveOwed(song: OpenSong): Promise<void> {
    const { name, project } = song.refused!;
    await this.#saveSong(song, name, project, false).then(
      () => this.#owed.delete(song),
      () => {},
    );
  }

  async #saveSettings(settings: () => string): Promise<void> {
    // If the ones from before can be read by now, they are worth more.
    if (this.settingsUnread && (await this.#storage.getValue(SETTINGS).catch(() => undefined)) !== undefined) {
      throw new Error('The settings from before are still there');
    }
    const text = settings();
    let sounds = this.#sounds;
    await this.#storage.setValue(SETTINGS, (stored) => {
      const written = withChangedSounds(text, sounds, stored);
      sounds = written.sounds;
      return written.settings;
    });
    this.#sounds = sounds;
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

/**
 * One of My sounds as this page and the storage had it when both had the same, each in its own text. Whoever has another
 * text now has changed it since.
 */
interface OwnSound {
  here: string;
  there: string;
  /** Where it is stored. That is not the id it has here once two tabs have changed it in two ways. */
  id: string;
}

/** My sounds in the settings, each as text under its id. Null if that cannot be found out. */
function soundsIn(settings: string | undefined): Map<string, string> | null {
  try {
    const { mySounds } = JSON.parse(settings!) as { mySounds: ({ id?: unknown } | null)[] };
    const sounds = new Map<string, string>();
    for (const sound of mySounds) {
      const text = JSON.stringify(sound);
      const id = sound?.id;
      sounds.set(typeof id === 'string' && !sounds.has(id) ? id : text, text);
    }
    return sounds;
  } catch {
    return null;
  }
}

/**
 * What to write where `stored` is now: the settings of this page, but of My sounds only what it has changed since it
 * `had` them. What others have made of the rest stands, and is heard here once the page is loaded again. A sound that
 * was changed in both places is kept twice. The core gives the second one a name of its own, and takes any id that
 * begins with `my-`.
 */
function withChangedSounds(
  settings: string,
  had: ReadonlyMap<string, OwnSound>,
  stored: string | undefined,
): { settings: string; sounds: ReadonlyMap<string, OwnSound> } {
  const mine = soundsIn(settings);
  if (!mine) return { settings, sounds: had };
  const all = soundsIn(stored);
  if (!all) return { settings, sounds: new Map([...mine].map(([id, here]) => [id, { here, there: here, id }])) };

  /** By others, that is. */
  const isUntouched = (sound: OwnSound) => all.get(sound.id) === sound.there;
  for (const [id, sound] of had) if (!mine.has(id) && isUntouched(sound)) all.delete(sound.id);
  const sounds = new Map<string, OwnSound>();
  for (const [own, here] of mine) {
    let sound = had.get(own);
    if (sound?.here !== here) {
      const isFree = !all.has(own) || all.get(own) === here;
      const id = sound && isUntouched(sound) ? sound.id : isFree ? own : `my-${crypto.randomUUID()}`;
      sound = { here, there: id === own ? here : JSON.stringify({ ...JSON.parse(here), id }), id };
      all.set(id, sound.there);
    }
    sounds.set(own, sound);
  }
  const mySounds = [...all.values()].map((text) => JSON.parse(text) as unknown);
  return { settings: JSON.stringify({ ...JSON.parse(settings), mySounds }), sounds };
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
