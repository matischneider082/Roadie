/** Verify Play-a-song resolves tuned `song-*` variations through `SongPractice` and `Studio.#beginPractice`. */
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { SessionCore } from '../src/core/session';
import { SongPractice, type PracticeChart, type PracticeSong } from '../src/core/songPractice';
import { Studio } from '../src/core/studio';
import { FakeContext, fakeBrowser, settle } from './support/browser';
import { coreModule } from './support/core';

let studio: Studio;

/** Minimal fake Worker returning a synthetic PracticeSong and PracticeChart without spawning a browser Worker. */
class PracticeWorker {
  onmessage: ((event: MessageEvent) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;

  postMessage(message: { type: string }) {
    queueMicrotask(() => {
      if (message.type === 'open') {
        const song: PracticeSong = {
          id: 'blinding-lights',
          name: 'Blinding Lights',
          bpm: 171,
          beats: 4,
          offset: 0,
          duration: 2.0,
          estimated: false,
          parts: [{ name: 'Lead', notes: [{ time: 0, duration: 0.5, keys: [65] }] }],
        };
        this.onmessage?.({ data: { song } } as MessageEvent);
      } else if (message.type === 'render') {
        const chart: PracticeChart = {
          cues: [],
          countIn: 0.5,
          bar: 1.4,
          duration: 2.0,
          first: 1,
          level: 1,
        };
        const pcm = new Float32Array(24_000);
        this.onmessage?.({ data: { chart, pcm } } as MessageEvent);
      }
    });
  }
  terminate() {}
}

beforeEach(async () => {
  fakeBrowser();
  studio = await Studio.create();
  await settle();
});

afterEach(async () => {
  await studio?.dispose();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

test('SessionCore.sound resolves factory and song-* variations and returns null when unknown', () => {
  const session = new SessionCore(coreModule);
  const tuned = session.sound('song-394-1');
  const base = session.catalog().patches.find((p) => p.id === 'neon-lift');
  expect(tuned?.id).toBe('song-394-1');
  expect(base).toBeDefined();
  expect(tuned?.macros).not.toEqual(base!.macros);
  expect(session.catalog().patches.some((p) => p.id === 'song-394-1')).toBe(false);
  expect(session.sound('soft-electric')?.id).toBe('soft-electric');
  expect(session.sound('does-not-exist')).toBeNull();
});

test('SongPractice prefers part.tone and Studio.#beginPractice loads the tuned song-* patch', async () => {
  await studio.start();
  await settle();
  const context = FakeContext.last as FakeContext & {
    createBuffer: (channels: number, length: number, sampleRate: number) => { copyToChannel: () => void };
    createGain: () => { gain: { value: number; setValueAtTime: () => void; linearRampToValueAtTime: () => void; cancelScheduledValues: () => void; setTargetAtTime: () => void }; connect: () => object; disconnect: () => void };
    createBufferSource: () => { buffer: unknown; connect: (dest: unknown) => unknown; start: () => void; stop: () => void; disconnect: () => void; context: FakeContext };
  };
  const gain = {
    gain: { value: 1, setValueAtTime: () => {}, linearRampToValueAtTime: () => {}, cancelScheduledValues: () => {}, setTargetAtTime: () => {} },
    connect: () => ({}),
    disconnect: () => {},
  };
  context.createBuffer = () => ({ copyToChannel: () => {} });
  context.createGain = () => gain;
  context.createBufferSource = () => ({ buffer: null, connect: (dest) => dest, start: () => {}, stop: () => {}, disconnect: () => {}, context });

  const port = FakeContext.last.nodes[0]!.port;
  const posted: unknown[] = [];
  const origPost = port.postMessage.bind(port);
  vi.spyOn(port, 'postMessage').mockImplementation((message: unknown, transfer?: Transferable[]) => {
    const inner = message && typeof message === 'object' && 'type' in message && message.type === 'answer' && 'what' in message
      ? message.what : message;
    if (inner && typeof inner === 'object' && 'type' in inner && inner.type === 'commands' && 'json' in inner) {
      const json = (inner as { json: Uint8Array }).json;
      posted.push(JSON.parse(new TextDecoder().decode(json.slice())));
    }
    origPost(message, transfer);
  });

  vi.stubGlobal('Worker', PracticeWorker);
  const access = studio.practice!;
  const beginSpy = vi.spyOn(access, 'begin');
  vi.spyOn(studio, 'practice', 'get').mockReturnValue(access);
  const practice = new SongPractice(studio);
  const song = await practice.open(new File(['{}'], 'blinding-lights.roadie.json'), 'Blinding Lights');
  await practice.start(song, { part: 0, level: 1, speed: 100, guide: 0.65, first: 1, last: 0 }, false, 0);

  expect(beginSpy).toHaveBeenCalledWith('song-394-1', expect.any(Function), expect.any(Function));
  const loadCmd = posted.flat().find((cmd): cmd is { type: string; project: { tracks: { patch: { id: string } }[] } } =>
    Boolean(cmd && typeof cmd === 'object' && 'type' in cmd && cmd.type === 'load'),
  );
  expect(loadCmd?.project.tracks[0]?.patch.id).toBe('song-394-1');
  practice.dispose();
});
