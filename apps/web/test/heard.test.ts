/**
 * What is played in a browser is recorded where the player heard the song, however long the sound takes to their
 * ears: some milliseconds on a wire, a good part of a second with wireless headphones.
 */
import { afterEach, describe, expect, test, vi } from 'vitest';
import { AudioHost } from '../src/core/audio';
import type { Action, EngineEvent } from '../src/core/model';
import { packMidi, type Deed, type FromEngine, type ToEngine } from '../src/core/protocol';
import { SessionCore } from '../src/core/session';
import { Studio } from '../src/core/studio';
import { coreModule } from './support/core';
import { FakeContext, fakeBrowser, FakeInput, FakeMidi, settle } from './support/browser';

const RATE = 48_000;
const BLOCK = 128;
const DELAYS = [0.01, 0.045, 0.12, 0.3];
/** Ticks in a second at 120 beats per minute. A beat has 960. */
const TICKS = 1920;

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** Moments, in seconds, at which something begins to sound after a silence. */
function onsets(sound: readonly number[]): number[] {
  const found: number[] = [];
  let quiet = RATE;
  sound.forEach((sample, i) => {
    if (Math.abs(sample) < 2e-3) return quiet++;
    if (quiet > 2000) found.push(i / RATE);
    quiet = 0;
  });
  return found;
}

const recorded = (session: Pick<SessionCore, 'view'>) =>
  session.view.project.tracks[0]!.regions.flatMap((region) =>
    region.notes.map((note) => ({ key: note.key, start: region.start + note.start, len: note.len })),
  );

interface Processor {
  process(inputs: unknown, outputs: Float32Array[][]): boolean;
}
type ProcessorClass = new (options: unknown) => Processor;

/** The real worklet and the real session. Sound is heard `delay` seconds after the moment it was made for. */
class Room {
  readonly session = new SessionCore(coreModule);
  readonly sound: number[] = [];
  readonly events: EngineEvent[] = [];
  /** Context time at the start of the next block. */
  time = 0;
  #processor!: Processor;
  #port = {
    onmessage: null as ((event: { data: ToEngine }) => void) | null,
    postMessage: (message: FromEngine) => this.#hear(message),
  };

  static async open(delay: number): Promise<Room> {
    const room = new Room(delay);
    const port = room.#port;
    const made: ProcessorClass[] = [];
    vi.stubGlobal('sampleRate', RATE);
    vi.stubGlobal('AudioWorkletProcessor', class { port = port; });
    vi.stubGlobal('registerProcessor', (_: string, it: ProcessorClass) => made.push(it));
    vi.stubGlobal('currentTime', 0);
    vi.resetModules();
    await import('../src/core/engine.worklet');
    room.#processor = new made[0]!({ processorOptions: { module: coreModule } });
    room.#commands(room.session.fullSync());
    room.press({ type: 'setTempo', bpm: 120 });
    room.playUntil(1);
    return room;
  }

  private constructor(readonly delay: number) {}

  /** What the worklet says while it makes a block is dealt with before the next one. */
  #said: FromEngine[] = [];
  #hear(message: FromEngine): void {
    this.#said.push(message);
  }
  #answer(): void {
    for (const message of this.#said.splice(0)) {
      if (message.type === 'crash') throw new Error(new TextDecoder().decode(message.reason));
      if (message.type !== 'tick') continue;
      if (message.events) {
        this.events.push(...(JSON.parse(new TextDecoder().decode(message.events)) as EngineEvent[]));
        this.#commands(this.session.events(message.events));
      }
      if (!message.status) continue;
      this.#commands(this.session.status(message.status));
      this.send({ type: 'recycle', status: message.status });
    }
  }
  send(message: ToEngine): void {
    this.#port.onmessage!({ data: message });
  }
  #commands(json: Uint8Array<ArrayBuffer> | null): void {
    if (json) this.send({ type: 'commands', json });
  }

  playUntil(time: number): void {
    while (this.time < time) {
      (globalThis as unknown as { currentTime: number }).currentTime = this.time;
      const [left, right] = [new Float32Array(BLOCK), new Float32Array(BLOCK)];
      if (!this.#processor.process([], [[left, right]])) throw new Error('the engine stopped');
      this.sound.push(...left);
      this.time += BLOCK / RATE;
      this.#answer();
    }
  }

  /** The player hears what was made for this moment, and does something. It takes 4 ms to the worklet. */
  hears(moment: number, what: Deed): void {
    this.playUntil(moment + this.delay + 0.004);
    this.send({ type: 'answer', heard: moment, what });
  }

  press(action: Action, moment = this.time - this.delay): void {
    const json = this.session.dispatch(action);
    if (json) this.hears(moment, { type: 'commands', json });
  }
}

describe('in the worklet', () => {
  test('whoever plays with the click they hear is recorded on the beat', async () => {
    for (const delay of DELAYS) {
      const listener = await Room.open(delay);
      listener.press({ type: 'toggleRecord' });
      listener.playUntil(8);
      const clicks = onsets(listener.sound).filter((at) => at > 0.9);
      expect(clicks.length).toBeGreaterThan(9);

      const room = await Room.open(delay);
      room.press({ type: 'toggleRecord' });
      // One bar of count-in, then a note on every beat, by hand and by finger.
      clicks.slice(4, 8).forEach((click, i) => {
        const key = 60 + i;
        const on: Deed = i % 2 ? packMidi(0x90, key, 90) : { type: 'touchOn', id: key, key, vel: 90, string: 0 };
        const off: Deed = i % 2 ? packMidi(0x80, key, 0) : { type: 'touchOff', id: key };
        room.hears(click, on);
        room.hears(click + 0.25, off);
      });
      // The last note is still held when the recording ends.
      const end = clicks[8]! + 0.5;
      room.hears(clicks[8]!, packMidi(0x90, 72, 90));
      room.press({ type: 'toggleRecord' }, end);
      room.playUntil(end + 1);

      const notes = recorded(room.session);
      expect(notes.map((note) => note.key)).toEqual([60, 61, 62, 63, 72]);
      notes.forEach(({ start, len }, i) => {
        // An ear needs a millisecond to notice a click, and that is two ticks.
        expect(Math.abs(start - i * 960), `${delay} s late, beat ${i}`).toBeLessThanOrEqual(2);
        expect(Math.abs(len - (i === 4 ? 960 : 480)), `${delay} s late, beat ${i}`).toBeLessThanOrEqual(2);
      });
    }
  });

  test('a pass of the cycle keeps what was heard before it went round', async () => {
    for (const delay of DELAYS) {
      const room = await Room.open(delay);
      const metronome = { on: true, onWhileRecording: true, countInBars: 0, volume: 0.6 };
      room.press({ type: 'setMetronome', metronome });
      room.press({ type: 'setCycle', cycle: { on: true, start: 0, end: 3840 } });
      const before = room.sound.length / RATE;
      room.press({ type: 'toggleRecord' });
      room.playUntil(before + 1);
      const start = onsets(room.sound).find((at) => at >= before - 0.001)!;
      // The last note of the first pass, and the first of the second, which is a little early.
      room.hears(start + 1.9, packMidi(0x90, 60, 90));
      room.hears(start + 1.95, packMidi(0x80, 60, 0));
      room.hears(start + 1.985, packMidi(0x90, 62, 90));
      room.hears(start + 2.5, packMidi(0x80, 62, 0));
      room.press({ type: 'toggleRecord' }, start + 3);
      room.playUntil(start + 4);
      const near = (tick: number) => expect.closeTo(tick, -1);
      expect(recorded(room.session)).toEqual([
        { key: 62, start: 0, len: near(960) },
        { key: 60, start: near(1.9 * TICKS), len: near(0.05 * TICKS) },
      ]);
    }
  });

  test('a guest is told where the engine is, and works out what they heard by themselves', async () => {
    for (const eager of [false, true]) {
      const room = await Room.open(0.2);
      if (eager) room.send({ type: 'eager' });
      room.press({ type: 'setMetronome', metronome: { on: true, onWhileRecording: true, countInBars: 0, volume: 0.6 } });
      const start = room.time;
      room.press({ type: 'playStop' });
      const pressed = room.time;
      expect(pressed).toBeGreaterThanOrEqual(start);
      room.hears(pressed + 1, packMidi(0x90, 60, 90));
      const engine = (room.time - pressed) * TICKS;
      room.playUntil(room.time + 0.1);
      const played = room.events.find((event) => event.type === 'performed');
      expect(played?.type === 'performed' && played.tick).toBeCloseTo(eager ? engine : TICKS, 0);
    }
  });
});

describe('on the page', () => {
  test.each([false, true])('a MIDI attack before pending port messages run (shared memory %s)', async (isolated) => {
    vi.stubGlobal('crossOriginIsolated', isolated);
    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    vi.resetModules();
    fakeBrowser(new FakeMidi(guitar));
    const studio = await Studio.create();
    try {
      await studio.start();
      await settle();
      const context = FakeContext.last;
      await context.render(0.1);
      guitar.play(0x90, 60, 100);
      // No await between the input and process(). Even the limiter fits in this block.
      const first = await context.render(128 / RATE);
      expect(first > 0).toBe(isolated);
      expect(await context.render(0.05)).toBeGreaterThan(0.001);
      guitar.play(0x80, 60, 0);
      await context.render(0.05);
      expect(studio.status.keys.every((word) => word === 0)).toBe(true);
    } finally {
      await studio.dispose();
    }
  });

  test.each([false, true])('a key, tap or string is recorded where heard (shared memory %s)', async (isolated) => {
    vi.stubGlobal('crossOriginIsolated', isolated);
    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    // The worklet has to come forward again in this browser.
    vi.resetModules();
    fakeBrowser(new FakeMidi(guitar));
    const delay = 0.15;
    // One clock for the wall and the sound card, and speakers that tell how late they are.
    const now = () => 5000 + (FakeContext.all.at(-1)?.currentTime ?? 0) * 1000;
    vi.spyOn(performance, 'now').mockImplementation(now);
    Object.assign(FakeContext.prototype, {
      getOutputTimestamp(this: FakeContext) {
        return { contextTime: Math.max(1e-9, this.currentTime - delay), performanceTime: now() };
      },
    });
    const studio = await Studio.create();
    try {
      await studio.start();
      await settle();
      const context = FakeContext.last;
      studio.dispatch({ type: 'setTempo', bpm: 120 });
      studio.dispatch({ type: 'setMetronome', metronome: { on: true, onWhileRecording: true, countInBars: 0, volume: 0.6 } });
      await context.render(0.5);
      studio.dispatch({ type: 'toggleRecord' });
      await settle(2);
      const start = context.currentTime;
      const busy = 0.06;
      /** The page is busy for a moment, and gets to the event only then. */
      const event = async (heard: number, act: () => void) => {
        await context.render(start + heard + delay + busy - context.currentTime);
        vi.stubGlobal('event', { timeStamp: now() - busy * 1000 });
        act();
        vi.stubGlobal('event', undefined);
        await settle(2);
      };
      // A Web MIDI event carries its own timestamp even in browsers without window.event.
      const midi = (...bytes: number[]) => {
        vi.stubGlobal('event', undefined);
        guitar.playAt(now() - busy * 1000, ...bytes);
      };
      await event(0.5, () => midi(0x90, 60, 90));
      await event(0.75, () => midi(0x80, 60, 0));
      await event(1, () => studio.touchOn(1, 62, 90));
      await event(1.25, () => studio.touchOff(1));
      await event(2, () => studio.dispatch({ type: 'toggleRecord' }));
      await context.render(0.3);
      const notes = recorded(studio);
      expect(notes.map((note) => note.key)).toEqual([60, 62]);
      notes.forEach(({ start, len }, i) => {
        // A block of sound is 5 ticks long, and this pretend sound card counts in whole ones.
        expect(Math.abs(start - (i + 1) * 960)).toBeLessThanOrEqual(12);
        expect(Math.abs(len - 480)).toBeLessThanOrEqual(12);
      });
    } finally {
      await studio.dispose();
      Reflect.deleteProperty(FakeContext.prototype, 'getOutputTimestamp');
    }
  });

  test('skips getOutputTimestamp and outputLatency on Linux desktop Firefox', async () => {
    let outputReads = 0;
    let timestampCalls = 0;
    const savedDescriptor = Object.getOwnPropertyDescriptor(FakeContext.prototype, 'outputLatency');
    const savedTimestamp = Object.getOwnPropertyDescriptor(FakeContext.prototype, 'getOutputTimestamp');
    class GuardedContext extends FakeContext {
      constructor(opts: { latencyHint: number }) {
        super(opts);
        Reflect.deleteProperty(this, 'outputLatency');
        Object.defineProperty(this, 'outputLatency', {
          configurable: true,
          get: () => {
            outputReads++;
            return 0.01;
          },
        });
      }
      getOutputTimestamp() {
        timestampCalls++;
        return { contextTime: Math.max(1e-9, this.currentTime - 0.12), performanceTime: 5000 };
      }
    }

    fakeBrowser();
    vi.stubGlobal('AudioContext', GuardedContext);
    vi.stubGlobal('navigator', {
      userAgent: 'Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:162.0) Gecko/20100101 Firefox/162.0',
    });
    vi.spyOn(performance, 'now').mockReturnValue(5000);

    const host = new AudioHost(coreModule, {
      ready() {},
      tick() {},
      lost() {},
      change() {},
      idle: () => true,
    });
    try {
      await host.start();
      await settle();
      const context = FakeContext.last;
      await context.render(0.1);
      const heard = host.heardNow();
      expect(host.state.state).toBe('running');
      expect(host.state.latencyMs).toBe(5);
      expect(heard).toEqual({ context: context.currentTime - 0.005, now: 5000 });
      expect(outputReads).toBe(0);
      expect(timestampCalls).toBe(0);
    } finally {
      host.dispose();
      if (savedDescriptor) Object.defineProperty(FakeContext.prototype, 'outputLatency', savedDescriptor);
      else Reflect.deleteProperty(FakeContext.prototype, 'outputLatency');
      if (savedTimestamp) Object.defineProperty(FakeContext.prototype, 'getOutputTimestamp', savedTimestamp);
      else Reflect.deleteProperty(FakeContext.prototype, 'getOutputTimestamp');
      vi.unstubAllGlobals();
    }
  });

  test.each([
    ['Linux Chromium', 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/161.0.0.0 Safari/537.36'],
    ['macOS Firefox', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14.0; rv:162.0) Gecko/20100101 Firefox/162.0'],
    ['Android Firefox', 'Mozilla/5.0 (Android 15; Mobile; rv:162.0) Gecko/162.0 Firefox/162.0'],
  ])('still queries getOutputTimestamp and outputLatency on %s', async (_label, userAgent) => {
    let outputReads = 0;
    let timestampCalls = 0;
    class GuardedContext extends FakeContext {
      constructor(opts: { latencyHint: number }) {
        super(opts);
        Reflect.deleteProperty(this, 'outputLatency');
        Object.defineProperty(this, 'outputLatency', {
          configurable: true,
          get: () => {
            outputReads++;
            return 0.01;
          },
        });
      }
      getOutputTimestamp() {
        timestampCalls++;
        return { contextTime: Math.max(1e-9, this.currentTime - 0.12), performanceTime: 5000 };
      }
    }

    fakeBrowser();
    vi.stubGlobal('AudioContext', GuardedContext);
    vi.stubGlobal('navigator', { userAgent });
    vi.spyOn(performance, 'now').mockReturnValue(5000);

    const host = new AudioHost(coreModule, {
      ready() {},
      tick() {},
      lost() {},
      change() {},
      idle: () => true,
    });
    try {
      await host.start();
      await settle();
      const context = FakeContext.last;
      await context.render(0.2);
      const heard = host.heardNow();
      expect(host.state.state).toBe('running');
      expect(host.state.latencyMs).toBe(15);
      expect(heard).toEqual({ context: context.currentTime - 0.12, now: 5000 });
      expect(outputReads).toBeGreaterThan(0);
      expect(timestampCalls).toBeGreaterThan(0);
    } finally {
      host.dispose();
      vi.unstubAllGlobals();
    }
  });
});
