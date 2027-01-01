/**
 * The first line of a phone, the names of its pedals, and the menu: every place Roadie has is found there at a glance,
 * and whatever is open, the song can be stopped.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const UPRIGHT: Size = [390, 844];
const PHONES: [string, Size][] = [['upright', UPRIGHT], ['small', [320, 640]], ['on its side', [844, 390]]];

/** The names below the pedal, in their order. */
const VIEWS = ['Create', 'Sounds', 'Play', 'Sliders', 'Pedalboard', 'Arrange', 'Mix', 'Tuner'];
/** What is no pedal and has no other door on a phone, or none that is easily found. */
const PLACES = ['Songs and files', 'Roadie', 'Guitar and MIDI', 'Session', 'Stage controller', 'Showroom'];

const HELP = `
  window.inMenu = (name) => [...document.querySelectorAll('.sheet :is(button, a)')].find((one) => one.innerText.trim().split('\\n')[0] === name);
  /** All of it, with nothing over it. */
  window.isInSight = (one) => {
    if (!one) return false;
    const { left, top, right, bottom } = one.getBoundingClientRect();
    if (left < 0 || top < 0 || right > innerWidth || bottom > innerHeight) return false;
    const [x, y] = [(left + right) / 2, (top + bottom) / 2];
    // Not in the corners, which can be round.
    return [[x, y], [left + 3, y], [right - 3, y], [x, top + 3], [x, bottom - 3]].every((at) => one.contains(document.elementFromPoint(...at)));
  };
  /** Where the Tab key could stop. */
  window.stops = () => [...document.querySelectorAll('a[href], button, input, textarea, select, summary, [tabindex]')]
    .filter((one) => one.tabIndex >= 0 && !one.disabled && !one.closest('[inert]') && one.checkVisibility({ visibilityProperty: true }));
`;

describe.skipIf(!browserPath)('the menu of a phone', { timeout: 60_000 }, () => {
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

  const start = async (size: Size = UPRIGHT) => {
    page = await look.home({ size });
    await page.evaluate(HELP);
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    await page.evaluate('document.fonts.ready.then(() => {})');
  };
  const openMenu = async () => {
    await page.tap('.mobile-more-button');
    await page.until('document.querySelector(".sheet .panel-header")');
    await page.rest();
  };
  const isInSight = (name: string) => page.evaluate<boolean>(`isInSight(inMenu(${JSON.stringify(name)}))`);
  const outOfSight = (names: string[]) => page.evaluate<string[]>(`${JSON.stringify(names)}.filter((name) => !isInSight(inMenu(name)))`);
  const choose = async (name: string) => {
    await page.evaluate(`inMenu(${JSON.stringify(name)}).setAttribute('data-look', '')`);
    await page.tap('[data-look]');
    await page.evaluate(`document.querySelectorAll('[data-look]').forEach((one) => one.removeAttribute('data-look'))`);
  };
  /** The marked name below the pedal. */
  const here = () => page.text('.mobile-nav [aria-checked=true]');
  const openSheet = async (which: 'songs' | 'guitar') => {
    await page.evaluate(`import('/src/ui/frame/state.ts').then(({ sheet }) => sheet.set('${which}'))`);
    await page.until('document.querySelector(".sheet .panel-header")');
    await page.rest();
  };
  /** The lamp before the words of what is chosen: it is all in the window and not on the words. */
  const lampIsWhole = (row: string) =>
    page.evaluate<boolean>(`(() => {
      const row = document.querySelector(${JSON.stringify(row)});
      const [lamp, words] = ['.lamp', '.row-text'].map((one) => row.querySelector(one).getBoundingClientRect());
      return lamp.width > 0 && lamp.left >= 2 && lamp.right <= words.left - 3;
    })()`);
  const openRoadie = async () => {
    await page.evaluate(`import('/src/ui/store.ts').then(({ askPanel }) => askPanel.set(true))`);
    // An empty panel may stand there while its part is fetched.
    await page.until('document.querySelector(".side-panel [aria-label=Close]")');
    await page.rest();
  };

  describe('has every place', () => {
    it.each(PHONES)('in sight as soon as it opens, on a phone %s', async (_, size) => {
      await start(size);
      await openMenu();
      expect(await page.text('.sheet h2')).toBe('Menu');
      // A very small one shows the first of them, so that nobody takes the views for all there is.
      expect(await outOfSight([...VIEWS, ...(size[1] === 640 ? PLACES.slice(0, 3) : PLACES)])).toEqual([]);
    });

    it.each(PHONES.slice(0, 2))('in columns that begin where the rows below them do, on a phone %s', async (_, size) => {
      await start(size);
      await openMenu();
      const lefts = await page.evaluate<number[]>(`[...document.querySelectorAll('.mobile-views button')].map((one) => {
        const words = document.createRange();
        words.selectNodeContents(one);
        return Math.round(words.getBoundingClientRect().left);
      })`);
      const columns = new Set(lefts);
      expect(columns.size, lefts.join(' ')).toBe(3);
      expect(Math.min(...lefts)).toBe(await page.evaluate(`Math.round(document.querySelector('.sheet h2').getBoundingClientRect().left)`));
    });

    it('behind a button that says so', async () => {
      await start();
      expect(await page.evaluate('document.querySelector(".mobile-more-button").ariaLabel')).toBe('Menu');
    });

    it('and leads to each view, which closes it and is marked below', async () => {
      await start();
      for (const name of [...VIEWS, 'Play']) {
        await openMenu();
        await choose(name);
        await page.until('!document.querySelector(".sheet")');
        expect(await here()).toBe(name);
      }
      await openMenu();
      expect(await page.evaluate('[...document.querySelectorAll(".sheet [aria-current=page]")].map((one) => one.innerText.trim())')).toEqual(['Play']);
    });

    it('with a drawing of its own', async () => {
      await start();
      await openMenu();
      const drawings = await page.evaluate<string[]>(`${JSON.stringify(PLACES)}.map((name) => inMenu(name).querySelector('svg').innerHTML)`);
      expect(new Set(drawings).size).toBe(PLACES.length);
      // Roadie looks as it does wherever else it can be asked.
      expect(await page.evaluate(`Boolean(inMenu('Roadie').querySelector('.pick'))`)).toBe(true);
    });

    it('and says where help is', async () => {
      await start();
      await openMenu();
      expect(await page.evaluate(`inMenu('Roadie').innerText`)).toMatch(/help/i);
    });

    it.each(PHONES)('says in sight how people play together, on a phone %s', async (_, size) => {
      await start(size);
      await openMenu();
      expect(await page.evaluate(`inMenu('Session').ariaExpanded`)).toBe('false');
      await page.evaluate(`inMenu('Session').scrollIntoView({ block: 'nearest' })`);
      await choose('Session');
      expect(await page.evaluate(`inMenu('Session').ariaExpanded`)).toBe('true');
      expect(await page.evaluate(`document.getElementById(inMenu('Session').getAttribute('aria-controls')).innerText`)).toMatch(/desktop/);
      expect(await isInSight('Get the desktop app')).toBe(true);
    });
  });

  describe('gives Create its place', () => {
    it('first among the names, with a way on to Sounds and back', async () => {
      await start([320, 640]);
      await page.evaluate(`document.querySelector('.mobile-nav [data-value=create]').click()`);
      await page.until('document.querySelector(".create-main, .create")');
      expect(await here()).toBe('Create');
      expect(await page.evaluate(`document.querySelector('.mobile-nav-step').disabled`)).toBe(true);
      await page.tap('.mobile-nav-step:last-child');
      await page.rest();
      expect(await here()).toBe('Sounds');
      await page.tap('.mobile-nav-step');
      await page.rest();
      expect(await here()).toBe('Create');
    });

    it('beside the others for a finger as well', async () => {
      await start();
      await page.evaluate(`document.querySelector('.mobile-nav [data-value=create]').click()`);
      await page.until('document.querySelector(".create-main, .create")');
      const mouse = (type: string, x: number, buttons: number) =>
        page.send('Input.dispatchMouseEvent', { type, x, y: 744, button: 'left', buttons, clickCount: 1 });
      await mouse('mousePressed', 250, 1);
      for (let i = 1; i <= 6; i++) await mouse('mouseMoved', 250 - 30 * i, 1);
      await mouse('mouseReleased', 70, 0);
      await page.evaluate('new Promise((done) => setTimeout(done, 220))').then(page.rest);
      expect(await here()).toBe('Sounds');
    });
  });

  describe('keeps the song in hand', () => {
    it.each(PHONES)('so that it can be started and stopped below every sheet, on a phone %s', async (_, size) => {
      await start(size);
      const isRunning = () => page.evaluate<boolean>(`document.querySelector('.play-button').ariaLabel === 'Stop'`);
      const opened: [string, () => Promise<void>, string][] = [
        ['the menu', openMenu, '.sheet'],
        ['the songs', () => openSheet('songs'), '.sheet'],
        ['the guitar', () => openSheet('guitar'), '.sheet'],
        ['Roadie', openRoadie, '.side-panel'],
      ];
      for (const [name, open, what] of opened) {
        await open();
        await page.tap('.play-button');
        await page.until(`document.querySelector('.play-button').ariaLabel === 'Stop'`, 5000);
        await page.tap('.play-button');
        await page.until(`document.querySelector('.play-button').ariaLabel === 'Play'`, 5000);
        expect([await isRunning(), await page.has(what)], name).toEqual([false, true]);
        await page.tap(`${what} [aria-label=Close]`);
        expect(await page.has(what), name).toBe(false);
      }
    });

    it('and does not offer to start what it takes back to its beginning', async () => {
      await start();
      await openMenu();
      expect(await page.evaluate(`Boolean(inMenu('Start'))`)).toBe(false);
      expect(await page.evaluate(`Boolean(inMenu('Back to the start'))`)).toBe(true);
    });

    it('and offers nothing that would end a take', async () => {
      await start();
      await page.tap('.record-button');
      await page.until(`document.querySelector('.record-button').ariaLabel === 'Stop recording'`);
      await openMenu();
      expect(await page.evaluate(`Boolean(inMenu('Back to the start'))`)).toBe(false);
      await page.tap('.record-button');
      await page.until(`document.querySelector('.record-button').ariaLabel === 'Record'`);
      expect(await page.evaluate(`Boolean(inMenu('Back to the start'))`)).toBe(true);
    });

    it('and says why there is nothing to capture', async () => {
      await start();
      await page.tap('.pedal-capture');
      await page.until(`document.querySelector('.notice')?.innerText.includes('Play something first')`, 5000);
      expect(await page.evaluate(`document.querySelector('.pedal-capture').ariaDisabled`)).toBe('true');
    });
  });

  describe('leaves out of reach what cannot be seen', () => {
    it.each(PHONES)('behind a sheet and behind Roadie, on a phone %s', async (_, size) => {
      await start(size);
      const hidden = () => page.evaluate<string[]>(`stops().filter((one) => {
        one.scrollIntoView({ block: 'nearest', inline: 'nearest' });
        const { left, top, right, bottom } = one.getBoundingClientRect();
        const at = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
        return !(one.contains(at) || at?.contains(one));
      }).map((one) => one.ariaLabel || one.innerText?.trim() || one.className)`);
      await openMenu();
      expect(await hidden(), 'the menu').toEqual([]);
      await page.key('Escape');
      await openSheet('songs');
      expect(await hidden(), 'the songs').toEqual([]);
      await page.key('Escape');
      await openRoadie();
      expect(await hidden(), 'Roadie').toEqual([]);
    });
  });

  describe('leaves the tempo to the first line', () => {
    it.each(PHONES)('which shows it and opens it with the click, on a phone %s', async (_, size) => {
      await start(size);
      const tempo = await page.evaluate<number>('Math.round(studio.view.project.tempo)');
      expect(await page.text('.mobile-top-bar .tempo-button')).toContain(`${tempo} bpm`);
      await page.tap('.mobile-top-bar .tempo-button');
      await page.until('document.querySelector(".tempo-editor")');
      const [left, top, right, bottom] = await page.evaluate<number[]>(`(() => {
        const { left, top, right, bottom } = document.querySelector('.tempo-editor').getBoundingClientRect();
        return [left, top, right, bottom];
      })()`);
      expect(left! >= 0 && top! >= 48 && right! <= size[0] && bottom! <= size[1]).toBe(true);
      // All of it at once, and the song can be stopped beside or below it.
      expect(await page.evaluate(`(({ scrollHeight, clientHeight }) => scrollHeight - clientHeight)(document.querySelector('.tempo-editor'))`)).toBeLessThanOrEqual(1);
      expect(await page.evaluate(`isInSight(document.querySelector('.play-button'))`)).toBe(true);
      await page.press('Click');
      expect(await page.evaluate('studio.view.project.metronome.on')).toBe(true);
      await page.key('Escape');
      expect(await page.has('.tempo-editor')).toBe(false);
    });

    it.each([...PHONES, ['small, on its side', [568, 320]] as [string, Size]])('and shows all of the number, and why another was not taken, on a phone %s', async (_, size) => {
      await start(size);
      await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 128.3 })`);
      await page.tap('.mobile-top-bar .tempo-button');
      await page.until('document.querySelector(".tempo-editor")');
      /** What is cut of the number, and how many lines stand below it. */
      const seen = () =>
        page.evaluate<{ number: string; cut: number; lines: number }>(`(() => {
          const [field, hint] = ['.tempo-field', '.tempo-hint'].map((one) => document.querySelector('.tempo-editor ' + one));
          return { number: field.value, cut: field.scrollWidth - field.clientWidth, lines: Math.round(hint.offsetHeight / parseFloat(getComputedStyle(hint).lineHeight)) };
        })()`);
      expect(await seen()).toEqual({ number: '128.3', cut: 0, lines: 1 });
      await page.evaluate(`document.querySelector('.tempo-field').select()`);
      await page.type('301');
      await page.key('Enter');
      await page.until(`document.querySelector('.tempo-hint').innerText.includes('too fast')`);
      expect((await seen()).lines).toBeLessThanOrEqual(2);
      expect(await page.evaluate(`isInSight(document.querySelector('.tempo-hint'))`)).toBe(true);
    });

    it('and is found from the menu too', async () => {
      await start();
      await openMenu();
      await page.evaluate(`inMenu('Tempo and click').scrollIntoView({ block: 'nearest' })`);
      await choose('Tempo and click');
      await page.until('document.querySelector(".tempo-editor")');
      await page.press('3/4');
      expect(await page.evaluate('studio.view.project.timeSig')).toEqual({ num: 3, den: 4 });
      await page.key('Escape');
      expect([await page.has('.tempo-editor'), await page.has('.sheet')]).toEqual([false, true]);
      expect(await page.evaluate(`inMenu('Tempo and click').innerText`)).toContain('3/4');
    });
  });

  it.each(PHONES)('shows the whole lamp of what is chosen in a sheet, on a phone %s', async (_, size) => {
    await start(size);
    // A song is kept once something was changed in it.
    await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 87 })`);
    await openSheet('songs');
    await page.until('document.querySelector(".sheet .row[data-current]")');
    expect(await lampIsWhole('.sheet .row[data-current]')).toBe(true);
  });

  it.each(PHONES)('says all of what tells one instrument from the next, on a phone %s', async (_, size) => {
    await start(size);
    await page.evaluate(`document.querySelector('.mobile-nav [data-value=board]').click()`);
    await page.until('document.querySelector("[data-unit=instrument] .button")');
    await page.evaluate(`document.querySelector('[data-unit=instrument] .button').click()`);
    await page.until('document.querySelector(".popover.menu")');
    await page.rest();
    const { cut, beside, width } = await page.evaluate<{ cut: string[]; beside: number; width: number }>(`(() => {
      const menu = document.querySelector('.popover.menu');
      const { left, right } = menu.getBoundingClientRect();
      const words = [...menu.querySelectorAll('b, small')];
      const isCut = (one) => {
        const range = document.createRange();
        range.selectNodeContents(one);
        const box = range.getBoundingClientRect();
        return one.scrollWidth > one.clientWidth + 1 || box.left < left || box.right > right;
      };
      return { cut: words.filter(isCut).map((one) => one.innerText), beside: menu.scrollWidth - menu.clientWidth, width: words.length };
    })()`);
    expect(width).toBeGreaterThan(20);
    expect(cut).toEqual([]);
    expect(beside).toBeLessThanOrEqual(0);
  });

  it('has one line for how recording starts, with the choice in it', async () => {
    await start();
    await openMenu();
    expect(await page.evaluate(`inMenu('Recording starts').innerText`)).toContain('after 1 bar');
    await page.evaluate(`inMenu('Recording starts').scrollIntoView({ block: 'nearest' })`);
    await choose('Recording starts');
    await page.until('document.querySelector(".menu, [role=menu]")');
    await page.evaluate(`[...document.querySelectorAll('[role=menuitemradio], [role=menuitemcheckbox], [role=menuitem]')].find((one) => one.innerText.startsWith('Start when I play')).click()`);
    await page.rest();
    expect(await page.evaluate(`inMenu('Recording starts').innerText`)).toContain('when you play');
  });

  it('opens on the part of Play that was open before a reload', async () => {
    await start();
    await page.evaluate(`document.querySelector('.mobile-nav [data-value=sliders]').click()`);
    await page.rest();
    expect(await here()).toBe('Sliders');
    await page.evaluate('window.isOld = true');
    await page.send('Page.reload');
    await page.until('!window.isOld && window.studio && document.querySelector(".start-button")');
    await page.tap('.start-button');
    await page.until('!document.querySelector(".start-screen")');
    expect(await here()).toBe('Sliders');
  });

  // The smallest phone that lies on its side, and as narrow as a page gets at 400 per cent.
  const SMALL: [number, number][] = [[568, 320], [320, 256]];
  it.each(SMALL.flatMap((size) => ['Untitled', 'Slow soul', 'Rehearsal'].map((name): [string, ...typeof size] => [name, ...size])))('breaks no word of the name of the song: %s at %i × %i', async (name, ...size) => {
    await start(size);
    await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 128.3 })`);
    await page.evaluate(`studio.dispatch({ type: 'renameProject', name: ${JSON.stringify(name)} })`);
    await page.until(`document.querySelector('.mobile-song b').innerText === ${JSON.stringify(name)}`);
    await page.rest();
    // How many pieces every word is in, and whether all of them can be seen.
    const { pieces, cut } = await page.evaluate<{ pieces: number[]; cut: number }>(`(() => {
      const place = document.querySelector('.mobile-song b');
      const text = place.firstChild;
      const piecesOf = (word) => {
        const range = document.createRange();
        range.setStart(text, text.data.indexOf(word));
        range.setEnd(text, text.data.indexOf(word) + word.length);
        return range.getClientRects().length;
      };
      return { pieces: text.data.split(' ').map(piecesOf), cut: Math.max(place.scrollWidth - place.clientWidth, place.scrollHeight - place.clientHeight) };
    })()`);
    expect(pieces).toEqual(name.split(' ').map(() => 1));
    expect(cut).toBeLessThanOrEqual(1);
    // The names of the views keep enough for the longest of them.
    await page.evaluate(`document.querySelector('.mobile-nav [data-value=board]').click()`);
    await page.rest();
    expect(await page.evaluate(`isInSight(document.querySelector('.mobile-nav [data-value=board]'))`)).toBe(true);
  });

  it('leaves room for the name of the song when the phone lies on its side', async () => {
    await start([844, 390]);
    await page.evaluate(`studio.dispatch({ type: 'renameProject', name: 'Rehearsal on Tuesday evening' })`);
    await page.until('studio.view.project.name.startsWith("Rehearsal")');
    await page.rest();
    // The letters that are not cut off.
    const seen = await page.evaluate<number>(`(() => {
      const name = document.querySelector('.mobile-song b');
      const box = name.getBoundingClientRect();
      const text = name.firstChild;
      const range = document.createRange();
      return [...text.data].filter((_, i) => {
        range.setStart(text, i);
        range.setEnd(text, i + 1);
        const { right, bottom } = range.getBoundingClientRect();
        return right <= box.right + 1 && bottom <= box.bottom + 2;
      }).length;
    })()`);
    expect(seen).toBeGreaterThanOrEqual(18);
  });
});
