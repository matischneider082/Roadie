/**
 * Some people read with a few colours of their system instead of ours (high contrast). The browser then paints words,
 * grounds and borders with those. What is open, what is on and where a knob stands has to be seen all the same.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { palette } from '../../src/ui/controls/palette';
import { browserPath, Look, quoted, type Page } from './browser';

/** What a line needs to be seen, and what nobody sees. */
const SEEN = 3;
const UNSEEN = 1.2;

describe.skipIf(!browserPath)('with the colours of the system', { timeout: 60_000 }, () => {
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

  const start = async (scheme: string) => {
    page = await look.home({ size: [1366, 768] });
    const features = [
      { name: 'forced-colors', value: 'active' },
      { name: 'prefers-color-scheme', value: scheme },
      { name: 'prefers-reduced-motion', value: 'reduce' },
    ];
    await page.send('Emulation.setEmulatedMedia', { features });
    await page.rest();
  };
  const show = async (view: string, drawing: string) => {
    await page.evaluate(`import('/src/ui/selection.ts').then((it) => it.setSelection({ view: '${view}' }))`);
    await page.until(`document.querySelector(${quoted(drawing)})`);
    await page.rest();
  };
  /**
   * The contrast of each dot of a place to `ground`, as it is on the screen. `place` is code for a box in the page; without
   * a ground it is that of the system.
   */
  const contrasts = async (place: string, ground?: string) => {
    const clip = await page.evaluate<object>(`(({ left, top, width, height }) => ({ x: left, y: top, width, height, scale: 1 }))(${place})`);
    const { data } = (await page.send('Page.captureScreenshot', { format: 'png', clip })) as { data: string };
    return page.evaluate<number[]>(`(async () => {
      const probe = document.body.appendChild(document.createElement('i'));
      probe.style.background = 'Canvas';
      const system = getComputedStyle(probe).backgroundColor;
      probe.remove();
      const picture = await createImageBitmap(new Blob([Uint8Array.from(atob('${data}'), (one) => one.charCodeAt(0))], { type: 'image/png' }));
      const canvas = new OffscreenCanvas(picture.width, picture.height).getContext('2d', { willReadFrequently: true });
      const light = (at) => [0.2126, 0.7152, 0.0722].reduce((sum, share, i) => {
        const part = at[i] / 255;
        return sum + share * (part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4);
      }, 0);
      canvas.fillStyle = ${quoted(ground ?? null)} ?? system;
      canvas.fillRect(0, 0, 1, 1);
      const below = light(canvas.getImageData(0, 0, 1, 1).data);
      canvas.drawImage(picture, 0, 0);
      const { data } = canvas.getImageData(0, 0, picture.width, picture.height);
      return Array.from({ length: data.length / 4 }, (_, i) => {
        const dot = light(data.subarray(4 * i, 4 * i + 3));
        return (Math.max(dot, below) + 0.05) / (Math.min(dot, below) + 0.05);
      });
    })()`);
  };
  const boxOf = (selector: string) => `document.querySelector(${quoted(selector)}).getBoundingClientRect()`;
  /** The innermost dots of a box. */
  const coreOf = (place: string) => `(({ left, top, width, height }) => ({ left: left + width / 2 - 1, top: top + height / 2 - 1, width: 2, height: 2 }))(${place})`;
  const most = (all: number[]) => Math.max(...all);
  const middle = (all: number[]) => all.toSorted((a, b) => a - b)[all.length >> 1]!;

  // Whose grounds are gradients, which the browser leaves out here.
  it.each([
    ['the page for songs', '.sheet', `import('/src/ui/frame/state.ts').then((it) => it.sheet.set('songs'))`],
    ['a menu', '.popover', `document.querySelector('.layout-button').click()`],
    ['Roadie, who floats', '.ask-panel-floating', `import('/src/ui/store.ts').then((it) => void it.askPanel.set(true))`, `document.querySelector('[aria-label="Float Roadie"]').click()`],
    ['the take that waits for a note', '.record-overlay', `import('/src/ui/frame/state.ts').then((it) => { it.recordMode.set('firstNote'); it.pressRecord(studio); })`],
    ['the showroom', '.guitar-showroom', `import('/src/ui/frame/state.ts').then((it) => it.openShowroom())`],
    ['the first page', '.start-screen', 'location.reload()'],
  ])('%s hides what it lies on', async (_, selector, ...steps) => {
    await start('light');
    for (const step of steps) {
      await page.evaluate(step).then(page.rest);
      await new Promise((done) => setTimeout(done, 1000));
    }
    await page.until(`document.querySelector(${quoted(selector)})`);
    const ground = await page.evaluate<string>(`getComputedStyle(document.querySelector(${quoted(selector)})).backgroundColor`);
    expect(ground).toBe('rgb(255, 255, 255)');
  });

  describe.each(['light', 'dark'])('on a %s ground', (scheme) => {
    it('there is a line under what is open, and under nothing else', async () => {
      await start(scheme);
      const names = await page.evaluate<string[]>(`[...document.querySelectorAll('.chooser button')].filter((one) => one.checkVisibility()).map((one, i) => {
        one.dataset.nr = i;
        return one.innerText + (one.matches('[aria-checked=true], [aria-pressed=true]') ? ' is open' : '');
      })`);
      expect(names).toEqual(expect.arrayContaining(['Play is open', 'Mix', 'Sounds is open', 'Pedalboard', 'Neck is open', 'Keys']));
      for (const [i, name] of names.entries()) {
        // Below the word, where no letter reaches.
        const under = await contrasts(`(({ left, width, bottom }) => ({ left: left + width / 2 - 6, width: 12, top: bottom - 12, height: 4 }))(${boxOf(`[data-nr="${i}"]`)})`);
        if (name.endsWith(' is open')) expect(most(under), name).toBeGreaterThan(SEEN);
        else expect(most(under), name).toBeLessThan(UNSEEN);
      }
    });

    it('a lamp that is on is filled, and one that is off is a ring', async () => {
      await start(scheme);
      await page.press('Click');
      for (const [name, isOn] of [['Click', true], ['Cycle', false]] as const) {
        const lamp = `[...document.querySelectorAll('.top-bar button')].find((one) => one.innerText.trim() === '${name}').querySelector('.lamp').getBoundingClientRect()`;
        const [inside, whole] = [await contrasts(coreOf(lamp)), await contrasts(lamp)];
        expect(most(whole), name).toBeGreaterThan(SEEN);
        if (isOn) expect(most(inside), name).toBeGreaterThan(SEEN);
        else expect(most(inside), name).toBeLessThan(UNSEEN);
      }
    });

    it('one sees where the sliders, the volume and the knobs stand, and which pedals are on', async () => {
      await start(scheme);
      for (const handle of ['.master .fader-handle', '.macros .fader-handle']) {
        expect(middle(await contrasts(boxOf(handle))), handle).toBeGreaterThan(SEEN);
      }
      await page.evaluate(`import('/src/ui/board/pedals.ts').then((it) => it.playShows.set('board'))`);
      await page.until('document.querySelector(".board .knob-mark")');
      await page.rest();
      expect(most(await contrasts(boxOf('.board .knob-mark')))).toBeGreaterThan(SEEN);
      const lamp = (isOn: boolean) => coreOf(boxOf(`.board .footswitch[aria-checked="${isOn}"] .lamp`));
      expect(most(await contrasts(lamp(true)))).toBeGreaterThan(SEEN);
      expect(most(await contrasts(lamp(false)))).toBeLessThan(UNSEEN);
      expect(most(await contrasts(boxOf('.board .footswitch[aria-checked="true"] .footswitch-ring')))).toBeGreaterThan(SEEN);
    });

    it('drawings have our ground under our colours', async () => {
      await start(scheme);
      const grounds = [];
      for (const [view, drawing] of [['play', '.neck'], ['arrange', '.lanes canvas'], ['tuner', '.tuner canvas']] as const) {
        if (view === 'tuner') await page.press('Tuner').then(() => page.until(`document.querySelector('${drawing}')`)).then(page.rest);
        else await show(view, drawing);
        // Half of all dots and more are the ground.
        grounds.push([view, middle(await contrasts(boxOf(drawing), palette.ivory)) > 4.5]);
      }
      expect(grounds).toEqual([['play', true], ['arrange', true], ['tuner', true]]);
    });
  });
});
