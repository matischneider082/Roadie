/**
 * The first screen, for whoever has only a keyboard, and when something on the way to it is missing:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

/** A browser that is set to keep nothing. There, even looking at the storage throws. */
const KEEPS_NOTHING = `
  for (const name of ['localStorage', 'sessionStorage']) {
    Object.defineProperty(window, name, {
      configurable: true,
      get() { throw new DOMException('Access is denied for this document.', 'SecurityError'); },
    });
  }
  IDBFactory.prototype.open = () => { throw new DOMException('Access is denied for this document.', 'SecurityError'); };
`;

describe.skipIf(!browserPath)('the first screen', () => {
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
  const STARTED = '!document.querySelector(".start-screen") && studio.audio.state === "running"';
  const says = (words: string) => page.until(`document.body.innerText.includes(${JSON.stringify(words)})`, 8000);
  /** Opens the page anew. The one that goes has a start button as well for a moment, so it is marked. */
  const reload = async () => {
    await page.evaluate('void (window.leaving = true)');
    await page.send('Page.reload');
    await page.until(`!window.leaving && window.studio && ${START}`);
    await page.rest();
  };
  /** The page as it opens, before anything was touched. */
  const arrive = async (size?: [number, number]) => {
    page = await look.home({ size });
    await reload();
  };
  const tab = async () => {
    const key = { key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 };
    await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...key });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...key });
    await page.rest();
  };

  it.each([['Enter', 'Enter'], ['the space bar', ' ']])('starts with %s', async (_, key) => {
    await arrive();
    await page.key(key);
    await page.until(STARTED, 8000);
    expect(await page.evaluate('studio.status.state')).toBe('stopped');
  }, 60_000);

  it('has nothing else to reach with the Tab key', async () => {
    await arrive();
    for (let i = 0; i < 3; i++) {
      await tab();
      // Between two rounds the browser's own bar has the focus.
      expect(await page.evaluate('document.activeElement === document.body || Boolean(document.activeElement.closest(".start-screen"))')).toBe(true);
    }
  }, 60_000);

  it('hands the Tab key on to the beginning of the studio', async () => {
    await arrive();
    await page.key('Enter');
    await page.until(STARTED, 8000);
    await tab();
    expect(await page.evaluate('document.activeElement.className')).toContain('song-button');
  }, 60_000);

  it('keeps the keys from the studio behind it', async () => {
    await arrive();
    for (const key of ['2', 't', 'r']) await page.key(key);
    expect(await page.evaluate('[studio.view.tuner, studio.view.recording, studio.status.state]')).toEqual([false, null, 'stopped']);
    await page.key('Enter');
    await page.until(STARTED, 8000);
    expect(await page.has('.second-row [data-value=play][data-on], .second-row [data-value=play][aria-checked=true]')).toBe(true);
    await page.key('2');
    await page.until('document.querySelector(".arrange")', 8000);
  }, 60_000);

  it('keeps the numbers from the pedals behind it', async () => {
    await arrive();
    await page.evaluate('localStorage.setItem("roadie.play-shows", "board")');
    await reload();
    const pedals = 'JSON.stringify(studio.view.project.tracks.map((track) => track.patch.bypass))';
    const before = await page.evaluate(pedals);
    await page.key('1');
    expect(await page.evaluate(pedals)).toBe(before);
    await page.key('Enter');
    await page.until(STARTED, 8000);
    await page.key('1');
    await page.until(`${pedals} !== ${JSON.stringify(before)}`, 8000);
  }, 60_000);

  it('hears the very next key once it is gone', async () => {
    await arrive();
    // As early as a key can come at all: in the moment in which the page has let go of it.
    await page.evaluate(`void new MutationObserver((_, me) => {
      if (document.querySelector('.start-screen')) return;
      me.disconnect();
      document.body.dispatchEvent(new KeyboardEvent('keydown', { key: '2', code: 'Digit2', bubbles: true }));
    }).observe(document.body, { childList: true, subtree: true })`);
    await page.key('Enter');
    await page.until('document.querySelector(".arrange")', 8000);
  }, 60_000);

  it.each([[1536, 864], [390, 844], [844, 390], [320, 640]])('has room for all six strings at %i x %i', async (width, height) => {
    await arrive([width, height]);
    const ends = await page.evaluate<number[]>('[...document.querySelectorAll(".start-strings line")].map((line) => innerHeight - line.getBoundingClientRect().bottom)');
    expect(ends).toHaveLength(6);
    expect(Math.min(...ends)).toBeGreaterThan(8);
    // Apart enough to be told from one another.
    expect(ends[0]! - ends[1]!).toBeGreaterThan(14);
  }, 60_000);

  it('starts in a browser that keeps nothing, and says so once it matters', async () => {
    page = await look.home();
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: KEEPS_NOTHING });
    await reload();
    // It leaves by itself after a while, so it must not be here already.
    expect(await page.has('.notice')).toBe(false);
    await page.tap('.start-button');
    await page.until(STARTED, 8000);
    await says('This browser keeps nothing');
    // Views and what is remembered of them work as long as the page is open.
    await page.tap('.second-row [data-value=mix]');
    await page.until('document.querySelector(".mix")', 8000);
  }, 60_000);

  it.each([['a computer', [1536, 864]], ['a phone', [390, 844]]] as [string, [number, number]][])(
    'says on %s that Roadie could not be loaded, and loads once the connection is back', async (_, size) => {
      page = await look.home({ size });
      await page.send('Network.enable');
      await page.send('Network.setBlockedURLs', { urls: ['*roadie.wasm*'] });
      await page.send('Page.reload');
      await says('Roadie could not be loaded');
      await says('Check your connection');
      expect(await page.evaluate('document.body.innerText')).not.toMatch(/failed to fetch|restart the browser/i);
      await page.send('Network.setBlockedURLs', { urls: [] });
      await page.press('Try again');
      await page.until(START);
    }, 60_000);
});
