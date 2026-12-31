/**
 * The second line of the frame, in a real browser: words without boxes, the way `docs/develop/look.md` asks for, that
 * all have room beside each other in every window that has this line.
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

/** In the page. */
const HELP = `
  window.row = () => document.querySelector('.second-row');
  window.isSeen = (e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility === 'visible';
  window.nameOf = (e) => (e.innerText.trim() || e.ariaLabel || e.className).replace(/\\s+/g, ' ');
  // The token as the browser writes it.
  window.inkOf = (token) => {
    const probe = document.createElement('i');
    probe.style.color = 'var(--' + token + ')';
    document.body.append(probe);
    const { color } = getComputedStyle(probe);
    probe.remove();
    return color;
  };
  // What has a ground, a frame or a shadow of its own. Lamps, drawings and rings are no boxes.
  window.boxed = () => [...row().querySelectorAll('button, div, p')].filter(isSeen).filter((e) => !e.closest('.popover')).filter((e) => {
    const { backgroundColor, backgroundImage, boxShadow, borderTopStyle, borderTopWidth } = getComputedStyle(e);
    return backgroundColor !== 'rgba(0, 0, 0, 0)' || backgroundImage !== 'none' || boxShadow !== 'none'
      || (borderTopStyle !== 'none' && parseFloat(borderTopWidth) > 0);
  }).map(nameOf);
  // Everything that can be touched, in the order in which it stands there.
  window.touched = () => [...row().querySelectorAll('button')].filter(isSeen).filter((e) => !e.closest('.popover'))
    .map((e) => ({ name: nameOf(e), box: e.getBoundingClientRect(), e })).sort((a, b) => a.box.left - b.box.left);
  // The words as they are written, not the room that a finger has around them.
  window.wordsOf = (e) => {
    const range = document.createRange();
    range.selectNodeContents(e);
    return range.getBoundingClientRect();
  };
  window.overlaps = () => {
    const all = touched();
    return all.flatMap(({ name, box }, i) => all.slice(i + 1).filter((other) => box.right - other.box.left > 0.5).map((other) => name + ' | ' + other.name));
  };
  // A name that is cut, stands outside of the line, or lies below something else.
  window.unread = () => touched().filter(({ e, box }) => {
    const label = e.querySelector('.button-label, .person-text, span') ?? e;
    const line = row().getBoundingClientRect();
    const over = document.elementFromPoint((box.left + box.right) / 2, (box.top + box.bottom) / 2);
    return label.scrollWidth > label.clientWidth + 1 || box.left < line.left || box.right > line.right + 0.5 || !e.contains(over);
  }).map(({ name }) => name);
  // Where the line under the word of something that is open begins and ends, seen from the word.
  window.lineUnder = (e) => {
    const { left, right, borderBottomWidth, borderBottomColor } = getComputedStyle(e, '::after');
    const box = e.getBoundingClientRect();
    const words = wordsOf(e.querySelector('span'));
    return { from: box.left + parseFloat(left) - words.left, to: box.right - parseFloat(right) - words.right, width: borderBottomWidth, color: borderBottomColor };
  };
`;

describe.skipIf(!browserPath)('the second line', { timeout: 60_000 }, () => {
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

  /** A mouse that rests on a word gives it a ground, which fades when it leaves. */
  const moveAway = async () => {
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 300, y: 600 });
    await page.rest();
    await page.until('!row().getAnimations({ subtree: true }).some((one) => one instanceof CSSTransition)');
  };
  const read = <T,>(expression: string) => page.evaluate<T>(expression);
  const names = () => read<string[]>('touched().map(({ name }) => name)');
  const show = async (view: string) => {
    await page.tap(`.second-row [data-value=${view}]`);
    await page.until('document.querySelector(".view-main > *")');
    await moveAway();
  };
  const home = async (size: Size, query = '') => {
    page = await look.home({ size, query });
    await page.evaluate(HELP);
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    await page.evaluate('document.fonts.ready.then(() => {})');
    await page.rest();
  };
  const guest = async (size: Size, me: Partial<JamPlayer> = {}): Promise<PretendHost> => {
    const host = new PretendHost();
    host.me = { ...host.me, ...me };
    page = await look.guest({ size, host });
    await page.evaluate(HELP);
    await page.evaluate('document.fonts.ready.then(() => {})');
    await page.rest();
    return host;
  };
  const otherTrack = async () => {
    await page.evaluate(`studio.dispatch({ type: 'armTrack', track: studio.view.project.tracks.find(({ id }) => id !== studio.jam.me.track).id })`);
    await page.until('document.querySelector(".own-track")');
    // What it says about that lies over the people for a moment.
    await page.tap('.notice');
    await moveAway();
  };

  describe.each(WINDOWS)('in the window of %s', (_, size) => {
    it('has words without boxes, all of them to be read, and nothing over anything', async () => {
      await home(size);
      for (const view of ['play', 'arrange', 'mix']) {
        await show(view);
        expect(await read('boxed()'), view).toEqual([]);
        expect(await read('overlaps()'), view).toEqual([]);
        expect(await read('unread()'), view).toEqual([]);
        expect(await read('row().scrollWidth - row().clientWidth'), view).toBeLessThanOrEqual(0);
        // Each is called what it says, so that nobody has to guess what a glyph stands for.
        expect(await names(), view).toEqual(expect.arrayContaining(['Play', 'Arrange', 'Mix', 'Showroom', 'Layout', 'Tuner', 'Session', 'Roadie']));
        expect(await read(`touched().filter(({ e }) => !e.innerText.trim()).map(({ name }) => name)`), view).toEqual([]);
      }
    });

    it('says where one is with a line in ivory under the whole word, and nothing else', async () => {
      await home(size);
      await show('arrange');
      const ivory = await read<string>(`inkOf('ivory')`);
      const line = () => read<{ from: number; to: number; width: string; color: string }>('lineUnder(row().querySelector("[aria-checked=true], .tuner-button[data-here]"))');
      const isUnderTheWord = ({ from, to, width, color }: Awaited<ReturnType<typeof line>>) => {
        expect(Math.abs(from)).toBeLessThanOrEqual(1.5);
        expect(Math.abs(to)).toBeLessThanOrEqual(1.5);
        expect([width, color]).toEqual(['2px', ivory]);
      };
      isUnderTheWord(await line());
      await page.tap('.tuner-button');
      await page.until('document.querySelector(".tuner-button[data-here]")');
      await page.rest();
      isUnderTheWord(await line());
    });

    it('leaves the way back to a guest who looks at another track', async () => {
      await guest(size);
      for (const look of ['own', 'other']) {
        if (look === 'other') await otherTrack();
        expect(await read('boxed()'), look).toEqual([]);
        expect(await read('overlaps()'), look).toEqual([]);
        expect(await read('unread()'), look).toEqual([]);
        expect(await read('row().scrollWidth - row().clientWidth'), look).toBeLessThanOrEqual(0);
      }
      await page.tap('.own-track');
      await page.until('!document.querySelector(".own-track")');
      expect(await read('studio.view.armed === studio.jam.me.track')).toBe(true);
    });
  });

  it('is only as wide for the people as they need, and keeps clear of what comes next', async () => {
    for (const [name, size] of WINDOWS) {
      await guest(size);
      const { right, last, next } = await read<{ right: number; last: number; next: number }>(`(() => {
        const people = document.querySelector('.people');
        const right = people.getBoundingClientRect().right;
        const seen = [...people.querySelectorAll('.player-dot, .person-text')].filter(isSeen).map((e) => e.getBoundingClientRect().right);
        return { right, last: Math.max(...seen), next: Math.min(...touched().map(({ box }) => box.left).filter((left) => left >= right)) };
      })()`);
      expect(right - last, name).toBeLessThanOrEqual(13);
      expect(next - last, name).toBeGreaterThanOrEqual(12);
      if (name !== WINDOWS.at(-1)![0]) await page.close();
    }
  }, 180_000);

  describe('has the state of the instrument', () => {
    /** Low windows have no neck at the foot of Arrange, so it stands in this line. */
    const IN_THE_LINE: Size[] = [[800, 700], [1024, 768], [1180, 720], [1366, 768], [1536, 760]];
    const AT_THE_FOOT: Size[] = [[390, 844], [820, 1180], [1180, 860], [1536, 864]];
    const state = () => read<{ shown: string; name: string; lines: number; isCut: boolean; place: string; isLit: boolean }>(`(() => {
      const e = [...document.querySelectorAll('.guitar-state')].filter(isSeen)[0];
      const words = e.querySelector('span:not(.lamp)');
      return {
        shown: words.innerText, name: e.ariaLabel ?? words.innerText, place: e.closest('.second-row') ? 'line' : e.closest('.neck-strip') ? 'foot' : 'elsewhere',
        lines: Math.round(wordsOf(words).height / parseFloat(getComputedStyle(words).lineHeight)),
        isCut: words.scrollWidth > words.clientWidth + 1 || words.scrollHeight > words.clientHeight + 3
          || e.getBoundingClientRect().bottom > e.parentElement.getBoundingClientRect().bottom + 0.5 || e.getBoundingClientRect().top < e.parentElement.getBoundingClientRect().top - 0.5,
        isLit: !!e.querySelector('.lamp[data-lit]'),
      };
    })()`);

    it.each([
      ['none', 'No MIDI', 'No MIDI controller yet. Plug one in, or tap below. MIDI settings.'],
      ['busy', 'MIDI is busy', 'MIDI is busy in another program. Close it there. MIDI settings.'],
      ['denied', 'MIDI is blocked', 'MIDI is blocked by the browser. Allow it. MIDI settings.'],
    ])('in words that are never cut, wherever it stands: %s', async (query, shown, name) => {
      await home([1536, 760], `?guitar=${query}`);
      await show('arrange');
      for (const [place, sizes] of [['line', IN_THE_LINE], ['foot', AT_THE_FOOT]] as const) {
        for (const size of sizes) {
          await page.size(...size);
          await page.rest();
          expect(await state(), size.join(' x ')).toMatchObject({ shown, name, place, isCut: false, isLit: false });
          if (place === 'line') expect((await state()).lines, size.join(' x ')).toBe(1);
          expect(await read('row() ? row().scrollWidth - row().clientWidth : 0'), size.join(' x ')).toBeLessThanOrEqual(0);
        }
      }
    });

    it('beside the name of a chord, without pushing anything out of the line', async () => {
      await home([1536, 760], '?guitar=jamstik');
      await show('arrange');
      await page.evaluate('guitar.strum([3, 2, 0, 0, 0, 3], 90, 50_000)');
      await page.until('document.querySelector(".line-end .chord b")?.innerText');
      for (const size of IN_THE_LINE) {
        await page.size(...size);
        await page.rest();
        expect(await read('overlaps()'), size.join(' x ')).toEqual([]);
        expect(await read('row().scrollWidth - row().clientWidth'), size.join(' x ')).toBeLessThanOrEqual(0);
        const now = await state();
        expect(now, size.join(' x ')).toMatchObject({ isLit: true, lines: 1, place: 'line' });
        expect(now.shown).toMatch(/^Jamstik MIDI OUT/);
        // Only a tablet has no room for the whole name.
        if (size[0] >= 1180) expect(now.isCut, size.join(' x ')).toBe(false);
      }
      // The longest name gives way to everything else in the line.
      const long = 'USB MIDI interface with sixteen channels and a very long name, port 1';
      for (const size of IN_THE_LINE) {
        await page.size(...size);
        await page.rest();
        await page.evaluate(`document.querySelector('.line-end .guitar-state span:not(.lamp)').textContent = '${long}'`);
        expect(await read('overlaps()'), size.join(' x ')).toEqual([]);
        expect((await read<string[]>('unread()')).filter((name) => name !== long), size.join(' x ')).toEqual([]);
        expect(await read('row().scrollWidth - row().clientWidth'), size.join(' x ')).toBeLessThanOrEqual(0);
      }
      // At the foot of a view the name has two lines, and neither of them is cut above or below.
      for (const size of AT_THE_FOOT) {
        await page.size(...size);
        await page.rest();
        const { lines, place, isLit, inside } = await read<{ lines: number; place: string; isLit: boolean; inside: number }>(`(() => {
          const e = [...document.querySelectorAll('.guitar-state')].filter(isSeen)[0];
          const words = e.querySelector('span:not(.lamp)').getBoundingClientRect();
          const strip = e.closest('.neck-strip')?.getBoundingClientRect();
          return {
            lines: Math.round(words.height / parseFloat(getComputedStyle(e.querySelector('span:not(.lamp)')).lineHeight)),
            place: strip ? 'foot' : 'line', isLit: !!e.querySelector('.lamp[data-lit]'),
            inside: Math.min(words.top - strip?.top, strip?.bottom - words.bottom),
          };
        })()`);
        expect({ place, isLit }, size.join(' x ')).toEqual({ place: 'foot', isLit: true });
        expect(lines, size.join(' x ')).toBeLessThanOrEqual(2);
        expect(inside, size.join(' x ')).toBeGreaterThanOrEqual(4);
      }
    });
  });

  it('offers those who only listen neither a tuner nor an instrument', async () => {
    const host = await guest([1366, 768], { rights: 'listen', track: null });
    for (const view of ['play', 'arrange', 'mix']) {
      await show(view);
      expect(await page.has('.tuner-button'), view).toBe(false);
      expect(await page.has('.guitar-state'), view).toBe(false);
    }
    // The host lets them play after all.
    host.me = { ...host.me, rights: 'play', track: host.project.tracks[1]!.id };
    host.tellPlayers();
    await page.until('document.querySelector(".tuner-button")', 5000);
    expect(await page.has('.guitar-state')).toBe(true);
  });
});

describe.skipIf(!browserPath)('the names of the views on a phone', { timeout: 60_000 }, () => {
  it('have the same line in ivory', async () => {
    const look = await Look.start();
    try {
      const page = await look.home({ size: [390, 844] });
      await page.evaluate(HELP);
      const color = await page.evaluate(`getComputedStyle(document.querySelector('.mobile-nav-bar [aria-checked=true]'), '::after').borderBottomColor`);
      expect(color).toBe(await page.evaluate(`inkOf('ivory')`));
      expect(page.errors).toEqual([]);
      await page.close();
    } finally {
      await look.stop();
    }
  }, 120_000);
});
