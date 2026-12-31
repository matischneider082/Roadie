/**
 * Just enough of a browser to run the `Studio` in Node. The audio thread is not faked: the real
 * worklet processor renders the real core, whenever a test calls `FakeContext.render`.
 */
import { IDBFactory } from 'fake-indexeddb';
import { vi } from 'vitest';
import { PROCESSOR_NAME } from '../../src/core/protocol';
import { coreBytes } from './core';

const SAMPLE_RATE = 48_000;
const BLOCK = 128;

/** Lets promises, port messages and (fake) database transactions run. */
export const settle = async (turns = 30): Promise<void> => {
  for (let i = 0; i < turns; i++) await new Promise((resolve) => setImmediate(resolve));
};

/** Delivers in order and later, detaching what is transferred, like a MessagePort. */
class FakePort {
  other!: FakePort;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  postMessage(message: unknown, transfer: Transferable[] = []): void {
    const data = structuredClone(message, { transfer });
    queueMicrotask(() => this.other.onmessage?.({ data }));
  }
  static pair(): [FakePort, FakePort] {
    const [a, b] = [new FakePort(), new FakePort()];
    a.other = b;
    b.other = a;
    return [a, b];
  }
}

interface Processor {
  process(inputs: Float32Array[][], outputs: Float32Array[][]): boolean;
}
type ProcessorClass = new (options: unknown) => Processor;

const processors = new Map<string, ProcessorClass>();
let portForProcessor: FakePort;
let clock = 0;

class FakeProcessorBase {
  port = portForProcessor;
}

export class FakeContext extends EventTarget {
  static all: FakeContext[] = [];
  /** Set to make the next contexts behave badly. */
  static refuse = false;
  /** As in Chrome: until a tap has ended or a key was pressed, resuming stays pending. */
  static allowed = true;
  static get last(): FakeContext {
    return FakeContext.all.at(-1)!;
  }

  state: AudioContextState = 'suspended';
  currentTime = 0;
  baseLatency = 0.005;
  outputLatency = 0.01;
  playbackStats = { underrunEvents: 0 };
  readonly hint: number;
  destination = {};
  nodes: FakeNode[] = [];
  audioWorklet = {
    addModule: async () => {
      if (!processors.has(PROCESSOR_NAME)) await import('../../src/core/engine.worklet');
    },
  };

  constructor({ latencyHint }: { latencyHint: number }) {
    super();
    this.hint = latencyHint;
    if (FakeContext.refuse) throw new Error('no output device');
    FakeContext.all.push(this);
  }
  resume(): Promise<void> {
    if (!FakeContext.allowed) return new Promise(() => {});
    this.#become('running');
    return Promise.resolve();
  }
  async close(): Promise<void> {
    this.#become('closed');
  }
  suspendedByBrowser(how: AudioContextState = 'suspended'): void {
    this.#become(how);
  }
  /** Play for a while, letting the page react 60 times a second. Returns the loudest sample. */
  async render(seconds: number): Promise<number> {
    let peak = 0;
    const output = [new Float32Array(BLOCK), new Float32Array(BLOCK)];
    for (let block = 0; block < (seconds * SAMPLE_RATE) / BLOCK; block++) {
      this.currentTime += BLOCK / SAMPLE_RATE;
      clock = this.currentTime;
      for (const node of this.nodes) node.run(output);
      for (const sample of output[0]!) peak = Math.max(peak, Math.abs(sample));
      if (block % 6 === 5) await settle(1);
    }
    await settle(2);
    return peak;
  }
  #become(state: AudioContextState): void {
    if (this.state === state) return;
    this.state = state;
    this.dispatchEvent(new Event('statechange'));
  }
}

class FakeNode {
  port: FakePort;
  onprocessorerror: (() => void) | null = null;
  #processor: Processor;
  #alive = true;
  constructor(context: FakeContext, name: string, options: unknown) {
    const [page, worklet] = FakePort.pair();
    this.port = page;
    portForProcessor = worklet;
    this.#processor = new (processors.get(name)!)(options);
    context.nodes.push(this);
  }
  connect(): void {}
  disconnect(): void {
    this.#alive = false;
  }
  run(output: Float32Array[]): void {
    if (this.#alive) this.#alive = this.#processor.process([], [output]);
  }
}

export class FakeInput {
  type = 'input';
  state: MIDIPortDeviceState = 'connected';
  connection: MIDIPortConnectionState = 'closed';
  onmidimessage: ((event: { data: Uint8Array; timeStamp: number }) => void) | null = null;
  busy = false;
  constructor(
    readonly id: string,
    readonly name: string,
  ) {}
  async open(): Promise<void> {
    if (this.busy) throw new DOMException('Port is in use', 'InvalidAccessError');
    this.connection = this.state === 'connected' ? 'open' : 'pending';
  }
  async close(): Promise<void> {
    this.connection = 'closed';
  }
  play(...bytes: number[]): void {
    this.playAt(performance.now(), ...bytes);
  }
  playAt(timeStamp: number, ...bytes: number[]): void {
    this.onmidimessage?.({ data: Uint8Array.from(bytes), timeStamp });
  }
}

export class FakeMidi {
  inputs = new Map<string, FakeInput>();
  onstatechange: (() => void) | null = null;
  permission: PermissionState = 'granted';
  constructor(...inputs: FakeInput[]) {
    for (const input of inputs) this.inputs.set(input.id, input);
  }
  plug(input: FakeInput): void {
    input.state = 'connected';
    this.inputs.set(input.id, input);
    this.onstatechange?.();
  }
  unplug(input: FakeInput): void {
    input.state = 'disconnected';
    input.connection = 'pending';
    this.onstatechange?.();
  }
  /** What the page sees as `navigator`. */
  navigator(): object {
    return {
      permissions: { query: async () => ({ state: this.permission }) },
      requestMIDIAccess: async () => {
        if (this.permission === 'denied') throw new DOMException('no', 'NotAllowedError');
        return this;
      },
    };
  }
}

/** Only what is asked for with `mode: 'shared'`: everybody gets it, and has it until their promise is done. */
class FakeLocks {
  #held: { name: string }[] = [];
  async request(name: string, _options: LockOptions, use: () => Promise<void>): Promise<void> {
    const lock = { name };
    this.#held.push(lock);
    await use();
    this.#held.splice(this.#held.indexOf(lock), 1);
  }
  query = async () => ({ held: [...this.#held], pending: [] });
}

class FakeStorage {
  #items = new Map<string, string>();
  getItem = (key: string) => this.#items.get(key) ?? null;
  setItem = (key: string, value: string) => void this.#items.set(key, value);
  removeItem = (key: string) => void this.#items.delete(key);
}

export class FakeDocument extends EventTarget {
  visibilityState: DocumentVisibilityState = 'visible';
  downloads: { name: string; url: string }[] = [];
  createElement(): object {
    const link = { href: '', download: '', click: () => this.downloads.push({ name: link.download, url: link.href }) };
    return link;
  }
}

/** Install all of it, empty and with this MIDI setup. Undone by `vi.unstubAllGlobals()`. */
export function fakeBrowser(midi = new FakeMidi()): { document: FakeDocument; midi: FakeMidi } {
  const document = new FakeDocument();
  FakeContext.all = [];
  FakeContext.refuse = false;
  FakeContext.allowed = true;
  const wasm = { headers: { 'content-type': 'application/wasm' } };
  const globals = {
    document,
    window: new EventTarget(),
    navigator: { ...midi.navigator(), mediaDevices: new EventTarget(), locks: new FakeLocks() },
    localStorage: new FakeStorage(),
    sessionStorage: new FakeStorage(),
    indexedDB: new IDBFactory(),
    fetch: async () => new Response(coreBytes(), wasm),
    AudioContext: FakeContext,
    AudioWorkletNode: FakeNode,
    AudioWorkletProcessor: FakeProcessorBase,
    registerProcessor: (name: string, processor: ProcessorClass) => processors.set(name, processor),
    sampleRate: SAMPLE_RATE,
  };
  for (const [name, value] of Object.entries(globals)) vi.stubGlobal(name, value);
  Object.defineProperty(globalThis, 'currentTime', { get: () => clock, configurable: true });
  return { document, midi };
}
