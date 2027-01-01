/**
 * The Layout panel, in a real browser: nothing one needs lies under it, what one has chosen can be seen at once and
 * brought back, and it says where pedals are taught.
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const DESK: Size = [1536, 864];
const PHONE: Size = [390, 844];
const WINDOWS: [string, Size][] = [
  ['the smallest tablet', [800, 1180]],
  ['a low window', [800, 600]],
  ['a tablet on its side', [1024, 768]],
  ['the smallest window of a desktop', [1180, 720]],
  ['a laptop', [1366, 768]],
  ['a desk', DESK],
];

/** In the page. */
const HELP = `
  window.boxOf = (selector) => document.querySelector(selector).getBoundingClientRect();
  window.panel = () => document.querySelector('.layout-panel');
  window.named = (name) => [...document.querySelectorAll('button')].filter((one) => one.checkVisibility())
    .find((one) => one.innerText.trim() === name || one.ariaLabel === name);
  /** All of it, with nothing over it. */
  window.isInSight = (one) => {
    if (!one) return false;
    const { left, top, right, bottom } = one.getBoundingClientRect();
    if (left < 0 || top < 0 || right > innerWidth || bottom > innerHeight) return false;
    const [x, y] = [(left + right) / 2, (top + bottom) / 2];
    // Not in the corners, which can be round.
    return [[x, y], [left + 3, y], [right - 3, y], [x, top + 3], [x, bottom - 3]].every((at) => one.contains(document.elementFromPoint(...at)));
  };
  /** The bars that the panel lies on. */
  window.covered = () => ['.top-bar', '.second-row'].filter((bar) => {
    const [a, b] = [panel().getBoundingClientRect(), boxOf(bar)];
    return Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 0.5 && Math.min(a.right, b.right) > Math.max(a.left, b.left);
  });
`;

describe.skipIf(!browserPath)('the Layout panel', { timeout: 60_000 }, () => {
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

  const start = async (size: Size = DESK) => {
    page = await look.home({ size });
    await page.evaluate(HELP);
    await page.evaluate('document.fonts.ready.then(() => {})');
  };
  const open = async () => {
    await page.tap('.layout-button');
    await page.until('panel()');
    await page.rest();
  };
  const close = async () => {
    await page.press('Done');
    await page.until('!panel()');
  };
  /** One side of one row, scrolled to as a player would. */
  const put = async (what: string, side: string) => {
    const button = `.layout-panel [role=radiogroup][aria-label="${what}"] [data-value=${side}]`;
    await page.evaluate(`document.querySelector('${button}').scrollIntoView({ block: 'nearest' })`);
    await page.tap(button);
    await page.rest();
  };
  const press = async (name: string) => {
    await page.evaluate(`named(${JSON.stringify(name)})?.scrollIntoView({ block: 'nearest' })`);
    await page.press(name);
    await page.rest();
  };
  const isInSight = (name: string) => page.evaluate<boolean>(`isInSight(named(${JSON.stringify(name)}))`);
  const saved = () => page.evaluate<Record<string, unknown>>('JSON.parse(localStorage.getItem("roadie.workspace.v1") ?? "null")');
  const firstPlaces = () => page.evaluate<number[]>('JSON.parse(localStorage.getItem("roadie.workspace.v1")).midi.slice(0, 4)');
  const sliders = () => page.evaluate<string[]>('[...document.querySelectorAll(".macros .slider-name")].map((one) => one.textContent)');

  describe('never lies in the way', () => {
    it.each(WINDOWS)('and keeps its last line in sight, in %s', async (_, size) => {
      await start(size);
      await open();
      for (const name of ['Reset layout', 'Teach a pedal or knob', 'Done']) {
        // Asleep when there is nothing to reset, but there.
        expect(await isInSight(name), name).toBe(true);
      }
      const foot = () => page.evaluate<number>('Math.round(boxOf(".layout-actions").top)');
      const before = await foot();
      await page.evaluate('[...panel().querySelectorAll(".extra-switches button")].at(-1).scrollIntoView({ block: "end" })');
      await page.rest();
      expect(await page.evaluate('isInSight([...panel().querySelectorAll(".extra-switches button")].at(-1))')).toBe(true);
      expect(await foot()).toBe(before);
    });

    it.each(WINDOWS)('of the song, wherever the bars are put, in %s', async (_, size) => {
      await start(size);
      const isFree = async (at: string) => {
        expect(await page.evaluate('covered()'), at).toEqual([]);
        for (const name of ['Play', 'Record']) expect(await page.evaluate(`isInSight(document.querySelector('.top-bar [aria-label=${name}]'))`), `${name}, ${at}`).toBe(true);
        expect(await isInSight('Done'), `Done, ${at}`).toBe(true);
      };
      await open();
      await isFree('as it is');
      for (const [bar, side] of [['Transport', 'Bottom'], ['Views', 'Bottom'], ['Transport', 'Top'], ['Views', 'Top'], ['Views', 'Bottom'], ['Transport', 'Bottom']] as const) {
        await put(bar, side);
        await isFree(`${bar} ${side}`);
        await close();
        await open();
        await isFree(`${bar} ${side}, opened again`);
      }
    });

    it('and stays where it is while one chooses', async () => {
      await start();
      await open();
      const corner = () => page.evaluate<number[]>('[panel().getBoundingClientRect().left, panel().getBoundingClientRect().top].map(Math.round)');
      const before = await corner();
      await put('Views', 'Bottom');
      expect(await corner()).toEqual(before);
      await put('Transport', 'Bottom');
      expect(await corner()).toEqual(before);
    });
  });

  it('says what it moves in the words of the rest of Roadie', async () => {
    await start();
    await open();
    expect(await page.evaluate('[...panel().querySelectorAll("[role=radiogroup]")].map((one) => one.ariaLabel)')).toEqual([
      'Transport', 'Views', 'Neck or keys', 'Sound name', 'Sliders', 'Roadie and Session',
    ]);
    expect(await page.evaluate('[...panel().querySelectorAll("h2, h3")].map((one) => one.textContent)')).toEqual([
      'Layout', 'Bars', 'Play and side panels', 'Order of the sliders', 'Extras',
    ]);
    expect(await page.text('.layout-panel')).not.toMatch(/MIDI|patch|workstation/i);
    await put('Sliders', 'Left');
    expect((await saved()).controlsLeft).toBe(true);
  });

  it('marks what is chosen like every other choice, and not like something that is on', async () => {
    await start();
    await open();
    const look = (selector: string) => page.evaluate(`(() => {
      const one = document.querySelector('${selector}');
      const line = getComputedStyle(one, '::after');
      return [getComputedStyle(one).color, getComputedStyle(one).backgroundImage, getComputedStyle(one).boxShadow, line.borderBottomWidth, line.borderBottomColor];
    })()`);
    // Neck, Keys or Learn, for example.
    const here = await look('.surface-bar .chooser [aria-checked=true]');
    for (const name of ['Transport', 'Roadie and Session']) {
      expect(await look(`.layout-panel [aria-label="${name}"] [aria-checked=true]`), name).toEqual(here);
    }
  });

  describe('gives back what a reset has taken', () => {
    const arrange = async () => {
      await start();
      await page.press('Collapse instrument');
      await page.evaluate(`import('/src/ui/frame/workspace.ts').then(({ setAgentPlacement }) => setAgentPlacement('floating', { x: 200, y: 160, width: 420, height: 560 }))`);
      await open();
      await put('Transport', 'Bottom');
      await press('Move Tone');
      await press('Move Echo');
    };
    const now = async () => [await saved(), await page.evaluate('localStorage.getItem("roadie.folded")')];

    it('for as long as the panel is open', async () => {
      await arrange();
      const mine = await now();
      expect(mine).toMatchObject([{ transportBottom: true, agentMode: 'floating', agentRect: { x: 200 } }, 'instrument']);
      expect(await page.text('.layout-state')).toBe('Customised');

      await press('Reset layout');
      expect(await now()).toMatchObject([{ transportBottom: false, agentMode: 'docked', agentRect: null }, 'none']);
      expect(await page.text('.layout-state')).toBe('Default');
      // Where the finger is, or the focus.
      expect(await page.evaluate('document.activeElement.innerText')).toBe('Put my layout back');

      await press('Put my layout back');
      expect(await now()).toEqual(mine);
      expect(await page.evaluate('document.activeElement.innerText')).toBe('Reset layout');
    });

    it('and offers no reset where nothing has been moved', async () => {
      await arrange();
      await press('Reset layout');
      await close();
      await open();
      expect(await page.evaluate('named("Reset layout").disabled')).toBe(true);
      await put('Views', 'Bottom');
      expect(await page.evaluate('named("Reset layout").disabled')).toBe(false);
    });
  });

  describe('changes the order of the sliders', () => {
    it('with two taps, and says so', async () => {
      await start();
      await open();
      const said = () => page.text('.layout-panel [role=status].swaps-hint');
      expect(await said()).toBe('Drag controls to swap them, or tap two names.');
      await press('Move Tone');
      expect(await said()).toBe('Tap another slot to swap with Tone, or tap Tone again to cancel.');
      await press('Move Echo');
      expect(await said()).toBe('Tone and Echo have changed places.');
      expect((await sliders())[0]).toBe('Echo');
    });

    it('by dragging one onto another', async () => {
      await start();
      await open();
      await page.evaluate('named("Move Tone").scrollIntoView({ block: "nearest" })');
      const middle = (name: string) => page.evaluate<[number, number]>(`(({ left, top, width, height }) => [left + width / 2, top + height / 2])(named('${name}').getBoundingClientRect())`);
      const [from, to] = [await middle('Move Tone'), await middle('Move Space')];
      const mouse = (type: string, [x, y]: [number, number]) => page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: 1, clickCount: 1 });
      expect(await sliders()).toEqual(['Tone', 'Drive', 'Motion', 'Space', 'Echo', 'Sustain']);
      await mouse('mousePressed', from);
      await mouse('mouseMoved', [(from[0] + to[0]) / 2, to[1]]);
      await mouse('mouseMoved', to);
      await mouse('mouseReleased', to);
      await page.rest();
      expect(await sliders()).toEqual(['Space', 'Drive', 'Motion', 'Tone', 'Echo', 'Sustain']);
    });
  });

  describe('leads to where pedals and knobs are taught', () => {
    const teach = async (size?: Size) => {
      await start(size);
      if (size === PHONE) {
        await page.evaluate(`import('/src/ui/frame/state.ts').then(({ openHandsFree }) => openHandsFree())`);
      } else {
        await open();
        await press('Teach a pedal or knob');
      }
      await page.until('document.querySelector(".sheet .learn-buttons")');
      await page.rest();
    };

    it('and not to a list that learns nothing', async () => {
      await teach();
      expect(await page.evaluate('Boolean(panel())')).toBe(false);
      expect(await page.text('.sheet h2')).toBe('MIDI controller');
      expect(await page.text('.guitar-pages [aria-checked=true]')).toBe('Hands-free');
      await press('Learn Record');
      expect(await page.text('.learn-prompt')).toContain('Press the pedal or turn the knob for Record now.');
      await page.key('Escape');
      await page.key('Escape');
      await page.until('!document.querySelector(".sheet")');
      expect(await page.evaluate('document.activeElement.className')).toContain('layout-button');
    });

    it('and there their order can be changed, and changed back', async () => {
      await teach();
      const order = () => page.evaluate<string[]>('[...document.querySelectorAll(".learn-buttons button")].map((one) => one.dataset.command)');
      const usual = await order();
      expect(usual.slice(0, 4)).toEqual(['record', 'playStop', 'capture', 'undo']);
      expect(await page.has('.guitar-page h4')).toBe(true);

      await press('Change the order');
      expect(await page.has('.learn-buttons')).toBe(false);
      await press('Move Record');
      await press('Move Undo');
      expect(await page.text('.sheet .swaps-hint')).toBe('Record and Undo have changed places.');
      await press('Done');
      expect((await order()).slice(0, 4)).toEqual(['undo', 'playStop', 'capture', 'record']);
      expect(await firstPlaces()).toEqual([3, 1, 2, 0]);

      // It is the player's own, so a reset of the layout leaves it alone.
      await page.key('Escape');
      await page.until('!document.querySelector(".sheet")');
      await open();
      expect(await page.evaluate('named("Reset layout").disabled')).toBe(true);
      await put('Views', 'Bottom');
      await press('Reset layout');
      expect(await firstPlaces()).toEqual([3, 1, 2, 0]);

      await press('Teach a pedal or knob');
      await page.until('document.querySelector(".sheet .learn-buttons")');
      await press('Change the order');
      await press('Back to the usual order');
      expect(await page.evaluate('document.activeElement.innerText')).toBe('Done');
      await press('Done');
      expect(await order()).toEqual(usual);
      expect(await page.has('.guitar-page h4')).toBe(true);
    });

    it('where a finger that goes up or down only scrolls', async () => {
      await teach(PHONE);
      await press('Change the order');
      await page.evaluate('named("Move Capture").scrollIntoView({ block: "center" })');
      await page.rest();
      const scrolled = () => page.evaluate<number>('document.querySelector(".sheet-body").scrollTop');
      const [x, y] = await page.evaluate<[number, number]>('(({ left, top }) => [left + 40, top + 24])(named("Move Capture").getBoundingClientRect())');
      const before = await scrolled();
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      const touch = (type: string, points: { x: number; y: number }[]) => page.send('Input.dispatchTouchEvent', { type, touchPoints: points });
      await touch('touchStart', [{ x, y }]);
      for (let way = 20; way <= 160; way += 20) await touch('touchMove', [{ x, y: y - way }]);
      await touch('touchEnd', []);
      await page.rest();
      expect(await scrolled()).toBeGreaterThan(before + 60);
      expect((await saved())?.midi ?? null).toBeNull();
    });
  });
});
