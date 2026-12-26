/** The pick that stands for Roadie: which face it makes, and what is remembered of how it looks. */
import { afterEach, describe, expect, test, vi } from 'vitest';
import { Studio } from '../src/core/studio';
import { COLOURS, faceFor, moodAfter, SHAPES } from '../src/ui/ai/pickLook';
import { FakeMidi, fakeBrowser, settle } from './support/browser';

let studio: Studio | undefined;
afterEach(async () => {
  await studio?.dispose();
  studio = undefined;
  vi.unstubAllGlobals();
  vi.resetModules();
});

describe('the face', () => {
  test('is glad after Roadie did something, and speaks after it only answered', async () => {
    fakeBrowser(new FakeMidi());
    studio = await Studio.create();
    await settle();
    let run = 0;
    const ask = (request: string) => {
      const before = studio!.view.revision;
      const events = studio!.roadie(++run, request);
      return moodAfter(events, studio!.view.revision !== before);
    };
    expect(ask('tempo 99')).toBe('glad');
    expect(studio.view.project.tempo).toBe(99);
    // The song is the same afterwards, but the playhead has moved.
    expect(ask('rewind')).toBe('glad');
    // It tried, and nothing changed.
    expect(ask('tempo 99')).toBe('speaks');
    expect(ask('How do I loop?')).toBe('speaks');
    expect(ask('walk the dog')).toBe('speaks');
    expect(moodAfter([], false)).toBe('speaks');
  });

  test('shows the newest thing first: an answer, then what somebody types, then the music', () => {
    expect(faceFor({ mood: 'glad', typing: true, playing: true })).toBe('glad');
    expect(faceFor({ mood: null, typing: true, playing: true })).toBe('listens');
    expect(faceFor({ mood: null, typing: false, playing: true })).toBe('nods');
    expect(faceFor({ mood: null, typing: false, playing: false })).toBe('rests');
  });
});

describe('how it looks', () => {
  test('is remembered on this device, and something unknown is passed over', async () => {
    const kept = new Map([['roadie.pick-shape', 'sharp'], ['roadie.pick-colour', 'plaid']]);
    vi.stubGlobal('localStorage', { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => kept.set(key, value) });
    vi.resetModules();
    const pick = await import('../src/ui/ai/pickLook');
    expect([pick.pickShape.get(), pick.pickColour.get()]).toEqual(['sharp', 'sea']);
    pick.pickColour.set('sky');
    expect(kept.get('roadie.pick-colour')).toBe('sky');
  });

  test('has a name to read aloud for everything one can choose', () => {
    for (const { label } of [...Object.values(SHAPES), ...Object.values(COLOURS)]) expect(label).toMatch(/^[A-Z][a-z ]+$/);
  });
});
