/**
 * The way back of a phone, and of a browser: it closes what lies over the view, the last thing first, and leaves
 * Roadie only when nothing is open. Every other way to close something takes its step out of the history again.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const PHONE: Size = [390, 844];
const SIDEWAYS: Size = [844, 390];
const DESK: Size = [1180, 720];
const SIZES: [string, Size][] = [['an upright phone', PHONE], ['a phone on its side', SIDEWAYS], ['a computer', DESK]];

describe.skipIf(!browserPath)('the way back', { timeout: 60_000 }, () => {
  let look: Look;
  let page: Page;
  /** Where in the history Roadie stands with nothing open. */
  let start: number;
  beforeAll(async () => {
    look = await Look.start();
  }, 120_000);
  afterAll(() => look?.stop(), 30_000);
  afterEach(async () => {
    const errors = page?.errors ?? [];
    await page?.close();
    expect(errors).toEqual([]);
  });

  /** Counts the taps, and how many steps were made without a new one. Browsers pass over those. */
  const WATCH = `
    window.taps = 0;
    window.byItself = 0;
    addEventListener('click', ({ isTrusted }) => (window.taps += isTrusted), true);
    const push = history.pushState;
    history.pushState = function (...all) {
      if (window.taps === 0) window.byItself++;
      window.taps = 0;
      push.apply(this, all);
    };
  `;
  const place = () => page.evaluate<number>('navigation.currentEntry.index');
  const home = async (size: Size) => {
    page = await look.home({ size });
    await page.evaluate(WATCH);
    start = await place();
  };
  const isAt = (steps: number) => page.until(`navigation.currentEntry.index === ${start + steps}`, 5000);
  const back = async () => {
    await page.evaluate('history.back()');
    await page.rest();
    await page.rest();
  };
  const show = async (which: 'songs' | 'guitar') => {
    await page.evaluate(`import('/src/ui/frame/state.ts').then(({ sheet }) => sheet.set('${which}'))`);
    await page.until('document.querySelector(".sheet .panel-header")');
  };
  const open = async (store: 'controllerOpen' | 'showroomOpen', selector: string) => {
    await page.evaluate(`import('/src/ui/frame/state.ts').then((state) => state.${store}.set(true))`);
    await page.until(`document.querySelector('${selector}')`);
  };
  const row = async (name: string) => {
    await page.evaluate(`[...document.querySelectorAll('.sheet .row')].find((one) => one.innerText.startsWith('${name}')).click()`);
    await page.rest();
  };

  it.each(SIZES)('closes a sheet, on %s', async (_, size) => {
    await home(size);
    for (const which of ['songs', 'guitar'] as const) {
      await show(which);
      await isAt(1);
      await back();
      expect(await page.has('.sheet'), which).toBe(false);
      expect(await page.has('.app'), which).toBe(true);
      await isAt(0);
    }
  });

  it.each(SIZES)('has nothing left to close when a sheet was closed in another way, on %s', async (_, size) => {
    await home(size);
    await show('songs');
    await isAt(1);
    await page.tap('.sheet [aria-label=Close]');
    await isAt(0);
    await show('guitar');
    await isAt(1);
    await page.key('Escape');
    await isAt(0);
    expect(await page.has('.sheet')).toBe(false);
  });

  it('takes one step back from a sheet that another one led to', async () => {
    await home(PHONE);
    await page.tap('.mobile-more-button');
    await isAt(1);
    await row('Songs and files');
    expect(await page.text('.sheet h2')).not.toBe(null);
    await isAt(1);
    await back();
    expect(await page.has('.sheet')).toBe(false);
    await isAt(0);
  });

  it('closes what fills the window', async () => {
    await home(PHONE);
    await open('controllerOpen', '.controller');
    await isAt(1);
    await back();
    expect([await page.has('.controller'), await page.has('.app')]).toEqual([false, true]);
    await open('showroomOpen', '.showroom-stage');
    await isAt(1);
    await back();
    expect([await page.has('.showroom-stage'), await page.has('.app')]).toEqual([false, true]);
    await isAt(0);
  });

  it.each(SIZES)('closes a menu, on %s', async (_, size) => {
    await home(size);
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.evaluate(`document.querySelector(':is(.second-row, .mobile-nav) [data-value=arrange]').click()`);
    await page.until(`document.querySelector('.view-main [aria-haspopup=menu]')`);
    await page.rest();
    await page.tap('.view-main [aria-haspopup=menu]');
    await page.until('document.querySelector(".popover")');
    await isAt(1);
    await back();
    expect([await page.has('.popover'), await page.has('.app')]).toEqual([false, true]);
    await isAt(0);
    // Closed in another way it leaves nothing behind either.
    await page.tap('.view-main [aria-haspopup=menu]');
    await isAt(1);
    await page.key('Escape');
    await isAt(0);
    expect(await page.has('.popover')).toBe(false);
  });

  it('closes a menu before the sheet beside it', async () => {
    await home(DESK);
    await show('songs');
    await isAt(1);
    await page.tap('.top-bar .tempo-button');
    await page.until('document.querySelector(".popover")');
    await isAt(2);
    await back();
    expect([await page.has('.popover'), await page.has('.sheet')]).toEqual([false, true]);
    await back();
    expect([await page.has('.sheet'), await page.has('.app')]).toEqual([false, true]);
    await isAt(0);
  });

  it('closes the search for a song, which covers the pedal', async () => {
    await home(PHONE);
    await page.evaluate(`document.querySelector('.mobile-nav [data-value=sounds]').click()`);
    await page.press('Which song?');
    await page.until('document.querySelector(".song-search")');
    await isAt(1);
    await back();
    expect(await page.has('.song-search')).toBe(false);
    await isAt(0);
  });

  it('leads from Play a song to the sheet it was opened from, and then to the studio', async () => {
    await home(PHONE);
    await page.tap('.song-button');
    await isAt(1);
    await page.tap('.song-play-entry');
    await page.until('document.querySelector(".stage-player")');
    await isAt(2);
    await back();
    expect(await page.has('.sheet')).toBe(true);
    await isAt(1);
    await back();
    expect([await page.has('.sheet'), await page.has('.app')]).toEqual([false, true]);
    await isAt(0);
    expect(await page.evaluate('window.byItself')).toBe(0);
  });

  it.each([['an upright phone', PHONE], ['a phone on its side', SIDEWAYS]] as [string, Size][])('closes Roadie, which covers the pedal on %s', async (_, size) => {
    await home(size);
    await page.evaluate(`import('/src/ui/store.ts').then(({ askPanel }) => askPanel.set(true))`);
    await page.until('document.querySelector(".side-panel")');
    await isAt(1);
    await back();
    expect([await page.has('.side-panel'), await page.has('.app')]).toEqual([false, true]);
    await isAt(0);
  });

  it('leads through the pages of Roadie one by one', async () => {
    await home(PHONE);
    await page.tap('.mobile-more-button');
    await isAt(1);
    await page.evaluate(`[...document.querySelectorAll('.sheet .row')].find((one) => one.innerText.startsWith('Roadie')).scrollIntoView({ block: 'center' })`);
    await page.evaluate(`[...document.querySelectorAll('.sheet .row')].find((one) => one.innerText.startsWith('Roadie')).setAttribute('data-roadie', '')`);
    await page.tap('[data-roadie]');
    await page.until('document.querySelector(".side-panel")');
    await isAt(1);
    const title = () => page.text('.side-panel h2');
    const first = await title();
    await page.press('Sound design');
    await page.until(`document.querySelector('.side-panel h2').innerText !== '${first}'`);
    await isAt(2);
    const second = await title();
    await page.tap('.side-panel .ask-page .row');
    await page.until(`document.querySelector('.side-panel h2').innerText !== '${second}'`);
    await isAt(3);
    await back();
    expect(await title()).toBe(second);
    await isAt(2);
    // Its own arrow is the same step.
    await page.tap('.side-panel .panel-header button');
    expect(await title()).toBe(first);
    await isAt(1);
    await back();
    expect([await page.has('.side-panel'), await page.has('.app')]).toEqual([false, true]);
    await isAt(0);
    expect(await page.evaluate('window.byItself')).toBe(0);
  });

  it('leaves Roadie alone where it stands beside the view', async () => {
    await home(DESK);
    await page.evaluate(`import('/src/ui/store.ts').then(({ askPanel }) => askPanel.set(true))`);
    await page.until('document.querySelector(".side-panel")');
    await page.rest();
    await isAt(0);
  });

  it('is not confused by the way forward', async () => {
    await home(PHONE);
    await show('songs');
    await isAt(1);
    await back();
    await page.evaluate('history.forward()');
    await page.rest();
    expect(await page.has('.sheet')).toBe(false);
    await isAt(0);
    // And everything goes on as before.
    await show('guitar');
    await isAt(1);
    await back();
    expect(await page.has('.sheet')).toBe(false);
    await isAt(0);
  });

  it('keeps count, however quickly things open and close', async () => {
    await home(PHONE);
    await page.evaluate(`import('/src/ui/frame/state.ts').then(async ({ sheet, showroomOpen }) => {
      const moment = (ms) => new Promise((done) => setTimeout(done, ms));
      for (let i = 0; i < 24; i++) {
        sheet.set([null, 'songs', 'guitar'][i % 3]);
        if (i % 5 === 0) showroomOpen.set(i % 10 === 0);
        if (i % 7 === 3 && history.state?.layers) history.back();
        await moment((i * 13) % 37);
      }
      showroomOpen.set(false);
      sheet.set('songs');
    })`);
    await page.until('document.querySelector(".sheet")');
    await isAt(1);
    await back();
    expect([await page.has('.sheet'), await page.has('.app')]).toEqual([false, true]);
    await isAt(0);
  });

  it('needs no step for a sheet that a reload has closed', async () => {
    await home(PHONE);
    await show('songs');
    await isAt(1);
    await page.evaluate('window.isOld = true');
    await page.send('Page.reload');
    await page.until('!window.isOld && window.studio && document.querySelector(".start-button")');
    await isAt(0);
    await page.tap('.start-button');
    await page.until('!document.querySelector(".start-screen")');
    await show('songs');
    await isAt(1);
    await back();
    expect([await page.has('.sheet'), await page.has('.app')]).toEqual([false, true]);
  });

  it('does not offer a sound from a link again that has been answered', async () => {
    await home(PHONE);
    await page.evaluate(`location.hash = 'preset=' + encodeURIComponent(JSON.stringify({
      version: 1, sounds: [{ ...studio.view.project.tracks[0].patch, id: 'x', name: 'From a friend' }] }))`);
    await page.until('document.querySelector(".sheet")?.innerText.includes("From a friend")');
    await page.press('Dismiss');
    await page.tap('.sheet [aria-label=Close]');
    await page.until('!document.querySelector(".sheet")');
    await page.rest();
    await page.rest();
    expect(await page.has('.sheet')).toBe(false);
    expect(await page.evaluate('location.hash')).toBe('');
    // The same link once more is a new question.
    await page.evaluate(`location.hash = 'preset=' + encodeURIComponent(JSON.stringify({
      version: 1, sounds: [{ ...studio.view.project.tracks[0].patch, id: 'x', name: 'From a friend' }] }))`);
    await page.until('document.querySelector(".sheet")?.innerText.includes("From a friend")');
  });

  describe('for a guest', () => {
    const joined = () => page.evaluate<string>('studio.jam.state');
    it('closes a sheet, and then asks before it leads out of the session', async () => {
      page = await look.guest({ size: DESK });
      await show('guitar');
      await back();
      expect([await page.has('.sheet'), await page.has('.leave-question')]).toEqual([false, false]);
      await back();
      expect([await page.has('.leave-question'), await joined()]).toEqual([true, 'joined']);
      await page.press('Stay');
      expect([await page.has('.leave-question'), await joined()]).toEqual([false, 'joined']);
      await back();
      expect([await page.has('.leave-question'), await joined()]).toEqual([true, 'joined']);
      await page.tap('.leave-question .answer');
      await page.until('studio.jam.state === "ended"');
      // Nothing is left to ask for.
      await page.until('(history.state?.layers ?? 0) === 0', 5000);
    });
    it('asks on a phone as well', async () => {
      page = await look.guest({ size: DESK });
      await page.size(...PHONE);
      await page.until('document.querySelector(".pocket")');
      await back();
      expect([await page.has('.leave-question'), await joined()]).toEqual([true, 'joined']);
    });
  });
});
