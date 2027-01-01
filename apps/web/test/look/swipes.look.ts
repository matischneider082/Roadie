/**
 * On a phone a finger that goes sideways brings the next pedal. Where a row goes on beyond the edge it moves that row,
 * or what stands there could never be reached.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

const PHONE = [390, 844] as [number, number];

describe.skipIf(!browserPath)('a finger that goes sideways on a phone', { timeout: 60_000 }, () => {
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

  /** With a song of four tracks. */
  const start = async () => {
    page = await look.home({ size: PHONE });
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
  };
  const pane = () => page.evaluate<string>('document.querySelector(".mobile-nav [aria-checked=true]").dataset.value');
  const show = async (name: string) => {
    await page.evaluate(`document.querySelector('.mobile-nav [data-value=${name}]').click()`);
    await page.until(`document.querySelector('.view-main > *')`);
    await page.rest();
  };
  /** A real finger, which the browser itself may take for scrolling. */
  const finger = async ([x, y]: [number, number], dx: number, dy = 0) => {
    const touch = (type: string, ...touchPoints: { x: number; y: number }[]) => page.send('Input.dispatchTouchEvent', { type, touchPoints });
    await touch('touchStart', { x, y });
    for (let i = 1; i <= 12; i++) {
      await touch('touchMove', { x: x + (dx * i) / 12, y: y + (dy * i) / 12 });
      await new Promise((done) => setTimeout(done, 16));
    }
    await touch('touchEnd');
    // The pedal takes 160 ms to its place, a row that was pushed glides on for a moment.
    await page.evaluate('new Promise((done) => setTimeout(done, 400))').then(page.rest);
  };
  const middleOf = (selector: string) =>
    page.evaluate<[number, number]>(`(() => {
      const { left, right, top, bottom } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return [(Math.max(0, left) + Math.min(innerWidth, right)) / 2, (top + bottom) / 2];
    })()`);
  const scrolled = (selector: string) => page.evaluate<number>(`document.querySelector(${JSON.stringify(selector)}).scrollLeft`);

  it('brings the tracks of the mixer that stand beyond the edge', async () => {
    await start();
    await show('mix');
    await page.until('document.querySelector(".desk[data-scrolls] .strips")');
    // On the names, where nothing is turned or pushed.
    const [, y] = await middleOf('.strips .strip-name');
    await finger([250, y], -180);
    expect(await pane()).toBe('mix');
    expect(await scrolled('.strips')).toBeGreaterThan(100);
  });

  it('brings the kinds of sounds that stand beyond the edge', async () => {
    await start();
    await show('sounds');
    const kinds = '.sound-picker > .chooser';
    await page.until(`document.querySelector('${kinds}')`);
    await finger(await middleOf(kinds), -180);
    expect(await pane()).toBe('sounds');
    expect(await scrolled(kinds)).toBeGreaterThan(100);
  });

  describe('and one that goes up or down', () => {
    const DOWN = 'the page was pushed';
    const scrolledBy = (selector: string) => page.evaluate<number>(`document.querySelector(${JSON.stringify(selector)}).scrollTop`);

    it('moves the page under a plus, which changes nothing by that', async () => {
      await start();
      await page.evaluate(`import('/src/ui/frame/state.ts').then((m) => m.sheet.set('guitar'))`);
      await page.until('document.querySelector(".guitar-pages")');
      await page.tap('.guitar-pages [data-value=feel]');
      const transpose = () => page.evaluate<number>('studio.view.input.transpose');
      const plus = await middleOf('[aria-label="Transpose: more"]');
      await finger(plus, 0, -160);
      expect(await scrolledBy('.sheet .sheet-body'), DOWN).toBeGreaterThan(60);
      expect(await transpose()).toBe(0);

      // A tap is one step, and a finger that stays goes on until it leaves.
      await page.evaluate(`document.querySelector('.sheet .sheet-body').scrollTop = 0`).then(page.rest);
      await Promise.all([page.fingers('touchStart', [plus]), page.fingers('touchEnd', [])]);
      await page.until('studio.view.input.transpose === 1');
      await page.evaluate('new Promise((done) => setTimeout(done, 600))');
      expect(await transpose()).toBe(1);
      await page.fingers('touchStart', [plus]);
      await page.until('studio.view.input.transpose > 4', 5000);
      await page.fingers('touchEnd', []);
      const then = await transpose();
      await page.evaluate('new Promise((done) => setTimeout(done, 300))');
      expect(await transpose()).toBe(then);
    });

    it('moves the page under a level, which stays where it is', async () => {
      await start();
      await page.send('Emulation.setDeviceMetricsOverride', { width: 568, height: 320, deviceScaleFactor: 1, mobile: true });
      await page.rest();
      await page.evaluate(`document.querySelector('.tempo-button').click()`).then(page.rest);
      const level = '[role=slider][aria-label="Click volume"]';
      await page.evaluate(`document.querySelector('${level}').scrollIntoView({ block: 'center' })`).then(page.rest);
      const before = await page.evaluate<number>('studio.view.project.metronome.volume');
      const at = await scrolledBy('.popover');
      await finger(await middleOf(level), 6, 90);
      expect(await scrolledBy('.popover'), DOWN).toBeLessThan(at - 30);
      expect(await page.evaluate('studio.view.project.metronome.volume')).toBe(before);
      // Sideways it is the level that moves.
      await page.evaluate(`document.querySelector('${level}').scrollIntoView({ block: 'center' })`).then(page.rest);
      await finger(await middleOf(level), -60);
      expect(await page.evaluate<number>('studio.view.project.metronome.volume')).toBeLessThan(before - 0.1);
    });
  });

  /** In the mixer, with one track and Main: all of it is in sight. */
  const swipePastTheMixer = async () => {
    await show('mix');
    await page.evaluate(`(() => {
      const [first, ...rest] = studio.view.project.tracks;
      for (const { id } of rest) studio.dispatch({ type: 'deleteTrack', track: id });
    })()`);
    await page.until('!document.querySelector(".desk[data-scrolls]")');
    const [, y] = await middleOf('.strips');
    await finger([250, y], -180);
  };

  it('still brings the next pedal where nothing goes on beyond the edge', async () => {
    await start();
    await swipePastTheMixer();
    expect(await pane()).toBe('tuner');
  });

  it('shows a tuner that waits for a tap before it opens the microphone', async () => {
    await start();
    // Who tuned by microphone last time. The browser of these tests has none, and says so for good, so the page gets another navigator.
    await page.evaluate(`(() => {
      const real = navigator;
      const getUserMedia = () => { window.asked += 1; return new Promise(() => {}); };
      const mediaDevices = Object.assign(new EventTarget(), { getUserMedia });
      const get = (_, name) => name === 'mediaDevices' ? mediaDevices : typeof real[name] === 'function' ? real[name].bind(real) : real[name];
      Object.defineProperty(window, 'navigator', { configurable: true, value: new Proxy({}, { get }) });
      studio.openTuner('microphone');
      studio.closeTuner();
      window.asked = 0;
    })()`);
    await swipePastTheMixer();
    expect(await pane()).toBe('tuner');
    expect(await page.evaluate('asked')).toBe(0);
    await page.press('Use a microphone');
    await page.until('asked === 1');
    // A tap on its name asks for the tuner itself.
    await show('mix');
    await show('tuner');
    await page.until('asked === 2');
  });
});
