/**
 * What the first screen says and asks: about a song from a link, about the last song after a crash, and when no sound comes:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { SessionCore } from '../../src/core/session';
import { coreModule } from '../support/core';
import { browserPath, Look, type Page } from './browser';

const CODE = 'a'.repeat(43);
const LINK = `#project=${CODE}`;

/** The server with the song. Every question waits in `asked` until the test answers it. */
const SERVER = `
  const real = window.fetch;
  window.asked = [];
  window.fetch = (address, options) => {
    if (!String(address).endsWith('/project-import')) return real(address, options);
    return new Promise((resolve, reject) => {
      const one = {
        code: options.headers['X-Roadie-Import'],
        isOff: false,
        answer: (status, body = null) => resolve(new Response(body, { status })),
        cut: () => reject(new TypeError('Failed to fetch')),
      };
      options.signal.addEventListener('abort', () => { one.isOff = true; reject(options.signal.reason); });
      window.asked.push(one);
    });
  };
`;
/** The engine arrives when the test lets it. */
const SLOW_ENGINE = `
  const add = AudioWorklet.prototype.addModule;
  const allowed = new Promise((resolve) => (window.letEngineIn = resolve));
  AudioWorklet.prototype.addModule = async function (...all) { await allowed; return add.apply(this, all); };
`;
const LOST_ENGINE = `
  const add = AudioWorklet.prototype.addModule;
  AudioWorklet.prototype.addModule = function (...all) { return window.isBack ? add.apply(this, all) : Promise.reject(new DOMException('Unable to load', 'AbortError')); };
`;
/** The browser's question about MIDI devices, for as long as nobody answers it. */
const ASKING = `navigator.requestMIDIAccess = () => new Promise(() => {});`;
const NO_ENGINE = `delete BaseAudioContext.prototype.audioWorklet; delete AudioContext.prototype.audioWorklet;`;

/** A song as the server keeps it. */
const sent = (name: string): string => {
  const session = new SessionCore(coreModule);
  session.dispatch({ type: 'newProject', template: 'slowSoul' });
  session.dispatch({ type: 'renameProject', name });
  return session.projectJson();
};

describe.skipIf(!browserPath)('the questions before the start', () => {
  let look: Look;
  let page: Page;
  beforeAll(async () => {
    look = await Look.start();
  }, 120_000);
  afterAll(() => look?.stop(), 30_000);
  afterEach(async () => {
    const errors = page?.errors ?? [];
    await page?.close();
    expect(errors).toEqual([]);
  });

  const START = 'document.querySelector(".start-button")';
  const STUDIO = '!document.querySelector(".start-screen")';
  const SOUNDS = 'studio.audio.state === "running"';
  const says = (words: string) => page.until(`document.body.innerText.includes(${JSON.stringify(words)})`, 8000);
  const screen = () => page.text('.start-screen');
  /** The answers from left to right, the filled one with a star. */
  const answers = () =>
    page.evaluate<string[]>(`[...document.querySelectorAll('.start-actions button')]
      .sort((a, b) => a.getBoundingClientRect().left - b.getBoundingClientRect().left)
      .map((one) => (one.classList.contains('answer') ? '*' : '') + one.innerText.trim())`);
  const inFocus = () => page.evaluate<string>('document.activeElement.innerText?.trim() ?? ""');
  const reload = async () => {
    await page.evaluate('void (window.leaving = true)');
    await page.send('Page.reload');
    await page.until('!window.leaving && window.studio && document.querySelector(".start-screen button")');
    await page.rest();
  };
  /** A song saves itself a moment after a change, or as soon as somebody asks for the list. */
  const saved = async (name: string) =>
    expect(await page.evaluate<string[]>('studio.listSaved().then((all) => all.map((one) => one.name))')).toContain(name);
  /** The page as it opens at an address, before anything was touched. */
  const arrive = async ({ hash = '', before = '', size }: { hash?: string; before?: string; size?: [number, number] } = {}) => {
    page = await look.home({ size });
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: SERVER + before });
    await page.evaluate(`history.replaceState(null, '', location.pathname + ${JSON.stringify(hash)})`);
    await reload();
  };
  const answer = async (status: number, body?: string) => {
    await page.until('asked.length > 0', 8000);
    await page.evaluate(`asked.at(-1).answer(${status}, ${JSON.stringify(body ?? null)})`);
  };

  describe('a song from a link', () => {
    it('is offered in words that a player would use', async () => {
      await arrive({ hash: LINK });
      expect(await screen()).toBe('Open the song from this link? Roadie saves a copy in this browser. What you change here leaves the original as it is. Not now Open a copy');
      expect(await answers()).toEqual(['Not now', '*Open a copy']);
      expect(await page.evaluate('asked.length')).toBe(0);
    }, 60_000);

    it('opens with one tap, with sound', async () => {
      await arrive({ hash: LINK });
      await page.press('Open a copy');
      await answer(200, sent('Ada’s blues'));
      await page.until(STUDIO, 8000);
      expect(await page.evaluate(`[studio.view.project.name, ${SOUNDS}, asked.length, asked[0].code]`)).toEqual(['Ada’s blues', true, 1, CODE]);
    }, 60_000);

    it('shows that it is on its way, and can be stopped', async () => {
      await arrive({ hash: LINK, before: ASKING });
      const before = await page.evaluate('studio.view.project.name');
      await page.press('Open a copy');
      await says('Opening the song');
      // The same tap makes the browser ask.
      expect(await screen()).toContain('If the browser asks about MIDI devices, choose Allow.');
      expect(await answers()).toEqual(['Cancel']);
      expect(await page.evaluate('document.querySelector(".start-strings").getAnimations({ subtree: true }).length')).toBeGreaterThan(0);
      await page.press('Cancel');
      expect(await page.evaluate('asked[0].isOff')).toBe(true);
      await says('Open the song from this link?');
      // Whatever still comes of the first try is not wanted any more.
      await answer(200, sent('Too late'));
      await page.rest();
      expect(await page.evaluate('studio.view.project.name')).toBe(before);
      expect(await answers()).toEqual(['Not now', '*Open a copy']);
    }, 60_000);

    it('says after three seconds that it takes longer than usual', async () => {
      await arrive({ hash: LINK });
      await page.press('Open a copy');
      await says('Opening the song');
      expect(await screen()).not.toContain('longer than usual');
      await page.until('document.querySelector(".start-screen [role=status]")?.textContent.includes("This takes longer than usual")', 5000);
      expect(await screen()).toContain('This takes longer than usual');
      await answer(200, sent('At last'));
      await page.until(STUDIO, 8000);
    }, 60_000);

    it('can be asked for again when nothing was reached', async () => {
      await arrive({ hash: LINK });
      await page.press('Open a copy');
      await page.until('asked.length === 1', 8000);
      await page.evaluate('asked[0].cut()');
      await says('The song could not be loaded');
      expect(await screen()).toContain('Check your connection');
      expect(await answers()).toEqual(['Go on without it', '*Try again']);
      await page.press('Try again');
      await page.until('asked.length === 2', 8000);
      await answer(503);
      await says('The song could not be loaded');
      await page.press('Try again');
      await page.until('asked.length === 3', 8000);
      await answer(200, sent('Third time lucky'));
      await page.until(STUDIO, 8000);
      expect(await page.evaluate('studio.view.project.name')).toBe('Third time lucky');
    }, 60_000);

    it('says when the link has been used or is too old, and what to do then', async () => {
      await arrive({ hash: LINK });
      await page.press('Open a copy');
      await answer(404);
      await says('This link no longer works');
      expect(await screen()).toContain('Ask for a new one');
      expect(await answers()).toEqual(['*Go on to Roadie']);
      await page.press('Go on to Roadie');
      await page.until(START, 8000);
    }, 60_000);

    it('says when Roadie cannot read the song, and why', async () => {
      await arrive({ hash: LINK });
      await page.press('Open a copy');
      await answer(200, sent('From tomorrow').replace(/"version":\d+/, '"version":999'));
      await says('This song could not be opened');
      expect(await screen()).toContain('saved by a newer version of Roadie');
      expect(await screen()).not.toContain('Your current song');
      expect(await answers()).toEqual(['*Go on to Roadie']);
    }, 60_000);

    it('says at once when a part of the link is missing', async () => {
      await arrive({ hash: LINK.slice(0, -5) });
      await says('This link is not complete');
      expect(await answers()).toEqual(['*Go on to Roadie']);
      expect(await page.evaluate('asked.length')).toBe(0);
    }, 60_000);

    it('is still offered after a reload, until it was answered', async () => {
      await arrive({ hash: LINK });
      expect(await page.evaluate('location.hash')).toBe('');
      await reload();
      await says('Open the song from this link?');
      await page.press('Not now');
      await page.until(START, 8000);
      await reload();
      expect(await page.has('.start-button')).toBe(true);
      // Nor does it come back once it is open.
      await arrive({ hash: LINK });
      await page.press('Open a copy');
      await answer(200, sent('Only once'));
      await page.until(STUDIO, 8000);
      await reload();
      expect(await page.has('.start-button')).toBe(true);
    }, 90_000);

    it('opens in silence as well', async () => {
      await arrive({ hash: LINK, before: LOST_ENGINE });
      await page.press('Open a copy');
      await answer(200, sent('Ada’s blues'));
      await says('There is no sound');
      expect(await page.evaluate('studio.view.project.name')).toBe('Ada’s blues');
    }, 60_000);
  });

  describe('for whoever has only a keyboard', () => {
    const MODAL = 'document.querySelector(".start-screen [aria-modal=true]")';

    it('the focus is on the harmless answer, and Escape gives it', async () => {
      await arrive({ hash: LINK });
      expect(await page.evaluate(`${MODAL}?.role`)).toBe('dialog');
      expect(await inFocus()).toBe('Not now');
      await page.press('Open a copy');
      await says('Opening the song');
      expect(await inFocus()).toBe('Cancel');
      await page.key('Escape');
      expect(await page.evaluate('asked[0].isOff')).toBe(true);
      expect(await inFocus()).toBe('Not now');
      await page.press('Open a copy');
      await page.until('asked.length === 2', 8000);
      await page.evaluate('asked[1].cut()');
      await says('The song could not be loaded');
      expect(await inFocus()).toBe('Go on without it');
      await page.key('Escape');
      await page.until(START, 8000);
      expect(await inFocus()).toContain('Tap to start');
      // Here Escape has nothing to say no to.
      await page.key('Escape');
      expect(await page.has('.start-button')).toBe(true);
    }, 60_000);

    it('one long press gives one answer', async () => {
      await arrive({ hash: LINK });
      const enter = { key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: '\r' };
      await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
      await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
      expect(await inFocus()).toBe('Open a copy');
      await page.send('Input.dispatchKeyEvent', { type: 'keyDown', ...enter });
      await says('Opening the song');
      for (let i = 0; i < 4; i++) await page.send('Input.dispatchKeyEvent', { type: 'keyDown', autoRepeat: true, ...enter });
      await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...enter });
      await page.rest();
      expect(await page.evaluate('asked.map((one) => one.isOff)')).toEqual([false]);
      await says('Opening the song');
    }, 60_000);

    it('no sound can be answered with Escape too', async () => {
      await arrive({ before: LOST_ENGINE });
      await page.key('Enter');
      await says('There is no sound');
      expect(await page.evaluate(`${MODAL}?.role`)).toBe('alertdialog');
      expect(await inFocus()).toBe('Carry on without sound');
      await page.key('Escape');
      await page.until(STUDIO, 8000);
    }, 60_000);
  });

  describe('the last song, when the page did not survive it', () => {
    const crash = async () => {
      page = await look.home();
      await page.evaluate(`(async () => {
        await studio.replaceSong({ type: 'newProject', template: 'slowSoul' });
        studio.dispatch({ type: 'renameProject', name: 'Rehearsal on Tuesday' });
      })()`);
      await saved('Rehearsal on Tuesday');
      const id = await page.evaluate<string>('studio.currentSong');
      await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `localStorage.setItem('roadie.opening', ${JSON.stringify(id)});` });
      await reload();
      await says('Your last song stayed closed');
    };

    it('says where it is to be found', async () => {
      await crash();
      expect(await screen()).toContain('Rehearsal on Tuesday');
      expect(await screen()).toContain('at the top left');
      expect(await answers()).toEqual(['Open it anyway', '*Start empty']);
      // The checks of song safety look for this name.
      expect(await page.text('#held-title')).toBe('Your last song stayed closed');
    }, 60_000);

    it('has the focus on the harmless answer', async () => {
      await crash();
      expect(await page.evaluate('document.querySelector(".start-screen [aria-modal=true]")?.role')).toBe('alertdialog');
      expect(await inFocus()).toBe('Start empty');
      await page.key('Enter');
      await page.until(`${STUDIO} && ${SOUNDS}`, 8000);
      expect(await page.evaluate('studio.view.project.name')).not.toBe('Rehearsal on Tuesday');
    }, 60_000);

    it('stays closed with Escape, which no browser takes for a tap', async () => {
      await crash();
      await page.key('Escape');
      await page.until(START, 8000);
      expect(await page.evaluate('[studio.heldBack, studio.audio.state]')).toEqual([null, 'off']);
    }, 60_000);
  });

  describe('the start', () => {
    it('tells a newcomer what this is, and where to read on', async () => {
      await arrive();
      expect(await screen()).toContain('Play, record and mix in the browser. No instrument or account needed.');
      const guide = await page.evaluate<[string, string, number]>(`(() => {
        const link = document.querySelector('.start-screen a');
        return [link.innerText.trim(), link.href, link.getBoundingClientRect().height];
      })()`);
      expect(guide).toEqual(['What is Roadie?', 'https://getroadie.cloud/guide/what-roadie-is/', 48]);
      // It lies over the button that fills the screen.
      expect(await page.evaluate(`(() => {
        const { x, y, width, height } = document.querySelector('.start-screen a').getBoundingClientRect();
        return document.elementFromPoint(x + width / 2, y + height / 2).closest('a') !== null;
      })()`)).toBe(true);
    }, 60_000);

    it('greets whoever comes back with their song', async () => {
      await arrive();
      await page.tap('.start-button');
      await page.until(STUDIO, 8000);
      await page.evaluate('studio.dispatch({ type: "renameProject", name: "Rehearsal on Tuesday" })');
      await saved('Rehearsal on Tuesday');
      await reload();
      expect(await screen()).toContain('Rehearsal on Tuesday');
      expect(await screen()).not.toContain('No instrument');
      expect(await page.has('.start-screen a')).toBe(false);
    }, 60_000);

    it('speaks to whoever brings a keyboard as well', async () => {
      await arrive();
      expect(await screen()).toContain('If the browser asks about MIDI devices, choose Allow. That lets Roadie hear your keyboard or guitar.');
    }, 60_000);

    it('shows that it is at work, and says when that takes long', async () => {
      await arrive({ before: SLOW_ENGINE });
      await page.tap('.start-button');
      await says('Starting');
      const news = 'document.querySelector(".start-screen [role=status]").textContent';
      expect(await page.evaluate(`[${START}.ariaBusy, ${news}]`)).toEqual(['true', 'Starting']);
      await page.until(`${news} === 'This takes longer than usual'`, 5000);
      expect(await page.evaluate(`${START}.innerText`)).toContain('This takes longer than usual');
      expect(await page.evaluate('document.querySelector(".start-strings").getAnimations({ subtree: true }).filter((one) => one.playState === "running").length')).toBeGreaterThan(0);
      await page.evaluate('letEngineIn()');
      await page.until(`${STUDIO} && ${SOUNDS}`, 8000);
    }, 60_000);

    it('offers no second try where none can help', async () => {
      await arrive({ before: NO_ENGINE });
      await page.tap('.start-button');
      await says('There is no sound');
      await says('This browser cannot run the sound engine');
      expect(await answers()).toEqual(['*Carry on without sound']);
    }, 60_000);

    it('offers one where it can', async () => {
      await arrive({ before: LOST_ENGINE });
      await page.tap('.start-button');
      await says('There is no sound');
      expect(await answers()).toEqual(['Carry on without sound', '*Try again']);
      await page.evaluate('void (window.isBack = true)');
      await page.press('Try again');
      await page.until(`${STUDIO} && ${SOUNDS}`, 8000);
    }, 60_000);

    it.each([[384, 216], [320, 256], [844, 390], [320, 640]])('keeps its words apart at %i x %i', async (width, height) => {
      await arrive({ size: [width, height] });
      const crossed = await page.evaluate<string[]>(`(() => {
        const range = document.createRange();
        const pieces = [];
        const walk = document.createTreeWalker(document.querySelector('.start-screen'), NodeFilter.SHOW_TEXT);
        while (walk.nextNode()) {
          if (walk.currentNode.parentElement.closest('[role=status]')) continue;
          range.selectNodeContents(walk.currentNode);
          pieces.push([walk.currentNode.data, [...range.getClientRects()]]);
        }
        const lines = [...document.querySelectorAll('.start-strings line')].map((one) => ['a string', [one.getBoundingClientRect()]]);
        const meet = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom - 1 && b.top < a.bottom - 1;
        return pieces.flatMap(([one, boxes], i) =>
          [...pieces.slice(i + 1), ...lines].filter(([, others]) => boxes.some((a) => others.some((b) => meet(a, b)))).map(([other]) => one + ' / ' + other));
      })()`);
      expect(crossed).toEqual([]);
    }, 60_000);
  });
});
