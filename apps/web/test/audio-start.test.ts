/** What Roadie says when the sound does not start: each cause calls for something else. */
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { Studio } from '../src/core/studio';
import { FakeContext, fakeBrowser, settle } from './support/browser';

let studio: Studio;
const open = async () => {
  fakeBrowser();
  studio = await Studio.create();
  await settle();
};
/** The next sound output fetches the engine like this. */
const engineArrives = (addModule: () => Promise<void>) =>
  vi.stubGlobal('AudioContext', class extends FakeContext {
    override audioWorklet = { addModule };
  });

beforeEach(() => vi.spyOn(console, 'error').mockImplementation(() => {}));
afterEach(async () => {
  vi.useRealTimers();
  await studio?.dispose();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

test('without an output it asks for speakers or headphones', async () => {
  await open();
  FakeContext.refuse = true;
  await studio.start();
  expect(studio.audio).toMatchObject({ state: 'failed', message: expect.stringMatching(/speakers or headphones/) });
});

test('an engine that cannot be fetched is about the connection, and comes with the next try', async () => {
  await open();
  engineArrives(() => Promise.reject(new DOMException("Unable to load a worklet's module.", 'AbortError')));
  await studio.start();
  expect(studio.audio).toMatchObject({ state: 'failed', message: expect.stringMatching(/could not be loaded.*connection/) });
  expect(studio.audio.message).not.toMatch(/speakers/);

  vi.stubGlobal('AudioContext', FakeContext);
  await studio.start();
  expect(studio.audio.state).toBe('running');
});

test('so is one that does not arrive in time', async () => {
  await open();
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  engineArrives(() => new Promise(() => {}));
  const starting = studio.start();
  await vi.advanceTimersByTimeAsync(10_000);
  await starting;
  expect(studio.audio).toMatchObject({ state: 'failed', message: expect.stringMatching(/connection/) });
});

/** An output that takes no code, as in an old browser and on a plain http address. */
const engineHasNoPlace = () =>
  vi.stubGlobal('AudioContext', class extends FakeContext {
    override audioWorklet = undefined as never;
  });

test('a browser that cannot run the engine is named as the cause', async () => {
  await open();
  engineHasNoPlace();
  await studio.start();
  expect(studio.audio).toMatchObject({ state: 'failed', message: expect.stringMatching(/^This browser cannot/), isFinal: true });
});

test('on a plain http address it is the link, and no other browser would help', async () => {
  await open();
  vi.stubGlobal('isSecureContext', false);
  engineHasNoPlace();
  await studio.start();
  expect(studio.audio).toMatchObject({ state: 'failed', message: expect.stringMatching(/this link.*https/), isFinal: true });
  expect(studio.audio.message).not.toMatch(/browser cannot|another one|speakers/);
});

test('an engine that breaks as it starts sends nobody to their cables', async () => {
  await open();
  const reason = new TextEncoder().encode('out of memory');
  vi.stubGlobal('AudioWorkletNode', class {
    port = {
      postMessage() {},
      set onmessage(heard: ((event: { data: unknown }) => void) | null) {
        queueMicrotask(() => heard?.({ data: { type: 'crash', reason } }));
      },
    };
    connect() {}
    disconnect() {}
  });
  await studio.start();
  expect(studio.audio).toMatchObject({ state: 'failed', message: expect.stringMatching(/sound engine/) });
  expect(studio.audio.message).not.toMatch(/speakers|connection|out of memory/);
  // Another try may well help.
  expect(studio.audio.isFinal).toBeFalsy();
});
