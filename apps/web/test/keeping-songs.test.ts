/**
 * No song is lost or saved over: when it is open in two tabs, when the browser cannot save or read it, and while
 * something is being recorded.
 */
import { forceCloseDatabase, IDBObjectStore } from 'fake-indexeddb';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { Storage } from '../src/core/storage';
import { Studio } from '../src/core/studio';
import { fakeBrowser, FakeContext, settle } from './support/browser';

const LISTED = 'Both are kept under Your songs.';
const TAKE_WOULD_BE_LOST = 'Finish recording first. Opening another song would lose what you are recording.';
let studio: Studio;
/** What was said, each time that it was. */
let heard: string[];
let closing: (() => Promise<void>)[];
/** All connections that were opened. */
let databases: IDBDatabase[];

function listen(to: Studio): string[] {
  const said: string[] = [];
  let last = to.said;
  to.subscribe(() => {
    if (to.said && to.said !== last) said.push(to.said.text);
    last = to.said;
  });
  return said;
}
/** Another page of the same browser. It has the code to itself, as every tab does; `prepare` gets its storage. */
async function tab(prepare: (storage: Storage) => void = () => {}): Promise<Studio> {
  vi.resetModules();
  prepare((await import('../src/core/storage')).Storage.prototype);
  const page = await (await import('../src/core/studio')).Studio.create();
  closing.push(() => page.dispose());
  await settle();
  return page as unknown as Studio;
}
async function open(prepare?: (storage: Storage) => void): Promise<void> {
  studio = await tab(prepare);
  heard = listen(studio);
}
/** What reloading does: the same browser, a new page. */
async function reload(prepare?: (storage: Storage) => void): Promise<void> {
  await studio.dispose();
  await open(prepare);
}
/** Whatever waits to be saved, as when the page goes out of sight. */
const save = () => studio.listSaved();
const add = (to: Studio, start = 0) => to.dispatch({ type: 'addRegion', track: to.view.project.tracks[0]!.id, start, len: 3840 });
async function stored(): Promise<{ id: string; name: string; tempo: number; blocks: number; savedAt: number }[]> {
  const storage = new Storage();
  const songs = await Promise.all(
    (await storage.listSongs()).map(async ({ id, name, savedAt }) => {
      const { tempo, tracks } = JSON.parse((await storage.loadSong(id))!);
      return { id, name, savedAt, tempo, blocks: tracks[0].regions.length };
    }),
  );
  await storage.close();
  return songs;
}
async function inStorage<T>(what: (storage: Storage) => Promise<T>): Promise<T> {
  const storage = new Storage();
  const result = await what(storage);
  await storage.close();
  return result;
}
const value = (key: string) => inStorage((storage) => storage.getValue(key));

beforeEach(() => {
  closing = [];
  fakeBrowser();
  databases = [];
  const connect = indexedDB.open.bind(indexedDB);
  vi.spyOn(indexedDB, 'open').mockImplementation((...which) => {
    const request = connect(...which);
    request.addEventListener('success', () => databases.push(request.result));
    return request;
  });
  for (const how of ['error', 'warn'] as const) vi.spyOn(console, how).mockImplementation(() => {});
});
afterEach(async () => {
  vi.restoreAllMocks();
  for (const close of closing) await close();
  vi.unstubAllGlobals();
});

describe('the same song in two tabs', () => {
  let other: Studio;
  let id: string;
  /** What the first one saves with. */
  let storage: Storage;
  /** Both have it open, as it was saved. */
  beforeEach(async () => {
    await open((used) => (storage = used));
    studio.dispatch({ type: 'renameProject', name: 'Rainy day' });
    await save();
    id = studio.currentSong;
    other = await tab();
    expect(other.currentSong).toBe(id);
  });

  test('keeps what both have made of it', async () => {
    const before = studio.opened;
    for (const start of [0, 3840, 7680]) add(other, start);
    await other.listSaved();
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();

    const mine = studio.currentSong;
    expect(mine).not.toBe(id);
    expect(await stored()).toEqual([
      expect.objectContaining({ id: mine, name: 'Rainy day', tempo: 77, blocks: 0 }),
      expect.objectContaining({ id, name: 'Rainy day', tempo: other.view.project.tempo, blocks: 3 }),
    ]);
    // It is still the same song on the screen, with the way back.
    expect(studio.opened).toBe(before);
    expect(studio.view.canUndo).toBe(true);
    expect(heard).toEqual([`"Rainy day" was also changed in another tab. ${LISTED}`]);
    // From here on it is this one's own.
    expect(await value('last-song')).toBe(mine);

    studio.dispatch({ type: 'setTempo', bpm: 78 });
    add(other, 11520);
    await Promise.all([save(), other.listSaved()]);
    expect((await stored()).map(({ id, tempo, blocks }) => [id, tempo, blocks]).sort()).toEqual(
      [[mine, 78, 0], [id, other.view.project.tempo, 4]].sort(),
    );
    expect(heard).toHaveLength(1);
    const last = await value('last-song');
    await reload();
    expect(studio.currentSong).toBe(last);
    expect(heard).toEqual([]);
  });

  test('keeps both when they save at the same moment, even within one millisecond', async () => {
    vi.spyOn(Date, 'now').mockReturnValue(1000);
    const others = listen(other);
    add(other);
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await Promise.all([other.listSaved(), save()]);
    const songs = await stored();
    expect(songs.map(({ tempo, blocks }) => [tempo === 77, blocks]).sort()).toEqual([[false, 1], [true, 0]]);
    expect([...others, ...heard]).toHaveLength(1);
    // The clock stands still, and still nobody takes one version for another.
    const versions = [...songs.map(({ savedAt }) => savedAt)];
    for (let i = 0; i < 3; i++) {
      add(other, 3840 * (i + 1));
      await other.listSaved();
      versions.push((await stored()).find((song) => song.id === other.currentSong)!.savedAt);
    }
    expect(new Set(versions.slice(1)).size).toBe(versions.length - 1);
  });

  test('keeps both names when one was given another', async () => {
    studio.dispatch({ type: 'renameProject', name: 'Sunny day' });
    await save();
    other.dispatch({ type: 'renameProject', name: 'Snow' });
    const others = listen(other);
    await other.listSaved();
    expect((await stored()).map(({ name }) => name).sort()).toEqual(['Snow', 'Sunny day']);
    expect(others).toEqual([`"Snow" was also changed in another tab. ${LISTED}`]);
    expect(heard).toEqual([]);
  });

  test('is not written by the one that only looks', async () => {
    await other.start();
    await settle();
    add(studio);
    await save();
    const before = await stored();
    await other.listSaved();
    await other.dispose();
    expect(await stored()).toEqual(before);
    // The first may go on for as long as it likes.
    add(studio, 3840);
    await save();
    expect(await stored()).toEqual([expect.objectContaining({ id, blocks: 2 })]);
    expect(heard).toEqual([]);
  });

  test('is not brought back when the other tab has deleted it, and what is changed here is kept', async () => {
    const { opened } = studio;
    await other.deleteSaved(id);
    expect(await stored()).toEqual([]);
    // Nothing here is worth keeping yet.
    await save();
    expect(await stored()).toEqual([]);
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect(studio.currentSong).not.toBe(id);
    expect(studio.opened).toBe(opened);
    expect(await stored()).toEqual([expect.objectContaining({ id: studio.currentSong, tempo: 77 })]);
    expect(heard).toEqual(['"Rainy day" was deleted in another tab. You changed it here, so this one is kept under Your songs.']);
    // From here on it is a song like any other.
    studio.dispatch({ type: 'setTempo', bpm: 78 });
    await save();
    expect(await stored()).toHaveLength(1);
    expect(heard).toHaveLength(1);
    // Whoever has deleted it knows that. For them it is no news, and nothing is in the way.
    const others = listen(other);
    other.dispatch({ type: 'setTempo', bpm: 90 });
    await other.listSaved();
    expect(other.currentSong).toBe(id);
    expect((await stored()).map(({ tempo }) => tempo).sort()).toEqual([78, 90]);
    expect(others).toEqual([]);
  });

  test('stays deleted, whatever was still waiting to be saved', async () => {
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    window.dispatchEvent(new Event('pagehide'));
    studio.dispatch({ type: 'setTempo', bpm: 78 });
    const gone = studio.deleteSaved(id);
    window.dispatchEvent(new Event('pagehide'));
    await gone;
    await save();
    expect(await stored()).toEqual([]);
    studio.dispatch({ type: 'setTempo', bpm: 79 });
    await save();
    expect(await stored()).toEqual([expect.objectContaining({ id, tempo: 79 })]);
    expect(heard).toEqual([]);
  });

  test('is not said to be deleted in another tab when it was deleted here while it was opened', async () => {
    await studio.replaceSong({ type: 'newProject', template: 'empty' });
    await Promise.all([studio.openSaved(id), studio.deleteSaved(id)]);
    expect([studio.currentSong, await stored()]).toEqual([id, []]);
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect(await stored()).toEqual([expect.objectContaining({ id, tempo: 77 })]);
    expect(heard).toEqual([]);
  });

  test.each([
    ['put back as it was', 90, 100],
    ['made just like this one', 77, 77],
  ])('is still one song when the other tab has %s', async (_what, before, after) => {
    const tempo = after === 100 ? studio.view.project.tempo : after;
    other.dispatch({ type: 'setTempo', bpm: before });
    await other.listSaved();
    other.dispatch({ type: 'setTempo', bpm: tempo });
    await other.listSaved();
    const [theirs] = await stored();
    expect(theirs).toMatchObject({ id, tempo });
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect(await stored()).toEqual([expect.objectContaining({ id, tempo: 77 })]);
    expect((await stored())[0]!.savedAt).toBeGreaterThan(theirs!.savedAt);
    expect(heard).toEqual([]);
  });

  test('is kept beside a version that this browser cannot read', async () => {
    add(other);
    await other.listSaved();
    // As in Chrome when a large text has lost its file: only asking for it fails.
    const get = IDBObjectStore.prototype.get;
    let asked = 0;
    vi.spyOn(IDBObjectStore.prototype, 'get').mockImplementation(function (this: IDBObjectStore, key) {
      if (this.name !== 'projects') return get.call(this, key);
      asked++;
      const operation = () => {
        throw new DOMException('Failed to read large IndexedDB value', 'DataError');
      };
      return (this.transaction as unknown as { _execRequestAsync(what: object): IDBRequest })._execRequestAsync({ source: this, operation });
    });
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect(asked).toBe(1);
    // Of its own it knows which version there is, and does not have to read any.
    studio.dispatch({ type: 'setTempo', bpm: 78 });
    await save();
    expect(asked).toBe(1);
    vi.mocked(IDBObjectStore.prototype.get).mockRestore();
    expect(heard).toEqual([`"Rainy day" was also changed in another tab. ${LISTED}`]);
    expect((await stored()).map(({ id, tempo, blocks }) => [id, tempo, blocks])).toEqual([
      [studio.currentSong, 78, 0],
      [id, other.view.project.tempo, 1],
    ]);
  });

  test('opens again as it was left here, even when this page got no further than saving it', async () => {
    add(other);
    await other.listSaved();
    // Whatever comes after the save never happens.
    vi.spyOn(storage, 'setValue').mockReturnValue(new Promise(() => {}));
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    window.dispatchEvent(new Event('pagehide'));
    await vi.waitFor(async () => expect(await stored()).toHaveLength(2));
    expect(await value('last-song')).toBe(studio.currentSong);
  });

  test('makes one more song and not two when it is saved twice in a row', async () => {
    add(other);
    await other.listSaved();
    // Neither waits for the other: a page that goes out of sight does not either.
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    window.dispatchEvent(new Event('pagehide'));
    studio.dispatch({ type: 'setTempo', bpm: 78 });
    window.dispatchEvent(new Event('pagehide'));
    await save();
    expect((await stored()).map(({ tempo, blocks }) => [tempo, blocks])).toEqual([[78, 0], [other.view.project.tempo, 1]]);
    expect(heard).toHaveLength(1);
  });

  test('is not taken for one that broke the app when the second tab is quick', async () => {
    // The first has only just opened it.
    expect(localStorage.getItem('roadie.opening')).toBe(id);
    const third = await tab();
    expect(third.heldBack).toBeNull();
    expect(third.currentSong).toBe(id);
    // Once an interface has given up over it, it is not opened again by itself, whoever still has it.
    third.broke();
    await other.dispose();
    localStorage.setItem('roadie.opening', id);
    expect((await tab()).heldBack?.id).toBe(id);
  });

  test('asks about the right one after a crash', async () => {
    // Opening it again puts its mark there, which is what a crash would leave.
    await studio.replaceSong({ type: 'newProject', template: 'empty' });
    await studio.openSaved(id);
    expect(localStorage.getItem('roadie.opening')).toBe(id);
    add(other);
    await other.listSaved();
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect(localStorage.getItem('roadie.opening')).toBe(studio.currentSong);
  });

  test('is saved first when another song is opened', async () => {
    add(other);
    await other.listSaved();
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    expect(await studio.replaceSong({ type: 'newProject', template: 'empty' })).toBe(true);
    expect((await stored()).map(({ tempo, blocks }) => [tempo, blocks])).toEqual([[77, 0], [other.view.project.tempo, 1]]);
    expect(heard).toContain(`"Rainy day" was also changed in another tab. ${LISTED}`);
  });
});

describe('a song that cannot be saved', () => {
  let id: string;
  let saving: { mockRestore(): void };
  const file = () => new File([JSON.stringify({ ...studio.view.project, name: 'From a file' })], 'x.roadie.json');
  const WHY = '"A2" could not be saved in this browser, so it stays open. Save it as a file, then open the other one again.';
  const full = () => {
    saving = vi.spyOn(storage, 'saveSong').mockRejectedValue(new DOMException('full', 'QuotaExceededError'));
  };
  /** What this page saves with, which is not the class that this file has imported. */
  let storage: Storage;

  /** B is there to be opened. A is open, and what was changed last in it is not saved. */
  beforeEach(async () => {
    await open((used) => (storage = used));
    studio.dispatch({ type: 'renameProject', name: 'B' });
    await save();
    id = studio.currentSong;
    await studio.replaceSong({ type: 'newProject', template: 'justPlay' });
    studio.dispatch({ type: 'renameProject', name: 'A1' });
    await save();
    studio.dispatch({ type: 'renameProject', name: 'A2' });
    full();
    heard = listen(studio);
  });

  test.each([
    ['a song from the list', () => studio.openSaved(id)],
    ['a file', () => studio.openFile(file())],
    ['a new song', () => studio.replaceSong({ type: 'newProject', template: 'slowSoul' })],
    ['an imported song', () => studio.replaceSong({ type: 'loadProject', json: JSON.stringify({ ...studio.view.project, name: 'Imported' }) })],
    ['a song that Roadie writes', () => studio.create(studio.understand('house')!.brief)],
  ] as const)('is not left for %s, until the player has it as a file', async (_what, another) => {
    const mine = studio.currentSong;
    for (let i = 1; i <= 2; i++) {
      expect(await another()).toBe(false);
      expect([studio.currentSong, studio.view.project.name]).toEqual([mine, 'A2']);
      expect(heard.filter((text) => text === WHY)).toHaveLength(i);
      expect(studio.said?.text).toBe(WHY);
    }
    studio.saveFile();
    expect(await another()).toBe(true);
    expect(studio.currentSong).not.toBe(mine);
    await save();
    // Nothing was said about a song that is not open any more.
    expect(heard.filter((text) => text.includes('"A2"') && text !== WHY)).toEqual([]);
  });

  test('matters more than one that cannot be read', async () => {
    vi.spyOn(storage, 'openSong').mockRejectedValue(new DOMException('full', 'QuotaExceededError'));
    expect(await studio.openSaved(id)).toBe(false);
    expect(heard).toEqual([WHY]);
    studio.saveFile();
    expect(await studio.openSaved(id)).toBe(false);
    expect(heard.slice(1)).toEqual(['This browser could not read "B", so it stayed closed. It is still under Your songs.']);
  });

  test('is told of even when the player has thought better of it', async () => {
    expect(await Promise.all([studio.openSaved(id), studio.openSaved(studio.currentSong)])).toEqual([false, true]);
    expect(heard).toEqual([WHY]);
  });

  test('is named with as much of its name as there is room for', async () => {
    studio.dispatch({ type: 'renameProject', name: 'Lo-fi for a rainy night at 78 bpm with trumpet' });
    expect(await studio.openSaved(id)).toBe(false);
    expect(heard).toEqual([WHY.replace('A2', 'Lo-fi for a rainy night at 78…')]);
  });

  test('has to be saved as a file again after another change', async () => {
    studio.saveFile();
    studio.dispatch({ type: 'renameProject', name: 'A3' });
    expect(await studio.openSaved(id)).toBe(false);
    expect(studio.said?.text).toContain('"A3" could not be saved');
  });

  test('is saved and left as soon as there is room', async () => {
    expect(await studio.openSaved(id)).toBe(false);
    saving.mockRestore();
    expect(await studio.openSaved(id)).toBe(true);
    expect(studio.view.project.name).toBe('B');
    expect((await stored()).map(({ name }) => name).sort()).toEqual(['A2', 'B']);
  });

  test('is in nobody\'s way when nothing in it has changed', async () => {
    saving.mockRestore();
    await save();
    full();
    expect(await studio.openSaved(id)).toBe(true);
    // Nothing of this one has changed either.
    expect(await studio.openFile(file())).toBe(true);
    // It is in the file it came from.
    expect(await studio.replaceSong({ type: 'newProject', template: 'empty' })).toBe(true);
  });

  test('counts as unsaved while an earlier try is still on its way', async () => {
    window.dispatchEvent(new Event('pagehide'));
    expect(await studio.openSaved(id)).toBe(false);
    expect(studio.view.project.name).toBe('A2');
    expect(studio.said?.text).toBe(WHY);
  });

  test('is not left for an action either, and is told of once while it stays open', async () => {
    const mine = studio.currentSong;
    studio.dispatch({ type: 'newProject', template: 'empty' });
    await settle();
    expect(heard).toEqual([WHY]);
    expect(studio.currentSong).toBe(mine);
    studio.saveFile();
    studio.dispatch({ type: 'newProject', template: 'empty' });
    await settle();
    expect(studio.currentSong).not.toBe(mine);
    studio.dispatch({ type: 'renameProject', name: 'C' });
    await save();
    studio.dispatch({ type: 'renameProject', name: 'D' });
    await save();
    // Once is enough, but the next song is another matter.
    const told = (name: string) => `"${name}" could not be saved in this browser. Save it as a file to be safe.`;
    expect(heard.slice(1)).toEqual([told('C')]);
    studio.saveFile();
    await studio.replaceSong({ type: 'newProject', template: 'empty' });
    studio.dispatch({ type: 'renameProject', name: 'E' });
    await save();
    expect(heard.slice(1)).toEqual([told('C'), told('E')]);
  });

  test('is not made a fuss of while it is just as it was in its file', async () => {
    studio.saveFile();
    expect(await studio.openFile(file())).toBe(true);
    const mine = studio.currentSong;
    heard.length = 0;
    await save();
    expect(heard).toEqual([]);
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect(heard).toEqual(['"From a file" could not be saved in this browser. Save it as a file to be safe.']);
    expect(studio.currentSong).toBe(mine);
  });

  test('is not confused with settings that cannot be saved', async () => {
    saving.mockRestore();
    vi.spyOn(storage, 'setValue').mockRejectedValue(new DOMException('full', 'QuotaExceededError'));
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: 5 } });
    await save();
    expect(heard).toEqual(['Your settings and My sounds could not be saved in this browser. There may be no room left.']);
    // The song itself is safe.
    expect(await studio.openSaved(id)).toBe(true);
    expect((await stored()).map(({ name }) => name).sort()).toEqual(['A2', 'B']);
  });

  test.each([
    ['is saved', () => studio.openSaved(id)],
    ['is saved and the file is read', () => studio.openFile(file())],
  ])('stays open when it is changed while it %s, and says why', async (_what, another) => {
    saving.mockRestore();
    const mine = studio.currentSong;
    const real = storage.saveSong;
    let changes = 0;
    vi.spyOn(storage, 'saveSong').mockImplementation(async function (this: Storage, ...song) {
      if (changes++ < 3) studio.dispatch({ type: 'setTempo', bpm: 90 + changes });
      return real.apply(this, song);
    });
    expect(await another()).toBe(false);
    expect(heard).toEqual(['"A2" was changed just now, so it stays open. Open the other one again.']);
    expect([studio.currentSong, studio.view.project.tempo]).toEqual([mine, 91]);
    // Asked again until they have stopped.
    for (let i = 0; i < 2; i++) expect(await another()).toBe(false);
    expect(await another()).toBe(true);
    expect(await stored()).toContainEqual(expect.objectContaining({ id: mine, name: 'A2', tempo: 93 }));
  });

  test('stays open for a change that comes while the other song is read', async () => {
    saving.mockRestore();
    const real = storage.openSong;
    vi.spyOn(storage, 'openSong').mockImplementationOnce(async function (this: Storage, which) {
      studio.dispatch({ type: 'setTempo', bpm: 91 });
      return real.call(this, which);
    });
    expect(await studio.openSaved(id)).toBe(false);
    expect(heard).toEqual(['"A2" was changed just now, so it stays open. Open the other one again.']);
    await save();
    expect(await stored()).toContainEqual(expect.objectContaining({ name: 'A2', tempo: 91 }));
  });

  test('is no reason to open the song that was chosen before the last one', async () => {
    saving.mockRestore();
    const [first, second] = await Promise.all([studio.openSaved(id), studio.replaceSong({ type: 'newProject', template: 'slowSoul' })]);
    expect([first, second]).toEqual([false, true]);
    expect(studio.view.project.name).not.toBe('B');
    // Staying is a choice too.
    const { opened, currentSong } = studio;
    expect(await Promise.all([studio.openSaved(id), studio.openSaved(currentSong)])).toEqual([false, true]);
    expect(studio.opened).toBe(opened);
    expect(heard).toEqual([]);
  });

  test('is told of once when the last of two songs is chosen, by that one', async () => {
    const both = [studio.openSaved(id), studio.replaceSong({ type: 'newProject', template: 'slowSoul' })];
    expect(await Promise.all(both)).toEqual([false, false]);
    expect(heard).toEqual([WHY]);
  });

  /**
   * Each step asks for a save or waits for one, and there is no room for the first `failing` tries. With a list on the
   * screen that looks again whenever something is said there is yet another try behind every failure, because looking
   * saves what is waiting.
   */
  describe.each([['', false], [' while a list of songs is on the screen', true]])('is not left before exactly what is on the screen is safe%s', (_where, looks) => {
    test.each([
      ['two taps behind a save', 'hide new new', 9],
      ['two taps between two saves', 'hide new new hide', 9],
      ['two taps between two saves, with room at the end', 'hide new new hide', 2],
      ['many taps', 'new new hide new new', 9],
      ['changes between taps', 'new edit hide edit new edit', 9],
      ['changes between taps, with room at the end', 'new edit hide edit new edit', 1],
      ['a song from the list as the last', 'hide new hide open hide', 9],
    ])('%s', async (_what, steps, failing) => {
      saving.mockRestore();
      const mine = studio.currentSong;
      const real = storage.saveSong;
      let tries = 0;
      vi.spyOn(storage, 'saveSong').mockImplementation(async function (this: Storage, ...song) {
        if (tries++ < failing) throw new DOMException('full', 'QuotaExceededError');
        return real.apply(this, song);
      });
      let last = studio.said;
      studio.subscribe(() => {
        if (looks && studio.said && studio.said !== last) void studio.listSaved().catch(() => {});
        last = studio.said;
      });
      let tempo = studio.view.project.tempo;
      const asked: Promise<boolean>[] = [];
      for (const step of steps.split(' ')) {
        if (step === 'hide') window.dispatchEvent(new Event('pagehide'));
        if (step === 'new') asked.push(studio.replaceSong({ type: 'newProject', template: 'slowSoul' }));
        if (step === 'open') asked.push(studio.openSaved(id));
        if (step === 'edit') studio.dispatch({ type: 'setTempo', bpm: (tempo = 90 + asked.length) });
      }
      const opened = await Promise.all(asked);
      if (opened.includes(true)) {
        expect(tries).toBeGreaterThan(failing);
        expect(await stored()).toContainEqual(expect.objectContaining({ id: mine, name: 'A2', tempo }));
        return;
      }
      expect([studio.currentSong, studio.view.project.name, studio.view.project.tempo]).toEqual([mine, 'A2', tempo]);
      expect(heard.at(-1)).toMatch(/^"A2" (could not be saved in this browser, so it stays open|was changed just now)/);
    });
  });

  test('is saved after all when there is room, because nobody knows whether the file has arrived', async () => {
    const mine = studio.currentSong;
    studio.saveFile();
    expect(await studio.openSaved(id)).toBe(true);
    heard.length = 0;
    await save();
    expect(await stored()).toContainEqual(expect.objectContaining({ id: mine, name: 'A1' }));
    saving.mockRestore();
    await save();
    expect((await stored()).map(({ id, name }) => [id, name]).sort()).toEqual([[id, 'B'], [mine, 'A2']].sort());
    expect(heard).toEqual([]);
    // It is not the one that is open.
    expect(await value('last-song')).toBe(id);
    // Once is enough: from here on it can be deleted, or be opened and changed.
    await studio.deleteSaved(mine);
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect((await stored()).map(({ name }) => name)).toEqual(['B']);
  });

  test('opens again as it was left, even if it is only in a file', async () => {
    const mine = studio.currentSong;
    studio.saveFile();
    expect(await studio.openSaved(id)).toBe(true);
    expect(await studio.openSaved(mine)).toBe(true);
    expect([studio.currentSong, studio.view.project.name]).toEqual([mine, 'A2']);
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    // Now it is more than what is in the file.
    expect(await studio.openSaved(id)).toBe(false);
    saving.mockRestore();
    await save();
    expect((await stored()).map(({ id, name }) => [id, name]).sort()).toEqual([[id, 'B'], [mine, 'A2']].sort());
    expect(await stored()).toContainEqual(expect.objectContaining({ id: mine, tempo: 77 }));
    expect(heard).toEqual([WHY]);
  });

  test('is in nobody\'s way when there is room again while the other song is read', async () => {
    const mine = studio.currentSong;
    studio.saveFile();
    const read = storage.openSong;
    vi.spyOn(storage, 'openSong').mockImplementationOnce(async function (this: Storage, which) {
      saving.mockRestore();
      window.dispatchEvent(new Event('pagehide'));
      return read.call(this, which);
    });
    expect(await studio.openSaved(id)).toBe(true);
    expect((await studio.listSaved()).map(({ id, name }) => [id, name]).sort()).toEqual([[id, 'B'], [mine, 'A2']].sort());
    // Everything goes on as always.
    studio.dispatch({ type: 'renameProject', name: 'B2' });
    expect(await studio.replaceSong({ type: 'newProject', template: 'empty' })).toBe(true);
    expect((await stored()).map(({ name }) => name).sort()).toEqual(['A2', 'B2']);
    expect(heard).toEqual([]);
  });

  test('is not brought back by that when it was deleted meanwhile', async () => {
    const mine = studio.currentSong;
    studio.saveFile();
    expect(await studio.openSaved(id)).toBe(true);
    await studio.deleteSaved(mine);
    saving.mockRestore();
    await save();
    expect((await stored()).map(({ name }) => name)).toEqual(['B']);
  });

  test('is saved again after the browser has closed its database', async () => {
    saving.mockRestore();
    await save();
    // Chrome does this when the disk is full.
    for (const database of databases) database.close();
    studio.dispatch({ type: 'renameProject', name: 'A4' });
    await save();
    expect(heard).toEqual([]);
    expect((await stored()).map(({ name }) => name).sort()).toEqual(['A4', 'B']);
  });

  test('is not waited for when the browser closes its database in the middle', async () => {
    saving.mockRestore();
    // As Chrome does with one that was begun a moment before: nothing is ever heard of it again.
    const start = vi.spyOn(databases[0]!, 'transaction').mockImplementationOnce(() => {
      start.mockRestore();
      return { db: databases[0]!, objectStore: () => ({ get: () => ({}) }) } as unknown as IDBTransaction;
    });
    const isSaved = save();
    await settle();
    // It takes the database, whatever its types say.
    forceCloseDatabase(databases[0]! as never);
    await isSaved;
    expect(heard).toEqual(['"A2" could not be saved in this browser. Save it as a file to be safe.']);
    expect(await studio.openSaved(id)).toBe(true);
    expect((await stored()).map(({ name }) => name).sort()).toEqual(['A2', 'B']);
  });
});

describe('My sounds in two tabs', () => {
  const make = (to: Studio, name: string) =>
    to.dispatch({ type: 'saveSound', patch: { ...to.view.project.tracks[0]!.patch, id: '', name } });
  const names = (of: Studio) => of.view.mySounds.map(({ name }) => name).sort();

  test('are all kept, whichever tab saves its settings last', async () => {
    await open();
    make(studio, 'From before');
    await save();
    const other = await tab();
    make(studio, 'Mine');
    await save();
    // This is about something else, and it does not know of the new sound.
    other.dispatch({ type: 'setInput', config: { ...other.view.input, transpose: -2 } });
    await other.listSaved();
    make(other, 'Theirs');
    await other.listSaved();
    make(studio, 'Mine too');
    await save();
    const last = await tab();
    expect(names(last)).toEqual(['From before', 'Mine', 'Mine too', 'Theirs']);
  });

  test('do not come back to the tab that has deleted them', async () => {
    await open();
    for (const name of ['One', 'Two']) make(studio, name);
    await save();
    const other = await tab();
    make(other, 'Three');
    await other.listSaved();
    studio.dispatch({ type: 'deleteSound', id: studio.view.mySounds.find(({ name }) => name === 'One')!.id });
    await save();
    expect(names(await tab())).toEqual(['Three', 'Two']);
  });

  /** Something in the settings that is not about sounds. */
  const tune = (to: Studio, transpose: number) => {
    to.dispatch({ type: 'setInput', config: { ...to.view.input, transpose } });
    return to.listSaved();
  };
  const rename = (to: Studio, name: string) => {
    to.dispatch({ type: 'renameSound', id: to.view.mySounds[0]!.id, name });
    return to.listSaved();
  };
  const louder = (to: Studio, gainDb: number, which = 0) => {
    to.dispatch({ type: 'saveSound', patch: { ...to.view.mySounds[which]!, gainDb } });
    return to.listSaved();
  };
  const loudness = (of: Studio) => of.view.mySounds.map(({ gainDb }) => gainDb).sort();
  /** What somebody has who opens the app now. */
  const kept = async <T,>(what: (of: Studio) => T): Promise<T> => {
    const page = await tab();
    const found = what(page);
    await page.dispose();
    return found;
  };

  test('are as the tab has left them that has changed them, however often the other one saves something else', async () => {
    await open();
    make(studio, 'Mine');
    await save();
    let other = await tab();
    for (let day = 1; day <= 6; day++) {
      await rename(studio, `Mine ${day}`);
      await louder(studio, -day);
      await tune(other, day);
      await tune(studio, -day);
      // Each of them is closed and opened now and then.
      if (day % 3 === 0) await reload();
      else {
        await other.dispose();
        other = await tab();
      }
      expect([await kept(names), await kept(loudness)]).toEqual([[`Mine ${day}`], [-day]]);
    }
  });

  test('stay deleted when the other tab saves something else', async () => {
    await open();
    for (const name of ['One', 'Two']) make(studio, name);
    await save();
    const other = await tab();
    studio.dispatch({ type: 'deleteSound', id: studio.view.mySounds.find(({ name }) => name === 'One')!.id });
    await save();
    for (const transpose of [1, 2]) await tune(other, transpose);
    expect(await kept(names)).toEqual(['Two']);
  });

  test('are kept twice when both tabs have changed one, and not more often', async () => {
    await open();
    make(studio, 'Mine');
    await save();
    const other = await tab();
    await louder(studio, -1);
    // It has not seen that one, although it has saved since.
    await tune(other, 1);
    await louder(other, -2);
    expect(await kept(loudness)).toEqual([-1, -2]);
    // From here on each goes on with its own, and so does one that comes later and only looks.
    const third = await tab();
    for (const gainDb of [-3, -5]) {
      await louder(studio, gainDb);
      await tune(third, -gainDb);
      await louder(other, gainDb - 1);
      expect(await kept(loudness)).toEqual([gainDb, gainDb - 1]);
    }
    // The second one got its name as it was opened.
    const fourth = await tab();
    expect(names(fourth)).toEqual(['Mine', 'Mine 2']);
    await louder(fourth, -9, 1);
    expect(await kept(loudness)).toEqual([-5, -9]);
    // Whoever deletes one has not seen what others have made of it since.
    other.dispatch({ type: 'deleteSound', id: other.view.mySounds[0]!.id });
    await other.listSaved();
    expect(await kept(loudness)).toEqual([-5, -9]);
    studio.dispatch({ type: 'deleteSound', id: studio.view.mySounds[0]!.id });
    await save();
    expect(await kept(loudness)).toEqual([-9]);
    await louder(third, -7);
    expect(await kept(loudness)).toEqual([-7, -9]);
  });

  test('are changed in the storage as soon as there is room again', async () => {
    let storage!: Storage;
    await open((used) => (storage = used));
    make(studio, 'Mine');
    await save();
    const full = vi.spyOn(storage, 'setValue').mockImplementation(async function (this: Storage, key, value) {
      // What it would have written is known by then.
      if (typeof value !== 'string') value(await this.getValue(key));
      throw new DOMException('full', 'QuotaExceededError');
    });
    await louder(studio, -1);
    full.mockRestore();
    await save();
    expect(await kept(loudness)).toEqual([-1]);
  });

  test('are all written again when nothing is there any more', async () => {
    await open();
    make(studio, 'Mine');
    await save();
    await inStorage((storage) => storage.setValue('settings', ''));
    await tune(studio, 1);
    expect(await kept(names)).toEqual(['Mine']);
  });
});

describe('another song', () => {
  /** B is in the list and A is open. */
  let id: string;
  beforeEach(async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'B' });
    await save();
    id = studio.currentSong;
    await studio.replaceSong({ type: 'newProject', template: 'justPlay' });
    studio.dispatch({ type: 'renameProject', name: 'A' });
    await save();
  });

  test('is open for everybody at the same moment', async () => {
    const seen = new Set<string>();
    const look = () => seen.add(JSON.stringify([studio.view.project.name, studio.currentSong, studio.opened]));
    look();
    studio.subscribe(look);
    expect(await studio.openSaved(id)).toBe(true);
    look();
    expect(seen.size).toBe(2);
  });

  test('opens within the same tap when the open one is safe', () => {
    studio.dispatch({ type: 'newProject', template: 'slowSoul' });
    expect(studio.view.project.name).not.toBe('A');
  });
});

describe('a song that this browser cannot read', () => {
  let id: string;
  const damaged = new DOMException('Failed to read large IndexedDB value', 'DataError');
  const WHY = 'This browser could not read "Rainy day", so it stayed closed. It is still under Your songs.';
  const isDamaged = (storage: Storage) => void vi.spyOn(storage, 'openSong').mockRejectedValue(damaged);
  const settings = async () => JSON.parse((await value('settings'))!) as { input: { transpose: number }; mySounds: { name: string }[] };

  /** The last song, a guitar tuned down and a sound of one's own. */
  beforeEach(async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'Rainy day' });
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: -2 } });
    studio.dispatch({ type: 'saveSound', patch: { ...studio.view.project.tracks[0]!.patch, id: '', name: 'Mine' } });
    await save();
    id = studio.currentSong;
  });

  /** The settings are those from before, and what is played now is another song. */
  async function expectAllThere(): Promise<void> {
    expect(studio.view.input.transpose).toBe(-2);
    expect(studio.view.mySounds.map(({ name }) => name)).toEqual(['Mine']);
    const [song] = (await stored()).filter((one) => one.id === id);
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: 3 } });
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect(await settings()).toMatchObject({ input: { transpose: 3 }, mySounds: [{ name: 'Mine' }] });
    expect(studio.currentSong).not.toBe(id);
    expect(await stored()).toEqual([expect.objectContaining({ id: studio.currentSong, tempo: 77 }), song]);
  }

  test('costs nothing but the song at the start, and says so', async () => {
    await reload(isDamaged);
    expect(studio.said?.text).toBe(WHY);
    expect(studio.view.project.name).toBe('Untitled');
    await expectAllThere();
  });

  test('is named beside the settings when neither can be used', async () => {
    await studio.dispose();
    const newer = (await inStorage((storage) => storage.openSong(id)))!.project.replace('"version":1', '"version":2');
    await inStorage((storage) => storage.saveSong({ id, name: 'Rainy day', savedAt: 1 }, newer));
    await open((storage) => {
      const read = storage.getValue;
      vi.spyOn(storage, 'getValue').mockImplementation(function (this: Storage, key) {
        return key === 'settings' ? Promise.reject(damaged) : read.call(this, key);
      });
    });
    expect(studio.said?.text).toMatch(/^Your settings and My sounds could not be read\. Reload the page to try again\. .*newer version/);
  });

  test('is left where it is when it was held back and not even its name is known', async () => {
    await studio.dispose();
    localStorage.setItem('roadie.opening', id);
    let listing: { mockRestore(): void } | undefined;
    await open((storage) => (listing = vi.spyOn(storage, 'listSongs').mockRejectedValue(damaged)));
    listing!.mockRestore();
    expect(studio.heldBack).toBeNull();
    expect(studio.said?.text).toBe('This browser could not read your last song, so it stayed closed. It is still under Your songs.');
    await expectAllThere();
  });

  test('can be tried from the start screen without harm', async () => {
    await studio.dispose();
    localStorage.setItem('roadie.opening', id);
    await open(isDamaged);
    expect(studio.heldBack).toMatchObject({ id, name: 'Rainy day' });
    expect(await studio.openSaved(id)).toBe(false);
    expect(studio.said?.text).toBe(WHY);
    studio.dropHeldBack();
    expect(studio.said?.text).toBe(WHY);
    await expectAllThere();
  });

  test('leaves the open one alone when it is chosen from the list', async () => {
    await studio.replaceSong({ type: 'newProject', template: 'slowSoul' });
    studio.dispatch({ type: 'renameProject', name: 'Open' });
    await reload((storage) => {
      const read = storage.openSong;
      vi.spyOn(storage, 'openSong').mockImplementation(function (this: Storage, which) {
        return which === id ? Promise.reject(damaged) : read.call(this, which);
      });
    });
    for (let i = 1; i <= 2; i++) {
      expect(await studio.openSaved(id)).toBe(false);
      expect(heard).toEqual(Array(i).fill(WHY));
    }
    expect(studio.view.project.name).toBe('Open');
    await expect(studio.practice!.file(id)).rejects.toThrow('This browser could not read that song.');
    await expectAllThere();
  });

  test('may also be one whose text is gone while the list still has it', async () => {
    await studio.dispose();
    const request = indexedDB.open('roadie');
    await new Promise((resolve) => (request.onsuccess = resolve));
    const change = request.result.transaction(['projects'], 'readwrite');
    change.objectStore('projects').delete(id);
    await new Promise((resolve) => (change.oncomplete = resolve));
    await open();
    expect(studio.said?.text).toBe(WHY);
    expect((await studio.listSaved()).map(({ name }) => name)).toEqual(['Rainy day']);
  });

  test('is no matter in a browser that keeps nothing at all, where a reload does not help', async () => {
    await studio.dispose();
    vi.resetModules();
    vi.spyOn(indexedDB, 'open').mockImplementation(() => {
      throw new DOMException('Access is denied', 'SecurityError');
    });
    const page = (await (await import('../src/core/studio')).Studio.create(null, true)) as unknown as Studio;
    closing.push(() => page.dispose());
    const KEEPS_NOTHING = 'This browser keeps nothing for Roadie. Save your song as a file before you close this page.';
    expect(page.said?.text).toBe(KEEPS_NOTHING);
    page.dispatch({ type: 'setInput', config: { ...page.view.input, transpose: 5 } });
    await page.listSaved().catch(() => {});
    expect(page.said?.text).toBe(KEEPS_NOTHING);
    page.dispatch({ type: 'renameProject', name: 'Mine' });
    expect(await page.replaceSong({ type: 'newProject', template: 'empty' })).toBe(false);
    expect(page.said?.text).toMatch(/^"Mine" could not be saved in this browser, so it stays open/);
  });

  test('settings that could not be read are not replaced by those that stand in for them', async () => {
    let reading: { mockRestore(): void } | undefined;
    const cannotRead = (storage: Storage) => (reading = vi.spyOn(storage, 'getValue').mockRejectedValue(damaged));
    await reload(cannotRead);
    expect(studio.said?.text).toBe('Your settings and My sounds could not be read. Reload the page to try again.');
    // It was only for that moment.
    reading!.mockRestore();
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: 5 } });
    await save();
    expect(studio.said?.text).toBe(
      'Your settings and My sounds are not saved, because the ones from before could not be read. Reload the page to get them back.',
    );
    expect(await settings()).toMatchObject({ input: { transpose: -2 }, mySounds: [{ name: 'Mine' }] });
    await reload();
    expect(studio.view.input.transpose).toBe(-2);

    // They are gone for good, so that nothing is lost with them.
    await reload(cannotRead);
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: 5 } });
    await save();
    expect(await settings()).toMatchObject({ input: { transpose: 5 } });
  });
});

describe('while something is being recorded', () => {
  let id: string;
  beforeEach(async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'B' });
    await save();
    id = studio.currentSong;
    await studio.replaceSong({ type: 'newProject', template: 'justPlay' });
  });

  const ways = [
    ['a song from the list', () => studio.openSaved(id)],
    ['a file', () => studio.openFile(new File([JSON.stringify(studio.view.project)], 'x.roadie.json'))],
    ['a new song', () => studio.replaceSong({ type: 'newProject', template: 'slowSoul' })],
    ['an imported song', () => studio.replaceSong({ type: 'loadProject', json: JSON.stringify(studio.view.project) })],
    ['a song that Roadie writes', () => studio.create(studio.understand('house')!.brief)],
  ] as const;
  const sound = async () => {
    await studio.start();
    await settle();
  };

  test.each(ways)('%s does not open, and nothing is begun for it', async (_what, another) => {
    await sound();
    studio.dispatch({ type: 'recordOnFirstNote' });
    await settle();
    await FakeContext.last.render(0.1);
    studio.touchOn(1, 60, 100);
    await FakeContext.last.render(0.2);
    expect(studio.view.recording!.notes).toHaveLength(1);
    studio.dispatch({ type: 'renameProject', name: 'A' });
    const { currentSong, opened } = studio;
    window.dispatchEvent(new Event('pagehide'));
    await settle();
    const before = await stored();
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    expect(localStorage.getItem('roadie.opening')).toBeNull();
    for (let i = 1; i <= 2; i++) {
      expect(await another()).toBe(false);
      expect(heard.filter((text) => text.startsWith('Finish recording first.'))).toHaveLength(i);
    }
    expect([studio.currentSong, studio.opened, studio.view.project.name]).toEqual([currentSong, opened, 'A']);
    expect(studio.view.recording!.notes).toHaveLength(1);
    expect(await stored()).toEqual(before);
    expect(localStorage.getItem('roadie.opening')).toBeNull();
    // The change is still going to be saved.
    await save();
    expect(await stored()).toContainEqual(expect.objectContaining({ id: currentSong, tempo: 77 }));

    studio.touchOff(1);
    studio.dispatch({ type: 'toggleRecord' });
    await settle();
    await FakeContext.last.render(0.2);
    expect(studio.view.recording).toBeNull();
    expect(await another()).toBe(true);
    expect((await stored()).find((song) => song.id === currentSong)!.blocks).toBe(1);
  });

  /** The view does not show any of these. All three get the same words, whoever says them. */
  describe.each([
    ['the sound is still on its way', async () => {
      let ready = () => {};
      vi.spyOn(studio, 'start').mockReturnValueOnce(new Promise((resolve) => (ready = resolve)));
      studio.dispatch({ type: 'toggleRecord' });
      return async () => ready();
    }],
    ['it counts in', async () => {
      await sound();
      studio.dispatch({ type: 'toggleRecord' });
      return async () => studio.dispatch({ type: 'toggleRecord' });
    }],
    ['it waits for the first note', async () => {
      await sound();
      studio.dispatch({ type: 'recordOnFirstNote' });
      return async () => studio.dispatch({ type: 'recordOnFirstNote' });
    }],
  ])('or is about to be: %s', (_when, record) => {
    test.each(ways)('%s does not open, and the player hears why', async (_what, another) => {
      studio.dispatch({ type: 'renameProject', name: 'A' });
      await save();
      const stop = await record();
      expect(studio.view.recording).toBeNull();
      const { currentSong, opened } = studio;
      studio.dispatch({ type: 'setTempo', bpm: 77 });
      const before = await stored();
      heard.length = 0;
      for (let i = 1; i <= 2; i++) {
        expect(await another()).toBe(false);
        expect(heard).toEqual(Array(i).fill(TAKE_WOULD_BE_LOST));
      }
      expect([studio.currentSong, studio.opened, studio.view.project.name]).toEqual([currentSong, opened, 'A']);
      expect(await stored()).toEqual(before);
      await stop();
      await settle();
      expect(await another()).toBe(true);
    });
  });

  test('a take that is begun while the song is saved keeps it open, and the player hears why', async () => {
    await sound();
    studio.dispatch({ type: 'renameProject', name: 'A' });
    const another = studio.openSaved(id);
    studio.dispatch({ type: 'recordOnFirstNote' });
    expect(await another).toBe(false);
    expect(studio.view.project.name).toBe('A');
    expect(heard).toEqual([TAKE_WOULD_BE_LOST]);
  });
});

describe('while practising', () => {
  const PRACTISING = 'Finish practising first, then open the other song again.';
  const another = () => studio.replaceSong({ type: 'newProject', template: 'slowSoul' });
  beforeEach(async () => {
    await open();
    studio.dispatch({ type: 'renameProject', name: 'A' });
  });

  test('no other song opens, and the player hears why', async () => {
    const end = studio.practice!.begin(undefined, null, () => {});
    for (let i = 1; i <= 2; i++) {
      expect(await another()).toBe(false);
      expect(heard).toEqual(Array(i).fill(PRACTISING));
    }
    expect(studio.view.project.name).toBe('A');
    end();
    expect(await another()).toBe(true);
  });

  test('neither does one that was asked for just before', async () => {
    const opening = another();
    const end = studio.practice!.begin(undefined, null, () => {});
    expect(await opening).toBe(false);
    expect(heard).toEqual([PRACTISING]);
    expect(studio.view.project.name).toBe('A');
    end();
  });
});
