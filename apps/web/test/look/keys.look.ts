/**
 * Enter and Space belong to what was reached with the Tab key, and to the song when nothing was. Only a browser can
 * tell, because it is the browser that presses a button or opens a link.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { PretendHost } from '../jam-host';
import { browserPath, Look, quoted, type Page } from './browser';

describe.skipIf(!browserPath)('the keys of somebody who works without a pointer', { timeout: 60_000 }, () => {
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

  const start = async () => {
    page = await look.home();
    await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
    await page.until('studio.view.project.tracks.length === 4');
    await page.evaluate(`
      window.named = (words) => [...document.querySelectorAll('button, a[href], summary')]
        .find((one) => one.getClientRects().length && [one.ariaLabel, one.innerText?.replace(/\\s+/g, ' ').trim()].includes(words));
      window.inFocus = () => {
        const one = document.activeElement;
        return one.matches('button, a[href], summary') ? one.innerText.replace(/\\s+/g, ' ').trim() || one.ariaLabel : 'no control: ' + one.className;
      };
    `);
  };
  /** As if somebody had walked there with the Tab key. */
  const walkTo = async (words: string) => {
    await page.key('Tab');
    await page.evaluate(`named(${JSON.stringify(words)}).focus()`);
    await page.rest();
  };
  const isPlaying = () => page.evaluate<boolean>(`studio.status.state !== 'stopped'`);
  const click = () => page.evaluate<boolean>('studio.view.project.metronome.on');
  const inFocus = () => page.evaluate<string>('inFocus()');
  const view = () => page.evaluate<string>(`import('/src/ui/selection.ts').then((m) => m.getSelection().view)`);
  const showView = async (name: string) => {
    await page.evaluate(`import('/src/ui/frame/state.ts').then((m) => m.showView(studio, '${name}'))`);
    await page.rest();
  };
  const cycle = () => page.evaluate<boolean>('studio.view.project.cycle.on');
  const withShift = async (key: string) => {
    const event = { key, code: `Key${key}`, windowsVirtualKeyCode: key.charCodeAt(0), modifiers: 8 };
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', text: key, ...event });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await page.rest();
  };
  /** The names above the parts of the help. */
  const places = () => page.evaluate<string[]>('[...document.querySelectorAll(".sheet h3")].map((e) => e.innerText)');
  /** The help, as it reads: which of its two pages is open, and what stands at the left. */
  const help = () => page.evaluate<{ page: string; words: string[] } | null>(`(() => {
    const sheet = document.querySelector('.sheet');
    if (sheet?.querySelector('h2').innerText !== 'Help') return null;
    return { page: sheet.querySelector('[aria-checked=true]').innerText, words: [...sheet.querySelectorAll('dt')].map((e) => e.innerText.trim()) };
  })()`);
  const openSheet = (name: string) => page.evaluate(`import('/src/ui/frame/state.ts').then(({ sheet }) => sheet.set('${name}'))`).then(page.rest);
  const rowOf = (words: string) => `[...document.querySelectorAll('.sheet .row')].find((one) => one.innerText.startsWith('${words}'))`;

  it('opens a link with Enter, and the song stays where it is', async () => {
    await start();
    await page.evaluate(`studio.dispatch({ type: 'seek', tick: 3840 })`);
    await page.evaluate(`addEventListener('click', (event) => {
      const link = event.target.closest('a[href]');
      if (!link) return;
      event.preventDefault();
      window.opened = link.innerText.trim();
    }, true)`);
    await walkTo('Session');
    await page.key('Enter');
    await page.until('named("Get the desktop app")');
    await walkTo('Get the desktop app');
    await page.key('Enter');
    expect(await page.evaluate('window.opened')).toBe('Get the desktop app');
    expect(await page.evaluate('Math.round(studio.playheadTick())')).toBe(3840);
  });

  it('opens a heading that folds with Enter and with Space', async () => {
    await start();
    await page.evaluate(`import('/src/ui/frame/state.ts').then(({ sheet }) => sheet.set('songs'))`);
    await page.until('document.querySelector("details > summary")');
    for (const key of ['Enter', ' ']) {
      await page.key('Tab');
      await page.evaluate('document.querySelector("details > summary").focus()');
      const before = await page.evaluate<boolean>('document.querySelector("details").open');
      await page.key(key);
      expect(await page.evaluate('document.querySelector("details").open'), key).toBe(!before);
    }
    expect(await isPlaying()).toBe(false);
  });

  it('presses the button that has the focus with Space, and the song stays silent', async () => {
    await start();
    const before = await click();
    await walkTo('Click');
    await page.key(' ');
    expect(await click()).toBe(!before);
    expect(await isPlaying()).toBe(false);
  });

  it('still starts the song with Space after a click with the mouse, and before anything was reached', async () => {
    await start();
    await page.key(' ');
    expect(await isPlaying()).toBe(true);
    await page.key(' ');
    expect(await isPlaying()).toBe(false);
    await page.press('Click');
    const after = await click();
    await page.key(' ');
    expect(await isPlaying()).toBe(true);
    expect(await click()).toBe(after);
  });

  it('goes to the entry in use when a menu opens, and on from there with the arrows', async () => {
    await start();
    await page.evaluate(`studio.dispatch({ type: 'armTrack', track: studio.view.project.tracks[2].id })`).then(page.rest);
    const names = await page.evaluate<string[]>('studio.view.project.tracks.map(({ name }) => name)');
    await page.key('Tab');
    await page.evaluate('document.querySelector(".track-menu").focus()');
    await page.key('Enter');
    expect(await inFocus()).toContain(names[2]);
    await page.key('ArrowDown');
    expect(await inFocus()).toContain(names[3]);
    await page.key('Home');
    expect(await inFocus()).toContain(names[0]);
    await page.key(' ');
    expect(await page.evaluate('studio.view.project.tracks.findIndex(({ id }) => id === studio.view.armed)')).toBe(0);
    expect(await isPlaying()).toBe(false);
  });

  it('goes to a name by its first letter in a menu, and records nothing meanwhile', async () => {
    await start();
    await page.key('Tab');
    await page.evaluate('document.querySelector(".track-menu").focus()');
    await page.key('Enter');
    await page.key('a');
    expect(await inFocus()).toBe('Add a track');
    await page.key('r');
    expect(await isPlaying()).toBe(false);
    expect(await page.has('.popover')).toBe(true);
  });

  it('closes a menu when Tab leaves it, and goes on after the button that opened it', async () => {
    await start();
    await page.key('Tab');
    await page.evaluate('document.querySelector(".track-menu").focus()');
    await page.key('Tab');
    const next = await inFocus();
    await page.evaluate('document.querySelector(".track-menu").focus()');
    await page.key('Enter');
    expect(await page.has('.popover')).toBe(true);
    await page.key('Tab');
    expect(await page.has('.popover')).toBe(false);
    expect(await inFocus()).toBe(next);
  });

  it('closes a panel when Tab leaves its last control', async () => {
    await start();
    await walkTo('Session');
    await page.key('Enter');
    await page.until('named("Get the desktop app")');
    await page.key('Tab');
    expect(await inFocus()).toBe('Get the desktop app');
    await page.key('Tab');
    expect(await page.has('.popover')).toBe(false);
    expect(await page.evaluate('document.querySelector(".app").contains(document.activeElement)')).toBe(true);
  });

  it('opens the list of keys with a question mark, also from the song, and closes it with the same key', async () => {
    await start();
    await page.key('?');
    const open = await help();
    expect(open?.page).toBe('Keyboard shortcuts');
    expect(open?.words).toEqual(expect.arrayContaining(['Space', '0', '1, 2, 3', 'M, Shift + M', '?', 'Ctrl + Z']));
    await page.key('?');
    expect(await help()).toBe(null);
    // The sheet of the song has the way there, and not the whole list.
    await openSheet('songs');
    expect(await page.has('.sheet dt')).toBe(false);
    await page.key('Tab');
    await page.evaluate(`${rowOf('Keyboard shortcuts')}.focus()`);
    await page.key('Enter');
    expect((await help())?.page).toBe('Keyboard shortcuts');
    expect(await page.evaluate('document.querySelectorAll(".sheet").length')).toBe(1);
    await page.key('Escape');
    expect(await help()).toBe(null);
  });

  it.each([[390, 844], [320, 640], [384, 216]])('keeps what a key does and what a word means beside it, and the list in reach, at %i × %i', async (width, height) => {
    page = await look.home({ size: [width, height] });
    await page.key('?');
    for (const what of ['Keyboard shortcuts', 'What is what']) {
      await page.press(what);
      const { left, over, share } = await page.evaluate<{ left: number[]; over: string[]; share: number }>(`(() => {
        const rows = [...document.querySelectorAll('.help-list > div')];
        const box = (one) => one.getBoundingClientRect();
        const body = document.querySelector('.sheet-body');
        return {
          left: [...new Set(rows.map((row) => Math.round(box(row.querySelector('dd')).left)))],
          over: rows.filter((row) => box(row.querySelector('dt')).right > box(row.querySelector('dd')).left || row.scrollWidth > row.clientWidth).map((row) => row.innerText),
          share: body.clientHeight / box(document.querySelector('.sheet')).height,
        };
      })()`);
      expect(left, what).toHaveLength(1);
      expect(over, what).toEqual([]);
      expect(share, what).toBeGreaterThan(0.6);
    }
  });

  it('begins with the keys of the page that is open', async () => {
    await start();
    await showView('arrange');
    await page.key('?');
    await page.press('Keyboard shortcuts');
    expect(await places()).toEqual(['Arrange', 'Notes of a block', 'On every page', 'Create', 'Mix']);
    expect((await help())?.words[0]).toBe('Left, Right');
  });

  it('leaves letters and digits alone once they are switched off, also after a reload', async () => {
    await start();
    const before = [await cycle(), await click()];
    await page.key('?');
    await page.tap('.sheet [role=switch]');
    expect((await help())?.words).toEqual([
      'Space', 'Enter', 'Ctrl + Z', 'Ctrl + Shift + Z', 'Up, Down', 'Ctrl + S',
      // Create, Arrange and the notes. Nothing is left of Mix.
      'Ctrl + Enter',
      'Left, Right', 'Alt + Up, Down', 'Shift + arrows', 'Ctrl + A', 'Ctrl + C, Ctrl + X', 'Ctrl + V', 'Ctrl + D', 'Delete', 'Enter', 'Escape', 'Tab',
      'Left, Right', 'Up, Down', 'Shift + Up, Down', 'Shift + Left, Right', 'Enter', 'Ctrl + A', 'Delete', 'Escape',
    ]);
    expect(await places()).toEqual(['On every page', 'Create', 'Arrange', 'Notes of a block']);
    await page.key('Escape');
    expect(await page.evaluate('document.querySelector(".roadie-button").title')).toBe('Ask how something works, or say what to do');
    const tryAll = async () => {
      for (const key of ['r', 'c', 'k', 't', 's', 'n', '0', '2', '3', ',', '?']) await page.key(key);
      await withShift('R');
      expect(await view()).toBe('play');
      expect([await cycle(), await click(), await isPlaying()]).toEqual([...before, false]);
      expect(await page.evaluate('studio.view.tuner')).toBe(false);
      expect(await page.has('.sheet, .side-panel')).toBe(false);
      // In Arrange the letter M names a new section.
      await showView('arrange');
      await page.until('document.querySelector(".lanes")');
      await page.key('m');
      expect(await page.has('.section-panel')).toBe(false);
      expect(await page.evaluate('document.querySelector(".lanes").ariaDescription')).toBe('Left and Right select a block. Enter opens its notes.');
      await showView('play');
    };
    await tryAll();
    await page.key(' ');
    expect(await isPlaying()).toBe(true);
    await page.key(' ');
    await page.evaluate(`window.isOld = true`);
    await page.send('Page.reload');
    await page.until('!window.isOld && window.studio && document.querySelector(".start-button")');
    await page.tap('.start-button');
    await page.until('!document.querySelector(".start-button")');
    before.splice(0, 2, await cycle(), await click());
    await tryAll();
  });

  it('presses no footswitch with a digit either, once they are switched off', async () => {
    await start();
    await page.evaluate(`import('/src/ui/board/pedals.ts').then(({ playShows }) => playShows.set('board'))`);
    await page.until('document.querySelector(".board")');
    const pedals = () => page.evaluate<string>('JSON.stringify(studio.view.project.tracks.map(({ patch }) => patch))');
    const before = await pedals();
    const letters = (now: 'on' | 'off') => page.evaluate(`import('/src/ui/frame/state.ts').then(({ singleKeys }) => singleKeys.set('${now}'))`);
    await letters('off');
    await page.key('1');
    expect(await pedals()).toBe(before);
    await letters('on');
    await page.key('1');
    const after = await pedals();
    expect(after).not.toBe(before);
    // The pads of the controller have the same numbers.
    await letters('off');
    await page.evaluate(`import('/src/ui/frame/state.ts').then(({ openController }) => openController(studio))`);
    await page.until('document.querySelector(".controller")');
    await page.key('1');
    expect(await pedals()).toBe(after);
    await letters('on');
    await page.key('1');
    expect(await pedals()).not.toBe(after);
  });

  it('leaves the footswitches alone while letters play notes, and shows no digit beside them', async () => {
    await start();
    await page.evaluate(`import('/src/ui/board/pedals.ts').then(({ playShows }) => playShows.set('board'))`);
    await page.until('document.querySelector(".board")');
    const pedals = () => page.evaluate<string>('JSON.stringify(studio.view.project.tracks.map(({ patch }) => patch))');
    const digits = () => page.evaluate<string[]>(`[...document.querySelectorAll('.board .footswitch')].map((one) => one.innerText.trim())`);
    const names = () => page.evaluate<string[]>(`[...document.querySelectorAll('.board .footswitch')].map((one) => one.ariaLabel)`);
    const set = async (store: 'typing' | 'singleKeys', value: boolean | 'on' | 'off') => {
      await page.evaluate(`import('/src/ui/frame/state.ts').then((it) => it.${store}.set(${quoted(value)}))`);
      await page.rest();
    };
    const [before, all] = [await pedals(), await digits()];
    expect(all.length).toBeGreaterThan(3);
    expect(all.every((one) => /^[1-6]$/.test(one))).toBe(true);
    await set('typing', true);
    for (const key of ['1', '3', '4']) await page.key(key);
    expect(await pedals()).toBe(before);
    expect([new Set(await digits()), (await names()).filter((name) => /key/.test(name))]).toEqual([new Set(['']), []]);
    await set('typing', false);
    expect(await digits()).toEqual(all);
    // Nor for whoever has switched such keys off.
    await set('singleKeys', 'off');
    expect(new Set(await digits())).toEqual(new Set(['']));
    await set('singleKeys', 'on');
    await page.key('1');
    expect(await pedals()).not.toBe(before);
  });

  it('starts nothing with a key beside those that play notes', async () => {
    await start();
    const before = [await cycle(), await click()];
    await page.evaluate(`import('/src/ui/frame/state.ts').then(({ typing }) => typing.set(true))`);
    for (const key of ['r', 'c', ',', '1', '2', '3', '0', 'm']) await page.key(key);
    expect([await cycle(), await click(), await isPlaying()]).toEqual([...before, false]);
    expect(await view()).toBe('play');
    await showView('arrange');
    await page.key('m');
    expect(await page.has('.section-panel')).toBe(false);
    await page.key('n');
    await page.key('m');
    expect(await page.has('.section-panel')).toBe(true);
    await page.key('Escape');
    await page.key('1');
    expect(await view()).toBe('play');
  });

  it('walks along the names of the views with the arrows, and opens one with Enter or Space', async () => {
    await start();
    await page.key('Tab');
    await page.evaluate('document.querySelector(".second-row [aria-checked=true]").focus()');
    await page.key('ArrowRight');
    expect([await inFocus(), await view()]).toEqual(['Arrange', 'play']);
    await page.key('ArrowRight');
    await page.key('Enter');
    expect([await inFocus(), await view()]).toEqual(['Mix', 'mix']);
    await page.key('ArrowLeft');
    await page.key(' ');
    expect([await inFocus(), await view(), await isPlaying()]).toEqual(['Arrange', 'arrange', false]);
    // One stop for all of them, and whoever comes back begins with the view that is open.
    await page.key('ArrowLeft');
    await page.key('Tab');
    expect(await inFocus()).toBe('Showroom');
    expect(await page.evaluate('[...document.querySelectorAll(".second-row [role=radio]")].filter((e) => e.tabIndex === 0).map((e) => e.innerText)')).toEqual(['Arrange']);
  });

  it('keeps the name of the open view in sight at the foot of a phone, also after a screen reader went there', async () => {
    page = await look.home({ size: [390, 844] });
    /** The names that are not whole when their view is open. */
    const cut: string[] = [];
    for (const view of ['arrange', 'tuner', 'create', 'mix']) {
      // A screen reader brings into sight what it reads, and presses it there.
      await page.evaluate(`(() => {
        const name = document.querySelector('.mobile-nav [data-value=${view}]');
        name.scrollIntoView({ block: 'nearest' });
        name.click();
      })()`);
      await page.until(`document.querySelector('.mobile-nav [data-value=${view}]').ariaChecked === 'true' && !document.querySelector('.phone-shell[data-settling]')`);
      await page.rest();
      const [left, right] = await page.evaluate<[number, number]>(`(() => {
        const [name, line] = ['.mobile-nav [aria-checked=true]', '.mobile-nav'].map((one) => document.querySelector(one).getBoundingClientRect());
        return [Math.round(name.left - line.left), Math.round(line.right - name.right)];
      })()`);
      if (left < 0 || right < 0) cut.push(`${view}: ${left} at the left, ${right} at the right`);
    }
    expect(cut).toEqual([]);
  });

  it('goes on from the name of the view where Create has a row of its own, and back', async () => {
    await start();
    await page.key('Tab');
    await page.evaluate('document.querySelector(".second-row [aria-checked=true]").focus()');
    await page.key('ArrowLeft');
    await page.key('Enter');
    await page.until('document.querySelector(".create-nav")');
    await page.rest();
    expect([await inFocus(), await view()]).toEqual(['Create', 'create']);
    await page.key('Tab');
    expect(await inFocus()).toBe('Play');
    await page.key('Enter');
    await page.until('document.querySelector(".second-row")');
    await page.rest();
    expect([await inFocus(), await view()]).toEqual(['Play', 'play']);
    // Somebody whose focus was elsewhere keeps Space for the song.
    await page.evaluate('document.activeElement.blur()');
    await page.key('0');
    await page.until('document.querySelector(".create-nav")');
    await page.rest();
    expect(await page.evaluate('document.activeElement === document.body')).toBe(true);
  });

  it('mutes the chosen track in Mix with M, and lets it be heard alone with Shift + M', async () => {
    await start();
    await showView('mix');
    await page.evaluate('studio.dispatch({ type: "armTrack", track: studio.view.project.tracks[1].id })').then(page.rest);
    const mix = () => page.evaluate<boolean[][]>('studio.view.project.tracks.map(({ mix }) => [mix.mute, mix.solo])');
    const off = [false, false];
    await page.key('m');
    expect(await mix()).toEqual([off, [true, false], off, off]);
    await page.key('m');
    await withShift('M');
    expect(await mix()).toEqual([off, [false, true], off, off]);
  });

  it('moves a slider that was only clicked with Left and Right, while Up and Down stay with the tracks', async () => {
    await start();
    const volume = () => page.evaluate<number>('studio.view.project.masterVolume');
    const track = () => page.evaluate<number>('studio.view.project.tracks.findIndex(({ id }) => id === studio.view.armed)');
    await page.tap('.top-bar [role=slider]');
    const before = [await volume(), await track()];
    await page.key('ArrowLeft');
    const less = await volume();
    expect(less).toBeLessThan(before[0]!);
    await page.key('ArrowDown');
    expect([await volume(), await track()]).toEqual([less, before[1]! + 1]);
    // Reached with the Tab key it has all four.
    await page.key('Tab');
    await page.evaluate('document.querySelector(".top-bar [role=slider]").focus()');
    await page.key('ArrowDown');
    const least = await volume();
    expect(least).toBeLessThan(less);
    expect(await track()).toBe(before[1]! + 1);
    // With Alt it is the browser's way back.
    const back = { key: 'ArrowLeft', code: 'ArrowLeft', windowsVirtualKeyCode: 37, modifiers: 1 };
    await page.evaluate(`addEventListener('keydown', (event) => { window.isLeft = !event.defaultPrevented; }, { once: true })`);
    await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...back });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...back });
    expect([await volume(), await page.evaluate('window.isLeft')]).toEqual([least, true]);
  });

  it('calls the keys as they are called on a Mac when it is one', async () => {
    page = await look.home();
    await page.send('Emulation.setUserAgentOverride', { userAgent: await page.evaluate<string>('navigator.userAgent'), platform: 'MacIntel' });
    await page.key('?');
    expect((await help())?.words).toEqual(expect.arrayContaining(['⌘Z', '⇧⌘Z', '⇧R']));
  });

  describe('the help', () => {
    const go = (place: string) => page.evaluate(`(async () => {
      const { showView, surface } = await import('/src/ui/frame/state.ts');
      const { playShows } = await import('/src/ui/board/pedals.ts');
      if ('${place}' === 'tuner') return studio.openTuner();
      showView(studio, ${JSON.stringify(place)}.replace(/board|learn/, 'play'));
      playShows.set('${place}' === 'board' ? 'board' : 'sounds');
      surface.set('${place}' === 'learn' ? 'learn' : 'neck');
    })()`).then(page.rest);
    const close = () => page.tap('.sheet [aria-label=Close]').then(page.rest);
    /** Those of the words that nothing on the page is called by, whether it is written there, read aloud or a tip. */
    const strangers = (words: string[]) => page.evaluate<string[]>(`(() => {
      const seen = [...document.querySelectorAll('.app *')].filter((e) => e.getClientRects().length).flatMap((e) => [e.innerText?.trim(), e.ariaLabel, e.title]).filter(Boolean);
      return ${JSON.stringify(words)}.filter((word) => !seen.some((name) => name === word || name.startsWith(word + ' ') || name.startsWith(word + '\\n')));
    })()`);

    it.each<[string, [number, number]]>([['a desk', [1536, 864]], ['a tablet', [820, 1180]], ['a phone', [390, 844]]])('explains on every page only what stands there, on %s', async (_, size) => {
      page = await look.home({ size });
      await page.evaluate(`studio.replaceSong({ type: 'newProject', template: 'slowSoul' })`);
      await page.until('studio.view.project.tracks.length === 4');
      for (const place of ['play', 'board', 'learn', 'create', 'arrange', 'mix', 'tuner']) {
        await go(place);
        await page.key('?');
        await page.press('What is what');
        let { words } = (await help())!;
        expect(words.length, place).toBeGreaterThanOrEqual(2);
        await close();
        // On a phone Play has three parts, side by side.
        for (const part of place === 'play' && size[0] < 800 ? ['sounds', 'sliders', 'play'] : []) {
          await page.evaluate(`import('/src/ui/mobile/state.ts').then(({ phonePart }) => phonePart.set('${part}'))`).then(page.rest);
          words = await strangers(words);
        }
        await expect.poll(() => strangers(words), { message: place, timeout: 5000 }).toEqual([]);
      }
    });

    it.each(['play', 'change', 'listen'] as const)('explains to a guest only what stands on their page, when they may %s', async (rights) => {
      const host = new PretendHost();
      host.me = { ...host.me, rights };
      page = await look.guest({ host });
      for (const place of ['play', 'board', 'learn', 'arrange', 'mix', 'tuner']) {
        if (rights === 'listen' && place === 'tuner') continue;
        await go(place);
        await page.key('?');
        await page.press('What is what');
        const { words } = (await help())!;
        expect(await page.evaluate('[...document.querySelectorAll(".sheet h3")].map((e) => e.innerText)'), place).toContain('On every page');
        expect(await page.has('.sheet-footer button'), place).toBe(false);
        await close();
        await expect.soft(await strangers(words), place).toEqual([]);
      }
    });

    it('is reached from Roadie and from the songs, and leads on to Roadie and to the guide', async () => {
      await start();
      // Under a mouse it says so.
      expect(await page.evaluate('document.querySelector(".roadie-button").title')).toMatch(/^Ask how something works/);
      await page.tap('.roadie-button');
      await page.until('named("What is what on this page Each word in one line")');
      // It comes first, so that nobody has to look for it.
      expect(await page.evaluate('document.querySelector(".roadie-talk button").innerText')).toMatch(/^What is what on this page/);
      await page.evaluate('named("What is what on this page Each word in one line").click()').then(page.rest);
      expect((await help())?.page).toBe('What is what');
      expect(await page.evaluate('[...document.querySelectorAll(".sheet a")].map((e) => e.href)')).toEqual(['https://getroadie.cloud/guide/play-and-change-sounds/']);
      await page.press('Ask Roadie');
      expect(await help()).toBe(null);
      expect(await page.evaluate('document.activeElement.matches(".side-panel textarea, .side-panel input")')).toBe(true);
      await openSheet('songs');
      await page.evaluate(`${rowOf('What is what')}.click()`).then(page.rest);
      expect((await help())?.page).toBe('What is what');
    });

    it('says the same as the tips under a mouse', async () => {
      await start();
      // What Capture does is said once there is something to keep.
      await page.evaluate(`studio.touchOn(1, 60, 90); new Promise((done) => setTimeout(done, 200)).then(() => studio.touchOff(1))`);
      await page.until('studio.view.canCapture', 5000);
      const tips = await page.evaluate<string[]>(`[...document.querySelectorAll('.top-bar [title], .second-row [title]')].map((e) => (e.ariaLabel ?? e.innerText).trim().split('\\n')[0] + ': ' + e.title)`);
      await page.key('?');
      await page.press('What is what');
      const lines = await page.evaluate<string[]>(`[...document.querySelectorAll('.sheet section')].at(-1).querySelectorAll('dt').values().map((e) => e.innerText.trim() + ': ' + e.nextElementSibling.innerText).toArray()`);
      expect(lines.map((line) => line.split(':')[0])).toEqual(['Capture', 'Cycle', 'Click', 'Main', 'Showroom', 'Layout', 'Tuner', 'Session', 'Roadie']);
      expect(lines.filter((line) => !tips.some((tip) => tip === line || tip === `${line} (S)`))).toEqual([]);
    });

    it('stands in the menu of a phone', async () => {
      page = await look.home({ size: [390, 844] });
      await page.press('Menu');
      await page.evaluate(`${rowOf('Help')}.click()`).then(page.rest);
      expect((await help())?.page).toBe('What is what');
      expect(await page.evaluate('document.querySelectorAll(".sheet").length')).toBe(1);
    });
  });
});
