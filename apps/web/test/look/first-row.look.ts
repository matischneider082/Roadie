/**
 * The first line of the frame, in a real browser: it says what each thing is for, why something is grey, and what the
 * last key did.
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import type { JamPlayer } from '../../src/core/jam/messages';
import { PretendHost } from '../jam-host';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const WINDOWS: [string, Size][] = [
  ['the smallest tablet', [800, 1180]],
  ['a tablet', [820, 1180]],
  ['a tablet on its side', [1024, 768]],
  ['the smallest window', [1180, 720]],
  ['a small laptop', [1366, 768]],
  ['a laptop', [1400, 860]],
  ['a desk', [1536, 864]],
  ['a wide desk', [1920, 1080]],
];
const PHONES: [string, Size][] = [['upright', [390, 844]], ['small', [320, 640]], ['on its side', [844, 390]]];
const DESK: Size = [1536, 864];
const LONG = 'The long way home from the harbour, second try';

/** In the page. */
const HELP = `
  window.isSeen = (e) => Boolean(e) && e.getClientRects().length > 0 && getComputedStyle(e).visibility === 'visible';
  // The words as they are written, not the room around them.
  window.wordsOf = (e) => {
    const range = document.createRange();
    range.selectNodeContents(e);
    return range.getBoundingClientRect();
  };
  window.isCut = (e) => e.scrollWidth > e.clientWidth + 1;
  // How much room is left below the foot of a g. Words that hide what runs over lose it when their line is too low.
  window.roomBelow = (e) => {
    const probe = document.createElement('i');
    probe.style.cssText = 'display: inline-block; width: 0; height: 0';
    e.prepend(probe);
    const baseline = probe.getBoundingClientRect().bottom;
    probe.remove();
    const pen = document.createElement('canvas').getContext('2d');
    pen.font = getComputedStyle(e).font;
    return e.getBoundingClientRect().bottom - baseline - pen.measureText('g').actualBoundingBoxDescent;
  };
  window.inkOf = (token) => {
    const probe = document.createElement('i');
    probe.style.color = 'var(--' + token + ')';
    document.body.append(probe);
    const { color } = getComputedStyle(probe);
    probe.remove();
    return color;
  };
  // What is only for the ear.
  window.told = () => [...document.querySelectorAll('.top-bar [role=status]')].map((e) => e.textContent).filter(Boolean).join(' ');
  window.heard = () => told().trim();
  window.app = (state) => {
    Object.defineProperty(studio, 'live', { value: { state, connect() {}, disconnect() {} }, configurable: true });
    // Any change makes the page look again.
    studio.dispatch({ type: 'setTempo', bpm: studio.view.project.tempo === 90 ? 91 : 90 });
  };
`;

describe.skipIf(!browserPath)('the first line', { timeout: 60_000 }, () => {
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

  const read = <T,>(expression: string) => page.evaluate<T>(expression);
  const focused = () => read<string>(`document.activeElement.ariaLabel ?? document.activeElement.className ?? ''`);
  const home = async (size: Size = DESK, query = '') => {
    page = await look.home({ size, query });
    await page.evaluate(HELP);
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    await page.evaluate('document.fonts.ready.then(() => {})');
    await page.rest();
  };
  const guest = async (size: Size = DESK, me: Partial<JamPlayer> = {}): Promise<PretendHost> => {
    const host = new PretendHost();
    host.me = { ...host.me, ...me };
    page = await look.guest({ size, host });
    await page.evaluate(HELP);
    await page.rest();
    return host;
  };
  const rename = async (name: string) => {
    await page.evaluate(`studio.dispatch({ type: 'renameProject', name: ${JSON.stringify(name)} }); studio.dispatch({ type: 'endGesture' })`);
    await page.rest();
  };

  describe('shows that something opens behind the name of the song', () => {
    it.each(WINDOWS)('in the window of %s, whatever the song is called', async (_, size) => {
      await home(size);
      for (const name of ['Rain', LONG]) {
        await rename(name);
        const at = await read<{ gap: number; inside: number; isCut: boolean; size: number }>(`(() => {
          const button = document.querySelector('.song-button');
          const sign = button.querySelector('.caret .icon').getBoundingClientRect();
          const name = button.querySelector('b');
          const words = wordsOf(name);
          return {
            gap: sign.left - Math.min(words.right, name.getBoundingClientRect().right),
            inside: button.getBoundingClientRect().right - sign.right,
            isCut: isCut(name), size: sign.width,
          };
        })()`);
        expect(at.gap, name).toBeGreaterThanOrEqual(2);
        expect(at.gap, name).toBeLessThanOrEqual(9);
        expect(at.inside, name).toBeGreaterThanOrEqual(0);
        expect(at.size, name).toBeGreaterThanOrEqual(14);
        expect(at.isCut, name).toBe(name === LONG);
        // Whoever cannot see the end of it can ask for it.
        expect(await read(`document.querySelector('.song-button').title`), name).toContain(name);
      }
      expect(await page.text('.song-button small')).toBe('In this browser');
      expect(await read('isCut(document.querySelector(".song-button small"))')).toBe(false);
      // Nor does the rest of the line give way to a long name.
      expect(await read('((e) => e.scrollWidth - e.clientWidth)(document.querySelector(".top-bar"))')).toBeLessThanOrEqual(0);
    });
  });

  describe('gives a long name the room that the line has left on a tablet, late in a long song too', () => {
    it.each<Size>([[810, 1080], [820, 1180], [912, 1368], [1024, 768]])('%i × %i', async (...size) => {
      await home(size);
      await rename(LONG);
      const BEAT = 960;
      await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 128 }); studio.dispatch({ type: 'seek', tick: ${(127 * 4 + 3) * BEAT} })`);
      await page.until(`document.querySelector('.position').innerText.trim() === '128.4'`, 5000);
      const { free, over } = await read<{ free: number; over: number }>(`(() => {
        const bar = document.querySelector('.top-bar');
        const at = (place) => document.querySelector(place).getBoundingClientRect();
        return { free: at('.toggles').left - at('.tempo-button').right, over: bar.scrollWidth - bar.clientWidth };
      })()`);
      expect(over).toBeLessThanOrEqual(0);
      expect(free).toBeLessThanOrEqual(40);
    });
  });

  describe('leaves Play and Record, which are hit without looking, a place of their own', () => {
    it.each<[string, Size]>([
      ['the smallest upright one', [800, 1180]], ['an upright one', [820, 1180]], ['the widest without the volume', [899, 1200]],
      ['the narrowest with it', [900, 1200]], ['a low window', [800, 600]], ['the lowest', [959, 560]], ['a wider one', [960, 600]],
      ['one on its side', [1024, 768]], ['the widest', [1179, 800]], ['a large one on its side', [1180, 820]], ['the largest', [1376, 1032]], ['a desk', DESK],
    ])('on a tablet: %s', async (_, size) => {
      await home(size);
      const at = await read<{ back: DOMRect; play: DOMRect; record: DOMRect; word: number; line: number; number: number; bar: number; over: number }>(`(() => {
        const box = (place) => document.querySelector(place).getBoundingClientRect().toJSON();
        const number = document.querySelector('.position');
        const bar = document.querySelector('.top-bar');
        return {
          back: box('.transport-button'), play: box('.play-button'), record: box('.record-button'), number: wordsOf(number).left,
          word: wordsOf(document.querySelector('.capture-button')).right,
          line: number.getBoundingClientRect().left + parseFloat(getComputedStyle(number, '::before').left),
          bar: bar.clientHeight, over: bar.scrollWidth - bar.clientWidth,
        };
      })()`);
      for (const [name, { width, height }] of [['Play', at.play], ['Record', at.record]] as const) {
        expect(width, name).toBe(64);
        // As high as the line, where that is lower.
        expect(height, name).toBe(Math.min(64, at.bar));
      }
      if (size[1] >= 900) expect(at.play.height).toBe(64);
      expect(at.play.left - at.back.right).toBeGreaterThanOrEqual(8);
      expect(at.record.left - at.play.right).toBeGreaterThanOrEqual(8);
      // Nor do "Capture", the line after it and the number of the bar run into each other.
      expect(at.line - at.word).toBeGreaterThanOrEqual(11.5);
      expect(at.number - at.line).toBeGreaterThanOrEqual(size[0] < 1180 ? 11.5 : 5.5);
      expect(at.over).toBeLessThanOrEqual(0);
    });
    it.each(WINDOWS)('and the number of a bar late in a long song its distance from the tempo, in the window of %s', async (_, size) => {
      await home(size);
      await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 128 }); studio.dispatch({ type: 'seek', tick: ${(127 * 4 + 3) * 960} })`);
      await page.until(`document.querySelector('.position').innerText.trim() === '128.4'`, 5000);
      expect(await read(`wordsOf(document.querySelector('.tempo-button')).left - wordsOf(document.querySelector('.position')).right`)).toBeGreaterThanOrEqual(8);
    });

    it('for which the volume makes way on an upright tablet. It is in Mix as well', async () => {
      await home([899, 1200]);
      const volume = () => read<string[]>(`[...document.querySelectorAll('[role=slider]')].filter(isSeen).map((e) => e.ariaLabel).filter((name) => /^Main/.test(name))`);
      expect(await volume()).toEqual([]);
      await page.press('Mix');
      await page.until('document.querySelector(".mixer, .mix")', 8000);
      expect(await volume()).toHaveLength(1);
      await page.size(900, 1200);
      await page.tap('.second-row [data-value=play]');
      await page.until('document.querySelector(".play")', 8000);
      expect(await volume()).toEqual(['Main volume']);
    });
    it('and guests, who have neither Capture nor the choice beside Record, keep the volume at every width', async () => {
      await guest([800, 1180]);
      expect(await read(`isSeen(document.querySelector('.master [role=slider]'))`)).toBe(true);
    });
  });

  it('writes the name of the song and the words below it whole, down to the foot of a g', async () => {
    await home();
    const feet = () => read<number[]>(`[...document.querySelectorAll('.song :is(b, small)')].map((e) => Math.round(roomBelow(e) * 10) / 10)`);
    for (const [name, size] of [...WINDOWS, ...PHONES]) {
      await page.size(...size);
      await page.rest();
      const room = await feet();
      expect(room.length, name).toBeGreaterThan(0);
      expect(Math.min(...room), `${name}: ${room.join(', ')}`).toBeGreaterThanOrEqual(0);
    }
  });

  describe('says in plain words what an AI app may do with the song', () => {
    const place = '.song small';
    const look = () => read<{ text: string; isLit: boolean; hasSign: boolean; color: string; isCut: boolean }>(`(() => {
      const e = document.querySelector('${place}');
      return {
        text: e.innerText.trim(), isLit: Boolean(e.querySelector('.lamp[data-lit]')), hasSign: Boolean(e.querySelector('.icon')),
        color: getComputedStyle(e).color, isCut: isCut(e),
      };
    })()`);
    const inWords = () => read<string>(`document.querySelector('.song').getAttribute('aria-description') ?? ''`);

    it.each([...WINDOWS, ...PHONES])('in the window of %s, with a lamp while it is there and a sign when it is not', async (_, size) => {
      const words = size[0] < 1400 ? 'AI can edit' : 'AI app can edit';
      await home(size);
      const calm = await read<string>(`inkOf('quiet')`);
      await page.evaluate(`app({ status: 'live', project: 'web-0123456789abcdef01a7c3e5' })`);
      await page.until(`document.querySelector('${place}')`, 5000);
      expect(await look()).toEqual({ text: words, isLit: true, hasSign: false, color: await read(`inkOf('ivory')`), isCut: false });
      expect(await inWords()).toBe('An AI app can read and change this song. Tab code: a7c3e5.');

      await page.evaluate(`app({ status: 'lost' })`);
      await page.rest();
      expect(await look()).toEqual({ text: 'AI app lost', isLit: false, hasSign: true, color: await read(`inkOf('ivory')`), isCut: false });
      expect(await inWords()).toBe('Your AI app has lost this song. Open the songs to connect it again.');
      // Nobody has to look there to hear of it.
      expect(await read('heard()')).toContain('Your AI app has lost this song.');
      expect(await read(`document.querySelector('.top-bar').innerText`)).not.toMatch(/MCP/);
      expect(calm).not.toBe(await read(`inkOf('ivory')`));
    });
  });

  describe('tells what each thing does', () => {
    it('and names Play and Record by what they do now, nothing else', async () => {
      await home();
      const [play, record] = ['.play-button', '.record-button'];
      const said = (what: string) => read<unknown[]>(`((e) => [e.ariaLabel, e.ariaPressed, e.ariaHasPopup])(document.querySelector('${what}'))`);
      expect(await said(play)).toEqual(['Play', null, null]);
      expect(await said(record)).toEqual(['Record', null, null]);
      await page.tap(play);
      await page.until(`document.querySelector('${play}').ariaLabel === 'Stop'`);
      // "Stop, pressed" would be a song that has stopped.
      expect(await said(play)).toEqual(['Stop', null, null]);
      await page.tap(play);
      // What has a menu is the arrow beside it.
      expect(await read(`document.querySelector('.record-start').ariaHasPopup`)).toBe('menu');
    });

    it.each([['at a desk', DESK], ['on a phone', [390, 844] as Size]])('and Record is hollow before a take and filled during it, %s', async (_, size) => {
      await home(size);
      const face = `getComputedStyle(document.querySelector('.record-button'), '::before').backgroundColor`;
      const red = await read<string>(`inkOf('record')`);
      expect(await read(face)).not.toBe(red);
      await page.tap('.record-button');
      await page.until(`studio.status.state === 'countIn'`);
      await page.rest();
      expect(await read(face)).not.toBe(red);
      await page.until(`studio.status.state === 'recording'`, 10_000);
      await page.until(`${face} === '${red}'`, 3000);
      await page.tap('.record-button');
      await page.until(`studio.status.state === 'stopped'`);
    });

    it('and says why there is nothing to capture', async () => {
      await home();
      const capture = '.capture-button';
      expect(await read(`((e) => [e.disabled, e.ariaDisabled, e.title])(document.querySelector('${capture}'))`))
        .toEqual([false, 'true', 'Play something first, then keep it']);
      expect(await read(`getComputedStyle(document.querySelector('${capture}')).color`)).toBe(await read(`inkOf('engraved')`));
      await page.tap(capture);
      await page.until('document.querySelector(".notice")', 5000);
      expect(await page.text('.notice')).toBe('Nothing to capture yet. Play something first.');
      // Something was played.
      await page.evaluate(`studio.touchOn(1, 60, 90); new Promise((done) => setTimeout(done, 200)).then(() => studio.touchOff(1))`);
      await page.until(`document.querySelector('${capture}').ariaDisabled !== 'true'`, 5000);
      expect(await read(`document.querySelector('${capture}').title`)).toBe('Keep what you just played, even if you were not recording');
    });

    it.each(WINDOWS.filter(([, [width]]) => width >= 1180))('and the volume is called Main, as in the mixer, in the window of %s', async (_, size) => {
      await home(size);
      const { name, isSeen, gap, width } = await read<{ name: string; isSeen: boolean; gap: number; width: number }>(`(() => {
        const slider = document.querySelector('.master [role=slider]');
        const word = document.querySelector('.master-name');
        return {
          name: slider.ariaLabel, isSeen: isSeen(word) && !isCut(word) && word.innerText.trim() === 'Main',
          gap: slider.getBoundingClientRect().left - wordsOf(word).right, width: slider.getBoundingClientRect().width,
        };
      })()`);
      expect(name).toBe('Main volume');
      expect(isSeen).toBe(true);
      expect(gap).toBeGreaterThanOrEqual(4);
      // Still long enough to be set with a finger.
      expect(width).toBeGreaterThanOrEqual(112);
    });
  });

  describe('says that the song is too loud', () => {
    const WHY = 'The loudest moments are held back. Turn Main down, or some of the tracks.';
    /** As if the engine had measured it. Nothing louder than 0.966 ever leaves it. */
    const level = (peak: number) => page.evaluate(`Object.defineProperty(studio.status, 'masterPeak', { get: () => [${peak}, ${peak}], configurable: true })`);
    const drawn = () => read<{ fader: DOMRect; lines: boolean[]; why: string }>(`(() => {
      const main = document.querySelector('.top-bar .master');
      const fader = main.querySelector('.fader').getBoundingClientRect().toJSON();
      return { fader, lines: [...main.querySelectorAll('.master-meter')].map(isSeen), why: main.title };
    })()`);
    // On an upright tablet only guests have it here. Everybody else finds it in Mix.
    const places = WINDOWS.map(([name, size]): [string, Size, boolean] => [size[0] < 900 ? `${name}, for a guest` : name, size, size[0] < 900]);

    it.each(places)('in the place of the two lines that show how loud it is, in the window of %s', async (_, size, isGuest) => {
      await (isGuest ? guest(size) : home(size));
      const before = await drawn();
      expect(before.lines).toEqual([true, true]);
      await level(0.95);
      await page.rest();
      expect(await page.has('.master-loud')).toBe(false);
      await level(0.966);
      await page.until('isSeen(document.querySelector(".top-bar .master-loud"))');
      expect(await drawn()).toEqual({ fader: before.fader, lines: [false, false], why: WHY });
      const words = await read<{ said: string; ink: string; ivory: string; size: number; out: string[] }>(`(() => {
        const said = document.querySelector('.top-bar .master-loud');
        const [at, main, handle] = [wordsOf(said), ...['', ' .fader-handle'].map((part) => document.querySelector('.top-bar .master' + part).getBoundingClientRect())];
        const out = [];
        if (at.left < main.left || at.right > main.right || at.top < main.top) out.push('beyond the volume');
        if (at.bottom > handle.top) out.push('on the handle');
        return { said: said.innerText, ink: getComputedStyle(said).color, ivory: inkOf('ivory'), size: parseFloat(getComputedStyle(said).fontSize), out };
      })()`);
      expect(words).toMatchObject({ said: 'Too loud', ink: words.ivory, out: [] });
      expect(words.size).toBeGreaterThanOrEqual(15);
    });

    it('for three seconds after the last of it, and once for the ear', async () => {
      await home();
      await page.evaluate(`{
        window.heardOf = [];
        const all = () => [...document.querySelectorAll('[aria-live]')].map((e) => e.textContent).join(' ').trim();
        let last = all();
        new MutationObserver(() => { const now = all(); if (now !== last && now) heardOf.push(now); last = now; }).observe(document.body, { childList: true, characterData: true, subtree: true });
      }`);
      const before = await drawn();
      for (const _ of ['at first', 'and again']) {
        await level(0.966);
        await page.until('document.querySelector(".master-loud")');
        await level(0.4);
        const since = Date.now();
        await page.until('!document.querySelector(".master-loud")', 8000);
        expect(Date.now() - since).toBeGreaterThan(2500);
        expect(await drawn()).toEqual(before);
      }
      expect(await read('heardOf')).toEqual([`Too loud. ${WHY}`]);
    });
  });

  describe('takes back', () => {
    const undo = '.toggles [aria-label=Undo]', redo = '.toggles [aria-label=Redo]';
    it('and keeps the focus where it is, also when there is nothing left', async () => {
      await home();
      await rename('Rain');
      expect(await read(`document.querySelector('${undo}').title`)).toBe('Undo: Rename song');
      await page.evaluate(`document.querySelector('${undo}').focus()`);
      for (let i = 0; i < 5; i++) {
        await page.evaluate(`document.activeElement.click()`);
        await page.rest();
        expect(await focused(), `${i}`).toBe('Undo');
      }
      expect(await read(`((e) => [e.ariaDisabled, e.disabled, e.title])(document.querySelector('${undo}'))`)).toEqual(['true', false, 'Nothing to undo']);
      expect(await read(`getComputedStyle(document.querySelector('${undo}')).color`)).toBe(await read(`inkOf('engraved')`));
      await page.evaluate(`document.querySelector('${redo}').focus()`);
      for (let i = 0; i < 5; i++) await page.evaluate(`document.activeElement.click()`);
      await page.rest();
      expect(await focused()).toBe('Redo');
      expect(await read(`((e) => [e.ariaDisabled, e.title])(document.querySelector('${redo}'))`)).toEqual(['true', 'Nothing to redo']);
    });

    it.each([['at a desk', DESK], ['on a phone', [390, 844] as Size]])('and says what, %s', async (_, size) => {
      await home(size);
      await rename('Rain');
      await rename('Snow');
      expect(await read('heard()')).toBe('');
      const button = size === DESK ? undo : '.mobile-undo-button';
      await page.tap(button);
      expect(await read('heard()')).toBe('Undone: Rename song');
      // The same words once more would not be read again, so something in them has to change.
      const before = await read<string>('told()');
      await page.tap(button);
      expect(await read<string>('told()')).not.toBe(before);
      expect(await read('heard()')).toBe('Undone: Rename song');
      // The keys say it as well.
      await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Z', code: 'KeyZ', windowsVirtualKeyCode: 90, modifiers: 2 | 8 });
      await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Z', code: 'KeyZ', windowsVirtualKeyCode: 90, modifiers: 2 | 8 });
      await page.rest();
      expect(await read('studio.view.project.name')).toBe('Rain');
      expect(await read('heard()')).toBe('Redone: Rename song');
    });
  });

  describe('stops with Escape what is about to begin', () => {
    it.each([['the count', 'countIn'], ['the wait for the first note', 'waiting']])('%s', async (_, state) => {
      await home();
      if (state === 'waiting') await page.evaluate(`import('/src/ui/frame/state.ts').then(({ recordMode }) => recordMode.set('firstNote'))`);
      await page.tap('.record-button');
      await page.until(`studio.status.state === '${state}'`);
      await page.until('document.querySelector(".record-overlay")');
      await page.key('Escape');
      await page.until(`studio.status.state === 'stopped'`, 3000);
      expect(await read('studio.view.recording')).toBeFalsy();
      await page.evaluate(`import('/src/ui/frame/state.ts').then(({ recordMode }) => recordMode.set('countIn'))`);
    });
    it('but closes what lies over it first', async () => {
      await home();
      await page.evaluate(`import('/src/ui/frame/state.ts').then(({ recordMode }) => recordMode.set('firstNote'))`);
      await page.tap('.record-button');
      await page.until(`studio.status.state === 'waiting'`);
      await page.tap('.song-button');
      await page.until('document.querySelector(".sheet")');
      await page.key('Escape');
      expect([await page.has('.sheet'), await read('studio.status.state')]).toEqual([false, 'waiting']);
      await page.key('Escape');
      await page.until(`studio.status.state === 'stopped'`, 3000);
      await page.evaluate(`import('/src/ui/frame/state.ts').then(({ recordMode }) => recordMode.set('countIn'))`);
    });
  });

  describe('takes a tempo as it is typed', () => {
    const field = '.tempo-field';
    const type = async (text: string) => {
      await page.evaluate(`document.querySelector('${field}').select()`);
      await page.type(text);
    };
    const tempo = () => read<number>('studio.view.project.tempo');
    const value = () => read<string>(`document.querySelector('${field}').value`);
    const isSelected = () => read<boolean>(`((e) => document.activeElement === e && e.selectionStart === 0 && e.selectionEnd === e.value.length && e.value.length > 0)(document.querySelector('${field}'))`);
    const says = () => page.text('.tempo-hint');
    const open = async () => {
      await home();
      await page.tap('.tempo-button');
      await page.until(`document.querySelector('${field}')`);
      await page.tap(field);
    };

    it('and says from where to where it goes', async () => {
      await open();
      expect(await says()).toBe('30 to 300');
      expect(await read(`document.getElementById(document.querySelector('${field}').getAttribute('aria-describedby')).textContent`)).toBe('30 to 300');
      await type('120 bpm');
      await page.key('Enter');
      expect([await tempo(), await value(), await says()]).toEqual([120, '120', '30 to 300']);
      for (const [text, bpm] of [['999', 300], ['20', 30]] as const) {
        await type(text);
        await page.key('Enter');
        expect([await tempo(), await value(), await says()], text).toEqual([bpm, `${bpm}`, `${text} is too ${bpm === 30 ? 'slow' : 'fast'}. The tempo goes from 30 to 300.`]);
      }
      await type('92,5');
      await page.key('Enter');
      expect([await tempo(), await says()]).toEqual([92.5, '30 to 300']);
    });

    it('and leaves what is no tempo to be typed again', async () => {
      await open();
      const before = await tempo();
      for (const text of ['quick', '-4', ' ']) {
        await type(text);
        await page.key('Enter');
        expect([await tempo(), await value(), await says()], text).toEqual([before, text, 'Type a number from 30 to 300.']);
        expect(await isSelected(), text).toBe(true);
      }
      // Whoever goes on to something else finds the tempo that the song has.
      await page.tap('.tempo-editor [aria-label=Faster]');
      expect(await value()).toBe(`${before + 1}`);
    });

    it('and keeps the field, so that the next keys are no commands', async () => {
      await open();
      await type('100');
      await page.key('Enter');
      expect(await isSelected()).toBe(true);
      const now = () => read('[document.querySelector(".second-row [aria-checked=true]").dataset.value, studio.view.project.cycle.on]');
      const before = await now();
      await page.key('2');
      await page.key('c');
      expect(await now()).toEqual(before);
      expect([await value(), await tempo()]).toEqual(['2c', 100]);
      // Escape puts back what was typed, and only then closes the panel.
      await page.key('Escape');
      expect([await page.has('.tempo-editor'), await value(), await tempo()]).toEqual([true, '100', 100]);
      await page.key('Escape');
      expect([await page.has('.tempo-editor'), await tempo()]).toEqual([false, 100]);
    });

    it('and gives the screen back to those who type on it', async () => {
      await open();
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      await page.until(`matchMedia('(pointer: coarse)').matches`, 5000);
      await page.evaluate(`document.querySelector('${field}').focus()`);
      await type('100');
      await page.key('Enter');
      expect([await tempo(), await read(`document.activeElement === document.querySelector('${field}')`)]).toEqual([100, false]);
    });
  });

  describe('keeps the name of the song', () => {
    it('as it was when Escape says so, and the field after Enter', async () => {
      await home();
      await rename('Rain');
      await page.tap('.song-button');
      await page.until('document.querySelector(".song-name")');
      await page.tap('.song-name');
      await page.type('Rck st');
      await page.key('Escape');
      expect([await page.has('.sheet'), await read('document.querySelector(".song-name").value'), await read('studio.view.project.name')]).toEqual([true, 'Rain', 'Rain']);
      await page.type('Snow');
      await page.key('Enter');
      expect([await read('studio.view.project.name'), await read('document.activeElement.className')]).toEqual(['Snow', 'text-field song-name']);
      await page.key('Escape');
      expect([await page.has('.sheet'), await read('studio.view.project.name')]).toEqual([false, 'Snow']);
    });
  });

  describe('tells a guest', () => {
    it.each(WINDOWS)('who starts the song, and what it does now, in the window of %s', async (_, size) => {
      const host = await guest(size);
      const place = '.hosts-transport';
      expect(await page.text(place)).toBe('Mira starts the song');
      const isWhole = () => read<boolean>(`((e) => isSeen(e) && !isCut(e) && document.querySelector('.position').getBoundingClientRect().left - wordsOf(e).right >= 10 && document.querySelector('.top-bar').scrollWidth <= document.querySelector('.top-bar').clientWidth)(document.querySelector('${place}'))`);
      expect(await isWhole()).toBe(true);
      const now = async (state: 'playing' | 'recording' | 'countIn' | 'waiting' | 'stopped', words: string) => {
        host.say({ type: 'transport', transport: { ...host.transport, state, run: (run += 1), at: host.now() } });
        await page.until(`document.querySelector('${place}').innerText.trim() === ${JSON.stringify(words)}`, 5000);
        expect(await isWhole(), state).toBe(true);
      };
      let run = 10;
      await now('playing', 'The song is playing');
      await now('stopped', 'Mira starts the song');
      await now('countIn', 'Mira is counting in');
      await now('recording', 'Mira is recording');
      await now('waiting', 'Waiting for the first note');
      await now('stopped', 'Mira starts the song');
    });
    it('that the click is theirs alone, and the whole name of the song', async () => {
      const host = await guest();
      host.do({ type: 'renameProject', name: LONG });
      await page.until(`studio.view.project.name === ${JSON.stringify(LONG)}`);
      await page.rest();
      expect(await read(`document.querySelector('.hosts-song').title`)).toBe(LONG);
      expect(await read(`[...document.querySelectorAll('.toggles button')].find((e) => e.innerText.trim() === 'Click').title`)).toBe('Hear a click on every beat. Only you hear it.');
    });
    it.each([['a phone', [390, 844]], ['a phone on its side', [844, 390]]] as [string, [number, number]][])('nothing twice on %s, where it stands in large letters what the song does', async (_, size) => {
      await guest();
      await page.size(...size);
      await page.until('document.querySelector(".pocket .now-state")', 5000);
      expect(await page.text('.now-state')).toContain('Stopped');
      expect(await page.has('.hosts-transport')).toBe(false);
    });
    it('nothing about it who may start it too', async () => {
      const host = await guest(DESK, { rights: 'change' });
      host.say({ type: 'players', players: [host.host, host.me], settings: { rights: 'change', everyoneTransport: true, timing: 'auto' } });
      await page.until('document.querySelector(".play-button")', 5000);
      expect(await page.has('.hosts-transport')).toBe(false);
    });
  });
});
