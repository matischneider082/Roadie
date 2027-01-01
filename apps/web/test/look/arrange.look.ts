/**
 * Arrange and the notes of a block, as hands meet them. What a drop, a key or a tap takes away is said, and comes back
 * with one Undo. Nothing needs a pointer, and the focus never falls into nothing. On a phone everything is in reach.
 */
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { PretendHost } from '../jam-host';
import { browserPath, Look, type Page } from './browser';

type Size = [width: number, height: number];
const DESKTOP: Size = [1536, 864];
const SMALL: Size = [1180, 720];
const TABLET: Size = [820, 1180];
const PHONE: Size = [390, 844];
const LANDSCAPE: Size = [844, 390];
const LOW: Size = [667, 375];
const NARROW: Size = [320, 640];

const BAR = 3840;
const REPLACED = 'This replaced part of another block. Undo brings it back.';

/** Helpers in the page. */
const HELP = `
  window.tracks = () => studio.view.project.tracks;
  window.blocks = () => tracks().map(({ regions }) =>
    regions.map(({ name, start, len }) => name + ' ' + (start / ${BAR} + 1) + '-' + (start + len) / ${BAR}).join(', '));
  window.named = (e) => e === document.body ? 'nothing' : (e.ariaLabel ?? e.innerText).replace(/\\s+/g, ' ').trim();
  window.isSeen = (e) => Boolean(e?.getClientRects().length);
  window.meet = (a, b) => {
    const [p, q] = [a, b].map((e) => e.getBoundingClientRect());
    return Math.min(p.right, q.right) - Math.max(p.left, q.left) > 1 && Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top) > 1;
  };
`;

describe.skipIf(!browserPath)('Arrange', { timeout: 120_000 }, () => {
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

  const goThere = async () => {
    await page.evaluate(HELP);
    await page.evaluate(`import('/src/ui/selection.ts').then((m) => { window.selection = m; m.setSelection({ view: 'arrange' }); })`);
    await page.until('document.querySelector(".arrange-bar")');
    await page.rest();
  };
  /** Slow soul: no block on the keys; the bass, the pad and the drums have one of eight bars, and the cycle goes along them. */
  const start = async (size: Size, { touch = false } = {}) => {
    page = await look.home({ size });
    if (touch) await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 2 });
    await page.openSlowSoul();
    await goThere();
  };
  const [BASS, PAD, DRUMS] = [1, 2, 3];
  const SONG = ['', 'Bass 1-8', 'Pad 1-8', 'Slow soul 1-8'];

  const dispatch = (action: { type: string; [more: string]: unknown }) => page.evaluate(`studio.dispatch(${JSON.stringify(action)})`).then(page.rest);
  const blocks = () => page.evaluate<string[]>('blocks()');
  const revision = () => page.evaluate<number>('studio.view.revision');
  const regionOf = (track: number, index = 0) => page.evaluate<number>(`tracks()[${track}].regions[${index}].id`);
  const choose = async (track: number, index = 0) => {
    const region = await regionOf(track, index);
    await page.evaluate(`selection.setSelection({ region: ${region} })`).then(page.rest);
  };
  const split = async (track: number, bar: number) => dispatch({ type: 'splitRegion', region: await regionOf(track), at: bar * BAR });
  const armed = () => page.evaluate<number>('tracks().findIndex(({ id }) => id === studio.view.armed)');
  const said = () => page.text('.arrange-said[role=status]');
  const focus = () => page.evaluate<string>('named(document.activeElement)');
  const told = async () => {
    await page.until('document.querySelector(".notice")', 5000);
    return page.text('.notice');
  };
  const undo = () => page.key('z', 'ctrl');
  /** `Page.key` holds no Alt. */
  const withAlt = async (key: string, windowsVirtualKeyCode: number) => {
    const event = { key, code: key, modifiers: 1, windowsVirtualKeyCode };
    await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...event });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await page.rest();
  };
  /** An entry of the menu that is open, by its first line. */
  const pick = (label: string) =>
    page
      .evaluate(`[...document.querySelectorAll('.menu .row')].find((e) => e.querySelector('b').innerText === ${JSON.stringify(label)})?.setAttribute('data-pick', '')`)
      .then(() => page.tap('[data-pick]'));
  /** The words at the foot, which in a narrow view stand behind Add. */
  const add = async (what: 'Track' | 'Drummer') => {
    if (await page.evaluate(`[...document.querySelectorAll('.arrange-bar button')].some((e) => isSeen(e) && e.innerText.trim() === '${what}')`)) return page.press(what);
    await page.press('Add');
    await pick(what);
  };
  /** In the middle of a track at a bar, as long as all eight bars are in sight: bar 1 is 28 px from the edge, and the end 56 px. */
  const at = (bar: number, track: number) =>
    page.evaluate<[number, number]>(`(() => {
      const { left, width } = document.querySelector('.lanes').getBoundingClientRect();
      const { top, height } = document.querySelectorAll('.track')[${track}].getBoundingClientRect();
      return [left + 28 + (${bar} / 8) * (width - 84), top + height / 2];
    })()`);
  /** With the mouse, or a finger that first rests on it. `meanwhile` is asked before it is let go. */
  const drag = async ([x, y]: [number, number], [toX, toY]: [number, number], finger: boolean, meanwhile: () => Promise<void>) => {
    const button = { button: 'left', clickCount: 1 };
    if (finger) {
      await page.fingers('touchStart', [[x, y]]);
      await new Promise((done) => setTimeout(done, 700));
    } else await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, buttons: 1, ...button });
    for (let i = 1; i <= 8; i++) {
      const [nowX, nowY] = [x + ((toX - x) * i) / 8, y + ((toY - y) * i) / 8];
      if (finger) await page.fingers('touchMove', [[nowX, nowY]]);
      else await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: nowX, y: nowY, buttons: 1, ...button });
    }
    await page.rest();
    await meanwhile();
    if (finger) await page.fingers('touchEnd', []);
    else await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: toX, y: toY, buttons: 0, ...button });
    await page.rest();
  };

  describe('says what is lost, and one Undo brings it back', () => {
    it.each<[string, Size, boolean]>([['the mouse', DESKTOP, false], ['a finger', PHONE, true]])('after a drop by %s', async (_, size, finger) => {
      await start(size, { touch: finger });
      await split(BASS, 1);
      const [before, stood] = [await blocks(), await revision()];
      expect(before[BASS]).toBe('Bass 1-1, Bass 2-8');
      // Within what a phone shows: the first bar onto the pad below it.
      await drag(await at(0.4, BASS), await at(0.4, PAD), finger, async () => expect(await revision()).toBe(stood));
      expect(await blocks()).toEqual(['', 'Bass 2-8', 'Bass 1-1, Pad 2-8', 'Slow soul 1-8']);
      expect(await told()).toBe(REPLACED);
      await page.evaluate('document.activeElement.blur()');
      await undo();
      expect(await blocks()).toEqual(before);
    });

    it('with keys: Up and Down lead to the next track, and only with Alt does the block come along', async () => {
      await start(DESKTOP);
      await choose(PAD);
      await page.key('ArrowDown');
      expect([await armed(), await said(), await blocks()]).toEqual([1, 'Nothing selected', SONG]);
      // Left and Right go on with a block of that track.
      await page.key('ArrowRight');
      expect(await said()).toBe('Bass, bars 1 to 8, on Molasses Bass');
      await withAlt('ArrowDown', 40);
      expect(await blocks()).toEqual(['', '', 'Bass 1-8', 'Slow soul 1-8']);
      expect(await said()).toBe('Bass, bars 1 to 8, on Silver Screen Strings');
      expect(await told()).toBe(REPLACED);
      await undo();
      expect(await blocks()).toEqual(SONG);
    });

    it.each<[string, Size]>([['desktop', DESKTOP], ['tablet', TABLET], ['phone', PHONE]])('before a drummer is added, on a %s', async (_, size) => {
      await start(size);
      await add('Drummer');
      const plan = () => page.text('.sheet-answer [role=status]');
      expect(await plan()).toBe('Plays bars 1 to 8, where the cycle is. Replaces Slow soul.');
      await page.press('4');
      expect(await plan()).toBe('Plays bars 1 to 4, where the cycle is. Replaces part of Slow soul.');
      // A tap lets a pattern be heard. Nothing is in the song yet.
      const sounding = () => page.evaluate<boolean>('studio.status.previewingGroove');
      await page.tap('.sheet [role=radio][aria-checked=false]');
      await page.until('studio.status.previewingGroove', 5000);
      expect(await blocks()).toEqual(SONG);
      await page.tap('.sheet [role=radio][aria-checked=true]');
      await page.until('!studio.status.previewingGroove', 5000);
      await page.tap('.sheet [role=radio][aria-checked=true]');
      await page.press('Add drummer');
      await page.until('!studio.status.previewingGroove', 5000);
      expect([await page.has('.sheet'), await sounding()]).toEqual([false, false]);
      expect((await blocks())[DRUMS]).toMatch(/^.+ 1-4, Slow soul 5-8$/);
      expect(await told()).toBe(REPLACED);
      expect(await said()).toMatch(/, bars 1 to 4, on /);
      await undo();
      expect(await blocks()).toEqual(SONG);
    });

    it('about a drummer for a song that is longer than any pattern can be', async () => {
      await start(DESKTOP);
      await dispatch({ type: 'setCycle', cycle: { on: false, start: 0, end: 4 * BAR } });
      await dispatch({ type: 'moveRegion', region: await regionOf(DRUMS), toTrack: await page.evaluate(`tracks()[${DRUMS}].id`), start: 40 * BAR });
      await add('Drummer');
      expect(await page.text('.sheet-answer [role=status]')).toMatch(/^Plays bars 1 to 32\b/);
    });

    it('after a track is deleted, and the keys go on beside it', async () => {
      await start(DESKTOP);
      await page.key('Tab');
      await page.press('More for Silver Screen Strings');
      // With the keys from here on, as somebody who listens to the page.
      await page.evaluate(`document.documentElement.dataset.keyboard = ''`);
      await page.key('End');
      for (let i = 0; i < 12 && (await focus()) !== 'Delete track'; i++) await page.key('ArrowDown');
      await page.key('Enter');
      expect(await told()).toBe('Silver Screen Strings is deleted. Undo brings it back.');
      expect(await focus()).toMatch(/^Soft Shoe Brushes/);
      await undo();
      expect(await blocks()).toEqual(SONG);
    });
  });

  it.each<[string, Size]>([['desktop', DESKTOP], ['phone', PHONE]])('tries one sound after the other on a new track, and shows that, on a %s', async (_, size) => {
    await start(size);
    const names = () => page.evaluate<string[]>('tracks().map(({ name }) => name)');
    const before = await names();
    await add('Track');
    await page.tap('.sheet .choice:nth-child(1)');
    const [first] = (await names()).slice(-1);
    expect(await page.text('.sheet-answer [role=status]')).toBe(`${first} is added. Another sound takes its place.`);
    await page.tap('.sheet .choice:nth-child(2)');
    const after = await names();
    expect([after.length, after.at(-1) === first]).toEqual([before.length + 1, false]);
    expect(await page.text('.sheet h2')).toBe('Add a track');
    await page.press('Done');
    expect(await page.has('.sheet')).toBe(false);
    expect(
      await page.evaluate(`(() => {
        const [head, column] = ['.track:last-child', '.track-column'].map((one) => document.querySelector(one).getBoundingClientRect());
        return head.top >= column.top - 1 && head.bottom <= column.bottom + 1;
      })()`),
      'the new track is in sight',
    ).toBe(true);
    // One step for the sounds, and one for the track.
    await undo();
    expect((await names()).at(-1)).toBe(first);
    await undo();
    expect(await names()).toEqual(before);
  });

  it('takes the keyboard from sound to sound with the arrow keys, and past all of them with one Tab', async () => {
    await start(DESKTOP);
    await add('Track');
    const names = await page.evaluate<string[]>(`[...document.querySelectorAll('.sheet .choice b')].map((one) => one.innerText)`);
    expect(names.length).toBeGreaterThan(5);
    const here = () => page.evaluate<string>(`document.activeElement.querySelector('b')?.innerText ?? document.activeElement.innerText`);
    await page.evaluate(`document.querySelector('.sound-kinds [aria-checked=true]').focus()`);
    await page.key('Tab');
    expect(await here()).toBe(names[0]);
    await page.key('End');
    expect(await here()).toBe(names.at(-1));
    await page.key('Home');
    await page.key('ArrowRight');
    expect(await here()).toBe(names[1]);
    await page.key('Enter');
    await page.until(`tracks().at(-1).patch.name === ${JSON.stringify(names[1])}`);
    await page.key('Tab');
    expect(await here()).toBe('Hear it');
  });

  // On a phone guests have a page of their own, without Arrange.
  it.each<[string, Size]>([['desktop', DESKTOP], ['phone', PHONE]])('says why a full song gets no other track, on a %s', async (_, size) => {
    await start(size);
    const count = () => page.evaluate<number>('tracks().length');
    const preset = await page.evaluate<string>('studio.catalog.patches[0].id');
    for (let i = await count(); i < 16; i++) await dispatch({ type: 'addTrack', preset });
    await add('Track');
    expect(await page.text('.sheet .sheet-note')).toBe('A song can hold 16 tracks. Delete one to make room.');
    expect([await page.has('.sheet .choice'), await count()]).toEqual([false, 16]);
  });

  it.each<[string, Size]>([['desktop', DESKTOP], ['tablet', TABLET]])('asks a guest, who has no Undo, before something is gone for good, on a %s', async (_, size) => {
    const host = new PretendHost();
    page = await look.guest({ size, host });
    await goThere();
    const own = await page.evaluate<number>('tracks().findIndex(({ id }) => id === studio.jam.me.track)');
    expect(own).toBe(BASS);
    await choose(own);
    await page.tap('.arrange-bar .action.danger');
    expect(await page.text('.leave-question p')).toBe('Delete Bass? Only Mira can bring it back.');
    expect(await faults()).toEqual([]);
    await page.press('Cancel');
    expect([await page.has('.leave-question'), (await blocks())[own], await focus()]).toEqual([false, 'Bass 1-8', 'Delete']);
    // The same with the key, and the answer with the keys as well.
    await page.key('Delete');
    await page.key('Tab');
    expect(await focus()).toBe('Cancel');
    await page.key('Tab');
    expect(await focus()).toBe('Delete');
    await page.key('Enter');
    await page.until(`tracks()[${own}].regions.length === 0`, 5000);
    await page.rest();
    expect([await page.has('.leave-question'), await focus()]).not.toContain('nothing');
  });

  it('answers a guest who taps the ruler or the cycle', async () => {
    const host = new PretendHost();
    host.refuse = ({ type }) => (type === 'seek' ? 'Only the host starts and stops the song at the moment.' : type === 'setCycle' ? 'The host can allow you to do that.' : null);
    page = await look.guest({ size: DESKTOP, host });
    await goThere();
    // Nothing there can be reached that would only say no.
    expect(await page.evaluate('document.querySelectorAll(".ruler-handle").length')).toBe(0);
    const [left, top] = await page.evaluate<[number, number]>(`(() => {
      const { left, top } = document.querySelector('.lanes').getBoundingClientRect();
      return [left, top];
    })()`);
    await page.click(left + 300, top + 60);
    expect(await told()).toBe('Only Mira starts and stops the song at the moment.');
    await page.click(left + 300, top + 20);
    await page.until('document.querySelector(".notice")?.innerText.startsWith("Mira can")', 5000);
  });

  describe('keeps a recording on the track that it was asked for', () => {
    const notesOf = async (track: number) => {
      const region = await regionOf(track);
      await page.evaluate(`selection.setSelection({ region: ${region}, editor: ${region} })`);
      await page.until('document.querySelector(".editor")', 15_000);
      await page.rest();
    };
    const isOn = (what: string) => page.evaluate<number>(`tracks().findIndex(({ id }) => id === studio.view.${what})`);
    // All three ways: it runs at once, after two slow bars, or from the first note on.
    it.each(['recording', 'countIn', 'waiting'])('while it is %s', async (state) => {
      await start(DESKTOP);
      const [KEYS, mode] = [0, state === 'waiting' ? 'firstNote' : 'countIn'];
      const metronome = { ...(await page.evaluate<object>('studio.view.project.metronome')), countInBars: state === 'countIn' ? 2 : 0 };
      await dispatch({ type: 'setMetronome', metronome });
      await dispatch({ type: 'setTempo', bpm: 40 });
      const record = async () => {
        await page.evaluate(`import('/src/ui/frame/state.ts').then(({ recordMode, pressRecord }) => { recordMode.set('${mode}'); pressRecord(studio); })`);
        await page.until(`studio.status.state === '${state}'`, 15_000);
      };
      const hasBegun = () => page.evaluate<boolean>('studio.view.recording !== null');
      const takenOn = async () => {
        // What was opened or closed was so before the take began.
        expect(await hasBegun()).toBe(state === 'recording');
        if (state === 'waiting') await page.evaluate('studio.touchOn(1, 60, 90)');
        await page.until('studio.view.recording', 60_000);
        return isOn('recording.track');
      };

      // The notes of the bass are open, it is asked for, and they are closed.
      await dispatch({ type: 'armTrack', track: await page.evaluate(`tracks()[${KEYS}].id`) });
      await notesOf(BASS);
      expect(await armed()).toBe(BASS);
      await record();
      await page.press('Done');
      expect(await takenOn()).toBe(BASS);
      await page.evaluate('studio.touchOff(1)');
      await dispatch({ type: 'playStop' });
      await page.until('studio.status.state === "stopped" && !studio.view.recording', 15_000);

      // The keys are asked for, and somebody looks at the notes of the pad.
      await dispatch({ type: 'armTrack', track: await page.evaluate(`tracks()[${KEYS}].id`) });
      await record();
      await notesOf(PAD);
      expect(await takenOn()).toBe(KEYS);
    });
  });

  describe('without a pointer', () => {
    it('leads to the playhead and the ends of the cycle, and each time a key is held is one step', async () => {
      await start(DESKTOP);
      const cycle = () => page.evaluate<[number, number]>(`[studio.view.project.cycle.start, studio.view.project.cycle.end].map((tick) => tick / ${BAR} + 1)`);
      const words = () => page.evaluate<string>('document.activeElement.getAttribute("aria-valuetext")');
      await page.evaluate('document.querySelector(".lanes").focus()');
      await page.key('Tab', 'shift');
      expect([await focus(), await words()]).toEqual(['End of the cycle', 'Bar 9']);
      const ring = () => page.evaluate<string>('getComputedStyle(document.activeElement).outlineStyle');
      expect(await ring()).toBe('solid');
      const hold = { key: 'ArrowLeft', code: 'ArrowLeft', windowsVirtualKeyCode: 37 };
      for (let i = 0; i < 3; i++) await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...hold, autoRepeat: i > 0 });
      await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...hold });
      await page.rest();
      expect([await cycle(), await words()]).toEqual([[1, 6], 'Bar 6']);
      await undo();
      expect(await cycle()).toEqual([1, 9]);

      await page.key('Tab', 'shift');
      expect(await focus()).toBe('Start of the cycle');
      await page.key('ArrowRight', 'shift');
      await page.key('ArrowRight');
      expect([await cycle(), await words()]).toEqual([[2, 9], 'Bar 2']);

      await page.key('Tab', 'shift');
      expect([await focus(), await words(), await ring()]).toEqual(['Playhead', 'Bar 1', 'solid']);
      await page.key('ArrowRight');
      await page.key('ArrowUp');
      await page.until(`Math.round(studio.playheadTick()) === ${2 * BAR}`, 5000);
      await page.until('document.activeElement.getAttribute("aria-valuetext") === "Bar 3"', 5000);
      // And from there on to the blocks, where the arrows choose one.
      for (let i = 0; i < 3; i++) await page.key('Tab');
      expect(await focus()).toBe('Timeline');
    });

    it('chooses, changes and writes notes, and comes back to where it began', async () => {
      await start(DESKTOP);
      await page.key('ArrowDown');
      await page.key('ArrowRight');
      await page.key('Tab');
      await page.evaluate(`[...document.querySelectorAll('.arrange-bar .action')].find((e) => e.innerText.trim() === 'Edit').focus()`);
      await page.key('Enter');
      expect(await focus()).toBe('Notes');
      const notes = () => page.evaluate<[number, number, number, number][]>(`tracks()[${BASS}].regions[0].notes.map(({ key, start, len, vel }) => [key, start, len, vel])`);
      const words = () => page.text('.editor .arrange-said');
      const before = await notes();
      const [[key, , len, vel]] = before as [[number, number, number, number]];
      // What has nothing to do yet says so, and both halves have a heading to go to.
      const idle = () => page.evaluate('[...document.querySelectorAll(".editor .action[aria-disabled=true]")].map(named)');
      expect([await words(), await idle()]).toEqual(['No note selected', ['Octave down', 'Octave up', 'Delete']]);
      expect(await page.evaluate('[...document.querySelectorAll(".arrange h2")].map((e) => e.textContent)')).toEqual(['Tracks', 'Bass']);
      await page.key('ArrowRight');
      expect([await words(), await idle(), await page.text('.editor-title small')]).toEqual(['D2, bar 1, beat 1', [], 'D2, bar 1, beat 1']);
      await page.key('ArrowUp');
      await page.key('ArrowUp', 'shift');
      await page.key('ArrowRight', 'shift');
      await page.key('+');
      const [[higher, , longer, louder]] = (await notes()) as [[number, number, number, number]];
      expect([higher, longer > len, louder]).toEqual([key + 13, true, vel + 6]);
      for (let i = 0; i < 4; i++) await undo();
      expect(await notes()).toEqual(before);
      // One is written behind the one that is chosen, and goes again. A key that is held writes no row of them.
      const enter = { key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 };
      for (let i = 0; i < 5; i++) await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', autoRepeat: i > 0, ...enter });
      await page.send('Input.dispatchKeyEvent', { type: 'keyUp', ...enter });
      await page.rest();
      expect((await notes()).length).toBe(before.length + 1);
      await page.key('Delete');
      expect(await notes()).toEqual(before);
      await page.key('ArrowRight');
      await page.key('Escape');
      expect([await words(), await page.has('.editor')]).toEqual(['No note selected', true]);
      await page.key('Escape');
      expect([await page.has('.editor'), await focus(), await said()]).toEqual([false, 'Edit', 'Bass, bars 1 to 8, on Molasses Bass']);
    });

    it('keeps the focus through names, panels and sheets', async () => {
      await start(DESKTOP);
      await page.key('Tab');
      const reach = (label: string) => page.evaluate(`[...document.querySelectorAll('button')].find((e) => isSeen(e) && named(e) === ${JSON.stringify(label)}).focus()`);
      const down = async (label: string) => {
        for (let i = 0; i < 12 && !(await focus()).startsWith(label); i++) await page.key('ArrowDown');
        await page.key('Enter');
      };
      await reach('More for Molasses Bass');
      await page.key('Enter');
      await down('Rename');
      expect(await focus()).toBe('Track name');
      await page.type('Low end');
      await page.key('Enter');
      expect(await focus()).toMatch(/^Low end/);

      await choose(BASS);
      for (const [panel, leave] of [['Tidy timing', 'Escape'], ['Transpose', 'Escape']] as const) {
        await reach('More');
        await page.key('Enter');
        await down(panel);
        expect(await page.has('.panel-bar'), panel).toBe(true);
        expect(await focus(), panel).not.toBe('nothing');
        await page.key(leave);
        expect([await page.has('.panel-bar'), await focus(), await said()], panel).toEqual([false, 'More', 'Bass, bars 1 to 8, on Low end']);
      }

      await page.key('Escape');
      await reach('Drummer');
      await page.key('Enter');
      // The patterns are one choice, and the arrows go along it.
      for (let i = 0; i < 6 && (await page.evaluate('document.activeElement.role')) !== 'radio'; i++) await page.key('Tab');
      const first = await focus();
      await page.key('ArrowDown');
      expect(await page.evaluate('[document.activeElement.role, document.activeElement.ariaChecked]')).toEqual(['radio', 'true']);
      expect(await focus()).not.toBe(first);
      await page.key('Escape');
      expect([await page.has('.sheet'), await focus()]).toEqual([false, 'Drummer']);
    });

    it('makes way for the stage controller without a fault', async () => {
      await start(DESKTOP);
      await page.evaluate(`import('/src/ui/frame/state.ts').then(({ openController }) => openController(studio))`);
      await page.until('document.querySelector(".controller")', 15_000);
      await page.rest();
      expect(page.errors).toEqual([]);
    });

    it('leads to nothing that is hidden behind the notes', async () => {
      await start(SMALL);
      await page.evaluate(`selection.setSelection({ region: ${await regionOf(BASS)}, editor: ${await regionOf(BASS)} })`);
      await page.rest();
      await page.press('Full height');
      const met: string[] = [];
      for (let i = 0; i < 45; i++) {
        await page.key('Tab');
        if (await page.evaluate('Boolean(document.activeElement.closest(".arrange-main"))')) met.push(await focus());
      }
      expect(met).toEqual([]);
      await page.press('Show tracks');
      expect(await page.evaluate('document.querySelector(".arrange-main").inert')).toBe(false);
    });
  });

  /** What is too small for a finger, cut off, or shares its place: in Arrange, or in what is open above it. */
  const faults = () =>
    page.evaluate<string[]>(`(() => {
      const on = ['.popover', '.sheet', '.arrange'].map((one) => document.querySelector(one)).find(Boolean);
      const all = [...on.querySelectorAll('button, input, [role=slider]')].filter((e) => {
        if (!isSeen(e) || e.disabled || e.closest('[inert]') || getComputedStyle(e).pointerEvents === 'none') return false;
        const { left, top, width, height } = e.getBoundingClientRect();
        const there = document.elementFromPoint(left + width / 2, top + height / 2);
        return there !== null && (e.contains(there) || there.contains(e));
      });
      // The kinds of sounds stay where they are, and the sounds go by below them.
      const kinds = on.querySelector('.sound-kinds');
      const shown = (e) => {
        const { left, right, top, bottom } = e.getBoundingClientRect();
        const area = e.closest('.scrolls, .track-column, .popover')?.getBoundingClientRect() ?? { left: 0, right: innerWidth, top: 0, bottom: innerHeight };
        const above = kinds && !kinds.contains(e) ? kinds.getBoundingClientRect().bottom : 0;
        return [Math.max(left, area.left), Math.min(right, area.right), Math.max(top, area.top, above), Math.min(bottom, area.bottom)];
      };
      const found = document.documentElement.scrollWidth > innerWidth ? ['the page scrolls sideways'] : [];
      for (const e of all) {
        const { width, height, left, right } = e.getBoundingClientRect();
        if (width < 47.5 || height < 47.5) found.push(named(e) + ' is ' + Math.round(width) + ' x ' + Math.round(height));
        if (Math.min(right, innerWidth) - Math.max(left, 0) < 47.5) found.push(named(e) + ' is cut off');
      }
      all.forEach((a, i) => all.slice(i + 1).forEach((b) => {
        if (a.contains(b) || b.contains(a)) return;
        const [p, q] = [shown(a), shown(b)];
        const [wide, high] = [Math.min(p[1], q[1]) - Math.max(p[0], q[0]), Math.min(p[3], q[3]) - Math.max(p[2], q[2])];
        if (wide > 1 && high > 1) found.push(named(a) + ' and ' + named(b) + ' share ' + Math.round(wide) + ' x ' + Math.round(high));
      }));
      // At the foot everything is in sight, and nothing waits beyond the edge.
      for (const e of on.querySelectorAll(':is(.arrange-bar, .sheet-answer) :is(button, [role=slider])')) {
        const { left, right, bottom } = e.getBoundingClientRect();
        if (isSeen(e) && (left < -0.5 || right > innerWidth + 0.5 || bottom > innerHeight + 0.5)) found.push(named(e) + ' is out of sight');
      }
      for (const e of on.querySelectorAll('.sheet-answer p')) if (e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 2) found.push('"' + e.innerText + '" is cut off');
      return found;
    })()`);

  describe.each<[string, Size]>([['small window', SMALL], ['tablet', TABLET], ['phone', PHONE], ['phone on its side', LANDSCAPE], ['small phone on its side', LOW], ['narrow phone', NARROW]])(
    'has room for a finger, on a %s',
    (_, size) => {
      const check = async (what: string) => expect(await faults(), what).toEqual([]);

      it('on the tracks, their menu and both sheets', async () => {
        await start(size);
        await check('nothing is chosen');
        // The lamps that say what is played and what is chosen are whole.
        const lit = await page.evaluate<number>(`(() => {
          const track = document.querySelector('.track[data-armed]');
          return track.getBoundingClientRect().left + parseFloat(getComputedStyle(track, '::before').left);
        })()`);
        expect(lit, 'the lamp of the track that is played').toBeGreaterThanOrEqual(0);
        await page.press('More for Molasses Bass');
        await check('the menu of a track');
        await pick('Change sound');
        expect(await page.evaluate('document.querySelector(".sheet .choice[data-current] .lamp").getBoundingClientRect().left'), 'the lamp of its sound').toBeGreaterThanOrEqual(0);
        await check('the sounds for a track');
        await page.press('Done');
        await add('Track');
        await check('a new track');
        await page.tap('.sheet .choice:nth-child(2)');
        await check('a track that is added');
        await page.press('Done');
        await add('Drummer');
        await check('a drummer');
      });

      it('on a block and its notes', async () => {
        await start(size);
        await choose(BASS);
        await check('a block');
        await page.press('More');
        await check('the menu of a block');
        await pick('Tidy timing');
        await check('Tidy timing');
        await page.press('Cancel');
        await page.press('More');
        await pick('Transpose');
        await check('Transpose');
        await page.press('Done');

        await page.press('Edit');
        await page.until('document.querySelector(".editor")');
        // The names of the keys are part of the drawing.
        const overKeys = () =>
          page.evaluate(`[...document.querySelectorAll('.editor-side :is(h2, small, span)')].filter((e) => isSeen(e) && meet(e, document.querySelector('.editor-notes'))).map(named)`);
        expect(await overKeys(), 'words over the names of the keys').toEqual([]);
        await check('the notes');
        await page.press('Tidy timing');
        await check('the timing of the notes');
        await page.press('Cancel');
        // Where the notes have all of the view anyway, nothing offers to give it to them.
        const isWhole = [LANDSCAPE, LOW, NARROW].includes(size);
        expect(await page.evaluate(`[...document.querySelectorAll('.editor button')].some((e) => named(e) === 'Full height')`)).toBe(!isWhole);
        if (!isWhole) {
          await page.press('Full height');
          expect(await overKeys(), 'words over the names of the keys at full height').toEqual([]);
          await check('the notes at full height');
        }
      });
    },
  );

  describe('on a phone, with a finger', () => {
    const touch = async (selector: string) => {
      const [x, y, there] = await page.evaluate<[number, number, boolean]>(`(() => {
        const e = document.querySelector(${JSON.stringify(selector)});
        const { left, top, width, height } = e.getBoundingClientRect();
        return [left + width / 2, top + height / 2, e.contains(document.elementFromPoint(left + width / 2, top + height / 2))];
      })()`);
      expect(there, `${selector} is in reach`).toBe(true);
      await page.fingers('touchStart', [[x, y]]);
      await page.fingers('touchEnd', []);
      await page.rest();
    };
    const mark = (selector: string, words: string) =>
      page
        .evaluate(`{
          document.querySelectorAll('[data-finger]').forEach((e) => e.removeAttribute('data-finger'));
          [...document.querySelectorAll('${selector}')].find((e) => isSeen(e) && (e.ariaLabel === ${JSON.stringify(words)} || e.innerText.trim().split('\\n')[0] === ${JSON.stringify(words)}))?.setAttribute('data-finger', '');
        }`)
        .then(() => touch('[data-finger]'));

    it.each<[string, Size]>([['upright', PHONE], ['narrow', NARROW], ['on its side', LANDSCAPE]])('tidies, edits and deletes, %s', async (_, size) => {
      await start(size, { touch: true });
      // A tap on the block itself.
      const [x, y] = await at(0.5, BASS);
      await page.fingers('touchStart', [[x, y]]);
      await page.fingers('touchEnd', []);
      await page.rest();
      expect(await said()).toBe('Bass, bars 1 to 8, on Molasses Bass');
      await mark('.arrange-bar button', 'More');
      await mark('.menu .row', 'Tidy timing');
      const starts = () => page.evaluate<number[]>(`tracks()[${BASS}].regions[0].notes.map(({ start }) => start)`);
      const played = await starts();
      await touch('.panel-bar [data-value="480"]');
      await touch('.panel-bar .button.answer');
      expect(await page.has('.panel-bar')).toBe(false);
      expect(await starts(), 'the notes are where the grid is').not.toEqual(played);

      await mark('.arrange-bar button', 'Edit');
      // As long as they are open the instrument plays this track.
      expect([await page.has('.editor'), await armed()]).toEqual([true, BASS]);
      await mark('.editor button', 'Select all');
      await mark('.editor button', 'Delete');
      expect(await page.evaluate(`tracks()[${BASS}].regions[0].notes.length`)).toBe(0);
      await mark('.editor button', 'Done, close the notes');
      expect(await armed()).toBe(0);
      await mark('.arrange-bar button', 'Delete');
      expect((await blocks())[BASS]).toBe('');
      for (let i = 0; i < 3; i++) await dispatch({ type: 'undo' });
      expect(await starts()).toEqual(played);
    });

    it('has the volume of a track in its menu, and the way to notes written by hand', async () => {
      await start(PHONE, { touch: true });
      await mark('.track button', 'More for Velvet Room');
      await mark('.menu .row', 'Volume');
      expect(await page.evaluate('document.querySelector(".volume-panel [role=slider]").ariaLabel')).toBe('Velvet Room volume');
      await page.key('Escape');
      expect(await page.has('.volume-panel')).toBe(false);
      await mark('.track button', 'More for Velvet Room');
      await mark('.menu .row', 'Write notes at the playhead');
      await page.until('document.querySelector(".editor")');
      expect((await blocks())[0]).not.toBe('');
      expect(await page.text('.editor-empty')).toBe('Tap here to add a note.');
    });
  });
});
