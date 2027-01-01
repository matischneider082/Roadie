/** What becomes of a wish, of the sounds in an answer and of the sound from before, whatever the player does meanwhile. */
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
let notices: string[];
/** What the pretend service says next. */
let come: (step: object) => void;

const modelled = (): Patch => studio.catalog.patches.find(({ layers }) => layers.every(({ voice }) => voice.type !== 'sampled'))!;
const idea = (name: string): Patch => ({ ...modelled(), id: name.toLowerCase().replace(' ', '-'), name });
const reply = (...names: string[]): Reply => ({ say: 'Here you are.', sounds: names.map(idea) });
const playing = (): Patch => studio.view.project.tracks.find(({ id }) => id === studio.view.armed)!.patch;
const tune = (value: number) => studio.dispatch({ type: 'setMacro', track: studio.view.armed!, index: 1, value });

function pretendBrain(): Brain {
  const service = {
    id: 'ollama', name: 'Ollama', note: '', keyPage: '', billingPage: '', needsKey: false, local: true,
    defaultModel: 'pretend', models: [], defaultAddress: 'http://localhost:1', editAddress: true, webNote: '',
  };
  return {
    catalogue: async () => [service],
    start: () => new Promise((resolve) => (come = (step) => resolve({ job: 1, mode: 'schema', step } as never))),
    free: async () => {},
    dispose: () => {},
  } as unknown as Brain;
}

beforeEach(async () => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
  fakeBrowser();
  studio = await Studio.create();
  await settle();
  notices = [];
  const stage = { view: () => studio.view, dispatch: studio.dispatch.bind(studio), notify: (notice: string) => void notices.push(notice) };
  ai = new Ai(coreModule, stage, { brain: pretendBrain(), shelf: null });
  studio.subscribe(() => ai.songChanged());
  await ai.open();
});
afterEach(async () => {
  ai.dispose();
  await studio.dispose();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function wish(...names: string[]): Promise<void> {
  const asked = ai.ask('darker', names.length);
  await settle();
  come({ type: 'done', reply: reply(...names) });
  await asked;
}

describe('a wish', () => {
  test('goes on while nobody looks, says when it is done, and waits for a tap', async () => {
    const mine = playing();
    const asked = ai.ask('darker', 2);
    await settle();
    ai.watch(null);
    expect(ai.state.designer?.phase).not.toBe('idle');
    come({ type: 'done', reply: reply('Low Lamp', 'Wet Brick') });
    await asked;
    expect(playing()).toEqual(mine);
    expect(ai.state).toMatchObject({ unseen: 'sounds', trying: null });
    expect(notices).toEqual(['Low Lamp and Wet Brick are ready. Open Roadie to try them.']);

    ai.watch('conversation');
    expect(ai.state).toMatchObject({ unseen: null, trying: null });
    expect(playing()).toEqual(mine);
    ai.preview(0, 0);
    expect(playing().name).toBe('Low Lamp');
    expect(ai.state.before).toBe(mine.name);
  });

  test('that comes to nothing while nobody looks says so too', async () => {
    const asked = ai.ask('darker');
    await settle();
    ai.watch(null);
    come({ type: 'failed', problem: { kind: 'busy', say: 'It is busy.', link: '', detail: '', retryAfterSecs: null } });
    await asked;
    expect(ai.state.unseen).toBe('trouble');
    expect(notices).toEqual(['Your wish for a sound could not be answered. Open Roadie to see why.']);
    expect(ai.state.designer).toMatchObject({ wish: 'darker', problem: { say: 'It is busy.' } });
  });

  test('needs no notice where the news of it can be seen, and waits for a tap all the same', async () => {
    const mine = playing();
    const asked = ai.ask('darker');
    await settle();
    ai.watch('news');
    come({ type: 'done', reply: reply('Low Lamp') });
    await asked;
    expect(ai.state.unseen).toBe('sounds');
    expect(playing()).toEqual(mine);
    expect(notices).toEqual([]);
    // Looking at the news is not looking at the sounds.
    ai.watch(null);
    ai.watch('news');
    expect(ai.state.unseen).toBe('sounds');
  });

  test('that was given up says nothing', async () => {
    const asked = ai.ask('darker');
    await settle();
    ai.watch(null);
    ai.cancel();
    come({ type: 'done', reply: reply('Low Lamp') });
    await asked;
    expect(ai.state.unseen).toBeNull();
    expect(notices).toEqual([]);
  });
});

describe('the sounds of a conversation', () => {
  test('stay as they were tuned while others are tried', async () => {
    await wish('Low Lamp', 'Wet Brick');
    tune(0.35);
    ai.preview(0, 1);
    expect(playing().macros[1]).not.toBeCloseTo(0.35);
    ai.preview(0, 0);
    expect(playing().name).toBe('Low Lamp');
    expect(playing().macros[1]).toBeCloseTo(0.35);
    // What was taken back stays so.
    studio.dispatch({ type: 'endGesture' });
    tune(0.9);
    studio.dispatch({ type: 'undo' });
    ai.preview(0, 1);
    ai.preview(0, 0);
    expect(playing().macros[1]).toBeCloseTo(0.35);
  });

  test('are kept as they were tuned, also when another one is on the track', async () => {
    await wish('Low Lamp', 'Wet Brick');
    tune(0.35);
    ai.preview(0, 1);
    ai.keep(0, 0);
    expect(studio.view.mySounds[0]!.name).toBe('Low Lamp');
    expect(studio.view.mySounds[0]!.macros[1]).toBeCloseTo(0.35);
    expect(playing().name).toBe('Wet Brick');
  });

  test('leave the one from before the first wish in reach', async () => {
    const mine = playing();
    await wish('Low Lamp');
    // Once is enough.
    expect(ai.state).toMatchObject({ before: mine.name, first: null });
    await wish('Wet Brick');
    expect(ai.state).toMatchObject({ before: 'Low Lamp', first: mine.name });
    ai.back();
    expect(playing().name).toBe('Low Lamp');
    expect(ai.state).toMatchObject({ before: null, first: mine.name });
    ai.backToFirst();
    expect(playing()).toEqual(mine);
    expect(ai.state).toMatchObject({ trying: null, before: null, first: null });
    // Whatever is chosen next, it can be brought back.
    studio.dispatch({ type: 'stepPreset', track: studio.view.armed!, offset: 1 });
    expect(ai.state.first).toBe(mine.name);
  });

  test('do not offer it in another song', async () => {
    await wish('Low Lamp');
    await wish('Wet Brick');
    await studio.replaceSong({ type: 'newProject', template: 'slowSoul' });
    expect(ai.state).toMatchObject({ trying: null, before: null, first: null });
  });
});

describe('starting over', () => {
  test('can be taken back, sounds, tuning and all', async () => {
    const mine = playing();
    await wish('Low Lamp', 'Wet Brick');
    tune(0.35);
    ai.keep(0, 0);
    ai.startOver();
    expect(ai.state.designer?.turns).toHaveLength(0);
    expect(ai.state).toMatchObject({ cleared: true, trying: null, before: null, first: mine.name });
    expect(playing().name).toBe('Low Lamp');

    ai.bringBack();
    expect(ai.state.designer?.turns).toHaveLength(1);
    expect(ai.state).toMatchObject({ cleared: false, trying: { turn: 0, idea: 0 }, before: mine.name });
    expect(ai.isKept(0, 0)).toBe(true);
    ai.preview(0, 1);
    ai.preview(0, 0);
    expect(playing().macros[1]).toBeCloseTo(0.35);
  });

  test('is final once the next answer is there', async () => {
    await wish('Low Lamp');
    ai.startOver();
    await wish('Wet Brick');
    expect(ai.state).toMatchObject({ cleared: false, trying: { turn: 0, idea: 0 }, before: 'Low Lamp', first: null });
    ai.bringBack();
    expect(ai.state.designer?.turns.map(({ reply: { sounds } }) => sounds[0]!.name)).toEqual(['Wet Brick']);
  });

  test('does not claim that a sound is on the track when the player has moved on', async () => {
    await wish('Low Lamp');
    ai.startOver();
    studio.dispatch({ type: 'stepPreset', track: studio.view.armed!, offset: 1 });
    ai.bringBack();
    expect(ai.state.trying).toBeNull();
  });
});
