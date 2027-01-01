/**
 * Play, in a real browser: what of the sounds, the song search, the neck, the keys and the lessons can be seen and
 * reached at the sizes people have.
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { PretendHost } from '../jam-host';
import { browserPath, Look, quoted, type Page } from './browser';

const PHONE: [number, number] = [390, 844];
const LARGE: [number, number] = [1536, 864];
/** Every size that people have, and the wider ones with Roadie beside the view. */
const EVERYWHERE: [number, number, string][] = [
  [1536, 864, ''], [1180, 720, ''], [1024, 768, ''], [820, 1180, ''], [390, 844, ''], [320, 640, ''], [844, 390, ''], [667, 375, ''],
  [1536, 864, ' beside Roadie'], [1180, 720, ' beside Roadie'], [1024, 768, ' beside Roadie'], [820, 1180, ' beside Roadie'],
];
/** What is left of a window of 1280 × 1024 or 1536 × 864 at a zoom of 400 %, and of a small phone beside its address bar, or between that and its other buttons. */
const LOW: [number, number][] = [[320, 256], [384, 216], [480, 270], [568, 320], [640, 360], [320, 454], [375, 553]];

describe.skipIf(!browserPath)('Play', () => {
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

  /** The app as somebody opens it, in Play. On a phone it opens on the sounds. */
  const play = async (size: [number, number], query = '') => {
    page = await look.home({ size, query });
    await page.evaluate("import('/src/ui/selection.ts').then((it) => it.setSelection({ view: 'play' }))");
    await pedal('sounds');
  };
  const put = async (file: string, store: string, value: unknown) => {
    await page.evaluate(`import('/src/ui/${file}.ts').then((it) => void it.${store}.set(${quoted(value)}))`);
    await page.rest();
  };
  const pedal = (part: 'sounds' | 'play' | 'sliders') => put('mobile/state', 'phonePart', part);
  /** As if the connection broke off whenever a recording is fetched. This copy of Roadie has none, which is another matter. */
  const playCutOff = async (size: [number, number]) => {
    page = await look.home({ size });
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `{
      const Real = Worker;
      window.Worker = class extends Real {
        set onmessage(hear) {
          super.onmessage = ({ data }) => hear({ data: data.type === 'missing' ? { id: data.id, type: 'failed', reason: 'The connection broke off.' } : data });
        }
      };
    }` });
    await page.send('Page.reload');
    await page.until('window.studio && document.querySelector(".start-button")');
    await page.tap('.start-button');
    await page.until('!document.querySelector(".start-screen")');
    await page.evaluate("import('/src/ui/selection.ts').then((it) => it.setSelection({ view: 'play' }))");
    await pedal('sounds');
  };
  /** With the Roadie panel open. It is fetched first, and has the focus when it comes, so nothing is pressed before that. */
  const besideRoadie = async (beside: string) => {
    if (!beside) return;
    await put('store', 'askPanel', true);
    await page.until(`document.querySelector('.ask-panel')?.contains(document.activeElement)`);
    await page.rest();
  };
  /** Whether all of it lies inside the window and nothing lies over its middle. */
  const isWhole = (selector: string): Promise<boolean> =>
    page.evaluate(`(() => {
      const element = document.querySelector(${JSON.stringify(selector)});
      if (!element) return false;
      const { left, top, right, bottom, width, height } = element.getBoundingClientRect();
      const over = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
      return width > 0 && height > 0 && left >= -0.5 && top >= -0.5 && right <= innerWidth + 0.5 && bottom <= innerHeight + 0.5 && element.contains(over);
    })()`);

  /** What in the line over the neck, or in another part, is cut, lies outside it or over something else. */
  const crowded = (part = '.surface-bar'): Promise<string[]> =>
    page.evaluate(`(() => {
      const bar = document.querySelector('${part}');
      const { left, top, right, bottom } = bar.getBoundingClientRect();
      const shown = (all) => [...all].filter((one) => one.getClientRects().length && one.innerText !== '');
      const nameOf = (one) => one.ariaLabel || one.innerText || one.className;
      // As far as the row of words lets it be seen, which a finger can move sideways.
      const seen = (one) => {
        const row = one.closest('.pinned-parts')?.getBoundingClientRect();
        const { left, right, top, bottom } = one.getBoundingClientRect();
        return row ? { left: Math.max(left, row.left), right: Math.min(right, row.right), top, bottom } : { left, right, top, bottom };
      };
      const things = shown(bar.querySelectorAll('button, output, p.guitar-state, .chord b, h1, .sound-state > span')).map((one) => [nameOf(one), seen(one)]);
      const cut = shown(bar.querySelectorAll('button span, .chord b, h1, .sound-state > span')).filter((one) =>
        (one.scrollWidth > one.clientWidth + 1 || one.scrollHeight > one.clientHeight + 3) && getComputedStyle(one).display !== 'inline');
      const outside = things.filter(([, box]) => box.left < left - 18.5 || box.right > right + 18.5 || box.top < top - 0.5 || box.bottom > bottom + 3.5);
      const over = things.flatMap(([a, p], i) => things.slice(i + 1).filter(([, q]) =>
        p.left < q.right - 1 && q.left < p.right - 1 && p.top < q.bottom - 1 && q.top < p.bottom - 1).map(([b]) => a + ' over ' + b));
      return [...cut.map((one) => nameOf(one) + ' is cut'), ...outside.map(([name]) => name + ' is outside'), ...over];
    })()`);

  /** Strikes a chord, and says what its name lies over or reaches beyond. */
  const strike = async (name: string, keys: number[]): Promise<string[]> => {
    await page.evaluate(`void ${JSON.stringify(keys)}.forEach((key, i) => studio.touchOn(i + 1, key, 0.8, 0))`);
    await page.until(`document.querySelector('.surface-bar .chord b')?.textContent === '${name}'`, 4000);
    await page.rest();
    const met = await page.evaluate<string[]>(`(() => {
      const bar = document.querySelector('.surface-bar');
      const letters = document.createRange();
      letters.selectNodeContents(bar.querySelector('.chord b'));
      const name = letters.getBoundingClientRect();
      const line = bar.getBoundingClientRect();
      const things = [...bar.querySelectorAll('button, output'), ...document.querySelectorAll('.pocket-sound button')].filter((one) => one.checkVisibility({ opacityProperty: true, visibilityProperty: true }));
      return [
        ...(name.width > 0 && name.left >= line.left && name.right <= line.right ? [] : ['the edge']),
        ...things.filter((one) => {
          const box = one.getBoundingClientRect();
          return name.left < box.right - 1 && box.left < name.right - 1 && name.top < box.bottom - 1 && box.top < name.bottom - 1;
        }).map((one) => one.ariaLabel || one.innerText),
      ];
    })()`);
    await page.evaluate(`void ${JSON.stringify(keys)}.forEach((_, i) => studio.touchOff(i + 1))`);
    return met;
  };

  /** The first sound that has no recordings, because this copy of Roadie has none. */
  const plain = async () => {
    await page.evaluate(`void (() => {
      const { id } = studio.catalog.patches.find(({ layers }) => layers.every(({ voice }) => voice.type !== 'sampled'));
      ['setPreset', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, preset: id }));
    })()`);
    await page.rest();
    return (await page.text('.sound-title h1'))!;
  };

  /** Turns the wheel over the middle of the pedal, or as near to it as the window goes. */
  const wheel = async (by: number, over = '.play') => {
    const [x, y] = await page.evaluate<number[]>(`(({ left, right, top, bottom }) => [(left + right) / 2, Math.min((top + bottom) / 2, innerHeight - 8)])(document.querySelector('${over}').getBoundingClientRect())`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: by });
    // It moves for a moment.
    await new Promise((resolve) => setTimeout(resolve, 300));
  };
  /** As far as it goes. At 400 per cent the page moves as well, once the pedal is at its end. */
  const wheelTo = async (place: 'end' | 'top', over = '.play') => {
    for (let i = 0; i < 2; i++) await wheel(place === 'end' ? 9000 : -9000, over);
  };
  /** Turns the wheel, from the end or from the top, until something is whole in the window. */
  const bring = async (selector: string, from: 'end' | 'top' = 'top', over = '.play') => {
    await wheelTo(from, over);
    for (let i = 0; i < 12 && !(await isWhole(selector)); i++) await wheel(from === 'end' ? -50 : 50, over);
    expect([selector, await isWhole(selector)]).toEqual([selector, true]);
  };

  /** Pushes the pedalboard up with a finger, or down, from a place on it where there is no knob to turn. */
  const pushBoard = async (by: number) => {
    const [x, y] = await page.evaluate<[number, number]>(`(() => {
      const { left, top, right } = document.querySelector('.board').getBoundingClientRect();
      // Clear of its edges, where the finger might meet what is above it.
      for (let y = top + 4; y < innerHeight; y += 4) for (let x = left + 20; x < right; x += 8) {
        if ([y - 3, y, y + 3].every((near) => document.elementFromPoint(x, near)?.closest('.board, .knob')?.matches('.board'))) return [x, y];
      }
    })()`);
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    for (let gone = 10; gone <= Math.abs(by); gone += 10) await page.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y - Math.sign(by) * gone }] });
    // It stops before it lets go, or the board would go on by itself.
    await new Promise((resolve) => setTimeout(resolve, 200));
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.rest();
  };

  /** From here on: what fingers and letters play, and what is written on the canvas. Before the instrument is on the page. */
  const listen = async () => {
    await put('frame/state', 'surface', 'learn');
    await page.evaluate(`void (() => {
      window.played = [];
      window.fingers = [];
      const on = studio.touchOn.bind(studio);
      studio.touchOn = (id, key, ...rest) => { played.push(key); fingers.push(id); on(id, key, ...rest); };
      window.written = [];
      const { clearRect, fillText } = CanvasRenderingContext2D.prototype;
      CanvasRenderingContext2D.prototype.clearRect = function (...box) { if (this.canvas.matches('.neck')) written.length = 0; clearRect.apply(this, box); };
      CanvasRenderingContext2D.prototype.fillText = function (text, x, y) { if (this.canvas.matches('.neck')) written.push([text, x, y]); fillText.call(this, text, x, y); };
    })()`);
  };
  const played = () => page.evaluate<number[]>('played.splice(0)');
  const written = async () => (await page.evaluate<[string, number, number][]>('written')).map(([text]) => text);

  /** An iPad held sideways, as much of it as its browser leaves, and the lowest window that is not taken for a phone. */
  const SHORT: [number, number, string][] = [[1080, 710, ''], [800, 600, ''], [1080, 710, ' beside Roadie'], [800, 600, ' beside Roadie']];

  it.each([...EVERYWHERE, ...SHORT, [1000, 560, ''], [1133, 744, ''], [1280, 680, ''], [1366, 640, ''], [1536, 730, ''], [1536, 695, ' beside Roadie']] as [number, number, string][])('gives everything that can be pressed at %i × %i%s a place of its own', async (width, height, beside) => {
    await play([width, height]);
    await besideRoadie(beside);
    const isPhone = width < 800 || height < 560;
    const shared = async (state: string) => {
      await page.rest();
      expect([state, await page.evaluate(`(() => {
        const things = [...document.querySelectorAll('.play :is(button, input, [role=slider])')].flatMap((one) => {
          if (!one.getClientRects().length || one.disabled || one.closest('[inert]') || getComputedStyle(one).pointerEvents === 'none') return [];
          let { left, right, top, bottom } = one.getBoundingClientRect();
          // What lies beyond the edge of a list can only be touched once it has been brought there.
          for (let list = one.parentElement; !list.matches('.play'); list = list.parentElement) {
            const { overflowX, overflowY } = getComputedStyle(list);
            if (overflowX === 'visible' && overflowY === 'visible') continue;
            const area = list.getBoundingClientRect();
            [left, right, top, bottom] = [Math.max(left, area.left), Math.min(right, area.right), Math.max(top, area.top), Math.min(bottom, area.bottom)];
          }
          return right - left > 1 && bottom - top > 1 ? [{ one, left, right, top, bottom }] : [];
        });
        const nameOf = ({ one }) => (one.ariaLabel || one.innerText).replace(/\\s+/g, ' ');
        return things.flatMap((a, i) => things.slice(i + 1)
          // The units among themselves are the pedalboard's business.
          .filter((b) => !(a.one.closest('.board') && b.one.closest('.board')) && !a.one.contains(b.one) && !b.one.contains(a.one) && Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1)
          .map((b) => nameOf(a) + ' and ' + nameOf(b)));
      })()`)]).toEqual([state, []]);
    };
    const press = async (words: string) => {
      if (await page.evaluate(`[...document.querySelectorAll('.sound-picker button')].some((one) => one.getClientRects().length && one.innerText.trim() === '${words}')`)) {
        await page.evaluate(`[...document.querySelectorAll('.sound-picker button')].find((one) => one.innerText.trim() === '${words}').click()`);
      }
    };
    await page.until(`document.querySelector('.sound-title .sound-blurb b')`, 8000);
    await shared('a sound without its recording');
    // The names of the units reach up out of the board, further with some sounds than with others.
    const show = (what: 'sounds' | 'board') => put('board/pedals', 'playShows', what);
    await show('board');
    await shared('its pedalboard');
    await show('sounds');
    await page.evaluate(`void ['Dusty tape', 'A sound with quite a long name'].forEach((name) => studio.dispatch({ type: 'saveSound', patch: { ...studio.catalog.patches[0], id: '', name } }))`);
    await press('My sounds');
    await shared('sounds of one\'s own');
    await press('Roadie Radio');
    await shared('the stations');
    await page.evaluate(`document.querySelector('.stations button')?.click()`);
    await shared('one of them');
    await plain();
    await page.evaluate(`void ['setMacro', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, index: 0, value: 0.21 }))`);
    await shared('a changed sound');
    await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => playPart(studio, playableSongs(studio.catalog).find(({ parts, groove }) => parts.length === 3 && groove), 0))`);
    await shared('a song to play along with');
    await show('board');
    await shared('its pedalboard as well');
    await show('sounds');
    if (!isPhone) return;
    for (const part of ['play', 'sliders'] as const) {
      await pedal(part);
      await shared(part);
    }
  }, 60_000);

  it.each([...SHORT, [1180, 720, ''], [1024, 768, '']] as [number, number, string][])('writes the name of the sound at %i × %i%s as large as its display allows', async (width, height, beside) => {
    await play([width, height]);
    await besideRoadie(beside);
    const small = await page.evaluate<string[]>(`(async () => {
      const small = [];
      for (const { id, name } of studio.catalog.patches.filter((_, i) => i % 9 === 0)) {
        ['setPreset', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, preset: id }));
        await new Promise((done) => requestAnimationFrame(() => setTimeout(done, 40)));
        const title = document.querySelector('.patch-display h1');
        const size = parseFloat(getComputedStyle(title).fontSize);
        title.style.fontSize = '';
        const most = parseFloat(getComputedStyle(title).fontSize);
        const words = document.createRange();
        words.selectNodeContents(title);
        const { paddingLeft, paddingRight, borderLeftWidth, borderRightWidth } = getComputedStyle(title);
        const room = title.getBoundingClientRect().width - [paddingLeft, paddingRight, borderLeftWidth, borderRightWidth].reduce((sum, one) => sum + parseFloat(one), 0);
        if (size < most && words.getBoundingClientRect().width <= room + 0.02) small.push(name + ' ' + size + ' of ' + most);
        title.style.fontSize = size + 'px';
      }
      return small;
    })()`);
    expect(small).toEqual([]);
  }, 60_000);

  const WITH_LITTLE_FOR_THE_BOARD = [
    ...SHORT, [1100, 560, ''], [1100, 560, ' beside Roadie'], [1024, 768, ' beside Roadie'],
    [1180, 720, ''], [1280, 593, ''], [1366, 640, ''], [1536, 730, ''], [1536, 695, ' beside Roadie'],
  ] as [number, number, string][];
  /** How much of the height of such a part lies beyond the edges of what it moves in, in pixels. The worst of them. */
  const sticksOut = (part: string) => page.evaluate<number>(`Math.round(Math.max(...[...document.querySelectorAll('.board ${part}')].filter((one) => one.getClientRects().length).map((one) => {
    let { top, bottom, height } = one.getBoundingClientRect();
    // What is placed by itself is only cut by what it is placed in.
    const around = (part) => (getComputedStyle(part).position === 'absolute' ? part.offsetParent : part.parentElement);
    for (let area = around(one); !area.matches('.play'); area = around(area)) {
      if (getComputedStyle(area).overflowY === 'visible') continue;
      const edge = area.getBoundingClientRect();
      [top, bottom] = [Math.max(top, edge.top), Math.min(bottom, edge.bottom)];
    }
    return height - Math.max(0, bottom - top);
  })))`);
  /** The names of the units. Those of the cabinet and the microphone stand between the footswitches. */
  const NAMES = ':is(.board-unit, .board-amp-header) > .board-unit-kind';
  it.each(WITH_LITTLE_FOR_THE_BOARD)('has the pedalboard whole under a finger at %i × %i%s, also with a song', async (width, height, beside) => {
    await play([width, height]);
    await besideRoadie(beside);
    await put('board/pedals', 'playShows', 'board');
    const PARTS = [NAMES, '.footswitch', '.board-route .chooser'];
    /** As it is, and once it was pushed up. */
    const leastOut = async () => {
      const [before, after] = [await Promise.all(PARTS.map(sticksOut)), await pushBoard(160).then(() => Promise.all(PARTS.map(sticksOut)))];
      return before.map((out, i) => Math.min(out, after[i]!));
    };
    expect(await leastOut()).toEqual([0, 0, 0]);
    await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => playPart(studio, playableSongs(studio.catalog).find(({ parts, groove }) => parts.length === 3 && groove), 0))`);
    await pushBoard(-320);
    expect(await leastOut()).toEqual([0, 0, 0]);
  }, 60_000);

  // What a browser leaves of the screens of laptops, and the smallest window of the desktop app.
  it.each<[number, number, boolean]>([[1366, 640, false], [1536, 695, true], [1536, 730, true], [1600, 690, true], [1180, 720, false]])('has every unit of the pedalboard in sight at once at %i × %i', async (width, height, alsoWithSong) => {
    await play([width, height]);
    await put('board/pedals', 'playShows', 'board');
    const hidden = async () => [await sticksOut('button'), await sticksOut('[role=slider]'), await page.evaluate(`(({ scrollWidth, clientWidth }) => scrollWidth - clientWidth)(document.querySelector('.board-units'))`)];
    expect(await hidden()).toEqual([0, 0, 0]);
    if (!alsoWithSong) return;
    await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => playPart(studio, playableSongs(studio.catalog).find(({ parts, groove }) => parts.length === 3 && groove), 0))`);
    await page.rest();
    expect(await hidden()).toEqual([0, 0, 0]);
  }, 60_000);

  it('leaves the room of a modification that an amp does not have to the names beside it, in a low window', async () => {
    await play([1366, 640]);
    await put('board/pedals', 'playShows', 'board');
    await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => playPart(studio, playableSongs(studio.catalog).find(({ parts, groove }) => parts.length === 3 && groove), 0))`);
    await page.rest();
    const names = await page.evaluate(`[...document.querySelectorAll('.board-unit[data-unit=amp] .board-unit-kind b')].map((one) => [one.innerText, Math.round(one.offsetHeight / parseFloat(getComputedStyle(one).lineHeight))])`);
    expect(names).toEqual([['Tape', 1], ['Matched cab', 1], ['Not used with this amp', 2]]);
  }, 60_000);

  it.each<[number, number]>([[1180, 640], [1180, 720], [1280, 593], [1280, 680], [1366, 640], [1366, 768], [1440, 789], [1440, 900], [1536, 695], [1536, 730], [1600, 690]])('has the words about the sound and the way of the signal apart over the pedalboard at %i × %i, also with a song', async (...size) => {
    await play(size);
    await page.until(`document.querySelector('.sound-title .sound-blurb b')`, 8000);
    await put('board/pedals', 'playShows', 'board');
    /** What of the words, of the way of the signal and of what stands around them lies over something else there, or beyond the edge. */
    const met = () => page.evaluate<string[]>(`(() => {
      const shown = (all) => [...document.querySelectorAll(all)].filter((one) => one.getClientRects().length && getComputedStyle(one).clipPath === 'none');
      const lines = (all) => shown(all).flatMap((one) => {
        const words = document.createRange();
        words.selectNodeContents(one);
        return [...words.getClientRects()].filter(({ width }) => width > 1).map((box) => [one.innerText, box]);
      });
      const boxes = (all) => shown(all).map((one) => [one.ariaLabel || one.innerText || one.className, one.getBoundingClientRect()]);
      const groups = [
        [...lines('.sound-line p > span'), ...boxes('.sound-line button')],
        [...lines('.board-path, .board-route > span'), ...boxes('.board-route button')],
        boxes('.patch-display h1, .patch-display button, .sound-steps button, .track-menu'),
        boxes('.pinned'),
        boxes('.board [data-unit]'),
      ];
      const edge = document.querySelector('.view-main').getBoundingClientRect();
      const beyond = groups.slice(0, 2).flat().filter(([, box]) => box.right > edge.right - 8 || box.left < edge.left + 8).map(([name]) => name + ' is beyond the edge');
      return [...beyond, ...groups.flatMap((group, i) => group.flatMap(([a, p]) => groups.slice(i + 1).flat()
        .filter(([, q]) => p.left < q.right - 1 && q.left < p.right - 1 && p.top < q.bottom - 1 && q.top < p.bottom - 1).map(([b]) => a + ' over ' + b)))];
    })()`);
    const CHOICES = ['.board-route button:first-of-type', '.board-route button:last-of-type'];
    const areWhole = async (...all: string[]) => (await Promise.all(all.map(isWhole))).every(Boolean);
    const change = async () => {
      await page.evaluate(`void ['setMacro', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, index: 0, value: 0.21 }))`);
      await page.rest();
      return ['.sound-line button:first-of-type', '.sound-line button:last-of-type'];
    };
    for (const withSong of [false, true]) {
      if (withSong) await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => playPart(studio, playableSongs(studio.catalog).find(({ parts, groove }) => parts.length === 3 && groove), 0))`);
      await page.rest();
      expect([withSong, await met(), await areWhole(...CHOICES)]).toEqual([withSong, [], true]);
      const deeds = await change();
      expect([withSong, 'changed', await met(), await areWhole(...CHOICES, ...deeds)]).toEqual([withSong, 'changed', [], true]);
    }
  }, 60_000);

  it('turns up or down first with a wheel over the pedalboard, and only then sideways', async () => {
    await play([900, 560]);
    await put('board/pedals', 'playShows', 'board');
    const place = () => page.evaluate<[number, number]>(`[document.querySelector('.sound').scrollTop, document.querySelector('.board-units').scrollLeft].map(Math.sign)`);
    const turn = async (by: number) => {
      // The page may be busy just then, and a browser need not wait for it before it moves something.
      await page.evaluate('void setTimeout(() => { for (const end = performance.now() + 250; performance.now() < end;); })');
      await wheel(by, '.board');
      await page.rest();
      return place();
    };
    expect([await turn(100), await turn(100), await turn(-100), await turn(-100)]).toEqual([[1, 0], [1, 1], [0, 1], [0, 0]]);
  }, 60_000);

  // What a browser leaves of the screens of small laptops.
  const LAPTOPS = [[1366, 640, ''], [1536, 695, ''], [1366, 640, ' beside Roadie'], [1536, 695, ' beside Roadie']] as [number, number, string][];
  it.each(LAPTOPS)('has a sound to choose at %i × %i%s and every slider clear of its name, also with a song', async (width, height, beside) => {
    await play([width, height]);
    await besideRoadie(beside);
    const sounds = () => page.evaluate<number>(`(() => {
      const shelf = document.querySelector('.sound-shelf').getBoundingClientRect();
      const end = Math.min(shelf.bottom, document.querySelector('.surface').getBoundingClientRect().top);
      return [...document.querySelectorAll('.sound-tile')].map((one) => one.getBoundingClientRect()).filter(({ top, bottom, height }) => height && top >= shelf.top && bottom <= end).length;
    })()`);
    const struck = () => page.evaluate<string[]>(`(() => {
      const end = document.querySelector('.surface').getBoundingClientRect().top;
      return [...document.querySelectorAll('.macros .slider-column')].flatMap((one) => {
        const [line, name] = ['.fader', '.slider-name'].map((part) => one.querySelector(part).getBoundingClientRect());
        return line.bottom > name.top || name.bottom > end ? [one.querySelector('.slider-name').innerText] : [];
      });
    })()`);
    expect(await sounds()).toBeGreaterThan(0);
    expect(await struck()).toEqual([]);
    await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => playPart(studio, playableSongs(studio.catalog).find(({ parts, groove }) => parts.length === 3 && groove), 0))`);
    await page.rest();
    expect(await struck()).toEqual([]);
  }, 60_000);

  it.each([LARGE, [1366, 640], [820, 1180]] as [number, number][])('covers none of the strings at %i × %i while recording waits for the first note', async (...size) => {
    await play(size);
    await page.evaluate(`import('/src/ui/frame/state.ts').then(({ recordMode, pressRecord }) => { recordMode.set('firstNote'); pressRecord(studio); })`);
    await page.until(`document.querySelector('.record-overlay')`, 4000);
    await page.rest();
    expect(await page.evaluate(`Math.round(document.querySelector('.record-overlay').getBoundingClientRect().bottom - document.querySelector('.surface').getBoundingClientRect().top)`)).toBe(0);
  }, 60_000);

  describe('while a phone waits for the first note', () => {
    const wait = async (pane: string) => {
      await page.evaluate(`document.querySelector('.mobile-nav [data-value=${pane}]').click()`);
      await page.rest();
      await page.evaluate(`import('/src/ui/frame/state.ts').then(({ recordMode, pressRecord }) => { recordMode.set('firstNote'); pressRecord(studio); })`);
      await page.until(`document.querySelector('.record-overlay')`, 4000);
      await page.rest();
    };
    const boxes = () => page.evaluate<Record<string, number[]>>(`(() => {
      const box = (one) => (({ top, bottom }) => [top, bottom].map(Math.round))(one.getBoundingClientRect());
      const cover = document.querySelector('.record-overlay');
      return { view: box(document.querySelector('main.view')), cover: box(cover), words: box(cover.querySelector('.waiting')), cancel: box(cover.querySelector('button')) };
    })()`);

    it.each([[390, 844], [320, 640], [844, 390], [667, 375], [568, 320]] as [number, number][])('it covers none of the strings at %i × %i, where that note is played', async (...size) => {
      await play(size);
      await page.evaluate(`studio.dispatch({ type: 'renameTrack', track: studio.view.armed, name: 'Silver Screen Strings, warm' })`);
      for (const withSong of [false, true]) {
        if (withSong) await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => playPart(studio, playableSongs(studio.catalog).find(({ parts, groove }) => parts.length === 3 && groove), 0))`);
        await wait('play');
        const first = await page.evaluate<number>(`Promise.all([import('/src/ui/play/neckShape.ts'), import('/src/ui/controls/index.ts')]).then(([{ neckShape, stringY }, { lengthOf }]) => {
          const canvas = document.querySelector('canvas.neck');
          const { top, width, height } = canvas.getBoundingClientRect();
          return top + stringY(neckShape(width, height, { nut: lengthOf(canvas, '--nut'), band: 26, below: lengthOf(canvas, '--numbers') }), 1);
        })`);
        const { view, cover, words, cancel } = await boxes();
        // The letter of a string reaches half its height above it.
        expect(cover![1], JSON.stringify({ withSong, cover, first })).toBeLessThan(first - 8);
        expect(words![0]).toBeGreaterThan(view![0]!);
        expect(Math.max(words![1]!, cancel![1]!)).toBeLessThanOrEqual(cover![1]!);
        await page.press('Cancel');
        await page.until(`studio.status.state === 'stopped'`);
      }
    }, 90_000);

    it.each([[390, 844], [844, 390]] as [number, number][])('it covers the whole of a pedal without strings at %i × %i', async (...size) => {
      await play(size);
      for (const pane of ['sounds', 'sliders', 'board']) {
        await wait(pane);
        const { view, cover } = await boxes();
        expect(cover, pane).toEqual(view);
        await page.press('Cancel');
        await page.until(`studio.status.state === 'stopped'`);
      }
    }, 90_000);
  });

  it.each([LARGE, [1366, 640], [820, 1180]] as [number, number][])('has the strings of the first screen at %i × %i where they are played', async (...size) => {
    await play(size);
    const played = await page.evaluate<number[]>(`Promise.all([import('/src/ui/play/neckShape.ts'), import('/src/ui/controls/index.ts')]).then(([{ neckShape, stringY }, { lengthOf }]) => {
      const canvas = document.querySelector('canvas.neck');
      const { top, width, height } = canvas.getBoundingClientRect();
      const shape = neckShape(width, height, { nut: lengthOf(canvas, '--nut'), band: 26, below: lengthOf(canvas, '--numbers') });
      return [1, 2, 3, 4, 5, 6].map((string) => top + stringY(shape, string));
    })`);
    await page.evaluate('void (window.leaving = true)');
    await page.send('Page.reload');
    await page.until('!window.leaving && document.querySelector(".start-button")');
    await page.rest();
    const first = await page.evaluate<number[]>(`[...document.querySelectorAll('.start-strings line')].map((line) => (({ top, bottom }) => (top + bottom) / 2)(line.getBoundingClientRect()))`);
    expect(Math.max(...first.map((y, i) => Math.abs(y - played[i]!)))).toBeLessThan(5);
  }, 60_000);

  describe('What is to be said about a sound', () => {
    const LINE = '.sound-title .sound-state';
    const NOW = 'studio.view.project.tracks.find(({ id }) => id === studio.view.armed).patch';
    const tone = () => page.evaluate<number>(`Math.round(${NOW}.macros[0] * 100)`);
    /** As if somebody had moved the first slider. */
    const turn = async (value = 0.21) => {
      await page.evaluate(`void ['setMacro', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, index: 0, value: ${value} }))`);
      await page.rest();
    };
    const choose = async (name: string) => {
      await page.evaluate(`void [...document.querySelectorAll('.sound-tile')].find((one) => one.innerText.startsWith('${name}')).click()`);
      await page.rest();
    };

    it.each(EVERYWHERE)('says at %i × %i%s that a stand-in is heard for a recording that Roadie does not have, and what the sound is for', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      await page.until(`document.querySelector('${LINE} .sound-blurb b')`, 8000);
      // Nothing can be done about it, so nothing is to be pressed and the sound is described as ever.
      const words = /^(You hear a stand-in|Stand-in)\. /;
      expect(await page.text(LINE)).toMatch(words);
      expect((await page.text(LINE))!.replace(words, '')).toBe(await page.evaluate<string>(`${NOW}.blurb`));
      expect(await page.has(`${LINE} .button`)).toBe(false);
      expect(await isWhole(LINE)).toBe(true);
      // The narrowest phone has the first three lines of it.
      expect((await crowded('.sound-title')).filter((one) => width > 320 || !one.endsWith(' is cut'))).toEqual([]);
    }, 60_000);

    it.each(EVERYWHERE)('says at %i × %i%s that a recording did not arrive, and asks for it again', async (width, height, beside) => {
      await playCutOff([width, height]);
      await besideRoadie(beside);
      await page.until(`document.querySelector('${LINE} .button')`, 8000);
      expect(await page.text(LINE)).toContain('You hear a stand-in.');
      expect(await isWhole(`${LINE} .button`)).toBe(true);
      expect(await crowded('.sound-title')).toEqual([]);
      await page.evaluate(`void (window.states = [], studio.subscribe(() => states.push([...studio.instruments.values()].map(({ state }) => state).join())))`);
      await page.tap(`${LINE} .button`);
      await page.until('states.some((one) => one.includes("loading"))', 4000);
      await page.until(`document.querySelector('${LINE} .button')`, 8000);
    }, 60_000);

    it.each([
      ['does not have', play, (name: string) => `Roadie does not have the ${name} recording here.`],
      ['could not fetch', playCutOff, (name: string) => `The ${name} recording did not arrive. You hear a stand-in.`],
    ] as const)('names the recording that Roadie %s, and marks its sounds in the list without making their rows higher', async (_, begin, words) => {
      await begin(LARGE);
      await page.until(`document.querySelector('${LINE}')?.innerText.includes('stand-in')`, 8000);
      const name = await page.evaluate<string>(`studio.catalog.instruments.find(({ id }) => id === ${NOW}.layers.map(({ voice }) => voice.instrument).find(Boolean)).name`);
      expect(await page.evaluate(`(({ title, innerText }) => title + innerText)(document.querySelector('${LINE}'))`)).toContain(words(name));
      expect(await page.text('.sound-tile[aria-pressed="true"] small')).toBe('Stand-in');
      const heights = await page.evaluate<number[]>(`[...new Set([...document.querySelectorAll('.sound-tile')].map((one) => one.offsetHeight))]`);
      // As high as a name in two lines, and no higher.
      expect(Math.max(...heights)).toBeLessThanOrEqual(52);
    }, 60_000);

    it.each<[number, number]>([[1440, 900], [1440, 789], [1366, 768], [1280, 720], [1180, 820]])('keeps two lines of words at %i × %i clear of the name above them and of the pedalboard', async (...size) => {
      await play(size);
      await page.until(`document.querySelector('${LINE} .sound-blurb b')`, 8000);
      await put('board/pedals', 'playShows', 'board');
      const [lines, above, below] = await page.evaluate<number[]>(`(() => {
        const words = document.createRange();
        words.selectNodeContents(document.querySelector('${LINE} > span'));
        const { top, bottom } = words.getBoundingClientRect();
        const [name, board] = ['.patch-display h1', '.board'].map((one) => document.querySelector(one).getBoundingClientRect());
        return [new Set([...words.getClientRects()].map((line) => Math.round(line.top))).size, top - name.bottom, board.top - bottom];
      })()`);
      expect(lines).toBe(2);
      expect([above, below].map((gap) => gap! >= 4)).toEqual([true, true]);
    }, 60_000);

    it.each<[number, number]>([[390, 844], [360, 740], [320, 720], [320, 568]])('keeps three lines of words at %i × %i clear of the pedalboard below them', async (...size) => {
      await play(size);
      await page.until(`document.querySelector('${LINE} .sound-blurb b')`, 8000);
      await page.evaluate(`document.querySelector('.mobile-nav [data-value=board]').click()`);
      await page.until(`document.querySelector('.board')?.getBoundingClientRect().height > 100`, 8000);
      await page.rest();
      const [lines, below] = await page.evaluate<number[]>(`(() => {
        const line = document.querySelector('${LINE} > span');
        const words = document.createRange();
        words.selectNodeContents(line);
        const [end, board] = [words, document.querySelector('.board')].map((one) => one.getBoundingClientRect());
        // Of a fourth line nothing is seen.
        return [new Set([...words.getClientRects()].map((one) => Math.round(one.top))).size, board.top - Math.min(end.bottom, line.getBoundingClientRect().bottom)];
      })()`);
      expect(lines).toBeGreaterThanOrEqual(3);
      expect(below).toBeGreaterThanOrEqual(4);
    }, 60_000);

    it.each<[number, number]>([[1366, 640], [1280, 593], [1536, 695]])('stands beside the arrows over the pedalboard at %i × %i, which needs the height, and the arrows stay where they are', async (...size) => {
      await play(size);
      await page.until(`document.querySelector('${LINE} .sound-blurb b')`, 8000);
      const place = (selector: string) => page.evaluate<Record<'left' | 'top' | 'right' | 'bottom', number>>(
        `(({ left, top, right, bottom }) => ({ left, top, right, bottom }))(document.querySelector('${selector}').getBoundingClientRect())`);
      const [arrows, usual] = [await place('.sound-steps'), await place('.sound-title')];
      await put('board/pedals', 'playShows', 'board');
      expect(await place('.sound-steps')).toEqual(arrows);
      const [title, words, track] = [await place('.sound-title'), await place(LINE), await place('.track-menu')];
      expect(usual.bottom - title.bottom).toBeGreaterThanOrEqual(14);
      expect([words.left > arrows.right, track.left >= words.right]).toEqual([true, true]);
      expect(await crowded('.sound-title')).toEqual([]);
      await page.evaluate(`void studio.dispatch({ type: 'renameTrack', track: studio.view.armed, name: 'The second guitar on the left' })`);
      await plain();
      await turn();
      expect([await isWhole(`${LINE} .button:first-of-type`), await isWhole(`${LINE} .button:last-of-type`)]).toEqual([true, true]);
      expect(await crowded('.sound-title')).toEqual(['The second guitar on the left, 1 of 1 is cut']);
      const middles = await page.evaluate<number[]>(`[...document.querySelectorAll('${LINE} > span, ${LINE} .button, .track-menu')]
        .map((one) => (({ top, bottom }) => (top + bottom) / 2)(one.getBoundingClientRect()))`);
      expect(Math.max(...middles) - Math.min(...middles)).toBeLessThanOrEqual(1);
    }, 60_000);

    it('stands in the only line of the name beside Roadie at 1600 × 690, where the choice for echo and space has its place below the units', async () => {
      await play([1600, 690]);
      await besideRoadie(' beside Roadie');
      const top = () => page.evaluate<number>(`document.querySelector('.sound-steps').getBoundingClientRect().top`);
      const arrows = await top();
      await put('board/pedals', 'playShows', 'board');
      expect(await top()).toBe(arrows);
      expect(await crowded('.sound-title')).toEqual([]);
      // A second line would push the switches over the edge.
      expect(await sticksOut('.footswitch')).toBe(0);
    }, 60_000);

    it('says in the list of who recorded the instruments too which recordings are not here', async () => {
      await play(LARGE);
      const absent = `[...studio.instruments.values()].filter(({ state }) => state === 'missing')`;
      await page.until(`${absent}.length > 0`, 8000);
      await page.tap('.song-button');
      await page.evaluate(`document.querySelector('.about-sounds button').click()`);
      await page.rest();
      const all = await page.evaluate<string[]>(`[...document.querySelectorAll('.credits dd')].map((one) => one.innerText)`);
      const said = all.filter((one) => one.endsWith('This recording is not here now. You hear a stand-in.'));
      // Only what a sound has asked for is known. The others were not looked for yet.
      expect(said).toHaveLength(await page.evaluate<number>(`${absent}.length`));
      expect(said.length).toBeLessThan(all.length);
    }, 60_000);

    it.each(EVERYWHERE)('says at %i × %i%s that a sound was changed, and how to keep it or go back', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      const usual = await tone();
      const place = () => page.evaluate<number[]>(`(({ left, top }) => [left, top])(document.querySelector('.sound-steps').getBoundingClientRect())`);
      const before = await place();
      await turn();
      expect(await isWhole(`${LINE} [aria-label="Keep this sound"], ${LINE} .button:first-of-type`)).toBe(true);
      expect(await isWhole(`${LINE} .button:last-of-type`)).toBe(true);
      expect(await crowded('.sound-title')).toEqual([]);
      expect(await place()).toEqual(before);
      await page.press('Put back');
      expect([await tone(), await page.has(`${LINE}[data-says="changed"]`)]).toEqual([usual, false]);
    }, 60_000);

    it.each(EVERYWHERE)('says at %i × %i%s why nothing is heard, and ends it, however long the name of the track is', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      await page.evaluate(`void ['addTrack', 'addTrack'].forEach((type) => studio.dispatch({ type, preset: studio.catalog.patches[0].id }))`);
      const mix = (change: string) => page.evaluate(`void (() => {
        const [first, , last] = studio.view.project.tracks;
        studio.dispatch({ type: 'armTrack', track: last.id });
        studio.dispatch({ type: 'renameTrack', track: last.id, name: 'The second guitar on the left' });
        ${change}
      })()`);
      for (const [way, change] of [
        ['Unmute', `studio.dispatch({ type: 'setMix', track: last.id, mix: { ...last.mix, mute: true } })`],
        ['End solo', `studio.dispatch({ type: 'setMix', track: first.id, mix: { ...first.mix, solo: true } })`],
      ] as const) {
        await mix(change);
        await page.until(`document.querySelector('${LINE}')?.innerText.includes('This track') || document.querySelector('${LINE}')?.innerText.includes('is silent')`, 4000);
        const cut = (await crowded('.sound-title')).filter((one) => one !== 'The second guitar on the left, 3 of 3 is cut');
        expect([way, cut, await isWhole(`${LINE} .button`)]).toEqual([way, [], true]);
        await page.press(way);
        expect(await page.has(`${LINE}[data-says="unheard"]`)).toBe(false);
      }
    }, 60_000);

    it('keeps a changed sound from there, asks for its name, and says what it was made from', async () => {
      await play(LARGE);
      const name = await plain();
      await turn();
      await page.press('Keep this sound');
      expect(await page.text('.naming')).toContain('Name');
      const kept = () => page.evaluate<string[]>('studio.view.mySounds.map(({ name }) => name)');
      const [first] = await kept();
      await page.type('Rubbish');
      await page.key('Escape');
      expect([await page.has('.naming'), await kept()]).toEqual([false, [first]]);
      expect(await page.text(LINE)).toBe(`Made from ${name}.`);
      await turn(0.9);
      await page.press('Save changes');
      expect([await page.has('.naming'), await kept(), await page.has(`${LINE}[data-says="changed"]`)]).toEqual([false, [first], false]);
    }, 60_000);

    it.each<[number, number]>([LARGE, [1180, 720], [820, 1180], PHONE, [320, 640], [844, 390]])('offers at %i × %i to put changes back that another sound took the place of', async (...size) => {
      await play(size);
      await turn();
      const other = await page.evaluate<string>(`[...document.querySelectorAll('.sound-tile[aria-pressed="false"] b')][0].innerText`);
      for (const away of [() => choose(other), () => page.tap('.sound-steps button:last-child')]) {
        await away();
        expect(await page.text('.sound-title h1')).not.toBe('Velvet Room');
        expect(await isWhole(`${LINE} .button`)).toBe(true);
        expect(await crowded('.sound-title')).toEqual([]);
        await page.press('Put them back');
        expect([await page.text('.sound-title h1'), await tone()]).toEqual(['Velvet Room', 21]);
      }
      // Undo has brought them back already, and an unchanged sound leaves nothing behind.
      await choose(other);
      await page.evaluate("void studio.dispatch({ type: 'undo' })");
      await page.rest();
      expect(await page.has(`${LINE}[data-says="lost"]`)).toBe(false);
      await page.press('Put back');
      await choose(other);
      expect(await page.has(`${LINE}[data-says="lost"]`)).toBe(false);
    }, 60_000);

    it('offers them while one looks further along the list, but not in another song', async () => {
      await play(LARGE);
      await turn();
      const next = () => page.tap('.sound-steps button:last-child');
      await next();
      await next();
      await page.press('Put them back');
      expect([await page.text('.sound-title h1'), await tone()]).toEqual(['Velvet Room', 21]);
      await next();
      // Back at the sound that every new song begins with.
      await page.tap('.sound-steps button:first-child');
      expect(await page.has(`${LINE}[data-says="lost"]`)).toBe(true);
      const track = await page.evaluate('studio.view.armed');
      await page.evaluate("studio.replaceSong({ type: 'newProject', template: 'justPlay' })");
      await page.rest();
      expect([await page.evaluate('studio.view.armed'), await page.text('.sound-title h1')]).toEqual([track, 'Velvet Room']);
      expect(await page.has(`${LINE}[data-says="lost"]`)).toBe(false);
    }, 60_000);

    it.each(EVERYWHERE)('has room at %i × %i%s for the descriptions of the sounds', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      await plain();
      expect(await isWhole(LINE)).toBe(true);
      const [all, cut] = await page.evaluate<number[]>(`(() => {
        const line = document.querySelector('.sound-title .sound-blurb');
        const isCut = (one) => one.scrollHeight > one.clientHeight + 3 || one.scrollWidth > one.clientWidth + 1;
        const { patches } = studio.catalog;
        return [patches.length, patches.filter(({ blurb }) => (line.textContent = blurb, isCut(line) || isCut(line.parentElement))).length];
      })()`);
      expect(all).toBeGreaterThan(100);
      // The narrowest phone has the first three lines of each.
      expect(cut!).toBeLessThanOrEqual(width === 320 ? all! / 2 : width === 390 ? 2 : 0);
    }, 60_000);

    it.each([...EVERYWHERE, [640, 360, ''], [568, 320, '']] as [number, number, string][])('says at %i × %i%s what to play in the song', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      const hints = await page.evaluate<string[]>(`(async () => {
        const { playableSongs, playPart } = await import('/src/ui/play/songs.ts');
        // Otherwise it says first what is on its way or not here.
        const ready = new Map(studio.catalog.instruments.map(({ id }) => [id, { state: 'ready' }]));
        Object.defineProperty(studio, 'instruments', { get: () => ready });
        const cut = [];
        for (const song of playableSongs(studio.catalog).filter((_, i) => i % 10 === 0)) {
          playPart(studio, song, 0);
          await new Promise((done) => requestAnimationFrame(() => setTimeout(done)));
          const { hint } = song.parts[0];
          const isWhole = (one) => one.innerText === hint && one.getClientRects().length > 0 && one.scrollHeight <= one.clientHeight + 1 && one.scrollWidth <= one.clientWidth + 1;
          if (![...document.querySelectorAll('.pinned > p, .sound-title .sound-hint')].some(isWhole)) cut.push(hint);
        }
        return cut;
      })()`);
      expect(hints).toEqual([]);
      // Where it stands beside the song, the line below the name still says what the sound is for.
      expect(await page.has('.sound-title .sound-blurb')).toBe(await page.has('.pinned > p'));
    }, 60_000);

    it.each<[number, number]>([LARGE, [1180, 720], [820, 1180]])('tells a guest at %i × %i whose track it is, and does not offer what they cannot do', async (...size) => {
      const host = new PretendHost();
      page = await look.guest({ host, size });
      await page.evaluate("import('/src/ui/selection.ts').then((it) => it.setSelection({ view: 'play' }))");
      await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => playPart(studio, playableSongs(studio.catalog)[0], 0))`);
      await page.evaluate(`void studio.dispatch({ type: 'armTrack', track: ${host.host.track} })`);
      await page.rest();
      expect(await page.text(LINE)).toBe('Mira’s track. You can look, not change.');
      expect(await crowded('.sound-title')).toEqual([]);
      const live = () => page.evaluate<string[]>(`[...document.querySelectorAll('.pinned button, .sound-steps button, .sound-tile, .macros [role=slider], .macros button')]
        .filter((one) => !one.disabled && one.ariaDisabled !== 'true').map((one) => one.ariaLabel || one.innerText)`);
      expect(await live()).toEqual([]);
      // They can be read, by whoever cannot see them as well.
      expect(await page.evaluate(`document.querySelectorAll('.macros [role=slider][aria-valuenow]').length`)).toBe(6);
      expect(await page.has('.macros[inert]')).toBe(false);
      await page.evaluate(`void studio.dispatch({ type: 'armTrack', track: ${host.me.track} })`);
      await page.rest();
      expect((await live()).length).toBeGreaterThan(10);
      expect(await page.has('.pinned')).toBe(true);
      expect(await page.text(LINE)).not.toContain('You can look');
    }, 60_000);

    it.each<[number, number]>([LARGE, [820, 1180]])('lets a guest at %i × %i read the pedalboard of somebody else, and offers nothing that they cannot do', async (...size) => {
      const host = new PretendHost();
      page = await look.guest({ host, size });
      await page.evaluate("import('/src/ui/selection.ts').then((it) => it.setSelection({ view: 'play' }))");
      await page.evaluate("import('/src/ui/board/pedals.ts').then((it) => it.playShows.set('board'))");
      await page.evaluate(`void studio.dispatch({ type: 'armTrack', track: ${host.host.track} })`);
      await page.until('document.querySelector(".board-unit")');
      await page.rest();
      const live = () => page.evaluate<string[]>(`[...document.querySelectorAll('.board-units :is(button, [role=slider])')]
        .filter((one) => !one.matches(':disabled') && one.ariaDisabled !== 'true').map((one) => one.ariaLabel || one.innerText)`);
      // Where the gear comes from can be read, which changes nothing. No key presses a footswitch, so none is shown.
      expect(await live()).toEqual(['Info about the rig']);
      expect(await page.evaluate(`[...document.querySelectorAll('.board .footswitch')].filter((one) => one.querySelector('kbd') || /key/.test(one.ariaLabel)).length`)).toBe(0);
      await page.evaluate(`document.querySelector('.board-amp-info').scrollIntoView({ block: 'center', inline: 'center' })`);
      await page.tap('.board-amp-info');
      expect(await page.evaluate<number>(`document.querySelectorAll('.rig-popover h3').length`)).toBe(3);
      // The Showroom does not open in a session, so nothing leads there.
      expect(await page.evaluate<string[]>(`[...document.querySelectorAll('.rig-popover button')].map((one) => one.innerText)`)).toEqual([]);
      const [above, below] = await page.evaluate<[above: number, below: number]>(`(() => {
        const panel = document.querySelector('.rig-popover').getBoundingClientRect();
        const ends = [...document.querySelectorAll('.rig-popover a')].map((one) => one.getBoundingClientRect().bottom);
        return [document.querySelector('.rig-popover h3').getBoundingClientRect().top - panel.top, panel.bottom - Math.max(...ends)];
      })()`);
      expect(below).toBeGreaterThanOrEqual(above);
      await page.key('Escape');
      expect(await page.evaluate(`document.querySelectorAll('.board-units [role=slider][aria-valuenow]').length`)).toBeGreaterThan(10);
      expect(await page.has('.board [inert]')).toBe(false);
      // Nor do the keys of the footswitches ask the host for what is refused.
      const asked = host.of('wish').length;
      for (const key of ['1', '3', '6']) await page.key(key);
      await page.rest();
      expect(host.of('wish').length).toBe(asked);
      await page.evaluate(`void studio.dispatch({ type: 'armTrack', track: ${host.me.track} })`);
      await page.rest();
      expect((await live()).length).toBeGreaterThan(15);
      await page.key('3');
      await expect.poll(() => host.of('wish').length).toBeGreaterThan(asked);
    }, 60_000);
  });

  describe('The shelf of sounds', () => {
    const CURRENT = '.sound-tile[data-current]';
    const name = () => page.text('.sound-title h1');
    const kind = () => page.text('.sound-picker [aria-checked="true"]');
    /** Opens a kind of sounds, wherever its word stands in the line. */
    const open = async (words: string) => {
      await page.evaluate(`void [...document.querySelectorAll('.sound-picker > .chooser button')].find((one) => one.innerText === '${words}').click()`);
      await page.rest();
    };

    it.each(EVERYWHERE)('has one way to the search at %i × %i%s, which leaves the shelf as it was', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      const before = await kind();
      const ways = await page.evaluate<number>(`[...document.querySelectorAll('button')].filter((one) => one.getClientRects().length && one.innerText.trim() === 'Which song?').length`);
      expect(ways).toBe(1);
      await page.press('Which song?');
      expect(await isWhole('.song-field input')).toBe(true);
      await page.key('Escape');
      expect(await page.has('.song-search')).toBe(false);
      expect(await page.evaluate('document.activeElement.innerText.trim()')).toBe('Which song?');
      expect(await kind()).toBe(before);
    }, 60_000);

    it.each(EVERYWHERE.filter(([, , beside]) => beside))('has another sound in reach at %i × %i%s', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      const isInSight = await page.has(CURRENT);
      if (!isInSight) await page.press('All sounds');
      const [one, others] = isInSight ? [CURRENT, '.sound-tile'] : ['.song-results [data-current]', '.song-results [role=option]'];
      expect(await isWhole(one)).toBe(true);
      const next = await page.evaluate<string>(`(() => {
        const all = [...document.querySelectorAll('${others}')];
        const next = all[all.findIndex((it) => it.matches('${one}')) + 1];
        next.setAttribute('data-next', '');
        return next.querySelector('b').innerText;
      })()`);
      await page.tap('[data-next]');
      expect(await name()).toBe(next);
    }, 60_000);

    it.each(EVERYWHERE)('has its kinds in one line at %i × %i%s, and the one that is on in sight', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      if (!(await page.has('.sound-picker > .chooser'))) return expect(await page.has('.sound-ways')).toBe(true);
      const lines = await page.evaluate<number>(`new Set([...document.querySelectorAll('.sound-picker > .chooser button')].map((one) => Math.round(one.getBoundingClientRect().top))).size`);
      expect(lines).toBe(1);
      for (const type of ['drums', 'guitar', 'keys']) {
        await page.evaluate(`void ['setPreset', 'endGesture'].forEach((it) => studio.dispatch({ type: it, track: studio.view.armed, preset: studio.catalog.patches.filter(({ category }) => category === '${type}').at(-1).id }))`);
        await page.rest();
        expect((await kind())!.toLowerCase()).toBe(type);
        expect(await isWhole('.sound-picker [aria-checked="true"]')).toBe(true);
        // Also when an arrow or a song has brought one from beyond the edge of the list. A low window moves as a whole.
        if (height > 379) expect(await isWhole(`${CURRENT} b`)).toBe(true);
      }
    }, 60_000);

    it.each(EVERYWHERE)('has every name whole at %i × %i%s, whatever is on', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      if (!(await page.has('.sound-picker > .chooser'))) return;
      const cut = await page.evaluate<string[]>(`(async () => {
        const cut = [];
        for (const kind of document.querySelectorAll('.sound-picker > .chooser button')) {
          kind.click();
          await new Promise((done) => requestAnimationFrame(() => setTimeout(done, 20)));
          for (const one of document.querySelectorAll('.sound-shelf :is(b, .row-text)')) {
            if (one.scrollWidth > one.clientWidth + 1 || one.scrollHeight > one.clientHeight + 4) cut.push(one.innerText);
          }
        }
        return cut;
      })()`);
      expect(cut).toEqual([]);
    }, 60_000);

    it.each<[number, number, number]>([[1536, 864, 8], [1180, 720, 6], [820, 1180, 6], [390, 844, 5], [844, 390, 4]])('has its stations in sight at %i × %i, at least %i of them, and one step back to them', async (width, height, least) => {
      await play([width, height]);
      await open('Roadie Radio');
      const inSight = await page.evaluate<number>(`(() => {
        const { top, bottom } = document.querySelector('.sound-shelf').getBoundingClientRect();
        return [...document.querySelectorAll('.stations button')].filter((one) => {
          const box = one.getBoundingClientRect();
          return box.top >= top - 1 && box.bottom <= bottom + 1;
        }).length;
      })()`);
      expect(inSight).toBeGreaterThanOrEqual(least);
      const station = await page.text('.stations button:nth-child(2) b');
      await page.tap('.stations button:nth-child(2)');
      expect(await page.text('.station b')).toBe(station);
      expect(await page.evaluate('document.activeElement.innerText')).toBe('All stations');
      await page.tap('.all-stations');
      expect(await page.evaluate(`document.activeElement.querySelector('b').innerText`)).toBe(station);
    }, 60_000);

    it('leads the arrows beside the name round the station that is open', async () => {
      await play(LARGE);
      await open('Roadie Radio');
      await page.tap('.stations button:nth-child(3)');
      const sounds = await page.evaluate<string[]>(`[...new Set([...document.querySelectorAll('.along-sounds .sound-tile b')].map((one) => one.innerText))]`);
      await page.tap('.along-sounds .sound-tile');
      const heard = [await name()];
      for (let i = 0; i < sounds.length; i++) {
        await page.press('Next sound');
        heard.push(await name());
      }
      expect(heard).toEqual([...sounds, sounds[0]]);
      expect(await page.has('.along-sounds .sound-tile[data-current]')).toBe(true);
    }, 60_000);

    it('is one stop for the Tab key, and its arrows go from sound to sound without leaving the track', async () => {
      await play(LARGE);
      await page.evaluate(`void ['addTrack', 'addTrack'].forEach((type) => studio.dispatch({ type, preset: studio.catalog.patches[0].id }))`);
      await page.rest();
      const stops = () => page.evaluate<number>(`document.querySelectorAll('.sound-tiles button:not([tabindex="-1"])').length`);
      expect(await stops()).toBe(1);
      const armed = await page.evaluate<number>('studio.view.armed');
      await page.tap(CURRENT);
      const focused = () => page.evaluate<string>(`document.activeElement.querySelector('b')?.innerText`);
      const names = await page.evaluate<string[]>(`[...document.querySelectorAll('.sound-tile b')].map((one) => one.innerText)`);
      await page.key('ArrowRight');
      expect(await focused()).toBe(names[1]);
      await page.key('ArrowDown');
      expect(await focused()).toBe(names[4]);
      await page.key('Enter');
      expect(await name()).toBe(names[4]);
      expect(await page.evaluate('studio.view.armed')).toBe(armed);
      expect(await stops()).toBe(1);
    }, 60_000);

    it('keeps the arrows on the buttons of My sounds as well, but not in a field that opens from them', async () => {
      await play(LARGE);
      await page.evaluate(`void ['addTrack', 'addTrack'].forEach((type) => studio.dispatch({ type, preset: studio.catalog.patches[0].id }))`);
      await page.evaluate(`import('/src/ui/play/lately.ts').then((it) => void it.lately.set(studio.catalog.patches.slice(3, 9).map(({ id }) => id)))`);
      await open('My sounds');
      await page.press('Keep this sound');
      await page.key('Enter');
      const own = await name();
      const played = await page.evaluate<string[]>(`[...document.querySelectorAll('[aria-label="Played lately"] .sound-tile b')].map((one) => one.innerText)`);
      await page.tap('[aria-label="Played lately"] .sound-tile');
      const armed = await page.evaluate<number>('studio.view.armed');
      const from = async (button: string, key: string) => {
        await page.evaluate(`void [...document.querySelectorAll('.mine button')].find((one) => (one.ariaLabel || one.innerText.trim()) === ${quoted(button)}).focus()`);
        await page.key(key);
        return page.evaluate<string>(`document.activeElement.querySelector('b')?.innerText ?? document.activeElement.innerText.trim()`);
      };
      expect(await from('Keep this sound', 'ArrowRight')).toBe(own);
      expect(await from('Keep this sound', 'ArrowDown')).toBe(played[0]);
      expect(await from('Keep this sound', 'ArrowUp')).toBe('Keep this sound');
      expect(await from(`More for ${own}`, 'ArrowRight')).toBe(played[0]);
      expect(played).toContain(await from(`More for ${own}`, 'ArrowDown'));
      expect(played.slice(-3)).toContain(await from('Back up or move sounds', 'ArrowUp'));
      expect(await from(`More for ${own}`, 'Home')).toBe(own);
      expect(await page.evaluate('studio.view.armed')).toBe(armed);
      await page.press(`More for ${own}`);
      await page.press('Rename');
      await page.key('ArrowLeft');
      expect(await page.evaluate('document.activeElement.matches(".popover input")')).toBe(true);
    }, 60_000);

    it.each<[number, number]>([LARGE, [1180, 720], [820, 1180], PHONE, [320, 640], [844, 390]])('begins My sounds at %i × %i with what one can do there, and has what was played lately', async (...size) => {
      await play(size);
      const first = await plain();
      await page.evaluate(`import('/src/ui/play/lately.ts').then((it) => void it.lately.set(studio.catalog.patches.slice(3, 9).map(({ id }) => id)))`);
      await open('My sounds');
      expect(await isWhole('.shelf-empty p')).toBe(true);
      expect(await isWhole('.shelf-empty .button')).toBe(true);
      await page.press('Keep this sound');
      // The new one waits for a name of its own.
      expect(await isWhole('.popover input')).toBe(true);
      await page.key('Enter');
      expect(await page.evaluate(`document.querySelector('.mine button').innerText.trim()`)).toBe('Save changes');
      expect(await page.evaluate('studio.view.mySounds.length')).toBe(1);
      expect(await name()).toContain(first);
      const lately = await page.evaluate<string[]>(`[...document.querySelectorAll('[aria-label="Played lately"] .sound-tile b')].map((one) => one.innerText)`);
      expect(lately).toEqual(await page.evaluate('studio.catalog.patches.slice(3, 9).map(({ name }) => name)'));
    }, 60_000);

    it('shows Roadie itself on what leads to it, here and in the search', async () => {
      await play(LARGE);
      const shows = (selector: string) => page.evaluate<number[]>(`['.pick', '.icon'].map((what) => document.querySelector('${selector}').querySelectorAll(what).length)`);
      await open('My sounds');
      expect([await page.text('.shelf-empty .button:last-child'), await shows('.shelf-empty .button:last-child')]).toEqual(['Sound design', [1, 0]]);
      await put('play/songs', 'isSearching', true);
      await page.type('zz');
      expect([await page.text('.ask-for-song'), await shows('.ask-for-song')]).toEqual([expect.stringContaining('Ask for it'), [1, 0]]);
      expect(await crowded('.song-results')).toEqual([]);
    }, 60_000);

    it('has the focus on the way back after a sound was deleted, and on the sound once it is back', async () => {
      await play(LARGE);
      await plain();
      await open('My sounds');
      await page.press('Keep this sound');
      await page.key('Enter');
      const own = await name();
      await page.press(`More for ${own}`);
      await page.press('Delete').catch(() => page.tap('.menu .row[data-danger]'));
      expect(await page.evaluate('document.activeElement.innerText.trim()')).toBe(`Put back ${own}`);
      await page.press(`Put back ${own}`);
      expect(await page.evaluate(`document.activeElement.querySelector('b').innerText`)).toBe(own);
      expect(await page.evaluate('studio.view.mySounds.length')).toBe(1);
    }, 60_000);

    it('keeps everything about files in one sheet, which asks before it adds, and says what is wrong', async () => {
      await play(LARGE);
      await open('My sounds');
      await page.press('Back up or move sounds');
      expect(await isWhole('.sheet')).toBe(true);
      const give = async (text: string) => {
        await page.evaluate(`(() => {
          const files = new DataTransfer();
          files.items.add(new File([${JSON.stringify(text)}], 'x.json', { type: 'application/json' }));
          const input = document.querySelector('.sheet input[type=file]');
          input.files = files.files;
          input.dispatchEvent(new Event('change', { bubbles: true }));
        })()`);
        await page.rest();
      };
      await give('not a file of ours');
      expect(await page.text('.sheet [role=status]')).toContain('This is not a file from Roadie.');
      const count = () => page.evaluate<number>('studio.view.mySounds.length');
      const text = await page.evaluate<string>(`JSON.stringify({ version: 1, input: studio.view.input, sounds: [{ ...studio.view.project.tracks[0].patch, id: 'x-1', name: 'From a file' }] })`);
      await give(text);
      expect(await page.text('.sheet .copy-question p')).toBe('Add 1 sound? Your MIDI settings are replaced.');
      expect(await count()).toBe(0);
      await page.press('Add');
      expect(await count()).toBe(1);
      expect(await page.has('.sheet')).toBe(false);
    }, 60_000);

    it('has the recordings on their way of both sounds that the arrows lead to, also round My sounds and a station', async () => {
      await play(LARGE);
      /** Recordings of these two that nobody has asked for yet, and how many they have. */
      const beside = () =>
        page.evaluate<[missing: string[], all: number]>(`import('/src/ui/play/shelves.ts').then(({ recordingsIn, shownSounds, soundAfter }) => {
          const { patch } = studio.view.project.tracks.find(({ id }) => id === studio.view.armed);
          const sounds = [...studio.view.mySounds, ...studio.catalog.patches];
          const both = [1, -1].map((step) => soundAfter(patch, step, shownSounds.get(), studio));
          const recordings = both.flatMap((id) => recordingsIn(sounds.find((one) => one.id === id)));
          return [recordings.filter((id) => !studio.instruments.has(id)), recordings.length];
        })`);
      const goRound = async (steps: number) => {
        let all = 0;
        for (let step = 0; step < steps; step++) {
          await expect.poll(async () => (await beside())[0], { message: (await name()) ?? '' }).toEqual([]);
          all += (await beside())[1];
          await page.press('Next sound');
        }
        return all;
      };
      // One of every kind, as somebody may have played them lately.
      await page.evaluate(`Promise.all(['play/lately', 'play/shelves'].map((file) => import('/src/ui/' + file + '.ts'))).then(([{ lately }, { KINDS, recordingsIn }]) =>
        void lately.set(KINDS.flatMap((kind) => studio.catalog.patches.find((one) => one.category === kind && recordingsIn(one).length > 0)?.id ?? [])))`);
      await open('My sounds');
      await page.tap('[aria-label="Played lately"] .sound-tile');
      expect(await goRound(4)).toBeGreaterThan(4);
      await open('Roadie Radio');
      await page.evaluate(`document.querySelector('.stations [data-id=gloriana-blues-radio]').click()`).then(page.rest);
      await page.tap('.along-sounds .sound-tile');
      expect(await goRound(4)).toBeGreaterThan(4);
    }, 60_000);

    it('has no fold beside the name on a phone, which would hide nothing there', async () => {
      await play(PHONE);
      expect(await page.evaluate(`[...document.querySelectorAll('.sound-title button')].filter((one) => /collapse|fold|hide/i.test(one.ariaLabel ?? one.title)).length`)).toBe(0);
    }, 60_000);
  });

  describe('The line over the neck', () => {
    const STATE = '.surface-bar .guitar-button';

    it.each(EVERYWHERE)('says at %i × %i%s whether the own instrument is there, and leads to its settings', async (width, height, beside) => {
      await play([width, height], '?guitar=denied');
      await pedal('play');
      await besideRoadie(beside);
      for (const tab of ['neck', 'keys', 'learn']) {
        await put('frame/state', 'surface', tab);
        expect([tab, await isWhole(STATE), await page.text(STATE)]).toEqual([tab, true, expect.stringContaining('MIDI is blocked')]);
        expect(await page.evaluate(`document.querySelector('${STATE}').ariaLabel`)).toBe('MIDI is blocked by the browser. Allow it. MIDI settings.');
        expect([tab, await crowded()]).toEqual([tab, []]);
      }
      await page.tap(STATE);
      expect(await page.text('[role=dialog] h2')).toBe('MIDI controller');
    }, 60_000);

    it.each([
      ...EVERYWHERE, [360, 740, ''], [740, 360, ''], [568, 320, ''], [960, 720, ' beside Roadie'], [800, 600, ' beside Roadie'],
    ] as [number, number, string][])('has a place for the name of a chord at %i × %i%s', async (width, height, beside) => {
      await play([width, height]);
      await pedal('play');
      await besideRoadie(beside);
      for (const tab of ['neck', 'keys']) for (const isTyping of width < 800 || height < 560 ? [false] : [false, true]) {
        await put('frame/state', 'surface', tab);
        await put('frame/state', 'typing', isTyping);
        for (const [name, keys] of [['C/E', [52, 55, 60]], ['C#maj7/F', [53, 60, 61]], ['F#maj7(no3)/C#', [49, 53, 54]]] as [string, number[]][]) {
          expect([tab, isTyping, name, await strike(name, keys)]).toEqual([tab, isTyping, name, []]);
        }
        // Two lines at most, or there would be nothing left of the strings in a low window.
        expect(await page.evaluate(`document.querySelector('.surface-bar').offsetHeight`)).toBeLessThanOrEqual(104);
      }
    }, 60_000);

    it.each([
      ['jamstik', 'Jamstik MIDI OUT is ready', true],
      ['keyboard', 'Pretend keyboard is ready', true],
      ['none', 'No MIDI controller yet. Plug one in, or tap below.', false],
      ['busy', 'MIDI is busy in another program. Close it there.', false],
    ])('has the same words for "%s" over the neck, the keys and a lesson, in one line', async (guitar, words, isThere) => {
      await play(LARGE, `?guitar=${guitar}`);
      for (const tab of ['neck', 'keys', 'learn']) {
        await put('frame/state', 'surface', tab);
        await page.until(`document.querySelector('${STATE}')?.innerText.trim() === ${JSON.stringify(words)}`, 4000);
        expect(await page.has(`${STATE} .lamp[data-lit]`)).toBe(isThere);
        expect(await page.evaluate(`document.querySelector('${STATE}').getBoundingClientRect().height`)).toBeLessThanOrEqual(48);
      }
    }, 60_000);
  });

  describe('The neck and the keys', () => {
    /** In the page: the neck as it is drawn now. */
    const SHAPE = `Promise.all([import('/src/ui/play/neckShape.ts'), import('/src/ui/controls/index.ts'), import('/src/ui/play/Neck.tsx')])
      .then(([neck, { lengthOf }, { neckFrom }]) => {
        const canvas = document.querySelector('canvas.neck');
        const box = canvas.getBoundingClientRect();
        const place = { nut: lengthOf(canvas, '--nut'), band: 26, below: lengthOf(canvas, '--numbers'), from: neckFrom.get() };
        return { ...neck, box, shape: neck.neckShape(box.width, box.height, place) };
      })`;
    /** Touches the neck; the first fret in sight is 1. */
    const touch = async (string: number, nth: number) => {
      const [x, y] = await page.evaluate<[number, number]>(`${SHAPE}.then(({ box, shape, fretX, stringY }) =>
        [box.left + fretX(shape, shape.first + ${nth} - 1), box.top + stringY(shape, ${string})])`);
      await page.click(x, y);
    };
    const press = async (key: string, number: number, code = key) => {
      for (const type of ['rawKeyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key, code, windowsVirtualKeyCode: number });
      await page.rest();
    };

    it.each([PHONE, [320, 640] as [number, number]])('can be moved up where only a few frets fit, at %i px', async (...size) => {
      await play(size);
      await listen();
      await put('frame/state', 'surface', 'neck');
      await pedal('play');
      await touch(6, 1);
      expect(await played()).toEqual([41]);
      expect(await page.text('.surface-bar .stepper output')).toBe('Fret 1');
      await page.press('Position: more');
      await touch(6, 1);
      expect([await page.text('.surface-bar .stepper output'), await played()]).toEqual(['Fret 5', [45]]);
      expect(await written()).toEqual(expect.arrayContaining(['5', '7', '9']));
      expect(await crowded()).toEqual([]);
      await page.press('Position: less');
      await touch(6, 1);
      expect(await played()).toEqual([41]);
    }, 60_000);

    it('can be moved up by a guest on a phone, whose lamp and sound stand in the same line, and names their chords', async () => {
      page = await look.guest({ size: LARGE });
      await listen();
      /** What in the line, which has the arrows of the sound in it too, lies over something else. */
      const covered = () => page.evaluate<string[]>(`(() => {
        const all = [...document.querySelectorAll('.pocket :is(.surface-bar, .pocket-sound) button')].map((one) => [one.ariaLabel || one.innerText, one.getBoundingClientRect()]);
        return all.flatMap(([name, p], i) => all.slice(i + 1).filter(([, q]) =>
          p.left < q.right - 1 && q.left < p.right - 1 && p.top < q.bottom - 1 && q.top < p.bottom - 1).map(([other]) => name + ' over ' + other));
      })()`);
      for (const size of [PHONE, [360, 740], [320, 640], [568, 320]] as [number, number][]) {
        await put('frame/state', 'surface', 'neck');
        await page.size(...size);
        await page.until(`document.querySelector('.pocket [aria-label=Position]')`, 4000);
        for (const fret of [5, 9, 13]) {
          await page.press('Position: more');
          await touch(6, 1);
          expect([size, await page.text('.pocket .stepper output'), await played()]).toEqual([size, `Fret ${fret}`, [40 + fret]]);
          expect([size, fret, await covered()]).toEqual([size, fret, []]);
        }
        for (const [name, keys] of [['C/E', [52, 55, 60]], ['F#maj7(no3)/C#', [49, 53, 54]]] as [string, number[]][]) {
          expect([size, name, await strike(name, keys)]).toEqual([size, name, []]);
        }
        await played();
        for (let i = 0; i < 3; i++) await page.press('Position: less');
        await put('frame/state', 'surface', 'keys');
        expect([size, await covered()]).toEqual([size, []]);
        await page.press('Octave: more');
        await page.press('Octave: less');
      }
    }, 60_000);

    it('stays at the nut in the practice of a song, which counts on the first frets', async () => {
      await play(PHONE);
      await listen();
      await put('frame/state', 'surface', 'neck');
      await pedal('play');
      await page.press('Position: more');
      expect(await written()).toEqual(expect.arrayContaining(['5', '7', '9']));
      await page.tap('.song-button');
      await page.tap('.song-play-entry');
      await page.until('document.querySelector("#stage-title")');
      await page.tap('[aria-labelledby=stage-ready] .row:first-child');
      await page.until('document.querySelector("#stage-song")');
      await page.press('Start playing');
      await page.until('document.querySelector(".stage-count") && document.querySelector(".stage-run canvas.neck")');
      await page.rest();
      expect(await page.has('.stage-run .stepper')).toBe(false);
      const frets = (await written()).filter((text) => /^\d+$/.test(text));
      expect(frets).toContain('3');
      expect(frets).not.toContain('9');
    }, 60_000);

    it('has no such buttons where the frets fit', async () => {
      for (const size of [LARGE, [820, 1180], [844, 390]] as [number, number][]) {
        await play(size);
        await pedal('play');
        await put('frame/state', 'surface', 'neck');
        expect([size, await page.has('.surface-bar .stepper')]).toEqual([size, false]);
        await page.close();
      }
      await play(LARGE);
    }, 60_000);

    it.each([['keys', 0], ['neck', 0], ['neck', 3]] as [string, number][])('has every letter that plays on the %s, where it plays, with a capo at %i', async (instrument, capo) => {
      await play(LARGE);
      await listen();
      await page.evaluate(`void studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: ${capo} } })`);
      await put('frame/state', 'surface', instrument);
      // An octave lower some of them play what no guitar has.
      await put('frame/state', 'keysOctave', 3);
      expect((await written()).filter((text) => text === 'W')).toEqual([]);
      await page.press('Type to play');
      const letters = 'AWSEDFTGYHUJKOLP;';
      const places = await page.evaluate<[string, number][]>(instrument === 'neck'
        ? `${SHAPE}.then(({ shape, fretAt, stringAt }) => written.filter(([text]) => '${letters}'.includes(text))
            .map(([text, x, y]) => [text, [64, 59, 55, 50, 45, 40][stringAt(shape, y - 5) - 1] + fretAt(shape, x) + ${capo}]))`
        : `Promise.all([import('/src/ui/play/keyShape.ts'), import('/src/ui/frame/state.ts')]).then(([{ pianoKeys, keyAt }, { keysOctave }]) => {
            const { width, height } = document.querySelector('canvas.neck').getBoundingClientRect();
            const keys = pianoKeys(width, height, 26, (keysOctave.get() + 1) * 12);
            return written.filter(([text]) => '${letters}'.includes(text)).map(([text, x, y]) => [text, keyAt(keys, x, y).key]);
          })`);
      // The strings are called A, E, D and G too, at the left edge.
      const found = new Map(places.reverse());
      expect([...found.keys()].sort()).toEqual([...letters].sort());
      for (const letter of letters) {
        const code = letter === ';' ? 'Semicolon' : `Key${letter}`;
        for (const type of ['rawKeyDown', 'keyUp']) {
          await page.send('Input.dispatchKeyEvent', { type, key: letter.toLowerCase(), code, windowsVirtualKeyCode: letter === ';' ? 186 : letter.charCodeAt(0) });
        }
        expect([letter, await played()]).toEqual([letter, [found.get(letter)]]);
      }
      expect(await written()).toEqual(expect.arrayContaining(['Z', 'X', 'an octave down', 'an octave up']));
    }, 60_000);

    it.each([['a MIDI keyboard', 0], ['a MIDI keyboard', 3], ['typed letters', 0], ['typed letters', 3]] as [string, number][])('shows what %s play where a finger would play it, with a capo at %i', async (source, capo) => {
      await play(LARGE, '?guitar=keyboard');
      await listen();
      await page.evaluate(`void studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: ${capo} } })`);
      await put('frame/state', 'surface', 'neck');
      if (source === 'typed letters') {
        await put('frame/state', 'typing', true);
        await put('frame/state', 'keysOctave', 3);
        await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'g', code: 'KeyG', windowsVirtualKeyCode: 71 });
      } else await page.evaluate('void guitar.pluck(4, 3, 90, 4000)');
      const [string, fret] = await page.evaluate<number[]>(`${SHAPE}.then(async ({ shape, fretAt, stringAt, stringY }) => {
        for (const end = performance.now() + 3000; performance.now() < end; await new Promise(requestAnimationFrame)) {
          // What is written on the disc of a sounding note stands a little lower than a letter that can be typed.
          const note = written.find(([, x, y]) => x >= shape.wires[0] && Math.abs(stringY(shape, stringAt(shape, y)) + 6 - y) < 0.1);
          if (note) return [stringAt(shape, note[2]), fretAt(shape, note[1])];
        }
        return [];
      })`);
      const [sounding = 53 + capo] = await played();
      expect([64, 59, 55, 50, 45, 40][string! - 1]! + fret! + capo).toBe(sounding);
    }, 60_000);

    it.each([[0], [3]])('shows what a letter plays on the strip below the other views too, where it sounds, with a capo at %i', async (capo) => {
      await play(LARGE, '?guitar=keyboard');
      await listen();
      await page.evaluate(`void studio.dispatch({ type: 'setInput', config: { ...studio.view.input, transpose: ${capo} } })`);
      await page.evaluate("import('/src/ui/frame/state.ts').then((it) => it.showView(studio, 'arrange'))");
      await page.until(`document.querySelector('.neck-strip canvas')`, 15_000);
      await page.evaluate(`void (() => {
        window.discs = [];
        const { arc } = CanvasRenderingContext2D.prototype;
        CanvasRenderingContext2D.prototype.arc = function (x, y, radius, ...rest) {
          if (this.canvas.matches('.neck-strip canvas') && radius > 3) discs.push([x, y]);
          arc.call(this, x, y, radius, ...rest);
        };
      })()`);
      await put('frame/state', 'typing', true);
      await put('frame/state', 'keysOctave', 3);
      await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'g', code: 'KeyG', windowsVirtualKeyCode: 71 });
      await page.until('discs.length && played.length', 4000);
      const shown = await page.evaluate<number>(`import('/src/ui/play/neckShape.ts').then(({ neckShape, fretAt, stringAt }) => {
        const { width, height } = document.querySelector('.neck-strip canvas').getBoundingClientRect();
        // As NeckStrip.tsx draws it.
        const shape = neckShape(width, height, { nut: 8, band: 6, below: 6 });
        const [x, y] = discs.at(-1);
        return [64, 59, 55, 50, 45, 40][stringAt(shape, y) - 1] + fretAt(shape, x);
      })`);
      expect([shown + capo]).toEqual(await played());
    }, 60_000);

    it('is not offered for typing where there is nothing to type on, until a key is pressed', async () => {
      await play([1024, 768]);
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: true });
      await page.send('Page.reload');
      await page.until('window.studio && document.querySelector(".start-button")');
      await page.tap('.start-button');
      await page.until('!document.querySelector(".start-screen")');
      await put('frame/state', 'surface', 'keys');
      const isOffered = () => page.evaluate(`[...document.querySelectorAll('.surface-bar button')].some((one) => one.innerText.trim() === 'Type to play')`);
      expect(await isOffered()).toBe(false);
      await press('Shift', 16, 'ShiftLeft');
      expect(await isOffered()).toBe(true);
    }, 60_000);

    it.each([
      ['neck', 'Guitar neck. Touch it to play, or use the arrow keys and Enter.', [['ArrowRight', 39], ['ArrowRight', 39], ['ArrowUp', 38]], 'Fret 2, A string, B2', 47],
      ['keys', 'Piano keys. Touch them to play, or use the arrow keys and Enter.', [['ArrowRight', 39], ['ArrowRight', 39]], 'D2', 38],
    ] as const)('plays the %s from the keyboard', async (instrument, name, way, place, key) => {
      await play(LARGE);
      await listen();
      await put('frame/state', 'surface', instrument);
      await press('Tab', 9);
      await page.evaluate('document.querySelector("canvas.neck").focus()');
      await page.rest();
      expect(await page.evaluate('[document.activeElement.className, document.activeElement.tabIndex, document.activeElement.ariaLabel]')).toEqual(['neck', 0, name]);
      const armed = await page.evaluate('studio.view.armed');
      for (const [arrow, number] of way) await press(arrow, number);
      expect(await page.text('.surface [role=status]')).toBe(place);
      await page.key('Enter');
      expect(await played()).toEqual([key]);
      // The arrows are for the neck then, not for the tracks.
      expect(await page.evaluate('studio.view.armed')).toBe(armed);
    }, 60_000);

    it('leaves the keys of the app alone after a touch', async () => {
      await play(LARGE);
      await listen();
      await put('frame/state', 'surface', 'neck');
      await touch(6, 1);
      expect(await played()).toEqual([41]);
      await page.key('Enter');
      expect(await played()).toEqual([]);
    }, 60_000);

    it('tells once, after the first notes, what else a finger can do', async () => {
      const told = async () => (await written()).filter((text) => /slide|bend|strum|louder/i.test(text));
      await play(PHONE);
      await listen();
      await put('frame/state', 'surface', 'neck');
      await pedal('play');
      expect(await told()).toEqual([]);
      for (let i = 0; i < 3; i++) await touch(3, 2);
      expect(await told()).toEqual(['Slide along a string to other frets.']);
      for (let i = 0; i < 3; i++) await touch(3, 2);
      expect(await told()).toEqual(['Pull across a string to bend it.']);
      for (let i = 0; i < 3; i++) await touch(3, 2);
      expect(await told()).toEqual(['Sweep over all six to strum.']);
      for (let i = 0; i < 3; i++) await touch(3, 2);
      expect(await told()).toEqual([]);
      await pedal('sounds');
      await pedal('play');
      for (let i = 0; i < 4; i++) await touch(3, 2);
      expect(await told()).toEqual([]);
    }, 60_000);
  });

  describe('Without a track', () => {
    /** Touches the middle of the instrument, and says what that has played. */
    const touchIt = async () => {
      const [x, y] = await page.evaluate<number[]>(`(({ left, top, width, height }) => [left + width / 2, top + height / 2])(document.querySelector('.surface .neck').getBoundingClientRect())`);
      for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
      await page.rest();
      return played();
    };
    /** The song of a host that has all the tracks it can have, and none for this guest. */
    const fullSong = () => {
      const host = new PretendHost();
      host.me = { ...host.me, track: null };
      const preset = host.project.tracks[0]!.patch.id;
      while (host.project.tracks.length < 16) host.session.dispatch({ type: 'addTrack', preset });
      return host;
    };

    it.each(EVERYWHERE)('says at %i × %i%s on the neck and on the keys why they are silent, and does not pretend to play', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      await listen();
      await page.evaluate(`void studio.view.project.tracks.forEach(({ id }) => studio.dispatch({ type: 'deleteTrack', track: id }))`);
      for (const instrument of ['neck', 'keys']) {
        await put('frame/state', 'surface', instrument);
        expect([instrument, await page.text('.surface .no-sound'), await isWhole('.surface .no-sound'), await touchIt()]).toEqual([instrument, 'Add a track to hear it.', true, []]);
      }
      expect(await crowded()).toEqual([]);
      await page.press('Add a track');
      expect(await page.has('.no-sound')).toBe(false);
      await pedal('play');
      expect((await touchIt()).length).toBe(1);
    }, 60_000);

    it.each<[number, number]>([LARGE, [1180, 720], [1024, 768], [820, 1180]])('tells a guest at %i × %i why a full song has none for them, and who can change that', async (...size) => {
      const host = fullSong();
      page = await look.guest({ host, size });
      await page.evaluate("import('/src/ui/selection.ts').then((it) => it.setSelection({ view: 'play' }))");
      await page.rest();
      expect(await page.text('.no-track')).toBe('No track for you yet This song has all the 16 tracks it can have. Ask Mira to delete one.');
      expect(await page.has('.no-track button')).toBe(false);
      expect([await page.text('.surface .no-sound'), await isWhole('.surface .no-sound')]).toEqual(['There is no track for you yet.', true]);
      host.me = { ...host.me, track: host.project.tracks[3]!.id };
      host.tellPlayers();
      await page.until(`!document.querySelector('.no-track, .no-sound') && document.querySelector('.sound-title h1')`, 4000);
    }, 60_000);

    it('tells them over a lesson and on their phone as well', async () => {
      const words = 'There is no track for you yet. This song has all the 16 tracks it can have. Ask Mira to delete one.';
      page = await look.guest({ host: fullSong(), size: LARGE });
      await page.evaluate("import('/src/ui/selection.ts').then((it) => it.setSelection({ view: 'play' }))");
      await put('frame/state', 'surface', 'learn');
      expect([await page.text('.no-track-line'), await isWhole('.no-track-line p')]).toEqual([words, true]);
      expect(await page.has('.no-track-line button')).toBe(false);
      await put('frame/state', 'surface', 'neck');
      for (const size of [PHONE, [320, 640], [844, 390]] as [number, number][]) {
        await page.size(...size);
        await page.rest();
        expect([size, await page.text('.pocket .no-sound-help'), await isWhole('.pocket .no-sound-help')]).toEqual([size, words, true]);
        expect(await page.evaluate(`document.querySelector('.pocket .neck').getBoundingClientRect().height`)).toBeGreaterThan(90);
      }
    }, 60_000);
  });

  describe('Learn', () => {
    const SIDEWAYS: [number, number] = [844, 390];
    const learn = async (size: [number, number], query = '') => {
      await play(size, query);
      await listen();
      await put('frame/state', 'surface', 'neck');
      await pedal('play');
      await page.press('Learn');
      await page.until('document.querySelector(".practice button")');
      await page.rest();
    };
    /** The marks of the chart that a finger cannot reach, because they lie outside or below something. */
    const hidden = (): Promise<string[]> =>
      page.evaluate(`[...document.querySelectorAll('.practice button')].filter((one) => {
        const { left, top, right, bottom } = one.querySelector('b').getBoundingClientRect();
        const x = (left + right) / 2, y = (top + bottom) / 2;
        return left < 0 || top < 0 || right > innerWidth || bottom > innerHeight || !one.contains(document.elementFromPoint(x, y));
      }).map((one) => one.ariaLabel)`);
    const boxes = (...selectors: string[]): Promise<number[][]> =>
      page.evaluate(`${JSON.stringify(selectors)}.map((selector) => {
        const { left, top, width } = document.querySelector(selector).getBoundingClientRect();
        return [left, top, width].map(Math.round);
      })`);
    const keyboard = async (key: string, number: number) => {
      for (const type of ['rawKeyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: number });
      await page.rest();
    };

    it.each([LARGE, [1180, 720], [1024, 768], [820, 1180], PHONE, [320, 640], SIDEWAYS] as [number, number][])(
      'shows every finger of every shape at %i × %i, on six strings with the numbers of the frets', async (...size) => {
        await learn(size);
        const shapes = Number((await page.text('.lesson .stepper output'))!.split(' ').pop());
        expect(shapes).toBeGreaterThan(3);
        for (let shape = 1; shape <= shapes; shape++) {
          expect(await page.text('.lesson .stepper output')).toBe(`Shape ${shape} of ${shapes}`);
          expect([shape, await isWhole('.practice'), await hidden()]).toEqual([shape, true, []]);
          const { strings, frets } = await page.evaluate<{ strings: number; frets: number[] }>(`(() => {
            const marks = [...document.querySelectorAll('.practice button')].map((one) => one.ariaLabel.match(/String (\\d), fret (\\d+)/).slice(1).map(Number));
            const muted = document.querySelectorAll('.practice .muted').length;
            return { strings: new Set(marks.map(([string]) => string)).size + muted, frets: marks.map(([, fret]) => fret).filter(Boolean) };
          })()`);
          expect(strings).toBe(6);
          expect([shape, await written()]).toEqual([shape, expect.arrayContaining(frets.map(String))]);
          // On the narrowest phone the words are moved once, and the chart stays.
          await page.evaluate(`document.querySelector('.lesson .stepper').scrollIntoView({ block: 'center' })`);
          if (shape < shapes) await page.press('Fingering: more');
        }
      }, 120_000);

    it.each([LARGE, [1180, 720], [1024, 768], [820, 1180], PHONE, [320, 640], SIDEWAYS] as [number, number][])(
      'opens at %i × %i without moving the tabs, the name of the sound or its arrows', async (...size) => {
        await play(size);
        await put('frame/state', 'surface', 'neck');
        await pedal('play');
        const PLACES = ['.surface-bar [data-value=learn]', '.patch-display h1', '.sound-steps'];
        const before = await boxes(...PLACES);
        await page.press('Learn');
        expect(await page.has('.lesson h1')).toBe(true);
        expect(await boxes(...PLACES)).toEqual(before);
        await page.press('Neck');
        expect(await boxes(...PLACES)).toEqual(before);
      }, 60_000);

    it('leaves the bar over the views as it is on tablets', async () => {
      for (const size of [[820, 1180], [1024, 768]] as [number, number][]) {
        await play(size);
        await put('frame/state', 'surface', 'neck');
        const places = () => page.evaluate(`[...document.querySelectorAll('.top-bar > *, .second-row > *')].map((one) => [one.className, Math.round(one.getBoundingClientRect().left), Math.round(one.getBoundingClientRect().width)])`);
        const before = await places();
        await page.press('Learn');
        expect(await places()).toEqual(before);
        await page.close();
      }
      await play(LARGE);
    }, 60_000);

    const apart = async () => {
      const [high, low] = await page.evaluate<number[]>(`[1, 5].map((string) => document.querySelector('.practice [data-mark^="' + string + '-"]').getBoundingClientRect().top)`);
      return (low! - high!) / 4;
    };

    it('has strings as far apart as a finger needs on an upright tablet, on each tab', async () => {
      await learn([820, 1180]);
      expect(await apart()).toBeGreaterThanOrEqual(48);
    }, 60_000);

    it.each<[number, number, number]>([[320, 640, 24], [360, 740, 24], [...PHONE, 30], [...SIDEWAYS, 32]])('has no two marks over each other at %i × %i, and all that can be chosen above them', async (width, height, least) => {
      await learn([width, height]);
      expect(await apart()).toBeGreaterThanOrEqual(least);
      expect(await isWhole('.lesson-choices')).toBe(true);
      await page.press('Modes');
      expect(await crowded('.practice')).toEqual([]);
    }, 60_000);

    it.each<[number, number]>([PHONE, [390, 664], [375, 553], [360, 740], [320, 640]])('can be heard at once at %i × %i, however much of the lesson lies further down', async (...size) => {
      await learn(size);
      for (const word of ['Listen', 'Stop example']) {
        expect([word, await isWhole('.lesson-name > .button')]).toEqual([word, true]);
        expect(await page.evaluate(`(() => {
          const own = document.querySelector('.lesson-name > .button').getBoundingClientRect();
          return [...document.querySelectorAll('.lesson-ways button, .surface-bar button')].filter((one) => {
            const box = one.getBoundingClientRect();
            return own.left < box.right - 1 && box.left < own.right - 1 && own.top < box.bottom - 1 && box.top < own.bottom - 1;
          }).map((one) => one.innerText);
        })()`)).toEqual([]);
        expect(await isWhole('.lesson-choices')).toBe(true);
        await page.press(word);
      }
    }, 60_000);

    it.each<[number, number, string[]]>([[1180, 720, ['.lesson-tones', '.lesson-links']], [1366, 640, []], [1280, 585, []]])('has the chord and its fingering over the neck at %i × %i, whatever is to be said about the sound', async (width, height, rest) => {
      await playCutOff([width, height]);
      await page.until(`document.querySelector('.sound-title .sound-state .button')`, 8000);
      await put('frame/state', 'surface', 'learn');
      const parts = ['.sound-title .sound-state', '.lesson h1', '.lesson-name > .button', '.lesson-shape', ...rest];
      const below = () => page.evaluate<string[]>(`${JSON.stringify(parts)}.filter((one) => !(document.querySelector(one)?.getBoundingClientRect().bottom <= document.querySelector('.surface').getBoundingClientRect().top))`);
      expect([await below(), await isWhole('.sound-title .sound-state .button')]).toEqual([[], true]);
      await plain();
      await page.evaluate(`void ['setMacro', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, index: 0, value: 0.21 }))`);
      await page.until(`document.querySelector('.sound-title .sound-state')?.dataset.says === 'changed'`, 4000);
      expect([await below(), await isWhole('.sound-title .sound-state .button:last-of-type')]).toEqual([[], true]);
    }, 60_000);

    it('has the marks where the neck has the notes', async () => {
      await learn(LARGE);
      expect(await page.text('.lesson-key')).toContain('ring: the root');
      const away = await page.evaluate<number[]>(`Promise.all([import('/src/ui/play/neckShape.ts'), import('/src/ui/controls/index.ts')]).then(([{ neckShape, fretX, stringY }, { lengthOf }]) => {
        const canvas = document.querySelector('.practice canvas');
        const box = canvas.getBoundingClientRect();
        const shape = neckShape(box.width, box.height, { nut: lengthOf(canvas, '--nut'), band: 26, below: lengthOf(canvas, '--numbers') });
        return [...document.querySelectorAll('.practice button')].map((one) => {
          const [, string, fret] = one.ariaLabel.match(/String (\\d), fret (\\d+)/).map(Number);
          const { left, top, width, height } = one.querySelector('b').getBoundingClientRect();
          return Math.round(Math.hypot(left + width / 2 - box.left - fretX(shape, fret), top + height / 2 - box.top - stringY(shape, string)));
        });
      })`);
      expect(away.length).toBeGreaterThan(4);
      expect(Math.max(...away)).toBeLessThanOrEqual(1);
    }, 60_000);

    it.each([PHONE, SIDEWAYS])('sounds and lights the marked note next to the finger at %i × %i', async (...size) => {
      await learn(size);
      const [x, y, key] = await page.evaluate<[number, number, number]>(`(() => {
        const one = [...document.querySelectorAll('.practice button')].find((mark) => mark.ariaLabel.includes('fret 2'));
        const { left, top, width, height } = one.querySelector('b').getBoundingClientRect();
        return [left + width / 2 + 16, top + height / 2 + 11, Number(one.dataset.key)];
      })()`);
      await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
      await page.until(`document.querySelector('.practice [data-sounding]')?.dataset.key === '${key}'`, 3000);
      await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      expect(await played()).toEqual([key]);
      // Heard, and never written to a take.
      expect(await page.evaluate('fingers.pop()')).toBeGreaterThanOrEqual(0x0080_0000);
      await page.until(`!document.querySelector('.practice [data-sounding]')`, 3000);
    }, 60_000);

    it('keeps the focus when it opens, and goes to the name of a chord that was chosen instead', async () => {
      await play(LARGE);
      await put('frame/state', 'surface', 'neck');
      await keyboard('Tab', 9);
      await page.evaluate(`document.querySelector('.surface-bar [data-value=neck]').focus()`);
      await keyboard('ArrowRight', 39);
      await keyboard('ArrowRight', 39);
      expect(await page.has('.lesson h1')).toBe(true);
      expect(await page.evaluate('document.activeElement.innerText')).toBe('Learn');
      await page.evaluate(`document.querySelector('.lesson-links button').focus()`);
      await page.key('Enter');
      expect(await page.evaluate('[document.activeElement.tagName, document.activeElement.innerText]')).toEqual(['H1', 'Am']);
      await page.press('Back');
      expect(await page.evaluate('[document.activeElement.tagName, document.activeElement.innerText]')).toEqual(['H1', 'C']);
    }, 60_000);

    it('says of a chord to try what it does, to whoever looks at it and after it was chosen', async () => {
      await learn(LARGE);
      const tip = () => page.text('.lesson-tip');
      const [own, minor, major7] = [await tip(), 'The relative minor shares two of the three notes and sounds darker.', 'A leading tone sits a semitone below the root and pulls towards it.'];
      expect([own, await page.text('.lesson-links button')]).toEqual([expect.not.stringContaining('relative'), 'Am Close, but sadder']);
      await page.evaluate(`document.querySelector('.lesson-links button').focus()`);
      await page.until(`document.querySelector('.lesson-tip').textContent === '${minor}'`, 3000);
      await page.evaluate('document.activeElement.blur()');
      await page.until(`document.querySelector('.lesson-tip').textContent === '${own}'`, 3000);
      const moveTo = async (selector: string, beside = 0) => {
        const [x, y] = await page.evaluate<number[]>(`(({ left, right, top, height }) => [${beside} ? right + ${beside} : (left + right) / 2, top + height / 2])(document.querySelector('${selector}').getBoundingClientRect())`);
        await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
      };
      await moveTo('.lesson-links button:nth-child(2)');
      await page.until(`document.querySelector('.lesson-tip').textContent === '${major7}'`, 3000);
      // On the way from one to the next it does not fall back.
      await moveTo('.lesson-links button:nth-child(2)', 2);
      await page.rest();
      expect(await tip()).toBe(major7);
      // What somebody plays is answered first.
      await page.evaluate('studio.touchOn(77, 60, 90)');
      await page.until(`document.querySelector('.lesson-tip').textContent !== '${major7}'`, 6000);
      expect(await tip()).not.toBe(own);
      await page.evaluate('studio.touchOff(77)');
      await page.until(`document.querySelector('.lesson-tip').textContent === '${major7}'`, 6000);
      await moveTo('.lesson h1');
      await page.until(`document.querySelector('.lesson-tip').textContent === '${own}'`, 3000);
      await page.tap('.lesson-links button');
      await moveTo('.lesson h1');
      await page.rest();
      expect([await page.text('.lesson h1'), await tip()]).toEqual(['Am', minor]);
      // What is chosen otherwise has nothing to do with it.
      await page.press('Back');
      await page.rest();
      expect([await page.text('.lesson h1'), await tip()]).toEqual(['C', own]);
    }, 60_000);

    it.each<[number, number]>([LARGE, [820, 1180], PHONE, [320, 640]])('keeps the chords to try where they are at %i × %i while somebody looks at them', async (...size) => {
      await learn(size);
      await bring('.lesson-links button:last-child', 'end', size[0] < 800 ? '.lesson' : '.play');
      const places = () => page.evaluate<number[]>(`[...document.querySelectorAll('.lesson-links button')].map((one) => Math.round(one.getBoundingClientRect().top))`);
      const before = await places();
      expect(before).toHaveLength(3);
      for (const [i, says] of ['The relative minor', 'A leading tone', 'The third gives way'].entries()) {
        await page.evaluate(`document.querySelectorAll('.lesson-links button')[${i}].focus({ preventScroll: true })`);
        await page.until(`document.querySelector('.lesson-tip').textContent.startsWith('${says}')`, 3000);
        await page.rest();
        expect([i, await places()]).toEqual([i, before]);
      }
    }, 60_000);

    it('lets a chord be heard as it lies on the strings, and on the keys as it lies under one hand', async () => {
      await learn(LARGE);
      await page.press('Listen');
      await page.until('played.length === 5', 6000);
      expect(await played()).toEqual([48, 52, 55, 60, 64]);
      await page.close();
      await play(LARGE);
      await listen();
      await put('frame/state', 'surface', 'keys');
      await page.press('Learn');
      await page.until('document.querySelector(".practice button")');
      await page.press('Listen');
      await page.until('played.length === 3', 6000);
      expect(await played()).toEqual([48, 52, 55]);
    }, 90_000);

    it('leads back to a lesson that works when one cannot be loaded', async () => {
      await learn(LARGE);
      // Whatever can be chosen has a lesson, so it is taken away here.
      await page.evaluate('void (studio.lesson = () => null)');
      await page.press('Modes');
      expect(await page.text('.lesson')).toContain('This lesson could not be loaded.');
      expect(await page.has('canvas.neck')).toBe(true);
      await page.evaluate('void delete studio.lesson');
      await keyboard('Tab', 9);
      await page.evaluate(`document.querySelector('.lesson button').focus()`);
      await page.key('Enter');
      expect(await page.evaluate('[document.activeElement.tagName, document.activeElement.innerText]')).toEqual(['H1', 'C']);
      expect(await page.has('.practice button')).toBe(true);
    }, 60_000);

    it('is one stop for the Tab key, and the arrows go from note to note', async () => {
      await learn(LARGE);
      await page.press('Modes');
      await page.press('Neck');
      await page.press('Learn');
      expect(await page.evaluate(`[...document.querySelectorAll('.practice button')].length`)).toBeGreaterThan(20);
      expect(await page.evaluate(`[...document.querySelectorAll('.practice *')].filter((one) => one.tabIndex === 0).length`)).toBe(1);
      await keyboard('Tab', 9);
      await page.evaluate(`document.querySelector('.practice [tabindex="0"]').focus()`);
      const at = () => page.evaluate<string>('document.activeElement.ariaLabel');
      expect(await at()).toBe('String 1, fret 0, E');
      const armed = await page.evaluate('studio.view.armed');
      await keyboard('ArrowRight', 39);
      expect(await at()).toBe('String 1, fret 1, F');
      await keyboard('ArrowDown', 40);
      expect(await at()).toBe('String 2, fret 1, C');
      await keyboard('ArrowLeft', 37);
      expect(await at()).toBe('String 2, fret 0, B');
      expect(await page.evaluate('studio.view.armed')).toBe(armed);
    }, 60_000);

    it('is on the keys for whoever comes from there', async () => {
      await play(LARGE);
      await put('frame/state', 'surface', 'keys');
      await page.press('Learn');
      const marks = () => page.evaluate<string[]>(`[...document.querySelectorAll('.practice button')].map((one) => one.ariaLabel)`);
      expect(await page.evaluate(`document.querySelector('.practice').ariaLabel`)).toBe('Practice keys');
      expect((await marks()).slice(0, 4)).toEqual(['C2, degree 1', 'E2, degree 3', 'G2, degree 5', 'C3, degree 1']);
      expect(await page.has('.lesson [aria-label="Fingering: more"]')).toBe(false);
      expect(await hidden()).toEqual([]);
      await page.tap('.lesson [aria-label="Octave: more"]');
      expect((await marks())[0]).toBe('C3, degree 1');
      expect(await page.text('.lesson-key')).toContain('The ring is the root');
      await page.press('Neck');
      await page.press('Learn');
      expect(await page.evaluate(`document.querySelector('.practice').ariaLabel`)).toBe('Practice fretboard');
    }, 60_000);

    it('stays on the neck for whoever only passes the keys on the way from one to the other', async () => {
      await play(LARGE);
      await put('frame/state', 'surface', 'neck');
      await keyboard('Tab', 9);
      await page.evaluate(`document.querySelector('.surface-bar [data-value=neck]').focus()`);
      for (let i = 0; i < 2; i++) await keyboard('ArrowRight', 39);
      expect(await page.evaluate(`document.querySelector('.practice').ariaLabel`)).toBe('Practice fretboard');
      // Whoever stays there for a while comes from there.
      await keyboard('ArrowLeft', 37);
      await new Promise((resolve) => setTimeout(resolve, 1200));
      await keyboard('ArrowRight', 39);
      expect(await page.evaluate(`document.querySelector('.practice').ariaLabel`)).toBe('Practice keys');
    }, 60_000);

    it('says over each choice what it chooses, and which chords are the usual ones', async () => {
      await learn(PHONE);
      expect(await page.evaluate(`[...document.querySelectorAll('.lesson-choice')].map((one) => one.innerText.replace(/\\s+/g, ' ').trim())`))
        .toEqual(['Root C', 'Chord Major', 'Lowest note Root (C)']);
      const { nodes } = await page.send('Accessibility.getFullAXTree') as { nodes: { role?: { value: string }; name?: { value: string } }[] };
      const said = nodes.filter(({ role }) => role?.value === 'button').map(({ name }) => name?.value);
      expect(said).toEqual(expect.arrayContaining(['Root C', 'Chord Major', 'Lowest note Root (C)']));
      await page.press('Major');
      const menu = await page.evaluate<string[]>(`[...document.querySelectorAll('[role=menu] :is(.menu-group, [role^=menuitem])')].map((one) => one.innerText.trim())`);
      expect(menu.slice(0, 10)).toEqual(['Most used', 'Major', 'Minor', 'Dominant 7', 'Major 7', 'Minor 7', 'Power chord', 'Suspended 2', 'Suspended 4', 'More chords']);
      expect(menu).toHaveLength(23);
    }, 60_000);

    it('teaches without a track as well, and says what is missing', async () => {
      await learn(LARGE);
      await page.evaluate('studio.view.project.tracks.forEach(({ id }) => studio.dispatch({ type: "deleteTrack", track: id }))');
      await page.until('!studio.view.project.tracks.length');
      expect(await page.text('.lesson h1')).toBe('C');
      expect(await page.has('.practice button')).toBe(true);
      expect(await page.text('.play')).toContain('Add a track to hear it');
      await page.press('Add a track');
      await page.until('studio.view.project.tracks.length === 1');
      expect(await page.has('.sound-title h1')).toBe(true);
      expect(await page.text('.lesson h1')).toBe('C');
    }, 60_000);

    it('gives way to the sounds and the pedalboard when one of them is asked for', async () => {
      await learn(LARGE);
      for (const [name, below] of [['Sounds', '.sound-picker'], ['Pedalboard', '.board']] as const) {
        await page.press('Learn');
        expect(await page.has('.lesson')).toBe(true);
        await page.press(name);
        expect([name, await page.has('.lesson'), await page.has(below), await page.has('canvas.neck')]).toEqual([name, false, true, true]);
      }
    }, 60_000);
  });

  describe('Which song?', () => {
    const CANCEL = '.song-field > .button';

    it.each([[390, 844], [360, 800], [320, 640]])('keeps the way out in reach at %i px, whatever is typed', async (...size) => {
      await play(size as [number, number]);
      await put('play/songs', 'isSearching', true);
      for (const text of ['', 'blue', 'zzqqxx']) {
        if (text) {
          await page.evaluate('document.querySelector(".song-field input").select()');
          await page.type(text);
        }
        expect([text, await isWhole(CANCEL)]).toEqual([text, true]);
        const cut = await page.evaluate(`[...document.querySelectorAll('.song-results button')].filter((one) => one.getBoundingClientRect().right > innerWidth).length`);
        expect([text, cut]).toEqual([text, 0]);
      }
      await page.tap(CANCEL);
      expect(await page.has('.song-search')).toBe(false);
      expect(await page.has('.sound-tiles')).toBe(true);
    }, 60_000);

    it('closes when its pedal is left on a phone', async () => {
      await play(PHONE);
      await page.press('Which song?');
      await page.type('blue');
      await pedal('play');
      await pedal('sounds');
      expect(await page.has('.song-search')).toBe(false);
      expect(await page.has('.sound-tiles')).toBe(true);
    }, 60_000);

    it('opens on the pedal with the neck too, where the song stands as well', async () => {
      await play(PHONE);
      await page.press('Which song?');
      await page.type('blue');
      await page.key('Enter');
      await pedal('play');
      await page.tap('.pinned-song');
      expect(await isWhole('.song-field input')).toBe(true);
      await page.tap(CANCEL);
      expect(await page.has('.surface canvas')).toBe(true);
    }, 60_000);

    it('finds a sound by its name, by the instrument in it and by what is said about it', async () => {
      await play(LARGE);
      await page.press('Which song?');
      const looked = () => page.text('.song-found [aria-checked="true"]');
      const FIELD = `document.querySelector('.song-field input')`;
      const type = async (text: string) => {
        await page.evaluate(`${FIELD}.select()`);
        await page.type(text);
      };
      const last = await page.evaluate<{ name: string; blurb: string }>('(({ name, blurb }) => ({ name, blurb }))(studio.catalog.patches.at(-1))');
      await type(last.name);
      expect(await looked()).toMatch(/sounds?$/);
      expect(await page.text('.song-results [role=option] b')).toBe(last.name);
      // Words that stand in the name of none of them.
      const found = () => page.evaluate<string[]>(`[...document.querySelectorAll('.song-results [role=option]')].map((one) => one.innerText)`);
      await type('arpeggios');
      expect((await found()).some((words) => words.startsWith('Chorus Coast'))).toBe(true);
      await type('vibraphone');
      expect(await looked()).toMatch(/sounds$/);
      expect((await found()).length).toBeGreaterThan(3);
      expect((await found()).filter((words) => !words.includes('Vibraphone'))).toEqual([]);
      const best = await page.text('.song-results [role=option] b');
      await page.key('Enter');
      expect([await page.has('.song-search'), await page.text('.sound-title h1')]).toEqual([false, best]);
    }, 60_000);

    it('says how much there is of both, how much of it is shown, and what a song leads to', async () => {
      await play(LARGE);
      await page.press('Which song?');
      const [songs, sounds] = await page.evaluate<number[]>(`import('/src/ui/play/songs.ts').then(({ playableSongs }) => [playableSongs(studio.catalog).length, studio.catalog.patches.length])`);
      expect(await page.text('.song-found .chooser')).toBe(`${songs} songs ${sounds} sounds`);
      expect(await page.text('.song-count')).toContain('Unofficial tones. A tap plays a short example.');
      await page.type('b');
      expect(await page.text('.song-results > p')).toMatch(/^40 of \d+ songs\. Type more to narrow it down\.$/);
      await page.type('zzqqxx');
      expect(await page.text('.song-found .chooser')).toBe('No songs No sounds');
      expect(await page.text('.song-results')).toContain('Not in the list. Ask for it');
    }, 60_000);

    it('is a field with a list to those who hear the screen, and is left the way it was entered', async () => {
      await play(LARGE);
      await page.evaluate(`(document.documentElement.toggleAttribute('data-keyboard', true), [...document.querySelectorAll('.which-song')].find((one) => one.getClientRects().length).focus())`);
      await page.key('Enter');
      const field = () => page.evaluate<Record<string, string | null>>(`Object.fromEntries(['role', 'aria-expanded', 'aria-autocomplete', 'aria-activedescendant'].map((name) => [name, document.activeElement.getAttribute(name)]))`);
      expect(await field()).toEqual({ role: 'combobox', 'aria-expanded': 'true', 'aria-autocomplete': 'list', 'aria-activedescendant': null });
      expect(await page.evaluate(`document.getElementById(document.activeElement.getAttribute('aria-controls')).role`)).toBe('listbox');
      await page.type('b');
      await page.key('ArrowDown');
      const marked = (await field())['aria-activedescendant'];
      expect(await page.evaluate(`document.getElementById('${marked}').matches('[role=option][aria-selected=true]')`)).toBe(true);
      expect(await page.evaluate(`document.querySelectorAll('[role=option][aria-selected=true]').length`)).toBe(1);
      await page.key('Escape');
      expect(await page.evaluate('document.activeElement.innerText.trim()')).toBe('Which song?');
      await page.key('Enter');
      expect(await page.evaluate('document.activeElement.value')).toBe('b');
      await page.key('ArrowDown');
      await page.key('Enter');
      expect(await page.evaluate(`document.activeElement.matches('.pinned-song')`)).toBe(true);
    }, 60_000);

    it.each([...EVERYWHERE, ...LOW.map(([width, height]) => [width, height, ''] as [number, number, string])])('brings every song that was found under a finger at %i × %i%s', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      await put('play/songs', 'isSearching', true);
      expect(await isWhole('.song-field input')).toBe(true);
      expect(await isWhole('.song-field > .button')).toBe(true);
      await page.type('b');
      const LAST = '[data-last]';
      await page.evaluate(`[...document.querySelectorAll('.song-results button:not(.ask-for-song)')].at(-1).setAttribute('data-last', '')`);
      await bring(LAST, 'end', height < 340 ? '.song-search' : '.song-results');
      const name = await page.text(`${LAST} b`);
      await page.tap(LAST);
      expect(await page.text('.pinned-song b')).toBe(name);
    }, 60_000);
  });

  describe('The song that is played along with', () => {
    /** One with three parts, a drummer and a short name, without its example sounding. */
    const pin = async () => {
      await page.evaluate(`import('/src/ui/play/songs.ts').then(({ playableSongs, playPart }) => {
        const fits = ({ title, artist, parts, groove }) => title.length < 14 && artist.length < 14 && parts.length === 3 && groove;
        playPart(studio, playableSongs(studio.catalog).find(fits), 0);
      })`);
      await page.rest();
    };
    const items = () => page.evaluate<string[]>(`[...document.querySelectorAll('.menu .row b')].map((one) => one.innerText)`);
    /** As if it had been reached with the Tab key. */
    const focus = async (selector: string) => {
      await page.evaluate(`(document.documentElement.toggleAttribute('data-keyboard', true), document.querySelector('${selector}').focus())`);
      await page.rest();
    };

    it.each([...EVERYWHERE, [640, 360, ''], [360, 800, '']] as [number, number, string][])('says at %i × %i%s in words what can be done with it', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      await pin();
      expect(await crowded('.pinned')).toEqual([]);
      const words = await page.evaluate<string[]>(`[...document.querySelectorAll('.pinned > .button .button-label')].filter((one) => one.getClientRects().length).map((one) => one.innerText)`);
      expect(words).toContain('Preview');
      await page.press('More for this song');
      expect(await items()).toEqual([...(words.includes('Add drummer') ? [] : ['Add drummer']), 'YouTube Music', 'Share this tone']);
      await page.key('Escape');
      // The arrows go through the parts, and the one that is on stays in sight.
      const parts = await page.evaluate<string[]>(`[...document.querySelectorAll('.pinned-parts button')].map((one) => one.innerText)`);
      for (const part of [...parts.slice(1), parts[0]]) {
        await page.press('Next part');
        expect(await page.text('.pinned-parts [aria-pressed="true"]')).toBe(part);
        expect(await isWhole('.pinned-parts [aria-pressed="true"]')).toBe(true);
      }
      // Nobody is to take it for the sound of the record. The smallest phones have room for the artist only.
      if (width >= 360) expect(await page.evaluate(`(({ top, bottom }, small) => top >= small.top - 1 && bottom <= small.bottom + 1)(...['i', 'small'].map((one) => document.querySelector('.pinned-song ' + one).getBoundingClientRect()))`)).toBe(true);
    }, 60_000);

    it('looks for the original from its menu, also by keyboard, and without moving the song', async () => {
      await play(LARGE);
      await pin();
      await page.evaluate(`void (window.opened = [], window.open = (...all) => { opened.push(all); return null; })`);
      const [title, artist] = await page.evaluate<string[]>(`['b', 'span'].map((one) => document.querySelector('.pinned-song ' + one).innerText)`);
      await focus('.more-for-song');
      await page.key('Enter');
      const isOnRow = () => page.evaluate<boolean>(`document.activeElement.matches('.menu .row')`);
      if (!(await isOnRow())) await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
      expect([await isOnRow(), await page.evaluate('document.activeElement.innerText.split("\\n")[0]')]).toEqual([true, 'YouTube Music']);
      const bar = await page.evaluate('studio.status.tick');
      await page.key('Enter');
      expect(await page.evaluate('opened')).toEqual([[`https://music.youtube.com/search?q=${encodeURIComponent(`${artist} ${title}`)}`, '_blank', 'noopener,noreferrer']]);
      expect(await page.evaluate('[studio.status.state, studio.status.tick]')).toEqual(['stopped', bar]);
    }, 60_000);

    it.each<[number, number, string]>([[...LARGE, ''], [1024, 768, ' beside Roadie'], [...PHONE, '']])('gives the focus back to the search at %i × %i%s once it is let go', async (width, height, beside) => {
      await play([width, height]);
      await besideRoadie(beside);
      await pin();
      await page.press('Let go of this song');
      expect(await page.has('.pinned')).toBe(false);
      expect(await page.evaluate('document.activeElement.innerText.trim()')).toBe('Which song?');
    }, 60_000);

    it('offers a guest neither the example nor the file, which are not theirs', async () => {
      page = await look.guest({ size: LARGE });
      await page.evaluate("import('/src/ui/selection.ts').then((it) => it.setSelection({ view: 'play' }))");
      await pin();
      expect(await page.has('.radio-preview')).toBe(false);
      await page.press('More for this song');
      expect(await items()).toEqual(['YouTube Music']);
    }, 60_000);
  });

  describe('A clip', () => {
    const take = async () => {
      await page.press('Silent GIF');
      await new Promise((resolve) => setTimeout(resolve, 350));
    };
    const end = async () => {
      await page.tap('.capturing');
      await page.until('document.querySelector(".clip-panel img")?.naturalWidth');
    };
    const view = (name: string) => page.evaluate(`import('/src/ui/selection.ts').then((it) => it.setSelection({ view: '${name}' }))`);
    /** Its size in bytes, which tells one from another. */
    const shown = () => page.evaluate<number>(`fetch(document.querySelector('.clip-panel img').src).then((it) => it.blob()).then((it) => it.size)`);

    it.each([PHONE, [320, 640], [844, 390], [667, 375], [820, 1180]] as [number, number][])('has the proportions of the instrument at %i × %i, and can be saved from there', async (...size) => {
      await play(size);
      await pedal('play');
      await page.press('Clip');
      await take();
      await end();
      const [clip, instrument] = await page.evaluate<number[]>(`(() => {
        const { naturalWidth, naturalHeight } = document.querySelector('.clip-panel img');
        const { width, height } = document.querySelector('.surface .neck');
        return [naturalWidth / naturalHeight, width / height];
      })()`);
      expect(Math.abs(clip! / instrument! - 1)).toBeLessThan(0.03);
      expect([await isWhole('.clip-panel img'), await isWhole('.clip-panel .button')]).toEqual([true, true]);
    }, 60_000);

    it.each([LARGE, [1180, 720], [1024, 768], [820, 1180], PHONE, [320, 640], [844, 390], [667, 375], [568, 320]] as [number, number][])('waits at %i × %i for whoever left Play before it was done, until it is saved', async (...size) => {
      await play(size);
      await pedal('play');
      await page.press('Clip');
      await take();
      await view('mix');
      await new Promise((resolve) => setTimeout(resolve, 300));
      await view('play');
      await page.rest();
      expect([await page.text('.clip-button'), await isWhole('.clip-button'), await crowded()]).toEqual(['Clip ready', true, []]);
      expect(await strike('C#maj7/F', [53, 60, 61])).toEqual([]);
      await page.press('Clip ready');
      await page.until('document.querySelector(".clip-panel img")?.naturalWidth');
      await page.press('Save clip');
      expect(await page.text('.clip-button')).toBe('Clip');
    }, 60_000);

    it('stays until the next one is there', async () => {
      await play(LARGE);
      await page.press('Clip');
      await take();
      await end();
      const first = await shown();
      await page.press('New clip');
      expect(await page.text('.clip-panel')).toContain('Your last clip stays until the new one is there.');
      await page.key('Escape');
      await page.press('Clip ready');
      expect(await shown()).toBe(first);

      // One that comes to nothing does not cost the other either.
      await page.press('New clip');
      await page.evaluate(`void (() => {
        const { getContext } = HTMLCanvasElement.prototype;
        HTMLCanvasElement.prototype.getContext = function (...all) { return this.isConnected ? getContext.apply(this, all) : null; };
        window.repair = () => { HTMLCanvasElement.prototype.getContext = getContext; };
      })()`);
      await page.press('Silent GIF');
      expect(await page.text('.clip-panel [role=alert]')).toBe('This browser cannot draw a clip.');
      await page.evaluate('void repair()');
      await page.key('Escape');
      await page.press('Clip ready');
      expect(await shown()).toBe(first);

      await page.press('New clip');
      await take();
      await new Promise((resolve) => setTimeout(resolve, 400));
      await end();
      expect(await shown()).not.toBe(first);
    }, 60_000);
  });

  describe('In a very low window', () => {
    it.each(LOW)('has the whole name of the sound in sight at %i × %i, and nothing over it', async (...size) => {
      await play(size);
      await page.until(`[...studio.instruments.values()].some(({ state }) => state === 'missing')`, 8000);
      await page.rest();
      for (const part of ['sounds', 'sliders', 'play'] as const) {
        await pedal(part);
        expect([part, await isWhole('.sound-title h1'), await crowded('.sound-title')]).toEqual([part, true, []]);
      }
    }, 60_000);

    it.each([...LOW, [320, 640], [360, 740], PHONE] as [number, number][])('says at %i × %i all that there is to say about a sound, however much that is', async (...size) => {
      await play(size);
      await pedal('sounds');
      const longest = await page.evaluate<[string, string][]>(`studio.catalog.patches.toSorted((a, b) => b.blurb.length - a.blurb.length).slice(0, 6).map(({ id, name }) => [id, name])`);
      for (const [id, name] of longest) {
        await page.evaluate(`void ['setPreset', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, preset: '${id}' }))`);
        await page.until(`document.querySelector('.sound-title h1').innerText === ${JSON.stringify(name)}`);
        await page.rest();
        expect([name, await crowded('.sound-title')]).toEqual([name, []]);
      }
    }, 60_000);

    it.each(LOW)('brings the last sound of a kind under a finger at %i × %i', async (...size) => {
      await play(size);
      await wheelTo('end');
      const LAST = '.sound-tiles > :last-child .sound-tile, .sound-tiles > .sound-tile:last-child';
      expect(await isWhole(LAST)).toBe(true);
      const name = await page.evaluate<string>(`document.querySelector('${LAST}').querySelector('b').innerText`);
      await page.tap(LAST);
      expect(await page.text('.sound-title h1')).toBe(name);
      await wheelTo('top');
      expect(await isWhole('.sound-title h1')).toBe(true);
    }, 60_000);

    it.each(LOW)('has sliders to drag and strings to play at %i × %i', async (...size) => {
      await play(size);
      await listen();
      await pedal('sliders');
      const faders = await page.evaluate<number[]>(`[...document.querySelectorAll('.macros .fader')].map((one) => one.clientHeight)`);
      expect(faders).toHaveLength(6);
      expect(Math.min(...faders)).toBeGreaterThanOrEqual(64);
      expect(await page.evaluate(`(() => {
        const names = [...document.querySelectorAll('.macros .slider-name')].map((one) => {
          const range = document.createRange();
          range.selectNodeContents(one);
          return range.getBoundingClientRect();
        });
        const isUnder = [...document.querySelectorAll('.macros .fader')].every((one, i) => names[i].top >= one.getBoundingClientRect().bottom - 1);
        return isUnder && names.every((one, i) => i === 0 || one.left > names[i - 1].right + 3 || one.top > names[i - 1].bottom);
      })()`)).toBe(true);
      await put('frame/state', 'surface', 'neck');
      await pedal('play');
      expect(await crowded()).toEqual([]);
      const strings = (await page.evaluate<[string, number, number][]>('written')).filter(([text]) => /^[EBGDA]$/.test(text)).map(([, , y]) => y);
      expect(strings).toHaveLength(6);
      expect((Math.max(...strings) - Math.min(...strings)) / 5).toBeGreaterThanOrEqual(18);
      await wheelTo('end');
      expect(await isWhole('.surface canvas')).toBe(true);
    }, 60_000);

    it.each([...LOW, [320, 568], [390, 630]] as [number, number][])('has all of the pedalboard under a finger at %i × %i, as wide as ever, and the name over it for as long as a unit fits below', async (width, height) => {
      await play([width, height]);
      await page.evaluate(`document.querySelector('.mobile-nav [data-value=board]').click()`);
      await page.rest();
      expect(await page.evaluate(`document.querySelector('.play').offsetWidth - document.querySelector('.play').clientWidth`)).toBe(0);
      const topOf = (part: string) => page.evaluate<number>(`document.querySelector('${part}').getBoundingClientRect().top`);
      // As wide as the line above it, or as leaves room for a thumb beside it.
      expect(await page.evaluate(`(([units, title]) => title.right - units.right)(['.board-unit', '.sound-title'].map((one) => document.querySelector(one).getBoundingClientRect()))`)).toBeLessThanOrEqual(width < 500 ? 1 : 77);
      // At 400 per cent the name and its words may fill the window.
      if ((await topOf('.board-unit')) > height - 60) await wheel(120);
      const [title, unit] = [await topOf('.sound-title'), await topOf('.board-unit')];
      const isRoomy = height > 450;
      await pushBoard(60);
      expect(await topOf('.board-unit')).toBeLessThan(unit - 20);
      await bring('[data-unit=space] .footswitch', 'end', isRoomy ? '.board' : '.play');
      expect((await topOf('.sound-title')) === title).toBe(isRoomy);
    }, 60_000);

    it.each([...LOW, [667, 375], [740, 360]] as [number, number][])('names the song that is played along with at %i × %i, and has a drummer for it', async (...size) => {
      await play(size);
      await bring('.which-song');
      await page.press('Which song?');
      await page.type('blue');
      await page.key('Enter');
      expect(await page.evaluate(`document.querySelector('.play').scrollTop`)).toBe(0);
      expect(await isWhole('.pinned-song b')).toBe(true);
      expect(await crowded('.pinned')).toEqual([]);
      const cut = await page.evaluate<string[]>(`(async () => {
        const { playableSongs, playPart } = await import('/src/ui/play/songs.ts');
        const cut = [];
        for (const song of playableSongs(studio.catalog).filter((_, i) => i % 5 === 0)) {
          playPart(studio, song, 0);
          await new Promise((done) => requestAnimationFrame(() => setTimeout(done)));
          const title = document.querySelector('.pinned-song b');
          if (title.scrollWidth > title.clientWidth) cut.push(song.title);
        }
        return cut;
      })()`);
      // Of 80. The longest has 49 letters.
      expect(cut.length).toBeLessThanOrEqual(16);
      const count = () => page.evaluate<number>('studio.view.project.tracks.length');
      const before = await count();
      if (await page.has('.pinned .add-drummer')) {
        await bring('.pinned .add-drummer');
        await page.tap('.pinned .add-drummer');
      } else {
        await page.press('More for this song');
        await page.tap('.menu .row');
      }
      expect(await count()).toBe(before + 1);
    }, 60_000);

    it.each([...LOW, [667, 375]] as [number, number][])('has a lesson to read and its marks to tap at %i × %i', async (...size) => {
      await play(size);
      await listen();
      await pedal('play');
      expect(await page.evaluate(`document.querySelector('.practice .neck').clientHeight`)).toBeLessThanOrEqual(size[1]);
      const strings = (await page.evaluate<[string, number, number][]>('written')).filter(([text]) => /^[EBGDA]$/.test(text)).map(([, , y]) => y);
      expect((Math.max(...strings) - Math.min(...strings)) / 5).toBeGreaterThanOrEqual(18);
      await bring('.practice button:last-of-type', 'end');
      await page.tap('.practice button:last-of-type');
      expect(await played()).toHaveLength(1);
      // Beside its chart the lesson moves by itself.
      const isBeside = await page.evaluate<boolean>(`document.querySelector('.practice').getBoundingClientRect().left > document.querySelector('.lesson-ways').getBoundingClientRect().left`);
      await wheel(-9000);
      if (isBeside) await bring('.lesson-ways');
      await bring('.lesson-links button:last-child', 'end', isBeside ? '.lesson' : '.play');
    }, 60_000);

    it.each([[568, 320], [640, 360], [667, 375], [740, 360]] as [number, number][])('has all strings in sight at once at %i × %i, and on the keys nothing over something else', async (...size) => {
      await play(size);
      await listen();
      await plain();
      await put('frame/state', 'surface', 'neck');
      await pedal('play');
      expect(await isWhole('.sound-title h1')).toBe(true);
      expect(await isWhole('.surface canvas')).toBe(true);
      expect(await crowded()).toEqual([]);
      const strings = (await page.evaluate<[string, number, number][]>('written')).filter(([text]) => /^[EBGDA]$/.test(text)).map(([, , y]) => y);
      expect((Math.max(...strings) - Math.min(...strings)) / 5).toBeGreaterThanOrEqual(20);
      await put('frame/state', 'surface', 'keys');
      expect(await isWhole('.surface canvas')).toBe(true);
      expect(await crowded()).toEqual([]);
      expect(await isWhole('.surface-bar .guitar-state')).toBe(true);
    }, 60_000);
  });
});
