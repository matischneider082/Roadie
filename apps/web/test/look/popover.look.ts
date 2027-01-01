/**
 * What opens beside a button, in a real browser. On a phone a menu or a small panel is as large as it likes, but Play and
 * Record stay in reach, as they do below a sheet.
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const PHONES: [string, Size][] = [['upright', [390, 844]], ['small', [320, 640]], ['on its side', [844, 390]], ['small, on its side', [568, 320]]];
const VIEWS = ['create', 'sounds', 'play', 'sliders', 'board', 'arrange', 'mix', 'tuner'];

const HELP = `
  /** What opens something beside it, and can be pressed. */
  window.openers = () => [...document.querySelectorAll('.app [aria-haspopup]:not(:disabled)')].filter((one) => one.checkVisibility() && !one.closest('[inert]'));
  /** How much of the footswitches lies below it, in pixels one way and the other. */
  window.covers = (one) => {
    const [a, b] = [one.getBoundingClientRect(), document.querySelector('.pedal-foot').getBoundingClientRect()];
    const [wide, high] = [Math.min(a.right, b.right) - Math.max(a.left, b.left), Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top)];
    return wide > 0.5 && high > 0.5 ? [Math.round(wide), Math.round(high)] : null;
  };
  /** How far it is from the left edge and from the right one, or from what stands there. */
  window.margins = (one) => {
    const { left, right } = one.getBoundingClientRect();
    const foot = document.querySelector('.pedal-foot').getBoundingClientRect();
    return [Math.round(left), Math.round((foot.height > foot.width ? foot.left : innerWidth) - right)];
  };
`;

const COMPUTERS: [string, Size][] = [['a desk', [1536, 864]], ['a small window', [1180, 720]], ['a tablet', [1024, 768]]];

describe.skipIf(!browserPath)('a menu', { timeout: 60_000 }, () => {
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

  it.each(COMPUTERS)('sets a deed apart from the choices before it, on %s', async (_, size) => {
    page = await look.home({ size });
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    await page.rest();
    await page.tap('.track-menu');
    await page.until('document.querySelector(".popover.menu")');
    const rows = await page.evaluate<object[]>(`[...document.querySelectorAll('.popover.menu .row')].map((one) => ({
      role: one.getAttribute('role'),
      checked: one.ariaChecked,
      hasSign: Boolean(one.querySelector('.icon')),
      isApart: getComputedStyle(one, '::before').content !== 'none',
    }))`);
    const track = { role: 'menuitemradio', checked: 'false', hasSign: false, isApart: false };
    expect(rows).toEqual([{ ...track, checked: 'true' }, track, track, track, { role: 'menuitem', checked: null, hasSign: true, isApart: true }]);
    await page.press('Add a track');
    await page.until('studio.view.project.tracks.length === 5');
  });

  it.each(COMPUTERS)('says all that there is to say about each instrument, on %s', async (_, size) => {
    page = await look.home({ size });
    await page.press('Pedalboard');
    await page.evaluate(`document.querySelector('[data-unit=instrument] .board-unit-kind').scrollIntoView({ block: 'center', inline: 'center' })`);
    await page.tap('[data-unit=instrument] .board-unit-kind');
    await page.until('document.querySelector(".popover.menu.wide")');
    await page.rest();
    const { count, cut } = await page.evaluate<{ count: number; cut: string[] }>(`(() => {
      const words = [...document.querySelectorAll('.popover.menu.wide :is(b, small)')];
      const isCut = (one) => one.scrollWidth > one.clientWidth || one.scrollHeight > one.clientHeight + 1;
      return { count: words.length, cut: words.filter(isCut).map((one) => one.innerText) };
    })()`);
    expect(count).toBeGreaterThan(60);
    expect(cut).toEqual([]);
  });
});

describe.skipIf(!browserPath)('what opens beside a button on a phone', { timeout: 90_000 }, () => {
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

  it.each(PHONES)('leaves Play and Record free, on a phone %s', async (_, size) => {
    page = await look.home({ size });
    await page.evaluate(HELP);
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    const opened: string[] = [];
    const covering: Record<string, number[]> = {};
    const atTheEdge: Record<string, number[]> = {};
    for (const view of VIEWS) {
      await page.evaluate(`document.querySelector('.mobile-nav [data-value=${view}]').click()`);
      await page.until(`document.querySelector('.mobile-nav [data-value=${view}]').ariaChecked === 'true'`);
      await page.rest();
      const count = await page.evaluate<number>('openers().length');
      for (let at = 0; at < count; at++) {
        const name = `${view}: ${await page.evaluate<string>(`(() => { const one = openers()[${at}]; one?.click(); return one ? one.ariaLabel || one.innerText.trim() : ''; })()`)}`;
        await page.rest();
        if (!(await page.has('.popover'))) {
          // A sheet, which has a place of its own.
          await page.evaluate(`document.querySelector('.sheet [aria-label=Close]')?.click()`);
          await page.until(`!document.querySelector('.sheet')`);
          continue;
        }
        opened.push(name);
        const covered = await page.evaluate<number[] | null>(`covers(document.querySelector('.popover'))`);
        if (covered) covering[name] = covered;
        const margins = await page.evaluate<number[]>(`margins(document.querySelector('.popover'))`);
        if (Math.min(...margins) < 12) atTheEdge[name] = margins;
        await page.key('Escape');
        await page.until(`!document.querySelector('.popover')`);
      }
    }
    expect(opened.length).toBeGreaterThan(8);
    expect(covering).toEqual({});
    expect(atTheEdge).toEqual({});
  });

  it.each(PHONES)('shows every way in which recording can start, on a phone %s', async (_, size) => {
    page = await look.home({ size });
    const { x, y } = await page.evaluate<{ x: number; y: number }>(`(() => {
      const { left, top, width, height } = document.querySelector('.pedal-foot .record-button').getBoundingClientRect();
      return { x: left + width / 2, y: top + height / 2 };
    })()`);
    await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
    await page.until(`document.querySelector('.popover.menu')`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
    await page.rest();
    const { ways, inSight, scrolls } = await page.evaluate<{ ways: number; inSight: number; scrolls: number }>(`(() => {
      const menu = document.querySelector('.popover.menu');
      const { top, bottom } = menu.getBoundingClientRect();
      const ways = [...menu.querySelectorAll('[role=menuitemradio]')];
      const isInSight = (one) => one.getBoundingClientRect().top >= top - 0.5 && one.getBoundingClientRect().bottom <= bottom + 0.5;
      return { ways: ways.length, inSight: ways.filter(isInSight).length, scrolls: menu.scrollHeight - menu.clientHeight };
    })()`);
    expect(ways).toBe(4);
    expect(inSight).toBe(ways);
    expect(scrolls).toBeLessThanOrEqual(0);
    // It may stand beside what opened it, not on it.
    expect(await page.evaluate(HELP + `covers(document.querySelector('.popover'))`)).toBeNull();
  });
});
