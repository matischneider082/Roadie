/**
 * Two fingers, a touchpad, or Ctrl with the wheel make the page larger, as they do everywhere on the web. Where somebody
 * plays, slides or moves notes the fingers belong to Roadie, or the first chord would make the page larger.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
type Place = [x: number, y: number];
const PHONE: Size = [390, 844];
const TABLET: Size = [820, 1180];
const ON_ITS_SIDE: Size = [1180, 820];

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
  /** The middle of what can be seen of it, counted from the edge of what can be seen, as the browser takes the places of fingers. */
  const middleOf = (selector: string) =>
    page.evaluate<Place>(`(() => {
      const { left, right, top, bottom } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      const { offsetLeft: x, offsetTop: y, width, height } = visualViewport;
      return [(Math.max(0, left - x) + Math.min(width, right - x)) / 2, (Math.max(0, top - y) + Math.min(height, bottom - y)) / 2];
    })()`);
  /** Two fingers that go from one distance to another, one above the other or side by side. Less than 125 px are no pinch for Chromium. */
  const pinch = async (selector: string, from: number, to: number, areSideBySide = false) => {
    const [x, y] = await middleOf(selector);
    const both = (apart: number): Place[] => (areSideBySide ? [[x - apart / 2, y], [x + apart / 2, y]] : [[x, y - apart / 2], [x, y + apart / 2]]);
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

  const VOLUME = '.top-bar .fader';
  const TRACK_VOLUME = '.track .fader.horizontal';
  it.each<[string, Size, string, string]>([
    ['on the neck', TABLET, 'play', '.neck'], ['on a slider of the sound', TABLET, 'play', '.macros .fader'], ['on a fader', TABLET, 'mix', '.strips .fader'],
    ['on a knob', TABLET, 'mix', '.strips .knob'], ['on the timeline', TABLET, 'arrange', '.lanes'],
    ['on the main volume', ON_ITS_SIDE, 'play', VOLUME], ['on the volume of a track', ON_ITS_SIDE, 'arrange', TRACK_VOLUME],
  ])('but not %s, where fingers play and move things', async (_, size, view, place) => {
    await start(size);
    await show(view);
    await pinch(place, 20, 200, [VOLUME, TRACK_VOLUME].includes(place));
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

  describe('and lets go of what a finger rests on once the browser takes it to move the page', () => {
    /** Larger, with this in the middle. */
    const bring = async (selector: string) => {
      await page.evaluate(`document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: 'center', inline: 'center' })`);
      await page.rest();
    };
    const startLarger = async (size: Size, view: string) => {
      await start(size);
      await pinch('.sound-shelf', 60, 180);
      expect(await isLarger()).toBe(true);
      if (view !== 'play') await show(view);
      await page.evaluate(`void (window.taken = 0, window.addEventListener('pointercancel', () => window.taken++, true))`);
    };
    /** A finger rests there, or slips a little, while a second one moves beside it. Then both are lifted. */
    const rest = async ([x, y]: Place, [besideX, besideY]: Place, slip = 0) => {
      await page.fingers('touchStart', [[x, y]]);
      await page.fingers('touchStart', [[x, y], [besideX, besideY]]);
      if (slip) await page.fingers('touchMove', [[x, y + slip], [besideX, besideY]]);
      for (let step = 1; step <= 12; step++) await page.fingers('touchMove', [[x, y + slip], [besideX, besideY + step * 8]]);
      await page.fingers('touchEnd', []);
      await page.evaluate('new Promise((done) => setTimeout(done, 200))').then(page.rest);
    };
    /** What is pressed moves by 30 px to the right and as much up. */
    const drag = async (selector: string) => {
      await bring(selector);
      const [x, y] = await middleOf(selector);
      const at = (by: number) => ({ x: x + by, y: y - by, button: 'left' });
      await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', clickCount: 1, buttons: 1, ...at(0) });
      for (const by of [10, 20, 30]) await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', buttons: 1, ...at(by) });
      await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', clickCount: 1, buttons: 0, ...at(30) });
      await page.rest();
    };
    const valueOf = (selector: string) => page.evaluate<number>(`Number(document.querySelector(${JSON.stringify(selector)}).ariaValueNow)`);

    it.each(['neck', 'keys'])('on the %s: no note sounds on', async (instrument) => {
      await startLarger(TABLET, 'play');
      await page.evaluate(`import('/src/ui/frame/state.ts').then((it) => it.surface.set('${instrument}'))`);
      await bring('.neck');
      await page.evaluate(`(() => {
        window.played = [];
        window.sounding = new Set();
        const { touchOn, touchOff } = studio;
        studio.touchOn = (id, ...note) => (played.push(id), sounding.add(id), touchOn.call(studio, id, ...note));
        studio.touchOff = (id) => (sounding.delete(id), touchOff.call(studio, id));
      })()`);
      const [x, y] = await middleOf('.neck');
      await rest([x - 60, y], [x + 60, y - 20]);
      expect(await page.evaluate('[taken, new Set(played).size, [...sounding]]')).toEqual([2, 2, []]);
    });

    it.each<[string, string, string]>([
      ['the main volume', 'play', VOLUME], ['a slider of the sound', 'play', '.macros .fader'], ['the volume of a track', 'arrange', TRACK_VOLUME],
      ['a fader', 'mix', '.strips .fader'], ['a knob', 'mix', '.strips .knob [role=slider]'],
    ])('on %s: it stays where it was, and answers again', async (_, view, selector) => {
      await startLarger(ON_ITS_SIDE, view);
      await bring(selector);
      const before = await valueOf(selector);
      const [x, y] = await middleOf(selector);
      const beside = x > 200 ? x - 120 : x + 120;
      await rest([x, y], [beside, y + 20]);
      expect(await page.evaluate('taken')).toBe(2);
      expect([await valueOf(selector), await page.has('[data-dragging]')]).toEqual([before, false]);
      await drag(selector);
      expect(await valueOf(selector)).not.toBe(before);
    });

    it('on a slider that somebody has moved: a finger that slipped by 3 px is no tap, which would put it back', async () => {
      await startLarger(ON_ITS_SIDE, 'play');
      const slider = '.macros .fader';
      await bring(slider);
      await page.evaluate(`void ['setMacro', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, index: 0, value: 0.9 }))`);
      await page.rest();
      const [x, y] = await middleOf(slider);
      await rest([x, y], [x > 200 ? x - 120 : x + 120, y + 20], 3);
      expect([await page.evaluate('taken'), await valueOf(slider)]).toEqual([2, 0.9]);
    });

    it.each(['Latch', 'Spring'])('on the pad of the stage controller, with %s: both sliders are where they were', async (mode) => {
      await startLarger(ON_ITS_SIDE, 'play');
      await page.evaluate(`import('/src/ui/frame/state.ts').then((state) => state.openController(studio))`);
      await page.until('document.querySelector(".ctrl-tabs")', 15_000);
      await page.evaluate(`document.querySelector('.ctrl-tabs [data-value=xy]').click()`);
      await page.until('document.querySelector(".ctrl-xy-pad")');
      await page.evaluate(`[...document.querySelectorAll('.ctrl-letting-go button')].find((one) => one.innerText === '${mode}').click()`);
      await bring('.ctrl-xy-pad');
      const macros = () => page.evaluate<number[]>('studio.view.project.tracks.find(({ id }) => id === studio.view.armed).patch.macros');
      // Somebody has moved them before: Spring would go back to the sound's own values if the finger had been lifted.
      const own = await macros();
      await page.evaluate(`{
        for (let index = 0; index < 6; index++) studio.dispatch({ type: 'setMacro', track: studio.view.armed, index, value: index % 2 ? 0.25 : 0.75 });
        studio.dispatch({ type: 'endGesture' });
      }`).then(page.rest);
      const before = await macros();
      expect(before).not.toEqual(own);
      const [x, y] = await middleOf('.ctrl-xy-pad');
      await rest([x + 90, y - 60], [x - 60, y - 40]);
      expect(await page.evaluate('taken')).toBe(2);
      expect([await macros(), await page.has('.ctrl-xy-pad[data-dragging]')]).toEqual([before, false]);
    });

    it('on the title of the notes: they stay as high as they were', async () => {
      await startLarger(ON_ITS_SIDE, 'arrange');
      await page.evaluate(`import('/src/ui/selection.ts').then(({ setSelection }) => {
        const { id } = studio.view.project.tracks[1].regions[0];
        setSelection({ region: id, editor: id });
      })`);
      await page.until('document.querySelector(".editor-title")', 15_000);
      await bring('.editor-title');
      const height = () => page.evaluate<number>('document.querySelector(".editor").clientHeight');
      const before = await height();
      const [x, y] = await middleOf('.editor-title');
      await rest([x, y], [x + 120, y - 60]);
      expect(await page.evaluate('taken')).toBe(2);
      // Nothing is pressed any more.
      await bring('.editor-title');
      const [nowX, nowY] = await middleOf('.editor-title');
      for (const by of [0, 4, 8]) await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: nowX, y: nowY + by });
      await page.rest();
      expect(await height()).toBe(before);
    });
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
