/**
 * Where a message stands. One that passes takes the place of a name for a moment: it moves nothing, and while it is
 * there everything that plays, stops, takes back or leads on can be pressed. Trouble with the sound stays until it is
 * over, so it has a line of its own.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { PretendHost } from '../jam-host';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const PHONES: [string, Size][] = [['upright', [390, 844]], ['small', [320, 640]]];
const SIDEWAYS: [string, Size][] = [['large', [844, 390]], ['small', [667, 375]]];
const TABLETS: [string, Size][] = [['upright', [820, 1180]], ['on its side', [1024, 768]]];
const DESKS: [string, Size][] = [['large', [1536, 864]], ['small', [1180, 720]]];

const SHORT = 'Dusty tape';
/** As long as a name may be, with its number; what the core says about it is as long as the longest it has to say. */
const LONG = 'A worn tape echo from the cellar with a bit too much hiss and a slow wobble';
/** What is pressed blindly or in a hurry: the song, the ways to the views, the arrows of the sound, and Close. */
const HELD = '.top-bar, .second-row, .mobile-nav-bar, .sound-steps, .create-nav, .panel-header';

const HELP = `
  window.trackNow = () => studio.view.project.tracks.find(({ id }) => id === studio.view.armed);
  window.boxOf = (selector) => {
    const { left, top, right, bottom } = document.querySelector(selector).getBoundingClientRect();
    return [left, top, right, bottom].map(Math.round);
  };
  window.message = () => document.querySelector('.notice:not(.pedal-notice)');
  window.nameOf = (one) =>
    one.closest('.song-button') ? 'the name of the song'
    : one.closest('.mobile-place') ? 'the tempo'
    : one.closest('.mobile-nav-bar') ? 'the names of the pedals'
    : one.closest('.people') ? 'the people'
    : one.closest('.guitar-state') ? 'the state of the guitar'
    : one.ariaLabel || one.innerText?.trim() || one.className || one.tagName;
  /** All that it covers: what it is made of may stand out of it. */
  window.reach = () => {
    const all = [message(), ...message().children].map((one) => one.getBoundingClientRect()).filter(({ width }) => width > 0);
    const [left, top] = ['left', 'top'].map((side) => Math.min(...all.map((box) => box[side])));
    const [right, bottom] = ['right', 'bottom'].map((side) => Math.max(...all.map((box) => box[side])));
    return { left, top, right, bottom };
  };
  /** What a finger would have met if the message were not there, in the whole window or in these parts of it. */
  window.under = (parts = '*') => {
    const { left, top, right, bottom } = reach();
    const met = new Set();
    for (let x = left + 2; x < right; x += 6) {
      for (let y = top + 2; y < bottom; y += 6) {
        const [first] = document.elementsFromPoint(x, y).filter((one) => !message().contains(one));
        const control = first?.closest('button, a[href], input, select, textarea, summary, [role=slider], canvas');
        if (control?.closest(parts)) met.add(nameOf(control));
      }
    }
    return [...met];
  };
  /** All of its words, and all of it in the window. */
  window.isWhole = () => {
    const words = message().querySelector('span') ?? message();
    const { left, top, right, bottom } = reach();
    const body = message().getBoundingClientRect();
    return left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight
      && left >= body.left - 1 && top >= body.top - 1 && right <= body.right + 1 && bottom <= body.bottom + 1
      && words.scrollWidth <= words.clientWidth + 1 && words.scrollHeight <= words.clientHeight + 2;
  };
`;

describe.skipIf(!browserPath)('a message', { timeout: 60_000 }, () => {
  let look: Look;
  let page: Page;
  let said = 0;
  beforeAll(async () => {
    look = await Look.start();
  }, 120_000);
  afterAll(() => look?.stop(), 30_000);
  afterEach(async () => {
    const errors = page?.errors ?? [];
    await page?.close();
    expect(errors).toEqual([]);
  });

  const start = async (size: Size) => {
    page = await look.home({ size });
    await page.evaluate(HELP);
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    await page.evaluate('document.fonts.ready.then(() => {})');
  };
  const show = async (view: string) => {
    await page.evaluate(`document.querySelector(':is(.second-row, .mobile-nav) [data-value=${view}]').click()`);
    await page.until(`document.querySelector('.view-main > *')`);
    await page.rest();
  };
  const open = async (which: 'songs' | 'guitar') => {
    await page.evaluate(`import('/src/ui/frame/state.ts').then(({ sheet }) => sheet.set('${which}'))`);
    await page.until('document.querySelector(".sheet .panel-header")');
    await page.rest();
  };
  /** Every one is another name: a second sound of the same name would be given a number. */
  const say = async (words = SHORT) => {
    const name = `${++said} ${words}`;
    await page.evaluate(`studio.dispatch({ type: 'saveSound', patch: { ...trackNow().patch, id: '', name: '${name}' } })`);
    await page.until(`message()?.innerText.includes('${name}')`);
    await page.rest();
  };
  const breakTheSound = async () => {
    await page.evaluate(`{
      const audio = { state: 'failed', message: 'The sound output stopped.' };
      Object.defineProperty(studio, 'audio', { configurable: true, get: () => audio });
      studio.dispatch({ type: 'setTempo', bpm: 87 });
    }`);
    await page.until('message()?.matches(".trouble")');
    await page.rest();
  };
  const under = (parts = '*') => page.evaluate<string[]>(`under('${parts}')`);
  const isWhole = () => page.evaluate<boolean>('isWhole()');
  const hasBody = () => page.evaluate<boolean>(`getComputedStyle(message()).backgroundColor !== 'rgba(0, 0, 0, 0)'`);
  const boxOf = (selector: string) => page.evaluate<[number, number, number, number]>(`boxOf(${JSON.stringify(selector)})`);

  describe('on a phone', () => {
    it.each(PHONES)('that is held %s lies over the name of the song and its tempo, in every view', async (_, size) => {
      await start(size);
      for (const view of ['play', 'sounds', 'board', 'arrange', 'mix', 'tuner']) {
        await show(view);
        await say();
        expect(await under(), view).toEqual(['the name of the song', 'the tempo']);
        expect(await isWhole(), view).toBe(true);
      }
    });
    it.each(SIDEWAYS)('on its side, %s, lies over the names of the pedals, in every view', async (_, size) => {
      await start(size);
      for (const view of ['play', 'sounds', 'board', 'arrange', 'mix', 'tuner']) {
        await show(view);
        await say();
        expect(await under(), view).toEqual(['the names of the pedals']);
        expect(await isWhole(), view).toBe(true);
      }
    });
    it.each([...PHONES, ...SIDEWAYS])('can be long without covering what is pressed in a hurry, %s %j', async (_, size) => {
      await start(size);
      for (const view of ['play', 'arrange', 'mix']) {
        await show(view);
        await say(LONG);
        expect(await under(HELD), view).toEqual(size[1] < 560 ? ['the names of the pedals'] : ['the name of the song', 'the tempo']);
        expect(await isWhole(), view).toBe(true);
      }
    });
    it.each([...PHONES, ...SIDEWAYS])('leaves Close alone in every sheet, %s %j', async (_, size) => {
      await start(size);
      for (const which of ['songs', 'guitar'] as const) {
        await open(which);
        await say();
        expect(await under(), which).toEqual([]);
        await page.tap('.sheet [aria-label=Close]');
        expect(await page.has('.sheet'), which).toBe(false);
      }
      await page.tap('.mobile-more-button');
      await say();
      await page.tap('.sheet [aria-label=Close]');
      expect(await page.has('.sheet')).toBe(false);
    });
  });

  describe('on a tablet', () => {
    it.each(TABLETS)('%s covers nothing that can be touched, in every view', async (_, size) => {
      await start(size);
      for (const view of ['play', 'arrange', 'mix', 'create']) {
        await show(view);
        // Where the line has little room left, the state of the guitar gives way, which is a word as well.
        const met = async (parts?: string) => (await under(parts)).filter((one) => !(view === 'arrange' || view === 'mix') || one !== 'the state of the guitar');
        await say();
        expect(await met(), view).toEqual([]);
        expect(await isWhole(), view).toBe(true);
        // The longest go on below the line, over the view.
        await say(LONG);
        expect(await met(HELD), view).toEqual([]);
        expect(await isWhole(), view).toBe(true);
      }
    });
    it.each(TABLETS)('%s leaves Close alone in every sheet', async (_, size) => {
      await start(size);
      for (const which of ['songs', 'guitar'] as const) {
        await open(which);
        await say(LONG);
        expect(await under(), which).toEqual([]);
        expect(await isWhole(), which).toBe(true);
        await page.tap('.sheet [aria-label=Close]');
        expect(await page.has('.sheet'), which).toBe(false);
      }
    });
  });

  describe('on a computer', () => {
    it.each(DESKS)('leaves Close alone in every sheet, in a %s window', async (_, size) => {
      await start(size);
      for (const which of ['songs', 'guitar'] as const) {
        await open(which);
        await say(LONG);
        expect(await under(), which).toEqual([]);
        expect(await isWhole(), which).toBe(true);
        await page.tap('.sheet [aria-label=Close]');
        expect(await page.has('.sheet'), which).toBe(false);
      }
    });
    it.each(DESKS)('has a body and covers nothing in Create, in a %s window', async (_, size) => {
      await start(size);
      await show('create');
      await page.until('document.querySelector(".create-head")');
      for (const name of [SHORT, LONG]) {
        await say(name);
        expect(await hasBody(), name).toBe(true);
        expect(await under(HELD), name).toEqual([]);
        expect(await isWhole(), name).toBe(true);
      }
    });
    it.each([...DESKS, ...TABLETS])('is whole in the controller, %s %j', async (_, size) => {
      await start(size);
      await page.evaluate(`import('/src/ui/frame/state.ts').then(({ controllerOpen }) => controllerOpen.set(true))`);
      await page.until('document.querySelector(".controller")');
      await say(LONG);
      expect(await hasBody()).toBe(true);
      expect(await isWhole()).toBe(true);
    });
  });

  describe('in Arrange, where the next tap often goes to the name of a section', () => {
    it.each([...PHONES, ...SIDEWAYS, ...TABLETS, ...DESKS])('leaves all of them free, however long it is, %s %j', async (_, size) => {
      page = await look.home({ size });
      await page.evaluate(HELP);
      await page.evaluate(`studio.create({ ...studio.understand('Slow soul in D minor').brief, length: 'full' })`);
      await page.evaluate(`import('/src/ui/frame/state.ts').then(({ showView }) => showView(studio, 'arrange'))`);
      await page.until('document.querySelector(".section-row")');
      await page.evaluate('document.fonts.ready.then(() => {})');
      for (const words of [SHORT, LONG]) {
        await say(words);
        expect(await under('.section-row'), words).toEqual([]);
        expect(await isWhole(), words).toBe(true);
        // Nor does the news of a footswitch lie on them, which stands beside it.
        await page.evaluate(`studio.dispatch({ type: 'runRemote', command: 'stomp5' })`);
        await page.until('document.querySelector(".pedal-notice")');
        const [, top, , bottom] = await boxOf('.pedal-notice');
        const names = await boxOf('.section-row');
        expect(top < names[3] && names[1] < bottom, words).toBe(false);
        await page.until('!document.querySelector(".pedal-notice")');
      }
    });
  });

  describe('for a guest', () => {
    it.each([...DESKS, ...TABLETS])('lies over the people and over nothing else, %s %j', async (_, size) => {
      page = await look.guest({ plain: true, size });
      await page.evaluate(HELP);
      expect(await page.text('.notice')).toBe("You will hear yourself through Mira's speakers.");
      expect(await under()).toEqual(['the people']);
      expect([await isWhole(), await hasBody()]).toEqual([true, true]);
      // The next one comes as soon as they look at somebody else's track.
      await page.evaluate(`studio.dispatch({ type: 'armTrack', track: studio.view.project.tracks.find(({ id }) => id !== studio.jam.me.track).id })`);
      await page.until('!message()?.innerText.includes("speakers")');
      await page.until('message()');
      await page.rest();
      expect(await under()).toEqual(['the people']);
      expect([await isWhole(), await hasBody()]).toEqual([true, true]);
    });
  });

  describe('moves nothing', () => {
    it.each([...PHONES, ...SIDEWAYS, ...TABLETS, ...DESKS])('%s %j', async (_, size) => {
      await start(size);
      const all = ['.top-bar', '.sound-steps', '.view-main'];
      const before = [];
      for (const one of all) before.push(await boxOf(one));
      await say(LONG);
      const now = [];
      for (const one of all) now.push(await boxOf(one));
      expect(now).toEqual(before);
    });
  });

  describe('about trouble with the sound', () => {
    it.each([...PHONES, ...SIDEWAYS, ...TABLETS, ...DESKS])('covers nothing, and "Try again" can be pressed, %s %j', async (_, size) => {
      await start(size);
      const views = size[0] < 800 || size[1] < 560 ? ['play', 'arrange', 'mix'] : ['play', 'arrange', 'mix', 'create'];
      await breakTheSound();
      await page.evaluate(`studio.start = () => { window.tried = (window.tried ?? 0) + 1; return Promise.resolve(); }`);
      for (const [n, view] of views.entries()) {
        await show(view);
        expect(await page.text('.notice'), view).toBe('The sound output stopped. Try again');
        expect(await under(), view).toEqual([]);
        expect(await isWhole(), view).toBe(true);
        await page.tap('.notice.trouble button');
        expect(await page.evaluate('window.tried'), view).toBe(n + 1);
        // Nothing is pushed out of the window either.
        const [, , , foot] = await boxOf('.app > :last-child');
        expect(foot, view).toBeLessThanOrEqual(size[1]);
      }
    });
  });

  describe('about trouble that lasts while somebody looks at another view', () => {
    /** Where "Try again" stands from the moment another view is chosen until long after it has come, frame by frame. */
    const watch = (view: string) =>
      page.evaluate<string[]>(`import('/src/ui/frame/state.ts').then(({ showView }) => new Promise((done) => {
        const all = new Set();
        const from = performance.now();
        const look = () => {
          const button = document.querySelector('.notice.trouble button')?.getBoundingClientRect();
          all.add(button ? [button.left, button.top].map(Math.round).join(',') : 'nowhere');
          if (performance.now() - from < 900) requestAnimationFrame(look);
          else done([...all]);
        };
        showView(studio, '${view}');
        look();
      }))`);
    it.each([...PHONES, ...SIDEWAYS, ...TABLETS, ...DESKS])('keeps "Try again" where it is, %s %j', async (_, size) => {
      await start(size);
      await breakTheSound();
      for (const view of ['arrange', 'mix', 'play']) expect(await watch(view), view).toHaveLength(1);
      // Create has no first line above it, so there it goes up with everything else, once.
      if (size[0] >= 800 && size[1] >= 560) for (const view of ['create', 'arrange']) expect(await watch(view), view).toHaveLength(2);
    });
  });

  describe('of a footswitch', () => {
    it.each([...PHONES, ...SIDEWAYS, ...TABLETS, ...DESKS])('never lies on another one, %s %j', async (_, size) => {
      await start(size);
      const overlap = () => page.evaluate<boolean>(`(() => {
        const [p, q] = [document.querySelector('.pedal-notice'), message()].map((one) => one.getBoundingClientRect());
        return p.left < q.right && q.left < p.right && p.top < q.bottom && q.top < p.bottom;
      })()`);
      for (const which of [null, 'songs'] as const) {
        if (which) await open(which);
        await say(LONG);
        await page.evaluate(`studio.dispatch({ type: 'runRemote', command: 'stomp5' })`);
        await page.until('document.querySelector(".pedal-notice")');
        expect(await overlap(), which ?? 'no sheet').toBe(false);
        await page.until('!document.querySelector(".pedal-notice")');
      }
    });
    it.each([...PHONES, ...SIDEWAYS])('hides none of the footswitches of the screen, alone or beside another one, %s %j', async (_, size) => {
      await start(size);
      for (const words of [null, SHORT]) {
        if (words) await say(words);
        await page.evaluate(`studio.dispatch({ type: 'runRemote', command: 'stomp5' })`);
        await page.until('document.querySelector(".pedal-notice")');
        const [left, top, right, bottom] = await boxOf('.pedal-notice');
        const foot = await boxOf('.pedal-foot');
        expect(left < foot[2] && foot[0] < right && top < foot[3] && foot[1] < bottom, words ?? 'alone').toBe(false);
        await page.until('!document.querySelector(".pedal-notice")');
      }
    });
  });

  describe('about what came before', () => {
    const isThere = () => page.evaluate<boolean>('Boolean(message())');
    it.each([...PHONES, ...SIDEWAYS, ...TABLETS, ...DESKS])('goes when something else is opened, %s %j', async (_, size) => {
      await start(size);
      const isPhone = size[0] < 800 || size[1] < 560;
      for (const opener of isPhone ? ['.mobile-more-button'] : ['.track-menu', '.song-button']) {
        await say();
        await page.tap(opener);
        await page.until('document.querySelector(".popover, .sheet")');
        await page.rest();
        expect(await isThere(), opener).toBe(false);
        await page.key('Escape');
        await page.until('!document.querySelector(".popover, .sheet")');
      }
    });
    it('stays when it was said with the tap that opens something, and when that is closed again', async () => {
      await start([1180, 720]);
      await page.evaluate(`import('/src/ui/frame/state.ts').then(({ sheet }) => {
        studio.dispatch({ type: 'saveSound', patch: { ...trackNow().patch, id: '', name: 'Said with it' } });
        sheet.set('songs');
      })`);
      await page.until('document.querySelector(".sheet")');
      await page.rest();
      expect(await isThere()).toBe(true);
      await page.tap('.sheet [aria-label=Close]');
      expect([await page.has('.sheet'), await isThere()]).toEqual([false, true]);
    });
    it('goes for a guest when the line that was lost is back', async () => {
      const host = new PretendHost();
      page = await look.guest({ host, size: [1180, 720] });
      await page.evaluate(HELP);
      host.reachable = false;
      host.line?.cut();
      await page.until('studio.jam.state === "reconnecting"');
      await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 99 })`);
      await page.until('message()?.innerText.startsWith("Not connected")');
      host.reachable = true;
      await page.until('studio.jam.state === "joined"', 10_000);
      await page.until('!message()', 800);
    });
  });

  it('waits for whoever points at it, or has reached it with the keyboard', async () => {
    await start([1180, 720]);
    await say();
    const [left, top] = await boxOf('.notice');
    const point = (x: number, y: number) => page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
    /** Longer than it takes to read it twice. */
    const long = () => page.evaluate('new Promise((done) => setTimeout(done, 6500))');
    await point(left + 20, top + 20);
    await long();
    expect(await page.has('.notice'), 'pointed at').toBe(true);
    await page.evaluate('message().focus()');
    await point(5, 700);
    await long();
    expect(await page.has('.notice'), 'in focus').toBe(true);
    await page.evaluate('message().blur()');
    await page.until('!message()', 8000);
    // The next one leaves by itself again.
    await say();
    await page.until('!message()', 8000);
  });

  describe('that is the answer twice in a row', () => {
    /** Read, and tapped away. */
    const read = async () => {
      const words = await page.evaluate<string>('message().innerText');
      await page.tap('.notice');
      await page.until('!message()');
      return words;
    };
    it('is said twice', async () => {
      await start([1180, 720]);
      const capture = async () => {
        const event = { key: 'R', code: 'KeyR', windowsVirtualKeyCode: 82, modifiers: 8 };
        await page.send('Input.dispatchKeyEvent', { type: 'keyDown', text: 'R', ...event });
        await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
        await page.until('message()', 3000);
      };
      await capture();
      expect(await read()).toBe('Nothing to capture yet. Play something first.');
      await capture();
      expect(await read()).toBe('Nothing to capture yet. Play something first.');
      // What went well needs no words, and what was said before stays away.
      await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 101 })`);
      await page.rest();
      expect(await page.evaluate('message()')).toBeNull();
    });

    it('is said twice to a guest as well', async () => {
      const host = new PretendHost();
      page = await look.guest({ host, size: [1180, 720] });
      await page.evaluate(HELP);
      const ask = async () => {
        await page.evaluate(`studio.dispatch({ type: 'newProject', template: null })`);
        await page.until('message()', 3000);
      };
      await ask();
      const words = await read();
      expect(words.length).toBeGreaterThan(10);
      await ask();
      expect(await read()).toBe(words);
    });
  });

  describe('where the bars were moved', () => {
    it.each([...TABLETS, ...DESKS])('covers nothing either, %s %j', async (_, size) => {
      await start(size);
      for (const moved of [{ viewsBottom: true }, { transportBottom: true }, { viewsBottom: true, transportBottom: true }]) {
        await page.evaluate(`import('/src/ui/frame/workspace.ts').then(({ workspace }) =>
          workspace.set({ ...workspace.get(), viewsBottom: false, transportBottom: false, ...${JSON.stringify(moved)} }))`);
        await page.rest();
        for (const view of ['play', 'arrange', 'mix']) {
          await show(view);
          await say();
          expect(await under(), `${JSON.stringify(moved)} ${view}`).toEqual([]);
          expect(await isWhole(), `${JSON.stringify(moved)} ${view}`).toBe(true);
        }
      }
    });
  });
});
