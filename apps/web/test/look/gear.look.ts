/**
 * The pedalboard, the mixer and the tuner in every window they are met in:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { PretendHost } from '../jam-host';
import { browserPath, Look, quoted, type Page } from './browser';

type Size = [number, number];
const LAPTOP: Size = [1536, 864];
const SMALL: Size = [1180, 720];
const WIDE_TABLET: Size = [1024, 768];
const TABLET: Size = [820, 1180];
const PHONE: Size = [390, 844];
const ON_ITS_SIDE: Size = [844, 390];
const NARROW: Size = [320, 640];

const COMPUTERS: [string, Size][] = [
  ['a large screen', [1920, 1080]], ['a laptop', LAPTOP], ['a laptop under the bars of its browser', [1536, 730]],
  ['a laptop that is not wide', [1440, 900]], ['an older laptop', [1366, 768]], ['a low laptop', [1280, 720]],
  ['the smallest computer', SMALL], ['a tablet on its side', WIDE_TABLET], ['an upright tablet', TABLET], ['a large upright tablet', [1024, 1366]],
  ['the smallest upright tablet', [800, 1280]],
];
const PHONES: [string, Size][] = [
  ['a phone', PHONE], ['a narrow phone', NARROW], ['a phone on its side', ON_ITS_SIDE], ['a small phone on its side', [667, 375]],
  ['the smallest phone on its side', [568, 320]],
];
/** What is left of a computer's screen under the bars of its browser. */
const LOW_WINDOWS: [string, Size][] = [
  ['the lowest window of a computer', [800, 560]], ['a small and low window', [1024, 600]], ['a low laptop under the bars of its browser', [1280, 595]],
  ['an older laptop under the bars of its browser', [1366, 641]], ['a small tablet on its side under the bars of its browser', [1133, 674]],
  ['a wide and low window', [1600, 690]], ['a narrow window that is not quite as low', [800, 710]],
];

/** Helpers in the page. */
const HELP = `
  window.trackNow = () => studio.view.project.tracks.find(({ id }) => id === studio.view.armed);
  window.boxOf = (e) => (typeof e === 'string' ? document.querySelector(e) : e).getBoundingClientRect();
  window.isThere = (e) => Boolean(e?.getClientRects().length);
  window.share = (a, b) => {
    const [p, q] = [boxOf(a), boxOf(b)];
    return p.left < q.right - 0.5 && q.left < p.right - 0.5 && p.top < q.bottom - 0.5 && q.top < p.bottom - 0.5;
  };
  /** Its middle can be touched: nothing lies over it, and it has not scrolled out of its area. */
  window.isFree = (e) => {
    const { left, top, width, height } = boxOf(e);
    const there = document.elementFromPoint(left + width / 2, top + height / 2);
    return there !== null && (e.contains(there) || there.contains(e));
  };
  window.nameOf = (e) => (e.ariaLabel || e.innerText || e.getAttribute('class') || e.tagName).replace(/\\s+/g, ' ').trim().slice(0, 40);
  /** Where its words stand, line by line, without the empty room around them. */
  window.linesOf = (e) => {
    const lines = [];
    const walk = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
    for (let node; (node = walk.nextNode()); ) {
      const range = document.createRange();
      range.selectNodeContents(node);
      if (node.data.trim()) lines.push(...[...range.getClientRects()].filter(({ width, height }) => width > 1 && height > 1));
    }
    return lines;
  };
  window.lies = (p, q) => p.left < q.right - 0.5 && q.left < p.right - 0.5 && p.top < q.bottom - 0.5 && q.top < p.bottom - 0.5;
  window.gap = (p, q) => Math.max(p.left - q.right, q.left - p.right, p.top - q.bottom, q.top - p.bottom);
  /** The letters themselves of a word on one line, without the empty room above and below them. */
  window.inkOf = (e) => {
    const [text] = [...e.childNodes].filter(({ nodeType, data }) => nodeType === Node.TEXT_NODE && data.trim());
    const range = document.createRange();
    range.selectNodeContents(text);
    const { left, right, top } = range.getBoundingClientRect();
    const canvas = new OffscreenCanvas(1, 1).getContext('2d');
    // All of it in one is empty where the figures are of one width.
    const { fontWeight, fontSize, fontFamily } = getComputedStyle(e);
    canvas.font = [fontWeight, fontSize, fontFamily].join(' ');
    const { fontBoundingBoxAscent, actualBoundingBoxAscent, actualBoundingBoxDescent } = canvas.measureText(text.data.trim());
    const line = top + fontBoundingBoxAscent;
    return { left, right, top: line - actualBoundingBoxAscent, bottom: line + actualBoundingBoxDescent };
  };
  /** What is wrong with the number of a knob: that there is none, that it stands aside, or what is drawn too close to it. */
  window.onNumbers = (area) => [...document.querySelectorAll(area + ' .knob')].filter(isThere).flatMap((knob) => {
    const name = knob.querySelector('[role=slider]').ariaLabel;
    const number = knob.querySelector('.knob-number');
    if (!number || !/^(Off|[+−]?\\d+|\\d+ [LR])$/.test(number.innerText.trim())) return [name + ' has no number'];
    const at = inkOf(number);
    const dial = boxOf(knob.querySelector('.knob-dial'));
    const aside = Math.hypot(at.left + at.right - dial.left - dial.right, at.top + at.bottom - dial.top - dial.bottom) / 2;
    return [...knob.querySelectorAll('.knob-dial > svg *')].flatMap((line) => {
      const [matrix, length, half] = [line.getScreenCTM(), line.getTotalLength(), parseFloat(getComputedStyle(line).strokeWidth) / 2];
      const clear = Math.min(...Array.from({ length: 61 }, (_, step) => {
        const { x, y } = line.getPointAtLength((length * step) / 60).matrixTransform(matrix);
        return gap(at, { left: x - half, right: x + half, top: y - half, bottom: y + half });
      }));
      return clear < 1 ? [name + ': ' + number.innerText.trim() + ' and ' + line.getAttribute('class') + ', ' + clear.toFixed(1) + ' px'] : [];
    }).concat(aside < 1 ? [] : [name + ': ' + aside.toFixed(1) + ' px from the middle']);
  });
`;

describe.skipIf(!browserPath)('the gear', () => {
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
  const home = async (size: Size, query = '') => {
    page = await look.home({ size, query });
    await page.evaluate(HELP);
  };
  const dispatch = (action: object) => page.evaluate(`studio.dispatch(${JSON.stringify(action)})`).then(page.rest);
  const pane = (name: string) => page.evaluate(`document.querySelector('.mobile-nav [data-value=${name}]').click()`).then(page.rest);
  const isPhone = ([width, height]: Size) => width < 800 || height < 560;
  const board = async (size: Size, query = '') => {
    await home(size, query);
    await (isPhone(size) ? pane('board') : page.press('Pedalboard'));
  };
  /** The Tab key, after which the arrows and Enter belong to what has the focus. */
  const tab = async () => {
    const event = { key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 };
    await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...event });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await page.rest();
  };
  const pinSong = () =>
    page.evaluate(`import('/src/ui/play/songs.ts').then((m) => m.playPart(studio, m.playableSongs(studio.catalog)[0], 0))`).then(page.rest);
  /** How much the words of something stand out from what is painted behind them, read from the picture. */
  const contrast = async (selector: string) => {
    const box = await page.evaluate<object>(`(() => {
      const [{ left, top, width, height }] = linesOf(document.querySelector(${JSON.stringify(selector)}));
      return { x: left, y: top, width, height, scale: 1 };
    })()`);
    await page.evaluate(`document.head.insertAdjacentHTML('beforeend', '<style id="no-words">* { color: transparent !important; transition: none !important; }</style>')`);
    await page.rest();
    const { data } = (await page.send('Page.captureScreenshot', { format: 'png', clip: box })) as { data: string };
    await page.evaluate(`document.querySelector('#no-words').remove()`);
    await page.rest();
    return page.evaluate<number>(`(async () => {
      const picture = await createImageBitmap(new Blob([Uint8Array.from(atob('${data}'), (one) => one.charCodeAt(0))], { type: 'image/png' }));
      const canvas = new OffscreenCanvas(picture.width, picture.height).getContext('2d', { willReadFrequently: true });
      const light = (at) => [0.2126, 0.7152, 0.0722].reduce((sum, share, i) => {
        const part = at[i] / 255;
        return sum + share * (part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4);
      }, 0);
      canvas.fillStyle = getComputedStyle(document.querySelector(${JSON.stringify(selector)})).color;
      canvas.fillRect(0, 0, 1, 1);
      const words = light(canvas.getImageData(0, 0, 1, 1).data);
      canvas.drawImage(picture, 0, 0);
      const { data } = canvas.getImageData(0, 0, picture.width, picture.height);
      let least = Infinity;
      for (let i = 0; i < data.length; i += 4) {
        const ground = light(data.subarray(i, i + 3));
        least = Math.min(least, (Math.max(words, ground) + 0.05) / (Math.min(words, ground) + 0.05));
      }
      return least;
    })()`);
  };
  const askRoadie = async () => {
    await page.press('Roadie');
    await page.until('document.querySelector(".ask-panel")');
    await page.rest();
  };

  describe('the pedalboard', { timeout: 60_000 }, () => {
    /** Every unit with everything that belongs to it, between the name of the sound and the neck. */
    const cut = () => page.evaluate<string[]>(`(() => {
      const found = [];
      const units = [...document.querySelectorAll('.board [data-unit]')];
      if (units.length !== 7) found.push(units.length + ' units');
      const roof = boxOf('.sound-title').bottom;
      const floor = boxOf('.surface').top;
      const view = boxOf('.view-main');
      for (const unit of units) {
        const box = boxOf(unit);
        const plate = getComputedStyle(unit, '::before');
        const [left, right, top, bottom] = ['left', 'right', 'top', 'bottom'].map((side) => parseFloat(plate[side]));
        if (box.left + left < view.left + 8 || box.right - right > view.right - 8) found.push(unit.dataset.unit + ' leaves the window');
        if (box.top + top < roof - 0.5 || box.bottom - bottom > floor + 0.5) found.push(unit.dataset.unit + ' lies under what is above or below it');
        for (const part of unit.querySelectorAll('button, [role=slider], .board-valves')) {
          if (!isThere(part)) continue;
          const own = boxOf(part);
          if (own.left < box.left + left - 0.5 || own.right > box.right - right + 0.5 || own.top < box.top + top - 0.5 || own.bottom > box.bottom - bottom + 0.5) {
            found.push(unit.dataset.unit + ': ' + nameOf(part) + ' stands out of its plate');
          }
        }
        for (const press of unit.querySelectorAll('.footswitch, .board-hear-it, [role=slider]')) if (!isFree(press)) found.push(unit.dataset.unit + ': ' + nameOf(press) + ' is out of reach');
      }
      return found;
    })()`);

    it.each(COMPUTERS)('has all seven units whole on the screen of %s', async (_, size) => {
      await board(size);
      expect(await cut()).toEqual([]);
      // With something in every place.
      await page.evaluate(`studio.dispatch({ type: 'setSound', track: trackNow().id, patch: { ...trackNow().patch, dirt: { ...trackNow().patch.dirt, kind: 'octaveFuzz' }, shape: { ...trackNow().patch.shape, amp: 'smallStudio', cab: 'cab4x12Vintage', mic: 'blend57121', ampMod: 'hotRod' } } })`);
      await page.rest();
      expect(await cut(), 'with the longest names').toEqual([]);
    });

    it.each([...COMPUTERS, ...PHONES])('keeps eight pixels between what is next to each other on %s', async (_, size) => {
      await board(size);
      const near = await page.evaluate<string[]>(`[...document.querySelectorAll('.board .board-knobs')].flatMap((knobs) => {
        const boxes = [...knobs.children].map(boxOf);
        return boxes.slice(1).flatMap((box, i) => box.top < boxes[i].bottom && box.left - boxes[i].right < 7.5 ? [nameOf(knobs.children[i + 1]) + ' ' + (box.left - boxes[i].right).toFixed(1)] : []);
      })`);
      expect(near).toEqual([]);
      const switches = await page.evaluate<string[]>(`(() => {
        const all = [...document.querySelectorAll('.board .footswitch')];
        const boxes = all.map(boxOf);
        return all.flatMap((one, i) => [
          ...(boxes[i].width < 63.5 || boxes[i].height < 63.5 ? [nameOf(one) + ' is ' + Math.round(boxes[i].width) + ' x ' + Math.round(boxes[i].height)] : []),
          ...boxes.slice(i + 1).flatMap((box, j) => {
            const beside = Math.max(box.left - boxes[i].right, boxes[i].left - box.right);
            const below = Math.max(box.top - boxes[i].bottom, boxes[i].top - box.bottom);
            return Math.max(beside, below) < 7.5 ? [nameOf(one) + ' and ' + nameOf(all[i + 1 + j])] : [];
          }),
        ]);
      })()`);
      expect(switches).toEqual([]);
    });

    /** Everything that can be turned, somewhere between the two ends of its way. */
    const turnAll = (share: number) =>
      page.evaluate(`{
        const { id, patch } = trackNow();
        const [half, full] = [${share}, ${share * 2 - 1}];
        studio.dispatch({ type: 'setSound', track: id, patch: {
          ...patch, macros: patch.macros.map(() => half), dirt: { ...patch.dirt, kind: 'fuzz', amount: half, tone: half },
          shape: { ...patch.shape, gate: half, squash: half, room: half, low: full, mid: full, high: full },
        } });
      }`).then(page.rest);

    it.each([...COMPUTERS, ...PHONES])('has the number of every knob in the middle of its dial, clear of what is drawn around it, on %s', async (_, size) => {
      await board(size);
      expect(await page.evaluate(`onNumbers('.board')`), 'as the sound has it').toEqual([]);
      // At a sixth of its way the pointer stands beside the number.
      for (const share of [0, 1 / 6, 1]) {
        await turnAll(share);
        expect(await page.evaluate(`onNumbers('.board')`), `turned to ${share.toFixed(2)}`).toEqual([]);
      }
    });

    it('writes on every knob what it is turned to, more brightly and with an arrow back once somebody has turned it', async () => {
      await board(LAPTOP);
      const on = (label: string) => page.evaluate<[string, string, string, boolean]>(`(() => {
        const dial = document.querySelector('.board [role=slider][aria-label="${label}"]');
        const number = dial.querySelector('.knob-number');
        return [number.innerText.trim(), getComputedStyle(number).color, dial.getAttribute('aria-valuetext'), dial.querySelector('.knob-back') !== null];
      })()`);
      await turnAll(0.65);
      const numbers = await page.evaluate<string[][]>(`[...document.querySelectorAll('.board .knob')].map((e) => [e.querySelector('[role=slider]').ariaLabel, e.querySelector('.knob-number').innerText.trim()])`);
      expect(numbers).toEqual([
        ['Tone', '65'], ['Sustain', '65'], ['Input gate', '−41'], ['Leveller amount', '65'], ['Dirt amount', '65'], ['Dirt tone', '65'],
        ['Gain', '65'], ['Bass', '+4'], ['Middle', '+4'], ['Treble', '+4'], ['Motion amount', '65'], ['Echo amount', '65'], ['Reverb', '65'], ['Room', '65'],
      ]);
      const [, bright, said, hasArrow] = await on('Bass');
      expect([said, hasArrow]).toEqual(['+4 dB', true]);
      // As the sound has it, it is there and holds back.
      await page.evaluate(`studio.dispatch({ type: 'setPreset', track: trackNow().id, preset: trackNow().patch.id })`);
      await page.rest();
      const [number, quiet, , stillHasArrow] = await on('Bass');
      expect(number).toMatch(/^[+−]?\d+$/);
      expect([quiet === bright, stillHasArrow]).toEqual([false, false]);
    });

    it('has all seven beside Roadie on a laptop', async () => {
      await board(LAPTOP);
      await askRoadie();
      expect(await cut()).toEqual([]);
    });

    it('is whole in every window higher than the lowest in which it is whole', async () => {
      await board([1440, 900]);
      for (const width of [800, 900, 1024, 1150, 1180, 1280, 1366, 1440, 1920]) {
        await page.size(width, 900);
        const cutAt = await page.evaluate<string[]>(`(() => {
          const [board, units] = ['.board', '.board-units'].map((one) => document.querySelector(one));
          const found = [];
          let whole = false;
          board.style.flex = 'none';
          for (let height = 120; height <= 500; height += 0.5) {
            board.style.height = height + 'px';
            const missing = units.scrollHeight - units.clientHeight;
            if (missing <= 0) whole = true;
            else if (whole) found.push(missing + ' px at ' + height);
          }
          board.removeAttribute('style');
          return whole ? found : ['is never whole'];
        })()`);
        expect(cutAt, `${width} px wide`).toEqual([]);
      }
    });

    it('lays nothing over a word, however little height it is left', async () => {
      await board([1440, 900]);
      for (const width of [800, 1024, 1180, 1440, 1920]) {
        await page.size(width, 900);
        const covered = await page.evaluate<string[]>(`(() => {
          const board = document.querySelector('.board');
          const found = new Set();
          board.style.flex = 'none';
          for (let height = 137; height <= 440; height += height < 260 ? 1.5 : 12) {
            board.style.height = height + 'px';
            for (const unit of document.querySelectorAll('.board [data-unit]')) {
              const words = linesOf(unit).filter(({ height }) => height > 10).map(({ left, right, top, bottom, height }) => ({ left, right, top: top + height * 0.2, bottom: bottom - height * 0.2 }));
              const marks = [...unit.querySelectorAll('.caret path, .footswitch-ring, .board-valves svg')].filter(isThere);
              for (const mark of marks) {
                if (words.some((word) => lies(word, boxOf(mark)))) found.add(unit.dataset.unit + ': ' + (mark.closest('.caret') ? 'the chevron' : nameOf(mark)) + ' lies on a word');
              }
              words.forEach((word, i) => { if (words.slice(i + 1).some((other) => lies(word, other))) found.add(unit.dataset.unit + ': a word lies on another'); });
            }
          }
          board.removeAttribute('style');
          return [...found];
        })()`);
        expect(covered, `${width} px wide`).toEqual([]);
      }
    });

    /** Chooses everything there is, one after the other, and tells what does not fit: in the room the board has, or in each of these. */
    const chooseAll = (rooms: Size[] = []) => page.evaluate<string[]>(`(async () => {
      const [kinds, pedals, voices] = await Promise.all(['kinds', 'pedals', 'voices'].map((one) => import('/src/ui/board/' + one + '.ts')));
      const board = document.querySelector('.board');
      const rooms = ${JSON.stringify(rooms)};
      const choices = voices.voiceChoices(studio.catalog, false);
      const real = (list) => list.filter(({ value }) => value !== 'none');
      const at = (list, i) => list[i % list.length].value;
      const found = new Set();
      const look = (where) => {
        for (const name of document.querySelectorAll('.board .button b, .board .board-unit-note')) {
          const box = boxOf(name);
          const isWhole = linesOf(name).every((line) => line.left > box.left - 1 && line.right < box.right + 1 && line.top + line.height * 0.2 > box.top - 1 && line.bottom - line.height * 0.2 < box.bottom + 1);
          if (!isWhole) found.add(name.innerText + ' is cut' + where);
        }
        for (const unit of document.querySelectorAll('.board [data-unit]')) {
          const plate = boxOf(unit);
          for (const part of [...unit.querySelectorAll('button, [role=slider], .board-valves')].filter(isThere)) {
            const { left, right } = boxOf(part);
            if (left < plate.left - 0.5 || right > plate.right + 0.5) found.add(unit.dataset.unit + ': ' + nameOf(part) + ' stands out of its plate' + where);
          }
        }
      };
      if (rooms.length) board.style.flex = 'none';
      // Every microphone before every cabinet, and meanwhile everything else more than once.
      for (let i = 0; i < kinds.CABS.length * kinds.MICS.length; i++) {
        const round = Math.floor(i / kinds.CABS.length);
        const sound = [
          [pedals.withDirt, at(real(kinds.DIRTS), i)], [pedals.withMotion, at(real(kinds.MOTIONS), i)], [pedals.withAmp, at(kinds.AMPS, i)],
          [pedals.withCab, at(kinds.CABS, i)], [pedals.withMic, at(kinds.MICS, round)],
        ].reduce((sound, [change, kind]) => change(sound, kind), voices.withVoice(studio.catalog.patches[0], choices[i % choices.length]));
        const shape = { ...sound.shape, comp: at(kinds.COMPS, i), ampMod: at(kinds.AMP_MODS, i + round), echoKind: at(kinds.ECHOES, i), spaceKind: at(kinds.SPACES, i) };
        studio.dispatch({ type: 'setSound', track: trackNow().id, patch: { ...sound, shape } });
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        for (const [width, height] of rooms) {
          board.style.width = width + 'px';
          board.style.height = height + 'px';
          look(' at ' + width + ' x ' + height);
        }
        if (!rooms.length) look('');
      }
      board.removeAttribute('style');
      return [...found];
    })()`);

    it('writes out every name that can be chosen, in every form it has', async () => {
      await board([2560, 1200]);
      expect(await chooseAll([[768, 180], [768, 480], [980, 180], [980, 240], [980, 260], [1116, 180], [1116, 200], [1302, 140], [1302, 180], [1352, 140], [1312, 240]])).toEqual([]);
    });

    it.each(PHONES)('writes out every name that can be chosen, on its plate, on %s', async (_, size) => {
      await board(size);
      expect(await chooseAll()).toEqual([]);
    });

    it('names what lies below the instrument where there is room for all of it, and keeps the chevron at the name', async () => {
      await board([1920, 1080]);
      const seen: string[] = [];
      for (const size of [[1920, 1080], LAPTOP, [1440, 900]] as Size[]) {
        await page.size(...size);
        const labels = await page.evaluate<{ words: string; cut: boolean; gap: number }[]>(`(async () => {
          const labels = new Map();
          for (const patch of studio.catalog.patches.filter(({ layers }) => layers.length > 1)) {
            studio.dispatch({ type: 'setSound', track: trackNow().id, patch });
            await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
            const unit = document.querySelector('[data-unit=instrument]');
            const more = unit.querySelector('.board-unit-more');
            if (!more || labels.has(more.textContent)) continue;
            const box = boxOf('[data-unit=instrument] small');
            const lines = [more.previousSibling, more].map((node) => {
              const range = document.createRange();
              range.selectNodeContents(node);
              const { right, top, bottom, height } = range.getBoundingClientRect();
              return { text: node.textContent, right, top: top + height * 0.2, bottom: bottom - height * 0.2 };
            }).filter(({ top }) => top < box.bottom - 1);
            labels.set(more.textContent, {
              words: lines.map(({ text }) => text).join(''),
              cut: lines.some(({ right, bottom }) => right > box.right + 1 || bottom > box.bottom + 1),
              gap: boxOf(unit.querySelector('.caret .icon')).left - Math.max(...linesOf(unit.querySelector('b')).map(({ right }) => right)),
            });
          }
          return [...labels.values()];
        })()`);
        expect(labels.length).toBeGreaterThan(3);
        expect(labels.filter(({ cut }) => cut).map(({ words }) => words), `cut at ${size[0]}`).toEqual([]);
        expect(labels.filter(({ gap }) => gap > 12).map(({ words, gap }) => `${words}: ${Math.round(gap)}`), `the chevron at ${size[0]}`).toEqual([]);
        seen.push(...labels.map(({ words }) => words));
      }
      // Both happen: it is named where it fits, and left out where it does not.
      expect(seen).toEqual(expect.arrayContaining(['Instrument', expect.stringContaining(', with ')]));
    });

    it.each(COMPUTERS)('keeps names, knobs and switches in sight under a pinned song on %s', async (_, size) => {
      await board(size);
      await pinSong();
      expect(await page.evaluate<string[]>(`(() => {
        const said = [...document.querySelectorAll('.pinned, .sound-title h1, .sound-title button'), document.querySelector('.sound-title p')].flatMap((e) => e.matches('p') ? linesOf(e) : [boxOf(e)]);
        const found = [];
        for (const unit of document.querySelectorAll('.board [data-unit]')) {
          for (const part of unit.querySelectorAll('.footswitch, .board-hear-it, [role=slider]')) if (!isFree(part)) found.push(unit.dataset.unit + ': ' + nameOf(part) + ' is out of reach');
          for (const name of unit.querySelectorAll('.button b')) {
            for (const line of linesOf(name)) {
              if (said.some((other) => lies(line, other))) found.push(unit.dataset.unit + ': ' + name.innerText + ' lies on what is above it');
              // Both ends of its letters show.
              const ends = [line.top + 4, line.bottom - 4].map((y) => document.elementFromPoint(line.left + 2, y));
              if (!ends.every((there) => unit.contains(there))) found.push(unit.dataset.unit + ': ' + name.innerText + ' is cut');
            }
          }
        }
        return found;
      })()`)).toEqual([]);
    });

    it.each([...COMPUTERS, ...PHONES])('says in words where echo and space stand, in a place of its own, on %s', async (_, size) => {
      await board(size);
      const path = () => page.text('[aria-label="Signal chain"]');
      expect(await path()).toMatch(/Amp → Motion → Echo → Space$/);
      const chain = `(() => {
        const chain = document.querySelector('[aria-label="Signal chain"]');
        // On a phone it stands at the end of what a thumb scrolls.
        chain.parentElement.scrollIntoView({ block: 'nearest', inline: 'nearest' });
        const floor = Math.min(...[...document.querySelectorAll('.surface, .mobile-nav')].map((e) => boxOf(e).top).filter((top) => top > Math.max(boxOf('.board').top, innerHeight / 3)));
        const others = [...document.querySelectorAll('.board [data-unit], .board-hear-it, .sound-title h1, .sound-title button, .pinned, .second-row')].filter(isThere);
        return linesOf(chain).flatMap((line) => [
          ...(line.left < 8 || line.right > innerWidth - 8 || line.bottom > floor + 0.5 ? ['leaves its place'] : []),
          ...others.filter((other) => lies(line, boxOf(other))).map((other) => 'lies on ' + (other.dataset.unit ?? nameOf(other))),
        ]);
      })()`;
      expect(await page.evaluate<string[]>(chain)).toEqual([]);
      // A question that stands beside its answers stands on one line with them.
      expect(await page.evaluate(`(() => {
        const [question, answer] = ['.board-route > span', '.board-route .chooser button > span'].map((what) => document.querySelector(what));
        const lineOf = (e) => {
          const mark = e.appendChild(document.createElement('i'));
          mark.style.display = 'inline-block';
          const { bottom } = boxOf(mark);
          mark.remove();
          return bottom;
        };
        return boxOf(question).right > boxOf(answer).left ? 0 : Math.abs(lineOf(question) - lineOf(answer));
      })()`)).toBeLessThan(0.5);
      const isBefore = () => page.evaluate<boolean>('trackNow().patch.shape.preEcho');
      await page.press('Before the amp');
      expect([await isBefore(), await path()]).toEqual([true, expect.stringMatching(/Echo → Space → Amp → Motion$/)]);
      // Where they already stand there is nothing to do, nor to undo.
      const revision = await page.evaluate('studio.view.revision');
      await page.press('Before the amp');
      expect(await page.evaluate('studio.view.revision')).toBe(revision);
      await page.press('After the amp');
      expect(await isBefore()).toBe(false);
    });

    it.each<[string, Size]>([['the smallest computer', SMALL], ['an older laptop', [1366, 768]], ['a laptop that is not wide', [1440, 900]]])(
      'names at its edge, beside Roadie, what has no room there, and goes to it, on %s',
      async (_, size) => {
        await board(size);
        await askRoadie();
        const out = () => page.evaluate<string[]>(`[...document.querySelectorAll('.board [data-unit]')].filter((unit) => !isFree(unit) || boxOf(unit).left < boxOf('.view-main').left).map((unit) => unit.getAttribute('aria-label').replace('No ', '').toLowerCase())`);
        const named = () => page.evaluate<string[]>(`[...document.querySelectorAll('.board-beyond')].flatMap((e) => e.innerText.trim().toLowerCase().split('\\n'))`);
        const before = await out();
        expect(before).toContain('space');
        expect(await named()).toEqual(expect.arrayContaining(before));
        await page.tap('.board-beyond');
        await page.until(`isFree(document.querySelector('[data-unit=${before[0] === 'amp' ? 'amp' : before[0]}] .footswitch, [data-unit=${before[0]}] .button'))`);
        // On to the end, where nothing more is promised on that side.
        for (let i = 0; i < 3 && (await out()).includes('space'); i++) {
          await page.evaluate(`[...document.querySelectorAll('.board-beyond')].at(-1).click()`);
          await page.rest();
          await page.rest();
        }
        expect(await out()).not.toContain('space');
        expect(await named()).toEqual(expect.arrayContaining(['instrument']));
      },
    );

    it('brings the whole of a unit into sight as soon as something in it has the focus', async () => {
      await board(SMALL);
      await askRoadie();
      await page.evaluate(`document.querySelector('.board [data-unit=instrument] .button').focus()`);
      const seen = new Set<string>();
      for (let i = 0; i < 60; i++) {
        await tab();
        const at = await page.evaluate<{ unit: string; whole: boolean } | null>(`(async () => {
          await new Promise((done) => setTimeout(done, 60));
          const unit = document.activeElement.closest('.board [data-unit]');
          if (!unit) return null;
          const [box, view] = [unit, '.view-main'].map(boxOf);
          const covers = [...document.querySelectorAll('.board-beyond')].some((edge) => share(edge, unit));
          return { unit: unit.dataset.unit, whole: box.left >= view.left && box.right <= view.right && !covers };
        })()`);
        if (!at) {
          if (seen.size) break;
          continue;
        }
        expect(at.whole, `${at.unit}, stop ${i}`).toBe(true);
        seen.add(at.unit);
      }
      expect([...seen]).toEqual(['instrument', 'leveler', 'dirt', 'amp', 'motion', 'echo', 'space']);
    });

    it.each(PHONES)('can be heard while any of its knobs is turned on %s', async (_, size) => {
      await board(size);
      for (const unit of ['instrument', 'amp', 'echo']) {
        await page.evaluate(`document.querySelector('[data-unit=${unit}]').scrollIntoView({ block: 'center' })`);
        await page.rest();
        expect([unit, await page.evaluate(`isFree(document.querySelector('.board-hear-it'))`)]).toEqual([unit, true]);
      }
      await page.evaluate(`document.querySelector('[data-unit=space]').scrollIntoView({ block: 'end' })`);
      await page.rest();
      expect(await page.evaluate(`[...document.querySelectorAll('[data-unit=space] [role=slider], .board-hear-it')].map((e) => [nameOf(e), isFree(e)])`))
        .toEqual([['Reverb', true], ['Room', true], ['Hear it', true]]);
      // Its word is there to be read, so that nobody takes it for the play button of the song.
      expect(await page.evaluate(`linesOf(document.querySelector('.board-hear-it')).some(({ height }) => height > 10)`)).toBe(true);
      await page.tap('.board-hear-it');
      expect(await page.evaluate('[studio.demoIsPlaying, studio.status.state]')).toEqual([true, 'stopped']);
      expect(await page.text('.board-hear-it')).toBe('Stop');
    });

    it('lights a lamp only for what is heard, and its switch brings that in', async () => {
      await board(LAPTOP);
      const echo = () => page.evaluate<[string, number, boolean]>(`[
        document.querySelector('[data-unit=echo] .footswitch').getAttribute('aria-checked'), trackNow().patch.macros[4], trackNow().patch.bypass.echo,
      ]`);
      // The opening sound has its echo switched on and turned down to nothing.
      expect(await echo()).toEqual(['false', 0, false]);
      await page.key('5');
      const [lit, amount, off] = await echo();
      expect([lit, off]).toEqual(['true', false]);
      expect(amount).toBeGreaterThan(0.2);
      await page.key('5');
      expect(await echo()).toEqual(['false', amount, true]);
      await page.tap('[data-unit=echo] .footswitch');
      expect(await echo()).toEqual(['true', amount, false]);
      await dispatch({ type: 'undo' });
      await dispatch({ type: 'undo' });
      await dispatch({ type: 'undo' });
      expect(await echo()).toEqual(['false', 0, false]);
    });

    it('answers a key for which nothing stands there, and tells those who cannot see a lamp what a key has done', async () => {
      await board(LAPTOP);
      // Apart from the order of the units, and from the line of the sound, which says once that it is not as it was.
      const said = () => page.evaluate<string[]>(`[...document.querySelectorAll('[role=status]:not(.board-path, .sound-state)')].map((e) => e.textContent).filter(Boolean)`);
      const revision = await page.evaluate('studio.view.revision');
      await page.key('2');
      expect(await page.text('.pedal-notice')).toBe('No dirt in this sound');
      expect(await page.evaluate('studio.view.revision')).toBe(revision);
      await page.key('1');
      expect(await said()).toEqual(['Leveller off']);
      expect(await page.has('.pedal-notice'), 'the lamp says it to everybody else').toBe(false);
      await page.key('1');
      expect(await said()).toEqual(['Leveller on']);
      await page.key('5');
      expect(await said()).toEqual(['Echo on']);
    });

    it.each<[string, Size]>([['a laptop', LAPTOP], ['a phone', PHONE]])('answers to the words that can be read on it, on %s', async (_, size) => {
      await board(size);
      expect(await page.evaluate<string[]>(`[...document.querySelectorAll('.board button')].filter((e) => isThere(e) && e.ariaLabel).flatMap((e) => {
        const name = e.ariaLabel.toLowerCase();
        return e.innerText.toLowerCase().split(/\\s+/).filter((word) => word && !name.includes(word)).map((word) => word + ' is not in ' + e.ariaLabel);
      })`)).toEqual([]);
      expect(await page.evaluate(`[...document.querySelectorAll('.board button')].filter((e) => e.innerText.trim() === 'Info').map((e) => e.ariaLabel)`)).toEqual(['Info about the rig']);
    });

    it('says why the microphone does nothing', async () => {
      await board(LAPTOP);
      const mic = () => page.evaluate<string>(`[...document.querySelectorAll('[data-unit=amp] .button')].map((e) => e.innerText.replace(/\\s+/g, ' ').trim()).find((text) => text.startsWith('Mic'))`);
      const shape = (change: object) =>
        page.evaluate(`studio.dispatch({ type: 'setSound', track: trackNow().id, patch: { ...trackNow().patch, shape: { ...trackNow().patch.shape, ...${JSON.stringify(change)} } } })`).then(page.rest);
      await shape({ amp: 'tweed', cab: 'combo1x8', mic: 'ribbon121' });
      expect(await mic()).toBe('Mic Soft ribbon');
      await shape({ cab: 'direct' });
      expect(await mic()).toBe('Mic Not used with Direct');
      // The cabinet that belongs to this one is none.
      await shape({ amp: 'acoustic', cab: 'matched' });
      expect(await mic()).toBe('Mic Not used with this amp');
    });

    it.each<[string, Size]>([['a laptop', LAPTOP], ['the smallest computer', SMALL], ['a phone', PHONE]])(
      'tells about amp, cabinet and microphone under the names on the unit, on %s',
      async (_, size) => {
        await board(size);
        await page.evaluate(`document.querySelector('.board-amp-info').scrollIntoView({ block: 'center' })`);
        await page.tap('.board-amp-info');
        const names = await page.evaluate<string[]>(`[...document.querySelectorAll('[data-unit=amp] .button b')].map((e) => e.innerText)`);
        const headings = await page.evaluate<string[]>(`[...document.querySelectorAll('.rig-popover :is(h2, h3)')].map((e) => e.innerText)`);
        expect(headings).toHaveLength(3);
        for (const heading of headings) expect(names).toContain(heading);
        // The room that the button leads to has another name for most of them.
        const shelf = await page.evaluate<(string | null)[]>(`import('/src/ui/showroom/catalog.ts').then(({ ampHistoryOf, cabHistoryOf, micHistoryOf }) => {
          const { amp, cab, mic } = trackNow().patch.shape;
          return [ampHistoryOf(amp), cabHistoryOf(cab), micHistoryOf(mic)].map(({ name }, i) => (name === ${JSON.stringify(headings)}[i] ? null : name));
        })`);
        expect(shelf.filter(Boolean)).toHaveLength(2);
        const lines = await page.evaluate<string[]>(`[...document.querySelectorAll('.rig-popover small')].map((e) => e.innerText)`);
        shelf.forEach((name, i) => (name ? expect(lines[i]).toContain(`In the Showroom: ${name}`) : expect(lines[i]).not.toContain('Showroom')));
        expect(await page.evaluate<string[]>(`[...document.querySelectorAll('.rig-popover button')].map((e) => e.innerText.trim())`)).toEqual(['Open in Showroom']);
        const faults = await page.evaluate<string[]>(`(() => {
          const panel = document.querySelector('.popover');
          const found = [...panel.querySelectorAll('a')].filter((a) => boxOf(a).height < 24).map((a) => nameOf(a) + ' is ' + boxOf(a).height + ' high');
          if (panel.scrollWidth > panel.clientWidth + 1) found.push('goes on sideways');
          if (innerWidth > 800 && panel.scrollHeight > panel.clientHeight + 1) found.push('has to be scrolled');
          return found;
        })()`);
        expect(faults).toEqual([]);
      },
    );

    it('says which instrument is only a stand-in', async () => {
      await board(LAPTOP);
      const { id, name } = await page.evaluate<{ id: string; name: string }>(`(() => {
        const patch = studio.catalog.patches.find(({ layers }) => layers[0].voice.type === 'sampled');
        const id = patch.layers[0].voice.instrument;
        studio.dispatch({ type: 'setPreset', track: trackNow().id, preset: patch.id });
        return { id, name: studio.catalog.instruments.find((one) => one.id === id).name };
      })()`);
      const state = async (state: string) => {
        await page.evaluate(`{
          const states = new Map([[${JSON.stringify(id)}, { state: '${state}' }]]);
          Object.defineProperty(studio, 'instruments', { configurable: true, get: () => states });
          studio.dispatch({ type: 'setTempo', bpm: 80 + Math.random() * 40 });
        }`);
        await page.rest();
      };
      const unit = () => page.evaluate<string[]>(`['small', 'b'].map((part) => document.querySelector('[data-unit=instrument] .button ' + part).innerText)`);
      await state('ready');
      expect(await unit()).toEqual([expect.stringMatching(/^Instrument/), name]);
      await state('missing');
      expect(await unit()).toEqual(['Stand-in for', name]);
      await page.tap('[data-unit=instrument] .button');
      expect(await page.evaluate(`document.querySelector('.menu [aria-checked=true] small').innerText`)).toMatch(/stand-in/i);
      await page.key('Escape');
      // Where the least room is left for it.
      await page.size(...SMALL);
      await pinSong();
      await dispatch({ type: 'setPreset', track: 1, preset: await page.evaluate(`studio.catalog.patches.find(({ layers }) => layers[0].voice.instrument === ${quoted(id)}).id`) });
      await state('missing');
      expect(await page.evaluate(`isThere(document.querySelector('[data-unit=instrument] .button small'))`)).toBe(true);
      expect(await unit()).toEqual(['Stand-in for', name]);
    });

    it.each<[string, Size]>([['a laptop', LAPTOP], ['the smallest computer', SMALL], ['a tablet on its side', WIDE_TABLET]])('has the names of its units on one line on %s', async (_, size) => {
      await board(size);
      const tops = await page.evaluate<number[]>(`[...document.querySelectorAll('.board [data-unit] .button small')].filter((e) => !['Cab', 'Mic'].includes(e.innerText)).map((e) => linesOf(e)[0].top)`);
      expect(tops.length).toBeGreaterThanOrEqual(8);
      expect(Math.max(...tops) - Math.min(...tops)).toBeLessThan(1);
    });

    it('has one knob called Gain, also for a guitar that is plugged in', async () => {
      await board(LAPTOP);
      await page.evaluate(`studio.dispatch({ type: 'setSound', track: trackNow().id, patch: { ...trackNow().patch, layers: [{ ...trackNow().patch.layers[0], voice: { type: 'live', gainDb: 0, gate: 0.3 } }] } })`);
      await page.rest();
      const knobs = await page.evaluate<string[][]>(`[...document.querySelectorAll('.board .knob')].map((one) => [one.closest('[data-unit]').dataset.unit, one.querySelector('[role=slider]').ariaLabel, one.innerText.replace(/[^a-z ]/gi, '').trim()])`);
      expect(knobs.slice(0, 2)).toEqual([['instrument', 'Input gain', 'Input'], ['instrument', 'Gate', 'Gate']]);
      expect(knobs.filter(([, , word]) => word === 'Gain')).toEqual([['amp', 'Gain', 'Gain']]);
    });

    it.each(['a guest', 'somebody who has to go to the desktop app for it'])('tells %s how the instrument is heard, clear of its name and its knobs in every window', async (who) => {
      const isGuest = who === 'a guest';
      if (isGuest) {
        page = await look.guest({ size: LAPTOP });
        await page.evaluate(HELP);
        await page.press('Pedalboard');
      } else {
        await board(LAPTOP);
        await page.evaluate(`studio.dispatch({ type: 'setSound', track: trackNow().id, patch: { ...trackNow().patch, layers: [{ ...trackNow().patch.layers[0], voice: { type: 'live', gainDb: 0, gate: 0.3 } }] } })`);
      }
      const faults = () => page.evaluate<string[]>(`(() => {
        const found = [];
        const note = document.querySelector('.board-unit-note');
        const unit = note.closest('.board-unit');
        const [box, words] = [boxOf(unit), linesOf(note)];
        const parts = [...unit.querySelectorAll('.knob, .board-unit-kind small, .board-unit-kind b')].filter(isThere).map((e) => [nameOf(e), e.matches('.knob') ? [boxOf(e)] : linesOf(e)]);
        for (const [name, lines] of [...parts, ['the sentence', words]]) if (lines.some(({ top, bottom }) => top < box.top - 1 || bottom > box.bottom + 1)) found.push(name + ' stands out of the unit');
        // The box of a line is 3 px higher than what is drawn of it.
        const drawn = ({ left, right, top, bottom }) => ({ left, right, top: top + 1.5, bottom: bottom - 1.5 });
        for (const [name, lines] of parts) if (lines.some((p) => words.some((q) => lies(drawn(p), drawn(q))))) found.push('the sentence lies over ' + name);
        return found;
      })()`);
      // The last ones have the least height there is.
      for (const [name, size] of [...COMPUTERS, ['a small laptop under the bars of its browser', [1366, 641]], ['a wide and low window', [1536, 700]]] as [string, Size][]) {
        await page.size(...size);
        await page.rest();
        expect(await faults(), name).toEqual([]);
      }
      if (isGuest) return;
      for (const [name, size] of PHONES) {
        await page.size(...size);
        await page.rest();
        await pane('board');
        expect(await faults(), name).toEqual([]);
      }
    });

    it.each<[string, Size]>([['a laptop', LAPTOP], ['the smallest computer', SMALL], ['an upright tablet', TABLET], ['a phone', PHONE], ['a phone on its side', ON_ITS_SIDE]])(
      'has small words that stand out enough on the lit plate of the amplifier, on %s',
      async (_, size) => {
        await board(size);
        await page.evaluate(`document.querySelector('[data-unit=amp]').scrollIntoView({ block: 'center', inline: 'center' })`);
        await page.rest();
        const words = ['.board-amp-header small', '.board-amp-rig small', '.board-amp-rig > :last-child small', '.board-amp-info', '.knob-name', '.knob-number'];
        for (const what of isPhone(size) ? words : [...words, '.footswitch kbd']) expect(await contrast(`[data-unit=amp] ${what}`), what).toBeGreaterThanOrEqual(4.5);
      },
    );

    it('leaves the amplifier on the design page of the website whole, which has its look from here', async () => {
      await board(PHONE);
      // The parts of `design/pages/LiveAmp.tsx`, in the same order.
      await page.evaluate(`import('/src/design/pages/pages.css').then(() => {
        const copy = (part) => document.querySelector('[data-unit=amp] ' + part).cloneNode(true);
        document.body.insertAdjacentHTML('beforeend', '<div id="live-amp" class="amp-demo" style="position: absolute; inset: 0 0 auto; padding: 16px"><section class="amp-front board-unit" data-unit="amp"><div class="amp-front-knobs"></div></section></div>');
        const knobs = document.querySelector('.amp-front-knobs');
        for (let i = 0; i < 5; i++) knobs.append(copy('.knob'));
        knobs.before(copy('.board-valves'));
        knobs.after(copy('.footswitch'));
        document.querySelector('#root').remove();
      })`);
      for (const width of [320, 390, 480, 600, 768, 799, 1024]) {
        await page.size(width, 900);
        await page.rest();
        const faults = await page.evaluate<string[]>(`(() => {
          const parts = [...document.querySelectorAll('#live-amp :is(.knob, .footswitch, .board-valves)')].filter(isThere);
          const [plate, found] = [boxOf('.amp-front'), []];
          if (parts.length !== 7) found.push(parts.length + ' parts');
          for (const part of parts) {
            const { left, right, top, bottom } = boxOf(part);
            if (left < plate.left || right > plate.right || top < plate.top || bottom > plate.bottom) found.push(nameOf(part) + ' stands beside the plate');
          }
          parts.forEach((one, i) => parts.slice(i + 1).forEach((other) => share(one, other) && found.push(nameOf(one) + ' lies on ' + nameOf(other))));
          return found;
        })()`);
        expect(faults, `${width} px wide`).toEqual([]);
      }
    });
  });

  describe('the mixer', { timeout: 90_000 }, () => {
    const isUpright = ([width, height]: Size) => isPhone([width, height]) && height > width;
    /** Under the bars of its browser, on its side and upright. */
    const LOW: [string, Size][] = [['a phone on its side under the bars of its browser', [844, 340]], ['an upright phone under them', [393, 660]], ['a small one', [320, 568]]];
    const EVERYWHERE = [...COMPUTERS, ...PHONES, ...LOW, ['a laptop at twice its size', [768, 432]] as [string, Size]];
    const open = (size: Size) => (isPhone(size) ? pane('mix') : page.tap('.second-row [data-value=mix]')).then(() => page.until('document.querySelector(".mix-scale")')).then(page.rest);
    /** With names as long as any that the sounds come with. */
    const add = async (count: number) => {
      await page.evaluate(`{
        const longest = (name) => Math.max(...name.split(' ').map((word) => word.length));
        const long = [...studio.catalog.patches].sort((a, b) => longest(b.name) - longest(a.name) || b.name.length - a.name.length);
        while (studio.view.project.tracks.length < ${count}) studio.dispatch({ type: 'addTrack', preset: long[studio.view.project.tracks.length].id });
      }`);
      await page.rest();
    };
    /** The song it opens with has four tracks, a new one has one. */
    const mixer = async (size: Size, tracks = 4, query = '') => {
      await home(size, query);
      if (tracks > 1) await dispatch({ type: 'newProject', template: 'slowSoul' });
      if (tracks === 0) await dispatch({ type: 'deleteTrack', track: await page.evaluate('studio.view.project.tracks[0].id') });
      await open(size);
      if (tracks > 4) await add(tracks);
    };
    const setMix = (track: number, change: object) =>
      page.evaluate(`{ const { id, mix } = studio.view.project.tracks[${track}]; studio.dispatch({ type: 'setMix', track: id, mix: { ...mix, ...${JSON.stringify(change)} } }); studio.dispatch({ type: 'endGesture' }); }`).then(page.rest);
    const mixOf = (track: number) => page.evaluate<{ volume: number; pan: number; mute: boolean; solo: boolean }>(`studio.view.project.tracks[${track}].mix`);
    /** All that shows of a strip, and what of it can be touched. */
    const SHOWS = `
      window.shown = (e) => linesOf(e).flatMap(({ left, right, top, bottom }) => {
        for (let around = e; !around.matches('.strip'); around = around.parentElement) {
          if (getComputedStyle(around).overflow === 'visible') continue;
          const box = boxOf(around);
          [left, right, top, bottom] = [Math.max(left, box.left), Math.min(right, box.right), Math.max(top, box.top), Math.min(bottom, box.bottom)];
        }
        return right - left > 2 && bottom - top > 4 ? [{ left, right, top, bottom }] : [];
      });
      window.partsOf = (strip) => {
        const all = (selector) => [...strip.querySelectorAll(selector)].filter(isThere);
        const words = (selector, what) => all(selector).flatMap((e) => shown(e).map((box) => ({ e, what: what ?? nameOf(e), box })));
        const boxes = (selector, what) => all(selector).map((e) => ({ e, what, box: boxOf(e) }));
        return {
          names: words('.strip-name :is(b, small)'),
          rest: [...words('.knob-name'), ...words('.strip .button'), ...words('.level-text', 'the number'), ...boxes('.level-text .icon', 'the arrow'), ...boxes('.knob-way', 'a dial'), ...boxes('.button .lamp', 'a lamp')],
          fader: boxes('.fader', 'the fader').concat(boxes('.meter', 'the meter')),
          drawn: [...boxes('.lamp', 'a lamp'), ...boxes('.fader-handle', 'the handle'), ...boxes('.strip-level > i', 'a line of the scale')],
        };
      };
    `;
    /** What lies on a line, on something else or outside its strip. */
    const strayed = () => page.evaluate<string[]>(`[...document.querySelectorAll('.strip')].flatMap((strip) => {
      const own = boxOf(strip);
      const { names, rest, fader, drawn } = partsOf(strip);
      const found = [];
      const inside = (least) => ({ what, box }) => {
        const clear = Math.min(box.left - own.left, own.right - box.right);
        if (clear < least) found.push(what + ' is ' + clear.toFixed(1) + ' px from a line');
        if (box.top < own.top - 0.5 || box.bottom > own.bottom + 0.5) found.push(what + ' is cut off');
      };
      names.forEach(inside(3.5));
      [...rest, ...fader.slice(1), ...drawn].forEach(inside(strip.matches('.main') ? 5.5 : 7));
      const all = [...names, ...rest, ...fader];
      // A name that is cut has the box of its letters and that of the dots in their place.
      all.forEach((a, i) => all.slice(i + 1).forEach((b) => a.e !== b.e && gap(a.box, b.box) < -1 && found.push(a.what + ' lies on ' + b.what)));
      const slit = boxOf('.strips').right - own.right;
      if (strip.matches('.strips > :last-child') && slit > 0.5 && slit < 16) found.push('a slit of ' + slit + ' px before Main');
      return found.map((fault) => nameOf(strip).slice(0, 20) + ': ' + fault);
    })`);
    /** What is too small for a finger, or too close to the next thing to touch. */
    const near = () => page.evaluate<string[]>(`(() => {
      const found = [];
      const strips = [...document.querySelectorAll('.strip')].map((strip) => [...strip.querySelectorAll('.strip-name:is(button), .fader, .knob, .strip .button')].filter((e) => isThere(e) && getComputedStyle(e).pointerEvents !== 'none'));
      const name = (e) => nameOf(e.querySelector('[aria-label]') ?? e);
      // Then the last one stands beside Main, and not under it.
      document.querySelector('.strips').scrollLeft = 1e6;
      strips.forEach((strip, i) => {
        for (const e of strip) if (boxOf(e).width < 47.5 || boxOf(e).height < 47.5) found.push(name(e) + ' is ' + Math.round(boxOf(e).width) + ' x ' + Math.round(boxOf(e).height));
        // What stands beside it may belong to the next strip.
        const others = [...strip, ...(strips[i + 1] ?? [])];
        strip.forEach((one, j) => others.slice(j + 1).forEach((other) => {
          const between = gap(boxOf(one), boxOf(other));
          if (between < 7.5) found.push(name(one) + ' and ' + name(other) + ': ' + between.toFixed(1));
        }));
      });
      return found;
    })()`);

    it.each(EVERYWHERE)('has the figures of its scale beside the strips and not under them on %s', async (_, size) => {
      await mixer(size);
      const [left, right] = await page.evaluate<[number, number]>(`(() => {
        const lines = [...document.querySelectorAll('.mix-scale span')].filter(isThere).flatMap(linesOf);
        return [Math.min(...lines.map(({ left }) => left)), boxOf('.strips').left - Math.max(...lines.map(({ right }) => right))];
      })()`);
      expect(left).toBeGreaterThanOrEqual(0);
      expect(right).toBeGreaterThanOrEqual(3.5);
    });

    it.each(EVERYWHERE)('keeps everything in its strip, clear of the lines and of everything else, on %s', async (_, size) => {
      await mixer(size, 1);
      await page.evaluate(SHOWS);
      const at = async (what: string) => expect(await strayed(), what).toEqual([]);
      await at('one track');
      await dispatch({ type: 'newProject', template: 'slowSoul' });
      await at('four tracks');
      expect(await page.evaluate(`[...document.querySelectorAll('.strip-name b')].filter((e) => e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 2).map((e) => e.innerText)`), 'names that are cut').toEqual([]);
      // The longest number, with everything moved away from where it belongs.
      for (const count of [6, 8, 16]) {
        await add(count);
        await page.evaluate(`{
          for (const { id, mix } of studio.view.project.tracks) {
            studio.dispatch({ type: 'setMix', track: id, mix: { ...mix, volume: 0.338, pan: -0.4 } });
            studio.dispatch({ type: 'setMacro', track: id, index: 3, value: 0.77 });
          }
          studio.dispatch({ type: 'setMaster', volume: 0.338 });
        }`);
        await page.rest();
        expect(await page.text('.strip.main .level-text')).toBe('−22.5 dB');
        await at(`${count} tracks`);
        expect(await page.evaluate(`[...document.querySelectorAll('.strip:first-child .knob-number')].map((e) => e.innerText.trim())`)).toEqual(['40 L', '77']);
        expect(await page.evaluate(`onNumbers('.strips')`), `${count} tracks`).toEqual([]);
      }
    });

    it.each<[string, Size]>([['a laptop', LAPTOP], ['the smallest computer', SMALL], ['a phone', PHONE]])('cuts hardly any name of a sound in its narrowest strips on %s', async (_, size) => {
      await mixer(size, 16);
      expect(await page.evaluate(`boxOf('.strip').width`)).toBe(96);
      // One word that is too long is cut. More words than one go on in the next line.
      const names = await page.evaluate<string[]>(`[...new Set(studio.catalog.patches.map(({ name }) => name))].filter((name) => /\\S{7}|\\s.*\\s/.test(name))`);
      const cut: string[] = [];
      for (let i = 0; i < names.length; i += 16) {
        await page.evaluate(`${JSON.stringify(names.slice(i, i + 16))}.forEach((name, i) => studio.dispatch({ type: 'renameTrack', track: studio.view.project.tracks[i].id, name }))`);
        await page.rest();
        cut.push(...(await page.evaluate<string[]>(`[...document.querySelectorAll('.strips .strip-name b')].slice(0, ${names.length - i}).filter((e) => e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 2).map((e) => e.textContent)`)));
      }
      expect(names.length).toBeGreaterThan(80);
      expect(cut.length, cut.join(', ')).toBeLessThanOrEqual(4);
    });

    it.each(COMPUTERS)('has the number of Main as large as those of its tracks, and in line with its name, on %s', async (_, size) => {
      await mixer(size);
      for (const count of [4, 6, 16]) {
        await add(count);
        const [tracks, main, off] = await page.evaluate<[string, string, number]>(`(() => {
          const type = (strip) => getComputedStyle(document.querySelector(strip + ' .level-text')).fontSize;
          const at = (what) => linesOf(document.querySelector('.strip.main ' + what))[0].left;
          return [type('.strips'), type('.strip.main'), at('.level-text') - at('b')];
        })()`);
        expect([main, Math.abs(off) < 1], `${count} tracks, ${off} px`).toEqual([tracks, true]);
      }
    });

    it.each(EVERYWHERE)('leaves eight pixels between any two things to touch on %s', async (_, size) => {
      await mixer(size, 1);
      await page.evaluate(SHOWS);
      for (const count of [1, 4, 6, 9, 16]) {
        if (count === 4) await dispatch({ type: 'newProject', template: 'slowSoul' });
        if (count > 4) await add(count);
        expect(await near(), `${count} tracks`).toEqual([]);
      }
    });

    /** Under a mixer the band takes a quarter of the height. */
    const OVER_THE_BAND: [string, Size][] = [
      ['a laptop', LAPTOP], ['a laptop under the bars of its browser', [1536, 730]], ['an older laptop', [1366, 768]], ['the smallest computer', SMALL],
      ['a tablet on its side', WIDE_TABLET],
    ];
    const showBand = async () => {
      await page.evaluate(`import('/src/ui/extras/extras.ts').then((m) => m.switchExtra('band', true))`);
      await page.until('document.querySelector(".mix .band-member")');
      await page.rest();
    };

    it.each(OVER_THE_BAND)('keeps names, words and dials as large while the band stands below it on %s', async (_, size) => {
      await mixer(size);
      const large = () =>
        page.evaluate(`['.strip-name b', '.knob-name', '.strip-switches .button', '.level-text'].map((what) => getComputedStyle(document.querySelector('.strip ' + what)).fontSize).concat(boxOf('.knob-dial').width + 'px')`);
      const alone = await large();
      await showBand();
      expect(await large()).toEqual(alone);
    });

    it.each<[string, Size, boolean]>([
      ...LOW_WINDOWS.map(([name, size]): [string, Size, boolean] => [name, size, false]),
      ...[...OVER_THE_BAND, ...LOW_WINDOWS.slice(2, 4)].map(([name, size]): [string, Size, boolean] => [`${name}, over the band`, size, true]),
    ])('has everything in its place where it has little height: %s', async (_, size, hasBand) => {
      await mixer(size, 1);
      if (hasBand) await showBand();
      await page.evaluate(SHOWS);
      for (const count of [1, 4, 6, 16]) {
        if (count === 4) await dispatch({ type: 'newProject', template: 'slowSoul' });
        if (count > 4) await add(count);
        expect([await strayed(), await near()], `${count} tracks`).toEqual([[], []]);
      }
      // As far as it goes, and where the pointer stands beside the longest number.
      for (const pan of [1, 0.67]) {
        await page.evaluate(`studio.view.project.tracks.forEach(({ id, mix }, i) => {
          studio.dispatch({ type: 'setMix', track: id, mix: { ...mix, pan: i % 2 ? ${pan} : -${pan} } });
          studio.dispatch({ type: 'setMacro', track: id, index: 3, value: i % 2 });
        })`);
        await page.rest();
        expect([await strayed(), await page.evaluate(`onNumbers('.strips')`)], `turned to ${pan}`).toEqual([[], []]);
      }
    });

    it.each<[string, Size, number]>([
      ['a phone on its side', ON_ITS_SIDE, 200], ['a phone on its side under the bars of its browser', [844, 340], 110], ['a phone', PHONE, 240],
      ['an upright phone under the bars of its browser', [393, 660], 240], ['a narrow phone', NARROW, 240], ['a laptop at twice its size', [768, 432], 200],
    ])('has faders long enough for a fine correction on %s', async (_, size, least) => {
      await mixer(size, 8);
      expect(await page.evaluate(`boxOf('.strip .fader').height`)).toBeGreaterThanOrEqual(least);
      expect(await page.evaluate(`boxOf('.strip .knob-dial').width`)).toBeGreaterThanOrEqual(42);
      // The handles of the first tracks can be compared.
      await page.evaluate(`document.querySelector('.strips').scrollLeft = 0`);
      await page.rest();
      const inSight = await page.evaluate(`[...document.querySelectorAll('.strips .fader-handle')].filter((e) => (boxOf(e).left + boxOf(e).right) / 2 < boxOf('.strips').right).length`);
      expect(inSight).toBeGreaterThanOrEqual(isUpright(size) ? 2 : 4);
    });

    it('lets the arrow keys leave 0 dB and the middle, and stops there once on the way across', async () => {
      await mixer(LAPTOP);
      await setMix(0, { volume: 0.8, pan: 0 });
      const on = async (label: string) => {
        // The keyboard has it once somebody has used the Tab key.
        await tab();
        await page.evaluate(`document.querySelector('.mix [role=slider][aria-label="${label}"]').focus()`);
      };
      const after = async (key: string, what: 'volume' | 'pan') => {
        await page.key(key);
        return Math.round((await mixOf(0))[what] * 1000) / 1000;
      };
      await on('Velvet Room volume');
      expect([await after('ArrowUp', 'volume'), await after('ArrowUp', 'volume')]).toEqual([0.81, 0.82]);
      expect([await after('ArrowDown', 'volume'), await after('ArrowDown', 'volume'), await after('ArrowDown', 'volume')]).toEqual([0.81, 0.8, 0.79]);
      await setMix(0, { volume: 0.805 });
      expect([await after('ArrowDown', 'volume'), await after('ArrowDown', 'volume')]).toEqual([0.8, 0.79]);
      await on('Velvet Room pan');
      expect([await after('ArrowRight', 'pan'), await after('ArrowRight', 'pan'), await after('ArrowLeft', 'pan')]).toEqual([0.02, 0.04, 0.02]);
      await setMix(0, { pan: 0.01 });
      await page.evaluate('new Promise((done) => setTimeout(done, 1000))');
      expect([await after('ArrowLeft', 'pan'), await after('ArrowLeft', 'pan')]).toEqual([0, expect.closeTo(-0.025, 2)]);
      await on('Main volume');
      await dispatch({ type: 'setMaster', volume: 0.8 });
      await page.key('ArrowDown');
      expect(await page.evaluate('studio.view.project.masterVolume')).toBeCloseTo(0.79, 3);
    });

    it('still holds a finger at 0 dB', async () => {
      await mixer(LAPTOP);
      await setMix(0, { volume: 0.8 });
      const drag = async (dy: number) => {
        const [x, y] = await page.evaluate<[number, number]>(`(() => { const { left, top, width, height } = boxOf('.strip .fader-handle'); return [left + width / 2, top + height / 2]; })()`);
        const mouse = (type: string, at: number, buttons: number) => page.send('Input.dispatchMouseEvent', { type, x, y: at, button: 'left', buttons, clickCount: 1 });
        await mouse('mousePressed', y, 1);
        for (let i = 1; i <= 6; i++) await mouse('mouseMoved', y + (dy * i) / 6, 1);
        await mouse('mouseReleased', y + dy, 0);
        await page.rest();
      };
      await drag(-5);
      expect((await mixOf(0)).volume).toBe(0.8);
      await drag(-60);
      expect((await mixOf(0)).volume).toBeGreaterThan(0.85);
    });

    it.each<[string, Size]>([['a laptop', LAPTOP], ['a phone', PHONE], ['a phone on its side', ON_ITS_SIDE], ['a narrow phone', NARROW]])(
      'shows what has been moved, and one tap puts it back, on %s',
      async (_, size) => {
        await mixer(size);
        const space = () => page.evaluate<number>('studio.view.project.tracks[0].patch.macros[3]');
        const own = await space();
        await dispatch({ type: 'setMacro', track: await page.evaluate('studio.view.project.tracks[0].id'), index: 3, value: 0.83 });
        // As with Pan beside it: a small ring where it belongs, and the name goes back there.
        const at = (selector: string) => page.evaluate<[number, number]>(`(() => { const [line] = linesOf(document.querySelector('.strip ${selector}')); return [(line.left + line.right) / 2, (line.top + line.bottom) / 2]; })()`);
        expect(await page.has('.strip .knob:nth-child(2) .knob-own')).toBe(true);
        await page.click(...(await at('.knob:nth-child(2) .knob-name')));
        expect(await space()).toBeCloseTo(own, 5);
        expect(await page.has('.strip .knob:nth-child(2) .knob-own')).toBe(false);

        const arrow = '.strip:first-child .level-text .icon';
        await setMix(0, { volume: 0.8 });
        expect([await page.text('.strip .level-text'), await page.has(arrow)]).toEqual(['0 dB', false]);
        const mute = (await mixOf(0)).mute;
        await setMix(0, { volume: 0.6 });
        expect([await page.text('.strip .level-text'), await page.has(arrow)]).toEqual(['−7.5 dB', true]);
        await page.click(...(await at('.level-text')));
        expect(await mixOf(0)).toMatchObject({ volume: 0.8, mute });
        await dispatch({ type: 'undo' });
        expect((await mixOf(0)).volume).toBe(0.6);
        await dispatch({ type: 'setMaster', volume: 0.5 });
        await page.evaluate(`document.querySelector('.strip.main .level-text').scrollIntoView()`);
        await page.click(...(await page.evaluate<[number, number]>(`(() => { const [line] = linesOf(document.querySelector('.strip.main .level-text')); return [(line.left + line.right) / 2, (line.top + line.bottom) / 2]; })()`)));
        expect(await page.evaluate('studio.view.project.masterVolume')).toBe(0.8);
      },
    );

    it.each<[string, Size]>([['a laptop', LAPTOP], ['the smallest computer', SMALL], ['an upright tablet', TABLET], ['a phone', PHONE], ['a narrow phone', NARROW], ['a phone on its side', ON_ITS_SIDE]])(
      'says under the name of Main that the song is too loud, on %s',
      async (_, size) => {
        await mixer(size);
        await page.evaluate(SHOWS);
        const level = (peak: number) => page.evaluate(`Object.defineProperty(studio.status, 'masterPeak', { get: () => [${peak}, ${peak}], configurable: true })`);
        const said = () => page.evaluate<[string, string, boolean]>(`(() => {
          const line = document.querySelector('.strip.main small');
          const [whole] = linesOf(line);
          const [seen] = shown(line);
          return [line.innerText.trim(), line.title, Boolean(seen) && Math.abs(seen.right - seen.left - whole.right + whole.left) < 1 && line.scrollWidth <= line.clientWidth];
        })()`);
        expect(await said()).toEqual(['All tracks', '', true]);
        await level(0.966);
        await page.until('document.querySelector(".strip.main small").innerText === "Too loud"');
        expect(await said()).toEqual(['Too loud', 'The loudest moments are held back. Turn Main down, or some of the tracks.', true]);
        expect(await page.evaluate(`getComputedStyle(document.querySelector('.strip.main small')).color === getComputedStyle(document.querySelector('.strip.main b')).color`)).toBe(true);
        await level(0.3);
        await page.until('document.querySelector(".strip.main small").innerText === "All tracks"', 8000);
      },
    );

    it.each<[string, number, Size]>([['a laptop', 4, LAPTOP], ['a laptop', 16, LAPTOP], ['the smallest computer', 9, SMALL], ['an upright tablet', 4, TABLET], ['a phone', 16, PHONE], ['a phone on its side', 4, ON_ITS_SIDE]])(
      'says in every silent strip that it is, and why, on %s with %i tracks',
      async (_, count, size) => {
        await mixer(size, count);
        await page.evaluate(SHOWS);
        const silent = () => page.evaluate<string[]>(`[...document.querySelectorAll('.strips .strip')].flatMap((strip) => {
          const line = strip.querySelector('small');
          if (!line.textContent.startsWith('Silent')) return [];
          // The word can be read, not only heard.
          return shown(line).length ? [line.textContent] : ['not to be seen: ' + line.textContent];
        })`);
        expect(await silent()).toEqual([]);
        expect(await page.has('.strip.main .button')).toBe(false);
        await setMix(1, { solo: true });
        expect(await silent()).toEqual(Array(count - 1).fill('Silent, Molasses Bass is on solo'));
        expect(await page.evaluate(`document.querySelector('.strips').scrollWidth - Math.max(boxOf('.strips').width, ${count} * boxOf('.strip').width)`), 'room beyond the last strip').toBeLessThan(1);
        // Wherever that strip has gone, Main is in sight, and the lamp in it says it and ends it.
        const lamp = () => page.evaluate(`(() => { const e = document.querySelector('.strip.main .button'); return e && [e.innerText.trim(), e.ariaLabel, e.getAttribute('aria-pressed'), isFree(e)]; })()`);
        expect(await lamp()).toEqual(['Solo', 'Solo on Molasses Bass', 'true', true]);
        await setMix(3, { solo: true });
        expect(await silent()).toEqual(Array(count - 2).fill('Silent, 2 tracks are on solo'));
        expect(await lamp()).toEqual(['Solo', 'Solo on 2 tracks', 'true', true]);
        await page.tap('.strip.main .button');
        expect(await page.evaluate('studio.view.project.tracks.some(({ mix }) => mix.solo)')).toBe(false);
        expect([await silent(), await lamp()]).toEqual([[], null]);
      },
    );

    it.each<[string, Size]>([['a laptop', LAPTOP], ['the smallest computer', SMALL], ['a phone', PHONE], ['a narrow phone', NARROW], ['a phone on its side', ON_ITS_SIDE]])(
      'offers a song that has no tracks its first one, and the first the next, right there, on %s',
      async (_, size) => {
        await mixer(size, 0);
        const count = () => page.evaluate('studio.view.project.tracks.length');
        const inside = () => page.evaluate<string[]>(`(() => {
          const [area, note] = ['.desk', '.mix-next'].map(boxOf);
          const buttons = [...document.querySelectorAll('.mix-next .button')];
          return [
            ...(note.left < area.left || note.right > area.right + 0.5 || note.bottom > area.bottom + 0.5 ? ['stands out'] : []),
            ...[...document.querySelectorAll('.strip')].filter((strip) => share(strip, '.mix-next')).map((strip) => 'lies on ' + nameOf(strip)),
            ...buttons.filter((e) => !isFree(e) || boxOf(e).height < 47.5 || boxOf(e).right > area.right + 0.5).map(nameOf),
          ];
        })()`);
        expect(await page.text('.mix-next')).toMatch(/^This song has no tracks yet\. .*Track Drummer$/);
        expect(await inside()).toEqual([]);
        await page.press('Add a track');
        await page.until('document.querySelector(".sheet .sound-list")');
        await page.press(await page.evaluate<string>(`document.querySelector('.sheet .sound-list button').innerText.trim()`));
        // One sound after the other can be tried, so the sheet stays until somebody is done.
        expect([await count(), await page.has('.sheet')]).toEqual([1, true]);
        await page.press('Done');
        expect([await count(), await page.has('.sheet'), await page.has('.mix')]).toEqual([1, false, true]);
        expect(await page.text('.mix-next')).toMatch(/^Each track gets a fader here\. .*Track Drummer$/);
        expect(await inside()).toEqual([]);
        await page.press('Add a drummer');
        await page.until('document.querySelector(".sheet")');
        await page.key('Escape');
        await dispatch({ type: 'addTrack', preset: await page.evaluate('studio.catalog.patches[0].id') });
        expect(await page.has('.mix-next')).toBe(false);
      },
    );

    it.each<[string, Size]>([['a laptop', LAPTOP], ['a phone', PHONE], ['a phone on its side', ON_ITS_SIDE]])('shows by a lamp at every name which track you play, and brings it into sight, on %s', async (_, size) => {
      await mixer(size, 1);
      await dispatch({ type: 'newProject', template: 'slowSoul' });
      await add(16);
      await (isPhone(size) ? pane('board') : page.tap('.second-row [data-value=arrange]'));
      await page.rest();
      await open(size);
      const armed = () => page.evaluate(`(() => {
        const names = [...document.querySelectorAll('button.strip-name')];
        const lit = names.flatMap((e, i) => (e.querySelector('.lamp[data-lit]') ? [i] : []));
        const strip = names[lit[0]]?.closest('.strip');
        if (!strip) return 'no lamp is lit';
        const [area, box] = ['.strips', strip].map(boxOf);
        // Clear of the edges, at which the strips fade out.
        return [names.every((e) => isThere(e.querySelector('.lamp'))), lit, box.left >= area.left - 1 && box.right <= area.right + 1];
      })()`);
      expect(await armed()).toEqual([true, [15], true]);
      await dispatch({ type: 'armTrack', track: await page.evaluate('studio.view.project.tracks[0].id') });
      await page.evaluate('new Promise((done) => setTimeout(done, 700))');
      expect(await armed()).toEqual([true, [0], true]);
      await dispatch({ type: 'armTrack', track: await page.evaluate('studio.view.project.tracks[8].id') });
      await page.evaluate('new Promise((done) => setTimeout(done, 700))');
      expect(await armed()).toEqual([true, [8], true]);
      expect(await page.evaluate(`document.querySelector('button.strip-name').title`)).toBe('Play this track');
    });

    /** The browser has to know of fingers before the page is there, as that of a phone does. */
    const underAFinger = async (size: Size) => {
      await home(size);
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      await page.send('Page.reload');
      await page.until('window.studio && document.querySelector(".start-button")');
      await page.tap('.start-button');
      await page.until('!document.querySelector(".start-screen")');
      await page.evaluate(HELP);
      await dispatch({ type: 'newProject', template: 'slowSoul' });
      await open(size);
    };
    /** A finger that sets off in the middle of something. */
    const swipe = async (selector: string, dx: number) => {
      const [x, y] = await page.evaluate<[number, number]>(`(({ left, right, top, bottom }) => [(left + right) / 2, (top + bottom) / 2])(boxOf('${selector}'))`);
      const touch = (type: string, at?: number) => page.send('Input.dispatchTouchEvent', { type, touchPoints: at === undefined ? [] : [{ x: at, y }] });
      await touch('touchStart', x);
      for (let i = 1; i <= 12; i++) await touch('touchMove', x + (dx * i) / 12).then(() => page.evaluate('new Promise(requestAnimationFrame)'));
      await touch('touchEnd');
      // The strips run on for a moment, and a pedal takes 160 ms to its place.
      await page.evaluate('new Promise((done) => setTimeout(done, 500))').then(page.rest);
    };
    const scrollTo = (left: number) => page.evaluate(`document.querySelector('.strips').scrollLeft = ${left}`).then(page.rest);
    const paneNow = () => page.evaluate<string>("document.querySelector('.mobile-nav [aria-checked=true]').dataset.value");

    it.each<[string, Size]>([['a phone', PHONE], ['a phone on its side', ON_ITS_SIDE]])('lets a finger bring the strips beyond the edge, wherever it sets off, on %s', async (_, size) => {
      await underAFinger(size);
      const levels = () => page.evaluate<number[]>('studio.view.project.tracks.map(({ mix, patch }) => [mix.volume, mix.pan, mix.mute, patch.macros[3]]).flat()');
      const before = await levels();
      for (const part of ['.strip-name', '.strip-level .fader', '.strip-knobs .knob', '.strip-switches .button']) {
        await scrollTo(0);
        await swipe(`.strip:nth-child(2) ${part}`, -96);
        expect([part, await paneNow()]).toEqual([part, 'mix']);
        expect(await page.evaluate<number>("document.querySelector('.strips').scrollLeft"), part).toBeGreaterThan(48);
      }
      expect(await levels()).toEqual(before);
    });

    it.each<[string, Size]>([['a phone', PHONE], ['a phone on its side', ON_ITS_SIDE]])('leaves a finger to the next pedal where there are no more strips, on %s', async (_, size) => {
      await underAFinger(size);
      // A slow one has to come far enough.
      const far = size[0] * 0.3;
      await scrollTo(9999);
      await swipe('.strip:nth-child(3) .strip-name', -far);
      expect(await paneNow()).toBe('tuner');
      await pane('mix');
      await scrollTo(0);
      await swipe('.strip:nth-child(2) .strip-name', far);
      expect(await paneNow()).toBe('arrange');
      await pane('mix');
      await swipe('.strip.main .strip-name', -far);
      expect(await paneNow()).toBe('tuner');
    });

    it.each<[string, Size]>([['the smallest computer', SMALL], ['a phone', PHONE], ['a narrow phone', NARROW]])('never has the focus on something out of sight on %s', async (_, size) => {
      await mixer(size, 16);
      await page.evaluate(`document.querySelector('button.strip-name').focus()`);
      const seen: string[] = [];
      for (let i = 0; i < 120; i++) {
        await tab();
        const at = await page.evaluate<{ name: string; hidden: boolean } | null>(`(async () => {
          await new Promise((done) => setTimeout(done, 20));
          const e = document.activeElement;
          if (!e.closest('.strip')) return null;
          const [box, area] = [e, e.closest('.strips') ?? '.mix'].map(boxOf);
          return { name: nameOf(e), hidden: !isFree(e) || box.left < area.left || box.right > area.right };
        })()`);
        if (!at) break;
        if (at.hidden) seen.push(at.name);
      }
      expect(seen).toEqual([]);
    });

    it('has a heading for itself and for every strip, and says each step of a fader once', async () => {
      await mixer(LAPTOP);
      expect(await page.evaluate(`[...document.querySelectorAll('.mix :is(h1, h2, h3)')].map((e) => [e.localName, (e.querySelector('b') ?? e).textContent])`)).toEqual([
        ['h2', 'Mix'], ['h3', 'Velvet Room'], ['h3', 'Molasses Bass'], ['h3', 'Silver Screen Strings'], ['h3', 'Soft Shoe Brushes'], ['h3', 'Main'],
      ]);
      // An `output` is read aloud whenever it changes, and the fader says the same.
      expect(await page.evaluate(`document.querySelectorAll('.mix :is(output, [role=status], [aria-live])').length`)).toBe(0);
    });

    it('leaves the band to Arrange on a phone, where the faders need the room', async () => {
      await home(PHONE);
      await page.evaluate(`import('/src/ui/extras/extras.ts').then((m) => m.switchExtra('band', true))`);
      await dispatch({ type: 'newProject', template: 'slowSoul' });
      await pane('arrange');
      await page.until('document.querySelector(".arrange .band-member")');
      await open(PHONE);
      await page.evaluate('new Promise((done) => setTimeout(done, 400))');
      expect(await page.has('.mix .band')).toBe(false);
      await page.size(...LAPTOP);
      await page.until('document.querySelector(".mix .band-member")');
    });

    it('answers a guest who wants a solo, and says whose the main volume is', async () => {
      const host = new PretendHost();
      page = await look.guest({ size: LAPTOP, host });
      await page.evaluate(HELP);
      await page.tap('.second-row [data-value=mix]');
      await page.until('document.querySelector(".strip.main")');
      expect(await page.text('.strip.main .strip-name')).toBe('Main Only for you');
      const solo = (name: string) => page.evaluate(`document.querySelector('[aria-label="Solo ${name}"]').disabled`);
      expect([await solo('Molasses Bass'), await solo('Velvet Room')]).toEqual([false, true]);
      await page.press('Solo Molasses Bass');
      const WHY = 'Solo silences everybody else, so it is for people who may change the song.';
      expect(await page.text('.notice')).toBe(WHY);
      expect((await mixOf(1)).solo).toBe(false);
      await page.tap('.notice');
      await page.press('Mute Molasses Bass');
      expect([await page.text('.notice'), (await mixOf(1)).mute]).toEqual([null, true]);
      // Nor do they end the solo of somebody else.
      const { id, name, mix } = host.project.tracks[3]!;
      host.do({ type: 'setMix', track: id, mix: { ...mix, solo: true } });
      await page.until(`document.querySelector('[aria-label="Solo on ${name}"]')`);
      await page.press(`Solo on ${name}`);
      expect(await page.text('.notice')).toBe(WHY);
      expect((await mixOf(3)).solo).toBe(true);
    });

    it.each<[string, Size]>([['a laptop', LAPTOP], ['a phone', PHONE], ['a phone on its side', ON_ITS_SIDE]])('has small words that stand out enough on %s', async (_, size) => {
      await mixer(size);
      for (const what of ['.strip[data-armed] small', '.strip:not([data-armed]) small', '.mix-scale span']) expect(await contrast(what), what).toBeGreaterThanOrEqual(4.5);
      await setMix(1, { solo: true });
      for (const what of ['.strip[data-armed] small', '.strip[data-armed] b', '.strip[data-armed] .level-text']) expect(await contrast(what), `${what}, silent`).toBeGreaterThanOrEqual(4.5);
    });
  });

  describe('what is turned or slid', { timeout: 60_000 }, () => {
    /** Each of them goes its own way into the song. */
    const ALL: [string, 'board' | 'sound' | 'mix', string][] = [
      ['a knob', 'board', 'Gain'], ['a knob that has no slider', 'board', 'Bass'], ['a slider', 'sound', 'Space'],
      ['a dial of the mixer', 'mix', 'Velvet Room pan'], ['a fader', 'mix', 'Velvet Room volume'],
    ];
    const SLIDER = (label: string) => `[role=slider][aria-label="${label}"]`;
    /** Reached as with the Tab key, after which the arrows belong to it. */
    const reach = async (what: string) => {
      await tab();
      await page.evaluate(`document.querySelector('${what}').focus()`);
      await page.rest();
    };
    const open = async (where: 'board' | 'sound' | 'mix', label: string) => {
      await (where === 'board' ? board(LAPTOP) : home(LAPTOP));
      if (where === 'mix') {
        await dispatch({ type: 'newProject', template: 'slowSoul' });
        await page.tap('.second-row [data-value=mix]');
        await page.until('document.querySelector(".mix-scale")');
      }
      await reach(SLIDER(label));
    };
    const standsAt = (label: string) => page.evaluate<number>(`Number(document.querySelector('${SLIDER(label)}').ariaValueNow)`);
    /** As quickly as a hand does it, also while the computer has other things to do. */
    const press = (key: string, times: number) =>
      page.evaluate(`(async () => {
        for (let i = 0; i < ${times}; i++) {
          for (const type of ['keydown', 'keyup']) document.activeElement.dispatchEvent(new KeyboardEvent(type, { key: '${key}', bubbles: true, cancelable: true }));
          await new Promise(requestAnimationFrame);
        }
      })()`).then(page.rest);
    const pause = () => page.evaluate('new Promise((done) => setTimeout(done, 1200))').then(page.rest);

    it.each(ALL)('takes presses of a key that follow each other as one step to undo, and others as others, on %s', async (_, where, label) => {
      await open(where, label);
      const before = await standsAt(label);
      await press('ArrowDown', 6);
      const after = await standsAt(label);
      expect(after).toBeLessThan(before);
      // Straight away, before it is clear that the hand has come to rest.
      await page.key('z', 'ctrl');
      expect(await standsAt(label)).toBeCloseTo(before, 5);

      await press('ArrowDown', 2);
      const between = await standsAt(label);
      await pause();
      await press('ArrowDown', 2);
      expect(await standsAt(label)).toBeLessThan(between);
      await page.key('z', 'ctrl');
      expect(await standsAt(label)).toBeCloseTo(between, 5);
      await page.key('z', 'ctrl');
      expect(await standsAt(label)).toBeCloseTo(before, 5);
    });

    it('begins another step with the next knob, however quickly that follows', async () => {
      await open('board', 'Gain');
      const [gain, bass] = [await standsAt('Gain'), await standsAt('Bass')];
      await press('ArrowDown', 3);
      const turned = await standsAt('Gain');
      await reach(SLIDER('Bass'));
      await press('ArrowDown', 3);
      expect(await standsAt('Bass')).toBeLessThan(bass);
      await page.key('z', 'ctrl');
      expect([await standsAt('Gain'), await standsAt('Bass')]).toEqual([turned, bass]);
      await page.key('z', 'ctrl');
      expect(await standsAt('Gain')).toBeCloseTo(gain, 5);
    });

    it.each<[string, 'board' | 'mix', string, RegExp]>([
      ['a knob', 'board', 'Bass', /^[+−]?\d+ dB$/], ['a dial of the mixer', 'mix', 'Velvet Room pan', /^\d+ left$/], ['the main volume', 'board', 'Main volume', /^[+−]?[\d.]+ dB$/],
    ])('says in large type what keys do to %s, until they rest', async (_, where, label, text) => {
      await open(where, label);
      const bubble = () => page.text('.value-bubble');
      expect(await bubble()).toBeNull();
      await press('ArrowDown', 3);
      expect(await bubble()).toMatch(text);
      await pause();
      expect(await bubble()).toBeNull();
    });

    it.each<[string, 'board' | 'sound', string]>([['a knob', 'board', 'Gain'], ['a slider', 'sound', 'Space']])(
      'offers to put %s back only where it has been moved, and the keyboard goes on from there',
      async (_, where, label) => {
        await open(where, label);
        const buttons = () => page.evaluate<string[]>(`[...document.querySelectorAll('${where === 'board' ? '.board .knob' : '.macros'} button')].map((e) => e.ariaLabel)`);
        expect(await buttons()).toEqual([]);
        const before = await standsAt(label);
        const shown = (value: number) => `${Math.round(value * 100)} %`;
        await press('ArrowDown', 5);
        const name = `${label} ${shown(await standsAt(label))}, put back to ${shown(before)}`;
        expect(await buttons()).toEqual([name]);
        await reach(`button[aria-label="${name}"]`);
        await page.key('Enter');
        expect(await standsAt(label)).toBeCloseTo(before, 5);
        expect(await buttons()).toEqual([]);
        expect(await page.evaluate('document.activeElement.ariaLabel')).toBe(label);
      },
    );
  });

  describe('the tuner', { timeout: 90_000 }, () => {
    const SMALL_PHONE: Size = [360, 640];
    /** A phone whose browser keeps its bars. */
    const UNDER_BARS: Size = [393, 660];
    const LOW: Size = [844, 340];
    /** A laptop at twice the size. */
    const TWICE: Size = [768, 432];
    const HANDS: [string, Size][] = [
      ...PHONES, ['a phone under the bars of its browser', UNDER_BARS], ['a small phone', SMALL_PHONE], ['the smallest phone', [320, 568]],
      ['a phone on its side under the bars of its browser', LOW], ['a laptop at 200 %', TWICE],
    ];

    const open = async (size: Size, query = '?guitar=jamstik') => {
      await home(size, query);
      await (isPhone(size) ? pane('tuner') : page.press('Tuner'));
      await page.until('document.querySelector(".tuner")');
      await page.rest();
    };
    /** Now it is known which string is which, as with a Jamstik in position III. */
    const strings = async () => {
      await page.evaluate(`studio.dispatch({ type: 'setInput', config: { ...studio.view.input, mode: 'mpe', stringOrder: 'highFirst', cleanup: 'off' } }); guitar.pluck(1, 0, 60, 60)`);
      await page.until('studio.status.modeKnown');
      await page.rest();
    };
    const tune = async (string: number, cents: number) => {
      await page.evaluate(`guitar.pluck(${string}, 0, 90, 60000); guitar.bend(${string}, ${cents / 100})`);
      await page.until(`document.querySelector('.tuner-note') && studio.tuner.reading.string === ${string}`);
      await wait(500);
    };
    const wait = (ms: number) => page.evaluate(`new Promise((done) => setTimeout(done, ${ms}))`).then(page.rest);
    /** As it is with a microphone, for which these tests have none. */
    const microphone = async (more: object = {}) => {
      await page.evaluate(`(() => {
        studio.tuner.state = { ...studio.tuner.state, source: 'microphone', mic: 'listening', message: undefined, inputs: [], ...${JSON.stringify(more)} };
        studio.tuner.configure({ reference: studio.tuner.state.config.reference === 440 ? 441 : 440 });
      })()`);
      await page.rest();
    };
    /** By its name, because on a phone they run from the low E to the high e and on a computer the other way round. */
    const key = (string: number) => `.tuner-strings button[aria-label^="String ${string},"]`;
    const headline = () => page.text('.tuner-instruction p');
    const choice = () => page.evaluate('studio.tuner.state.config.choice');
    const focus = () => page.evaluate<string>(`(({ activeElement: e }) => e === document.body ? 'nothing' : e.closest('.tuner') ? 'tuner: ' + nameOf(e) : nameOf(e))(document)`);

    /** What lies on top of something else, or beyond the edge of the tuner. Of words only the letters count, not the empty room of their lines. */
    const clash = () => page.evaluate<string[]>(`(() => {
      const ink = (e) => {
        const size = parseFloat(getComputedStyle(e).fontSize);
        return linesOf(e).map(({ left, right, top, bottom }) => {
          const middle = (top + bottom) / 2;
          return { left, right, top: middle - size * 0.36, bottom: middle + size * 0.42 };
        });
      };
      const whole = (e) => [boxOf(e)];
      const pieces = [];
      const add = (selector, how) => {
        for (const e of document.querySelectorAll(selector)) if (isThere(e) && getComputedStyle(e).clipPath === 'none') for (const box of how(e)) pieces.push([nameOf(e) || e.tagName, box]);
      };
      add('.tuner-source, .tuner-unusual, .tuner-foot, .tuner-note i, .tuner-note sub, .tuner-cents b, .tuner-cents span, .tuner-instruction p, .tuner-instruction small, .tuner-trouble :is(h1, h2, h3), .tuner-trouble p', ink);
      add('.tuner-note b, .tuner-bar .button, .tuner-target .button, .tuner-level', whole);
      add('.tuner-strings canvas', whole);
      if (isThere(document.querySelector('.tuner-keys b'))) add('.tuner-strings button', whole);
      const view = boxOf('.tuner');
      const found = [];
      pieces.forEach(([name, box], i) => {
        if (box.left < view.left - 0.5 || box.right > view.right + 0.5 || box.top < view.top - 0.5 || box.bottom > view.bottom + 0.5) found.push(name + ' leaves the tuner');
        for (const [other, at] of pieces.slice(i + 1)) if (lies(box, at)) found.push(name + ' lies on ' + other);
      });
      return found;
    })()`);

    it.each([...HANDS, ...LOW_WINDOWS])('has a key for each string, large enough for a finger and apart from the next, on %s', async (_, size) => {
      await open(size);
      const faults = await page.evaluate<string[]>(`(() => {
        const view = boxOf('.tuner');
        const all = [...document.querySelectorAll('.tuner-strings button')];
        const found = all.length === 6 ? [] : [all.length + ' keys'];
        const others = [...document.querySelectorAll('.tuner-bar .button')];
        all.forEach((one, i) => {
          const box = boxOf(one);
          if (box.width < 47.5 || box.height < 47.5) found.push(nameOf(one) + ' is ' + box.width.toFixed(1) + ' x ' + box.height.toFixed(1));
          if (box.left < view.left || box.right > view.right || box.top < view.top || box.bottom > view.bottom) found.push(nameOf(one) + ' leaves the tuner');
          if (!isFree(one)) found.push(nameOf(one) + ' is covered');
          for (const other of [...all.slice(i + 1), ...others]) {
            const at = boxOf(other);
            const gap = Math.max(at.left - box.right, box.left - at.right, at.top - box.bottom, box.top - at.bottom);
            if (gap < 7.5) found.push(nameOf(one) + ' is ' + gap.toFixed(1) + ' from ' + nameOf(other));
          }
        });
        return found;
      })()`);
      expect(faults).toEqual([]);
    });

    it.each([...HANDS, ...LOW_WINDOWS])('says there how a string is held and let go, on %s', async (_, size) => {
      await open(size);
      await strings();
      const foot = async () => ({ text: await page.text('.tuner-foot'), shown: await page.evaluate('isThere(document.querySelector(".tuner-foot")) && isFree(document.querySelector(".tuner-foot"))') });
      expect(await foot()).toEqual({ text: 'Tap a string to hold it.', shown: true });
      await page.tap(key(1));
      expect(await foot()).toEqual({ text: 'String 1 is held. Tap it again to let go.', shown: true });
      expect(await headline()).toBe('Pluck this string');
      expect(await clash(), 'held').toEqual([]);
      await page.tap(key(1));
      expect(await choice()).toBe('auto');
    });

    it.each<[string, Size, number, number]>([
      ['a phone', PHONE, 40, 100], ['a phone under the bars of its browser', UNDER_BARS, 40, 80], ['a small phone', SMALL_PHONE, 38, 72], ['a narrow phone', NARROW, 34, 60],
      ['a phone on its side', ON_ITS_SIDE, 40, 72], ['a phone on its side under the bars of its browser', LOW, 40, 60], ['a laptop at 200 %', TWICE, 40, 80],
      ...LOW_WINDOWS.map(([name, size]): [string, Size, number, number] => [name, size, 42, 140]),
    ])('can be read from two metres on %s', async (_, size, words, note) => {
      await open(size);
      await strings();
      const sizes = () => page.evaluate<{ number: number; word: number; note: number; unit: number }>(`(() => {
        const of = (selector) => parseFloat(getComputedStyle(document.querySelector(selector)).fontSize);
        return { number: of('.tuner-cents b'), word: of('.tuner-instruction p'), note: boxOf('.tuner-note b').height, unit: of('.tuner-cents span') };
      })()`);
      await tune(4, -31);
      expect([await page.text('.tuner-note b'), await page.text('.tuner-cents'), await headline()]).toEqual(['D', '31 cents low', 'Tighten']);
      const { number, word, note: tall, unit } = await sizes();
      expect(number).toBeGreaterThanOrEqual(words);
      expect(word).toBeGreaterThanOrEqual(words);
      expect(tall).toBeGreaterThanOrEqual(note);
      expect(unit).toBeGreaterThanOrEqual(18);
      expect(await clash()).toEqual([]);
    });

    it('keeps its note as large as on a phone in every window of a computer, clear of everything', { timeout: 180_000 }, async () => {
      await open(LAPTOP);
      await strings();
      await tune(3, -18);
      const seen: string[] = [];
      for (const width of [800, 835, 836, 960, 1024, 1180, 1280, 1400, 1700]) {
        for (let height = 560; height <= 800; height += 20) {
          await page.size(width, height);
          const tall = await page.evaluate<number>(`boxOf('.tuner-note b').height`);
          if (tall < 120) seen.push(`${width} x ${height}: the note is ${tall.toFixed(0)} high`);
          seen.push(...(await clash()).map((what) => `${width} x ${height}: ${what}`));
        }
      }
      expect(seen).toEqual([]);
    });

    it.each<[string, Size]>([
      ...COMPUTERS, ...LOW_WINDOWS, ['a phone on its side', ON_ITS_SIDE], ['a laptop at 200 %', TWICE], ['a large phone on its side', [932, 430]], ['a laptop at 160 %', [960, 540]],
    ])('has the letter of the note over the band, between the number and the word, on %s', async (name, size) => {
      await open(size);
      await strings();
      await tune(3, -18);
      /** From the middle of the letter to the middle of the band. */
      const off = () => page.evaluate<number>(`(async () => {
        const { scaleShape } = await import('/src/ui/tuner/drawScale.ts');
        const { lengthOf } = await import('/src/ui/controls/index.ts');
        const canvas = document.querySelector('.tuner-strings canvas');
        const { left, width, height } = canvas.getBoundingClientRect();
        const of = (name) => lengthOf(canvas, '--' + name);
        const { middle } = scaleShape({ width, height }, { nut: of('nut'), letters: of('edge') + 2, margin: of('margin'), words: of('words'), size: of('size-words') });
        const letter = boxOf('.tuner-note b');
        return (letter.left + letter.right) / 2 - left - middle;
      })()`);
      expect(Math.abs(await off())).toBeLessThan(1.5);
      expect(await page.evaluate(`(([number, letter, word]) => number.right < letter.left && letter.right < word.left)(['.tuner-cents b', '.tuner-note b', '.tuner-instruction p'].map(boxOf))`)).toBe(true);
      if (!name.includes('phone')) return;
      await page.evaluate(`['left', 'right'].forEach((side) => document.documentElement.style.setProperty('--safe-' + side, '47px'))`);
      await page.rest();
      expect(Math.abs(await off()), 'beside a notch').toBeLessThan(1.5);
      expect(await clash(), 'beside a notch').toEqual([]);
    });

    /** What only the strings of a real guitar lead to, or the switch on it. */
    const pretend = (more: object | null) =>
      page
        .evaluate(`(() => {
          if (!('pretended' in window)) {
            const real = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(studio.tuner), 'reading').get;
            Object.defineProperty(studio.tuner, 'reading', { configurable: true, get() { return { ...real.call(this), ...window.pretended }; } });
          }
          window.pretended = ${JSON.stringify(more)};
        })()`)
        .then(() => wait(700));

    it.each<[string, [string, Size][]]>([
      ['computer', [...COMPUTERS, ...LOW_WINDOWS]],
      ['phone', [...HANDS, ['a large phone', [430, 932]], ['a folded phone', [600, 900]], ['a laptop at 160 %', [960, 540]]]],
    ])('has nothing on top of anything else, whatever it says, on every %s', { timeout: 180_000 }, async (_, sizes) => {
      await open(sizes[0]![1]);
      const seen: string[] = [];
      const look = async (state: string) => {
        for (const [name, [width, height]] of sizes) {
          await page.size(width, height);
          seen.push(...(await clash()).map((what) => `${state}, on ${name}: ${what}`));
        }
        await page.size(...sizes[0]![1]);
      };
      await look('before the first note');
      await page.tap(key(5));
      await look('held before the first note');
      await page.tap(key(5));
      await strings();
      await look('ready');
      await tune(4, -31);
      await look('low');
      await pretend({ hint: 'Move the switch on the guitar to II, so that each string can be heard on its own.' });
      expect(await page.text('.tuner-instruction')).toMatch(/^Tighten .*Move the switch/);
      await look('low, with the switch in the wrong place');
      await pretend({ state: 'off', turn: '', hint: 'All strings are 2 semitones too low. If you want it that way, choose that tuning instead.' });
      expect(await headline()).toBe('All strings are 2 semitones too low');
      await look('all of them low');
      await pretend(null);
      await page.evaluate('guitar.pluck(4, 5, 90, 60000); guitar.bend(4, 0.01)');
      await wait(700);
      expect(await headline()).toBe('Pluck the open string');
      await look('fretted');
      await tune(5, -1100);
      await look('after changing strings');
      await tune(6, 0.4);
      await page.until(`document.querySelector('.tuner-instruction p').textContent === 'In tune'`);
      await look('right');
      await dispatch({ type: 'setInput', config: await page.evaluate(`({ ...studio.view.input, tuning: [61, 56, 52, 47, 42, 37] })`) });
      await tune(2, -314);
      expect(await page.evaluate(`document.querySelector('.tuner-note').ariaLabel`)).toBe('G♯3');
      await look('a note with a sharp');
      await dispatch({ type: 'setInput', config: await page.evaluate(`({ ...studio.view.input, tuning: [64, 59, 55, 50, 45, 40] })`) });
      await page.tap(key(1));
      await page.evaluate('for (let i = 1; i < 7; i++) guitar.pluck(i, 0, 0, 1)');
      await wait(300);
      await page.evaluate('guitar.pluck(5, 0, 90, 60000); guitar.bend(5, -0.14)');
      await wait(700);
      expect(await headline()).toBe('That was string 5');
      await look('another string than the one that is held');
      await page.tap(key(1));
      await page.evaluate('guitar.pluck(3, 2, 90, 60000)');
      await wait(700);
      expect(await page.has('.tuner-instruction .button')).toBe(true);
      await look('a guitar that does not say how exact its notes are');
      await page.tap(key(1));
      await look('the same while a string is held');
      expect(seen).toEqual([]);
    });

    it('shows no note before it is known which string is which, and says what becomes of the held one', async () => {
      await open(LAPTOP);
      await page.tap(key(5));
      await wait(300);
      expect(await page.has('.tuner-note')).toBe(false);
      expect(await page.text('.tuner-instruction')).toBe('Play a few notes first They show the tuner which string is which. After that you tune string 5.');
      await strings();
      await wait(300);
      expect(await page.text('.tuner-note')).toContain('A');
      // It was string 1 that gave the guitar away, and the tuner may still have something to say about that.
      expect(await headline()).toMatch(/^(Pluck this string|That was string 1)$/);
      await tune(5, -14);
      expect(await headline()).toBe('Tighten');
    });

    it('never shows a headline over the sentence of another one', async () => {
      await open(LAPTOP);
      await page.evaluate(`(() => {
        window.pairs = new Set();
        const watch = () => {
          const [p, small] = ['p', 'small:not(.tuner-string)'].map((one) => document.querySelector('.tuner-instruction ' + one)?.textContent ?? '');
          pairs.add(p + ' | ' + small);
          requestAnimationFrame(watch);
        };
        watch();
      })()`);
      await strings();
      await wait(600);
      expect((await page.evaluate<string[]>('[...pairs]')).filter((pair) => !/^( \| |Pluck a string \| Or strum|Play a few notes first \| They show|Let them ring \| $|(Tighten|Loosen|Almost|In tune) \| $)/.test(pair))).toEqual([]);
    });

    it('calls a controller by its name, and says when it has no strings', async () => {
      await open(LAPTOP, '?guitar=keyboard');
      expect(await page.text('.tuner-source')).toBe('Listening to Pretend keyboard');
      const play = (channel: number, notes: number[]) => page.evaluate(`(async () => {
        const [input] = (await navigator.requestMIDIAccess()).inputs.values();
        for (const note of ${JSON.stringify(notes)}) {
          input.onmidimessage({ data: Uint8Array.from([0x90 | ${channel}, note, 90]) });
          await new Promise((done) => setTimeout(done, 90));
          input.onmidimessage({ data: Uint8Array.from([0x80 | ${channel}, note, 0]) });
          await new Promise((done) => setTimeout(done, 40));
        }
      })()`);
      await play(0, [60, 62, 64, 65, 67]);
      await wait(300);
      expect(await page.text('.tuner-trouble :is(h1, h3)')).toBe('This controller has no strings to tune');
      await page.press('Use a microphone');
      expect(await page.evaluate('[studio.tuner.state.source, studio.tuner.state.config.choice]')).toEqual(['microphone', 'chromatic']);
      await page.close();
      // On a channel that could be that of a string it is never known what it is.
      await open(PHONE, '?guitar=keyboard');
      await play(5, [60, 62, 64, 65, 67, 69, 71, 72]);
      await wait(300);
      expect(await page.evaluate('studio.status.modeKnown')).toBe(false);
      expect(await page.text('.tuner-trouble :is(h1, h3)')).toBe('This controller has no strings to tune');
      expect(await clash()).toEqual([]);
      await page.close();
      // A guitar of the same kind has given itself away by then.
      await open(LAPTOP, '?guitar=keyboard');
      await page.evaluate(`guitar.strum([0, 0, 0, 0, 0, 0])`);
      await wait(1200);
      await page.evaluate(`guitar.strum([0, 2, 2, 1, 0, 0])`);
      await wait(700);
      expect(await page.has('.tuner-trouble')).toBe(false);
      expect(await page.text('.tuner-source')).toBe('Listening to your guitar');
    });

    it.each<[string, Size]>([['a laptop', LAPTOP], ['the smallest computer', SMALL], ['a phone', PHONE], ['the smallest phone', [320, 568]], ['a phone on its side', ON_ITS_SIDE]])(
      'says why one does not hear oneself while one tunes, on %s',
      async (_, size) => {
        await open(size);
        await strings();
        const below = () => page.evaluate<string>(`(({ innerText, scrollWidth, clientWidth } = { innerText: '' }) => innerText + (scrollWidth > clientWidth ? ' (cut)' : ''))(document.querySelector('.tuner-unusual') ?? undefined)`);
        // A phone has room for a few words only.
        const silence = isPhone(size) ? 'Sound off' : 'Your sound is off while you tune';
        expect(await below()).toBe(silence);
        await page.evaluate(`studio.dispatch({ type: 'setInput', config: { ...studio.view.input, tuning: [64, 59, 55, 50, 45, 38] } })`);
        await page.rest();
        expect(await below()).toBe(`Drop D. ${silence}`);
        expect(await clash()).toEqual([]);
        // A guitar in front of a microphone sounds by itself.
        await microphone();
        expect(await below()).toBe('Drop D, A is 441 Hz');
      },
    );

    it('closes what lies on top first', async () => {
      await open(LAPTOP);
      await page.press('Settings');
      expect(await page.has('.tuner-settings')).toBe(true);
      await page.key('Escape');
      expect([await page.has('.tuner-settings'), await page.has('.tuner')]).toEqual([false, true]);
      await page.evaluate(`import('/src/ui/frame/state.ts').then((m) => m.sheet.set('guitar'))`);
      await page.until('document.querySelector(".sheet")');
      await page.key('Escape');
      await wait(300);
      expect([await page.has('.sheet'), await page.has('.tuner')]).toEqual([false, true]);
      await page.key('Escape');
      expect(await page.has('.tuner')).toBe(false);
    });

    it('gives the focus back where it came from, and keeps it while the microphone takes over', async () => {
      await home(LAPTOP, '?guitar=jamstik');
      const enter = () => page.key('Enter').then(() => page.until('document.querySelector(".tuner")')).then(page.rest);
      await tab();
      await page.evaluate(`document.querySelector('.tuner-button').focus()`);
      await enter();
      await page.evaluate(`[...document.querySelectorAll('.tuner-bar .button')].at(-1).focus()`);
      await page.key('Enter');
      expect([await page.has('.tuner'), await focus()]).toEqual([false, 'Tuner']);
      await enter();
      await page.evaluate(`document.querySelector('${key(3)}').focus()`);
      await page.key('Escape');
      expect([await page.has('.tuner'), await focus()]).toEqual([false, 'Tuner']);
      await page.close();
      await home(LAPTOP, '?guitar=none');
      await tab();
      await page.evaluate(`document.querySelector('.tuner-button').focus()`);
      await enter();
      await page.evaluate(`document.querySelector('.tuner-trouble .button').focus()`);
      await page.key('Enter');
      await wait(300);
      expect(await page.evaluate('studio.tuner.state.source')).toBe('microphone');
      expect(await focus()).toBe('tuner: Tuner');
      await tab();
      expect(await focus()).toBe('tuner: Settings');
    });

    it('has a heading, and tells those who listen which string is how far off', async () => {
      await open(LAPTOP);
      await strings();
      expect(await page.evaluate(`[...document.querySelectorAll('.tuner :is(h1, h2, h3)')].map((e) => e.tagName + ' ' + e.textContent)`)).toEqual(['H2 Tuner']);
      const said = () => page.evaluate<string>(`[...document.querySelectorAll('.tuner [role=status]')].map((e) => e.textContent).join(' / ')`);
      await tune(5, -14);
      expect(await said()).toBe('String 5, A, 14 cents low, tighten.');
      await page.evaluate('guitar.pluck(5, 0, 0, 1)');
      await tune(4, -31);
      await wait(400);
      expect(await said()).toBe('String 4, D, 31 cents low, tighten.');
      await page.evaluate('guitar.bend(4, 0.005)');
      await page.until('document.querySelector(".tuner-target").dataset.state === "inTune"');
      await wait(100);
      expect(await said()).toBe('String 4, D, in tune.');
    });

    it('keeps an own tuning while a ready one is tried', async () => {
      await home(LAPTOP, '?guitar=jamstik');
      const own = [64, 59, 55, 50, 45, 36];
      const tuning = () => page.evaluate('studio.view.input.tuning');
      await page.evaluate(`studio.dispatch({ type: 'setInput', config: { ...studio.view.input, tuning: ${JSON.stringify(own)} } })`);
      await page.press('Tuner');
      await page.until('document.querySelector(".tuner")');
      await page.press('Settings');
      const here = () => page.evaluate(`[...document.querySelectorAll('.tuner-tunings .button')].filter((e) => e.ariaPressed === 'true').map(nameOf)`);
      expect(await here()).toEqual(['Own tuning']);
      await page.press('Drop D');
      expect([await tuning(), await here()]).toEqual([[64, 59, 55, 50, 45, 38], ['Drop D']]);
      await page.press('Own tuning');
      expect([await tuning(), await here()]).toEqual([own, ['Own tuning']]);
    });

    it('stays with any note until that is switched off, also after a string was held', async () => {
      await open(LAPTOP);
      await strings();
      await page.press('Settings');
      await page.tap('.tuner-settings [role=switch]:last-of-type');
      await page.key('Escape');
      expect(await choice()).toBe('chromatic');
      expect(await page.text('.tuner-foot')).toMatch(/any note/i);
      await page.tap(key(5));
      expect(await choice()).toEqual({ string: 5 });
      await page.tap(key(4));
      await page.tap(key(4));
      expect(await choice()).toBe('chromatic');
      await page.tap(key(2));
      await page.press('Close');
      await page.press('Tuner');
      await page.until('document.querySelector(".tuner")');
      expect(await choice()).toBe('chromatic');
    });

    it('says in the place of the note that the microphone is silent, and lets another one be chosen', async () => {
      const silent = { message: 'This microphone is completely silent. Check that it is not muted.', inputs: [{ id: 'a', name: 'Webcam' }, { id: 'b', name: 'Headset' }] };
      for (const size of [LAPTOP, PHONE, ON_ITS_SIDE]) {
        if (size !== LAPTOP) await page.close();
        await open(size, '?guitar=none');
        await microphone(silent);
        expect(await page.text('.tuner-trouble :is(h1, h3)')).toBe('This microphone is silent');
        expect(await page.evaluate(`document.querySelector('.tuner-bar .lamp').hasAttribute('data-lit')`)).toBe(false);
        expect(await clash()).toEqual([]);
        await page.press('Choose another microphone');
        expect(await page.text('.tuner-inputs')).toContain('Headset');
      }
    });

    it('has room for the longest reason why it does not listen in every window of a computer', { timeout: 180_000 }, async () => {
      await open(LAPTOP, '?guitar=none');
      await microphone({ mic: 'failed', message: 'The browser may not use the microphone. Click the symbol next to the address, allow the microphone, then try again.' });
      expect(await page.text('.tuner-trouble :is(h1, h3)')).toBe('The microphone cannot be used');
      const seen: string[] = [];
      for (const width of [800, 900, 960, 1024, 1180, 1400]) {
        for (let height = 560; height <= 800; height += 10) {
          await page.size(width, height);
          seen.push(...(await clash()).map((what) => `${width} x ${height}: ${what}`));
        }
      }
      expect(seen).toEqual([]);
    });

    it('gives no reading while the song comes out of the loudspeaker as well', async () => {
      await open(PHONE, '?guitar=none');
      await microphone();
      await dispatch({ type: 'playStop' });
      await page.until('studio.status.state !== "stopped"');
      await page.rest();
      expect(await page.text('.tuner-trouble :is(h1, h3)')).toBe('Stop the song first');
      expect(await clash()).toEqual([]);
      await page.press('Stop the song');
      await page.until('studio.status.state === "stopped"');
      await page.rest();
      expect(await page.has('.tuner-trouble')).toBe(false);
      expect(await headline()).toBe('Pluck a string');
    });

    it.each(PHONES)('says in full who is heard, and shows whether anything arrives, on %s', async (_, size) => {
      await open(size);
      await strings();
      const cut = () => page.evaluate<boolean>(`(({ scrollWidth, clientWidth }) => scrollWidth > clientWidth)(document.querySelector('.tuner-source'))`);
      expect([await page.text('.tuner-source'), await cut()]).toEqual(['Your guitar', false]);
      expect(await page.evaluate(`boxOf('.tuner-level').width`)).toBeGreaterThanOrEqual(48);
      await tune(4, -31);
      expect(await page.evaluate(`Number(document.querySelector('.tuner-level i').style.scale.split(' ')[0])`)).toBeGreaterThan(0.2);
      await microphone();
      expect([await page.text('.tuner-source'), await cut()]).toEqual(['Microphone', false]);
    });

    it.each([...COMPUTERS, ...LOW_WINDOWS, ...PHONES])('has every lamp whole on %s', async (_, size) => {
      await open(size);
      // Its light is around it, and not spread over what it stands in.
      expect(await page.evaluate(`parseFloat(getComputedStyle(document.querySelector('.tuner-bar .lamp'), '::before').width)`), 'its light').toBeLessThan(30);
      const cut = (within: string) => page.evaluate<string[]>(`[...document.querySelectorAll('${within} .lamp')].flatMap((lamp) => {
        const [own, area] = [boxOf(lamp), boxOf('${within}')];
        const left = Math.max(area.left, 0);
        return own.left < left + 2 ? [(own.left - left).toFixed(1)] : [];
      })`);
      expect(await cut('.view-main'), 'at the top').toEqual([]);
      await page.press('Settings');
      expect(await cut('.tuner-settings'), 'in the settings').toEqual([]);
    });

    it.each(HANDS)('has its settings clear of play and record, on %s', async (_, size) => {
      await open(size);
      await strings();
      await microphone({ inputs: [{ id: 'a', name: 'Webcam' }, { id: 'b', name: 'Headset' }] });
      await page.press('Settings');
      await page.until('document.querySelector(".tuner-settings")');
      const { on, more, tall } = await page.evaluate<{ on: string[]; more: number; tall: number }>(`(() => {
        const panel = document.querySelector('.tuner-settings');
        return {
          on: [...document.querySelectorAll('.pedal-foot button')].filter((e) => isThere(e) && share(e, panel)).map(nameOf),
          more: panel.scrollHeight - panel.clientHeight,
          tall: panel.clientHeight,
        };
      })()`);
      expect(on).toEqual([]);
      expect(tall).toBeGreaterThan(200);
      if (size === ON_ITS_SIDE) {
        await page.key('Escape');
        await microphone({ source: 'guitar', mic: 'off' });
        await page.press('Settings');
        expect(await page.evaluate(`(({ scrollHeight, clientHeight }) => scrollHeight - clientHeight)(document.querySelector('.tuner-settings'))`)).toBe(0);
      }
      // One push of the thumb brings the rest, and a little more than one in the lowest window there is.
      expect(more).toBeLessThan(size[1] > 320 ? tall : 1.2 * tall);
    });

    it.each<[string, Size]>([...HANDS, ...LOW_WINDOWS, ['a laptop', LAPTOP]])('has room for a long reason and its button on %s', async (_, size) => {
      await open(size);
      await strings();
      const hint = 'The guitar does not send exact notes. Turn on pitch bends in its settings (Pitch Bend Send on a Jamstik), or use the microphone.';
      await page.evaluate(`(() => {
        const real = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(studio.tuner), 'reading').get;
        Object.defineProperty(studio.tuner, 'reading', { configurable: true, get() { return { ...real.call(this), state: 'waiting', turn: '', hint: ${JSON.stringify(hint)} }; } });
      })()`);
      await wait(400);
      expect(await page.has('.tuner-instruction .button')).toBe(true);
      expect(await clash()).toEqual([]);
    });
  });
});
