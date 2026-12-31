/** What the app has to say is seen each time it is said, and only then. */
import { act, createElement, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { StudioProvider } from '../src/core/react';
import { Storage } from '../src/core/storage';
import { Studio } from '../src/core/studio';
import { Notice } from '../src/ui/frame/Notice';
import { openBrowser, PretendHost, SECRET } from './jam-host';
import { fakeBrowser, FakeContext, settle } from './support/browser';
import { installDomShim, type ShimElement } from './support/dom';

let studio: Studio;
beforeEach(() => vi.spyOn(console, 'error').mockImplementation(() => {}));
afterEach(async () => {
  await studio?.dispose();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function open(): Promise<void> {
  fakeBrowser();
  studio = await Studio.create();
  await settle();
}
/** The core refuses it, always in the same words. */
const notASong = () => studio.dispatch({ type: 'loadProject', json: 'holiday' });
/** Every time that something was said, in order. */
function listen(): string[] {
  const heard: string[] = [];
  let last = studio.said;
  studio.subscribe(() => {
    if (studio.said && studio.said !== last) heard.push(studio.said.text);
    last = studio.said;
  });
  return heard;
}

describe('a notice', () => {
  test('of the core is said again when the same thing goes wrong again', async () => {
    await open();
    const heard = listen();
    notASong();
    notASong();
    expect(heard).toHaveLength(2);
    expect(heard[1]).toBe(heard[0]);
    expect(studio.view.notice).toBe(heard[0]);
  });

  test('of the page is said again too, and does not hide the next one of the core', async () => {
    await open();
    const heard = listen();
    notASong();
    studio.shareSounds();
    studio.shareSounds();
    notASong();
    expect(heard).toEqual([heard[0], 'There is no sound of your own to share yet.', 'There is no sound of your own to share yet.', heard[0]]);
    expect(studio.view.notice).toBe(heard[0]);
  });

  test('is not said again when something else changes', async () => {
    await open();
    await studio.start();
    await settle();
    studio.dispatch({ type: 'recordOnFirstNote' });
    await settle();
    await FakeContext.last.render(0.1);
    studio.touchOn(1, 60, 100);
    await FakeContext.last.render(0.2);
    expect(studio.view.recording).not.toBeNull();
    const heard = listen();
    studio.dispatch({ type: 'newProject', template: 'empty' });
    studio.shareSounds();
    expect(heard).toEqual([expect.stringMatching(/^Finish recording first/), 'There is no sound of your own to share yet.']);
    // The core still has its own words, and sends them along with every note.
    const { view } = studio;
    studio.touchOff(1);
    studio.touchOn(2, 64, 100);
    await FakeContext.last.render(0.2);
    expect(studio.view.recording!.notes.length).toBeGreaterThan(view.recording!.notes.length);
    expect(heard).toHaveLength(2);
  });

  test('from before the page was there is said once', async () => {
    fakeBrowser();
    studio = await Studio.create('Something from before.');
    expect(studio.said).toEqual({ text: 'Something from before.' });
    studio.dispatch({ type: 'endGesture' });
    expect(studio.said).toBeNull();
  });
});

test('a guest is told again too', async () => {
  openBrowser(`#join=${SECRET}`);
  new PretendHost();
  studio = await Studio.create();
  expect(studio.jam).not.toBeNull();
  const heard = listen();
  studio.saveFile();
  studio.saveFile();
  for (let i = 0; i < 2; i++) studio.dispatch({ type: 'newProject', template: 'empty' });
  expect(heard).toHaveLength(4);
  expect(heard[1]).toBe(heard[0]);
  expect(heard[3]).toBe(heard[2]);
  // Something else that is drawn anew.
  studio.openTuner();
  expect(heard).toHaveLength(4);
});

describe('on the screen', () => {
  let restoreDom: () => void;
  let root: Root;
  const page = () => document.body as unknown as ShimElement;
  const shown = () => page().querySelector('.notice')?.textContent ?? null;
  const draw = async (children: ReactNode = createElement(Notice, { beside: null })) => {
    await act(async () => root.render(createElement(StudioProvider, { studio, children })));
  };
  beforeEach(async () => {
    await open();
    restoreDom = installDomShim();
    root = createRoot(document.body.appendChild(document.createElement('div')));
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    restoreDom();
  });

  test('the same words come back when they are said again', async () => {
    await draw();
    await act(async () => notASong());
    const words = shown();
    expect(words).toBeTruthy();
    await act(async () => page().querySelector('.notice')!.click());
    expect(shown()).toBeNull();
    await act(async () => notASong());
    expect(shown()).toBe(words);
  });

  test('is what the very next action has taken away already', async () => {
    await draw();
    await act(async () => {
      notASong();
      studio.dispatch({ type: 'endGesture' });
    });
    expect(shown()).toBeTruthy();
  });

  test('what was said behind something else is waiting for the one who comes back', async () => {
    // As behind the start screen, which the first tap takes away, or behind the player for songs.
    await draw(createElement('p'));
    await act(async () => notASong());
    await act(async () => {
      await studio.start();
      await settle();
    });
    await draw();
    expect(shown()).toBeTruthy();
  });

  test('its time does not run while the tab is out of sight', async () => {
    const look = async (visibilityState: DocumentVisibilityState) => {
      Object.assign(document, { visibilityState });
      await act(async () => void document.dispatchEvent(new KeyboardEvent('visibilitychange')));
    };
    await draw();
    vi.useFakeTimers();
    try {
      await look('hidden');
      await act(async () => studio.shareSounds());
      await act(async () => vi.advanceTimersByTime(60_000));
      expect(shown()).toBeTruthy();
      await look('visible');
      await act(async () => vi.advanceTimersByTime(3000));
      expect(shown()).toBeTruthy();
      await act(async () => vi.advanceTimersByTime(7000));
      expect(shown()).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  test('that a song stays open is over when it does not', async () => {
    await draw();
    studio.dispatch({ type: 'renameProject', name: 'Mine' });
    const full = vi.spyOn(Storage.prototype, 'saveSong').mockRejectedValue(new DOMException('full', 'QuotaExceededError'));
    const another = () => act(async () => void (await studio.replaceSong({ type: 'newProject', template: 'slowSoul' })));
    await another();
    expect(shown()).toMatch(/^"Mine" could not be saved in this browser, so it stays open/);
    await act(async () => studio.saveFile());
    expect(shown()).toBeTruthy();
    await another();
    expect(studio.view.project.name).not.toBe('Mine');
    expect(shown()).toBeNull();
    full.mockRestore();
  });

  test('that both songs are kept is still there when another one is open', async () => {
    await draw();
    studio.dispatch({ type: 'renameProject', name: 'Mine' });
    await studio.listSaved();
    const storage = new Storage();
    const { savedAt, project } = (await storage.openSong(studio.currentSong))!;
    await storage.saveSong({ id: studio.currentSong, name: 'Theirs', savedAt: savedAt! + 1 }, project.replace('"Mine"', '"Theirs"'));
    await storage.close();
    studio.dispatch({ type: 'setTempo', bpm: 77 });
    await act(async () => void (await studio.replaceSong({ type: 'newProject', template: 'slowSoul' })));
    expect(studio.view.project.name).not.toBe('Mine');
    expect(shown()).toBe('"Mine" was also changed in another tab. Both are kept under Your songs.');
  });

  test('an old notice does not begin again when the view with it comes back', async () => {
    await draw();
    await act(async () => notASong());
    await act(async () => page().querySelector('.notice')!.click());
    await draw(createElement('p'));
    await draw();
    expect(shown()).toBeNull();
  });
});
