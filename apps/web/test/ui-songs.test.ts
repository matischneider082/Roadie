/** The sheet with the songs: it goes only when another song is open, and stays with the reason beside it when not. */
import { act, createElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { StudioProvider } from '../src/core/react';
import { Storage } from '../src/core/storage';
import { Studio } from '../src/core/studio';
import { Notice } from '../src/ui/frame/Notice';
import { SongsSheet } from '../src/ui/songs/SongsSheet';
import { fakeBrowser, FakeContext, settle } from './support/browser';
import { installDomShim, type ShimElement } from './support/dom';

let studio: Studio;
let root: Root;
let restoreDom: () => void;
let isClosed: boolean;
const page = () => document.body as unknown as ShimElement;
const buttons = () => page().querySelectorAll('button');
const notice = () => page().querySelector('.notice')?.textContent ?? null;
const press = (words: string) =>
  act(async () => {
    const said = buttons().map((one) => (one.getAttribute('aria-label') ?? one.textContent).trim());
    const at = said.includes(words) ? said.indexOf(words) : said.findIndex((text) => text.startsWith(words));
    const button = buttons()[at];
    if (!button) throw new Error(`No ${words} among ${said.join(', ')}`);
    button.click();
    await settle();
  });

/** As the app does: the sheet as long as it is open, and what there is to say. */
function draw(): void {
  const close = () => {
    isClosed = true;
    draw();
  };
  const sheet = createElement(SongsSheet, { key: 'sheet', onClose: close, onPlaySong: () => {} });
  const children = [!isClosed && sheet, createElement(Notice, { key: 'notice', beside: isClosed ? null : 'songs' })];
  root.render(createElement(StudioProvider, { studio, children }));
}

beforeEach(async () => {
  fakeBrowser();
  vi.stubGlobal('location', { hash: '', pathname: '/' });
  vi.spyOn(console, 'error').mockImplementation(() => {});
  studio = await Studio.create();
  studio.dispatch({ type: 'renameProject', name: 'Rainy day' });
  await studio.listSaved();
  await studio.replaceSong({ type: 'newProject', template: 'justPlay' });
  studio.dispatch({ type: 'renameProject', name: 'Mine' });
  studio.dispatch({ type: 'addRegion', track: studio.view.project.tracks[0]!.id, start: 0, len: 3840 });
  restoreDom = installDomShim();
  isClosed = false;
  root = createRoot(document.body.appendChild(document.createElement('div')));
  await act(async () => draw());
  // Reading the list takes as long as it takes.
  for (let i = 0; i < 100 && !page().querySelector('.saved-song'); i++) await act(() => settle());
});
afterEach(async () => {
  await act(async () => root.unmount());
  restoreDom();
  await studio.dispose();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const isOpen = (name: string) => studio.view.project.name === name;

test('a song from the list opens, and the sheet goes', async () => {
  await press('Rainy day');
  expect([isOpen('Rainy day'), isClosed]).toEqual([true, true]);
});

test('during a recording nothing opens, and the sheet stays with the reason beside it', async () => {
  await act(async () => {
    await studio.start();
    studio.dispatch({ type: 'recordOnFirstNote' });
    await settle();
    await FakeContext.last.render(0.1);
    studio.touchOn(1, 60, 100);
    await FakeContext.last.render(0.2);
  });
  expect(studio.view.recording).not.toBeNull();
  for (const words of ['Rainy day', 'Empty', 'Start new']) {
    await press(words);
    expect([isOpen('Mine'), isClosed], words).toEqual([true, false]);
    // The second of them only asks whether this song may be closed.
    if (words !== 'Empty') expect(notice()).toMatch(/^Finish recording first/);
    await act(async () => page().querySelector('.notice')?.click());
    expect(notice()).toBeNull();
  }
});

test('a song that cannot be saved stays, until it was saved as a file', async () => {
  studio.dispatch({ type: 'renameProject', name: 'Mine too' });
  vi.spyOn(Storage.prototype, 'saveSong').mockRejectedValue(new DOMException('full', 'QuotaExceededError'));
  for (const words of ['Rainy day', 'Empty', 'Start new']) {
    await press(words);
    expect([isOpen('Mine too'), isClosed], words).toEqual([true, false]);
    if (words !== 'Empty') expect(notice()).toMatch(/^"Mine too" could not be saved in this browser, so it stays open/);
    await act(async () => page().querySelector('.notice')?.click());
  }
  const files = vi.spyOn(URL, 'createObjectURL');
  await press('Save as a file');
  expect(files).toHaveBeenCalledOnce();
  await press('Start new');
  expect([isOpen('Mine too'), isClosed]).toEqual([false, true]);
});

test('whoever thinks better of it while the open song is still being saved keeps it', async () => {
  const { opened } = studio;
  // As on a slow phone.
  const { promise: isWritten, resolve: write } = Promise.withResolvers<void>();
  const real = Storage.prototype.saveSong;
  vi.spyOn(Storage.prototype, 'saveSong').mockImplementation(async function (this: Storage, ...song) {
    await isWritten;
    return real.apply(this, song);
  });
  studio.dispatch({ type: 'setTempo', bpm: 77 });
  for (const words of ['Empty', 'Start new', 'Keep playing']) await press(words);
  await act(async () => {
    write();
    await studio.listSaved();
    await settle();
  });
  expect([studio.opened, studio.view.project.tempo, studio.view.canUndo, isClosed, notice()]).toEqual([opened, 77, true, false, null]);
  for (const words of ['Empty', 'Start new']) await press(words);
  expect([isOpen('Mine'), isClosed]).toEqual([false, true]);
});

test('a song that cannot be read says so, and the sheet stays', async () => {
  vi.spyOn(Storage.prototype, 'openSong').mockRejectedValue(new DOMException('damaged', 'DataError'));
  await press('Rainy day');
  expect(notice()).toMatch(/^This browser could not read "Rainy day"/);
  expect([isOpen('Mine'), isClosed]).toEqual([true, false]);
});

test('the list goes along when the open song gets a place of its own', async () => {
  const openNow = () => page().querySelectorAll('.saved-song').filter((row) => row.textContent.includes('Open now')).length;
  await act(async () => void (await studio.listSaved()));
  // Another tab has saved it.
  const storage = new Storage();
  const { project, savedAt } = (await storage.openSong(studio.currentSong))!;
  const theirs = project.replace('"Mine"', '"Mine elsewhere"');
  await storage.saveSong({ id: studio.currentSong, name: 'Mine elsewhere', savedAt: savedAt! + 1 }, theirs);
  await storage.close();
  await act(async () => {
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await studio.listSaved();
    await settle();
  });
  expect(notice()).toMatch(/^"Mine" was also changed in another tab/);
  expect(page().querySelectorAll('.saved-song').map((row) => row.textContent.replace(/(Open now|just now).*/i, '')).sort()).toEqual(
    ['Mine', 'Mine elsewhere', 'Rainy day'],
  );
  expect(openNow()).toBe(1);
});

test('a list that can be read again does not go on saying that it cannot', async () => {
  vi.spyOn(Storage.prototype, 'listSongs').mockRejectedValueOnce(new DOMException('closed', 'InvalidStateError'));
  await press('Delete Rainy day');
  await press('Delete');
  const problem = () => page().querySelector('.problem')?.textContent ?? null;
  expect(problem()).toMatch(/could not be read/);
  await press('Delete Mine');
  await press('Delete');
  expect(problem()).toBeNull();
});
