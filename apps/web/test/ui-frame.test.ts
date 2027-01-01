/** Small pieces of the interface that decide something. */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';

// Client-only store hooks omit getServerSnapshot; mirror getSnapshot for Node SSR smoke renders.
vi.mock('react', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react')>();
  return {
    ...actual,
    useSyncExternalStore: <T,>(
      subscribe: (onStoreChange: () => void) => () => void,
      getSnapshot: () => T,
      getServerSnapshot?: () => T,
    ) => actual.useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot ?? getSnapshot),
  };
});

import type { MidiLink } from '../src/core/midi';
import { MACRO_NAMES } from '../src/core/music';
import { DoubleTap, FaderDrag, snap } from '../src/ui/controls/drag';
import { guitarStatus } from '../src/ui/frame/guitarStatus';
import { Layout, LayoutEditor } from '../src/ui/frame/Layout';
import { Loudness, Needle } from '../src/ui/frame/meter';
import { formatTempo, parseTempo, readTempo, TapTempo } from '../src/ui/frame/tapTempo';
import { PREVIEW_TOUCH } from '../src/core/session';
import { StartupError } from '../src/StartupError';
import { FRET_COMMANDS } from '../src/ui/guitar/commands';
import { troubleWords } from '../src/ui/frame/Notice';
import { commandFor, inGroups, keysHere, SHORTCUTS, TYPED_ID } from '../src/ui/frame/shortcuts';
import { askFocus, folded, goAsk, goBack, redo, sheet, showView, singleKeys, toggleTuner, typing, undo, undone } from '../src/ui/frame/state';
import { recordStartWords } from '../src/ui/frame/Transport';
import { BARS, PAGES, wordsFor, type Page } from '../src/ui/frame/words';
import type { Studio } from '../src/core/studio';
import { clearSelection, getSelection, setSelection, subscribeSelection } from '../src/ui/selection';
import { askPanel, createSavedStore } from '../src/ui/store';
import { savedWhen } from '../src/ui/songs/savedWhen';
import {
  dockGroups,
  docks,
  isDefaultWorkspace,
  isUsualOrder,
  readWorkspace,
  resetCommands,
  resetLayout,
  setAgentPlacement,
  setDock,
  swapControls,
  workspace,
} from '../src/ui/frame/workspace';
import { TestRig } from './support/core';

describe('fader', () => {
  const travel = { min: 0, max: 1, length: 200, orientation: 'vertical' } as const;

  it('moves with the finger and does not jump to it', () => {
    const drag = new FaderDrag(0.5, 10, 20, travel);
    expect(drag.move(10, 20)).toBe(0.5);
    expect(drag.move(10, 0)).toBeCloseTo(0.6);
  });
  it('is finer when the finger is off to the side', () => {
    const drag = new FaderDrag(0.5, 0, 100, travel);
    drag.move(200, 100);
    expect(drag.move(200, 80)).toBeCloseTo(0.514, 2);
  });
  it('turns round at once at the end', () => {
    const drag = new FaderDrag(0.9, 0, 100, travel);
    expect(drag.move(0, -500)).toBe(1);
    expect(drag.move(0, -480)).toBeCloseTo(0.9);
  });
  it('snaps to steps without rounding noise', () => {
    expect(snap(0.29, 0.1, 0, 1)).toBe(0.3);
    expect(snap(3, undefined, 0, 1)).toBe(1);
  });
  it('tells a double tap from two taps', () => {
    const taps = new DoubleTap();
    expect(taps.tap(0, 0, 0)).toBe(false);
    expect(taps.tap(3, 3, 200)).toBe(true);
    expect(taps.tap(3, 3, 300)).toBe(false);
    expect(taps.tap(90, 3, 400)).toBe(false);
    expect(taps.tap(90, 3, 1400)).toBe(false);
  });
});

describe('tempo', () => {
  it('follows taps, ignoring one that is off', () => {
    const taps = new TapTempo();
    expect(taps.tap(0)).toBeNull();
    expect(taps.tap(500)).toBeNull();
    expect(taps.tap(1000)).toBe(120);
    expect(taps.tap(1500)).toBe(120);
    expect(taps.tap(1800)).toBe(120);
  });
  it('starts over after a pause', () => {
    const taps = new TapTempo();
    [0, 500, 1000].forEach((at) => taps.tap(at));
    expect(taps.tap(9000)).toBeNull();
    taps.tap(10_000);
    expect(taps.tap(11_000)).toBe(60);
  });
  it('reads what people type', () => {
    expect(parseTempo(' 92,5 ')).toBe(92.5);
    expect(parseTempo('1000')).toBe(300);
    expect(parseTempo('fast')).toBeNull();
    expect(parseTempo('')).toBeNull();
    expect(formatTempo(86.04)).toBe('86');
    // The field has to know what was meant, to say that it was moved.
    for (const text of ['120 bpm', '120BPM', ' 120 Bpm. ']) expect(readTempo(text), text).toBe(120);
    expect([readTempo('999'), readTempo('5')]).toEqual([999, 5]);
    for (const text of ['bpm', '-4', '0', '1/2', 'NaN']) expect(readTempo(text), text).toBeNull();
  });
});

describe('MIDI controller status', () => {
  const link = (state: MidiLink['state'], more: Partial<MidiLink> = {}): MidiLink => ({ state, ports: [], ...more });

  it('uses the hardware name with mode when detected, and falls back to generic controller copy', () => {
    expect(guitarStatus(link('connected', { name: 'Jamstik', isJamstik: true }), 'mpe').text).toBe('Jamstik, mode III');
    expect(guitarStatus(link('connected', { isJamstik: true }), 'mpe').text).toBe('MIDI controller, mode III');
    expect(guitarStatus(link('connected', { isJamstik: true }), null).text).toBe('MIDI controller is ready');
  });
  it('calls keyboards and other controllers by their name', () => {
    expect(guitarStatus(link('connected', { name: 'Keystation' }), 'single').text).toBe('Keystation is ready');
    expect(guitarStatus(link('connected'), null).text).toBe('MIDI controller is ready');
  });
  it('says what to do generically for keyboards and MIDI guitars', () => {
    expect(guitarStatus(link('none'), null)).toEqual({ text: 'Plug in a MIDI controller', kind: 'idle' });
    expect(guitarStatus(link('busy', { name: 'Keystation' }), null)).toEqual({ text: 'Keystation is busy', kind: 'todo' });
    expect(guitarStatus(link('busy'), null)).toEqual({ text: 'MIDI controller is busy', kind: 'todo' });
    for (const state of ['busy', 'denied', 'askPermission', 'unsupported'] as const) {
      expect(guitarStatus(link(state), null).kind).toBe('todo');
    }
  });
});

describe('meter', () => {
  it('rises at once and falls slowly', () => {
    const needle = new Needle();
    expect(needle.update(1, 1000)).toBe(1);
    expect(needle.update(0, 1100)).toBeCloseTo(0.86);
    expect(needle.update(0, 5000)).toBe(0);
  });
  it('is too loud from the first moment that is held back until three seconds after the last', () => {
    const loudness = new Loudness();
    expect(loudness.update([0.95, 0.9], 1000)).toBe(false);
    // Nothing leaves the engine louder than this.
    expect(loudness.update([0.5, 0.966], 2000)).toBe(true);
    expect(loudness.update([0.2, 0.2], 4900)).toBe(true);
    expect(loudness.update([0.2, 0.2], 5000)).toBe(false);
  });
});

describe('selection', () => {
  it('tells listeners about real changes only and forgets ids with the song', () => {
    let changes = 0;
    const stop = subscribeSelection(() => changes++);
    setSelection({ region: 4, notes: [1, 2], editor: 4 });
    setSelection({ region: 4 });
    expect(changes).toBe(1);
    setSelection({ view: 'mix' });
    clearSelection();
    expect(getSelection()).toEqual({ view: 'mix', regions: [], region: null, section: null, selecting: false, notes: [], editor: null });
    stop();
  });
  it('is some regions or one section, and never both', () => {
    setSelection({ regions: [4, 7, 4] });
    expect(getSelection()).toMatchObject({ regions: [4, 7], region: null, section: null });
    setSelection({ section: 2 });
    expect(getSelection()).toMatchObject({ regions: [], region: null, section: 2 });
    setSelection({ region: 4 });
    expect(getSelection()).toMatchObject({ regions: [4], region: 4, section: null });
    // Letting go of regions lets go of everything.
    setSelection({ section: 2 });
    setSelection({ region: null });
    expect(getSelection()).toMatchObject({ regions: [], section: null });
    clearSelection();
  });
  it('the same regions again are the same list, so that nothing is drawn anew', () => {
    setSelection({ regions: [4, 7] });
    const { regions } = getSelection();
    setSelection({ regions: [4, 7, 7] });
    expect(getSelection().regions).toBe(regions);
    clearSelection();
  });
  it('Select is over once the notes of one region are open, and when another song opens', () => {
    setSelection({ selecting: true, regions: [4, 7] });
    setSelection({ region: 4, editor: 4 });
    expect(getSelection().selecting).toBe(false);
    setSelection({ editor: null, selecting: true });
    clearSelection();
    expect(getSelection().selecting).toBe(false);
  });
});

describe('the tuner and the panel for asking', () => {
  /** Just what these touch of the studio. */
  const pretend = () => {
    const studio = {
      view: { tuner: false },
      status: { state: 'stopped' },
      openTuner: () => void (studio.view = { tuner: true }),
      closeTuner: () => void (studio.view = { tuner: false }),
    };
    return studio as unknown as Studio;
  };
  beforeEach(() => {
    askPanel.set(false);
    askFocus.set(false);
    sheet.set(null);
    setSelection({ view: 'play' });
  });

  it('the tuner takes the place of the view and goes when a view is chosen', () => {
    const studio = pretend();
    sheet.set('guitar');
    toggleTuner(studio);
    expect(studio.view.tuner).toBe(true);
    expect(sheet.get()).toBeNull();
    showView(studio, 'mix');
    expect(studio.view.tuner).toBe(false);
    expect(getSelection().view).toBe('mix');
  });
  it('asking works from anywhere and goes straight to the field', () => {
    const studio = pretend();
    setSelection({ view: 'arrange' });
    toggleTuner(studio);
    goAsk(studio);
    expect(studio.view.tuner).toBe(true);
    expect(getSelection().view).toBe('arrange');
    expect([askPanel.get(), askFocus.get()]).toEqual([true, true]);
  });
  it('Escape closes the tuner first, then the panel', () => {
    const studio = pretend();
    askPanel.set(true);
    toggleTuner(studio);
    goBack(studio);
    expect([studio.view.tuner, askPanel.get()]).toEqual([false, true]);
    goBack(studio);
    expect(askPanel.get()).toBe(false);
  });
  it('Escape stops a recording that is about to begin before it closes anything, for those who may', () => {
    const asked: string[] = [];
    const about = (state: string, jam: object | null = null) =>
      ({ view: { tuner: false }, status: { state }, jam, dispatch: ({ type }: { type: string }) => asked.push(type) }) as unknown as Studio;
    askPanel.set(true);
    goBack(about('countIn'));
    goBack(about('waiting'));
    goBack(about('countIn', { granted: { transport: true } }));
    expect([asked, askPanel.get()]).toEqual([['playStop', 'playStop', 'playStop'], true]);
    goBack(about('countIn', { granted: { transport: false } }));
    expect(askPanel.get()).toBe(false);
    askPanel.set(true);
    goBack(about('recording'));
    expect([asked.length, askPanel.get()]).toEqual([3, false]);
  });
  it('Undo and Redo say what they did, but only on one\'s own page, which knows it at once', () => {
    const at = (view: object, after: object = view, jam: object | null = null) => {
      const studio = { view, jam, dispatch: () => void (studio.view = after) };
      return studio as unknown as Studio;
    };
    undone.set('');
    undo(at({ canUndo: false, undoLabel: null }));
    expect(undone.get()).toBe('');
    undo(at({ canUndo: true, undoLabel: 'Change sound' }));
    expect(undone.get()).toBe('Undone: Change sound');
    // The same words again have to be new to be read again.
    undo(at({ canUndo: true, undoLabel: 'Change sound' }));
    expect(undone.get()).not.toBe('Undone: Change sound');
    expect(undone.get().trim()).toBe('Undone: Change sound');
    redo(at({ canRedo: true, undoLabel: null }, { canRedo: false, undoLabel: 'Move region' }));
    expect(undone.get()).toBe('Redone: Move region');
    undo(at({ canUndo: true, undoLabel: 'Change sound' }, {}, {}));
    expect(undone.get()).toBe('Redone: Move region');
  });
  it('T, S and Escape do these, unless another key is held with them', () => {
    const key = (name: string, more = {}) => commandFor({ key: name, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...more });
    expect(key('t')).toBe(toggleTuner);
    expect(key('T')).toBe(toggleTuner);
    expect(key('s')).toBe(goAsk);
    expect(key('Escape')).toBe(goBack);
    expect(key('t', { ctrlKey: true })).toBeNull();
    expect(key('s', { ctrlKey: true })).not.toBe(goAsk);
    expect(key('s', { altKey: true })).toBeNull();
    expect(SHORTCUTS.map(([keys]) => keys)).toEqual(expect.arrayContaining(['T', 'S']));
  });
  it('the figures choose views; the pedalboard takes them first while it is there, see look/app.look.ts', () => {
    const studio = pretend();
    const command = (key: string) => commandFor({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false });
    for (const [key, view] of [['2', 'arrange'], ['3', 'mix'], ['1', 'play']] as const) {
      command(key)!(studio);
      expect(getSelection().view).toBe(view);
    }
    for (const key of ['4', '5', '6']) expect(command(key)).toBeNull();
  });
  it('notes typed on the keyboard count as played, unlike what the app plays by itself', () => {
    expect(TYPED_ID + 16).toBeLessThan(PREVIEW_TOUCH);
    expect(TYPED_ID).toBeGreaterThan(1_000_000);
  });
});

describe('the keys', () => {
  const press = (key: string, more = {}) => commandFor({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...more });
  /** Letters, digits and signs, as somebody presses them who dictates, or whose hand slips. */
  const SINGLE = ['r', ',', 'c', 'k', 't', 's', 'n', '0', '1', '2', '3', 'm', '?'];
  beforeEach(() => {
    vi.stubGlobal('document', { querySelector: () => null });
    singleKeys.set('on');
    typing.set(false);
    sheet.set(null);
    setSelection({ view: 'mix' });
    return () => {
      vi.unstubAllGlobals();
      singleKeys.set('on');
      typing.set(false);
      setSelection({ view: 'play' });
    };
  });

  it('that are pressed alone can be switched off, and the others go on working', () => {
    for (const key of SINGLE) expect(press(key), key).not.toBeNull();
    singleKeys.set('off');
    for (const key of SINGLE) expect(press(key), key).toBeNull();
    for (const key of ['R', 'M', '?']) expect(press(key, { shiftKey: true }), `Shift + ${key}`).toBeNull();
    for (const key of [' ', 'Enter', 'Escape', 'ArrowUp', 'ArrowDown']) expect(press(key), key).not.toBeNull();
    for (const key of ['z', 'y', 's']) expect(press(key, { ctrlKey: true }), `Ctrl + ${key}`).not.toBeNull();
  });
  it('that lie beside those that play notes do nothing meanwhile', () => {
    typing.set(true);
    for (const key of SINGLE.filter((key) => !'n?'.includes(key))) expect(press(key), key).toBeNull();
    expect(press('C', { shiftKey: true })).toBeNull();
    // What leads out of it, and what nobody hits by accident.
    for (const key of ['n', '?', ' ', 'Enter', 'Escape', 'ArrowUp']) expect(press(key), key).not.toBeNull();
    expect(press('R', { shiftKey: true })).not.toBeNull();
    expect(press('z', { ctrlKey: true })).not.toBeNull();
  });
  it('have one for Create too, which a guest does not have', () => {
    const at = (jam: object | null) => ({ view: { tuner: false }, jam }) as unknown as Studio;
    press('0')!(at({}));
    expect(getSelection().view).toBe('mix');
    press('0')!(at(null));
    expect(getSelection().view).toBe('create');
  });
  it('mute the chosen track in Mix, or let it be heard alone, for whoever may do that', () => {
    const asked: object[] = [];
    const mix = { volume: 0.8, pan: 0.2, mute: false, solo: true };
    const at = (view: object = {}, jam: object | null = null) =>
      ({
        view: { armed: 2, tuner: false, project: { tracks: [{ id: 1, mix: { ...mix, mute: true } }, { id: 2, mix }] }, ...view },
        jam,
        dispatch: (action: object) => asked.push(action),
      }) as unknown as Studio;
    press('m')!(at());
    press('M', { shiftKey: true })!(at());
    expect(asked).toEqual([
      { type: 'setMix', track: 2, mix: { ...mix, mute: true } },
      { type: 'setMix', track: 2, mix: { ...mix, solo: false } },
    ]);
    // A guest mutes their own track, and what everybody hears is for those who may change the song.
    const guest = { granted: { track: (id: number) => id === 2, song: false } };
    press('m')!(at({}, guest));
    expect(asked).toHaveLength(3);
    press('M', { shiftKey: true })!(at({}, guest));
    press('m')!(at({ armed: 1 }, guest));
    // Nothing is chosen, or the tuner stands where the strips would be.
    press('m')!(at({ armed: null }));
    press('m')!(at({ tuner: true }));
    expect(asked).toHaveLength(3);
    // Elsewhere the letter is free.
    setSelection({ view: 'arrange' });
    expect(press('m')).toBeNull();
  });
  it('that need something to be seen do nothing behind an open menu', () => {
    vi.stubGlobal('document', { querySelector: (what: string) => (what === '.popover' ? {} : null) });
    for (const key of ['m', '?', 'ArrowUp']) expect(press(key), key).toBeNull();
    expect(press(' ')).not.toBeNull();
  });
  it('of a single page stand in the list with its name, those of the open page first', () => {
    expect(SHORTCUTS).toContainEqual(['Ctrl + Enter', 'Write the song', 'Create']);
    const order = (page: Page) => inGroups(SHORTCUTS, page).map(({ name }) => name);
    expect(order('play')).toEqual(['On every page', 'Create', 'Mix', 'Arrange', 'Notes of a block']);
    expect(order('mix')).toEqual(['Mix', 'On every page', 'Create', 'Arrange', 'Notes of a block']);
    expect(order('arrange')).toEqual(['Arrange', 'Notes of a block', 'On every page', 'Create', 'Mix']);
    expect(inGroups(SHORTCUTS, 'arrange').flatMap(({ rows }) => rows)).toHaveLength(SHORTCUTS.length);
    // Where there is nothing to tell apart, a name would say nothing.
    expect(inGroups([['Space', 'Play or stop']], 'mix')).toEqual([{ name: null, rows: [['Space', 'Play or stop']] }]);
  });
  it('say one thing each in every place', () => {
    for (const { name, rows } of inGroups(SHORTCUTS, 'play')) {
      expect(new Set(rows.map(([keys]) => keys)).size, String(name)).toBe(rows.length);
      for (const [keys, does] of rows) expect(does, keys).toMatch(/^[A-Z].{2,60}[^.]$/);
    }
  });
  it('are called as they are on this computer, and only those that work', () => {
    const here = (keys: string) => keysHere(keys, false, true);
    for (const [keys] of SHORTCUTS) expect(here(keys), keys).toBe(keys);
    const onMac = (keys: string) => keysHere(keys, true, true);
    expect(onMac('Ctrl + Z')).toBe('⌘Z');
    expect(onMac('Ctrl + Shift + Z')).toBe('⇧⌘Z');
    expect(onMac('Shift + R')).toBe('⇧R');
    expect(onMac('Enter or ,')).toBe('Return or ,');
    expect(onMac('Ctrl + C, Ctrl + X')).toBe('⌘C, ⌘X');
    expect(onMac('Shift + arrows')).toBe('⇧ arrows');
    expect(onMac('Alt + Up, Down')).toBe('⌥ Up, Down');
    expect(onMac('Ctrl + Enter')).toBe('⌘Return');
    const without = (keys: string) => keysHere(keys, false, false);
    expect(without('Enter or ,')).toBe('Enter');
    expect(without('Up, Down')).toBe('Up, Down');
    expect(without('Ctrl + Shift + Z')).toBe('Ctrl + Shift + Z');
    for (const keys of ['R', 'Shift + R', '1, 2, 3', '1 to 6', 'M, Shift + M', '+, -', '?']) expect(without(keys), keys).toBeNull();
  });
});

describe('the help', () => {
  const pages = Object.entries(PAGES);
  const names = (groups: ReturnType<typeof wordsFor>) => groups.flatMap(({ words }) => words.map(([word]) => word));

  it('has a line for each of the six sliders', () => {
    expect(PAGES.play.words.slice(0, 6).map(([word]) => word)).toEqual([...MACRO_NAMES]);
  });
  it('says each word once on a page, in one short line', () => {
    for (const [page, { words }] of [...pages, ['bars', { words: Object.entries(BARS) }] as const]) {
      expect(new Set(words.map(([word]) => word)).size, page).toBe(words.length);
      for (const [word, means] of words) expect(means, `${page}, ${word}`).toMatch(/^[A-Z].{8,60}[^.]$/);
    }
  });
  it('leads from every page to the part of the guide about it', () => {
    const headings = (page: string) => {
      const file = join(import.meta.dirname, `../../../docs/guide/${page}.md`);
      expect(existsSync(file), page).toBe(true);
      return [...readFileSync(file, 'utf8').matchAll(/^##+ (.+)$/gm)].map(([, words]) => words!.toLowerCase().replaceAll(' ', '-'));
    };
    // An old address is as good: the website leads it on.
    const moved: Record<string, string> = JSON.parse(readFileSync(join(import.meta.dirname, '../../../site/moved.json'), 'utf8'));
    for (const [, { guide }] of pages) {
      const address = `guide/${guide.page}/${guide.part ? `#${guide.part}` : ''}`;
      const [, page, part] = /^guide\/([^/]+)\/(?:#(.+))?$/.exec(moved[address] ?? address)!;
      const there = headings(page!);
      if (part) expect(there).toContain(part);
    }
    expect(headings('arrange-and-mix')).toContain('save-and-share');
  });
  it('has the words of the page before those of the bars, of which a phone has most in its menu', () => {
    const own = PAGES.mix.words.map(([word]) => word);
    expect(names(wordsFor('mix', null))).toEqual([...own, ...Object.keys(BARS)]);
    expect(names(wordsFor('mix', null, { isPhone: true }))).toEqual([...own, 'Capture']);
  });
  it('leaves out the volume in a window in which only Mix has it', () => {
    const own = PAGES.play.words.map(([word]) => word);
    expect(names(wordsFor('play', null, { isTight: true }))).toEqual([...own, ...Object.keys(BARS).filter((word) => word !== 'Main')]);
    expect(names(wordsFor('mix', null, { isTight: true }))).toContain('Main');
  });
  it('has one word for all that can be added where Arrange has no room for more', () => {
    expect(names(wordsFor('arrange', null, { isPhone: true })).slice(0, 3)).toEqual(['Track', 'Drummer', 'Section']);
    expect(names(wordsFor('arrange', null, { isPhone: true, isNarrow: true }))).toEqual(['Add', 'Select', 'Mute', 'Solo', 'Capture']);
  });
});

describe('words that have to stand alone', () => {
  it('say how recording starts, also where there is little room', () => {
    expect(recordStartWords('countIn', 1)).toEqual({ now: 'after 1 bar', short: 'Count-in: 1 bar' });
    expect(recordStartWords('countIn', 2).short).toBe('Count-in: 2 bars');
    expect(recordStartWords('countIn', 0).short).toBe('No count-in');
    expect(recordStartWords('firstNote', 1).short).toBe('Starts when you play');
  });
  it('say what is wrong with the sound, and leave trying again to the button', () => {
    expect(troubleWords('Could not open it. Check the cable, then try again.')).toBe('Could not open it. Check the cable.');
    expect(troubleWords('The sound engine keeps stopping. Tap to try again.')).toBe('The sound engine keeps stopping.');
    expect(troubleWords('The sound output stopped.')).toBe('The sound output stopped.');
  });
  it('tell an app that broke from one that never started', () => {
    const page = (isLate?: boolean) => renderToStaticMarkup(createElement(StartupError, { reason: 'Out of memory', isLate }));
    expect(page()).toContain('could not start');
    expect(page(true)).toContain('The app stopped working');
    expect(page(true)).not.toContain('could not start');
    for (const html of [page(), page(true)]) expect(html).toMatch(/Your songs are safe.*Out of memory.*Try again/);
    // Without styles, and still at the edge where every other page begins.
    for (const [width, edge] of [[1536, 48], [1180, 36]] as const) {
      vi.stubGlobal('innerWidth', width);
      expect(page()).toContain(`padding:124px 40px 40px ${edge}px`);
    }
    vi.unstubAllGlobals();
  });
});

describe('the frets that are buttons', () => {
  /** What the engine makes of two quick plucks of a fret. */
  const plucked = (string: 5 | 6, fret: number): string | undefined => {
    const rig = new TestRig();
    rig.dispatch({ type: 'setInput', config: { ...rig.session.view.input, mode: 'mpe', fretRemote: true } });
    const { fn } = rig.engine.core;
    const key = (string === 6 ? 40 : 45) + fret;
    const events: { type: string; command?: string }[] = [];
    const hear = (seconds: number) => {
      rig.engine.render(seconds);
      const said = rig.engine.events();
      if (said) events.push(...(JSON.parse(new TextDecoder().decode(said)) as typeof events));
    };
    hear(0.5);
    for (let i = 0; i < 2; i++) {
      // In mode III the high e is on channel 2 and the low E on 7.
      fn.rh_engine_midi(rig.engine.handle, 0x90 | string, key, 100);
      hear(0.1);
      fn.rh_engine_midi(rig.engine.handle, 0x80 | string, key, 0);
      hear(0.1);
    }
    return events.find(({ type }) => type === 'remote')?.command;
  };
  it('do on the low E what the picture says', () => {
    for (const { fret, lowE } of FRET_COMMANDS) expect(plucked(6, fret), `fret ${fret}`).toBe(lowE);
  });
  it('do on the A string what the picture says', () => {
    for (const { fret, a } of FRET_COMMANDS) expect(plucked(5, fret), `fret ${fret}; is the core older than the crates? npm run wasm`).toBe(a);
  });
});

describe('a choice that is remembered', () => {
  it('goes where the page keeps things at that moment, so a guest changes nothing of their own', () => {
    const shelf = () => {
      const kept = new Map<string, string>();
      return { kept, getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) };
    };
    const [own, borrowed] = [shelf(), shelf()];
    vi.stubGlobal('localStorage', own);
    const choice = createSavedStore('choice', ['neck', 'keys'], 'neck');
    choice.set('keys');
    vi.stubGlobal('localStorage', borrowed);
    choice.set('neck');
    expect([own.kept.get('choice'), borrowed.kept.get('choice')]).toEqual(['keys', 'neck']);
    // Without any storage it lasts as long as the page.
    vi.stubGlobal('localStorage', undefined);
    choice.set('keys');
    expect(choice.get()).toBe('keys');
    vi.unstubAllGlobals();
  });
});

describe('saved songs', () => {
  it('says when in everyday words', () => {
    const now = new Date(2026, 5, 10, 15, 0).getTime();
    const ago = (minutes: number) => savedWhen(now - minutes * 60_000, now);
    expect(ago(1)).toBe('Just now');
    expect(ago(12)).toBe('12 minutes ago');
    expect(ago(180)).toMatch(/^Today/);
    expect(ago(24 * 60)).toMatch(/^Yesterday/);
    expect(ago(10 * 24 * 60)).toMatch(/2026/);
  });
});


describe('workspace preferences', () => {
  beforeEach(() => {
    workspace.set(readWorkspace(null));
    folded.set('none');
  });

  it('accepts whole permutations and drops stale or duplicated control positions', () => {
    const defaults = readWorkspace(null);
    const swapped = [5, 1, 2, 3, 4, 0];
    expect(readWorkspace({ controls: swapped, midi: [1, 1], panelLeft: true })).toEqual({
      ...defaults,
      controls: swapped,
      panelLeft: true,
    });
    expect(readWorkspace({ controls: [0, 1, 2, 3, 4, 4], viewsBottom: 'true' })).toEqual(defaults);
    expect(readWorkspace({ controls: [-1, 1, 2, 3, 4, 5], midi: {} })).toEqual(defaults);
  });

  it('drops non-positive floating panel rects and tracks default vs customised layouts', () => {
    const defaults = readWorkspace(null);
    expect(isDefaultWorkspace(defaults)).toBe(true);
    expect(readWorkspace({ agentMode: 'floating', agentRect: { x: 10, y: 10, width: 0, height: 420 } }).agentRect).toBeNull();
    expect(readWorkspace({ agentMode: 'floating', agentRect: { x: 10, y: 10, width: 420, height: -5 } }).agentRect).toBeNull();
    expect(isDefaultWorkspace({ ...defaults, transportBottom: true })).toBe(false);
    expect(isDefaultWorkspace({ ...defaults, agentMode: 'floating' })).toBe(false);
    expect(isDefaultWorkspace({ ...defaults, controls: [1, 0, 2, 3, 4, 5] })).toBe(false);
  });

  it('groups every dock exactly once and redocks a floating Roadie panel when choosing a side', () => {
    const groupedKeys = dockGroups.flatMap((group) => [...group.keys]);
    expect(groupedKeys).toEqual(docks.map(([key]) => key));

    setAgentPlacement('floating', { x: 160, y: 100, width: 420, height: 600 });
    setDock('transportBottom', true);
    expect(workspace.get().agentMode).toBe('floating');
    expect(workspace.get().transportBottom).toBe(true);

    setDock('panelLeft', true);
    expect(workspace.get().panelLeft).toBe(true);
    expect(workspace.get().agentMode).toBe('docked');
    expect(workspace.get().agentRect).toBeNull();
  });

  it('guards swapControls against self-swaps and out-of-range indices', () => {
    const before = workspace.get().controls;
    swapControls(2, 2, 'controls');
    swapControls(-1, 2, 'controls');
    swapControls(0, 99, 'controls');
    expect(workspace.get().controls).toEqual(before);

    swapControls(0, 4, 'controls');
    expect(workspace.get().controls[0]).toBe(4);
    expect(workspace.get().controls[4]).toBe(0);
  });

  it('keeps the order of the hands-free commands apart from the layout', () => {
    swapControls(0, 3, 'midi');
    expect(isDefaultWorkspace(workspace.get())).toBe(true);
    swapControls(0, 4, 'controls');
    resetLayout();
    expect(isUsualOrder(workspace.get().controls)).toBe(true);
    expect(workspace.get().midi.slice(0, 4)).toEqual([3, 1, 2, 0]);
    resetCommands();
    expect(workspace.get()).toEqual(readWorkspace(null));
  });
});

describe('workspace layout dialog and workstation frame styles', () => {
  beforeEach(() => {
    workspace.set(readWorkspace(null));
    folded.set('none');
  });

  it('exposes grouped bar, panel and slider sections with stable labels and floating dock hint', () => {
    const triggerHtml = renderToStaticMarkup(createElement(Layout));
    expect(triggerHtml).toContain('aria-haspopup="dialog"');
    expect(triggerHtml).toContain('aria-expanded="false"');
    expect(triggerHtml).toContain('Layout');

    const dockedHtml = renderToStaticMarkup(createElement(LayoutEditor, { close: () => {} }));
    expect(dockedHtml).toContain('Bars');
    expect(dockedHtml).toContain('Play and side panels');
    expect(dockedHtml).toContain('Order of the sliders');
    expect(dockedHtml).toContain('Default');
    expect(dockedHtml).toContain('role="radiogroup" aria-label="Transport"');
    expect(dockedHtml).toContain('role="radiogroup" aria-label="Roadie and Session"');
    expect(dockedHtml).toContain('aria-label="Move Tone"');
    expect(dockedHtml).not.toContain('Floating — choose a side to dock');

    setAgentPlacement('floating', { x: 140, y: 90, width: 420, height: 600 });
    const floatingHtml = renderToStaticMarkup(createElement(LayoutEditor, { close: () => {} }));
    expect(floatingHtml).toContain('Customised');
    expect(floatingHtml).toContain('Floating — choose a side to dock');
  });

  it('keeps non-phone chrome focus rings, docked seams, and 800–1179 scroll affordances isolated from phone and Create', () => {
    const css = readFileSync(join(import.meta.dirname, '../src/ui/frame/frame.css'), 'utf8');
    // Visible 2 px ivory focus styling for bar, nav and layout controls without clipping or hiding answer rings.
    expect(css).toContain(':is(.top-bar:not(.mobile-top-bar), .second-row, .popover.layout-panel, .tempo-editor)');
    expect(css).toContain('outline: 2px solid var(--ivory);');
    expect(css).toContain('outline-offset: -2px;');
    expect(css).toContain('outline-offset: 3px;');
    // Console dividers and bottom-docked seam remain isolated from phone and Create.
    expect(css).toContain('.app[data-transport-bottom]:not([data-create]):not([data-phone]) .top-bar');
    expect(css).toContain('.app:not([data-create]):not([data-phone]) .top-bar > :is(.transport, .position, .toggles:not(:empty), .master)::before');
    expect(css).toContain('.second-row:has(.view-line:not(:empty)) > .line-end::before');
    // Narrow desktop/tablet (800–1179 px) keeps scroll padding, fine-pointer scrollbar, and inline edge fade.
    expect(css).toContain('@media (min-width: 800px) and (min-height: 560px) and (max-width: 1179px)');
    expect(css).toContain('scroll-padding-inline: var(--edge) var(--margin);');
    expect(css).toContain('scrollbar-width: thin;');
    expect(css).toContain('animation-timeline: scroll(self inline);');
    expect(css).toContain('.top-bar:not(.mobile-top-bar):not([data-recording])');
    expect(css).toContain('.second-row .people');
    // Short-tablet Play rules keep macro columns >= 336 px total, wrap all 9 sound categories cleanly without clipping, and compress patch header.
    const playCss = readFileSync(join(import.meta.dirname, '../src/ui/play/play.css'), 'utf8');
    expect(playCss).toContain('minmax(336px, 1fr)');
    expect(playCss).toContain('flex-wrap: wrap;');
    expect(playCss).toContain('@media (min-width: 800px) and (min-height: 560px) and (max-width: 1179px) and (max-height: 740px)');
    expect(playCss).toContain('grid-template: 34px minmax(48px, 1fr) var(--foot) / minmax(0, 1fr);');
  });
});
