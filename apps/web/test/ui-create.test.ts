/** Writing a song from the Create view: what is opened, what is kept, and what is asked first. */
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, test, vi } from 'vitest';
import type { Brief } from '../src/core/compose';
import { StudioProvider } from '../src/core/react';
import { Storage } from '../src/core/storage';
import { Studio } from '../src/core/studio';
import { CreateView } from '../src/ui/create/CreateView';
import { COVERS, coverOf, describe as say, description, fields, IDEAS, losesWork, nextTake, trackToPlay, withStyle } from '../src/ui/create/state';
import { FakeContext, fakeBrowser, FakeMidi, settle } from './support/browser';
import { installDomShim, type ShimElement } from './support/dom';

let studio: Studio | undefined;
async function open(): Promise<Studio> {
  fakeBrowser(new FakeMidi());
  studio = await Studio.create();
  await settle();
  return studio;
}
afterEach(async () => {
  await studio?.dispose();
  studio = undefined;
  vi.unstubAllGlobals();
});
const wish = (words: string): Brief => studio!.understand(words)!.brief;

describe('a song that was asked for', () => {
  test('opens as real tracks, plays, and is kept with the others', async () => {
    const studio = await open();
    studio.dispatch({ type: 'renameProject', name: 'My own idea' });
    const before = studio.currentSong;
    expect(await studio.create(wish('Lo-fi for a rainy night at 78 bpm with trumpet'))).toBe(true);
    const { project } = studio.view;
    expect([project.name, project.tempo]).toEqual(['Lo-fi for a rainy night at 78 bpm with trumpet', 78]);
    expect(project.tracks.map(({ patch }) => patch.category).sort()).toEqual(['bass', 'drums', 'keys', 'leads', 'pads']);
    expect(project.tracks.flatMap(({ regions }) => regions.map(({ name }) => name))).toContain('Chorus');

    studio.dispatch({ type: 'playStop' });
    await vi.waitFor(() => expect(studio.audio.state).toBe('running'));
    await settle();
    expect(await FakeContext.last.render(2)).toBeGreaterThan(0.01);

    await vi.waitFor(async () => {
      const saved = await studio.listSaved();
      expect(saved.map(({ id }) => id)).toEqual(expect.arrayContaining([before, studio.currentSong]));
    }, 3000);
  });

  test('never replaces a song while it is being recorded', async () => {
    const studio = await open();
    await studio.start();
    await settle();
    studio.dispatch({ type: 'toggleRecord' });
    await settle(2);
    await FakeContext.last.render(4);
    await vi.waitFor(() => expect(studio.view.recording).not.toBeNull());
    const { name } = studio.view.project;
    expect(await studio.create(wish('house'))).toBe(false);
    expect(studio.view.project.name).toBe(name);
  });

  test('is only asked about when there is something to lose', async () => {
    const studio = await open();
    expect(losesWork(studio.view)).toBe(false);
    await studio.create(wish('house'));
    expect(losesWork(studio.view)).toBe(false);
    studio.dispatch({ type: 'setTempo', bpm: 99 });
    expect(losesWork(studio.view)).toBe(true);
  });

  test('has another take, with a name that tells them apart', async () => {
    const studio = await open();
    const first = wish('house');
    const second = nextTake(first);
    expect([second.name, nextTake(second).name]).toEqual(['House, take 2', 'House, take 3']);
    await studio.create(first);
    const notes = JSON.stringify(studio.view.project.tracks.map(({ regions }) => regions.map((r) => r.notes)));
    await studio.create(second);
    expect(JSON.stringify(studio.view.project.tracks.map(({ regions }) => regions.map((r) => r.notes)))).not.toBe(notes);
  });
});

describe('the form', () => {
  test('forgets the fields when the words change, or they would say two different things', async () => {
    const studio = await open();
    say('house');
    fields.set(wish('house'));
    say('jazz');
    expect([description.get(), fields.get()]).toEqual(['jazz', null]);
    await studio.create(wish('house'));
    const { project } = studio.view;
    expect(['drums', 'bass']).not.toContain(project.tracks.find(({ id }) => id === trackToPlay(project))!.patch.category);
  });

  test('a style brings its own tempo, mode and players, and drops sounds chosen for another', async () => {
    const studio = await open();
    const ambient = studio.styles().find(({ id }) => id === 'ambient')!;
    const brief = withStyle({ ...wish('fast metal'), name: 'Mine', root: 4, sounds: { bass: 'grinder-bass' } }, ambient);
    expect(brief).toMatchObject({ name: 'Mine', root: 4, style: 'ambient', minor: false, tempo: 65, sounds: {} });
    expect(brief.parts).not.toContain('drums');
  });

  test('every idea it suggests is understood', async () => {
    const studio = await open();
    for (const idea of IDEAS) {
      const { heard, missing } = studio.understand(idea)!;
      expect(heard.length, idea).toBeGreaterThan(1);
      expect(missing, idea).toEqual([]);
    }
  });
});

test('a song always has the same cover', () => {
  expect(coverOf('a-song')).toBe(coverOf('a-song'));
  const covers = new Set(Array.from({ length: 60 }, (_, i) => coverOf(`song ${i}`)));
  expect(covers.size).toBe(COVERS);
});

test('the question stays until the other song is open, and what is said goes with the song it is about', async () => {
  const studio = await open();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  studio.dispatch({ type: 'renameProject', name: 'Rainy day' });
  await studio.listSaved();
  const { currentSong } = studio;
  await studio.replaceSong({ type: 'newProject', template: 'justPlay' });
  studio.dispatch({ type: 'setTempo', bpm: 77 });
  say('house');
  const restoreDom = installDomShim();
  const page = document.body as unknown as ShimElement;
  const root = createRoot(document.body.appendChild(document.createElement('div')));
  const press = (words: string) =>
    act(async () => {
      page.querySelectorAll('button').find((one) => one.textContent.trim() === words)!.click();
      await settle();
    });
  const news = () => page.querySelector('.create-news')!.textContent;
  try {
    await act(async () => root.render(createElement(StudioProvider, { studio, children: createElement(CreateView) })));
    await act(async () => page.querySelector('form')!.dispatchEvent(new KeyboardEvent('submit') as never));
    const isAsking = () => page.querySelector('.create-ask') !== null;
    expect(isAsking()).toBe(true);
    const full = vi.spyOn(Storage.prototype, 'saveSong').mockRejectedValue(new DOMException('full', 'QuotaExceededError'));
    // The list has saved what was there before.
    await act(async () => studio.dispatch({ type: 'renameProject', name: 'Mine' }));
    await press('Create anyway');
    expect([studio.view.project.name, isAsking(), news()]).toEqual(['Mine', true, 'That did not work. Your song is as it was.']);
    expect(studio.said?.text).toMatch(/^"Mine" could not be saved in this browser, so it stays open/);
    full.mockRestore();
    await press('Create anyway');
    expect([studio.view.project.name, isAsking()]).toEqual(['House', false]);
    expect(news()).toMatch(/^House is ready: /);
    await act(async () => void (await studio.openSaved(currentSong)));
    expect([studio.view.project.name, news()]).toEqual(['Rainy day', '']);
  } finally {
    await act(async () => root.unmount());
    restoreDom();
    vi.restoreAllMocks();
  }
});

test.each(['the button', 'Escape'])('who thinks better of it while the open song is still being saved keeps it, with %s', async (way) => {
  const studio = await open();
  studio.dispatch({ type: 'setTempo', bpm: 77 });
  const { opened } = studio;
  say('house');
  const restoreDom = installDomShim();
  const page = document.body as unknown as ShimElement;
  const root = createRoot(document.body.appendChild(document.createElement('div')));
  const press = (words: string) =>
    act(async () => {
      page.querySelectorAll('button').find((one) => one.textContent.trim() === words)!.click();
      await settle();
    });
  // As on a slow phone.
  const { promise: isWritten, resolve: write } = Promise.withResolvers<void>();
  const real = Storage.prototype.saveSong;
  vi.spyOn(Storage.prototype, 'saveSong').mockImplementation(async function (this: Storage, ...song) {
    await isWritten;
    return real.apply(this, song);
  });
  try {
    await act(async () => root.render(createElement(StudioProvider, { studio, children: createElement(CreateView) })));
    await act(async () => page.querySelector('form')!.dispatchEvent(new KeyboardEvent('submit') as never));
    await press('Create anyway');
    const question = page.querySelector('.create-ask')!;
    if (way === 'Escape') {
      await act(async () => question.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }) as never));
    } else await press('Keep it open');
    expect(page.querySelector('.create-ask')).toBeNull();
    await act(async () => {
      write();
      expect(await studio.listSaved()).toHaveLength(1);
      await settle();
    });
    expect([studio.opened, studio.view.project.tempo, studio.view.canUndo]).toEqual([opened, 77, true]);
    // They know that it is as it was.
    expect([studio.said, page.querySelector('.create-news')!.textContent]).toEqual([null, '']);
    await act(async () => page.querySelector('form')!.dispatchEvent(new KeyboardEvent('submit') as never));
    await press('Create anyway');
    expect(studio.view.project.name).toBe('House');
  } finally {
    write();
    await act(async () => root.unmount());
    restoreDom();
    vi.restoreAllMocks();
  }
});
