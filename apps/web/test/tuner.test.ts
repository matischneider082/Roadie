/**
 * The tuner as the Studio uses it. The browser is faked, the worklet and the core are real: a fake
 * microphone plays strings into the real `ear.worklet.ts`.
 */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { READING_LEN, type TunerExports } from '../src/core/ear';
import { emptyStatus, STATUS_LEN } from '../src/core/status';
import { TunerHost } from '../src/core/tuner';
import { Core } from '../src/core/wasm';
import { coreModule } from './support/core';

const RATE = 48_000;
const BLOCK = 128;

interface Port {
  onmessage: ((event: { data: unknown }) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
}

/** Two ends that deliver at once, detaching what is transferred. */
function ports(): [Port, Port] {
  const make = (): Port => ({ onmessage: null, postMessage: () => {} });
  const [a, b] = [make(), make()];
  const link = (from: Port, to: Port) => {
    from.postMessage = (message, transfer = []) => to.onmessage?.({ data: structuredClone(message, { transfer }) });
  };
  link(a, b);
  link(b, a);
  return [a, b];
}

interface Processor {
  process(inputs: Float32Array[][]): boolean;
}
let Ear: new (options: unknown) => Processor;
let workletPort: Port;

class FakeTrack extends EventTarget {
  readyState = 'live';
  settings: MediaTrackSettings = { echoCancellation: false, noiseSuppression: false, autoGainControl: false };
  stop(): void {
    this.readyState = 'ended';
  }
  getSettings(): MediaTrackSettings {
    return this.settings;
  }
  unplug(): void {
    this.stop();
    this.dispatchEvent(new Event('ended'));
  }
}

class FakeStream {
  track = new FakeTrack();
  getTracks = () => [this.track];
  getAudioTracks = () => [this.track];
}

const chain = { connect: (to: unknown) => to };

class FakeContext {
  static all: FakeContext[] = [];
  state = 'suspended';
  destination = chain;
  source: unknown = null;
  audioWorklet = { addModule: async () => void (await import('../src/core/ear.worklet')) };
  constructor() {
    FakeContext.all.push(this);
  }
  async resume(): Promise<void> {
    this.state = 'running';
  }
  async close(): Promise<void> {
    this.state = 'closed';
  }
  createMediaStreamSource(stream: unknown): typeof chain {
    this.source = stream;
    return chain;
  }
}

/** Node and processor in one: `hear` runs sound through the worklet and lets time pass with it. */
class FakeNode {
  static last: FakeNode;
  onprocessorerror: (() => void) | null = null;
  port: Port;
  connect = chain.connect;
  alive = true;
  #processor: Processor | null = null;
  constructor(_context: unknown, _name: string, options: unknown) {
    const [page, worklet] = ports();
    this.port = page;
    workletPort = worklet;
    FakeNode.last = this;
    // The worklet starts later than the page's own handlers are set.
    queueMicrotask(() => (this.#processor = new Ear(options)));
  }
  disconnect(): void {
    this.alive = false;
  }
  hear(seconds: number, sample: (time: number, channel: number) => number, channels = 1): void {
    const start = clock;
    for (let done = 0; done < seconds * RATE; done += BLOCK) {
      const at = done;
      const block = Array.from({ length: channels }, (_, channel) =>
        Float32Array.from({ length: BLOCK }, (_, i) => sample(start + (at + i) / RATE, channel)),
      );
      clock = start + (done + BLOCK) / RATE;
      if (this.alive) this.alive = this.#processor?.process([block]) ?? true;
      if (done % (BLOCK * 6) === 0) tuner.reading;
    }
  }
}

const string = (hz: number, loudness = 0.1) => (time: number) =>
  loudness * (Math.sin(6.283185307 * hz * time) + 0.4 * Math.sin(12.56637061 * hz * time + 1));

let clock = 100;
let streams: FakeStream[] = [];
let tuner: TunerHost;
const getUserMedia = vi.fn<(constraints: MediaStreamConstraints) => Promise<FakeStream>>();

beforeEach(() => {
  clock = 100;
  streams = [];
  FakeContext.all = [];
  getUserMedia.mockReset().mockImplementation(async () => {
    streams.push(new FakeStream());
    return streams.at(-1)!;
  });
  const stored = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => stored.set(key, value),
  });
  const mediaDevices = Object.assign(new EventTarget(), {
    getUserMedia,
    enumerateDevices: async () => [
      { kind: 'audioinput', deviceId: 'default', label: 'Default - Desk microphone' },
      { kind: 'audioinput', deviceId: 'desk', label: 'Desk microphone' },
      { kind: 'audiooutput', deviceId: 'out', label: 'Speakers' },
      { kind: 'audioinput', deviceId: 'box', label: 'Audio interface' },
    ],
  });
  vi.stubGlobal('navigator', { mediaDevices });
  vi.stubGlobal('AudioContext', FakeContext);
  vi.stubGlobal('AudioWorkletNode', FakeNode);
  vi.stubGlobal(
    'GainNode',
    class {
      connect = chain.connect;
    },
  );
  vi.stubGlobal('sampleRate', RATE);
  vi.stubGlobal(
    'AudioWorkletProcessor',
    class {
      port = workletPort;
    },
  );
  vi.stubGlobal('registerProcessor', (_name: string, processor: typeof Ear) => (Ear = processor));
  vi.spyOn(performance, 'now').mockImplementation(() => clock * 1000);
  vi.spyOn(console, 'error').mockImplementation(() => {});
  tuner = new TunerHost(coreModule);
});

afterEach(() => {
  tuner.dispose();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('by microphone', () => {
  test('a string is heard, named and judged', async () => {
    await tuner.open('microphone');
    expect(tuner.state).toMatchObject({ open: true, mic: 'listening', message: undefined });
    FakeNode.last.hear(1.2, string(110));
    const { reading } = tuner;
    expect(reading).toMatchObject({ source: 'microphone', state: 'inTune', string: 5, turn: '', hint: '' });
    expect(reading.note).toEqual({ letter: 'A', accidental: '', octave: 2 });
    expect(reading.hz).toBeCloseTo(110, 1);
    expect(reading.strings[4]).toMatchObject({ known: true, live: true, inTune: true });
    expect(reading.strings.map((s) => s.note.letter).join('')).toBe('EBGDAE');

    FakeNode.last.hear(1, string(148));
    expect(tuner.reading).toMatchObject({ state: 'off', string: 4, turn: 'Loosen' });
    expect(tuner.reading.cents).toBeCloseTo(13.7, 0);
  });

  test('sound arrives unspoiled and leaves nothing behind', async () => {
    await tuner.open('microphone');
    expect(getUserMedia.mock.calls[0]![0].audio).toMatchObject({
      echoCancellation: false,
      noiseSuppression: false,
      autoGainControl: false,
    });
    const node = FakeNode.last;
    tuner.close();
    expect(streams[0]!.track.readyState).toBe('ended');
    expect(FakeContext.all[0]!.state).toBe('closed');
    expect(node.alive).toBe(false);
    expect(tuner.state).toMatchObject({ open: false, mic: 'off' });
  });

  test('shown where nobody asked for the microphone it opens that only when somebody does', async () => {
    await tuner.open('microphone', false);
    expect(tuner.state).toMatchObject({ open: true, source: 'microphone', mic: 'off' });
    expect(getUserMedia).not.toHaveBeenCalled();
    await tuner.open('microphone');
    expect(tuner.state).toMatchObject({ mic: 'listening' });
    // Once it listens, it goes on.
    await tuner.open('microphone');
    expect(getUserMedia).toHaveBeenCalledTimes(1);
  });

  test('closing while the browser still asks lets go of the microphone later', async () => {
    let allow = (_: FakeStream) => {};
    getUserMedia.mockImplementation(() => new Promise((resolve) => (allow = resolve)));
    const opening = tuner.open('microphone');
    expect(tuner.state.mic).toBe('asking');
    tuner.close();
    const stream = new FakeStream();
    allow(stream);
    await opening;
    expect(stream.track.readyState).toBe('ended');
    expect(FakeContext.all[0]!.state).toBe('closed');
    expect(tuner.state).toMatchObject({ open: false, mic: 'off' });
  });

  test.each([
    ['NotAllowedError', 'Permission denied', /allow the microphone/],
    ['NotAllowedError', 'Permission denied by system', /Privacy & security, Microphone/],
    ['NotFoundError', '', /No microphone was found/],
    ['NotReadableError', '', /Another program/],
    ['UnknownError', '', /choose another one/],
  ])('%s (%s) is explained and can be tried again', async (name, message, expected) => {
    getUserMedia.mockRejectedValueOnce(new DOMException(message, name));
    await tuner.open('microphone');
    expect(tuner.state.mic).toBe('failed');
    expect(tuner.state.message).toMatch(expected);
    expect(tuner.state.message).not.toMatch(/Error|!/);
    expect(FakeContext.all[0]!.state).toBe('closed');

    await tuner.open('microphone');
    expect(tuner.state).toMatchObject({ mic: 'listening', message: undefined });
  });

  test('a page that may not use microphones says so', async () => {
    vi.stubGlobal('navigator', {});
    await tuner.open('microphone');
    expect(tuner.state).toMatchObject({ mic: 'failed', message: expect.stringMatching(/https/) });
  });

  test('a microphone that is unplugged or silent is noticed', async () => {
    await tuner.open('microphone');
    FakeNode.last.hear(2, () => 0);
    expect(tuner.state).toMatchObject({ mic: 'listening', message: expect.stringMatching(/silent/) });
    FakeNode.last.hear(0.1, string(110));
    expect(tuner.state.message).toBeUndefined();
    streams[0]!.track.unplug();
    expect(tuner.state).toMatchObject({ open: true, mic: 'failed', message: expect.stringMatching(/disconnected/) });
  });

  test('a browser that alters the sound anyway is reported', async () => {
    getUserMedia.mockImplementation(async () => {
      const stream = new FakeStream();
      stream.track.settings = { noiseSuppression: true };
      return stream;
    });
    await tuner.open('microphone');
    expect(tuner.state).toMatchObject({ mic: 'listening', message: expect.stringMatching(/altering the sound/) });
  });

  test('inputs are listed once, and choosing one listens to it', async () => {
    await tuner.open('microphone');
    expect(tuner.state.inputs).toEqual([
      { id: 'desk', name: 'Desk microphone' },
      { id: 'box', name: 'Audio interface' },
    ]);
    await tuner.chooseInput('box');
    expect(streams[0]!.track.readyState).toBe('ended');
    expect(getUserMedia.mock.lastCall![0].audio).toMatchObject({ deviceId: { exact: 'box' } });

    // Next time it is not there. Any other microphone is better than none.
    tuner.close();
    getUserMedia.mockRejectedValueOnce(new DOMException('', 'OverconstrainedError'));
    await tuner.open('microphone');
    expect(tuner.state.mic).toBe('listening');
  });

  test('the guitar is found on the second input of an audio interface', async () => {
    await tuner.open('microphone');
    const guitar = string(196);
    FakeNode.last.hear(1, (time, channel) => (channel === 1 ? guitar(time) : 0.002 * Math.sin(5000 * time)), 2);
    expect(tuner.reading).toMatchObject({ string: 3, state: 'inTune' });
  });
});

describe('by the guitar', () => {
  /** A status block with one string sounding. */
  const status = (index: number, key: number, bend: number) => {
    const block = new Float64Array(STATUS_LEN);
    block[9] = 1; // position II
    block[10] = 1;
    block[5 + (key >> 5)] = 2 ** (key & 31);
    block.set([1, key, 0, 30, bend, 1], 45 + index * 6);
    return block;
  };
  const play = (seconds: number, block: (time: number) => Float64Array) => {
    const end = clock + seconds;
    while (clock < end) {
      clock += 1 / 60;
      tuner.hearGuitar(block(clock));
      tuner.reading;
    }
  };

  test('the pitch comes from its own messages, with no microphone involved', async () => {
    await tuner.open('guitar');
    play(1.5, (time) => status(5, 40, -0.12 + 0.002 * Math.sin(time * 50)));
    expect(tuner.reading).toMatchObject({ source: 'guitar', string: 6, state: 'off', turn: 'Tighten' });
    expect(tuner.reading.cents).toBeCloseTo(-12, 0);
    expect(getUserMedia).not.toHaveBeenCalled();
  });

  test('is ignored while closed or listening to the microphone', async () => {
    play(1, () => status(5, 40, 0.1));
    expect(tuner.reading.state).toBe('waiting');
    await tuner.open('microphone');
    play(1, () => status(5, 40, 0.1));
    expect(tuner.reading.strings[5]!.known).toBe(false);
  });

  test('hints arrive as whole sentences', async () => {
    await tuner.open('guitar');
    play(1.5, () => status(4, 45, 0));
    expect(tuner.reading.hint).toMatch(/^The guitar does not send exact notes\. Turn on pitch bends in its settings/);
    play(0.5, () => status(4, 45, 0.02));
    expect(tuner.reading.hint).toBe('');
  });
});

describe('settings', () => {
  test('move the target and are remembered, except for the tuning', async () => {
    tuner.configure({ reference: 442, tuning: [63, 58, 54, 49, 44, 39], choice: { string: 6 } });
    expect(tuner.reading).toMatchObject({ string: 6, note: { letter: 'E', accidental: '♭', octave: 2 } });
    expect(tuner.reading.targetHz).toBeCloseTo((77.7817 * 442) / 440, 2);
    await tuner.open('microphone');

    const next = new TunerHost(coreModule);
    expect(next.state).toMatchObject({ open: false, source: 'microphone' });
    expect(next.state.config).toMatchObject({ reference: 442, choice: 'auto', tuning: [64, 59, 55, 50, 45, 40] });
    next.dispose();
  });

  test('tell listeners about changes, and only about changes', async () => {
    const listener = vi.fn();
    const stop = tuner.subscribe(listener);
    tuner.configure({ reference: 440 });
    expect(listener).not.toHaveBeenCalled();
    tuner.configure({ choice: 'chromatic' });
    expect(listener).toHaveBeenCalledTimes(1);
    stop();
    tuner.configure({ choice: 'auto' });
    expect(listener).toHaveBeenCalledTimes(1);
  });

  test('facts come from the core', () => {
    expect(tuner.facts.turns).toEqual(['', 'Tighten', 'Loosen']);
    expect(tuner.facts.reference).toEqual([430, 450]);
    expect(tuner.facts.sweetened).toHaveLength(6);
  });
});

test('the page and the core agree on the layout', () => {
  const fn = new Core(coreModule).fn as TunerExports;
  expect(fn.rh_tuner_reading_len()).toBe(READING_LEN);
  expect(emptyStatus().strings).toHaveLength(6);
});
