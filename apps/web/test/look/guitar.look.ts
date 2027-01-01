/**
 * The sheet for a keyboard, a guitar and pedals, and the import of scores in the song sheet:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { PretendHost } from '../jam-host';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const COMPUTER: Size = [1536, 864];
const PHONE: Size = [390, 844];
const SIDEWAYS: Size = [844, 390];
const NARROW: Size = [320, 640];
const SIZES: [string, Size][] = [
  ['a computer', COMPUTER], ['a small computer', [1180, 720]], ['an upright tablet', [820, 1180]],
  ['a phone', PHONE], ['a phone on its side', SIDEWAYS], ['a narrow phone', NARROW],
];

/** Helpers in the page. `isInSight`: all of it shows in the sheet, without scrolling and clear of the fade at its edges. */
const HELP = `
  window.isInSight = (e) => {
    const body = document.querySelector('.sheet .sheet-body');
    const [box, area] = [e, body].map((one) => one?.getBoundingClientRect());
    const [above, below] = ['--fade-start', '--fade-end'].map((name) => parseFloat(getComputedStyle(body).getPropertyValue(name)));
    return Boolean(box?.width && box.height) && box.top >= area.top + above - 1 && box.bottom <= area.bottom - below + 1 && box.left >= 0 && box.right <= innerWidth;
  };
  window.withWords = (words, among = 'button, a, h3, h4, b') => [...document.querySelectorAll(among)]
    .find((e) => e.getClientRects().length && [e.ariaLabel, e.innerText?.replace(/\\s+/g, ' ').trim()].includes(words));
  window.focused = () => document.activeElement?.ariaLabel ?? document.activeElement?.innerText?.trim();
  /** How strongly it is drawn, whatever it stands in. */
  window.strength = (e) => e ? Number(getComputedStyle(e).opacity) * strength(e.parentElement) : 1;
`;

/** What a page sees on an iPhone, in whichever browser. */
const ON_AN_IPHONE = `
  Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/137.0.7151.79 Mobile/15E148 Safari/604.1' });
  Object.defineProperty(navigator, 'maxTouchPoints', { get: () => 5 });
  delete navigator.requestMIDIAccess;
  delete Navigator.prototype.requestMIDIAccess;
`;

describe.skipIf(!browserPath)('the MIDI controller sheet', () => {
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

  type About = 'guitar' | 'feel' | 'remote' | 'others';
  const showPage = (about: About) => page.tap(`.guitar-pages [data-value=${about}]`);
  /** The sheet over the studio, with this plugged in. */
  const openSheet = async (guitar?: 'jamstik' | 'keyboard' | 'none' | 'busy' | 'denied', size: Size = COMPUTER, about?: About) => {
    page = await look.home({ size, query: guitar && `?guitar=${guitar}` });
    await page.evaluate(HELP);
    if (guitar === 'jamstik') await page.evaluate('guitar.strum([0, 2, 2, 1, 0, 0])');
    if (guitar === 'jamstik') await page.until('studio.status.modeKnown', 5000);
    if (guitar === 'keyboard') await recogniseKeyboard();
    await page.evaluate(`import('/src/ui/frame/state.ts').then((m) => m.sheet.set('guitar'))`);
    await page.until('document.querySelector(".guitar-pages")');
    await page.rest();
    if (about) await showPage(about);
  };
  /** Straight into the pretend input, all on one channel, as a keyboard sends it. */
  const keys = (on: boolean, ...chord: number[]) => page.evaluate(`navigator.requestMIDIAccess().then(({ inputs }) => {
    for (const key of ${JSON.stringify(chord)}) {
      inputs.get('pretend').onmidimessage?.({ data: Uint8Array.from([${on ? 0x90 : 0x80}, key, ${on ? 92 : 0}]), timeStamp: performance.now() });
    }
  })`);
  const recogniseKeyboard = async () => {
    for (const chord of [[60, 64, 67], [57, 60, 64], [65, 69, 72]]) {
      await keys(true, ...chord);
      await page.rest();
      await keys(false, ...chord);
    }
    await page.until('studio.status.modeKnown', 5000);
  };
  const pedal = (number: number) => page.evaluate(`guitar.control(${number}, 127), guitar.control(${number}, 0)`).then(page.rest);
  const input = <T>(name: string) => page.evaluate<T>(`studio.view.input.${name}`);
  /** From here on Enter presses what has the focus. Until somebody uses Tab it takes the song back to its start. */
  const useKeyboard = () => page.key('Tab');
  const isInSight = (words: string) => page.evaluate<boolean>(`isInSight(withWords(${JSON.stringify(words)}))`);
  /** Whether one of them stands above the other. */
  const isBefore = (first: string, then: string) => page.evaluate<boolean>(
    `withWords(${JSON.stringify(first)}).getBoundingClientRect().top < withWords(${JSON.stringify(then)}).getBoundingClientRect().top`);

  it.each(SIZES)('has the names of all pages in sight on %s', async (_, size) => {
    await openSheet('jamstik', size);
    expect(await page.evaluate(`[...document.querySelectorAll('.guitar-pages button')].map((one) => isInSight(one))`)).toEqual([true, true, true, true]);
  }, 60_000);

  it.each(SIZES)('holds every choice, so that no page of it goes sideways, on %s', async (_, size) => {
    await openSheet('jamstik', size);
    for (const about of ['guitar', 'feel', 'remote', 'others'] as const) {
      await showPage(about);
      const beyond = await page.evaluate(`(({ scrollWidth, clientWidth }) => scrollWidth - clientWidth)(document.querySelector('.sheet .sheet-body'))`);
      expect([about, beyond]).toEqual([about, 0]);
    }
  }, 60_000);

  describe('while nothing arrives', () => {
    it.each([['denied', 'Still blocked.'], ['busy', 'Still in use.']] as const)('says that it tries again when it is %s, and what came of it', async (state, outcome) => {
      await openSheet(state);
      for (let time = 0; time < 2; time++) {
        await page.press('Try again');
        expect(await page.text('.connection')).toContain('Trying…');
        await page.until(`document.querySelector('.connection').innerText.includes(${JSON.stringify(outcome)})`, 5000);
        expect(await page.text('.connection')).not.toContain('Trying…');
      }
    }, 60_000);

    it('sends nobody with an iPhone to another browser', async () => {
      page = await look.home({ size: PHONE });
      await page.send('Page.addScriptToEvaluateOnNewDocument', { source: ON_AN_IPHONE });
      await page.evaluate('void (window.leaving = true)');
      await page.send('Page.reload');
      await page.until('!window.leaving && window.studio && document.querySelector(".start-button")');
      expect(await page.text('.start-screen')).toMatch(/with your fingers.*computer or an Android phone/);
      expect(await page.text('.start-screen')).not.toMatch(/Chrome|Edge/);
      await page.tap('.start-button');
      await page.until('!document.querySelector(".start-screen")');
      await page.evaluate(`import('/src/ui/frame/state.ts').then((m) => m.sheet.set('guitar'))`);
      await page.until('document.querySelector(".guitar-pages")');
      expect(await page.text('.connection')).toMatch(/with your fingers.*computer or an Android phone/);
      expect(await page.text('.connection')).not.toMatch(/Chrome|Edge/);
    }, 60_000);

    it('draws no instrument', async () => {
      await openSheet('none');
      expect(await page.evaluate(`document.querySelectorAll('.connection svg').length`)).toBe(0);
    }, 60_000);
  });

  describe('what arrives', () => {
    it('is keys from a keyboard, with their names', async () => {
      await openSheet('keyboard');
      await keys(true, 65, 69, 72);
      await page.until(`/F4.*A4.*C5/.test(document.querySelector('.connection').innerText.replace(/\\s+/g, ' '))`, 5000);
      expect(await page.has('.string-meters')).toBe(false);
      expect(await page.evaluate(`document.querySelectorAll('.key-meters [data-sounds]').length`)).toBe(3);
      await keys(false, 65, 69, 72);
      await page.until(`!document.querySelector('.key-meters [data-sounds]')`, 5000);
    }, 60_000);

    it('is strings from a guitar', async () => {
      await openSheet('jamstik');
      expect(await page.has('.string-meters')).toBe(true);
      expect(await page.has('.key-meters')).toBe(false);
    }, 60_000);

    it('is one plain level before anybody can tell', async () => {
      page = await look.home({ query: '?guitar=keyboard' });
      await page.evaluate(HELP);
      await page.evaluate(`import('/src/ui/frame/state.ts').then((m) => m.sheet.set('guitar'))`);
      await page.until('document.querySelector(".guitar-pages")');
      expect([await page.has('.string-meters'), await page.has('.key-meters')]).toEqual([false, false]);
      // The open high string of a guitar, and just as well a key.
      await keys(true, 64);
      await page.until(`document.querySelector('.connection').innerText.includes('E4')`, 5000);
      expect(await page.evaluate('studio.status.modeKnown')).toBe(false);
    }, 60_000);

    it.each([['jamstik'], ['keyboard']] as const)('leaves the settings in sight when a phone lies on its side (%s)', async (guitar) => {
      await openSheet(guitar, SIDEWAYS);
      expect(await isInSight('MIDI mode')).toBe(true);
      expect(await page.evaluate(`isInSight(document.querySelector('.string-meters, .key-meters'))`)).toBe(true);
    }, 60_000);
  });

  it('chooses how the notes come in with the arrow keys, in words', async () => {
    await openSheet('jamstik');
    const button = `document.querySelector('.guitar-page [aria-haspopup=menu]')`;
    expect(await page.evaluate(`${button}.closest('.setting-row').innerText.replace(/\\s+/g, ' ')`)).toMatch(/MIDI mode.*[Oo]ne channel per note.*Automatic/);
    await useKeyboard();
    await page.evaluate(`${button}.focus()`);
    await page.key('Enter');
    await page.until('document.querySelector("[role=menu]")');
    const rows = await page.evaluate<string[]>(`[...document.querySelectorAll('[role=menuitemradio] b')].map((one) => one.innerText)`);
    expect(rows).toEqual(['Automatic', 'All on one channel', 'One channel per string', 'One channel per note (MPE)']);
    for (let i = 0; i < 2; i++) await page.key('ArrowDown');
    await page.key('Enter');
    expect(await input('mode')).toBe('multi');
    expect(await page.evaluate(`document.activeElement === ${button}`)).toBe(true);
    expect(await page.has('.sheet')).toBe(true);
  }, 60_000);

  it('opens the tuner, also when it is open already', async () => {
    await openSheet('jamstik');
    for (let time = 0; time < 2; time++) {
      await page.press('Open the tuner');
      expect(await page.evaluate('[studio.view.tuner, Boolean(document.querySelector(".sheet"))]')).toEqual([true, false]);
      await page.evaluate(`import('/src/ui/frame/state.ts').then((m) => m.sheet.set('guitar'))`);
      await page.until('document.querySelector(".guitar-pages")');
      await page.rest();
    }
  }, 60_000);

  it('leads to the page of the guide about it', async () => {
    await openSheet('none', PHONE);
    const [href, target, height] = await page.evaluate<[string, string, number]>(`(() => {
      const link = document.querySelector('.guitar-page a');
      return [link?.href, link?.target, link?.getBoundingClientRect().height];
    })()`);
    expect([href, target]).toEqual(['https://getroadie.cloud/guide/connect-a-guitar/', '_blank']);
    expect(height).toBeGreaterThanOrEqual(48);

    // Enter alone would take the song back to its start instead.
    await page.evaluate(`document.querySelector('.guitar-page a').addEventListener('click', (event) => {
      event.preventDefault();
      window.isFollowed = true;
    })`);
    await useKeyboard();
    await page.evaluate(`document.querySelector('.guitar-page a').focus()`);
    await page.key('Enter');
    expect(await page.evaluate('window.isFollowed')).toBe(true);
  }, 60_000);

  it('offers a guest who plays no stage controller that would refuse them', async () => {
    const host = new PretendHost();
    page = await look.guest({ host });
    await page.evaluate(HELP);
    await page.tap('.guitar-button');
    await page.until('document.querySelector(".guitar-pages")');
    expect(await page.text('.guitar-page')).toContain('Open the tuner');
    expect(await page.text('.guitar-page')).not.toMatch(/stage controller|Open controller/i);
  }, 60_000);

  it('leads a guest on a phone to nothing that their page does not have', async () => {
    page = await look.guest();
    await page.evaluate(HELP);
    await page.size(...PHONE);
    await page.until('document.querySelector(".pocket")');
    await page.tap('main [aria-label$="MIDI settings."]');
    await page.until('document.querySelector(".guitar-pages")');
    expect(await page.text('.guitar-page')).toContain('MIDI mode');
    expect(await page.text('.guitar-page')).not.toMatch(/Open the/);
  }, 60_000);

  describe('pedals', () => {
    it.each(SIZES)('come first on %s', async (_, size) => {
      await openSheet('jamstik', size, 'remote');
      expect(await isInSight('Learn Record')).toBe(true);
      expect(await page.evaluate(`withWords('Learn Record').getBoundingClientRect().top
        < document.querySelector('.guitar-page [role=switch]').getBoundingClientRect().top`)).toBe(true);
    }, 60_000);

    it('come without the strings of a guitar once a keyboard was recognised', async () => {
      await openSheet('keyboard', COMPUTER, 'remote');
      expect(await page.text('.guitar-page')).not.toMatch(/fret/i);
    }, 60_000);

    it('are found under four headings, or as the player has arranged them', async () => {
      await openSheet('jamstik', PHONE, 'remote');
      const list = () => page.evaluate<string[][]>(`[...document.querySelectorAll('.learn-buttons')].map((group) => [
        group.getAttribute('aria-labelledby') ? document.getElementById(group.getAttribute('aria-labelledby')).innerText : '',
        ...[...group.querySelectorAll('button')].map((one) => one.innerText.trim())])`);
      const groups = await list();
      expect(groups.map(([name]) => name)).toEqual(['Song', 'Sounds and tracks', 'Pedalboard', 'Sliders']);
      expect(groups[3]).toEqual(['Sliders', ...['Tone', 'Drive', 'Motion', 'Space', 'Echo', 'Sustain'].map((name) => `${name} slider`)]);
      expect(groups.flatMap(([, ...names]) => names)).toHaveLength(25);
      await page.evaluate(`import('/src/ui/frame/workspace.ts').then((m) => m.swapControls(0, 24, 'midi'))`);
      await page.rest();
      const [own, ...others] = await list();
      expect(others).toEqual([]);
      expect([own![1], own!.at(-1)]).toEqual(['Sustain slider', 'Record']);
    }, 60_000);

    it('are written beside what they do, and nothing there looks like a switch', async () => {
      await openSheet('keyboard', PHONE, 'remote');
      expect(await page.evaluate(`document.querySelectorAll('.learn-buttons .lamp').length`)).toBe(0);
      await page.evaluate(`withWords('Learn Echo on or off').scrollIntoView({ block: 'center' })`);
      await page.rest();
      await page.press('Learn Echo on or off');
      await pedal(21);
      expect(await page.evaluate(`withWords('Learn Echo on or off').innerText.replace(/\\s+/g, ' ')`)).toBe('Echo on or off Control 21, channel 1');
      // Still on one line with the name next to it.
      const [taught, other] = await page.evaluate<number[]>(`['Echo', 'Space'].map((name) => {
        const word = document.createRange();
        word.selectNodeContents(withWords('Learn ' + name + ' on or off').querySelector('.button-label').firstChild);
        return word.getBoundingClientRect().top;
      })`);
      expect(taught).toBeCloseTo(other!, 0);
    }, 60_000);

    it.each([['a computer', COMPUTER], ['a phone', PHONE]] as const)('are waited for in sight on %s, until Escape', async (_, size) => {
      await openSheet('keyboard', [...size], 'remote');
      await page.evaluate(`withWords('Learn Sustain slider').scrollIntoView({ block: 'center' })`);
      await page.rest();
      await page.press('Learn Sustain slider');
      expect(await page.evaluate(`(() => {
        const said = [...document.querySelectorAll('.sheet [role=status]')].find((one) => /Press the pedal/.test(one.innerText));
        const box = said?.getBoundingClientRect();
        return Boolean(box) && box.top >= 0 && box.bottom <= innerHeight;
      })()`)).toBe(true);
      await page.evaluate(`withWords('Learn Sustain slider').focus()`);
      await page.key('Escape');
      expect(await page.evaluate('[studio.view.learning, Boolean(document.querySelector(".sheet"))]')).toEqual([null, true]);
      expect(await page.evaluate('focused()')).toBe('Learn Sustain slider');
      await page.press('Learn Sustain slider');
      await page.press('Cancel');
      expect(await page.evaluate('[studio.view.learning, focused()]')).toEqual([null, 'Learn Sustain slider']);
      await page.key('Escape');
      expect(await page.has('.sheet')).toBe(false);
    }, 60_000);

    it('can be taught again right after they were forgotten', async () => {
      await openSheet('keyboard', COMPUTER, 'remote');
      for (const [name, number] of [['Learn Record', 64], ['Learn Undo', 65]] as const) {
        await page.press(name);
        await pedal(number);
      }
      await useKeyboard();
      await page.evaluate(`withWords('Forget sustain pedal, channel 1').focus()`);
      await page.key('Enter');
      expect(await page.evaluate('studio.view.mappings.map(({ command }) => command)')).toEqual(['undo']);
      expect(await page.text('.guitar-page [role=status]')).toContain('Sustain pedal, channel 1 no longer runs Record.');
      expect(await page.evaluate('focused()')).toBe('Teach it again');
      await page.key('Enter');
      expect(await page.evaluate('studio.view.learning')).toBe('record');
      await pedal(64);
      expect(await page.evaluate('studio.view.mappings.length')).toBe(2);
      expect(await page.text('.guitar-page')).not.toContain('no longer runs');
    }, 60_000);
  });

  describe('frets as buttons', () => {
    it.each(SIZES)('can be read on %s, also while they are off', async (_, size) => {
      await openSheet('jamstik', size, 'remote');
      const words = await page.evaluate<[string, number, number][]>(`(() => {
        const names = [...document.querySelectorAll('.guitar-page *')].filter((e) => !e.children.length && !e.closest('.learn-buttons'));
        return ['Leveller', 'Previous sound', 'Play or stop'].map((words) => {
          const e = names.find((one) => one.textContent === words);
          const scale = e?.getScreenCTM?.()?.a ?? 1;
          return [words, e ? parseFloat(getComputedStyle(e).fontSize) * scale : 0, e ? strength(e) : 0];
        });
      })()`);
      for (const [name, pixels, drawn] of words) {
        expect(pixels, name).toBeGreaterThanOrEqual(15);
        expect(drawn, name).toBe(1);
      }
      const end = await page.evaluate<number>(`Math.max(...[...document.querySelectorAll('.guitar-page *:not(svg *)')].map((e) => e.getBoundingClientRect().right))`);
      expect(end).toBeLessThanOrEqual(size[0]);
    }, 60_000);

    it.each([['a phone', PHONE], ['a narrow phone', NARROW]] as const)('have the whole of their lamp on %s', async (_, size) => {
      await openSheet('jamstik', [...size], 'remote');
      const [left, gap] = await page.evaluate<[number, number]>(`(() => {
        const [lamp, words] = ['.lamp', '.row-text'].map((one) => document.querySelector('.guitar-page [role=switch] ' + one).getBoundingClientRect());
        return [lamp.left, words.left - lamp.right];
      })()`);
      expect(left).toBeGreaterThanOrEqual(2);
      expect(gap, 'between the lamp and the words').toBeGreaterThanOrEqual(3);
    }, 60_000);
  });

  describe('tuning and feel', () => {
    it('begins with what a keyboard needs, and with the strings for a guitar', async () => {
      await openSheet('keyboard', PHONE, 'feel');
      expect(await isInSight('Transpose')).toBe(true);
      expect(await isInSight('Feel')).toBe(true);
      expect(await isBefore('Bend range', 'Tuning')).toBe(true);
      await page.close();
      await openSheet('jamstik', PHONE, 'feel');
      expect(await isBefore('Tuning', 'Transpose')).toBe(true);
    }, 60_000);

    it('takes back a setting without touching the song', async () => {
      await openSheet('jamstik', COMPUTER, 'feel');
      await page.evaluate(`studio.dispatch({ type: 'setTempo', bpm: 97 }), studio.dispatch({ type: 'endGesture' })`);
      const usual = await input<number[]>('tuning');
      const next = await page.evaluate<string>('studio.view.undoLabel');
      expect(next).toMatch(/\w/);
      expect(await page.evaluate(`Boolean(withWords('Undo', '.guitar-page button'))`)).toBe(false);
      await page.press('Drop D');
      await page.press('Firm');
      await page.tap('[aria-label="Transpose: more"]');
      await page.tap('[aria-label="Transpose: more"]');
      const undo = async () => {
        await page.evaluate(`withWords('Undo', '.guitar-page button').click()`);
        await page.rest();
      };
      await undo();
      // Two steps of the same thing are one change.
      expect([await input('transpose'), await input('feel')]).toEqual([0, 'firm']);
      await undo();
      expect([await input('feel'), (await input<number[]>('tuning'))[5]]).toEqual(['auto', 38]);
      await undo();
      expect(await input('tuning')).toEqual(usual);
      expect(await page.evaluate(`Boolean(withWords('Undo', '.guitar-page button'))`)).toBe(false);
      expect(await page.evaluate('[studio.view.undoLabel, studio.view.project.tempo]')).toEqual([next, 97]);
    }, 60_000);

    it('goes back to the usual settings of this page, and only of this page', async () => {
      await openSheet('jamstik', PHONE, 'others');
      await page.press('Low string first');
      await showPage('feel');
      expect(await page.evaluate(`Boolean(withWords('Back to the usual settings'))`)).toBe(false);
      await page.press('DADGAD');
      await page.evaluate(`withWords('Back to the usual settings').scrollIntoView({ block: 'center' })`);
      await page.press('Back to the usual settings');
      expect([(await input<number[]>('tuning')), await input('stringOrder')]).toEqual([[64, 59, 55, 50, 45, 40], 'lowFirst']);
      await page.evaluate(`withWords('Undo', '.guitar-page button').click()`);
      expect((await input<number[]>('tuning'))[0]).toBe(62);
    }, 60_000);

    it('claims no order of the strings where all notes come in on one channel', async () => {
      await openSheet('keyboard', COMPUTER, 'others');
      expect(await page.text('.guitar-page')).not.toMatch(/going by what you played/);
      expect(await page.text('.guitar-page')).toMatch(/comes in on one/);
      await page.close();
      await openSheet('jamstik', COMPUTER, 'others');
      expect(await page.text('.guitar-page')).toMatch(/High string first, going by what you played/);
    }, 60_000);

    it.each(['guitar', 'feel', 'others'] as const)('has steppers and menus at the right of their names on a phone too (%s)', async (about) => {
      await openSheet('jamstik', PHONE, about);
      const rows = await page.evaluate<[number, boolean][]>(`[...document.querySelectorAll('.setting-row > :is(.button, .stepper)')].map((one) => {
        const [box, row, name] = [one, one.parentElement, one.parentElement.querySelector('b')].map((e) => e.getBoundingClientRect());
        return [Math.round(box.right - row.right), box.top < name.bottom + 8];
      })`);
      expect(rows.length).toBeGreaterThan(0);
      // The room around its word reaches into the margin.
      for (const row of rows) expect(row).toEqual([12, true]);
    }, 60_000);

    it.each(['feel', 'others'] as const)('stands in one line at the left on a phone (%s)', async (about) => {
      await openSheet('jamstik', PHONE, about);
      const lefts = await page.evaluate<number[]>(`[...document.querySelectorAll('.guitar-page :is(h3, b, .chooser button:first-child span)')]
        .map((one) => one.getBoundingClientRect().left)`);
      expect(lefts.length).toBeGreaterThan(1);
      for (const left of lefts) expect(Math.abs(left - 16)).toBeLessThan(2);
    }, 60_000);
  });
});

/** A newly written part of one note, and a score of such parts. */
const part = (name: string, program: number, key: number) => {
  const events = [0, 0xff, 3, name.length, ...Buffer.from(name), 0, 0xc0, program, 0, 0x90, key, 90, 0x83, 0x60, 0x80, key, 0, 0, 0xff, 0x2f, 0];
  return [77, 84, 114, 107, 0, 0, 0, events.length, ...events];
};
const midi = (...parts: number[][]) => [77, 84, 104, 100, 0, 0, 0, 6, 0, 1, 0, parts.length, 1, 0xe0, ...parts.flat()];
const THREE = midi(part('Keys', 4, 60), part('Bass', 33, 36), part('Strings', 48, 67));
const SILENT = midi([77, 84, 114, 107, 0, 0, 0, 4, 0, 0xff, 0x2f, 0]);
const TAB = 'e|--0--3--|\nB|--1--0--|';
/** One empty page. */
const PDF = (() => {
  const parts = ['<< /Type /Catalog /Pages 2 0 R >>', '<< /Type /Pages /Kids [3 0 R] /Count 1 >>', '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>'];
  let text = '%PDF-1.4\n';
  const starts = parts.map((one, i) => {
    const start = text.length;
    text += `${i + 1} 0 obj\n${one}\nendobj\n`;
    return `${String(start).padStart(10, '0')} 00000 n \n`;
  });
  return `${text}xref\n0 4\n0000000000 65535 f \n${starts.join('')}trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n${text.length}\n%%EOF\n`;
})();

describe.skipIf(!browserPath)('the song sheet', () => {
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

  const showSongs = async () => {
    await page.tap('.song-button');
    await page.until('document.querySelector(".sheet .song-score-import")');
    await page.rest();
  };
  const openSongs = async (size: Size = COMPUTER, template?: 'slowSoul' | 'empty') => {
    page = await look.home({ size });
    await page.evaluate(HELP);
    if (template) await page.evaluate(`studio.replaceSong({ type: 'newProject', template: '${template}' })`);
    await showSongs();
  };
  /** Which of the two rows that open: the import or the controls for practising. */
  const unfold = async (which: 0 | 1) => {
    await page.evaluate(`document.querySelectorAll('.song-score-import')[${which}].querySelector('summary').click()`);
    await page.rest();
  };
  const choose = (name: string, content: number[] | string) => page.evaluate(`(() => {
    const files = new DataTransfer();
    files.items.add(new File([${typeof content === 'string' ? JSON.stringify(content) : `new Uint8Array(${JSON.stringify(content)})`}], ${JSON.stringify(name)}));
    const input = document.querySelector('[aria-label="Local score file"]');
    input.files = files.files;
    input.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  const problem = async () => {
    await page.until('document.querySelector(".score-import .problem")', 15_000);
    await page.rest();
    return page.text('.score-import .problem');
  };
  /** Down to it, as a finger would, and then a tap in the middle of it. */
  const tapOn = async (selector: string) => {
    await page.evaluate(`document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: 'center' })`);
    await page.tap(selector);
  };
  /** As when somebody pastes: all of it at once. */
  const paste = (text: string) => page.evaluate(`(() => {
    const field = document.querySelector('.practice-tab');
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(field, ${text});
    field.dispatchEvent(new Event('input', { bubbles: true }));
  })()`).then(page.rest);
  const tab = () => page.evaluate<string | null>('document.querySelector(".practice-tab")?.value ?? null');

  it.each(SIZES)('has rows that open large enough to hit, also before a song was played along to, on %s', async (_, size) => {
    await openSongs(size);
    const heights = await page.evaluate<number[]>(`[...document.querySelectorAll('.song-score-import summary')].map((one) => one.getBoundingClientRect().height)`);
    expect(heights.length).toBe(2);
    for (const height of heights) expect(height).toBeGreaterThanOrEqual(48);
  }, 60_000);

  describe('a score that was chosen', () => {
    it.each([['a computer', COMPUTER], ['a phone on its side', SIDEWAYS]] as [string, Size][])('is named when it cannot be read, with the way out, on %s', async (_, size) => {
      await openSongs(size);
      await unfold(0);
      await choose('Evening.gp5', 'this is not a score at all, only a few words');
      expect(await problem()).toMatch(/Evening\.gp5.*MIDI or MusicXML/);
      expect(await problem()).not.toMatch(/reader/);
      expect(await page.evaluate(`isInSight(document.querySelector('.score-import .problem'))`)).toBe(true);
    }, 60_000);

    it('keeps the words that already say what is the matter', async () => {
      await openSongs();
      await unfold(0);
      await choose('Silence.mid', SILENT);
      expect(await problem()).toBe('No playable notes were found.');
    }, 60_000);

    it('stays when the next one cannot be read', async () => {
      await openSongs();
      await unfold(0);
      await choose('Three parts.mid', THREE);
      await page.until('document.querySelectorAll(".practice-part").length === 3', 15_000);
      await choose('Evening.gp5', 'this is not a score at all, only a few words');
      expect(await problem()).toContain('Evening.gp5');
      expect(await page.evaluate('document.querySelectorAll(".practice-part").length')).toBe(3);
    }, 60_000);

    it('is counted as one where it is one', async () => {
      await openSongs();
      await unfold(0);
      await choose('One note.mid', midi(part('Keys', 4, 60)));
      await page.until('document.querySelector(".practice-part")', 15_000);
      const said = await page.text('.practice-preview');
      expect(said).toMatch(/120 bpm · 4\/4 · 1 part\b/);
      expect(said).toMatch(/\b1 note\b/);
      expect(await page.text('.practice-preview .answer')).toBe('Open this part in Arrange');
    }, 60_000);

    it.each([
      ['the song plays', `studio.dispatch({ type: 'playStop' })`, `studio.status.state === 'playing' && studio.status.tick > 0`],
      ['the tuner is open', 'studio.openTuner()', 'studio.view.tuner'],
    ])('can be opened while %s, which then stands still', async (_, begin, isSo) => {
      await openSongs(PHONE, 'slowSoul');
      await page.evaluate(`studio.dispatch({ type: 'renameProject', name: 'The song before' })`);
      const before = await page.evaluate('JSON.stringify(studio.view.project.tracks)');
      await unfold(0);
      await choose('Three parts.mid', THREE);
      await page.until('document.querySelectorAll(".practice-part").length === 3', 15_000);
      await page.evaluate(begin);
      await page.until(isSo, 8000);
      await tapOn('.practice-preview .answer');
      await page.until(`studio.view.project.name === 'Three parts'`, 5000);
      await new Promise((resolve) => setTimeout(resolve, 400));
      expect(await page.evaluate('[studio.status.state, studio.status.tick, studio.view.tuner, studio.view.project.tracks.length]')).toEqual(['stopped', 0, false, 3]);
      // And nothing of the song before is lost.
      await page.evaluate(`studio.listSaved().then((songs) => studio.openSaved(songs.find(({ name }) => name === 'The song before').id))`);
      expect(await page.evaluate('JSON.stringify(studio.view.project.tracks)')).toBe(before);
    }, 60_000);

    it('says why it cannot be opened: a recording, or no part chosen', async () => {
      await openSongs(PHONE, 'slowSoul');
      await unfold(0);
      await choose('Three parts.mid', THREE);
      await page.until('document.querySelectorAll(".practice-part").length === 3', 15_000);
      await page.evaluate(`studio.dispatch({ type: 'toggleRecord' })`);
      await page.until(`studio.status.state !== 'stopped'`, 8000);
      await page.rest();
      expect(await page.evaluate('document.querySelector(".practice-preview .answer").disabled')).toBe(true);
      expect(await page.text('.practice-preview')).toMatch(/Stop the recording first/);
      await page.evaluate(`studio.dispatch({ type: 'toggleRecord' })`);
      await page.evaluate(`studio.status.state === 'stopped' || studio.dispatch({ type: 'playStop' })`);
      await page.until('!document.querySelector(".practice-preview .answer").disabled', 5000);
      expect(await page.text('.practice-preview')).not.toMatch(/Stop the recording first/);
      for (let i = 1; i <= 3; i++) await tapOn(`.practice-part:nth-of-type(${i}) input`);
      expect(await page.evaluate('document.querySelector(".practice-preview .answer").disabled')).toBe(true);
      expect(await page.text('.practice-preview')).toMatch(/Tick at least one part/);
    }, 60_000);

    it('comes into view with its answer, to the right of its refusal', async () => {
      await openSongs(PHONE);
      await unfold(0);
      await choose('Three parts.mid', THREE);
      await page.until('document.querySelectorAll(".practice-part").length === 3', 15_000);
      await page.rest();
      expect(await page.evaluate(`isInSight(document.querySelector('.practice-preview .answer'))`)).toBe(true);
      expect(await page.evaluate(`document.querySelector('.practice-preview .answer').getBoundingClientRect().left
        > withWords('Discard import').getBoundingClientRect().right`)).toBe(true);
    }, 60_000);
  });

  describe('a pasted tab', () => {
    const openTab = async (size: Size = COMPUTER) => {
      await openSongs(size);
      await unfold(0);
      await tapOn('.score-import .practice-row .button:nth-child(2)');
      await paste(JSON.stringify(TAB));
    };

    it.each([['a computer', COMPUTER], ['a phone', PHONE]] as [string, Size][])('is there again when the sheet was closed to play on %s, until it is cleared', async (_, size) => {
      await openTab(size);
      await page.key('Escape');
      await page.until('!document.querySelector(".sheet")');
      await showSongs();
      expect(await tab()).toBe(TAB);
      expect(await page.evaluate('Boolean(document.querySelector(".practice-tab").getClientRects().length)')).toBe(true);
      // Only in this page: neither the song nor this device keeps it.
      expect(await page.evaluate('JSON.stringify([studio.view.project, { ...localStorage }, { ...sessionStorage }])')).not.toContain('--0--3--');
      await page.evaluate(`withWords('Clear reference').scrollIntoView({ block: 'center' })`);
      await page.press('Clear reference');
      expect(await tab()).toBeNull();
      await page.key('Escape');
      await page.until('!document.querySelector(".sheet")');
      await showSongs();
      expect(await page.evaluate('[document.querySelector(".practice-tab"), document.querySelector(".song-score-import").open]')).toEqual([null, false]);
    }, 60_000);

    it('stays beside a score, and another text does not take its place', async () => {
      await openTab();
      await choose('Three parts.mid', THREE);
      await page.until('document.querySelectorAll(".practice-part").length === 3', 15_000);
      expect(await tab()).toBe(TAB);
      await choose('Another.txt', 'something else');
      expect(await problem()).toMatch(/Clear.*Another\.txt/);
      expect(await tab()).toBe(TAB);
      await page.press('Clear reference');
      await choose('Another.txt', 'something else');
      await page.until('document.querySelector(".practice-tab")', 5000);
      expect(await tab()).toBe('something else');
    }, 60_000);

    it('is kept as a PDF is, and either goes without the other', async () => {
      await openTab();
      await choose('Evening.pdf', PDF);
      await page.until(`document.querySelector('.practice-pdf')?.innerText.includes('Page 1 of 1')`, 15_000);
      expect(await tab()).toBe(TAB);
      await page.key('Escape');
      await page.until('!document.querySelector(".sheet")');
      await showSongs();
      await page.until(`document.querySelector('.practice-pdf')?.innerText.includes('Page 1 of 1')`, 15_000);
      await page.evaluate(`withWords('Close the PDF').scrollIntoView({ block: 'center' })`);
      await page.press('Close the PDF');
      expect(await page.has('.practice-pdf')).toBe(false);
      expect(await tab()).toBe(TAB);
    }, 60_000);

    it('is taken whole or not at all, and never cut without a word', async () => {
      await openTab();
      await paste(`${JSON.stringify(TAB)}.repeat(20_000)`);
      expect(await problem()).toMatch(/too long/);
      expect(await tab()).toBe(TAB);
    }, 60_000);
  });

  describe('its questions', () => {
    const ask = async (which: 'new' | 'delete') => {
      if (which === 'new') return tapOn('.templates .row');
      await page.evaluate(`studio.dispatch({ type: 'renameProject', name: 'A song with quite a long name' })`);
      await page.key('Escape');
      await new Promise((resolve) => setTimeout(resolve, 1800));
      await showSongs();
      await page.until('document.querySelector(".saved-songs .icon-button")');
      await tapOn('.saved-songs .icon-button');
    };

    it.each([['a phone', PHONE], ['a narrow phone', NARROW]].flatMap(([name, size]) => [[name, size, 'new'], [name, size, 'delete']]) as [string, Size, 'new' | 'delete'][],
    )('have the whole line for their words on %s (%#: %s)', async (_, size, which) => {
      await openSongs(size, 'slowSoul');
      await ask(which);
      const [words, row, no, yes] = await page.evaluate<DOMRect[]>(`['.confirm p', '.confirm', '.confirm .second', '.confirm .answer']
        .map((one) => document.querySelector(one).getBoundingClientRect().toJSON())`) as [DOMRect, DOMRect, DOMRect, DOMRect];
      expect(words.width).toBeGreaterThan(row.width * 0.95);
      expect(no.top).toBeGreaterThanOrEqual(words.bottom);
      expect(yes.left).toBeGreaterThan(no.right);
      expect(Math.abs(yes.right - row.right)).toBeLessThan(2);
    }, 60_000);

    it('ask about a sound from a link with the answer on the right', async () => {
      await openSongs(PHONE);
      await page.evaluate(`location.hash = 'preset=' + encodeURIComponent(JSON.stringify({ version: 1, sounds: [{ ...studio.view.project.tracks[0].patch, name: 'Dusty evening' }] }))`);
      await page.until(`document.body.innerText.includes('Import Dusty evening')`);
      expect(await page.evaluate(`withWords('Import sound').getBoundingClientRect().left > withWords('Dismiss').getBoundingClientRect().right`)).toBe(true);
    }, 60_000);
  });

  it.each([['a computer', COMPUTER], ['a narrow phone', NARROW]] as [string, Size][])('shows the whole of a long name in the list on %s', async (_, size) => {
    const name = 'A song with quite a long name that somebody gave it one evening, the second take';
    await openSongs(size, 'slowSoul');
    await page.evaluate(`studio.dispatch({ type: 'renameProject', name: ${JSON.stringify(name)} })`);
    await page.key('Escape');
    await new Promise((resolve) => setTimeout(resolve, 1800));
    await showSongs();
    await page.until('document.querySelector(".saved-song b")');
    expect(await page.evaluate(`(() => {
      const b = document.querySelector('.saved-song b');
      return [b.innerText, b.scrollWidth <= b.clientWidth + 1, b.scrollHeight <= b.clientHeight + 1];
    })()`)).toEqual([name, true, true]);
  }, 60_000);

  describe('the controls for practising', () => {
    const openControls = async (size: Size = COMPUTER, template: 'slowSoul' | 'empty' = 'slowSoul') => {
      await openSongs(size, template);
      await unfold(1);
    };
    const speed = () => page.text('.practice-controls [role=radio][aria-checked=true]');

    it.each(SIZES)('are the words of the app, large enough to hit, on %s', async (_, size) => {
      await openControls(size);
      expect(await page.evaluate(`(() => {
        const all = [...document.querySelectorAll('.practice-controls :is(button, select)')];
        const end = document.querySelector('.sheet .sheet-body').getBoundingClientRect().right;
        const named = (test) => all.filter((one) => test(one.getBoundingClientRect(), getComputedStyle(one))).map((one) => (one.ariaLabel ?? one.innerText).trim());
        return {
          lists: document.querySelectorAll('.practice-controls select').length,
          small: named((box) => box.width < 47.5 || box.height < 47.5),
          over: named((box) => box.right > end + 1),
          boxed: [...document.querySelectorAll('.practice-notes button')].filter((one) => parseFloat(getComputedStyle(one).borderTopWidth) > 0).length,
        };
      })()`)).toEqual({ lists: 0, small: [], over: [], boxed: 0 });
    }, 60_000);

    it('change the speed with the arrow keys, and can call that speed 100%', async () => {
      await openControls();
      await page.key('Tab');
      await page.evaluate(`document.querySelector('.practice-controls [role=radio][aria-checked=true]').focus()`);
      await page.key('ArrowLeft');
      expect([await speed(), await page.evaluate('studio.view.project.tempo')]).toEqual(['75%', 64.5]);
      await page.press('Make this tempo 100%');
      expect([await speed(), await page.evaluate('studio.view.project.tempo')]).toEqual(['100%', 64.5]);
    }, 60_000);

    it('offer no speed that the song cannot have', async () => {
      await openControls();
      // A quarter of 86 bpm would be less than the slowest song.
      const offered = await page.evaluate<string[]>(`[...document.querySelectorAll('.practice-controls [role=radio]')].map((one) => one.innerText.trim())`);
      expect(offered).toEqual(['50%', '75%', '100%', '125%', '150%']);
    }, 60_000);

    it('choose a part from a menu, and go to a note of it', async () => {
      await openControls(PHONE);
      await tapOn('.practice-controls [aria-haspopup=menu]');
      const names = await page.evaluate<string[]>('studio.view.project.tracks.filter((one) => one.regions.length).map((one) => one.name)');
      expect(await page.evaluate(`[...document.querySelectorAll('[role=menuitemradio]')].map((one) => one.innerText.trim())`)).toEqual(names);
      await page.press(names.at(-1)!);
      expect(await page.text('.practice-controls [aria-haspopup=menu]')).toBe(names.at(-1));
      await tapOn('.practice-notes button:last-child');
      expect(await page.evaluate('studio.status.tick')).toBeGreaterThan(0);
    }, 60_000);

    it('choose a part with the arrow keys, as the list of the browser did', async () => {
      await openControls();
      const button = `document.querySelector('.practice-controls [aria-haspopup=menu]')`;
      const names = await page.evaluate<string[]>('studio.view.project.tracks.filter((one) => one.regions.length).map((one) => one.name)');
      await page.key('Tab');
      await page.evaluate(`${button}.focus()`);
      await page.key('Enter');
      await page.until('document.querySelector("[role=menu]")');
      await page.key('ArrowDown');
      await page.key('Enter');
      expect(await page.text('.practice-controls [aria-haspopup=menu]')).toBe(names[1]);
      expect(await page.evaluate(`document.activeElement === ${button}`)).toBe(true);
      await page.key('Escape');
      expect(await page.has('.sheet')).toBe(false);
    }, 60_000);

    it('say what is missing in a song without notes', async () => {
      await openControls(PHONE, 'empty');
      expect(await page.evaluate(`document.querySelectorAll('.song-score-import')[1].innerText`)).toMatch(/Record or import something first/);
    }, 60_000);
  });
});
