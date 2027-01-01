/**
 * What guests of a live session meet: the door, the people around them, and the page of a guest on a phone. The host is
 * a pretend one in this process:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import type { JamPlayer, JamSettings, JamTransport } from '../../src/core/jam/messages';
import { PretendHost, SECRET } from '../jam-host';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const PHONE: Size = [390, 844];
const LANDSCAPE: Size = [844, 390];
const NARROW: Size = [320, 640];
const PHONES: [string, Size][] = [['a phone', PHONE], ['a phone on its side', LANDSCAPE], ['a small phone', NARROW]];
const TABLET: Size = [820, 1180];
const SMALL: Size = [1180, 720];
const DESK: Size = [1536, 864];
const SIZES: [string, Size][] = [...PHONES, ['a tablet', TABLET], ['a small window', SMALL], ['a desk', DESK]];

const ABOUT_SESSIONS = 'https://getroadie.cloud/guide/live-sessions/';
const SETTINGS: JamSettings = { rights: 'play', everyoneTransport: false, timing: 'auto' };

/** In the page. `isInside`: it is whole within the window. `isFree`: and nothing that a finger would hit lies over its middle. */
const HELP = `
  window.isInside = (e) => {
    if (!e?.getClientRects().length) return false;
    const { left, top, right, bottom } = e.getBoundingClientRect();
    return left >= -0.5 && top >= -0.5 && right <= innerWidth + 0.5 && bottom <= innerHeight + 0.5;
  };
  window.isFree = (e) => {
    if (!isInside(e)) return false;
    const { left, top, right, bottom } = e.getBoundingClientRect();
    const over = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
    return e.contains(over) || Boolean(over?.contains(e));
  };
  // Lines that stand closer than the letters are high count as higher than they look.
  window.isWhole = (e) => isFree(e) && e.scrollWidth <= e.clientWidth + 1
    && e.scrollHeight <= e.clientHeight + Math.max(2, 0.1 * parseFloat(getComputedStyle(e).fontSize));
  window.cutShort = (selector) => [...document.querySelectorAll(selector)].filter((e) => !isWhole(e))
    .map((e) => [e.innerText, isInside(e), isFree(e), e.scrollWidth - e.clientWidth, e.scrollHeight - e.clientHeight].join(' | '));
  // Help at the foot of the list of people, once it has been scrolled there.
  window.helpOf = (words) => {
    const help = [...document.querySelectorAll('.people-list :is(a, button)')].find((e) => e.innerText.trim() === words);
    if (!help) return null;
    help.scrollIntoView({ block: 'nearest' });
    return { to: help.href, tab: help.target, large: help.offsetHeight >= 48, free: isWhole(help) };
  };
  window.boxOf = (e) => { const { left, top, right, bottom } = e.getBoundingClientRect(); return { left, top, right, bottom }; };
  window.darkScreen = () => document.querySelector('.dark-screen[data-open]');
  window.announced = () => [...document.querySelectorAll('main [role=status]')].map((e) => e.innerText.replace(/\\s+/g, ' ').trim()).filter(Boolean);
  window.said = (words) => [...document.querySelectorAll('[role=status]')].some((e) => e.innerText.replace(/\\s+/g, ' ').includes(words));
  window.button = (words) => [...document.querySelectorAll('button')]
    .find((one) => one.getClientRects().length && [one.ariaLabel, one.innerText?.trim()].includes(words));
  // The line of people as one sees it: the letters in the rings, the names that can be read, and who does not fit.
  window.lineOfPeople = () => {
    const line = document.querySelector('.people');
    const end = Math.min(line.getBoundingClientRect().right, document.querySelector('.leave-button').getBoundingClientRect().left);
    const isSeen = (e) => e && getComputedStyle(e).visibility === 'visible';
    const seen = [...line.querySelectorAll('.person, .people-more')].filter(isSeen);
    return {
      letters: seen.map((e) => e.querySelector('.player-dot')?.innerText).filter(Boolean).join(''),
      names: seen.map((e) => e.querySelector('b')).filter(isSeen).map((e) => e.innerText),
      more: line.querySelector('.people-more')?.innerText ?? '',
      cut: seen.filter((e) => e.getBoundingClientRect().right > end + 0.5).length,
    };
  };
  // Empty rows of pixels at the foot of the neck, and how much of the row above them is ink.
  window.footOfNeck = () => {
    const canvas = document.querySelector('canvas.neck');
    const { width, height } = canvas;
    const { data } = canvas.getContext('2d').getImageData(0, 0, width, height);
    const ink = (y) => { let n = 0; for (let x = 0; x < width; x++) n += data[(y * width + x) * 4 + 3] > 40 ? 1 : 0; return n; };
    let y = height - 1;
    while (y > 0 && !ink(y)) y--;
    const scale = height / canvas.clientHeight;
    return { free: (height - 1 - y) / scale + innerHeight - canvas.getBoundingClientRect().bottom, ink: ink(y) / width };
  };
`;
/** What a session of eight looks like, besides the host and the guest. */
const CROWD = ['Bo', 'Chioma', 'Dee', 'Emil', 'Fatou', 'Gustav'].map((name) => ({ name }));

describe.skipIf(!browserPath)('a guest of a session, in a real browser', () => {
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

  /** The song of the host does something. */
  const song = (host: PretendHost, state: JamTransport['state'], tick = 0) => {
    host.transport = { ...host.transport, state, tick, at: host.now(), run: host.transport.run + 1 };
    host.say({ type: 'transport', transport: host.transport });
  };
  const people = (host: PretendHost, others: Partial<JamPlayer>[] = [], settings: Partial<JamSettings> = {}) =>
    host.say({
      type: 'players',
      players: [host.host, host.me, ...others.map((other, i) => ({ ...host.me, id: i + 3, track: null, ...other }))],
      settings: { ...SETTINGS, ...settings },
    });

  /** Somebody who was let in, on a phone. */
  const onPhone = async (size: Size, me: Partial<JamPlayer> = {}, settings: Partial<JamSettings> = {}, plain = false): Promise<PretendHost> => {
    const host = new PretendHost();
    host.me = { ...host.me, ...me };
    page = await look.guest({ host, plain });
    await page.evaluate(HELP);
    await page.size(...size);
    await page.until('document.querySelector(".pocket")');
    if (Object.keys(settings).length > 0) people(host, [], settings);
    await page.rest();
    return host;
  };
  const wishes = (host: PretendHost) => host.of('wish').map(({ action }) => action.type);
  /** That the screen may go dark is said whole, on nothing that is pressed, and moves nothing. Then it is read. */
  const warning = async () => {
    await page.until('darkScreen()', 4000);
    const places = () => page.evaluate<unknown[]>(`[...document.querySelectorAll('.pocket :is(button, canvas, h1, p, [role=slider])')]
      .filter((e) => e.getClientRects().length && !e.closest('.dark-screen'))
      .map((e) => ({ what: e.ariaLabel ?? (e.innerText || e.tagName), ...boxOf(e) }))`);
    const at = await places();
    const { words, outside, under } = await page.evaluate<{ words: string; outside: string[]; under: string[] }>(`(() => {
      const strip = darkScreen();
      const { left, top, right, bottom } = boxOf(strip);
      return {
        words: strip.querySelector('[role=status]').innerText,
        outside: [...cutShort('.dark-screen[data-open] :is([role=status], button)'), ...(isInside(strip) ? [] : ['the strip'])],
        // On its side it stands where the people are, whose list can wait. Nobody comes to it by the keyboard either.
        under: [...document.querySelectorAll('.pocket :is(button, canvas, h1, [role=slider])')].filter((e) => {
          if (!e.checkVisibility({ visibilityProperty: true }) || strip.contains(e)) return false;
          const box = boxOf(e);
          return Math.min(right, box.right) - Math.max(left, box.left) > 0.5 && Math.min(bottom, box.bottom) - Math.max(top, box.top) > 0.5;
        }).map((e) => e.ariaLabel ?? (e.innerText || e.tagName)),
      };
    })()`);
    expect(words).toContain('This screen may go dark during a song.');
    expect(outside).toEqual([]);
    expect(under).toEqual([]);
    await page.press('Got it');
    expect(await page.evaluate('Boolean(darkScreen())')).toBe(false);
    expect(await places()).toEqual(at);
    expect(await page.evaluate('isFree(document.querySelector(".people"))')).toBe(true);
  };

  describe.each(PHONES)('on %s', (_, size) => {
    it('says whether the song stands, counts in, plays or records, so that it is read aloud when it changes', async () => {
      const host = await onPhone(size);
      const says = (word: string) => page.until(`announced().includes(${JSON.stringify(word)})`, 5000);
      await says('Stopped');
      song(host, 'playing');
      await says('Playing');
      song(host, 'countIn');
      await says('Counting in');
      song(host, 'recording');
      await says('Recording');
      song(host, 'stopped');
      await says('Stopped');
    }, 60_000);

    it('says where the song is, large enough to be read from the stool', async () => {
      const host = await onPhone(size);
      song(host, 'stopped', 8 * 3840 + 960);
      await page.until('document.querySelector("main [role=timer]")?.innerText === "9.2"', 5000);
      const { height, free, spoken } = await page.evaluate<{ height: number; free: boolean; spoken: string[] }>(`(() => {
        const place = document.querySelector('main [role=timer]');
        return { height: parseFloat(getComputedStyle(place).fontSize) * 0.7, free: isFree(place), spoken: announced() };
      })()`);
      expect(free).toBe(true);
      // A figure of 32 px is about 5 mm high, which is three times what sharp eyes need at 1.5 metres.
      expect(height).toBeGreaterThanOrEqual(size === LANDSCAPE ? 32 : 56);
      // Read aloud it would never stop.
      expect(spoken.join()).not.toContain('9.2');
    }, 60_000);

    it('counts the beats before a recording in large figures, and the neck and the way out stay', async () => {
      const host = await onPhone(size, { rights: 'change' }, { everyoneTransport: true });
      song(host, 'countIn');
      await page.until('/^[1-4]$/.test(document.querySelector("main .count")?.innerText)', 5000);
      // Touches go through it, so it can lie over the strings.
      const count = await page.evaluate<{ height: number; whole: boolean }>(`(() => {
        const count = document.querySelector('main .count');
        return { height: parseFloat(getComputedStyle(count).fontSize) * 0.7, whole: isInside(count) };
      })()`);
      expect(count.whole).toBe(true);
      expect(count.height).toBeGreaterThanOrEqual(100);
      expect(await page.evaluate('isFree(button("Stop")) && isFree(button("Leave"))')).toBe(true);
      expect(await page.evaluate('isFree(document.querySelector(".surface canvas"))')).toBe(true);
    }, 60_000);

    it('has Play for those who may start and stop, Record for those who may record, and neither for others', async () => {
      const host = await onPhone(size);
      const has = () => page.evaluate<string[]>(`['Back to the start', 'Play', 'Record'].filter((words) => isFree(button(words)))`);
      expect(await has()).toEqual([]);
      people(host, [], { everyoneTransport: true });
      await page.until('button("Play")', 5000);
      expect(await has()).toEqual(['Back to the start', 'Play']);
      await page.press('Play');
      await expect.poll(() => wishes(host)).toContain('playStop');

      host.me = { ...host.me, rights: 'change' };
      people(host, [], { everyoneTransport: true });
      await page.until('button("Record")', 5000);
      await page.press('Record');
      await expect.poll(() => wishes(host)).toContain('toggleRecord');
      // For somebody who does not look: 64 px each way.
      const sizes = await page.evaluate<number[]>(`['Back to the start', 'Record'].flatMap((words) => {
        const { width, height } = button(words).getBoundingClientRect();
        return [width, height];
      })`);
      expect(Math.min(...sizes)).toBeGreaterThanOrEqual(64);
    }, 60_000);

    it('shows the host and how many there are, however long the own name is', async () => {
      const host = await onPhone(size, { name: 'Maximiliane von Hohenste' });
      people(host, CROWD, { everyoneTransport: true });
      await page.until('/^8 people/.test(document.querySelector(".people")?.ariaLabel)', 5000);
      await page.rest();
      const { letters, names, more, cut } = await page.evaluate<{ letters: string; names: string[]; more: string; cut: number }>('lineOfPeople()');
      expect(letters).toMatch(/^MM/);
      expect(names[0]).toBe('Maximiliane von Hohenste');
      expect(letters.length + Number(more)).toBe(8);
      expect(cut).toBe(0);
    }, 60_000);

    it('has a list of people in which every name, sound and connection can be read', async () => {
      const host = await onPhone(size);
      people(host, CROWD);
      await page.until('/^8 people/.test(document.querySelector(".people")?.ariaLabel)', 5000);
      await page.tap('.people');
      await page.until('document.querySelector(".people-list")', 5000);
      const cut = await page.evaluate(`[...document.querySelectorAll('.people-list :is(b > span, small, .person-link)')].filter((e) => {
        e.scrollIntoView({ block: 'nearest' });
        return e.innerText && !isWhole(e);
      }).map((e) => e.innerText)`);
      expect(cut).toEqual([]);
    }, 60_000);

    it('leads from the list of people to the guide, and not to keys that a phone does not have', async () => {
      const host = await onPhone(size);
      people(host, CROWD);
      await page.until('/^8 people/.test(document.querySelector(".people")?.ariaLabel)', 5000);
      await page.tap('.people');
      await page.until('document.querySelector(".people-list")', 5000);
      expect(await page.evaluate('helpOf("How sessions work")')).toEqual({ to: ABOUT_SESSIONS, tab: '_blank', large: true, free: true });
      expect(await page.evaluate('helpOf("Keyboard shortcuts")')).toBe(null);
    }, 60_000);

    it('opens the list of sounds with a tap on the name', async () => {
      const host = await onPhone(size);
      await page.press('Molasses Bass');
      await page.until('document.querySelector("[role=dialog] .sound-tile")', 5000);
      await page.tap('[role=dialog] .sound-tile:not([data-current])');
      await expect.poll(() => wishes(host)).toContain('setPreset');
      // It stays for the next one, and then leads back to the name.
      expect(await page.has('[role=dialog] .sound-tile')).toBe(true);
      await page.key('Escape');
      expect(await page.has('[role=dialog]')).toBe(false);
      expect(await page.evaluate('document.activeElement?.closest("h1") !== null && document.activeElement.innerText !== "Molasses Bass"')).toBe(true);
    }, 60_000);

    it('has a way back to the sound as it was, which moves nothing under the finger', async () => {
      const host = await onPhone(size);
      const track = host.me.track!;
      const own = () => host.project.tracks.find(({ id }) => id === track)!.patch;
      host.do({ type: 'setMacro', track, index: 0, value: 0.93 });
      await page.until(`Math.abs(studio.view.project.tracks.find(({ id }) => id === ${track}).patch.macros[0] - 0.93) < 0.001`, 5000);
      const before = structuredClone(own());
      const places = () => page.evaluate(`['Previous sound', 'Next sound'].map((words) => boxOf(button(words))).concat(boxOf(document.querySelector('.surface')))`);
      const at = await places();
      expect(await page.evaluate('Boolean(button("Back to Molasses Bass"))')).toBe(false);
      await page.press('Next sound');
      await page.press('Next sound');
      await page.until('button("Back to Molasses Bass")', 5000);
      await expect.poll(() => own().id).not.toBe(before.id);
      expect(await places()).toEqual(at);
      expect(await page.evaluate('isFree(button("Back to Molasses Bass"))')).toBe(true);
      await page.press('Back to Molasses Bass');
      await expect.poll(own).toEqual(before);
      await page.until('!button("Back to Molasses Bass")', 5000);
    }, 60_000);

    it('has arrows beside the sound that are found without looking', async () => {
      await onPhone(size);
      const sizes = await page.evaluate<number[]>(`['Previous sound', 'Next sound'].flatMap((words) => {
        const { width, height } = button(words).getBoundingClientRect();
        return [width, height];
      })`);
      expect(Math.min(...sizes)).toBeGreaterThanOrEqual(64);
      expect(await page.evaluate('cutShort(".pocket-sound h1 .button-label")')).toEqual([]);
    }, 60_000);

    it('says whether the MIDI controller has been found, and opens its settings', async () => {
      await onPhone(size);
      // No browser of these tests has one, and nobody answers its question.
      const words = await page.evaluate<string>(`document.querySelector('main [aria-label$="MIDI settings."]')?.ariaLabel`);
      expect(words).toBe('Allow MIDI to play your own instrument. MIDI settings.');
      expect(await page.evaluate(`isWhole(button(${JSON.stringify(words)}))`)).toBe(true);
      await page.press(words);
      expect(await page.text('[role=dialog] h2')).toBe('MIDI controller');
      // They lead to what this page does not have.
      expect(await page.evaluate('Boolean(button("Open the tuner") ?? button("Open the stage controller"))')).toBe(false);
      await page.key('Escape');
      expect(await page.evaluate('document.activeElement?.ariaLabel')).toBe(words);
    }, 60_000);

    it('has no such button where the link brings no MIDI', async () => {
      await onPhone(size, {}, {}, true);
      expect(await page.evaluate(`Boolean(document.querySelector('main [aria-label$="MIDI settings."]'))`)).toBe(false);
    }, 60_000);

    it.each<[string, Partial<JamPlayer>]>([['who plays', {}], ['who listens', { rights: 'listen', track: null }]])(
      'says to somebody %s that the screen may go dark, on nothing that they press, and moves nothing',
      async (_, me) => {
        await onPhone(size, me, {}, true);
        await warning();
      },
      60_000,
    );

    it('lists the keys of a small window, and none of them leads to what it has not', async () => {
      await onPhone(size);
      // The tuner would silence the instrument, and nobody would see why.
      await page.key('t');
      expect(await page.evaluate('studio.view.tuner')).toBe(false);
      await page.key('?');
      await page.until('document.querySelector(".sheet .help-list")', 5000);
      expect(await page.evaluate('[...document.querySelectorAll(".sheet dt")].map((e) => e.innerText)')).toEqual(['K', 'Up, Down', 'N', '?']);
      await page.key('Escape');
      await page.until('!document.querySelector(".sheet")', 5000);
      // A pedal opens it as well, and a window may have been larger.
      await page.evaluate('void studio.openTuner()');
      await page.until('!studio.view.tuner', 5000);
    }, 60_000);

    it('has the whole numbers of the frets', async () => {
      await onPhone(size);
      const { free, ink } = await page.evaluate<{ free: number; ink: number }>('footOfNeck()');
      expect(free).toBeGreaterThanOrEqual(4);
      expect(ink).toBeLessThan(0.1);
    }, 60_000);

    it('tells somebody who listens why it is quiet, and lets them choose how loud it is', async () => {
      const host = await onPhone(size, { rights: 'listen' });
      expect(await page.text('.listening')).toContain('as soon as Mira starts it');
      expect(await page.evaluate('isFree(document.querySelector("main [role=slider][aria-label=Volume]"))')).toBe(true);
      song(host, 'playing');
      await page.until('document.querySelector(".listening").innerText.includes("You hear the song and everybody in it.")', 5000);
      expect(await page.evaluate('isFree(document.querySelector("main [role=timer]"))')).toBe(true);
      expect(await page.evaluate('cutShort(".listening :is(h1, p)")')).toEqual([]);
      expect(await page.evaluate('document.querySelectorAll("main").length')).toBe(1);
    }, 60_000);

    it('and somebody whose device is silent, where the song comes from', async () => {
      await onPhone(size, { rights: 'listen' }, {}, true);
      expect(await page.text('.listening')).toContain("Mira's speakers");
      expect(await page.has('main [role=slider][aria-label=Volume]')).toBe(false);
    }, 60_000);

    it.each([['', false], [', also where the screen may go dark', true]])('says while the connection is gone who is waited for, and nothing that is untrue%s', async (_, plain) => {
      const host = await onPhone(size, {}, {}, plain);
      if (plain) await page.until('darkScreen()', 4000);
      host.reachable = false;
      host.line?.cut();
      await page.until('/Connecting again/.test(document.querySelector(".people-lost")?.innerText)', 5000);
      expect(await page.text('.people-lost')).toContain('Mira');
      expect(await page.evaluate('isWhole(document.querySelector(".people-lost small"))')).toBe(true);
      expect(await page.evaluate('document.querySelector(".people-lost").getBoundingClientRect().right <= button("Leave").getBoundingClientRect().left')).toBe(true);
    }, 60_000);
  });

  describe.each<[string, Size]>([['a tablet', [820, 1180]], ['a small window', [1180, 720]], ['a desk', [1536, 864]]])('on %s', (_, size) => {
    it('takes no room in the line for what is only read aloud', async () => {
      const host = new PretendHost();
      page = await look.guest({ host, size });
      people(host, CROWD);
      await page.until('document.querySelector(".people-news")?.textContent', 5000);
      await page.rest();
      expect(await page.evaluate('((e) => [e.offsetWidth, e.offsetHeight])(document.querySelector(".people-news"))')).toEqual([1, 1]);
      expect(await page.evaluate('((e) => e.scrollWidth - e.clientWidth)(document.querySelector(".second-row"))')).toBeLessThanOrEqual(0);
    }, 60_000);

    it('shows the host and how many there are, however long the own name is', async () => {
      const host = new PretendHost();
      page = await look.guest({ host, size });
      await page.evaluate(HELP);
      people(host, CROWD);
      await page.until('/^8 people/.test(document.querySelector(".people")?.ariaLabel)', 5000);
      await page.rest();
      const short = await page.evaluate<{ letters: string; names: string[]; more: string; cut: number }>('lineOfPeople()');
      expect(short.letters).toMatch(/^AM/);
      expect(short.names[0]).toBe('Ana');
      expect(short.letters.length + Number(short.more)).toBe(8);
      expect(short.cut).toBe(0);
      host.me = { ...host.me, name: 'Maximiliane von Hohenste' };
      people(host, CROWD);
      await page.until('document.querySelector(".people b")?.innerText.startsWith("Maxi")', 5000);
      await page.rest();
      const long = await page.evaluate<{ letters: string; names: string[]; more: string; cut: number }>('lineOfPeople()');
      expect(long.letters).toMatch(/^MM/);
      expect(long.letters.length + Number(long.more)).toBe(8);
      expect(long.cut).toBe(0);
    }, 60_000);

    it('leads from the list of people to the guide and to the keys that work for this guest', async () => {
      const host = new PretendHost();
      page = await look.guest({ host, size });
      await page.evaluate(HELP);
      people(host, CROWD);
      await page.until('/^8 people/.test(document.querySelector(".people")?.ariaLabel)', 5000);
      await page.tap('.people');
      await page.until('document.querySelector(".people-list")', 5000);
      expect(await page.evaluate('helpOf("How sessions work")')).toEqual({ to: ABOUT_SESSIONS, tab: '_blank', large: true, free: true });
      expect(await page.evaluate('helpOf("Help")')).toMatchObject({ large: true, free: true });
      await page.press('Help');
      await page.until('document.querySelector(".sheet .help-list")', 5000);
      await page.press('Keyboard shortcuts');
      await page.until('document.querySelector(".sheet .help-list")', 5000);
      // One panel at a time, in the window, and it has the focus.
      const { panels, inside, focused, keys, does } = await page.evaluate<{ panels: number; inside: boolean; focused: boolean; keys: string[]; does: string[] }>(`(() => {
        const [panel, ...others] = document.querySelectorAll('.sheet, .popover');
        return {
          panels: 1 + others.length, inside: isInside(panel), focused: panel.contains(document.activeElement),
          keys: [...panel.querySelectorAll('dt')].map((e) => e.innerText), does: [...panel.querySelectorAll('dd')].map((e) => e.innerText),
        };
      })()`);
      expect({ panels, inside, focused }).toEqual({ panels: 1, inside: true, focused: true });
      expect(keys).toEqual([
        'K', '1, 2, 3', '1 to 6', 'T', 'Up, Down', 'N', '?',
        'Left, Right', 'Ctrl + D', 'Delete', 'Enter', 'Escape',
        'Left, Right', 'Up, Down', 'Shift + Up, Down', 'Shift + Left, Right', '+, -', 'Enter', 'Ctrl + A', 'Delete', 'Escape',
      ]);
      expect(does[keys.indexOf('N')]).toBe('Letters play notes, on or off');
      // In a low window the last of them are scrolled to.
      const lost = `[...document.querySelectorAll('.sheet :is(dt, dd)')].filter((e) => (e.scrollIntoView({ block: 'nearest' }), !isWhole(e))).map((e) => e.innerText)`;
      expect(await page.evaluate(lost)).toEqual([]);
      // Escape leads back to the line of people.
      await page.key('Escape');
      await page.until('!document.querySelector(".sheet")', 5000);
      expect(await page.evaluate('document.activeElement === document.querySelector(".people")')).toBe(true);
    }, 60_000);

    it('can be read to its end what a lost connection means', async () => {
      const host = new PretendHost();
      page = await look.guest({ host, size });
      await page.evaluate(HELP);
      host.reachable = false;
      host.line?.cut();
      await page.until('document.querySelector(".people-lost small")', 5000);
      for (const width of size[0] === 1536 ? [1536, 1440, 1400] : [size[0]]) {
        await page.size(width, size[1]);
        expect(await page.evaluate('isWhole(document.querySelector(".people-lost small"))'), `${width} px`).toBe(true);
      }
      expect(await page.text('.people-lost')).toMatch(/until Mira is back\.$/);
      // The song stands.
      expect(await page.text('.people-lost')).not.toContain('plays on');
    }, 60_000);
  });

  describe('at the door', () => {
    interface Arrival {
      size?: Size;
      plain?: boolean;
      /** What the link says about the host. */
      from?: string;
      host?: PretendHost;
    }
    /** Somebody who has just opened the link. */
    const arrive = async ({ size = DESK, plain, from = 'Mira', host = new PretendHost() }: Arrival = {}): Promise<PretendHost> => {
      page = await look.guest({ host, plain });
      host.welcoming = false;
      await page.evaluate(`sessionStorage.clear(); location.hash = ${JSON.stringify(`#join=${SECRET}&from=${encodeURIComponent(from)}`)}; location.reload()`).catch(() => {});
      await page.until('document.querySelector(".door input") && !studio.jam.name');
      host.heard.length = 0;
      await page.evaluate(HELP);
      await page.size(...size);
      return host;
    };
    /** The page is loaded anew, and what it is asked afterwards needs the helpers. */
    const reload = async () => {
      await page.evaluate('window.isOld = true; location.reload()').catch(() => {});
      await page.until('!window.isOld && document.querySelector(".door h1")');
      await page.evaluate(HELP);
    };
    /** And has pressed Join. */
    const knock = async (options: Arrival = {}): Promise<PretendHost> => {
      const host = await arrive(options);
      await page.type('Ana');
      await page.key('Enter');
      await page.until('studio.jam.state === "waiting"');
      await expect.poll(() => host.of('hello').length).toBe(1);
      await page.rest();
      return host;
    };
    const letIn = async (host: PretendHost) => {
      host.letIn();
      await page.until('studio.jam.state === "joined" && !document.querySelector("main.door")');
      await page.rest();
    };
    const close = (host: PretendHost, why: string, text = 'The host says not now.') => host.say({ type: 'closed', why, text, comeBack: false });
    const heading = () => page.text('.door h1');
    const focused = () => page.evaluate<string>('document.activeElement.tagName + " " + (document.activeElement.innerText || document.activeElement.ariaLabel || "").trim()');
    const roles = () => page.evaluate<[string, boolean][]>(`[...document.querySelectorAll('.door [role=radio]')].map((e) => [e.querySelector('b').innerText, e.ariaChecked === 'true'])`);
    const tab = async (isBack = false) => {
      const event = { key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9, modifiers: isBack ? 8 : 0 };
      await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...event });
      await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
      await page.rest();
    };

    it.each(SIZES)('has two answers on %s, with lamps that can be seen, and the first one is chosen', async (_, size) => {
      await arrive({ size });
      expect(await roles()).toEqual([['Join as a player', true], ['Connect as a controller', false]]);
      const lamps = await page.evaluate<{ left: number; right: number; text: number }[]>(`[...document.querySelectorAll('.door [role=radio]')].map((e) => {
        const { left, right } = e.querySelector('.lamp').getBoundingClientRect();
        return { left, right, text: e.querySelector('b').getBoundingClientRect().left };
      })`);
      const label = await page.evaluate<number>('document.querySelector(".door label").getBoundingClientRect().left');
      for (const { left, right, text } of lamps) {
        expect(left).toBeGreaterThanOrEqual(8);
        expect(right - left).toBeGreaterThanOrEqual(12);
        expect(text - right).toBeGreaterThanOrEqual(8);
      }
      // In line with everything else.
      expect(Math.abs(lamps[0]!.left - label)).toBeLessThan(1.5);
      const height = await page.evaluate<number>('Math.min(...[...document.querySelectorAll(".door [role=radio]")].map((e) => e.offsetHeight))');
      expect(height).toBeGreaterThanOrEqual(48);
    }, 60_000);

    it('changes with the answer what there is to press, and not who invites', async () => {
      const host = await arrive({ size: PHONE });
      expect(await page.text('.door-hint')).toMatch(/If the browser asks about MIDI devices, choose Allow\./);
      await page.type('Ana');
      await page.press('Join');
      await page.until('studio.jam.state === "waiting"');
      await new Promise((resolve) => setTimeout(resolve, 700));
      await page.press('Never mind');
      await page.until('document.querySelector(".door [role=radio]")');
      await page.tap('.door-controller [role=radio]');
      expect(await roles()).toEqual([['Join as a player', false], ['Connect as a controller', true]]);
      expect(await heading()).toBe('Mira invites you to play');
      // A silent device is asked about nothing.
      expect(await page.has('.door-hint')).toBe(false);
      host.heard.length = 0;
      await page.press('Connect');
      await expect.poll(() => host.of('hello')).toHaveLength(1);
      expect(host.of('hello')[0]).toMatchObject({ name: 'Ana', controller: true, makesSound: false });
    }, 60_000);

    it.each([
      ['Anywhere', false, 'You hear everybody in this browser.'],
      ['Same Wi-Fi', true, "This device stays silent. You hear everything through Mira's speakers."],
    ])('says beforehand on an "%s" link where the sound will be', async (_, plain, words) => {
      await arrive({ size: PHONE, plain });
      expect(await page.text('.door [role=radio]')).toContain(words);
      expect(await page.has('.door-hint')).toBe(!plain);
    }, 60_000);

    it('answers when there is no name yet, and goes on when there is', async () => {
      const host = await arrive({ size: PHONE });
      await page.key('Enter');
      expect(await page.evaluate('said("Type a name first.")')).toBe(true);
      expect(await page.evaluate('document.activeElement.matches(".door input") && document.activeElement.ariaInvalid === "true"')).toBe(true);
      await page.press('Join');
      expect(await page.evaluate('document.activeElement.matches(".door input")')).toBe(true);
      expect(host.of('hello')).toEqual([]);
      await page.type('Ana');
      expect(await page.evaluate('said("Type a name first.")')).toBe(false);
      await page.key('Enter');
      await expect.poll(() => host.of('hello').length).toBe(1);
    }, 60_000);

    it('asks again by itself, for the same person, after "Reload the page"', async () => {
      const host = await arrive({ size: PHONE });
      await page.type('Ana');
      await page.tap('.door-controller [role=radio]');
      await page.press('Connect');
      await expect.poll(() => host.of('hello')).toHaveLength(1);
      close(host, 'otherVersion', 'This page belongs to another version of Roadie. Reload it.');
      await page.until('button("Reload the page")');
      await page.press('Reload the page');
      await expect.poll(() => host.of('hello'), { timeout: 20_000 }).toHaveLength(2);
      expect(host.of('hello')[1]).toMatchObject({ secret: SECRET, name: 'Ana', controller: true });
      await page.until('document.querySelector(".door h1")?.innerText === "Waiting for Mira to let this controller in"');
      expect(await page.evaluate('location.href + JSON.stringify([{ ...sessionStorage }, { ...localStorage }])')).not.toContain(SECRET);
    }, 60_000);

    it.each<[string, Size, number]>([
      ['a tablet', TABLET, 320], ['a small tablet', [768, 1024], 320], ['a phone', PHONE, 176], ['a phone on its side', LANDSCAPE, 176],
      ['a small phone', NARROW, 176], ['1280 x 1024 at 400%', [320, 256], 176], ['1536 x 864 at 400%', [384, 216], 176],
    ])('has a field on %s in which a name can be read', async (_, size, least) => {
      await arrive({ size, from: 'Bartholomew Featherstone' });
      await page.type('Bartholomew');
      const seen = await page.evaluate<{ field: number; cutOff: number; sideways: number; broken: string[] }>(`(() => {
        const door = document.querySelector('.door');
        const words = document.createTreeWalker(document.querySelector('.door h1'), NodeFilter.SHOW_TEXT);
        const broken = [];
        while (words.nextNode()) {
          for (const { index, 0: word } of words.currentNode.data.matchAll(/\\S+/g)) {
            const range = new Range();
            range.setStart(words.currentNode, index);
            range.setEnd(words.currentNode, index + word.length);
            if (new Set([...range.getClientRects()].map(({ top }) => Math.round(top))).size > 1) broken.push(word);
          }
        }
        const field = document.querySelector('.door input');
        return { field: field.offsetWidth, cutOff: field.scrollWidth - field.clientWidth, sideways: door.scrollWidth - door.clientWidth, broken };
      })()`);
      expect(seen.field).toBeGreaterThanOrEqual(least);
      expect(seen.cutOff).toBe(0);
      expect(seen.sideways).toBeLessThanOrEqual(0);
      if (size[0] >= 390) expect(seen.broken).toEqual([]);
    }, 60_000);

    it('is whole on a phone, upright and on its side', async () => {
      const host = await arrive({ size: PHONE });
      const outOfSight = () => page.evaluate<number>('(() => { const door = document.querySelector(".door"); return door.scrollHeight - door.clientHeight; })()');
      const isBeside = () => page.evaluate<boolean>(`(() => {
        const [field, button] = ['input', '[type=submit]'].map((one) => document.querySelector('.door ' + one).getBoundingClientRect());
        return Math.abs(field.top - button.top) < 4;
      })()`);
      expect(await page.has('.door-hint')).toBe(true);
      expect(await outOfSight()).toBe(0);
      expect(await isBeside()).toBe(true);
      await page.size(...LANDSCAPE);
      await page.rest();
      expect(await outOfSight()).toBe(0);
      // The same page with another word on its button.
      await page.size(...PHONE);
      await page.type('Ana');
      await page.key('Enter');
      await page.until('studio.jam.state === "waiting"');
      close(host, 'notNow');
      await page.until('studio.jam.state === "refused"');
      await page.rest();
      expect(await outOfSight()).toBe(0);
      expect(await isBeside()).toBe(true);
    }, 60_000);

    it.each(SIZES)('never has the strings run through words on %s', async (_, size) => {
      const host = await arrive({ size, from: 'Bartholomew Featherston' });
      const crossed = () => page.evaluate<string[]>(`(() => {
        const texts = [...document.querySelectorAll('.door-page :is(h1, p, b, small, label, button, a, input)')].filter((e) => e.getClientRects().length && (e.innerText || e.value !== undefined));
        const foot = Math.max(...texts.map((e) => e.getBoundingClientRect().bottom));
        return [...document.querySelectorAll('.start-strings line')].filter((e) => e.getClientRects().length).map((e) => e.getBoundingClientRect().top)
          .filter((top) => top < foot).map((top) => top + ' is above ' + foot);
      })()`);
      expect(await crossed()).toEqual([]);
      await page.type('Ana');
      await page.key('Enter');
      await page.until('studio.jam.state === "waiting"');
      expect(await crossed()).toEqual([]);
      close(host, 'notNow');
      await page.until('studio.jam.state === "refused"');
      expect(await crossed()).toEqual([]);
    }, 60_000);

    it('says at each step what happened, to the keyboard, in the title of the tab and aloud', async () => {
      const host = await knock();
      expect(await focused()).toBe('H1 Waiting for Mira to let you in');
      expect(await page.evaluate('document.title')).toBe('Waiting for Mira to let you in – Roadie');
      await letIn(host);
      expect(await focused()).toMatch(/^H1 \S/);
      expect(await page.evaluate('document.activeElement.closest("main") !== null')).toBe(true);
      expect(await page.evaluate('document.title')).toBe("Mira's song – Roadie");
      await page.until(`said("You are in Mira's song. You can play.")`, 5000);

      host.reachable = false;
      host.line?.cut();
      await page.until('said("Connecting again. Nothing can be changed until Mira is back.")', 5000);
      host.reachable = true;
      await page.until(`said("You are in Mira's song. You can play.")`, 15_000);

      close(host, 'sessionEnded', 'The host has ended the session.');
      await page.until('document.querySelector("main.door h1")');
      await page.rest();
      expect(await focused()).toBe('H1 The session is over');
      expect(await page.evaluate('document.title')).toBe('The session is over – Roadie');
    }, 60_000);

    it('and the same on a phone', async () => {
      const host = await knock({ size: PHONE });
      await letIn(host);
      expect(await focused()).toBe('H1 Molasses Bass');
      await page.until(`said("You are in Mira's song. You can play.")`, 5000);
    }, 60_000);

    it.each([['a phone', PHONE], ['a phone on its side', LANDSCAPE]] as [string, Size][])('says on %s after a while how quiet a knock is, without moving anything', async (_, size) => {
      await knock({ size });
      expect(await page.text('.door-words p')).toBe('You asked as Ana. Keep this page open, it goes on by itself.');
      expect(await page.has('[role=timer]')).toBe(false);
      const before = await page.evaluate('boxOf(button("Never mind"))');
      await page.evaluate('(() => { const now = Date.now.bind(Date); Date.now = () => now() + 61_000; })()');
      await page.until('said("Mira sees only a quiet note on the screen. If nothing happens, send a message.")', 5000);
      expect(await page.text('[role=timer]')).toMatch(/^Waiting for 1:0\d$/);
      expect(await page.evaluate('boxOf(button("Never mind"))')).toEqual(before);
    }, 60_000);

    it('says while waiting that nobody can be asked, and tries again at once when told to', async () => {
      const host = await knock({ size: PHONE });
      host.reachable = false;
      host.line?.cut();
      await page.until(`document.querySelector('.door h1').innerText === "Trying to reach Mira's computer again"`, 5000);
      expect(await page.evaluate('isFree(button("Try now")) && isFree(button("Never mind"))')).toBe(true);
      // Between two attempts, which are seconds apart by then.
      await new Promise((resolve) => setTimeout(resolve, 3500));
      host.reachable = true;
      await page.press('Try now');
      await page.until('document.querySelector(".door h1").innerText === "Waiting for Mira to let you in"', 1500);
      expect(host.of('hello')).toHaveLength(2);
    }, 60_000);

    it('does not take a second tap on what was there before for "Never mind"', async () => {
      const host = await knock({ size: PHONE });
      const state = () => page.evaluate<string>('studio.jam.state');
      /**
       * Where lines break, and so what comes up where, is a matter of the host's name. Both taps come from within the page,
       * where a busy computer cannot come between them.
       */
      const twice = (words: string) => page.evaluate(`(async () => {
        button('${words}').focus();
        button('${words}').click();
        while (!button('Never mind')) await new Promise(requestAnimationFrame);
        button('Never mind').click();
      })()`);
      close(host, 'notNow');
      await page.until('button("Ask again")');
      await twice('Ask again');
      expect(await state()).toBe('waiting');

      host.reachable = false;
      host.line?.cut();
      await page.until('button("Try now")');
      host.reachable = true;
      await twice('Try now');
      expect(await state()).toBe('waiting');
      await page.until('document.querySelector(".door h1").innerText === "Waiting for Mira to let you in"', 5000);
      expect(await focused()).toBe('H1 Waiting for Mira to let you in');

      // A moment later it means what it says.
      await new Promise((resolve) => setTimeout(resolve, 700));
      await page.press('Never mind');
      expect(await state()).toBe('naming');
    }, 60_000);

    it('says after a reload in the middle of a session that the place is kept, and asks before it is given up', async () => {
      const host = new PretendHost();
      page = await look.guest({ host });
      await page.size(...PHONE);
      host.reachable = false;
      await reload();
      expect(await heading()).toBe('Connecting again');
      expect(await page.text('.door-words p')).toContain('Your place is kept for ten minutes.');
      expect(await page.evaluate('document.title')).toBe('Connecting again – Roadie');
      await page.press('Leave the session');
      expect(await page.text('.leave-question')).toContain('open the link you were sent once more');
      await page.press('Stay');
      expect(await heading()).toBe('Connecting again');
      host.reachable = true;
      await page.press('Try now');
      await page.until('studio.jam.state === "joined"', 1500);

      host.reachable = false;
      await reload();
      await page.press('Leave the session');
      await page.tap('.leave-question .answer');
      await page.until('document.querySelector(".door h1").innerText === "You have left the session"', 5000);
      expect(await page.text('.door-words p')).toMatch(/stays in Mira's song.*To come back, open the link you were sent once more\.$/);
      expect(await page.text('.door-answer')).toBe('Play on by yourself');
    }, 60_000);

    it('lets somebody who was turned away ask as somebody else, or play on alone', async () => {
      const host = await knock({ size: PHONE });
      close(host, 'notNow');
      await page.until('document.querySelector(".door h1").innerText === "Not yet"', 5000);
      expect(await page.text('.door-words p')).toBe('Mira says not now.');
      expect(await page.evaluate('document.querySelector(".door input").value')).toBe('Ana');
      expect((await roles()).length).toBe(2);
      expect(await page.evaluate(`[...document.querySelectorAll('.door a')].map((a) => a.innerText.trim() + ' ' + a.href)`)).toEqual(['Play on by yourself https://getroadie.cloud/play/']);
      await page.tap('.door input');
      await page.type(' from work');
      await page.press('Ask again');
      await expect.poll(() => host.of('hello').at(-1)?.name).toBe('Ana from work');
      expect(await page.text('.door-words p')).toContain('You asked as Ana from work.');
    }, 60_000);

    it('says on "Same Wi-Fi" from when on it can ask again', async () => {
      const host = await knock({ size: PHONE, plain: true });
      close(host, 'notNow');
      await page.until('studio.jam.state === "refused"');
      const first = await page.text('.door-words p');
      expect(first).toMatch(/^Mira says not now\. This device can ask again from \d?\d:\d\d.* on\.$/);
      // Five minutes later the host's computer says no by itself, and the ten minutes are still the first ones.
      await page.evaluate('(() => { const now = Date.now.bind(Date); Date.now = () => now() + 5 * 60_000; })()');
      await page.press('Ask again');
      await page.until('studio.jam.state === "waiting"');
      close(host, 'notNow');
      await page.until('studio.jam.state === "refused"');
      expect(await page.text('.door-words p')).toBe(first);
    }, 60_000);

    it.each([
      ['full', 'The session is full. Eight people can play together.', ['Try again', 'Play on by yourself']],
      ['wrongLink', 'This link does not work any more.', ['Play on by yourself']],
      ['otherVersion', 'This page belongs to another version of Roadie. Reload it.', ['Reload the page', 'Play on by yourself']],
    ])('has a way on after "%s"', async (why, text, ways) => {
      const host = await knock({ size: PHONE });
      close(host, why, text);
      await page.until('studio.jam.state === "refused"');
      const found = await page.evaluate<string[]>(`[...document.querySelectorAll('.door :is(button:not([role]), a)')].filter((e) => e.getClientRects().length).map((e) => e.innerText.trim())`);
      expect(found).toEqual(ways);
    }, 60_000);

    it('has a way back from another window, and one from being taken out', async () => {
      const host = new PretendHost();
      page = await look.guest({ host });
      await page.size(...PHONE);
      close(host, 'movedElsewhere', 'You are in this session in another window now.');
      await page.until('document.querySelector(".door h1")?.innerText === "You are playing in another window"', 5000);
      expect(await page.text('.door-answer')).toBe('Play here instead');
      await page.press('Play here instead');
      await page.until('studio.jam.state === "joined"', 5000);

      host.heard.length = 0;
      close(host, 'removed', 'The host has taken you out of the session.');
      await page.until('document.querySelector(".door h1")?.innerText === "Mira took you out of the session"', 5000);
      // As the other kind of guest, if they like.
      expect(await roles()).toEqual([['Join as a player', true], ['Connect as a controller', false]]);
      await page.press('Ask to come back');
      await expect.poll(() => host.of('hello')).toHaveLength(1);
    }, 60_000);

    it('can be answered with the keyboard alone', async () => {
      const host = await arrive();
      await page.type('Ana');
      await tab();
      expect(await focused()).toBe('BUTTON Join');
      await tab();
      expect(await focused()).toMatch(/^BUTTON Join as a player/);
      const line = () => page.evaluate<string>('getComputedStyle(document.activeElement).outlineStyle');
      expect(await line()).toBe('solid');
      await page.key('ArrowDown');
      expect(await focused()).toMatch(/^BUTTON Connect as a controller/);
      expect((await roles())[1]![1]).toBe(true);
      await tab(true);
      expect(await focused()).toBe('BUTTON Connect');
      await page.key('Enter');
      await expect.poll(() => host.of('hello')).toHaveLength(1);
      expect(host.of('hello')[0]).toMatchObject({ name: 'Ana', controller: true });
      await page.rest();
      expect(await focused()).toBe('H1 Waiting for Mira to let this controller in');
      // It has the focus to be read aloud, and nothing can be done with it.
      expect(await line()).toBe('none');
      await tab();
      expect(await focused()).toBe('BUTTON Never mind');
    }, 60_000);

    it('can be answered with a finger, and made larger with two', async () => {
      const host = await arrive({ size: PHONE });
      const [width, height] = PHONE;
      await page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 2, mobile: true });
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
      await page.rest();
      const fingers = (type: 'touchStart' | 'touchMove' | 'touchEnd', ...touchPoints: { id: number; x: number; y: number }[]) =>
        page.send('Input.dispatchTouchEvent', { type, touchPoints });
      const touch = async (selector: string) => {
        const [x, y] = await page.evaluate<[number, number]>(`(() => {
          const e = document.querySelector(${JSON.stringify(selector)});
          if (!isFree(e)) e.scrollIntoView({ block: 'center' });
          const { left, top, right, bottom } = e.getBoundingClientRect();
          return [(left + right) / 2, (top + bottom) / 2];
        })()`);
        await fingers('touchStart', { id: 0, x, y });
        await fingers('touchEnd');
        await page.rest();
      };
      const scale = () => page.evaluate<number>('visualViewport.scale');
      /** Two fingers that move from one distance to another. */
      const pinch = async (from: number, to: number, y = 200) => {
        const both = (apart: number) => [-1, 1].map((side, id) => ({ id, x: width / 2, y: y + (side * apart) / 2 }));
        await fingers('touchStart', ...both(from));
        for (let step = 1; step <= 12; step++) await fingers('touchMove', ...both(from + ((to - from) * step) / 12));
        await fingers('touchEnd');
        await page.rest();
      };
      await pinch(80, 240);
      expect(await scale()).toBeGreaterThan(1.5);
      await pinch(300, 40);
      expect(await scale()).toBeCloseTo(1, 1);

      await touch('.door input');
      await page.type('Ana');
      await touch('.door-controller [role=radio]');
      expect((await roles())[1]![1]).toBe(true);
      await touch('.door [role=radio]');
      expect((await roles())[0]![1]).toBe(true);
      await touch('.door .answer');
      await expect.poll(() => host.of('hello')).toHaveLength(1);
      expect(host.of('hello')[0]).toMatchObject({ name: 'Ana', makesSound: true });

      // Whoever is let in while it is large can make it smaller again, and then two fingers on the strings only play.
      await pinch(80, 240);
      expect(await scale()).toBeGreaterThan(1.5);
      host.letIn();
      await page.until('document.querySelector(".pocket")', 5000);
      await page.rest();
      await pinch(300, 40);
      expect(await scale()).toBeCloseTo(1, 1);
      const strings = await page.evaluate<number>(`(({ top, bottom }) => (top + bottom) / 2)(document.querySelector('.neck').getBoundingClientRect())`);
      await pinch(20, 120, strings);
      expect(await scale()).toBeCloseTo(1, 1);
    }, 60_000);
  });

  it('has the words of a listener on a tablet under the amp and not squeezed beside it', async () => {
    const host = new PretendHost();
    host.me = { ...host.me, rights: 'listen' };
    page = await look.guest({ host, size: [820, 1180] });
    const { amp, words } = await page.evaluate<Record<'amp' | 'words', { left: number; top: number; right: number; bottom: number }>>(`(() => {
      ${HELP}
      return { amp: boxOf(document.querySelector('.listening .door-amp')), words: boxOf(document.querySelector('.listening h1').parentElement) };
    })()`);
    expect(words.top).toBeGreaterThanOrEqual(amp.bottom);
    expect(words.right - words.left).toBeGreaterThanOrEqual(480);
    for (const { left, right } of [amp, words]) expect(Math.abs((left + right) / 2 - 410)).toBeLessThan(24);
    expect(Math.abs((amp.top + words.bottom) / 2 - 590)).toBeLessThan(200);
  }, 60_000);

  it('says to a listener on a tablet, under the words, that the screen may go dark', async () => {
    const host = new PretendHost();
    host.me = { ...host.me, rights: 'listen' };
    page = await look.guest({ host, plain: true, size: [820, 1180] });
    await page.evaluate(HELP);
    await page.until('darkScreen()', 4000);
    const { words, strip } = await page.evaluate<Record<'words' | 'strip', { left: number; top: number; right: number }>>(
      `({ words: boxOf(document.querySelector('.listening p')), strip: boxOf(darkScreen()) })`,
    );
    expect(strip.top).toBeGreaterThan(words.top);
    expect(Math.abs((strip.left + strip.right) / 2 - 410)).toBeLessThan(24);
    expect(await page.evaluate('isInside(darkScreen())')).toBe(true);
    await page.press('Got it');
    expect(await page.evaluate('Boolean(darkScreen())')).toBe(false);
  }, 60_000);

  // What is left of 1280 x 1024, of 1536 x 864 and of 1920 x 1080 at 400 per cent, and small phones with the bars of their
  // browser. The last figure is how high the neck has to be at the least: the letters of the strings need room, too.
  describe.each<[string, Size, number]>([
    ['320 x 256', [320, 256], 120], ['384 x 216', [384, 216], 120], ['480 x 270', [480, 270], 150], ['568 x 320', [568, 320], 180],
    ['320 x 454', [320, 454], 180], ['320 x 480', [320, 480], 180], ['375 x 553', [375, 553], 200],
  ])('at %s', (_, size, least) => {
    it.each<[string, Partial<JamPlayer>]>([['who plays', {}], ['who listens', { rights: 'listen', track: null }]])(
      'has nothing on top of anything else for somebody %s, and everything within reach',
      async (_, me) => {
        await onPhone(size, me);
        const { over, hidden } = await page.evaluate<{ over: string[]; hidden: string[] }>(`(() => {
          const things = [...document.querySelectorAll('.pocket :is(button, [role=radio], [role=timer], h1, .now-state, .now-song, .listening p)')]
            .filter((e) => e.getClientRects().length && getComputedStyle(e).visibility === 'visible');
          const words = (e) => e.ariaLabel ?? (e.innerText || e.tagName);
          const over = things.flatMap((a, i) => things.slice(i + 1).filter((b) => {
            if (a.contains(b) || b.contains(a)) return false;
            const [p, q] = [boxOf(a), boxOf(b)];
            return Math.max(p.left - q.right, q.left - p.right, p.top - q.bottom, q.top - p.bottom) < -1;
          }).map((b) => words(a) + ' and ' + words(b)));
          const hidden = things.filter((e) => e.matches('button, [role=radio]')).filter((e) => {
            e.scrollIntoView({ block: 'center' });
            return !isFree(e);
          }).map(words);
          return { over, hidden };
        })()`);
        expect(over).toEqual([]);
        expect(hidden).toEqual([]);
        if (!me.rights) expect(await page.evaluate(`document.querySelector('.surface canvas').clientHeight`)).toBeGreaterThanOrEqual(least);
      },
      60_000,
    );

    it('says whole that the screen may go dark', async () => {
      await onPhone(size, {}, {}, true);
      // Where the sound comes from is said first, for a few seconds. There is no other place for it in so low a window.
      await page.until('!document.querySelector(".notice")', 15_000);
      await warning();
    }, 60_000);
  });
});
