/** The sound designer, the tuner and own sounds as the studio offers them, with a pretend language model. */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { Brain } from '../src/core/ai/brain';
import type { Reply } from '../src/core/ai';
import { Ai } from '../src/core/ideas';
import type { Patch } from '../src/core/model';
import { Studio } from '../src/core/studio';
import { coreModule } from './support/core';
import { fakeBrowser, settle } from './support/browser';

let studio: Studio;
let ai: Ai;
let answer: (reply: Reply) => void;

/** A sound without recordings: the pretend brain has none to level it with. */
const modelled = (): Patch => studio.catalog.patches.find(({ layers }) => layers.every(({ voice }) => voice.type !== 'sampled'))!;
const idea = (name: string): Patch => ({
  ...modelled(),
  id: name.toLowerCase().replace(' ', '-'),
  name,
});
const reply = (...names: string[]): Reply => ({ say: 'Here you are.', sounds: names.map(idea) });
const playing = (): Patch => studio.view.project.tracks.find(({ id }) => id === studio.view.armed)!.patch;

/** Knows one service without a key, and answers when the test says so. */
function pretendBrain(): Brain {
  const service = {
    id: 'ollama', name: 'Ollama', note: '', keyPage: '', billingPage: '', needsKey: false, local: true,
    defaultModel: 'pretend', models: [], defaultAddress: 'http://localhost:1', editAddress: true, webNote: '',
  };
  return {
    catalogue: async () => [service],
    start: () =>
      new Promise((resolve) => {
        answer = (made) => resolve({ job: 1, mode: 'schema', step: { type: 'done', reply: made } });
      }),
    free: async () => {},
    dispose: () => {},
  } as unknown as Brain;
}

beforeEach(async () => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
  fakeBrowser();
  studio = await Studio.create();
  await settle();
  const stage = {
    view: () => studio.view,
    dispatch: studio.dispatch.bind(studio),
    notify: () => {},
  };
  ai = new Ai(coreModule, stage, { brain: pretendBrain(), shelf: null });
  studio.subscribe(() => ai.songChanged());
  await ai.open();
});
afterEach(async () => {
  ai.dispose();
  await studio.dispose();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** Send a wish and have it answered. */
async function wish(...names: string[]): Promise<void> {
  const asked = ai.ask('darker', names.length);
  await settle();
  answer(reply(...names));
  await asked;
}

describe('ideas', () => {
  test('are heard at once, and each is one step to undo', async () => {
    const first = playing();
    await wish('Low Lamp', 'Wet Brick');
    expect(playing().name).toBe('Low Lamp');
    expect(ai.state).toMatchObject({ trying: { turn: 0, idea: 0 }, before: first.name });
    ai.preview(0, 1);
    expect(playing().name).toBe('Wet Brick');
    expect(ai.state.designer?.turns[0]?.picked).toBe(1);

    studio.dispatch({ type: 'undo' });
    expect(playing().name).toBe('Low Lamp');
    expect(ai.state.trying).toBeNull();
    studio.dispatch({ type: 'undo' });
    expect(playing()).toEqual(first);
  });

  test('back brings the sound from before the wish', async () => {
    const first = playing();
    await wish('Low Lamp', 'Wet Brick');
    ai.preview(0, 1);
    ai.back();
    expect(playing()).toEqual(first);
    expect(ai.state).toMatchObject({ trying: null, before: null });
  });

  test('the way back stays when the next wish comes to nothing', async () => {
    const first = playing();
    await wish('Low Lamp');
    const asked = ai.ask('darker');
    await settle();
    expect(ai.state).toMatchObject({ trying: { turn: 0, idea: 0 }, before: first.name });
    ai.cancel();
    answer(reply('Too Late'));
    await asked;
    expect(ai.state).toMatchObject({ trying: { turn: 0, idea: 0 }, before: first.name });
    ai.back();
    expect(playing()).toEqual(first);
    // And after a good answer it leads to the sound the wish was about.
    await wish('Low Lamp');
    await wish('Wet Brick');
    expect(ai.state).toMatchObject({ trying: { turn: 2, idea: 0 }, before: 'Low Lamp' });
  });

  test('a kept idea is kept as it sounds', async () => {
    await wish('Low Lamp');
    studio.dispatch({ type: 'setMacro', track: studio.view.armed!, index: 3, value: 0.9 });
    ai.keep(0, 0);
    expect(studio.view.mySounds.map(({ name }) => name)).toEqual(['Low Lamp']);
    expect(studio.view.mySounds[0]!.macros[3]).toBeCloseTo(0.9);
    expect(ai.isKept(0, 0)).toBe(true);
    expect(ai.state.trying).toEqual({ turn: 0, idea: 0 });
  });

  test('do not push away what the player chose meanwhile', async () => {
    const asked = ai.ask('darker');
    await settle();
    studio.dispatch({ type: 'stepPreset', track: studio.view.armed!, offset: 2 });
    const chosen = playing();
    answer(reply('Late'));
    await asked;
    expect(playing()).toEqual(chosen);
    expect(ai.state.designer?.turns).toHaveLength(1);
  });
});

describe('the studio', () => {
  test('opens and closes the tuner, also by remote control', async () => {
    await studio.start();
    await settle();
    studio.openTuner('guitar');
    expect(studio.view.tuner).toBe(true);
    expect(studio.tuner.state).toMatchObject({ open: true, source: 'guitar' });
    studio.closeTuner();
    expect(studio.tuner.state.open).toBe(false);
    studio.dispatch({ type: 'runRemote', command: 'tuner' });
    expect(studio.tuner.state.open).toBe(true);
    studio.dispatch({ type: 'runRemote', command: 'tuner' });
    expect(studio.tuner.state.open).toBe(false);
  });

  test('the tuner follows the tuning of the guitar', () => {
    const tuning = [62, 57, 53, 48, 43, 38];
    studio.dispatch({ type: 'setInput', config: { ...studio.view.input, tuning: tuning as never } });
    expect(studio.tuner.state.config.tuning).toEqual(tuning);
  });

  test('plays a phrase by itself, which nobody has to capture', async () => {
    await studio.start();
    await settle();
    vi.useFakeTimers();
    const on = vi.spyOn(studio, 'touchOn');
    const off = vi.spyOn(studio, 'touchOff');
    studio.playDemo();
    vi.advanceTimersByTime(4000);
    const down = on.mock.calls.map(([id]) => id);
    expect(down.length).toBeGreaterThan(3);
    expect(down.every((id) => id >= 0x0080_0000)).toBe(true);
    expect(off.mock.calls.map(([id]) => id)).toEqual(expect.arrayContaining(down));
  });

  test('own sounds survive closing the page', async () => {
    studio.dispatch({ type: 'saveSound', patch: { ...idea('My Cellar'), id: '' } });
    expect(studio.view.mySounds).toHaveLength(1);
    // The same browser, and with it the same storage.
    studio = await Studio.create();
    await settle();
    expect(studio.view.mySounds[0]?.name).toBe('My Cellar');
  });
});
