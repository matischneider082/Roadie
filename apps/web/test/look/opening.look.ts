/**
 * What stands on the page before the app is there, and when a file of it never comes:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { SECRET } from '../jam-host';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const DESK: Size = [1536, 864];
const PHONE: Size = [390, 844];
const WINDOWS: [string, Size][] = [
  ['a desk', DESK],
  ['a small window', [1180, 720]],
  ['a phone', PHONE],
  ['a small phone', [320, 640]],
  ['a phone on its side', [844, 390]],
  ['a small phone on its side', [568, 320]],
];
/** The file that brings in all of the app, its styles as well. */
const APP = '*/src/main.tsx*';
/** The largest, and the last. The styles are here by then, as they always are in the finished app. */
const ENGINE = '*/roadie.wasm*';

const HELP = `
  // A browser remembers 250 files, and while developing each file of the app is one.
  performance.setResourceTimingBufferSize(5000);
  window.isAgain = performance.getEntriesByType('navigation')[0]?.type === 'reload';
  window.wordsOf = (selector) => document.querySelector(selector)?.innerText.replace(/\\s+/g, ' ').trim() ?? '';
  /** Where the words begin and how they look. */
  window.lookOf = (selector) => {
    const words = document.querySelector(selector);
    const range = document.createRange();
    range.selectNodeContents(words);
    const { left, top } = range.getClientRects()[0];
    const { color, font, letterSpacing } = getComputedStyle(words);
    return { left: Math.round(left), top: Math.round(top), color, font, letterSpacing };
  };
  window.stringsOf = () => [...document.querySelectorAll('.start-strings line')].map((line) => {
    const { left, top, width } = line.getBoundingClientRect();
    const { stroke, strokeWidth } = getComputedStyle(line);
    return [left, top, width, stroke, strokeWidth].join(' ');
  });
  window.isInSight = (one) => {
    if (!one?.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return false;
    const { left, top, right, bottom } = one.getBoundingClientRect();
    const isFree = one.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2));
    return isFree && left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight;
  };
  addEventListener('error', ({ target }) => target instanceof HTMLScriptElement && (window.isLost = true), true);
`;

describe.skipIf(!browserPath)('the page before the app', { timeout: 60_000 }, () => {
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

  const START = 'window.studio && document.querySelector(".start-button")';
  const BUTTON = `[...document.querySelectorAll('#root button')].find((one) => one.innerText.trim() === 'Try again')`;
  /** Somebody opens Roadie through a link, and this happens to its files on the way. */
  const visit = async (size: Size, happens: () => Promise<unknown>, help = '', hash = '#later') => {
    page = await look.home({ size });
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: HELP + help });
    const address = `${await page.evaluate<string>('location.origin')}/${hash}`;
    await page.send('Page.navigate', { url: 'about:blank' });
    await happens();
    await page.send('Page.navigate', { url: address });
    await page.until('document.querySelector("#root")?.innerText');
  };
  const lose = (...urls: string[]) => page.send('Network.setBlockedURLs', { urls });
  /** It neither comes nor gets lost. */
  const hold = (urlPattern: string) => page.send('Fetch.enable', { patterns: [{ urlPattern }] });
  const letGo = () => page.send('Fetch.disable');
  const words = () => page.evaluate<string>('wordsOf("#root")');
  const areStylesHere = 'getComputedStyle(document.querySelector(".start-screen") ?? document.body).position === "fixed"';

  it.each(WINDOWS)('looks like the start screen that follows it, in %s', async (_, size) => {
    await visit(size, () => hold(ENGINE));
    await page.until(areStylesHere);
    // Words that only flash by would be noise, so they come a moment later.
    await page.until(`isInSight(document.querySelector('#root h1'))`);
    expect(await words()).toBe('Opening Roadie…');
    await page.evaluate('document.fonts.ready.then(() => {})');
    const before = await page.evaluate<unknown[]>(`[lookOf('#root h1'), stringsOf()]`);
    await letGo();
    await page.until(START);
    await page.evaluate('document.fonts.ready.then(() => {})');
    await page.rest();
    expect(before).toEqual(await page.evaluate(`[lookOf('.start-button strong'), stringsOf()]`));
    expect(before[1]).toHaveLength(6);
  });

  it('says after ten seconds that it may take long, and offers a way out', async () => {
    await visit(DESK, () => hold(ENGINE));
    await page.until(areStylesHere);
    await new Promise((done) => setTimeout(done, 7000));
    expect(await words()).toBe('Opening Roadie…');
    await page.until(`isInSight(${BUTTON})`, 5000);
    expect(await words()).toBe(
      'Opening Roadie… The first time this can take a minute. If nothing happens, check your connection, then try again. Try again',
    );
    // Whoever reads or types elsewhere in the meantime is left alone.
    expect(await page.evaluate('document.activeElement === document.body')).toBe(true);
    for (const [name, size] of WINDOWS) {
      await page.size(...size);
      expect(await page.evaluate(`['#root h1', '#root p'].every((one) => isInSight(document.querySelector(one))) && isInSight(${BUTTON})`), name).toBe(true);
    }
    await letGo();
    await page.press('Try again');
    await page.until(`isAgain && ${START}`);
  });

  it('takes its time when it is only slow', async () => {
    await visit(PHONE, () => hold(ENGINE));
    await page.until(areStylesHere);
    await page.until(`isInSight(${BUTTON})`);
    await letGo();
    await page.until(START);
    expect(await page.evaluate('isAgain')).toBe(false);
    expect(await words()).not.toMatch(/Opening|minute|Try again/);
  });

  // Everything that is under way is lost when a phone goes from one network to the next.
  it.each([['the app', APP], ['the engine', ENGINE]])('opens by itself when %s was lost once', async (_, file) => {
    await visit(DESK, () => lose(file), isOffline);
    if (file === APP) await page.until('window.isLost');
    else await page.until('performance.getEntriesByName(new URL("/roadie.wasm", location.href).href).length');
    await new Promise((done) => setTimeout(done, 1500));
    expect(await page.evaluate('isAgain')).toBe(false);
    expect(await words()).toMatch(/^Opening Roadie…/);
    await lose();
    await page.evaluate(`void window.dispatchEvent(new Event('online'))`);
    await page.until(`isAgain && ${START}`);
    // What a link brings along is still there.
    expect(await page.evaluate('location.hash')).toBe('#later');
  });

  /** While developing the styles come with the scripts, so this stands for one of the finished app. */
  const oneMoreStyle = `if (!isAgain) new MutationObserver((_, watching) => {
    if (!document.body) return;
    watching.disconnect();
    document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: '/lost.css' }));
  }).observe(document, { childList: true, subtree: true });`;
  const isOffline = `if (!isAgain) Object.defineProperty(Navigator.prototype, 'onLine', { configurable: true, get: () => false });`;

  it('opens once more when only its looks were lost, although it runs without them', async () => {
    // The app is quicker than the pause before the page is loaded again.
    const pause = `if (!isAgain) {
      const wait = setTimeout;
      window.setTimeout = (done, ms) => (ms === 500 && String(done).includes('isFirstTry') ? (window.goOn = done) : wait(done, ms));
    }`;
    await visit(DESK, () => lose('*/lost.css'), oneMoreStyle + pause);
    await page.until(`window.goOn && ${START}`);
    await page.evaluate('void goOn()');
    await page.until(`isAgain && ${START}`);
  });

  it('takes no song away from those who play by the time the network is back', async () => {
    await visit(DESK, () => lose('*/lost.css'), oneMoreStyle + isOffline);
    await page.until(START);
    await new Promise((done) => setTimeout(done, 1000));
    await page.evaluate(`void window.dispatchEvent(new Event('online'))`);
    await new Promise((done) => setTimeout(done, 1000));
    expect(await page.evaluate('isAgain')).toBe(false);
  });

  it.each([['a desk', DESK], ['a small phone', [320, 640] as Size]])('says what to do when it is lost again, in %s', async (_, size) => {
    await visit(size, () => lose(APP));
    await page.until(`window.isAgain && wordsOf('#root h1') === 'Roadie could not be loaded'`);
    expect(await words()).toBe('Roadie could not be loaded Check your connection, then try again. Your songs are safe. Try again');
    expect(await page.evaluate(`document.activeElement === ${BUTTON} && isInSight(document.activeElement)`)).toBe(true);
    // From here on it is for whoever sits there to decide.
    await page.evaluate('void (window.isTheSame = true)');
    await new Promise((done) => setTimeout(done, 1500));
    expect(await page.evaluate('window.isTheSame')).toBe(true);
    await lose();
    await page.press('Try again');
    await page.until(START);
  });

  it('still knows who invites a guest, however often it has to be loaded', async () => {
    await visit(PHONE, () => lose(ENGINE), '', `#join=${SECRET}&from=Mira`);
    // The first time by itself.
    await page.until(`window.isAgain && wordsOf('#root h1') === 'Roadie could not be loaded'`);
    expect(await page.evaluate('location.href + JSON.stringify([{ ...sessionStorage }, { ...localStorage }])')).not.toContain(SECRET);
    await lose();
    await page.press('Try again');
    await page.until(`wordsOf('.door h1') === 'Mira invites you to play'`);
    expect(await page.evaluate('location.hash')).toBe('');
  });

  const TOO_OLD = `void window.dispatchEvent(new ErrorEvent('error', {
    error: new SyntaxError('Unexpected token'), filename: location.origin + '/src/main.tsx',
  }))`;
  it('says so when the browser cannot read the app', async () => {
    await visit(PHONE, () => hold(APP));
    await page.evaluate(TOO_OLD);
    expect(await words()).toBe('This browser cannot run Roadie Update it, or open Roadie in another one. Your songs are safe. Try again');
    await letGo();
  });

  it('leaves everything to the app as soon as that is there', async () => {
    await visit(DESK, async () => {});
    await page.until(START);
    await page.evaluate(TOO_OLD);
    await page.evaluate(`void document.querySelector('script[type=module]').dispatchEvent(new Event('error'))`);
    await new Promise((done) => setTimeout(done, 1500));
    expect(await page.evaluate('isAgain')).toBe(false);
    expect(await page.text('.start-button strong')).toBe('Start');
  });
});
