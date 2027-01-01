/**
 * The showroom with a real browser's layout, keys and sound: what a player sees before and after they put something
 * on a track, whether everything can be reached at every size, and a note through a pretend microphone:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, quoted, type Page } from './browser';

type Size = [number, number];
const LARGE: Size = [1536, 864];
const PHONE: Size = [390, 844];
const NARROW: Size = [320, 640];
const SIZES: Size[] = [LARGE, [1180, 720], [1024, 768], [820, 1180], PHONE, [844, 390], NARROW];
const isPhone = ([width, height]: Size) => width < 800 || height < 560;

const ROOM = '.guitar-showroom[open]';
/** Everything of the song that a wrong Undo could lose. */
const SONG = 'JSON.stringify(studio.view.project)';
const TRACKS = 'studio.view.project.tracks';

/** A microphone that the test holds: it answers the browser's question and plays a note when it is told to. */
const PLUG_IN = `(() => {
  const real = navigator;
  const context = new AudioContext();
  const out = context.createMediaStreamDestination();
  const microphone = window.microphone = {
    asked: 0,
    play(hz) {
      const at = context.currentTime, tone = context.createOscillator(), level = context.createGain();
      tone.type = 'sawtooth';
      tone.frequency.value = hz;
      level.gain.setValueAtTime(0.5, at);
      level.gain.exponentialRampToValueAtTime(0.0005, at + 2.5);
      tone.connect(level).connect(out);
      tone.start(at);
    },
  };
  const getUserMedia = () => new Promise((resolve, reject) => {
    microphone.asked++;
    microphone.allow = () => resolve(out.stream.clone());
    microphone.refuse = () => reject(new DOMException('Permission denied', 'NotAllowedError'));
  });
  const pretend = { mediaDevices: { getUserMedia } };
  Object.defineProperty(window, 'navigator', { configurable: true, value: new Proxy({}, {
    get: (_, key) => {
      if (key in pretend) return pretend[key];
      const value = real[key];
      return typeof value === 'function' ? value.bind(real) : value;
    },
  }) });
  return context.resume();
})()`;

describe.skipIf(!browserPath)('the showroom', () => {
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

  const enter = async (tab?: string, item?: string) => {
    await page.evaluate(`import('/src/ui/frame/state.ts').then((state) => state.openShowroom(${quoted(tab)}, ${quoted(item)}))`);
    await page.until(`document.querySelector('${ROOM} h1')`, 15_000);
    await page.rest();
  };
  const leave = async () => {
    await page.key('Escape');
    await page.until(`!document.querySelector('.guitar-showroom')`, 4000);
  };
  const open = async ({ size, tab, item, song }: { size?: Size; tab?: string; item?: string; song?: string } = {}) => {
    page = await look.home({ size });
    if (song) await page.evaluate(`studio.dispatch({ type: 'newProject', template: '${song}' })`);
    await enter(tab, item);
  };
  /** The words on it, or what is read aloud for it. Not `page.press`, which would find an "Undo" in the studio behind. */
  const press = async (words: string) => {
    const it = `[...document.querySelectorAll('${ROOM} button')]
      .find((one) => one.getClientRects().length && [one.ariaLabel, one.innerText.replace(/\\s+/g, ' ').trim()].includes(${JSON.stringify(words)}))`;
    // What a button says is drawn a moment after the song has started or stopped.
    await page.until(it, 5000);
    await page.evaluate(`{
      const it = ${it};
      it.setAttribute('data-look', '');
      it.scrollIntoView({ block: 'nearest' });
    }`);
    await page.tap('[data-look]').finally(() => page.evaluate(`document.querySelector('[data-look]')?.removeAttribute('data-look')`));
  };
  const says = (words: string, ms = 5000) =>
    page.until(`document.querySelector('${ROOM}').innerText.replace(/\\s+/g, ' ').includes(${JSON.stringify(words)})`, ms);
  const heading = () => page.text(`${ROOM} h1`);
  const chosen = () => page.text(`${ROOM} [role=radiogroup] [aria-checked=true]`);
  const tabNow = () => page.text(`${ROOM} [role=tab][aria-selected=true]`);
  /** What a screen reader says for whatever has the focus. */
  const focused = () => page.evaluate<string>(`(() => {
    const at = document.activeElement;
    return (at.ariaLabel ?? at.innerText.replace(/\\s+/g, ' ').trim()) || at.tagName;
  })()`);
  /** The keys that `page.key` has no numbers for. */
  const strike = async (key: string) => {
    const number = { Tab: 9, ' ': 32, End: 35, Home: 36, ArrowLeft: 37, ArrowRight: 39 }[key];
    const event = { key, code: key === ' ' ? 'Space' : key, windowsVirtualKeyCode: number };
    await page.send('Input.dispatchKeyEvent', { type: key === ' ' ? 'keyDown' : 'rawKeyDown', ...(key === ' ' && { text: ' ' }), ...event });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await page.rest();
  };
  /** Until something with this name has the focus. Returns how many stops it took. */
  const tabTo = async (name: string, most = 45): Promise<number> => {
    for (let stops = 1; stops <= most; stops++) {
      await strike('Tab');
      if ((await focused()).startsWith(name)) return stops;
    }
    throw new Error(`The Tab key does not reach ${name}`);
  };
  interface Box { name: string; x: number; y: number; width: number; height: number; isFree: boolean; isInside: boolean }
  /** All of these that are laid out, whether a finger in the middle meets them, and whether nothing cuts them off. */
  const boxes = (selector: string) => page.evaluate<Box[]>(`[...document.querySelectorAll(${JSON.stringify(selector)})]
    .filter((one) => one.getClientRects().length && getComputedStyle(one).visibility === 'visible')
    .map((one) => {
      const { x, y, width, height, right, bottom } = one.getBoundingClientRect();
      const top = document.elementFromPoint(x + width / 2, y + height / 2);
      const isWithin = (box) => x >= box.left - 0.5 && y >= box.top - 0.5 && right <= box.right + 0.5 && bottom <= box.bottom + 0.5;
      let isInside = isWithin({ left: 0, top: 0, right: innerWidth, bottom: innerHeight });
      for (let box = one.parentElement; box; box = box.parentElement) {
        if (getComputedStyle(box).overflow !== 'visible') isInside &&= isWithin(box.getBoundingClientRect());
      }
      return {
        name: one.ariaLabel ?? one.innerText.replace(/\\s+/g, ' ').trim(), x, y, width, height, isInside,
        isFree: Boolean(top && (one.contains(top) || top.contains(one))),
      };
    })`);
  const overlaps = (all: readonly Box[]) =>
    all.flatMap((a, i) => all.slice(i + 1).filter((b) =>
      a.x + a.width > b.x + 0.5 && b.x + b.width > a.x + 0.5 && a.y + a.height > b.y + 0.5 && b.y + b.height > a.y + 0.5,
    ).map((b) => `${a.name} and ${b.name}`));

  // ---------------------------------------------------------------- putting on

  it('says what a press will do, stays, says what it did, and takes it back', async () => {
    await open({ tab: 'guitar' });
    const before = await page.evaluate<string>(SONG);
    const guitar = await heading();
    await says('Track 1 has Velvet Room now, a keys sound. This puts a guitar in its place.');
    await press('Put on track 1');
    await says(`Track 1 has ${guitar} now, in place of Velvet Room.`);
    expect(await page.evaluate(`${TRACKS}[0].patch.name`)).toBe(guitar);
    expect(await page.has(`${ROOM} [aria-checked=true] .lamp`)).toBe(true);
    await press('Undo');
    await says('Track 1 has Velvet Room again.');
    expect(await page.evaluate(SONG)).toBe(before);
    expect(await focused()).toBe('Put on track 1');
  }, 60_000);

  it('leaves the name of the new sound in the studio', async () => {
    await open({ tab: 'guitar' });
    const guitar = await heading();
    await press('Put on track 1');
    await says(`Track 1 has ${guitar} now`);
    await leave();
    const studio = await page.evaluate<string>('document.body.innerText');
    expect(studio).toContain(guitar);
    expect(studio).not.toContain('Velvet Room');
    expect(studio).not.toContain('soul keys');
  }, 60_000);

  it('offers a track of its own where the track holds something else', async () => {
    await open({ tab: 'guitar' });
    const before = await page.evaluate<string>(SONG);
    const first = await page.evaluate(`JSON.stringify(${TRACKS}[0])`);
    await press('Add it on a new track');
    await says('Track 2 is new and has');
    expect(await page.evaluate(`${TRACKS}.length`)).toBe(2);
    expect(await page.evaluate(`JSON.stringify(${TRACKS}[0])`)).toBe(first);
    await press('Undo');
    await says('Track 2 is gone again.');
    expect(await page.evaluate(SONG)).toBe(before);
  }, 60_000);

  it('opens at what the track has, marks it, and has nothing to press there', async () => {
    await open();
    expect(await tabNow()).toBe('Keys');
    await says('On track 1 now');
    const sound = await page.evaluate<string>(SONG);
    await press('Amps');
    expect(await heading()).toBe('Suitcase');
    expect(await chosen()).toMatch(/^Suitcase/);
    expect(await page.has(`${ROOM} [aria-checked=true] .lamp`)).toBe(true);
    // Still there for the keyboard, but it does nothing.
    expect(await page.evaluate(`[...document.querySelectorAll('${ROOM} footer button')].at(-1).ariaDisabled`)).toBe('true');
    await press('On track 1 now');
    expect(await page.evaluate(SONG)).toBe(sound);
    expect(await page.has(ROOM)).toBe(true);
  }, 60_000);

  it('comes back to the shelf one was at', async () => {
    await open({ tab: 'mic' });
    await leave();
    await enter();
    expect(await tabNow()).toBe('Mics');
  }, 60_000);

  it('remembers the finish one chose for a guitar', async () => {
    await open({ tab: 'guitar' });
    const finish = () => page.text(`${ROOM} .gear-finishes strong`);
    const first = await finish();
    await page.tap(`${ROOM} .gear-finishes button:last-child`);
    const wanted = await finish();
    expect(wanted).not.toBe(first);
    await press('Basses');
    await press('Guitars');
    expect(await finish()).toBe(wanted);
    await leave();
    await enter('guitar');
    expect(await finish()).toBe(wanted);
  }, 60_000);

  it('offers a track where the song has none', async () => {
    await open({ song: 'empty', tab: 'guitar' });
    await says('This song has no track yet.');
    await press('Add a track with this guitar');
    await says('Track 1 is new and has');
    expect(await page.evaluate(`${TRACKS}.length`)).toBe(1);
    await press('Undo');
    await says('Track 1 is gone again.');
    expect(await page.evaluate(`${TRACKS}.length`)).toBe(0);
  }, 60_000);

  it('says why a microphone would change nothing, and leads to what it needs', async () => {
    await open({ tab: 'amp', item: 'none' });
    await press('Take the amp off track 1');
    await says('Track 1 has no amp now.');
    await press('Mics');
    await says('Track 1 has no cabinet, so a microphone changes nothing.');
    await press('Choose a cabinet');
    expect(await tabNow()).toBe('Cabs');
  }, 60_000);

  // ---------------------------------------------------------------- every size

  it.each(SIZES)('has every category in sight at %i x %i, and nothing over anything else', async (...size) => {
    await open({ size, tab: 'fx' });
    const stage = `${ROOM} .showroom-canvas`;
    const all = await boxes(`${ROOM} button, ${ROOM} input, ${ROOM} a, ${ROOM} summary`);
    const drawn = all.filter(({ isInside }) => isInside);
    expect(drawn.filter(({ isFree }) => !isFree).map(({ name }) => name)).toEqual([]);
    expect(all.filter(({ width, height }) => width < 48 || height < 48).map(({ name, width, height }) => `${name} ${width} x ${height}`)).toEqual([]);
    expect(overlaps(drawn)).toEqual([]);
    const [close] = await boxes(`${ROOM} [aria-label="Close showroom"]`);
    expect(close!.x).toBeLessThan(24);
    const [canvas] = await boxes(stage);
    // The room is there for looking.
    expect(canvas!.height).toBeGreaterThan(size[1] * (isPhone(size) ? 0.27 : 0.5));
    // It opens where the chosen one stands.
    expect((await boxes(`${ROOM} .showroom-items [aria-checked=true]`)).map(({ isInside }) => isInside)).toEqual([true]);

    if (isPhone(size)) await press('FX');
    const tabs = await boxes(`${ROOM} [role=tab]`);
    expect(tabs).toHaveLength(13);
    expect(tabs.filter(({ isInside, isFree }) => !isInside || !isFree).map(({ name }) => name)).toEqual([]);
    expect(overlaps(tabs)).toEqual([]);
    expect(await tabNow()).toBe('FX');
    expect(Math.min(...tabs.flatMap(({ width, height }) => [width, height]))).toBeGreaterThanOrEqual(48);
  }, 60_000);

  it.each<Size>([[1180, 720], PHONE])('breaks no word of a name in two at %i x %i', async (...size) => {
    await open({ size, tab: 'guitar', item: 'superCut' });
    expect(await page.evaluate(`(() => {
      const broken = [];
      const texts = document.createTreeWalker(document.querySelector('${ROOM}'), NodeFilter.SHOW_TEXT);
      for (let text = texts.nextNode(); text; text = texts.nextNode()) {
        if (!text.parentElement.closest('h1, .showroom-items b')) continue;
        for (const { 0: word, index } of text.data.matchAll(/\\S+/g)) {
          const place = document.createRange();
          place.setStart(text, index);
          place.setEnd(text, index + word.length);
          if (new Set([...place.getClientRects()].map(({ top }) => Math.round(top))).size > 1) broken.push(word);
        }
      }
      return broken;
    })()`)).toEqual([]);
  }, 60_000);

  it('keeps Close in its corner, whatever is shown', async () => {
    await open({ size: PHONE, tab: 'guitar' });
    const places = [];
    for (const tab of ['guitar', 'amp', 'fx', 'profile']) {
      await enter(tab);
      places.push((await boxes(`${ROOM} [aria-label="Close showroom"]`))[0]!.x);
    }
    expect(new Set(places).size).toBe(1);
  }, 60_000);

  it('can be scrolled to its end when it is enlarged four times', async () => {
    await open({ size: [384, 216], tab: 'amp' });
    const lost = await page.evaluate<string[]>(`[...document.querySelectorAll('${ROOM} :is(button, a, summary)')]
      .filter((one) => one.getClientRects().length)
      .filter((one) => {
        one.scrollIntoView({ block: 'center', inline: 'center' });
        const { x, y, width, height } = one.getBoundingClientRect();
        const top = document.elementFromPoint(x + width / 2, y + height / 2);
        if (!top || !(one.contains(top) || top.contains(one))) return true;
        // A script can move what no finger can.
        for (let box = one.parentElement; box; box = box.parentElement) {
          if (box.scrollTop + box.scrollLeft > 0 && /hidden|clip/.test(getComputedStyle(box).overflow)) return true;
        }
        return false;
      })
      .map((one) => one.ariaLabel ?? one.innerText)`);
    expect(lost).toEqual([]);
    expect((await boxes(`${ROOM} .showroom-canvas`))[0]!.height).toBeGreaterThan(100);
  }, 60_000);

  it.each<Size>([LARGE, PHONE, [844, 390]])('stays whole at %i x %i, whatever brings a part of it into view', async (...size) => {
    await open({ size, tab: 'strings' });
    await page.evaluate(`document.querySelector('${ROOM} .showroom-fold').open = true`);
    await page.rest();
    // Finding a word in the page does the same, and what it pushes out of sight no finger brings back.
    expect(await page.evaluate(`(() => {
      document.querySelector('${ROOM} .showroom-details').lastElementChild.scrollIntoView({ block: 'center' });
      return [...document.querySelectorAll('.guitar-showroom, .guitar-showroom *')]
        .filter((box) => box.scrollTop + box.scrollLeft > 0 && /hidden|clip/.test(getComputedStyle(box).overflow))
        .map((box) => box.className);
    })()`)).toEqual([]);
  }, 60_000);

  it('names everything on the shelf, and gives search and categories back their room on a phone', async () => {
    await open({ size: PHONE, tab: 'amp' });
    const names = await page.evaluate<string[]>(`[...document.querySelectorAll('${ROOM} [role=radiogroup][aria-label^=Amps] [role=radio]')].map((one) => one.innerText.trim())`);
    expect(names).toHaveLength(19);
    expect(names).not.toContain('');
    expect(await page.has(`${ROOM} [role=tab]`)).toBe(false);
    await press('Amps');
    await press('Drums');
    expect(await page.has(`${ROOM} [role=tab]`)).toBe(false);
    await press('Drums');
    // Escape closes what is on top, and only that.
    await page.key('Escape');
    expect(await page.has(`${ROOM} [role=tab]`)).toBe(false);
    expect(await page.has(ROOM)).toBe(true);
    await leave();
  }, 60_000);

  // ---------------------------------------------------------------- keys

  it('has one stop of the Tab key for each group, with the arrows inside', async () => {
    await open({ tab: 'guitar' });
    expect(await tabTo('Put on track 1')).toBeLessThan(20);
    await tabTo('Guitars');
    await strike('ArrowRight');
    expect([await tabNow(), await focused()]).toEqual(['Basses', 'Basses']);
    await strike('End');
    expect(await tabNow()).toBe('My profiles');
    await strike('Home');
    expect(await tabNow()).toBe('Guitars');
    const panel = await page.evaluate<string>(`document.getElementById(document.activeElement.getAttribute('aria-controls')).role`);
    expect(panel).toBe('tabpanel');
    const guitar = await heading();
    await strike('Tab');
    await tabTo(guitar!);
    await page.key('ArrowDown');
    expect(await heading()).not.toBe(guitar);
    expect(await tabNow()).toBe('Guitars');
    await strike('End');
    const last = await page.evaluate(`[...document.querySelectorAll('${ROOM} [role=radiogroup][aria-label^=Guitars] [role=radio]')].at(-1).innerText.trim()`);
    expect(await heading()).toBe(last);
  }, 60_000);

  it('presses with Space what has the focus, and plays the song with it otherwise', async () => {
    await open({ song: 'slowSoul', tab: 'guitar' });
    await tabTo('Put on');
    await strike(' ');
    await says('Undo');
    expect(await page.evaluate('studio.status.state')).toBe('stopped');
    // After a touch the keys are those of the studio again.
    await page.tap(`${ROOM} [role=radio][aria-checked=true]`);
    await strike(' ');
    await page.until('studio.status.state === "playing"', 8000);
    await strike(' ');
    await page.until('studio.status.state === "stopped"', 8000);
    expect(await page.has(ROOM)).toBe(true);
  }, 60_000);

  // ---------------------------------------------------------------- search

  it('lists what it found by name and kind, for a finger and for the keys', async () => {
    await open({ tab: 'guitar' });
    await page.tap(`${ROOM} input`);
    await page.type('reverb');
    const hits = await page.evaluate<string[]>(`[...document.querySelectorAll('${ROOM} [role=option]')].map((one) => one.innerText.replace(/\\s+/g, ' ').trim())`);
    expect(hits.length).toBeGreaterThan(3);
    expect(hits[0]).toMatch(/ Reverb\. On the pedalboard: /);
    expect(await page.text(`${ROOM} [role=search] [role=status]`)).toBe(`${hits.length} found`);
    // The categories lie behind the list, and not on it.
    expect((await boxes(`${ROOM} [role=search] :is([role=status], [role=option])`)).filter(({ isFree }) => !isFree).map(({ name }) => name)).toEqual([]);
    await page.key('ArrowDown');
    await page.key('Enter');
    expect(hits[1]!.split('.')[0]).toBe(`${await heading()} Reverb`);
    expect(await tabNow()).toBe('FX');
    await page.tap(`${ROOM} input`);
    await page.type('bassqq');
    await says('Nothing found for “bassqq”.');
    await press('Clear the search');
    expect(await page.evaluate(`document.querySelector('${ROOM} input').value`)).toBe('');
    await page.type('amp');
    // First the field, then the room.
    await page.key('Escape');
    expect(await page.evaluate(`document.querySelector('${ROOM} input').value`)).toBe('');
    expect(await page.has(ROOM)).toBe(true);
    await leave();
  }, 60_000);

  it('says what the pedalboard calls a thing, and finds it by that name too', async () => {
    await open({ tab: 'cab', item: 'cab4x12Green' });
    await says('On the pedalboard it is called 4x12 warm stack.');
    await page.tap(`${ROOM} input`);
    await page.type('ratchet');
    const hits = await page.evaluate<string[]>(`[...document.querySelectorAll('${ROOM} [role=option]')].map((one) => one.innerText.replace(/\\s+/g, ' ').trim())`);
    expect(hits).toEqual(['Basement Rodent Drive pedal. On the pedalboard: Ratchet']);
    await page.key('Enter');
    await says('On the pedalboard it is called Ratchet.');
    // The heads have one name in both places.
    await leave();
    await enter('amp', 'stack');
    expect(await page.text(`${ROOM} .showroom-details`)).not.toContain('On the pedalboard');
  }, 30_000);

  // ---------------------------------------------------------------- the song, and Audition

  it('can stop the song that plays behind it, and lets Audition have the room to itself', async () => {
    await open({ song: 'slowSoul', tab: 'amp' });
    await press('Play song');
    await page.until('studio.status.state === "playing"', 8000);
    await press('Stop song');
    await page.until('studio.status.state === "stopped"', 8000);
    await press('Play song');
    await page.until('studio.status.state === "playing"', 8000);
    await press('Audition');
    await page.until('studio.status.state === "stopped"', 8000);
  }, 60_000);

  /** From the press until it has ended by itself. */
  const hear = async () => {
    const offers = (words: string) =>
      page.until(`[...document.querySelectorAll('${ROOM} footer button')].some((one) => one.innerText.trim() === '${words}')`, 20_000);
    await press('Audition');
    await offers('Stop');
    await offers('Audition');
  };

  it.each([['guitar', undefined], ['bass', undefined], ['drums', undefined], ['amp', 'stack'], ['cab', undefined], ['mic', undefined], ['fx', undefined]])(
    'plays something of its own for %s, and changes nothing in the song', async (tab, item) => {
      await open({ tab, item });
      const before = await page.evaluate(SONG);
      await hear();
      // Some recordings are missing in a fresh checkout, and then it says that this was a stand-in.
      expect(await page.evaluate(`document.querySelector('${ROOM}').innerText`)).not.toContain('Roadie could not play this');
      expect(await page.evaluate(SONG)).toBe(before);
    }, 60_000);

  it('asks for a missing recording at every press, and says what to do about it', async () => {
    await open({ tab: 'flute' });
    // Nobody has this one, whatever lies in the checkout.
    await page.evaluate(`(() => {
      const Real = Worker;
      window.asked = 0;
      window.Worker = class extends Real {
        postMessage(message) {
          const layers = message.sound.layers.map((layer) =>
            layer.voice.type === 'sampled' ? { ...layer, voice: { ...layer.voice, instrument: 'nowhere' } } : layer);
          window.asked++;
          super.postMessage({ ...message, sound: { ...message.sound, layers } });
        }
      };
    })()`);
    const asked = () => page.evaluate<number>('window.asked');
    await hear();
    await says('This is a stand-in, because its recording could not be fetched. Check the connection, then press Audition again.');
    await hear();
    expect(await asked()).toBe(2);
    // What is complete is kept.
    await press('Guitars');
    await hear();
    await hear();
    expect(await asked()).toBe(3);
  }, 60_000);

  // ---------------------------------------------------------------- profiles

  const profiles = () => page.evaluate<string[]>(`JSON.parse(localStorage.getItem('roadie:profiles:v1') ?? '[]').map((one) => one.name)`);
  /** From the press to the result. */
  const record = async (hz = 110) => {
    await page.evaluate(PLUG_IN);
    await press('Record a note');
    await says('Waiting for the microphone…');
    await page.evaluate('microphone.allow()');
    await says('Play one note now, and let it ring.');
    await page.evaluate(`microphone.play(${hz})`);
    await page.until(`document.querySelector('${ROOM} .gear-tone')`, 10_000);
    await page.rest();
  };

  it('asks for nothing before there is a sound, and shows at once what it measured', async () => {
    await open({ tab: 'profile' });
    await says('No profiles yet');
    await press('Measure a sound');
    // The window is named by what is in it.
    expect(await page.evaluate(`document.getElementById(document.querySelector('${ROOM}').getAttribute('aria-labelledby')).innerText`)).toBe('Measure a sound');
    expect(await focused()).toBe('Measure a sound');
    const fields = `${ROOM} .showroom-panel :is(input:not([type=file]), select)`;
    expect(await boxes(fields)).toEqual([]);
    expect((await boxes(`${ROOM} footer button`)).map(({ name }) => name)).toEqual([]);
    await record();
    await says('A2');
    const [bars] = await boxes(`${ROOM} .gear-tone`);
    expect(bars).toMatchObject({ isInside: true, isFree: true });
    expect((await boxes(fields)).length).toBeGreaterThan(0);
  }, 60_000);

  it('keeps a sound that was measured until it is saved, and saves it without touching the track', async () => {
    await open({ size: PHONE, tab: 'profile' });
    const before = await page.evaluate(SONG);
    await press('Measure a sound');
    await record();
    await press('My profiles');
    await press('Basses');
    await leave();
    await enter('profile');
    await press('My tone, not saved yet');
    await says('A2');
    await press('Save');
    await says('My tone is saved.');
    expect(await profiles()).toEqual(['My tone']);
    expect(await page.evaluate(SONG)).toBe(before);
    expect(await heading()).toBe('My tone');

    await press('Put on track 1');
    await says('Track 1 has My tone now, in place of Velvet Room. It is in My sounds too.');
    await press('Undo');
    await says('Track 1 has Velvet Room again.');
    expect(await page.evaluate(SONG)).toBe(before);
  }, 60_000);

  it('deletes a profile with a way back, and says so even for the last one', async () => {
    await open({ tab: 'profile' });
    await press('Measure a sound');
    await record();
    await press('Save');
    await says('My tone is saved.');
    await press('Delete');
    await says('Deleted My tone.');
    await says('No profiles yet');
    expect(await focused()).toBe('No profiles yet');
    expect(await profiles()).toEqual([]);
    await press('Undo');
    expect(await profiles()).toEqual(['My tone']);
    expect(await heading()).toBe('My tone');
  }, 60_000);

  it('changes a profile in its place, and leaves it as it was when the change is thrown away', async () => {
    await open({ tab: 'profile' });
    await press('Measure a sound');
    await record();
    await press('Save');
    await says('My tone is saved.');
    const rename = async (name: string) => {
      await page.evaluate(`(() => { const field = document.querySelector('${ROOM} input[name=name]'); field.focus(); field.select(); })()`);
      await page.type(name);
    };
    await press('Edit');
    expect(await heading()).toBe('Edit a profile');
    await rename('Porch tone');
    await press('Throw away');
    await says('My tone stays as it was.');
    expect(await profiles()).toEqual(['My tone']);
    await press('Edit');
    await rename('Porch tone');
    // It is not lost on a look at something else.
    await press('Back to the gear');
    await press('Porch tone, not saved yet');
    await press('Save');
    await says('Porch tone is saved.');
    expect(await profiles()).toEqual(['Porch tone']);
    expect(await heading()).toBe('Porch tone');
  }, 60_000);

  it('has room for a name that is one long word, and for Undo beside it', async () => {
    await open({ tab: 'profile' });
    await press('Measure a sound');
    await record();
    await page.evaluate(`(() => { const field = document.querySelector('${ROOM} input[name=name]'); field.focus(); field.select(); })()`);
    await page.type('W'.repeat(80));
    const names = `${ROOM} :is(h1, .showroom-items b, .showroom-way-in, [role=option]), ${ROOM} footer :is(p, button)`;
    const outside = async () => (await boxes(names)).filter(({ x, width, name }) => name && x + width > LARGE[0]).map(({ name }) => name.slice(0, 20));
    await press('Back to the gear');
    expect(await outside()).toEqual([]);
    await press(`${'W'.repeat(80)}, not saved yet`);
    await press('Save');
    await press('Put on track 1');
    await says('Undo');
    expect(await outside()).toEqual([]);
    const shelf = await page.evaluate<number[]>(`(({ scrollWidth, clientWidth }) => [scrollWidth, clientWidth])(document.querySelector('${ROOM} .showroom-items'))`);
    expect(shelf[0]).toBe(shelf[1]);
  }, 60_000);

  // The window of the system says "cancel" to the page, and that once closed the whole room.
  it('stays when no file is chosen', async () => {
    await open({ tab: 'profile' });
    await press('Measure a sound');
    await page.evaluate(`document.querySelector('${ROOM} input[type=file]').dispatchEvent(new Event('cancel', { bubbles: true }))`);
    await page.rest();
    expect(await heading()).toBe('Measure a sound');
  }, 60_000);

  it('says in plain words what is wrong with a file or a microphone', async () => {
    await open({ size: [844, 390], tab: 'profile' });
    await press('Measure a sound');
    const explains = async (words: string) => {
      await says(words);
      expect((await boxes(`${ROOM} [role=alert]`)).map(({ isInside }) => isInside)).toEqual([true]);
    };
    const choose = (input: number, name: string, text: string) => page.evaluate(`(() => {
      const files = new DataTransfer();
      files.items.add(new File([${JSON.stringify(text)}], ${JSON.stringify(name)}));
      const input = document.querySelectorAll('${ROOM} input[type=file]')[${input}];
      input.files = files.files;
      input.dispatchEvent(new Event('change', { bubbles: true }));
    })()`);
    await choose(0, 'notes.wav', 'hello');
    await explains('Roadie cannot read this file. Choose a WAV, MP3, FLAC, M4A or OGG.');
    await choose(1, 'song.json', '{"hello":1}');
    await explains('This file is not a Roadie profile. Choose one that ends in .rhprofile.json or .rhsound.json.');
    await page.evaluate(PLUG_IN);
    await press('Record a note');
    await page.evaluate('microphone.refuse()');
    await explains('The browser may not use the microphone.');
    await press('Record a note');
    await press('Cancel');
    expect((await boxes(`${ROOM} button`)).map(({ name }) => name)).toContain('Record a note');
  }, 60_000);
});
