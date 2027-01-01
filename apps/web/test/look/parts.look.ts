/**
 * The parts of the app that are fetched when they are wanted, over a connection that is slow or gone. Only a real
 * browser can lose a module on the way:
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, type Page } from './browser';

type Size = [number, number];
const LARGE: Size = [1536, 864];
const PHONE: Size = [390, 844];
const LANDSCAPE: Size = [844, 390];
const NARROW: Size = [320, 640];

interface Part {
  /** As the app says it within a sentence. */
  name: string;
  /** Addresses of what it is made of. */
  files: string;
  open: (page: Page) => Promise<void>;
  /** Something that is only there once the part is. */
  sign: string;
  /** The word that leads out of it. */
  out: string;
}
const CONTROLLER: Part = {
  name: 'the controller',
  files: '*/src/ui/controller/*',
  open: (page) => page.evaluate(`import('/src/ui/frame/state.ts').then((state) => state.openController(studio))`),
  sign: '.controller',
  out: 'Exit',
};
const SHOWROOM: Part = {
  name: 'the showroom',
  files: '*/src/ui/showroom/*',
  open: (page) => page.evaluate(`import('/src/ui/frame/state.ts').then((state) => state.openShowroom())`),
  sign: '.guitar-showroom[open]',
  out: 'Close',
};
const PLAY_A_SONG: Part = {
  name: 'Play a song',
  files: '*/src/ui/songs/PlaySong.tsx*',
  open: async (page) => {
    await page.tap('.song-button');
    await page.tap('.song-play-entry');
  },
  sign: '#stage-title',
  out: 'Back to songs',
};
const WHOLE: [string, Part, Size][] = [
  ['the controller on a phone', CONTROLLER, PHONE],
  ['the controller on a phone on its side', CONTROLLER, LANDSCAPE],
  ['the showroom on a computer', SHOWROOM, LARGE],
  ['the showroom on a small phone', SHOWROOM, NARROW],
  ['Play a song on a computer', PLAY_A_SONG, LARGE],
  ['Play a song on a phone', PLAY_A_SONG, PHONE],
];
const atStart = (name: string) => name[0]!.toUpperCase() + name.slice(1);

describe.skipIf(!browserPath)('parts that are fetched when they are wanted', () => {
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

  const home = async (size: Size) => {
    page = await look.home({ size });
    await page.send('Network.enable');
  };
  /** Files that get lost from now on. None: the connection is back. */
  const lose = (...urls: string[]) => page.send('Network.setBlockedURLs', { urls });
  /** Every answer takes so many seconds from now on. */
  const slowDown = (seconds: number) =>
    page.send('Network.emulateNetworkConditions', { offline: false, latency: seconds * 1000, downloadThroughput: -1, uploadThroughput: -1 });
  const says = (words: string) => page.until(`document.body.innerText.includes(${JSON.stringify(words)})`, 8000);
  const focused = () => page.evaluate<string>('document.activeElement.innerText.trim()');
  /** The song button answers, so nothing lies over the app and nothing holds it back. */
  const expectAppBack = async () => {
    if (!(await page.has('.sheet'))) await page.tap('.song-button');
    await page.until('document.querySelector(".sheet .song-play-entry")', 4000);
  };

  it.each(WHOLE)('fetches %s again once the connection is back', async (_, part, size) => {
    await home(size);
    await lose(part.files);
    await part.open(page);
    await says(`${atStart(part.name)} could not be loaded`);
    expect(await focused()).toBe(`${atStart(part.name)} could not be loaded`);
    await lose();
    await page.press('Try again');
    await page.until(`document.querySelector(${JSON.stringify(part.sign)})`, 15_000);
    expect(await page.evaluate('document.body.innerText.includes("could not be loaded")')).toBe(false);
  }, 60_000);

  it.each(WHOLE)('leads out of %s when it could not be loaded', async (_, part, size) => {
    await home(size);
    await lose(part.files);
    await part.open(page);
    await says(`${atStart(part.name)} could not be loaded`);
    await page.press(part.out);
    await expectAppBack();
  }, 60_000);

  it.each(WHOLE)('says that %s is on its way, and lets one turn back', async (_, part, size) => {
    await home(size);
    await slowDown(20);
    await part.open(page);
    await says(`Opening ${part.name}…`);
    await page.press(part.out);
    await expectAppBack();
  }, 60_000);

  it('closes a part that could not be loaded with Escape, and only that', async () => {
    await home(LARGE);
    await page.tap('.roadie-button');
    await page.until('document.querySelector(".ask-panel")');
    await lose(SHOWROOM.files);
    await SHOWROOM.open(page);
    await says('The showroom could not be loaded');
    await page.key('Escape');
    expect(await page.evaluate('document.body.innerText.includes("could not be loaded")')).toBe(false);
    expect(await page.has('.ask-panel')).toBe(true);
  }, 60_000);

  it('offers a way out of a part that broke after it was there', async () => {
    await home(PHONE);
    await page.evaluate(`Object.defineProperty(navigator, 'wakeLock', { get() { throw new Error('broken on purpose'); } })`);
    await CONTROLLER.open(page);
    await says('The controller stopped working');
    await page.press('Exit');
    await expectAppBack();
  }, 60_000);

  it.each<[string, Size]>([['a computer', LARGE], ['a tablet', [800, 1180]]])('keeps the ways out of Create as they look with it, on %s', async (_, size) => {
    await home(size);
    await lose('*/src/ui/create/CreateView*');
    await page.tap('.second-row [data-value=create]');
    await says('Create could not be loaded');
    const look = async () => {
      // No way lies below the pointer, and none of them is changing.
      await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: size[0] - 2, y: 2 });
      await page.evaluate('new Promise((done) => setTimeout(done, 300))');
      return page.evaluate<unknown[]>(`[...document.querySelectorAll('.create-nav, .create-nav button')].map((one) => {
        const { width, height } = one.getBoundingClientRect();
        const { backgroundColor, color, fontSize, borderTopWidth } = getComputedStyle(one);
        return [one.innerText.trim().split(/\\s+/).join(' '), Math.round(width), Math.round(height), backgroundColor, color, fontSize, borderTopWidth];
      })`);
    };
    const before = await look();
    await lose();
    await page.press('Try again');
    await page.until('document.querySelector(".create")', 15_000);
    expect(before).toEqual(await look());
  }, 60_000);

  it('says so in the place of a view that could not be loaded, while the song plays on', async () => {
    await home(LARGE);
    await page.evaluate(`studio.dispatch({ type: 'newProject', template: 'slowSoul' })`);
    await lose('*/src/ui/arrange/*');
    await page.tap('.second-row [data-value=arrange]');
    await says('Arrange could not be loaded');
    await page.press('Play');
    await page.until('studio.status.state === "playing"', 8000);
    await lose();
    await page.press('Try again');
    await page.until('document.querySelector(".arrange")', 15_000);
    expect(await page.evaluate('studio.status.state')).toBe('playing');
  }, 60_000);

  it.each([['its field', true], ['its title', false]])('leaves the cursor where somebody types when Roadie comes late, and gives it to %s when nobody does', async (_, byButton) => {
    await home(LARGE);
    await page.evaluate(`import('/src/ui/selection.ts').then((it) => it.setSelection({ view: 'play' }))`);
    await page.evaluate(`import('/src/ui/parts.ts').then(({ askRoadie }) => {
      const { fetch } = askRoadie;
      askRoadie.fetch = () => new Promise((done) => (window.letCome = done)).then(fetch);
    })`);
    const isOpen = (value: boolean) => page.evaluate(`import('/src/ui/store.ts').then((it) => it.askPanel.set(${value}))`);
    await (byButton ? page.tap('.roadie-button') : isOpen(true));
    await page.press('Which song?');
    await page.type('bl');
    expect(await page.has('.ask-panel')).toBe(false);
    await page.evaluate('letCome()');
    await page.until('document.querySelector(".ask-panel")', 15_000);
    await page.rest();
    await page.type('ues');
    expect(await page.evaluate(`document.querySelector('.song-field input').value`)).toBe('blues');
    await page.key('Escape');
    expect(await focused()).toBe('Which song?');
    // It is here now, and nobody types.
    await isOpen(false);
    await page.rest();
    await (byButton ? page.tap('.roadie-button') : isOpen(true));
    await page.until('document.querySelector(".ask-panel")?.contains(document.activeElement)', 4000);
    expect(await page.evaluate(`document.activeElement.matches('${byButton ? 'input, textarea' : 'h2'}')`)).toBe(true);
  }, 60_000);

  it('says in the panel that Roadie could not be loaded', async () => {
    await home(LARGE);
    await lose('*/src/ui/ai/AskPanel.tsx*');
    await page.tap('.roadie-button');
    await says('Roadie could not be loaded');
    await lose();
    await page.press('Try again');
    await page.until('document.querySelector(".ask-panel")', 15_000);
  }, 60_000);
});
