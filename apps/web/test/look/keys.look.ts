/**
 * Enter and Space belong to what was reached with the Tab key, and to the song when nothing was. Only a browser can
 * tell, because it is the browser that presses a button or opens a link.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

describe.skipIf(!browserPath)('the keys of somebody who works without a pointer', { timeout: 60_000 }, () => {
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

  const start = async () => {
    page = await look.home();
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    await page.evaluate(`
      window.named = (words) => [...document.querySelectorAll('button, a[href], summary')]
        .find((one) => one.getClientRects().length && [one.ariaLabel, one.innerText?.replace(/\\s+/g, ' ').trim()].includes(words));
      window.inFocus = () => {
        const one = document.activeElement;
        return one.matches('button, a[href], summary') ? one.innerText.replace(/\\s+/g, ' ').trim() || one.ariaLabel : 'no control: ' + one.className;
      };
    `);
  };
  /** As if somebody had walked there with the Tab key. */
  const walkTo = async (words: string) => {
    await page.key('Tab');
    await page.evaluate(`named(${JSON.stringify(words)}).focus()`);
    await page.rest();
  };
  const isPlaying = () => page.evaluate<boolean>(`studio.status.state !== 'stopped'`);
  const click = () => page.evaluate<boolean>('studio.view.project.metronome.on');
  const inFocus = () => page.evaluate<string>('inFocus()');

  it('opens a link with Enter, and the song stays where it is', async () => {
    await start();
    await page.evaluate(`studio.dispatch({ type: 'seek', tick: 3840 })`);
    await page.evaluate(`addEventListener('click', (event) => {
      const link = event.target.closest('a[href]');
      if (!link) return;
      event.preventDefault();
      window.opened = link.innerText.trim();
    }, true)`);
    await walkTo('Session');
    await page.key('Enter');
    await page.until('named("Get the desktop app")');
    await walkTo('Get the desktop app');
    await page.key('Enter');
    expect(await page.evaluate('window.opened')).toBe('Get the desktop app');
    expect(await page.evaluate('Math.round(studio.playheadTick())')).toBe(3840);
  });

  it('opens a heading that folds with Enter and with Space', async () => {
    await start();
    await page.evaluate(`import('/src/ui/frame/state.ts').then(({ sheet }) => sheet.set('songs'))`);
    await page.until('document.querySelector("details > summary")');
    for (const key of ['Enter', ' ']) {
      await page.key('Tab');
      await page.evaluate('document.querySelector("details > summary").focus()');
      const before = await page.evaluate<boolean>('document.querySelector("details").open');
      await page.key(key);
      expect(await page.evaluate('document.querySelector("details").open'), key).toBe(!before);
    }
    expect(await isPlaying()).toBe(false);
  });

  it('presses the button that has the focus with Space, and the song stays silent', async () => {
    await start();
    const before = await click();
    await walkTo('Click');
    await page.key(' ');
    expect(await click()).toBe(!before);
    expect(await isPlaying()).toBe(false);
  });

  it('still starts the song with Space after a click with the mouse, and before anything was reached', async () => {
    await start();
    await page.key(' ');
    expect(await isPlaying()).toBe(true);
    await page.key(' ');
    expect(await isPlaying()).toBe(false);
    await page.press('Click');
    const after = await click();
    await page.key(' ');
    expect(await isPlaying()).toBe(true);
    expect(await click()).toBe(after);
  });

  it('goes to the entry in use when a menu opens, and on from there with the arrows', async () => {
    await start();
    await page.evaluate(`studio.dispatch({ type: 'armTrack', track: studio.view.project.tracks[2].id })`).then(page.rest);
    const names = await page.evaluate<string[]>('studio.view.project.tracks.map(({ name }) => name)');
    await page.key('Tab');
    await page.evaluate('document.querySelector(".track-menu").focus()');
    await page.key('Enter');
    expect(await inFocus()).toContain(names[2]);
    await page.key('ArrowDown');
    expect(await inFocus()).toContain(names[3]);
    await page.key('Home');
    expect(await inFocus()).toContain(names[0]);
    await page.key(' ');
    expect(await page.evaluate('studio.view.project.tracks.findIndex(({ id }) => id === studio.view.armed)')).toBe(0);
    expect(await isPlaying()).toBe(false);
  });

  it('goes to a name by its first letter in a menu, and records nothing meanwhile', async () => {
    await start();
    await page.key('Tab');
    await page.evaluate('document.querySelector(".track-menu").focus()');
    await page.key('Enter');
    await page.key('a');
    expect(await inFocus()).toBe('Add a track');
    await page.key('r');
    expect(await isPlaying()).toBe(false);
    expect(await page.has('.popover')).toBe(true);
  });

  it('closes a menu when Tab leaves it, and goes on after the button that opened it', async () => {
    await start();
    await page.key('Tab');
    await page.evaluate('document.querySelector(".track-menu").focus()');
    await page.key('Tab');
    const next = await inFocus();
    await page.evaluate('document.querySelector(".track-menu").focus()');
    await page.key('Enter');
    expect(await page.has('.popover')).toBe(true);
    await page.key('Tab');
    expect(await page.has('.popover')).toBe(false);
    expect(await inFocus()).toBe(next);
  });

  it('closes a panel when Tab leaves its last control', async () => {
    await start();
    await walkTo('Session');
    await page.key('Enter');
    await page.until('named("Get the desktop app")');
    await page.key('Tab');
    expect(await inFocus()).toBe('Get the desktop app');
    await page.key('Tab');
    expect(await page.has('.popover')).toBe(false);
    expect(await page.evaluate('document.querySelector(".app").contains(document.activeElement)')).toBe(true);
  });
});
