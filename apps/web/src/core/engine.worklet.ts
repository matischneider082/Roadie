/**
 * The audio engine (`rh-engine`) on the browser's audio thread.
 *
 * `process` runs every 128 frames, about 375 times a second, and creates no objects. Messages from
 * the page arrive between blocks. A panic in the core turns into silence and a `crash` message.
 */
import {
  fencesMidi,
  PROCESSOR_NAME,
  type EngineOptions,
  type FromEngine,
  type InstrumentAnswer,
  type InstrumentPiece,
  type MovingPosition,
  type ToEngine,
} from './protocol';
import { STATUS_LEN } from './status';
import { MidiQueue } from './midiQueue';
import { Core, type Bytes, type CoreExports } from './wasm';

// The worklet's global scope, which TypeScript's DOM library leaves out.
declare const sampleRate: number;
/** Seconds since the context began, at the start of the block being made. */
const contextTime = (): number => (globalThis as { currentTime?: number }).currentTime ?? 0;
declare class AudioWorkletProcessor {
  readonly port: MessagePort;
}
declare function registerProcessor(name: string, processor: unknown): void;

/** What the core offers for instruments, in the engine. See `crates/rh-wasm/src/samples.rs`. */
interface SampleExports {
  rh_samples_prepare(): void;
  rh_samples_begin(len: number): number;
  rh_samples_add(len: number): number;
  rh_samples_finish(): number;
  rh_samples_uninstall(len: number): number;
}
const samples = (fn: CoreExports): SampleExports => fn as unknown as SampleExports;
/** Not there in a core from before it was known how late people hear. */
interface HearingExports {
  rh_engine_hearing_delay?(engine: number, secs: number): void;
}

const TICKS_PER_SECOND = 60;
/** Status buffers in circulation. When the page falls behind they run out and updates pause. */
const STATUS_BUFFERS = 4;
const LOAD_WINDOW_MS = 500;
/** Arriving this little after the start of a loop means its first notes, not the ones after them. */
const LOOP_START_SECS = 0.008;

/**
 * Milliseconds. Some browsers offer a worklet only `Date.now`, in whole milliseconds; summed over
 * hundreds of blocks that still gives the right load.
 */
const clock: () => number =
  typeof performance === 'object' ? () => performance.now() : () => Date.now();

class EngineProcessor extends AudioWorkletProcessor {
  #core: Core | null = null;
  #engine = 0;
  #left = new Float32Array(0);
  #right = new Float32Array(0);
  #status = new Float64Array(0);
  #freeStatus: Float64Array<ArrayBuffer>[] = [];
  #framesToTick = 0;
  #busyMs = 0;
  #renderedMs = 0;
  /** Where to jump at the beginning of the next block. */
  #follow: MovingPosition | null = null;
  /** The tempo is a little off on purpose, until then. */
  #lean: { bpm: number; until: number } | null = null;
  /** Somebody far away is waiting for what is played here. */
  #eager = false;
  /** The end of the sound made so far, in context time. */
  #made = contextTime();
  #practice = false;
  #renderedFrames = 0;
  #origin: number | undefined;
  readonly #midi: MidiQueue | null;
  readonly #playMidi = (midi: number, heard: number) => {
    if (!this.#eager && Number.isFinite(heard)) this.#hearsLate(this.#core!, this.#made - heard);
    this.#receive(midi);
  };

  constructor(options: { processorOptions: EngineOptions }) {
    super();
    const buffer = options.processorOptions.midi;
    this.#midi = buffer ? new MidiQueue(buffer) : null;
    this.port.onmessage = ({ data }: MessageEvent<ToEngine>) => this.#guard(() => {
      if (!this.#core) return;
      if (fencesMidi(data)) {
        this.#midi?.drain(this.#playMidi);
        this.#midi?.portMessage();
      }
      this.#receive(data);
    });
    for (let i = 0; i < STATUS_BUFFERS; i++) this.#freeStatus.push(new Float64Array(STATUS_LEN));
    this.#guard(() => {
      this.#core = new Core(options.processorOptions.module);
      this.#engine = this.#core.fn.rh_engine_new(sampleRate);
      samples(this.#core.fn).rh_samples_prepare();
      this.#post({ type: 'ready' });
    });
  }

  process(_inputs: Float32Array[][], outputs: Float32Array[][]): boolean {
    const core = this.#core;
    const left = outputs[0]?.[0];
    if (!core || !left) return core !== null;
    const started = clock();
    try {
      this.#made = contextTime();
      // The browser clock can advance without a callback, for example after a device stall.
      this.#origin = this.#practice ? this.#made - this.#renderedFrames / sampleRate : undefined;
      this.#midi?.drain(this.#playMidi);
      if (this.#lean && (this.#follow || contextTime() >= this.#lean.until)) this.#standUpright(core, this.#lean.bpm);
      if (this.#follow) this.#catchUp(core, this.#follow);
      this.#render(core, left, outputs[0]?.[1] ?? left);
      this.#renderedFrames += left.length;
      this.#made = contextTime() + left.length / sampleRate;
      this.#framesToTick -= left.length;
      if (this.#framesToTick <= 0) {
        this.#framesToTick += sampleRate / TICKS_PER_SECOND;
        this.#tick(core, this.#made);
      } else if (this.#eager) this.#tellEvents(core, this.#made);
    } catch (error) {
      this.#crash(error);
      left.fill(0);
      outputs[0]?.[1]?.fill(0);
      return false;
    }
    this.#measure(core, clock() - started, (left.length / sampleRate) * 1000);
    return true;
  }

  #render(core: Core, left: Float32Array, right: Float32Array): void {
    // Render in chunks of at most what the core produced (1024 frames per call).
    let at = 0;
    while (at < left.length) {
      const n = core.fn.rh_engine_process(this.#engine, left.length - at);
      if (n === 0) {
        left.fill(0, at);
        right.fill(0, at);
        return;
      }
      // Loading a sound may have grown the memory, or the browser changed its block size.
      if (this.#left.buffer !== core.fn.memory.buffer || this.#left.length !== n) {
        this.#findBuffers(core, n);
      }
      left.set(this.#left, at);
      right.set(this.#right, at);
      at += n;
    }
  }

  #findBuffers(core: Core, frames: number): void {
    const buffer = core.fn.memory.buffer;
    this.#left = new Float32Array(buffer, core.fn.rh_engine_left(this.#engine) >>> 0, frames);
    this.#right = new Float32Array(buffer, core.fn.rh_engine_right(this.#engine) >>> 0, frames);
  }

  /** Tell the page what happened since the last tick and how things stand. */
  #tick(core: Core, at: number): void {
    const events = this.#events(core);
    const status = this.#freeStatus.pop() ?? null;
    if (status) {
      const at = core.fn.rh_engine_status(this.#engine) >>> 0;
      if (this.#status.buffer !== core.fn.memory.buffer) {
        this.#status = new Float64Array(core.fn.memory.buffer, at, STATUS_LEN);
      }
      status.set(this.#status);
    }
    if (!events && !status) return;
    const moved: Transferable[] = [];
    if (events) moved.push(events.buffer);
    if (status) moved.push(status.buffer);
    this.#post({ type: 'tick', events, status, at, origin: this.#origin }, moved);
  }

  #events(core: Core): Bytes | null {
    if (core.fn.rh_engine_events(this.#engine) !== 0) throw new Error('events could not be read');
    return core.fn.rh_out_len() > 0 ? core.output() : null;
  }

  #tellEvents(core: Core, at: number): void {
    const events = this.#events(core);
    if (events) this.#post({ type: 'tick', events, status: null, at, origin: this.#origin }, [events.buffer]);
  }

  /** Jump to where the position to follow is by now, and play from there. */
  #catchUp(core: Core, moving: MovingPosition): void {
    this.#follow = null;
    const { tick, at, ticksPerSecond, loop } = moving;
    let now = tick + (contextTime() - at) * ticksPerSecond;
    if (loop && tick < loop.end && now >= loop.end) {
      now = loop.start + ((now - loop.start) % (loop.end - loop.start));
      if (now - loop.start < LOOP_START_SECS * ticksPerSecond) now = loop.start;
    }
    this.#seekThen(core, now, 'play');
  }

  /** Back to the tempo that everybody else has. */
  #standUpright(core: Core, bpm: number): void {
    this.#lean = null;
    this.#setTempo(core, bpm);
  }

  #setTempo(core: Core, bpm: number): void {
    this.#command(core, ascii(JSON.stringify([{ type: 'setTempo', bpm }])));
  }

  #seekThen(core: Core, tick: number, then: 'play' | 'stop'): void {
    const seek = `{"type":"seek","tick":${Math.max(0, Math.round(tick)) || 0}}`;
    // Stopping first, or the notes at the new position would begin.
    const both = then === 'stop' ? `[{"type":"stop"},${seek}]` : `[${seek},{"type":"play"}]`;
    this.#command(core, ascii(both));
  }

  /** False when they could not be read; none was carried out then, and the output says why. */
  #command(core: Core, json: Uint8Array): boolean {
    return core.fn.rh_engine_commands(this.#engine, core.input(json)) === 0;
  }

  /** What the player does from now on answers the sound of so many seconds ago. */
  #hearsLate(core: Core, secs: number): void {
    (core.fn as unknown as HearingExports).rh_engine_hearing_delay?.(this.#engine, secs);
  }

  #measure(core: Core, busyMs: number, blockMs: number): void {
    this.#busyMs += busyMs;
    this.#renderedMs += blockMs;
    if (this.#renderedMs < LOAD_WINDOW_MS) return;
    core.fn.rh_engine_set_load(this.#engine, Math.min(1, this.#busyMs / this.#renderedMs));
    this.#busyMs = 0;
    this.#renderedMs = 0;
  }

  #receive(message: ToEngine): void {
    const core = this.#core;
    if (!core) return;
    if (typeof message === 'number') {
      core.fn.rh_engine_midi(this.#engine, message & 255, (message >> 8) & 127, (message >> 16) & 127);
      return;
    }
    switch (message.type) {
      case 'answer':
        if (!this.#eager) this.#hearsLate(core, this.#made - message.heard);
        this.#receive(message.what);
        break;
      case 'touchOn':
        core.fn.rh_engine_touch_on(this.#engine, message.id, message.key, message.vel, message.string);
        break;
      case 'touchBend':
        core.fn.rh_engine_touch_bend(this.#engine, message.id, message.semis);
        break;
      case 'touchOff':
        core.fn.rh_engine_touch_off(this.#engine, message.id);
        break;
      case 'recycle':
        this.#freeStatus.push(message.status);
        break;
      case 'commands':
        if (!this.#command(core, message.json)) throw new Error('commands could not be read');
        break;
      case 'foreignCommands':
        if (!this.#command(core, message.json)) this.#post({ type: 'refused', reason: core.output() });
        break;
      case 'follow':
        this.#follow = message.moving;
        break;
      case 'lean':
        this.#lean = message;
        this.#setTempo(core, message.bpm * (1 + message.by));
        break;
      case 'standStill':
        this.#follow = null;
        this.#seekThen(core, message.tick, 'stop');
        break;
      case 'eager':
        this.#eager = true;
        this.#hearsLate(core, 0);
        break;
      case 'practice':
        this.#tellEvents(core, this.#made);
        this.#practice = message.active;
        this.#origin = message.active ? this.#made - this.#renderedFrames / sampleRate : undefined;
        break;
      case 'midiLost':
        core.fn.rh_engine_midi_disconnected(this.#engine);
        break;
      case 'instrument':
        this.#takeInstrument(message.port);
        break;
      case 'forgetInstrument':
        samples(core.fn).rh_samples_uninstall(core.input(message.id));
        break;
      case 'close':
        this.#core = null;
        break;
    }
  }

  /** Take in an instrument from a worker. Each piece is copied between two blocks of sound. */
  #takeInstrument(port: MessagePort): void {
    const answer = (message: InstrumentAnswer) => port.postMessage(message);
    let begun = false;
    const take = (core: Core, piece: InstrumentPiece): void => {
      const fn = samples(core.fn);
      let failed: number;
      if (piece === null) failed = fn.rh_samples_finish();
      else if (begun) failed = fn.rh_samples_add(core.input(piece));
      else failed = fn.rh_samples_begin(core.input(piece));
      begun = true;
      if (failed) answer({ refused: core.output() });
      else answer(piece === null ? 'installed' : 'next');
    };
    port.onmessage = ({ data }: MessageEvent<InstrumentPiece>) =>
      this.#guard(() => {
        if (this.#core) take(this.#core, data);
      });
  }

  #guard(f: () => void): void {
    try {
      f();
    } catch (error) {
      this.#crash(error);
    }
  }

  /** `process` returns false from now on, so the browser lets this processor go. */
  #crash(error: unknown): void {
    const text = this.#core?.panicText();
    this.#core = null;
    const reason = text?.length ? text : ascii(String(error));
    this.#post({ type: 'crash', reason });
  }

  #post(message: FromEngine, transfer: Transferable[] = []): void {
    this.port.postMessage(message, transfer);
  }
}

/** There is no TextEncoder in here. Good for error texts and commands, which are ASCII. */
const ascii = (text: string): Bytes => Uint8Array.from(text, (c) => c.charCodeAt(0));

registerProcessor(PROCESSOR_NAME, EngineProcessor);
