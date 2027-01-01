/**
 * What is left of a laptop's window at 400 per cent: lower than any phone, and as narrow. Nothing may get lost there
 * (WCAG 1.4.10), so what has no room beside each other stands below, and the page scrolls.
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const ZOOMED: [string, Size][] = [['1920 x 1080', [480, 270]], ['1536 x 864', [384, 216]], ['1280 x 1024', [320, 256]]];
const PANES = ['create', 'sounds', 'play', 'sliders', 'board', 'arrange', 'mix', 'tuner'];
/** The smallest phone on its side leaves this much height for a view, and all of them are made for it. */
const VIEW = 264;

const HELP = `
  window.boxOf = (one) => { const { left, top, right, bottom, width, height } = one.getBoundingClientRect(); return { left, top, right, bottom, width, height }; };
  window.wordsOf = (one) => { const range = document.createRange(); range.selectNodeContents(one); return range.getBoundingClientRect(); };
  /** All of it in the window, with nothing over it. */
  window.isFree = (one) => {
    const { left, top, right, bottom } = boxOf(one);
    if (left < -0.5 || top < -0.5 || right > innerWidth + 0.5 || bottom > innerHeight + 0.5) return false;
    const [x, y] = [(left + right) / 2, (top + bottom) / 2];
    return [[x, y], [left + 3, y], [right - 3, y]].every((at) => one.contains(document.elementFromPoint(...at)));
  };
  /** How far two things stand apart. Below 0 they lie on each other. */
  window.gap = (a, b) => {
    const [p, q] = [boxOf(a), boxOf(b)];
    return Math.max(p.left - q.right, q.left - p.right, p.top - q.bottom, q.top - p.bottom);
  };
  window.nameOf = (one) => one.ariaLabel ?? one.innerText.trim();
`;

describe.skipIf(!browserPath)("a laptop's window at 400 per cent", { timeout: 90_000 }, () => {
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

  const start = async (size: Size) => {
    page = await look.home({ size });
    await page.evaluate(HELP);
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    await page.evaluate('document.fonts.ready.then(() => {})');
  };
  const show = async (pane: string) => {
    await page.evaluate(`import('/src/ui/mobile/panes.ts').then(({ showPane }) => showPane(studio, '${pane}'))`);
    await page.until(`document.querySelector('.view-main > *:not(.part-waits)')`);
    await page.rest();
    await page.rest();
  };
  /** With the pointer over the middle of what can be seen of the view. */
  const wheel = async (dy: number) => {
    const [x, y] = await page.evaluate<Size>(`(() => {
      const { left, right, top, bottom } = boxOf(document.querySelector('.view'));
      return [(left + right) / 2, (Math.max(top, 60) + Math.min(bottom, innerHeight)) / 2];
    })()`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: dy });
    await new Promise((done) => setTimeout(done, 120));
    await page.rest();
  };
  const isTrue = (expression: string) => page.evaluate<boolean>(`Boolean(${expression})`);
  /** As far as the wheel leads. A list in the view scrolls first. */
  const scrollTo = async (end: 'foot' | 'head') => {
    const isThere = end === 'foot' ? 'boxOf(document.querySelector(".pedal-rail")).bottom <= innerHeight + 1' : 'isFree(document.querySelector(".mobile-nav [aria-checked=true]"))';
    for (let i = 0; i < 24 && !(await isTrue(isThere)); i++) await wheel(end === 'foot' ? 260 : -260);
    return isTrue(isThere);
  };

  it.each(ZOOMED)('names the open view, whole, and leads to its neighbours, on %s', async (_, size) => {
    await start(size);
    const wrong: string[] = [];
    for (const pane of PANES) {
      await show(pane);
      wrong.push(...(await page.evaluate<string[]>(`(() => {
        const strip = boxOf(document.querySelector('.mobile-nav'));
        const name = document.querySelector('.mobile-nav [aria-checked=true]');
        const { left, right } = wordsOf(name);
        const isWhole = left >= strip.left - 0.5 && right <= strip.right + 0.5 && isFree(name);
        const steps = [...document.querySelectorAll('.mobile-nav-step:enabled')].filter((one) => !isFree(one));
        return [...(isWhole ? [] : [name]), ...steps].map((one) => '${pane}: ' + nameOf(one));
      })()`)));
    }
    expect(wrong).toEqual([]);
  });

  it.each(ZOOMED)('puts none of what can be pressed around the view on anything else, on %s', async (_, size) => {
    await start(size);
    await show('board');
    const over = await page.evaluate<string[]>(`(() => {
      const things = [...document.querySelectorAll('.mobile-top-bar button, .mobile-nav-step, .mobile-nav, .pedal-foot button')];
      return things.flatMap((a, i) => things.slice(i + 1).filter((b) => gap(a, b) < -0.5).map((b) => nameOf(a) + ' and ' + nameOf(b)));
    })()`);
    expect(over).toEqual([]);
    expect(await page.evaluate(`[...document.querySelectorAll('.mobile-top-bar button, .pedal-foot button')].filter((one) => !isFree(one)).map(nameOf)`)).toEqual([]);
  });

  it.each(ZOOMED)('has all of every view in reach of the wheel, and the way back, on %s', async (_, size) => {
    await start(size);
    const wrong: string[] = [];
    for (const pane of PANES) {
      await show(pane);
      if ((await page.evaluate<number>('boxOf(document.querySelector(".view")).height')) < VIEW) wrong.push(`${pane} is too low`);
      if (!(await scrollTo('foot'))) wrong.push(`${pane} does not come to its end`);
      // The song goes on meanwhile.
      if (!(await isTrue(`[...document.querySelectorAll('.mobile-top-bar button, .pedal-foot button')].every(isFree)`))) wrong.push(`${pane} takes the song away`);
      if (!(await scrollTo('head'))) wrong.push(`${pane} keeps the names away`);
    }
    expect(wrong).toEqual([]);
  });

  it('turns from track to track in the mixer once all of it can be seen', async () => {
    await start([320, 256]);
    await show('mix');
    const strips = () => page.evaluate<number>(`document.querySelector('.strips').scrollLeft`);
    await wheel(40);
    expect(await strips()).toBe(0);
    expect(await scrollTo('foot')).toBe(true);
    await wheel(120);
    expect(await strips()).toBeGreaterThan(60);
  });

  it('moves up and down with a finger, too', async () => {
    await start([384, 216]);
    await show('mix');
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
    const [x, y] = await page.evaluate<Size>(`(({ left, right, top, bottom }) => [(left + right) / 2, (top + bottom) / 2])(boxOf(document.querySelector('.mobile-nav [aria-checked=true]')))`);
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    for (let i = 1; i <= 8; i++) await page.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y - 10 * i }] });
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.rest();
    expect(await page.evaluate<number>(`document.querySelector('.app').scrollTop`)).toBeGreaterThan(30);
  });

  it.each(ZOOMED)('shows what the Tab key reaches, on %s', async (_, size) => {
    await start(size);
    /** Whether what has the focus lies in the window, below the song. What is higher than that only has to reach into it. */
    const seen = () => page.evaluate<{ name: string; where: string; isSeen: boolean }>(`(() => {
      const one = document.activeElement;
      const { top, bottom, height } = boxOf(one);
      const line = boxOf(document.querySelector('.mobile-top-bar')).bottom;
      const where = one.closest('.mobile-top-bar, .view, .mobile-nav-bar, .pedal-foot')?.className ?? '';
      const isWhole = top >= line - 1 && bottom <= innerHeight + 1;
      return { name: nameOf(one) || one.className, where, isSeen: isWhole || (height > innerHeight - line && top < innerHeight && bottom > line) };
    })()`);
    const back = async () => {
      const tab = { key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9, modifiers: 8 };
      await page.send('Input.dispatchKeyEvent', { type: 'keyDown', ...tab });
      await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...tab });
      await page.rest();
    };
    const hidden: string[] = [];
    let steps = 0;
    for (const pane of ['board', 'mix']) {
      await show(pane);
      await page.evaluate(`[...document.querySelectorAll('.mobile-top-bar button')].at(-1).focus()`);
      for (const next of [() => page.key('Tab'), back]) {
        for (let i = 0; i < 90; i++) {
          await next();
          const now = await seen();
          if (!now.where.includes('view')) break;
          steps++;
          if (!now.isSeen) hidden.push(`${pane}: ${now.name}`);
        }
      }
    }
    expect(hidden).toEqual([]);
    expect(steps).toBeGreaterThan(40);
  });

  it.each(ZOOMED)('counts in where it can be seen, on %s', async (_, size) => {
    await start(size);
    await show('mix');
    expect(await scrollTo('foot')).toBe(true);
    await page.evaluate(`studio.dispatch({ type: 'toggleRecord' })`);
    await page.until('document.querySelector(".count")');
    const [top, bottom, left, right] = await page.evaluate<number[]>(`(() => {
      const { top, bottom, left, right } = wordsOf(document.querySelector('.count'));
      const { bottom: song } = boxOf(document.querySelector('.mobile-top-bar'));
      const { left: foot } = boxOf(document.querySelector('.pedal-foot'));
      return [top - song, innerHeight - bottom, left, foot - right];
    })()`);
    expect(Math.min(top!, bottom!, left!, right!)).toBeGreaterThanOrEqual(0);
    await page.evaluate(`studio.dispatch({ type: 'playStop' })`);
  });

  it.each(ZOOMED)('says what it has to say where nothing is pressed, and whole, on %s', async (_, size) => {
    await start(size);
    await show('mix');
    for (const end of ['head', 'foot'] as const) {
      expect(await scrollTo(end)).toBe(true);
      // Something else in between, as the page does not hear of the same words twice in a row.
      await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: ${end === 'head' ? 100 : 101} })`);
      await page.evaluate(`studio.dispatch({ type: 'capture' })`);
      await page.until('document.querySelector(".notice")');
      await page.rest();
      const { words, over, isWhole } = await page.evaluate<{ words: string; over: string[]; isWhole: boolean }>(`(() => {
        const message = document.querySelector('.notice');
        const { left, top, right, bottom } = boxOf(message);
        const text = wordsOf(message);
        const pressed = [...document.querySelectorAll('.mobile-top-bar button:not(.mobile-song, .tempo-button), .pedal-foot button')];
        return {
          words: message.innerText,
          over: pressed.filter((one) => gap(one, message) < -0.5).map(nameOf),
          isWhole: left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight && text.left >= left && text.right <= right && text.top >= top - 1 && text.bottom <= bottom + 1,
        };
      })()`);
      expect([words, over, isWhole]).toEqual(['Nothing to capture yet. Play something first.', [], true]);
      await page.tap('.notice');
      await page.until('!document.querySelector(".notice")');
    }
  });

  it('leaves what Roadie covers out of the way of the Tab key', async () => {
    await start([384, 216]);
    await page.key('s');
    await page.until('document.querySelector(".roadie-talk")', 15_000);
    await page.rest();
    expect(await page.evaluate(`getComputedStyle(document.querySelector('.mobile-nav-bar')).visibility`)).toBe('hidden');
    expect(await page.evaluate(`[...document.querySelectorAll('.mobile-top-bar button, .pedal-foot button')].filter((one) => !isFree(one)).map(nameOf)`)).toEqual([]);
  });

  it('has the names in the first line where there is room for them', async () => {
    await start([568, 320]);
    await show('board');
    expect(await page.evaluate(`['.mobile-song', '.mobile-nav-bar', '.pedal-foot'].map((one) => boxOf(document.querySelector(one)).top)`)).toEqual([0, 0, 0]);
    expect(await isTrue(`isFree(document.querySelector('.mobile-nav [aria-checked=true]'))`)).toBe(true);
  });
});
