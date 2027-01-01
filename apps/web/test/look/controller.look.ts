/**
 * The controller: pads for the feet and the fingers, on a device of its own and paired with the computer of a host. Its
 * words and numbers are in test/ui-controller.test.ts; this is what only a real browser knows:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import type { JamPlayer } from '../../src/core/jam/messages';
import type { EngineEvent, Patch, PerfEvent } from '../../src/core/model';
import { PretendHost } from '../jam-host';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}
const PHONE: Size = [390, 844];
const LANDSCAPE: Size = [844, 390];
const NARROW: Size = [320, 640];
const PHONES: [string, Size][] = [['a phone', PHONE], ['a phone on its side', LANDSCAPE], ['a small phone', NARROW]];
const TABLET: Size = [820, 1180];
const DESK: Size = [1536, 864];
const LARGER: [string, Size][] = [
  ['a tablet', TABLET],
  ['a tablet on its side', [1024, 768]],
  ['a small window', [1180, 720]],
  ['a desk', DESK],
];
const SIZES = [...PHONES, ...LARGER];
/** What a phone without a button keeps for itself. The browser of the tests keeps nothing, so it is told. */
const KEPT: [string, Size, Record<string, number>][] = [
  ['a phone', PHONE, { top: 47, bottom: 34 }],
  ['a phone on its side', LANDSCAPE, { left: 47, right: 47, bottom: 21 }],
  ['a phone on its side in a browser', [844, 340], { left: 47, right: 47, bottom: 21 }],
];
/** What is left of 1280 x 1024 and of 1536 x 864 at 400 per cent. */
const ZOOMED: [string, Size][] = [['320 x 256', [320, 256]], ['384 x 216', [384, 216]]];

/** In the page. `isFree`: whole within the window, and nothing that a finger would hit lies over its middle. */
const HELP = `
  window.all = (selector, within = document) => [...within.querySelectorAll(selector)].filter((e) => e.getClientRects().length);
  window.boxOf = (e) => { const { left, top, right, bottom } = e.getBoundingClientRect(); return { left, top, right, bottom }; };
  window.isInside = (e) => {
    if (!e?.getClientRects().length) return false;
    const { left, top, right, bottom } = boxOf(e);
    return left >= -0.5 && top >= -0.5 && right <= innerWidth + 0.5 && bottom <= innerHeight + 0.5;
  };
  window.isFree = (e) => {
    if (!isInside(e)) return false;
    const { left, top, right, bottom } = boxOf(e);
    const over = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
    return e.contains(over) || Boolean(over?.contains(e));
  };
  window.isCut = (e) => e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 1;
  window.button = (words) => all('button, [role=radio]').find((one) => [one.ariaLabel, one.innerText?.trim()].includes(words));
  // How far two things stand apart. Below 0 they lie on each other.
  window.gap = (a, b) => {
    const [p, q] = [boxOf(a), boxOf(b)];
    return Math.max(p.left - q.right, q.left - p.right, p.top - q.bottom, q.top - p.bottom);
  };
  window.closest = (selector) => {
    const pads = all(selector);
    let least = [Infinity, ''];
    pads.forEach((a, i) => pads.slice(i + 1).forEach((b) => {
      if (gap(a, b) < least[0]) least = [gap(a, b), a.innerText + ' and ' + b.innerText];
    }));
    return least[0];
  };
  // As WCAG counts it, against the lightest part of the window.
  window.contrast = (e) => {
    const light = (rgb) => rgb.map((v) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
      .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
    const letters = light(getComputedStyle(e).color.match(/[\\d.]+/g).slice(0, 3).map(Number));
    return (letters + 0.05) / (light([33, 39, 38]) + 0.05);
  };
  // The words themselves, without the room around them that can be touched as well.
  window.lettersOf = (e) => {
    const range = document.createRange();
    range.selectNodeContents(e);
    return range.getBoundingClientRect();
  };
  window.sizeOf = (e) => parseFloat(getComputedStyle(e).fontSize);
  // Where the word of a pad stands, whatever it is wrapped in.
  window.wordOf = (pad) => {
    const texts = document.createTreeWalker(pad, NodeFilter.SHOW_TEXT);
    for (let text = texts.nextNode(); text; text = texts.nextNode()) {
      if (!/[A-Za-z]{2}/.test(text.data)) continue;
      const range = document.createRange();
      range.selectNodeContents(text);
      return range.getClientRects()[0];
    }
  };
  // Words over the pads that can be read from a stand.
  window.stands = (words) => all('main *').some((e) => e.innerText?.trim() === words && isInside(e) && sizeOf(e) >= 24);
  window.warns = () => all('[role=status]').some((e) => isInside(e) && e.innerText.includes('may go dark'));
  window.spoken = () => [...document.querySelectorAll('[role=status], [role=alert], [aria-live=polite]')].map((e) => e.textContent).join(' | ');
  window.armed = () => studio.view.project.tracks.find(({ id }) => id === studio.view.armed);
  window.buzzes = 0;
  Object.defineProperty(navigator, 'vibrate', { value: () => Boolean(++buzzes), configurable: true });
`;
/** The browser of the tests refuses to keep the screen on. This one does not. */
const GRANTED = `
  Object.defineProperty(navigator, 'wakeLock', {
    value: { request: async () => Object.assign(new EventTarget(), { release: async () => {} }) }, configurable: true,
  });
`;
const PADS = '.ctrl-stomp';
const SHORTCUTS = '.ctrl-pad, .ctrl-recall-pad, .ctrl-sound-arrow';

describe.skipIf(!browserPath)('the controller, in a real browser', () => {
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

  const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
  const go = (tab: 'pedals' | 'shortcuts' | 'xy') => page.tap(`.ctrl-tabs [data-value=${tab}]`);
  const show = async () => {
    await page.evaluate(`import('/src/ui/frame/state.ts').then((state) => state.openController(studio))`);
    await page.until('document.querySelector(".controller")', 15_000);
    await page.rest();
  };
  /** On a device of its own, with a song of four tracks. */
  const open = async (size: Size, tab: 'pedals' | 'shortcuts' | 'xy' = 'pedals', { grants = true } = {}) => {
    page = await look.home({ size });
    await page.evaluate(HELP + (grants ? GRANTED : ''));
    await page.evaluate(`studio.dispatch({ type: 'newProject', template: 'slowSoul' })`);
    await show();
    if (tab !== 'pedals') await go(tab);
  };
  /** Paired with Mira's computer. */
  const paired = async (size: Size, { plain = false, me = {} }: { plain?: boolean; me?: Partial<JamPlayer> } = {}): Promise<PretendHost> => {
    const host = new PretendHost();
    page = await look.guest({ host, plain });
    await page.evaluate(HELP + (plain ? '' : GRANTED));
    host.me = { ...host.me, rights: 'control', track: null, makesSound: false, ...me };
    host.tellPlayers();
    await page.until('document.querySelector(".controller")', 15_000);
    await page.size(...size);
    return host;
  };

  const keep = async (insets: Record<string, number>) => {
    await page.evaluate(`Object.entries(${JSON.stringify(insets)}).forEach(([side, px]) => document.documentElement.style.setProperty('--safe-' + side, px + 'px'))`);
    await page.rest();
  };

  /** Something about the sound changes, as if from elsewhere. */
  const setSound = async (change: (sound: Patch) => void) => {
    await page.evaluate(`(() => {
      const patch = structuredClone(armed().patch);
      (${change.toString()})(patch);
      studio.dispatch({ type: 'setSound', track: armed().id, patch });
      studio.dispatch({ type: 'endGesture' });
    })()`);
    await page.rest();
  };
  const withoutDirt = () => setSound((sound) => { sound.dirt.kind = 'none'; });
  const sound = <T>(part: string) => page.evaluate<T>(`armed().patch.${part}`);
  const boxes = (selector = PADS) => page.evaluate<Box[]>(`all('${selector}').map(boxOf)`);
  const undo = async () => {
    await page.evaluate(`studio.dispatch({ type: 'undo' })`);
    await page.rest();
  };
  /** Keys that the helper has no name for, held for some repeats. */
  const press = async (key: string, code: number, repeats = 0) => {
    const event = { key, code: key, windowsVirtualKeyCode: code };
    for (let i = 0; i <= repeats; i++) await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', autoRepeat: i > 0, ...event });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await page.rest();
  };
  const tab = () => press('Tab', 9);
  const focused = () => page.evaluate<string>(`[document.activeElement.tagName, document.activeElement.ariaLabel ?? document.activeElement.innerText].join(' ').trim()`);

  describe('when the screen cannot be kept on', () => {
    it.each([...PHONES, LARGER[0]!])('says so in time on %s with a plain address, and moves and covers no pad', async (_, size) => {
      await paired(size, { plain: true });
      await page.until('warns()', 4000);
      expect(await page.evaluate(`all('${PADS}').filter((pad) => !isFree(pad)).length`)).toBe(0);
      const before = await boxes();
      await page.press('Got it');
      expect(await page.evaluate('warns()')).toBe(false);
      expect(await boxes()).toEqual(before);
    }, 60_000);

    it('leaves everything on the other pages within reach until it has been read', async () => {
      await paired(NARROW, { plain: true });
      await page.until('warns()', 4000);
      await go('shortcuts');
      const hidden = await page.evaluate(`all('${SHORTCUTS}').filter((pad) => {
        pad.scrollIntoView({ block: 'center' });
        return !isFree(pad);
      }).map((pad) => pad.innerText)`);
      expect(hidden).toEqual([]);
    }, 60_000);

    it.each(KEPT)('says so clear of what %s keeps for itself, and still of the pads', async (_, size, insets) => {
      await paired(size, { plain: true });
      await page.until('warns()', 4000);
      await keep(insets);
      const [lowest, strip, pads] = await page.evaluate<number[]>(`[
        Math.max(...all('.dark-screen [role=status], .dark-screen .button-label').map((e) => lettersOf(e).bottom)),
        boxOf(document.querySelector('.dark-screen')).top,
        Math.max(...all('${PADS}').map((pad) => boxOf(pad).bottom)),
      ]`);
      expect(lowest).toBeLessThanOrEqual(size[1] - insets.bottom! + 0.5);
      expect(pads).toBeLessThanOrEqual(strip! + 0.5);
    }, 60_000);

    it.each<[string, Size]>([['a phone', PHONE], ['a desk', DESK]])('says so in line with the rest of the page on %s', async (_, size) => {
      await paired(size, { plain: true });
      await page.until('warns()', 4000);
      const [words, tab, gotIt, leave] = await page.evaluate<Box[]>(`[
        document.querySelector('.dark-screen'), document.querySelector('.ctrl-tabs'), button('Got it'), button('Leave'),
      ].map(wordOf).map(({ left, right, top, bottom }) => ({ left, right, top, bottom }))`);
      expect(words!.left).toBeCloseTo(tab!.left, 0);
      expect(gotIt!.right).toBeCloseTo(leave!.right, 0);
    }, 60_000);

    it('says so when the browser refuses, with the first touch at the latest, and only once', async () => {
      await open(PHONE, 'pedals', { grants: false });
      const before = await boxes();
      await page.tap(PADS);
      await page.until('warns()', 3000);
      expect(await boxes()).toEqual(before);
      await page.press('Got it');
      await page.tap('.ctrl-exit');
      await show();
      await page.tap(PADS);
      await wait(1000);
      expect(await page.evaluate('warns()')).toBe(false);
    }, 60_000);

    it('has nothing to say where the screen stays on', async () => {
      await open(PHONE);
      await page.tap(PADS);
      await wait(1000);
      expect(await page.evaluate('warns()')).toBe(false);
    }, 60_000);
  });

  describe('after the page was loaded again', () => {
    /** As when a phone has put the page away meanwhile. The first tap then belongs to the sound. */
    const reload = async () => {
      await page.evaluate('window.isOld = true');
      await page.send('Page.reload');
      await page.until('!window.isOld && window.studio && document.querySelector(".start-screen")');
      await page.rest();
    };
    const start = async () => {
      await page.tap('.start-button');
      await page.until('!document.querySelector(".start-screen")');
    };
    const isThere = () => page.has('.controller');
    const SOUND = `encodeURIComponent(JSON.stringify({ version: 1, sounds: [{ ...studio.view.project.tracks[0].patch, id: 'x', name: 'From a friend' }] }))`;

    it.each([['a phone', PHONE], ['a desk', DESK]] as [string, Size][])('is still there, on %s, and the way back leads to the song', async (_, size) => {
      await open(size);
      await reload();
      expect(await isThere()).toBe(false);
      await start();
      await page.until('document.querySelector(".controller")', 15_000);
      await page.rest();
      expect(await page.evaluate('studio.audio.state')).toBe('running');
      await page.evaluate('history.back()');
      await page.until('document.querySelector(".app") && !document.querySelector(".controller")', 5000);
    }, 60_000);

    it('stays away when it was left', async () => {
      await open(PHONE);
      await page.tap('.ctrl-exit');
      await page.until('!document.querySelector(".controller")', 5000);
      await reload();
      await start();
      await page.rest();
      expect([await isThere(), await page.has('.app')]).toEqual([false, true]);
    }, 60_000);

    it('makes room for a sound that a link brings', async () => {
      await open(PHONE);
      await page.evaluate(`location.hash = 'preset=' + ${SOUND}`);
      await page.until('document.querySelector(".sheet")?.innerText.includes("From a friend")', 5000);
      expect(await isThere()).toBe(false);

      await page.press('Dismiss');
      await page.tap('.sheet [aria-label=Close]');
      await show();
      await page.evaluate(`history.replaceState(null, '', '#preset=' + ${SOUND})`);
      await reload();
      await start();
      await page.until('document.querySelector(".sheet")?.innerText.includes("From a friend")', 5000);
      expect(await isThere()).toBe(false);
    }, 60_000);

    it('makes room for a song that a link brings', async () => {
      await open(PHONE);
      await page.evaluate(`history.replaceState(null, '', '#project=${'a'.repeat(43)}')`);
      await reload();
      expect(await page.evaluate(`import('/src/ui/frame/state.ts').then(({ controllerOpen }) => controllerOpen.get())`)).toBe(false);
    }, 60_000);

    it("does not come along into somebody else's song", async () => {
      page = await look.guest();
      await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `localStorage.setItem('roadie.controller', 'open')` });
      await reload();
      await start();
      await page.until('document.querySelector(".second-row")', 15_000);
      expect(await isThere()).toBe(false);
    }, 60_000);
  });

  describe('what it controls', () => {
    it.each<[string, Size]>([['a phone', PHONE], ['a small phone', NARROW], ['a desk', DESK]])('says so alone on %s, and how to connect', async (_, size) => {
      await open(size);
      expect(await page.text('.ctrl-conn')).toBe('This device only How to connect');
      expect(await page.has('.ctrl-conn .lamp')).toBe(false);
      await page.tap('.ctrl-conn');
      await page.until('document.querySelector("[role=dialog]")', 3000);
      const words = await page.text('[role=dialog]');
      for (const step of ['only the song on this device', 'Session', 'Controller', 'Let in']) expect(words).toContain(step);
      expect(await page.evaluate(`document.querySelector('[role=dialog] a').href`)).toMatch(/\/guide\/record-and-loop\/#/);
      expect(await page.evaluate(`isInside(document.querySelector('[role=dialog]'))`)).toBe(true);
      await page.key('Escape');
      expect(await page.evaluate(`document.activeElement.classList.contains('ctrl-conn')`)).toBe(true);
      expect(await page.has('.controller')).toBe(true);
    }, 60_000);

    it('says it beside what a phone on its side keeps for itself', async () => {
      const [, size, insets] = KEPT[1]!;
      await open(size);
      await keep(insets);
      await page.tap('.ctrl-conn');
      await page.until('document.querySelector("[role=dialog]")', 3000);
      expect(await page.evaluate(`Math.min(...all('[role=dialog] :is(p, h2, li)').map((e) => lettersOf(e).left))`)).toBeGreaterThanOrEqual(insets.left!);
    }, 60_000);

    it('says so when paired, in words that nobody has to hear again and again', async () => {
      await paired(PHONE);
      expect(await page.text('.ctrl-conn')).toBe('Mira Good connection');
      expect(await page.has('.ctrl-conn .lamp[data-lit]')).toBe(true);
      expect(await page.evaluate('spoken()')).not.toMatch(/\d/);
      await page.tap('.ctrl-conn');
      await page.until('document.querySelector("[role=dialog]")', 3000);
      const words = await page.text('[role=dialog]');
      expect(words).toContain("You control Mira's pedalboard, sounds and transport");
      expect(words).toContain('Mira can switch you to playing');
    }, 60_000);

    it.each(SIZES)('says large over the pads on %s that the connection is gone, and takes no press', async (_, size) => {
      const host = await paired(size);
      const [pad] = await boxes();
      host.reachable = false;
      host.line!.cut();
      await page.until(`stands('Connecting again')`, 5000);
      expect(await page.evaluate('spoken()')).toContain('Nothing can be changed until Mira is back.');
      await page.click((pad!.left + pad!.right) / 2, (pad!.top + pad!.bottom) / 2);
      await page.key('1');
      expect(host.of('wish')).toEqual([]);
      expect(await page.evaluate('buzzes')).toBe(0);

      host.reachable = true;
      await page.until(`studio.jam.state === 'joined' && !stands('Connecting again')`, 20_000);
      await page.rest();
      await page.tap(PADS);
      await page.until('buzzes === 1', 3000);
      expect(host.of('wish').map(({ action }) => action)).toEqual([{ type: 'runRemote', command: 'stomp1' }]);
    }, 60_000);

    it('says the same when the host has muted this device', async () => {
      const host = await paired(PHONE);
      host.me = { ...host.me, muted: true };
      host.tellPlayers();
      await page.until(`stands('Mira has muted you for now')`, 5000);
      expect(await page.text('.ctrl-conn')).toBe('Mira Muted for now');
      host.me = { ...host.me, muted: false };
      host.tellPlayers();
      await page.until(`!stands('Mira has muted you for now')`, 5000);
      await page.tap(PADS);
      await page.until('buzzes === 1', 3000);
    }, 60_000);

    it('has only the way back to the song for a player, for whom it is one of many views', async () => {
      page = await look.guest();
      await page.evaluate(HELP + GRANTED);
      await show();
      expect(await page.evaluate(`all('.ctrl-header button').map((e) => e.innerText.trim()).filter((words) => /Exit|Leave/.test(words))`)).toEqual(['Exit']);
    }, 60_000);
  });

  describe.each(SIZES)('the pedals on %s', (name, size) => {
    it('show the kinds there and then for an empty place, and stay where they are', async () => {
      await open(size);
      await withoutDirt();
      const before = await boxes();
      expect(await page.evaluate(`all('${PADS}')[1].getAttribute('role')`)).not.toBe('switch');
      await page.evaluate(`all('${PADS}')[1].setAttribute('data-dirt', '')`);
      await page.tap('[data-dirt]');
      await page.until(`isFree(button('Fuzz') ?? all('[role=dialog] button').find((e) => e.innerText.startsWith('Fuzz')))`, 3000);
      expect(await page.text('[role=dialog] h2')).toBe('Add dirt');
      expect(await boxes()).toEqual(before);

      await page.evaluate(`all('[role=dialog] button').find((e) => e.innerText.startsWith('Fuzz')).setAttribute('data-fuzz', '')`);
      await page.tap('[data-fuzz]');
      expect([await sound('dirt.kind'), await sound('bypass.dirt'), await page.has('[role=dialog]')]).toEqual(['fuzz', false, false]);
      expect(await page.evaluate(`document.activeElement.hasAttribute('data-dirt')`)).toBe(true);
      expect(await page.text('[data-dirt]')).toMatch(/On.*Dirt Fuzz/);
      await undo();
      expect(await sound('dirt.kind')).toBe('none');
    }, 60_000);

    it('stay where they are under Tone and rig, which has every amp within its width', async () => {
      await open(size);
      const before = await boxes();
      await page.press('Tone and rig');
      await page.until('document.querySelector("[role=dialog]")', 3000);
      expect(await boxes()).toEqual(before);
      const { sliders, amps, reached, about } = await page.evaluate<{ sliders: number; amps: number; reached: number; about: string }>(`(() => {
        const sheet = document.querySelector('[role=dialog]');
        const amps = all('[role=radiogroup][aria-label^=Amp] [role=radio]', sheet);
        const reached = amps.filter((e) => (e.scrollIntoView({ block: 'center' }), isFree(e)));
        return { sliders: all('[role=slider]', sheet).length, amps: amps.length, reached: reached.length, about: sheet.innerText };
      })()`);
      expect([sliders, amps, reached]).toEqual([6, 19, 19]);
      expect(about).toContain('Round and warm, made for electric pianos.');
    }, 60_000);

    it('say what they are in letters that can be read, whole and beside each other', async () => {
      await open(size);
      await setSound((sound) => {
        sound.dirt.kind = 'none';
        sound.macros[4] = 0;
        sound.bypass.space = true;
      });
      const read = await page.evaluate<{ words: string[]; faint: string[]; cut: string[]; ring: number[] }>(`(() => {
        const letters = all('.ctrl-stomp-num, .ctrl-stomp-state, .ctrl-stomp-name, .ctrl-stomp-kind, .ctrl-tempo small, .ctrl-track-now small');
        return {
          words: all('${PADS}').map((pad) => pad.innerText.replace(/\\s+/g, ' ')),
          faint: letters.filter((e) => contrast(e) < 4.5 || sizeOf(e) < 15).map((e) => [e.innerText, contrast(e).toFixed(2), sizeOf(e)].join(' ')),
          cut: letters.filter(isCut).map((e) => e.innerText),
          ring: all('${PADS}').map((pad) => gap(pad.querySelector('.ctrl-stomp-state'), pad.querySelector('.ctrl-stomp-ring'))),
        };
      })()`);
      expect(read.words[1]).toMatch(/Empty.*Dirt Add dirt/);
      expect(read.words[2]).toMatch(/On.*Amp Suitcase$/);
      expect(read.words[4]).toMatch(/On.*Echo Turned down/);
      expect(read.words[5]).toMatch(/Off.*Space/);
      expect([read.faint, read.cut]).toEqual([[], []]);
      expect(Math.min(...read.ring)).toBeGreaterThanOrEqual(0);
    }, 60_000);

    it('stand far enough apart, all of them and the way to the kinds in one window', async () => {
      await open(size);
      expect(await page.evaluate(`closest('${PADS}')`)).toBeGreaterThanOrEqual(8);
      expect(await page.evaluate(`all('${PADS}').filter(isFree).length`)).toBe(6);
      expect(await page.evaluate(`isFree(button('Tone and rig'))`)).toBe(true);
      if (name === 'a tablet') {
        const [ring, letters, state] = await page.evaluate<number[]>(
          `[boxOf(all('.ctrl-stomp-ring')[0]), all('.ctrl-stomp-name')[0], all('.ctrl-stomp-state')[0]].map((e, i) => i ? sizeOf(e) : e.right - e.left)`,
        );
        expect(ring).toBeGreaterThanOrEqual(90);
        expect(letters).toBeGreaterThanOrEqual(32);
        expect(state).toBeGreaterThanOrEqual(20);
      }
    }, 60_000);

    it('leave the name of the track whole, and the clock in one line with the way out', async () => {
      await open(size);
      const { cut, apart, away } = await page.evaluate<{ cut: boolean; apart: number; away: number }>(`(() => {
        const [clock, exit, track] = ['.ctrl-bar-beat', '.ctrl-exit', '.ctrl-track-now'].map((selector) => all(selector)[0]);
        const middle = (e) => (boxOf(e).top + boxOf(e).bottom) / 2;
        return {
          cut: isCut(track.querySelector('b')),
          apart: Math.min(gap(all('.ctrl-clock')[0], exit), gap(all('.ctrl-clock')[0], all('.ctrl-conn')[0]), gap(all('.ctrl-clock')[0], track)),
          away: Math.abs(middle(all('.ctrl-clock')[0]) - middle(exit)),
        };
      })()`);
      expect(cut).toBe(false);
      expect(apart).toBeGreaterThanOrEqual(0);
      expect(away).toBeLessThanOrEqual(4);
    }, 60_000);

    it('are left alone by a message, which stands neither on the track nor beyond the window', async () => {
      await open(size);
      await page.evaluate(`studio.dispatch({ type: 'capture' })`);
      await page.until('document.querySelector(".notice")', 3000);
      const { inside, track, caught } = await page.evaluate<{ inside: boolean; track: number; caught: boolean }>(`(() => {
        const notice = document.querySelector('.notice');
        const { left, top, right, bottom } = boxOf(notice);
        return {
          inside: isInside(notice),
          track: Math.min(...all('.ctrl-track-switch, .ctrl-exit, .ctrl-clock').map((e) => gap(notice, e))),
          caught: notice.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2)),
        };
      })()`);
      expect([inside, caught]).toEqual([true, false]);
      expect(track).toBeGreaterThanOrEqual(0);
      expect(await page.evaluate(`all('${PADS}').filter(isFree).length`)).toBe(6);
    }, 60_000);
  });

  describe('the pads under a finger and under the keys', () => {
    const touch = (type: string, points: { x: number; y: number }[]) =>
      page.send('Input.dispatchTouchEvent', { type, touchPoints: points.map((point, id) => ({ id, ...point })) });

    it('act when the finger lands, and only then', async () => {
      await open(PHONE);
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: true });
      const [box] = await boxes();
      const was = await sound<boolean>('bypass.leveler');
      await touch('touchStart', [{ x: box!.left + 40, y: box!.top + 60 }]);
      await page.rest();
      expect(await sound('bypass.leveler')).toBe(!was);
      await touch('touchEnd', []);
      await wait(400);
      expect(await sound('bypass.leveler')).toBe(!was);
    }, 60_000);

    // A page that can be moved has to wait until the finger leaves, so all of it has to fit.
    it.each<[string, Size]>([['390 x 664', [390, 664]], ['360 x 670', [360, 670]], ['844 x 340', [844, 340]]])(
      'do so on the shortcuts too, in what the bars of a browser leave of a phone, %s',
      async (_, size) => {
        await open(size, 'shortcuts');
        await page.send('Emulation.setTouchEmulationEnabled', { enabled: true });
        const pad = await page.evaluate<Box>(`boxOf(button('Cycle'))`);
        const isOn = () => page.evaluate<boolean>('studio.view.project.cycle.on');
        const was = await isOn();
        await touch('touchStart', [{ x: pad.left + 40, y: pad.top + 24 }]);
        await page.rest();
        expect(await isOn()).toBe(!was);
        await touch('touchEnd', []);
        await wait(400);
        expect(await isOn()).toBe(!was);
      },
      60_000,
    );

    it.each(KEPT)('do so on every page beside what %s keeps for itself', async (_, size, insets) => {
      await open(size);
      await keep(insets);
      for (const name of ['pedals', 'shortcuts', 'xy'] as const) {
        await go(name);
        const wrong = await page.evaluate<string[]>(`[
          ...all('.ctrl-body .scrolls').filter((e) => e.scrollHeight > e.clientHeight + 1).map((e) => e.className + ' scrolls by ' + (e.scrollHeight - e.clientHeight)),
          ...all('.ctrl-deck button, .ctrl-deck select, .ctrl-xy-pad').filter((e) => !isFree(e)).map((e) => 'not free: ' + e.innerText),
        ]`);
        expect([name, ...wrong]).toEqual([name]);
      }
    }, 60_000);

    it('answer to the numbers that stand on them', async () => {
      await open(DESK);
      const pressed = async (key: string, pedal: string) => {
        const was = await sound<boolean>(`bypass.${pedal}`);
        await page.key(key);
        return (await sound<boolean>(`bypass.${pedal}`)) !== was && (await page.has('.controller'));
      };
      expect([await pressed('1', 'leveler'), await pressed('3', 'amp'), await pressed('5', 'echo'), await pressed('6', 'space')]).toEqual([true, true, true, true]);
      await go('shortcuts');
      await page.key('3');
      expect(await page.evaluate('studio.view.project.tracks.indexOf(armed())')).toBe(2);
      expect(await page.has('.controller')).toBe(true);
    }, 60_000);

    it('show the whole ring of the one that has the focus', async () => {
      await open(DESK);
      await tab();
      await page.evaluate(`all('${PADS}')[0].focus()`);
      await page.rest();
      const [box] = await boxes();
      const clip = { x: box!.left - 6, y: box!.top - 6, width: box!.right - box!.left + 12, height: box!.bottom - box!.top + 12, scale: 1 };
      const { data } = (await page.send('Page.captureScreenshot', { format: 'png', clip })) as { data: string };
      const sides = await page.evaluate<string[]>(`(async () => {
        const image = await createImageBitmap(await (await fetch('data:image/png;base64,${data}')).blob());
        const { width, height } = image;
        const context = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d');
        context.drawImage(image, 0, 0);
        const isIvory = (x, y) => [241, 236, 224].every((v, i) => Math.abs(v - context.getImageData(Math.round(x), Math.round(y), 1, 1).data[i]) < 14);
        const deep = [...Array(16).keys()];
        const at = {
          left: (d, s) => [d, s * height], right: (d, s) => [width - 1 - d, s * height],
          top: (d, s) => [s * width, d], bottom: (d, s) => [s * width, height - 1 - d],
        };
        return Object.keys(at).filter((side) => [0.3, 0.5, 0.7].every((s) => deep.some((d) => isIvory(...at[side](d, s)))));
      })()`);
      expect(sides).toEqual(['left', 'right', 'top', 'bottom']);
    }, 60_000);

    it('are found by the keyboard when the controller opens, which gives the focus back when it closes', async () => {
      await open(DESK);
      expect(await focused()).toMatch(/^H1 Controller/);
      await tab();
      expect(await focused()).toMatch(/^BUTTON Leveller/);
      await page.key('Escape');
      await page.until('!document.querySelector(".controller")', 3000);
      await page.until(`document.activeElement.matches('.guitar-button')`, 3000);
      await wait(300);
      expect(await page.evaluate(`document.activeElement.matches('.guitar-button')`)).toBe(true);
    }, 60_000);

    // Enter on nothing means the start of the song, and a footswitch may well send it.
    it('keep the focus when they have nothing left to do, and can have it before there is anything', async () => {
      await open(DESK, 'shortcuts');
      const was = await page.evaluate('studio.view.project.tempo');
      await page.evaluate(`['seek', 'setTempo', 'endGesture'].forEach((type) => studio.dispatch({ type, tick: 3840, bpm: 101 }))`);
      await tab();
      const focusOn = (word: string) => page.evaluate(`all('.ctrl-pad').find((e) => e.innerText.trim().startsWith('${word}')).focus()`);
      await focusOn('Undo');
      await page.key('Enter');
      expect(await page.evaluate('[studio.view.project.tempo, studio.view.canUndo]')).toEqual([was, false]);
      expect(await focused()).toMatch(/^BUTTON Undo/);
      await page.key('Enter');
      expect(await page.evaluate('studio.status.tick')).toBe(3840);
      await focusOn('Capture');
      expect(await focused()).toBe('BUTTON Capture');
      expect(await page.evaluate(`all('.ctrl-pad[aria-disabled=true]').map((e) => e.innerText.trim())`)).toEqual(['Capture', 'Undo']);
    }, 60_000);

    it('and on a phone', async () => {
      await open(PHONE);
      await page.tap('.ctrl-exit');
      await page.until('!document.querySelector(".controller")', 3000);
      expect(await page.evaluate(`document.activeElement.matches('.mobile-more-button')`)).toBe(true);
    }, 60_000);

    it('say to somebody who has just been let in what they are', async () => {
      await paired(DESK);
      await page.rest();
      expect(await focused()).toMatch(/^H1 Controller for Mira/);
    }, 60_000);

    it.each([['a pad', PADS], ['the next track', '.ctrl-track-btn:last-child']])('leave the focus to the heading when the host mutes them, also from %s', async (_, selector) => {
      const host = await paired(DESK);
      await tab();
      await page.evaluate(`document.querySelector('${selector}').focus()`);
      host.me = { ...host.me, muted: true };
      host.tellPlayers();
      await page.until(`stands('Mira has muted you for now')`, 5000);
      await wait(300);
      expect(await focused()).toMatch(/^H1 Controller for Mira/);
    }, 60_000);

    it('move with the arrow keys within a row of kinds, which has one stop for Tab', async () => {
      await open(DESK);
      await page.press('Tone and rig');
      await tab();
      const row = `all('[role=radiogroup][aria-label^=Amp]')[0]`;
      expect(await page.evaluate(`all('[role=radio]', ${row}).filter((e) => e.tabIndex === 0).length`)).toBe(1);
      const was = await sound('shape.amp');
      await page.evaluate(`${row}.querySelector('[aria-checked=true]').focus()`);
      await press('ArrowRight', 39);
      expect(await sound('shape.amp')).not.toBe(was);
      expect(await page.evaluate(`document.activeElement.ariaChecked`)).toBe('true');
    }, 60_000);
  });

  describe.each(SIZES)('the shortcuts on %s', (name, size) => {
    it('stand apart, Panic furthest, with their words on one line', async () => {
      await open(size, 'shortcuts');
      const { least, panic, wide, crooked } = await page.evaluate<{ least: number; panic: number; wide: boolean; crooked: string[] }>(`(() => {
        const pads = all('.ctrl-pad');
        const panic = document.querySelector('.ctrl-pad-panic');
        const width = (e) => boxOf(e).right - boxOf(e).left;
        const others = pads.filter((pad) => pad !== panic);
        const rows = Map.groupBy(pads, (pad) => Math.round(boxOf(pad).top));
        return {
          least: closest('${SHORTCUTS}'),
          panic: Math.min(...others.map((pad) => gap(pad, panic))),
          wide: others.some((pad) => width(pad) < width(panic)),
          crooked: [...rows.values()].filter((row) => new Set(row.map((pad) => Math.round(wordOf(pad).top))).size > 1).map((row) => row.map((pad) => pad.innerText).join(', ')),
        };
      })()`);
      expect(least).toBeGreaterThanOrEqual(8);
      expect(panic).toBeGreaterThanOrEqual(16);
      expect([wide, crooked]).toEqual([false, []]);
    }, 60_000);

    it('have the sound whole, and the tracks right under it', async () => {
      await open(size, 'shortcuts');
      await page.evaluate(`studio.dispatch({ type: 'setPreset', track: armed().id, preset: studio.catalog.patches.find((patch) => /g/.test(patch.name) && patch.name.length < 14).id })`);
      await page.rest();
      const seen = await page.evaluate<{ cut: boolean; free: number; first: string }>(`({
        cut: isCut(document.querySelector('.ctrl-sound-name')),
        free: all('.ctrl-recall-pad').filter(isFree).length,
        first: all('.ctrl-pad, .ctrl-recall-pad')[0].className,
      })`);
      expect(seen.cut).toBe(false);
      expect(seen.free).toBe(4);
      expect(seen.first).toContain('ctrl-recall-pad');
      // The grid itself is not to be seen where a track is missing.
      expect(await page.evaluate(`getComputedStyle(document.querySelector('.ctrl-recall-grid')).backgroundColor`)).toBe('rgba(0, 0, 0, 0)');
      if (name === 'a tablet') {
        expect(await page.evaluate(`Math.max(...all('.ctrl-pad').map((pad) => boxOf(pad).bottom)) / innerHeight`)).toBeGreaterThan(0.93);
      }
    }, 60_000);

    it('offer to add a track while there is none, on every page', async () => {
      await open(size, 'shortcuts');
      await page.evaluate(`studio.view.project.tracks.map(({ id }) => id).forEach((track) => studio.dispatch({ type: 'deleteTrack', track }))`);
      await page.rest();
      expect(await page.evaluate(`all('.ctrl-recall-pad').filter((pad) => !pad.disabled).length`)).toBe(0);
      expect(await page.evaluate(`isFree(button('Add a track'))`)).toBe(true);
      await go('xy');
      expect(await page.evaluate(`isFree(button('Add a track'))`)).toBe(true);
      await go('pedals');
      await page.press('Add a track');
      expect(await page.evaluate(`all('${PADS}').filter(isFree).length`)).toBe(6);
    }, 60_000);
  });

  describe('the shortcuts', () => {
    // There are two pads in a line or eight, so the room for a name does not follow from the window.
    it.each<[string, Size]>(
      ([[360, 740], [384, 740], [667, 375], [740, 360], [600, 960], [900, 600], [1024, 768], [1180, 720], [1280, 690]] as Size[]).map((size) => [size.join(' x '), size]),
    )('have the names of tracks and sounds whole at %s', async (_, size) => {
      await open(size, 'shortcuts');
      const cut = () => page.evaluate(`all('.ctrl-recall-words > *').filter(isCut).map((e) => e.innerText)`);
      expect(await cut()).toEqual([]);
      await page.evaluate(`['Chapel Drawbar Swell', 'Cinema Grand Strings', 'Concert Kettle Drums', 'Cobblestone Accordion'].forEach((name, i) => {
        const [track, sound] = [studio.view.project.tracks[i], studio.catalog.patches.find((patch) => patch.name === name)];
        studio.dispatch({ type: 'setPreset', track: track.id, preset: sound.id });
      })`);
      await page.rest();
      expect(await page.text('.ctrl-recall-grid')).toContain('Chapel Drawbar Swell');
      expect(await cut()).toEqual([]);
      await page.press('Sounds');
      expect(await cut()).toEqual([]);
    }, 60_000);

    it('make one step of a tempo that was tapped, and take the word back', async () => {
      await open(PHONE, 'shortcuts');
      await page.evaluate(`document.querySelector('.ctrl-pad-tap').scrollIntoView({ block: 'center' })`);
      const was = await page.evaluate<number>('studio.view.project.tempo');
      const taps = [await page.evaluate<string>(`document.querySelector('.ctrl-pad-tap').innerText`)];
      for (let i = 0; i < 5; i++) {
        await page.tap('.ctrl-pad-tap');
        await wait(280);
      }
      expect(await page.evaluate('studio.view.project.tempo')).not.toBe(was);
      taps.push(await page.evaluate<string>(`document.querySelector('.ctrl-pad-tap').innerText`));
      await wait(2400);
      taps.push(await page.evaluate<string>(`document.querySelector('.ctrl-pad-tap').innerText`));
      expect(taps.map((words) => words.replace(/[\d\s]+/g, ' ').trim())).toEqual(['Tap tempo', 'Tap again', 'Tap tempo']);
      await undo();
      expect(await page.evaluate('studio.view.project.tempo')).toBe(was);
    }, 60_000);

    it.each(PHONES)('stay where they are on %s when the next sound has a longer name', async (_, size) => {
      await open(size, 'shortcuts');
      const use = async (name: string) => {
        await page.evaluate(`studio.dispatch({ type: 'setPreset', track: armed().id, preset: studio.catalog.patches.find((patch) => patch.name === '${name}').id })`);
        await page.rest();
        expect(await page.text('.ctrl-sound-name')).toBe(name);
        return boxes(SHORTCUTS);
      };
      expect(await use('Silver Screen Strings')).toEqual(await use('Velvet Room'));
    }, 60_000);

    it('have a pad for every track', async () => {
      await open(DESK, 'shortcuts');
      await page.evaluate(`for (let i = 0; i < 4; i++) studio.dispatch({ type: 'addTrack', preset: studio.catalog.patches[i].id })`);
      await page.rest();
      const lit = await page.evaluate(`all('.ctrl-recall-pad').map((pad) => [isFree(pad), pad.ariaPressed].join(' '))`);
      expect(lit).toEqual([...Array(7).fill('true false'), 'true true']);
    }, 60_000);

    it('ask the host for a track, who alone can add one', async () => {
      const host = await paired(PHONE);
      for (const { id } of [...host.project.tracks]) host.do({ type: 'deleteTrack', track: id });
      await page.until('studio.view.project.tracks.length === 0', 5000);
      await page.rest();
      expect(await page.text('main')).toContain('Ask Mira to add a track.');
      expect(await page.evaluate(`Boolean(button('Add a track'))`)).toBe(false);
      await go('shortcuts');
      expect(await page.text('main')).toContain('Ask Mira to add a track.');
    }, 60_000);

    it('record as it was chosen, and light the pad that waits', async () => {
      await open(DESK, 'shortcuts');
      const state = (is: string) => page.until(`studio.status.state === '${is}'`, 8000);
      await page.evaluate(`import('/src/ui/frame/state.ts').then((state) => state.recordMode.set('firstNote'))`);
      await page.tap('.ctrl-pad-record');
      await state('waiting');
      await page.evaluate(`studio.dispatch({ type: 'playStop' })`);
      await state('stopped');
      // The pad says "Waiting" until it is drawn again.
      await page.until(`button('Start when I play')`);
      await page.press('Start when I play');
      await state('waiting');
      await page.rest();
      const pad = `button('Start when I play') ?? all('.ctrl-pad').find((e) => /Waiting|Start when/.test(e.innerText))`;
      expect(await page.evaluate(`(${pad}).ariaPressed`)).toBe('true');
      expect(await page.evaluate(`getComputedStyle(${pad}).color`)).toBe('rgb(255, 75, 64)');
      expect(await page.evaluate(`(${pad}).innerText.trim()`)).toBe('Waiting');
    }, 60_000);

    it('have Capture only when there is something to keep, and say that it was kept', async () => {
      await open(DESK, 'shortcuts');
      const capture = `all('.ctrl-pad').find((e) => /Capture/.test(e.innerText))`;
      expect(await page.evaluate(`${capture}.ariaDisabled`)).toBe('true');
      await page.evaluate(`(async () => {
        for (const pitch of [60, 64, 67]) {
          studio.touchOn(900, pitch, 90);
          await new Promise((done) => setTimeout(done, 120));
          studio.touchOff(900);
        }
      })()`);
      await page.until(`!${capture}.ariaDisabled`, 8000);
      await page.evaluate(`${capture}.setAttribute('data-capture', '')`);
      await page.tap('[data-capture]');
      await page.until(`document.querySelector('[data-capture]').innerText.trim() === 'Captured'`, 4000);
      expect(await page.evaluate(`studio.view.undoLabel`)).toBe('Capture');
      await page.until(`document.querySelector('[data-capture]').innerText.trim() === 'Capture'`, 6000);
    }, 60_000);

    it('say so on a paired device too, to which the computer of the host does not say it', async () => {
      const host = await paired(PHONE);
      await go('shortcuts');
      const word = `all('.ctrl-pad').find((e) => /^Capture/.test(e.innerText.trim())).innerText.trim()`;
      await page.evaluate(`all('.ctrl-pad').find((e) => /^Capture/.test(e.innerText.trim())).setAttribute('data-capture', '')`);
      host.refuse = ({ type }) => (type === 'capture' ? 'Nothing to capture yet. Play something first.' : null);
      await page.tap('[data-capture]');
      await page.until(`document.body.innerText.includes('Nothing to capture yet.')`, 4000);
      expect(await page.evaluate(word)).toBe('Capture');

      host.refuse = null;
      const played = [60, 64, 67].flatMap((key, i): EngineEvent[] => {
        const at = (secs: number, ev: PerfEvent): EngineEvent => ({ type: 'performed', time: i + secs, tick: 0, recording: false, ev });
        return [at(0, { type: 'on', note: 900 + i, key, vel: 90, string: 0 }), at(0.5, { type: 'off', note: 900 + i })];
      });
      host.session.events(new TextEncoder().encode(JSON.stringify(played)));
      await page.tap('[data-capture]');
      await page.until(`${word} === 'Captured'`, 4000);
      await page.until(`${word} === 'Capture'`, 6000);
    }, 60_000);

    it('say on the pad what Undo takes back', async () => {
      await open(PHONE, 'shortcuts');
      await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 101 })`);
      await page.evaluate(`studio.dispatch({ type: 'endGesture' })`);
      await page.rest();
      expect(await page.evaluate(`all('.ctrl-pad').find((e) => /^Undo/.test(e.innerText)).innerText.replace(/\\s+/g, ' ')`)).toBe('Undo Change tempo');
      expect(await page.evaluate(`all('.ctrl-pad span').filter((e) => /[a-z]/.test(e.innerText) && isCut(e)).map((e) => e.innerText)`)).toEqual([]);
    }, 60_000);
  });

  describe('the tuner', () => {
    const isTuning = () => page.evaluate(`[studio.view.tuner, Boolean(document.querySelector('.ctrl-tuning .tuner')), Boolean(document.querySelector('.controller'))]`);

    it.each<[string, Size]>([['a phone', PHONE], ['a phone on its side', LANDSCAPE], ['a tablet', TABLET], ['a desk', DESK]])(
      'takes the place of the pads on %s, and every page leads back to them',
      async (_, size) => {
        await open(size, 'shortcuts');
        await page.tap(`.ctrl-pad:has([data-icon=tuningFork]), .ctrl-utilities .ctrl-row:last-child .ctrl-pad:first-child`);
        await page.until('document.querySelector(".ctrl-tuning .tuner")', 15_000);
        expect(await isTuning()).toEqual([true, true, true]);
        await go('pedals');
        await page.until(`document.querySelector('${PADS}')`, 5000);
        expect(await isTuning()).toEqual([false, false, true]);
      },
      60_000,
    );

    it('goes with the controller, so that the way out leads to the song', async () => {
      await open(PHONE, 'shortcuts');
      await page.evaluate('studio.openTuner()');
      await page.until('document.querySelector(".ctrl-tuning .tuner")', 15_000);
      await page.tap('.ctrl-exit');
      await page.until('!document.querySelector(".controller")', 5000);
      expect(await page.evaluate('studio.view.tuner')).toBe(false);
    }, 60_000);

    it('comes and goes with its key, and the controller stays', async () => {
      await open(DESK);
      await page.key('t');
      await page.until('document.querySelector(".ctrl-tuning .tuner")', 15_000);
      expect(await isTuning()).toEqual([true, true, true]);
      await page.key('t');
      await page.until(`document.querySelector('${PADS}')`, 5000);
      expect(await isTuning()).toEqual([false, false, true]);
    }, 60_000);
  });

  describe('the XY pad', () => {
    const choosePair = (words: string) => page.press(words);
    const at = (x: number, y: number) => page.evaluate<[number, number]>(`(() => {
      const { left, top, right, bottom } = boxOf(document.querySelector('.ctrl-xy-pad'));
      return [left + (right - left) * ${x}, bottom - (bottom - top) * ${y}];
    })()`);
    const tapAt = async (x: number, y: number) => page.click(...(await at(x, y)));

    it.each(SIZES)('has everything within the window on %s, large enough for a finger', async (name, size) => {
      await open(size, 'xy');
      const { outside, small, height } = await page.evaluate<{ outside: string[]; small: string[]; height: number }>(`(() => {
        const tools = all('.ctrl-deck button, .ctrl-deck select, .ctrl-body button, .ctrl-body select').filter((e, i, all) => all.indexOf(e) === i);
        const pad = boxOf(document.querySelector('.ctrl-xy-pad'));
        return {
          outside: tools.filter((e) => boxOf(e).right > innerWidth || boxOf(e).left < 0).map((e) => e.innerText),
          small: tools.filter((e) => boxOf(e).bottom - boxOf(e).top < 48).map((e) => e.ariaLabel ?? e.innerText),
          height: pad.bottom - pad.top,
        };
      })()`);
      expect([outside, small]).toEqual([[], []]);
      if (name === 'a phone on its side') expect(height).toBeGreaterThanOrEqual(250);
    }, 60_000);

    /** The buttons beside the axes whose words run out of the part that they stand in. */
    const cutDeeds = () => page.evaluate<string[]>(`all('.ctrl-axis button').filter((e) => wordOf(e).right > boxOf(document.querySelector('.ctrl-xy-tools')).right).map((e) => e.innerText)`);

    it.each(PHONES)('says when the pedal behind an axis is off, and switches it on, on %s', async (_, size) => {
      await open(size, 'xy');
      await setSound((sound) => {
        sound.motion = 'chorus';
        sound.macros[2] = 0.5;
        sound.bypass.space = true;
      });
      await choosePair('Motion × Space');
      expect(await page.text('.ctrl-xy-pad')).toContain('Space is off');
      expect(await cutDeeds()).toEqual([]);
      await page.press('Space is off. Switch it on');
      expect(await sound('bypass.space')).toBe(false);
      expect(await page.text('.ctrl-xy-pad')).not.toContain('is off');
      expect(await page.evaluate(`Boolean(button('Space is off. Switch it on'))`)).toBe(false);
    }, 60_000);

    it.each(PHONES)('offers something for an empty place behind an axis, on %s', async (_, size) => {
      await open(size, 'xy');
      await setSound((sound) => { sound.motion = 'none'; });
      await choosePair('Motion × Space');
      expect(await cutDeeds()).toEqual([]);
      await page.press('Motion is empty. Add motion');
      await page.until('document.querySelector("[role=dialog]")', 3000);
      expect(await page.text('[role=dialog] h2')).toBe('Add motion');
    }, 60_000);

    it('swaps the axes when both would have the same knob', async () => {
      await open(DESK, 'xy');
      await page.evaluate(`(() => {
        const [x] = all('.ctrl-body select');
        x.value = all('.ctrl-body select')[1].value;
        x.dispatchEvent(new Event('change', { bubbles: true }));
      })()`);
      await page.rest();
      expect(await page.evaluate(`all('.ctrl-body select').map((e) => e.selectedOptions[0].innerText)`)).toEqual(['Tone', 'Drive']);
    }, 60_000);

    it('shows where the sound itself stands, and a tap there goes back to it', async () => {
      await open(PHONE, 'xy');
      const usual = await sound<number[]>('macros');
      await tapAt(0.9, 0.9);
      expect((await sound<number[]>('macros'))[1]).toBeCloseTo(0.9, 1);
      const ring = await page.evaluate<Box>(`boxOf(document.querySelector('.ctrl-xy-neutral'))`);
      await page.click((ring.left + ring.right) / 2 + 9, (ring.top + ring.bottom) / 2 - 9);
      expect((await sound<number[]>('macros')).slice(0, 2)).toEqual(usual.slice(0, 2));
    }, 60_000);

    it('makes one step of an arrow key that is held, and says which keys it knows', async () => {
      await open(DESK, 'xy');
      const usual = await sound<number[]>('macros');
      await tab();
      await page.evaluate(`document.querySelector('.ctrl-xy-pad').focus()`);
      await press('ArrowRight', 39, 6);
      const moved = (await sound<number[]>('macros'))[1]!;
      expect(moved).toBeGreaterThan(usual[1]! + 0.2);
      await undo();
      expect((await sound<number[]>('macros'))[1]).toBeCloseTo(usual[1]!, 5);
      const keys = await page.evaluate<string>(`document.getElementById(document.querySelector('.ctrl-xy-pad').getAttribute('aria-describedby') ?? '')?.textContent ?? ''`);
      expect(keys).toMatch(/arrow keys/i);
      expect(keys).toMatch(/Home/);
    }, 60_000);

    it('makes one step of arrow keys that follow each other, and another after a rest', async () => {
      await open(DESK, 'xy');
      const at = async () => (await sound<number[]>('macros')).slice(0, 2);
      await tab();
      await page.evaluate(`document.querySelector('.ctrl-xy-pad').focus()`);
      /** As quickly as a hand does it, also while the computer has other things to do. */
      const walk = (...keys: string[]) =>
        page.evaluate(`(async () => {
          for (const key of ${JSON.stringify(keys)}) {
            for (const type of ['keydown', 'keyup']) document.activeElement.dispatchEvent(new KeyboardEvent(type, { key, bubbles: true, cancelable: true }));
            await new Promise(requestAnimationFrame);
          }
        })()`).then(() => wait(100));
      const before = await at();
      await walk('ArrowRight', 'ArrowDown', 'ArrowRight', 'ArrowDown');
      const between = await at();
      expect(between).not.toEqual(before);
      await wait(1200);
      await walk('ArrowDown', 'ArrowDown');
      expect(await at()).not.toEqual(between);
      await undo();
      expect(await at()).toEqual(between);
      await undo();
      expect(await at()).toEqual(before);
    }, 60_000);

    it('leaves the focus with an axis, whatever its button has just done', async () => {
      await open(DESK, 'xy');
      await tapAt(0.9, 0.9);
      const enter = async (words: string, after = async () => {}) => {
        await tab();
        await page.evaluate(`button('${words}').focus()`);
        await page.key('Enter');
        await after();
        await wait(300);
        return page.evaluate<string>(`document.activeElement.closest('.ctrl-axis')?.querySelector('label span').innerText ?? document.activeElement.tagName`);
      };
      expect(await enter('Reset Tone')).toBe('Vertical');
      expect((await sound<number[]>('macros'))[0]).toBeCloseTo(0.65, 2);
      await setSound((sound) => {
        sound.motion = 'none';
        sound.bypass.space = true;
      });
      await choosePair('Motion × Space');
      expect(await enter('Space is off. Switch it on')).toBe('Vertical');
      const chooseTheFirst = async () => {
        await tab();
        await tab();
        await page.key('Enter');
      };
      expect(await enter('Motion is empty. Add motion', chooseTheFirst)).toBe('Horizontal');
      expect(await sound('motion')).toBe('tremolo');
    }, 60_000);

    it('is as one left it, and so is the page', async () => {
      await open(PHONE, 'xy');
      await choosePair('Echo × Space');
      await page.press('Spring');
      expect(await page.text('.ctrl-letting-go')).toContain("It goes back to the sound's own values.");
      await page.tap('.ctrl-exit');
      await show();
      expect(await page.evaluate(`all('.ctrl-tabs [aria-checked=true], .ctrl-body [aria-checked=true], .ctrl-body [aria-pressed=true]').map((e) => e.innerText.trim())`))
        .toEqual([expect.stringMatching(/^XY pad$/i), 'Echo × Space', 'Spring']);
    }, 60_000);
  });

  it.each(ZOOMED)('has nothing on top of anything else at %s, and everything within reach', async (_, size) => {
    await paired(size);
    const { over, wide } = await page.evaluate<{ over: string[]; wide: number }>(`(() => {
      const things = all('.ctrl-conn, .ctrl-track-now, .ctrl-track-btn, .ctrl-bar-beat, .ctrl-tempo, .leave-button, .ctrl-tabs button');
      const over = things.flatMap((a, i) => things.slice(i + 1).filter((b) => gap(a, b) < -0.5).map((b) => a.innerText + ' and ' + b.innerText));
      return { over, wide: Math.max(...things.map((e) => boxOf(e).right)) - innerWidth };
    })()`);
    expect(over).toEqual([]);
    expect(wide).toBeLessThanOrEqual(0.5);
    for (const tab of ['pedals', 'shortcuts', 'xy'] as const) {
      await page.evaluate(`document.querySelector('.ctrl-tabs [data-value=${tab}]').scrollIntoView({ block: 'center' })`);
      await go(tab);
      const hidden = await page.evaluate(`all('main button, main select').filter((e) => !e.disabled).filter((e) => {
        e.scrollIntoView({ block: 'center' });
        return !isFree(e);
      }).map((e) => e.ariaLabel ?? e.innerText)`);
      expect(hidden).toEqual([]);
    }
  }, 60_000);
});
