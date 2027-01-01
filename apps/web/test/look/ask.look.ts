/**
 * Roadie beside the views: where the keys go, what can be seen of an answer, and what a finger or the Tab key reaches.
 *
 *     npm run test:look
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { browserPath, Look, quoted, type Page } from './browser';

const SIZES = {
  desktop: [1536, 864],
  small: [1180, 720],
  tabletWide: [1024, 768],
  tablet: [820, 1180],
  phone: [390, 844],
  landscape: [844, 390],
  narrow: [320, 640],
} as const;
type Size = keyof typeof SIZES;
const ALL = Object.keys(SIZES) as Size[];

type Box = { left: number; top: number; right: number; bottom: number };

describe.skipIf(!browserPath)('Roadie beside the views', () => {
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

  const FIELD = '.ask-panel .wish .text-field';
  /** The panel, open where the S key opens it, or in Sound design. */
  const open = async (size: Size = 'desktop', { at = 'roadie', query = '' }: { at?: 'roadie' | 'ask'; query?: string } = {}) => {
    page = await look.home({ size: [...SIZES[size]], query });
    await page.rest();
    await page.key('s');
    await page.until('document.querySelector(".roadie-talk")');
    if (at === 'ask') {
      await page.press('Sound design');
      await page.until('document.querySelector(".ask-panel[aria-label=\'Sound design\'] .panel-header h2")');
    }
    await page.rest();
  };
  /** Keys that `page.key` does not know, and those held with others. */
  const press = async (key: string, { shift = false } = {}) => {
    const codes: Record<string, number> = { Tab: 9, Enter: 13, ' ': 32, Escape: 27, PageUp: 33, PageDown: 34, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 };
    const event = { key, code: key === ' ' ? 'Space' : key, windowsVirtualKeyCode: codes[key], modifiers: shift ? 8 : 0 };
    const text = { Enter: '\r', ' ': ' ' }[key];
    await page.send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', text, ...event });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await page.rest();
  };
  const typeByKey = async (words: string) => {
    for (const key of words) await (key === ' ' ? press(key) : page.key(key));
  };
  /** A finger, not the mouse. */
  const touch = async (selector: string) => {
    const { left, top, right, bottom } = await box(selector);
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: (left + right) / 2, y: (top + bottom) / 2 }] });
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.rest();
  };
  const box = (selector: string) =>
    page.evaluate<Box>(`(() => {
      const { left, top, right, bottom } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return { left, top, right, bottom };
    })()`);
  /** Say something to Roadie, and wait for the answer. */
  const say = async (words: string) => {
    const turns = await page.evaluate<number>('document.querySelectorAll(".roadie-turn").length');
    await page.evaluate(`document.querySelector(${JSON.stringify(FIELD)}).focus()`);
    await page.type(words);
    await page.key('Enter');
    await page.until(`document.querySelectorAll(".roadie-turn").length === ${turns + 1}`);
    await page.rest();
  };
  /** As somebody who has used the Tab key. */
  const useKeyboard = () => page.evaluate(`document.documentElement.toggleAttribute('data-keyboard', true)`);
  /** As if the Tab key had led there. */
  const byKeyboard = async (selector: string) => {
    await useKeyboard();
    await page.evaluate(`document.querySelector(${JSON.stringify(selector)}).focus()`);
  };
  /** Words that stand further down in the panel. */
  const find = async (words: string) => {
    await page.evaluate(`[...document.querySelectorAll('.ask-panel button')].find((one) => (one.ariaLabel ?? one.innerText).trim() === ${quoted(words)}).scrollIntoView({ block: 'nearest' })`);
    await page.rest();
    await page.press(words);
  };
  /** The words of those that are not whole inside a box, or that fade out there. */
  const cut = (outer: string, inner: string) =>
    page.evaluate<string[]>(`(() => {
      const outer = document.querySelector(${JSON.stringify(outer)});
      const room = outer.getBoundingClientRect();
      const fades = getComputedStyle(outer).maskImage !== 'none';
      return [...outer.querySelectorAll(${JSON.stringify(inner)})].filter((one) => {
        const { left, right } = one.getBoundingClientRect();
        return fades || left < room.left - 1 || right > room.right + 1 || one.scrollWidth > one.clientWidth + 1;
      }).map((one) => one.innerText);
    })()`);
  /** What one wish brings: two or three sounds, from a service that is pretended. */
  const wish = async (words: string) => {
    await page.evaluate(`document.querySelector(${JSON.stringify(FIELD)}).focus()`);
    await page.type(words);
    await page.key('Enter');
    await page.until('studio.ai.state.designer.phase !== "idle"');
    await page.until('studio.ai.state.designer.phase === "idle"');
    await page.rest();
  };
  const sound = () => page.evaluate<string>('studio.view.project.tracks.find((one) => one.id === studio.view.armed).patch.name');
  const title = () => page.text('.ask-panel h2');
  const NEWEST = '.roadie-turn:last-of-type';
  const value = () => page.evaluate<string>(`document.querySelector(${JSON.stringify(FIELD)}).value`);
  const hasFocus = (selector: string) => page.evaluate<boolean>(`Boolean(document.activeElement?.matches(${JSON.stringify(selector)}))`);
  /** What letters do to the song when no field has them. */
  const STUDIO = `[studio.view.recording, studio.status.state, studio.view.tuner, studio.view.project.cycle.on, studio.view.project.metronome.on]`;

  describe('the field', () => {
    it.each(['roadie', 'ask'] as const)('takes what is typed after Enter as words too, in %s', async (at) => {
      await open('desktop', { at, query: '?ai=pretend' });
      const before = await page.evaluate(STUDIO);
      await page.evaluate(`document.querySelector(${JSON.stringify(FIELD)}).focus()`);
      await page.type(at === 'roadie' ? 'What can you do?' : 'Darker');
      await page.key('Enter');
      await page.until(`document.querySelector('.ask-wish')`);
      await typeByKey('record cracks');
      expect(await value()).toBe('record cracks');
      expect(await page.evaluate(STUDIO)).toEqual(before);

      // Escape gives the keys back to the studio. Only the next one leaves.
      await page.key('Escape');
      expect(await value()).toBe('record cracks');
      await page.key('k');
      expect(await page.evaluate('studio.view.project.metronome.on')).toBe(!(before as unknown[])[4]);
      expect(await page.has(FIELD)).toBe(true);
      await page.key('Escape');
      expect(await page.has('.ask-panel[aria-label="Roadie"]')).toBe(at === 'ask');
    }, 60_000);

    it('is left by the first Escape as long as nothing was sent', async () => {
      await open();
      expect(await hasFocus(FIELD)).toBe(true);
      await page.key('Escape');
      expect(await page.has('.ask-panel')).toBe(false);
    }, 60_000);

    it('lets go when a finger sent it, and while the keyboard of a touchscreen covers the page', async () => {
      await open('phone');
      await page.type('louder');
      await touch('.roadie-controls .wish .button');
      await page.until('document.querySelector(".roadie-turn")');
      expect(await hasFocus(FIELD)).toBe(false);

      await page.evaluate('Object.defineProperty(visualViewport, "height", { configurable: true, get: () => innerHeight - 320 })');
      await say('louder');
      expect(await hasFocus(FIELD)).toBe(false);
    }, 60_000);

    it('says so when what was put in is too long, and keeps what fits', async () => {
      await open();
      await page.type('a'.repeat(400));
      expect((await value()).length).toBe(300);
      expect(await page.text('.roadie-controls')).toContain('300 letters');
    }, 60_000);
  });

  describe('opened on a touchscreen', () => {
    const at = async (size: Size, query = '') => {
      page = await look.home({ size: [...SIZES[size]], query });
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      await page.until(`matchMedia('(pointer: coarse)').matches`, 5000);
      if (size !== 'phone') return;
      await page.evaluate(`import('/src/ui/mobile/state.ts').then(({ phonePart }) => phonePart.set('sounds'))`);
      await page.rest();
    };
    const isOpen = async () => {
      await page.until('document.querySelector(".roadie-talk")', 15_000);
      await page.rest();
    };

    it.each([['phone', '.sound-ways .button:last-child'], ['tablet', '.roadie-button']] as const)(
      'can be read first, and brings up the keyboard with a tap on the field, on %s',
      async (size, button) => {
        await at(size);
        await touch(button);
        await isOpen();
        expect(await hasFocus('.ask-panel h2')).toBe(true);
        await touch(FIELD);
        expect(await hasFocus(FIELD)).toBe(true);
      },
      60_000,
    );

    it('takes the letters of whoever has keys as well', async () => {
      await at('tablet');
      await page.key('s');
      await isOpen();
      expect(await hasFocus(FIELD)).toBe(true);
      await press('Escape');
      expect(await page.has('.ask-panel')).toBe(false);

      await byKeyboard('.roadie-button');
      await press('Enter');
      await isOpen();
      expect(await hasFocus(FIELD)).toBe(true);
    }, 60_000);

    it('shows the wish that goes along to Sound design, and leaves it to be read', async () => {
      await at('phone', '?ai=pretend');
      await touch('.sound-ways .button:last-child');
      await isOpen();
      await say('A warm electric piano in a small club');
      await touch(`${NEWEST} .ask-way`);
      await page.until(`document.querySelector('.ask-panel[aria-label="Sound design"] textarea')`);
      await page.rest();
      expect(await value()).toBe('A warm electric piano in a small club');
      expect(await hasFocus('.ask-panel h2')).toBe(true);
    }, 60_000);
  });

  describe('an answer', () => {
    it.each(ALL)('is read from its beginning, on %s', async (size) => {
      await open(size);
      await say('How do I loop?');
      await say('Commands');
      const talk = await box('.roadie-talk');
      const newest = await box(`${NEWEST} .ask-wish`);
      expect(newest.top).toBeGreaterThanOrEqual(talk.top);
      expect(newest.top).toBeLessThan(talk.top + 40);
    }, 60_000);

    it('offers requests that can be sent with a tap', async () => {
      await open();
      await say('make it purple');
      expect(await page.text(NEWEST)).toContain('nothing was changed');
      await page.press('Tempo 100');
      expect(await page.evaluate('studio.view.project.tempo')).toBe(100);
      expect(await page.text(`${NEWEST} .ask-wish`)).toBe('Tempo 100');
    }, 60_000);

    it('names its page of the guide, which opens in the talk, with a way to all chapters', async () => {
      await open();
      await say('Why is there no sound?');
      await find('Guide · Troubleshooting · No sound');
      await find('Guide · Troubleshooting');
      expect(await page.text(NEWEST)).toContain('Bends sound out of tune');
      await find('Guide');
      expect(await page.text(NEWEST)).toContain('Record, loop and capture');
      expect(await page.evaluate(`document.querySelectorAll('${NEWEST} button').length`)).toBeGreaterThan(15);
    }, 60_000);

    it('takes a wish for a new sound to Sound design, words and all', async () => {
      await open('desktop', { query: '?ai=pretend' });
      await say('A warm electric piano in a small club');
      expect(await page.evaluate('studio.view.canUndo')).toBe(false);
      await page.press('Ask Sound design for this');
      await page.until(`document.querySelector('.ask-panel[aria-label="Sound design"] textarea')`);
      expect(await value()).toBe('A warm electric piano in a small club');
      expect(await hasFocus(FIELD)).toBe(true);
    }, 60_000);

    it('has the keys after a suggestion in the talk was pressed, so that Tab goes on in it', async () => {
      await open();
      await byKeyboard('.roadie-talk .ask-welcome button:last-of-type');
      await press('Enter');
      await page.until('document.querySelector(".roadie-turn")');
      expect(await hasFocus(NEWEST)).toBe(true);
      await press('Tab');
      expect(await hasFocus(`${NEWEST} button`)).toBe(true);
    }, 60_000);

    it('leaves the first suggestions where they were, above it', async () => {
      await open();
      await say('Check my mix');
      await page.evaluate('document.querySelector(".roadie-talk").scrollTo(0, 0)');
      await page.rest();
      // After the way to the help.
      await page.tap('.roadie-talk .ask-welcome button + button');
      expect(await page.text(`${NEWEST} .ask-wish`)).toBe('How do I loop?');
    }, 60_000);
  });

  it.each(['small', 'tabletWide', 'landscape', 'narrow'] as const)('opens at its first suggestion, on %s', async (size) => {
    await open(size);
    const talk = await box('.roadie-talk');
    const first = await box('.roadie-talk .ask-welcome button');
    expect(first.top).toBeGreaterThanOrEqual(talk.top);
    expect(first.bottom).toBeLessThanOrEqual(talk.bottom);
  }, 60_000);

  it.each(ALL)('shows every command whole, on %s', async (size) => {
    await open(size);
    await page.evaluate('studio.dispatch({ type: "playStop" })');
    await page.rest();
    expect(await cut('.roadie-controls .starters', 'button')).toEqual([]);
  }, 60_000);

  it('has room for an answer on a phone on its side', async () => {
    await open('landscape');
    await say('How do I loop?');
    const talk = await box('.roadie-talk');
    expect(talk.bottom - talk.top).toBeGreaterThan(190);
    expect(await page.text('.roadie-head')).toContain('bpm');
    expect((await box(FIELD)).bottom).toBeLessThanOrEqual(390);
  }, 60_000);

  it.each(['desktop', 'phone', 'landscape'] as const)('changes its looks where it says so, and is done with a button or Escape, on %s', async (size) => {
    await open(size);
    expect(await page.text('.roadie-look')).toBe('Change');
    await page.press('Change how Roadie looks');
    const { bottom } = await box(FIELD);
    expect(bottom).toBeLessThanOrEqual(SIZES[size][1]);
    await page.press('Done');
    expect(await page.has('.pick-chooser')).toBe(false);
    expect(await hasFocus('.roadie-look')).toBe(true);
    await page.press('Change how Roadie looks');
    await page.key('Escape');
    expect(await page.has('.pick-chooser')).toBe(false);
    expect(await page.has('.roadie-talk')).toBe(true);
  }, 60_000);

  it('stops the song only while it plays, and says that it is the song', async () => {
    await open();
    const offersToStop = `document.querySelector('.roadie-controls .starters').innerText.includes('Stop')`;
    expect(await page.evaluate(offersToStop)).toBe(false);
    await page.evaluate('studio.dispatch({ type: "playStop" })');
    // The command is drawn a moment after the song has started.
    await page.until(offersToStop, 5000);
    await page.press('Stop the song');
    await page.until('studio.status.state === "stopped"');
    await page.until(`!${offersToStop}`, 5000);
  }, 60_000);

  describe('Sound design', () => {
    const ask = (size: Size = 'desktop') => open(size, { at: 'ask', query: '?ai=pretend' });
    const go = async (to: string) => {
      await page.evaluate(`import('/src/ui/ai/state.ts').then(({ askPage }) => askPage.set('${to}'))`);
      await page.rest();
    };
    const hasKeys = () => page.evaluate<boolean>('document.querySelector(".ask-panel").contains(document.activeElement)');
    const macros = () => page.evaluate<number[]>('studio.view.project.tracks.find((one) => one.id === studio.view.armed).patch.macros');

    it.each(['desktop', 'small', 'tabletWide', 'tablet', 'narrow'] as const)('has room for its titles, on %s', async (size) => {
      await ask(size);
      const isWhole = `(() => {
        const title = document.querySelector('.ask-panel h2');
        const { top, bottom } = title.getBoundingClientRect();
        const head = title.parentElement.getBoundingClientRect();
        return title.scrollWidth <= title.clientWidth && top >= head.top && bottom <= head.bottom;
      })()`;
      expect([await title(), await page.evaluate(isWhole)]).toEqual(['Sound design', true]);
      await go('services');
      expect([await title(), await page.evaluate(isWhole)]).toEqual(['Who should answer?', true]);
    }, 60_000);

    it('says who answers and what it gets where the first wish is typed, with a way to the others', async () => {
      await ask();
      expect(await page.text('.ask-talk')).toContain('Claude answers');
      expect(await page.text('.ask-talk')).toContain('Your songs and your playing stay here');
      await page.tap('.ask-who');
      expect(await title()).toBe('Who should answer?');
      await page.key('Escape');
      expect(await title()).toBe('Sound design');
    }, 60_000);

    it.each(['desktop', 'small', 'tabletWide', 'phone', 'landscape', 'narrow'] as const)('shows what tells the sounds of an answer apart, on %s', async (size) => {
      await ask(size);
      await wish('Worn piano');
      const cutLines = `[...document.querySelectorAll('.idea-name span')].filter((one) => one.scrollHeight > one.clientHeight + 1).map((one) => one.innerText)`;
      expect(await page.evaluate(cutLines)).toEqual([]);
      const talk = await box('.ask-talk');
      const lamp = await box('.idea-name .lamp');
      expect(lamp.left).toBeGreaterThanOrEqual(talk.left);
      // To tune it is offered on the sound itself, and nobody has to scroll for that.
      await page.evaluate(`[...document.querySelectorAll('.idea button')].find((one) => one.innerText.trim() === 'Tune').id = 'tune'`);
      expect((await box('#tune')).bottom).toBeLessThanOrEqual(talk.bottom);
      expect(await cut('.ask-talk .starters', 'button')).toEqual([]);
    }, 60_000);

    it('shows all sounds of an answer at once on a phone on its side', async () => {
      await ask('landscape');
      await wish('Worn piano');
      const talk = await box('.ask-talk');
      const hidden = await page.evaluate(`[...document.querySelectorAll('.idea b, .idea .button')].filter((one) => {
        const { top, bottom } = one.getBoundingClientRect();
        return top < ${talk.top} || bottom > ${talk.bottom};
      }).map((one) => one.ariaLabel ?? one.innerText)`);
      expect(hidden).toEqual([]);
    }, 60_000);

    it('leads back to the sound from before the conversation, also after a second wish', async () => {
      await ask();
      const first = await sound();
      await wish('Worn piano');
      expect(await sound()).toBe('Cellar Keys');
      await wish('Lighter');
      expect(await sound()).toBe('Late Train');
      await page.press('Back to Cellar Keys');
      expect(await sound()).toBe('Cellar Keys');
      await page.press(`Back to ${first}`);
      expect(await sound()).toBe(first);
    }, 60_000);

    it('leaves a sound that can be changed and put back, like every other', async () => {
      await ask();
      await wish('Worn piano');
      const usual = await macros();
      await page.evaluate(`void ['setMacro', 'endGesture'].forEach((type) => studio.dispatch({ type, track: studio.view.armed, index: 0, value: 0.9 }))`);
      await page.rest();
      expect(await macros()).not.toEqual(usual);
      await page.press('Put back');
      expect([await sound(), await macros()]).toEqual(['Cellar Keys', usual]);
      expect(await page.text('.sound-title')).not.toContain('Put back');
    }, 60_000);

    it('goes on with a wish while the panel is closed, and changes nothing until a sound is tried', async () => {
      await ask();
      const first = await sound();
      await page.evaluate(`document.querySelector(${JSON.stringify(FIELD)}).focus()`);
      await page.type('Worn piano');
      await page.key('Enter');
      await page.press('Close');
      expect(await page.has('.ask-panel')).toBe(false);
      const button = () => page.evaluate<string | null>('document.querySelector(".roadie-button").ariaLabel');
      expect(await button()).toBe(null);
      await page.until('studio.ai.state.unseen === "sounds"');
      await page.rest();
      expect(await sound()).toBe(first);
      expect(await page.text('.notice')).toContain('Open Roadie to try them');
      // The notice goes. The button looks glad for as long as they wait, and says so to those who do not see it.
      expect(await button()).toBe('Roadie, new sounds are ready');
      await page.press('Roadie');
      await page.press('Cellar Keys, Low Lamp and Wet Brick are ready');
      expect(await button()).toBe(null);
      expect(await page.evaluate('document.querySelectorAll(".idea").length')).toBe(3);
      expect(await sound()).toBe(first);
      await page.tap('.idea-name');
      expect(await sound()).toBe('Cellar Keys');
    }, 60_000);

    it('gives the words back when a wish is cancelled', async () => {
      await ask();
      await page.type('Worn piano, slow');
      await page.key('Enter');
      await page.press('Cancel');
      expect(await value()).toBe('Worn piano, slow');
      expect(await hasKeys()).toBe(true);
    }, 60_000);

    it('can bring back a conversation that was started over', async () => {
      await ask();
      await wish('Worn piano');
      await find('Start over');
      expect(await page.has('.idea')).toBe(false);
      expect(await sound()).toBe('Cellar Keys');
      await page.press('Bring it back');
      expect(await page.evaluate('document.querySelectorAll(".idea").length')).toBe(3);
    }, 60_000);

    it('shows what a chat app answered, although nobody can be asked for more', async () => {
      await open('phone', { query: '?ai=new' });
      const piano = {
        name: 'Cellar Keys', blurb: 'Worn piano for slow blues.', category: 'keys',
        layers: [{ voice: { type: 'electric', bark: 30, bell: 40, brightness: 35, decaySecs: 6 }, level: 100, transpose: 0, pan: 0 }],
        shape: { amp: 'tape', low: 10, mid: 0, midHz: 900, high: -40, squash: 10, room: 40, width: 50 },
        motion: 'none', macros: { tone: 20, drive: 5, motion: 0, space: 20, echo: 0, sustain: 50 },
        play: { mono: false, glideMs: 0, velocityCurve: 0.75, expression: 0 },
      };
      const reply = JSON.stringify({ say: 'Here you are.', sounds: [piano, { ...piano, name: 'Low Lamp' }] });
      await page.evaluate(`studio.ai.open().then(() => studio.ai.designer.importReply('worn piano', ${quoted(reply)}))`);
      await go('ask');
      expect(await title()).toBe('Sound design');
      expect(await page.evaluate('document.querySelectorAll(".idea").length')).toBe(2);
      await page.tap('.idea-name');
      expect(await sound()).toBe('Cellar Keys');
      expect(await page.has(FIELD)).toBe(false);
      await page.press('Who should answer?');
      expect(await title()).toBe('Who should answer?');
    }, 60_000);

    it('never lets the keys fall out of the panel', async () => {
      await ask();
      const first = await sound();
      await byKeyboard('.ask-welcome .starters button');
      await press('Enter');
      expect(await hasKeys()).toBe(true);
      await page.until('document.querySelector(".idea")');
      await page.rest();
      expect(await hasFocus('.ask-answer')).toBe(true);
      const button = async (words: string) => {
        await page.evaluate(`[...document.querySelectorAll('.ask-panel button')].find((one) => (one.ariaLabel ?? one.innerText).startsWith('${words}')).id = 'pressed'`);
        await byKeyboard('#pressed');
        await press('Enter');
        await page.evaluate(`document.querySelector('#pressed')?.removeAttribute('id')`);
        expect([words, await hasKeys()]).toEqual([words, true]);
      };
      const way = ['Keep Cellar Keys', `Back to ${first}`, 'Claude answers', 'Claude', 'claude-', 'claude-sonnet', 'Test', 'Forget', 'Keep it', 'Ask for a sound'];
      for (const words of way) await button(words);
      expect(await hasFocus(FIELD)).toBe(true);
    }, 60_000);

    it('leads to the pedalboard to tune the sound on the track, and keeps what was done there', async () => {
      await ask();
      await wish('Worn piano');
      await page.press('Tune');
      expect([await page.has('.board'), await page.has('.ask-panel .idea')]).toEqual([true, true]);

      const [tone] = await macros();
      await byKeyboard('.board [role=slider][aria-label="Tone"]');
      await page.key('ArrowUp');
      const [turned] = await macros();
      expect(turned).toBeGreaterThan(tone!);
      await page.tap('.idea:nth-child(2) .idea-name');
      expect(await sound()).toBe('Low Lamp');
      await page.tap('.idea:nth-child(1) .idea-name');
      expect([await sound(), (await macros())[0]]).toEqual(['Cellar Keys', turned]);

      // The way there is the way back.
      await page.press('Tune');
      expect(await page.has('.board')).toBe(false);
    }, 60_000);

    it('makes way for the pedalboard on a phone, and has the conversation when it is opened again', async () => {
      await ask('phone');
      await wish('Worn piano');
      await page.press('Tune');
      expect([await page.has('.board'), await page.has('.ask-panel')]).toEqual([true, false]);
      expect(await sound()).toBe('Cellar Keys');
      await page.key('s');
      await page.press('Sound design');
      expect(await page.evaluate('document.querySelectorAll(".idea").length')).toBe(3);
    }, 60_000);

    it('goes back to the conversation from the page that a problem led to', async () => {
      await ask();
      await wish('bad key');
      await page.press('Change the key');
      expect(await title()).toBe('Claude');
      await page.press('Back to your conversation');
      expect(await title()).toBe('Sound design');
      expect(await value()).toBe('bad key');
    }, 60_000);
  });

  describe('whoever answers', () => {
    const go = async (to: string) => {
      await page.evaluate(`studio.ai.open().then(() => import('/src/ui/ai/state.ts')).then(({ askPage }) => askPage.set('${to}'))`);
      await page.until(`document.querySelector('.ask-panel .ask-page')`);
      await page.rest();
    };
    const at = async (to: string, { size = 'desktop', query = '?ai=new', byFinger = false }: { size?: Size; query?: string; byFinger?: boolean } = {}) => {
      await open(size, { query });
      if (byFinger) await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      await go(to);
    };

    it('is chosen from few rows, and on a phone only from what works there', async () => {
      await at('services', { size: 'phone', byFinger: true });
      const words = (await page.text('.ask-page'))!;
      expect(words).toContain('Sign in with your subscription');
      expect(words).not.toMatch(/this computer|Vault|Ollama/i);
      expect(await page.evaluate(`document.querySelectorAll('.ask-page .row').length`)).toBeLessThan(8);
    }, 60_000);

    it('is asked for with the wish still at hand, which goes along', async () => {
      await open('desktop', { query: '?ai=new' });
      await say('A warm electric piano in a small club');
      await page.press('Ask Sound design for this');
      await page.until(`document.querySelector('.ask-panel .services')`);
      expect(await page.text('.ask-page')).toContain('Your wish waits here: “A warm electric piano in a small club”');
      await page.tap('.services li:nth-child(2) button');
      await page.evaluate(`document.querySelector('.ask-secret').focus()`);
      await page.type('sk-good');
      await page.key('Enter');
      await page.until(`document.querySelector('.ask-footer')`);
      await page.press('Ask for a sound');
      expect([await value(), await hasFocus(FIELD)]).toEqual(['A warm electric piano in a small club', true]);
    }, 60_000);

    it('has a way to the subscription beside every key that one may do without', async () => {
      await at('service');
      await page.press('Sign in with your subscription instead');
      expect(await title()).toBe('Sign in');
    }, 60_000);

    it('is not asked again for a key that lies in the vault', async () => {
      await open('desktop', { query: '?ai=new' });
      await page.evaluate(`localStorage.setItem('roadie-vault-v1', JSON.stringify({ version: 1 }))`);
      await go('service');
      expect(await page.text('.ask-page')).toContain('You have saved keys in the vault of this browser.');
      await page.press('Unlock the vault');
      expect(await title()).toBe('Sign in');
      // It takes the keys of two services, so that it has nothing to give to the others.
      await page.evaluate(`studio.ai.designer.choose('gemini')`);
      await go('service');
      expect(await title()).toBe('Google Gemini');
      expect(await page.text('.ask-page')).not.toContain('vault');
    }, 60_000);

    it('says that the desktop app is not running, also in a browser that was paired with it before', async () => {
      await open('desktop', { query: '?ai=new' });
      await page.evaluate(`{
        const nobody = 'http://127.0.0.1:9';
        localStorage.setItem('roadie-signin-bridge-url', nobody);
        localStorage.setItem('roadie-signin-bridge-token-origin', nobody);
        localStorage.setItem('roadie-signin-bridge-token', 'from-yesterday');
      }`);
      await go('signin');
      await page.until(`document.querySelector('.signin-badge').textContent !== 'Checking' || document.querySelector('.ask-trouble')`);
      expect(await page.text('.signin-badge')).toBe('Not running');
      const words = (await page.text('.ask-page'))!;
      expect(words).toContain('Turn on Allow browser sign-in bridge in Roadie Desktop');
      expect(words).toContain('Check again');
      expect(words).not.toMatch(/fetch/i);
    }, 60_000);

    it('says in plain words what becomes of a key and of a pasted answer', async () => {
      await at('signin');
      const words = await page.evaluate<string>(`(() => {
        const page = document.querySelector('.ask-page');
        const named = [...page.querySelectorAll('[aria-label], [placeholder]')].flatMap((one) => [one.ariaLabel, one.placeholder]);
        return [page.innerText, ...named].join(' ').replace(/\\s+/g, ' ');
      })()`);
      expect(words).toContain('encrypted with a passphrase that only you know');
      expect(words).toContain('paste the whole answer here');
      expect(words).not.toMatch(/JSON|PBKDF2|SHA-|AES|GCM|[Ss]tandalone/);
    }, 60_000);

    it.each(['desktop', 'phone'] as const)('says where it can be seen that a pasted reply is no sound, on %s', async (size) => {
      await at('signin', { size });
      await page.evaluate(`document.querySelector('.signin-paste').focus()`);
      await page.type('Here is a nice recipe');
      await find('Build the sounds');
      await page.until(`document.querySelector('.ask-trouble')`);
      await page.rest();
      const [message, whole] = [await box('.ask-trouble'), await box('.ask-page')];
      expect([message.top >= whole.top, message.bottom <= whole.bottom]).toEqual([true, true]);
    }, 60_000);

    it('keeps the words for developers folded away, and leads to the desktop app and to the guide', async () => {
      await at('apps');
      expect(await page.text('.ask-page')).not.toMatch(/search_gear|AG-UI/);
      expect(await page.evaluate(`[...document.querySelectorAll('.ask-page a')].map((one) => one.href)`)).toEqual([
        'https://getroadie.cloud/guide/get-roadie/',
        'https://getroadie.cloud/guide/let-an-ai-app-do-it/',
      ]);
      await page.press('Details for developers');
      expect(await page.text('.ask-page')).toContain('search_gear');
    }, 60_000);

    it('keeps the key that was refused, hidden, until it is right', async () => {
      await at('service');
      await page.evaluate(`document.querySelector('.ask-secret').focus()`);
      await page.type('sk-a-bad-one');
      await page.press('Use this key');
      await page.until(`document.querySelector('.ask-trouble')`);
      await page.rest();
      const key = () => page.evaluate<string[]>(`(() => { const field = document.querySelector('.ask-secret'); return [field.value, getComputedStyle(field).webkitTextSecurity]; })()`);
      expect(await key()).toEqual(['sk-a-bad-one', 'disc']);
      // Ready to be put right, below what is wrong with it.
      expect(await hasFocus('.ask-secret')).toBe(true);
      expect((await box('.ask-trouble')).bottom).toBeLessThanOrEqual((await box('.ask-secret')).top);
      await page.press('Show the key');
      expect(await key()).toEqual(['sk-a-bad-one', 'none']);
    }, 60_000);

    it('has its key page behind a link that Enter opens', async () => {
      await at('service');
      await page.evaluate(`addEventListener('click', (event) => { if (event.target.closest('a')) { event.preventDefault(); window.opened = event.target.href; } })`);
      await page.evaluate('studio.dispatch({ type: "seek", tick: 960 })');
      await byKeyboard('.ask-link');
      await press('Enter');
      expect(await page.evaluate('window.opened')).toContain('https://');
    }, 60_000);

    it('is gone back from one page at a time after a key was used', async () => {
      await at('service');
      await page.evaluate(`document.querySelector('.ask-secret').focus()`);
      await page.type('sk-good');
      await page.key('Enter');
      await page.until(`document.querySelector('.ask-footer')`);
      await page.rest();
      await page.key('Escape');
      expect(await title()).toBe('Who should answer?');
    }, 60_000);

    it('forgets a key only after a second tap', async () => {
      await at('service', { query: '?ai=pretend' });
      await page.press('Forget');
      expect(await page.evaluate('studio.ai.designer.state.hasKey')).toBe(true);
      await page.press('Forget the key');
      expect(await page.evaluate('studio.ai.designer.state.hasKey')).toBe(false);
    }, 60_000);

    it('has models that the arrow keys go through, as one stop for Tab', async () => {
      await at('models', { query: '?ai=pretend' });
      await page.until(`document.querySelectorAll('.services [role=radio]').length > 5`);
      expect(await page.evaluate(`document.querySelectorAll('.services [role=radio][tabindex="0"]').length`)).toBe(1);
      await byKeyboard('.services [role=radio][aria-checked=true]');
      await page.key('ArrowDown');
      expect(await page.evaluate(`document.activeElement.innerText.split('\\n')[0] === studio.ai.designer.state.model`)).toBe(true);
      expect(await hasFocus('.services li:nth-child(2) [role=radio][aria-checked=true]')).toBe(true);
      expect(await title()).toBe('Choose a model');
    }, 60_000);
  });

  describe('its place', () => {
    const PANEL = '.ask-panel';
    const float = async (size: Size = 'desktop') => {
      await open(size);
      await page.press('Float Roadie');
    };
    type Point = [x: number, y: number];
    const move = (by: 'mouse' | 'finger', kind: 'down' | 'move' | 'up', [x, y]: Point) =>
      by === 'mouse'
        ? page.send('Input.dispatchMouseEvent', {
            type: { down: 'mousePressed', move: 'mouseMoved', up: 'mouseReleased' }[kind],
            x, y, button: 'left', buttons: kind === 'up' ? 0 : 1, clickCount: 1,
          })
        : page.send('Input.dispatchTouchEvent', {
            type: { down: 'touchStart', move: 'touchMove', up: 'touchEnd' }[kind],
            touchPoints: kind === 'up' ? [] : [{ x, y }],
          });
    const drag = async (by: 'mouse' | 'finger', from: Point, to: Point) => {
      if (by === 'finger') await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      await move(by, 'down', from);
      for (let i = 1; i <= 6; i++) {
        await move(by, 'move', [from[0] + ((to[0] - from[0]) * i) / 6, from[1] + ((to[1] - from[1]) * i) / 6]);
        await page.rest();
      }
      await move(by, 'up', to);
      await page.rest();
    };
    /** With no button held. */
    const passOver = async (...points: Point[]) => {
      for (const [x, y] of points) await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y, button: 'none', buttons: 0 });
      await page.rest();
    };
    /** Between the title and the buttons. */
    const heading = async (): Promise<Point> => {
      const { left, top } = await box(`${PANEL} h2`);
      return [left + 12, top + 6];
    };
    const corner = async (): Promise<Point> => {
      const { left, top, right, bottom } = await box('.ask-resize-grip');
      return [(left + right) / 2, (top + bottom) / 2];
    };

    it.each([['mouse', 'desktop'], ['finger', 'tablet']] as const)('is where it was put down with a %s, and as large', async (by, size) => {
      await float(size);
      const before = await box(PANEL);
      const [x, y] = await heading();
      await drag(by, [x, y], [x - 140, y - 60]);
      const moved = await box(PANEL);
      expect([moved.left, moved.top]).toEqual([before.left - 140, before.top - 60]);
      // It does not run after a pointer that passes over it.
      await passOver([x - 100, y - 50], [x - 60, y + 20], [x + 200, y + 200]);
      expect(await box(PANEL)).toEqual(moved);

      const [cx, cy] = await corner();
      await drag(by, [cx, cy], [cx + 60, cy - 40]);
      const sized = await box(PANEL);
      expect([sized.right - sized.left, sized.bottom - sized.top]).toEqual([moved.right - moved.left + 60, moved.bottom - moved.top - 40]);
      await passOver([cx + 40, cy - 60], [cx + 100, cy + 10]);
      expect(await box(PANEL)).toEqual(sized);
    }, 60_000);

    it('is changed with a button that is called what it says', async () => {
      await open('desktop');
      const isCalledWhatItSays = () =>
        page.evaluate(`(({ ariaLabel, innerText }) => (ariaLabel ?? innerText).startsWith(innerText.trim()))(document.querySelector('.ask-float-toggle'))`);
      expect(await isCalledWhatItSays()).toBe(true);
      await page.tap('.ask-float-toggle');
      expect(await page.has('.ask-panel-floating')).toBe(true);
      expect(await isCalledWhatItSays()).toBe(true);
    }, 60_000);

    it.each([['mouse', 'desktop'], ['finger', 'tablet']] as const)('is at the side where a %s drops it, and floats again where it was', async (by, size) => {
      await float(size);
      const [x, y] = await heading();
      const { left } = await box(PANEL);
      await drag(by, [x, y], [x - left, y]);
      expect(await page.has('.ask-panel-floating')).toBe(false);
      expect((await box(PANEL)).left).toBe(0);
      expect(await page.evaluate(`document.querySelector('${PANEL}').className`)).not.toContain('snap');
      await page.press('Float Roadie');
      expect((await box(PANEL)).left).toBeLessThan(left);
    }, 60_000);

    it.each(['desktop', 'small', 'tabletWide', 'tablet'] as const)('floats below the bars, in a corner of the view, on %s', async (size) => {
      await float(size);
      const [width, height] = SIZES[size];
      const panel = await box(PANEL);
      expect(panel.top).toBeGreaterThanOrEqual((await box('.second-row')).bottom);
      expect(panel.right).toBeLessThan(width);
      expect(panel.bottom).toBeLessThan(height);
      // Large enough for a finger.
      const grip = await box('.ask-resize-grip');
      expect(Math.min(grip.right - grip.left, grip.bottom - grip.top)).toBeGreaterThanOrEqual(48);
      const covers = await page.evaluate(`(() => {
        const grip = document.querySelector('.ask-resize-grip').getBoundingClientRect();
        return [...document.querySelectorAll('.ask-panel button, .ask-panel input')].filter((one) => {
          const { left, right, top, bottom } = one.getBoundingClientRect();
          return !one.matches('.ask-resize-grip') && !one.closest('.scrolls') && left < grip.right && right > grip.left && top < grip.bottom && bottom > grip.top;
        }).map((one) => one.ariaLabel ?? one.innerText);
      })()`);
      expect(covers).toEqual([]);
    }, 60_000);

    it('can be moved and sized without dragging, by keyboard too', async () => {
      await float();
      await byKeyboard('.ask-resize-grip');
      await press('Enter');
      await page.press('Upper left');
      const { left, right } = await box(PANEL);
      expect(left).toBeLessThan(40);
      await page.tap('.ask-resize-grip');
      await page.press('Large');
      const sized = await box(PANEL);
      expect(sized.right - sized.left).toBeGreaterThan(right - left);
    }, 60_000);

    it('does not leave its side because of a double-click', async () => {
      await open();
      const [x, y] = await heading();
      for (const clickCount of [1, 2]) {
        for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount });
      }
      await page.rest();
      expect(await page.has('.ask-panel-floating')).toBe(false);
    }, 60_000);

    it('gives the keys back to the button that opened it', async () => {
      await open();
      await page.key('Escape');
      expect(await page.has(PANEL)).toBe(false);
      expect(await hasFocus('.roadie-button')).toBe(true);
      await useKeyboard();
      await press('Enter');
      expect(await hasFocus(FIELD)).toBe(true);
      await page.press('Close');
      expect(await hasFocus('.roadie-button')).toBe(true);
    }, 60_000);
  });
});
