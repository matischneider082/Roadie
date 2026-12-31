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
  window.unread = () => touched().filter(({ e }) => !e.matches('.guitar-state')).filter(({ e, box }) => {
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
  const home = async (size: Size) => {
    page = await look.home({ size });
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
