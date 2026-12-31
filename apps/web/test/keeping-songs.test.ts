/**
 * No song is lost or saved over: when it is open in two tabs, when the browser cannot save or read it, and while
 * something is being recorded.
 */
import { forceCloseDatabase } from 'fake-indexeddb';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { Storage } from '../src/core/storage';
import { Studio } from '../src/core/studio';
import { fakeBrowser, FakeContext, settle } from './support/browser';

const LISTED = 'Both are kept under Your songs.';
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
async function value(key: string): Promise<string | undefined> {
  const storage = new Storage();
  const text = await storage.getValue(key);
  await storage.close();
  return text;
}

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
  /** Both have it open, as it was saved. */
  beforeEach(async () => {
    await open();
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

  test('is one song again when the other tab has deleted it', async () => {
    await other.deleteSaved(id);
    expect(await stored()).toEqual([]);
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await save();
    expect(await stored()).toEqual([expect.objectContaining({ id, tempo: 77 })]);
    expect(heard).toEqual([]);
    // The other one has not seen this version.
    other.dispatch({ type: 'setTempo', bpm: 90 });
    await other.listSaved();
    expect((await stored()).map(({ tempo }) => tempo).sort()).toEqual([77, 90]);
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
    await studio.newSong('empty');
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
    expect(await studio.newSong('empty')).toBe(true);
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
    await studio.newSong('justPlay');
    studio.dispatch({ type: 'renameProject', name: 'A1' });
    await save();
    studio.dispatch({ type: 'renameProject', name: 'A2' });
    full();
    heard = listen(studio);
  });

  test.each([
    ['a song from the list', () => studio.openSaved(id)],
    ['a file', () => studio.openFile(file())],
    ['a new song', () => studio.newSong('slowSoul')],
    ['an imported song', () => studio.openSong(JSON.stringify({ ...studio.view.project, name: 'Imported' }))],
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
    expect(await studio.newSong('empty')).toBe(true);
  });

  test('counts as unsaved while an earlier try is still on its way', async () => {
    window.dispatchEvent(new Event('pagehide'));
    expect(await studio.openSaved(id)).toBe(false);
    expect(studio.view.project.name).toBe('A2');
    expect(studio.said?.text).toBe(WHY);
  });

  test('is named, also when it is not the open one any more', async () => {
    studio.dispatch({ type: 'newProject', template: 'empty' });
    await settle();
    expect(heard).toEqual(['The last changes to "A2" could not be saved in this browser.']);
    studio.dispatch({ type: 'renameProject', name: 'C' });
    await save();
    studio.dispatch({ type: 'renameProject', name: 'D' });
    await save();
    // Once is enough, but the next song is another matter.
    const told = (name: string) => `"${name}" could not be saved in this browser. Save it as a file to be safe.`;
    expect(heard.slice(1)).toEqual([told('C')]);
    studio.saveFile();
    await studio.newSong('empty');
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

  test('keeps what is changed while the other one is on its way', async () => {
    saving.mockRestore();
    const mine = studio.currentSong;
    const real = storage.saveSong;
    let changes = 0;
    vi.spyOn(storage, 'saveSong').mockImplementation(async function (this: Storage, ...song) {
      if (changes++ < 3) studio.dispatch({ type: 'setTempo', bpm: 90 + changes });
      return real.apply(this, song);
    });
    expect(await studio.openSaved(id)).toBe(true);
    expect(await stored()).toContainEqual(expect.objectContaining({ id: mine, name: 'A2', tempo: 93 }));
  });

  test('is no reason to open the song that was chosen before the last one', async () => {
    saving.mockRestore();
    const [first, second] = await Promise.all([studio.openSaved(id), studio.newSong('slowSoul')]);
    expect([first, second]).toEqual([false, true]);
    expect(studio.view.project.name).not.toBe('B');
    // Staying is a choice too.
    const { opened, currentSong } = studio;
    expect(await Promise.all([studio.openSaved(id), studio.openSaved(currentSong)])).toEqual([false, true]);
    expect(studio.opened).toBe(opened);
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
    await studio.newSong('slowSoul');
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
    await studio.newSong('justPlay');
    await studio.start();
    await settle();
    studio.dispatch({ type: 'recordOnFirstNote' });
    await settle();
    await FakeContext.last.render(0.1);
    studio.touchOn(1, 60, 100);
    await FakeContext.last.render(0.2);
    expect(studio.view.recording!.notes).toHaveLength(1);
  });

  test.each([
    ['a song from the list', () => studio.openSaved(id)],
    ['a file', () => studio.openFile(new File([JSON.stringify(studio.view.project)], 'x.roadie.json'))],
    ['a new song', () => studio.newSong('slowSoul')],
    ['an imported song', () => studio.openSong(JSON.stringify(studio.view.project))],
    ['a song that Roadie writes', () => studio.create(studio.understand('house')!.brief)],
  ] as const)('%s does not open, and nothing is begun for it', async (_what, another) => {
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
});
