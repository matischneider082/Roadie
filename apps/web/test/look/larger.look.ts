/**
 * Two fingers, a touchpad, or Ctrl with the wheel make the page larger, as they do everywhere on the web. Where somebody
 * plays, slides or moves notes the fingers belong to Roadie, or the first chord would make the page larger.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const PHONE: Size = [390, 844];
const TABLET: Size = [820, 1180];

describe.skipIf(!browserPath)('makes the page larger', { timeout: 60_000 }, () => {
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

  /** On a screen that is touched, with a song of four tracks. */
  const start = async (size: Size) => {
    page = await look.home({ size });
    const [width, height] = size;
    await page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: true });
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    // The list of sounds, where nothing is played.
    await page.evaluate(`document.querySelector('.mobile-nav [data-value=sounds]')?.click()`);
    await page.until('document.querySelector(".sound-shelf")');
    await page.rest();
  };
  const show = async (view: string) => {
    await page.evaluate(`import('/src/ui/frame/state.ts').then((state) => state.showView(studio, '${view}'))`);
    await page.until(`document.querySelector('.view .${view}, .${view}')`, 15_000);
    await page.rest();
  };
  const scale = async () => Math.round((await page.evaluate<number>('visualViewport.scale')) * 10) / 10;
  /** How much larger depends on how soon the browser takes two fingers for what they are, and so on how busy the computer is. */
  const isLarger = () => page.evaluate<boolean>('visualViewport.scale > 1.05');
  /** The middle of what can be seen of it. */
  const middleOf = (selector: string) =>
    page.evaluate<[number, number]>(`(() => {
      const { left, right, top, bottom } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      const { offsetLeft: x, offsetTop: y, width, height } = visualViewport;
      return [(Math.max(x, left) + Math.min(x + width, right)) / 2, (Math.max(y, top) + Math.min(y + height, bottom)) / 2];
    })()`);
  /** Two fingers that go from one distance to another, one above the other. */
  const pinch = async (selector: string, from: number, to: number) => {
    const [x, y] = await middleOf(selector);
    const both = (apart: number): [number, number][] => [[x, y - apart / 2], [x, y + apart / 2]];
    await page.fingers('touchStart', both(from));
    for (let step = 1; step <= 12; step++) await page.fingers('touchMove', both(from + ((to - from) * step) / 12));
    await page.fingers('touchEnd', []);
    await page.evaluate('new Promise((done) => setTimeout(done, 200))').then(page.rest);
  };

  it.each<[string, Size]>([['a phone', PHONE], ['a tablet', TABLET]])('with two fingers on %s, and smaller again', async (_, size) => {
    await start(size);
    await pinch('.sound-shelf', 60, 180);
    expect(await isLarger()).toBe(true);
    await pinch('.sound-shelf', 200, 20);
    expect(await scale()).toBe(1);
  });

  it.each<[string, Size, string, string]>([
    ['on the neck', TABLET, 'play', '.neck'], ['on a slider of the sound', TABLET, 'play', '.fader'], ['on a fader', TABLET, 'mix', '.strips .fader'],
    ['on a knob', TABLET, 'mix', '.strips .knob'], ['on the timeline', TABLET, 'arrange', '.lanes'],
  ])('but not %s, where fingers play and move things', async (_, size, view, place) => {
    await start(size);
    await show(view);
    await pinch(place, 20, 120);
    expect(await scale()).toBe(1);
  });

  it('and then leads back from the neck too, which may be all that can be seen', async () => {
    await start(TABLET);
    await pinch('.sound-shelf', 60, 180);
    expect(await isLarger()).toBe(true);
    await page.evaluate(`document.querySelector('.neck').scrollIntoView({ block: 'end' })`);
    await pinch('.neck', 160, 20);
    expect(await scale()).toBe(1);
  });

  it('which one finger then moves, without bringing the next pedal', async () => {
    await start(PHONE);
    await pinch('.sound-shelf', 60, 180);
    expect(await isLarger()).toBe(true);
    const pedal = () => page.evaluate<string>('document.querySelector(".mobile-nav [aria-checked=true]").dataset.value');
    const left = () => page.evaluate<number>('Math.round(visualViewport.offsetLeft)');
    const [pane, before] = [await pedal(), await left()];
    const [x, y] = await middleOf('.sound-shelf');
    await page.fingers('touchStart', [[x, y]]);
    for (let step = 1; step <= 12; step++) await page.fingers('touchMove', [[x + step * 5, y]]);
    await page.fingers('touchEnd', []);
    await page.evaluate('new Promise((done) => setTimeout(done, 400))').then(page.rest);
    expect(await pedal()).toBe(pane);
    expect(await left()).toBeLessThan(before);
  });

  it('with Ctrl and the wheel, or a touchpad, except over the timeline, which has a use for it', async () => {
    page = await look.home();
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    /** Does Roadie keep it from the browser? */
    const isTaken = (place: string) => page.evaluate<boolean>(`(() => {
      const event = new WheelEvent('wheel', { deltaY: -40, ctrlKey: true, bubbles: true, cancelable: true });
      document.querySelector(${JSON.stringify(place)}).dispatchEvent(event);
      return event.defaultPrevented;
    })()`);
    for (const place of ['.top-bar', '.second-row', '.sound-shelf', '.neck']) expect(await isTaken(place), place).toBe(false);
    await show('mix');
    expect(await isTaken('.strips')).toBe(false);
    await show('arrange');
    expect(await isTaken('.section-row, .arrange-bar')).toBe(false);
    expect(await isTaken('.lanes')).toBe(true);
  });

  it('and leaves Roadie\'s panel as high as it was', async () => {
    await start(TABLET);
    await page.tap('.roadie-button');
    await page.until('document.querySelector(".ask-panel")', 15_000);
    const field = () => page.evaluate<number>('Math.round(document.querySelector(".ask-panel .wish").getBoundingClientRect().bottom)');
    const before = await field();
    await pinch('.sound-shelf', 60, 180);
    expect(await isLarger()).toBe(true);
    expect(await field()).toBe(before);
  });
});
